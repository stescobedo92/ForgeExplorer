//! Resolve local XDG directories without executing the shell-like config file.

mod mounts;

use crate::KnownFolder;
use mounts::Mounts;
use rustix::fs::{CWD, FileType, Mode, OFlags, ResolveFlags, fstat, openat2};
use std::{
    env,
    ffi::OsStr,
    fs::File,
    io::{self, ErrorKind, Read},
    os::{
        fd::{AsRawFd, OwnedFd},
        unix::ffi::OsStrExt,
    },
    path::{Path, PathBuf},
};

/// Snapshot the local filesystem root and mounted disks in user mount locations.
pub fn local_drives() -> io::Result<Vec<PathBuf>> {
    Ok(Mounts::read()?.drives())
}

/// A mount-namespace filter for workers. It never follows the supplied path.
/// Readers must still open each component without following links.
pub fn is_local_path(path: &Path) -> bool {
    Mounts::read().is_ok_and(|mounts| mounts.local(path))
}

/// Open a directory for reading beneath its local mount. A stable mount
/// namespace is required while the initial mount descriptor is acquired.
/// Use the returned descriptor directly rather than resolving the name again.
pub fn open_local_dir(path: &Path) -> io::Result<OwnedFd> {
    let mounts = Mounts::read()?;
    open_beneath(
        mounts.anchor(path)?,
        path,
        OFlags::RDONLY | OFlags::DIRECTORY,
    )
}

/// Resolve a standard XDG location on demand, without opening its destination.
pub fn known_folder(folder: KnownFolder) -> io::Result<PathBuf> {
    let mounts = Mounts::read()?;
    let home = env::var_os("HOME")
        .map(PathBuf::from)
        .ok_or(ErrorKind::NotFound)?;
    let config = env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| home.join(".config"))
        .join("user-dirs.dirs");
    if !mounts.local(&home) {
        return Err(ErrorKind::PermissionDenied.into());
    }
    let data = match read_config(mounts.anchor(&config)?, &config) {
        Ok(data) => data,
        Err(error) if error.kind() == ErrorKind::NotFound => Vec::new(),
        Err(error) => return Err(error),
    };
    let location = resolve(folder, &home, &data)?;
    if !mounts.local(&location) {
        return Err(ErrorKind::PermissionDenied.into());
    }
    Ok(location)
}

fn open_beneath(root: &Path, path: &Path, flags: OFlags) -> io::Result<OwnedFd> {
    // Trust a stable mount namespace while obtaining the local mount root.
    // Once pinned, no further mount crossing is permitted.
    let anchor = openat2(
        CWD,
        root,
        OFlags::PATH | OFlags::DIRECTORY | OFlags::CLOEXEC,
        Mode::empty(),
        ResolveFlags::NO_SYMLINKS,
    )?;
    let suffix = path
        .strip_prefix(root)
        .map_err(|_| ErrorKind::PermissionDenied)?;
    // Even the mount itself is opened through the restricted descriptor.
    let suffix = if suffix.as_os_str().is_empty() {
        Path::new(".")
    } else {
        suffix
    };
    Ok(openat2(
        anchor,
        suffix,
        flags | OFlags::CLOEXEC,
        Mode::empty(),
        ResolveFlags::NO_SYMLINKS | ResolveFlags::BENEATH | ResolveFlags::NO_XDEV,
    )?)
}

fn read_config(root: &Path, path: &Path) -> io::Result<Vec<u8>> {
    // O_PATH pins the inode without opening a FIFO or device for I/O.
    let pinned = open_beneath(root, path, OFlags::PATH)?;
    let info = fstat(&pinned)?;
    if FileType::from_raw_mode(info.st_mode) != FileType::RegularFile {
        return Err(ErrorKind::InvalidData.into());
    }
    // Reopen this same pinned regular file. Never re-resolve the untrusted name.
    let file = File::open(format!("/proc/self/fd/{}", pinned.as_raw_fd()))?;
    read_bounded(file, 64 * 1024)
}

fn read_bounded(input: impl Read, limit: u64) -> io::Result<Vec<u8>> {
    let mut data = Vec::new();
    input.take(limit + 1).read_to_end(&mut data)?;
    if data.len() as u64 > limit {
        return Err(ErrorKind::InvalidData.into());
    }
    Ok(data)
}

fn resolve(folder: KnownFolder, home: &Path, data: &[u8]) -> io::Result<PathBuf> {
    let (key, fallback) = match folder {
        KnownFolder::Desktop => ("XDG_DESKTOP_DIR", "Desktop"),
        KnownFolder::Downloads => ("XDG_DOWNLOAD_DIR", "Downloads"),
        KnownFolder::Documents => ("XDG_DOCUMENTS_DIR", "Documents"),
        KnownFolder::Pictures => ("XDG_PICTURES_DIR", "Pictures"),
        KnownFolder::Music => ("XDG_MUSIC_DIR", "Music"),
        KnownFolder::Videos => ("XDG_VIDEOS_DIR", "Videos"),
    };
    let mut result = None;
    for line in data.split(|&b| b == b'\n') {
        let Some(index) = line.iter().position(|&b| b == b'=') else {
            continue;
        };
        let name = &line[..index];
        let value = &line[index + 1..];
        if name.trim_ascii() != key.as_bytes() {
            continue;
        }
        if result.is_some() {
            return Err(ErrorKind::InvalidData.into());
        }
        let path = literal(value.trim_ascii(), home)?;
        if path == home {
            // xdg-user-dirs marks disabled directories by pointing them at HOME.
            return Err(ErrorKind::NotFound.into());
        }
        result = Some(path);
    }
    Ok(result.unwrap_or_else(|| home.join(fallback)))
}

fn literal(value: &[u8], home: &Path) -> io::Result<PathBuf> {
    let value = value
        .strip_prefix(b"\"")
        .and_then(|v| v.strip_suffix(b"\""))
        .ok_or(ErrorKind::InvalidData)?;
    let (mut path, suffix) = if let Some(suffix) = value.strip_prefix(b"$HOME/") {
        if suffix.starts_with(b"/") {
            return Err(ErrorKind::InvalidData.into());
        }
        (home.to_owned(), suffix)
    } else if value.starts_with(b"/") {
        (PathBuf::new(), value)
    } else {
        return Err(ErrorKind::InvalidData.into());
    };
    let mut decoded = Vec::with_capacity(suffix.len());
    let mut bytes = suffix.iter().copied();
    while let Some(c) = bytes.next() {
        match c {
            b'\\' => match bytes.next() {
                Some(b @ (b'\\' | b'"' | b'$' | b'`')) => decoded.push(b),
                _ => return Err(ErrorKind::InvalidData.into()),
            },
            b'$' | b'"' | b'`' | 0..=31 => return Err(ErrorKind::InvalidData.into()),
            _ => decoded.push(c),
        }
    }
    path.push(OsStr::from_bytes(&decoded));
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xdg_key_mapping_and_conventional_fallbacks() -> io::Result<()> {
        let home = Path::new("/home/test");
        for (folder, key, name) in [
            (KnownFolder::Desktop, "DESKTOP", "Desktop"),
            (KnownFolder::Documents, "DOCUMENTS", "Documents"),
            (KnownFolder::Downloads, "DOWNLOAD", "Downloads"),
            (KnownFolder::Pictures, "PICTURES", "Pictures"),
            (KnownFolder::Music, "MUSIC", "Music"),
            (KnownFolder::Videos, "VIDEOS", "Videos"),
        ] {
            let conf = format!("# comment\n XDG_{key}_DIR = \"$HOME/Mes données\" \n");
            assert_eq!(
                resolve(folder, home, conf.as_bytes())?,
                home.join("Mes données")
            );
            assert_eq!(resolve(folder, home, b"")?, home.join(name));
        }
        Ok(())
    }

    #[test]
    fn absolute_native_bytes_escapes_and_disabled_entries() -> io::Result<()> {
        let home = Path::new("/home/test");
        let absolute = b"XDG_DOCUMENTS_DIR=\"/mnt/My \\$data/\xff\"\n";
        let path = resolve(KnownFolder::Documents, home, absolute)?;
        assert_eq!(path.as_os_str().as_bytes(), b"/mnt/My $data/\xff");
        let disabled = resolve(KnownFolder::Desktop, home, b"XDG_DESKTOP_DIR=\"$HOME/\"");
        assert!(matches!(disabled, Err(e) if e.kind() == ErrorKind::NotFound));
        Ok(())
    }

    #[test]
    fn reject_ambiguous_and_executable_config_syntax() {
        let home = Path::new("/home/test");
        for value in [
            "relative",
            "\"relative\"",
            "\"$HOME//tmp\"",
            "\"$HOME/$(test)\"",
            "\"/tmp/$OTHER\"",
            "\"/tmp/\0\"",
            "\"/tmp/\\q\"",
            "\"/tmp/a\"; whoami",
            "\"/tmp/a\"\nXDG_MUSIC_DIR=\"/b\"",
        ] {
            let data = format!("XDG_MUSIC_DIR={value}");
            assert!(resolve(KnownFolder::Music, home, data.as_bytes()).is_err());
        }
        assert!(read_bounded(&b"1234"[..], 3).is_err());
    }

    #[test]
    fn regular_config_is_pinned_and_magic_links_are_rejected() -> io::Result<()> {
        // Only the test executable's own isolated output directory is used.
        use std::io::Write;
        let path = env::current_exe()?.with_file_name(format!("xdg-test-{}", std::process::id()));
        let mut file = File::create_new(&path)?;
        let fixture = b"XDG_MUSIC_DIR=\"$HOME/Audio\"";
        let parent = path.parent().ok_or(ErrorKind::NotFound)?;
        let result = file
            .write_all(fixture)
            .and_then(|_| read_config(parent, &path));
        std::fs::remove_file(&path)?;
        assert_eq!(result?, fixture);
        assert!(read_config(Path::new("/"), Path::new("/proc/self/exe")).is_err());
        assert!(read_config(Path::new("/"), Path::new("/")).is_err());
        Ok(())
    }

    #[test]
    fn mount_root_opens_read_only_and_cannot_cross_into_proc() -> io::Result<()> {
        let root = Path::new("/");
        let flags = OFlags::RDONLY | OFlags::DIRECTORY;
        let handle = open_beneath(root, root, flags)?;
        assert_eq!(
            FileType::from_raw_mode(fstat(&handle)?.st_mode),
            FileType::Directory
        );
        assert!(open_beneath(root, Path::new("/proc"), flags).is_err());
        assert!(open_local_dir(Path::new("/proc/self")).is_err());
        assert!(open_local_dir(Path::new("/../")).is_err());
        assert!(open_local_dir(Path::new("//server/share")).is_err());
        // A CI container may itself be rooted on an untrusted filesystem.
        if Mounts::read()?.local(root) {
            let fd = open_local_dir(root)?;
            assert_eq!(
                FileType::from_raw_mode(fstat(&fd)?.st_mode),
                FileType::Directory
            );
        } else {
            assert!(open_local_dir(root).is_err());
        }
        Ok(())
    }
}

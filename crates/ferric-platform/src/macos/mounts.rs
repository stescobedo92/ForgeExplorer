//! Snapshot the mount table without contacting mounted servers. Keep blocked
//! mount points as boundaries, including those hidden behind APFS firmlinks.
use objc2_foundation::{NSComparisonResult, NSString};
use std::{
    ffi::{OsStr, OsString},
    io::{self, ErrorKind},
    os::unix::ffi::{OsStrExt, OsStringExt},
    path::{Component, Path, PathBuf},
};

const DATA: &str = "/System/Volumes/Data";
const MAX_MOUNTS: usize = 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Root,
    Data,
    Volume,
    Blocked,
}

struct Mount {
    path: PathBuf,
    kind: Kind,
    id: libc::fsid_t,
}

fn bytes<const N: usize>(field: &[libc::c_char; N]) -> io::Result<Vec<u8>> {
    let end = field
        .iter()
        .position(|&b| b == 0)
        .ok_or(ErrorKind::InvalidData)?;
    Ok(field[..end].iter().map(|&b| b as u8).collect())
}

fn classify(path: &Path, fs: &[u8], flags: u32) -> Kind {
    if flags & libc::MNT_LOCAL as u32 == 0
        || flags & libc::MNT_AUTOMOUNTED as u32 != 0
        || !matches!(
            fs,
            b"apfs" | b"hfs" | b"exfat" | b"msdos" | b"ntfs" | b"cd9660" | b"udf"
        )
    {
        return Kind::Blocked;
    }
    if path == Path::new("/") {
        return Kind::Root;
    }
    if path == Path::new(DATA) && fs == b"apfs" {
        return Kind::Data;
    }
    if flags & libc::MNT_DONTBROWSE as u32 == 0 && path.parent() == Some(Path::new("/Volumes")) {
        return Kind::Volume;
    }
    Kind::Blocked
}

impl Mount {
    fn parse(info: &libc::statfs) -> io::Result<Self> {
        let path = PathBuf::from(OsString::from_vec(bytes(&info.f_mntonname)?));
        if !valid_path(&path) {
            return Err(ErrorKind::InvalidData.into());
        }
        // /Users, /private and /Volumes can be backed by the hidden Data volume.
        // A nested mount may be reported by its physical name instead of its alias.
        let path = match path.strip_prefix(DATA) {
            Ok(suffix) if !suffix.as_os_str().is_empty() => Path::new("/").join(suffix),
            _ => path,
        };
        let kind = classify(&path, &bytes(&info.f_fstypename)?, info.f_flags);
        Ok(Self {
            path,
            kind,
            id: info.f_fsid,
        })
    }
}

fn valid_path(path: &Path) -> bool {
    let raw = path.as_os_str().as_bytes();
    raw == b"/"
        || (raw.starts_with(b"/")
            && !raw.contains(&0)
            && raw[1..]
                .split(|&b| b == b'/')
                .all(|s| !matches!(s, b"" | b"." | b"..")))
}

// Apply conservative, nonliteral comparisons to boundaries, never to the
// actual name returned to the caller or passed to openat.
pub(super) fn aliases(a: &OsStr, b: &OsStr) -> bool {
    if a.is_ascii() && b.is_ascii() {
        return a.eq_ignore_ascii_case(b);
    }
    match (a.to_str(), b.to_str()) {
        (Some(a), Some(b)) => {
            NSString::from_str(a).caseInsensitiveCompare(&NSString::from_str(b))
                == NSComparisonResult::Same
        }
        _ => true,
    }
}

pub(super) struct Mounts(Vec<Mount>);

impl Mounts {
    #[allow(unsafe_code)]
    pub(super) fn read() -> io::Result<Self> {
        Self::snapshot(|records| {
            let size = i32::try_from(size_of_val(records)).map_err(|_| ErrorKind::InvalidData)?;
            // SAFETY: writable aligned array of exactly size bytes. getfsstat
            // writes synchronously and retains no pointer. All fields are
            // initialized and both strings are read within their fixed arrays.
            let count = unsafe { libc::getfsstat(records.as_mut_ptr(), size, libc::MNT_NOWAIT) };
            usize::try_from(count).map_err(|_| io::Error::last_os_error())
        })
    }

    fn snapshot(mut get: impl FnMut(&mut [libc::statfs]) -> io::Result<usize>) -> io::Result<Self> {
        // Retry with more room on an exact fill. Never use a truncated table.
        let mut slots = 32;
        loop {
            let mut records = vec![libc::statfs::default(); slots];
            let count = get(&mut records)?;
            if count > MAX_MOUNTS {
                return Err(ErrorKind::InvalidData.into());
            }
            if count < slots {
                let mounts = records[..count]
                    .iter()
                    .map(Mount::parse)
                    .collect::<io::Result<Vec<_>>>()?;
                let result = Self(mounts);
                result.check(Path::new("/"))?;
                return Ok(result);
            }
            slots = (slots * 2).min(MAX_MOUNTS + 1);
        }
    }

    // A blocked mount or duplicate takes precedence over its containing drive.
    fn boundary(&self, path: &Path) -> Option<Kind> {
        let mut found = None;
        for mount in &self.0 {
            if aliases(mount.path.as_os_str(), path.as_os_str()) {
                if found.is_some() || mount.path != path {
                    return Some(Kind::Blocked);
                }
                found = Some(mount.kind);
            }
        }
        found
    }

    pub(super) fn check(&self, path: &Path) -> io::Result<()> {
        let denied = || io::Error::from(ErrorKind::PermissionDenied);
        if !valid_path(path) || self.boundary(Path::new("/")) != Some(Kind::Root) {
            return Err(denied());
        }
        let mut prefix = PathBuf::from("/");
        for component in path.components().skip(1) {
            let Component::Normal(name) = component else {
                return Err(denied());
            };
            let in_volumes = aliases(prefix.as_os_str(), OsStr::new("/Volumes"));
            prefix.push(name);
            if ["/System/Volumes", "/dev", "/home", "/net", "/Network"]
                .iter()
                .any(|p| aliases(prefix.as_os_str(), OsStr::new(p)))
            {
                return Err(denied());
            }
            match (self.boundary(&prefix), in_volumes) {
                (None, false) | (Some(Kind::Volume), true) => {}
                _ => return Err(denied()),
            }
        }
        Ok(())
    }

    /// After each open, match the mounted filesystem against the same
    /// snapshot used for the preflight, including the native volume ID.
    pub(super) fn verify(&self, info: &libc::statfs, prefix: &Path) -> io::Result<()> {
        let mount = Mount::parse(info)?;
        let mut records = self.0.iter().filter(|m| m.path == mount.path);
        let Some(record) = records.next() else {
            return Err(ErrorKind::PermissionDenied.into());
        };
        let external = prefix.starts_with("/Volumes") && prefix != Path::new("/Volumes");
        let allowed = match mount.kind {
            Kind::Root | Kind::Data => !external,
            Kind::Volume => external && prefix.starts_with(&mount.path),
            Kind::Blocked => false,
        };
        if !allowed
            || record.id != info.f_fsid
            || record.kind != mount.kind
            || records.next().is_some()
        {
            return Err(ErrorKind::PermissionDenied.into());
        }
        Ok(())
    }

    pub(super) fn drives(&self) -> Vec<PathBuf> {
        let mut drives: Vec<_> = self
            .0
            .iter()
            .filter(|m| matches!(m.kind, Kind::Root | Kind::Volume) && self.check(&m.path).is_ok())
            .map(|m| m.path.clone())
            .collect();
        drives.sort_unstable();
        drives
    }

    pub(super) fn child_mounts(&self, path: &Path) -> Vec<OsString> {
        self.0
            .iter()
            .filter(|m| {
                m.path
                    .parent()
                    .is_some_and(|p| aliases(p.as_os_str(), path.as_os_str()))
            })
            .filter_map(|m| m.path.file_name().map(OsStr::to_owned))
            .collect()
    }
}

#[cfg(test)]
mod tests;

//! Read-only, worker-owned directory cursors. Dropping the cursor closes every handle.
#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
use macos::{open_directory, pinned_metadata};
mod scan;
use ferric_core::{
    Entries, Entry, EntryKind, Location, Place, ReadError,
    directory::{Details, MetadataLevel},
};
use ferric_platform::{KnownFolder, known_folder, local_drives};
pub use scan::{Scan, Watch, scan};
use std::{
    io,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
    time::SystemTime,
};

fn failure(error: io::Error) -> ReadError {
    match error.kind() {
        io::ErrorKind::PermissionDenied => ReadError::Denied,
        io::ErrorKind::NotFound | io::ErrorKind::NotADirectory => ReadError::Missing,
        _ => ReadError::Unavailable,
    }
}

fn check(cancelled: &AtomicBool) -> Result<(), ReadError> {
    if cancelled.load(Ordering::Relaxed) {
        Err(ReadError::Cancelled)
    } else {
        Ok(())
    }
}

type Records = Box<dyn Iterator<Item = Result<(Entry, Option<Details>), ReadError>> + Send>;

fn names(records: Records) -> Entries {
    Box::new(records.map(|item| item.map(|(entry, _)| entry)))
}

/// Compatibility reader for callers requesting just native names and kinds.
pub fn list(location: &Location, cancelled: &AtomicBool) -> Result<Entries, ReadError> {
    open(location, MetadataLevel::Basic, cancelled).map(names)
}

/// Worker-only refresh hint for a local directory. Revalidate the location and
/// read its pinned modification time without enumerating any children. Cost
/// depends on the mount table and path depth, independent of directory size.
///
/// Compare for inequality. Equal timestamps can hide same-tick changes and
/// writes to existing files. Use [`Watch`] for full snapshot comparisons.
pub fn directory_stamp(
    location: &Location,
    cancelled: &AtomicBool,
) -> Result<SystemTime, ReadError> {
    let path = resolve_directory(location, cancelled)?;
    let info = pinned_metadata(&path, cancelled)?;
    check(cancelled)?;
    info.modified().map_err(failure)
}

#[cfg(all(test, any(windows, target_os = "linux", target_os = "macos")))]
fn directory(path: &Path, cancelled: &AtomicBool) -> Result<Entries, ReadError> {
    open_directory(path, MetadataLevel::Basic, cancelled).map(names)
}

#[cfg(any(windows, target_os = "linux"))]
fn details(info: &std::fs::Metadata, kind: EntryKind) -> Option<Details> {
    matches!(kind, EntryKind::File | EntryKind::Folder).then(|| Details {
        size: (kind == EntryKind::File).then_some(info.len()),
        modified: info.modified().ok(),
    })
}

fn open(
    location: &Location,
    level: MetadataLevel,
    cancelled: &AtomicBool,
) -> Result<Records, ReadError> {
    if location.drives() {
        check(cancelled)?;
        let drives = local_drives().map_err(failure)?;
        return Ok(Box::new(drives.into_iter().map(|path| {
            Ok((
                Entry {
                    name: path.into_os_string(),
                    kind: EntryKind::Drive,
                },
                None,
            ))
        })));
    }
    let path = resolve_directory(location, cancelled)?;
    open_directory(&path, level, cancelled)
}

/// Recheck drive membership on every visit and probe, including Back and
/// Reopen after a disk removal. The drive overview has no directory handle.
fn resolve_directory(location: &Location, cancelled: &AtomicBool) -> Result<PathBuf, ReadError> {
    check(cancelled)?;
    let mut path = if location.place() == Place::Computer {
        let root = location.drive().ok_or(ReadError::Unavailable)?;
        local_drives()
            .map_err(failure)?
            .into_iter()
            .find(|p| p == root)
            .ok_or(ReadError::Missing)?
    } else {
        let folder = match location.place() {
            Place::Desktop => KnownFolder::Desktop,
            Place::Documents => KnownFolder::Documents,
            Place::Downloads => KnownFolder::Downloads,
            Place::Music => KnownFolder::Music,
            Place::Pictures => KnownFolder::Pictures,
            Place::Videos => KnownFolder::Videos,
            _ => return Err(ReadError::Unavailable),
        };
        known_folder(folder).map_err(failure)?
    };
    check(cancelled)?;
    if let Some(relative) = location.relative() {
        path.push(relative);
    }
    Ok(path)
}

#[cfg(target_os = "linux")]
fn pin_directory(path: &Path, cancelled: &AtomicBool) -> Result<std::os::fd::OwnedFd, ReadError> {
    let fd = ferric_platform::open_local_dir(path).map_err(failure)?;
    check(cancelled)?;
    Ok(fd)
}

#[cfg(target_os = "linux")]
fn pinned_metadata(path: &Path, cancelled: &AtomicBool) -> Result<std::fs::Metadata, ReadError> {
    let fd = pin_directory(path, cancelled)?;
    std::fs::File::from(fd).metadata().map_err(failure)
}

#[cfg(target_os = "linux")]
fn open_directory(
    path: &Path,
    level: MetadataLevel,
    cancelled: &AtomicBool,
) -> Result<Records, ReadError> {
    use rustix::fs::{Dir, FileType, Mode, OFlags, ResolveFlags, openat2};
    use std::{ffi::OsStr, os::unix::ffi::OsStrExt};

    let fd = pin_directory(path, cancelled)?;
    let mut dir = Dir::read_from(&fd).map_err(|e| failure(e.into()))?;
    // Basic enumeration uses d_type whenever available. Details use a path-only
    // descriptor relative to the pinned directory, never the link target.
    Ok(Box::new(std::iter::from_fn(move || {
        loop {
            let entry = match dir.next()? {
                Ok(entry) => entry,
                Err(e) => return Some(Err(failure(e.into()))),
            };
            let name = entry.file_name();
            if matches!(name.to_bytes(), b"." | b"..") {
                continue;
            }
            let mut ty = entry.file_type();
            let info = if ty == FileType::Unknown || level == MetadataLevel::Details {
                openat2(
                    &fd,
                    name,
                    OFlags::PATH | OFlags::CLOEXEC | OFlags::NOFOLLOW,
                    Mode::empty(),
                    ResolveFlags::BENEATH | ResolveFlags::NO_SYMLINKS | ResolveFlags::NO_XDEV,
                )
                .ok()
                .and_then(|child| std::fs::File::from(child).metadata().ok())
            } else {
                None
            };
            if let Some(info) = &info {
                use std::os::unix::fs::MetadataExt;
                ty = FileType::from_raw_mode(info.mode());
            }
            let kind = match ty {
                FileType::Directory => EntryKind::Folder,
                FileType::RegularFile => EntryKind::File,
                FileType::Symlink => EntryKind::Link,
                _ => EntryKind::Other,
            };
            let extra = info
                .as_ref()
                .filter(|_| level == MetadataLevel::Details)
                .and_then(|info| details(info, kind));
            return Some(Ok((
                Entry {
                    name: OsStr::from_bytes(name.to_bytes()).to_owned(),
                    kind,
                },
                extra,
            )));
        }
    })))
}

#[cfg(windows)]
fn pin_directory(
    path: &Path,
    cancelled: &AtomicBool,
) -> Result<(Vec<std::fs::File>, std::fs::Metadata), ReadError> {
    use std::{
        fs::OpenOptions,
        os::windows::fs::{MetadataExt, OpenOptionsExt},
    };
    const FILE_LIST_DIRECTORY: u32 = 1;
    const FILE_READ_ATTRIBUTES: u32 = 0x80;
    const FILE_SHARE_READ: u32 = 1;
    const OPEN_REPARSE_POINT: u32 = 0x0020_0000;
    const BACKUP_SEMANTICS: u32 = 0x0200_0000;

    if !ferric_platform::is_local_path(path) {
        return Err(ReadError::Denied);
    }
    // Pin each directory from the drive root downward against write/delete
    // while walking. Never follow a junction, symlink or cloud placeholder.
    let mut handles = Vec::new();
    let mut prefix = PathBuf::new();
    let mut components = path.components().peekable();
    while let Some(component) = components.next() {
        prefix.push(component);
        if !prefix.has_root() {
            continue;
        }
        check(cancelled)?;
        let file = OpenOptions::new()
            .access_mode(FILE_READ_ATTRIBUTES | FILE_LIST_DIRECTORY)
            .share_mode(FILE_SHARE_READ)
            .custom_flags(OPEN_REPARSE_POINT | BACKUP_SEMANTICS)
            .open(&prefix)
            .map_err(failure)?;
        let info = file.metadata().map_err(failure)?;
        if !info.is_dir() || info.file_attributes() & REPARSE_POINT != 0 {
            return Err(ReadError::Denied);
        }
        handles.push(file);
        if components.peek().is_none() {
            return Ok((handles, info));
        }
    }
    Err(ReadError::Denied)
}

#[cfg(windows)]
const REPARSE_POINT: u32 = 0x400;

#[cfg(windows)]
fn pinned_metadata(path: &Path, cancelled: &AtomicBool) -> Result<std::fs::Metadata, ReadError> {
    // The leaf was already queried during reparse-point validation.
    pin_directory(path, cancelled).map(|(_, info)| info)
}

#[cfg(windows)]
fn open_directory(
    path: &Path,
    level: MetadataLevel,
    cancelled: &AtomicBool,
) -> Result<Records, ReadError> {
    use std::os::windows::fs::MetadataExt;

    let (handles, _) = pin_directory(path, cancelled)?;
    let items = std::fs::read_dir(path).map_err(failure)?;
    Ok(Box::new(items.map(move |item| {
        let _pins = &handles;
        let item = item.map_err(failure)?;
        // Windows supplies these attributes in the listing itself.
        let info = item.metadata().map_err(failure)?;
        let kind = if info.file_attributes() & REPARSE_POINT != 0 {
            EntryKind::Link
        } else if info.is_dir() {
            EntryKind::Folder
        } else if info.is_file() {
            EntryKind::File
        } else {
            EntryKind::Other
        };
        let extra = if level == MetadataLevel::Details {
            details(&info, kind)
        } else {
            None
        };
        Ok((
            Entry {
                name: item.file_name(),
                kind,
            },
            extra,
        ))
    })))
}

#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
fn pinned_metadata(_: &Path, _: &AtomicBool) -> Result<std::fs::Metadata, ReadError> {
    Err(ReadError::Unavailable)
}

#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
fn open_directory(_: &Path, _: MetadataLevel, _: &AtomicBool) -> Result<Records, ReadError> {
    Err(ReadError::Unavailable)
}

#[cfg(all(test, windows))]
mod windows_tests;

#[cfg(test)]
mod tests {
    use super::*;

    // Build a public Location one native component at a time without opening
    // or enumerating the real drive, home directory or any known folder.
    #[cfg(any(windows, target_os = "linux", target_os = "macos"))]
    pub(super) fn fixture_location(path: &Path) -> io::Result<Location> {
        let root = local_drives()?
            .into_iter()
            .filter(|p| path.starts_with(p))
            .max_by_key(|p| p.as_os_str().len())
            .ok_or_else(|| io::Error::other("expected local test drive"))?;
        let relative = path.strip_prefix(&root).map_err(io::Error::other)?;
        let mut at = Location::section(Place::Computer)
            .enter(&Entry {
                kind: EntryKind::Drive,
                name: root.into_os_string(),
            })
            .ok_or_else(|| io::Error::other("invalid test drive"))?;
        for part in relative {
            at = at
                .enter(&Entry {
                    kind: EntryKind::Folder,
                    name: part.to_owned(),
                })
                .ok_or_else(|| io::Error::other("invalid test component"))?;
        }
        Ok(at)
    }

    #[test]
    fn stamp_rejects_non_directories_and_checks_cancellation_first() {
        for place in [Place::Home, Place::Trash, Place::Network, Place::Computer] {
            let at = Location::section(place);
            assert_eq!(
                directory_stamp(&at, &AtomicBool::new(false)),
                Err(ReadError::Unavailable)
            );
        }
        for place in Place::NAVIGATION {
            assert_eq!(
                directory_stamp(&Location::section(place), &AtomicBool::new(true)),
                Err(ReadError::Cancelled)
            );
        }
    }

    #[test]
    fn scan_rejects_non_local_and_cancelled_locations_before_io() {
        for level in [MetadataLevel::Basic, MetadataLevel::Details] {
            for place in [Place::Home, Place::Trash, Place::Network] {
                assert!(matches!(
                    scan(&Location::section(place), level, &AtomicBool::new(false)),
                    Err(ReadError::Unavailable)
                ));
            }
            for place in [Place::Computer, Place::Documents] {
                assert!(matches!(
                    scan(&Location::section(place), level, &AtomicBool::new(true)),
                    Err(ReadError::Cancelled)
                ));
            }
        }
    }

    #[test]
    fn public_watcher_rejects_network_and_honors_cancellation() {
        let mut watch = Watch::new(Location::section(Place::Network));
        assert!(matches!(
            watch.poll(&AtomicBool::new(false)),
            Err(ReadError::Unavailable)
        ));
        assert!(matches!(
            watch.poll(&AtomicBool::new(true)),
            Err(ReadError::Cancelled)
        ));
    }

    #[test]
    fn os_errors_are_reduced_to_fixed_categories() {
        for (kind, category) in [
            (io::ErrorKind::PermissionDenied, ReadError::Denied),
            (io::ErrorKind::NotFound, ReadError::Missing),
            (io::ErrorKind::NotADirectory, ReadError::Missing),
            (io::ErrorKind::Other, ReadError::Unavailable),
        ] {
            assert_eq!(
                failure(io::Error::new(kind, "synthetic private path")),
                category
            );
        }
    }

    #[test]
    fn only_explicit_local_places_are_resolved() {
        for place in [Place::Home, Place::Trash, Place::Network] {
            assert!(matches!(
                list(&Location::section(place), &AtomicBool::new(false)),
                Err(ReadError::Unavailable)
            ));
        }
        for place in Place::NAVIGATION {
            assert!(matches!(
                list(&Location::section(place), &AtomicBool::new(true)),
                Err(ReadError::Cancelled)
            ));
        }
    }

    #[cfg(any(windows, target_os = "linux", target_os = "macos"))]
    #[test]
    fn real_directory_is_read_only_and_raw_names_round_trip() -> io::Result<()> {
        use std::fs;
        let root = std::env::current_exe()?
            .with_file_name(format!("ferric-dir-fixture-{}", std::process::id()));
        fs::create_dir(&root)?;
        let sub = root.join("图像");
        fs::create_dir(&sub)?;
        let file = root.join("test.txt");
        fs::write(&file, b"fixture")?;
        let active = AtomicBool::new(false);
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        {
            std::os::unix::fs::symlink(&sub, root.join("link"))?;
            assert!(directory(&root.join("link"), &active).is_err());
        }
        #[cfg(windows)]
        {
            let pinned = directory(&sub, &active).map_err(|_| io::Error::other("pin failed"))?;
            assert!(fs::rename(&root, root.with_extension("moved")).is_err());
            drop(pinned);
        }
        let rows = directory(&root, &active)
            .and_then(Iterator::collect::<Result<Vec<_>, _>>)
            .map_err(|_| io::Error::other("directory read failed"))?;
        assert!(
            rows.iter()
                .any(|e| e.kind == EntryKind::Folder && e.name == "图像")
        );
        assert!(
            rows.iter()
                .any(|e| e.kind == EntryKind::File && e.name == "test.txt")
        );
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        {
            assert!(
                rows.iter()
                    .any(|e| e.kind == EntryKind::Link && e.name == "link")
            );
            fs::remove_file(root.join("link"))?;
        }
        assert_eq!(fs::read(&file)?, b"fixture");
        fs::remove_file(file)?;
        fs::remove_dir(sub)?;
        fs::remove_dir(root)
    }
}

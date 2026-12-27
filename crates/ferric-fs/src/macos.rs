//! macOS directory reads. Native names and metadata stay relative to a
//! validated descriptor. Directory entries are never opened as files.
use super::{Details, Entry, EntryKind, MetadataLevel, Path, ReadError, Records, check, failure};
use ferric_platform::LocalDirectory;
use rustix::fs::{AtFlags, Dir, FileType, Stat, statat};
use std::{
    ffi::OsStr,
    os::unix::ffi::OsStrExt,
    sync::atomic::AtomicBool,
    time::{Duration, SystemTime},
};

fn pin_directory(path: &Path, cancel: &AtomicBool) -> Result<LocalDirectory, ReadError> {
    let dir = ferric_platform::open_local_dir(path).map_err(failure)?;
    check(cancel)?;
    Ok(dir)
}

pub(super) fn pinned_metadata(
    path: &Path,
    cancel: &AtomicBool,
) -> Result<std::fs::Metadata, ReadError> {
    let dir = pin_directory(path, cancel)?;
    std::fs::File::from(dir.into_fd())
        .metadata()
        .map_err(failure)
}

fn modified(seconds: i64, nanos: i64) -> Option<SystemTime> {
    if !(0..1_000_000_000).contains(&nanos) {
        return None;
    }
    let whole = Duration::from_secs(seconds.unsigned_abs());
    let time = if seconds < 0 {
        SystemTime::UNIX_EPOCH.checked_sub(whole)?
    } else {
        SystemTime::UNIX_EPOCH.checked_add(whole)?
    };
    time.checked_add(Duration::from_nanos(nanos as u64))
}

fn details(info: Stat, kind: EntryKind) -> Option<Details> {
    let size = match kind {
        EntryKind::File => u64::try_from(info.st_size).ok(),
        EntryKind::Folder => None,
        _ => return None,
    };
    Some(Details {
        size,
        modified: modified(info.st_mtime, info.st_mtime_nsec),
    })
}

pub(super) fn open_directory(
    path: &Path,
    level: MetadataLevel,
    cancel: &AtomicBool,
) -> Result<Records, ReadError> {
    let pin = pin_directory(path, cancel)?;
    let mut dir = Dir::read_from(&pin).map_err(|e| failure(e.into()))?;
    Ok(Box::new(std::iter::from_fn(move || {
        loop {
            let entry = match dir.next()? {
                Ok(entry) => entry,
                Err(e) => return Some(Err(failure(e.into()))),
            };
            let raw = entry.file_name();
            if matches!(raw.to_bytes(), b"." | b"..") {
                continue;
            }
            let name = OsStr::from_bytes(raw.to_bytes());
            let mut ty = entry.file_type();
            let info = if (ty == FileType::Unknown || level == MetadataLevel::Details)
                && !pin.is_mount(name)
            {
                statat(&pin, raw, AtFlags::SYMLINK_NOFOLLOW).ok()
            } else {
                None
            };
            if let Some(info) = &info {
                ty = FileType::from_raw_mode(info.st_mode);
            }
            let kind = match ty {
                FileType::Directory => EntryKind::Folder,
                FileType::RegularFile => EntryKind::File,
                FileType::Symlink => EntryKind::Link,
                _ => EntryKind::Other,
            };
            let extra = info
                .filter(|_| level == MetadataLevel::Details)
                .and_then(|info| details(info, kind));
            return Some(Ok((
                Entry {
                    name: name.to_owned(),
                    kind,
                },
                extra,
            )));
        }
    })))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pre_epoch_metadata_and_invalid_nanoseconds() {
        let epoch = SystemTime::UNIX_EPOCH;
        assert_eq!(
            modified(-1, 500_000_000),
            epoch.checked_sub(Duration::from_millis(500))
        );
        assert_eq!(modified(0, 0), Some(epoch));
        assert_eq!(modified(1, -1), None);
        assert_eq!(modified(1, 1_000_000_000), None);
    }
}

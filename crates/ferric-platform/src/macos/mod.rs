//! Local macOS folders and mount discovery. All calls run on a worker.
mod mounts;

use super::KnownFolder;
use mounts::{Mounts, aliases};
use rustix::fs::{AtFlags, FileType, Mode, OFlags, fstat, fstatfs, open, openat, statat};
use std::{
    ffi::{OsStr, OsString},
    io::{self, ErrorKind},
    os::fd::{AsFd, BorrowedFd, OwnedFd},
    path::{Path, PathBuf},
};

// Darwin sys/stat.h. Refuse to open dataless directories (e.g. cloud
// placeholders). Reading names never opens the listed files.
const SF_DATALESS: u32 = 0x4000_0000;

pub fn local_drives() -> io::Result<Vec<PathBuf>> {
    Ok(Mounts::read()?.drives())
}

/// Tests mount policy only. Callers must still use a pinned directory.
pub fn is_local_path(path: &Path) -> bool {
    Mounts::read().and_then(|table| table.check(path)).is_ok()
}

pub fn known_folder(folder: KnownFolder) -> io::Result<PathBuf> {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .ok_or(ErrorKind::NotFound)?;
    let leaf = match folder {
        KnownFolder::Desktop => "Desktop",
        KnownFolder::Downloads => "Downloads",
        KnownFolder::Documents => "Documents",
        KnownFolder::Pictures => "Pictures",
        KnownFolder::Music => "Music",
        KnownFolder::Videos => "Movies",
    };
    let path = home.join(leaf);
    Mounts::read()?.check(&path)?;
    Ok(path)
}

/// A pinned directory and the child names where a metadata lookup could
/// cross a mount point. Keep this snapshot only for the life of one cursor.
pub struct LocalDirectory {
    fd: OwnedFd,
    boundaries: Vec<OsString>,
}

impl AsFd for LocalDirectory {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.fd.as_fd()
    }
}

impl LocalDirectory {
    pub fn into_fd(self) -> OwnedFd {
        self.fd
    }

    pub fn is_mount(&self, name: &OsStr) -> bool {
        self.boundaries
            .iter()
            .any(|boundary| aliases(boundary, name))
    }
}

/// Walk one component at a time, relative to the previous descriptor.
/// A stable mount namespace is required while taking and using the snapshot.
pub fn open_local_dir(path: &Path) -> io::Result<LocalDirectory> {
    let mounts = Mounts::read()?;
    mounts.check(path)?;
    let flags = OFlags::RDONLY | OFlags::CLOEXEC | OFlags::DIRECTORY | OFlags::NOFOLLOW_ANY;
    let mut fd = open("/", flags, Mode::empty())?;
    let mut prefix = PathBuf::from("/");
    mounts.verify(&fstatfs(&fd)?, &prefix)?;
    for part in path.components().skip(1) {
        let name = part.as_os_str();
        let before = statat(&fd, name, AtFlags::SYMLINK_NOFOLLOW)?;
        let ty = FileType::from_raw_mode(before.st_mode);
        if ty == FileType::Symlink || before.st_flags & SF_DATALESS != 0 {
            return Err(ErrorKind::PermissionDenied.into());
        }
        if ty != FileType::Directory {
            return Err(ErrorKind::NotADirectory.into());
        }
        let next = openat(&fd, name, flags, Mode::empty())?;
        let after = fstat(&next)?;
        if before.st_dev != after.st_dev
            || before.st_ino != after.st_ino
            || after.st_flags & SF_DATALESS != 0
        {
            return Err(ErrorKind::PermissionDenied.into());
        }
        prefix.push(name);
        mounts.verify(&fstatfs(&next)?, &prefix)?;
        fd = next;
    }
    Ok(LocalDirectory {
        fd,
        boundaries: mounts.child_mounts(path),
    })
}

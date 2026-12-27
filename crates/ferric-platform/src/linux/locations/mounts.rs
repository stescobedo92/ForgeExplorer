//! The kernel mount table supplies both names and filesystem types without
//! opening any mount point. An inaccessible or ambiguous table fails closed.

use super::read_bounded;
use std::{
    collections::BTreeSet,
    ffi::OsString,
    fs::File,
    io::{self, ErrorKind},
    os::unix::ffi::{OsStrExt, OsStringExt},
    path::{Path, PathBuf},
};

#[derive(Default)]
pub(super) struct Mounts {
    blocked: BTreeSet<PathBuf>,
    local_roots: BTreeSet<PathBuf>,
    candidates: BTreeSet<PathBuf>,
}

impl Mounts {
    pub(super) fn read() -> io::Result<Self> {
        let data = read_bounded(File::open("/proc/self/mountinfo")?, 4 * 1024 * 1024)?;
        Self::parse(&data)
    }

    fn parse(data: &[u8]) -> io::Result<Self> {
        let mut mounts = Self::default();
        let mut root = false;
        for (i, line) in data
            .split(|&b| b == b'\n')
            .filter(|v| !v.is_empty())
            .enumerate()
        {
            if i >= 16_384 {
                return Err(ErrorKind::InvalidData.into());
            }
            // mountinfo(5) field 5 is the mount point. Optional fields end at "-".
            let mut fields = line.split(|&b| b == b' ');
            let point = unescape(fields.nth(4).ok_or(ErrorKind::InvalidData)?)?;
            fields.find(|v| *v == b"-").ok_or(ErrorKind::InvalidData)?;
            let fs = fields.next().ok_or(ErrorKind::InvalidData)?;
            let is_root = point == Path::new("/");
            root |= is_root;
            let disk = matches!(
                fs,
                b"ext2"
                    | b"ext3"
                    | b"ext4"
                    | b"btrfs"
                    | b"xfs"
                    | b"f2fs"
                    | b"exfat"
                    | b"vfat"
                    | b"msdos"
                    | b"ntfs"
                    | b"ntfs3"
                    | b"zfs"
                    | b"udf"
                    | b"iso9660"
            );
            // Keep virtual local directories usable without showing them as disks.
            // In particular, never enter autofs, FUSE, 9p or an unknown network FS.
            if !disk && !matches!(fs, b"tmpfs" | b"ramfs") {
                mounts.blocked.insert(point);
                continue;
            }
            mounts.local_roots.insert(point.clone());
            if is_root
                || (disk
                    && ["/media", "/run/media", "/mnt"]
                        .iter()
                        .any(|p| point.starts_with(p)))
            {
                mounts.candidates.insert(point);
            }
        }
        if !root {
            return Err(ErrorKind::InvalidData.into());
        }
        Ok(mounts)
    }

    pub(super) fn local(&self, path: &Path) -> bool {
        let raw = path.as_os_str().as_bytes();
        path.is_absolute()
            && raw.len() < 4096
            && !raw.contains(&0)
            && !raw.windows(2).any(|s| s == b"//")
            && !raw.split(|&b| b == b'/').any(|v| matches!(v, b"." | b".."))
            && !path.ancestors().any(|p| self.blocked.contains(p))
    }

    pub(super) fn drives(&self) -> Vec<PathBuf> {
        self.candidates
            .iter()
            .filter(|p| self.local(p))
            .cloned()
            .collect()
    }

    pub(super) fn anchor(&self, path: &Path) -> io::Result<&Path> {
        if self.local(path)
            && let Some(root) = path.ancestors().find_map(|p| self.local_roots.get(p))
        {
            return Ok(root);
        }
        Err(ErrorKind::PermissionDenied.into())
    }
}

fn unescape(value: &[u8]) -> io::Result<PathBuf> {
    if !value.starts_with(b"/") {
        return Err(ErrorKind::InvalidData.into());
    }
    let mut path = Vec::with_capacity(value.len());
    let mut bytes = value.iter().copied();
    while let Some(c) = bytes.next() {
        path.push(if c == b'\\' {
            match (bytes.next(), bytes.next(), bytes.next()) {
                (Some(b'0'), Some(b'4'), Some(b'0')) => b' ',
                (Some(b'0'), Some(b'1'), Some(b'1')) => b'\t',
                (Some(b'0'), Some(b'1'), Some(b'2')) => b'\n',
                (Some(b'1'), Some(b'3'), Some(b'4')) => b'\\',
                _ => return Err(ErrorKind::InvalidData.into()),
            }
        } else {
            c
        });
    }
    Ok(OsString::from_vec(path).into())
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROOT: &[u8] = b"1 0 8:1 / / rw shared:1 - ext4 /dev/sda1 rw\n";

    #[test]
    fn mount_snapshot_lists_local_user_disks_once_and_preserves_native_names() -> io::Result<()> {
        let extra = b"2 1 8:2 / /run/media/Jos\\040Disk rw - vfat /dev/sda2 rw\n\
            3 1 8:2 / /run/media/Jos\\040Disk rw - vfat /dev/sda2 rw\n\
            4 1 8:3 / /media/Public rw - xfs /dev/sda3 rw\n\
            5 1 8:4 / /mnt/My\\134Files rw shared:4 master:3 - exfat /dev/sda4 rw\n\
            6 1 8:5 / /boot/efi rw - vfat /dev/sda5 rw\n\
            7 1 0:20 / /run rw - tmpfs tmpfs rw\n\
            8 1 0:21 / /media/cache rw - ramfs none rw\n";
        let table = Mounts::parse(&[ROOT, extra].concat())?;
        assert_eq!(
            table.drives(),
            [
                "/",
                "/media/Public",
                "/mnt/My\\Files",
                "/run/media/Jos Disk"
            ]
            .map(PathBuf::from)
        );
        assert!(table.local(Path::new("/run/data")));
        assert_eq!(table.anchor(Path::new("/run/data"))?, Path::new("/run"));
        assert_eq!(
            unescape(b"/\xff\\011a\\012b")?.as_os_str().as_bytes(),
            b"/\xff\ta\nb"
        );
        Ok(())
    }

    #[test]
    fn denied_mount_or_parent_wins_even_over_a_local_alias() -> io::Result<()> {
        for fs in [
            "cifs",
            "smb3",
            "autofs",
            "fuse.sshfs",
            "nfs4",
            "9p",
            "proc",
            "unknown",
        ] {
            let rows = format!(
                "2 1 8:2 / /mnt/share rw - {fs} source rw\n\
                3 2 8:3 / /mnt/share/child rw - ext4 /dev/sda3 rw\n\
                4 2 8:4 / /mnt/share rw - xfs /dev/sda4 rw\n"
            );
            let mounts = Mounts::parse(&[ROOT, rows.as_bytes()].concat())?;
            assert_eq!(mounts.drives(), [PathBuf::from("/")]);
            assert!(!mounts.local(Path::new("/mnt/share/child/test")));
            assert!(mounts.anchor(Path::new("/mnt/share/child/test")).is_err());
            assert!(mounts.local(Path::new("/mnt/shareholder")));
        }
        let network = Mounts::parse(b"1 0 7:1 / / rw - nfs root ro\n")?;
        assert!(network.drives().is_empty());
        assert!(!network.local(Path::new("/home/test")));
        Ok(())
    }

    #[test]
    fn malformed_mount_tables_and_ambiguous_paths_fail_closed() -> io::Result<()> {
        let mounts = Mounts::parse(ROOT)?;
        for path in [
            "relative",
            "//host/share",
            "/path/..",
            "/path/./file",
            "/a//b",
            "/a\0b",
        ] {
            assert!(!mounts.local(Path::new(path)));
        }
        for data in [
            "",
            "1 2 3",
            "1 0 8:1 / /a rw - ext4 root rw",
            "1 0 8:1 / / rw ext4",
            "1 0 8:1 / /\\123 rw - ext4 root rw",
        ] {
            assert!(Mounts::parse(data.as_bytes()).is_err());
        }
        assert!(Mounts::parse(&ROOT.repeat(16_385)).is_err());
        Ok(())
    }
}

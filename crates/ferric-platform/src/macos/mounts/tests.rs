use super::*;

const LOCAL: u32 = libc::MNT_LOCAL as u32;
const HIDDEN: u32 = libc::MNT_DONTBROWSE as u32;
const AUTO: u32 = libc::MNT_AUTOMOUNTED as u32;

fn record(path: &str, fs: &str, flags: u32) -> libc::statfs {
    let mut stats = libc::statfs::default();
    for (dest, source) in stats.f_mntonname.iter_mut().zip(path.bytes()) {
        *dest = source as libc::c_char;
    }
    for (dest, source) in stats.f_fstypename.iter_mut().zip(fs.bytes()) {
        *dest = source as libc::c_char;
    }
    stats.f_flags = flags;
    stats
}

fn sample() -> io::Result<Mounts> {
    let rows = [
        record("/", "apfs", LOCAL | libc::MNT_RDONLY as u32),
        record(DATA, "apfs", LOCAL | HIDDEN),
        record("/System/Volumes/Data/home", "autofs", AUTO),
        record("/System/Volumes/Data/Users/guest/shared", "smbfs", 0),
        record("/Volumes/Backup", "exfat", LOCAL),
        record("/Volumes/Backup/Café", "nfs", 0),
        record("/Volumes/Server", "smbfs", 0),
        record("/Volumes/Private", "apfs", LOCAL | HIDDEN),
        record("/Volumes/Pseudo", "devfs", LOCAL),
        record("/Volumes/Virtual", "apfs", LOCAL | AUTO),
        record("/System/Volumes/Data/Volumes/External Disk", "hfs", LOCAL),
        record("/Users/guest/mount", "apfs", LOCAL),
    ];
    Mounts::snapshot(|dest| {
        dest[..rows.len()].copy_from_slice(&rows);
        Ok(rows.len())
    })
}

#[test]
fn startup_drive_and_browsable_local_volumes_only() -> io::Result<()> {
    let mounts = sample()?;
    assert_eq!(
        mounts.drives(),
        ["/", "/Volumes/Backup", "/Volumes/External Disk"].map(PathBuf::from)
    );
    for path in [
        "/Users/runner/work",
        "/private/var/folders",
        "/Volumes/Backup/Plant",
        "/Volumes/External Disk",
    ] {
        mounts.check(Path::new(path))?;
    }
    let mounted = record("/Volumes/Backup", "exfat", LOCAL);
    mounts.verify(&mounted, Path::new("/Volumes/Backup/Plant"))?;
    mounts.verify(
        &record(DATA, "apfs", LOCAL | HIDDEN),
        Path::new("/Users/runner"),
    )?;
    assert!(
        mounts
            .verify(&mounted, Path::new("/Volumes/Another"))
            .is_err()
    );
    assert!(
        mounts
            .verify(&record("/", "apfs", LOCAL), Path::new("/Volumes/Backup"))
            .is_err()
    );
    assert!(
        mounts
            .verify(
                &record("/Volumes/Backup", "smbfs", 0),
                Path::new("/Volumes/Backup")
            )
            .is_err()
    );
    Ok(())
}

#[test]
fn aliases_nested_overlays_and_malformed_paths_are_rejected() -> io::Result<()> {
    let mounts = sample()?;
    for path in [
        "",
        "relative",
        "//host/share",
        "/../etc",
        "/./",
        "/Users//x",
        "/bad\0name",
        "/Volumes/Server",
        "/Volumes/Pseudo",
        "/Volumes/Virtual",
        "/Volumes/Private",
        "/volumes/server/data",
        "/Volumes/Gone",
        "/System/Volumes/Data/Users",
        "/Users/GUEST/SHARED",
        "/home",
        "/dev/fd/0",
        "/Network/Servers",
        "/Volumes/Backup/Cafe\u{301}/doc",
        "/Users/guest/mount",
    ] {
        assert!(mounts.check(Path::new(path)).is_err(), "accepted {path}");
    }
    let children = mounts.child_mounts(Path::new("/Users/guest"));
    assert!(children.iter().any(|name| name == "shared"));
    assert!(aliases(OsStr::new("Café"), OsStr::new("CAFE\u{301}")));
    Ok(())
}

#[test]
fn duplicate_and_incomplete_tables_fail_closed() -> io::Result<()> {
    let mut mounts = sample()?;
    mounts
        .0
        .push(Mount::parse(&record("/Volumes/Backup", "smbfs", 0))?);
    assert!(mounts.check(Path::new("/Volumes/Backup")).is_err());
    assert!(!mounts.drives().contains(&PathBuf::from("/Volumes/Backup")));
    let mut bad = record("/", "apfs", LOCAL);
    bad.f_mntonname.fill(1);
    assert!(Mount::parse(&bad).is_err());
    assert!(Mounts::snapshot(|_| Ok(0)).is_err());
    assert!(Mounts::snapshot(|out| Ok(out.len())).is_err());
    let mut calls = 0;
    Mounts::snapshot(|out| {
        calls += 1;
        if calls == 1 {
            return Ok(out.len());
        }
        out[0] = record("/", "apfs", LOCAL);
        Ok(1)
    })?;
    assert_eq!(calls, 2);
    Ok(())
}

#[test]
fn replacing_a_volume_at_the_same_path_invalidates_the_snapshot() -> io::Result<()> {
    let root = std::fs::File::open("/")?;
    let mut info = rustix::fs::fstatfs(&root)?;
    let mounts = Mounts::read()?;
    mounts.verify(&info, Path::new("/"))?;
    // The same mount point and flags with a different filesystem identity.
    assert!(info.f_fsid != libc::fsid_t::default());
    info.f_fsid = libc::fsid_t::default();
    assert!(mounts.verify(&info, Path::new("/")).is_err());
    Ok(())
}

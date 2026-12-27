//! Exercise the public macOS reader with a private HOME in a fresh process.
#![cfg(target_os = "macos")]

use ferric_core::{
    Entry, EntryKind, Location, Place, ReadError, Tabs,
    directory::{MetadataLevel, Page},
};
use ferric_fs::{Watch, directory_stamp, list, scan};
use std::{
    env, fs,
    hash::{BuildHasher, RandomState},
    io::{self, Write},
    os::unix::fs::{DirBuilderExt, symlink},
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::AtomicBool,
    thread,
};

const CHILD: &str = "FERRIC_MAC_NAVIGATION_CHILD";
const FOLDERS: [(Place, &str); 6] = [
    (Place::Desktop, "Desktop"),
    (Place::Downloads, "Downloads"),
    (Place::Documents, "Documents"),
    (Place::Pictures, "Pictures"),
    (Place::Music, "Music"),
    (Place::Videos, "Movies"),
];
const NESTED: &str = "資料 2";
const FILE: &str = "--$(inert) & notes.txt";
const SENTINEL: &[u8] = b"local fixture";

// The parent owns a fresh directory in a trusted local checkout. Remove only
// the known fixture names, including after a failed assertion in the child.
struct Home(PathBuf);

impl Home {
    fn create(root: PathBuf) -> io::Result<Self> {
        fs::DirBuilder::new().mode(0o700).create(&root)?;
        let home = Self(root);
        for (_, name) in FOLDERS {
            let dir = home.0.join(name);
            fs::create_dir(&dir)?;
            fs::File::create_new(dir.join(format!("{name}.txt")))?;
        }
        let nested = home.0.join("Documents").join(NESTED);
        fs::create_dir(&nested)?;
        fs::File::create_new(nested.join(FILE))?.write_all(SENTINEL)?;
        symlink("../Documents", home.0.join("Downloads/alias"))?;
        symlink(
            Path::new("../Documents").join(NESTED).join(FILE),
            home.0.join("Downloads/file-link"),
        )?;
        Ok(home)
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        for file in ["Downloads/alias", "Downloads/file-link", "Music/added"] {
            let _ = fs::remove_file(self.0.join(file));
        }
        let nested = self.0.join("Documents").join(NESTED);
        let _ = fs::remove_file(nested.join(FILE));
        let _ = fs::remove_dir(nested);
        for (_, name) in FOLDERS {
            let dir = self.0.join(name);
            let _ = fs::remove_file(dir.join(format!("{name}.txt")));
            let _ = fs::remove_dir(dir);
        }
        let _ = fs::remove_dir(&self.0);
    }
}

fn page(location: &Location, level: MetadataLevel) -> Result<Page, ReadError> {
    let active = AtomicBool::new(false);
    let mut cursor = scan(location, level, &active)?;
    let rows = cursor.next_page(&active)?.ok_or(ReadError::Missing)?;
    assert!(cursor.next_page(&active)?.is_none());
    Ok(rows)
}

fn enter(at: &Location, name: &Path, kind: EntryKind) -> Result<Location, ReadError> {
    at.enter(&Entry {
        name: name.as_os_str().to_owned(),
        kind,
    })
    .ok_or(ReadError::Missing)
}

fn shortcuts_and_history() -> Result<Location, ReadError> {
    let active = AtomicBool::new(false);
    for (place, name) in FOLDERS {
        let at = Location::section(place);
        let entries = list(&at, &active)?.collect::<Result<Vec<_>, _>>()?;
        let marker = format!("{name}.txt");
        let file = entries
            .iter()
            .find(|e| e.name == marker.as_str())
            .ok_or(ReadError::Missing)?;
        assert_eq!(file.kind, EntryKind::File);
        assert!(at.enter(file).is_none());
    }
    let mut tabs = Tabs::default();
    tabs.current_mut().visit(Place::Documents);
    let docs = tabs.current().location().clone();
    let rows = page(&docs, MetadataLevel::Basic)?;
    let folder = (0..rows.len())
        .filter_map(|i| rows.get(i))
        .find(|row| row.name == NESTED)
        .ok_or(ReadError::Missing)?;
    assert_eq!(folder.kind, EntryKind::Folder);
    assert!(folder.details.is_none());
    let nested = folder.enter(&docs).ok_or(ReadError::Missing)?;
    tabs.current_mut().navigate(nested.clone());
    tabs.open(Place::Music);
    assert!(!tabs.current().can_go_back());
    tabs.select(0);
    tabs.current_mut().back();
    assert_eq!(tabs.current().location(), &docs);
    tabs.current_mut().forward();
    assert_eq!(tabs.current().location(), &nested);
    let up = tabs.current().location().up();
    tabs.current_mut().navigate(up);
    assert_eq!(tabs.current().location(), &docs);
    tabs.current_mut().back();
    assert_eq!(tabs.current().location(), &nested);
    Ok(nested)
}

fn via_disk(path: &Path) -> Result<Location, ReadError> {
    let computer = Location::section(Place::Computer);
    let active = AtomicBool::new(false);
    assert_eq!(
        directory_stamp(&computer, &active),
        Err(ReadError::Unavailable)
    );
    let disks = list(&computer, &active)?.collect::<Result<Vec<_>, _>>()?;
    let root = Path::new("/");
    for entry in &disks {
        assert_eq!(entry.kind, EntryKind::Drive);
        let disk = Path::new(&entry.name);
        assert!(disk == root || disk.parent() == Some(Path::new("/Volumes")));
    }
    let disk = disks
        .iter()
        .find(|e| e.name == "/")
        .ok_or(ReadError::Missing)?;
    let mut at = computer.enter(disk).ok_or(ReadError::Missing)?;
    assert_eq!(at.up(), computer);
    directory_stamp(&at, &active)?;
    // Descend using native components of the known fixture path. Never list
    // real ancestors, the root directory or the contents of other volumes.
    for component in path.strip_prefix(root).map_err(|_| ReadError::Denied)? {
        at = enter(&at, Path::new(component), EntryKind::Folder)?;
    }
    let fake = enter(&computer, path, EntryKind::Drive)?;
    assert!(matches!(list(&fake, &active), Err(ReadError::Missing)));
    assert_eq!(directory_stamp(&fake, &active), Err(ReadError::Missing));
    Ok(at)
}

fn links_stay_inert() -> Result<(), ReadError> {
    let downloads = Location::section(Place::Downloads);
    let rows = page(&downloads, MetadataLevel::Details)?;
    for name in ["alias", "file-link"] {
        let link = (0..rows.len())
            .filter_map(|i| rows.get(i))
            .find(|row| row.name == name)
            .ok_or(ReadError::Missing)?;
        assert_eq!(link.kind, EntryKind::Link);
        assert!(link.details.is_none() && link.enter(&downloads).is_none());
    }
    // Stale history can still record a folder that is now a link.
    let alias = enter(&downloads, Path::new("alias"), EntryKind::Folder)?;
    let child = enter(&alias, Path::new(NESTED), EntryKind::Folder)?;
    let active = AtomicBool::new(false);
    for path in [&alias, &child] {
        assert!(list(path, &active).is_err());
        assert!(scan(path, MetadataLevel::Details, &active).is_err());
        assert!(directory_stamp(path, &active).is_err());
    }
    Ok(())
}

fn observation_and_cancellation() -> Result<(), ReadError> {
    let active = AtomicBool::new(false);
    let stopped = AtomicBool::new(true);
    let music = Location::section(Place::Music);
    let mut watch = Watch::new(music.clone());
    let before = watch.poll(&active)?.ok_or(ReadError::Missing)?;
    assert_eq!(before.len(), 1);
    fs::File::create_new("Music/added").map_err(|_| ReadError::Unavailable)?;
    thread::sleep(Watch::INTERVAL);
    assert!(watch.poll(&active)?.is_none());
    thread::sleep(Watch::INTERVAL);
    let after = watch.poll(&active)?.ok_or(ReadError::Missing)?;
    assert_eq!(after.len(), 2);
    assert!((0..after.len()).any(|i| after.get(i).is_some_and(|r| r.name == "added")));
    assert!(matches!(watch.poll(&stopped), Err(ReadError::Cancelled)));
    let mut pending = scan(&music, MetadataLevel::Details, &active)?;
    assert!(matches!(
        pending.next_page(&stopped),
        Err(ReadError::Cancelled)
    ));
    assert!(pending.next_page(&active)?.is_none());
    assert_eq!(directory_stamp(&music, &stopped), Err(ReadError::Cancelled));
    Ok(())
}

fn exercise(home: &Path) -> Result<(), ReadError> {
    let path = home.join("Documents").join(NESTED);
    let shortcut = shortcuts_and_history()?;
    println!("verified shortcuts and history");
    let disk = via_disk(&path)?;
    println!("verified drive navigation");
    for at in [shortcut, disk] {
        let rows = page(&at, MetadataLevel::Details)?;
        assert_eq!(rows.len(), 1);
        let file = rows.get(0).ok_or(ReadError::Missing)?;
        assert!(file.name == FILE && file.kind == EntryKind::File);
        assert!(file.enter(&at).is_none());
        let info = file.details.ok_or(ReadError::Missing)?;
        assert_eq!(info.size, Some(SENTINEL.len() as u64));
        assert!(info.modified.is_some());
    }
    println!("verified file metadata");
    links_stay_inert()?;
    println!("verified link rejection");
    observation_and_cancellation()?;
    assert!(fs::read(path.join(FILE)).is_ok_and(|data| data == SENTINEL));
    println!("verified watch and cancellation");
    Ok(())
}

#[test]
fn macos_navigation() -> io::Result<()> {
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).canonicalize()?;
    if let Some(value) = env::var_os(CHILD) {
        let token = value.to_str().ok_or(io::ErrorKind::InvalidInput)?;
        assert!(token.len() == 16 && token.bytes().all(|b| b.is_ascii_hexdigit()));
        let expected = base.join(format!("mac-nav-{token}"));
        assert!(env::current_dir()? == expected);
        assert!(env::var_os("HOME").as_deref() == Some(expected.as_os_str()));
        exercise(&expected).map_err(|_| io::Error::other("Navigation failed"))?;
        return Ok(());
    }
    let token = format!("{:016x}", RandomState::new().hash_one("mac-nav"));
    let home = Home::create(base.join(format!("mac-nav-{token}")))?;
    let result = Command::new(env::current_exe()?)
        .args(["--exact", "macos_navigation", "--nocapture"])
        .current_dir(&home.0)
        .env_clear()
        .env(CHILD, token)
        .env("HOME", &home.0)
        .env("CFFIXED_USER_HOME", &home.0)
        .env("TMPDIR", &home.0)
        .output()?;
    // A filter matching zero tests can also exit successfully. Report only
    // fixed stage names, never child diagnostics, paths or actual volume names.
    let stdout = String::from_utf8_lossy(&result.stdout);
    for stage in [
        "shortcuts and history",
        "drive navigation",
        "file metadata",
        "link rejection",
        "watch and cancellation",
    ] {
        assert!(
            stdout.contains(&format!("verified {stage}")),
            "Failed {stage}"
        );
    }
    assert!(result.status.success());
    let root = home.0.clone();
    drop(home);
    assert!(fs::symlink_metadata(root).is_err_and(|e| e.kind() == io::ErrorKind::NotFound));
    Ok(())
}

// The hosted runner creates its own read-only image and runs this same test
// before and after detach. Never accept an arbitrary volume path.
#[test]
#[ignore = "run through tests/volume_macos.py on a disposable macOS runner"]
fn mounted_volume() -> Result<(), ReadError> {
    let token = env::var("FERRIC_VOLUME_TOKEN").map_err(|_| ReadError::Missing)?;
    assert!(token.len() == 16 && token.bytes().all(|b| b.is_ascii_hexdigit()));
    let path = PathBuf::from(format!("/Volumes/Ferric-{token}"));
    let computer = Location::section(Place::Computer);
    let active = AtomicBool::new(false);
    let disks = list(&computer, &active)?.collect::<Result<Vec<_>, _>>()?;
    let volume = disks.iter().find(|e| e.name == path);
    let stale = enter(&computer, &path, EntryKind::Drive)?;
    match env::var("FERRIC_VOLUME_STATE").as_deref() {
        Ok("mounted") => {
            let drive = computer
                .enter(volume.ok_or(ReadError::Missing)?)
                .ok_or(ReadError::Missing)?;
            assert!(drive == stale && drive.up() == computer);
            let entries = list(&drive, &active)?.collect::<Result<Vec<_>, _>>()?;
            let (folder_index, folder) = entries
                .iter()
                .enumerate()
                .find(|(_, e)| e.name == "Test Folder")
                .ok_or(ReadError::Missing)?;
            let inside = drive.enter(folder).ok_or(ReadError::Missing)?;
            assert!(inside.up() == drive);
            directory_stamp(&inside, &active)?;
            let rows = page(&inside, MetadataLevel::Details)?;
            let file = (0..rows.len())
                .filter_map(|i| rows.get(i))
                .find(|e| e.name == "notes.txt")
                .ok_or(ReadError::Missing)?;
            assert!(file.kind == EntryKind::File && file.enter(&inside).is_none());
            assert_eq!(file.details.and_then(|d| d.size), Some(token.len() as u64));
            // No other labels may appear in the hosted picker screenshots.
            // Forward only the two tested row indexes to the native driver.
            if disks.len() == 2
                && disks[0].name == "/"
                && disks[1].name == path
                && folder_index < 10
                && rows.len() == 1
            {
                println!("\nprivate picker 1 {folder_index}");
            }
        }
        Ok("detached") => {
            assert!(volume.is_none());
            let folder = enter(&stale, Path::new("Test Folder"), EntryKind::Folder)?;
            for at in [&stale, &folder] {
                assert!(matches!(list(at, &active), Err(ReadError::Missing)));
                assert_eq!(directory_stamp(at, &active), Err(ReadError::Missing));
            }
        }
        _ => return Err(ReadError::Unavailable),
    }
    println!("verified test volume");
    Ok(())
}

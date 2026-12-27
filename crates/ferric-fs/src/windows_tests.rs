//! Private Windows fixtures. Never enumerate a real drive or known folder.
use super::*;
use ferric_core::Tab;
use std::{fs, os::windows::fs::MetadataExt};

// The history test owns fresh, empty directories beneath the test binary. Remove only
// the names we created, non-recursively, including on a failed assertion.
fn fixture(label: &str, test: impl FnOnce(&Path, &Path) -> io::Result<()>) -> io::Result<()> {
    let root =
        std::env::current_exe()?.with_file_name(format!("ferric-{label}-{}", std::process::id()));
    if !ferric_platform::is_local_path(&root) {
        return Err(io::Error::other(
            "A local test output directory is required",
        ));
    }
    fs::create_dir(&root)?;
    let child = root.join("child");
    let result =
        fs::create_dir(&child).and_then(|()| test(&root, &child).and(fs::remove_dir(&child)));
    result.and(fs::remove_dir(root))
}

#[test]
fn both_metadata_levels_deny_relative_paths_and_stream_names() {
    let flag = AtomicBool::new(false);
    for path in [r"relative\child", r"C:relative", r"C:\file.txt:stream"] {
        for level in [MetadataLevel::Basic, MetadataLevel::Details] {
            assert!(matches!(
                open_directory(Path::new(path), level, &flag),
                Err(ReadError::Denied)
            ));
        }
    }
}

#[test]
#[ignore = "Run with tests/fixtures_windows.ps1 on an unprivileged Windows account"]
fn directory_rejects_a_reparse_point_as_target_and_ancestor() -> io::Result<()> {
    // The harness supplies only a random leaf token, never an arbitrary path.
    let token = std::env::var("FERRIC_JUNCTION_TOKEN")
        .map_err(|_| io::Error::other("Run tests/fixtures_windows.ps1"))?;
    if token.len() != 32 || !token.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(io::Error::other("Invalid fixture token"));
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .ok_or_else(|| io::Error::other("Missing workspace root"))?
        .join("target")
        .join(format!("junction-{token}"));
    let child = root.join("child");
    let alias = root.join("alias");
    let active = AtomicBool::new(false);
    // Prove the same ordinary path is accessible. Retain the pins on the
    // controlled target and its ancestors for the remaining checks.
    let _control = directory(&child.join("nested"), &active)
        .map_err(|_| io::Error::other("Control directory denied"))?;
    const REPARSE_POINT: u32 = 0x400;
    if fs::symlink_metadata(&alias)?.file_attributes() & REPARSE_POINT == 0 {
        return Err(io::Error::other("A real directory junction is required"));
    }
    let target = fs::read_link(&alias)?;
    if target != child && target != fs::canonicalize(&child)? {
        return Err(io::Error::other("Unexpected junction target"));
    }
    for path in [&alias, &alias.join("nested")] {
        assert_eq!(
            directory_stamp(&tests::fixture_location(path)?, &active),
            Err(ReadError::Denied)
        );
        if !matches!(directory(path, &active), Err(ReadError::Denied)) {
            return Err(io::Error::other("Expected junction denial"));
        }
        if !matches!(
            open_directory(path, MetadataLevel::Details, &active),
            Err(ReadError::Denied)
        ) {
            return Err(io::Error::other("Details followed a junction"));
        }
    }
    let listed = open_directory(&root, MetadataLevel::Details, &active)
        .and_then(Iterator::collect::<Result<Vec<_>, _>>)
        .map_err(|_| io::Error::other("Details listing failed"))?;
    if !listed.iter().any(|(entry, details)| {
        entry.name == "alias" && entry.kind == EntryKind::Link && details.is_none()
    }) {
        return Err(io::Error::other(
            "Expected an inert junction without target details",
        ));
    }
    Ok(())
}

#[test]
fn fresh_drive_list_rejects_forged_history_and_releases_directory_pins() -> io::Result<()> {
    fixture("history", |_, child| {
        let active = AtomicBool::new(false);
        let computer = Location::section(Place::Computer);
        let roots = local_drives()?;
        let entries = list(&computer, &active)
            .and_then(Iterator::collect::<Result<Vec<_>, _>>)
            .map_err(|_| io::Error::other("Drive snapshot failed"))?;
        if entries.len() != roots.len()
            || !entries.iter().zip(&roots).all(|(entry, path)| {
                entry.kind == EntryKind::Drive && entry.name == path.as_os_str()
            })
            || !roots.iter().any(|root| child.starts_with(root))
        {
            return Err(io::Error::other(
                "Drive list differs from the local snapshot",
            ));
        }
        let forged = computer
            .enter(&Entry {
                name: child.as_os_str().to_owned(),
                kind: EntryKind::Drive,
            })
            .ok_or_else(|| io::Error::other("Expected an absolute test path"))?;
        let mut tab = Tab::default();
        tab.navigate(forged);
        tab.visit(Place::Home);
        tab.back();
        if !matches!(list(tab.location(), &active), Err(ReadError::Missing)) {
            return Err(io::Error::other("A subfolder was accepted as a drive"));
        }
        assert_eq!(
            directory_stamp(tab.location(), &active),
            Err(ReadError::Missing)
        );

        let cursor =
            directory(child, &active).map_err(|_| io::Error::other("Fixture not readable"))?;
        let moved = child.with_file_name("moved");
        let blocked = fs::rename(child, &moved).is_err();
        drop(cursor);
        if blocked {
            fs::rename(child, &moved)?;
        }
        fs::rename(moved, child)?;
        if !blocked {
            return Err(io::Error::other("Open cursor allowed a directory rename"));
        }
        Ok(())
    })
}

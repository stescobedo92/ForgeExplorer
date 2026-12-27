//! Run from a trusted, private, local checkout as an unprivileged user.
//! cargo run --locked -p ferric-fs --example fixtures -- demo
//! Replace demo with 10k or 100k for a flat directory of exactly that many files.
//! Names, file contents and file modification times are fixed. Directory times
//! and creation dates belong to the host filesystem.
//!
//! Each run needs a fresh output name. The generator never merges, overwrites
//! or cleans up a partial run. Inspect and move any existing output first.
//! The workspace must exclude concurrent writers. Rechecking directories is
//! defense in depth and cannot prevent a hostile parent swap during a syscall.
//! On Windows the new folder inherits the workspace ACL. Windows tests use an
//! NTFS junction when the account cannot create a directory symlink.

use std::env;
use std::ffi::OsString;
use std::fs::{DirBuilder, File};
use std::io::{self, Write};
use std::path::Path;
use std::time::{Duration, UNIX_EPOCH};

const FOLDERS: &[&str] = &["Field notes", "Logistics", "Incoming"];
const DOCUMENTS: &[(&str, &str)] = &[
    (
        "Expedition brief.md",
        "# North Cove\n\nSurvey the tide pools at low water.\n",
    ),
    (
        "Inventory.csv",
        "Item,Quantity\nCompass,2\nBlanket,6\nFlask,4\n",
    ),
    (
        "Station.json",
        "{\"station\":\"North Cove\",\"unit\":\"cm\"}\n",
    ),
    ("Tide log 2.csv", "Time,Depth\n09:00,114\n10:00,107\n"),
    ("Tide log 10.csv", "Time,Depth\n09:00,121\n10:00,116\n"),
    (
        "Field notes/Resumen del día.txt",
        "Viento suave. Cielo despejado.\n",
    ),
    ("Field notes/観察.txt", "干潮時に小さなカニを観察。\n"),
    (
        "Logistics/Packing list.txt",
        "Charts\nSpare batteries\nFirst aid kit\n",
    ),
    (
        "Logistics/Departure times.csv",
        "Route,Departure\nNorth Cove,07:45\n",
    ),
];

fn preset(mut args: impl Iterator<Item = OsString>) -> Option<(&'static str, u32)> {
    match (args.next()?.to_str()?, args.next()) {
        ("demo", None) => Some(("Ferric Demo", 0)),
        ("10k", None) => Some(("Ferric 10k", 10_000)),
        ("100k", None) => Some(("Ferric 100k", 100_000)),
        _ => None,
    }
}

fn new_dir(path: &Path) -> io::Result<()> {
    let builder = &mut DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(path)
}

fn check_dir(path: &Path) -> io::Result<()> {
    let info = path.symlink_metadata()?;
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
        if info.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return Err(io::ErrorKind::InvalidInput.into());
        }
    }
    if !info.is_dir() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    Ok(())
}

// The manifest allows at most one level of known subfolders.
fn check_entry(root: &Path, name: &str) -> io::Result<()> {
    check_dir(root)?;
    let leaf = match name.split_once('/') {
        Some((folder, leaf)) if FOLDERS.contains(&folder) => {
            check_dir(&root.join(folder))?;
            leaf
        }
        Some(_) => return Err(io::ErrorKind::InvalidInput.into()),
        None => name,
    };
    if matches!(leaf, "" | "." | "..") || leaf.contains(['/', '\\', ':']) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    Ok(())
}

fn write_entry(root: &Path, name: &str, text: &str, index: u64) -> io::Result<()> {
    check_entry(root, name)?;
    let mut file = File::create_new(root.join(name))?;
    file.write_all(text.as_bytes())?;
    file.set_modified(UNIX_EPOCH + Duration::from_secs(1_767_225_600 + 60 * index))
}

/// Creates n files in O(n) filesystem calls with O(1) auxiliary memory.
fn generate(root: &Path, count: u32) -> io::Result<()> {
    new_dir(root)?;
    if count == 0 {
        for folder in FOLDERS {
            check_dir(root)?;
            new_dir(&root.join(folder))?;
        }
        for (index, &(name, text)) in (0_u64..).zip(DOCUMENTS) {
            write_entry(root, name, text, index)?;
        }
    } else {
        for index in 1..=count {
            let name = format!("Survey {index}.txt");
            let text = format!("North Cove sampling record {index}\n");
            write_entry(root, &name, &text, index.into())?;
        }
    }
    Ok(())
}

fn main() -> Result<(), String> {
    let (name, count) = preset(env::args_os().skip(1)).ok_or("Run fixtures <demo|10k|100k>")?;
    generate(Path::new(name), count).map_err(|error| {
        format!("Could not finish {name} ({error}). Inspect any existing or partial folder and move it before retrying.")
    })?;
    let _ = writeln!(io::stdout(), "Created {name}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::hash::{BuildHasher, RandomState};
    use std::path::PathBuf;

    // Each test owns a private, exclusively created directory. Remove only
    // expected names, including on an early return or failed assertion.
    struct Sandbox(PathBuf);

    impl Sandbox {
        fn new() -> io::Result<Self> {
            let nonce = RandomState::new().hash_one("fixtures");
            // Keep scratch data inside the trusted build tree, even on runners
            // that prohibit writes to the shared system temporary directory.
            let path = env::current_exe()?.with_file_name(format!("ferric-{nonce:016x}"));
            new_dir(&path)?;
            Ok(Self(path))
        }
    }

    impl Drop for Sandbox {
        fn drop(&mut self) {
            let root = self.0.join("output");
            if check_dir(&root).is_ok() {
                for &(name, _) in DOCUMENTS {
                    if check_entry(&root, name).is_ok() {
                        let _ = fs::remove_file(root.join(name));
                    }
                }
                for folder in FOLDERS {
                    let _ = fs::remove_dir(root.join(folder));
                }
            } else {
                #[cfg(unix)]
                let _ = fs::remove_file(&root);
            }
            let _ = fs::remove_dir(root);
            let _ = fs::remove_file(self.0.join("outside/sentinel"));
            let _ = fs::remove_dir(self.0.join("outside"));
            let _ = fs::remove_dir(&self.0);
        }
    }

    #[test]
    fn only_one_bounded_preset_is_accepted() {
        let parse = |args: &[&str]| preset(args.iter().map(OsString::from));
        assert_eq!(parse(&["demo"]), Some(("Ferric Demo", 0)));
        assert_eq!(parse(&["10k"]), Some(("Ferric 10k", 10_000)));
        assert_eq!(parse(&["100k"]), Some(("Ferric 100k", 100_000)));
        assert_eq!(parse(&[]), None);
        assert_eq!(parse(&["demo", "../escape"]), None);
        for name in [
            "",
            "100001",
            "../escape",
            "/tmp",
            r"C:foo",
            r"\\host\share",
            r"..\x",
        ] {
            assert_eq!(parse(&[name]), None);
        }
    }

    #[test]
    fn demo_is_reproducible_and_never_merged() -> io::Result<()> {
        let sandbox = Sandbox::new()?;
        let root = sandbox.0.join("output");
        generate(&root, 0)?;
        assert!(generate(&root, 0).is_err());
        assert!(write_entry(&root, "Inventory.csv", "replacement", 0).is_err());
        for (index, &(name, contents)) in (0_u64..).zip(DOCUMENTS) {
            let path = root.join(name);
            assert_eq!(fs::read_to_string(&path)?, contents);
            assert_eq!(
                path.symlink_metadata()?.modified()?,
                UNIX_EPOCH + Duration::from_secs(1_767_225_600 + index * 60)
            );
        }
        assert!(fs::read_dir(root.join("Incoming"))?.next().is_none());
        Ok(())
    }

    #[test]
    fn invalid_manifest_entries_are_rejected() -> io::Result<()> {
        let sandbox = Sandbox::new()?;
        let root = sandbox.0.join("output");
        new_dir(&root)?;
        new_dir(&root.join("Incoming"))?;
        for name in [
            "../escape",
            "Incoming/../escape",
            "Incoming/..",
            r"..\x",
            "C:foo",
            "/tmp",
            r"\\host\share",
        ] {
            assert!(check_entry(&root, name).is_err());
        }
        Ok(())
    }

    #[cfg(windows)]
    fn windows_link(base: &Path) -> io::Result<()> {
        use std::process::Command;
        const ERROR_PRIVILEGE_NOT_HELD: i32 = 1314;
        match std::os::windows::fs::symlink_dir(base.join("outside"), base.join("output")) {
            Err(e) if e.raw_os_error() == Some(ERROR_PRIVILEGE_NOT_HELD) => {}
            result => return result,
        }
        // Test setup only. The fixed command takes no interpolated paths.
        let system = env::var_os("SystemRoot").ok_or(io::ErrorKind::NotFound)?;
        let shell = PathBuf::from(system).join(r"System32\WindowsPowerShell\v1.0\powershell.exe");
        assert!(shell.is_absolute());
        let result = Command::new(shell)
            .current_dir(base)
            .args([
                "-NoLogo",
                "-NonInteractive",
                "-NoProfile",
                "-Command",
                "New-Item -ItemType Junction -Path output -Target outside -ErrorAction Stop",
            ])
            .output()?;
        assert!(result.status.success(), "Failed to create test junction");
        Ok(())
    }

    #[test]
    fn output_link_cannot_redirect_writes() -> io::Result<()> {
        let sandbox = Sandbox::new()?;
        let root = sandbox.0.join("output");
        let outside = sandbox.0.join("outside");
        new_dir(&outside)?;
        let sentinel = outside.join("sentinel");
        File::create_new(&sentinel)?.write_all(b"untouched")?;
        #[cfg(unix)]
        std::os::unix::fs::symlink(&outside, &root)?;
        #[cfg(windows)]
        windows_link(&sandbox.0)?;
        assert_eq!(fs::read_to_string(root.join("sentinel"))?, "untouched");
        assert!(generate(&root, 0).is_err());
        assert!(write_entry(&root, "Inventory.csv", "no", 0).is_err());
        assert_eq!(fs::read_to_string(sentinel)?, "untouched");
        assert_eq!(fs::read_dir(&sandbox.0)?.count(), 2);
        assert_eq!(fs::read_dir(&outside)?.count(), 1);
        Ok(())
    }
}

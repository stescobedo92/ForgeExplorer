use super::*;
use crate::{directory_stamp, open_directory, tests::fixture_location};
use ferric_core::{
    Entry, EntryKind,
    directory::{Directory, Filter, GroupBy, GroupKey, Query, SortBy},
};
use std::{
    ffi::OsString,
    fs,
    hash::{BuildHasher, RandomState},
    io,
    path::PathBuf,
    sync::{Arc, atomic::Ordering},
    time::Instant,
};

fn name(index: usize) -> OsString {
    match index {
        0 => "--$(inert) & ';'.txt".into(),
        1 => "report\u{202e}exe.txt".into(),
        3 => "Résumé02.txt".into(),
        4 => "résumé2.txt".into(),
        5 => {
            #[cfg(windows)]
            {
                use std::os::windows::ffi::OsStringExt;
                OsString::from_wide(&[0xd800, b'x' as u16, 0xdfff])
            }
            // APFS accepts Unicode names, but not arbitrary byte sequences.
            #[cfg(target_os = "macos")]
            {
                OsString::from("東京 5.txt")
            }
            #[cfg(target_os = "linux")]
            {
                use std::os::unix::ffi::OsStringExt;
                OsString::from_vec(vec![0xff, b'x', 0xfe])
            }
        }
        _ => format!("file{index}.txt").into(),
    }
}

// Trusted, exclusive build tree. Never accept a path or delete recursively.
// Record each successful create_new before any other fallible operation.
struct Fixture {
    root: PathBuf,
    files: usize,
    cleaned: bool,
}

impl Fixture {
    fn create() -> io::Result<Self> {
        Self::create_in(None)
    }

    fn create_in(parent: Option<&Self>) -> io::Result<Self> {
        let root = match parent {
            Some(parent) => parent.root.join("child"),
            None => {
                let nonce = RandomState::new().hash_one("scan");
                std::env::current_exe()?.with_file_name(format!("scan-{nonce:016x}"))
            }
        };
        let builder = &mut fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder.create(&root)?;
        let fixture = Self {
            root,
            files: 0,
            cleaned: false,
        };
        fixture.scan(MetadataLevel::Basic)?;
        Ok(fixture)
    }

    fn fill(&mut self, total: usize) -> io::Result<()> {
        while self.files < total {
            fs::File::create_new(self.root.join(name(self.files)))?;
            self.files += 1;
        }
        Ok(())
    }

    fn scan(&self, level: MetadataLevel) -> io::Result<Scan> {
        open_directory(&self.root, level, &AtomicBool::new(false))
            .map(Scan::new)
            .map_err(|_| io::Error::other("fixture open failed"))
    }

    fn clean(&mut self) -> io::Result<()> {
        let pin = self.scan(MetadataLevel::Basic)?;
        while self.files > 0 {
            fs::remove_file(self.root.join(name(self.files - 1)))?;
            self.files -= 1;
        }
        drop(pin);
        fs::remove_dir(&self.root)?;
        self.cleaned = true;
        Ok(())
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        if self.cleaned {
            return;
        }
        if self.files > 0 {
            let _ = self.clean();
        } else {
            let _ = fs::remove_dir(&self.root);
        }
    }
}

fn collect(mut cursor: Scan, start: Instant) -> Result<(Directory, u128), ReadError> {
    let mut rows = Directory::default();
    let mut first = 0;
    while let Some(page) = cursor.next_page(&AtomicBool::new(false))? {
        assert!(!page.is_empty() && page.len() <= PAGE_SIZE);
        rows.append(page)?;
        if first == 0 {
            first = start.elapsed().as_micros();
        }
    }
    Ok((rows, first))
}

#[test]
fn stamp_reads_the_pinned_directory_and_leaves_no_open_pins() -> io::Result<()> {
    use std::time::{Duration, SystemTime};

    let mut fixture = Fixture::create()?;
    let location = fixture_location(&fixture.root)?;
    let active = AtomicBool::new(false);
    // Backdate only this private test directory so a real create is observable
    // even with coarse timestamps. No sleeps or timing assumptions.
    #[cfg(target_os = "linux")]
    let dir = fs::File::from(ferric_platform::open_local_dir(&fixture.root)?);
    #[cfg(target_os = "macos")]
    let dir = fs::File::from(ferric_platform::open_local_dir(&fixture.root)?.into_fd());
    #[cfg(windows)]
    let dir = {
        use std::os::windows::fs::OpenOptionsExt;
        const FILE_WRITE_ATTRIBUTES: u32 = 0x100;
        const OPEN_REPARSE_POINT: u32 = 0x0020_0000;
        const BACKUP_SEMANTICS: u32 = 0x0200_0000;
        fs::OpenOptions::new()
            .access_mode(FILE_WRITE_ATTRIBUTES)
            .custom_flags(OPEN_REPARSE_POINT | BACKUP_SEMANTICS)
            .open(&fixture.root)?
    };
    dir.set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(946_684_800))?;
    drop(dir);
    let before = fs::symlink_metadata(&fixture.root)?.modified()?;
    assert_eq!(directory_stamp(&location, &active), Ok(before));
    fixture.fill(1)?;
    let after = fs::symlink_metadata(&fixture.root)?.modified()?;
    assert_ne!(before, after);
    assert_eq!(directory_stamp(&location, &active), Ok(after));
    assert_eq!(fs::symlink_metadata(&fixture.root)?.modified()?, after);
    let file = fixture_location(&fixture.root.join(name(0)))?;
    assert!(directory_stamp(&file, &active).is_err());
    assert_eq!(
        directory_stamp(&location, &AtomicBool::new(true)),
        Err(ReadError::Cancelled)
    );
    fixture.clean()?;
    assert_eq!(directory_stamp(&location, &active), Err(ReadError::Missing));
    Ok(())
}

#[test]
fn real_native_names_and_optional_metadata() -> io::Result<()> {
    let mut fixture = Fixture::create()?;
    fixture.fill(14)?;
    fs::write(fixture.root.join(name(10)), b"ten")?;
    for level in [MetadataLevel::Basic, MetadataLevel::Details] {
        let (entries, _) =
            collect(fixture.scan(level)?, Instant::now()).map_err(|_| io::Error::other("read"))?;
        assert_eq!(entries.len(), fixture.files);
        for index in 0..fixture.files {
            let expected = name(index);
            let row = (0..entries.len())
                .filter_map(|i| entries.get(i))
                .find(|r| r.name == expected)
                .ok_or_else(|| io::Error::other("missing native name"))?;
            assert_eq!(row.kind, EntryKind::File);
            match level {
                MetadataLevel::Basic => assert!(row.details.is_none()),
                MetadataLevel::Details => {
                    let d = row
                        .details
                        .ok_or_else(|| io::Error::other("missing details"))?;
                    assert_eq!(d.size, Some(if index == 10 { 3 } else { 0 }));
                    assert!(d.modified.is_some());
                }
            }
        }
    }
    fixture.clean()
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn symlinks_are_inert_as_entries_and_rejected_as_destinations_and_ancestors() -> io::Result<()> {
    use std::os::unix::fs::symlink;

    let mut root = Fixture::create()?;
    let mut target = Fixture::create_in(Some(&root))?;
    let mut nested = Fixture::create_in(Some(&target))?;
    nested.fill(1)?;
    let sentinel = nested.root.join(name(0));
    fs::write(&sentinel, b"untouched")?;

    // Use real relative links within the fixture. A mount boundary or an
    // absolute destination could independently block an otherwise unsafe walk.
    for destination in [target.root.as_path(), sentinel.as_path()] {
        let relative = destination
            .strip_prefix(&root.root)
            .map_err(io::Error::other)?;
        symlink(relative, root.root.join(name(root.files)))?;
        root.files += 1;
    }
    #[cfg(target_os = "linux")]
    let blocked = ReadError::Unavailable;
    #[cfg(target_os = "macos")]
    let blocked = ReadError::Denied;
    let alias = root.root.join(name(0));
    let active = AtomicBool::new(false);
    for path in [&alias, &alias.join("child")] {
        assert_eq!(
            directory_stamp(&fixture_location(path)?, &active),
            Err(blocked)
        );
    }
    for level in [MetadataLevel::Basic, MetadataLevel::Details] {
        target.scan(level)?;
        nested.scan(level)?;
        for path in [&alias, &alias.join("child")] {
            assert!(matches!(
                open_directory(path, level, &active),
                Err(e) if e == blocked
            ));
        }
        let (rows, _) = collect(root.scan(level)?, Instant::now())
            .map_err(|_| io::Error::other("link listing failed"))?;
        assert_eq!(rows.len(), 3);
        for index in 0..root.files {
            let expected = name(index);
            let link = (0..rows.len())
                .filter_map(|i| rows.get(i))
                .find(|row| row.name == expected)
                .ok_or_else(|| io::Error::other("missing link"))?;
            assert_eq!(link.kind, EntryKind::Link);
            assert!(link.details.is_none());
        }
    }
    assert_eq!(fs::read(sentinel)?, b"untouched");
    nested.clean()?;
    target.clean()?;
    root.clean()
}

#[test]
fn cancellation_during_a_page_is_terminal_and_discards_the_partial_page() -> Result<(), ReadError> {
    let flag = Arc::new(AtomicBool::new(false));
    let signal = flag.clone();
    let mut reader = Scan::new(Box::new((0..PAGE_SIZE * 3).map(move |i| {
        if i == PAGE_SIZE + 2 {
            signal.store(true, Ordering::Relaxed);
        }
        Ok((
            Entry {
                name: name(i),
                kind: EntryKind::File,
            },
            None,
        ))
    })));
    assert_eq!(
        reader.next_page(&flag)?.ok_or(ReadError::Missing)?.len(),
        PAGE_SIZE
    );
    assert!(matches!(reader.next_page(&flag), Err(ReadError::Cancelled)));
    assert!(reader.next_page(&flag)?.is_none());
    assert_eq!(Arc::strong_count(&flag), 1);
    Ok(())
}

#[test]
fn watch_coalesces_real_changes_and_limits_continuous_updates() -> io::Result<()> {
    let mut fixture = Fixture::create()?;
    fixture.fill(6)?;
    let mut watch = Watch::new(Location::section(ferric_core::Place::Documents));
    let cancelled = AtomicBool::new(false);
    let start = Instant::now();
    let mut sample = |tick: u32, fixture: &Fixture| {
        watch
            .sample(start + Watch::INTERVAL * tick, &cancelled, |_| {
                open_directory(&fixture.root, MetadataLevel::Details, &cancelled).map(Scan::new)
            })
            .map(|rows| rows.map(|rows| rows.len()))
            .map_err(|_| io::Error::other("watch"))
    };
    assert_eq!(sample(0, &fixture)?, Some(6));
    fixture.fill(7)?;
    assert_eq!(sample(0, &fixture)?, None);
    assert_eq!(sample(1, &fixture)?, None);
    fixture.fill(8)?;
    assert_eq!(sample(2, &fixture)?, None);
    assert_eq!(sample(3, &fixture)?, Some(8));
    assert_eq!(sample(4, &fixture)?, None);
    for tick in 5..=8 {
        fs::write(fixture.root.join(name(6)), vec![0; tick as usize])?;
        assert_eq!(sample(tick, &fixture)?, (tick == 8).then_some(8));
    }
    let stop = AtomicBool::new(true);
    assert!(matches!(watch.poll(&stop), Err(ReadError::Cancelled)));
    fixture.clean()
}

#[test]
fn watch_retries_after_a_denied_scan_and_publishes_a_removal() -> io::Result<()> {
    let mut fixture = Fixture::create()?;
    fixture.fill(3)?;
    let mut watch = Watch::new(Location::section(ferric_core::Place::Documents));
    let cancel = AtomicBool::new(false);
    let start = Instant::now();
    let mut sample = |tick: u32, deny: bool| {
        watch
            .sample(start + Watch::INTERVAL * tick, &cancel, |_| {
                if deny {
                    return Err(ReadError::Denied);
                }
                open_directory(&fixture.root, MetadataLevel::Details, &cancel).map(Scan::new)
            })
            .map(|snapshot| snapshot.map(|d| d.len()))
    };
    assert_eq!(sample(0, false), Ok(Some(3)));
    fs::remove_file(fixture.root.join(name(2)))?;
    fixture.files -= 1;
    assert_eq!(sample(1, true), Err(ReadError::Denied));
    assert_eq!(sample(2, false), Ok(None));
    assert_eq!(sample(3, false), Ok(Some(2)));
    assert_eq!(sample(4, false), Ok(None));
    fixture.clean()
}

#[test]
fn failed_or_oversized_scan_never_publishes_partial_rows() {
    for (count, bytes, error) in [
        (MAX_ROWS, 0, ReadError::Limit),
        (0, MAX_NAMES, ReadError::Limit),
        (0, 0, ReadError::Denied),
    ] {
        let mut scan = Scan::new(Box::new(
            [
                Ok((
                    Entry {
                        name: name(2),
                        kind: EntryKind::File,
                    },
                    None,
                )),
                Err(ReadError::Denied),
            ]
            .into_iter(),
        ));
        scan.count = count;
        scan.bytes = bytes;
        let flag = AtomicBool::new(false);
        assert!(matches!(scan.next_page(&flag),Err(e) if e==error));
        assert!(matches!(scan.next_page(&flag), Ok(None)));
    }
}

#[test]
#[ignore = "creates 100,000 files under a private local release test directory"]
fn benchmark_real_directory() -> io::Result<()> {
    let flag = AtomicBool::new(false);
    let mut fixture = Fixture::create()?;
    let failed = |_| io::Error::other("directory benchmark failed");
    for total in [10_000, 100_000] {
        fixture.fill(total)?;
        for round in 1..=5 {
            let start = Instant::now();
            let (rows, first) =
                collect(fixture.scan(MetadataLevel::Details)?, start).map_err(failed)?;
            let scan = start.elapsed().as_micros();
            assert_eq!(rows.len(), total);
            let sort = Instant::now();
            let ids = rows.order(&Query::default(), &flag).map_err(failed)?;
            let sort = sort.elapsed().as_micros();
            assert_eq!(ids.len(), total);
            let names = ids
                .ids()
                .iter()
                .filter_map(|&id| rows.entry(id)?.name.to_str())
                .filter(|n| n.starts_with("file"));
            assert!(
                names.eq((2..total)
                    .filter(|i| !matches!(i, 3..=5))
                    .map(|i| format!("file{i}.txt")))
            );
            let filter = Instant::now();
            let subset = rows
                .order(
                    &Query {
                        sort: SortBy::Size,
                        group: Some(GroupBy::Size),
                        filter: Filter {
                            contains: "FILE9",
                            size: Some(0..=0),
                            ..Filter::default()
                        },
                        ..Query::default()
                    },
                    &flag,
                )
                .map_err(failed)?;
            let filter = filter.elapsed().as_micros();
            assert_eq!(subset.len(), total / 9);
            assert_eq!(subset.groups().len(), 1);
            assert_eq!(subset.groups()[0].key, GroupKey::Size(Some(0)));
            println!(
                "entries={total} round={round} first_page_us={first} scan_us={scan} natural_sort_us={sort} filter_sort_group_us={filter}"
            );
        }
    }
    fixture.clean()
}

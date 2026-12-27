use super::*;
use std::{
    ffi::OsString,
    sync::atomic::AtomicBool,
    time::{Duration, UNIX_EPOCH},
};

fn file(name: impl Into<OsString>) -> Entry {
    Entry {
        name: name.into(),
        kind: EntryKind::File,
    }
}

fn make(names: &[&str]) -> Result<Directory, ReadError> {
    let mut page = Page::default();
    for &name in names {
        page.push(file(name))?;
    }
    let mut dir = Directory::default();
    dir.append(page)?;
    Ok(dir)
}

fn sorted<'a>(dir: &'a Directory, query: &Query<'_>) -> Result<Vec<&'a OsStr>, ReadError> {
    dir.order(query, &AtomicBool::new(false))?
        .ids()
        .iter()
        .map(|&id| dir.entry(id).map(|row| row.name).ok_or(ReadError::Missing))
        .collect()
}

#[test]
fn natural_numbers_unicode_and_ties() -> Result<(), ReadError> {
    let repeated = "9".repeat(255);
    let long = format!("file{repeated}");
    let mut names = [
        "file0002", "FILE10", "file2", "File2", "File2", "file0", "file00", "file02b1", "file2b10",
        &long, "ÄBC2", "äbc1",
    ];
    let expected = [
        "file0", "file00", "File2", "File2", "file2", "file0002", "file02b1", "file2b10", "FILE10",
        &long, "äbc1", "ÄBC2",
    ];
    let dir = make(&names)?;
    assert_eq!(sorted(&dir, &Query::default())?, expected);
    names.reverse();
    assert_eq!(sorted(&make(&names)?, &Query::default())?, expected);
    let ids = dir.order(&Query::default(), &AtomicBool::new(false))?;
    assert_eq!(ids.id(2), dir.id(3));
    assert_eq!(ids.id(3), dir.id(4));
    assert_eq!(ids.id(usize::MAX), None);
    assert_eq!(dir.id(usize::MAX), None);
    Ok(())
}

#[test]
fn folders_first_is_independent_of_direction() -> Result<(), ReadError> {
    let mut page = Page::default();
    for (name, kind) in [
        ("b", EntryKind::Folder),
        ("a", EntryKind::Folder),
        ("c", EntryKind::File),
        ("d", EntryKind::Link),
    ] {
        page.push(Entry {
            name: name.into(),
            kind,
        })?;
    }
    let mut dir = Directory::default();
    dir.append(page)?;
    let mut query = Query {
        descending: true,
        ..Query::default()
    };
    assert_eq!(sorted(&dir, &query)?, ["b", "a", "d", "c"]);
    query.folders_first = false;
    assert_eq!(sorted(&dir, &query)?, ["d", "c", "b", "a"]);
    query.sort = SortBy::Kind;
    query.group = Some(GroupBy::Kind);
    let order = dir.order(&query, &AtomicBool::new(false))?;
    assert_eq!(order.groups().len(), 3);
    assert_eq!(order.groups()[0].range, 0..2);
    assert_eq!(order.groups()[2].key, GroupKey::Kind(EntryKind::Link));
    Ok(())
}

#[test]
fn ranges_are_inclusive_and_unknown_is_never_zero() -> Result<(), ReadError> {
    let mut page = Page::default();
    page.push(file("missing"))?;
    for (name, size, modified) in [
        ("résumé", 0, UNIX_EPOCH),
        ("b", 16 * 1024, UNIX_EPOCH - Duration::from_secs(1)),
        ("a", u64::MAX, UNIX_EPOCH + Duration::from_secs(86400)),
    ] {
        page.push_with_details(
            file(name),
            Some(Details {
                size: Some(size),
                modified: Some(modified),
            }),
        )?;
    }
    let mut dir = Directory::default();
    dir.append(page)?;
    let mut query = Query {
        sort: SortBy::Size,
        ..Query::default()
    };
    assert_eq!(sorted(&dir, &query)?, ["résumé", "b", "a", "missing"]);
    query.descending = true;
    assert_eq!(sorted(&dir, &query)?, ["a", "b", "résumé", "missing"]);
    query.sort = SortBy::Modified;
    assert_eq!(sorted(&dir, &query)?, ["a", "résumé", "b", "missing"]);
    query.group = Some(GroupBy::Modified);
    let order = dir.order(&query, &AtomicBool::new(false))?;
    assert_eq!(
        order.groups().iter().map(|g| g.key).collect::<Vec<_>>(),
        [None, Some(-1), Some(0), Some(1)].map(GroupKey::Modified)
    );
    query.filter = Filter {
        size: Some(0..=16384),
        modified: Some(UNIX_EPOCH..=UNIX_EPOCH),
        contains: "RÉSUM",
        kind: Some(EntryKind::File),
    };
    assert_eq!(sorted(&dir, &query)?, ["résumé"]);
    query.filter.kind = Some(EntryKind::Folder);
    assert!(sorted(&dir, &query)?.is_empty());
    Ok(())
}

#[test]
fn compact_pages_preserve_native_names_and_isolate_snapshots() -> Result<(), ReadError> {
    #[cfg(windows)]
    let odd = {
        use std::os::windows::ffi::OsStringExt;
        OsString::from_wide(&[0xd800, 97, 0xdc00])
    };
    #[cfg(unix)]
    let odd = {
        use std::os::unix::ffi::OsStringExt;
        OsString::from_vec(vec![0xff, b'a', 0xfe])
    };
    #[cfg(not(any(unix, windows)))]
    let odd = OsString::from("native");
    let mut page = Page::default();
    for name in [&odd, &OsString::from("�a�")] {
        page.push(file(name.clone()))?;
    }
    #[cfg(any(windows, unix))]
    assert_eq!(page.native.len(), 1);
    assert!(page.details.is_empty());
    assert!(size_of::<Slot>() < size_of::<Entry>());
    while page.len() < PAGE_SIZE {
        page.push(file("n"))?;
    }
    assert_eq!(page.push(file("over")), Err(ReadError::Limit));
    let mut dir = Directory::default();
    dir.append(page)?;
    let snapshot = dir.clone();
    let mut next = Page::default();
    next.push(file("added"))?;
    dir.append(next)?;
    assert_eq!(snapshot.len(), PAGE_SIZE);
    assert!(snapshot.get(PAGE_SIZE).is_none());
    let mut unexpected = Page::default();
    unexpected.push(file("extra"))?;
    assert_eq!(dir.append(unexpected), Err(ReadError::Limit));
    let query = Query {
        filter: Filter {
            contains: "A",
            ..Filter::default()
        },
        group: Some(GroupBy::Name),
        ..Query::default()
    };
    let order = dir.order(&query, &AtomicBool::new(false))?;
    assert_eq!(order.len(), 3);
    let id = snapshot.id(0).ok_or(ReadError::Missing)?;
    assert!(order.ids().contains(&id));
    assert_eq!(dir.entry(id).ok_or(ReadError::Missing)?.name, odd);
    assert_eq!(order.groups()[0].key, GroupKey::Name(None));
    assert_eq!(dir.name_bytes(), snapshot.name_bytes() + 5);
    Ok(())
}

#[test]
fn cancellation_and_limits_leave_the_original_snapshot_intact() -> Result<(), ReadError> {
    let dir = make(&[
        "../escape",
        "\u{202e}cod.exe",
        "$(sh);&",
        "\x1b[0m",
        "foo\0bar",
    ])?;
    assert!(matches!(
        dir.order(&Query::default(), &AtomicBool::new(true)),
        Err(ReadError::Cancelled)
    ));
    let text = "x".repeat(4097);
    let query = Query {
        filter: Filter {
            contains: &text,
            ..Filter::default()
        },
        ..Query::default()
    };
    assert!(matches!(
        dir.order(&query, &AtomicBool::new(false)),
        Err(ReadError::Limit)
    ));
    assert_eq!(dir.len(), 5);
    for i in 0..dir.len() {
        assert!(
            dir.get(i)
                .ok_or(ReadError::Missing)?
                .enter(&Location::section(crate::Place::Documents))
                .is_none()
        );
    }
    Ok(())
}

#[test]
fn selection_tracks_ids_across_order_and_filter_changes() -> Result<(), ReadError> {
    let dir = make(&["e", "a", "b", "d", "c"])?;
    let cancel = AtomicBool::new(false);
    let forwards = dir.order(&Query::default(), &cancel)?;
    let reverse = dir.order(
        &Query {
            descending: true,
            ..Query::default()
        },
        &cancel,
    )?;
    let mut state = Selection::default();
    assert!(state.select(&forwards, 1, SelectionMode::Replace));
    assert_eq!(state.focus(), reverse.id(3));
    assert!(state.select(&reverse, 1, SelectionMode::Extend));
    assert_eq!(
        state.visible(&forwards).collect::<Vec<_>>(),
        forwards.ids()[1..=3]
    );
    assert!(state.select(&reverse, 1, SelectionMode::Toggle));
    assert_eq!(state.len(), 2);
    state.invert(&forwards);
    assert_eq!(state.len(), 3);
    assert!(state.select(&forwards, 4, SelectionMode::AddRange));
    assert_eq!(state.len(), 5);
    let one = dir.order(
        &Query {
            filter: Filter {
                contains: "c",
                ..Filter::default()
            },
            ..Query::default()
        },
        &cancel,
    )?;
    assert_eq!(state.visible(&one).count(), 1);
    assert!(state.select(&one, 0, SelectionMode::Extend));
    assert!(!state.select(&one, 1, SelectionMode::Toggle));
    assert_eq!(state.len(), 1);
    state.select_all(&reverse);
    state.invert(&reverse);
    assert!(state.is_empty());
    Ok(())
}

#[test]
fn uneven_merge_runs_order_every_numeric_id_once() -> Result<(), ReadError> {
    let mut dir = Directory::default();
    let mut page = Page::default();
    let count = 8191;
    for index in 0..count {
        let n = index * 5791 % count;
        page.push(file(format!("sample{n}")))?;
        if page.len() == PAGE_SIZE {
            dir.append(std::mem::take(&mut page))?;
        }
    }
    dir.append(page)?;
    let names = sorted(&dir, &Query::default())?;
    assert_eq!(names.len(), count);
    for (i, name) in names.iter().enumerate() {
        assert_eq!(*name, format!("sample{i}").as_str());
    }
    Ok(())
}

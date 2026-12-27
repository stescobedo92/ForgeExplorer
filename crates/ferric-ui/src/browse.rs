//! One reader in flight per window. Only the latest navigation intent can publish.
use super::{Action, Shell};
use ferric_core::{Entries, Entry, EntryKind, Location, ReadError, Reader};
use std::ffi::OsStr;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use warpui_core::ViewContext;

// Each task yields to the UI before requesting more. Bound the active directory
// by both row count and raw name storage, even on a continuously growing disk.
const BATCH: usize = 512;
const MAX_ROWS: usize = 131_072;
const MAX_NAMES: usize = 16 * 1024 * 1024;

/// Borrow display data without allocating a native string for every row.
/// Navigation still validates the original name through Location::enter.
#[derive(Clone, Copy)]
pub(super) struct Row<'a> {
    pub name: &'a OsStr,
    pub kind: EntryKind,
}

impl Row<'_> {
    pub fn enter(self, current: &Location) -> Option<Location> {
        if !matches!(self.kind, EntryKind::Drive | EntryKind::Folder) {
            return None;
        }
        current.enter(&Entry {
            name: self.name.to_owned(),
            kind: self.kind,
        })
    }
}

// Names are kept byte-for-byte. Valid UTF-8 shares one allocation per batch.
// A native name that cannot round-trip through str stays in its original form.
enum Slot {
    Text {
        bytes: std::ops::Range<u32>,
        kind: EntryKind,
    },
    Native(u32),
}

#[derive(Default)]
struct Page {
    slots: Vec<Slot>,
    text: String,
    native: Vec<Entry>,
}

impl Page {
    fn push(&mut self, entry: Entry) -> Result<(), ReadError> {
        let slot = if let Some(name) = entry.name.to_str() {
            let start = u32::try_from(self.text.len()).map_err(|_| ReadError::Limit)?;
            self.text.push_str(name);
            let end = u32::try_from(self.text.len()).map_err(|_| ReadError::Limit)?;
            Slot::Text {
                bytes: start..end,
                kind: entry.kind,
            }
        } else {
            let index = u32::try_from(self.native.len()).map_err(|_| ReadError::Limit)?;
            self.native.push(entry);
            Slot::Native(index)
        };
        self.slots.push(slot);
        Ok(())
    }

    fn get(&self, index: usize) -> Option<Row<'_>> {
        match self.slots.get(index)? {
            Slot::Text { bytes, kind } => Some(Row {
                name: OsStr::new(self.text.get(bytes.start as usize..bytes.end as usize)?),
                kind: *kind,
            }),
            Slot::Native(i) => {
                let entry = self.native.get(*i as usize)?;
                Some(Row {
                    name: &entry.name,
                    kind: entry.kind,
                })
            }
        }
    }
}

#[derive(Default)]
pub(super) struct Rows {
    pages: Vec<Page>,
    count: usize,
}

impl Rows {
    // Each non-final batch owns exactly BATCH slots. Publishing a page
    // transfers three small vector headers without copying its items.
    fn append(&mut self, page: Page) {
        debug_assert!(self.count.is_multiple_of(BATCH));
        if !page.slots.is_empty() {
            self.count += page.slots.len();
            self.pages.push(page);
        }
    }

    pub fn len(&self) -> usize {
        self.count
    }
    pub fn is_empty(&self) -> bool {
        self.count == 0
    }
    pub fn get(&self, index: usize) -> Option<Row<'_>> {
        self.pages.get(index / BATCH)?.get(index % BATCH)
    }
}

#[derive(Default)]
pub(super) struct Listing {
    pub generation: u64,
    pub rows: Rows,
    pub first: usize,
    pub selected: Option<usize>,
    pub error: Option<ReadError>,
    pub loading: bool,
    names: usize,
    active: Option<Arc<AtomicBool>>,
}

impl Drop for Listing {
    fn drop(&mut self) {
        self.cancel();
    }
}

impl Listing {
    fn cancel(&self) {
        if let Some(flag) = &self.active {
            flag.store(true, Ordering::Relaxed);
        }
    }

    fn reset(&mut self, loading: bool) {
        self.cancel();
        self.generation = self.generation.wrapping_add(1);
        self.rows = Rows::default();
        self.first = 0;
        self.names = 0;
        self.selected = None;
        self.error = None;
        self.loading = loading;
    }

    pub fn selected(&self) -> Option<Row<'_>> {
        self.rows.get(self.selected?)
    }

    /// O(1) index lookup plus one path copy for directory navigation.
    pub fn activate(
        &mut self,
        generation: u64,
        index: usize,
        current: &Location,
    ) -> Option<Location> {
        if self.generation != generation {
            return None;
        }
        let entry = self.rows.get(index)?;
        self.selected = Some(index);
        entry.enter(current)
    }

    /// O(1) per page, with no reread or layout for skipped entries.
    pub fn scroll(&mut self, backwards: bool, lines: usize) {
        self.first = if backwards {
            self.first.saturating_sub(lines)
        } else if self.first.saturating_add(lines) < self.rows.len() {
            self.first + lines
        } else {
            self.first
        };
    }
}

struct Batch {
    rows: Page,
    names: usize,
    next: Option<Entries>,
}

impl Batch {
    /// O(batch + bytes) with a cancellation check before each native directory step.
    fn read(
        mut cursor: Entries,
        flag: &AtomicBool,
        used: usize,
        count: usize,
    ) -> Result<Self, ReadError> {
        let mut rows = Page::default();
        let mut names = used;
        for _ in 0..BATCH {
            if flag.load(Ordering::Relaxed) {
                return Err(ReadError::Cancelled);
            }
            let Some(item) = cursor.next() else {
                return Ok(Self {
                    rows,
                    names,
                    next: None,
                });
            };
            let entry = item?;
            names = names
                .checked_add(entry.name.len())
                .ok_or(ReadError::Limit)?;
            if names > MAX_NAMES || count + rows.slots.len() >= MAX_ROWS {
                return Err(ReadError::Limit);
            }
            rows.push(entry)?;
        }
        Ok(Self {
            rows,
            names,
            next: Some(cursor),
        })
    }
}

impl Shell {
    pub(super) fn reload(&mut self, ctx: &mut ViewContext<Self>) {
        if self.listing.rows.len() > BATCH {
            // Do not free thousands of native names on the event loop. There can
            // only be another large list after a worker has delivered more batches.
            let retired = std::mem::take(&mut self.listing.rows);
            ctx.spawn(async move { drop(retired) }, |_, (), _| {});
        }
        self.listing
            .reset(self.tabs.current().location().browsable());
        self.mouse
            .get_mut()
            .retain(|a, _| !matches!(a, Action::Row(..)));
        self.fetch(None, ctx);
    }

    /// Backpressure is one batch. A click during a read replaces the pending
    /// location and cancels the cursor without queuing another worker.
    fn fetch(&mut self, cursor: Option<Entries>, ctx: &mut ViewContext<Self>) {
        let state = &mut self.listing;
        if !state.loading || state.active.is_some() {
            return;
        }
        let location = self.tabs.current().location().clone();
        let read: Reader = self.reader;
        let cancel = Arc::new(AtomicBool::new(false));
        state.active = Some(cancel.clone());
        let used = state.names;
        let count = state.rows.len();
        ctx.spawn(
            async move {
                let cursor = match cursor {
                    Some(open) => open,
                    None => read(&location, &cancel)?,
                };
                Batch::read(cursor, &cancel, used, count)
            },
            move |shell, result, ctx| {
                let state = &mut shell.listing;
                if state
                    .active
                    .take()
                    .is_some_and(|token| token.load(Ordering::Relaxed))
                {
                    drop(result);
                    shell.fetch(None, ctx);
                    return;
                }
                match result {
                    Ok(batch) => {
                        state.names = batch.names;
                        state.rows.append(batch.rows);
                        state.loading = batch.next.is_some();
                        // Avoid repainting the same first page for each offscreen batch.
                        let publish = !state.loading
                            || state.first + shell.visible.get() >= count
                            || state.rows.len().is_multiple_of(8192);
                        shell.fetch(batch.next, ctx);
                        if !publish {
                            return;
                        }
                    }
                    Err(error) => {
                        state.loading = false;
                        state.error = Some(error);
                    }
                }
                ctx.notify();
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferric_core::Place;

    fn cursor(n: usize) -> Entries {
        Box::new((0..n).map(|i| {
            Ok(Entry {
                name: i.to_string().into(),
                kind: EntryKind::Folder,
            })
        }))
    }

    #[test]
    fn batches_resume_in_order_and_stop_at_limits() -> Result<(), ReadError> {
        let flag = AtomicBool::new(false);
        let first = Batch::read(cursor(BATCH + 1), &flag, 0, 0)?;
        assert_eq!(first.rows.slots.len(), BATCH);
        let second = Batch::read(
            first.next.ok_or(ReadError::Missing)?,
            &flag,
            first.names,
            BATCH,
        )?;
        assert_eq!(second.rows.slots.len(), 1);
        let mut rows = Rows::default();
        rows.append(first.rows);
        rows.append(second.rows);
        assert_eq!(rows.len(), BATCH + 1);
        for index in 0..=BATCH {
            let row = rows.get(index).ok_or(ReadError::Missing)?;
            assert_eq!(row.name, index.to_string().as_str());
            assert_eq!(row.kind, EntryKind::Folder);
        }
        assert!(rows.get(BATCH + 1).is_none());
        assert!(second.next.is_none());
        assert!(matches!(
            Batch::read(cursor(1), &flag, MAX_NAMES, 0),
            Err(ReadError::Limit)
        ));
        assert!(matches!(
            Batch::read(cursor(1), &flag, 0, MAX_ROWS),
            Err(ReadError::Limit)
        ));
        Ok(())
    }

    #[test]
    fn compact_pages_preserve_unicode_and_native_boundaries() -> Result<(), ReadError> {
        use std::ffi::OsString;
        #[cfg(unix)]
        use std::os::unix::ffi::OsStringExt;
        #[cfg(windows)]
        use std::os::windows::ffi::OsStringExt;
        #[cfg(windows)]
        let odd = OsString::from_wide(&[0xd800, 97, 0xdc00]);
        #[cfg(unix)]
        let odd = OsString::from_vec(vec![0xff, b'a', 0xfe]);
        #[cfg(not(any(windows, unix)))]
        let odd = OsString::from("special");

        let names = [
            OsString::from("\u{10348}.rs"),
            odd.clone(),
            "x\0x".into(),
            odd,
            "a/../b".into(),
        ];
        let mut page = Page::default();
        for name in &names {
            page.push(Entry {
                name: name.clone(),
                kind: EntryKind::Folder,
            })?;
        }
        for (i, name) in names.iter().enumerate() {
            let row = page.get(i).ok_or(ReadError::Missing)?;
            assert_eq!(row.name, name);
            if i == 2 || i == 4 {
                assert!(row.enter(&Location::section(Place::Documents)).is_none());
            }
        }
        assert!(page.get(usize::MAX).is_none());
        #[cfg(any(unix, windows))]
        assert_eq!(page.native.len(), 2);
        assert!(std::mem::size_of::<Slot>() < std::mem::size_of::<Entry>());
        Ok(())
    }

    #[test]
    fn navigation_cancels_work_and_invalidates_old_hit_targets() -> Result<(), ReadError> {
        let flag = Arc::new(AtomicBool::new(false));
        let mut state = Listing::default();
        state.active = Some(flag.clone());
        state.reset(true);
        assert!(matches!(
            Batch::read(cursor(3), &flag, 0, 0),
            Err(ReadError::Cancelled)
        ));
        let batch = Batch::read(cursor(5), &AtomicBool::new(false), 0, 0)?;
        state.rows.append(batch.rows);
        let folder = Location::section(Place::Documents);
        assert!(state.activate(0, 1, &folder).is_none());
        assert!(state.selected().is_none());
        assert!(state.activate(1, 1, &folder).is_some());
        state.scroll(false, 4);
        state.scroll(false, 4);
        assert_eq!(state.first, 4);
        state.scroll(true, 20);
        assert_eq!(state.first, 0);
        Ok(())
    }
}

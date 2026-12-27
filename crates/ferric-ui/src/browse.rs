//! One reader in flight per window. Only the latest navigation intent can publish.
use super::{Action, Shell};
use ferric_core::{Entries, Entry, Location, ReadError, Reader};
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

#[derive(Default)]
pub(super) struct Listing {
    pub generation: u64,
    pub rows: Vec<Entry>,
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
        self.rows = Vec::new();
        self.first = 0;
        self.names = 0;
        self.selected = None;
        self.error = None;
        self.loading = loading;
    }

    pub fn selected(&self) -> Option<&Entry> {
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
        current.enter(entry)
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
    rows: Vec<Entry>,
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
        let mut rows = Vec::with_capacity(BATCH);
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
            names += entry.name.len();
            if names > MAX_NAMES || count + rows.len() >= MAX_ROWS {
                return Err(ReadError::Limit);
            }
            rows.push(entry);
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
                        state.rows.extend(batch.rows);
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
    use ferric_core::{EntryKind, Place};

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
        assert_eq!(first.rows.len(), BATCH);
        let second = Batch::read(
            first.next.ok_or(ReadError::Missing)?,
            &flag,
            first.names,
            BATCH,
        )?;
        assert_eq!(second.rows.len(), 1);
        assert_eq!(second.rows[0].name, BATCH.to_string().as_str());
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
    fn navigation_cancels_work_and_invalidates_old_hit_targets() -> Result<(), ReadError> {
        let flag = Arc::new(AtomicBool::new(false));
        let mut state = Listing::default();
        state.active = Some(flag.clone());
        state.reset(true);
        assert!(matches!(
            Batch::read(cursor(3), &flag, 0, 0),
            Err(ReadError::Cancelled)
        ));
        state.rows = cursor(5).collect::<Result<_, _>>()?;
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

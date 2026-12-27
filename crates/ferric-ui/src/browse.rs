//! One reader in flight per window. Only the latest navigation intent can publish.
use super::{Action, Shell};
pub(super) use ferric_core::directory::Row;
use ferric_core::{
    Entries, Location, ReadError, Reader,
    directory::{
        Directory as Rows, EntryId, MAX_NAMES, MAX_ROWS, Order, PAGE_SIZE as BATCH, Page, Query,
        Selection, SelectionMode,
    },
};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::time::SystemTime;
use warpui_core::ViewContext;

mod refresh;
pub use refresh::DirectoryStamp;

#[derive(Default)]
pub(super) struct Listing {
    pub generation: u64,
    pub rows: Rows,
    pub first: usize,
    selected: Option<usize>,
    order: Option<Order>,
    selection: Selection,
    pub descending: Option<bool>,
    pub error: Option<ReadError>,
    pub loading: bool,
    names: usize,
    active: Option<Arc<AtomicBool>>,
    watch: Option<refresh::Watch>,
    changed_during_sort: bool,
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
        self.watch = None;
        self.changed_during_sort = false;
        self.generation = self.generation.wrapping_add(1);
        self.rows = Rows::default();
        self.first = 0;
        self.names = 0;
        self.clear_selection();
        self.order = None;
        self.descending = None;
        self.error = None;
        self.loading = loading;
    }

    fn id(&self, index: usize) -> Option<EntryId> {
        match &self.order {
            Some(order) => order.id(index),
            None => self.rows.id(index),
        }
    }

    pub fn row(&self, index: usize) -> Option<Row<'_>> {
        self.rows.entry(self.id(index)?)
    }

    pub fn selected(&self) -> Option<Row<'_>> {
        self.row(self.selected?)
    }

    pub fn clear_selection(&mut self) {
        self.selected = None;
        self.selection.clear();
    }

    pub fn is_selected(&self, index: usize) -> bool {
        self.selected == Some(index) || self.id(index).is_some_and(|id| self.selection.contains(id))
    }

    pub fn selection_count(&self) -> usize {
        self.selection
            .len()
            .max(usize::from(self.selected.is_some()))
    }

    /// A plain click or arrow key requires no index allocation. Only build
    /// an identity order for ranges after the final batch has arrived.
    fn prepare_selection(&mut self) {
        let order = self.order.get_or_insert_with(|| self.rows.native_order());
        if let Some(old) = self.selected
            && self.selection.is_empty()
        {
            self.selection.select(order, old, SelectionMode::Replace);
        }
    }

    /// Reject offscreen and stale pointer events before any focus changes.
    pub fn accepts(&self, generation: u64, index: usize, visible: usize) -> bool {
        self.generation == generation
            && (self.first..self.first.saturating_add(visible)).contains(&index)
            && self.id(index).is_some()
    }

    fn complete(&self) -> bool {
        !self.loading && self.error.is_none() && !self.rows.is_empty()
    }

    pub fn modify(&mut self, index: usize, add: bool, range: bool) {
        if !self.complete() || self.id(index).is_none() {
            return;
        }
        self.prepare_selection();
        if let Some(order) = &self.order {
            let mode = match (add, range) {
                (true, true) => SelectionMode::AddRange,
                (_, true) => SelectionMode::Extend,
                _ => SelectionMode::Toggle,
            };
            self.selection.select(order, index, mode);
            self.selected = if order
                .id(index)
                .is_some_and(|id| self.selection.contains(id))
            {
                Some(index)
            } else {
                order
                    .ids()
                    .iter()
                    .position(|&id| self.selection.contains(id))
            };
        }
    }

    pub fn select_bulk(&mut self, invert: bool) {
        if !self.complete() {
            return;
        }
        self.prepare_selection();
        if let Some(order) = &self.order {
            if invert {
                self.selection.invert(order);
            } else {
                self.selection.select_all(order);
            }
            self.selected = self
                .selection
                .focus()
                .and_then(|id| order.ids().iter().position(|&x| x == id));
        }
    }

    pub fn focus(&mut self, index: usize, extend: bool, visible: usize, columns: usize) {
        if self.id(index).is_none() {
            return;
        }
        if extend {
            if !self.complete() {
                return;
            }
            self.modify(index, false, true);
        } else {
            self.selection.clear();
            self.selected = Some(index);
        }
        let stride = columns.max(1);
        if index < self.first {
            self.first = index - index % stride;
        } else if index >= self.first.saturating_add(visible.max(1)) {
            let offset = (index - self.first) / stride;
            self.first += (offset + 1).saturating_sub((visible / stride).max(1)) * stride;
        }
    }

    pub fn move_by(
        &mut self,
        back: bool,
        step: usize,
        extend: bool,
        visible: usize,
        columns: usize,
    ) {
        let next = match self.selected {
            None => self.first,
            Some(i) if back => i.saturating_sub(step),
            Some(i) => i
                .saturating_add(step)
                .min(self.rows.len().saturating_sub(1)),
        };
        self.focus(next, extend, visible, columns);
    }

    pub fn sorting(&self) -> bool {
        !self.loading
            && self
                .active
                .as_ref()
                .is_some_and(|flag| !flag.load(Ordering::Relaxed))
    }

    /// Only a result from the current generation may replace hit targets.
    /// Selection bits use source IDs, so only the focus position needs remapping.
    fn publish_order(
        &mut self,
        generation: u64,
        order: Option<Order>,
        descending: Option<bool>,
    ) -> bool {
        if generation != self.generation {
            return false;
        }
        let focus = self.selected.and_then(|i| self.id(i));
        self.generation = self.generation.wrapping_add(1);
        self.order = order;
        self.descending = descending;
        self.selected = focus.and_then(|id| match &self.order {
            Some(order) => order.ids().iter().position(|&x| x == id),
            None => Some(id.index()),
        });
        self.first = self.selected.unwrap_or(0);
        true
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
        let next = self.row(index)?.enter(current);
        self.selection.clear();
        self.selected = Some(index);
        next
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
            if names > MAX_NAMES || count + rows.len() >= MAX_ROWS {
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
    /// Share the cancellation slot with enumeration. Changing locations during
    /// sorting queues only the newest read and discards the old job's result.
    pub(super) fn sort_by_name(&mut self, ctx: &mut ViewContext<Self>) {
        let state = &mut self.listing;
        if state.loading
            || state.active.is_some()
            || state.rows.is_empty()
            || self.tabs.current().location().drives()
        {
            return;
        }
        let generation = state.generation;
        if state.descending == Some(true) {
            state.publish_order(generation, None, None);
            self.mouse
                .get_mut()
                .retain(|a, _| !matches!(a, Action::Row(..)));
            return;
        }
        let descending = state.descending.is_some();
        let rows = state.rows.clone();
        let flag = Arc::new(AtomicBool::new(false));
        state.active = Some(flag.clone());
        ctx.spawn(
            async move {
                rows.order(
                    &Query {
                        descending,
                        ..Query::default()
                    },
                    &flag,
                )
            },
            move |shell, result, ctx| {
                let state = &mut shell.listing;
                if state
                    .active
                    .take()
                    .is_some_and(|token| token.load(Ordering::Relaxed))
                    || generation != state.generation
                {
                    shell.fetch(None, ctx);
                    return;
                }
                match result {
                    Ok(order) => {
                        state.publish_order(generation, Some(order), Some(descending));
                        shell
                            .mouse
                            .get_mut()
                            .retain(|a, _| !matches!(a, Action::Row(..)));
                    }
                    Err(error) => state.error = Some(error),
                }
                if std::mem::take(&mut state.changed_during_sort) {
                    shell.refresh(ctx);
                }
                ctx.notify();
            },
        );
    }

    fn retire_rows(&mut self, ctx: &mut ViewContext<Self>) {
        if self.listing.rows.len() > BATCH {
            // Do not free thousands of native names on the event loop. There can
            // only be another large list after a worker has delivered more batches.
            let retired = std::mem::take(&mut self.listing.rows);
            ctx.spawn(async move { drop(retired) }, |_, (), _| {});
        }
    }

    pub(super) fn reload(&mut self, ctx: &mut ViewContext<Self>) {
        self.retire_rows(ctx);
        self.listing
            .reset(self.tabs.current().location().browsable());
        self.mouse
            .get_mut()
            .retain(|a, _| !matches!(a, Action::Row(..)));
        self.fetch(None, ctx);
    }

    /// Backpressure is one batch. A click during a read replaces the pending
    /// location and cancels the cursor without queuing another worker.
    fn fetch(
        &mut self,
        cursor: Option<(Entries, Option<SystemTime>)>,
        ctx: &mut ViewContext<Self>,
    ) {
        let state = &mut self.listing;
        if !state.loading || state.active.is_some() {
            return;
        }
        let location = self.tabs.current().location().clone();
        let read: Reader = self.reader;
        let stamp = self.stamp;
        let cancel = Arc::new(AtomicBool::new(false));
        state.active = Some(cancel.clone());
        let used = state.names;
        let count = state.rows.len();
        ctx.spawn(
            async move {
                let (cursor, baseline) = match cursor {
                    Some(open) => open,
                    None => {
                        // Take the sample before opening the stream. A change during
                        // any batch must still be visible to the first quiet poll.
                        let baseline = refresh::baseline(stamp, &location, &cancel);
                        (read(&location, &cancel)?, baseline)
                    }
                };
                Batch::read(cursor, &cancel, used, count).map(|batch| (batch, baseline))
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
                    Ok((batch, baseline)) => {
                        if let Err(error) = state.rows.append(batch.rows) {
                            state.loading = false;
                            state.error = Some(error);
                            ctx.notify();
                            return;
                        }
                        state.names = batch.names;
                        state.loading = batch.next.is_some();
                        // Avoid repainting the same first page for each offscreen batch.
                        let publish = !state.loading
                            || state.first + shell.visible.get() >= count
                            || state.rows.len().is_multiple_of(8192);
                        if let Some(cursor) = batch.next {
                            shell.fetch(Some((cursor, baseline)), ctx);
                        } else {
                            shell.watch_directory(baseline, ctx);
                        }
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
    use ferric_core::{Entry, EntryKind, Place};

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
        let mut rows = Rows::default();
        rows.append(first.rows)?;
        rows.append(second.rows)?;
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
        assert_eq!(
            (0..page.len())
                .filter_map(|i| page.get(i))
                .filter(|row| row.name.to_str().is_none())
                .count(),
            2
        );
        Ok(())
    }

    #[test]
    fn reordered_selection_keeps_ids_and_rejects_stale_actions() -> Result<(), ReadError> {
        let mut state = Listing::default();
        let mut page = Page::default();
        for name in ["file10", "file2", "file3"] {
            page.push(Entry {
                name: name.into(),
                kind: EntryKind::Folder,
            })?;
        }
        state.rows.append(page)?;
        state.focus(0, false, 2, 1);
        state.focus(1, true, 2, 1);
        let sorted = state
            .rows
            .order(&Query::default(), &AtomicBool::new(false))?;
        assert!(state.publish_order(0, Some(sorted), Some(false)));
        assert_eq!(state.selected().ok_or(ReadError::Missing)?.name, "file2");
        assert_eq!(state.selection_count(), 2);
        assert!(state.is_selected(0) && !state.is_selected(1) && state.is_selected(2));
        let here = Location::section(Place::Documents);
        assert!(state.activate(0, 1, &here).is_none());
        assert!(state.activate(1, 1, &here).is_some());
        assert_eq!(state.selected().ok_or(ReadError::Missing)?.name, "file3");
        assert_eq!(state.selection_count(), 1);
        assert!(state.publish_order(1, None, None));
        assert!(state.is_selected(2));
        let flag = Arc::new(AtomicBool::new(false));
        state.active = Some(flag.clone());
        state.reset(true);
        assert!(flag.load(Ordering::Relaxed));
        assert!(!state.publish_order(2, Some(Order::default()), Some(true)));
        assert_eq!(state.selection_count(), 0);
        assert!(state.descending.is_none() && state.row(0).is_none());
        Ok(())
    }

    #[test]
    fn grid_movement_tracks_whole_rows_and_bulk_actions_require_complete_listing()
    -> Result<(), ReadError> {
        let mut state = Listing::default();
        state.reset(true);
        let batch = Batch::read(cursor(28), &AtomicBool::new(false), 0, 0)?;
        state.rows.append(batch.rows)?;
        state.select_bulk(false);
        assert_eq!(state.selection_count(), 0);
        assert!(state.order.is_none());
        state.loading = false;
        state.focus(19, false, 20, 5);
        state.move_by(false, 5, true, 20, 5);
        assert_eq!(
            (state.first, state.selected, state.selection_count()),
            (5, Some(24), 6)
        );
        state.move_by(false, 5, true, 20, 5);
        assert_eq!(
            (state.first, state.selected, state.selection_count()),
            (10, Some(27), 9)
        );
        state.select_bulk(true);
        assert_eq!(state.selection_count(), 19);
        assert!(!state.is_selected(27));
        state.select_bulk(false);
        assert_eq!(state.selection_count(), 28);
        state.select_bulk(true);
        assert!(state.selected().is_none());
        assert_eq!(state.selection_count(), 0);
        state.focus(0, false, 20, 5);
        assert_eq!(state.first, 0);
        Ok(())
    }

    #[test]
    fn stale_targets_and_incomplete_snapshots_cannot_modify_selection() -> Result<(), ReadError> {
        let mut state = Listing::default();
        state
            .rows
            .append(Batch::read(cursor(8), &AtomicBool::new(false), 0, 0)?.rows)?;
        state.first = 2;
        state.focus(3, false, 3, 1);
        assert!(state.accepts(0, 2, 3) && state.accepts(0, 4, 3));
        assert!(!state.accepts(1, 3, 3) && !state.accepts(0, 5, 3) && !state.accepts(0, 1, 3));
        assert!(!state.accepts(0, 8, 20));
        state.error = Some(ReadError::Limit);
        state.select_bulk(false);
        state.select_bulk(true);
        state.modify(4, true, false);
        state.focus(4, true, 3, 1);
        assert_eq!((state.selected, state.selection_count()), (Some(3), 1));
        assert!(state.order.is_none());
        state.error = None;
        state.modify(5, true, false);
        assert_eq!(state.selection_count(), 2);
        state.modify(7, true, true);
        assert_eq!(state.selection_count(), 4);
        state.modify(3, true, false);
        assert!(!state.is_selected(3));
        assert_eq!((state.selected, state.selection_count()), (Some(5), 3));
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
        state.rows.append(batch.rows)?;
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

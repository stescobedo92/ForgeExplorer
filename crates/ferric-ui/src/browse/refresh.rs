//! One cancellable timer per visible folder. Rebuild only on a change.
use super::{
    Action, Arc, AtomicBool, Batch, Entries, Location, Order, Ordering, Query, ReadError, Rows,
    Shell, SystemTime, ViewContext,
};
use std::time::Duration;
use warpui_core::r#async::{SpawnedFutureHandle, Timer};

/// Worker-only probe. Implementations validate the location just as a reader does.
pub type DirectoryStamp = fn(&Location, &AtomicBool) -> Result<SystemTime, ReadError>;

pub(super) fn baseline(
    stamp: DirectoryStamp,
    location: &Location,
    cancel: &AtomicBool,
) -> Option<SystemTime> {
    if location.drives() {
        return None;
    }
    stamp(location, cancel).ok()
}

pub(super) struct Watch {
    cancel: Arc<AtomicBool>,
    task: SpawnedFutureHandle,
}

impl Drop for Watch {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
        self.task.abort();
    }
}

struct Debounce {
    last: Option<SystemTime>,
    changes: u8,
}

impl Debounce {
    fn new(last: Option<SystemTime>) -> Self {
        Self { last, changes: 0 }
    }

    fn interval(&self) -> Duration {
        if self.last.is_none() && self.changes == 0 {
            Duration::from_secs(2)
        } else {
            Duration::from_millis(500)
        }
    }

    // Reload after one quiet sample, or four changes during sustained writes.
    // Two failures also trigger a new validated read, which can surface removal.
    fn ready(&mut self, sample: Option<SystemTime>) -> bool {
        if sample == self.last {
            return self.changes > 0;
        }
        // A transient baseline failure must not disable the watcher. After
        // recovery rebuild once, since we have no pre-enumeration sample.
        if self.last.is_none() && self.changes == 0 {
            return true;
        }
        self.last = sample;
        self.changes += 1;
        self.changes >= 4
    }
}

/// Retain the visible rows until a complete replacement can be published.
/// Both snapshots obey the same name and row limits as the streaming reader.
struct Snapshot {
    rows: Rows,
    order: Option<Order>,
    names: usize,
}

impl Snapshot {
    fn read(
        cursor: Entries,
        descending: Option<bool>,
        cancel: &AtomicBool,
    ) -> Result<Self, ReadError> {
        let mut rows = Rows::default();
        let mut names = 0;
        let mut next = Some(cursor);
        while let Some(cursor) = next {
            let batch = Batch::read(cursor, cancel, names, rows.len())?;
            names = batch.names;
            rows.append(batch.rows)?;
            next = batch.next;
        }
        let order = descending
            .map(|descending| {
                rows.order(
                    &Query {
                        descending,
                        ..Query::default()
                    },
                    cancel,
                )
            })
            .transpose()?;
        Ok(Self { rows, order, names })
    }
}

impl Shell {
    pub(super) fn watch_directory(
        &mut self,
        time: Option<SystemTime>,
        ctx: &mut ViewContext<Self>,
    ) {
        let location = self.tabs.current().location().clone();
        if location.drives() {
            return;
        }
        let probe = self.stamp;
        let cancel = Arc::new(AtomicBool::new(false));
        let flag = cancel.clone();
        let task = ctx.spawn(
            async move {
                let mut debounce = Debounce::new(time);
                loop {
                    Timer::after(debounce.interval()).await;
                    if flag.load(Ordering::Relaxed) || debounce.ready(probe(&location, &flag).ok())
                    {
                        break flag;
                    }
                }
            },
            |shell, token, ctx| {
                let state = &mut shell.listing;
                // A completed callback may already be queued when a tab changes.
                // Sorting changes row generations, but not the watched location.
                if !state
                    .watch
                    .as_ref()
                    .is_some_and(|w| Arc::ptr_eq(&w.cancel, &token))
                {
                    return;
                }
                state.watch = None;
                if state.sorting() {
                    state.changed_during_sort = true;
                } else {
                    shell.refresh(ctx);
                }
            },
        );
        self.listing.watch = Some(Watch { cancel, task });
    }

    pub(super) fn refresh(&mut self, ctx: &mut ViewContext<Self>) {
        let location = self.tabs.current().location().clone();
        let read = self.reader;
        let stamp = self.stamp;
        let state = &mut self.listing;
        let descending = state.descending;
        let cancel = Arc::new(AtomicBool::new(false));
        state.loading = true;
        state.active = Some(cancel.clone());
        ctx.spawn(
            async move {
                let time = baseline(stamp, &location, &cancel);
                let rows = Snapshot::read(read(&location, &cancel)?, descending, &cancel)?;
                Ok((rows, time))
            },
            move |shell, result, ctx| {
                let state = &mut shell.listing;
                if state
                    .active
                    .take()
                    .is_some_and(|flag| flag.load(Ordering::Relaxed))
                {
                    // A completed result can race with navigation. Retire its
                    // potentially large native-name pages off the event loop.
                    if let Ok((snapshot, _)) = result {
                        ctx.spawn(async move { drop(snapshot) }, |_, (), _| {});
                    }
                    shell.fetch(None, ctx);
                    return;
                }
                let first = state.first;
                shell.retire_rows(ctx);
                let state = &mut shell.listing;
                state.reset(false);
                shell
                    .mouse
                    .get_mut()
                    .retain(|a, _| !matches!(a, Action::Row(..)));
                match result {
                    Ok((snapshot, baseline)) => {
                        state.first =
                            first.min(snapshot.rows.len().saturating_sub(shell.visible.get()));
                        state.rows = snapshot.rows;
                        state.order = snapshot.order;
                        state.names = snapshot.names;
                        state.descending = descending;
                        shell.watch_directory(baseline, ctx);
                    }
                    Err(error) => state.error = Some(error),
                }
                ctx.notify();
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferric_core::{Entry, EntryKind, Place, directory::PAGE_SIZE};

    fn timestamp(second: u64) -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_secs(second)
    }

    #[test]
    fn waits_for_quiet_even_when_the_clock_moves_back() {
        let mut samples = Debounce::new(Some(timestamp(5)));
        for _ in 0..10 {
            assert!(!samples.ready(Some(timestamp(5))));
        }
        assert!(!samples.ready(Some(timestamp(4))));
        assert!(!samples.ready(Some(timestamp(3))));
        assert!(samples.ready(Some(timestamp(3))));
    }

    #[test]
    fn removal_and_continuous_updates_cannot_starve_the_view() {
        let mut missing = Debounce::new(Some(timestamp(0)));
        assert!(!missing.ready(None));
        assert!(missing.ready(None));
        let mut active = Debounce::new(Some(timestamp(0)));
        for i in 1..=4 {
            assert_eq!(active.ready(Some(timestamp(i))), i == 4);
        }
    }

    #[test]
    fn drive_overview_never_polls_a_directory() {
        let cancel = AtomicBool::new(false);
        let probe: DirectoryStamp = |_, _| Ok(timestamp(1));
        assert_eq!(
            baseline(probe, &Location::section(Place::Computer), &cancel),
            None
        );
        assert_eq!(
            baseline(probe, &Location::section(Place::Desktop), &cancel),
            Some(timestamp(1))
        );
    }

    #[test]
    fn failed_initial_probe_backs_off_and_rechecks_after_recovery() -> Result<(), ReadError> {
        let cancel = AtomicBool::new(false);
        let probe: DirectoryStamp = |_, _| Err(ReadError::Unavailable);
        let initial = baseline(probe, &Location::section(Place::Desktop), &cancel);
        let snapshot = Snapshot::read(entries(1), None, &cancel)?;
        assert_eq!(snapshot.rows.len(), 1);
        let mut samples = Debounce::new(initial);
        assert_eq!(samples.interval(), Duration::from_secs(2));
        assert!(!samples.ready(None));
        assert!(samples.ready(Some(timestamp(2))));
        Ok(())
    }

    fn entries(count: usize) -> Entries {
        Box::new((0..count).rev().map(|i| {
            Ok(Entry {
                name: format!("Survey {i}").into(),
                kind: EntryKind::File,
            })
        }))
    }

    #[test]
    fn complete_replacements_keep_sort_and_never_publish_partial_reads() -> Result<(), ReadError> {
        let cancel = AtomicBool::new(false);
        let last = format!("Survey {PAGE_SIZE}");
        for (descending, expected) in [
            (None, last.as_str()),
            (Some(false), "Survey 0"),
            (Some(true), last.as_str()),
        ] {
            let snapshot = Snapshot::read(entries(PAGE_SIZE + 1), descending, &cancel)?;
            assert_eq!(snapshot.rows.len(), PAGE_SIZE + 1);
            assert_eq!(snapshot.order.is_some(), descending.is_some());
            let first = match &snapshot.order {
                Some(order) => order.id(0).and_then(|id| snapshot.rows.entry(id)),
                None => snapshot.rows.get(0),
            };
            assert_eq!(first.ok_or(ReadError::Missing)?.name, expected);
        }
        let empty = Snapshot::read(entries(0), Some(false), &cancel)?;
        assert!(empty.rows.is_empty());
        let interrupted = entries(PAGE_SIZE).chain([Err(ReadError::Denied)]);
        assert!(matches!(
            Snapshot::read(Box::new(interrupted), None, &cancel),
            Err(ReadError::Denied)
        ));
        cancel.store(true, Ordering::Relaxed);
        assert!(matches!(
            Snapshot::read(entries(1), None, &cancel),
            Err(ReadError::Cancelled)
        ));
        Ok(())
    }
}

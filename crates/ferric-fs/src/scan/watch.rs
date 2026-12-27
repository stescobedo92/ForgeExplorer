//! Worker-driven directory polling. No OS notification handles, event queue,
//! recursive walking or retained directory pins. A poll reports snapshots of
//! names, kinds, file sizes and mtimes. Changes between samples can be missed.
use super::{Scan, check, scan};
use ferric_core::{
    Location, ReadError,
    directory::{Directory, MetadataLevel, Order, PAGE_SIZE, Query},
};
use std::{
    sync::atomic::AtomicBool,
    time::{Duration, Instant},
};

struct Snapshot {
    rows: Directory,
    order: Order,
}

impl Snapshot {
    fn read(mut cursor: Scan, cancelled: &AtomicBool) -> Result<Self, ReadError> {
        let mut rows = Directory::default();
        while let Some(page) = cursor.next_page(cancelled)? {
            rows.append(page)?;
        }
        let order = rows.order(&Query::default(), cancelled)?;
        Ok(Self { rows, order })
    }

    // Compare native values in deterministic order. Directory iteration order
    // alone is not a change, and a hash collision cannot hide a replacement.
    fn same(&self, other: &Self, cancelled: &AtomicBool) -> Result<bool, ReadError> {
        if self.rows.len() != other.rows.len() {
            return Ok(false);
        }
        for (i, (&a, &b)) in self.order.ids().iter().zip(other.order.ids()).enumerate() {
            if i.is_multiple_of(PAGE_SIZE) {
                check(cancelled)?;
            }
            if self.rows.entry(a) != other.rows.entry(b) {
                return Ok(false);
            }
        }
        Ok(true)
    }
}

/// Use only for the active location. A new snapshot starts a new ID generation.
pub struct Watch {
    location: Location,
    previous: Option<Snapshot>,
    last: Option<Instant>,
    changes: u8,
}

impl Watch {
    pub const INTERVAL: Duration = Duration::from_millis(500);

    pub fn new(location: Location) -> Self {
        Self {
            location,
            previous: None,
            last: None,
            changes: 0,
        }
    }

    /// Poll on a worker. The first successful poll returns the initial snapshot.
    /// Coalesce changes until one quiet sample, or four changed samples under
    /// continuous activity. A complete scan costs O(n log n) comparisons.
    pub fn poll(&mut self, cancelled: &AtomicBool) -> Result<Option<Directory>, ReadError> {
        self.sample(Instant::now(), cancelled, |location| {
            scan(location, MetadataLevel::Details, cancelled)
        })
    }

    pub(super) fn sample(
        &mut self,
        now: Instant,
        cancelled: &AtomicBool,
        open: impl FnOnce(&Location) -> Result<Scan, ReadError>,
    ) -> Result<Option<Directory>, ReadError> {
        check(cancelled)?;
        if self
            .last
            .is_some_and(|last| now.saturating_duration_since(last) < Self::INTERVAL)
        {
            return Ok(None);
        }
        self.last = Some(now);
        let next = Snapshot::read(open(&self.location)?, cancelled)?;
        let changed = match &self.previous {
            Some(previous) => !previous.same(&next, cancelled)?,
            None => false,
        };
        check(cancelled)?;
        if changed {
            self.changes += 1;
        }
        let publish =
            self.previous.is_none() || self.changes >= 4 || (!changed && self.changes > 0);
        if publish {
            self.changes = 0;
        }
        let output = publish.then(|| next.rows.clone());
        self.previous = Some(next);
        Ok(output)
    }
}

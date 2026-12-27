//! Append-only snapshots for a single directory generation. Entry IDs survive
//! sorting and filtering, never a refresh. They confer no filesystem authority.

mod order;
mod selection;
#[cfg(test)]
mod tests;
pub use order::{Filter, Group, GroupBy, GroupKey, Order, Query, SortBy};
pub use selection::{Selection, SelectionMode};

use crate::{Entry, EntryKind, Location, ReadError};
use std::{ffi::OsStr, sync::Arc, time::SystemTime};

pub const PAGE_SIZE: usize = 512;
pub const MAX_ROWS: usize = 131_072;
pub const MAX_NAMES: usize = 16 * 1024 * 1024;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum MetadataLevel {
    #[default]
    Basic,
    Details,
}

/// Optional observations from a no-follow enumeration. Missing data stays
/// unknown. Never use this cached information to authorize an operation.
#[derive(Clone, Copy, Default, Eq, PartialEq)]
pub struct Details {
    pub size: Option<u64>,
    pub modified: Option<SystemTime>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct EntryId(u32);

impl EntryId {
    pub fn index(self) -> usize {
        self.0 as usize
    }
}

#[derive(Clone, Copy, Eq, PartialEq)]
pub struct Row<'a> {
    pub name: &'a OsStr,
    pub kind: EntryKind,
    pub details: Option<&'a Details>,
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

// Keep valid UTF-8 together. Odd native names retain their original OsString,
// avoiding both lossy conversions and unsafe reconstruction of encoded bytes.
enum Slot {
    Text {
        bytes: std::ops::Range<u32>,
        kind: EntryKind,
    },
    Native(u32),
}

#[derive(Default)]
pub struct Page {
    slots: Vec<Slot>,
    text: String,
    native: Vec<Entry>,
    details: Vec<Option<Details>>,
    bytes: usize,
}

impl Page {
    pub fn len(&self) -> usize {
        self.slots.len()
    }

    pub fn is_empty(&self) -> bool {
        self.slots.is_empty()
    }

    pub fn name_bytes(&self) -> usize {
        self.bytes
    }

    pub fn push(&mut self, entry: Entry) -> Result<(), ReadError> {
        self.push_with_details(entry, None)
    }

    /// O(name bytes) amortized. Basic pages allocate no metadata side table.
    pub fn push_with_details(
        &mut self,
        entry: Entry,
        details: Option<Details>,
    ) -> Result<(), ReadError> {
        if self.len() >= PAGE_SIZE || entry.name.len() > MAX_NAMES - self.bytes {
            return Err(ReadError::Limit);
        }
        self.bytes += entry.name.len();
        let slot = if let Some(name) = entry.name.to_str() {
            let start = self.text.len() as u32;
            self.text.push_str(name);
            Slot::Text {
                bytes: start..self.text.len() as u32,
                kind: entry.kind,
            }
        } else {
            let index = self.native.len() as u32;
            self.native.push(entry);
            Slot::Native(index)
        };
        if details.is_some() || !self.details.is_empty() {
            self.details.resize(self.len(), None);
            self.details.push(details);
        }
        self.slots.push(slot);
        Ok(())
    }

    pub fn get(&self, index: usize) -> Option<Row<'_>> {
        let (name, kind) = match self.slots.get(index)? {
            Slot::Text { bytes, kind } => (
                OsStr::new(self.text.get(bytes.start as usize..bytes.end as usize)?),
                *kind,
            ),
            Slot::Native(i) => {
                let entry = self.native.get(*i as usize)?;
                (entry.name.as_os_str(), entry.kind)
            }
        };
        Some(Row {
            name,
            kind,
            details: self.details.get(index).and_then(Option::as_ref),
        })
    }
}

/// O(pages) clone, O(1) lookup. A worker can process an immutable prefix
/// while the UI appends pages from the same generation.
#[derive(Clone, Default)]
pub struct Directory {
    pages: Vec<Arc<Page>>,
    count: usize,
    names: usize,
}

impl Directory {
    /// Every non-final page is full, so an ID maps directly to its row.
    pub fn append(&mut self, page: Page) -> Result<(), ReadError> {
        if page.is_empty() {
            return Ok(());
        }
        if !self.count.is_multiple_of(PAGE_SIZE)
            || page.len() > MAX_ROWS - self.count
            || page.name_bytes() > MAX_NAMES - self.names
        {
            return Err(ReadError::Limit);
        }
        self.count += page.len();
        self.names += page.name_bytes();
        self.pages.push(Arc::new(page));
        Ok(())
    }

    pub fn len(&self) -> usize {
        self.count
    }
    pub fn is_empty(&self) -> bool {
        self.count == 0
    }
    pub fn name_bytes(&self) -> usize {
        self.names
    }

    pub fn get(&self, index: usize) -> Option<Row<'_>> {
        self.pages.get(index / PAGE_SIZE)?.get(index % PAGE_SIZE)
    }

    pub fn id(&self, index: usize) -> Option<EntryId> {
        (index < self.count).then_some(EntryId(index as u32))
    }

    pub fn entry(&self, id: EntryId) -> Option<Row<'_>> {
        self.get(id.index())
    }
}

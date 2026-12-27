//! Pull one bounded page at a time on a worker. There is no producer queue.
mod watch;
use super::{Records, check, open};
use ferric_core::{
    Location, ReadError,
    directory::{MAX_NAMES, MAX_ROWS, MetadataLevel, PAGE_SIZE, Page},
};
use std::sync::atomic::AtomicBool;
pub use watch::Watch;

#[cfg(all(test, any(windows, target_os = "linux", target_os = "macos")))]
mod tests;

pub struct Scan {
    cursor: Option<Records>,
    count: usize,
    bytes: usize,
}

/// Uses the exact same root checks, drive validation and directory pins as list.
pub fn scan(
    location: &Location,
    level: MetadataLevel,
    cancelled: &AtomicBool,
) -> Result<Scan, ReadError> {
    open(location, level, cancelled).map(Scan::new)
}

impl Scan {
    fn new(cursor: Records) -> Self {
        Self {
            cursor: Some(cursor),
            count: 0,
            bytes: 0,
        }
    }

    /// O(page + name bytes). Cancellation, an error or exhaustion closes the
    /// cursor immediately. A failed page is never published, even if partially read.
    pub fn next_page(&mut self, cancelled: &AtomicBool) -> Result<Option<Page>, ReadError> {
        let Some(mut cursor) = self.cursor.take() else {
            return Ok(None);
        };
        let mut page = Page::default();
        while page.len() < PAGE_SIZE {
            check(cancelled)?;
            let item = cursor.next();
            check(cancelled)?;
            let Some(item) = item else {
                return Ok((!page.is_empty()).then_some(page));
            };
            let (entry, details) = item?;
            if self.count >= MAX_ROWS || entry.name.len() > MAX_NAMES - self.bytes {
                return Err(ReadError::Limit);
            }
            self.count += 1;
            self.bytes += entry.name.len();
            page.push_with_details(entry, details)?;
        }
        check(cancelled)?;
        self.cursor = Some(cursor);
        Ok(Some(page))
    }
}

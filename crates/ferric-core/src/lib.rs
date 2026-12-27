//! Pure window and tab state. Launching the shell never resolves a path.
//! Section names below are destinations in the UI, not permission to read a directory.

pub mod directory;
mod listing;
pub use listing::{Entries, Entry, EntryKind, Location, ReadError, Reader};
use std::collections::VecDeque;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Place {
    #[default]
    Home,
    Desktop,
    Downloads,
    Documents,
    Pictures,
    Music,
    Videos,
    Computer,
    Network,
    Trash,
}

impl Place {
    pub const SHORTCUTS: [Self; 6] = [
        Self::Desktop,
        Self::Downloads,
        Self::Documents,
        Self::Pictures,
        Self::Music,
        Self::Videos,
    ];

    pub const NAVIGATION: [Self; 10] = [
        Self::Home,
        Self::Desktop,
        Self::Downloads,
        Self::Documents,
        Self::Pictures,
        Self::Music,
        Self::Videos,
        Self::Computer,
        Self::Network,
        Self::Trash,
    ];
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tab {
    current: Location,
    back: VecDeque<Location>,
    forward: VecDeque<Location>,
}

impl Tab {
    pub fn place(&self) -> Place {
        self.current.place()
    }
    pub fn location(&self) -> &Location {
        &self.current
    }
    pub fn can_go_back(&self) -> bool {
        !self.back.is_empty()
    }
    pub fn can_go_forward(&self) -> bool {
        !self.forward.is_empty()
    }

    /// O(1) amortized. Only commit an actual change and discard stale forward history.
    pub fn visit(&mut self, next: Place) {
        self.navigate(Location::section(next));
    }

    /// O(path length) for a path comparison. History shares immutable path buffers.
    pub fn navigate(&mut self, next: Location) {
        if self.current != next {
            self.back
                .push_back(std::mem::replace(&mut self.current, next));
            self.forward.clear();
        }
    }

    /// O(1) amortized. Preserve forward history until the next new destination.
    pub fn back(&mut self) {
        if let Some(prev) = self.back.pop_back() {
            self.forward
                .push_back(std::mem::replace(&mut self.current, prev));
        }
    }

    /// O(1) amortized.
    pub fn forward(&mut self) {
        if let Some(next) = self.forward.pop_back() {
            self.back
                .push_back(std::mem::replace(&mut self.current, next));
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CloseResult {
    KeepWindow,
    CloseWindow,
}

/// The last active tab remains alive until the native close request succeeds.
pub struct Tabs {
    entries: Vec<Tab>,
    active: usize,
    closed: VecDeque<Tab>,
}

impl Default for Tabs {
    fn default() -> Self {
        Self {
            entries: vec![Tab::default()],
            active: 0,
            closed: VecDeque::new(),
        }
    }
}

impl Tabs {
    pub fn entries(&self) -> &[Tab] {
        &self.entries
    }
    pub fn selected(&self) -> usize {
        self.active
    }
    pub fn current(&self) -> &Tab {
        &self.entries[self.active]
    }
    pub fn current_mut(&mut self) -> &mut Tab {
        &mut self.entries[self.active]
    }

    /// Amortized O(1). A new tab starts with independent history.
    pub fn open(&mut self, place: Place) {
        self.active = self.entries.len();
        self.entries.push(Tab {
            current: Location::section(place),
            ..Default::default()
        });
    }

    /// O(1). A stale selection is ignored.
    pub fn select(&mut self, index: usize) {
        if index < self.entries.len() {
            self.active = index;
        }
    }

    /// O(1) in either direction, with wraparound.
    pub fn cycle(&mut self, reverse: bool) {
        let len = self.entries.len();
        self.active = if reverse {
            self.active.checked_sub(1).unwrap_or(len - 1)
        } else {
            (self.active + 1) % len
        };
    }

    /// O(n) shift of tab handles. Keep the selected tab stable when a sibling closes.
    pub fn close(&mut self, index: usize) -> CloseResult {
        if index >= self.entries.len() {
            return CloseResult::KeepWindow;
        }
        if self.entries.len() == 1 {
            return CloseResult::CloseWindow;
        }
        const MAX_REOPEN: usize = 32;
        if self.closed.len() == MAX_REOPEN {
            self.closed.pop_front();
        }
        self.closed.push_back(self.entries.remove(index));
        if index < self.active || self.active == self.entries.len() {
            self.active -= 1;
        }
        CloseResult::KeepWindow
    }

    /// O(1) amortized. Restore the last closed tab with its own session history.
    pub fn reopen(&mut self) {
        if let Some(tab) = self.closed.pop_back() {
            self.active = self.entries.len();
            self.entries.push(tab);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Place::*;

    #[test]
    fn history_is_local_and_new_navigation_discards_forward() {
        let mut tabs = Tabs::default();
        tabs.current_mut().visit(Desktop);
        tabs.current_mut().visit(Downloads);
        tabs.open(Pictures);
        assert!(!tabs.current().can_go_back());
        tabs.cycle(true);
        tabs.current_mut().back();
        assert_eq!(tabs.current().place(), Desktop);
        tabs.current_mut().visit(Desktop);
        assert!(tabs.current().can_go_forward());
        tabs.current_mut().forward();
        assert_eq!(tabs.current().place(), Downloads);
        tabs.current_mut().back();
        tabs.current_mut().visit(Music);
        tabs.current_mut().forward();
        assert_eq!(tabs.current().place(), Music);
        tabs.cycle(false);
        assert_eq!(tabs.current().place(), Pictures);
    }

    #[test]
    fn close_preserves_the_selected_sibling_and_reopens_history() {
        let mut tabs = Tabs::default();
        tabs.open(Pictures);
        tabs.current_mut().visit(Videos);
        tabs.open(Trash);
        assert_eq!(tabs.close(0), CloseResult::KeepWindow);
        assert_eq!(tabs.current().place(), Trash);
        tabs.close(0);
        tabs.reopen();
        assert_eq!(tabs.current().place(), Videos);
        tabs.current_mut().back();
        assert_eq!(tabs.current().place(), Pictures);
        tabs.close(1);
        assert_eq!(tabs.selected(), 0);
        assert_eq!(tabs.close(0), CloseResult::CloseWindow);
        assert_eq!(tabs.current().place(), Trash);
    }

    #[test]
    fn stale_actions_cannot_invalidate_selection() {
        let mut tabs = Tabs::default();
        tabs.select(usize::MAX);
        assert_eq!(tabs.close(usize::MAX), CloseResult::KeepWindow);
        tabs.reopen();
        tabs.current_mut().back();
        assert_eq!(tabs.current().place(), Home);
        for _ in 0..100 {
            tabs.open(Computer);
            tabs.cycle(false);
            assert_eq!(tabs.current().place(), Home);
            tabs.cycle(true);
            tabs.close(1);
        }
        assert_eq!(tabs.closed.len(), 32);
        for _ in 0..40 {
            tabs.reopen();
        }
        assert_eq!(tabs.entries().len(), 33);
    }
}

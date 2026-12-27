use super::{EntryId, Order};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SelectionMode {
    Replace,
    Toggle,
    Extend,
    AddRange,
}

/// Per-generation bitset. Clear on navigation or refresh. Range selection
/// follows the visible order, even if the order changed after the anchor click.
#[derive(Default)]
pub struct Selection {
    bits: Vec<u64>,
    focus: Option<EntryId>,
    anchor: Option<EntryId>,
    count: usize,
}

impl Selection {
    pub fn focus(&self) -> Option<EntryId> {
        self.focus
    }
    pub fn len(&self) -> usize {
        self.count
    }
    pub fn is_empty(&self) -> bool {
        self.count == 0
    }
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    pub fn contains(&self, id: EntryId) -> bool {
        self.bits
            .get(id.index() / 64)
            .is_some_and(|word| word & (1 << (id.index() % 64)) != 0)
    }

    fn set(&mut self, id: EntryId, value: bool) {
        if self.contains(id) == value {
            return;
        }
        let slot = id.index() / 64;
        if slot >= self.bits.len() {
            self.bits.resize(slot + 1, 0);
        }
        self.bits[slot] ^= 1 << (id.index() % 64);
        if value {
            self.count += 1;
        } else {
            self.count -= 1;
        }
    }

    /// An invalid pointer position cannot mutate the selection. Range lookup
    /// takes O(visible rows). An absent or filtered anchor starts a new range.
    pub fn select(&mut self, order: &Order, index: usize, mode: SelectionMode) -> bool {
        let Some(id) = order.id(index) else {
            return false;
        };
        match mode {
            SelectionMode::Replace => {
                self.clear();
                self.set(id, true);
                self.anchor = Some(id);
            }
            SelectionMode::Toggle => {
                self.set(id, !self.contains(id));
                self.anchor = Some(id);
            }
            SelectionMode::Extend | SelectionMode::AddRange => {
                let from = self
                    .anchor
                    .and_then(|anchor| order.ids().iter().position(|&x| x == anchor))
                    .unwrap_or(index);
                if mode == SelectionMode::Extend {
                    self.clear();
                }
                self.anchor = order.id(from);
                for &entry in &order.ids()[from.min(index)..=from.max(index)] {
                    self.set(entry, true);
                }
            }
        }
        self.focus = Some(id);
        true
    }

    pub fn select_all(&mut self, order: &Order) {
        self.clear();
        for &id in order.ids() {
            self.set(id, true);
        }
        self.focus = order.id(0);
        self.anchor = self.focus;
    }

    pub fn invert(&mut self, order: &Order) {
        let previous = std::mem::take(self);
        for &id in order.ids() {
            if !previous.contains(id) {
                self.set(id, true);
                self.focus.get_or_insert(id);
            }
        }
        self.anchor = self.focus;
    }

    /// Only IDs in this visible ordering can be acted on.
    pub fn visible<'a>(&'a self, order: &'a Order) -> impl Iterator<Item = EntryId> + 'a {
        order.ids().iter().copied().filter(|&id| self.contains(id))
    }
}

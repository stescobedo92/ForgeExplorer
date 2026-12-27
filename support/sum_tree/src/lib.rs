//! Persistent AVL rope for the row-count and pixel-height projections
//! consumed by WarpUI's table and viewport. Summaries must be associative,
//! and seeking requires monotone accumulated dimensions.
use std::{ops::AddAssign, sync::Arc};

pub trait Item: Clone {
    type Summary: Default + Clone + for<'a> AddAssign<&'a Self::Summary>;
    fn summary(&self) -> Self::Summary;
}

pub trait Dimension<'a, S: 'a>: Default {
    fn add_summary(&mut self, summary: &'a S);
}

impl<'a, S: 'a> Dimension<'a, S> for () {
    fn add_summary(&mut self, _: &'a S) {}
}

#[derive(Clone, Copy)]
pub enum SeekBias {
    Right,
}

#[derive(Clone)]
enum Node<T: Item> {
    Row(T),
    Pair(SumTree<T>, SumTree<T>),
}

#[derive(Clone)]
pub struct SumTree<T: Item> {
    root: Option<Arc<Node<T>>>,
    summary: T::Summary,
    len: usize,
    depth: u32,
}

impl<T: Item> Default for SumTree<T> {
    fn default() -> Self {
        Self {
            root: None,
            summary: T::Summary::default(),
            len: 0,
            depth: 0,
        }
    }
}

impl<T: Item> SumTree<T> {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn summary(&self) -> &T::Summary {
        &self.summary
    }

    /// O(1) aggregate of two adjacent, height-compatible trees.
    fn pair(left: Self, right: Self) -> Self {
        if left.len == 0 {
            return right;
        }
        if right.len == 0 {
            return left;
        }
        let mut summary = left.summary.clone();
        summary += &right.summary;
        Self {
            summary,
            len: left.len + right.len,
            depth: left.depth.max(right.depth) + 1,
            root: Some(Arc::new(Node::Pair(left, right))),
        }
    }

    fn children(&self) -> Option<(&Self, &Self)> {
        match self.root.as_deref()? {
            Node::Pair(left, right) => Some((left, right)),
            Node::Row(_) => None,
        }
    }

    /// O(1) single or double rotation after joining down one spine.
    fn balance(left: Self, right: Self) -> Self {
        if left.depth > right.depth + 1
            && let Some((a, b)) = left.children()
        {
            if b.depth > a.depth
                && let Some((c, d)) = b.children()
            {
                return Self::pair(
                    Self::pair(a.clone(), c.clone()),
                    Self::pair(d.clone(), right),
                );
            }
            return Self::pair(a.clone(), Self::pair(b.clone(), right));
        }
        if right.depth > left.depth + 1
            && let Some((a, b)) = right.children()
        {
            if a.depth > b.depth
                && let Some((c, d)) = a.children()
            {
                return Self::pair(
                    Self::pair(left, c.clone()),
                    Self::pair(d.clone(), b.clone()),
                );
            }
            return Self::pair(Self::pair(left, a.clone()), b.clone());
        }
        Self::pair(left, right)
    }

    /// O(1 + |left depth - right depth|) time and new nodes.
    fn join(left: Self, right: Self) -> Self {
        if left.depth > right.depth + 1
            && let Some((a, b)) = left.children()
        {
            return Self::balance(a.clone(), Self::join(b.clone(), right));
        }
        if right.depth > left.depth + 1
            && let Some((a, b)) = right.children()
        {
            return Self::balance(Self::join(left, a.clone()), b.clone());
        }
        Self::pair(left, right)
    }

    /// O(log n) time and new nodes. All untouched subtrees are shared.
    fn split(&self, at: usize) -> (Self, Self) {
        if at == 0 {
            return (Self::new(), self.clone());
        }
        if at >= self.len {
            return (self.clone(), Self::new());
        }
        let Some((a, b)) = self.children() else {
            return (self.clone(), Self::new());
        };
        if at < a.len {
            let (start, mid) = a.split(at);
            (start, Self::join(mid, b.clone()))
        } else {
            let (mid, end) = b.split(at - a.len);
            (Self::join(a.clone(), mid), end)
        }
    }

    /// O(log n) for a single append.
    pub fn push(&mut self, item: T) {
        self.push_tree(Self {
            summary: item.summary(),
            len: 1,
            depth: 1,
            root: Some(Arc::new(Node::Row(item))),
        });
    }

    /// O(log(n + m)) concatenation.
    pub fn push_tree(&mut self, other: Self) {
        *self = Self::join(std::mem::take(self), other);
    }

    /// O(log n) initialization. The pending stack stores right siblings.
    pub fn cursor<'a, K, V>(&'a self) -> Cursor<'a, T, K, V>
    where
        K: Dimension<'a, T::Summary> + Ord + Clone,
        V: Dimension<'a, T::Summary>,
    {
        let mut cur = Cursor {
            tree: self,
            stack: Vec::with_capacity(self.depth as usize),
            offset: 0,
            key: K::default(),
            start: V::default(),
        };
        cur.descend(self);
        cur
    }
}

impl<T: Item> Extend<T> for SumTree<T> {
    /// O(m + log n) append of m new rows to n existing rows. Combine
    /// equal-sized subtrees like carries in a binary counter.
    fn extend<I: IntoIterator<Item = T>>(&mut self, iter: I) {
        let mut parts: Vec<Self> = Vec::new();
        for item in iter {
            let mut tail = Self::new();
            tail.push(item);
            while parts.last().is_some_and(|p| p.depth == tail.depth) {
                if let Some(head) = parts.pop() {
                    tail = Self::pair(head, tail);
                }
            }
            parts.push(tail);
        }
        self.push_tree(
            parts
                .into_iter()
                .rfold(Self::new(), |tail, head| Self::join(head, tail)),
        );
    }
}

pub struct Cursor<'a, T: Item, K, V> {
    tree: &'a SumTree<T>,
    stack: Vec<&'a SumTree<T>>,
    offset: usize,
    key: K,
    start: V,
}

impl<'a, T: Item, K, V> Cursor<'a, T, K, V>
where
    K: Dimension<'a, T::Summary> + Ord + Clone,
    V: Dimension<'a, T::Summary>,
{
    pub fn start(&self) -> &V {
        &self.start
    }

    pub fn item(&self) -> Option<&'a T> {
        let node = *self.stack.last()?;
        match node.root.as_deref()? {
            Node::Row(value) => Some(value),
            Node::Pair(..) => None,
        }
    }

    /// O(log n) descent to the next leaf.
    fn descend(&mut self, mut node: &'a SumTree<T>) {
        while let Some((left, right)) = node.children() {
            self.stack.push(right);
            node = left;
        }
        if node.len != 0 {
            self.stack.push(node);
        }
    }

    fn advance(&mut self, node: &'a SumTree<T>) {
        self.key.add_summary(node.summary());
        self.start.add_summary(node.summary());
        self.offset += node.len;
    }

    /// O(log n) absolute seek. Right bias skips a whole prefix ending
    /// at the target, including any rows of zero extent there.
    pub fn seek(&mut self, target: &K, _: SeekBias) {
        self.stack.clear();
        self.key = K::default();
        self.start = V::default();
        self.offset = 0;
        let mut node = self.tree;
        while node.len > 0 {
            let mut end = self.key.clone();
            end.add_summary(node.summary());
            if end <= *target {
                self.advance(node);
                break;
            }
            let Some((left, right)) = node.children() else {
                self.stack.push(node);
                break;
            };
            let mut boundary = self.key.clone();
            boundary.add_summary(left.summary());
            if boundary <= *target {
                self.advance(left);
                node = right;
            } else {
                self.stack.push(right);
                node = left;
            }
        }
    }

    /// O(log n) slice from the current cursor to the requested boundary.
    pub fn slice(&mut self, end: &K, bias: SeekBias) -> SumTree<T> {
        let from = self.offset;
        self.seek(end, bias);
        self.tree.split(self.offset).0.split(from).1
    }

    /// O(log n) persistent suffix, including the current row.
    pub fn suffix(&self) -> SumTree<T> {
        self.tree.split(self.offset).1
    }
}

impl<'a, T: Item, K, V> Iterator for Cursor<'a, T, K, V>
where
    K: Dimension<'a, T::Summary> + Ord + Clone,
    V: Dimension<'a, T::Summary>,
{
    type Item = &'a T;

    /// Amortized O(1) per row, O(log n + k) to visit k consecutive rows.
    fn next(&mut self) -> Option<Self::Item> {
        let row = self.item()?;
        let leaf = self.stack.pop()?;
        self.advance(leaf);
        if let Some(sibling) = self.stack.pop() {
            self.descend(sibling);
        }
        Some(row)
    }
}

#[cfg(test)]
mod tests;

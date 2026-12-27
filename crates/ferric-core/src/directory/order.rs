//! Worker-side indexing. The raw entries never move and are never used as
//! formatted strings. Case mapping is Unicode lowercase, not locale collation.
use super::{Directory, EntryId, EntryKind, PAGE_SIZE, ReadError, Row};
use std::{
    cmp::Ordering,
    ffi::OsStr,
    ops::{Range, RangeInclusive},
    sync::atomic::{AtomicBool, Ordering::Relaxed},
    time::{SystemTime, UNIX_EPOCH},
};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum SortBy {
    #[default]
    Name,
    Kind,
    Size,
    Modified,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GroupBy {
    Name,
    Kind,
    Size,
    Modified,
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum GroupKey {
    /// Lowercase ASCII initial, or None for all other initials.
    Name(Option<u8>),
    Kind(EntryKind),
    /// Lower bound of a binary size band, in bytes.
    Size(Option<u64>),
    /// UTC day number relative to 1970-01-01.
    Modified(Option<i64>),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Group {
    pub key: GroupKey,
    pub range: Range<usize>,
}

#[derive(Default)]
pub struct Filter<'a> {
    pub contains: &'a str,
    pub kind: Option<EntryKind>,
    pub size: Option<RangeInclusive<u64>>,
    pub modified: Option<RangeInclusive<SystemTime>>,
}

pub struct Query<'a> {
    pub sort: SortBy,
    pub descending: bool,
    pub folders_first: bool,
    pub group: Option<GroupBy>,
    pub filter: Filter<'a>,
}

impl Default for Query<'_> {
    fn default() -> Self {
        Self {
            sort: SortBy::Name,
            descending: false,
            folders_first: true,
            group: None,
            filter: Filter::default(),
        }
    }
}

#[derive(Default)]
pub struct Order {
    ids: Vec<EntryId>,
    groups: Vec<Group>,
}

impl Order {
    pub fn len(&self) -> usize {
        self.ids.len()
    }
    pub fn is_empty(&self) -> bool {
        self.ids.is_empty()
    }
    pub fn id(&self, index: usize) -> Option<EntryId> {
        self.ids.get(index).copied()
    }
    pub fn ids(&self) -> &[EntryId] {
        &self.ids
    }
    pub fn groups(&self) -> &[Group] {
        &self.groups
    }
}

fn digits(bytes: &[u8]) -> (&[u8], &[u8]) {
    let n = bytes.iter().take_while(|b| b.is_ascii_digit()).count();
    let (number, tail) = bytes.split_at(n);
    let zeros = number.iter().take_while(|&&b| b == b'0').count();
    (&number[zeros..], tail)
}

// Compare significant digit counts first. Never parse integers or floats.
// Leading zeros only break ties after all subsequent tokens have compared equal.
fn natural(mut a: &[u8], mut b: &[u8]) -> Ordering {
    let mut padding = Ordering::Equal;
    while let (Some(&left), Some(&right)) = (a.first(), b.first()) {
        if left.is_ascii_digit() && right.is_ascii_digit() {
            let (x, rest_a) = digits(a);
            let (y, rest_b) = digits(b);
            let cmp = x.len().cmp(&y.len()).then_with(|| x.cmp(y));
            if cmp != Ordering::Equal {
                return cmp;
            }
            padding = padding.then_with(|| (a.len() - rest_a.len()).cmp(&(b.len() - rest_b.len())));
            (a, b) = (rest_a, rest_b);
        } else if left != right {
            return left.cmp(&right);
        } else {
            (a, b) = (&a[1..], &b[1..]);
        }
    }
    a.len().cmp(&b.len()).then(padding)
}

fn fold(name: &OsStr, out: &mut Vec<u8>) {
    let bytes = name.as_encoded_bytes();
    if !bytes.is_ascii()
        && let Some(text) = name.to_str()
    {
        out.extend_from_slice(text.to_lowercase().as_bytes());
    } else {
        // Native names that are not UTF-8 still compare losslessly.
        out.extend(bytes.iter().map(u8::to_ascii_lowercase));
    }
}

impl Filter<'_> {
    fn accepts(&self, row: Row<'_>, name: &[u8], needle: &[u8]) -> bool {
        self.kind.is_none_or(|k| row.kind == k)
            && self.size.as_ref().is_none_or(|r| {
                row.details
                    .and_then(|d| d.size)
                    .is_some_and(|n| r.contains(&n))
            })
            && self.modified.as_ref().is_none_or(|r| {
                row.details
                    .and_then(|d| d.modified)
                    .is_some_and(|t| r.contains(&t))
            })
            && (needle.is_empty() || name.windows(needle.len()).any(|part| part == needle))
    }
}

fn group_key(group: GroupBy, row: Row<'_>, name: &[u8]) -> GroupKey {
    match group {
        GroupBy::Kind => GroupKey::Kind(row.kind),
        GroupBy::Name => GroupKey::Name(name.first().copied().filter(u8::is_ascii_lowercase)),
        GroupBy::Size => GroupKey::Size(row.details.and_then(|d| d.size).map(|size| {
            [
                0,
                1,
                16 * 1024,
                1024 * 1024,
                128 * 1024 * 1024,
                1024 * 1024 * 1024,
            ]
            .into_iter()
            .rev()
            .find(|&n| n <= size)
            .unwrap_or_default()
        })),
        GroupBy::Modified => GroupKey::Modified(row.details.and_then(|d| d.modified).map(|time| {
            const DAY: i128 = 86_400_000_000_000;
            let ns = match time.duration_since(UNIX_EPOCH) {
                Ok(d) => d.as_nanos() as i128,
                Err(e) => -(e.duration().as_nanos() as i128),
            };
            ns.div_euclid(DAY) as i64
        })),
    }
}

fn direction(cmp: Ordering, descending: bool) -> Ordering {
    if descending { cmp.reverse() } else { cmp }
}

fn known_first<T: Ord + Copy>(a: Option<T>, b: Option<T>, descending: bool) -> Ordering {
    match (a, b) {
        (Some(a), Some(b)) => direction(a.cmp(&b), descending),
        _ => b.is_some().cmp(&a.is_some()),
    }
}

fn check(cancel: &AtomicBool) -> Result<(), ReadError> {
    if cancel.load(Relaxed) {
        Err(ReadError::Cancelled)
    } else {
        Ok(())
    }
}

// Short sorted runs followed by cancellable merges. Never change comparator
// semantics halfway through a standard-library sort when a worker is cancelled.
fn sort_ids(
    ids: &mut Vec<EntryId>,
    cancel: &AtomicBool,
    cmp: impl Fn(EntryId, EntryId) -> Ordering,
) -> Result<(), ReadError> {
    const RUN: usize = PAGE_SIZE * 4;
    for run in ids.chunks_mut(RUN) {
        check(cancel)?;
        run.sort_unstable_by(|&a, &b| cmp(a, b));
    }
    if ids.len() <= RUN {
        return check(cancel);
    }
    let mut scratch = Vec::with_capacity(ids.len());
    let mut width = RUN;
    while width < ids.len() {
        scratch.clear();
        for pair in ids.chunks(width * 2) {
            let (mut left, mut right) = pair.split_at(pair.len().min(width));
            while let (Some(&a), Some(&b)) = (left.first(), right.first()) {
                if scratch.len().is_multiple_of(PAGE_SIZE) {
                    check(cancel)?;
                }
                if cmp(a, b).is_le() {
                    scratch.push(a);
                    left = &left[1..];
                } else {
                    scratch.push(b);
                    right = &right[1..];
                }
            }
            scratch.extend_from_slice(left);
            scratch.extend_from_slice(right);
        }
        std::mem::swap(ids, &mut scratch);
        width *= 2;
    }
    check(cancel)
}

impl Directory {
    /// Materialize IDs only when a range operation needs a complete native order.
    pub fn native_order(&self) -> Order {
        Order {
            ids: (0..self.len()).filter_map(|i| self.id(i)).collect(),
            groups: Vec::new(),
        }
    }

    /// O(name bytes + n log n comparisons), O(name bytes + n) temporary space.
    /// Group order is ascending. Folder priority applies within each group.
    /// Missing metadata sorts last and never satisfies a range filter.
    pub fn order(&self, query: &Query<'_>, cancel: &AtomicBool) -> Result<Order, ReadError> {
        check(cancel)?;
        if query.filter.contains.len() > 4096 {
            return Err(ReadError::Limit);
        }
        let needle = query.filter.contains.to_lowercase();
        let mut names = Vec::with_capacity(self.name_bytes());
        let mut keys = Vec::with_capacity(self.len());
        let mut ids = Vec::with_capacity(self.len());
        let mut group_keys = Vec::new();
        for i in 0..self.len() {
            if i.is_multiple_of(PAGE_SIZE) {
                check(cancel)?;
            }
            let row = self.get(i).ok_or(ReadError::Unavailable)?;
            let start = names.len();
            fold(row.name, &mut names);
            let name = &names[start..];
            let end = u32::try_from(names.len()).map_err(|_| ReadError::Limit)?;
            keys.push((end, row.kind));
            if let Some(group) = query.group {
                group_keys.push(group_key(group, row, name));
            }
            if query.filter.accepts(row, name, needle.as_bytes()) {
                ids.push(EntryId(i as u32));
            }
        }
        let name = |i: usize| {
            let start = if i == 0 { 0 } else { keys[i - 1].0 as usize };
            &names[start..keys[i].0 as usize]
        };
        let details = |id| self.entry(id).and_then(|row| row.details);
        sort_ids(&mut ids, cancel, |a, b| {
            let (i, j) = (a.index(), b.index());
            let (ka, kb) = (keys[i].1, keys[j].1);
            let group = group_keys.get(i).cmp(&group_keys.get(j));
            group
                .then_with(|| {
                    let folder = |kind| {
                        query.folders_first && matches!(kind, EntryKind::Drive | EntryKind::Folder)
                    };
                    folder(kb).cmp(&folder(ka))
                })
                .then_with(|| match query.sort {
                    SortBy::Name => Ordering::Equal,
                    SortBy::Kind => direction(ka.cmp(&kb), query.descending),
                    SortBy::Size => known_first(
                        details(a).and_then(|m| m.size),
                        details(b).and_then(|m| m.size),
                        query.descending,
                    ),
                    SortBy::Modified => known_first(
                        details(a).and_then(|m| m.modified),
                        details(b).and_then(|m| m.modified),
                        query.descending,
                    ),
                })
                .then_with(|| direction(natural(name(i), name(j)), query.descending))
                .then_with(|| {
                    self.entry(a)
                        .map(|r| r.name)
                        .cmp(&self.entry(b).map(|r| r.name))
                })
                .then(a.cmp(&b))
        })?;
        let mut groups: Vec<Group> = Vec::new();
        if query.group.is_some() {
            for (i, id) in ids.iter().enumerate() {
                if i.is_multiple_of(PAGE_SIZE) {
                    check(cancel)?;
                }
                let key = group_keys[id.index()];
                if let Some(group) = groups.last_mut().filter(|g| g.key == key) {
                    group.range.end += 1;
                } else {
                    groups.push(Group {
                        key,
                        range: i..i + 1,
                    });
                }
            }
        }
        check(cancel)?;
        Ok(Order { ids, groups })
    }
}

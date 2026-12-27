use super::*;
use SeekBias::Right;

#[derive(Default, Clone)]
pub struct Metrics {
    rows: usize,
    pixels: usize,
}

impl AddAssign<&Metrics> for Metrics {
    fn add_assign(&mut self, other: &Metrics) {
        self.rows += other.rows;
        self.pixels += other.pixels;
    }
}

impl Item for usize {
    type Summary = Metrics;

    fn summary(&self) -> Metrics {
        Metrics {
            rows: 1,
            pixels: *self,
        }
    }
}

#[derive(Default, Clone, Eq, PartialEq, PartialOrd, Ord)]
struct Height(usize);

impl Dimension<'_, Metrics> for Height {
    fn add_summary(&mut self, s: &Metrics) {
        self.0 += s.pixels;
    }
}

impl Dimension<'_, Metrics> for usize {
    fn add_summary(&mut self, s: &Metrics) {
        *self += s.rows;
    }
}

fn check(tree: &SumTree<usize>) {
    assert_eq!(tree.len, tree.summary().rows);
    if let Some((l, r)) = tree.children() {
        assert!(l.depth.abs_diff(r.depth) <= 1);
        assert_eq!(tree.depth, l.depth.max(r.depth) + 1);
        assert_eq!(tree.len, l.len + r.len);
        assert_eq!(
            tree.summary().pixels,
            l.summary().pixels + r.summary().pixels
        );
        check(l);
        check(r);
    }
}

#[test]
fn zero_height_rows_and_exact_edges_follow_right_bias() {
    let mut tree = SumTree::new();
    assert!(tree.cursor::<usize, ()>().item().is_none());
    tree.extend([0, 3, 0, 0, 5, 2, 0]);
    let mut cur = tree.cursor::<Height, usize>();
    for (px, index) in [(0, 1), (2, 1), (3, 4), (8, 5), (10, 7), (100, 7), (1, 1)] {
        cur.seek(&Height(px), Right);
        assert_eq!(*cur.start(), index);
    }
}

#[test]
fn split_and_join_share_rows_without_mutating_the_source() {
    let mut tree = SumTree::new();
    for i in 0..257 {
        tree.push(i);
    }
    for i in 0..=257 {
        let mut cur = tree.cursor::<usize, Height>();
        let mut result = cur.slice(&i, Right);
        assert_eq!(cur.start().0, (0..i).sum::<usize>());
        assert_eq!(cur.next().copied(), (i < 257).then_some(i));
        result.push(500);
        result.push_tree(cur.suffix());
        check(&result);
        assert!(
            result
                .cursor::<usize, ()>()
                .copied()
                .eq((0..i).chain([500]).chain(i + 1..257))
        );
    }
    check(&tree);
    assert!(tree.cursor::<usize, ()>().copied().eq(0..257));
}

#[test]
fn repeated_measurements_match_a_flat_reference() {
    let mut expected = vec![0_usize; 1025];
    let mut tree = SumTree::new();
    tree.extend(expected.iter().copied());
    for tick in 0..512 {
        let start = (tick * 137) % expected.len();
        let end = (start + tick % 31).min(expected.len());
        expected[start..end].fill(tick);
        let mut cur = tree.cursor::<usize, ()>();
        let mut next = cur.slice(&start, Right);
        next.extend(expected[start..end].iter().copied());
        cur.seek(&end, Right);
        next.push_tree(cur.suffix());
        tree = next;
        check(&tree);
        assert!(tree.cursor::<usize, ()>().eq(&expected));
    }
}

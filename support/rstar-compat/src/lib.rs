//! Only WarpUI's rectangle hit map. rstar 0.14 orders floats internally
//! and accepts points by value. This avoids the old heapless 0.8 dependency.
use spatial::primitives::Rectangle as Bounds;
use std::marker::PhantomData;

pub mod primitives {
    #[derive(Clone)]
    pub struct Rectangle<P>(pub(super) P, pub(super) P);

    impl<P> Rectangle<P> {
        pub fn from_corners(low: P, high: P) -> Self {
            Self(low, high)
        }
    }
}

use primitives::Rectangle;

#[derive(Clone)]
pub struct RTree<T>(spatial::RTree<Bounds<[f32; 2]>>, PhantomData<T>);

impl<T> Default for RTree<T> {
    fn default() -> Self {
        Self(spatial::RTree::new(), PhantomData)
    }
}

impl<S: Copy + Into<f32>> RTree<Rectangle<[S; 2]>> {
    /// O(log n) expected insertion, delegated to rstar.
    pub fn insert(&mut self, rect: Rectangle<[S; 2]>) {
        let low = rect.0.map(Into::into);
        let high = rect.1.map(Into::into);
        if low.into_iter().chain(high).all(f32::is_finite) {
            self.0.insert(Bounds::from_corners(low, high));
        }
    }

    /// O(log n) expected, O(n) for heavily overlapping boxes.
    pub fn locate_at_point(&self, point: &[S; 2]) -> Option<&Bounds<[f32; 2]>> {
        let point = point.map(Into::into);
        if !point.into_iter().all(f32::is_finite) {
            return None;
        }
        self.0.locate_at_point(point)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hit_testing_keeps_rect_edges_and_rejects_gaps() {
        let mut map = RTree::default();
        for x in 0_i16..50 {
            map.insert(Rectangle::from_corners([x * 8, 0], [x * 8 + 4, 20]));
        }
        assert!(map.clone().locate_at_point(&[20, 20]).is_some());
        assert!(map.locate_at_point(&[21, 20]).is_none());
        assert!(map.locate_at_point(&[16, -1]).is_none());
    }

    #[test]
    fn nonfinite_bounds_never_hit() {
        let mut map = RTree::default();
        map.insert(Rectangle::from_corners([0., 0.], [f32::INFINITY, 2.]));
        assert!(map.locate_at_point(&[1., 1.]).is_none());
        map.insert(Rectangle::from_corners([0., 0.], [2., 2.]));
        assert!(map.locate_at_point(&[f32::NAN, 1.]).is_none());
    }
}

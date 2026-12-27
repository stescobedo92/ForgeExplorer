use anyhow::Result;
use pathfinder_geometry::vector::Vector2I;

use crate::rendering::atlas::allocator::Allocator;
use crate::rendering::atlas::{AllocatedRegion, AllocationError};

/// Manager that is responsible for allocating areas into a series of textures atlases.
pub(crate) struct Manager {
    current_allocator: Allocator,
    current_texture_id: TextureId,
    atlas_size: usize,
    maximum: usize,
    occupied: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct TextureId(usize);

impl TextureId {
    /// Returns the initial [`TextureId`] value to use in a fresh texture atlas
    /// cache.
    pub fn initial_value() -> Self {
        Self(0)
    }

    /// Returns the next [`TextureId`] value to use after this one.
    pub fn next(&self) -> Self {
        Self(self.0 + 1)
    }

    pub fn as_usize(&self) -> usize {
        self.0
    }
}

/// An offset into a region of a given texture that has been allocated for an item.
#[derive(Copy, Debug, Clone)]
pub(crate) struct TextureOffset {
    /// The unique identifier for the texture.
    pub texture_id: TextureId,
    /// The region of the texture that was allocated.
    pub allocated_region: AllocatedRegion,
}

impl Manager {
    pub fn new(maximum: usize) -> Self {
        let atlas_size = maximum.min(256);
        Self {
            current_allocator: Allocator::new(atlas_size),
            current_texture_id: TextureId::initial_value(),
            atlas_size,
            maximum,
            occupied: false,
        }
    }

    pub fn side(&self) -> usize {
        self.atlas_size
    }

    /// A small initial page covers common window text. New pages grow without
    /// invalidating existing glyph UVs. Never retry an impossible allocation.
    pub fn insert(&mut self, size: Vector2I) -> Result<TextureOffset> {
        let needed = size.x().max(size.y()) as usize;
        if needed > self.maximum || size.x() <= 0 || size.y() <= 0 {
            return Err(AllocationError::ItemTooLarge.into());
        }
        let allocated_region = match self.current_allocator.insert(size) {
            Ok(region) => region,
            Err(AllocationError::Full | AllocationError::ItemTooLarge) => {
                if self.occupied {
                    self.current_texture_id = self.current_texture_id.next();
                }
                self.atlas_size = (self.atlas_size * 2)
                    .max(needed.next_power_of_two())
                    .min(self.maximum);
                self.current_allocator = Allocator::new(self.atlas_size);
                self.current_allocator.insert(size)?
            }
        };
        self.occupied = true;
        Ok(TextureOffset {
            texture_id: self.current_texture_id,
            allocated_region,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pathfinder_geometry::vector::vec2i;

    #[test]
    fn full_pages_grow_without_moving_previous_glyphs() -> Result<()> {
        let mut pages = Manager::new(1024);
        let first = pages.insert(vec2i(256, 256))?;
        assert_eq!(first.texture_id.as_usize(), 0);
        for (id, side) in [(1, 512), (2, 1024), (3, 1024)] {
            let next = pages.insert(vec2i(side, side))?;
            assert_eq!(next.texture_id.as_usize(), id);
            assert_eq!(pages.side(), side as usize);
            assert_eq!(
                next.allocated_region.uv_region,
                first.allocated_region.uv_region
            );
        }
        assert_eq!(first.allocated_region.pixel_region.size(), vec2i(256, 256));
        Ok(())
    }

    #[test]
    fn invalid_or_oversized_first_glyph_never_creates_a_hole() -> Result<()> {
        let mut pages = Manager::new(1024);
        for size in [vec2i(0, 1), vec2i(-1, 2), vec2i(1, 1025), vec2i(1025, 1)] {
            assert!(pages.insert(size).is_err());
            assert_eq!(pages.side(), 256);
        }
        assert_eq!(pages.insert(vec2i(10, 513))?.texture_id.as_usize(), 0);
        assert_eq!(pages.side(), 1024);
        assert_eq!(pages.insert(vec2i(1, 1))?.texture_id.as_usize(), 0);
        Ok(())
    }
}

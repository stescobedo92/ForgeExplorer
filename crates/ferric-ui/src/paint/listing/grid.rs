//! One finite viewport of icons. All indices refer to the current display order.
use super::*;
use std::ops::Range;

const GAP: f32 = 8.;
const LABEL_PAD: f32 = 6.;
const MAX_TILES: usize = 256;

#[derive(Clone, Copy)]
pub(super) struct Grid {
    pub(super) columns: usize,
    rows: usize,
    width: f32,
    height: f32,
}

impl Grid {
    /// Width and height are logical pixels after chrome, header and insets.
    /// If a readable icon and caption cannot fit, use the existing row layout.
    pub(super) fn fit(width: f32, height: f32) -> Option<Self> {
        if !width.is_finite() || !height.is_finite() || width < 96. || height < 64. {
            return None;
        }
        let columns = ((width + GAP) / (156. + GAP)).floor().clamp(1., 16.) as usize;
        let rows = (((height + GAP) / (104. + GAP)).floor() as usize).clamp(1, MAX_TILES / columns);
        let side = |extent: f32, n: usize| ((extent + GAP) / n as f32 - GAP).floor();
        Some(Self {
            columns,
            rows,
            width: side(width, columns),
            height: side(height, rows).min(128.),
        })
    }

    pub(super) fn capacity(self) -> usize {
        self.columns * self.rows
    }

    // Use the same fixed width in every line. Expanded cells would stretch
    // the final partial row and change both label clipping and hit geometry.
    fn build(self, range: Range<usize>, mut tile: impl FnMut(usize) -> Node) -> Node {
        let mut grid = column(GAP);
        let mut visible = range.take(self.capacity());
        for _ in 0..visible.len().div_ceil(self.columns) {
            let mut line = row(GAP);
            for index in visible.by_ref().take(self.columns) {
                line.add_child(size(self.width, self.height, tile(index)));
            }
            grid.add_child(line.finish());
        }
        grid.finish()
    }

    fn tile(art: Node, caption: Node, background: Color, selected: bool, accent: Color) -> Node {
        let content = Flex::column()
            .with_main_axis_size(MainAxisSize::Max)
            .with_main_axis_alignment(MainAxisAlignment::Center)
            .with_cross_axis_alignment(CrossAxisAlignment::Center)
            .with_spacing(6.)
            .with_child(art)
            .with_child(caption)
            .finish();
        let mut tile = surface(content, background, 8.).with_horizontal_padding(LABEL_PAD);
        if selected {
            tile = tile.with_foreground_border(outline(accent, 1.));
        }
        tile.finish()
    }

    pub(super) fn render(self, frame: &Frame<'_>, range: Range<usize>) -> Node {
        let state = &frame.shell.listing;
        let p = frame.p;
        let side = if self.height < 80. {
            28.
        } else if self.height < 100. {
            40.
        } else {
            52.
        };
        self.build(range, |index| {
            let Some(entry) = state.row(index) else {
                return blank();
            };
            let selected = state.is_selected(index);
            frame.target(Action::Row(state.generation, index), |over| {
                let bg = if selected {
                    p.tint
                } else if over {
                    p.hover
                } else {
                    clear()
                };
                let ink = if selected || entry.kind == EntryKind::Folder {
                    p.accent
                } else {
                    p.secondary
                };
                let name = label(entry.name, self.width - 2. * LABEL_PAD);
                Self::tile(
                    icon(glyph(entry), side, ink),
                    frame.text(name, 13., p.text),
                    bg,
                    selected,
                    p.accent,
                )
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use warpui_core::{
        App, AppContext, Entity, TypedActionView, View, geometry::vector::vec2f,
        platform::WindowStyle,
    };

    #[test]
    fn grid_fits_logical_viewports_and_falls_back_without_room_for_a_caption()
    -> Result<(), &'static str> {
        for (w, h) in [
            (95., 500.),
            (300., 63.),
            (0., 0.),
            (f32::NAN, 99.),
            (100., f32::INFINITY),
        ] {
            assert!(Grid::fit(w, h).is_none());
        }
        for width in [96., 156., 319.75, 320., 582., 879., 1200., 3760., 7680.] {
            for height in [64., 71., 104., 215.75, 216., 493., 890., 4096.] {
                let grid = Grid::fit(width, height).ok_or("expected readable grid")?;
                let used = |n: usize, size: f32| size * n as f32 + GAP * (n - 1) as f32;
                assert!((1..=MAX_TILES).contains(&grid.capacity()));
                assert!(grid.width >= 96. && grid.height >= 64.);
                assert!(used(grid.columns, grid.width) <= width);
                assert!(used(grid.rows, grid.height) <= height);
            }
        }
        Ok(())
    }

    #[test]
    fn only_visible_indices_are_built_even_when_first_is_not_aligned() -> Result<(), &'static str> {
        let grid = Grid::fit(879., 493.).ok_or("grid")?;
        assert_eq!((grid.columns, grid.capacity()), (5, 20));
        for start in [0, 13, 44_499, 99_997, 100_000] {
            let mut rendered = Vec::new();
            let _tree = grid.build(start..100_000, |i| {
                rendered.push(i);
                blank()
            });
            assert!(rendered.into_iter().eq(start..(start + 20).min(100_000)));
        }
        Ok(())
    }

    struct GridView(Grid);

    impl Entity for GridView {
        type Event = ();
    }
    impl TypedActionView for GridView {
        type Action = ();
    }
    impl View for GridView {
        fn ui_name() -> &'static str {
            "listing_grid_test"
        }

        fn render(&self, _: &AppContext) -> Node {
            // Use known rectangle dimensions to assert the actual scene geometry
            // independently of host font metrics or bundled art.
            let tiles = self.0.build(99_997..100_000, |index| {
                Grid::tile(
                    size(52., 52., blank()),
                    size(120., 16., blank()),
                    clear(),
                    index == 99_999,
                    rgb(0x006c60),
                )
            });
            size(320., 216., tiles)
        }
    }

    #[test]
    fn trailing_tile_preserves_caption_center_and_hit_bounds() -> Result<(), &'static str> {
        let grid = Grid::fit(320., 216.).ok_or("grid")?;
        App::test((), |mut app| async move {
            let (window, view) = app.add_window(WindowStyle::Normal, |_| GridView(grid));
            view.update(&mut app, |_, ctx| ctx.notify());
            let presenter = app.presenter(window).ok_or("missing presenter")?;
            let presenter = presenter.borrow();
            let scene = presenter.scene().ok_or("missing scene")?;
            let base = scene.layers().next().ok_or("missing grid layer")?;
            assert_eq!(base.rects.len(), 9);
            for (tile, origin) in base.rects.as_chunks::<3>().0.iter().zip([
                vec2f(0., 0.),
                vec2f(164., 0.),
                vec2f(0., 112.),
            ]) {
                assert_eq!(tile[0].bounds.origin(), origin);
                assert_eq!(tile[0].bounds.size(), vec2f(156., 104.));
                assert_eq!(tile[1].bounds.origin(), origin + vec2f(52., 15.));
                assert_eq!(tile[2].bounds.origin(), origin + vec2f(18., 73.));
            }
            Ok(())
        })
    }
}

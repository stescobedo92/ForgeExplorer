//! Native WarpUI startup probe. There is no filesystem or shell integration.
mod en;

use pathfinder_color::ColorU;
use warpui_core::{
    AddWindowOptions, AppContext, Element, Entity, SingletonEntity, TypedActionView, View,
    elements::{
        Container, CrossAxisAlignment, Flex, MainAxisAlignment, MainAxisSize, ParentElement, Text,
    },
    fonts::{Cache, FamilyId},
    geometry::vector::vec2f,
    platform::WindowBounds,
};

fn window_options() -> AddWindowOptions {
    AddWindowOptions {
        title: Some(en::TITLE.into()),
        window_bounds: WindowBounds::ExactSize(vec2f(640., 400.)),
        ..Default::default()
    }
}

struct Welcome {
    font: FamilyId,
}

#[derive(Debug, Eq, PartialEq)]
pub struct MissingFont;

impl std::fmt::Display for MissingFont {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        out.write_str(en::NO_FONT)
    }
}

impl std::error::Error for MissingFont {}

/// O(1) bounded family lookup. Stop at the first successful match.
fn find_font(load: impl FnMut(&str) -> Option<FamilyId>) -> Result<FamilyId, MissingFont> {
    let preferred = if cfg!(target_os = "windows") {
        "Segoe UI"
    } else if cfg!(target_os = "macos") {
        "Helvetica Neue"
    } else {
        "DejaVu Sans"
    };
    [
        preferred,
        "Noto Sans",
        "Arial",
        "Liberation Sans",
        "Ubuntu",
        "Helvetica",
    ]
    .into_iter()
    .find_map(load)
    .ok_or(MissingFont)
}

/// Resolve a usable font before opening a native surface. A missing font
/// must never result in a blank but apparently healthy window.
pub fn open(app: &mut AppContext) -> Result<(), MissingFont> {
    let font = Cache::handle(app).update(app, |cache, _| {
        find_font(|name| cache.get_or_load_system_font(name).ok())
    })?;
    app.add_window(window_options(), move |_| Welcome { font });
    Ok(())
}

impl Entity for Welcome {
    type Event = ();
}

impl TypedActionView for Welcome {
    type Action = ();
}

impl View for Welcome {
    fn ui_name() -> &'static str {
        "Welcome"
    }

    /// O(1) layout of three fixed labels, with no disk-backed UI assets.
    fn render(&self, _: &AppContext) -> Box<dyn Element> {
        let background = ColorU::new(25, 29, 34, 255);
        let label = |text: &'static str, size, color| {
            Text::new_inline(text, self.font, size)
                .with_color(color)
                .finish()
        };
        let greeting = Flex::column()
            .with_main_axis_size(MainAxisSize::Max)
            .with_main_axis_alignment(MainAxisAlignment::Center)
            .with_cross_axis_alignment(CrossAxisAlignment::Center)
            .with_spacing(14.)
            .with_child(label(en::WORDMARK, 13., ColorU::new(255, 162, 111, 255)))
            .with_child(label(en::GREETING, 48., ColorU::new(249, 247, 242, 255)))
            .with_child(label(en::EXIT_HINT, 15., ColorU::new(183, 194, 202, 255)))
            .finish();
        let centered = Flex::row()
            .with_main_axis_size(MainAxisSize::Max)
            .with_main_axis_alignment(MainAxisAlignment::Center)
            .with_cross_axis_alignment(CrossAxisAlignment::Center)
            .with_child(greeting)
            .finish();
        Container::new(centered)
            .with_background_color(background)
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn absent_fonts_fail_before_creating_a_blank_window() {
        assert_eq!(find_font(|_| None), Err(MissingFont));
        assert_eq!(
            find_font(|name| (name == "Arial").then_some(FamilyId(5))),
            Ok(FamilyId(5))
        );
    }

    #[test]
    fn startup_has_a_named_and_bounded_window() {
        let options = window_options();
        assert_eq!(options.title.as_deref(), Some("Ferric Files"));
        assert_eq!(
            options.window_bounds,
            WindowBounds::ExactSize(vec2f(640., 400.))
        );
        assert!(!en::GREETING.trim().is_empty());
    }
}

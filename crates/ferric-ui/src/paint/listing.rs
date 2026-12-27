mod grid;
use super::*;
use crate::browse::Row;
use ferric_core::{EntryKind, Location};
use grid::Grid;
use std::ffi::OsStr;
use warpui_core::elements::{DispatchEventResult, EventHandler};

const INSET: f32 = 12.;

/// O(name bytes). Preserve both ends, including a potentially meaningful extension.
/// The display string is never used as a key or passed to an OS API.
fn label(name: &OsStr, room: f32) -> String {
    let chars: Vec<_> = name
        .to_string_lossy()
        .chars()
        .map(|c| {
            if c.is_control()
                || matches!(c, '\u{061c}' | '\u{200b}'..='\u{200f}' |
            '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}')
            {
                '�'
            } else {
                c
            }
        })
        .collect();
    let px = if chars.iter().all(char::is_ascii) {
        9.
    } else {
        14.
    };
    let max = (room / px).clamp(3., 100.) as usize;
    if chars.len() <= max {
        return chars.into_iter().collect();
    }
    let end = (max / 2).min(10);
    chars[..max - end - 1]
        .iter()
        .chain([&'…'])
        .chain(&chars[chars.len() - end..])
        .collect()
}

pub(super) fn title(location: &Location, room: f32) -> Cow<'static, str> {
    if let Some(name) = location.relative().and_then(|p| p.file_name()) {
        label(name, room).into()
    } else if let Some(root) = location.drive() {
        label(root.as_os_str(), room).into()
    } else {
        en::title(location.place()).into()
    }
}

pub(super) fn address(location: &Location, width: f32) -> Cow<'static, str> {
    if width < 640. || location.relative().is_none() {
        return title(location, (width - 285.).max(78.));
    }
    let base = location.drive().map_or_else(
        || en::title(location.place()).into(),
        |drive| label(drive.as_os_str(), 140.),
    );
    let mut text = base;
    if let Some(path) = location.relative() {
        for component in path.iter() {
            text.push_str("  ›  ");
            text.push_str(&component.to_string_lossy());
        }
    }
    label(OsStr::new(&text), width * 0.72 - 292.).into()
}

fn glyph(entry: Row<'_>) -> &'static str {
    match entry.kind {
        EntryKind::Folder => "glyphs/folder.svg",
        EntryKind::Drive => "glyphs/drive.svg",
        EntryKind::Link => "glyphs/share.svg",
        EntryKind::File => {
            let ext = std::path::Path::new(entry.name)
                .extension()
                .and_then(OsStr::to_str)
                .unwrap_or_default();
            match ext.to_ascii_lowercase().as_str() {
                "png" | "jpg" | "jpeg" | "gif" | "svg" | "webp" => "glyphs/image.svg",
                "txt" | "doc" | "docx" | "pdf" | "md" => "glyphs/document.svg",
                "wav" | "mp3" | "flac" => "glyphs/audio.svg",
                "mp4" | "mov" | "mkv" => "glyphs/video.svg",
                "zip" | "7z" | "tar" | "gz" => "glyphs/archive.svg",
                "rs" | "json" | "py" | "js" => "glyphs/code.svg",
                "exe" | "msi" | "bat" | "cmd" | "ps1" | "sh" => "glyphs/executable.svg",
                _ => "glyphs/file.svg",
            }
        }
        EntryKind::Other => "glyphs/file.svg",
    }
}

fn listing_status(message: Node, refresh: Option<Node>) -> Node {
    // The body gives this column a finite viewport. An outer centering
    // row would measure its child with unbounded width.
    let mut panel = Flex::column()
        .with_main_axis_size(MainAxisSize::Max)
        .with_main_axis_alignment(MainAxisAlignment::Center)
        .with_cross_axis_alignment(CrossAxisAlignment::Center)
        .with_spacing(12.)
        .with_child(message);
    panel.extend(refresh);
    panel.finish()
}

impl Frame<'_> {
    pub(super) fn entry_details(&self, entry: Row<'_>) -> Node {
        let p = self.p;
        let mut panel = column(16.);
        panel.add_child(self.strong(en::DETAILS, 16., p.text));
        if !self.layout.tiny {
            panel.add_child(center(icon(glyph(entry), 48., p.accent)));
        }
        panel.add_child(center(self.strong(
            label(entry.name, self.layout.detail - 46.),
            14.,
            p.text,
        )));
        panel.add_child(center(self.text(en::kind(entry.kind), 13., p.secondary)));
        width(
            self.layout.detail,
            surface(panel.finish(), p.rail, 0.)
                .with_uniform_padding(20.)
                .finish(),
        )
    }

    fn entry(&self, index: usize, entry: Row<'_>, row_h: f32) -> Node {
        let p = self.p;
        let kind = entry.kind;
        let folder = matches!(kind, EntryKind::Drive | EntryKind::Folder);
        let state = &self.shell.listing;
        let selected = state.is_selected(index);
        self.target(Action::Row(state.generation, index), |over| {
            let mut line = row(12.).with_main_axis_size(MainAxisSize::Max);
            let wide = self.layout.content >= 460.;
            let room = self.layout.content - if wide { 245. } else { 104. };
            let icon_color = if folder { p.accent } else { p.secondary };
            line.add_child(icon(glyph(entry), 19., icon_color));
            let name = if kind == EntryKind::Drive && room >= 210. {
                format!("{} ({})", en::LOCAL_DISK, label(entry.name, room - 125.))
            } else {
                label(entry.name, room)
            };
            line.add_child(grow(self.text(name, 14., p.text)));
            if wide {
                line.add_child(width(120., self.text(en::kind(kind), 13., p.secondary)));
            }
            line.add_child(if folder {
                icon("glyphs/chevron-right.svg", 15., p.secondary)
            } else {
                size(15., 1., blank())
            });
            let bg = if selected {
                p.tint
            } else if over {
                p.hover
            } else {
                clear()
            };
            surface(height(row_h, line.finish()), bg, 6.)
                .with_horizontal_padding(14.)
                .finish()
        })
    }

    /// Render a bounded slice of the active tab. Keep one hit target per visible
    /// row, invalidating everything outside this viewport even after a resize.
    pub(super) fn listing(&self) -> Node {
        let p = self.p;
        let state = &self.shell.listing;
        let drives = self.shell.tabs.current().location().drives();
        self.shell.columns.set(1);
        if state.rows.is_empty() || (state.error.is_some() && self.layout.height < 240.) {
            self.shell.visible.set(1);
            self.shell
                .mouse
                .borrow_mut()
                .retain(|a, _| !matches!(a, Action::Row(..)));
            let message = if let Some(error) = state.error {
                en::read_error(error)
            } else if state.loading {
                en::LOADING
            } else if drives {
                en::EMPTY_DRIVES
            } else {
                en::EMPTY_FOLDER
            };
            let refresh = (!state.loading && self.layout.height >= 240.)
                .then(|| self.tool(Action::Refresh, "glyphs/refresh.svg", en::REFRESH, true));
            return listing_status(self.text(message, 14., p.secondary), refresh);
        }

        let h = self.layout.height;
        let row_h = if self.shell.list || self.layout.tiny {
            30.
        } else {
            37.
        };
        let header = if h >= 420. {
            44.
        } else if h >= 240. {
            34.
        } else {
            0.
        };
        let chrome = if h >= 360. {
            183.
        } else if h >= 240. {
            135.
        } else if h >= 160. {
            101.
        } else {
            45.
        };
        let available = h - chrome - header;
        // Layout::content excludes the rail but not its one-pixel divider.
        let grid = if self.shell.icons && !drives {
            let divider = if self.layout.rail > 0. { 1. } else { 0. };
            Grid::fit(self.layout.content - divider - 2. * INSET, available)
        } else {
            None
        };
        let count = if let Some(grid) = grid {
            self.shell.columns.set(grid.columns);
            grid.capacity()
        } else {
            (available / row_h).floor().clamp(1., 256.) as usize
        };
        self.shell.visible.set(count);
        let start = state.first;
        let end = start.saturating_add(count).min(state.rows.len());
        let range = start..end;
        self.shell.mouse.borrow_mut().retain(|a, _| match a {
            Action::Row(g, i) => *g == state.generation && range.contains(i),
            _ => true,
        });
        let mut page = column(0.).with_main_axis_size(MainAxisSize::Max);
        if header > 0. {
            let mut bar = row(6.).with_main_axis_size(MainAxisSize::Max);
            if self.layout.content >= 340. {
                let heading = if drives {
                    en::DRIVES
                } else if grid.is_some() {
                    en::ICONS
                } else {
                    en::NAME
                };
                bar.add_child(self.strong(heading, 13., p.secondary));
            }
            bar.add_child(space());
            if let Some(error) = state.error
                && self.layout.content >= 660.
            {
                bar.add_child(self.text(en::read_error(error), 12., p.secondary));
            }
            if grid.is_none()
                && state.error.is_none()
                && self.layout.content >= 460.
                && start == 0
                && end == state.rows.len()
            {
                bar.add_child(width(147., self.strong(en::TYPE, 13., p.secondary)));
            }
            if start > 0 || end < state.rows.len() {
                if self.layout.content > 215. {
                    bar.add_child(self.text(
                        format!("{}–{} / {}", start + 1, end, state.rows.len()),
                        12.,
                        p.secondary,
                    ));
                }
                bar.add_child(self.button(Action::Page(true), "glyphs/back.svg", false, start > 0));
                bar.add_child(self.button(
                    Action::Page(false),
                    "glyphs/forward.svg",
                    false,
                    end < state.rows.len(),
                ));
            }
            page.add_child(height(
                header,
                Container::new(bar.finish())
                    .with_horizontal_padding(14.)
                    .finish(),
            ));
        }
        if let Some(grid) = grid {
            page.add_child(grid.render(self, range));
        } else {
            for index in range {
                if let Some(entry) = state.row(index) {
                    page.add_child(self.entry(index, entry, row_h));
                }
            }
        }
        let body = Container::new(page.finish())
            .with_horizontal_padding(INSET)
            .finish();
        EventHandler::new(body)
            .on_scroll_wheel(|ctx, _, delta, _| {
                if delta.y() == 0. {
                    return DispatchEventResult::PropagateToParent;
                }
                ctx.dispatch_typed_action(Action::Wheel(delta.y() > 0.));
                DispatchEventResult::StopPropagation
            })
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use warpui_core::{
        App, AppContext, Entity, TypedActionView, View, geometry::vector::vec2f,
        platform::WindowStyle,
    };

    // Fixed-size stand-ins keep this independent of installed fonts and I/O timing.
    struct StatusView {
        refresh: bool,
    }

    impl Entity for StatusView {
        type Event = ();
    }

    impl TypedActionView for StatusView {
        type Action = ();
    }

    impl View for StatusView {
        fn ui_name() -> &'static str {
            "listing_status_test"
        }

        fn render(&self, _: &AppContext) -> Node {
            let message = size(80., 20., blank());
            let refresh = self.refresh.then(|| size(40., 16., blank()));
            size(240., 120., listing_status(message, refresh))
        }
    }

    #[test]
    fn loading_and_empty_status_stay_centered() -> Result<(), &'static str> {
        App::test((), |mut app| async move {
            let (window, view) =
                app.add_window(WindowStyle::Normal, |_| StatusView { refresh: false });
            for (refresh, expected) in [
                (false, vec![vec2f(80., 50.)]),
                (true, vec![vec2f(80., 36.), vec2f(100., 68.)]),
            ] {
                view.update(&mut app, |view, ctx| {
                    view.refresh = refresh;
                    ctx.notify();
                });
                let presenter = app.presenter(window).ok_or("missing presenter")?;
                let presenter = presenter.borrow();
                let scene = presenter.scene().ok_or("missing scene")?;
                let origins: Vec<_> = scene
                    .layers()
                    .flat_map(|layer| &layer.rects)
                    .map(|rect| rect.bounds.origin())
                    .collect();
                assert_eq!(origins, expected);
            }
            Ok(())
        })
    }

    #[test]
    fn control_and_bidi_marks_cannot_reorder_the_extension() {
        assert_eq!(label(OsStr::new("x\u{202e}abc\n.exe"), 500.), "x�abc�.exe");
        let name = format!("{}界.exe", "a".repeat(300));
        let short = label(OsStr::new(&name), 160.);
        assert!(short.contains('…') && short.ends_with(".exe"));
        assert!(short.chars().count() <= 12);
    }
}

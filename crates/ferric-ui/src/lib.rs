//! Native WarpUI shell. Only typed local intents reach a view. No filesystem access.
mod assets;
mod browse;
mod en;
mod layout;
mod paint;

pub use assets::Art;
pub use browse::DirectoryStamp;
pub use en::USAGE;
use ferric_core::{CloseResult, Place, Reader, Tabs};
use ferric_settings::Theme;
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
};
use warpui_core::{
    AddWindowOptions, AppContext, Element, Entity, SingletonEntity, TypedActionView, View,
    ViewContext, WindowId,
    elements::MouseStateHandle,
    fonts::{Cache, FamilyId},
    geometry::vector::vec2f,
    keymap::{FixedBinding, macros::*},
    platform::{FullscreenState, SystemTheme, WindowBounds},
};

const WIDTH: f32 = 1120.;
const HEIGHT: f32 = 720.;

fn window_options(width: f32, height: f32) -> AddWindowOptions {
    AddWindowOptions {
        title: Some(en::TITLE.into()),
        window_instance: Some("ferric-files".into()),
        window_bounds: WindowBounds::ExactSize(vec2f(
            (width - 40.).clamp(320., WIDTH),
            (height - 80.).clamp(240., HEIGHT),
        )),
        ..Default::default()
    }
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Action {
    NewTab,
    Select(usize),
    Close(usize),
    CloseActive,
    Reopen,
    Cycle(bool),
    Visit(Place),
    Shortcut(Place),
    Back,
    Forward,
    Up,
    Refresh,
    Row(u64, usize),
    Modify(u64, usize, bool, bool),
    Page(bool),
    Wheel(bool),
    ToggleNav,
    ToggleDetails,
    ToggleView,
    Sort,
    Horizontal(bool),
    Extend(bool),
    Boundary(bool),
    Bulk(bool),
    ToggleQuick,
    ToggleRecent,
    CycleTheme,
    Focus,
    MoveFocus(bool),
    Activate,
    Escape,
    Minimize,
    Maximize,
    Quit,
}

const BINDINGS: &[(&str, Action)] = &[
    ("cmdorctrl-t", Action::NewTab),
    ("cmdorctrl-w", Action::CloseActive),
    ("cmdorctrl-shift-T", Action::Reopen),
    ("ctrl-tab", Action::Cycle(false)),
    ("ctrl-shift-tab", Action::Cycle(true)),
    ("alt-left", Action::Back),
    ("alt-right", Action::Forward),
    ("alt-up", Action::Up),
    ("cmdorctrl-b", Action::ToggleNav),
    ("alt-shift-P", Action::ToggleDetails),
    ("cmdorctrl-shift-L", Action::CycleTheme),
    ("f5", Action::Refresh),
    ("pageup", Action::Page(true)),
    ("pagedown", Action::Page(false)),
    ("f6", Action::Focus),
    ("up", Action::MoveFocus(true)),
    ("down", Action::MoveFocus(false)),
    ("left", Action::Horizontal(true)),
    ("right", Action::Horizontal(false)),
    ("shift-up", Action::Extend(true)),
    ("shift-down", Action::Extend(false)),
    ("home", Action::Boundary(true)),
    ("end", Action::Boundary(false)),
    ("cmdorctrl-a", Action::Bulk(false)),
    ("cmdorctrl-i", Action::Bulk(true)),
    ("cmdorctrl-shift-S", Action::Sort),
    ("enter", Action::Activate),
    ("escape", Action::Escape),
];

/// Resolve the system palette once per appearance event. On Linux the toolkit
/// queries the portal, so the paint path never polls the operating system.
pub fn appearance_changed(app: &mut AppContext) {
    let dark = app.system_theme() == SystemTheme::Dark;
    let windows: Vec<_> = app.window_ids().collect();
    for id in windows {
        if let Some(root) = app.root_view::<Shell>(id) {
            root.update(app, |shell, ctx| {
                shell.system_dark = dark;
                if shell.theme == Theme::System {
                    ctx.notify();
                }
            });
        }
    }
}

pub fn open(
    app: &mut AppContext,
    theme: Theme,
    reader: Reader,
    stamp: DirectoryStamp,
) -> Result<(), MissingFont> {
    let font = Cache::handle(app).update(app, |cache, _| {
        find_font(|name| cache.get_or_load_system_font(name).ok())
    })?;
    app.register_fixed_bindings(
        BINDINGS
            .iter()
            .map(|&(key, action)| FixedBinding::new(key, action, id!("FerricShell"))),
    );
    let bounds = app.windows().active_display_bounds();
    let system_dark = app.system_theme() == SystemTheme::Dark;
    app.add_window(
        window_options(bounds.width(), bounds.height()),
        move |ctx| {
            ctx.focus_self();
            #[cfg(target_os = "linux")]
            if matches!(
                ctx.windows().windowing_system(),
                Some(warpui_core::windowing::System::X11 { .. })
            ) {
                // The first X11 backing scale is available only after winit handles
                // OpenWindow. Queue a single check after that event, never on user resizes.
                ctx.spawn(std::future::ready(()), |_, (), ctx| fit_x11_window(ctx));
            }
            Shell {
                id: ctx.window_id(),
                font,
                theme,
                system_dark,
                tabs: Tabs::default(),
                reader,
                stamp,
                listing: browse::Listing::default(),
                visible: Cell::new(1),
                nav: true,
                details: false,
                list: false,
                icons: false,
                columns: Cell::new(1),
                quick: true,
                recent: true,
                focused: None,
                mouse: RefCell::default(),
            }
        },
    );
    Ok(())
}

#[cfg(target_os = "linux")]
fn fit_x11_window(ctx: &mut ViewContext<Shell>) {
    use warpui_core::geometry::rect::RectF;
    let id = ctx.window_id();
    let Some(window) = ctx.windows().platform_window(id) else {
        return;
    };
    if window.backing_scale_factor() <= 1. || window.fullscreen_state() != FullscreenState::Normal {
        return;
    }
    if ctx
        .windows()
        .bounds_for_display_idx(warpui_core::DisplayIdx::Primary)
        .is_some()
    {
        fit_to_monitor(ctx, ctx.windows().active_display_bounds());
        return;
    }
    // A bare X server has no _NET_ACTIVE_WINDOW, so both toolkit monitor
    // queries can fail. Ask the local X server off the foreground thread.
    let initial = window.size();
    let scale = window.backing_scale_factor();
    ctx.spawn(
        async { ferric_platform::local_screen_pixels() },
        move |_, pixels, ctx| {
            let Some((width, height)) = pixels else {
                return;
            };
            let Some(current) = ctx.windows().platform_window(id) else {
                return;
            };
            if current.size() == initial
                && current.backing_scale_factor() == scale
                && current.fullscreen_state() == FullscreenState::Normal
            {
                let size = vec2f(f32::from(width), f32::from(height)) / scale;
                fit_to_monitor(ctx, RectF::new(vec2f(0., 0.), size));
            }
        },
    );
}

#[cfg(target_os = "linux")]
fn fit_to_monitor(ctx: &ViewContext<Shell>, monitor: warpui_core::geometry::rect::RectF) {
    use warpui_core::geometry::rect::RectF;
    let id = ctx.window_id();
    let Some(window) = ctx.windows().platform_window(id) else {
        return;
    };
    let WindowBounds::ExactSize(limit) =
        window_options(monitor.width(), monitor.height()).window_bounds
    else {
        return;
    };
    let size = window.size();
    let target = vec2f(size.x().min(limit.x()), size.y().min(limit.y()));
    if size != target && target.x() > 0. && target.y() > 0. {
        let origin = monitor.origin() + (monitor.size() - target) * 0.5;
        ctx.windows()
            .set_window_bounds(id, RectF::new(origin, target));
    }
}

struct Shell {
    id: WindowId,
    font: FamilyId,
    tabs: Tabs,
    reader: Reader,
    stamp: DirectoryStamp,
    listing: browse::Listing,
    visible: Cell<usize>,
    theme: Theme,
    system_dark: bool,
    nav: bool,
    details: bool,
    list: bool,
    icons: bool,
    columns: Cell<usize>,
    quick: bool,
    recent: bool,
    focused: Option<usize>,
    mouse: RefCell<HashMap<Action, MouseStateHandle>>,
}

impl Shell {
    fn place(&self) -> Place {
        self.tabs.current().place()
    }

    /// O(1). The keyboard cursor wraps around a fixed set of shell destinations.
    fn move_focus(&mut self, reverse: bool) {
        let count = Place::NAVIGATION.len();
        self.nav = true;
        let current = self.focused.unwrap_or_else(|| {
            Place::NAVIGATION
                .iter()
                .position(|&p| p == self.place())
                .unwrap_or_default()
        });
        self.focused = Some(if reverse {
            (current + count - 1) % count
        } else {
            (current + 1) % count
        });
    }
}

impl Entity for Shell {
    type Event = ();
}

impl TypedActionView for Shell {
    type Action = Action;

    /// Navigation is O(1) amortized. Range and bulk selection are O(entries).
    /// Tab closure shifts the subsequent tabs. Comparisons run on the worker.
    fn handle_action(&mut self, action: &Action, ctx: &mut ViewContext<Self>) {
        use Action::*;
        let action = match *action {
            CloseActive => Close(self.tabs.selected()),
            other => other,
        };
        if let Row(generation, index) | Modify(generation, index, ..) = action
            && !self.listing.accepts(generation, index, self.visible.get())
        {
            return;
        }
        let previous = self.tabs.current().location().clone();
        let tab = self.tabs.selected();
        let columns = self.columns.get();
        let visible = self.visible.get();
        if !matches!(action, Focus | MoveFocus(_) | Activate) {
            self.focused = None;
        }
        match action {
            NewTab => self.tabs.open(Place::Home),
            Select(i) => self.tabs.select(i),
            Close(i) => {
                if self.tabs.close(i) == CloseResult::CloseWindow {
                    ctx.close_window();
                    return;
                }
                self.mouse.get_mut().clear();
            }
            CloseActive => return,
            Cycle(reverse) => self.tabs.cycle(reverse),
            Reopen => self.tabs.reopen(),
            Visit(place) | Shortcut(place) => self.tabs.current_mut().visit(place),
            Back => self.tabs.current_mut().back(),
            Forward => self.tabs.current_mut().forward(),
            Up => self.tabs.current_mut().navigate(previous.up()),
            Refresh => {}
            Page(back) => self.listing.scroll(back, self.visible.get()),
            Wheel(back) => {
                if back || self.listing.first + self.visible.get() < self.listing.rows.len() {
                    self.listing.scroll(back, columns);
                }
            }
            Modify(_, index, add, range) => self.listing.modify(index, add, range),
            Row(generation, i) => {
                if let Some(next) = self.listing.activate(generation, i, &previous) {
                    self.tabs.current_mut().navigate(next);
                }
            }
            ToggleNav => self.nav = !self.nav,
            ToggleDetails => self.details = !self.details,
            ToggleView if previous.browsable() && !previous.drives() => {
                (self.icons, self.list) = match (self.icons, self.list) {
                    (false, false) => (true, false),
                    (true, _) => (false, true),
                    (false, true) => (false, false),
                };
            }
            ToggleView => {
                self.icons = false;
                self.list = !self.list;
            }
            Sort => self.sort_by_name(ctx),
            Horizontal(back) if columns > 1 => {
                self.listing.move_by(back, 1, false, visible, columns)
            }
            Horizontal(_) => {}
            Extend(back) => self.listing.move_by(back, columns, true, visible, columns),
            Boundary(start) => {
                let index = if start {
                    0
                } else {
                    self.listing.rows.len().saturating_sub(1)
                };
                self.listing.focus(index, false, visible, columns);
            }
            Bulk(invert) => self.listing.select_bulk(invert),
            ToggleQuick => self.quick = !self.quick,
            ToggleRecent => self.recent = !self.recent,
            CycleTheme => self.theme = self.theme.cycle(),
            Focus => {
                self.nav = true;
                self.focused = if self.focused.is_some() {
                    None
                } else {
                    Place::NAVIGATION.iter().position(|&p| p == self.place())
                };
            }
            MoveFocus(back) if self.focused.is_none() && !self.listing.rows.is_empty() => {
                self.listing.move_by(back, columns, false, visible, columns);
            }
            MoveFocus(reverse) => self.move_focus(reverse),
            Activate => {
                if let Some(&place) = self.focused.and_then(|i| Place::NAVIGATION.get(i)) {
                    self.tabs.current_mut().visit(place);
                    self.focused = None;
                } else if let Some(next) = self
                    .listing
                    .selected()
                    .and_then(|entry| entry.enter(&previous))
                {
                    self.tabs.current_mut().navigate(next);
                }
            }
            Escape => {
                self.focused = None;
                self.listing.clear_selection();
            }
            Minimize => ctx.minimize_window(),
            Maximize => ctx.toggle_maximized_window(),
            Quit => {
                ctx.close_window();
                return;
            }
        }
        let changed_tab = match action {
            Close(i) => i == tab,
            _ => tab != self.tabs.selected(),
        };
        if changed_tab
            || previous != *self.tabs.current().location()
            || matches!(action, Refresh | Shortcut(_) | Visit(_))
        {
            self.reload(ctx);
        }
        ctx.notify();
    }
}

impl View for Shell {
    fn ui_name() -> &'static str {
        "FerricShell"
    }

    /// O(visible rows + visible tabs). No offscreen entries are shaped or drawn.
    fn render(&self, app: &AppContext) -> Box<dyn Element> {
        let window = app.windows().platform_window(self.id);
        let mut native = cfg!(target_os = "macos");
        let mut maximized = false;
        let mut size = vec2f(WIDTH, HEIGHT);
        if let Some(window) = window {
            native |= window.uses_native_window_decorations();
            maximized = window.fullscreen_state() == FullscreenState::Maximized;
            window.set_titlebar_height(44.);
            size = window.size();
        }
        paint::render(self, size.x(), size.y(), native, maximized)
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
        let options = window_options(1920., 1080.);
        assert_eq!(options.title.as_deref(), Some("Ferric Files"));
        assert_eq!(
            options.window_bounds,
            WindowBounds::ExactSize(vec2f(1120., 720.))
        );
        assert_eq!(
            window_options(640., 360.).window_bounds,
            WindowBounds::ExactSize(vec2f(600., 280.))
        );
    }

    #[test]
    fn shortcuts_are_unique_and_parse_in_warpui() {
        for (i, (key, _)) in BINDINGS.iter().enumerate() {
            assert!(warpui_core::keymap::Keystroke::parse(key).is_ok(), "{key}");
            assert!(!BINDINGS[..i].iter().any(|(other, _)| other == key));
        }
    }
}

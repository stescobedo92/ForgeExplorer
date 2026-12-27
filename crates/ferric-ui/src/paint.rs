//! WarpUI shell elements. Reuse mouse handles across renders and cache artwork by size.
mod listing;
use super::{
    Action, Shell, en,
    layout::{Layout, visible_tabs},
};
use ferric_core::Place;
use ferric_settings::Theme;
use pathfinder_color::ColorU;
use std::borrow::Cow;
use warpui_core::{
    Element,
    assets::asset_cache::AssetSource,
    elements::{
        Border, CacheOption, ConstrainedBox, Container, CornerRadius, CrossAxisAlignment, Expanded,
        Flex, Hoverable, Icon, Image, MainAxisAlignment, MainAxisSize, ParentElement, Radius, Rect,
        Text,
    },
    fonts::{Properties, Weight},
    platform::Cursor,
};

type Node = Box<dyn Element>;
type Color = ColorU;

#[derive(Clone, Copy)]
struct Palette {
    page: Color,
    strip: Color,
    rail: Color,
    text: Color,
    secondary: Color,
    faint: Color,
    line: Color,
    hover: Color,
    tint: Color,
    accent: Color,
    focus: Color,
}

fn clear() -> Color {
    Color::new(0, 0, 0, 0)
}
fn rgb(value: u32) -> Color {
    let [_, r, g, b] = value.to_be_bytes();
    Color::new(r, g, b, 255)
}

impl Palette {
    fn new(dark: bool) -> Self {
        if dark {
            Self {
                page: rgb(0x191e25),
                strip: rgb(0x10141b),
                rail: rgb(0x141920),
                text: rgb(0xeff3f8),
                secondary: rgb(0xafbdcc),
                faint: rgb(0x758394),
                line: rgb(0x303943),
                hover: rgb(0x28323e),
                tint: rgb(0x183e3c),
                accent: rgb(0x5ee4ce),
                focus: rgb(0x55e1cb),
            }
        } else {
            Self {
                page: rgb(0xffffff),
                strip: rgb(0xe9eef2),
                rail: rgb(0xf6f8fa),
                text: rgb(0x1c2935),
                secondary: rgb(0x536475),
                faint: rgb(0x929fac),
                line: rgb(0xdce3e9),
                hover: rgb(0xeaf0f4),
                tint: rgb(0xd9f3ed),
                accent: rgb(0x006c60),
                focus: rgb(0x007769),
            }
        }
    }
}

fn row(gap: f32) -> Flex {
    Flex::row()
        .with_cross_axis_alignment(CrossAxisAlignment::Center)
        .with_spacing(gap)
}
fn column(gap: f32) -> Flex {
    Flex::column()
        .with_cross_axis_alignment(CrossAxisAlignment::Stretch)
        .with_spacing(gap)
}
fn grow(child: Node) -> Node {
    Expanded::new(1., child).finish()
}
fn blank() -> Node {
    Rect::new().finish()
}
fn space() -> Node {
    // A row in a vertically unconstrained column may have infinite max height.
    // Let the adjacent labels supply its height, never the expanding spacer.
    grow(height(0., blank()))
}
fn size(width: f32, height: f32, child: Node) -> Node {
    ConstrainedBox::new(child)
        .with_width(width)
        .with_height(height)
        .finish()
}
fn height(px: f32, child: Node) -> Node {
    ConstrainedBox::new(child).with_height(px).finish()
}
fn width(px: f32, child: Node) -> Node {
    ConstrainedBox::new(child).with_width(px).finish()
}
fn center(child: Node) -> Node {
    row(0.)
        .with_main_axis_size(MainAxisSize::Max)
        .with_main_axis_alignment(MainAxisAlignment::Center)
        .with_child(child)
        .finish()
}
fn icon(path: &'static str, px: f32, color: Color) -> Node {
    size(px, px, Icon::new(path, color).finish())
}
fn image(path: &'static str, w: f32, h: f32) -> Node {
    size(
        w,
        h,
        Image::new(AssetSource::Bundled { path }, CacheOption::BySize)
            .contain()
            .finish(),
    )
}
fn radius(px: f32) -> CornerRadius {
    CornerRadius::with_all(Radius::Pixels(px))
}
fn outline(color: Color, width: f32) -> Border {
    Border {
        width,
        color: color.into(),
        top: true,
        bottom: true,
        left: true,
        right: true,
        dash: None,
    }
}
fn surface(child: Node, color: Color, round: f32) -> Container {
    Container::new(child)
        .with_background_color(color)
        .with_corner_radius(radius(round))
}
fn rule(color: Color) -> Node {
    height(1., Rect::new().with_background_color(color).finish())
}
fn divider(color: Color) -> Node {
    size(1., 19., Rect::new().with_background_color(color).finish())
}

struct Frame<'a> {
    shell: &'a Shell,
    layout: Layout,
    p: Palette,
}

/// O(1). Mouse handles for offscreen tabs must not outlive their visible buttons.
fn retained(action: &Action, visible: &std::ops::Range<usize>) -> bool {
    match action {
        Action::Select(i) | Action::Close(i) => visible.contains(i),
        _ => true,
    }
}

#[test]
fn tab_handles_remain_bounded_when_the_strip_scrolls() {
    let mut handles = std::collections::HashSet::from([Action::NewTab]);
    for i in 0..10_000 {
        let visible = visible_tabs(i + 1, i, 800.);
        handles.retain(|a| retained(a, &visible));
        for tab in visible.clone() {
            handles.extend([Action::Select(tab), Action::Close(tab)]);
        }
        assert_eq!(handles.len(), 1 + 2 * visible.len());
    }
}

impl Frame<'_> {
    fn text(&self, s: impl Into<Cow<'static, str>>, px: f32, color: Color) -> Node {
        Text::new_inline(s, self.shell.font, px)
            .with_color(color)
            .with_selectable(false)
            .finish()
    }
    fn strong(&self, s: impl Into<Cow<'static, str>>, px: f32, color: Color) -> Node {
        Text::new_inline(s, self.shell.font, px)
            .with_color(color)
            .with_selectable(false)
            .with_style(Properties::default().weight(Weight::Semibold))
            .finish()
    }

    fn target(&self, action: Action, build: impl FnOnce(bool) -> Node) -> Node {
        let state = self
            .shell
            .mouse
            .borrow_mut()
            .entry(action)
            .or_default()
            .clone();
        Hoverable::new(state, |mouse| {
            build(mouse.is_hovered() || mouse.is_clicked())
        })
        .with_cursor(Cursor::PointingHand)
        .on_click_with_modifiers(move |ctx, _, _, modifiers| {
            let add = modifiers.ctrl || (cfg!(target_os = "macos") && modifiers.cmd);
            let action = match action {
                Action::Row(generation, index) if add || modifiers.shift => {
                    Action::Modify(generation, index, add, modifiers.shift)
                }
                other => other,
            };
            ctx.dispatch_typed_action(action);
        })
        .finish()
    }

    fn button(&self, action: Action, glyph: &'static str, active: bool, enabled: bool) -> Node {
        let p = self.p;
        let make = |over| {
            let fg = if !enabled {
                p.faint
            } else if active {
                p.accent
            } else {
                p.text
            };
            let bg = if over {
                p.hover
            } else if active {
                p.tint
            } else {
                clear()
            };
            surface(size(32., 32., center(icon(glyph, 18., fg))), bg, 6.).finish()
        };
        if enabled {
            self.target(action, make)
        } else {
            make(false)
        }
    }

    fn tab(&self, index: usize, w: f32) -> Node {
        let p = self.p;
        let now = self.shell.tabs.selected() == index;
        let place = self.shell.tabs.entries()[index].place();
        let mut parts = row(0.);
        let close = w >= 70.;
        let text_room = w - if close { 32. } else { 0. };
        parts.add_child(self.target(Action::Select(index), |over| {
            let mut content = row(9.).with_main_axis_size(MainAxisSize::Max);
            if text_room >= 28. {
                content.add_child(icon(
                    en::glyph(place),
                    17.,
                    if now { p.accent } else { p.secondary },
                ));
            }
            if text_room >= 108. || (text_room >= 78. && place == Place::Home) {
                content.add_child(self.strong(
                    listing::title(self.shell.tabs.entries()[index].location(), text_room - 45.),
                    13.,
                    p.text,
                ));
            }
            let content = Container::new(content.finish())
                .with_padding_left(12.)
                .finish();
            surface(
                size(text_room, 34., content),
                if over && !now { p.hover } else { clear() },
                7.,
            )
            .finish()
        }));
        if close {
            parts.add_child(self.target(Action::Close(index), |over| {
                let body = surface(
                    size(24., 24., center(icon("glyphs/close.svg", 14., p.text))),
                    if over { p.hover } else { clear() },
                    5.,
                )
                .finish();
                width(32., body)
            }));
        }
        surface(parts.finish(), if now { p.page } else { clear() }, 8.).finish()
    }

    fn titlebar(&self, native: bool, maximized: bool) -> Node {
        let p = self.p;
        let w = self.layout.width;
        let controls = if native {
            0.
        } else if w < 460. {
            32.
        } else {
            44.
        };
        let leading = if cfg!(target_os = "macos") {
            84.
        } else if w < 410. {
            8.
        } else {
            48.
        };
        let room = (w - leading - 3. * controls - 58.).max(40.);
        let tabs = &self.shell.tabs;
        let range = visible_tabs(tabs.entries().len(), tabs.selected(), room);
        self.shell
            .mouse
            .borrow_mut()
            .retain(|action, _| retained(action, &range));
        let tab_w = (room / range.len() as f32).min(204.).floor() - 4.;
        let mut strip = row(0.).with_main_axis_size(MainAxisSize::Max);
        strip.add_child(if leading == 48. {
            width(leading, center(image("app-icon.svg", 25., 25.)))
        } else {
            size(leading, 1., blank())
        });
        for index in range {
            strip.add_child(self.tab(index, tab_w));
            strip.add_child(size(4., 1., blank()));
        }
        strip.add_child(self.button(Action::NewTab, "glyphs/plus.svg", false, true));
        strip.add_child(space());
        if !native {
            for (action, name) in [
                (Action::Minimize, "glyphs/minimize.svg"),
                (
                    Action::Maximize,
                    if maximized {
                        "glyphs/restore.svg"
                    } else {
                        "glyphs/maximize.svg"
                    },
                ),
                (Action::Quit, "glyphs/close.svg"),
            ] {
                strip.add_child(self.target(action, |over| {
                    let danger = over && action == Action::Quit;
                    let bg = if danger {
                        rgb(0xcc3544)
                    } else if over {
                        p.hover
                    } else {
                        clear()
                    };
                    let glyph = icon(name, 18., if danger { rgb(0xffffff) } else { p.text });
                    surface(size(controls, 44., center(glyph)), bg, 0.).finish()
                }));
            }
        }
        surface(height(44., strip.finish()), p.strip, 0.).finish()
    }

    fn navigation_bar(&self) -> Node {
        let p = self.p;
        let t = self.shell.tabs.current();
        let place = t.place();
        let w = self.layout.width;
        let mut bar = row(4.).with_main_axis_size(MainAxisSize::Max);
        bar.add_child(self.button(Action::ToggleNav, "glyphs/sidebar.svg", false, true));
        bar.add_child(self.button(Action::Back, "glyphs/back.svg", false, t.can_go_back()));
        if w > 375. {
            bar.add_child(self.button(
                Action::Forward,
                "glyphs/forward.svg",
                false,
                t.can_go_forward(),
            ));
        }
        if w > 520. {
            bar.add_child(self.button(Action::Up, "glyphs/up.svg", false, place != Place::Home));
            bar.add_child(size(6., 1., blank()));
        }
        let mut path = row(10.).with_main_axis_size(MainAxisSize::Max);
        path.add_child(icon(en::glyph(place), 18., p.accent));
        if w > 310. {
            path.add_child(self.strong(listing::address(t.location(), w), 14., p.text));
        }
        if w > 490. {
            path.add_child(icon("glyphs/chevron-right.svg", 15., p.secondary));
        }
        path.add_child(space());
        if w > 450. {
            if t.location().browsable() {
                path.add_child(self.button(Action::Refresh, "glyphs/refresh.svg", false, true));
            } else {
                path.add_child(icon("glyphs/refresh.svg", 16., p.faint));
            }
        }
        let field = |node| {
            surface(node, p.rail, 7.)
                .with_horizontal_padding(12.)
                .with_foreground_border(outline(p.line, 1.))
                .finish()
        };
        bar.add_child(grow(height(36., field(path.finish()))));
        if w >= 710. {
            let search = row(9.)
                .with_child(icon("glyphs/search.svg", 18., p.secondary))
                .with_child(self.text(en::search(place), 13., p.secondary))
                .finish();
            bar.add_child(size(6., 1., blank()));
            bar.add_child(size((w * 0.24).clamp(200., 350.), 36., field(search)));
        }
        height(
            56.,
            Container::new(bar.finish())
                .with_horizontal_padding(if w > 400. { 16. } else { 6. })
                .finish(),
        )
    }

    fn commands(&self) -> Node {
        let p = self.p;
        let w = self.layout.width;
        let mut line = row(12.).with_main_axis_size(MainAxisSize::Max);
        if w > 450. {
            let new = row(7.)
                .with_child(icon("glyphs/plus.svg", 18., p.faint))
                .with_child(self.text(en::NEW, 14., p.faint))
                .with_child(icon("glyphs/chevron-down.svg", 13., p.faint))
                .finish();
            line.add_child(new);
            line.add_child(divider(p.line));
        }
        if w >= 700. {
            for name in [
                "glyphs/cut.svg",
                "glyphs/copy.svg",
                "glyphs/paste.svg",
                "glyphs/rename.svg",
                "glyphs/share.svg",
                "glyphs/trash.svg",
            ] {
                line.add_child(width(26., center(icon(name, 18., p.faint))));
            }
            line.add_child(divider(p.line));
        }
        let location = self.shell.tabs.current().location();
        let directory = location.browsable() && !location.drives();
        if w > 550. && directory {
            let order = self.shell.listing.descending;
            let label = match order {
                None => en::SORT,
                Some(false) => en::ASCENDING,
                Some(true) => en::DESCENDING,
            };
            line.add_child(self.tool(Action::Sort, "glyphs/sort.svg", label, order.is_some()));
        } else if w > 550. {
            line.add_child(
                row(6.)
                    .with_child(icon("glyphs/sort.svg", 17., p.faint))
                    .with_child(self.text(en::SORT, 13., p.faint))
                    .with_child(icon("glyphs/chevron-down.svg", 13., p.faint))
                    .finish(),
            );
        }
        let view = if self.shell.list {
            "glyphs/list.svg"
        } else {
            "glyphs/grid.svg"
        };
        line.add_child(self.tool(
            Action::ToggleView,
            view,
            en::VIEW,
            self.shell.list || (directory && self.shell.icons),
        ));
        line.add_child(space());
        if w >= 360. {
            line.add_child(self.tool(
                Action::ToggleDetails,
                "glyphs/details.svg",
                en::DETAILS,
                self.shell.details,
            ));
        } else {
            line.add_child(self.button(
                Action::ToggleDetails,
                "glyphs/details.svg",
                self.shell.details,
                true,
            ));
        }
        height(
            47.,
            Container::new(line.finish())
                .with_horizontal_padding(22.)
                .finish(),
        )
    }

    fn tool(
        &self,
        action: Action,
        name: &'static str,
        caption: &'static str,
        active: bool,
    ) -> Node {
        let p = self.p;
        self.target(action, |over| {
            let fg = if active { p.accent } else { p.text };
            let line = row(7.)
                .with_child(icon(name, 18., fg))
                .with_child(self.text(caption, 13., fg));
            let bg = if over {
                p.hover
            } else if active {
                p.tint
            } else {
                clear()
            };
            surface(height(31., line.finish()), bg, 6.)
                .with_horizontal_padding(9.)
                .finish()
        })
    }

    fn nav_row(&self, index: usize, place: Place, row_h: f32) -> Node {
        let p = self.p;
        let active = place == self.shell.place();
        let focus = self.shell.focused == Some(index);
        let wide = self.layout.rail > 60.;
        self.target(Action::Visit(place), |over| {
            let fg = if active { p.accent } else { p.text };
            let bg = if active {
                p.tint
            } else if over {
                p.hover
            } else {
                clear()
            };
            let mut line = row(0.);
            line.add_child(
                surface(
                    size(3., row_h.min(20.), blank()),
                    if active { p.accent } else { clear() },
                    2.,
                )
                .finish(),
            );
            line.add_child(size(if wide { 10. } else { 8. }, 1., blank()));
            line.add_child(icon(
                en::glyph(place),
                row_h.min(19.),
                if active { fg } else { p.secondary },
            ));
            if wide {
                line.add_child(size(12., 1., blank()));
                line.add_child(if active {
                    self.strong(en::title(place), 14., fg)
                } else {
                    self.text(en::title(place), 14., fg)
                });
            }
            let mut base = surface(height(row_h, line.finish()), bg, 7.);
            if focus {
                base = base.with_foreground_border(outline(p.focus, 2.));
            }
            base.finish()
        })
    }

    fn navigation(&self) -> Node {
        let l = &self.layout;
        let p = self.p;
        let wide = l.rail > 60.;
        let pad = if wide { 12. } else { 9. };
        let room = l.height - if l.height >= 360. { 196. } else { 148. };
        let row_h = if wide {
            38.
        } else {
            (room / 10.).clamp(26., 36.)
        };
        let count = Place::NAVIGATION.len();
        let visible = if wide {
            count
        } else {
            ((room / row_h) as usize).min(count)
        };
        let anchor = self
            .shell
            .focused
            .or_else(|| {
                Place::NAVIGATION
                    .iter()
                    .position(|&p| p == self.shell.place())
            })
            .unwrap_or_default();
        let first = (anchor + 1).saturating_sub(visible);
        let mut nav = column(if wide { 2. } else { 0. });
        for (index, place) in Place::NAVIGATION
            .into_iter()
            .enumerate()
            .skip(first)
            .take(visible)
        {
            if wide && (index == 1 || index == 7) {
                let label = if index == 1 {
                    en::FAVORITES
                } else {
                    en::LOCATIONS
                };
                nav.add_child(
                    Container::new(self.strong(label, 12., p.secondary))
                        .with_padding_top(15.)
                        .with_padding_left(13.)
                        .with_padding_bottom(6.)
                        .finish(),
                );
            }
            nav.add_child(self.nav_row(index, place, row_h));
        }
        let body = Container::new(nav.finish())
            .with_horizontal_padding(pad)
            .with_padding_top(if wide { 16. } else { 6. })
            .with_background_color(p.rail)
            .finish();
        width(l.rail, body)
    }

    fn section(&self, title: &'static str, action: Action, open: bool) -> Node {
        let p = self.p;
        self.target(action, |over| {
            let color = if over { p.accent } else { p.text };
            let arrow = if open {
                "glyphs/chevron-down.svg"
            } else {
                "glyphs/chevron-right.svg"
            };
            height(
                28.,
                row(8.)
                    .with_child(icon(arrow, 17., color))
                    .with_child(self.strong(title, 16., color))
                    .finish(),
            )
        })
    }

    fn shortcut(&self, place: Place, small: bool, icon_only: bool) -> Node {
        let p = self.p;
        self.target(Action::Shortcut(place), |over| {
            let (h, w): (f32, f32) = if small { (40., 32.) } else { (83., 52.) };
            let art = image(en::illustration(place), w, (w * 6. / 7.).round());
            if icon_only {
                return height(h, center(art));
            }
            let mut content = row(if small { 8. } else { 14. });
            content.add_child(art);
            content.add_child(self.strong(en::title(place), if small { 13. } else { 14. }, p.text));
            let bg = if over { p.hover } else { p.page };
            let mut card = surface(height(h, content.finish()), bg, 9.)
                .with_horizontal_padding(if small { 8. } else { 17. });
            if !small {
                card =
                    card.with_foreground_border(outline(if over { p.accent } else { p.line }, 1.));
            }
            card.finish()
        })
    }

    fn home(&self) -> Node {
        let l = &self.layout;
        let s = self.shell;
        let p = self.p;
        let cols = l.columns(s.list);
        let small = l.short || s.list || l.content < 610.;
        let pad = if l.content < 520. || l.short {
            12.
        } else {
            32.
        };
        let mut body = column(0.);
        if !l.short {
            body.add_child(self.strong(en::title(Place::Home), 26., p.text));
            body.add_child(height(21., blank()));
        }
        if !l.tiny {
            body.add_child(self.section(en::QUICK, Action::ToggleQuick, s.quick));
            body.add_child(height(if l.short { 5. } else { 14. }, blank()));
        }
        if s.quick || l.tiny {
            let mut cards = column(if small { 0. } else { 12. });
            for chunk in Place::SHORTCUTS.chunks(cols) {
                let mut line =
                    row(if small { 2. } else { 14. }).with_main_axis_size(MainAxisSize::Max);
                for &place in chunk {
                    let only_icon = (l.content - 2. * pad) / (cols as f32) < 140.;
                    line.add_child(grow(self.shortcut(place, small, only_icon)));
                }
                cards.add_child(line.finish());
            }
            body.add_child(cards.finish());
        }
        let room = if l.short {
            l.height - 258.
        } else {
            l.height - 362.
        };
        let used = if !s.quick {
            0.
        } else if small {
            40. * (6 / cols) as f32
        } else {
            95. * (6 / cols) as f32
        };
        if !l.tiny && room - used > 40. {
            body.add_child(height(if l.short { 8. } else { 24. }, blank()));
            body.add_child(rule(p.line));
            body.add_child(height(14., blank()));
            body.add_child(self.section(en::RECENT, Action::ToggleRecent, s.recent));
            if s.recent && room - used > 85. {
                let mut empty = Flex::column()
                    .with_main_axis_size(MainAxisSize::Max)
                    .with_cross_axis_alignment(CrossAxisAlignment::Center)
                    .with_main_axis_alignment(MainAxisAlignment::Center)
                    .with_spacing(6.);
                if room - used > 155. {
                    empty.add_child(
                        surface(
                            size(47., 47., center(icon("glyphs/clock.svg", 25., p.secondary))),
                            p.rail,
                            24.,
                        )
                        .with_margin_bottom(5.)
                        .finish(),
                    );
                }
                empty.add_child(self.strong(en::EMPTY, 15., p.text));
                if room - used > 115. && l.content > 310. {
                    empty.add_child(self.text(en::EMPTY_HINT, 13., p.secondary));
                }
                body.add_child(grow(center(empty.finish())));
            }
        }
        Container::new(body.finish())
            .with_horizontal_padding(pad)
            .with_padding_top(if l.short { 7. } else { 24. })
            .finish()
    }

    fn placeholder(&self) -> Node {
        let place = self.shell.place();
        let p = self.p;
        let mut empty = Flex::column()
            .with_main_axis_size(MainAxisSize::Max)
            .with_main_axis_alignment(MainAxisAlignment::Center)
            .with_cross_axis_alignment(CrossAxisAlignment::Center)
            .with_spacing(12.);
        if !self.layout.tiny {
            empty.add_child(if Place::SHORTCUTS.contains(&place) {
                image(en::illustration(place), 70., 60.)
            } else {
                icon(en::glyph(place), 46., p.secondary)
            });
        }
        empty.add_child(self.strong(en::title(place), 22., p.text));
        if self.layout.content > 280. {
            let hint = if place == Place::Network {
                en::PREVIEW_NETWORK
            } else {
                en::PREVIEW
            };
            empty.add_child(self.text(hint, 14., p.secondary));
        }
        empty.add_child(self.tool(
            Action::Shortcut(Place::Home),
            "glyphs/back.svg",
            en::HOME_LINK,
            true,
        ));
        center(empty.finish())
    }

    fn details(&self) -> Node {
        let p = self.p;
        let place = self.shell.place();
        if let Some(entry) = self.shell.listing.selected() {
            return self.entry_details(entry);
        }
        let mut panel = column(18.);
        panel.add_child(self.strong(en::DETAILS, 16., p.text));
        if !self.layout.tiny {
            panel.add_child(center(if Place::SHORTCUTS.contains(&place) {
                image(en::illustration(place), 70., 60.)
            } else {
                icon(en::glyph(place), 45., p.accent)
            }));
        }
        panel.add_child(center(self.strong(en::title(place), 17., p.text)));
        if !self.layout.tiny {
            panel.add_child(rule(p.line));
            panel.add_child(
                row(0.)
                    .with_child(self.text(en::TYPE, 13., p.secondary))
                    .with_child(space())
                    .with_child(self.text(en::LOCATION, 13., p.text))
                    .finish(),
            );
        }
        width(
            self.layout.detail,
            surface(panel.finish(), p.rail, 0.)
                .with_uniform_padding(20.)
                .finish(),
        )
    }

    fn body(&self) -> Node {
        let mut body = Flex::row()
            .with_main_axis_size(MainAxisSize::Max)
            .with_cross_axis_alignment(CrossAxisAlignment::Stretch);
        if self.layout.rail > 0. {
            body.add_child(self.navigation());
            body.add_child(width(
                1.,
                Rect::new().with_background_color(self.p.line).finish(),
            ));
        }
        if self.layout.content > 1. {
            let page = if self.shell.place() == Place::Home {
                self.home()
            } else if self.shell.tabs.current().location().browsable() {
                self.listing()
            } else {
                self.placeholder()
            };
            body.add_child(grow(page));
        }
        if self.layout.detail > 0. {
            body.add_child(self.details());
        }
        body.finish()
    }

    fn status(&self) -> Node {
        let p = self.p;
        let s = self.shell;
        let mode = match s.theme {
            Theme::System => "glyphs/monitor.svg",
            Theme::Light => "glyphs/sun.svg",
            Theme::Dark => "glyphs/moon.svg",
        };
        let label = if s.place() == Place::Home {
            Cow::Borrowed(en::SHORTCUTS)
        } else if s.tabs.current().location().browsable() {
            if s.listing.loading {
                Cow::Borrowed(en::LOADING)
            } else if s.listing.sorting() {
                Cow::Borrowed(en::SORTING)
            } else if s.listing.error.is_some() && !s.listing.rows.is_empty() {
                Cow::Borrowed(en::PARTIAL)
            } else {
                Cow::Owned(en::count(s.listing.rows.len()))
            }
        } else {
            Cow::Borrowed(en::NONE)
        };
        let mut line = row(12.).with_main_axis_size(MainAxisSize::Max);
        line.add_child(self.text(label, 12., p.secondary));
        let selected = s.listing.selection_count();
        if selected > 1 && self.layout.width > 520. {
            line.add_child(divider(p.line));
            line.add_child(self.text(format!("{selected} {}", en::SELECTED), 12., p.secondary));
        }
        if s.tabs.entries().len() > 1 && self.layout.width > 490. {
            line.add_child(divider(p.line));
            line.add_child(self.text(
                format!(
                    "{}  {} / {}",
                    en::TAB_LIMIT,
                    s.tabs.selected() + 1,
                    s.tabs.entries().len()
                ),
                12.,
                p.secondary,
            ));
        }
        line.add_child(space());
        line.add_child(self.target(Action::CycleTheme, |over| {
            let color = if over { p.accent } else { p.secondary };
            let group = row(7.)
                .with_child(icon(mode, 16., color))
                .with_child(self.text(en::theme(s.theme), 12., color));
            surface(
                height(26., group.finish()),
                if over { p.hover } else { clear() },
                5.,
            )
            .with_horizontal_padding(8.)
            .finish()
        }));
        height(
            33.,
            surface(line.finish(), p.rail, 0.)
                .with_horizontal_padding(16.)
                .finish(),
        )
    }
}

pub(super) fn render(shell: &Shell, w: f32, h: f32, native: bool, maximized: bool) -> Node {
    let p = Palette::new(shell.theme.dark(shell.system_dark));
    let frame = Frame {
        shell,
        layout: Layout::new(w, h, shell.nav, shell.details),
        p,
    };
    let mut page = column(0.).with_main_axis_size(MainAxisSize::Max);
    page.add_child(frame.titlebar(native, maximized));
    if h >= 160. {
        page.add_child(frame.navigation_bar());
    }
    if h >= 360. {
        page.add_child(rule(p.line));
        page.add_child(frame.commands());
    }
    page.add_child(rule(p.line));
    page.add_child(grow(frame.body()));
    if h >= 240. {
        page.add_child(rule(p.line));
        page.add_child(frame.status());
    }
    surface(page.finish(), p.page, 0.).finish()
}

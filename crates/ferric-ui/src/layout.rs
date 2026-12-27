//! Window sizing uses WarpUI's logical client pixels. The renderer handles the
//! backing scale once, including when moving between displays.
use std::ops::Range;

#[derive(Debug)]
pub(super) struct Layout {
    pub width: f32,
    pub height: f32,
    pub rail: f32,
    pub detail: f32,
    pub content: f32,
    pub short: bool,
    pub tiny: bool,
}

impl Layout {
    pub fn new(width: f32, height: f32, nav: bool, details: bool) -> Self {
        let compact = width < 760.;
        let short = height < 580.;
        let tiny = height < 420.;
        let rail = if !nav || width < 360. || height < 240. {
            0.
        } else if compact || height < 690. || (details && width < 940.) {
            60.
        } else {
            216.
        };
        let detail = if !details {
            0.
        } else if width - rail < 590. {
            (width - rail).max(0.)
        } else {
            232.
        };
        let content = (width - rail - detail).max(0.);
        Self {
            width,
            height,
            rail,
            detail,
            content,
            short,
            tiny,
        }
    }

    pub fn columns(&self, list: bool) -> usize {
        if self.tiny {
            3
        } else if list && !self.short {
            1
        } else if self.content >= 686. {
            3
        } else {
            2
        }
    }
}

/// O(1) bounds for an overflow strip. Always include the active tab.
/// No view or hit target is allocated for a tab outside this range.
pub(super) fn visible_tabs(count: usize, active: usize, room: f32) -> Range<usize> {
    let slots = ((room / 130.) as usize).max(1).min(count);
    let end = (active.saturating_add(1)).max(slots).min(count);
    end - slots..end
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn active_tab_is_visible_even_in_a_narrow_window() {
        for count in [1, 2, 3, 8, 25, 100_000] {
            for active in [0, count / 2, count - 1] {
                for width in [0., 120., 460., 1120.] {
                    let range = visible_tabs(count, active, width);
                    assert!(range.contains(&active) && range.end <= count && range.len() <= 8);
                }
            }
        }
    }

    #[test]
    fn scale_changes_preserve_logical_space_and_never_overcommit_sidebars() {
        for percent in (100..=300).step_by(25) {
            let scale = percent as f32 / 100.;
            for (w, h) in [(1920., 1080.), (3840., 2160.), (1280., 800.)] {
                for nav in [true, false] {
                    for details in [true, false] {
                        let layout = Layout::new(w / scale, h / scale, nav, details);
                        let sum = layout.rail + layout.detail + layout.content;
                        assert!((sum * scale - w).abs() < 0.01);
                        assert!(layout.content >= 0. && layout.rail >= 0. && layout.detail >= 0.);
                        assert!(details || layout.content > 280.);
                        if nav && h / scale >= 240. && w / scale >= 360. {
                            assert!(layout.rail > 0.);
                        }
                    }
                }
            }
        }
    }
}

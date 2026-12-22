//! Focus clearance under sticky bars, ported from
//! `src/renderer/helpers/focusClearance.js`. There is no direct unit
//! test for that module; the tests below cover the branches of its
//! source.
//!
//! The caller owns the DOM: walking ancestors, `elementFromPoint` hit
//! testing, and the actual `scrollBy`. This module decides whether a
//! focused element is covered and by how much to scroll. Root
//! scroll-padding can't do this, because Chromium then also scrolls the
//! page to move elements inside those bars out of the padding.

/// Room between a revealed control and the bar above it, enough for its
/// focus ring.
pub const FOCUS_CLEARANCE_GAP: f64 = 8.0;
/// The header, a top tab bar, a page toolbar and a pinned player can
/// stack.
pub const MAX_STACKED_BARS: usize = 4;

/// A computed `position` value, as far as this module cares.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Position {
    Sticky,
    Fixed,
    Other,
}

impl Position {
    pub fn from_css(value: &str) -> Self {
        match value {
            "sticky" => Position::Sticky,
            "fixed" => Position::Fixed,
            _ => Position::Other,
        }
    }
}

/// The nearest pinned (`sticky` or `fixed`) ancestor: its index in
/// `positions` and its position. The caller supplies the computed
/// positions from the element up to but excluding the document body,
/// matching the JS walk, which stops at the body. A pinned element
/// stays in place while the page scrolls under it.
pub fn find_pinned_ancestor(positions: &[Position]) -> Option<(usize, Position)> {
    positions
        .iter()
        .position(|p| matches!(p, Position::Sticky | Position::Fixed))
        .map(|index| (index, positions[index]))
}

/// The x coordinate to hit-test at: the target's horizontal center,
/// clamped into the viewport.
pub fn hit_test_x(rect_left: f64, rect_width: f64, inner_width: f64) -> f64 {
    (rect_left + rect_width / 2.0).clamp(0.0, inner_width - 1.0)
}

/// What one `elementFromPoint` probe found at the current clear top.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Hit {
    /// Nothing there.
    None,
    /// The hit is the target itself or inside it / containing it.
    TargetRelated,
    /// Some other element; `bar` is its nearest pinned ancestor's
    /// position and bottom edge, if it has one.
    Other { bar: Option<(Position, f64)> },
}

/// The guards before any scrolling: no view, the target is not the
/// active element, it is not `:focus-visible`, or it sits inside a
/// sticky/fixed element (scrolling the page doesn't move those, so
/// they are left alone).
pub fn should_reveal(
    has_view: bool,
    is_active_element: bool,
    focus_visible: bool,
    pinned_ancestor: Option<Position>,
) -> bool {
    has_view && is_active_element && focus_visible && pinned_ancestor.is_none()
}

/// How far to scroll (`scrollBy` top, negative) so the focused element
/// no longer sits under the sticky bars at its top, or `None` when it
/// is already clear or has no size. The caller probes with
/// `elementFromPoint` at [`hit_test_x`] and the running clear top
/// (starting at `max(rect_top, 0)`, then each covering bar's bottom),
/// feeding each result to `probe`; bars that stack below the ones
/// covering the target would cover it once the page scrolls it below
/// them, so the search continues past its bottom. Fixed elements are
/// overlays and the bottom bars, which scroll-padding keeps clear, and
/// a bar as tall as the window, such as the side navigation, isn't
/// above the target.
pub fn reveal_scroll_top(
    rect_top: f64,
    rect_width: f64,
    rect_height: f64,
    inner_height: f64,
    mut probe: impl FnMut(f64) -> Hit,
) -> Option<f64> {
    if rect_width == 0.0 && rect_height == 0.0 {
        return None;
    }
    let mut clear_top = rect_top.max(0.0);
    for _ in 0..MAX_STACKED_BARS {
        if clear_top >= inner_height {
            break;
        }
        let bar = match probe(clear_top + 0.5) {
            Hit::None | Hit::TargetRelated => break,
            Hit::Other { bar } => bar,
        };
        let Some((Position::Sticky, bar_bottom)) = bar else {
            break;
        };
        if bar_bottom <= clear_top || bar_bottom >= inner_height {
            break;
        }
        clear_top = bar_bottom;
    }
    let covered = clear_top - rect_top;
    if covered > 0.0 {
        Some(-(covered + FOCUS_CLEARANCE_GAP))
    } else {
        None
    }
}

/// Whether installing the focus listener does anything: without a view
/// the JS returns a no-op remover.
pub fn install_focus_clearance(has_view: bool) -> bool {
    has_view
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sticky(bottom: f64) -> Hit {
        Hit::Other {
            bar: Some((Position::Sticky, bottom)),
        }
    }

    #[test]
    fn nearest_pinned_ancestor_wins() {
        assert_eq!(
            find_pinned_ancestor(&[Position::Other, Position::Fixed, Position::Sticky]),
            Some((1, Position::Fixed))
        );
        assert_eq!(
            find_pinned_ancestor(&[Position::Sticky]),
            Some((0, Position::Sticky))
        );
        assert_eq!(find_pinned_ancestor(&[Position::Other]), None);
        assert_eq!(find_pinned_ancestor(&[]), None);
        assert_eq!(Position::from_css("sticky"), Position::Sticky);
        assert_eq!(Position::from_css("fixed"), Position::Fixed);
        assert_eq!(Position::from_css("relative"), Position::Other);
    }

    #[test]
    fn hit_test_x_is_the_clamped_center() {
        assert_eq!(hit_test_x(100.0, 50.0, 800.0), 125.0);
        assert_eq!(hit_test_x(-100.0, 50.0, 800.0), 0.0);
        assert_eq!(hit_test_x(790.0, 50.0, 800.0), 799.0);
    }

    #[test]
    fn guards_leave_pinned_and_unfocused_targets_alone() {
        assert!(should_reveal(true, true, true, None));
        assert!(!should_reveal(false, true, true, None));
        assert!(!should_reveal(true, false, true, None));
        assert!(!should_reveal(true, true, false, None));
        assert!(!should_reveal(true, true, true, Some(Position::Sticky)));
        assert!(!should_reveal(true, true, true, Some(Position::Fixed)));
        assert!(install_focus_clearance(true));
        assert!(!install_focus_clearance(false));
    }

    #[test]
    fn uncovered_and_sizeless_targets_do_not_scroll() {
        // The probe immediately finds the target itself.
        assert_eq!(
            reveal_scroll_top(200.0, 100.0, 40.0, 800.0, |_| Hit::TargetRelated),
            None
        );
        assert_eq!(
            reveal_scroll_top(200.0, 100.0, 40.0, 800.0, |_| Hit::None),
            None
        );
        // Zero-size targets are skipped without probing.
        assert_eq!(
            reveal_scroll_top(200.0, 0.0, 0.0, 800.0, |_| panic!("must not probe")),
            None
        );
    }

    #[test]
    fn stacked_sticky_bars_accumulate() {
        let hits = [sticky(64.0), sticky(112.0), Hit::TargetRelated];
        let mut probes = Vec::new();
        let scroll = reveal_scroll_top(10.0, 100.0, 40.0, 800.0, |y| {
            probes.push(y);
            hits[probes.len() - 1]
        });
        // Covered by 112 - 10, plus the focus-ring gap.
        assert_eq!(scroll, Some(-(102.0 + FOCUS_CLEARANCE_GAP)));
        // Probes start at the target top and follow each bar's bottom.
        assert_eq!(probes, vec![10.5, 64.5, 112.5]);
    }

    #[test]
    fn fixed_unpinned_and_window_tall_bars_stop_the_search() {
        for hit in [
            Hit::Other {
                bar: Some((Position::Fixed, 64.0)),
            },
            Hit::Other { bar: None },
            sticky(800.0), // as tall as the window
            sticky(5.0),   // not below the clear top
        ] {
            assert_eq!(
                reveal_scroll_top(10.0, 100.0, 40.0, 800.0, |_| hit),
                None,
                "{hit:?}"
            );
        }
    }

    #[test]
    fn at_most_four_bars_are_followed() {
        let mut bottom = 0.0;
        let mut probes = 0;
        let scroll = reveal_scroll_top(0.0, 100.0, 40.0, 800.0, |_| {
            probes += 1;
            bottom += 50.0;
            sticky(bottom)
        });
        assert_eq!(probes, MAX_STACKED_BARS);
        assert_eq!(scroll, Some(-(200.0 + FOCUS_CLEARANCE_GAP)));
    }

    #[test]
    fn a_target_above_the_viewport_scrolls_into_clear_space() {
        // rect_top is negative: the clear top starts at 0, already
        // covering 30px before any bar is found.
        assert_eq!(
            reveal_scroll_top(-30.0, 100.0, 40.0, 800.0, |_| Hit::TargetRelated),
            Some(-(30.0 + FOCUS_CLEARANCE_GAP))
        );
    }
}

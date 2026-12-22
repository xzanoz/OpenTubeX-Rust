//! The SCSS mixins of `_utils.scss`
//! (`src/renderer/scss-partials/_utils.scss`): the side-nav state
//! selectors and the fixed top bar whose width follows the nav.
//!
//! Caller boundary: SCSS compilation, the classes the app toggles
//! on its root (`isSideNavOpen`, `hideLabelsSideBar`), and the
//! theme custom properties (`--top-nav-sticky-offset`,
//! `--desktop-nav-rail-width`) stay with the caller. There is no
//! JavaScript unit test for these mixins, so the tests below
//! follow their rules. Preserved quirks: each state mixin matches
//! both a descendant (`.isSideNavOpen &`) and the element itself
//! carrying the class (`.isSideNavOpen#{&}`); the labels-hidden
//! rule is written after the side-nav-open rule, so it wins when
//! both states hold; and at or below 680px the bar is full width
//! in every state.

/// Root class present while the side nav is open.
pub const SIDE_NAV_OPEN_CLASS: &str = "isSideNavOpen";
/// Root class present while the side bar labels are hidden.
pub const HIDE_LABELS_SIDE_BAR_CLASS: &str = "hideLabelsSideBar";
/// The fixed top bar's stacking order.
pub const FIXED_TOP_BAR_Z_INDEX: i32 = 3;
/// The nav width the bar leaves room for while the side nav is
/// open: `calc(100% - 200px)`.
pub const SIDE_NAV_OPEN_WIDTH_PX: f64 = 200.0;
/// The nav width the bar leaves room for while labels are hidden:
/// `calc(100% - 60px)`.
pub const LABELS_HIDDEN_WIDTH_PX: f64 = 60.0;
/// The viewport width at or below which the bar is full width:
/// `@media only screen and (width <= 680px)`.
pub const FULL_WIDTH_MAX_VIEWPORT_PX: f64 = 680.0;

/// The selectors `is-side-nav-open` expands to for a base selector:
/// the base as a descendant of `.isSideNavOpen`, and the base
/// itself also carrying `.isSideNavOpen`.
pub fn is_side_nav_open_selectors(base: &str) -> [String; 2] {
    [
        format!(".{SIDE_NAV_OPEN_CLASS} {base}"),
        format!(".{SIDE_NAV_OPEN_CLASS}{base}"),
    ]
}

/// The selectors `are-side-bar-labels-hidden` expands to for a
/// base selector, in the same descendant-or-self pair.
pub fn are_side_bar_labels_hidden_selectors(base: &str) -> [String; 2] {
    [
        format!(".{HIDE_LABELS_SIDE_BAR_CLASS} {base}"),
        format!(".{HIDE_LABELS_SIDE_BAR_CLASS}{base}"),
    ]
}

/// The fixed top bar's inline size: the viewport minus the nav it
/// sits beside. By default that is the caller's
/// `--desktop-nav-rail-width`; an open side nav leaves 200px and
/// hidden labels leave 60px, with the labels-hidden rule winning
/// when both hold because it comes later in the mixin. At or
/// below a 680px viewport the bar spans the full width in every
/// state. Its block-start offset is the caller's
/// `--top-nav-sticky-offset` and its inline-end offset is 0.
pub fn fixed_top_bar_inline_px(
    viewport_inline_px: f64,
    desktop_nav_rail_width_px: f64,
    side_nav_open: bool,
    side_bar_labels_hidden: bool,
) -> f64 {
    if viewport_inline_px <= FULL_WIDTH_MAX_VIEWPORT_PX {
        return viewport_inline_px;
    }
    if side_bar_labels_hidden {
        viewport_inline_px - LABELS_HIDDEN_WIDTH_PX
    } else if side_nav_open {
        viewport_inline_px - SIDE_NAV_OPEN_WIDTH_PX
    } else {
        viewport_inline_px - desktop_nav_rail_width_px
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn side_nav_open_matches_descendant_and_self() {
        assert_eq!(
            is_side_nav_open_selectors(".topBar"),
            [".isSideNavOpen .topBar", ".isSideNavOpen.topBar"]
        );
    }

    #[test]
    fn labels_hidden_matches_descendant_and_self() {
        assert_eq!(
            are_side_bar_labels_hidden_selectors(".topBar"),
            [".hideLabelsSideBar .topBar", ".hideLabelsSideBar.topBar"]
        );
    }

    #[test]
    fn top_bar_leaves_room_for_the_nav_rail_by_default() {
        assert_eq!(fixed_top_bar_inline_px(1280.0, 72.0, false, false), 1208.0);
    }

    #[test]
    fn top_bar_shrinks_for_an_open_side_nav() {
        assert_eq!(fixed_top_bar_inline_px(1280.0, 72.0, true, false), 1080.0);
    }

    #[test]
    fn top_bar_widens_when_labels_are_hidden() {
        assert_eq!(fixed_top_bar_inline_px(1280.0, 72.0, false, true), 1220.0);
    }

    #[test]
    fn labels_hidden_wins_over_side_nav_open() {
        assert_eq!(fixed_top_bar_inline_px(1280.0, 72.0, true, true), 1220.0);
    }

    #[test]
    fn top_bar_is_full_width_at_or_below_680px() {
        assert_eq!(fixed_top_bar_inline_px(680.0, 72.0, false, false), 680.0);
        assert_eq!(fixed_top_bar_inline_px(680.0, 72.0, true, false), 680.0);
        assert_eq!(fixed_top_bar_inline_px(480.0, 72.0, false, true), 480.0);
        assert_eq!(fixed_top_bar_inline_px(681.0, 72.0, false, false), 609.0);
    }
}

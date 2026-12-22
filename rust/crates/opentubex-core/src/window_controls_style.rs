//! The stylesheet geometry of `WindowControls.css`
//! (`src/renderer/components/WindowControls/WindowControls.css`),
//! the minimize, maximize, and close buttons pinned to a physical
//! window edge in the Adwaita and Breeze desktop styles.
//!
//! Caller boundary: Vue rendering, the window actions, the desktop
//! layout that sets `--window-control-gap`, `--window-control-edge`,
//! and `--window-control-size`, the modal backdrop and full window
//! player state on `<html>`, and the theme custom properties
//! (`--top-nav-height`, `--top-tab-bar-height`,
//! `--primary-text-color`) stay with the caller. There is no
//! JavaScript unit test for this stylesheet, so the tests below
//! follow its rules. Preserved quirks: placement uses physical
//! `left` and `right`, not logical properties, because the
//! controls sit at physical window edges; the modal backdrop rule
//! drops the z-index to 79, just under the backdrops that stack
//! from 80; and the maximized hit area extends through a
//! `::before` half a bar above each button.

/// Stacking order of the controls, and under a modal backdrop.
pub const Z_INDEX: i32 = 10000;
pub const MODAL_BACKDROP_Z_INDEX: i32 = 79;

/// Fallback block size of the control bar, `--top-nav-height`'s
/// fallback, also the `::before` hit area height.
pub const TOP_NAV_HEIGHT_FALLBACK_PX: f64 = 60.0;
/// Block size over a vertical tab bar on the controls' own side.
/// The top bar reserves room for its scrollbar below 32px.
pub const VERTICAL_TABS_BLOCK_PX: f64 = 32.0;

/// Adwaita button corner radius, as a share of its size: a circle.
pub const ADWAITA_RADIUS_SHARE: f64 = 0.5;
/// Share of the current color mixed into an Adwaita button:
/// rest, hover, pressed.
pub const ADWAITA_BACKGROUND_MIX: f64 = 0.10;
pub const ADWAITA_HOVER_MIX: f64 = 0.15;
pub const ADWAITA_ACTIVE_MIX: f64 = 0.30;
/// Adwaita glyph size, square, and its stroke width.
pub const ADWAITA_GLYPH_PX: f64 = 16.0;
pub const ADWAITA_STROKE_WIDTH: f64 = 1.5;

/// Breeze glyph size, square, and its stroke width.
pub const BREEZE_GLYPH_PX: f64 = 18.0;
pub const BREEZE_STROKE_WIDTH: f64 = 1.1;
/// Breeze mask glyph stroke.
pub const BREEZE_MASK_STROKE: &str = "#000";
/// Breeze hover circle opacity: rest, hover, pressed.
pub const BREEZE_HOVER_CIRCLE_OPACITY: f64 = 0.0;
pub const BREEZE_HOVER_CIRCLE_HOVER_OPACITY: f64 = 1.0;
pub const BREEZE_HOVER_CIRCLE_ACTIVE_OPACITY: f64 = 0.7;
/// Breeze close button colors on hover: circle fill, glyph stroke.
pub const BREEZE_CLOSE_HOVER_FILL: &str = "#da4453";
pub const BREEZE_CLOSE_HOVER_STROKE: &str = "#fcfcfc";

/// Opacity of a control in an inactive window, unless hovered.
pub const INACTIVE_OPACITY: f64 = 0.6;

/// Which physical edge the controls pin to.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Side {
    Left,
    Right,
}

/// The desktop button style.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Style {
    Adwaita,
    Breeze,
}

/// The controls' z-index: above everything, except under a modal
/// backdrop, which dims and blurs them and takes their clicks.
pub fn z_index(modal_backdrop: bool) -> i32 {
    if modal_backdrop {
        MODAL_BACKDROP_Z_INDEX
    } else {
        Z_INDEX
    }
}

/// Whether the controls render at all: the full window player
/// covers the window like fullscreen, which hides them.
pub fn is_displayed(player_full_window: bool) -> bool {
    !player_full_window
}

/// The control bar's block size. Over a vertical tab bar on the
/// controls' own side it is 32px, which outranks the top tab bar
/// height; over the top navigation it is the nav height.
pub fn block_size_px(
    side: Side,
    top_tabs: bool,
    vertical_tabs_side: Option<Side>,
    top_tab_bar_height_px: f64,
    top_nav_height_px: Option<f64>,
) -> f64 {
    if vertical_tabs_side == Some(side) {
        VERTICAL_TABS_BLOCK_PX
    } else if top_tabs {
        top_tab_bar_height_px
    } else {
        top_nav_height_px.unwrap_or(TOP_NAV_HEIGHT_FALLBACK_PX)
    }
}

/// How far the maximized hit area (`::before`) reaches past the
/// outermost button toward the window corner: the edge padding,
/// for the first button on the left and the last on the right.
/// Other buttons reach only their own box.
pub fn hit_area_corner_extension_px(
    side: Side,
    is_first: bool,
    is_last: bool,
    edge_px: f64,
) -> f64 {
    match side {
        Side::Left if is_first => edge_px,
        Side::Right if is_last => edge_px,
        _ => 0.0,
    }
}

/// The hit area's height: the top nav height, fallback included,
/// starting half a bar above the button (`bottom: 50%`).
pub fn hit_area_height_px(top_nav_height_px: Option<f64>) -> f64 {
    top_nav_height_px.unwrap_or(TOP_NAV_HEIGHT_FALLBACK_PX)
}

/// Share of the current color mixed into a button's background,
/// when the style paints one: Adwaita always does, Breeze never.
pub fn background_mix(style: Style, hover: bool, pressed: bool) -> Option<f64> {
    match style {
        Style::Breeze => None,
        Style::Adwaita if pressed => Some(ADWAITA_ACTIVE_MIX),
        Style::Adwaita if hover => Some(ADWAITA_HOVER_MIX),
        Style::Adwaita => Some(ADWAITA_BACKGROUND_MIX),
    }
}

/// A button glyph's size and stroke width in each style.
pub fn glyph_px(style: Style) -> f64 {
    match style {
        Style::Adwaita => ADWAITA_GLYPH_PX,
        Style::Breeze => BREEZE_GLYPH_PX,
    }
}

pub fn glyph_stroke_width(style: Style) -> f64 {
    match style {
        Style::Adwaita => ADWAITA_STROKE_WIDTH,
        Style::Breeze => BREEZE_STROKE_WIDTH,
    }
}

/// The Breeze hover circle's opacity. Pressed only counts while
/// hovered, since `:active` follows `:hover` in the cascade for a
/// pointer press; the pressed rule itself names no hover.
pub fn breeze_hover_circle_opacity(hover: bool, pressed: bool) -> f64 {
    if pressed {
        BREEZE_HOVER_CIRCLE_ACTIVE_OPACITY
    } else if hover {
        BREEZE_HOVER_CIRCLE_HOVER_OPACITY
    } else {
        BREEZE_HOVER_CIRCLE_OPACITY
    }
}

/// Whether a Breeze glyph is hidden: on hover, every button but
/// close swaps its glyph for the filled hover circle; close keeps
/// its glyph, restroked light on the red circle.
pub fn breeze_glyph_hidden(is_close: bool, hover: bool) -> bool {
    hover && !is_close
}

/// A control's opacity: dimmed in an inactive window unless the
/// pointer is over it.
pub fn control_opacity(inactive_window: bool, hover: bool) -> f64 {
    if inactive_window && !hover {
        INACTIVE_OPACITY
    } else {
        1.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modal_backdrop_drops_the_controls_below_it() {
        assert_eq!(z_index(false), 10000);
        assert_eq!(z_index(true), 79);
        assert!(is_displayed(false));
        assert!(!is_displayed(true));
    }

    #[test]
    fn block_size_follows_the_bar_under_the_controls() {
        assert_eq!(block_size_px(Side::Right, false, None, 40.0, None), 60.0);
        assert_eq!(
            block_size_px(Side::Right, false, None, 40.0, Some(52.0)),
            52.0
        );
        assert_eq!(block_size_px(Side::Right, true, None, 40.0, None), 40.0);
        assert_eq!(
            block_size_px(Side::Left, true, Some(Side::Left), 40.0, None),
            32.0
        );
        assert_eq!(
            block_size_px(Side::Left, true, Some(Side::Right), 40.0, None),
            40.0
        );
        assert_eq!(
            block_size_px(Side::Right, false, Some(Side::Right), 40.0, Some(52.0)),
            32.0
        );
    }

    #[test]
    fn hit_area_reaches_the_corner_only_from_the_outermost_button() {
        assert_eq!(
            hit_area_corner_extension_px(Side::Left, true, false, 12.0),
            12.0
        );
        assert_eq!(
            hit_area_corner_extension_px(Side::Left, false, true, 12.0),
            0.0
        );
        assert_eq!(
            hit_area_corner_extension_px(Side::Right, false, true, 12.0),
            12.0
        );
        assert_eq!(
            hit_area_corner_extension_px(Side::Right, true, false, 12.0),
            0.0
        );
        assert_eq!(hit_area_height_px(None), 60.0);
        assert_eq!(hit_area_height_px(Some(52.0)), 52.0);
    }

    #[test]
    fn adwaita_tints_and_breeze_does_not() {
        assert_eq!(background_mix(Style::Adwaita, false, false), Some(0.10));
        assert_eq!(background_mix(Style::Adwaita, true, false), Some(0.15));
        assert_eq!(background_mix(Style::Adwaita, true, true), Some(0.30));
        assert_eq!(background_mix(Style::Breeze, true, true), None);
        assert_eq!(glyph_px(Style::Adwaita), 16.0);
        assert_eq!(glyph_px(Style::Breeze), 18.0);
        assert_eq!(glyph_stroke_width(Style::Adwaita), 1.5);
        assert_eq!(glyph_stroke_width(Style::Breeze), 1.1);
    }

    #[test]
    fn breeze_hover_circle_and_glyph_swap() {
        assert_eq!(breeze_hover_circle_opacity(false, false), 0.0);
        assert_eq!(breeze_hover_circle_opacity(true, false), 1.0);
        assert_eq!(breeze_hover_circle_opacity(true, true), 0.7);
        assert!(breeze_glyph_hidden(false, true));
        assert!(!breeze_glyph_hidden(true, true));
        assert!(!breeze_glyph_hidden(false, false));
    }

    #[test]
    fn inactive_window_dims_unhovered_controls() {
        assert_eq!(control_opacity(true, false), 0.6);
        assert_eq!(control_opacity(true, true), 1.0);
        assert_eq!(control_opacity(false, false), 1.0);
    }
}

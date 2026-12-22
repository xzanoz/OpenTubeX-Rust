//! Stylesheet geometry of
//! `src/renderer/components/FtShakaVideoPlayer/opentubex/playerMenu.css`:
//! player menu sizing, submenu header, switch geometry, and animation
//! timing.
//!
//! Caller boundary: Shaka DOM and menu state, applying styles, and
//! custom properties (`--ui-roundness`, `--font-scale`, tile and
//! option sizes, motion tokens) stay with the caller. Tests follow
//! the stylesheet rules.

pub const SUBMENU_HEADER_SIZE_PX: f64 = 39.0;
pub const SUBMENU_HEADER_GAP_PX: f64 = 5.0;
pub const MENU_PADDING_PX: f64 = 5.0;
pub const COMPACT_SUBMENU_HEADER_SIZE_PX: f64 = 36.0;
pub const COMPACT_SUBMENU_HEADER_GAP_PX: f64 = 4.0;
pub const COMPACT_MENU_PADDING_PX: f64 = 6.0;
pub const MENU_MAX_INLINE_PX: f64 = 400.0;
pub const MENU_VIEWPORT_MARGIN_PX: f64 = 24.0;
pub const MENU_MAX_BLOCK_PX: f64 = 340.0;
pub const MENU_MAX_BLOCK_VH: f64 = 50.0;
pub const SWITCH_WIDTH_PX: f64 = 34.0;
pub const SWITCH_HEIGHT_PX: f64 = 20.0;
pub const SWITCH_BORDER_PX: f64 = 2.0;
pub const SWITCH_THUMB_PX: f64 = 14.0;
pub const TILE_MIN_INLINE_PX: f64 = 90.0;
pub const TILE_RADIUS_PX: f64 = 10.0;
pub const TILE_LABEL_FONT_PX: f64 = 11.0;
pub const TILE_VALUE_FONT_PX: f64 = 10.0;
pub const OPTION_FONT_PX: f64 = 11.0;
pub const HEADER_ACTION_FONT_PX: f64 = 12.0;
pub const HEADER_ACTION_SIZE_PX: f64 = 28.0;
pub const MENU_RADIUS_PX: f64 = 16.0;
pub const PILL_RADIUS_PX: f64 = 999.0;
pub const FADE_IN_MS: u32 = 150;
pub const OPEN_MS: u32 = 200;
pub const ZOOM_MS: u32 = 300;
pub const CLOSE_MS: u32 = 80;
pub const LINE_CLAMP: u32 = 2;

/// Menu width: at most 400px, and 24px narrower than its container.
pub fn menu_inline_size_px(container_px: f64) -> f64 {
    MENU_MAX_INLINE_PX.min(container_px - MENU_VIEWPORT_MARGIN_PX)
}

/// Menu height cap: the smaller of 50vh and 340px.
pub fn menu_max_block_px(viewport_height_px: f64) -> f64 {
    (MENU_MAX_BLOCK_VH / 100.0 * viewport_height_px).min(MENU_MAX_BLOCK_PX)
}

/// Switch inline padding centers the thumb: (height - 2*border -
/// thumb) / 2, which is 1px with the default tokens.
pub fn switch_padding_inline_px() -> f64 {
    (SWITCH_HEIGHT_PX - 2.0 * SWITCH_BORDER_PX - SWITCH_THUMB_PX) / 2.0
}

/// Switch track radius is half its height, scaled by roundness but
/// never below the unscaled half-height.
pub fn switch_border_radius_px(ui_roundness: f64) -> f64 {
    SWITCH_HEIGHT_PX / 2.0 * ui_roundness.max(1.0)
}

/// Checked switch thumb travels width minus height; in RTL the sign
/// flips.
pub fn switch_thumb_translate_px(rtl: bool) -> f64 {
    if rtl {
        SWITCH_HEIGHT_PX - SWITCH_WIDTH_PX
    } else {
        SWITCH_WIDTH_PX - SWITCH_HEIGHT_PX
    }
}

/// Switch thumb glyph is 80% of the thumb size.
pub fn switch_thumb_font_px() -> f64 {
    SWITCH_THUMB_PX * 0.8
}

/// Submenu content starts below the header plus 4px.
pub fn submenu_padding_block_start_px(header_size_px: f64) -> f64 {
    header_size_px + 4.0
}

/// Header action vertical inset centers a 28px action in the header
/// area left after padding and the 1px divider.
pub fn header_action_inset_block_start_px(header_size_px: f64, menu_padding_px: f64) -> f64 {
    (header_size_px - menu_padding_px - 1.0 - HEADER_ACTION_SIZE_PX) / 2.0
}

/// Footer block margin above is header size plus header gap; below it
/// pulls back by the menu padding.
pub fn footer_margin_block_px(
    header_size_px: f64,
    header_gap_px: f64,
    menu_padding_px: f64,
) -> (f64, f64) {
    (header_size_px + header_gap_px, -menu_padding_px)
}

/// Option list bottom margin compensates the option gap (default 4px)
/// against an 8px target.
pub fn option_margin_block_end_px(option_gap_px: Option<f64>) -> f64 {
    8.0 - option_gap_px.unwrap_or(4.0)
}

/// Tile and menu radii scale with UI roundness.
pub fn tile_border_radius_px(ui_roundness: f64) -> f64 {
    TILE_RADIUS_PX * ui_roundness
}

pub fn menu_border_radius_px(ui_roundness: f64) -> f64 {
    MENU_RADIUS_PX * ui_roundness
}

pub fn pill_border_radius_px(ui_roundness: f64) -> f64 {
    PILL_RADIUS_PX * ui_roundness
}

/// Tile marker grows from 6px to 12px with roundness.
pub fn tile_marker_size_px(ui_roundness: f64) -> f64 {
    6.0 + 6.0 * ui_roundness
}

/// Font sizes scale with the font scale token (default 1).
pub fn scaled_font_px(base_px: f64, font_scale: Option<f64>) -> f64 {
    base_px * font_scale.unwrap_or(1.0)
}

/// Number of tile columns that fit: auto-fill minmax(90px, 1fr).
pub fn tile_columns(container_px: f64, gap_px: f64) -> u32 {
    if container_px < TILE_MIN_INLINE_PX {
        return 1;
    }
    ((container_px + gap_px) / (TILE_MIN_INLINE_PX + gap_px)) as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menu_size_caps() {
        assert_eq!(menu_inline_size_px(800.0), 400.0);
        assert_eq!(menu_inline_size_px(360.0), 336.0);
        assert_eq!(menu_max_block_px(1000.0), 340.0);
        assert_eq!(menu_max_block_px(500.0), 250.0);
    }

    #[test]
    fn switch_geometry() {
        assert_eq!(switch_padding_inline_px(), 1.0);
        assert_eq!(switch_border_radius_px(0.5), 10.0);
        assert_eq!(switch_border_radius_px(2.0), 20.0);
        assert_eq!(switch_thumb_translate_px(false), 14.0);
        assert_eq!(switch_thumb_translate_px(true), -14.0);
        assert!((switch_thumb_font_px() - 11.2).abs() < 1e-9);
    }

    #[test]
    fn submenu_geometry() {
        assert_eq!(submenu_padding_block_start_px(SUBMENU_HEADER_SIZE_PX), 43.0);
        assert_eq!(
            header_action_inset_block_start_px(SUBMENU_HEADER_SIZE_PX, MENU_PADDING_PX),
            2.5
        );
        assert_eq!(
            footer_margin_block_px(
                SUBMENU_HEADER_SIZE_PX,
                SUBMENU_HEADER_GAP_PX,
                MENU_PADDING_PX
            ),
            (44.0, -5.0)
        );
        assert_eq!(option_margin_block_end_px(None), 4.0);
        assert_eq!(option_margin_block_end_px(Some(8.0)), 0.0);
    }

    #[test]
    fn radii_and_fonts_scale() {
        assert_eq!(tile_border_radius_px(1.0), 10.0);
        assert_eq!(menu_border_radius_px(0.5), 8.0);
        assert_eq!(pill_border_radius_px(1.0), 999.0);
        assert_eq!(tile_marker_size_px(0.0), 6.0);
        assert_eq!(tile_marker_size_px(1.0), 12.0);
        assert_eq!(scaled_font_px(TILE_LABEL_FONT_PX, None), 11.0);
        assert_eq!(scaled_font_px(TILE_LABEL_FONT_PX, Some(2.0)), 22.0);
    }

    #[test]
    fn tile_grid_columns() {
        assert_eq!(tile_columns(80.0, 4.0), 1);
        assert_eq!(tile_columns(90.0, 4.0), 1);
        assert_eq!(tile_columns(184.0, 4.0), 2);
        assert_eq!(tile_columns(400.0, 4.0), 4);
    }

    #[test]
    fn animation_timing_order() {
        assert!(std::hint::black_box(CLOSE_MS) < std::hint::black_box(FADE_IN_MS));
        assert!(std::hint::black_box(FADE_IN_MS) < std::hint::black_box(OPEN_MS));
        assert!(std::hint::black_box(OPEN_MS) < std::hint::black_box(ZOOM_MS));
    }
}

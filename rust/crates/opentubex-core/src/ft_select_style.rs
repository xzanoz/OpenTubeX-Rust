//! Stylesheet geometry of `src/renderer/components/FtSelect/FtSelect.css`:
//! select width and indicator space, option sizing, and breakpoints.
//!
//! Caller boundary: DOM structure, `:has()` matching, applying styles,
//! and custom properties (`--ui-density`, `--font-scale`,
//! `--settings-control-margin`, theme colors) stay with the caller.
//! Tests follow the stylesheet rules; no JS unit test covers it.

pub const BASE_INLINE_SIZE_PX: f64 = 200.0;
pub const STACKED_FIELD_MIN_PX: f64 = 200.0;
pub const INDICATOR_GAP_PX: f64 = 8.0;
pub const TOOLTIP_SPACE_PX: f64 = 32.0;
pub const SYNC_SPACE_PX: f64 = 22.0;
pub const PROFILE_SPACE_PX: f64 = 22.0;
pub const RESET_SPACE_PX: f64 = 22.0;
pub const FONT_SIZE_PX: f64 = 16.0;
pub const VISUAL_SIZE_PX: f64 = 18.0;
pub const VISUAL_SPACE_PX: f64 = 18.0;
pub const VISUAL_SPACE_WIDE_PX: f64 = 26.0;
pub const OPTION_PADDING_INLINE_PX: f64 = 16.0;
pub const MENU_VIEWPORT_MARGIN_PX: f64 = 16.0;
pub const COARSE_OR_NARROW_MAX_WIDTH_PX: f64 = 680.0;
pub const SMALL_SCREEN_MAX_WIDTH_PX: f64 = 800.0;
pub const COARSE_MIN_BLOCK_PX: f64 = 48.0;
pub const LABEL_RESERVE_PX: f64 = 56.0;

/// Indicator space exists only when the select has indicator children:
/// 8px gap plus each present indicator's reserved space.
pub fn indicator_space_px(
    has_indicators: bool,
    tooltip: bool,
    synced: bool,
    profile: bool,
    reset: bool,
) -> f64 {
    if !has_indicators {
        return 0.0;
    }
    INDICATOR_GAP_PX
        + if tooltip { TOOLTIP_SPACE_PX } else { 0.0 }
        + if synced { SYNC_SPACE_PX } else { 0.0 }
        + if profile { PROFILE_SPACE_PX } else { 0.0 }
        + if reset { RESET_SPACE_PX } else { 0.0 }
}

/// Default select width grows by the indicator space.
pub fn inline_size_px(indicator_space_px: f64) -> f64 {
    BASE_INLINE_SIZE_PX + indicator_space_px
}

/// Content-sized selects cap at the full available width.
pub fn content_sized_inline_size_px(content_px: f64, available_px: f64) -> f64 {
    content_px.min(available_px)
}

/// The field inside leaves the indicator space free on the inline end.
pub fn field_inline_size_px(container_px: f64, indicator_space_px: f64) -> f64 {
    container_px - indicator_space_px
}

/// Dropdown menu never exceeds the viewport minus 16px.
pub fn menu_max_inline_size_px(viewport_inline_px: f64) -> f64 {
    viewport_inline_px - MENU_VIEWPORT_MARGIN_PX
}

/// Option row height scales with UI density: 24px + 24px * density.
pub fn option_min_block_px(ui_density: f64) -> f64 {
    24.0 + 24.0 * ui_density
}

/// Coarse pointers (or narrow widths) get at least a 48px row.
pub fn coarse_option_min_block_px(ui_density: f64) -> f64 {
    COARSE_MIN_BLOCK_PX.max(option_min_block_px(ui_density))
}

/// Option block padding is 12px scaled by UI density.
pub fn option_padding_block_px(ui_density: f64) -> f64 {
    12.0 * ui_density
}

/// The coarse/narrow rules apply at widths up to and including 680px.
pub fn coarse_or_narrow(width_px: f64, any_pointer_coarse: bool) -> bool {
    any_pointer_coarse || width_px <= COARSE_OR_NARROW_MAX_WIDTH_PX
}

/// Small-screen rules apply at widths up to and including 800px.
pub fn small_screen(width_px: f64) -> bool {
    width_px <= SMALL_SCREEN_MAX_WIDTH_PX
}

/// Floating label outline starts 7px above, scaled by font scale;
/// the compact variant uses 9px.
pub fn outline_block_start_px(font_scale: f64, compact: bool) -> f64 {
    if compact {
        -9.0 * font_scale
    } else {
        -7.0 * font_scale
    }
}

/// Label space beside indicators: width minus 56px reserve and the
/// indicator space.
pub fn label_max_inline_size_px(container_px: f64, indicator_space_px: f64) -> f64 {
    container_px - LABEL_RESERVE_PX - indicator_space_px
}

/// Option text indent compensates visual space not already reserved
/// by the selected value.
pub fn option_padding_inline_start_px(option_visual_px: f64, selected_visual_px: f64) -> f64 {
    option_visual_px - selected_visual_px
}

/// Corner radius is 2px scaled by UI roundness.
pub fn border_radius_px(ui_roundness: f64) -> f64 {
    2.0 * ui_roundness
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_indicators_no_space() {
        assert_eq!(indicator_space_px(false, true, true, true, true), 0.0);
        assert_eq!(inline_size_px(0.0), 200.0);
    }

    #[test]
    fn indicator_space_sums_present() {
        assert_eq!(indicator_space_px(true, false, false, false, false), 8.0);
        assert_eq!(indicator_space_px(true, true, false, false, false), 40.0);
        assert_eq!(indicator_space_px(true, true, true, true, true), 106.0);
        assert_eq!(inline_size_px(106.0), 306.0);
    }

    #[test]
    fn field_and_menu_sizes() {
        assert_eq!(field_inline_size_px(306.0, 106.0), 200.0);
        assert_eq!(menu_max_inline_size_px(400.0), 384.0);
        assert_eq!(content_sized_inline_size_px(500.0, 320.0), 320.0);
        assert_eq!(content_sized_inline_size_px(180.0, 320.0), 180.0);
    }

    #[test]
    fn density_scaling() {
        assert_eq!(option_min_block_px(1.0), 48.0);
        assert_eq!(option_min_block_px(0.5), 36.0);
        assert_eq!(coarse_option_min_block_px(0.5), 48.0);
        assert_eq!(coarse_option_min_block_px(1.5), 60.0);
        assert_eq!(option_padding_block_px(1.0), 12.0);
    }

    #[test]
    fn breakpoints_inclusive() {
        assert!(coarse_or_narrow(680.0, false));
        assert!(!coarse_or_narrow(681.0, false));
        assert!(coarse_or_narrow(1200.0, true));
        assert!(small_screen(800.0));
        assert!(!small_screen(801.0));
    }

    #[test]
    fn label_and_outline_geometry() {
        assert_eq!(outline_block_start_px(1.0, false), -7.0);
        assert_eq!(outline_block_start_px(2.0, true), -18.0);
        assert_eq!(label_max_inline_size_px(306.0, 40.0), 210.0);
        assert_eq!(option_padding_inline_start_px(26.0, 18.0), 8.0);
        assert_eq!(border_radius_px(1.0), 2.0);
    }
}

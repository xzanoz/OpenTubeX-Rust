//! Stylesheet geometry of `src/renderer/views/Settings/Settings.css`:
//! the settings window, header, menu/content grid and search.
//!
//! Caller boundary: Vue rendering, window drag/resize, routing,
//! search state, theme tokens (`--settings-*`, `--shape-corner-*`,
//! `--ui-density`, `--ui-roundness`, `--font-scale`, `--motion-*`,
//! `--safe-area-*`, `--title-bar-inset-*`) and overlay scrollbars
//! stay with the caller. No JS unit test covers this stylesheet,
//! so tests follow its rules. Quirks: breadcrumb parents shrink
//! 1000x before the current label, the search field shrinks
//! 1,000,000x before the title, and coarse pointers or narrow
//! widths raise header targets to 48px.

pub const WINDOW_Z: i32 = 9;
pub const WINDOW_MIN_PX: f64 = 360.0;
pub const WINDOW_VIEWPORT_MARGIN_PX: f64 = 24.0;
pub const WINDOW_RADIUS_BASE_PX: f64 = 10.0;
pub const WINDOW_BORDER_PX: f64 = 1.0;
pub const WINDOW_SHADOW_OFFSET_Y_PX: f64 = 12.0;
pub const WINDOW_SHADOW_BLUR_PX: f64 = 40.0;
pub const WINDOW_SHADOW_ALPHA: f64 = 0.38;
pub const ROW_GAP_MIN_PX: f64 = 14.0;
pub const ROW_GAP_DENSITY_PX: f64 = 20.0;
pub const ENTER_TRANSLATE_Y_PX: f64 = 8.0;
pub const ENTER_SCALE: f64 = 0.98;
pub const HEADER_BUTTON_PX: f64 = 38.0;
pub const HEADER_BUTTON_NARROW_PX: f64 = 34.0;
pub const HEADER_BUTTON_COARSE_PX: f64 = 48.0;
pub const HEADER_GAP_PX: f64 = 8.0;
pub const HEADER_GAP_NARROW_PX: f64 = 3.0;
pub const HEADER_ACTIONS_GAP_PX: f64 = 2.0;
pub const HEADER_ACTIONS_GAP_COARSE_PX: f64 = 8.0;
pub const HEADER_MIN_BLOCK_PX: f64 = 52.0;
pub const HEADER_PADDING_BLOCK_PX: f64 = 6.5;
pub const HEADER_PADDING_BLOCK_NARROW_PX: f64 = 5.0;
pub const HEADER_PADDING_INLINE_PX: f64 = 10.0;
pub const HEADER_ICON_PX: f64 = 18.0;
pub const BREADCRUMB_FONT_PX: f64 = 18.0;
pub const BREADCRUMB_FONT_NARROW_PX: f64 = 16.0;
pub const BREADCRUMB_FONT_WEIGHT: u32 = 600;
pub const BREADCRUMB_GAP_PX: f64 = 8.0;
pub const BREADCRUMB_SEPARATOR_FONT_PX: f64 = 13.0;
pub const BREADCRUMB_MIN_BLOCK_PX: f64 = 24.0;
pub const BREADCRUMB_MIN_BLOCK_COARSE_PX: f64 = 48.0;
pub const BREADCRUMB_LINE_HEIGHT: f64 = 1.2;
pub const BREADCRUMB_PARENT_SHRINK: f64 = 1000.0;
pub const BREADCRUMB_PARENT_MIN_INLINE_PX: f64 = 18.0;
pub const BREADCRUMB_ACTION_FONT_PX: f64 = 16.0;
pub const SEARCH_BASIS_PX: f64 = 300.0;
pub const SEARCH_SHRINK: f64 = 1_000_000.0;
pub const SEARCH_MIN_INLINE_PX: f64 = 150.0;
pub const SEARCH_CONTROL_HEIGHT_PX: f64 = 36.0;
pub const SEARCH_CONTROL_HEIGHT_COARSE_PX: f64 = 48.0;
pub const TOOL_LABEL_MIN_CONTAINER_PX: f64 = 1100.0;
pub const TOOL_BUTTON_GAP_PX: f64 = 8.0;
pub const TOOL_BUTTON_PADDING_INLINE_PX: f64 = 12.0;
pub const TOOL_LABEL_FONT_PX: f64 = 14.0;
pub const TOOL_LABEL_FONT_WEIGHT: u32 = 500;
pub const MENU_COLUMN_BASE_PX: f64 = 250.0;
pub const MENU_COLUMN_MAX_PERCENT: f64 = 35.0;
pub const CONTENT_PADDING_PX: f64 = 20.0;
pub const CONTENT_PADDING_COMPACT_PX: f64 = 14.0;
pub const SECTION_GAP_DENSITY_PX: f64 = 20.0;
pub const TAB_STACK_MAX_CONTAINER_PX: f64 = 600.0;
pub const TAB_STACK_MIN_TABS: usize = 3;
pub const TAB_STACK_GAP_PX: f64 = 4.0;
pub const TAB_STACK_PADDING_INLINE_PX: f64 = 8.0;
pub const TAB_SMALL_LABEL_MAX_CONTAINER_PX: f64 = 440.0;
pub const TAB_SMALL_LABEL_FONT_EM: f64 = 0.8125;
pub const SEARCH_RESULTS_MAX_INLINE_PX: f64 = 880.0;
pub const SEARCH_TILE_GAP_PX: f64 = 2.0;
pub const SEARCH_RESULT_MIN_BLOCK_BASE_PX: f64 = 40.0;
pub const SEARCH_RESULT_MIN_BLOCK_DENSITY_PX: f64 = 24.0;
pub const SEARCH_RESULT_MIN_BLOCK_COARSE_PX: f64 = 56.0;
pub const SEARCH_RESULT_COLUMN_GAP_PX: f64 = 16.0;
pub const SEARCH_RESULT_PADDING_BLOCK_DENSITY_PX: f64 = 8.0;
pub const SEARCH_RESULT_PADDING_INLINE_PX: f64 = 16.0;
pub const SEARCH_ICON_BASE_PX: f64 = 24.0;
pub const SEARCH_ICON_DENSITY_PX: f64 = 12.0;
pub const SEARCH_ICON_GLYPH_PX: f64 = 18.0;
pub const SEARCH_ICON_TINT_MIX: f64 = 0.12;
pub const SEARCH_TEXT_GAP_PX: f64 = 2.0;
pub const SEARCH_LABEL_LINE_HEIGHT: f64 = 1.3;
pub const SEARCH_MARK_FONT_WEIGHT: u32 = 700;
pub const SEARCH_LOCATION_FONT_REM: f64 = 0.875;
pub const SEARCH_HIGHLIGHT_OUTLINE_PX: f64 = 2.0;
pub const SEARCH_HIGHLIGHT_OFFSET_PX: f64 = 4.0;
pub const SEARCH_HIGHLIGHT_MS: u32 = 2200;
pub const MARKER_GUTTER_PX: f64 = 12.0;
pub const MARKER_BORDER_PX: f64 = 3.0;
pub const MARKER_PADDING_INLINE_PX: f64 = 9.0;
pub const MARKER_SELECT_OUTLINE_START_PX: f64 = 9.0;
pub const MARKER_LABEL_INSET_PX: f64 = 25.0;
pub const MARKER_SWITCH_INSET_PX: f64 = 15.0;
pub const MARKER_CENTERED_PADDING_END_PX: f64 = 12.0;
pub const SUBPAGE_PADDING_PX: f64 = 20.0;
pub const SEARCH_MORE_BLOCK_PX: f64 = 1.0;
pub const BACK_REVEAL_Z: i32 = 0;
pub const BACK_SCRIM_Z: i32 = 1;
pub const SECTION_SLIDE_Y_PX: f64 = 18.0;
pub const COMPACT_SLIDE_X_PX: f64 = 28.0;
pub const RESIZE_HANDLE_Z: i32 = 2;
pub const RESIZE_EDGE_INSET_PX: f64 = 12.0;
pub const RESIZE_EDGE_BLOCK_PX: f64 = 8.0;
pub const RESIZE_EDGE_OFFSET_PX: f64 = -2.0;
pub const RESIZE_CORNER_PX: f64 = 16.0;
pub const RESIZE_CORNER_ARC_FACTOR: f64 = 0.29;
pub const RESIZE_CORNER_CENTER_PX: f64 = 6.0;
pub const HEADER_WRAP_MAX_CONTAINER_PX: f64 = 760.0;
pub const HEADER_NAV_SHRINK: f64 = 9999.0;
pub const HEADER_TOOL_COUNT_DEFAULT: u32 = 2;
pub const TOOL_LABELS_MIN_TOOLS_PX: f64 = 170.0;
pub const NARROW_HEADER_MAX_CONTAINER_PX: f64 = 560.0;
pub const COARSE_MAX_VIEWPORT_PX: f64 = 680.0;

/// `--settings-row-gap: max(14px, 20px * density)`.
pub fn row_gap_px(ui_density: f64) -> f64 {
    ROW_GAP_MIN_PX.max(ROW_GAP_DENSITY_PX * ui_density)
}

/// Window minimum size: `min(360px, viewport - 24px)` per axis;
/// maximum is always `viewport - 24px` unless maximized.
pub fn window_min_px(viewport_px: f64) -> f64 {
    WINDOW_MIN_PX.min(viewport_px - WINDOW_VIEWPORT_MARGIN_PX)
}
pub fn window_max_px(viewport_px: f64, maximized: bool) -> Option<f64> {
    if maximized {
        None
    } else {
        Some(viewport_px - WINDOW_VIEWPORT_MARGIN_PX)
    }
}
pub fn window_radius_px(ui_roundness: f64, maximized: bool) -> f64 {
    if maximized {
        0.0
    } else {
        WINDOW_RADIUS_BASE_PX * ui_roundness
    }
}

/// Header button size: 48px coarse/narrow viewport, 34px in a
/// window container at or below 560px, else 38px. The coarse
/// media query comes last in the source, so it wins ties.
pub fn header_button_px(container_px: f64, coarse_pointer: bool, viewport_px: f64) -> f64 {
    if coarse_pointer || viewport_px <= COARSE_MAX_VIEWPORT_PX {
        HEADER_BUTTON_COARSE_PX
    } else if container_px <= NARROW_HEADER_MAX_CONTAINER_PX {
        HEADER_BUTTON_NARROW_PX
    } else {
        HEADER_BUTTON_PX
    }
}
pub fn header_gap_px(container_px: f64, coarse_pointer: bool, viewport_px: f64) -> f64 {
    if coarse_pointer || viewport_px <= COARSE_MAX_VIEWPORT_PX {
        HEADER_GAP_PX
    } else if container_px < HEADER_WRAP_MAX_CONTAINER_PX {
        HEADER_GAP_NARROW_PX
    } else {
        HEADER_GAP_PX
    }
}
pub fn breadcrumb_font_px(container_px: f64) -> f64 {
    if container_px <= NARROW_HEADER_MAX_CONTAINER_PX {
        BREADCRUMB_FONT_NARROW_PX
    } else {
        BREADCRUMB_FONT_PX
    }
}

/// Tool labels show in a window at least 1100px wide, or in the
/// wrapped header once the tools row reaches 170px.
pub fn tool_labels_shown(container_px: f64, tools_row_px: f64, header_wrapped: bool) -> bool {
    container_px >= TOOL_LABEL_MIN_CONTAINER_PX
        || (header_wrapped && tools_row_px >= TOOL_LABELS_MIN_TOOLS_PX)
}

/// Header wraps below 760px container width: search takes its
/// own full row and window controls pin to the corner.
pub fn header_wrapped(container_px: f64) -> bool {
    container_px < HEADER_WRAP_MAX_CONTAINER_PX
}
/// Width reserved for window controls in the wrapped header:
/// count buttons plus the gaps between them.
pub fn window_controls_size_px(count: u32, button_px: f64, actions_gap_px: f64) -> f64 {
    count as f64 * button_px + (count.saturating_sub(1)) as f64 * actions_gap_px
}

/// Menu column: `clamp(250px, 250px * font-scale, 35%)`.
pub fn menu_column_px(container_px: f64, font_scale: f64) -> f64 {
    (MENU_COLUMN_BASE_PX * font_scale).clamp(
        MENU_COLUMN_BASE_PX,
        container_px * MENU_COLUMN_MAX_PERCENT / 100.0,
    )
}

/// Section tabs stack label under icon at container <= 600px
/// only when there are three or more; labels shrink at <= 440px.
pub fn section_tabs_stacked(container_px: f64, tab_count: usize) -> bool {
    container_px <= TAB_STACK_MAX_CONTAINER_PX && tab_count >= TAB_STACK_MIN_TABS
}
pub fn section_tab_font_em(container_px: f64) -> Option<f64> {
    if container_px <= TAB_SMALL_LABEL_MAX_CONTAINER_PX {
        Some(TAB_SMALL_LABEL_FONT_EM)
    } else {
        None
    }
}

/// Search result tile geometry scales with density; coarse
/// pointers floor the tile height at 56px.
pub fn search_result_min_block_px(ui_density: f64, coarse_pointer: bool, viewport_px: f64) -> f64 {
    let base = SEARCH_RESULT_MIN_BLOCK_BASE_PX + SEARCH_RESULT_MIN_BLOCK_DENSITY_PX * ui_density;
    if coarse_pointer || viewport_px <= COARSE_MAX_VIEWPORT_PX {
        SEARCH_RESULT_MIN_BLOCK_COARSE_PX.max(base)
    } else {
        base
    }
}
pub fn search_icon_px(ui_density: f64) -> f64 {
    SEARCH_ICON_BASE_PX + SEARCH_ICON_DENSITY_PX * ui_density
}

/// Search highlight outline pulses: transparent at
/// 0/40/80/100%, primary at 10/30/50/70% of 2.2s.
pub fn search_highlight_primary(percent: f64) -> bool {
    matches!(percent as i64, 10 | 30 | 50 | 70)
}

/// Corner resize handle inset keeps its center inside the
/// rounded corner arc: `max(-2px, radius * 0.29 - 6px)`.
pub fn resize_corner_inset_px(ui_roundness: f64) -> f64 {
    RESIZE_EDGE_OFFSET_PX.max(
        WINDOW_RADIUS_BASE_PX * ui_roundness * RESIZE_CORNER_ARC_FACTOR - RESIZE_CORNER_CENTER_PX,
    )
}

/// Compact slide direction flips with horizontal directionality.
pub fn compact_slide_x_px(forward: bool, directionality: f64) -> f64 {
    let sign = if forward { 1.0 } else { -1.0 };
    sign * COMPACT_SLIDE_X_PX * directionality
}
pub fn section_slide_y_px(forward: bool) -> f64 {
    if forward {
        SECTION_SLIDE_Y_PX
    } else {
        -SECTION_SLIDE_Y_PX
    }
}

/// Maximized bottom padding keeps rows above the nav bar:
/// `max(0, safe-area-bottom - connection-status-space)`.
pub fn maximized_padding_block_end_px(safe_area_bottom_px: f64, status_space_px: f64) -> f64 {
    0.0f64.max(safe_area_bottom_px - status_space_px)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn row_gap_and_window_size() {
        assert_eq!(row_gap_px(0.5), 14.0);
        assert_eq!(row_gap_px(1.0), 20.0);
        assert_eq!(window_min_px(1000.0), 360.0);
        assert_eq!(window_min_px(300.0), 276.0);
        assert_eq!(window_max_px(1000.0, false), Some(976.0));
        assert_eq!(window_max_px(1000.0, true), None);
        assert_eq!(window_radius_px(1.0, false), 10.0);
        assert_eq!(window_radius_px(1.0, true), 0.0);
    }

    #[test]
    fn header_button_precedence() {
        assert_eq!(header_button_px(1000.0, false, 1000.0), 38.0);
        assert_eq!(header_button_px(560.0, false, 1000.0), 34.0);
        assert_eq!(header_button_px(561.0, false, 1000.0), 38.0);
        assert_eq!(header_button_px(560.0, true, 1000.0), 48.0);
        assert_eq!(header_button_px(1000.0, false, 680.0), 48.0);
        assert_eq!(header_gap_px(759.0, false, 1000.0), 3.0);
        assert_eq!(header_gap_px(759.0, true, 1000.0), 8.0);
        assert_eq!(breadcrumb_font_px(560.0), 16.0);
    }

    #[test]
    fn tool_labels_and_wrap() {
        assert!(tool_labels_shown(1100.0, 0.0, false));
        assert!(!tool_labels_shown(1099.0, 0.0, false));
        assert!(tool_labels_shown(700.0, 170.0, true));
        assert!(!tool_labels_shown(700.0, 169.0, true));
        assert!(header_wrapped(759.0));
        assert!(!header_wrapped(760.0));
        assert_eq!(window_controls_size_px(3, 38.0, 2.0), 118.0);
        assert_eq!(window_controls_size_px(1, 38.0, 2.0), 38.0);
    }

    #[test]
    fn menu_column_clamps() {
        assert_eq!(menu_column_px(1000.0, 1.0), 250.0);
        assert_eq!(menu_column_px(1000.0, 1.2), 300.0);
        assert_eq!(menu_column_px(1000.0, 2.0), 350.0);
        assert_eq!(menu_column_px(1000.0, 0.5), 250.0);
    }

    #[test]
    fn section_tabs_rules() {
        assert!(section_tabs_stacked(600.0, 3));
        assert!(!section_tabs_stacked(600.0, 2));
        assert!(!section_tabs_stacked(601.0, 5));
        assert_eq!(section_tab_font_em(440.0), Some(0.8125));
        assert_eq!(section_tab_font_em(441.0), None);
    }

    #[test]
    fn search_tiles_and_highlight() {
        assert_eq!(search_result_min_block_px(1.0, false, 1000.0), 64.0);
        assert_eq!(search_result_min_block_px(0.5, true, 1000.0), 56.0);
        assert_eq!(search_icon_px(1.0), 36.0);
        assert!(search_highlight_primary(10.0));
        assert!(search_highlight_primary(70.0));
        assert!(!search_highlight_primary(40.0));
        assert!(!search_highlight_primary(0.0));
    }

    #[test]
    fn resize_slide_and_padding() {
        assert_eq!(resize_corner_inset_px(1.0), -2.0);
        assert!((resize_corner_inset_px(3.0) - 2.7).abs() < 1e-9);
        assert_eq!(compact_slide_x_px(true, 1.0), 28.0);
        assert_eq!(compact_slide_x_px(true, -1.0), -28.0);
        assert_eq!(compact_slide_x_px(false, 1.0), -28.0);
        assert_eq!(section_slide_y_px(false), -18.0);
        assert_eq!(maximized_padding_block_end_px(30.0, 10.0), 20.0);
        assert_eq!(maximized_padding_block_end_px(5.0, 10.0), 0.0);
    }
}

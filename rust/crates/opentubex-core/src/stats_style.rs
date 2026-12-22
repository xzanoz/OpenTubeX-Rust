//! The stylesheet geometry of `Stats.css`
//! (`src/renderer/views/Stats/Stats.css`), the watch-time stats page:
//! device segments, summary cards, and line and bar charts.
//!
//! Caller boundary: Vue rendering, chart data and point positions,
//! tooltip placement classes, and theme custom properties
//! (`--primary-color`, `--secondary-card-bg-color`,
//! `--selected-container-color`, `--tertiary-text-color`,
//! `--primary-text-color`, `--shape-corner-*`, `--shape-cookie-6`,
//! `--ui-roundness`, `--page-title-offset`, `--motion-*`,
//! `--card-bg-blur`, `--bar-height`, `--label-count`,
//! `--point-index`, `--point-delay`,
//! `--horizontal-directionality-coefficient`) stay with the caller.
//! No JavaScript unit test covers this stylesheet, so the tests
//! follow its rules. Preserved quirks: summary columns step 4 to 2
//! at 980px but stay 2 (never 1) at 680px, the chart heading stacks
//! below a 520px container, and dense chart points shrink to 12px
//! targets with hidden dots until hovered or focused.

pub const PAGE_MAX_INLINE_DVI: f64 = 92.0;
pub const PAGE_MARGIN_BLOCK_END_PX: f64 = 60.0;
pub const HEADER_GAP_PX: f64 = 16.0;
pub const HEADER_MARGIN_BLOCK_END_PX: f64 = 12.0;
pub const DEVICE_FADE_PX: f64 = 24.0;
pub const SEGMENT_TRACK_PADDING_PX: f64 = 4.0;
pub const SEGMENT_TRACK_RADIUS_BASE_PX: f64 = 24.0;
pub const SEGMENT_RADIUS_BASE_PX: f64 = 20.0;
pub const SEGMENT_PADDING_BLOCK_PX: f64 = 10.0;
pub const SEGMENT_PADDING_INLINE_PX: f64 = 16.0;
pub const SEGMENT_HOVER_TEXT_MIX: f64 = 0.08;
pub const SEGMENT_ICON_MARGIN_INLINE_END_PX: f64 = 6.0;
pub const FOCUS_OUTLINE_PX: f64 = 2.0;
pub const FOCUS_OUTLINE_OFFSET_PX: f64 = -2.0;
pub const SUMMARY_COLUMNS: u32 = 4;
pub const SUMMARY_COLUMNS_MEDIUM: u32 = 2;
pub const SUMMARY_GAP_PX: f64 = 14.0;
pub const SUMMARY_GAP_NARROW_PX: f64 = 8.0;
pub const SUMMARY_MARGIN_BLOCK_END_PX: f64 = 14.0;
pub const CARD_PADDING_PX: f64 = 20.0;
pub const CARD_PADDING_NARROW_PX: f64 = 16.0;
pub const SUMMARY_COLUMN_GAP_PX: f64 = 12.0;
pub const SUMMARY_ICON_REM: f64 = 2.75;
pub const SUMMARY_VALUE_MIN_REM: f64 = 1.35;
pub const SUMMARY_VALUE_VI: f64 = 2.3;
pub const SUMMARY_VALUE_MAX_REM: f64 = 2.0;
pub const CHART_GAP_PX: f64 = 14.0;
pub const CHART_MAIN_FR: f64 = 1.7;
pub const CHART_SIDE_MIN_PX: f64 = 280.0;
pub const CHART_CARD_PADDING_PX: f64 = 22.0;
pub const HEADING_GAP_PX: f64 = 12.0;
pub const HEADING_MARGIN_BLOCK_END_PX: f64 = 20.0;
pub const HEADING_STACKED_GAP_PX: f64 = 20.0;
pub const HEADING_STACK_CONTAINER_BELOW_PX: f64 = 520.0;
pub const SCALE_PRIMARY_MIX: f64 = 0.16;
pub const LINE_PLOT_BLOCK_PX: f64 = 240.0;
pub const LINE_PLOT_BLOCK_NARROW_PX: f64 = 190.0;
pub const GRID_DASH_ON: f64 = 4.0;
pub const GRID_DASH_OFF: f64 = 7.0;
pub const GRID_STROKE_OPACITY: f64 = 0.2;
pub const LINE_STROKE_WIDTH: f64 = 4.0;
pub const POINT_TARGET_PX: f64 = 24.0;
pub const POINT_DOT_INSET_PX: f64 = 7.0;
pub const POINT_CURRENT_INSET_PX: f64 = -4.0;
pub const POINT_HOVER_SCALE: f64 = 1.5;
pub const POINT_CURRENT_HOVER_SCALE: f64 = 1.2;
pub const POINT_CURRENT_HOVER_ROTATE_DEG: f64 = 60.0;
pub const POINT_POP_DELAY_DEFAULT_MS: f64 = 20.0;
pub const DENSE_POINT_TARGET_PX: f64 = 12.0;
pub const DENSE_DOT_INSET_INLINE_PX: f64 = 1.0;
pub const TOOLTIP_OFFSET_PX: f64 = 10.0;
pub const TOOLTIP_BORDER_TEXT_MIX: f64 = 0.20;
pub const TOOLTIP_BG_TEXT_MIX: f64 = 0.94;
pub const TOOLTIP_CHANNEL_MAX_INLINE_PX: f64 = 180.0;
pub const BAR_CHART_COLUMNS: u32 = 8;
pub const BAR_COLUMN_MIN_PX: f64 = 22.0;
pub const BAR_CHART_GAP_PX: f64 = 8.0;
pub const BAR_CHART_BLOCK_PX: f64 = 260.0;
pub const BAR_TRACK_MAX_PX: f64 = 32.0;
pub const BAR_TRACK_SHARE: f64 = 0.85;
pub const BAR_TRACK_TEXT_MIX: f64 = 0.10;
pub const BAR_PAST_PRIMARY_MIX: f64 = 0.45;
pub const EMPTY_MIN_BLOCK_PX: f64 = 260.0;
pub const FOOTER_GAP_PX: f64 = 20.0;
pub const FOOTER_MARGIN_BLOCK_START_PX: f64 = 24.0;
pub const ACTIONS_GAP_PX: f64 = 16.0;
pub const ADJUSTMENT_MAX_PX: f64 = 440.0;
pub const ADJUSTMENT_MAX_VI_SHARE: f64 = 0.80;
pub const MEDIUM_VIEWPORT_MAX_PX: f64 = 980.0;
pub const NARROW_VIEWPORT_MAX_PX: f64 = 680.0;
pub const HEADER_WRAP_VIEWPORT_MAX_PX: f64 = 500.0;

pub fn medium(viewport_px: f64) -> bool {
    viewport_px <= MEDIUM_VIEWPORT_MAX_PX
}

pub fn narrow(viewport_px: f64) -> bool {
    viewport_px <= NARROW_VIEWPORT_MAX_PX
}

/// Page inline size: full width capped at 92dvi.
pub fn page_inline_px(container_px: f64, viewport_inline_px: f64) -> f64 {
    container_px.min(viewport_inline_px * PAGE_MAX_INLINE_DVI / 100.0)
}

/// Summary grid columns: 4, then 2 at or below 980px, and still 2
/// (with a smaller gap) at or below 680px.
pub fn summary_columns(viewport_px: f64) -> u32 {
    if medium(viewport_px) {
        SUMMARY_COLUMNS_MEDIUM
    } else {
        SUMMARY_COLUMNS
    }
}

pub fn summary_gap_px(viewport_px: f64) -> f64 {
    if narrow(viewport_px) {
        SUMMARY_GAP_NARROW_PX
    } else {
        SUMMARY_GAP_PX
    }
}

/// One summary column: the grid minus gaps, split evenly.
pub fn summary_column_px(grid_px: f64, viewport_px: f64) -> f64 {
    let columns = summary_columns(viewport_px);
    (grid_px - summary_gap_px(viewport_px) * (columns - 1) as f64) / columns as f64
}

/// Chart grid columns: `1.7fr` beside `minmax(280px, 1fr)`, or one
/// column at or below 980px. Returns (main, side) widths; the side
/// column keeps its 280px minimum even if that squeezes the main.
pub fn chart_columns_px(grid_px: f64, viewport_px: f64) -> (f64, Option<f64>) {
    if medium(viewport_px) {
        (grid_px, None)
    } else {
        let available = grid_px - CHART_GAP_PX;
        let side = (available / (CHART_MAIN_FR + 1.0)).max(CHART_SIDE_MIN_PX);
        (available - side, Some(side))
    }
}

/// Whether the period chart heading stacks: container strictly
/// below 520px.
pub fn heading_stacked(container_inline_px: f64) -> bool {
    container_inline_px < HEADING_STACK_CONTAINER_BELOW_PX
}

/// Summary value font size: `clamp(1.35rem, 2.3vi, 2rem)`, in rem
/// given the viewport inline size in rem.
pub fn summary_value_font_rem(viewport_inline_rem: f64) -> f64 {
    (viewport_inline_rem * SUMMARY_VALUE_VI / 100.0)
        .clamp(SUMMARY_VALUE_MIN_REM, SUMMARY_VALUE_MAX_REM)
}

/// Device segment fade widths: 24px on a side only while that side
/// can scroll further.
pub fn device_fades_px(fade_left: bool, fade_right: bool) -> (f64, f64) {
    (
        if fade_left { DEVICE_FADE_PX } else { 0.0 },
        if fade_right { DEVICE_FADE_PX } else { 0.0 },
    )
}

/// Segment indicator inset: the track padding on both block sides,
/// so its block size is the track minus 8px.
pub fn segment_indicator_block_px(track_block_px: f64) -> f64 {
    (track_block_px - 2.0 * SEGMENT_TRACK_PADDING_PX).max(0.0)
}

/// Line plot block size: 240px, 190px on narrow viewports.
pub fn line_plot_block_px(viewport_px: f64) -> f64 {
    if narrow(viewport_px) {
        LINE_PLOT_BLOCK_NARROW_PX
    } else {
        LINE_PLOT_BLOCK_PX
    }
}

/// Chart point target size: 24px, 12px in dense mode.
pub fn point_target_px(dense: bool) -> f64 {
    if dense {
        DENSE_POINT_TARGET_PX
    } else {
        POINT_TARGET_PX
    }
}

/// Visible dot size inside its target: inset 7px each side normally
/// (10px dot), inset -4px for the current point (32px cookie), and
/// dense non-current dots keep the 10px size via 1px inline insets.
pub fn point_dot_px(dense: bool, current: bool) -> f64 {
    if current {
        POINT_TARGET_PX - 2.0 * POINT_CURRENT_INSET_PX
    } else if dense {
        DENSE_POINT_TARGET_PX - 2.0 * DENSE_DOT_INSET_INLINE_PX
    } else {
        POINT_TARGET_PX - 2.0 * POINT_DOT_INSET_PX
    }
}

/// Whether a dense point's dot shows: current, hovered, or focused
/// only; outside dense mode every dot shows.
pub fn point_dot_visible(dense: bool, current: bool, hover: bool, focus_visible: bool) -> bool {
    !dense || current || hover || focus_visible
}

/// Point pop animation delay: index times the per-point delay.
pub fn point_pop_delay_ms(index: u32, delay_ms: f64) -> f64 {
    index as f64 * delay_ms
}

/// Bar track inline size: `min(32px, 85%)` of its column.
pub fn bar_track_inline_px(column_px: f64) -> f64 {
    BAR_TRACK_MAX_PX.min(column_px * BAR_TRACK_SHARE)
}

/// One bar column: 8 columns of at least 22px with 8px gaps; the
/// grid is at least as wide as the minimums plus gaps.
pub fn bar_column_px(grid_px: f64) -> f64 {
    let share =
        (grid_px - BAR_CHART_GAP_PX * (BAR_CHART_COLUMNS - 1) as f64) / BAR_CHART_COLUMNS as f64;
    share.max(BAR_COLUMN_MIN_PX)
}

/// Bar primary mix: past weeks are tonal at 45%, the current week
/// and hovered or focused bars are full primary.
pub fn bar_primary_mix(current: bool, hover: bool, focus_visible: bool) -> f64 {
    if current || hover || focus_visible {
        1.0
    } else {
        BAR_PAST_PRIMARY_MIX
    }
}

/// Historical adjustment inline size: `min(440px, 80vi)`.
pub fn adjustment_inline_px(viewport_inline_px: f64) -> f64 {
    ADJUSTMENT_MAX_PX.min(viewport_inline_px * ADJUSTMENT_MAX_VI_SHARE)
}

/// Header wraps and device segments take the full row at or below
/// 500px.
pub fn header_wraps(viewport_px: f64) -> bool {
    viewport_px <= HEADER_WRAP_VIEWPORT_MAX_PX
}

/// Summary icon shows except on narrow viewports, where two narrow
/// columns leave it no room.
pub fn summary_icon_display(viewport_px: f64) -> &'static str {
    if narrow(viewport_px) {
        "none"
    } else {
        "inline-flex"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_caps_at_92dvi() {
        assert_eq!(page_inline_px(1200.0, 1000.0), 920.0);
        assert_eq!(page_inline_px(800.0, 1000.0), 800.0);
    }

    #[test]
    fn summary_columns_step_down_but_never_to_one() {
        assert_eq!(summary_columns(1200.0), 4);
        assert_eq!(summary_columns(980.0), 2);
        assert_eq!(summary_columns(680.0), 2);
        assert_eq!(summary_columns(320.0), 2);
        assert_eq!(summary_gap_px(681.0), 14.0);
        assert_eq!(summary_gap_px(680.0), 8.0);
        assert_eq!(summary_column_px(800.0, 1200.0), (800.0 - 42.0) / 4.0);
    }

    #[test]
    fn chart_columns_split_or_stack() {
        let (main, side) = chart_columns_px(1014.0, 1200.0);
        assert_eq!(side, Some(1000.0 / 2.7));
        assert_eq!(main, 1000.0 - 1000.0 / 2.7);
        let (main, side) = chart_columns_px(600.0, 1200.0);
        assert_eq!(side, Some(280.0));
        assert_eq!(main, 306.0);
        assert_eq!(chart_columns_px(800.0, 980.0), (800.0, None));
    }

    #[test]
    fn heading_and_value_clamp() {
        assert!(heading_stacked(519.0));
        assert!(!heading_stacked(520.0));
        assert_eq!(summary_value_font_rem(50.0), 1.35);
        assert_eq!(summary_value_font_rem(75.0), 1.725);
        assert_eq!(summary_value_font_rem(100.0), 2.0);
    }

    #[test]
    fn segments_fades_and_indicator() {
        assert_eq!(device_fades_px(true, false), (24.0, 0.0));
        assert_eq!(device_fades_px(false, true), (0.0, 24.0));
        assert_eq!(segment_indicator_block_px(48.0), 40.0);
        assert_eq!(segment_indicator_block_px(4.0), 0.0);
    }

    #[test]
    fn points_dense_rules() {
        assert_eq!(point_target_px(false), 24.0);
        assert_eq!(point_target_px(true), 12.0);
        assert_eq!(point_dot_px(false, false), 10.0);
        assert_eq!(point_dot_px(true, false), 10.0);
        assert_eq!(point_dot_px(false, true), 32.0);
        assert!(point_dot_visible(false, false, false, false));
        assert!(!point_dot_visible(true, false, false, false));
        assert!(point_dot_visible(true, false, true, false));
        assert_eq!(point_pop_delay_ms(3, POINT_POP_DELAY_DEFAULT_MS), 60.0);
    }

    #[test]
    fn bars_and_narrow_extras() {
        assert_eq!(bar_track_inline_px(100.0), 32.0);
        assert_eq!(bar_track_inline_px(20.0), 17.0);
        assert_eq!(bar_column_px(800.0), 93.0);
        assert_eq!(bar_column_px(200.0), 22.0);
        assert_eq!(bar_primary_mix(false, false, false), 0.45);
        assert_eq!(bar_primary_mix(true, false, false), 1.0);
        assert_eq!(bar_primary_mix(false, true, false), 1.0);
        assert_eq!(line_plot_block_px(680.0), 190.0);
        assert_eq!(line_plot_block_px(681.0), 240.0);
        assert_eq!(adjustment_inline_px(1000.0), 440.0);
        assert_eq!(adjustment_inline_px(400.0), 320.0);
        assert!(header_wraps(500.0));
        assert!(!header_wraps(501.0));
        assert_eq!(summary_icon_display(680.0), "none");
        assert_eq!(summary_icon_display(681.0), "inline-flex");
    }
}

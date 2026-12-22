//! Stylesheet geometry of `src/renderer/components/FtToast/FtToast.css`:
//! toast placement, stacking lift, timeout indicator, and swipe fade.
//!
//! Caller boundary: DOM, toast queue state, timers, applying styles,
//! and custom properties (`--offset-*`, `--gap`, `--toast-duration`,
//! safe-area and tab-bar insets) stay with the caller. Tests follow
//! the stylesheet rules.

pub const TRANSITION_MS: u32 = 300;
pub const Z_TOAST: i32 = 300;
pub const Z_ABOVE_TUTORIAL_DIM: i32 = 1000;
pub const Z_TOP: i32 = 1002;
pub const Z_CONNECTION: i32 = 200;
pub const EDGE_INSET_PX: f64 = 24.0;
pub const MAX_INLINE_SIZE_PX: f64 = 720.0;
pub const VIEWPORT_MARGIN_PX: f64 = 60.0;
pub const ENTER_OFFSET_PX: f64 = 15.0;
pub const STACK_SHRINK_STEP: f64 = 0.05;
pub const CONTENT_GAP_PX: f64 = 10.0;
pub const ACTION_GAP_PX: f64 = 12.0;
pub const PADDING_BLOCK_PX: f64 = 12.0;
pub const PADDING_INLINE_PX: f64 = 18.0;
pub const TEXT_BASIS_PX: f64 = 200.0;
pub const BUTTON_INLINE_PX: f64 = 64.0;
pub const BUTTON_BLOCK_PX: f64 = 36.0;
pub const ICON_FONT_PX: f64 = 18.0;
pub const INDICATOR_GLOW_PX: f64 = 8.0;
pub const MOBILE_MAX_WIDTH_PX: f64 = 680.0;
pub const SWIPE_FADE_DISTANCE_PX: f64 = 200.0;
pub const DEFAULT_TOP_NAV_HEIGHT_PX: f64 = 60.0;
pub const DEFAULT_MOBILE_NAV_HEIGHT_PX: f64 = 60.0;
pub const MOBILE_INSET_TRIM_PX: f64 = 17.0;

/// Toast width cap: 720px, or viewport minus 60px and tab-bar offsets.
pub fn max_inline_size_px(
    viewport_inline_px: f64,
    left_tab_bar_offset_px: f64,
    right_tab_bar_offset_px: f64,
) -> f64 {
    MAX_INLINE_SIZE_PX.min(
        viewport_inline_px - VIEWPORT_MARGIN_PX - left_tab_bar_offset_px - right_tab_bar_offset_px,
    )
}

/// Bottom placement clears the 24px edge, mobile inset, and any
/// connection-status height.
pub fn bottom_inset_px(mobile_inset_px: f64, connection_height_px: f64) -> f64 {
    EDGE_INSET_PX + mobile_inset_px + connection_height_px
}

/// Side placement is 24px plus the tab-bar offset on that side.
pub fn side_inset_px(tab_bar_offset_px: f64) -> f64 {
    EDGE_INSET_PX + tab_bar_offset_px
}

/// Top placement clears the 24px edge plus the top tab bar.
pub fn top_inset_px(top_tab_bar_height_px: f64) -> f64 {
    EDGE_INSET_PX + top_tab_bar_height_px
}

/// Stacked toasts behind the front one shrink 5% per position:
/// scale = 1 - (toasts_before - 1) * 0.05.
pub fn stack_scale(toasts_before: u32) -> f64 {
    1.0 - (toasts_before as f64 - 1.0) * STACK_SHRINK_STEP
}

/// Lift for a stacked toast: front height plus gap per toast before,
/// signed by the lift direction.
pub fn stack_lift_px(lift: f64, front_height_px: f64, gap_px: f64, toasts_before: u32) -> f64 {
    lift * (front_height_px + gap_px * toasts_before as f64)
}

/// Enter offset along the stack axis: lift * offset, plus or minus
/// the 15px slide depending on the anchored edge.
pub fn enter_offset_px(lift: f64, offset_px: f64, from_bottom: bool) -> f64 {
    if from_bottom {
        lift * offset_px + ENTER_OFFSET_PX
    } else {
        lift * offset_px - ENTER_OFFSET_PX
    }
}

/// Timeout indicator runs for the toast duration minus the 300ms
/// transition, never below zero.
pub fn indicator_duration_ms(toast_duration_ms: f64) -> f64 {
    (toast_duration_ms - TRANSITION_MS as f64).max(0.0)
}

/// Indicator track is inset by the 8px glow on every side.
pub fn indicator_track_size_px(container_px: f64) -> f64 {
    container_px - 2.0 * INDICATOR_GLOW_PX
}

/// Swipe fade: opacity drops linearly to 0 over 200px of swipe.
pub fn swipe_opacity(swipe_amount_x_px: f64) -> f64 {
    (1.0 - (swipe_amount_x_px / SWIPE_FADE_DISTANCE_PX).abs()).max(0.0)
}

/// Mobile toast inset trims 17px off the connection navigation inset.
pub fn mobile_toast_inset_px(connection_navigation_inset_px: f64) -> f64 {
    connection_navigation_inset_px - MOBILE_INSET_TRIM_PX
}

/// Connection navigation inset is nav height (default 60px) plus the
/// float gap.
pub fn connection_navigation_inset_px(nav_height_px: Option<f64>, float_gap_px: f64) -> f64 {
    nav_height_px.unwrap_or(DEFAULT_MOBILE_NAV_HEIGHT_PX) + float_gap_px
}

/// Connection status page space is the status space plus 1px.
pub fn connection_status_page_space_px(status_space_px: f64) -> f64 {
    status_space_px + 1.0
}

/// Mobile rules apply at widths up to and including 680px.
pub fn mobile_width(width_px: f64) -> bool {
    width_px <= MOBILE_MAX_WIDTH_PX
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn width_cap() {
        assert_eq!(max_inline_size_px(1200.0, 0.0, 0.0), 720.0);
        assert_eq!(max_inline_size_px(700.0, 0.0, 0.0), 640.0);
        assert_eq!(max_inline_size_px(700.0, 50.0, 0.0), 590.0);
    }

    #[test]
    fn placement_insets() {
        assert_eq!(bottom_inset_px(0.0, 0.0), 24.0);
        assert_eq!(bottom_inset_px(43.0, 30.0), 97.0);
        assert_eq!(side_inset_px(56.0), 80.0);
        assert_eq!(top_inset_px(48.0), 72.0);
    }

    #[test]
    fn stacking() {
        assert_eq!(stack_scale(1), 1.0);
        assert!((stack_scale(2) - 0.95).abs() < 1e-9);
        assert!((stack_scale(3) - 0.90).abs() < 1e-9);
        assert_eq!(stack_lift_px(1.0, 60.0, 10.0, 2), 80.0);
        assert_eq!(stack_lift_px(-1.0, 60.0, 10.0, 0), -60.0);
    }

    #[test]
    fn enter_offsets() {
        assert_eq!(enter_offset_px(1.0, 80.0, true), 95.0);
        assert_eq!(enter_offset_px(1.0, 80.0, false), 65.0);
    }

    #[test]
    fn indicator_and_swipe() {
        assert_eq!(indicator_duration_ms(5000.0), 4700.0);
        assert_eq!(indicator_duration_ms(200.0), 0.0);
        assert_eq!(indicator_track_size_px(320.0), 304.0);
        assert_eq!(swipe_opacity(0.0), 1.0);
        assert_eq!(swipe_opacity(100.0), 0.5);
        assert_eq!(swipe_opacity(-400.0), 0.0);
    }

    #[test]
    fn mobile_connection_geometry() {
        assert_eq!(connection_navigation_inset_px(None, 0.0), 60.0);
        assert_eq!(mobile_toast_inset_px(60.0), 43.0);
        assert_eq!(connection_status_page_space_px(90.0), 91.0);
        assert!(mobile_width(680.0));
        assert!(!mobile_width(681.0));
    }

    #[test]
    fn stacking_order() {
        assert!(std::hint::black_box(Z_CONNECTION) < std::hint::black_box(Z_TOAST));
        assert!(std::hint::black_box(Z_TOAST) < std::hint::black_box(Z_ABOVE_TUTORIAL_DIM));
        assert!(std::hint::black_box(Z_ABOVE_TUTORIAL_DIM) < std::hint::black_box(Z_TOP));
    }
}

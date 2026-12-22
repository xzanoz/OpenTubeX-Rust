//! Stylesheet geometry of `src/renderer/components/SubscriptionChannelErrors/SubscriptionChannelErrors.css`.
//!
//! Caller boundary: Vue rendering, error data, links/actions, theme custom
//! properties, and container measurement stay with the caller. No JS unit
//! test exists; tests follow the stylesheet. Quirks: without errors only the
//! empty status remains (no banner box); narrow layout is strictly below
//! 480px container inline size; retry-all label is visually hidden narrow.

pub const BANNER_GAP_PX: f64 = 4.0;
pub const BANNER_MARGIN_BLOCK_START_PX: f64 = 6.0;
pub const BANNER_PADDING_BLOCK_START_PX: f64 = 4.0;
pub const BANNER_PADDING_BLOCK_END_PX: f64 = 8.0;
pub const BANNER_PADDING_INLINE_START_PX: f64 = 14.0;
pub const BANNER_PADDING_INLINE_END_PX: f64 = 8.0;
pub const BORDER_PX: f64 = 1.0;
pub const BORDER_DESTRUCTIVE_MIX: f64 = 0.35;
pub const BACKGROUND_DESTRUCTIVE_MIX: f64 = 0.05;
pub const HEADER_GAP_PX: f64 = 12.0;
pub const SUMMARY_PADDING_BLOCK_PX: f64 = 6.0;
pub const LIST_GAP_PX: f64 = 8.0;
pub const LIST_PADDING_INLINE_END_PX: f64 = 6.0;
pub const AVATAR_COLUMN_PX: f64 = 24.0;
pub const COLUMN_GAP_PX: f64 = 12.0;
pub const ROW_PADDING_BLOCK_START_PX: f64 = 8.0;
pub const ROW_BORDER_DESTRUCTIVE_MIX: f64 = 0.20;
pub const REASONS_FONT_REM: f64 = 0.9;
pub const ACTIONS_GAP_PX: f64 = 8.0;
pub const RETRY_PADDING_BLOCK_PX: f64 = 3.0;
pub const RETRY_PADDING_INLINE_PX: f64 = 5.0;
pub const RETRY_FONT_PX: f64 = 16.0;
pub const RETRY_LABEL_FONT_PX: f64 = 14.0;
pub const NARROW_BREAKPOINT_PX: f64 = 480.0;
pub const NARROW_ACTIONS_MARGIN_BLOCK_START_PX: f64 = 4.0;
pub const NARROW_BUTTON_PADDING_INLINE_PX: f64 = 12.0;
pub const NARROW_RETRY_PADDING_PX: f64 = 5.0;

pub fn is_narrow(container_inline_px: f64) -> bool {
    container_inline_px < NARROW_BREAKPOINT_PX
}
/// Grid areas rows for one error, wide vs narrow.
pub fn error_grid_areas(narrow: bool) -> &'static [&'static str] {
    if narrow {
        &["link link", ". reasons", "action action"]
    } else {
        &["link link action", ". reasons action"]
    }
}
/// Banner content inline size, or None when no errors (no banner box).
pub fn banner_content_inline_px(container_px: f64, has_errors: bool) -> Option<f64> {
    has_errors.then_some(
        container_px
            - BANNER_PADDING_INLINE_START_PX
            - BANNER_PADDING_INLINE_END_PX
            - 2.0 * BORDER_PX,
    )
}
/// Reasons column width: container minus avatar column and gaps; narrow has
/// one column gap, wide has two (avatar|text|action).
pub fn reasons_inline_px(container_px: f64, action_px: f64, narrow: bool) -> f64 {
    if narrow {
        container_px - AVATAR_COLUMN_PX - COLUMN_GAP_PX
    } else {
        container_px - AVATAR_COLUMN_PX - action_px - 2.0 * COLUMN_GAP_PX
    }
}
pub fn retry_label_visually_hidden(narrow: bool) -> bool {
    narrow
}
pub fn channel_name_decoration(hover_or_focus_visible: bool) -> &'static str {
    if hover_or_focus_visible {
        "underline"
    } else {
        "none"
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn narrow_is_strictly_below_480() {
        assert!(is_narrow(479.9));
        assert!(!is_narrow(480.0));
        assert!(!is_narrow(800.0));
    }
    #[test]
    fn grid_areas_move_action_below_when_narrow() {
        assert_eq!(error_grid_areas(false).len(), 2);
        assert_eq!(error_grid_areas(true)[2], "action action");
    }
    #[test]
    fn banner_only_with_errors() {
        assert_eq!(banner_content_inline_px(480.0, true), Some(456.0));
        assert_eq!(banner_content_inline_px(480.0, false), None);
    }
    #[test]
    fn reasons_width_and_label() {
        assert_eq!(reasons_inline_px(360.0, 120.0, true), 324.0);
        assert_eq!(reasons_inline_px(600.0, 120.0, false), 432.0);
        assert!(retry_label_visually_hidden(true));
        assert_eq!(channel_name_decoration(true), "underline");
        assert_eq!(channel_name_decoration(false), "none");
    }
}

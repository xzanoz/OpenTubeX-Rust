//! Stylesheet geometry of `src/renderer/views/SubscribedChannels/SubscribedChannels.css`:
//! the subscribed-channels card, grid and list views.
//!
//! Caller boundary: Vue rendering, routing, drag reorder, selection
//! state, theme tokens (`--primary-color`, `--shape-corner-*`,
//! `--side-nav-*`, `--activity-*-color`, `--motion-*`,
//! `--library-touch-target`, `--top-nav-sticky-offset`) and overlay
//! scrollbars stay with the caller. No JS unit test covers this
//! stylesheet, so tests follow its rules. Quirks: the platform
//! select swaps for a button at container width 520px, the progress
//! bar animates by translate in units of its own 40% width, and
//! coarse pointers widen the check column to 48px.

pub const CARD_MAX_INLINE_DVI: f64 = 92.0;
pub const CARD_MARGIN_BLOCK_END_PX: f64 = 60.0;
pub const HEADING_GAP_PX: f64 = 8.0;
pub const TOUCH_TARGET_FALLBACK_PX: f64 = 40.0;
pub const PLATFORM_SELECT_INLINE_PX: f64 = 190.0;
pub const PLATFORM_SELECT_TEXT_PADDING_PX: f64 = 12.0;
pub const PHONE_CONTAINER_MAX_PX: f64 = 520.0;
pub const NARROW_MAX_PX: f64 = 680.0;
pub const BADGE_MIN_INLINE_EM: f64 = 1.75;
pub const BADGE_PADDING_BLOCK_PX: f64 = 2.0;
pub const BADGE_PADDING_INLINE_PX: f64 = 8.0;
pub const BADGE_PRIMARY_MIX: f64 = 0.16;
pub const BADGE_FONT_REM: f64 = 0.875;
pub const BADGE_FONT_WEIGHT: u32 = 600;
pub const SR_ONLY_PX: f64 = 1.0;
pub const PROGRESS_BLOCK_PX: f64 = 2.0;
pub const PROGRESS_INSET_BLOCK_END_PX: f64 = 1.0;
pub const PROGRESS_TRACK_PRIMARY_MIX: f64 = 0.25;
pub const PROGRESS_BAR_INLINE_PERCENT: f64 = 40.0;
pub const PROGRESS_ANIMATION_MS: u32 = 1200;
pub const GROUP_BAR_MARGIN_BLOCK_START_PX: f64 = 16.0;
pub const GRID_MIN_COLUMN_REM: f64 = 15.0;
pub const GRID_MIN_COLUMN_NARROW_REM: f64 = 11.5;
pub const GRID_GAP_REM: f64 = 2.5;
pub const GRID_GAP_NARROW_REM: f64 = 1.5;
pub const GRID_MARGIN_BLOCK_START_REM: f64 = 2.0;
pub const CHANNEL_ROW_GAP_REM: f64 = 0.75;
pub const CHANNEL_PADDING_REM: f64 = 0.5;
pub const DRAGGED_OPACITY: f64 = 0.5;
pub const MOVE_TRANSITION_MS: u32 = 200;
pub const GRAB_BAR_MIN_PX: f64 = 36.0;
pub const GRAB_BAR_INSET_REM: f64 = 0.25;
pub const THUMBNAIL_PX: f64 = 120.0;
pub const THUMBNAIL_NARROW_PX: f64 = 80.0;
pub const THUMBNAIL_LIST_PX: f64 = 48.0;
pub const THUMBNAIL_LIST_PHONE_PX: f64 = 40.0;
pub const FEED_GLYPH_SCALE: f64 = 0.5;
pub const CHANNEL_TEXT_ROW_GAP_REM: f64 = 0.25;
pub const CHANNEL_NAME_FONT_REM: f64 = 1.1;
pub const CHANNEL_NAME_LIST_FONT_REM: f64 = 1.0;
pub const CHANNEL_NAME_LINE_CLAMP: u32 = 3;
pub const CHANNEL_NAME_LIST_LINE_CLAMP: u32 = 2;
pub const META_FONT_REM: f64 = 0.8125;
pub const HANDLE_FONT_REM: f64 = 0.875;
pub const META_GAP_PX: f64 = 4.0;
pub const TEXT_PADDING_INLINE_PX: f64 = 4.0;
pub const UNSUBSCRIBE_BUTTON_BLOCK_PERCENT: f64 = 80.0;
pub const LIST_ROW_PADDING_PX: f64 = 8.0;
pub const LIST_ROW_PADDING_PHONE_PX: f64 = 4.0;
pub const CHECK_COLUMN_PX: f64 = 44.0;
pub const CHECK_COLUMN_COARSE_PX: f64 = 48.0;
pub const AVATAR_COLUMN_PX: f64 = 48.0;
pub const AVATAR_COLUMN_PHONE_PX: f64 = 40.0;
pub const STATUS_COLUMN_MIN_REM: f64 = 9.0;
pub const STATUS_COLUMN_MAX_REM: f64 = 14.0;
pub const ACTIONS_COLUMN_FALLBACK_REM: f64 = 8.5;
pub const LIST_COLUMN_GAP_PX: f64 = 12.0;
pub const LIST_COLUMN_GAP_PHONE_PX: f64 = 8.0;
pub const GRAB_COLUMN_REORDERABLE_PX: f64 = 36.0;
pub const SUBSCRIBE_BUTTON_MIN_INLINE_PX: f64 = 48.0;
pub const LIST_HEADER_MIN_BLOCK_PX: f64 = 52.0;
pub const LIST_HEADER_MARGIN_BLOCK_START_REM: f64 = 1.5;
pub const LIST_HEADER_PADDING_BLOCK_PX: f64 = 4.0;
pub const COLUMN_SORT_GAP_PX: f64 = 6.0;
pub const COLUMN_SORT_MIN_BLOCK_PX: f64 = 36.0;
pub const COLUMN_SORT_MIN_BLOCK_COARSE_PX: f64 = 48.0;
pub const COLUMN_SORT_PADDING_INLINE_PX: f64 = 8.0;
pub const FOCUS_OUTLINE_PX: f64 = 2.0;
pub const FOCUS_OUTLINE_OFFSET_PX: f64 = -2.0;
pub const CHECKBOX_LABEL_MIN_BLOCK_PX: f64 = 44.0;
pub const CHECKBOX_BOX_HALF_PX: f64 = 9.0;
pub const SELECTING_HEADER_Z: i32 = 2;
pub const SELECTING_PILL_INSET_BLOCK_PX: f64 = 3.0;
pub const SELECTING_PILL_PRIMARY_MIX: f64 = 0.18;
pub const BULK_ACTIONS_GAP_PX: f64 = 4.0;
pub const BULK_ACTION_MIN_INLINE_PHONE_PX: f64 = 40.0;
pub const LIST_ROW_PADDING_BLOCK_PX: f64 = 6.0;
pub const SELECTED_ROW_PRIMARY_MIX: f64 = 0.10;
pub const LIST_TEXT_ROW_GAP_PX: f64 = 2.0;
pub const GROUP_CHIP_GAP_PX: f64 = 4.0;
pub const GROUP_CHIP_PADDING_BLOCK_PX: f64 = 1.0;
pub const GROUP_CHIP_PADDING_INLINE_PX: f64 = 8.0;
pub const GROUP_CHIP_FONT_REM: f64 = 0.75;
pub const GROUP_CHIP_LINE_HEIGHT: f64 = 1.5;
pub const STATUS_FONT_REM: f64 = 0.8125;
pub const STATUS_GAP_PX: f64 = 2.0;
pub const ACTIVITY_GAP_PX: f64 = 8.0;
pub const ACTIVITY_DOT_PX: f64 = 10.0;
pub const ACTIVITY_UNKNOWN_BORDER_PX: f64 = 2.0;
pub const REFRESH_ERROR_GAP_PX: f64 = 6.0;
pub const COLUMN_SORTS_PHONE_GAP_PX: f64 = 16.0;

/// Platform select hides and its button shows at or below 520px
/// container width; above it the reverse.
pub fn platform_select_display(container_px: f64) -> &'static str {
    if container_px <= PHONE_CONTAINER_MAX_PX {
        "none"
    } else {
        "flex"
    }
}
pub fn platform_button_display(container_px: f64) -> &'static str {
    if container_px <= PHONE_CONTAINER_MAX_PX {
        "block"
    } else {
        "none"
    }
}

/// Progress bar translate endpoints, in percent of its own width;
/// RTL mirrors the direction. Reduced motion shows a full bar.
pub fn progress_translate_range(rtl: bool) -> (f64, f64) {
    if rtl {
        (100.0, -250.0)
    } else {
        (-100.0, 250.0)
    }
}
pub fn progress_bar_inline_percent(reduced_motion: bool) -> f64 {
    if reduced_motion {
        100.0
    } else {
        PROGRESS_BAR_INLINE_PERCENT
    }
}

/// Grid column minimum and gap shrink at viewport width 680px.
pub fn grid_min_column_rem(viewport_px: f64) -> f64 {
    if viewport_px <= NARROW_MAX_PX {
        GRID_MIN_COLUMN_NARROW_REM
    } else {
        GRID_MIN_COLUMN_REM
    }
}
pub fn grid_gap_rem(viewport_px: f64) -> f64 {
    if viewport_px <= NARROW_MAX_PX {
        GRID_GAP_NARROW_REM
    } else {
        GRID_GAP_REM
    }
}

/// `minmax(min(100%, min_rem), 1fr)`: the column floor never
/// exceeds the container, so one column always fits.
pub fn grid_column_floor_px(container_px: f64, viewport_px: f64, rem_px: f64) -> f64 {
    container_px.min(grid_min_column_rem(viewport_px) * rem_px)
}

/// Thumbnail size by view: grid 120 (80 narrow), list 48
/// (40 at container width 680px or below).
pub fn thumbnail_px(list_view: bool, width_px: f64) -> f64 {
    match (list_view, width_px <= NARROW_MAX_PX) {
        (true, true) => THUMBNAIL_LIST_PHONE_PX,
        (true, false) => THUMBNAIL_LIST_PX,
        (false, true) => THUMBNAIL_NARROW_PX,
        (false, false) => THUMBNAIL_PX,
    }
}

/// Check column and sort/checkbox targets grow on coarse pointers
/// or narrow widths.
pub fn check_column_px(coarse_pointer: bool, viewport_px: f64) -> f64 {
    if coarse_pointer || viewport_px <= NARROW_MAX_PX {
        CHECK_COLUMN_COARSE_PX
    } else {
        CHECK_COLUMN_PX
    }
}
pub fn column_sort_min_block_px(coarse_pointer: bool, viewport_px: f64) -> f64 {
    if coarse_pointer || viewport_px <= NARROW_MAX_PX {
        COLUMN_SORT_MIN_BLOCK_COARSE_PX
    } else {
        COLUMN_SORT_MIN_BLOCK_PX
    }
}

/// First list column: grab column (0 unless reorderable) plus the
/// row padding the subgrid folds into it.
pub fn first_list_column_px(reorderable: bool, container_px: f64) -> f64 {
    let grab = if reorderable {
        GRAB_COLUMN_REORDERABLE_PX
    } else {
        0.0
    };
    let padding = if container_px <= NARROW_MAX_PX {
        LIST_ROW_PADDING_PHONE_PX
    } else {
        LIST_ROW_PADDING_PX
    };
    grab + padding
}

/// Phone list (container <= 680px) drops the status column into a
/// second row; at <= 520px bulk labels and handles hide.
pub fn list_status_own_row(container_px: f64) -> bool {
    container_px <= NARROW_MAX_PX
}
pub fn bulk_label_display(container_px: f64) -> &'static str {
    if container_px <= PHONE_CONTAINER_MAX_PX {
        "none"
    } else {
        "inline"
    }
}
pub fn channel_handle_display(list_view: bool, container_px: f64) -> &'static str {
    if list_view && container_px <= PHONE_CONTAINER_MAX_PX {
        "none"
    } else {
        "block"
    }
}

/// Activity dot color token; unknown is a transparent ring.
pub fn activity_dot_token(activity: &str) -> Option<&'static str> {
    match activity {
        "recent" => Some("--activity-recent-color"),
        "slowing" => Some("--activity-slowing-color"),
        "inactive" => Some("--activity-inactive-color"),
        "unknown" => None,
        _ => Some("--tertiary-text-color"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn platform_control_swaps_at_520() {
        assert_eq!(platform_select_display(520.0), "none");
        assert_eq!(platform_button_display(520.0), "block");
        assert_eq!(platform_select_display(521.0), "flex");
        assert_eq!(platform_button_display(521.0), "none");
    }

    #[test]
    fn progress_direction_and_reduced_motion() {
        assert_eq!(progress_translate_range(false), (-100.0, 250.0));
        assert_eq!(progress_translate_range(true), (100.0, -250.0));
        assert_eq!(progress_bar_inline_percent(false), 40.0);
        assert_eq!(progress_bar_inline_percent(true), 100.0);
    }

    #[test]
    fn grid_shrinks_at_680_and_floor_fits() {
        assert_eq!(grid_min_column_rem(680.0), 11.5);
        assert_eq!(grid_min_column_rem(681.0), 15.0);
        assert_eq!(grid_gap_rem(680.0), 1.5);
        assert_eq!(grid_gap_rem(681.0), 2.5);
        assert_eq!(grid_column_floor_px(200.0, 1000.0, 16.0), 200.0);
        assert_eq!(grid_column_floor_px(900.0, 1000.0, 16.0), 240.0);
    }

    #[test]
    fn thumbnails_by_view_and_width() {
        assert_eq!(thumbnail_px(false, 1000.0), 120.0);
        assert_eq!(thumbnail_px(false, 680.0), 80.0);
        assert_eq!(thumbnail_px(true, 1000.0), 48.0);
        assert_eq!(thumbnail_px(true, 680.0), 40.0);
    }

    #[test]
    fn coarse_targets_and_first_column() {
        assert_eq!(check_column_px(false, 1000.0), 44.0);
        assert_eq!(check_column_px(true, 1000.0), 48.0);
        assert_eq!(check_column_px(false, 680.0), 48.0);
        assert_eq!(column_sort_min_block_px(true, 1000.0), 48.0);
        assert_eq!(first_list_column_px(false, 1000.0), 8.0);
        assert_eq!(first_list_column_px(true, 1000.0), 44.0);
        assert_eq!(first_list_column_px(true, 680.0), 40.0);
    }

    #[test]
    fn phone_list_hides_labels_and_handle() {
        assert!(list_status_own_row(680.0));
        assert!(!list_status_own_row(681.0));
        assert_eq!(bulk_label_display(520.0), "none");
        assert_eq!(bulk_label_display(521.0), "inline");
        assert_eq!(channel_handle_display(true, 520.0), "none");
        assert_eq!(channel_handle_display(false, 520.0), "block");
    }

    #[test]
    fn activity_tokens() {
        assert_eq!(
            activity_dot_token("recent"),
            Some("--activity-recent-color")
        );
        assert_eq!(activity_dot_token("unknown"), None);
        assert_eq!(activity_dot_token("other"), Some("--tertiary-text-color"));
    }
}

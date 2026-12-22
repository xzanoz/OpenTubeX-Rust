//! The stylesheet geometry of `PlayerSettings.css`
//! (`src/renderer/components/Settings/Playback/PlayerSettings.css`),
//! the playback settings rows and the quick playback speed manager.
//!
//! Caller boundary: Vue rendering, the settings values, drag and
//! drop, and the theme custom properties (`--border-color`,
//! `--card-bg-color`, `--card-bg-blur`, `--shape-corner-medium`,
//! `--shape-corner-extra-small`, `--tertiary-text-color`,
//! `--side-nav-hover-color`, `--side-nav-hover-text-color`,
//! `--destructive-color`) stay with the caller. There is no
//! JavaScript unit test for this stylesheet, so the tests below
//! follow its rules. Preserved quirks: the screenshot folder row
//! is 95% wide and centered, a long folder path wraps anywhere,
//! and below 680px the speed value field moves to a full-width
//! second row instead of shrinking.

/// Screenshot folder row inline size, as a share of its container.
pub const SCREENSHOT_FOLDER_INLINE_SHARE: f64 = 0.95;
/// Gap between the screenshot folder controls: `1rem`.
pub const SCREENSHOT_FOLDER_COLUMN_GAP_REM: f64 = 1.0;
/// Top margin of the filename pattern input and its example.
pub const FILENAME_PATTERN_MARGIN_TOP_PX: f64 = 10.0;
/// Top margin of a setting button with its sync marker, and of a
/// nested switch under the row it belongs to.
pub const NESTED_MARGIN_TOP_PX: f64 = 8.0;

/// Quick playback speed toolbar and list inline cap:
/// `min(800px, 100%)`.
pub const QUICK_SPEED_MAX_INLINE_PX: f64 = 800.0;
/// Toolbar padding: `calc(20px + 0.5rem)` above, `0.5rem` below,
/// 20px inline. The list scrolls below it, so the actions stay
/// outside the scroll viewport.
pub const QUICK_SPEED_TOOLBAR_PADDING_TOP_BASE_PX: f64 = 20.0;
pub const QUICK_SPEED_TOOLBAR_PADDING_REM: f64 = 0.5;
pub const QUICK_SPEED_INLINE_PADDING_PX: f64 = 20.0;
/// List gap and margins: `0.75rem` between entries, `0.5rem`
/// above and `1rem` below.
pub const QUICK_SPEED_LIST_GAP_REM: f64 = 0.75;
pub const QUICK_SPEED_LIST_MARGIN_TOP_REM: f64 = 0.5;
pub const QUICK_SPEED_LIST_MARGIN_BOTTOM_REM: f64 = 1.0;

/// One speed entry: 40px handle, name from 180px, value between
/// 110px and 160px, 40px delete button, `0.75rem` gaps and
/// padding, 1px border.
pub const ENTRY_HANDLE_PX: f64 = 40.0;
pub const ENTRY_NAME_MIN_PX: f64 = 180.0;
pub const ENTRY_VALUE_MIN_PX: f64 = 110.0;
pub const ENTRY_VALUE_MAX_PX: f64 = 160.0;
pub const ENTRY_DELETE_PX: f64 = 40.0;
pub const ENTRY_GAP_REM: f64 = 0.75;
pub const ENTRY_PADDING_REM: f64 = 0.75;
pub const ENTRY_BORDER_PX: f64 = 1.0;
/// Opacity of the entry being dragged.
pub const ENTRY_DRAGGING_OPACITY: f64 = 0.65;
/// Minimum block size of a speed name row.
pub const ENTRY_NAME_ROW_MIN_BLOCK_PX: f64 = 45.0;
/// Drag handle size, square.
pub const DRAG_HANDLE_PX: f64 = 40.0;
/// Viewport width at or below which an entry drops to three
/// columns and the value field takes the second row.
pub const ENTRY_NARROW_MAX_WIDTH_PX: f64 = 680.0;
/// Top margin of the timestamp notes button.
pub const TIMESTAMP_NOTES_MARGIN_TOP_PX: f64 = 8.0;

/// Screenshot folder row inline size in a container.
pub fn screenshot_folder_inline_px(container_inline_px: f64) -> f64 {
    container_inline_px * SCREENSHOT_FOLDER_INLINE_SHARE
}

/// Quick speed toolbar and list inline size: capped at 800px.
pub fn quick_speed_inline_px(container_inline_px: f64) -> f64 {
    QUICK_SPEED_MAX_INLINE_PX.min(container_inline_px)
}

/// Toolbar top padding at a root font size: `20px + 0.5rem`.
pub fn toolbar_padding_top_px(rem_px: f64) -> f64 {
    QUICK_SPEED_TOOLBAR_PADDING_TOP_BASE_PX + QUICK_SPEED_TOOLBAR_PADDING_REM * rem_px
}

/// Whether entries use the narrow three-column grid.
pub fn entry_is_narrow(viewport_inline_px: f64) -> bool {
    viewport_inline_px <= ENTRY_NARROW_MAX_WIDTH_PX
}

/// Entry grid template for the viewport width.
pub fn entry_grid_template(viewport_inline_px: f64) -> &'static str {
    if entry_is_narrow(viewport_inline_px) {
        "40px minmax(0, 1fr) 40px"
    } else {
        "40px minmax(180px, 1fr) minmax(110px, 160px) 40px"
    }
}

/// The value column size for a preferred size, clamped to its
/// `minmax(110px, 160px)` track.
pub fn entry_value_column_px(preferred_px: f64) -> f64 {
    preferred_px.clamp(ENTRY_VALUE_MIN_PX, ENTRY_VALUE_MAX_PX)
}

/// An entry's content inline size: both paddings and both
/// borders come off its width.
pub fn entry_content_inline_px(entry_inline_px: f64, rem_px: f64) -> f64 {
    entry_inline_px - 2.0 * ENTRY_PADDING_REM * rem_px - 2.0 * ENTRY_BORDER_PX
}

/// The name column inline size in the wide grid: what is left of
/// the content after the handle, value, delete button, and the
/// three gaps, never below its 180px minimum track.
pub fn entry_name_column_px(entry_inline_px: f64, rem_px: f64, value_column_px: f64) -> f64 {
    let gaps = 3.0 * ENTRY_GAP_REM * rem_px;
    let rest = entry_content_inline_px(entry_inline_px, rem_px)
        - ENTRY_HANDLE_PX
        - entry_value_column_px(value_column_px)
        - ENTRY_DELETE_PX
        - gaps;
    rest.max(ENTRY_NAME_MIN_PX)
}

/// An entry's opacity: dimmed while it is being dragged.
pub fn entry_opacity(dragging: bool) -> f64 {
    if dragging {
        ENTRY_DRAGGING_OPACITY
    } else {
        1.0
    }
}

/// An entry's transition: transform and opacity normally, only
/// opacity while dragging, and none while suppressed.
pub fn entry_transition(dragging: bool, suppress_transition: bool) -> &'static str {
    if suppress_transition {
        "none"
    } else if dragging {
        "opacity 0.18s ease"
    } else {
        "transform 0.18s ease, opacity 0.18s ease"
    }
}

/// The drag handle cursor: `grabbing` while pressed.
pub fn drag_handle_cursor(active: bool) -> &'static str {
    if active {
        "grabbing"
    } else {
        "grab"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folder_row_and_quick_speed_cap_at_their_widths() {
        assert_eq!(screenshot_folder_inline_px(1000.0), 950.0);
        assert_eq!(quick_speed_inline_px(1000.0), 800.0);
        assert_eq!(quick_speed_inline_px(600.0), 600.0);
        assert_eq!(toolbar_padding_top_px(16.0), 28.0);
    }

    #[test]
    fn entries_drop_a_column_at_680px() {
        assert!(!entry_is_narrow(681.0));
        assert!(entry_is_narrow(680.0));
        assert_eq!(
            entry_grid_template(800.0),
            "40px minmax(180px, 1fr) minmax(110px, 160px) 40px"
        );
        assert_eq!(entry_grid_template(680.0), "40px minmax(0, 1fr) 40px");
    }

    #[test]
    fn value_column_clamps_and_name_takes_the_rest() {
        assert_eq!(entry_value_column_px(80.0), 110.0);
        assert_eq!(entry_value_column_px(140.0), 140.0);
        assert_eq!(entry_value_column_px(300.0), 160.0);
        // 800 - 24 padding - 2 border - 40 - 140 - 40 - 36 gaps.
        assert_eq!(entry_content_inline_px(800.0, 16.0), 774.0);
        assert_eq!(entry_name_column_px(800.0, 16.0, 140.0), 518.0);
        assert_eq!(entry_name_column_px(400.0, 16.0, 160.0), 180.0);
    }

    #[test]
    fn dragging_dims_and_narrows_the_transition() {
        assert_eq!(entry_opacity(true), 0.65);
        assert_eq!(entry_opacity(false), 1.0);
        assert_eq!(
            entry_transition(false, false),
            "transform 0.18s ease, opacity 0.18s ease"
        );
        assert_eq!(entry_transition(true, false), "opacity 0.18s ease");
        assert_eq!(entry_transition(true, true), "none");
        assert_eq!(drag_handle_cursor(true), "grabbing");
        assert_eq!(drag_handle_cursor(false), "grab");
    }
}

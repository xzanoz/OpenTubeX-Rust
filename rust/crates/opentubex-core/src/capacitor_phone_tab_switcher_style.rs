//! `src/renderer/components/TabBar/CapacitorPhoneTabSwitcher.css`:
//! phone tab switcher overlay, tab grid, history, synced tabs,
//! bottom actions, and selection badge.
//!
//! Caller boundary: safe-area insets, theme and motion tokens,
//! swipe/drag state, and rendering stay with the caller. No
//! JavaScript unit test covers this stylesheet; tests follow its
//! rules.

pub const OVERLAY_Z: i32 = 1100;
pub const PROMPT_Z: i32 = 1200;
pub const HEADER_MIN_BLOCK_PX: f64 = 64.0;
pub const HEADER_GAP_PX: f64 = 8.0;
pub const HEADER_PADDING_BLOCK_PX: f64 = 8.0;
pub const HEADER_PADDING_INLINE: (f64, f64) = (16.0, 8.0);
pub const HEADER_SELECTING_PADDING_START_PX: f64 = 8.0;
pub const HEADING_FONT_PX: f64 = 20.0;
pub const HEADING_LINE_HEIGHT: f64 = 1.25;
pub const SUBHEADING_FONT_PX: f64 = 13.0;
pub const SUBHEADING_MARGIN_TOP_PX: f64 = 2.0;
pub const HEADER_BUTTON_PX: f64 = 48.0;
pub const HEADER_BUTTON_FONT_PX: f64 = 22.0;
pub const DISABLED_OPACITY: f64 = 0.45;
pub const CLOSE_INSET_END_PX: f64 = 4.0;
pub const LIST_PADDING_TOP_PX: f64 = 12.0;
pub const LIST_PADDING_INLINE_PX: f64 = 12.0;
pub const LIST_END_EXTRA_PX: f64 = 72.0;
pub const LIST_END_MIN_SAFE_PX: f64 = 16.0;
pub const HISTORY_PADDING: (f64, f64) = (12.0, 16.0);
pub const HISTORY_GAP_PX: f64 = 4.0;
pub const HISTORY_ENTRY_MIN_BLOCK_PX: f64 = 48.0;
pub const HISTORY_ENTRY_GAP_PX: f64 = 12.0;
pub const HISTORY_ENTRY_PADDING_PX: f64 = 12.0;
pub const HISTORY_ENTRY_FONT_PX: f64 = 14.0;
pub const HISTORY_ICON_PX: f64 = 20.0;
pub const CURRENT_LABEL_FONT_PX: f64 = 12.0;
pub const GRID_MIN_COLUMN_PX: f64 = 144.0;
pub const GRID_GAP_PX: f64 = 12.0;
pub const ROW_BORDER_PX: f64 = 2.0;
pub const ROW_TRANSITION_MS: u32 = 160;
pub const ROW_ACTIVE_Z: i32 = 2;
pub const UNLOADED_OPACITY: f64 = 0.6;
pub const TITLE_BLOCK_EM: f64 = 2.7;
pub const TITLE_GAP_PX: f64 = 6.0;
pub const TITLE_MARGIN_BLOCK_PX: f64 = 8.0;
pub const TITLE_MARGIN_INLINE: (f64, f64) = (8.0, 48.0);
pub const TITLE_FONT_PX: f64 = 14.0;
pub const TITLE_LINE_HEIGHT: f64 = 1.35;
pub const TITLE_LINES: u32 = 2;
pub const TAB_ICON_PX: f64 = 16.0;
pub const SEARCH_MIN_BLOCK_PX: f64 = 48.0;
pub const SEARCH_GAP_PX: f64 = 12.0;
pub const SEARCH_MARGIN_TOP_PX: f64 = 8.0;
pub const SEARCH_MARGIN_INLINE_PX: f64 = 12.0;
pub const SEARCH_PADDING_INLINE_PX: f64 = 16.0;
pub const SEARCH_INPUT_BLOCK_PX: f64 = 48.0;
pub const SEARCH_FONT_PX: f64 = 16.0;
pub const EMPTY_MARGIN_BLOCK_PX: f64 = 24.0;
pub const FOCUS_OUTLINE_PX: f64 = 2.0;
pub const FOCUS_OUTLINE_OFFSET_PX: f64 = -3.0;
pub const VIEW_TABS_COLUMNS: u32 = 2;
pub const VIEW_TABS_PADDING_BLOCK_PX: f64 = 4.0;
pub const VIEW_TAB_FONT_PX: f64 = 14.0;
pub const TOUCH_TARGET_PX: f64 = 48.0;
pub const BOTTOM_ACTIONS_INSET_PX: f64 = 16.0;
pub const BOTTOM_ACTIONS_GAP_PX: f64 = 8.0;
pub const BOTTOM_ACTIONS_Z: i32 = 2;
pub const FAB_PX: f64 = 56.0;
pub const FAB_FONT_PX: f64 = 22.0;
pub const SECONDARY_ACTION_PX: f64 = 48.0;
pub const SECONDARY_ACTION_FONT_PX: f64 = 20.0;
pub const SYNCED_SESSION_TABS_PADDING_INLINE_PX: f64 = 8.0;
pub const SYNCED_TAB_FONT_PX: f64 = 13.0;
pub const SYNCED_TAB_GAP_PX: f64 = 4.0;
pub const SYNCED_TABS_PADDING: (f64, f64, f64) = (8.0, 24.0, 8.0);
pub const SYNCED_SESSION_MARGIN_BLOCK: (f64, f64) = (4.0, 12.0);
pub const SYNCED_SESSION_PADDING_PX: f64 = 12.0;
pub const SYNCED_HEADER_GAP_PX: f64 = 8.0;
pub const SYNCED_BUTTON_ICON_COLUMN_PX: f64 = 24.0;
pub const SYNCED_BUTTON_GAP_PX: f64 = 10.0;
pub const SYNCED_BUTTON_MIN_BLOCK_PX: f64 = 48.0;
pub const SYNCED_BUTTON_PADDING: (f64, f64) = (8.0, 12.0);
pub const SYNCED_LIST_MARGIN_TOP_PX: f64 = 8.0;
pub const SYNCED_LIST_PADDING_TOP_PX: f64 = 8.0;
pub const SYNCED_TARGET_BORDER_PX: f64 = 1.0;
pub const SYNCED_TITLE_MARGIN_PX: f64 = 8.0;
pub const SELECTION_MIN_PX: f64 = 48.0;
pub const CHECK_PX: f64 = 24.0;
pub const CHECK_BORDER_PX: f64 = 2.0;
pub const CHECK_FONT_PX: f64 = 12.0;
pub const CHECK_ACTIVE_SCALE: f64 = 0.85;
pub const CHECK_FOCUS_OUTLINE_OFFSET_PX: f64 = 2.0;

/// List end padding clears the floating bottom actions: the safe
/// inset (at least 16px) plus 72px for the FAB and its gap.
pub fn list_end_padding_px(safe_bottom_px: f64) -> f64 {
    safe_bottom_px.max(LIST_END_MIN_SAFE_PX) + LIST_END_EXTRA_PX
}

/// Bottom actions sit above the safe inset, at least 16px.
pub fn bottom_actions_inset_px(safe_bottom_px: f64) -> f64 {
    safe_bottom_px.max(BOTTOM_ACTIONS_INSET_PX)
}

/// Tab grid columns: `auto-fill minmax(min(100%, 9rem), 1fr)`,
/// 12px gaps. 9rem is 144px at the default root size.
pub fn grid_columns(container_px: f64) -> u32 {
    if container_px <= GRID_MIN_COLUMN_PX {
        1
    } else {
        ((container_px + GRID_GAP_PX) / (GRID_MIN_COLUMN_PX + GRID_GAP_PX)) as u32
    }
}

pub fn grid_column_px(container_px: f64) -> f64 {
    let columns = f64::from(grid_columns(container_px));
    (container_px - (columns - 1.0) * GRID_GAP_PX) / columns
}

/// Tab title block size: 2.7em at 14px, two clamped lines.
pub fn title_block_px() -> f64 {
    TITLE_BLOCK_EM * TITLE_FONT_PX
}

/// Inner target radius: the row radius minus its 2px border, so
/// the preview and hover fill stay inside the border.
pub fn target_radius_px(row_radius_px: f64) -> f64 {
    row_radius_px - ROW_BORDER_PX
}

/// Row stacking: swiping, closing, dragging, or settling rows rise
/// above their neighbours.
pub fn row_z(swiping: bool, closing: bool, dragging: bool, settling: bool) -> i32 {
    if swiping || closing || dragging || settling {
        ROW_ACTIVE_Z
    } else {
        0
    }
}

/// Row transition runs unless swiping/dragging or reduced motion.
pub fn row_transition(swiping: bool, dragging: bool, reduced_motion: bool) -> bool {
    !(swiping || dragging || reduced_motion)
}

/// Closing rows stop taking input.
pub fn row_pointer_events(closing: bool) -> bool {
    !closing
}

/// Header inline start padding shrinks while selecting.
pub fn header_padding_start_px(selecting: bool) -> f64 {
    if selecting {
        HEADER_SELECTING_PADDING_START_PX
    } else {
        HEADER_PADDING_INLINE.0
    }
}

/// Selection badge scale while pressed.
pub fn check_scale(active: bool) -> f64 {
    if active {
        CHECK_ACTIVE_SCALE
    } else {
        1.0
    }
}

/// Synced tab button label column after the 24px icon and gap.
pub fn synced_label_px(button_px: f64) -> f64 {
    button_px - 2.0 * SYNCED_BUTTON_PADDING.1 - SYNCED_BUTTON_ICON_COLUMN_PX - SYNCED_BUTTON_GAP_PX
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn safe_area_clearance() {
        assert_eq!(list_end_padding_px(0.0), 88.0);
        assert_eq!(list_end_padding_px(34.0), 106.0);
        assert_eq!(bottom_actions_inset_px(0.0), 16.0);
        assert_eq!(bottom_actions_inset_px(34.0), 34.0);
    }

    #[test]
    fn grid_math() {
        assert_eq!(grid_columns(120.0), 1);
        assert_eq!(grid_columns(299.0), 1);
        assert_eq!(grid_columns(300.0), 2);
        assert_eq!(grid_column_px(300.0), 144.0);
        assert!((title_block_px() - 37.8).abs() < 1e-9);
        assert_eq!(target_radius_px(16.0), 14.0);
    }

    #[test]
    fn row_states() {
        assert_eq!(row_z(false, false, false, false), 0);
        assert_eq!(row_z(true, false, false, false), 2);
        assert_eq!(row_z(false, false, false, true), 2);
        assert!(row_transition(false, false, false));
        assert!(!row_transition(true, false, false));
        assert!(!row_transition(false, false, true));
        assert!(!row_pointer_events(true));
    }

    #[test]
    fn header_check_and_synced() {
        assert_eq!(header_padding_start_px(false), 16.0);
        assert_eq!(header_padding_start_px(true), 8.0);
        assert_eq!(check_scale(true), 0.85);
        assert_eq!(check_scale(false), 1.0);
        assert_eq!(synced_label_px(300.0), 242.0);
        assert_eq!((PROMPT_Z, OVERLAY_Z), (1200, 1100));
    }
}

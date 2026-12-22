//! The stylesheet geometry of `WatchVideoMoreActions.css`
//! (`src/renderer/components/WatchVideoMoreActions/WatchVideoMoreActions.css`),
//! the watch page's more-actions menu: a minimum-width list of
//! icon-and-label rows, restyled as taller square rows inside the
//! mobile sheet.
//!
//! Caller boundary: Vue rendering, the action list, sheet state,
//! and the theme/motion custom properties
//! (`--shape-corner-medium`, `--shape-corner-extra-small`,
//! `--side-nav-hover-color`, `--side-nav-hover-text-color`,
//! `--secondary-text-color`, `--accent-color`, `--motion-fast-*`)
//! stay with the caller. There is no JavaScript unit test for this
//! stylesheet, so the tests below follow its rules. Preserved
//! quirks: the `:active` corner shrink is declared before the
//! mobile-sheet rows so sheet rows keep their square shape, the
//! label is `flex: 1` with `min-inline-size: 0` and wraps anywhere
//! instead of widening the menu, and the check mark takes the
//! accent color while other icons take the secondary text color
//! until hover or focus makes them inherit.

/// Minimum inline size of the actions list.
pub const LIST_MIN_INLINE_PX: f64 = 220.0;
/// Gap between action rows and padding around them, both dropped
/// to zero in the mobile sheet.
pub const CONTENT_GAP_PX: f64 = 2.0;
pub const CONTENT_PADDING_PX: f64 = 4.0;
/// Mobile-sheet list block padding, start then end; the list also
/// becomes `flex: 1 1 auto` with `min-block-size: 0`.
pub const SHEET_LIST_PADDING_BLOCK_START_PX: f64 = 4.0;
pub const SHEET_LIST_PADDING_BLOCK_END_PX: f64 = 12.0;

/// Action row minimum block size, gap, and padding.
pub const ACTION_MIN_BLOCK_PX: f64 = 40.0;
pub const ACTION_GAP_PX: f64 = 12.0;
pub const ACTION_PADDING_BLOCK_PX: f64 = 8.0;
pub const ACTION_PADDING_INLINE_PX: f64 = 12.0;
/// Mobile-sheet action row: taller, wider gap and inline padding,
/// square corners, `font-size: 1rem`.
pub const SHEET_ACTION_MIN_BLOCK_PX: f64 = 56.0;
pub const SHEET_ACTION_GAP_PX: f64 = 16.0;
pub const SHEET_ACTION_PADDING_INLINE_PX: f64 = 24.0;
pub const SHEET_ACTION_RADIUS_PX: f64 = 0.0;
pub const SHEET_ACTION_FONT_SIZE_REM: f64 = 1.0;

/// Action icon inline size (`flex: none`) and font size.
pub const ICON_INLINE_PX: f64 = 18.0;
pub const ICON_FONT_SIZE_PX: f64 = 16.0;

/// Gap between action rows, or zero in the mobile sheet.
pub fn content_gap_px(mobile_sheet: bool) -> f64 {
    if mobile_sheet {
        0.0
    } else {
        CONTENT_GAP_PX
    }
}

/// Padding around the action rows, or zero in the mobile sheet.
pub fn content_padding_px(mobile_sheet: bool) -> f64 {
    if mobile_sheet {
        0.0
    } else {
        CONTENT_PADDING_PX
    }
}

/// Action row minimum block size for the layout.
pub fn action_min_block_px(mobile_sheet: bool) -> f64 {
    if mobile_sheet {
        SHEET_ACTION_MIN_BLOCK_PX
    } else {
        ACTION_MIN_BLOCK_PX
    }
}

/// Action row gap between icon, label, and check.
pub fn action_gap_px(mobile_sheet: bool) -> f64 {
    if mobile_sheet {
        SHEET_ACTION_GAP_PX
    } else {
        ACTION_GAP_PX
    }
}

/// Action row inline padding on each side.
pub fn action_padding_inline_px(mobile_sheet: bool) -> f64 {
    if mobile_sheet {
        SHEET_ACTION_PADDING_INLINE_PX
    } else {
        ACTION_PADDING_INLINE_PX
    }
}

/// The inline size left for the label at a given list width: the
/// list minus content padding, row inline padding, the fixed
/// icon, and one gap. A trailing check mark takes another gap and
/// its own width from the label, which shrinks and wraps anywhere.
pub fn label_inline_px(list_inline_px: f64, mobile_sheet: bool) -> f64 {
    list_inline_px
        - 2.0 * content_padding_px(mobile_sheet)
        - 2.0 * action_padding_inline_px(mobile_sheet)
        - ICON_INLINE_PX
        - action_gap_px(mobile_sheet)
}

/// Total block size of the stacked rows inside the content box:
/// each row at its minimum block size plus the gaps between them.
pub fn rows_block_px(row_count: usize, mobile_sheet: bool) -> f64 {
    if row_count == 0 {
        return 0.0;
    }
    row_count as f64 * action_min_block_px(mobile_sheet)
        + (row_count - 1) as f64 * content_gap_px(mobile_sheet)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sheet_drops_content_gap_and_padding() {
        assert_eq!(content_gap_px(false), 2.0);
        assert_eq!(content_gap_px(true), 0.0);
        assert_eq!(content_padding_px(false), 4.0);
        assert_eq!(content_padding_px(true), 0.0);
    }

    #[test]
    fn sheet_rows_are_taller_and_wider_spaced() {
        assert_eq!(action_min_block_px(false), 40.0);
        assert_eq!(action_min_block_px(true), 56.0);
        assert_eq!(action_gap_px(false), 12.0);
        assert_eq!(action_gap_px(true), 16.0);
        assert_eq!(action_padding_inline_px(false), 12.0);
        assert_eq!(action_padding_inline_px(true), 24.0);
    }

    #[test]
    fn label_takes_what_padding_icon_and_gap_leave() {
        assert_eq!(label_inline_px(LIST_MIN_INLINE_PX, false), 158.0);
        assert_eq!(label_inline_px(360.0, true), 278.0);
    }

    #[test]
    fn rows_stack_with_gaps_only_between_them() {
        assert_eq!(rows_block_px(0, false), 0.0);
        assert_eq!(rows_block_px(1, false), 40.0);
        assert_eq!(rows_block_px(3, false), 124.0);
        assert_eq!(rows_block_px(3, true), 168.0);
    }
}

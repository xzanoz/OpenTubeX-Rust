//! Stylesheet rules of `src/renderer/views/History/History.css`,
//! the watch history page: its card, heading actions, cleanup
//! prompt, and filter grid.
//!
//! Caller boundary: Vue rendering, history data and actions, the
//! route container query context, and theme custom properties
//! stay with the caller. No JavaScript unit test covers this
//! stylesheet, so the tests follow its rules. Preserved quirks:
//! heading action labels swap to compact forms in stages as the
//! route container narrows, the mark-all label vanishes first,
//! and at 220px the actions stop wrapping and scroll sideways.

/// Gap shared by the results, filter card, and filter grid.
pub const CONTROL_GAP_PX: f64 = 20.0;
/// Field label outset, widened in the touch layout.
pub const FIELD_LABEL_OUTSET_PX: f64 = 7.0;
pub const TOUCH_FIELD_LABEL_OUTSET_PX: f64 = 9.0;
/// Card maximum inline size as a share of the dynamic viewport
/// inline size (`92dvi`), and its bottom margin.
pub const CARD_MAX_INLINE_DVI: f64 = 0.92;
pub const CARD_MARGIN_BLOCK_END_PX: f64 = 60.0;
/// Heading action gap, tightened in the narrow container.
pub const HEADING_GAP_PX: f64 = 8.0;
pub const NARROW_HEADING_GAP_PX: f64 = 6.0;
/// Container widths at or below which each heading stage applies.
pub const COMPACT_CONTAINER_MAX_PX: f64 = 800.0;
pub const TIGHT_CONTAINER_MAX_PX: f64 = 480.0;
pub const MARK_ALL_HIDDEN_MAX_PX: f64 = 374.0;
pub const SCROLL_CONTAINER_MAX_PX: f64 = 220.0;
/// Action button inline padding in the compact and tight stages.
pub const COMPACT_BUTTON_PADDING_INLINE_PX: f64 = 12.0;
pub const TIGHT_BUTTON_PADDING_INLINE_PX: f64 = 6.0;
/// Button gap in the tight stage.
pub const TIGHT_BUTTON_GAP_PX: f64 = 4.0;
/// Fallback phone touch target for action and clear buttons.
pub const TOUCH_TARGET_FALLBACK_PX: f64 = 48.0;
/// Cleanup prompt and repair prompt maximum inline sizes, each
/// capped at the container (`min(420px, 100%)`, `min(520px,
/// 100%)`).
pub const CLEANUP_MAX_INLINE_PX: f64 = 420.0;
pub const REPAIR_MAX_INLINE_PX: f64 = 520.0;
/// Margin above the cleanup prompt input.
pub const CLEANUP_INPUT_MARGIN_BLOCK_START_PX: f64 = 20.0;
/// Cleanup warning font size in rem.
pub const CLEANUP_WARNING_FONT_REM: f64 = 0.9;
/// Filter grid column shares above 1000px: two single columns, a
/// double column, then an auto column for the clear button.
pub const FILTER_COLUMN_SHARES: [f64; 3] = [1.0, 1.0, 2.0];
/// Widths at or below which the filter grid drops to two, then
/// one column.
pub const FILTER_TWO_COLUMN_MAX_PX: f64 = 1000.0;
pub const FILTER_ONE_COLUMN_MAX_PX: f64 = 400.0;
/// Width at or below which the touch outset applies, as does any
/// coarse pointer.
pub const TOUCH_MAX_WIDTH_PX: f64 = 680.0;

/// Field label outset: 9px for a coarse pointer or a width of
/// 680px or less, 7px otherwise.
pub fn field_label_outset_px(coarse_pointer: bool, width_px: f64) -> f64 {
    if coarse_pointer || width_px <= TOUCH_MAX_WIDTH_PX {
        TOUCH_FIELD_LABEL_OUTSET_PX
    } else {
        FIELD_LABEL_OUTSET_PX
    }
}

/// Card maximum inline size from the dynamic viewport inline
/// size.
pub fn card_max_inline_px(viewport_inline_px: f64) -> f64 {
    CARD_MAX_INLINE_DVI * viewport_inline_px
}

/// Heading action gap at a route container width.
pub fn heading_gap_px(container_inline_px: f64) -> f64 {
    if container_inline_px <= COMPACT_CONTAINER_MAX_PX {
        NARROW_HEADING_GAP_PX
    } else {
        HEADING_GAP_PX
    }
}

/// Whether the compact action labels replace the full ones.
pub fn compact_labels(container_inline_px: f64) -> bool {
    container_inline_px <= COMPACT_CONTAINER_MAX_PX
}

/// Action button inline padding override, when the compact stage
/// sets one; the tight stage narrows it further.
pub fn action_button_padding_inline_px(container_inline_px: f64) -> Option<f64> {
    if container_inline_px <= TIGHT_CONTAINER_MAX_PX {
        Some(TIGHT_BUTTON_PADDING_INLINE_PX)
    } else if container_inline_px <= COMPACT_CONTAINER_MAX_PX {
        Some(COMPACT_BUTTON_PADDING_INLINE_PX)
    } else {
        None
    }
}

/// Whether the mark-all label is hidden.
pub fn mark_all_label_hidden(container_inline_px: f64) -> bool {
    container_inline_px <= MARK_ALL_HIDDEN_MAX_PX
}

/// Whether heading actions stop wrapping and scroll sideways.
pub fn heading_scrolls(container_inline_px: f64) -> bool {
    container_inline_px <= SCROLL_CONTAINER_MAX_PX
}

/// Cleanup prompt inline size in its container.
pub fn cleanup_inline_px(container_inline_px: f64) -> f64 {
    CLEANUP_MAX_INLINE_PX.min(container_inline_px)
}

/// Repair prompt inline size in its container.
pub fn repair_inline_px(container_inline_px: f64) -> f64 {
    REPAIR_MAX_INLINE_PX.min(container_inline_px)
}

/// Filter grid column count at a viewport width: the full
/// four-column template, two equal columns, or one.
pub fn filter_column_count(width_px: f64) -> u32 {
    if width_px <= FILTER_ONE_COLUMN_MAX_PX {
        1
    } else if width_px <= FILTER_TWO_COLUMN_MAX_PX {
        2
    } else {
        4
    }
}

/// One filter column's inline size above 1000px: the container
/// minus three gaps, split by the 1/1/2 shares and the auto
/// clear-button column.
pub fn filter_column_px(container_inline_px: f64, clear_inline_px: f64, share: f64) -> f64 {
    let flexible = container_inline_px - 3.0 * CONTROL_GAP_PX - clear_inline_px;
    flexible * share / FILTER_COLUMN_SHARES.iter().sum::<f64>()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn outset_widens_for_touch_or_narrow_width() {
        assert_eq!(field_label_outset_px(false, 1200.0), 7.0);
        assert_eq!(field_label_outset_px(true, 1200.0), 9.0);
        assert_eq!(field_label_outset_px(false, 680.0), 9.0);
        assert_eq!(field_label_outset_px(false, 681.0), 7.0);
        assert_eq!(card_max_inline_px(1000.0), 920.0);
    }

    #[test]
    fn heading_stages_tighten_as_the_container_narrows() {
        assert_eq!(heading_gap_px(801.0), 8.0);
        assert_eq!(heading_gap_px(800.0), 6.0);
        assert!(!compact_labels(801.0));
        assert!(compact_labels(800.0));
        assert_eq!(action_button_padding_inline_px(801.0), None);
        assert_eq!(action_button_padding_inline_px(800.0), Some(12.0));
        assert_eq!(action_button_padding_inline_px(481.0), Some(12.0));
        assert_eq!(action_button_padding_inline_px(480.0), Some(6.0));
        assert!(!mark_all_label_hidden(375.0));
        assert!(mark_all_label_hidden(374.0));
        assert!(!heading_scrolls(221.0));
        assert!(heading_scrolls(220.0));
    }

    #[test]
    fn prompts_cap_at_their_container() {
        assert_eq!(cleanup_inline_px(800.0), 420.0);
        assert_eq!(cleanup_inline_px(300.0), 300.0);
        assert_eq!(repair_inline_px(800.0), 520.0);
        assert_eq!(repair_inline_px(300.0), 300.0);
    }

    #[test]
    fn filter_grid_drops_columns_in_stages() {
        assert_eq!(filter_column_count(1200.0), 4);
        assert_eq!(filter_column_count(1000.0), 2);
        assert_eq!(filter_column_count(401.0), 2);
        assert_eq!(filter_column_count(400.0), 1);
        assert_eq!(filter_column_px(860.0, 100.0, 1.0), 175.0);
        assert_eq!(filter_column_px(860.0, 100.0, 2.0), 350.0);
    }
}

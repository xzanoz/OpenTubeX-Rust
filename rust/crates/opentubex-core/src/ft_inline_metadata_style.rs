//! The stylesheet layout of `FtInlineMetadata.css`
//! (`src/renderer/components/FtInlineMetadata/FtInlineMetadata.css`),
//! the wrapping inline metadata row with dot separators.
//!
//! Caller boundary: Vue rendering, the metadata items and icons,
//! font metrics behind `em`/`lh`, and clipping of a wrapped item's
//! separator stay with the caller. There is no JavaScript unit
//! test for this stylesheet, so the tests below follow its rules.
//! Preserved quirks: the separator is a `::before` on every item
//! except the first (not `* + *`, which made Chromium restyle all
//! siblings on removal), it sits half a line-height down shifted
//! up by half its own height, and the `iconLabels` variant widens
//! the column gap and removes the separators entirely.

/// Row gap between wrapped lines, `gap: 4px 0.75em`.
pub const ROW_GAP_PX: f64 = 4.0;
/// Column gap in `em`.
pub const COLUMN_GAP_EM: f64 = 0.75;
/// Column gap of the `iconLabels` variant, in `em`.
pub const ICON_LABELS_COLUMN_GAP_EM: f64 = 1.0;
/// Separator dot size, `0.25em` square with `border-radius: 50%`.
pub const SEPARATOR_SIZE_EM: f64 = 0.25;
/// Separator offset from the item's inline start, in `em`: it
/// lands inside the column gap, left of the item.
pub const SEPARATOR_INSET_INLINE_START_EM: f64 = -0.5;
/// Separator block offset before the `translateY(-50%)`, in `lh`.
pub const SEPARATOR_INSET_BLOCK_START_LH: f64 = 0.5;
/// Stat icon spacing and dimming.
pub const STAT_ICON_MARGIN_INLINE_END_EM: f64 = 0.4;
pub const STAT_ICON_OPACITY: f64 = 0.8;

/// The column gap in px for a font size: wider with icon labels.
pub fn column_gap_px(font_size_px: f64, icon_labels: bool) -> f64 {
    let em = if icon_labels {
        ICON_LABELS_COLUMN_GAP_EM
    } else {
        COLUMN_GAP_EM
    };
    em * font_size_px
}

/// Whether an item carries a separator dot: every item except the
/// first, and none at all with icon labels.
pub fn has_separator(index: usize, icon_labels: bool) -> bool {
    index > 0 && !icon_labels
}

/// The separator dot's inline start relative to its item, in px.
pub fn separator_inline_start_px(font_size_px: f64) -> f64 {
    SEPARATOR_INSET_INLINE_START_EM * font_size_px
}

/// The separator dot's block center relative to its item, in px:
/// half a line-height down (the `-50%` shift centers the dot on
/// that point).
pub fn separator_block_center_px(line_height_px: f64) -> f64 {
    SEPARATOR_INSET_BLOCK_START_LH * line_height_px
}

/// The gap between a stat icon and its label, in px.
pub fn stat_icon_gap_px(font_size_px: f64) -> f64 {
    STAT_ICON_MARGIN_INLINE_END_EM * font_size_px
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gaps_widen_with_icon_labels() {
        assert_eq!(ROW_GAP_PX, 4.0);
        assert_eq!(column_gap_px(16.0, false), 12.0);
        assert_eq!(column_gap_px(16.0, true), 16.0);
    }

    #[test]
    fn separators_skip_the_first_item_and_icon_labels() {
        assert!(!has_separator(0, false));
        assert!(has_separator(1, false));
        assert!(has_separator(5, false));
        assert!(!has_separator(1, true));
    }

    #[test]
    fn separator_sits_in_the_gap_at_half_line_height() {
        assert_eq!(SEPARATOR_SIZE_EM, 0.25);
        assert_eq!(separator_inline_start_px(16.0), -8.0);
        assert_eq!(separator_block_center_px(20.0), 10.0);
    }

    #[test]
    fn stat_icon_is_spaced_and_dimmed() {
        assert_eq!(stat_icon_gap_px(10.0), 4.0);
        assert_eq!(STAT_ICON_OPACITY, 0.8);
    }
}

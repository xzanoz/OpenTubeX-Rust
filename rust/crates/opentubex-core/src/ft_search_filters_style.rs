//! The stylesheet geometry of `FtSearchFilters.css`
//! (`src/renderer/components/FtSearchFilters/FtSearchFilters.css`),
//! the search filter prompt: its centered heading, the stacked
//! filter groups, and the card's width on large windows.
//!
//! Caller boundary: Vue rendering, the prompt card itself, and the
//! filter state stay with the caller. There is no JavaScript unit
//! test for this stylesheet, so the tests below follow its rules.
//! Preserved quirk: the wide-card rule needs both dimensions over
//! 600px, strictly, so a wide but short window (or a tall narrow one)
//! keeps the prompt's full width, as phone layouts do.

/// Block margin above the centered heading: `margin-block-start:
/// 10px`. The heading's text is centered and unselectable.
pub const CENTER_MARGIN_BLOCK_START_PX: f64 = 10.0;

/// Gap between filter groups in the column.
pub const FILTER_GROUPS_GAP_PX: f64 = 20.0;
/// The groups' block padding, start and end: `padding-block: 4px
/// 12px`.
pub const FILTER_GROUPS_PADDING_BLOCK_START_PX: f64 = 4.0;
pub const FILTER_GROUPS_PADDING_BLOCK_END_PX: f64 = 12.0;

/// Both window dimensions must exceed this for the wide-card rule:
/// `@media (width > 600px) and (height > 600px)`.
pub const WIDE_CARD_MIN_WINDOW_PX: f64 = 600.0;
/// The wide card's maximum inline size: `min(70%, 720px)`, wide
/// enough for the content types on one row while the longer feature
/// set wraps instead of stretching across a wide window.
pub const WIDE_CARD_MAX_INLINE_PERCENT: f64 = 70.0;
pub const WIDE_CARD_MAX_INLINE_PX: f64 = 720.0;

/// The filter groups' total block size: the groups stacked with the
/// 20px gap between them, inside the block padding. No groups means
/// just the padding, and a single group has no gap.
pub fn filter_groups_block_px(group_block_sizes_px: &[f64]) -> f64 {
    let gaps = group_block_sizes_px.len().saturating_sub(1) as f64 * FILTER_GROUPS_GAP_PX;
    FILTER_GROUPS_PADDING_BLOCK_START_PX
        + group_block_sizes_px.iter().sum::<f64>()
        + gaps
        + FILTER_GROUPS_PADDING_BLOCK_END_PX
}

/// Whether the wide-card rule applies at a window size. Both
/// comparisons are strict: exactly 600px in either dimension keeps
/// the prompt's full width.
pub fn wide_card_applies(window_inline_px: f64, window_block_px: f64) -> bool {
    window_inline_px > WIDE_CARD_MIN_WINDOW_PX && window_block_px > WIDE_CARD_MIN_WINDOW_PX
}

/// The card's maximum inline size at a window size, or `None` where
/// the wide-card rule does not apply and the prompt keeps its full
/// width.
pub fn card_max_inline_px(window_inline_px: f64, window_block_px: f64) -> Option<f64> {
    wide_card_applies(window_inline_px, window_block_px).then(|| {
        (window_inline_px * WIDE_CARD_MAX_INLINE_PERCENT / 100.0).min(WIDE_CARD_MAX_INLINE_PX)
    })
}

/// The card's inline offset where the wide-card rule applies:
/// `margin-inline: auto` with `inset-inline: 0` centers it, splitting
/// the leftover inline size evenly. `None` where the rule does not
/// apply.
pub fn card_inline_offset_px(window_inline_px: f64, window_block_px: f64) -> Option<f64> {
    card_max_inline_px(window_inline_px, window_block_px)
        .map(|max_inline| (window_inline_px - max_inline) / 2.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups_stack_with_gaps_inside_the_padding() {
        assert_eq!(filter_groups_block_px(&[]), 16.0);
        assert_eq!(filter_groups_block_px(&[40.0]), 56.0);
        assert_eq!(filter_groups_block_px(&[40.0, 60.0, 20.0]), 176.0);
    }

    #[test]
    fn wide_card_needs_both_dimensions_strictly_over_600() {
        assert!(wide_card_applies(601.0, 601.0));
        assert!(wide_card_applies(1920.0, 1080.0));
        assert!(!wide_card_applies(600.0, 1080.0));
        assert!(!wide_card_applies(1920.0, 600.0));
        assert!(!wide_card_applies(390.0, 844.0));
    }

    #[test]
    fn wide_card_caps_at_seventy_percent_or_720() {
        assert_eq!(card_max_inline_px(800.0, 800.0), Some(560.0));
        assert_eq!(card_max_inline_px(1920.0, 1080.0), Some(720.0));
        // The two caps meet where 70% of the window is 720px.
        assert_eq!(card_max_inline_px(720.0 / 0.7, 800.0), Some(720.0));
        assert_eq!(card_max_inline_px(390.0, 844.0), None);
    }

    #[test]
    fn wide_card_centers_in_the_window() {
        assert_eq!(card_inline_offset_px(800.0, 800.0), Some(120.0));
        assert_eq!(card_inline_offset_px(1920.0, 1080.0), Some(600.0));
        assert_eq!(card_inline_offset_px(800.0, 600.0), None);
    }

    #[test]
    fn heading_margin_is_ten_pixels() {
        assert_eq!(CENTER_MARGIN_BLOCK_START_PX, 10.0);
    }
}

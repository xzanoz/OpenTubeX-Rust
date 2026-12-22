//! The stylesheet geometry of `SharedYoutubeLinkPrompt.css`
//! (`src/renderer/components/SharedYoutubeLinkPrompt/SharedYoutubeLinkPrompt.css`):
//! the fixed-layout prompt card for a shared YouTube link, its
//! centered URL line, and the stacked action buttons.
//!
//! Caller boundary: Vue rendering, the global `.promptCard` rules
//! this sheet overrides, and the button components stay with the
//! caller. There is no JavaScript unit test for this stylesheet, so
//! the tests below follow its rules. Preserved quirks: the card's
//! block size is `auto` (content-sized) while its inline size caps
//! at 360px, and the buttons allow their labels to wrap
//! (`white-space: normal`) instead of truncating.

/// The card's maximum inline size: `inline-size: min(360px, 100%)`.
pub const CARD_MAX_INLINE_PX: f64 = 360.0;
/// The URL line's block margins: `margin-block: 0 16px`.
pub const URL_MARGIN_BLOCK_START_PX: f64 = 0.0;
pub const URL_MARGIN_BLOCK_END_PX: f64 = 16.0;
/// Gap between the stacked action buttons.
pub const ACTIONS_GAP_PX: f64 = 8.0;
/// Each action button's (and the cancel button's) minimum block size.
pub const BUTTON_MIN_BLOCK_PX: f64 = 48.0;

/// The card's inline size inside a container: `min(360px, 100%)`.
pub fn card_inline_px(container_inline_px: f64) -> f64 {
    CARD_MAX_INLINE_PX.min(container_inline_px)
}

/// One side's inline margin: `margin-inline: auto` splits whatever
/// the capped card leaves over, and is zero when the card fills the
/// container.
pub fn card_margin_inline_px(container_inline_px: f64) -> f64 {
    (container_inline_px - card_inline_px(container_inline_px)) / 2.0
}

/// A button's inline size: `inline-size: 100%` of the actions column,
/// which spans the card's content box.
pub fn button_inline_px(card_content_inline_px: f64) -> f64 {
    card_content_inline_px
}

/// The actions column's minimum block size for `button_count`
/// buttons: each at least 48px, with an 8px gap between neighbours
/// and no gap (or height) when there are no buttons. Buttons taller
/// than the minimum (wrapped labels) grow it beyond this.
pub fn actions_min_block_px(button_count: usize) -> f64 {
    if button_count == 0 {
        0.0
    } else {
        button_count as f64 * BUTTON_MIN_BLOCK_PX + (button_count - 1) as f64 * ACTIONS_GAP_PX
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn card_caps_at_360px_and_centers() {
        assert_eq!(card_inline_px(800.0), 360.0);
        assert_eq!(card_margin_inline_px(800.0), 220.0);
        assert_eq!(card_inline_px(360.0), 360.0);
        assert_eq!(card_margin_inline_px(360.0), 0.0);
    }

    #[test]
    fn narrow_container_card_fills_it_with_no_margin() {
        assert_eq!(card_inline_px(320.0), 320.0);
        assert_eq!(card_margin_inline_px(320.0), 0.0);
        assert_eq!(card_inline_px(0.0), 0.0);
    }

    #[test]
    fn buttons_span_the_column() {
        assert_eq!(button_inline_px(360.0), 360.0);
        assert_eq!(button_inline_px(320.0), 320.0);
    }

    #[test]
    fn actions_stack_with_gaps_between_only() {
        assert_eq!(actions_min_block_px(0), 0.0);
        assert_eq!(actions_min_block_px(1), 48.0);
        assert_eq!(actions_min_block_px(2), 104.0);
        assert_eq!(actions_min_block_px(3), 160.0);
    }

    #[test]
    fn url_keeps_space_below_only() {
        assert_eq!(URL_MARGIN_BLOCK_START_PX, 0.0);
        assert_eq!(URL_MARGIN_BLOCK_END_PX, 16.0);
    }
}

//! The stylesheet geometry of `ExportTypePrompt.css`
//! (`src/renderer/components/ExportTypePrompt/ExportTypePrompt.css`):
//! the export-type prompt card, its column of option buttons, and
//! the close button.
//!
//! Caller boundary: Vue rendering, the prompt's open/close
//! behavior, and the base prompt-card styles the `:global(...)`
//! selector reaches into stay with the caller. There is no
//! JavaScript unit test for this stylesheet, so the tests below
//! follow its rules. Preserved quirks: the card is capped at
//! `min(360px, 100%)` with `block-size: auto` and centered by
//! `margin-inline: auto`, and the buttons allow their labels to
//! wrap (`white-space: normal`) instead of truncating, growing
//! past their 48px minimum block size when they do.

/// Widest the prompt card gets: the `360px` arm of
/// `inline-size: min(360px, 100%)`.
pub const CARD_MAX_INLINE_PX: f64 = 360.0;
/// Gap between the option buttons in `.exportTypeOptions`.
pub const OPTIONS_GAP_PX: f64 = 8.0;
/// Minimum block size of each option button and the close button.
pub const BUTTON_MIN_BLOCK_PX: f64 = 48.0;
/// Margin of each option button and the close button, every side.
pub const BUTTON_MARGIN_PX: f64 = 0.0;
/// `white-space` of the option buttons and the close button.
pub const BUTTON_WHITE_SPACE: &str = "normal";

/// The card's inline size inside a container: `min(360px, 100%)`,
/// clamped at zero for a degenerate container.
pub fn card_inline_px(container_inline_px: f64) -> f64 {
    CARD_MAX_INLINE_PX.min(container_inline_px).max(0.0)
}

/// The card's inline margin on each side: `margin-inline: auto`
/// splits whatever inline space the card does not take, centering
/// it; a container at or below the cap leaves no margin.
pub fn card_margin_inline_px(container_inline_px: f64) -> f64 {
    ((container_inline_px - card_inline_px(container_inline_px)) / 2.0).max(0.0)
}

/// A button's inline size: `inline-size: 100%` of the options
/// column (or of the card, for the close button).
pub fn button_inline_px(column_inline_px: f64) -> f64 {
    column_inline_px.max(0.0)
}

/// A button's block size for a measured content height: the
/// content, but never below the 48px minimum. A wrapped label
/// makes the content taller and the button grows with it.
pub fn button_block_px(content_block_px: f64) -> f64 {
    content_block_px.max(BUTTON_MIN_BLOCK_PX)
}

/// The options column's minimum block size for `count` buttons:
/// each at its 48px minimum, with an 8px gap between consecutive
/// buttons and no gap around the ends. Zero buttons, zero size.
pub fn options_min_block_px(count: usize) -> f64 {
    if count == 0 {
        return 0.0;
    }
    count as f64 * BUTTON_MIN_BLOCK_PX + (count - 1) as f64 * OPTIONS_GAP_PX
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn card_caps_at_360px_and_fills_narrower_containers() {
        assert_eq!(card_inline_px(800.0), 360.0);
        assert_eq!(card_inline_px(360.0), 360.0);
        assert_eq!(card_inline_px(320.0), 320.0);
        assert_eq!(card_inline_px(0.0), 0.0);
        assert_eq!(card_inline_px(-10.0), 0.0);
    }

    #[test]
    fn auto_margins_center_the_card() {
        assert_eq!(card_margin_inline_px(800.0), 220.0);
        assert_eq!(card_margin_inline_px(460.0), 50.0);
        assert_eq!(card_margin_inline_px(360.0), 0.0);
        assert_eq!(card_margin_inline_px(320.0), 0.0);
    }

    #[test]
    fn buttons_fill_the_column_and_keep_their_minimum_height() {
        assert_eq!(button_inline_px(328.0), 328.0);
        assert_eq!(button_inline_px(-1.0), 0.0);
        assert_eq!(button_block_px(20.0), 48.0);
        assert_eq!(button_block_px(48.0), 48.0);
        // A wrapped two-line label grows the button past the minimum.
        assert_eq!(button_block_px(64.0), 64.0);
        assert_eq!(BUTTON_MARGIN_PX, 0.0);
        assert_eq!(BUTTON_WHITE_SPACE, "normal");
    }

    #[test]
    fn options_column_stacks_buttons_with_gaps_between() {
        assert_eq!(options_min_block_px(0), 0.0);
        assert_eq!(options_min_block_px(1), 48.0);
        assert_eq!(options_min_block_px(2), 104.0);
        assert_eq!(options_min_block_px(4), 216.0);
    }
}

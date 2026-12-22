//! The stylesheet geometry of `PasswordDialog.css`
//! (`src/renderer/components/PasswordDialog/PasswordDialog.css`):
//! the unlock dialog's card, heading, password input with its
//! invalid outline, error line, and centered unlock button.
//!
//! Caller boundary: Vue rendering, password validation state, and
//! the `--red-500` theme color stay with the caller. There is no
//! JavaScript unit test for this stylesheet, so the tests below
//! follow its rules. Preserved quirks: the card is border-box at
//! `inline-size: min(100%, 420px)` with a uniform 28px padding, and
//! the invalid outline sits 3px clear of the input, so it reaches
//! 5px beyond the input's edge on each side.

/// The card's maximum inline size: `inline-size: min(100%, 420px)`.
pub const CARD_MAX_INLINE_PX: f64 = 420.0;
/// The card's uniform padding on every side.
pub const CARD_PADDING_PX: f64 = 28.0;
/// The heading's font weight.
pub const HEADING_FONT_WEIGHT: u32 = 700;
/// The heading's letter spacing, in em (`letter-spacing: -0.01em`).
pub const HEADING_LETTER_SPACING_EM: f64 = -0.01;
/// The invalid input outline's width and its offset from the input.
pub const INVALID_OUTLINE_WIDTH_PX: f64 = 2.0;
pub const INVALID_OUTLINE_OFFSET_PX: f64 = 3.0;
/// The error line's block margins: `margin-block: 8px 0`.
pub const ERROR_MARGIN_BLOCK_START_PX: f64 = 8.0;
pub const ERROR_MARGIN_BLOCK_END_PX: f64 = 0.0;
/// The error line's font size, in rem.
pub const ERROR_FONT_SIZE_REM: f64 = 0.9;
/// The unlock button's block margins: `margin-block: 18px 0`.
pub const UNLOCK_MARGIN_BLOCK_START_PX: f64 = 18.0;
pub const UNLOCK_MARGIN_BLOCK_END_PX: f64 = 0.0;

/// The card's inline size inside a container: `min(100%, 420px)`.
pub fn card_inline_px(container_inline_px: f64) -> f64 {
    CARD_MAX_INLINE_PX.min(container_inline_px)
}

/// The card's content inline size: border-box, so both inline
/// paddings come off the card width. The password input spans this
/// (`inline-size: 100%`).
pub fn card_content_inline_px(container_inline_px: f64) -> f64 {
    card_inline_px(container_inline_px) - 2.0 * CARD_PADDING_PX
}

/// The heading's letter spacing in px at a given font size.
pub fn heading_letter_spacing_px(font_size_px: f64) -> f64 {
    HEADING_LETTER_SPACING_EM * font_size_px
}

/// How far the invalid outline reaches beyond one edge of the input:
/// its offset plus its width.
pub fn invalid_outline_reach_px() -> f64 {
    INVALID_OUTLINE_OFFSET_PX + INVALID_OUTLINE_WIDTH_PX
}

/// The error line's font size in px at a given root font size.
pub fn error_font_size_px(root_font_size_px: f64) -> f64 {
    ERROR_FONT_SIZE_REM * root_font_size_px
}

/// One side's inline margin for the unlock button:
/// `justify-self: center` with `margin-inline: auto` splits the
/// content width the button leaves over.
pub fn unlock_margin_inline_px(container_inline_px: f64, button_inline_px: f64) -> f64 {
    (card_content_inline_px(container_inline_px) - button_inline_px) / 2.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn card_caps_at_420px() {
        assert_eq!(card_inline_px(800.0), 420.0);
        assert_eq!(card_inline_px(420.0), 420.0);
        assert_eq!(card_inline_px(360.0), 360.0);
    }

    #[test]
    fn content_loses_both_card_paddings() {
        assert_eq!(card_content_inline_px(800.0), 364.0);
        assert_eq!(card_content_inline_px(360.0), 304.0);
    }

    #[test]
    fn heading_spacing_scales_with_font_size() {
        assert_eq!(heading_letter_spacing_px(20.0), -0.2);
        assert_eq!(heading_letter_spacing_px(0.0), 0.0);
        assert_eq!(HEADING_FONT_WEIGHT, 700);
    }

    #[test]
    fn invalid_outline_reaches_past_the_input_edge() {
        assert_eq!(invalid_outline_reach_px(), 5.0);
    }

    #[test]
    fn error_line_sits_below_the_input() {
        assert_eq!(ERROR_MARGIN_BLOCK_START_PX, 8.0);
        assert_eq!(ERROR_MARGIN_BLOCK_END_PX, 0.0);
        assert_eq!(error_font_size_px(16.0), 14.4);
    }

    #[test]
    fn unlock_button_centers_in_the_content() {
        assert_eq!(unlock_margin_inline_px(800.0, 164.0), 100.0);
        assert_eq!(unlock_margin_inline_px(360.0, 104.0), 100.0);
        assert_eq!(UNLOCK_MARGIN_BLOCK_START_PX, 18.0);
        assert_eq!(UNLOCK_MARGIN_BLOCK_END_PX, 0.0);
    }
}

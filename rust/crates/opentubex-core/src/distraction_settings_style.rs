//! The stylesheet geometry of `DistractionSettings.css`
//! (`src/renderer/components/Settings/Focus/DistractionSettings.css`):
//! the flex boxes holding explanatory text in the focus settings.
//!
//! Caller boundary: Vue rendering, the distraction settings, the
//! text itself, and the flex layout inside the box stay with the
//! caller, which also supplies the font size the `em` margins
//! resolve against. There is no JavaScript unit test for this
//! stylesheet, so the tests below follow its single rule.
//! Preserved quirk: the margins are in `em`, not `px` or `rem`, so
//! they scale with the box's own font size, and the block-end
//! margin is the larger of the two.

/// Block-start margin of the text box, in em:
/// `margin-block: 0.75em 2em`.
pub const CONTAINING_TEXT_MARGIN_BLOCK_START_EM: f64 = 0.75;
/// Block-end margin of the text box, in em.
pub const CONTAINING_TEXT_MARGIN_BLOCK_END_EM: f64 = 2.0;

/// The box's block margins in px at a given font size, as
/// `(block_start, block_end)`.
pub fn containing_text_margins_px(font_size_px: f64) -> (f64, f64) {
    (
        CONTAINING_TEXT_MARGIN_BLOCK_START_EM * font_size_px,
        CONTAINING_TEXT_MARGIN_BLOCK_END_EM * font_size_px,
    )
}

/// The block space the box occupies including both margins.
pub fn containing_text_block_extent_px(content_block_px: f64, font_size_px: f64) -> f64 {
    let (start, end) = containing_text_margins_px(font_size_px);
    start + content_block_px + end
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn margins_scale_with_the_font_size() {
        assert_eq!(containing_text_margins_px(16.0), (12.0, 32.0));
        assert_eq!(containing_text_margins_px(20.0), (15.0, 40.0));
        assert_eq!(containing_text_margins_px(0.0), (0.0, 0.0));
    }

    #[test]
    fn extent_adds_both_margins_to_the_content() {
        assert_eq!(containing_text_block_extent_px(24.0, 16.0), 68.0);
        assert_eq!(containing_text_block_extent_px(0.0, 16.0), 44.0);
    }
}

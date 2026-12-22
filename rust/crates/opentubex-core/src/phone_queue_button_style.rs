//! The stylesheet geometry of `PhoneQueueButton.css`
//! (`src/renderer/components/PhoneQueueButton/PhoneQueueButton.css`),
//! the full-width queue button on phone layouts: its label column and
//! the one-line preview under it.
//!
//! Caller boundary: rendering, the queue data, the surface styles
//! (`phonePanelCard.css`), the page's card margins, and the theme
//! custom properties (`--phone-touch-target`,
//! `--secondary-text-color`) stay with the caller. There is no
//! JavaScript unit test for this stylesheet, so the tests below
//! follow its rules. Preserved quirk: the button is border-box at
//! `inline-size: 100%` with no border, so its padding comes off the
//! card's width rather than adding to it.

/// Gap between the button's children.
pub const BUTTON_GAP_PX: f64 = 12.0;
/// Button padding, block and inline.
pub const BUTTON_PADDING_BLOCK_PX: f64 = 12.0;
pub const BUTTON_PADDING_INLINE_PX: f64 = 16.0;
/// Minimum block size fallback when `--phone-touch-target` is unset:
/// `min-block-size: var(--phone-touch-target, 48px)`.
pub const TOUCH_TARGET_FALLBACK_PX: f64 = 48.0;

/// Block margin above the preview line under the label.
pub const PREVIEW_MARGIN_BLOCK_START_PX: f64 = 4.0;
/// Preview font size relative to the button's: `font-size: 0.875em`.
/// The preview is a single line that ellipsizes when it overflows.
pub const PREVIEW_FONT_SIZE_EM: f64 = 0.875;

/// The button's content inline size at a card width: border-box at
/// full width with no border, so both inline paddings come off.
pub fn button_content_inline_px(card_inline_px: f64) -> f64 {
    card_inline_px - 2.0 * BUTTON_PADDING_INLINE_PX
}

/// The inline size left for the label column beside the button's
/// other children (an icon, a chevron): the content minus those
/// children and one gap per child. The label is `flex: 1` with
/// `min-inline-size: 0`, so it shrinks below its text and the preview
/// ellipsizes instead of pushing the other children out.
pub fn label_inline_px(card_inline_px: f64, sibling_inline_sizes_px: &[f64]) -> f64 {
    button_content_inline_px(card_inline_px)
        - sibling_inline_sizes_px.iter().sum::<f64>()
        - sibling_inline_sizes_px.len() as f64 * BUTTON_GAP_PX
}

/// The button's minimum block size: `--phone-touch-target` when the
/// theme sets it, the 48px fallback otherwise.
pub fn button_min_block_px(phone_touch_target_px: Option<f64>) -> f64 {
    phone_touch_target_px.unwrap_or(TOUCH_TARGET_FALLBACK_PX)
}

/// The button's block size for a content height: the content plus
/// both block paddings, but never below the touch target minimum.
pub fn button_block_px(content_block_px: f64, phone_touch_target_px: Option<f64>) -> f64 {
    (content_block_px + 2.0 * BUTTON_PADDING_BLOCK_PX)
        .max(button_min_block_px(phone_touch_target_px))
}

/// The preview's font size at the button's font size.
pub fn preview_font_size_px(button_font_size_px: f64) -> f64 {
    button_font_size_px * PREVIEW_FONT_SIZE_EM
}

/// The label column's block size: the label line, then the preview's
/// 4px start margin and its line. Without a preview, just the label.
pub fn label_block_px(label_line_px: f64, preview_line_px: Option<f64>) -> f64 {
    label_line_px + preview_line_px.map_or(0.0, |line| PREVIEW_MARGIN_BLOCK_START_PX + line)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn content_loses_both_inline_paddings() {
        assert_eq!(button_content_inline_px(390.0), 358.0);
        assert_eq!(button_content_inline_px(320.0), 288.0);
    }

    #[test]
    fn label_takes_what_siblings_and_gaps_leave() {
        assert_eq!(label_inline_px(390.0, &[]), 358.0);
        assert_eq!(label_inline_px(390.0, &[24.0]), 322.0);
        assert_eq!(label_inline_px(390.0, &[24.0, 20.0]), 290.0);
    }

    #[test]
    fn touch_target_falls_back_to_48() {
        assert_eq!(button_min_block_px(None), 48.0);
        assert_eq!(button_min_block_px(Some(56.0)), 56.0);
    }

    #[test]
    fn block_size_is_padding_or_the_touch_target() {
        // Short content still gets the full touch target.
        assert_eq!(button_block_px(20.0, None), 48.0);
        assert_eq!(button_block_px(20.0, Some(56.0)), 56.0);
        // Taller content grows past it.
        assert_eq!(button_block_px(44.0, None), 68.0);
        assert_eq!(button_block_px(24.0, None), 48.0);
    }

    #[test]
    fn preview_is_smaller_and_offset_from_the_label() {
        assert_eq!(preview_font_size_px(16.0), 14.0);
        assert_eq!(label_block_px(20.0, Some(18.0)), 42.0);
        assert_eq!(label_block_px(20.0, None), 20.0);
    }
}

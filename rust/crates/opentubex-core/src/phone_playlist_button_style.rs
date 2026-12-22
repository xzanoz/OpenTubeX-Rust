//! The stylesheet geometry of `PhonePlaylistButton.css`
//! (`src/renderer/components/PhonePlaylistButton/PhonePlaylistButton.css`):
//! the full-width playlist row button on phone layouts and its
//! flexible label.
//!
//! Caller boundary: Vue rendering, the surface styling from
//! `phonePanelCard.css`, the page card rules that add the margins,
//! and the `--phone-touch-target` theme token stay with the caller.
//! There is no JavaScript unit test for this stylesheet, so the
//! tests below follow its rules. Preserved quirks: the button is
//! border-box at `inline-size: 100%` with no border, inherits the
//! font, and aligns text to the start; the label is `flex: 1` with
//! `min-inline-size: 0`, so it shrinks below its content instead of
//! pushing its sibling out.

/// Gap between the button's label and its sibling content.
pub const GAP_PX: f64 = 12.0;
/// Button padding, block and inline.
pub const PADDING_BLOCK_PX: f64 = 12.0;
pub const PADDING_INLINE_PX: f64 = 16.0;
/// Minimum block size fallback when `--phone-touch-target` is unset:
/// `var(--phone-touch-target, 48px)`.
pub const MIN_BLOCK_FALLBACK_PX: f64 = 48.0;

/// The button's minimum block size: `--phone-touch-target` when the
/// theme sets it, the 48px fallback otherwise.
pub fn min_block_px(phone_touch_target_px: Option<f64>) -> f64 {
    phone_touch_target_px.unwrap_or(MIN_BLOCK_FALLBACK_PX)
}

/// The button's content inline size at a given button width:
/// border-box with no border, so both inline paddings come off.
pub fn content_inline_px(button_inline_px: f64) -> f64 {
    button_inline_px - 2.0 * PADDING_INLINE_PX
}

/// The inline size left for the label beside one sibling (icon or
/// count): the content minus the sibling and the gap between them.
/// The label's `min-inline-size: 0` lets this go below its content.
pub fn label_inline_px(button_inline_px: f64, sibling_inline_px: f64) -> f64 {
    content_inline_px(button_inline_px) - sibling_inline_px - GAP_PX
}

/// The button's block size for a given content height: the content
/// plus both block paddings, but never below the touch target.
pub fn block_px(content_block_px: f64, phone_touch_target_px: Option<f64>) -> f64 {
    (content_block_px + 2.0 * PADDING_BLOCK_PX).max(min_block_px(phone_touch_target_px))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn min_block_falls_back_without_the_theme_token() {
        assert_eq!(min_block_px(None), 48.0);
        assert_eq!(min_block_px(Some(56.0)), 56.0);
        assert_eq!(min_block_px(Some(40.0)), 40.0);
    }

    #[test]
    fn content_loses_both_inline_paddings() {
        assert_eq!(content_inline_px(360.0), 328.0);
        assert_eq!(content_inline_px(320.0), 288.0);
    }

    #[test]
    fn label_takes_what_sibling_and_gap_leave() {
        assert_eq!(label_inline_px(360.0, 24.0), 292.0);
        assert_eq!(label_inline_px(320.0, 24.0), 252.0);
    }

    #[test]
    fn short_content_still_meets_the_touch_target() {
        assert_eq!(block_px(20.0, None), 48.0);
        assert_eq!(block_px(20.0, Some(56.0)), 56.0);
    }

    #[test]
    fn tall_content_grows_past_the_minimum() {
        assert_eq!(block_px(40.0, None), 64.0);
        assert_eq!(block_px(24.0, None), 48.0);
    }
}

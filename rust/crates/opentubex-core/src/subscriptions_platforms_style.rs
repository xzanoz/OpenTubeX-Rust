//! The stylesheet geometry of `SubscriptionsPlatforms.css`
//! (`src/renderer/components/SubscriptionsPlatforms/SubscriptionsPlatforms.css`),
//! a media section of the subscriptions page and its error banner.
//!
//! Caller boundary: Vue rendering, the section content, and the
//! theme tokens (`--destructive-color`, `--card-bg-color`,
//! `--primary-text-color`, `--shape-corner-medium`) stay with the
//! caller. There is no JavaScript unit test for this stylesheet,
//! so the tests below follow its rules. Preserved quirks: the
//! banner's inline padding is asymmetric (14px start, 4px end) so
//! its text lines up with the items below, its block-end margin
//! comes from `--subscriptions-error-banner-margin-block-end`
//! with a 0 fallback, and the heading's letter spacing is
//! -0.01em with no block-start margin of its own.

/// Block-start margin of a media section.
pub const SECTION_MARGIN_BLOCK_START_PX: f64 = 8.0;
/// Heading letter spacing, in em.
pub const HEADING_LETTER_SPACING_EM: f64 = -0.01;

/// Gap between the banner icon and its text.
pub const BANNER_GAP_PX: f64 = 12.0;
/// Banner block-start margin, matching the padding above the
/// content of the items below.
pub const BANNER_MARGIN_BLOCK_START_PX: f64 = 6.0;
/// Banner block padding on each side.
pub const BANNER_PADDING_BLOCK_PX: f64 = 4.0;
/// Banner inline padding, start and end.
pub const BANNER_PADDING_INLINE_START_PX: f64 = 14.0;
pub const BANNER_PADDING_INLINE_END_PX: f64 = 4.0;
/// Banner border width on all sides.
pub const BANNER_BORDER_PX: f64 = 1.0;
/// Share of `--destructive-color` in the banner border's
/// `color-mix`, the rest transparent.
pub const BANNER_BORDER_COLOR_MIX_RATIO: f64 = 0.35;
/// Share of `--destructive-color` in the banner background's
/// `color-mix`, the rest `--card-bg-color`.
pub const BANNER_BACKGROUND_COLOR_MIX_RATIO: f64 = 0.10;

/// Banner text block padding on each side; the text is `flex: 1`
/// with no margin and wraps anywhere.
pub const BANNER_TEXT_PADDING_BLOCK_PX: f64 = 6.0;

/// Banner block-end margin: the caller's
/// `--subscriptions-error-banner-margin-block-end` when set, the
/// 0 fallback otherwise.
pub fn banner_margin_block_end_px(margin_block_end_px: Option<f64>) -> f64 {
    margin_block_end_px.unwrap_or(0.0)
}

/// Inline size inside the banner's border and padding, for a
/// banner measured at its border box: where the icon, the gap,
/// and the text live.
pub fn banner_content_inline_px(banner_inline_px: f64) -> f64 {
    banner_inline_px
        - 2.0 * BANNER_BORDER_PX
        - BANNER_PADDING_INLINE_START_PX
        - BANNER_PADDING_INLINE_END_PX
}

/// Inline size left for the banner text: the content minus the
/// fixed icon (`flex-shrink: 0`) and one gap.
pub fn banner_text_inline_px(banner_inline_px: f64, icon_inline_px: f64) -> f64 {
    banner_content_inline_px(banner_inline_px) - icon_inline_px - BANNER_GAP_PX
}

/// Banner block size at its border box: the taller of the icon
/// and the padded text, plus the banner's own block padding and
/// borders. The row is `align-items: center`.
pub fn banner_block_px(icon_block_px: f64, text_content_block_px: f64) -> f64 {
    let text_block = text_content_block_px + 2.0 * BANNER_TEXT_PADDING_BLOCK_PX;
    icon_block_px.max(text_block) + 2.0 * BANNER_PADDING_BLOCK_PX + 2.0 * BANNER_BORDER_PX
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn banner_margin_end_falls_back_to_zero() {
        assert_eq!(banner_margin_block_end_px(None), 0.0);
        assert_eq!(banner_margin_block_end_px(Some(16.0)), 16.0);
    }

    #[test]
    fn banner_content_loses_borders_and_asymmetric_padding() {
        assert_eq!(banner_content_inline_px(400.0), 380.0);
        assert_eq!(banner_content_inline_px(320.0), 300.0);
    }

    #[test]
    fn banner_text_takes_what_icon_and_gap_leave() {
        assert_eq!(banner_text_inline_px(400.0, 24.0), 344.0);
        assert_eq!(banner_text_inline_px(320.0, 24.0), 264.0);
    }

    #[test]
    fn banner_block_follows_the_taller_side() {
        assert_eq!(banner_block_px(24.0, 20.0), 42.0);
        assert_eq!(banner_block_px(48.0, 20.0), 58.0);
    }
}

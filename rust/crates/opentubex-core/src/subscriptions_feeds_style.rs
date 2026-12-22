//! The stylesheet geometry of `SubscriptionsFeeds.css`
//! (`src/renderer/components/SubscriptionsFeeds/SubscriptionsFeeds.css`):
//! the error banner above the subscriptions feed, its icon, and
//! its text.
//!
//! Caller boundary: Vue rendering, the theme tokens
//! (`--destructive-color`, `--card-bg-color`,
//! `--primary-text-color`, `--shape-corner-medium`), and the
//! `--subscriptions-error-banner-margin-block-end` custom property
//! stay with the caller. There is no JavaScript unit test for this
//! stylesheet, so the tests below follow its rules. Preserved
//! quirks: the banner's inline padding is asymmetric (14px start,
//! 4px end), its block-start margin matches the padding above the
//! content of the items below, the icon never shrinks while the
//! text takes the remaining space (`flex: 1`) and wraps anywhere,
//! and the border/background are `color-mix` tints of the
//! destructive color.

/// Gap between the banner icon and its text.
pub const GAP_PX: f64 = 12.0;
/// Block-start margin, matching the items' content padding above.
pub const MARGIN_BLOCK_START_PX: f64 = 6.0;
/// Block-end margin fallback when
/// `--subscriptions-error-banner-margin-block-end` is unset.
pub const MARGIN_BLOCK_END_FALLBACK_PX: f64 = 0.0;
/// Banner padding: block, inline-start, and inline-end.
pub const PADDING_BLOCK_PX: f64 = 4.0;
pub const PADDING_INLINE_START_PX: f64 = 14.0;
pub const PADDING_INLINE_END_PX: f64 = 4.0;
/// Banner border width on every side.
pub const BORDER_PX: f64 = 1.0;
/// Destructive-color share in the border `color-mix`, in percent.
pub const BORDER_DESTRUCTIVE_PERCENT: f64 = 35.0;
/// Destructive-color share in the background `color-mix`.
pub const BACKGROUND_DESTRUCTIVE_PERCENT: f64 = 10.0;
/// Text block padding on each side; the text has no margin.
pub const TEXT_PADDING_BLOCK_PX: f64 = 6.0;

/// The block-end margin: the custom property when the caller sets
/// it, the 0 fallback otherwise.
pub fn margin_block_end_px(custom_property_px: Option<f64>) -> f64 {
    custom_property_px.unwrap_or(MARGIN_BLOCK_END_FALLBACK_PX)
}

/// The content inline size inside the banner at a given banner
/// width: both inline paddings and both borders come off.
pub fn content_inline_px(banner_inline_px: f64) -> f64 {
    banner_inline_px - PADDING_INLINE_START_PX - PADDING_INLINE_END_PX - 2.0 * BORDER_PX
}

/// The inline size left for the text: the content minus the fixed
/// icon and the gap. The text is `flex: 1`, so it absorbs the
/// rest and wraps anywhere instead of pushing the icon out.
pub fn text_inline_px(banner_inline_px: f64, icon_inline_px: f64) -> f64 {
    content_inline_px(banner_inline_px) - icon_inline_px - GAP_PX
}

/// The banner's block size: both block paddings and borders plus
/// the taller of the icon and the text with its own block padding.
pub fn block_px(icon_block_px: f64, text_block_px: f64) -> f64 {
    2.0 * PADDING_BLOCK_PX
        + 2.0 * BORDER_PX
        + icon_block_px.max(text_block_px + 2.0 * TEXT_PADDING_BLOCK_PX)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn margin_block_end_falls_back_to_zero() {
        assert_eq!(margin_block_end_px(None), 0.0);
        assert_eq!(margin_block_end_px(Some(16.0)), 16.0);
    }

    #[test]
    fn content_loses_asymmetric_padding_and_borders() {
        assert_eq!(content_inline_px(800.0), 780.0);
        assert_eq!(content_inline_px(360.0), 340.0);
    }

    #[test]
    fn text_takes_what_icon_and_gap_leave() {
        assert_eq!(text_inline_px(800.0, 24.0), 744.0);
        assert_eq!(text_inline_px(360.0, 24.0), 304.0);
    }

    #[test]
    fn block_size_follows_the_taller_side() {
        assert_eq!(block_px(24.0, 20.0), 42.0);
        assert_eq!(block_px(40.0, 20.0), 50.0);
    }
}

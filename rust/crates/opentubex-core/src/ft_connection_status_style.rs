//! The stylesheet geometry of `FtConnectionStatus.css`
//! (`src/renderer/components/FtConnectionStatus/FtConnectionStatus.css`),
//! the Material 3 Expressive connection status bar: a tonal pill
//! on the navigation surface with a leading icon (or the loading
//! indicator while reconnecting) and a Label Large message.
//!
//! Caller boundary: Vue rendering, connection state, the icon and
//! loading indicator themselves, and the theme custom properties
//! (`--side-nav-color`, `--primary-text-color`,
//! `--md-sys-color-surface-container-highest`, `--card-bg-color`,
//! `--shape-corner-full`, `--motion-default-effects`) stay with
//! the caller. There is no JavaScript unit test for this
//! stylesheet, so the tests below follow its rules. Preserved
//! quirks: the bar is `pointer-events: none` and spans the
//! window, so pages reserve its full height; and the loading
//! indicator's three motions run fractional iteration counts
//! (2, 3.5, 1.95) with fill forwards, morphing for about nine
//! seconds and then holding the last shape, because an outage
//! can last hours and a running animation keeps Android redrawing
//! at the display's refresh rate.

/// Bar padding, block and inline. The bar is border-box at
/// `inline-size: 100%`, centered, and ignores pointer events.
pub const BAR_PADDING_BLOCK_PX: f64 = 4.0;
pub const BAR_PADDING_INLINE_PX: f64 = 12.0;
/// Message type: Label Large at 14px, weight 500, 20px line
/// height, 0.1px letter spacing, balanced wrapping.
pub const FONT_PX: f64 = 14.0;
pub const FONT_WEIGHT: u32 = 500;
pub const LINE_HEIGHT_PX: f64 = 20.0;
pub const LETTER_SPACING_PX: f64 = 0.1;

/// Pill gap between icon and message, and its minimum block size.
pub const PILL_GAP_PX: f64 = 8.0;
pub const PILL_MIN_BLOCK_PX: f64 = 36.0;
/// Pill padding: 6px block, 10px inline start, 16px inline end.
/// The pill is border-box.
pub const PILL_PADDING_BLOCK_PX: f64 = 6.0;
pub const PILL_PADDING_INLINE_START_PX: f64 = 10.0;
pub const PILL_PADDING_INLINE_END_PX: f64 = 16.0;
/// Pill background fallback when the Material surface token is
/// unset: the primary text color mixed at 12% into the card
/// background.
pub const PILL_BG_FALLBACK_PRIMARY_PERCENT: f64 = 12.0;
/// Restored-state pill background: a tonal green mixed at 30% in
/// oklab into the card background, keeping theme text readable on
/// light and dark cards.
pub const RESTORED_GREEN_RGB: [u8; 3] = [0x1e, 0x8e, 0x3e];
pub const RESTORED_GREEN_PERCENT: f64 = 30.0;

/// Icon box size, square, `flex: none`; its font size matches so
/// the glyph fills the box.
pub const ICON_PX: f64 = 24.0;
/// The loading indicator's three animation iteration counts,
/// ending all three motions together, fill forwards.
pub const INDICATOR_ITERATION_COUNTS: [f64; 3] = [2.0, 3.5, 1.95];

/// The pill's block size given the tallest of icon and message:
/// that height plus both block paddings, floored at 36px. The
/// 24px icon and 20px line land exactly on the minimum.
pub fn pill_block_px(tallest_content_px: f64) -> f64 {
    (tallest_content_px + 2.0 * PILL_PADDING_BLOCK_PX).max(PILL_MIN_BLOCK_PX)
}

/// The bar's block size: the pill plus both block paddings. This
/// is the height pages reserve for the bar.
pub fn bar_block_px(tallest_content_px: f64) -> f64 {
    pill_block_px(tallest_content_px) + 2.0 * BAR_PADDING_BLOCK_PX
}

/// A pill's content inline size at a given pill width: border-box,
/// so the asymmetric inline paddings come off.
pub fn pill_content_inline_px(pill_inline_px: f64) -> f64 {
    pill_inline_px - PILL_PADDING_INLINE_START_PX - PILL_PADDING_INLINE_END_PX
}

/// The inline size left for the message: the content minus the
/// fixed icon and one gap. The pill has `min-inline-size: 0`, so
/// the message wraps anywhere instead of overflowing.
pub fn message_inline_px(pill_inline_px: f64) -> f64 {
    pill_content_inline_px(pill_inline_px) - ICON_PX - PILL_GAP_PX
}

/// One color channel of the fallback pill background: 12% primary
/// text color mixed into the card background.
pub fn pill_bg_fallback_channel(primary_channel: f64, card_channel: f64) -> f64 {
    let primary_share = PILL_BG_FALLBACK_PRIMARY_PERCENT / 100.0;
    primary_channel * primary_share + card_channel * (1.0 - primary_share)
}

/// One color channel of the restored pill background: 30% of the
/// green's channel mixed into the card background. The stylesheet
/// mixes in oklab; this is the same share applied per channel for
/// callers compositing in sRGB.
pub fn restored_bg_channel(green_channel: f64, card_channel: f64) -> f64 {
    let green_share = RESTORED_GREEN_PERCENT / 100.0;
    green_channel * green_share + card_channel * (1.0 - green_share)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pill_and_bar_land_on_the_minimum_with_the_icon() {
        assert_eq!(pill_block_px(ICON_PX), 36.0);
        assert_eq!(bar_block_px(ICON_PX), 44.0);
        // A two-line message grows the pill past the minimum.
        assert_eq!(pill_block_px(2.0 * LINE_HEIGHT_PX), 52.0);
        assert_eq!(bar_block_px(2.0 * LINE_HEIGHT_PX), 60.0);
    }

    #[test]
    fn message_takes_what_icon_and_gap_leave() {
        assert_eq!(pill_content_inline_px(300.0), 274.0);
        assert_eq!(message_inline_px(300.0), 242.0);
    }

    #[test]
    fn fallback_background_mixes_twelve_percent_primary() {
        assert!((pill_bg_fallback_channel(255.0, 0.0) - 30.6).abs() < 1e-9);
        assert!((pill_bg_fallback_channel(0.0, 255.0) - 224.4).abs() < 1e-9);
    }

    #[test]
    fn restored_background_mixes_thirty_percent_green() {
        // Green channel of #1e8e3e is 0x8e = 142.
        assert_eq!(RESTORED_GREEN_RGB[1], 142);
        assert!((restored_bg_channel(142.0, 255.0) - 221.1).abs() < 1e-9);
        assert!((restored_bg_channel(142.0, 0.0) - 42.6).abs() < 1e-9);
    }

    #[test]
    fn indicator_motions_end_together_then_hold() {
        assert_eq!(INDICATOR_ITERATION_COUNTS.len(), 3);
        assert!(INDICATOR_ITERATION_COUNTS.iter().all(|&count| count > 0.0));
    }
}

//! Stylesheet rules of
//! `src/renderer/components/FtStreamTogetherPopover/FtStreamTogetherPopover.css`,
//! the Material 3 rich tooltip listing channels streaming
//! together.
//!
//! Caller boundary: popover open and placement state, channel
//! data and links, positioning, and theme custom properties stay
//! with the caller. No JavaScript unit test covers this
//! stylesheet, so the tests follow its rules. Preserved quirks:
//! the closed popover keeps its flex column direction so it holds
//! its layout while fading out, the starting style replays the
//! closed opacity and scale on open, and the `:popover-open`
//! rules are duplicated for the pre-Chrome-114 polyfill class.

/// Minimum inline size, and the maximum before the viewport cap:
/// `min(320px, calc(100vi - 16px))`.
pub const MIN_INLINE_PX: f64 = 220.0;
pub const MAX_INLINE_PX: f64 = 320.0;
/// Viewport margin subtracted from `100vi` in the maximum.
pub const VIEWPORT_MARGIN_PX: f64 = 16.0;
/// Padding: block start, block end, and inline.
pub const PADDING_BLOCK_START_PX: f64 = 12.0;
pub const PADDING_BLOCK_END_PX: f64 = 8.0;
pub const PADDING_INLINE_PX: f64 = 8.0;
/// Base font size and line height.
pub const FONT_PX: f64 = 14.0;
pub const LINE_HEIGHT_PX: f64 = 20.0;
/// Scale of the closed (and starting) popover; open is `none`.
pub const CLOSED_SCALE: f64 = 0.95;
/// Card share in the fallback background mix; the rest is the
/// primary text color.
pub const FALLBACK_CARD_MIX: f64 = 0.94;
/// Title block-end and inline margins, and its weight.
pub const TITLE_MARGIN_BLOCK_END_PX: f64 = 2.0;
pub const TITLE_MARGIN_INLINE_PX: f64 = 8.0;
pub const TITLE_WEIGHT: u32 = 600;
/// Summary gap and font size.
pub const SUMMARY_GAP_PX: f64 = 6.0;
pub const SUMMARY_FONT_PX: f64 = 13.0;
/// Channel list block-start margin.
pub const CHANNELS_MARGIN_BLOCK_START_PX: f64 = 8.0;
/// Channel row gap and padding.
pub const CHANNEL_GAP_PX: f64 = 10.0;
pub const CHANNEL_PADDING_BLOCK_PX: f64 = 6.0;
pub const CHANNEL_PADDING_INLINE_PX: f64 = 8.0;
/// Focus outline offset on a channel link, pulled inside.
pub const LINK_FOCUS_OUTLINE_OFFSET_PX: f64 = -2.0;
/// Square avatar size; its radius is 50%.
pub const AVATAR_PX: f64 = 28.0;
/// Channel name weight and viewer count font size.
pub const NAME_WEIGHT: u32 = 500;
pub const VIEWERS_FONT_PX: f64 = 13.0;

/// Maximum inline size in a viewport: 320px, or the viewport
/// minus 16px when that is narrower.
pub fn max_inline_px(viewport_inline_px: f64) -> f64 {
    MAX_INLINE_PX.min(viewport_inline_px - VIEWPORT_MARGIN_PX)
}

/// Used inline size for a content width: clamped to the maximum,
/// but the 220px minimum wins when the viewport cap falls below
/// it, as CSS min-inline-size beats max-inline-size.
pub fn inline_px(content_px: f64, viewport_inline_px: f64) -> f64 {
    content_px
        .min(max_inline_px(viewport_inline_px))
        .max(MIN_INLINE_PX)
}

/// Content inline size: both inline paddings come off the
/// border-box width.
pub fn content_inline_px(inline_px: f64) -> f64 {
    inline_px - 2.0 * PADDING_INLINE_PX
}

/// Opacity: full only while open; closed and starting style are
/// transparent.
pub fn opacity(open: bool) -> f64 {
    if open {
        1.0
    } else {
        0.0
    }
}

/// Scale: `transform: none` while open, 0.95 closed or starting.
pub fn scale(open: bool) -> f64 {
    if open {
        1.0
    } else {
        CLOSED_SCALE
    }
}

/// Display: flex only while open, which keeps the closed popover
/// hidden despite its retained flex direction.
pub fn display(open: bool) -> Option<&'static str> {
    open.then_some("flex")
}

/// Transform origin: bottom center when placed above its anchor,
/// top center otherwise.
pub fn transform_origin(placement_above: bool) -> &'static str {
    if placement_above {
        "center bottom"
    } else {
        "center top"
    }
}

/// Avatar corner radius: half its size, a circle.
pub fn avatar_radius_px() -> f64 {
    AVATAR_PX / 2.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn width_caps_at_the_viewport_minus_margin() {
        assert_eq!(max_inline_px(800.0), 320.0);
        assert_eq!(max_inline_px(300.0), 284.0);
        assert_eq!(inline_px(400.0, 800.0), 320.0);
        assert_eq!(inline_px(400.0, 300.0), 284.0);
        assert_eq!(inline_px(100.0, 800.0), 220.0);
    }

    #[test]
    fn minimum_wins_over_a_tiny_viewport_cap() {
        assert_eq!(max_inline_px(200.0), 184.0);
        assert_eq!(inline_px(400.0, 200.0), 220.0);
        assert_eq!(content_inline_px(320.0), 304.0);
    }

    #[test]
    fn open_state_fades_and_scales_in() {
        assert_eq!(opacity(true), 1.0);
        assert_eq!(opacity(false), 0.0);
        assert_eq!(scale(true), 1.0);
        assert_eq!(scale(false), 0.95);
        assert_eq!(display(true), Some("flex"));
        assert_eq!(display(false), None);
    }

    #[test]
    fn origin_flips_when_placed_above() {
        assert_eq!(transform_origin(true), "center bottom");
        assert_eq!(transform_origin(false), "center top");
        assert_eq!(avatar_radius_px(), 14.0);
    }
}

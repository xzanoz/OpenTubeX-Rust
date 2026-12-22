//! The stylesheet geometry of `WatchChromecast.css`
//! (`src/renderer/components/WatchChromecast/WatchChromecast.css`):
//! the cast-progress pill centered over the player, its spinner,
//! and its status text.
//!
//! Caller boundary: Vue rendering, the theme tokens
//! (`--shape-corner-small`, `--card-bg-color`,
//! `--primary-text-color`), and the spinner itself stay with the
//! caller. There is no JavaScript unit test for this stylesheet,
//! so the tests below follow its rules. Preserved quirks: the pill
//! is centered with `inset-*: 50%` plus a -50% translate, flipped
//! to +50% inline under `:dir(rtl)` because the inline-start inset
//! anchors to the right there; it never takes pointer events, and
//! the spinner never shrinks (`flex-shrink: 0`) while the text
//! wraps anywhere.

/// Stacking order above the player surface.
pub const Z_INDEX: i32 = 5;
/// Gap between the spinner and the status text.
pub const GAP_PX: f64 = 12.0;
/// Pill padding, block and inline. The pill is border-box.
pub const PADDING_BLOCK_PX: f64 = 12.0;
pub const PADDING_INLINE_PX: f64 = 16.0;
/// Total inline room the maximum leaves around the pill:
/// `max-inline-size: calc(100% - 32px)`.
pub const MAX_INLINE_INSET_PX: f64 = 32.0;
/// Status text font size.
pub const FONT_SIZE_PX: f64 = 14.0;
/// Status text line height multiplier.
pub const LINE_HEIGHT: f64 = 1.4;
/// Centering inset on both axes, as a percentage.
pub const CENTER_INSET_PERCENT: f64 = 50.0;

/// One line of status text in px.
pub fn line_height_px() -> f64 {
    FONT_SIZE_PX * LINE_HEIGHT
}

/// The pill's maximum inline size inside a container:
/// `calc(100% - 32px)`, never below zero.
pub fn max_inline_px(container_inline_px: f64) -> f64 {
    (container_inline_px - MAX_INLINE_INSET_PX).max(0.0)
}

/// The pill's inline size: `inline-size: max-content` (content
/// plus both inline paddings, border-box), capped at the maximum.
pub fn inline_px(content_inline_px: f64, container_inline_px: f64) -> f64 {
    (content_inline_px + 2.0 * PADDING_INLINE_PX).min(max_inline_px(container_inline_px))
}

/// The content inline size left inside the pill at a given pill
/// width: border-box, so both inline paddings come off the width.
pub fn content_inline_px(pill_inline_px: f64) -> f64 {
    pill_inline_px - 2.0 * PADDING_INLINE_PX
}

/// The pill's block size for a given number of text lines: both
/// block paddings plus the lines.
pub fn block_px(lines: u32) -> f64 {
    2.0 * PADDING_BLOCK_PX + f64::from(lines) * line_height_px()
}

/// The inline translate that centers the pill, as a percentage of
/// its own width: -50% in LTR, +50% under `:dir(rtl)`.
pub fn translate_inline_percent(rtl: bool) -> f64 {
    if rtl {
        CENTER_INSET_PERCENT
    } else {
        -CENTER_INSET_PERCENT
    }
}

/// The block translate that centers the pill, as a percentage of
/// its own height: -50% in both directions.
pub fn translate_block_percent() -> f64 {
    -CENTER_INSET_PERCENT
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn max_inline_leaves_the_inset_around_the_pill() {
        assert_eq!(max_inline_px(800.0), 768.0);
        assert_eq!(max_inline_px(360.0), 328.0);
        assert_eq!(max_inline_px(20.0), 0.0);
    }

    #[test]
    fn pill_sizes_to_content_until_the_cap() {
        assert_eq!(inline_px(200.0, 800.0), 232.0);
        assert_eq!(inline_px(900.0, 800.0), 768.0);
    }

    #[test]
    fn content_loses_both_inline_paddings() {
        assert_eq!(content_inline_px(232.0), 200.0);
        assert_eq!(content_inline_px(768.0), 736.0);
    }

    #[test]
    fn block_size_is_padding_plus_lines() {
        assert!((block_px(1) - 43.6).abs() < 1e-9);
        assert!((block_px(2) - 63.2).abs() < 1e-9);
    }

    #[test]
    fn centering_translate_flips_inline_in_rtl() {
        assert_eq!(translate_inline_percent(false), -50.0);
        assert_eq!(translate_inline_percent(true), 50.0);
        assert_eq!(translate_block_percent(), -50.0);
    }
}

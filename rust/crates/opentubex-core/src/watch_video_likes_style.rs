//! The stylesheet geometry of `WatchVideoLikes.css`
//! (`src/renderer/components/WatchVideoLikes/WatchVideoLikes.css`),
//! the like/dislike section under a video: a ratio bar over one
//! connected pair of tonal count pills that double as rate buttons.
//!
//! Caller boundary: Vue rendering, the counts and pressed state,
//! the bar's fill, and the theme custom properties stay with the
//! caller. There is no JavaScript unit test for this stylesheet,
//! so the tests below follow its rules. Preserved quirks: large
//! counts widen the section (and the bar) past its cap instead of
//! overflowing it, because `min-inline-size: min-content` wins
//! over the maximum, and only the outer corners of the pill pair
//! take the full radius.

/// Section maximum inline size; it hugs the inline end on wide
/// viewports (`margin-inline-start: auto`, end-aligned text).
pub const SECTION_MAX_INLINE_PX: f64 = 210.0;
/// Viewport width at or below which the section aligns to the
/// inline start instead.
pub const NARROW_BREAKPOINT_PX: f64 = 680.0;

/// Ratio bar block size and the margin below it.
pub const BAR_BLOCK_PX: f64 = 8.0;
pub const BAR_MARGIN_BLOCK_END_PX: f64 = 8.0;

/// Gap between the like and dislike pills.
pub const COUNTS_GAP_PX: f64 = 2.0;
/// Gap between a pill's icon and count.
pub const PILL_GAP_PX: f64 = 4.0;
/// Pill padding, block and inline.
pub const PILL_PADDING_BLOCK_PX: f64 = 2.0;
pub const PILL_PADDING_INLINE_PX: f64 = 10.0;

/// Rate button minimum block size, raised on coarse pointers and
/// narrow viewports to the phone touch target token.
pub const RATE_MIN_BLOCK_PX: f64 = 32.0;
/// Fallback when `--phone-touch-target` is unset.
pub const RATE_TOUCH_FALLBACK_PX: f64 = 48.0;
/// Disabled rate button opacity; its cursor is not-allowed.
pub const RATE_DISABLED_OPACITY: f64 = 0.6;
/// Focus outline width and offset, in the primary color.
pub const RATE_FOCUS_OUTLINE_PX: f64 = 2.0;
pub const RATE_FOCUS_OUTLINE_OFFSET_PX: f64 = 2.0;

/// The section's inline size inside a container: it fills the
/// container up to its cap, but never below its min-content, so
/// large counts widen it (and the bar) instead of overflowing.
pub fn section_inline_px(container_inline_px: f64, min_content_px: f64) -> f64 {
    container_inline_px
        .min(SECTION_MAX_INLINE_PX)
        .max(min_content_px)
}

/// Whether the section and counts align to the inline start: at or
/// below the narrow breakpoint; above it they hug the inline end.
pub fn aligns_to_start(viewport_inline_px: f64) -> bool {
    viewport_inline_px <= NARROW_BREAKPOINT_PX
}

/// A pill's inline size for a given content width: the content
/// plus both inline paddings (no border).
pub fn pill_inline_px(content_inline_px: f64) -> f64 {
    content_inline_px + 2.0 * PILL_PADDING_INLINE_PX
}

/// The count pair's total inline size: both pills plus the gap
/// between them.
pub fn counts_inline_px(like_content_px: f64, dislike_content_px: f64) -> f64 {
    pill_inline_px(like_content_px) + COUNTS_GAP_PX + pill_inline_px(dislike_content_px)
}

/// Which pill corners take the full radius: the first pill rounds
/// its start corners, the last its end corners, so the pair reads
/// as one connected shape. Returns (start, end) full-radius flags.
pub fn pill_full_radius_ends(is_first: bool, is_last: bool) -> (bool, bool) {
    (is_first, is_last)
}

/// The rate button minimum block size: the phone touch target on a
/// coarse pointer or a narrow viewport, the compact size
/// otherwise.
pub fn rate_min_block_px(
    coarse_pointer: bool,
    viewport_inline_px: f64,
    phone_touch_target_px: Option<f64>,
) -> f64 {
    if coarse_pointer || viewport_inline_px <= NARROW_BREAKPOINT_PX {
        phone_touch_target_px.unwrap_or(RATE_TOUCH_FALLBACK_PX)
    } else {
        RATE_MIN_BLOCK_PX
    }
}

/// The rate button's text color token: pressed buttons take the
/// primary color, the rest inherit the pill's primary text color.
pub fn rate_color(pressed: bool) -> &'static str {
    if pressed {
        "--primary-color"
    } else {
        "--primary-text-color"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn section_caps_but_min_content_wins() {
        assert_eq!(section_inline_px(900.0, 120.0), 210.0);
        assert_eq!(section_inline_px(180.0, 120.0), 180.0);
        assert_eq!(section_inline_px(900.0, 260.0), 260.0);
    }

    #[test]
    fn narrow_viewports_align_to_start() {
        assert!(aligns_to_start(680.0));
        assert!(!aligns_to_start(681.0));
    }

    #[test]
    fn pill_pair_adds_padding_and_gap() {
        assert_eq!(pill_inline_px(50.0), 70.0);
        assert_eq!(counts_inline_px(50.0, 40.0), 132.0);
    }

    #[test]
    fn only_outer_pill_corners_are_full() {
        assert_eq!(pill_full_radius_ends(true, false), (true, false));
        assert_eq!(pill_full_radius_ends(false, true), (false, true));
        assert_eq!(pill_full_radius_ends(true, true), (true, true));
    }

    #[test]
    fn rate_button_grows_for_touch() {
        assert_eq!(rate_min_block_px(false, 1024.0, None), 32.0);
        assert_eq!(rate_min_block_px(true, 1024.0, None), 48.0);
        assert_eq!(rate_min_block_px(false, 680.0, Some(44.0)), 44.0);
        assert_eq!(rate_min_block_px(false, 681.0, Some(44.0)), 32.0);
    }

    #[test]
    fn pressed_rate_button_takes_primary_color() {
        assert_eq!(rate_color(true), "--primary-color");
        assert_eq!(rate_color(false), "--primary-text-color");
    }
}

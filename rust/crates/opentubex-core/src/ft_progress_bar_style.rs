//! The stylesheet geometry of `FtProgressBar.css`
//! (`src/renderer/components/FtProgressBar/FtProgressBar.css`), the
//! Material 3 linear progress indicator fixed to the bottom edge.
//!
//! Caller boundary: Vue rendering, the `--progress-fraction` value,
//! and the theme custom properties (`--progress-bar-height`,
//! `--bg-color`, `--side-nav-color`, `--primary-color`,
//! `--mobile-nav-height`, `--shape-corner-full`,
//! `--motion-slow-effects`) stay with the caller. There is no
//! JavaScript unit test for this stylesheet, so the tests below
//! follow its rules. Preserved quirks: both parts span the whole
//! bar and `clip-path` cuts them to their share (compositor work,
//! no per-frame layout), the remaining track starts 4px past the
//! active end, and that clip also hides the stop indicator while
//! the remaining track is narrower than it.

/// Bar padding, block and inline; the indicator fills the rest.
pub const PADDING_BLOCK_PX: f64 = 2.0;
pub const PADDING_INLINE_PX: f64 = 12.0;
/// Stacking order above page content; the bar takes no pointer
/// events.
pub const Z_INDEX: i32 = 4;
/// Gap between the active indicator's end and the remaining track.
pub const TRACK_GAP_PX: f64 = 4.0;
/// Share of the primary color mixed into the track background:
/// `color-mix(in srgb, var(--primary-color) 24%, ...)`.
pub const TRACK_PRIMARY_MIX: f64 = 0.24;
/// At or below this width the bar sits above the mobile nav.
pub const MOBILE_MAX_WIDTH_PX: f64 = 680.0;

/// The indicator's block size: the bar height minus both block
/// paddings. The stop indicator is a square of this size
/// (`aspect-ratio: 1` at the track's inline end).
pub fn indicator_block_px(bar_height_px: f64) -> f64 {
    bar_height_px - 2.0 * PADDING_BLOCK_PX
}

/// The indicator's inline size: the viewport minus both inline
/// paddings.
pub fn indicator_inline_px(viewport_inline_px: f64) -> f64 {
    viewport_inline_px - 2.0 * PADDING_INLINE_PX
}

/// The active part's inline clip insets as percentages of the bar,
/// `(inline-start, inline-end)`: everything past the fraction is
/// clipped, mirrored under RTL.
pub fn active_clip_inline_percent(fraction: f64, rtl: bool) -> (f64, f64) {
    let clipped = (1.0 - fraction) * 100.0;
    if rtl {
        (clipped, 0.0)
    } else {
        (0.0, clipped)
    }
}

/// Where the remaining track starts, in px from the inline start:
/// the fraction of the bar plus the 4px gap.
pub fn track_start_px(bar_inline_px: f64, fraction: f64) -> f64 {
    fraction * bar_inline_px + TRACK_GAP_PX
}

/// The remaining track's inline clip insets in px,
/// `(inline-start, inline-end)`, mirrored under RTL.
pub fn track_clip_inline_px(bar_inline_px: f64, fraction: f64, rtl: bool) -> (f64, f64) {
    let clipped = track_start_px(bar_inline_px, fraction);
    if rtl {
        (0.0, clipped)
    } else {
        (clipped, 0.0)
    }
}

/// The visible remaining track width. It can go negative near
/// completion; the clip then hides the stop indicator too, since
/// the indicator is narrower than the clipped-away share.
pub fn track_visible_inline_px(bar_inline_px: f64, fraction: f64) -> f64 {
    bar_inline_px - track_start_px(bar_inline_px, fraction)
}

/// Whether any of the stop indicator shows: only while the
/// remaining track is at least as wide as the indicator square.
pub fn stop_indicator_visible(bar_inline_px: f64, fraction: f64, bar_height_px: f64) -> bool {
    track_visible_inline_px(bar_inline_px, fraction) >= indicator_block_px(bar_height_px)
}

/// The bar's offset from the block end: flush on wide screens,
/// above the mobile nav at or below 680px.
pub fn inset_block_end_px(viewport_width_px: f64, mobile_nav_height_px: f64) -> f64 {
    if viewport_width_px <= MOBILE_MAX_WIDTH_PX {
        mobile_nav_height_px
    } else {
        0.0
    }
}

/// The bar background token, and the color the track mixes into:
/// the side nav color on narrow screens, the page background
/// otherwise.
pub fn background_token(viewport_width_px: f64) -> &'static str {
    if viewport_width_px <= MOBILE_MAX_WIDTH_PX {
        "--side-nav-color"
    } else {
        "--bg-color"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn indicator_loses_the_bar_padding() {
        assert_eq!(indicator_block_px(8.0), 4.0);
        assert_eq!(indicator_inline_px(800.0), 776.0);
    }

    #[test]
    fn active_clip_cuts_everything_past_the_fraction() {
        assert_eq!(active_clip_inline_percent(0.25, false), (0.0, 75.0));
        assert_eq!(active_clip_inline_percent(0.25, true), (75.0, 0.0));
        assert_eq!(active_clip_inline_percent(1.0, false), (0.0, 0.0));
        assert_eq!(active_clip_inline_percent(0.0, false), (0.0, 100.0));
    }

    #[test]
    fn track_starts_four_px_past_the_active_end() {
        assert_eq!(track_start_px(400.0, 0.5), 204.0);
        assert_eq!(track_clip_inline_px(400.0, 0.5, false), (204.0, 0.0));
        assert_eq!(track_clip_inline_px(400.0, 0.5, true), (0.0, 204.0));
        assert_eq!(track_visible_inline_px(400.0, 0.5), 196.0);
        assert_eq!(track_visible_inline_px(400.0, 1.0), -4.0);
    }

    #[test]
    fn stop_indicator_hides_when_the_track_is_narrower() {
        assert!(stop_indicator_visible(400.0, 0.5, 8.0));
        assert!(!stop_indicator_visible(400.0, 0.995, 8.0));
        assert!(!stop_indicator_visible(400.0, 1.0, 8.0));
    }

    #[test]
    fn narrow_screens_lift_the_bar_above_the_mobile_nav() {
        assert_eq!(inset_block_end_px(680.0, 56.0), 56.0);
        assert_eq!(inset_block_end_px(681.0, 56.0), 0.0);
        assert_eq!(background_token(680.0), "--side-nav-color");
        assert_eq!(background_token(681.0), "--bg-color");
    }
}

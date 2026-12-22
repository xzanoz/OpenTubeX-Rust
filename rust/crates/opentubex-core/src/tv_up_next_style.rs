//! The stylesheet geometry of `tvUpNext.css`
//! (`src/renderer/components/FtShakaVideoPlayer/opentubex/tvUpNext.css`),
//! the TV layout's row of what plays next, below the controls in
//! full window: the bottom overlay band, and how far the controls
//! and action pill move up above it.
//!
//! Caller boundary: Vue/Shaka rendering, when the row is shown,
//! the safe-area insets, and the motion custom properties
//! (`--motion-default-effects`) stay with the caller. There is no
//! JavaScript unit test for this stylesheet, so the tests below
//! follow its rules. Preserved quirks: the band's block size is
//! the 192px row plus the bottom safe-area inset, while its
//! block-end padding is that inset plus 16px, so the visible
//! content area stays 172px whatever the inset; and the full
//! window button is hidden outright in the TV layout, whose Back
//! leaves full window instead.

/// The row's block size, `--tv-up-next-block-size`, set on the
/// player while the row is shown.
pub const UP_NEXT_BLOCK_PX: f64 = 192.0;
/// The band's stacking order above the video.
pub const UP_NEXT_Z_INDEX: i32 = 4;
/// Band padding: 4px at the block start, the bottom safe-area
/// inset plus 16px at the block end, and each inline safe-area
/// inset plus 24px inline.
pub const PADDING_BLOCK_START_PX: f64 = 4.0;
pub const PADDING_BLOCK_END_EXTRA_PX: f64 = 16.0;
pub const PADDING_INLINE_EXTRA_PX: f64 = 24.0;
/// Gradient stops over the video: black at 55% at the top of the
/// band to black at 85% at the bottom.
pub const GRADIENT_TOP_BLACK_PERCENT: f64 = 55.0;
pub const GRADIENT_BOTTOM_BLACK_PERCENT: f64 = 85.0;
/// How far above the band the fullscreen action pill sits:
/// `calc(82px + var(--tv-up-next-block-size) + safe-area)`.
pub const ACTIONS_INSET_EXTRA_PX: f64 = 82.0;

/// The band's block size: the row plus the bottom safe-area inset
/// (`env(safe-area-inset-bottom, 0px)` when unset).
pub fn band_block_px(safe_area_bottom_px: f64) -> f64 {
    UP_NEXT_BLOCK_PX + safe_area_bottom_px
}

/// The band's content block size: border-box, so the 4px start
/// padding and the inset-plus-16px end padding come off, leaving
/// 172px regardless of the inset.
pub fn band_content_block_px(safe_area_bottom_px: f64) -> f64 {
    band_block_px(safe_area_bottom_px)
        - PADDING_BLOCK_START_PX
        - (safe_area_bottom_px + PADDING_BLOCK_END_EXTRA_PX)
}

/// The band's content inline size inside a player width: each
/// side loses its inline safe-area inset plus 24px.
pub fn band_content_inline_px(
    player_inline_px: f64,
    safe_area_inline_start_px: f64,
    safe_area_inline_end_px: f64,
) -> f64 {
    player_inline_px
        - (safe_area_inline_start_px + PADDING_INLINE_EXTRA_PX)
        - (safe_area_inline_end_px + PADDING_INLINE_EXTRA_PX)
}

/// The controls container's block-end inset while the row is
/// shown: it moves up by exactly the band's block size.
pub fn controls_inset_block_end_px(safe_area_bottom_px: f64) -> f64 {
    band_block_px(safe_area_bottom_px)
}

/// The action pill's block-end inset while the row is shown and
/// the dock layout is closed: 82px above the band.
pub fn actions_inset_block_end_px(safe_area_bottom_px: f64) -> f64 {
    ACTIONS_INSET_EXTRA_PX + band_block_px(safe_area_bottom_px)
}

/// The band's opacity: hidden at 0 (with `visibility: hidden`)
/// until `.tvUpNextVisible` brings it to 1.
pub fn band_opacity(visible: bool) -> f64 {
    if visible {
        1.0
    } else {
        0.0
    }
}

/// Whether the band fades: `data-reduced-motion='reduce'` removes
/// the opacity/visibility transition entirely.
pub fn band_transition_enabled(reduced_motion: bool) -> bool {
    !reduced_motion
}

/// Whether the full window button shows: never in the TV layout's
/// full window, which only Back leaves.
pub fn full_window_button_shown(tv_layout: bool) -> bool {
    !tv_layout
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn band_grows_with_the_bottom_safe_area() {
        assert_eq!(band_block_px(0.0), 192.0);
        assert_eq!(band_block_px(24.0), 216.0);
    }

    #[test]
    fn content_block_is_inset_independent() {
        assert_eq!(band_content_block_px(0.0), 172.0);
        assert_eq!(band_content_block_px(24.0), 172.0);
    }

    #[test]
    fn content_inline_loses_insets_plus_margins() {
        assert_eq!(band_content_inline_px(1920.0, 0.0, 0.0), 1872.0);
        assert_eq!(band_content_inline_px(1920.0, 48.0, 48.0), 1776.0);
    }

    #[test]
    fn controls_and_actions_clear_the_band() {
        assert_eq!(controls_inset_block_end_px(0.0), 192.0);
        assert_eq!(actions_inset_block_end_px(0.0), 274.0);
        assert_eq!(actions_inset_block_end_px(24.0), 298.0);
    }

    #[test]
    fn visibility_motion_and_button_states() {
        assert_eq!(band_opacity(false), 0.0);
        assert_eq!(band_opacity(true), 1.0);
        assert!(band_transition_enabled(false));
        assert!(!band_transition_enabled(true));
        assert!(!full_window_button_shown(true));
        assert!(full_window_button_shown(false));
    }
}

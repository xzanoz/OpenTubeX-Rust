//! The stylesheet geometry of `WatchPanelSyncButton.css`
//! (`src/renderer/components/WatchPanelSyncButton/WatchPanelSyncButton.css`),
//! the floating button that brings a hand-scrolled watch panel list
//! back to the playback position, positioned by the parent over
//! the list's viewport.
//!
//! Caller boundary: Vue rendering, playback-follow state, the
//! parent positioning, and the theme/motion custom properties
//! (`--primary-color`, `--text-with-main-color`,
//! `--shape-corner-full`, `--motion-fast-*`) stay with the caller.
//! There is no JavaScript unit test for this stylesheet, so the
//! tests below follow its rules. Preserved quirks: the 12px
//! block-end inset matches `SYNC_BUTTON_INSET` in
//! `usePlaybackFollow` and the maximum inline size leaves that
//! inset on both sides, inline padding is asymmetric (16px start,
//! 20px end) around the icon-plus-label row, and hover/active
//! backgrounds mix the current text color into the button
//! background at 8% and 12%.

/// Inset from the viewport's block end; matches
/// `SYNC_BUTTON_INSET` in `usePlaybackFollow`. Inline insets are
/// zero with auto margins, centering the fit-content button.
pub const INSET_BLOCK_END_PX: f64 = 12.0;
/// Minimum block size of the button.
pub const MIN_BLOCK_PX: f64 = 40.0;
/// Gap between the sync icon and the label.
pub const GAP_PX: f64 = 8.0;
/// Button padding: block, then inline start and end.
pub const PADDING_BLOCK_PX: f64 = 8.0;
pub const PADDING_INLINE_START_PX: f64 = 16.0;
pub const PADDING_INLINE_END_PX: f64 = 20.0;

/// Default `--panel-sync-bg` and text color; the themed variant
/// swaps in `--primary-color` and `--text-with-main-color`.
pub const BACKGROUND_DEFAULT: &str = "#fff";
pub const TEXT_COLOR_DEFAULT: &str = "#0f0f0f";
/// Share of `currentcolor` mixed into the background on hover or
/// focus-visible, and while active:
/// `color-mix(in srgb, currentcolor N%, var(--panel-sync-bg))`.
pub const HOVER_MIX_PERCENT: f64 = 8.0;
pub const ACTIVE_MIX_PERCENT: f64 = 12.0;

/// Box shadow: `0 2px 8px rgb(0 0 0 / 35%)`.
pub const SHADOW_OFFSET_BLOCK_PX: f64 = 2.0;
pub const SHADOW_BLUR_PX: f64 = 8.0;
pub const SHADOW_ALPHA: f64 = 0.35;

/// Label font size, weight, and line height.
pub const FONT_SIZE_PX: f64 = 14.0;
pub const FONT_WEIGHT: u32 = 500;
pub const LINE_HEIGHT: f64 = 1.3;
/// Sync icon font size; the icon is `flex: none`.
pub const ICON_FONT_SIZE_PX: f64 = 18.0;

/// Enter/leave transition endpoints: fully transparent, translated
/// 8px toward the block end.
pub const TRANSITION_FROM_OPACITY: f64 = 0.0;
pub const TRANSITION_FROM_TRANSLATE_BLOCK_PX: f64 = 8.0;

/// The button's maximum inline size inside the list viewport:
/// `calc(100% - 24px)`, the block-end inset left on both sides.
pub fn max_inline_px(viewport_inline_px: f64) -> f64 {
    viewport_inline_px - 2.0 * INSET_BLOCK_END_PX
}

/// The button's used inline size: fit-content up to the maximum.
pub fn inline_px(viewport_inline_px: f64, fit_content_inline_px: f64) -> f64 {
    fit_content_inline_px.min(max_inline_px(viewport_inline_px))
}

/// One auto inline margin of the centered button.
pub fn margin_inline_px(viewport_inline_px: f64, fit_content_inline_px: f64) -> f64 {
    (viewport_inline_px - inline_px(viewport_inline_px, fit_content_inline_px)) / 2.0
}

/// The content inline size at a given button width: both inline
/// paddings come off the width.
pub fn content_inline_px(button_inline_px: f64) -> f64 {
    button_inline_px - PADDING_INLINE_START_PX - PADDING_INLINE_END_PX
}

/// The label's line box block size at the button font size.
pub fn label_line_block_px() -> f64 {
    FONT_SIZE_PX * LINE_HEIGHT
}

/// The `currentcolor` share mixed into the background for a state:
/// active wins over hover/focus-visible, matching the later
/// `:active` rule; zero at rest.
pub fn background_mix_percent(active: bool, hover_or_focus_visible: bool) -> f64 {
    if active {
        ACTIVE_MIX_PERCENT
    } else if hover_or_focus_visible {
        HOVER_MIX_PERCENT
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn max_inline_leaves_the_inset_on_both_sides() {
        assert_eq!(max_inline_px(400.0), 376.0);
        assert_eq!(inline_px(400.0, 200.0), 200.0);
        assert_eq!(inline_px(400.0, 500.0), 376.0);
    }

    #[test]
    fn button_stays_centered_by_auto_margins() {
        assert_eq!(margin_inline_px(400.0, 200.0), 100.0);
        assert_eq!(margin_inline_px(400.0, 500.0), 12.0);
    }

    #[test]
    fn content_loses_the_asymmetric_inline_padding() {
        assert_eq!(content_inline_px(200.0), 164.0);
        assert_eq!(label_line_block_px(), 18.2);
    }

    #[test]
    fn active_mix_wins_over_hover_mix() {
        assert_eq!(background_mix_percent(false, false), 0.0);
        assert_eq!(background_mix_percent(false, true), 8.0);
        assert_eq!(background_mix_percent(true, true), 12.0);
        assert_eq!(background_mix_percent(true, false), 12.0);
    }
}

//! The stylesheet geometry of `touchControlsLock.css`
//! (`src/renderer/components/FtShakaVideoPlayer/opentubex/touchControlsLock.css`),
//! the touch-controls lock of the Shaka player: while locked, the
//! controls are hidden and only a hold-to-unlock button can appear
//! at the bottom of the player.
//!
//! Caller boundary: Vue rendering, the lock and hold state, the
//! Shaka controls, and the custom properties
//! (`--safe-area-inset-bottom`, `--ui-roundness`,
//! `--unlock-hold-duration`) stay with the caller. There is no
//! JavaScript unit test for this stylesheet, so the tests below
//! follow its rules. Preserved quirks: opacity hides the controls
//! as well as visibility, so descendants that make themselves
//! visible again stay hidden; the unlock button's fill grows from
//! the inline-start side (right in RTL) behind the content; and
//! hiding delays the visibility flip until the fade ends.

/// The unlock button's stacking order.
pub const UNLOCK_Z_INDEX: i32 = 20;
/// Minimum distance from the player's block end, and the extra
/// clearance added above the safe-area inset:
/// `max(24px, calc(var(--safe-area-inset-bottom, ...) + 12px))`.
pub const UNLOCK_INSET_BLOCK_END_MIN_PX: f64 = 24.0;
pub const UNLOCK_SAFE_AREA_CLEARANCE_PX: f64 = 12.0;
/// Gap between the button's icon and label.
pub const UNLOCK_GAP_PX: f64 = 8.0;
/// The button's minimum block size; its block padding is zero.
pub const UNLOCK_MIN_BLOCK_PX: f64 = 48.0;
/// Button inline padding, start and end (asymmetric, more room
/// after the label).
pub const UNLOCK_PADDING_INLINE_START_PX: f64 = 18.0;
pub const UNLOCK_PADDING_INLINE_END_PX: f64 = 22.0;
/// Button background opacity (`rgb(0 0 0 / 45%)`) and backdrop
/// blur radius.
pub const UNLOCK_BG_ALPHA: f64 = 0.45;
pub const UNLOCK_BACKDROP_BLUR_PX: f64 = 6.0;
/// Button border width and its white border opacity
/// (`rgb(255 255 255 / 12%)`).
pub const UNLOCK_BORDER_PX: f64 = 1.0;
pub const UNLOCK_BORDER_ALPHA: f64 = 0.12;
/// Corner radius base, scaled by `--ui-roundness`:
/// `calc(24px * var(--ui-roundness))`.
pub const UNLOCK_RADIUS_BASE_PX: f64 = 24.0;
/// Button shadow: `0 2px 8px rgb(0 0 0 / 35%)`.
pub const UNLOCK_SHADOW_OFFSET_BLOCK_PX: f64 = 2.0;
pub const UNLOCK_SHADOW_BLUR_PX: f64 = 8.0;
pub const UNLOCK_SHADOW_ALPHA: f64 = 0.35;
/// Button font size and its icon's font size.
pub const UNLOCK_FONT_PX: f64 = 16.0;
pub const UNLOCK_ICON_FONT_PX: f64 = 20.0;
/// Fade duration for showing and hiding the button; hiding also
/// delays the visibility flip by the same amount.
pub const UNLOCK_FADE_MS: u32 = 200;
/// Opacity of the hold fill (`rgb(255 255 255 / 30%)`), which
/// sits behind the content at `z-index: -1`.
pub const HOLD_FILL_ALPHA: f64 = 0.30;
pub const HOLD_FILL_Z_INDEX: i32 = -1;

/// The button's distance from the player's block end for a given
/// safe-area inset (the caller's `--safe-area-inset-bottom`,
/// itself falling back to `env(safe-area-inset-bottom, 0px)`).
pub fn unlock_inset_block_end_px(safe_area_inset_bottom_px: f64) -> f64 {
    UNLOCK_INSET_BLOCK_END_MIN_PX.max(safe_area_inset_bottom_px + UNLOCK_SAFE_AREA_CLEARANCE_PX)
}

/// The button's corner radius for a given `--ui-roundness`.
pub fn unlock_radius_px(ui_roundness: f64) -> f64 {
    UNLOCK_RADIUS_BASE_PX * ui_roundness
}

/// The button's total inline padding, both sides.
pub fn unlock_padding_inline_total_px() -> f64 {
    UNLOCK_PADDING_INLINE_START_PX + UNLOCK_PADDING_INLINE_END_PX
}

/// The button's opacity: fully opaque only while shown.
pub fn unlock_opacity(shown: bool) -> f64 {
    if shown {
        1.0
    } else {
        0.0
    }
}

/// The controls' opacity while touch controls are locked: zero
/// with `!important`, so descendants cannot re-show themselves.
pub fn locked_controls_opacity(locked: bool) -> Option<f64> {
    if locked {
        Some(0.0)
    } else {
        None
    }
}

/// The hold fill's horizontal scale: it fills the button over
/// `--unlock-hold-duration` while held, and is empty otherwise.
/// Progress is clamped to the fill's range.
pub fn hold_fill_scale_x(holding: bool, progress: f64) -> f64 {
    if holding {
        progress.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

/// The hold fill's transform origin: the inline-start side, which
/// is `right` under `:dir(rtl)` and `left` otherwise.
pub fn hold_fill_origin(rtl: bool) -> &'static str {
    if rtl {
        "right"
    } else {
        "left"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inset_clears_the_safe_area_with_a_floor() {
        assert_eq!(unlock_inset_block_end_px(0.0), 24.0);
        assert_eq!(unlock_inset_block_end_px(12.0), 24.0);
        assert_eq!(unlock_inset_block_end_px(34.0), 46.0);
    }

    #[test]
    fn radius_scales_with_ui_roundness() {
        assert_eq!(unlock_radius_px(1.0), 24.0);
        assert_eq!(unlock_radius_px(0.5), 12.0);
        assert_eq!(unlock_radius_px(0.0), 0.0);
    }

    #[test]
    fn padding_and_opacity_follow_the_rules() {
        assert_eq!(unlock_padding_inline_total_px(), 40.0);
        assert_eq!(unlock_opacity(true), 1.0);
        assert_eq!(unlock_opacity(false), 0.0);
    }

    #[test]
    fn locked_controls_are_forced_transparent() {
        assert_eq!(locked_controls_opacity(true), Some(0.0));
        assert_eq!(locked_controls_opacity(false), None);
    }

    #[test]
    fn hold_fill_grows_from_the_inline_start() {
        assert_eq!(hold_fill_scale_x(true, 0.25), 0.25);
        assert_eq!(hold_fill_scale_x(true, 1.5), 1.0);
        assert_eq!(hold_fill_scale_x(false, 0.25), 0.0);
        assert_eq!(hold_fill_origin(false), "left");
        assert_eq!(hold_fill_origin(true), "right");
    }
}

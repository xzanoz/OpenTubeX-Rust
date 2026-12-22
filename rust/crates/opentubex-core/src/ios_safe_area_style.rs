//! The stylesheet geometry of `iosSafeArea.css`
//! (`src/renderer/helpers/iosSafeArea.css`), the iOS/Capacitor
//! safe-area corrections: rescaled safe-area inset custom
//! properties and the capped inline video player under the tab bar.
//!
//! Caller boundary: the `env()` safe-area values, the Capacitor UI
//! scale, the tab-bar offsets (`--top-nav-sticky-offset`,
//! `--mobile-progress-bar-space`), selector matching (the cap only
//! applies to `.capacitorTabs` players that are not fullscreen,
//! full-window, mini, or shorts players), and rendering stay with
//! the caller. There is no JavaScript unit test for this
//! stylesheet, so the tests below follow its rules. Preserved
//! quirks: WebKit reports physical-point insets even when the
//! layout viewport is scaled, so every inset is divided by
//! `--capacitor-ui-scale`; the player cap leaves a 160px
//! touch-scroll area below it but never goes under 180px; and both
//! player axes are limited together through the aspect ratio so
//! the height cap does not leave side bars.

/// Fallback `--capacitor-ui-scale` when the caller does not set it.
pub const UI_SCALE_FALLBACK: f64 = 1.0;
/// Fallback safe-area inset when `env()` has no value.
pub const INSET_FALLBACK_PX: f64 = 0.0;

/// Floor of the inline player's maximum block size.
pub const INLINE_PLAYER_MIN_MAX_BLOCK_PX: f64 = 180.0;
/// Touch-scroll area left below the inline player and app
/// navigation, subtracted from the small viewport block size.
pub const TOUCH_SCROLL_RESERVE_PX: f64 = 160.0;
/// Fallback `--inline-player-aspect-ratio`: `16 / 9`.
pub const ASPECT_RATIO_FALLBACK: f64 = 16.0 / 9.0;

/// Neutral button text color on iOS instead of link blue.
pub const BUTTON_TEXT_COLOR: &str = "ButtonText";

/// A rescaled safe-area inset custom property:
/// `calc(env(safe-area-inset-*, 0px) / var(--capacitor-ui-scale, 1))`.
/// Applies identically to the top, bottom, left, and right insets.
pub fn safe_area_inset_px(env_inset_px: Option<f64>, capacitor_ui_scale: Option<f64>) -> f64 {
    env_inset_px.unwrap_or(INSET_FALLBACK_PX) / capacitor_ui_scale.unwrap_or(UI_SCALE_FALLBACK)
}

/// The inline player's maximum block size:
/// `max(180px, calc(100svb - var(--top-nav-sticky-offset)
/// - var(--mobile-progress-bar-space) - 160px))`.
pub fn inline_player_max_block_px(
    small_viewport_block_px: f64,
    top_nav_sticky_offset_px: f64,
    mobile_progress_bar_space_px: f64,
) -> f64 {
    INLINE_PLAYER_MIN_MAX_BLOCK_PX.max(
        small_viewport_block_px
            - top_nav_sticky_offset_px
            - mobile_progress_bar_space_px
            - TOUCH_SCROLL_RESERVE_PX,
    )
}

/// The inline player's maximum inline size:
/// `calc(var(--inline-player-max-height) * var(--inline-player-aspect-ratio, 16 / 9))`,
/// limiting both axes together.
pub fn inline_player_max_inline_px(max_block_px: f64, aspect_ratio: Option<f64>) -> f64 {
    max_block_px * aspect_ratio.unwrap_or(ASPECT_RATIO_FALLBACK)
}

/// The inline player's used inline size: `inline-size: 100%` of
/// its container, capped by the aspect-derived maximum. The
/// definite width prevents the startup aspect ratio from narrowing
/// the box; auto inline margins center what remains.
pub fn inline_player_inline_px(
    container_inline_px: f64,
    max_block_px: f64,
    aspect_ratio: Option<f64>,
) -> f64 {
    container_inline_px.min(inline_player_max_inline_px(max_block_px, aspect_ratio))
}

/// One auto inline margin of the centered player.
pub fn inline_player_margin_inline_px(
    container_inline_px: f64,
    max_block_px: f64,
    aspect_ratio: Option<f64>,
) -> f64 {
    (container_inline_px - inline_player_inline_px(container_inline_px, max_block_px, aspect_ratio))
        / 2.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn insets_are_divided_by_the_ui_scale() {
        assert_eq!(safe_area_inset_px(Some(47.0), None), 47.0);
        assert_eq!(safe_area_inset_px(Some(94.0), Some(2.0)), 47.0);
        assert_eq!(safe_area_inset_px(None, Some(2.0)), 0.0);
        assert_eq!(safe_area_inset_px(None, None), 0.0);
    }

    #[test]
    fn player_height_leaves_the_touch_scroll_reserve() {
        assert_eq!(inline_player_max_block_px(800.0, 56.0, 24.0), 560.0);
    }

    #[test]
    fn player_height_never_drops_below_the_floor() {
        assert_eq!(inline_player_max_block_px(400.0, 56.0, 24.0), 180.0);
        assert_eq!(inline_player_max_block_px(420.0, 56.0, 24.0), 180.0);
    }

    #[test]
    fn player_width_follows_the_height_cap_and_aspect() {
        assert_eq!(inline_player_max_inline_px(180.0, None), 320.0);
        assert_eq!(inline_player_max_inline_px(150.0, Some(4.0 / 3.0)), 200.0);
        assert_eq!(inline_player_inline_px(390.0, 180.0, None), 320.0);
        assert_eq!(inline_player_inline_px(300.0, 180.0, None), 300.0);
        assert_eq!(inline_player_margin_inline_px(390.0, 180.0, None), 35.0);
        assert_eq!(inline_player_margin_inline_px(300.0, 180.0, None), 0.0);
    }
}

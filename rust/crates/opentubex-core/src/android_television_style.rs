//! The stylesheet decisions of `androidTelevision.css`
//! (`src/renderer/helpers/androidTelevision.css`), the overscan
//! margins Android TV and Google TV get under `:root.appTelevision`:
//! the 5% safe-area insets, the router view's bottom margin, the
//! inline player's fit-to-screen box, and the full-window
//! controls' clearances.
//!
//! Caller boundary: Vue rendering, the `appTelevision` root class,
//! Capacitor's inset handling, and the theme and player custom
//! properties (`--bg-color`, `--top-nav-sticky-offset`,
//! `--inline-player-aspect-ratio`, the logical safe-area insets)
//! stay with the caller, which supplies the viewport size and
//! player state. There is no JavaScript unit test for this
//! stylesheet, so the tests below follow its rules. Preserved
//! quirks: the insets are `!important` because Capacitor writes
//! the system's (nonexistent on TVs) insets on the root's style,
//! and the inline player's height floor is 180px even when the
//! computed fit is smaller.

/// Overscan margin on every side, as a percentage of the viewport
/// block size (top/bottom, `5vb`) and inline size (left/right,
/// `5vi`).
pub const OVERSCAN_PERCENT: f64 = 5.0;
/// Extra block-end margin the router view keeps above the bottom
/// overscan margin, which the mini player also keeps clear of.
pub const ROUTER_VIEW_MARGIN_EXTRA_PX: f64 = 18.0;
/// The inline player's maximum block size floor.
pub const INLINE_PLAYER_MIN_MAX_BLOCK_PX: f64 = 180.0;
/// Block size reserved below the inline player in its fit
/// calculation, on top of the sticky offset and bottom inset.
pub const INLINE_PLAYER_RESERVED_BLOCK_PX: f64 = 48.0;
/// Fallback `--inline-player-aspect-ratio`: `16 / 9`.
pub const DEFAULT_ASPECT_RATIO: f64 = 16.0 / 9.0;
/// Full-window title overlay inset: the controls already leave the
/// top margin above the title, so only 5px more.
pub const FULLSCREEN_TITLE_INSET_BLOCK_START_PX: f64 = 5.0;
/// Fullscreen actions clearance beyond the safe-area insets.
pub const FULLSCREEN_ACTIONS_INSET_INLINE_END_EXTRA_PX: f64 = 24.0;
pub const FULLSCREEN_ACTIONS_INSET_BLOCK_END_EXTRA_PX: f64 = 82.0;

/// The top/bottom safe-area inset at a viewport block size:
/// `--safe-area-inset-top: 5vb !important` (and bottom alike).
pub fn safe_area_inset_block_px(viewport_block_px: f64) -> f64 {
    viewport_block_px * OVERSCAN_PERCENT / 100.0
}

/// The left/right safe-area inset at a viewport inline size:
/// `--safe-area-inset-left: 5vi !important` (and right alike).
pub fn safe_area_inset_inline_px(viewport_inline_px: f64) -> f64 {
    viewport_inline_px * OVERSCAN_PERCENT / 100.0
}

/// The router view's block-end margin in the tab layout:
/// `calc(18px + var(--safe-area-inset-bottom))`.
pub fn router_view_margin_block_end_px(safe_area_inset_bottom_px: f64) -> f64 {
    ROUTER_VIEW_MARGIN_EXTRA_PX + safe_area_inset_bottom_px
}

/// Whether the fit-to-screen inline player rules apply: every
/// player except fullscreen, full-window, scroll mini player, and
/// shorts (`:not(:fullscreen, .fullWindow, .scrollMiniPlayer,
/// .shortsPlayer)`).
pub fn inline_player_fit_applies(
    fullscreen: bool,
    full_window: bool,
    scroll_mini_player: bool,
    shorts_player: bool,
) -> bool {
    !fullscreen && !full_window && !scroll_mini_player && !shorts_player
}

/// The inline player's maximum block size:
/// `max(180px, calc(100svb - var(--top-nav-sticky-offset)
/// - var(--safe-area-inset-bottom) - 48px))`.
pub fn inline_player_max_block_px(
    viewport_block_px: f64,
    top_nav_sticky_offset_px: f64,
    safe_area_inset_bottom_px: f64,
) -> f64 {
    INLINE_PLAYER_MIN_MAX_BLOCK_PX.max(
        viewport_block_px
            - top_nav_sticky_offset_px
            - safe_area_inset_bottom_px
            - INLINE_PLAYER_RESERVED_BLOCK_PX,
    )
}

/// The inline player's maximum inline size, from its maximum block
/// size and aspect ratio (the `16 / 9` fallback when the caller
/// sets no `--inline-player-aspect-ratio`). The definite
/// `inline-size: 100%` keeps the startup aspect ratio from
/// narrowing the box; the inner player inherits the block cap
/// with `object-fit: contain`.
pub fn inline_player_max_inline_px(max_block_px: f64, aspect_ratio: Option<f64>) -> f64 {
    max_block_px * aspect_ratio.unwrap_or(DEFAULT_ASPECT_RATIO)
}

/// The fullscreen actions' inline-end inset while the dock layout
/// is closed: `calc(24px + var(--safe-area-inset-inline-end))`.
pub fn fullscreen_actions_inset_inline_end_px(safe_area_inset_inline_end_px: f64) -> f64 {
    FULLSCREEN_ACTIONS_INSET_INLINE_END_EXTRA_PX + safe_area_inset_inline_end_px
}

/// The fullscreen actions' block-end inset while the dock layout
/// is closed: `calc(82px + var(--safe-area-inset-bottom))`.
pub fn fullscreen_actions_inset_block_end_px(safe_area_inset_bottom_px: f64) -> f64 {
    FULLSCREEN_ACTIONS_INSET_BLOCK_END_EXTRA_PX + safe_area_inset_bottom_px
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overscan_insets_are_five_percent_of_the_viewport() {
        // A 1920x1080 TV: 54px top/bottom, 96px left/right.
        assert_eq!(safe_area_inset_block_px(1080.0), 54.0);
        assert_eq!(safe_area_inset_inline_px(1920.0), 96.0);
    }

    #[test]
    fn router_view_ends_above_the_bottom_margin() {
        assert_eq!(router_view_margin_block_end_px(54.0), 72.0);
        assert_eq!(router_view_margin_block_end_px(0.0), 18.0);
    }

    #[test]
    fn fit_rules_skip_the_special_players() {
        assert!(inline_player_fit_applies(false, false, false, false));
        assert!(!inline_player_fit_applies(true, false, false, false));
        assert!(!inline_player_fit_applies(false, true, false, false));
        assert!(!inline_player_fit_applies(false, false, true, false));
        assert!(!inline_player_fit_applies(false, false, false, true));
    }

    #[test]
    fn inline_player_height_fits_between_offset_and_margin() {
        assert_eq!(inline_player_max_block_px(1080.0, 60.0, 54.0), 918.0);
        // The 180px floor wins on a short viewport.
        assert_eq!(inline_player_max_block_px(300.0, 60.0, 15.0), 180.0);
    }

    #[test]
    fn inline_player_width_follows_the_aspect_ratio() {
        assert_eq!(inline_player_max_inline_px(918.0, None), 1632.0);
        assert_eq!(inline_player_max_inline_px(900.0, Some(4.0 / 3.0)), 1200.0);
    }

    #[test]
    fn fullscreen_actions_clear_the_margins() {
        assert_eq!(fullscreen_actions_inset_inline_end_px(96.0), 120.0);
        assert_eq!(fullscreen_actions_inset_block_end_px(54.0), 136.0);
    }
}

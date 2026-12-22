//! Stylesheet geometry of
//! `src/renderer/components/FtShakaVideoPlayer/opentubex/fullscreen.css`:
//! fullscreen action dock inset, overlay stacking, side panel and
//! ambient backdrop sizing.
//!
//! Caller boundary: player classes and state, Shaka DOM, applying
//! styles, and custom properties (`--side-panel-width`,
//! `--scrollbar-track-width`, `--safe-area-inset-bottom`,
//! `--sponsorblock-notice-*`, `--ambient-strength`) stay with the
//! caller. Tests follow the stylesheet rules.

pub const ACTIONS_INLINE_END_PX: f64 = 24.0;
pub const ACTIONS_MIN_INLINE_SIZE_PX: f64 = 50.0;
pub const ACTIONS_MIN_INLINE_WITH_SCROLLBAR_BASE_PX: f64 = 54.0;
pub const ACTIONS_EDGE_GAP_PX: f64 = 4.0;
pub const ACTIONS_BLOCK_END_PX: f64 = 82.0;
pub const ACTIONS_PADDING_PX: f64 = 4.0;
pub const ACTIONS_BLUR_PX: f64 = 6.0;
pub const ACTIONS_FADE_MS: u32 = 600;
pub const ACTIONS_Z_INDEX: i32 = 4;
pub const OVERLAY_GAP_PX: f64 = 8.0;
pub const NOTICE_MIN_RESERVE_PX: f64 = 52.0;
pub const NOTICE_EXTRA_PX: f64 = 16.0;
pub const SIDE_PANEL_INSET_PX: f64 = 24.0;
pub const PANEL_SLIDE_OFFSET_PX: f64 = 24.0;
pub const BUTTON_SIZE_PX: f64 = 36.0;
pub const ROW_BASIS_PX: f64 = 52.0;
pub const FONT_SIZE_PX: f64 = 18.0;
pub const AMBIENT_BLUR_MIN_PX: f64 = 24.0;
pub const AMBIENT_BLUR_MAX_PX: f64 = 52.0;
pub const AMBIENT_BLUR_VI: f64 = 4.0;
pub const AMBIENT_OPACITY_FACTOR: f64 = 0.42;
pub const AMBIENT_SATURATE: f64 = 1.05;

/// Action dock inset: 24px, but never so far that the dock's minimum
/// width plus a 4px edge gap no longer fits.
pub fn actions_inset_px(container_px: f64, min_inline_size_px: f64) -> f64 {
    ACTIONS_INLINE_END_PX.min(container_px - min_inline_size_px - ACTIONS_EDGE_GAP_PX)
}

/// With a scrollbar the minimum dock width is 54px plus track width.
pub fn actions_min_inline_size_px(scrollbar_track_px: Option<f64>) -> f64 {
    match scrollbar_track_px {
        Some(track) => ACTIONS_MIN_INLINE_WITH_SCROLLBAR_BASE_PX + track,
        None => ACTIONS_MIN_INLINE_SIZE_PX,
    }
}

/// Dock max width leaves the inset and a 4px gap free.
pub fn actions_max_inline_size_px(container_px: f64, inset_px: f64) -> f64 {
    container_px - inset_px - ACTIONS_EDGE_GAP_PX
}

/// Mobile actions sit 82px above the bottom safe area.
pub fn mobile_actions_block_end_px(safe_bottom_px: f64) -> f64 {
    ACTIONS_BLOCK_END_PX + safe_bottom_px
}

/// SponsorBlock notice reserve: at least 52px, else notice + 16px.
pub fn notice_reserve_px(notice_block_px: f64) -> f64 {
    NOTICE_MIN_RESERVE_PX.max(notice_block_px + NOTICE_EXTRA_PX)
}

/// Mobile overlay max height clears the actions and notice reserve.
pub fn mobile_overlay_max_block_px(
    container_px: f64,
    actions_block_end_px: f64,
    notice_block_px: f64,
) -> f64 {
    container_px - actions_block_end_px - notice_reserve_px(notice_block_px)
}

/// Notice bottom is the larger of its default and the space above the
/// mobile actions plus the 8px overlay gap.
pub fn notice_bottom_px(
    default_bottom_px: f64,
    actions_block_end_px: f64,
    actions_block_size_px: f64,
) -> f64 {
    default_bottom_px.max(actions_block_end_px + actions_block_size_px + OVERLAY_GAP_PX)
}

/// Side panel content is the panel width minus 24px.
pub fn side_panel_content_px(side_panel_width_px: f64) -> f64 {
    side_panel_width_px - SIDE_PANEL_INSET_PX
}

/// Hidden panel slides fully out plus 24px; sign follows the side.
pub fn panel_hidden_translate_percent_px(width_px: f64, inline_end_side: bool) -> f64 {
    if inline_end_side {
        width_px + PANEL_SLIDE_OFFSET_PX
    } else {
        -(width_px + PANEL_SLIDE_OFFSET_PX)
    }
}

/// Dock corner radius is 24px scaled by UI roundness; inner panels 12px.
pub fn dock_border_radius_px(ui_roundness: f64) -> f64 {
    24.0 * ui_roundness
}

pub fn panel_border_radius_px(ui_roundness: f64) -> f64 {
    12.0 * ui_roundness
}

/// Ambient backdrop blur clamps 4vi between 24px and 52px.
pub fn ambient_blur_px(viewport_inline_px: f64) -> f64 {
    (AMBIENT_BLUR_VI / 100.0 * viewport_inline_px).clamp(AMBIENT_BLUR_MIN_PX, AMBIENT_BLUR_MAX_PX)
}

/// Ambient opacity is 0.42 times the ambient strength (default 1).
pub fn ambient_opacity(strength: Option<f64>) -> f64 {
    AMBIENT_OPACITY_FACTOR * strength.unwrap_or(1.0)
}

/// Stacking order of the main fullscreen layers, low to high.
pub const Z_BACKDROP: i32 = -1;
pub const Z_BASE: i32 = 0;
pub const Z_PANEL: i32 = 3;
pub const Z_ACTIONS: i32 = 4;
pub const Z_OVERLAY_LOW: i32 = 7;
pub const Z_OVERLAY: i32 = 8;
pub const Z_TOP: i32 = 9;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn actions_inset_clamps_to_fit() {
        assert_eq!(actions_inset_px(800.0, 50.0), 24.0);
        assert_eq!(actions_inset_px(70.0, 50.0), 16.0);
        assert_eq!(actions_max_inline_size_px(800.0, 24.0), 772.0);
    }

    #[test]
    fn min_size_with_scrollbar() {
        assert_eq!(actions_min_inline_size_px(None), 50.0);
        assert_eq!(actions_min_inline_size_px(Some(12.0)), 66.0);
    }

    #[test]
    fn mobile_geometry() {
        assert_eq!(mobile_actions_block_end_px(0.0), 82.0);
        assert_eq!(mobile_actions_block_end_px(20.0), 102.0);
        assert_eq!(notice_reserve_px(0.0), 52.0);
        assert_eq!(notice_reserve_px(60.0), 76.0);
        assert_eq!(mobile_overlay_max_block_px(700.0, 82.0, 0.0), 566.0);
    }

    #[test]
    fn notice_bottom_takes_max() {
        assert_eq!(notice_bottom_px(100.0, 82.0, 50.0), 140.0);
        assert_eq!(notice_bottom_px(200.0, 82.0, 50.0), 200.0);
    }

    #[test]
    fn panel_geometry() {
        assert_eq!(side_panel_content_px(400.0), 376.0);
        assert_eq!(panel_hidden_translate_percent_px(400.0, true), 424.0);
        assert_eq!(panel_hidden_translate_percent_px(400.0, false), -424.0);
        assert_eq!(dock_border_radius_px(0.5), 12.0);
        assert_eq!(panel_border_radius_px(0.5), 6.0);
    }

    #[test]
    fn ambient_backdrop() {
        assert_eq!(ambient_blur_px(400.0), 24.0);
        assert_eq!(ambient_blur_px(1000.0), 40.0);
        assert_eq!(ambient_blur_px(2000.0), 52.0);
        assert_eq!(ambient_opacity(None), 0.42);
        assert_eq!(ambient_opacity(Some(0.5)), 0.21);
    }

    #[test]
    fn stacking_order() {
        assert!(std::hint::black_box(Z_BACKDROP) < std::hint::black_box(Z_BASE));
        assert!(std::hint::black_box(Z_PANEL) < std::hint::black_box(Z_ACTIONS));
        assert!(std::hint::black_box(Z_ACTIONS) < std::hint::black_box(Z_OVERLAY_LOW));
        assert!(std::hint::black_box(Z_OVERLAY) < std::hint::black_box(Z_TOP));
        assert_eq!(ACTIONS_Z_INDEX, Z_ACTIONS);
    }
}

//! The stylesheet geometry of `shortsPlayer.css`
//! (`src/renderer/components/FtShakaVideoPlayer/opentubex/shortsPlayer.css`),
//! the Shorts player's top controls, seek bar, and fullscreen
//! metadata layout.
//!
//! Caller boundary: Shaka player rendering and controls, dock and
//! metadata state, and theme custom properties (`--primary-color`,
//! `--ui-roundness`, `--shorts-aspect-ratio`, `--shorts-dock-width`,
//! `--side-panel-width`, `--shorts-volume`,
//! `--shorts-quick-playback-rate-bar-opacity`, `--shorts-menu-top`,
//! `--shorts-menu-right`, `--shorts-context-menu-x`,
//! `--shorts-context-menu-y`, `--shorts-metadata-widen-delay`,
//! `--ft-controls-fade`) stay with the caller. No JavaScript unit
//! test covers this stylesheet, so the tests follow its rules.
//! Preserved quirks: top controls fade out over 600ms but in over
//! 150ms, touch (Capacitor tabs) keeps them always visible while
//! hiding the volume control, and fullscreen metadata columns keep
//! a minimum side width of a third of the space beside the dock.

pub const TOP_CONTROLS_Z_INDEX: i32 = 4;
pub const TOP_CONTROLS_PADDING_PX: f64 = 16.0;
pub const TOP_GRADIENT_ALPHA: f64 = 0.38;
pub const FADE_OUT_MS: f64 = 600.0;
pub const FADE_IN_MS: f64 = 150.0;
pub const GROUP_GAP_PX: f64 = 8.0;
pub const CONTROL_SIZE_PX: f64 = 46.0;
pub const CONTROL_BG_ALPHA: f64 = 0.32;
pub const CONTROL_HOVER_BG_ALPHA: f64 = 0.52;
pub const CONTROL_FONT_PX: f64 = 19.0;
pub const CONTROL_BLUR_PX: f64 = 8.0;
pub const CONTROL_SATURATE: f64 = 1.20;
pub const GLASS_BLUR_PX: f64 = 10.0;
pub const GLASS_SATURATE: f64 = 1.15;
pub const VOLUME_RADIUS_BASE_PX: f64 = 24.0;
pub const VOLUME_HOVER_BG_ALPHA: f64 = 0.44;
pub const VOLUME_SLIDER_EXPANDED_PX: f64 = 96.0;
pub const VOLUME_SLIDER_MARGIN_END_PX: f64 = 12.0;
pub const VOLUME_TRACK_ALPHA: f64 = 0.54;
pub const VOLUME_EXPAND_MS: f64 = 160.0;
pub const VOLUME_OPACITY_MS: f64 = 120.0;
pub const CAPTIONS_ICON_PX: f64 = 28.0;
pub const CAPTIONS_SLASH_INLINE_PX: f64 = 25.0;
pub const CAPTIONS_SLASH_BLOCK_PX: f64 = 2.5;
pub const CAPTIONS_SLASH_ROTATE_DEG: f64 = 45.0;
pub const CAPTIONS_SLASH_MS: f64 = 200.0;
pub const QUICK_BAR_INSET_BLOCK_END_PX: f64 = 14.0;
pub const QUICK_BAR_INSET_INLINE_PX: f64 = 16.0;
pub const QUICK_BAR_END_INSET_PHONE_PX: f64 = 58.0;
pub const QUICK_BAR_Z_INDEX: i32 = 2;
pub const QUICK_BAR_FADE_MS: f64 = 50.0;
pub const QUICK_BAR_PADDING_BLOCK_PX: f64 = 2.0;
pub const QUICK_BAR_PADDING_INLINE_PX: f64 = 6.0;
pub const BOTTOM_CONTROLS_HIT_TOP_PX: f64 = -24.0;
pub const SEEK_BAR_BLOCK_PX: f64 = 3.0;
pub const SEEK_BAR_BLOCK_END_PX: f64 = -2.0;
pub const SEEK_BAR_INSET_BASE_PX: f64 = 12.0;
pub const SEEK_BAR_Z_INDEX: i32 = 1;
pub const SEEK_BAR_Z_INDEX_WITH_QUICK_BAR: i32 = 3;
pub const THUMB_MS: f64 = 120.0;
pub const REPLAY_ICON_PX: f64 = 24.0;
pub const MENU_TOP_DEFAULT_PX: f64 = 72.0;
pub const MENU_RIGHT_DEFAULT_PX: f64 = 16.0;
pub const MENU_MAX_INLINE_GAP_PX: f64 = 16.0;
pub const MENU_MAX_BLOCK_GAP_PX: f64 = 88.0;
pub const CONTEXT_MENU_MAX_GAP_PX: f64 = 16.0;
pub const METADATA_Z_INDEX: i32 = 5;
pub const METADATA_MIN_MAX_PX: f64 = 220.0;
pub const METADATA_SIDE_PADDING_BLOCK_END_PX: f64 = 24.0;
pub const METADATA_SIDE_PADDING_INLINE_PX: f64 = 16.0;
pub const METADATA_WIDEN_DELAY_DEFAULT_MS: f64 = 250.0;
pub const LANDSCAPE_PHONE_MAX_HEIGHT_PX: f64 = 600.0;

/// Whether the top controls show: paused, controls shown, or touch
/// (Capacitor tabs, which has no hover to bring them back).
pub fn top_controls_visible(paused: bool, controls_shown: bool, capacitor_tabs: bool) -> bool {
    paused || controls_shown || capacitor_tabs
}

/// Top controls fade duration: 150ms in, 600ms out. Presentation
/// mode changes kill the transition entirely.
pub fn top_controls_fade_ms(visible: bool, presentation_mode_changing: bool) -> f64 {
    if presentation_mode_changing {
        0.0
    } else if visible {
        FADE_IN_MS
    } else {
        FADE_OUT_MS
    }
}

/// The `--ft-controls-fade` value for glass controls: 1 shown,
/// 0 hidden; classic controls fade the whole row instead.
pub fn controls_fade(visible: bool) -> f64 {
    if visible {
        1.0
    } else {
        0.0
    }
}

/// Control background alpha: stronger on hover, focus, or active.
pub fn control_bg_alpha(hover: bool, focus_visible: bool, active: bool) -> f64 {
    if hover || focus_visible || active {
        CONTROL_HOVER_BG_ALPHA
    } else {
        CONTROL_BG_ALPHA
    }
}

/// Volume control background alpha: 32%, 44% hovered or focused.
pub fn volume_bg_alpha(hover: bool, focus_within: bool) -> f64 {
    if hover || focus_within {
        VOLUME_HOVER_BG_ALPHA
    } else {
        CONTROL_BG_ALPHA
    }
}

/// Volume slider inline size and opacity: expanded only while the
/// volume control is hovered or focused within.
pub fn volume_slider(hover: bool, focus_within: bool) -> (f64, f64, f64) {
    if hover || focus_within {
        (VOLUME_SLIDER_EXPANDED_PX, VOLUME_SLIDER_MARGIN_END_PX, 1.0)
    } else {
        (0.0, 0.0, 0.0)
    }
}

/// Volume slider fill share: the `--shorts-volume` percentage of
/// the expanded slider.
pub fn volume_fill_px(volume_share: f64) -> f64 {
    VOLUME_SLIDER_EXPANDED_PX * volume_share
}

/// Captions slash scaleX: full when captions are off, collapsed
/// when the control is active (captions on).
pub fn captions_slash_scale_x(active: bool) -> f64 {
    if active {
        0.0
    } else {
        1.0
    }
}

/// Quick playback rate bar opacity: its custom property normally,
/// full on hover or focus within, and always full in the Capacitor
/// phone layout.
pub fn quick_bar_opacity(
    custom: f64,
    hover: bool,
    focus_within: bool,
    capacitor_phone: bool,
) -> f64 {
    if hover || focus_within || capacitor_phone {
        1.0
    } else {
        custom
    }
}

/// Quick bar end inset in the phone layout: 58px to clear the
/// action rail, except in short landscape where the rail moves
/// beside the player and the plain 16px inset applies.
pub fn quick_bar_end_inset_px(capacitor_phone: bool, landscape: bool, height_px: f64) -> f64 {
    let short_landscape = landscape && height_px <= LANDSCAPE_PHONE_MAX_HEIGHT_PX;
    if capacitor_phone && !short_landscape {
        QUICK_BAR_END_INSET_PHONE_PX
    } else {
        QUICK_BAR_INSET_INLINE_PX
    }
}

/// Seek bar inline inset: 12px scaled by roundness.
pub fn seek_bar_inset_px(ui_roundness: f64) -> f64 {
    SEEK_BAR_INSET_BASE_PX * ui_roundness
}

/// Seek bar z-index: raised above the quick bar row when that row
/// is present as a sibling.
pub fn seek_bar_z_index(has_quick_bar: bool) -> i32 {
    if has_quick_bar {
        SEEK_BAR_Z_INDEX_WITH_QUICK_BAR
    } else {
        SEEK_BAR_Z_INDEX
    }
}

/// Seek thumb opacity and scale: hidden until hover or focus.
pub fn seek_thumb(hover: bool, focus_within: bool) -> (f64, f64) {
    if hover || focus_within {
        (1.0, 1.0)
    } else {
        (0.0, 0.0)
    }
}

/// Fullscreen metadata minimum side width:
/// `min(220px, (100vw - dock) / 3)`, never below zero.
pub fn metadata_min_width_px(viewport_width_px: f64, dock_width_px: f64) -> f64 {
    METADATA_MIN_MAX_PX
        .min((viewport_width_px - dock_width_px) / 3.0)
        .max(0.0)
}

/// Fullscreen video width: the height times the aspect ratio,
/// capped by the viewport minus dock and metadata minimum.
pub fn fullscreen_video_width_px(
    viewport_width_px: f64,
    viewport_height_px: f64,
    dock_width_px: f64,
    aspect_ratio: f64,
) -> f64 {
    let by_height = viewport_height_px * aspect_ratio;
    let by_width =
        viewport_width_px - dock_width_px - metadata_min_width_px(viewport_width_px, dock_width_px);
    by_height.min(by_width).max(0.0)
}

/// Inline start of the fullscreen seek bar and quick bar:
/// `max((100% - video width) / 2, metadata minimum)`.
pub fn fullscreen_bar_start_px(
    container_px: f64,
    video_width_px: f64,
    metadata_min_px: f64,
) -> f64 {
    ((container_px - video_width_px) / 2.0).max(metadata_min_px)
}

/// Metadata column inline size: the viewport minus the dock.
pub fn metadata_inline_px(viewport_width_px: f64, dock_width_px: f64) -> f64 {
    (viewport_width_px - dock_width_px).max(0.0)
}

/// Metadata widen delay: the 250ms default, or 0 while any dock
/// layout is open so the column narrows at once.
pub fn metadata_widen_delay_ms(dock_open: bool) -> f64 {
    if dock_open {
        0.0
    } else {
        METADATA_WIDEN_DELAY_DEFAULT_MS
    }
}

/// Overflow and settings menu max sizes: width minus 16px, height
/// minus 88px, never below zero.
pub fn menu_max_size_px(container_width_px: f64, container_height_px: f64) -> (f64, f64) {
    (
        (container_width_px - MENU_MAX_INLINE_GAP_PX).max(0.0),
        (container_height_px - MENU_MAX_BLOCK_GAP_PX).max(0.0),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn top_controls_visibility_and_fade() {
        assert!(top_controls_visible(true, false, false));
        assert!(top_controls_visible(false, true, false));
        assert!(top_controls_visible(false, false, true));
        assert!(!top_controls_visible(false, false, false));
        assert_eq!(top_controls_fade_ms(true, false), 150.0);
        assert_eq!(top_controls_fade_ms(false, false), 600.0);
        assert_eq!(top_controls_fade_ms(true, true), 0.0);
        assert_eq!(controls_fade(true), 1.0);
        assert_eq!(controls_fade(false), 0.0);
    }

    #[test]
    fn control_and_volume_alphas() {
        assert_eq!(control_bg_alpha(false, false, false), 0.32);
        assert_eq!(control_bg_alpha(true, false, false), 0.52);
        assert_eq!(control_bg_alpha(false, false, true), 0.52);
        assert_eq!(volume_bg_alpha(false, false), 0.32);
        assert_eq!(volume_bg_alpha(false, true), 0.44);
        assert_eq!(volume_slider(true, false), (96.0, 12.0, 1.0));
        assert_eq!(volume_slider(false, false), (0.0, 0.0, 0.0));
        assert_eq!(volume_fill_px(0.5), 48.0);
        assert_eq!(captions_slash_scale_x(true), 0.0);
        assert_eq!(captions_slash_scale_x(false), 1.0);
    }

    #[test]
    fn quick_bar_opacity_and_inset() {
        assert_eq!(quick_bar_opacity(0.0, false, false, false), 0.0);
        assert_eq!(quick_bar_opacity(0.0, true, false, false), 1.0);
        assert_eq!(quick_bar_opacity(0.0, false, false, true), 1.0);
        assert_eq!(quick_bar_end_inset_px(true, false, 800.0), 58.0);
        assert_eq!(quick_bar_end_inset_px(true, true, 600.0), 16.0);
        assert_eq!(quick_bar_end_inset_px(true, true, 601.0), 58.0);
        assert_eq!(quick_bar_end_inset_px(false, false, 800.0), 16.0);
    }

    #[test]
    fn seek_bar_rules() {
        assert_eq!(seek_bar_inset_px(1.0), 12.0);
        assert_eq!(seek_bar_inset_px(0.5), 6.0);
        assert_eq!(seek_bar_z_index(false), 1);
        assert_eq!(seek_bar_z_index(true), 3);
        assert_eq!(seek_thumb(false, false), (0.0, 0.0));
        assert_eq!(seek_thumb(false, true), (1.0, 1.0));
    }

    #[test]
    fn fullscreen_metadata_geometry() {
        assert_eq!(metadata_min_width_px(1200.0, 0.0), 220.0);
        assert_eq!(metadata_min_width_px(600.0, 0.0), 200.0);
        assert_eq!(metadata_min_width_px(900.0, 300.0), 200.0);
        assert_eq!(fullscreen_video_width_px(1200.0, 800.0, 0.0, 0.5625), 450.0);
        assert_eq!(fullscreen_video_width_px(600.0, 800.0, 0.0, 0.5625), 400.0);
        assert_eq!(fullscreen_bar_start_px(1200.0, 450.0, 220.0), 375.0);
        assert_eq!(fullscreen_bar_start_px(600.0, 400.0, 200.0), 200.0);
        assert_eq!(metadata_inline_px(1200.0, 300.0), 900.0);
        assert_eq!(metadata_widen_delay_ms(false), 250.0);
        assert_eq!(metadata_widen_delay_ms(true), 0.0);
    }

    #[test]
    fn menu_max_size() {
        assert_eq!(menu_max_size_px(400.0, 800.0), (384.0, 712.0));
        assert_eq!(menu_max_size_px(10.0, 50.0), (0.0, 0.0));
    }
}

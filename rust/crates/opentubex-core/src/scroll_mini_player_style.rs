//! Stylesheet geometry of `src/renderer/components/FtShakaVideoPlayer/opentubex/scrollMiniPlayer.css`:
//! the scroll mini player, ambient canvases and mobile mini bar.
//!
//! Caller boundary: player state, drag/resize gestures, morph
//! geometry, Shaka controls, theme tokens (`--card-bg-color`,
//! `--primary-*`, `--shape-corner-*`, `--ui-roundness`,
//! `--motion-*`, `--ambient-strength`, `--content-filter`,
//! `--safe-area-*`, `--mobile-nav-*`, `--connection-*`,
//! `--scroll-mini-player-radius`) stay with the caller. No JS
//! unit test covers this stylesheet, so tests follow its rules.
//! Quirks: media controls keep physical sides and LTR direction
//! in RTL, hidden controls stay reachable by keyboard focus, and
//! container queries shrink then stack controls as the player
//! narrows through 320/240/200px.

pub const REPEAT_STATS_GAP_BLOCK_PX: f64 = 12.0;
pub const REPEAT_STATS_GAP_INLINE_PX: f64 = 24.0;
pub const REPEAT_STATS_PADDING_BLOCK_PX: f64 = 12.0;
pub const REPEAT_STATS_PADDING_INLINE_PX: f64 = 16.0;
pub const REPEAT_STATS_RADIUS_BASE_PX: f64 = 8.0;
pub const REPEAT_STATS_FONT_PX: f64 = 14.0;
pub const REPEAT_STATS_MODE_GAP_PX: f64 = 8.0;
pub const REPEAT_STATS_VALUE_GAP_PX: f64 = 6.0;
pub const AMBIENT_INSET_BLOCK_START_PERCENT: f64 = -5.0;
pub const AMBIENT_INSET_INLINE_PERCENT: f64 = -4.0;
pub const AMBIENT_INSET_BLOCK_END_PERCENT: f64 = -9.0;
pub const AMBIENT_INLINE_PERCENT: f64 = 108.0;
pub const AMBIENT_BLOCK_PERCENT: f64 = 114.0;
pub const AMBIENT_OPACITY: f64 = 0.42;
pub const AMBIENT_BLUR_MIN_PX: f64 = 24.0;
pub const AMBIENT_BLUR_VW: f64 = 4.0;
pub const AMBIENT_BLUR_MAX_PX: f64 = 52.0;
pub const AMBIENT_SATURATE: f64 = 1.05;
pub const AMBIENT_LAYOUT_INSET_BLOCK_END_PERCENT: f64 = -32.0;
pub const AMBIENT_LAYOUT_BLOCK_PERCENT: f64 = 137.0;
pub const AMBIENT_LAYOUT_OPACITY: f64 = 0.2;
pub const AMBIENT_LAYOUT_BLUR_MIN_PX: f64 = 32.0;
pub const AMBIENT_LAYOUT_BLUR_VW: f64 = 5.0;
pub const AMBIENT_LAYOUT_BLUR_MAX_PX: f64 = 72.0;
pub const AMBIENT_LAYOUT_SATURATE: f64 = 1.02;
pub const AMBIENT_WIDE_MIN_PX: f64 = 1351.0;
pub const AMBIENT_WIDE_INSET_INLINE_END_PERCENT: f64 = -54.0;
pub const AMBIENT_WIDE_INLINE_PERCENT: f64 = 158.0;
pub const MINI_SHADOW_OFFSET_Y_PX: f64 = 8.0;
pub const MINI_SHADOW_BLUR_PX: f64 = 28.0;
pub const MINI_SHADOW_ALPHA: f64 = 0.45;
pub const ANIMATING_Z: i32 = 150;
pub const MORPH_OVERLAY_Z: i32 = 149;
pub const MOBILE_BAR_SHADOW_OFFSET_Y_PX: f64 = -4.0;
pub const MOBILE_BAR_SHADOW_BLUR_PX: f64 = 18.0;
pub const MOBILE_BAR_SHADOW_ALPHA: f64 = 0.20;
pub const MOBILE_BAR_OVERFLOW_CLIP_MARGIN_PX: f64 = 8.0;
pub const PHONE_MAX_PX: f64 = 680.0;
pub const FLOATING_BAR_SHADOW_1_BLUR_PX: f64 = 16.0;
pub const FLOATING_BAR_SHADOW_1_ALPHA: f64 = 0.24;
pub const FLOATING_BAR_SHADOW_2_BLUR_PX: f64 = 3.0;
pub const FLOATING_BAR_SHADOW_2_ALPHA: f64 = 0.16;
pub const ROUTER_PADDING_MINI_BAR_PX: f64 = 108.0;
pub const ROUTER_PADDING_MINI_BAR_SINGLE_ROW_PX: f64 = 64.0;
pub const MOBILE_PROGRESS_BLOCK_PX: f64 = 16.0;
pub const MOBILE_PROGRESS_LINE_PX: f64 = 2.0;
pub const MOBILE_PROGRESS_LINE_ACTIVE_PX: f64 = 6.0;
pub const MOBILE_PROGRESS_TRACK_MIX: f64 = 0.20;
pub const MOBILE_SEEK_INSET_BLOCK_START_PX: f64 = -8.0;
pub const MOBILE_SEEK_THUMB_PX: f64 = 16.0;
pub const MOBILE_SEEK_THUMB_MARGIN_BLOCK_START_PX: f64 = -5.0;
pub const MOBILE_DETAILS_LEFT_PX: f64 = 100.0;
pub const MOBILE_DETAILS_RIGHT_PX: f64 = 8.0;
pub const MOBILE_DETAILS_RIGHT_DISMISSIBLE_PX: f64 = 56.0;
pub const MOBILE_DETAILS_BLOCK_END_PX: f64 = 48.0;
pub const MOBILE_TITLE_FONT_PX: f64 = 14.0;
pub const MOBILE_TITLE_FONT_WEIGHT: u32 = 600;
pub const MOBILE_UPLOADER_FONT_PX: f64 = 12.0;
pub const MOBILE_UPLOADER_MARGIN_BLOCK_START_PX: f64 = 2.0;
pub const MOBILE_DISMISS_INLINE_PX: f64 = 48.0;
pub const MOBILE_DISMISS_RIGHT_PX: f64 = 4.0;
pub const MOBILE_DISMISS_FONT_PX: f64 = 24.0;
pub const ACTIVE_MIX: f64 = 0.12;
pub const PLAY_PAUSE_MIX: f64 = 0.08;
pub const MOBILE_PLAYBACK_BLOCK_PX: f64 = 48.0;
pub const MOBILE_PLAYBACK_INSET_BLOCK_END_PX: f64 = 4.0;
pub const MOBILE_PLAYBACK_BUTTON_PX: f64 = 48.0;
pub const MOBILE_PLAYBACK_RADIUS_BASE_PX: f64 = 24.0;
pub const MOBILE_PLAYBACK_FONT_PX: f64 = 24.0;
pub const MOBILE_PLAYBACK_GAP_MAX_PX: f64 = 8.0;
pub const MOBILE_PLAYBACK_GAP_RESERVED_PX: f64 = 240.0;
pub const MOBILE_BUTTON_DISABLED_OPACITY: f64 = 0.4;
pub const SINGLE_ROW_DETAILS_LEFT_PX: f64 = 80.0;
pub const SINGLE_ROW_DISMISS_INSET_BLOCK_PX: f64 = 8.0;
pub const SINGLE_ROW_PLAYBACK_INSET_PX: f64 = 8.0;
pub const SINGLE_ROW_PLAYBACK_RIGHT_PX: f64 = 4.0;
pub const SINGLE_ROW_PLAYBACK_RIGHT_DISMISSIBLE_PX: f64 = 52.0;
pub const SINGLE_ROW_UNTITLED_LEFT_PX: f64 = 80.0;
pub const CONTROLS_Z: i32 = 12;
pub const SURFACE_ALPHA: f64 = 0.55;
pub const SURFACE_HOVER_ALPHA: f64 = 0.70;
pub const SURFACE_PRESSED_ALPHA: f64 = 0.78;
pub const STASHED_RADIUS_BASE_PX: f64 = 18.0;
pub const STASHED_POINTER_Z: i32 = 20;
pub const DRAG_HANDLE_INLINE_PX: f64 = 72.0;
pub const DRAG_HANDLE_BLOCK_PX: f64 = 28.0;
pub const DRAG_HANDLE_PILL_INLINE_PX: f64 = 32.0;
pub const DRAG_HANDLE_PILL_BLOCK_PX: f64 = 4.0;
pub const DRAG_HANDLE_PILL_TOP_PX: f64 = 6.0;
pub const DRAG_HANDLE_PILL_RADIUS_BASE_PX: f64 = 999.0;
pub const DRAG_HANDLE_PILL_ALPHA: f64 = 0.70;
pub const DRAG_HANDLE_PILL_LIGHT_BG_ALPHA: f64 = 0.55;
pub const CORNER_BUTTON_PX: f64 = 26.0;
pub const CORNER_BUTTON_FONT_PX: f64 = 12.0;
pub const CORNER_BUTTON_INSET_PX: f64 = 8.0;
pub const CORNER_BUTTON_DETACHED_RIGHT_PX: f64 = 36.0;
pub const CORNER_BUTTON_GAP_PX: f64 = 2.0;
pub const CORNER_BUTTON_Z: i32 = 4;
pub const PLAY_SIZE_PX: f64 = 42.0;
pub const PLAY_SIZE_COMPACT_PX: f64 = 36.0;
pub const SKIP_SIZE_PX: f64 = 32.0;
pub const SKIP_SIZE_COMPACT_PX: f64 = 28.0;
pub const SKIP_GAP_PX: f64 = 6.0;
pub const SKIP_GAP_COMPACT_PX: f64 = 4.0;
pub const BUTTON_ROW_INSET_INLINE_PX: f64 = 8.0;
pub const BUTTON_ROW_BOTTOM_PX: f64 = 16.0;
pub const BUTTON_ROW_BOTTOM_COMPACT_PX: f64 = 12.0;
pub const BUTTON_ROW_Z: i32 = 5;
pub const PLAY_FONT_PX: f64 = 18.0;
pub const PLAY_FONT_COMPACT_PX: f64 = 16.0;
pub const SKIP_FONT_PX: f64 = 13.0;
pub const SKIP_FONT_COMPACT_PX: f64 = 12.0;
pub const SKIP_DISABLED_OPACITY: f64 = 0.5;
pub const VOLUME_SLOT_PX: f64 = 28.0;
pub const COMPACT_INLINE_MAX_PX: f64 = 320.0;
pub const COMPACT_BLOCK_MAX_PX: f64 = 170.0;
pub const SKIP_HIDE_INLINE_MAX_PX: f64 = 240.0;
pub const STACK_INLINE_MAX_PX: f64 = 200.0;
pub const STACK_ROW_GAP_PX: f64 = 8.0;
pub const TITLE_INSET_INLINE_PX: f64 = 8.0;
pub const TITLE_PADDING_BLOCK_PX: f64 = 4.0;
pub const TITLE_PADDING_INLINE_PX: f64 = 10.0;
pub const TITLE_FONT_PX: f64 = 13.0;
pub const TITLE_FONT_COMPACT_PX: f64 = 12.0;
pub const TITLE_FONT_WEIGHT: u32 = 600;
pub const TITLE_LINE_HEIGHT: f64 = 1.3;
pub const TITLE_Z: i32 = 4;
pub const HIDDEN_SCALE: f64 = 0.8;
pub const HIDE_DELAY_S: f64 = 0.35;
pub const PROGRESS_Z: i32 = 3;
pub const PROGRESS_BLOCK_PX: f64 = 12.0;
pub const PROGRESS_LINE_PX: f64 = 3.0;
pub const PROGRESS_LINE_ACTIVE_PX: f64 = 6.0;
pub const PROGRESS_TRACK_ALPHA: f64 = 0.30;
pub const SEEK_THUMB_PX: f64 = 12.0;
pub const VOLUME_MIN_BLOCK_PX: f64 = 28.0;
pub const VOLUME_PADDING_INLINE_PX: f64 = 7.0;
pub const VOLUME_Z: i32 = 3;
pub const VOLUME_Z_COARSE: i32 = 4;
pub const VOLUME_ICON_INLINE_PX: f64 = 14.0;
pub const VOLUME_ICON_FONT_PX: f64 = 13.0;
pub const VOLUME_TRACK_EXPANDED_PX: f64 = 88.0;
pub const VOLUME_TRACK_MARGIN_INLINE_START_PX: f64 = 8.0;
pub const VOLUME_BAR_BLOCK_PX: f64 = 40.0;
pub const RESIZE_HANDLE_PX: f64 = 18.0;
pub const RESIZE_HANDLE_COARSE_PX: f64 = 48.0;
pub const RESIZE_HANDLE_Z: i32 = 3;
pub const RESIZE_HANDLE_ALPHA: f64 = 0.70;
pub const RESIZE_HANDLE_LIGHT_BG_ALPHA: f64 = 0.55;

/// Ambient blur: `clamp(min, vw, max)` against viewport width.
pub fn ambient_blur_px(viewport_px: f64, layout: bool) -> f64 {
    let (min, vw, max) = if layout {
        (
            AMBIENT_LAYOUT_BLUR_MIN_PX,
            AMBIENT_LAYOUT_BLUR_VW,
            AMBIENT_LAYOUT_BLUR_MAX_PX,
        )
    } else {
        (AMBIENT_BLUR_MIN_PX, AMBIENT_BLUR_VW, AMBIENT_BLUR_MAX_PX)
    };
    (viewport_px * vw / 100.0).clamp(min, max)
}
pub fn ambient_opacity(strength: f64, layout: bool) -> f64 {
    (if layout {
        AMBIENT_LAYOUT_OPACITY
    } else {
        AMBIENT_OPACITY
    }) * strength
}
/// Wide layout stretches the layout canvas past 1350px viewport.
pub fn ambient_layout_inline_percent(viewport_px: f64, wide_layout: bool) -> f64 {
    if wide_layout && viewport_px >= AMBIENT_WIDE_MIN_PX {
        AMBIENT_WIDE_INLINE_PERCENT
    } else {
        AMBIENT_INLINE_PERCENT
    }
}

/// Compact controls below 320px inline or 170px block; below
/// 200px inline the portrait rules restore the 42px play size
/// while skips stay 28px.
pub fn compact_controls(inline_px: f64, block_px: f64) -> bool {
    inline_px < COMPACT_INLINE_MAX_PX || block_px < COMPACT_BLOCK_MAX_PX
}
pub fn play_size_px(inline_px: f64, block_px: f64) -> f64 {
    if inline_px < STACK_INLINE_MAX_PX {
        PLAY_SIZE_PX
    } else if compact_controls(inline_px, block_px) {
        PLAY_SIZE_COMPACT_PX
    } else {
        PLAY_SIZE_PX
    }
}
pub fn skip_size_px(inline_px: f64, block_px: f64) -> f64 {
    if compact_controls(inline_px, block_px) {
        SKIP_SIZE_COMPACT_PX
    } else {
        SKIP_SIZE_PX
    }
}
pub fn skip_gap_px(inline_px: f64, block_px: f64) -> f64 {
    if compact_controls(inline_px, block_px) {
        SKIP_GAP_COMPACT_PX
    } else {
        SKIP_GAP_PX
    }
}
pub fn button_row_bottom_px(inline_px: f64, block_px: f64) -> f64 {
    if compact_controls(inline_px, block_px) {
        BUTTON_ROW_BOTTOM_COMPACT_PX
    } else {
        BUTTON_ROW_BOTTOM_PX
    }
}
/// Rewind/forward hide below 240px inline; sides stack below 200.
pub fn skip_display(inline_px: f64) -> &'static str {
    if inline_px < SKIP_HIDE_INLINE_MAX_PX {
        "none"
    } else {
        "flex"
    }
}
pub fn controls_stacked(inline_px: f64) -> bool {
    inline_px < STACK_INLINE_MAX_PX
}

/// Title bottom offset: above the button row, or below the
/// corner buttons when stacked (`top` instead of `bottom`).
pub fn title_bottom_px(inline_px: f64, block_px: f64) -> Option<f64> {
    if controls_stacked(inline_px) {
        None
    } else if compact_controls(inline_px, block_px) {
        Some(BUTTON_ROW_BOTTOM_COMPACT_PX + PLAY_SIZE_COMPACT_PX + 6.0)
    } else {
        Some(BUTTON_ROW_BOTTOM_PX + PLAY_SIZE_PX + 8.0)
    }
}
pub fn title_top_px(inline_px: f64) -> Option<f64> {
    if controls_stacked(inline_px) {
        Some(CORNER_BUTTON_INSET_PX + CORNER_BUTTON_PX + 8.0)
    } else {
        None
    }
}

/// Play/pause is round while paused, a rounded square playing;
/// pressing any control squares it to the medium token.
pub fn play_pause_radius_token(paused: bool, pressed: bool) -> &'static str {
    if pressed {
        "--shape-corner-medium"
    } else if paused {
        "50%"
    } else {
        "--shape-corner-large"
    }
}

/// Auto-hidden controls: invisible and inert, unless keyboard
/// focus is inside, which restores them at full scale.
pub fn hidden_control_opacity(hidden: bool, focus_visible: bool) -> f64 {
    if hidden && !focus_visible {
        0.0
    } else {
        1.0
    }
}
pub fn hidden_control_pointer_events(hidden: bool, focus_visible: bool) -> &'static str {
    if hidden && !focus_visible {
        "none"
    } else {
        "auto"
    }
}
pub fn hidden_play_skip_scale(hidden: bool, focus_visible: bool) -> f64 {
    if hidden && !focus_visible {
        HIDDEN_SCALE
    } else {
        1.0
    }
}

/// Mobile playback gap: `clamp(0, (100% - 240px) / 4, 8px)`.
pub fn mobile_playback_gap_px(container_px: f64) -> f64 {
    ((container_px - MOBILE_PLAYBACK_GAP_RESERVED_PX) / 4.0).clamp(0.0, MOBILE_PLAYBACK_GAP_MAX_PX)
}

/// Single-row details right edge: one 48px slot per button plus
/// 8px, or 56px when the dismiss button also sits there.
pub fn single_row_details_right_px(button_count: u32, dismissible: bool) -> f64 {
    button_count as f64 * MOBILE_PLAYBACK_BUTTON_PX
        + if dismissible {
            56.0
        } else {
            MOBILE_DETAILS_RIGHT_PX
        }
}

/// Progress line thickens while seeking, hovering or focused;
/// the mobile seek thumb only appears while seeking/focused.
pub fn progress_line_px(active: bool, mobile_bar: bool) -> f64 {
    match (mobile_bar, active) {
        (true, true) => MOBILE_PROGRESS_LINE_ACTIVE_PX,
        (true, false) => MOBILE_PROGRESS_LINE_PX,
        (false, true) => PROGRESS_LINE_ACTIVE_PX,
        (false, false) => PROGRESS_LINE_PX,
    }
}
pub fn mobile_seek_thumb_opacity(enabled: bool, seeking_or_focused: bool) -> f64 {
    if enabled && seeking_or_focused {
        1.0
    } else {
        0.0
    }
}

/// Resize handles grow their touch area on coarse pointers
/// without enlarging the visible 18px grip.
pub fn resize_handle_px(coarse_pointer: bool) -> f64 {
    if coarse_pointer {
        RESIZE_HANDLE_COARSE_PX
    } else {
        RESIZE_HANDLE_PX
    }
}

/// Router bottom padding while the mini bar shows.
pub fn router_padding_block_end_px(
    single_row: bool,
    float_gap_px: f64,
    status_space_px: f64,
) -> f64 {
    let base = if single_row {
        ROUTER_PADDING_MINI_BAR_SINGLE_ROW_PX
    } else {
        ROUTER_PADDING_MINI_BAR_PX
    };
    base + float_gap_px + status_space_px
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ambient_blur_clamps_and_opacity_scales() {
        assert_eq!(ambient_blur_px(400.0, false), 24.0);
        assert_eq!(ambient_blur_px(1000.0, false), 40.0);
        assert_eq!(ambient_blur_px(2000.0, false), 52.0);
        assert_eq!(ambient_blur_px(1000.0, true), 50.0);
        assert_eq!(ambient_opacity(0.5, false), 0.21);
        assert_eq!(ambient_layout_inline_percent(1351.0, true), 158.0);
        assert_eq!(ambient_layout_inline_percent(1350.0, true), 108.0);
        assert_eq!(ambient_layout_inline_percent(1600.0, false), 108.0);
    }

    #[test]
    fn compact_thresholds() {
        assert!(!compact_controls(320.0, 170.0));
        assert!(compact_controls(319.0, 200.0));
        assert!(compact_controls(400.0, 169.0));
        assert_eq!(play_size_px(400.0, 200.0), 42.0);
        assert_eq!(play_size_px(300.0, 200.0), 36.0);
        assert_eq!(play_size_px(199.0, 200.0), 42.0);
        assert_eq!(skip_size_px(199.0, 200.0), 28.0);
        assert_eq!(skip_gap_px(400.0, 200.0), 6.0);
        assert_eq!(button_row_bottom_px(300.0, 200.0), 12.0);
        assert_eq!(skip_display(239.0), "none");
        assert_eq!(skip_display(240.0), "flex");
        assert!(controls_stacked(199.0));
        assert!(!controls_stacked(200.0));
    }

    #[test]
    fn title_moves_when_stacked() {
        assert_eq!(title_bottom_px(400.0, 200.0), Some(66.0));
        assert_eq!(title_bottom_px(300.0, 200.0), Some(54.0));
        assert_eq!(title_bottom_px(199.0, 200.0), None);
        assert_eq!(title_top_px(199.0), Some(42.0));
        assert_eq!(title_top_px(400.0), None);
    }

    #[test]
    fn play_pause_shape_and_hidden_focus() {
        assert_eq!(play_pause_radius_token(true, false), "50%");
        assert_eq!(
            play_pause_radius_token(false, false),
            "--shape-corner-large"
        );
        assert_eq!(play_pause_radius_token(true, true), "--shape-corner-medium");
        assert_eq!(hidden_control_opacity(true, false), 0.0);
        assert_eq!(hidden_control_opacity(true, true), 1.0);
        assert_eq!(hidden_control_pointer_events(true, true), "auto");
        assert_eq!(hidden_play_skip_scale(true, false), 0.8);
        assert_eq!(hidden_play_skip_scale(true, true), 1.0);
    }

    #[test]
    fn mobile_bar_geometry() {
        assert_eq!(mobile_playback_gap_px(200.0), 0.0);
        assert_eq!(mobile_playback_gap_px(256.0), 4.0);
        assert_eq!(mobile_playback_gap_px(400.0), 8.0);
        assert_eq!(single_row_details_right_px(3, false), 152.0);
        assert_eq!(single_row_details_right_px(3, true), 200.0);
        assert_eq!(router_padding_block_end_px(false, 8.0, 4.0), 120.0);
        assert_eq!(router_padding_block_end_px(true, 0.0, 0.0), 64.0);
    }

    #[test]
    fn progress_and_handles() {
        assert_eq!(progress_line_px(false, false), 3.0);
        assert_eq!(progress_line_px(true, false), 6.0);
        assert_eq!(progress_line_px(false, true), 2.0);
        assert_eq!(progress_line_px(true, true), 6.0);
        assert_eq!(mobile_seek_thumb_opacity(true, true), 1.0);
        assert_eq!(mobile_seek_thumb_opacity(false, true), 0.0);
        assert_eq!(resize_handle_px(true), 48.0);
        assert_eq!(resize_handle_px(false), 18.0);
    }
}

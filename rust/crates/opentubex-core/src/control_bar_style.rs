//! The stylesheet geometry of `controlBar.css`
//! (`src/renderer/components/FtShakaVideoPlayer/opentubex/controlBar.css`),
//! the Shaka control bar: seek bar, popularity graph, filmstrip,
//! control pills, volume, and toggles.
//!
//! Caller boundary: Shaka Player itself (one documented thin JS
//! bridge), Vue rendering, and theme custom properties (accent
//! color, UI roundness, filmstrip height) stay with the caller.
//! There is no JavaScript unit test for this stylesheet, so the
//! tests below follow its rules. Preserved quirks: the seek bar
//! composites over a fixed dark surface because Shaka resets
//! its background inline, adjacent pills share their 7px inset
//! through a negative margin, and the volume row allocates its
//! expanded width once and reveals it with clipping.

/// Bottom controls block-end padding outside Shorts and classic
/// controls.
pub const BOTTOM_CONTROLS_PADDING_BLOCK_END_PX: f64 = 3.0;
/// Seek bar radius cap and roundness factor; Shaka clips inside
/// 4px transparent top and bottom borders, so the vertical
/// radius adds that border.
pub const SEEKBAR_RADIUS_CAP_PX: f64 = 2.5;
pub const SEEKBAR_RADIUS_FACTOR_PX: f64 = 2.0;
pub const SEEKBAR_BORDER_PX: f64 = 4.0;
/// Seek thumb shadow: 1px offset, 3px blur, 60% black.
pub const SEEK_THUMB_SHADOW_ALPHA: f64 = 0.60;

/// Popularity graph: 40px tall above the seek bar, 40% white,
/// 180ms reveal; thumbnails and filmstrip clear it by 40px.
pub const POPULARITY_GRAPH_HEIGHT_PX: f64 = 40.0;
pub const POPULARITY_GRAPH_ALPHA: f64 = 0.40;
pub const POPULARITY_GRAPH_TRANSITION_MS: u32 = 180;
/// Seek filmstrip: 15px from the bottom, z-index 1, radius 8px
/// by roundness, 60% black; its thumbnail sits 23px plus the
/// strip height from the bottom.
pub const FILMSTRIP_BOTTOM_PX: f64 = 15.0;
pub const FILMSTRIP_Z_INDEX: i32 = 1;
pub const FILMSTRIP_RADIUS_BASE_PX: f64 = 8.0;
pub const FILMSTRIP_BG_ALPHA: f64 = 0.60;
pub const FILMSTRIP_THUMBNAIL_BOTTOM_EXTRA_PX: f64 = 23.0;
/// Frame separator and position marker width; the marker is
/// centered with a -1px margin.
pub const FILMSTRIP_SEPARATOR_PX: f64 = 2.0;
pub const FILMSTRIP_MARKER_PX: f64 = 2.0;
pub const FILMSTRIP_MARKER_MARGIN_PX: f64 = -1.0;
/// Precise-seek hint: inset 8px inline, 6px bottom, radius
/// 10px, 70% black, 12px text, label padding 2px/8px, accent
/// fill rising over 80ms.
pub const FILMSTRIP_HINT_INSET_INLINE_PX: f64 = 8.0;
pub const FILMSTRIP_HINT_BOTTOM_PX: f64 = 6.0;
pub const FILMSTRIP_HINT_RADIUS_PX: f64 = 10.0;
pub const FILMSTRIP_HINT_BG_ALPHA: f64 = 0.70;
pub const FILMSTRIP_HINT_FONT_PX: f64 = 12.0;
pub const FILMSTRIP_HINT_LABEL_PADDING_BLOCK_PX: f64 = 2.0;
pub const FILMSTRIP_HINT_LABEL_PADDING_INLINE_PX: f64 = 8.0;
pub const FILMSTRIP_HINT_TRANSITION_MS: u32 = 80;

/// Control fade duration and pill color alpha.
pub const CONTROL_FADE_MS: u32 = 600;
pub const CONTROL_PILL_ALPHA: f64 = 0.28;
/// Control pill size: 34px, 40px on Capacitor tabs; radius is
/// half the size by UI roundness.
pub const CONTROL_PILL_SIZE_PX: f64 = 34.0;
pub const CONTROL_PILL_SIZE_CAPACITOR_PX: f64 = 40.0;
/// Glass inset inside each click target; adjacent pills share
/// it through a -7px margin so visible gaps stay 7px.
pub const CONTROL_GLASS_INSET_PX: f64 = 7.0;
pub const CONTROL_SHARED_GAP_MARGIN_PX: f64 = -7.0;
/// Glass backdrop blur and saturation.
pub const CONTROL_GLASS_BLUR_PX: f64 = 10.0;
pub const CONTROL_GLASS_SATURATE: f64 = 1.15;
/// Button pill radius base, effectively fully round.
pub const CONTROL_BUTTON_RADIUS_BASE_PX: f64 = 999.0;

/// Volume group and mute button size, mute inline padding 2px;
/// expanding adds 18px inline-end padding and a 100px bar
/// (50px at or below 474px) over 250ms, clipped 24px vertically.
pub const VOLUME_GROUP_SIZE_PX: f64 = 48.0;
pub const MUTE_BUTTON_PADDING_INLINE_PX: f64 = 2.0;
pub const VOLUME_EXPANDED_PADDING_END_PX: f64 = 18.0;
pub const VOLUME_BAR_EXPANDED_PX: f64 = 100.0;
pub const VOLUME_BAR_EXPANDED_NARROW_PX: f64 = 50.0;
pub const VOLUME_NARROW_MAX_WIDTH_PX: f64 = 474.0;
pub const VOLUME_EXPAND_MS: u32 = 250;
pub const VOLUME_CLIP_BLOCK_PX: f64 = 24.0;

/// Playback-rate label inline size, in `ch`.
pub const PLAYBACK_RATE_LABEL_CH: f64 = 6.0;
/// Overflow menu icon rotation when open, and its transition.
pub const OVERFLOW_OPEN_ROTATE_DEG: f64 = 35.0;
pub const OVERFLOW_ICON_TRANSITION_MS: u32 = 220;
/// Voice-over translation progress: z-index 3, 16px top, gap
/// 8px, at most width minus 32px, padding 8px/12px, radius 8px
/// by roundness, 75% black; its spinner pulses to 0.35 opacity
/// over 1.2s.
pub const VOICE_OVER_PROGRESS_Z_INDEX: i32 = 3;
pub const VOICE_OVER_PROGRESS_TOP_PX: f64 = 16.0;
pub const VOICE_OVER_PROGRESS_GAP_PX: f64 = 8.0;
pub const VOICE_OVER_PROGRESS_VIEWPORT_INSET_PX: f64 = 32.0;
pub const VOICE_OVER_PROGRESS_PADDING_BLOCK_PX: f64 = 8.0;
pub const VOICE_OVER_PROGRESS_PADDING_INLINE_PX: f64 = 12.0;
pub const VOICE_OVER_PROGRESS_BG_ALPHA: f64 = 0.75;
pub const VOICE_OVER_PULSE_MIN_OPACITY: f64 = 0.35;
pub const VOICE_OVER_PULSE_MS: u32 = 1200;

/// Caption and mute slash: 26x2.5px at 45 degrees; caption icon
/// fade 160ms, slash 200ms, mute slash 180ms.
pub const TOGGLE_SLASH_INLINE_PX: f64 = 26.0;
pub const TOGGLE_SLASH_BLOCK_PX: f64 = 2.5;
pub const TOGGLE_SLASH_ROTATE_DEG: f64 = 45.0;
pub const CAPTION_ICON_TRANSITION_MS: u32 = 160;
pub const CAPTION_SLASH_TRANSITION_MS: u32 = 200;
pub const MUTE_SLASH_TRANSITION_MS: u32 = 180;
/// Play icon size, morph icon scale outside the pill controls,
/// morph transition, and tooltip offset above the mute button.
pub const PLAY_ICON_FONT_PX: f64 = 24.0;
pub const PLAY_MORPH_SCALE: f64 = 1.08;
pub const PLAY_MORPH_TRANSITION_MS: u32 = 180;
pub const MUTE_TOOLTIP_BOTTOM_PX: f64 = 62.0;

/// Autoplay switch: 36x18px, padding 1px, thumb 16px moving
/// 18px when pressed (mirrored in RTL); overflow-menu margin
/// 14px inline end.
pub const AUTOPLAY_SWITCH_INLINE_PX: f64 = 36.0;
pub const AUTOPLAY_SWITCH_BLOCK_PX: f64 = 18.0;
pub const AUTOPLAY_SWITCH_PADDING_PX: f64 = 1.0;
pub const AUTOPLAY_THUMB_PX: f64 = 16.0;
pub const AUTOPLAY_THUMB_TRAVEL_PX: f64 = 18.0;
pub const AUTOPLAY_OVERFLOW_MARGIN_PX: f64 = 14.0;
/// Controls container stacking while a menu is open, clearing
/// the chapters overlay at z-index 4.
pub const MENU_OPEN_Z_INDEX: i32 = 5;
/// Context menu background alpha and backdrop blur.
pub const CONTEXT_MENU_BG_ALPHA: f64 = 0.52;
pub const CONTEXT_MENU_BLUR_PX: f64 = 14.0;

/// Seek bar inline radius for a UI roundness.
pub fn seekbar_radius_px(ui_roundness: f64) -> f64 {
    SEEKBAR_RADIUS_CAP_PX.min(SEEKBAR_RADIUS_FACTOR_PX * ui_roundness)
}

/// Seek bar vertical radius, including Shaka's clip border.
pub fn seekbar_vertical_radius_px(ui_roundness: f64) -> f64 {
    SEEKBAR_BORDER_PX + seekbar_radius_px(ui_roundness)
}

/// Control pill size on desktop and Capacitor tabs.
pub fn control_pill_size_px(capacitor_tabs: bool) -> f64 {
    if capacitor_tabs {
        CONTROL_PILL_SIZE_CAPACITOR_PX
    } else {
        CONTROL_PILL_SIZE_PX
    }
}

/// Control pill radius for a pill size and UI roundness.
pub fn control_pill_radius_px(pill_size_px: f64, ui_roundness: f64) -> f64 {
    pill_size_px / 2.0 * ui_roundness
}

/// Expanded volume bar width at a player width.
pub fn volume_bar_expanded_px(player_width_px: f64) -> f64 {
    if player_width_px <= VOLUME_NARROW_MAX_WIDTH_PX {
        VOLUME_BAR_EXPANDED_NARROW_PX
    } else {
        VOLUME_BAR_EXPANDED_PX
    }
}

/// Filmstrip thumbnail bottom offset for a strip height.
pub fn filmstrip_thumbnail_bottom_px(filmstrip_height_px: f64) -> f64 {
    FILMSTRIP_THUMBNAIL_BOTTOM_EXTRA_PX + filmstrip_height_px
}

/// Accent fill clip top share of the precise-seek hint label
/// for a progress share: the fill rises from the bottom.
pub fn hint_fill_clip_top_share(progress_share: f64) -> f64 {
    1.0 - progress_share
}

/// Autoplay thumb inline translation for pressed state and
/// text direction.
pub fn autoplay_thumb_x_px(pressed: bool, rtl: bool) -> f64 {
    if !pressed {
        0.0
    } else if rtl {
        -AUTOPLAY_THUMB_TRAVEL_PX
    } else {
        AUTOPLAY_THUMB_TRAVEL_PX
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seekbar_radius_caps() {
        assert_eq!(seekbar_radius_px(1.0), 2.0);
        assert_eq!(seekbar_radius_px(2.0), 2.5);
        assert_eq!(seekbar_radius_px(0.5), 1.0);
        assert_eq!(seekbar_vertical_radius_px(1.0), 6.0);
        assert_eq!(seekbar_vertical_radius_px(2.0), 6.5);
    }

    #[test]
    fn pill_size_and_radius() {
        assert_eq!(control_pill_size_px(false), 34.0);
        assert_eq!(control_pill_size_px(true), 40.0);
        assert_eq!(control_pill_radius_px(34.0, 1.0), 17.0);
        assert_eq!(control_pill_radius_px(40.0, 0.5), 10.0);
    }

    #[test]
    fn volume_bar_narrows_on_small_players() {
        assert_eq!(volume_bar_expanded_px(800.0), 100.0);
        assert_eq!(volume_bar_expanded_px(474.0), 50.0);
        assert_eq!(volume_bar_expanded_px(475.0), 100.0);
    }

    #[test]
    fn filmstrip_hint_and_autoplay_offsets() {
        assert_eq!(filmstrip_thumbnail_bottom_px(90.0), 113.0);
        assert_eq!(hint_fill_clip_top_share(0.25), 0.75);
        assert_eq!(hint_fill_clip_top_share(1.0), 0.0);
        assert_eq!(autoplay_thumb_x_px(false, false), 0.0);
        assert_eq!(autoplay_thumb_x_px(true, false), 18.0);
        assert_eq!(autoplay_thumb_x_px(true, true), -18.0);
    }
}

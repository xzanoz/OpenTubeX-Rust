//! The stylesheet geometry of `playerOverlays.css`
//! (`src/renderer/components/FtShakaVideoPlayer/opentubex/playerOverlays.css`),
//! the player's on-screen overlays: fill-zoom edge glow, value
//! change popup, double-tap seek pill, countdown and picture in
//! picture posters, and the stream recovery notice.
//!
//! Caller boundary: Shaka player DOM, gesture handling, the
//! `--value-change-level` custom property, and theme tokens
//! (`--primary-color`, `--shape-corner-full`, motion tokens) stay
//! with the caller. There is no JavaScript unit test for this
//! stylesheet, so the tests below follow its rules. Preserved
//! quirks: forward seeks get a `+` prefix because Shaka writes
//! rewinds signed but forwards unsigned, and phones drop the
//! popup blur for a lighter scrim with shadowed bold text.

/// Fill-zoom edge glow: 24px bands, white at 65% fading out,
/// pulsing to 0.45 opacity over 900ms when snap is ready.
pub const ZOOM_EDGE_PX: f64 = 24.0;
pub const ZOOM_EDGE_ALPHA: f64 = 0.65;
pub const ZOOM_SNAP_MS: f64 = 900.0;
pub const ZOOM_SNAP_MIN_OPACITY: f64 = 0.45;
pub const ZOOM_EDGE_Z_INDEX: i32 = 2;

/// Value popup top: 5% of the player, clamped 16px..32px; in
/// fullscreen 56px plus the safe-area inset instead.
pub const POPUP_TOP_SHARE: f64 = 0.05;
pub const POPUP_TOP_MIN_PX: f64 = 16.0;
pub const POPUP_TOP_MAX_PX: f64 = 32.0;
pub const POPUP_TOP_FULLSCREEN_PX: f64 = 56.0;
/// Popup box: gap 12px, at most player width minus 32px, at
/// least 48px tall, padding 6px block and 6px/20px inline
/// (20px both sides without icons, swapped when inverted).
pub const POPUP_GAP_PX: f64 = 12.0;
pub const POPUP_MAX_INLINE_INSET_PX: f64 = 32.0;
pub const POPUP_MIN_BLOCK_PX: f64 = 48.0;
pub const POPUP_PADDING_BLOCK_PX: f64 = 6.0;
pub const POPUP_PADDING_INLINE_ICON_PX: f64 = 6.0;
pub const POPUP_PADDING_INLINE_TEXT_PX: f64 = 20.0;
/// Popup surface and text: dark 78% with 16px blur at 1.4
/// saturation, 15px/600, line height 1.25; phones 60% black,
/// no blur, weight 700.
pub const POPUP_BG_ALPHA: f64 = 0.78;
pub const POPUP_BG_ALPHA_PHONE: f64 = 0.60;
pub const POPUP_BLUR_PX: f64 = 16.0;
pub const POPUP_SATURATE: f64 = 1.4;
pub const POPUP_FONT_PX: f64 = 15.0;
pub const POPUP_FONT_WEIGHT: u32 = 600;
pub const POPUP_FONT_WEIGHT_PHONE: u32 = 700;
pub const POPUP_LINE_HEIGHT: f64 = 1.25;
pub const POPUP_SHADOW_OFFSET_Y_PX: f64 = 6.0;
pub const POPUP_SHADOW_BLUR_PX: f64 = 24.0;
pub const POPUP_SHADOW_ALPHA: f64 = 0.28;
/// Enter from scale 0.8, leave to scale 0.92, both from/to
/// opacity 0.
pub const POPUP_ENTER_SCALE: f64 = 0.8;
pub const POPUP_LEAVE_SCALE: f64 = 0.92;

/// Icon badge inside the popup: at least 36px wide, 36px tall,
/// 9px inline padding, 4px gap, 17px icon, popping from 0.7.
pub const POPUP_ICON_MIN_INLINE_PX: f64 = 36.0;
pub const POPUP_ICON_BLOCK_PX: f64 = 36.0;
pub const POPUP_ICON_PADDING_INLINE_PX: f64 = 9.0;
pub const POPUP_ICON_GAP_PX: f64 = 4.0;
pub const POPUP_ICON_FONT_PX: f64 = 17.0;
pub const POPUP_ICON_POP_SCALE: f64 = 0.7;

/// Level indicator: 112px wide (40px minimum), 6px tall, 4px
/// gap between active part and track; the track mixes 38%
/// primary into 14% white.
pub const LEVEL_INLINE_PX: f64 = 112.0;
pub const LEVEL_MIN_INLINE_PX: f64 = 40.0;
pub const LEVEL_BLOCK_PX: f64 = 6.0;
pub const LEVEL_GAP_PX: f64 = 4.0;
pub const LEVEL_TRACK_PRIMARY_MIX: f64 = 0.38;
pub const LEVEL_TRACK_WHITE_ALPHA: f64 = 0.14;
/// Percentage text beside a level keeps a 4ch minimum.
pub const LEVEL_TEXT_MIN_CH: f64 = 4.0;

/// Double-tap seek pill: 20px/700 text, padding 8px/18px,
/// black 50% surface.
pub const SEEK_FONT_PX: f64 = 20.0;
pub const SEEK_FONT_WEIGHT: u32 = 700;
pub const SEEK_PADDING_BLOCK_PX: f64 = 8.0;
pub const SEEK_PADDING_INLINE_PX: f64 = 18.0;
pub const SEEK_BG_ALPHA: f64 = 0.50;

/// Countdown / ended poster image opacity, and the picture in
/// picture message over it: gap 0.5em, padding 16px, white 90%.
pub const POSTER_IMAGE_OPACITY: f64 = 0.35;
pub const PIP_MESSAGE_GAP_EM: f64 = 0.5;
pub const PIP_MESSAGE_PADDING_PX: f64 = 16.0;
pub const PIP_MESSAGE_ALPHA: f64 = 0.90;
/// Picture in picture icon and text scale with the smaller
/// container dimension: icon 18cqmin clamped 32px..96px, text
/// 6cqmin clamped 14px..28px at weight 500.
pub const PIP_ICON_CQMIN: f64 = 18.0;
pub const PIP_ICON_MIN_PX: f64 = 32.0;
pub const PIP_ICON_MAX_PX: f64 = 96.0;
pub const PIP_TEXT_CQMIN: f64 = 6.0;
pub const PIP_TEXT_MIN_PX: f64 = 14.0;
pub const PIP_TEXT_MAX_PX: f64 = 28.0;
pub const PIP_TEXT_FONT_WEIGHT: u32 = 500;

/// Countdown overlay z-index and progress disc: 92px, border
/// white 22%, black 82% fill, ring stroke 4 at white 24%,
/// time 18px/700.
pub const COUNTDOWN_Z_INDEX: i32 = 4;
pub const COUNTDOWN_SIZE_PX: f64 = 92.0;
pub const COUNTDOWN_BORDER_ALPHA: f64 = 0.22;
pub const COUNTDOWN_BG_ALPHA: f64 = 0.82;
pub const COUNTDOWN_RING_STROKE_PX: f64 = 4.0;
pub const COUNTDOWN_RING_TRACK_ALPHA: f64 = 0.24;
pub const COUNTDOWN_TIME_FONT_PX: f64 = 18.0;
pub const COUNTDOWN_TIME_FONT_WEIGHT: u32 = 700;

/// Stream recovery notice: 12px insets, gaps 8px/12px, padding
/// 8px, 14px/20px text, 12px blur at 1.15 saturation, message
/// flex basis 16em clamped to 3 lines.
pub const NOTICE_Z_INDEX: i32 = 5;
pub const NOTICE_INSET_PX: f64 = 12.0;
pub const NOTICE_GAP_ROW_PX: f64 = 8.0;
pub const NOTICE_GAP_COLUMN_PX: f64 = 12.0;
pub const NOTICE_PADDING_PX: f64 = 8.0;
pub const NOTICE_FONT_PX: f64 = 14.0;
pub const NOTICE_LINE_HEIGHT_PX: f64 = 20.0;
pub const NOTICE_BLUR_PX: f64 = 12.0;
pub const NOTICE_SATURATE: f64 = 1.15;
pub const NOTICE_MESSAGE_BASIS_EM: f64 = 16.0;
pub const NOTICE_MESSAGE_MAX_LINES: u32 = 3;
/// Notice icon: 6px padding, 20px, white 12% disc; the error
/// variant is Material's dark error container.
pub const NOTICE_ICON_PADDING_PX: f64 = 6.0;
pub const NOTICE_ICON_FONT_PX: f64 = 20.0;
pub const NOTICE_ICON_BG_ALPHA: f64 = 0.12;
pub const NOTICE_ERROR_ICON_COLOR: &str = "#ffdad6";
pub const NOTICE_ERROR_ICON_BG: &str = "#93000a";
/// Notice tonal buttons: gap 8px, at least 36px tall, padding
/// 8px block and 12px/16px inline, white 14% rising to 22%
/// hover and 26% active, 2px focus outline at 2px offset.
pub const NOTICE_BUTTON_GAP_PX: f64 = 8.0;
pub const NOTICE_BUTTON_MIN_BLOCK_PX: f64 = 36.0;
pub const NOTICE_BUTTON_PADDING_BLOCK_PX: f64 = 8.0;
pub const NOTICE_BUTTON_PADDING_INLINE_START_PX: f64 = 12.0;
pub const NOTICE_BUTTON_PADDING_INLINE_END_PX: f64 = 16.0;
pub const NOTICE_BUTTON_BG_ALPHA: f64 = 0.14;
pub const NOTICE_BUTTON_BG_HOVER_ALPHA: f64 = 0.22;
pub const NOTICE_BUTTON_BG_ACTIVE_ALPHA: f64 = 0.26;
pub const NOTICE_BUTTON_FONT_WEIGHT: u32 = 500;
pub const NOTICE_FOCUS_OUTLINE_PX: f64 = 2.0;
pub const NOTICE_FOCUS_OUTLINE_OFFSET_PX: f64 = 2.0;

/// Popup top offset for a player height; fullscreen leaves room
/// for the title and cutout instead.
pub fn popup_top_px(player_block_px: f64, fullscreen: bool, safe_area_top_px: f64) -> f64 {
    if fullscreen {
        POPUP_TOP_FULLSCREEN_PX + safe_area_top_px
    } else {
        (player_block_px * POPUP_TOP_SHARE).clamp(POPUP_TOP_MIN_PX, POPUP_TOP_MAX_PX)
    }
}

/// Popup maximum inline size for a player width.
pub fn popup_max_inline_px(player_inline_px: f64) -> f64 {
    player_inline_px - POPUP_MAX_INLINE_INSET_PX
}

/// Popup inline padding `(start, end)` for its content order.
pub fn popup_padding_inline_px(has_icons: bool, invert_order: bool) -> (f64, f64) {
    if !has_icons {
        (POPUP_PADDING_INLINE_TEXT_PX, POPUP_PADDING_INLINE_TEXT_PX)
    } else if invert_order {
        (POPUP_PADDING_INLINE_TEXT_PX, POPUP_PADDING_INLINE_ICON_PX)
    } else {
        (POPUP_PADDING_INLINE_ICON_PX, POPUP_PADDING_INLINE_TEXT_PX)
    }
}

/// Active part of the level indicator: the level share of its
/// width. The track starts one gap after it.
pub fn level_active_inline_px(level: f64, width_px: f64) -> f64 {
    level * width_px
}

pub fn level_track_start_px(level: f64, width_px: f64) -> f64 {
    level_active_inline_px(level, width_px) + LEVEL_GAP_PX
}

/// Picture in picture icon / text size for the smaller container
/// dimension in px (1cqmin is 1% of it).
pub fn pip_icon_px(container_min_px: f64) -> f64 {
    (container_min_px * PIP_ICON_CQMIN / 100.0).clamp(PIP_ICON_MIN_PX, PIP_ICON_MAX_PX)
}

pub fn pip_text_px(container_min_px: f64) -> f64 {
    (container_min_px * PIP_TEXT_CQMIN / 100.0).clamp(PIP_TEXT_MIN_PX, PIP_TEXT_MAX_PX)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn popup_top_clamps_to_five_percent() {
        assert_eq!(popup_top_px(200.0, false, 0.0), 16.0);
        assert_eq!(popup_top_px(480.0, false, 0.0), 24.0);
        assert_eq!(popup_top_px(1080.0, false, 0.0), 32.0);
        assert_eq!(popup_top_px(1080.0, true, 24.0), 80.0);
        assert_eq!(popup_max_inline_px(640.0), 608.0);
    }

    #[test]
    fn popup_padding_follows_icons_and_order() {
        assert_eq!(popup_padding_inline_px(true, false), (6.0, 20.0));
        assert_eq!(popup_padding_inline_px(true, true), (20.0, 6.0));
        assert_eq!(popup_padding_inline_px(false, true), (20.0, 20.0));
    }

    #[test]
    fn level_track_starts_after_the_gap() {
        assert_eq!(level_active_inline_px(0.5, 112.0), 56.0);
        assert_eq!(level_track_start_px(0.5, 112.0), 60.0);
        assert_eq!(level_active_inline_px(1.0, 112.0), 112.0);
        assert_eq!(level_track_start_px(0.0, 112.0), 4.0);
    }

    #[test]
    fn pip_sizes_clamp_with_the_container() {
        assert_eq!(pip_icon_px(100.0), 32.0);
        assert_eq!(pip_icon_px(300.0), 54.0);
        assert_eq!(pip_icon_px(800.0), 96.0);
        assert_eq!(pip_text_px(100.0), 14.0);
        assert_eq!(pip_text_px(300.0), 18.0);
        assert_eq!(pip_text_px(800.0), 28.0);
    }
}

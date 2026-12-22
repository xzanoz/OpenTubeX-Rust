//! Stylesheet geometry of
//! `src/renderer/components/FtShakaVideoPlayer/FtShakaVideoPlayer.css`:
//! player sizing, center buttons, overlays, SponsorBlock notices and
//! markers, fullscreen title, chapter preview, and full-window mode.
//!
//! Caller boundary: Shaka Player's DOM and controls, Vue rendering,
//! theme custom properties (`--primary-color`, `--ui-roundness`,
//! `--shape-corner-large`, `--app-font-family`, safe-area insets),
//! and JS-set values (`--sponsorblock-*`, `--marker-*`,
//! `--ft-chapter-preview-*`, `--connection-status-space`) stay with
//! the caller. No JavaScript unit test covers this stylesheet, so
//! tests follow its rules. Preserved quirks: the player keeps UI
//! density 1 at every setting, bottom controls are forced LTR, and
//! center buttons have no tooltip or dark circle except play/pause.

/// Player UI density is pinned, also in the mini player.
pub const UI_DENSITY: f64 = 1.0;
/// Docked side panel width: `min(clamp(260px, 40%, 440px), 100%)`.
pub const SIDE_PANEL_MIN_PX: f64 = 260.0;
pub const SIDE_PANEL_SHARE: f64 = 0.40;
pub const SIDE_PANEL_MAX_PX: f64 = 440.0;
/// Inline and scroll-mini-player radius bases, times UI roundness.
pub const INLINE_RADIUS_BASE_PX: f64 = 12.0;
pub const SCROLL_MINI_RADIUS_BASE_PX: f64 = 10.0;
/// Notice surface gradient angle and stops, base color alpha.
pub const NOTICE_GRADIENT_ANGLE_DEG: f64 = 145.0;
pub const NOTICE_GRADIENT_START_ALPHA: f64 = 0.08;
pub const NOTICE_GRADIENT_END_ALPHA: f64 = 0.02;
pub const NOTICE_BASE_ALPHA: f64 = 0.82;
/// Inline player (not fullscreen, full window, mini, or shorts)
/// maximum block size as a share of viewport height (`80vh`).
pub const INLINE_MAX_BLOCK_VIEWPORT_SHARE: f64 = 0.80;
/// Center buttons: `clamp(48px, 12.5%, 80px)` play,
/// `clamp(40px, 10%, 64px)` skip, `clamp(8px, 3%, 32px)` gap.
pub const CENTER_PLAY_MIN_PX: f64 = 48.0;
pub const CENTER_PLAY_SHARE: f64 = 0.125;
pub const CENTER_PLAY_MAX_PX: f64 = 80.0;
pub const CENTER_SKIP_MIN_PX: f64 = 40.0;
pub const CENTER_SKIP_SHARE: f64 = 0.10;
pub const CENTER_SKIP_MAX_PX: f64 = 64.0;
pub const CENTER_GAP_MIN_PX: f64 = 8.0;
pub const CENTER_GAP_SHARE: f64 = 0.03;
pub const CENTER_GAP_MAX_PX: f64 = 32.0;
/// Capacitor center buttons are fixed size with a fixed gap.
pub const CAPACITOR_CENTER_PLAY_PX: f64 = 64.0;
pub const CAPACITOR_CENTER_SKIP_PX: f64 = 48.0;
pub const CAPACITOR_CENTER_GAP_PX: f64 = 8.0;
/// Grid columns of skip-previous, play, and skip-next (1-based).
pub const SKIP_PREVIOUS_COLUMN: u32 = 2;
pub const PLAY_COLUMN: u32 = 3;
pub const SKIP_NEXT_COLUMN: u32 = 4;
/// Play button circle alpha, resting and hovered.
pub const PLAY_CIRCLE_ALPHA: f64 = 0.20;
pub const PLAY_CIRCLE_HOVER_ALPHA: f64 = 0.30;
/// Center icon drop shadow blur and alpha.
pub const CENTER_ICON_SHADOW_BLUR_PX: f64 = 6.0;
pub const CENTER_ICON_SHADOW_ALPHA: f64 = 0.60;
/// Hidden-controls fade: opacity duration, and how long buttons stay
/// tappable into it (first half).
pub const CONTROLS_FADE_MS: f64 = 600.0;
pub const CONTROLS_TAPPABLE_MS: f64 = 300.0;
/// Player resize and mirror transitions; mirrored rotate angle.
pub const PLAYER_INLINE_TRANSITION_MS: f64 = 250.0;
pub const PLAYER_TRANSFORM_TRANSITION_MS: f64 = 200.0;
pub const MIRRORED_ROTATE_Y_DEG: f64 = 180.0;
/// Paid promotion badge insets, opacity, and the raised inset that
/// clears the fullscreen title.
pub const PAID_PROMOTION_INSET_BLOCK_PX: f64 = 12.0;
pub const PAID_PROMOTION_INSET_INLINE_PX: f64 = 8.0;
pub const PAID_PROMOTION_RAISED_INSET_BLOCK_PX: f64 = 65.0;
pub const PAID_PROMOTION_OPACITY: f64 = 0.82;
pub const PAID_PROMOTION_TRANSITION_MS: f64 = 150.0;
pub const PAID_PROMOTION_MOVE_DELAY_MS: f64 = 450.0;
/// Focus ring width and its negative offset.
pub const FOCUS_RING_PX: f64 = 3.0;
pub const FOCUS_RING_OFFSET_PX: f64 = -3.0;
/// Sixteen-by-nine helper aspect ratio.
pub const ASPECT_RATIO_16_9: f64 = 16.0 / 9.0;
/// Stats overlay inset, padding, radius base, line height, alpha.
pub const STATS_INSET_PX: f64 = 5.0;
pub const STATS_PADDING_PX: f64 = 10.0;
pub const STATS_RADIUS_BASE_PX: f64 = 5.0;
pub const STATS_LINE_HEIGHT_EM: f64 = 1.4;
pub const STATS_ALPHA: f64 = 0.70;
pub const STATS_Z_INDEX: i32 = 2;
/// Fade transition duration for stats and similar overlays.
pub const FADE_TRANSITION_MS: f64 = 500.0;
/// Offline notice insets, gap, padding, blur, and saturation.
pub const OFFLINE_INSET_PX: f64 = 16.0;
pub const OFFLINE_GAP_PX: f64 = 12.0;
pub const OFFLINE_PADDING_BLOCK_PX: f64 = 12.0;
pub const OFFLINE_PADDING_INLINE_START_PX: f64 = 12.0;
pub const OFFLINE_PADDING_INLINE_END_PX: f64 = 20.0;
pub const OFFLINE_BLUR_PX: f64 = 12.0;
pub const OFFLINE_SATURATE: f64 = 1.15;
pub const OFFLINE_ICON_PADDING_PX: f64 = 8.0;
pub const OFFLINE_ICON_FONT_PX: f64 = 24.0;
pub const OFFLINE_TITLE_FONT_PX: f64 = 16.0;
pub const OFFLINE_TITLE_FONT_WEIGHT: u32 = 500;
pub const OFFLINE_TITLE_LINE_PX: f64 = 24.0;
pub const OFFLINE_SUBTITLE_FONT_PX: f64 = 14.0;
pub const OFFLINE_SUBTITLE_LINE_PX: f64 = 20.0;
pub const OFFLINE_SUBTITLE_ALPHA: f64 = 0.72;
/// Skipped-segments stack: end inset share, gap, z-index, and the
/// default bottom `max(15%, 46px + 2.5% + 3%)` of player height.
pub const SKIPPED_INSET_INLINE_END_SHARE: f64 = 0.02;
pub const SKIPPED_GAP_PX: f64 = 10.0;
pub const SKIPPED_Z_INDEX: i32 = 3;
pub const SKIPPED_BOTTOM_SHARE: f64 = 0.15;
pub const SKIPPED_BOTTOM_CONTROLS_PX: f64 = 46.0;
pub const SKIPPED_BOTTOM_EXTRA_SHARE: f64 = 0.055;
/// Skipped segment card minimum width cap, viewport gutter, padding,
/// radius base, and background alpha.
pub const SKIPPED_CARD_MAX_MIN_PX: f64 = 320.0;
pub const SKIPPED_CARD_VIEWPORT_GUTTER_PX: f64 = 32.0;
pub const SKIPPED_CARD_PADDING_BLOCK_PX: f64 = 10.0;
pub const SKIPPED_CARD_PADDING_INLINE_PX: f64 = 12.0;
pub const SKIPPED_CARD_RADIUS_BASE_PX: f64 = 10.0;
pub const SKIPPED_CARD_ALPHA: f64 = 0.96;
/// Up-next prompt shares the card width cap; title type and clamp.
pub const UP_NEXT_TITLE_FONT_PX: f64 = 13.0;
pub const UP_NEXT_TITLE_LINE_HEIGHT: f64 = 1.35;
pub const UP_NEXT_TITLE_LINE_CLAMP: u32 = 2;
/// SponsorBlock submission wrapper bottom and width limits.
pub const SUBMISSION_BOTTOM_SHARE: f64 = 0.16;
pub const SUBMISSION_BOTTOM_CONTROLS_PX: f64 = 50.0;
pub const SUBMISSION_MIN_MAX_PX: f64 = 420.0;
pub const SUBMISSION_GUTTER_PX: f64 = 16.0;
pub const SUBMISSION_Z_INDEX: i32 = 4;
pub const SUBMISSION_NARROW_MAX_PX: f64 = 400.0;
pub const SUBMISSION_NARROW_INSET_INLINE_PX: f64 = 8.0;
/// Seek bar marker width and shading alphas (played, buffered).
pub const MARKER_WIDTH_PX: f64 = 2.0;
pub const MARKER_PLAYED_ALPHA: f64 = 0.35;
pub const MARKER_BUFFERED_ALPHA: f64 = 0.15;
pub const CHAPTER_MARKER_OPACITY: f64 = 0.6;
/// Fullscreen title: font, line height, weight, padding, radius
/// base, insets, and maximum width gutter.
pub const FULLSCREEN_TITLE_FONT_PX: f64 = 28.0;
pub const FULLSCREEN_TITLE_LINE_HEIGHT: f64 = 1.3;
pub const FULLSCREEN_TITLE_FONT_WEIGHT: u32 = 600;
pub const FULLSCREEN_TITLE_PADDING_BLOCK_PX: f64 = 8.0;
pub const FULLSCREEN_TITLE_PADDING_INLINE_PX: f64 = 12.0;
pub const FULLSCREEN_TITLE_RADIUS_BASE_PX: f64 = 12.0;
pub const FULLSCREEN_TITLE_INSET_PX: f64 = 5.0;
pub const FULLSCREEN_TITLE_MAX_WIDTH_GUTTER_PX: f64 = 10.0;
pub const FULLSCREEN_TITLE_Z_INDEX: i32 = 4;
/// Viewport widths where the title shrinks to `large` and where the
/// theatre button disappears.
pub const TITLE_SMALL_MAX_PX: f64 = 1000.0;
pub const THEATRE_HIDDEN_MAX_PX: f64 = 1350.0;
/// Skip button icon size in the controls panel.
pub const SKIP_ICON_FONT_PX: f64 = 32.0;
/// Full-window stacking order.
pub const FULL_WINDOW_Z_INDEX: i32 = 1000;
/// Chapter preview: width cap, padding, radius base, type, z-index,
/// default line clamp, and background alpha.
pub const CHAPTER_PREVIEW_MAX_PX: f64 = 320.0;
pub const CHAPTER_PREVIEW_PADDING_BLOCK_PX: f64 = 6.0;
pub const CHAPTER_PREVIEW_PADDING_INLINE_PX: f64 = 12.0;
pub const CHAPTER_PREVIEW_RADIUS_BASE_PX: f64 = 15.0;
pub const CHAPTER_PREVIEW_FONT_PX: f64 = 13.0;
pub const CHAPTER_PREVIEW_LINE_PX: f64 = 17.0;
pub const CHAPTER_PREVIEW_Z_INDEX: i32 = 11;
pub const CHAPTER_PREVIEW_DEFAULT_LINES: u32 = 3;
pub const CHAPTER_PREVIEW_ALPHA: f64 = 0.67;
/// Reduced-transparency overlay alpha.
pub const REDUCED_TRANSPARENCY_ALPHA: f64 = 0.90;

fn clamp_px(value: f64, min: f64, max: f64) -> f64 {
    value.clamp(min, max)
}

/// Docked side panel width inside a player of the given width.
pub fn side_panel_width_px(player_inline_px: f64) -> f64 {
    clamp_px(
        SIDE_PANEL_SHARE * player_inline_px,
        SIDE_PANEL_MIN_PX,
        SIDE_PANEL_MAX_PX,
    )
    .min(player_inline_px)
}

/// Inline player maximum block size for a viewport height.
pub fn inline_max_block_px(viewport_block_px: f64) -> f64 {
    INLINE_MAX_BLOCK_VIEWPORT_SHARE * viewport_block_px
}

/// Center play button size at a player width.
pub fn center_play_size_px(player_inline_px: f64) -> f64 {
    clamp_px(
        CENTER_PLAY_SHARE * player_inline_px,
        CENTER_PLAY_MIN_PX,
        CENTER_PLAY_MAX_PX,
    )
}

/// Center skip button size at a player width.
pub fn center_skip_size_px(player_inline_px: f64) -> f64 {
    clamp_px(
        CENTER_SKIP_SHARE * player_inline_px,
        CENTER_SKIP_MIN_PX,
        CENTER_SKIP_MAX_PX,
    )
}

/// Center buttons column gap at a player width.
pub fn center_gap_px(player_inline_px: f64) -> f64 {
    clamp_px(
        CENTER_GAP_SHARE * player_inline_px,
        CENTER_GAP_MIN_PX,
        CENTER_GAP_MAX_PX,
    )
}

/// Total width of the three center buttons and their two gaps; the
/// outer `1fr` columns split the leftover, keeping play centered
/// even when only one adjacent video is available.
pub fn center_buttons_total_px(player_inline_px: f64) -> f64 {
    center_play_size_px(player_inline_px)
        + 2.0 * center_skip_size_px(player_inline_px)
        + 2.0 * center_gap_px(player_inline_px)
}

/// Paid promotion badge block inset: raised only in fullscreen or
/// full window with controls shown and the title not hidden.
pub fn paid_promotion_inset_block_px(fullscreen_or_full_window: bool, title_visible: bool) -> f64 {
    if fullscreen_or_full_window && title_visible {
        PAID_PROMOTION_RAISED_INSET_BLOCK_PX
    } else {
        PAID_PROMOTION_INSET_BLOCK_PX
    }
}

/// Skipped-segments stack bottom offset for a player height.
pub fn skipped_bottom_px(player_block_px: f64) -> f64 {
    (SKIPPED_BOTTOM_SHARE * player_block_px)
        .max(SKIPPED_BOTTOM_CONTROLS_PX + SKIPPED_BOTTOM_EXTRA_SHARE * player_block_px)
}

/// SponsorBlock submission wrapper bottom offset.
pub fn submission_bottom_px(player_block_px: f64) -> f64 {
    (SUBMISSION_BOTTOM_SHARE * player_block_px)
        .max(SUBMISSION_BOTTOM_CONTROLS_PX + SKIPPED_BOTTOM_EXTRA_SHARE * player_block_px)
}

/// Skipped segment card minimum width for a viewport width.
pub fn skipped_card_min_width_px(viewport_inline_px: f64) -> f64 {
    SKIPPED_CARD_MAX_MIN_PX.min(viewport_inline_px - SKIPPED_CARD_VIEWPORT_GUTTER_PX)
}

/// SponsorBlock marker played-end share: how far playback has
/// crossed the marker, clamped to the marker, as in
/// `clamp(0%, (played - start) / width * 100%, 100%)`. A zero-width
/// marker yields 0 rather than the CSS invalid-at-computed-time
/// fallback, which the caller handles.
pub fn marker_crossed_share(position: f64, marker_start: f64, marker_width: f64) -> f64 {
    if marker_width == 0.0 {
        return 0.0;
    }
    ((position - marker_start) / marker_width).clamp(0.0, 1.0)
}

/// Marker buffered span: starts no earlier than the played end and
/// ends no earlier than its start, matching the nested `max()`.
pub fn marker_buffered_span(
    played: f64,
    buffered_start: f64,
    buffered_end: f64,
    marker_start: f64,
    marker_width: f64,
) -> (f64, f64) {
    let played_end = marker_crossed_share(played, marker_start, marker_width);
    let start = played_end.max(marker_crossed_share(
        buffered_start,
        marker_start,
        marker_width,
    ));
    let end = start.max(marker_crossed_share(
        buffered_end,
        marker_start,
        marker_width,
    ));
    (start, end)
}

/// Whether the theatre button is hidden at a viewport width.
pub fn theatre_hidden(viewport_inline_px: f64) -> bool {
    viewport_inline_px <= THEATRE_HIDDEN_MAX_PX
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn side_panel_clamps_and_never_exceeds_player() {
        assert_eq!(side_panel_width_px(500.0), 260.0);
        assert_eq!(side_panel_width_px(800.0), 320.0);
        assert_eq!(side_panel_width_px(2000.0), 440.0);
        assert_eq!(side_panel_width_px(200.0), 200.0);
    }

    #[test]
    fn center_buttons_clamp_with_player_width() {
        assert_eq!(center_play_size_px(320.0), 48.0);
        assert_eq!(center_play_size_px(512.0), 64.0);
        assert_eq!(center_play_size_px(2000.0), 80.0);
        assert_eq!(center_skip_size_px(512.0), 51.2);
        assert_eq!(center_gap_px(512.0), 15.36);
        assert_eq!(center_buttons_total_px(512.0), 64.0 + 102.4 + 30.72);
    }

    #[test]
    fn notice_bottoms_take_the_larger_term() {
        assert_eq!(skipped_bottom_px(400.0), 68.0);
        assert_eq!(skipped_bottom_px(1000.0), 150.0);
        assert_eq!(submission_bottom_px(400.0), 72.0);
        assert_eq!(submission_bottom_px(1000.0), 160.0);
        assert_eq!(skipped_card_min_width_px(300.0), 268.0);
        assert_eq!(skipped_card_min_width_px(1000.0), 320.0);
    }

    #[test]
    fn marker_span_clamps_and_orders() {
        assert_eq!(marker_crossed_share(5.0, 10.0, 20.0), 0.0);
        assert_eq!(marker_crossed_share(20.0, 10.0, 20.0), 0.5);
        assert_eq!(marker_crossed_share(50.0, 10.0, 20.0), 1.0);
        assert_eq!(marker_crossed_share(20.0, 10.0, 0.0), 0.0);
        assert_eq!(
            marker_buffered_span(20.0, 15.0, 25.0, 10.0, 20.0),
            (0.5, 0.75)
        );
    }

    #[test]
    fn badge_and_theatre_rules() {
        assert_eq!(paid_promotion_inset_block_px(true, true), 65.0);
        assert_eq!(paid_promotion_inset_block_px(true, false), 12.0);
        assert_eq!(paid_promotion_inset_block_px(false, true), 12.0);
        assert!(theatre_hidden(1350.0));
        assert!(!theatre_hidden(1351.0));
        assert_eq!(inline_max_block_px(900.0), 720.0);
    }
}

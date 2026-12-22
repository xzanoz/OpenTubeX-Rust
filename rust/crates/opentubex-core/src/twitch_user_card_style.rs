//! The stylesheet geometry of `TwitchUserCard.css`
//! (`src/renderer/views/ExternalMedia/TwitchUserCard.css`), the
//! Twitch user profile card shown over chat.
//!
//! Caller boundary: Vue rendering, the user data and badges,
//! scrolling, and the theme custom properties
//! (`--live-chat-padding-inline`, `--side-nav-hover-color` and
//! friends, `--secondary-text-color`, `--primary-text-color`,
//! `--accent-color`, `--shape-corner-medium`,
//! `--shape-corner-full`, `--scrollbar-track-width`,
//! `--motion-fast-effects`, `--motion-fast-spatial`) stay with
//! the caller. There is no JavaScript unit test for this
//! stylesheet, so the tests below follow its rules. Preserved
//! quirks: the back button is round until pressed, when its
//! radius becomes the medium corner token, and the content
//! keeps an 8px end padding when no scrollbar width token is
//! set.

/// Gap between the card's stacked sections.
pub const CARD_GAP_PX: f64 = 4.0;
/// Header gap between back button, avatar, and names.
pub const HEADER_GAP_PX: f64 = 10.0;
/// Header space below its row, above the divider.
pub const HEADER_PADDING_BLOCK_END_PX: f64 = 6.0;
/// Header divider width.
pub const HEADER_BORDER_PX: f64 = 1.0;
/// Avatar size, square and round.
pub const AVATAR_SIZE_PX: f64 = 40.0;
/// Back button padding on every side.
pub const BACK_PADDING_PX: f64 = 10.0;
/// Back button font size; its line height is `1em`.
pub const BACK_FONT_PX: f64 = 20.0;
/// Badge size, square, and the gap between badges.
pub const BADGE_SIZE_PX: f64 = 18.0;
pub const BADGES_GAP_PX: f64 = 4.0;
/// Block margin around the badges and facts lists.
pub const LIST_MARGIN_BLOCK_PX: f64 = 6.0;
/// Gap inside one fact row, and between action buttons.
pub const FACT_GAP_PX: f64 = 8.0;
pub const ACTIONS_GAP_PX: f64 = 8.0;
/// Block margin around the actions row.
pub const ACTIONS_MARGIN_BLOCK_PX: f64 = 10.0;
/// Channel link padding, block and inline.
pub const CHANNEL_PADDING_BLOCK_PX: f64 = 6.0;
pub const CHANNEL_PADDING_INLINE_PX: f64 = 12.0;
/// Heading margins, block start and end.
pub const HEADING_MARGIN_BLOCK_START_PX: f64 = 12.0;
pub const HEADING_MARGIN_BLOCK_END_PX: f64 = 2.0;
/// Fallback end padding of the scrolling content when
/// `--scrollbar-track-width` is unset.
pub const CONTENT_PADDING_INLINE_END_FALLBACK_PX: f64 = 8.0;
/// Fallback channel link radius when `--shape-corner-full` is
/// unset.
pub const CHANNEL_RADIUS_FALLBACK_PX: f64 = 999.0;

/// The back button's outer size: its 1em line box plus padding
/// on both sides.
pub fn back_button_size_px() -> f64 {
    BACK_FONT_PX + 2.0 * BACK_PADDING_PX
}

/// The back button's radius token: round (`50%`) normally, the
/// medium corner token while pressed.
pub fn back_radius_token(active: bool) -> &'static str {
    if active {
        "--shape-corner-medium"
    } else {
        "50%"
    }
}

/// The back button's background token by state: pressed wins
/// over hover or focus.
pub fn back_background_token(hover_or_focus: bool, active: bool) -> &'static str {
    if active {
        "--side-nav-active-color"
    } else if hover_or_focus {
        "--side-nav-hover-color"
    } else {
        "transparent"
    }
}

/// Content end padding: the scrollbar track width when the
/// token is set, else the 8px fallback.
pub fn content_padding_inline_end_px(scrollbar_track_width_px: Option<f64>) -> f64 {
    scrollbar_track_width_px.unwrap_or(CONTENT_PADDING_INLINE_END_FALLBACK_PX)
}

/// Inline padding of the card itself: only the fullscreen chat
/// variant pads it, by the live chat token.
pub fn card_padding_inline_token(fullscreen_chat: bool) -> Option<&'static str> {
    if fullscreen_chat {
        Some("--live-chat-padding-inline")
    } else {
        None
    }
}

/// How many badges fit one row: as many badge-plus-gap units
/// as fit, at least one.
pub fn badges_per_row(container_inline_px: f64) -> u32 {
    let fit = ((container_inline_px + BADGES_GAP_PX) / (BADGE_SIZE_PX + BADGES_GAP_PX)).floor();
    (fit as u32).max(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn back_button_is_a_40px_circle_until_pressed() {
        assert_eq!(back_button_size_px(), 40.0);
        assert_eq!(back_radius_token(false), "50%");
        assert_eq!(back_radius_token(true), "--shape-corner-medium");
    }

    #[test]
    fn back_background_prefers_pressed() {
        assert_eq!(back_background_token(false, false), "transparent");
        assert_eq!(back_background_token(true, false), "--side-nav-hover-color");
        assert_eq!(back_background_token(true, true), "--side-nav-active-color");
    }

    #[test]
    fn content_padding_falls_back_to_8px() {
        assert_eq!(content_padding_inline_end_px(None), 8.0);
        assert_eq!(content_padding_inline_end_px(Some(12.0)), 12.0);
    }

    #[test]
    fn only_fullscreen_chat_pads_the_card() {
        assert_eq!(
            card_padding_inline_token(true),
            Some("--live-chat-padding-inline")
        );
        assert_eq!(card_padding_inline_token(false), None);
    }

    #[test]
    fn badges_wrap_by_size_plus_gap() {
        assert_eq!(badges_per_row(18.0), 1);
        assert_eq!(badges_per_row(40.0), 2);
        assert_eq!(badges_per_row(100.0), 4);
        assert_eq!(badges_per_row(0.0), 1);
    }
}

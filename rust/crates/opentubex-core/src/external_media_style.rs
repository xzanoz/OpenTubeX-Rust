//! `src/renderer/views/ExternalMedia/ExternalMedia.scss`: external
//! media layout, loading/error state card, details header, creator
//! row, and the extra metadata grid.
//!
//! Caller boundary: the shared watch-layout partial, theme tokens,
//! ambient glow painting, and rendering stay with the caller. No
//! JavaScript unit test covers this stylesheet; tests follow its
//! rules. Preserved quirk: the layout pins `--ui-density: 1`.

pub const PAGE_PADDING_END_PX: f64 = 24.0;
pub const AGE_RESTRICTED_MARGIN_TOP_PX: f64 = 16.0;
pub const UI_DENSITY: f64 = 1.0;
pub const AMBIENT_CARD_OPACITY: f64 = 0.78;
pub const PLAYLIST_FLUSH_MAX_PX: f64 = 768.0;
pub const STATE_MAX_VIEWPORT_BLOCK_FACTOR: f64 = 1.78;
pub const STATE_ASPECT: (f64, f64) = (16.0, 9.0);
pub const STATE_PADDING_PX: f64 = 32.0;
pub const STATE_NARROW_PADDING_PX: f64 = 20.0;
pub const LOADING_STATE_PADDING_PX: f64 = 8.0;
pub const ERROR_SHORT_PADDING_PX: f64 = 16.0;
pub const NARROW_MAX_WIDTH_PX: f64 = 680.0;
pub const SHORT_MAX_HEIGHT_PX: f64 = 500.0;
pub const STATE_CONTENT_MAX_PX: f64 = 640.0;
pub const STATE_CONTENT_GAP_PX: f64 = 16.0;
pub const LOADING_CARD_MAX_PX: f64 = 440.0;
pub const LOADING_CARD_PADDING_PX: f64 = 24.0;
pub const LOADING_COMPACT_MAX_PX: f64 = 440.0;
pub const LOADING_COMPACT_GAP_PX: f64 = 4.0;
pub const LOADING_COMPACT_PADDING_PX: f64 = 8.0;
pub const SPINNER_PX: f64 = 40.0;
pub const SPINNER_COMPACT_PX: f64 = 24.0;
pub const LOADING_TEXT_REM: f64 = 1.125;
pub const LOADING_TEXT_COMPACT_REM: f64 = 1.0;
pub const LOADING_TEXT_WEIGHT: u32 = 600;
pub const HEADING_REM: f64 = 1.5;
pub const HEADING_LETTER_SPACING_EM: f64 = -0.01;
pub const ERROR_ICON_PX: f64 = 48.0;
pub const DIAGNOSTIC_PADDING_PX: f64 = 16.0;
pub const DIAGNOSTIC_LINE_HEIGHT: f64 = 1.5;
pub const RETRY_MIN_BLOCK_PX: f64 = 44.0;
pub const ERROR_SHORT_GAP_PX: f64 = 8.0;
pub const CHAT_SKELETON_BLOCK_PX: f64 = 500.0;
pub const CHAT_TITLE_INLINE_FRACTION: f64 = 0.30;
pub const CHAT_TITLE_BLOCK_PX: f64 = 18.0;
pub const CHAT_TITLE_MARGIN: (f64, f64) = (26.0, 10.0);
pub const DETAILS_GAP_PX: f64 = 16.0;
pub const DETAILS_PADDING_PX: f64 = 16.0;
pub const TITLE_FONT_PX: f64 = 22.0;
pub const TITLE_WEIGHT: u32 = 600;
pub const TITLE_LINE_HEIGHT: f64 = 1.3;
pub const HEADER_GAP_PX: f64 = 16.0;
pub const HEADER_TEXT_GAP_PX: f64 = 10.0;
pub const BADGES_GAP_PX: f64 = 4.0;
pub const BADGE_FONT_PX: f64 = 13.0;
pub const BADGE_WEIGHT: u32 = 500;
pub const BADGE_PADDING: (f64, f64) = (2.0, 5.0);
pub const METRICS_FONT_PX: f64 = 14.0;
pub const CREATOR_GAP: (f64, f64) = (4.0, 16.0);
pub const AVATAR_FRAME_MARGIN_END_PX: f64 = 10.0;
pub const AVATAR_PX: f64 = 56.0;
pub const LIVE_BADGE_FONT_PX: f64 = 11.0;
pub const LIVE_BADGE_WEIGHT: u32 = 700;
pub const LIVE_BADGE_LINE_PX: f64 = 16.0;
pub const LIVE_BADGE_MARGIN_END_PX: f64 = -6.0;
pub const LIVE_BADGE_PADDING_INLINE_PX: f64 = 5.0;
pub const LIVE_BADGE_RING_PX: f64 = 2.0;
pub const LIVE_WITH_FONT_PX: f64 = 13.0;
pub const LIVE_WITH_GAP: (f64, f64) = (2.0, 8.0);
pub const LIVE_WITH_MARGIN_BLOCK: (f64, f64) = (0.0, 6.0);
pub const LIVE_WITH_AVATAR_PX: f64 = 18.0;
pub const CHANNEL_GAP_PX: f64 = 4.0;
pub const CHANNEL_WEIGHT: u32 = 500;
pub const CHEVRON_EM: f64 = 0.8;
pub const CHEVRON_MARGIN_START_EM: f64 = 0.3;
pub const PROFILE_OFFSET_PX: f64 = -2.0;
pub const PROFILE_MARGIN_END_PX: f64 = 3.0;
pub const PROFILE_MARGIN_SIDE_PX: f64 = 6.0;
pub const PROFILE_WEIGHT: u32 = 500;
pub const EXTRA_PADDING_PX: f64 = 16.0;
pub const EXTRA_HEADING_REM: f64 = 1.1;
pub const EXTRA_HEADING_MARGIN_END_PX: f64 = 12.0;
pub const EXTRA_GAP: (f64, f64) = (8.0, 24.0);
pub const EXTRA_COLUMN_MIN_PX: f64 = 260.0;
pub const EXTRA_TERM_FONT_PX: f64 = 14.0;
pub const DROPDOWN_LIFT_Z: i32 = 1;

/// State card inline size: full width capped at `80vb * 1.78`.
pub fn state_inline_px(container_px: f64, viewport_block_px: f64) -> f64 {
    container_px.min(0.8 * viewport_block_px * STATE_MAX_VIEWPORT_BLOCK_FACTOR)
}

/// State card block size from the 16/9 aspect; narrow errors drop
/// the aspect (`auto`), returned as `None`.
pub fn state_block_px(inline_px: f64, error: bool, width_px: f64) -> Option<f64> {
    if error && width_px <= NARROW_MAX_WIDTH_PX {
        None
    } else {
        Some(inline_px * STATE_ASPECT.1 / STATE_ASPECT.0)
    }
}

/// State padding: loading is tightest; short wide errors shrink;
/// narrow screens shrink the rest.
pub fn state_padding_px(loading: bool, error: bool, width_px: f64, height_px: f64) -> f64 {
    if loading {
        LOADING_STATE_PADDING_PX
    } else if error && height_px <= SHORT_MAX_HEIGHT_PX && width_px > NARROW_MAX_WIDTH_PX {
        ERROR_SHORT_PADDING_PX
    } else if width_px <= NARROW_MAX_WIDTH_PX {
        STATE_NARROW_PADDING_PX
    } else {
        STATE_PADDING_PX
    }
}

/// Loading card geometry inside its container: (gap, padding,
/// spinner, text rem). At or below 440px everything compacts.
pub fn loading_geometry(container_px: f64) -> (f64, f64, f64, f64) {
    if container_px <= LOADING_COMPACT_MAX_PX {
        (
            LOADING_COMPACT_GAP_PX,
            LOADING_COMPACT_PADDING_PX,
            SPINNER_COMPACT_PX,
            LOADING_TEXT_COMPACT_REM,
        )
    } else {
        (
            STATE_CONTENT_GAP_PX,
            LOADING_CARD_PADDING_PX,
            SPINNER_PX,
            LOADING_TEXT_REM,
        )
    }
}

/// Error content gap on short wide screens.
pub fn error_gap_px(width_px: f64, height_px: f64) -> f64 {
    if height_px <= SHORT_MAX_HEIGHT_PX && width_px > NARROW_MAX_WIDTH_PX {
        ERROR_SHORT_GAP_PX
    } else {
        STATE_CONTENT_GAP_PX
    }
}

/// Header stacks at or below 680px.
pub fn header_stacked(width_px: f64) -> bool {
    width_px <= NARROW_MAX_WIDTH_PX
}

/// Chat skeleton title inline size (30% of the chat width).
pub fn chat_title_inline_px(chat_px: f64) -> f64 {
    chat_px * CHAT_TITLE_INLINE_FRACTION
}

/// Metadata grid columns: `auto-fit minmax(min(100%, 260px), 1fr)`
/// with a 24px column gap.
pub fn extra_columns(container_px: f64) -> u32 {
    if container_px <= EXTRA_COLUMN_MIN_PX {
        1
    } else {
        ((container_px + EXTRA_GAP.1) / (EXTRA_COLUMN_MIN_PX + EXTRA_GAP.1)) as u32
    }
}

/// One metadata column's inline size once columns are chosen.
pub fn extra_column_px(container_px: f64) -> f64 {
    let columns = f64::from(extra_columns(container_px));
    (container_px - (columns - 1.0) * EXTRA_GAP.1) / columns
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn state_card_sizing() {
        assert!((state_inline_px(2000.0, 1000.0) - 1424.0).abs() < 1e-9);
        assert_eq!(state_inline_px(800.0, 1000.0), 800.0);
        assert_eq!(state_block_px(1600.0, false, 1000.0), Some(900.0));
        assert_eq!(state_block_px(600.0, true, 680.0), None);
        assert_eq!(state_block_px(600.0, true, 681.0), Some(337.5));
    }

    #[test]
    fn state_padding_precedence() {
        assert_eq!(state_padding_px(true, false, 1000.0, 900.0), 8.0);
        assert_eq!(state_padding_px(false, true, 1000.0, 500.0), 16.0);
        assert_eq!(state_padding_px(false, true, 680.0, 500.0), 20.0);
        assert_eq!(state_padding_px(false, false, 1000.0, 900.0), 32.0);
        assert_eq!(error_gap_px(1000.0, 500.0), 8.0);
        assert_eq!(error_gap_px(680.0, 500.0), 16.0);
    }

    #[test]
    fn loading_compacts_at_440() {
        assert_eq!(loading_geometry(441.0), (16.0, 24.0, 40.0, 1.125));
        assert_eq!(loading_geometry(440.0), (4.0, 8.0, 24.0, 1.0));
    }

    #[test]
    fn header_chat_and_grid() {
        assert!(header_stacked(680.0));
        assert!(!header_stacked(681.0));
        assert_eq!(chat_title_inline_px(400.0), 120.0);
        assert_eq!(extra_columns(200.0), 1);
        assert_eq!(extra_columns(543.0), 1);
        assert_eq!(extra_columns(544.0), 2);
        assert_eq!(extra_column_px(544.0), 260.0);
    }
}

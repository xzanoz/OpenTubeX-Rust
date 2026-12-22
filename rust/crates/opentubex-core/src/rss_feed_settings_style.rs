//! Stylesheet geometry of `src/renderer/components/Settings/Subscriptions/RssFeedSettings.css`.
//!
//! Caller boundary: Vue rendering, feed data/selection, inputs, theme custom
//! properties (`--settings-subpage-padding`, `--ui-roundness`), and animation
//! playback stay with the caller. No JS unit test exists; tests follow the
//! stylesheet. Quirks: scroller reaches through subpage padding so scrollbar
//! sits at window edge; progress bar is 40% wide translating -100%..250%
//! (mirrored in RTL), full width static under reduced motion.

pub const AUTO_REFRESH_MAX_INLINE_PX: f64 = 380.0;
pub const HEADER_GAP_PX: f64 = 16.0;
pub const HEADER_PADDING_BLOCK_END_PX: f64 = 20.0;
pub const HEADER_PADDING_INLINE_PX: f64 = 20.0;
pub const EMPTY_MARGIN_BLOCK_END_PX: f64 = 24.0;
pub const FEED_LIST_GAP_PX: f64 = 8.0;
pub const FEED_LIST_PADDING_BLOCK_END_PX: f64 = 24.0;
pub const WINDOWED_ROW_BLOCK_PX: f64 = 64.0;
pub const LIST_CONTROLS_GAP_BLOCK_PX: f64 = 8.0;
pub const LIST_CONTROLS_GAP_INLINE_PX: f64 = 12.0;
pub const SELECTION_BAR_GAP_BLOCK_PX: f64 = 4.0;
pub const SELECTION_BAR_GAP_INLINE_PX: f64 = 12.0;
pub const SELECTION_BAR_MARGIN_BLOCK_START_PX: f64 = -8.0;
pub const SELECTION_BAR_PADDING_INLINE_START_PX: f64 = 9.0;
pub const FEED_COUNT_FONT_REM: f64 = 0.875;
pub const RSS_HUB_GAP_BLOCK_PX: f64 = 12.0;
pub const RSS_HUB_GAP_INLINE_PX: f64 = 16.0;
pub const RSS_HUB_TEXT_BASIS_EM: f64 = 16.0;
pub const SOURCE_BUTTONS_GAP_PX: f64 = 8.0;
pub const PROGRESS_INSET_BLOCK_END_PX: f64 = 1.0;
pub const PROGRESS_BLOCK_PX: f64 = 2.0;
pub const PROGRESS_TRACK_PRIMARY_MIX: f64 = 0.25;
pub const PROGRESS_BAR_SHARE: f64 = 0.40;
pub const PROGRESS_DURATION_S: f64 = 1.2;

/// Scroller inline margin/padding given subpage padding token value.
pub fn scroller_margin_inline_px(subpage_padding_px: f64) -> f64 {
    -subpage_padding_px
}
pub fn scroller_padding_inline_px(subpage_padding_px: f64) -> f64 {
    HEADER_PADDING_INLINE_PX + subpage_padding_px
}
pub fn auto_refresh_inline_px(container_px: f64) -> f64 {
    container_px.min(AUTO_REFRESH_MAX_INLINE_PX)
}
/// Progress bar inset-inline: calc(4px * --ui-roundness).
pub fn progress_inset_inline_px(ui_roundness: f64) -> f64 {
    4.0 * ui_roundness
}
/// Progress bar share: 40%, or full width under reduced motion.
pub fn progress_bar_share(reduced_motion: bool) -> f64 {
    if reduced_motion {
        1.0
    } else {
        PROGRESS_BAR_SHARE
    }
}
/// Translate range (percent of bar's own width), mirrored in RTL.
pub fn progress_translate_range_pct(rtl: bool) -> (f64, f64) {
    if rtl {
        (100.0, -250.0)
    } else {
        (-100.0, 250.0)
    }
}
/// Bar offset in px at a translate percent, for a track width.
pub fn progress_offset_px(track_px: f64, translate_pct: f64) -> f64 {
    track_px * PROGRESS_BAR_SHARE * translate_pct / 100.0
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn scroller_reaches_through_padding() {
        assert_eq!(scroller_margin_inline_px(16.0), -16.0);
        assert_eq!(scroller_padding_inline_px(16.0), 36.0);
        assert_eq!(scroller_margin_inline_px(0.0), 0.0);
    }
    #[test]
    fn widths_cap() {
        assert_eq!(auto_refresh_inline_px(500.0), 380.0);
        assert_eq!(auto_refresh_inline_px(300.0), 300.0);
        assert_eq!(progress_inset_inline_px(1.0), 4.0);
        assert_eq!(progress_inset_inline_px(0.5), 2.0);
    }
    #[test]
    fn progress_bar_motion() {
        assert_eq!(progress_bar_share(false), 0.40);
        assert_eq!(progress_bar_share(true), 1.0);
        assert_eq!(progress_translate_range_pct(false), (-100.0, 250.0));
        assert_eq!(progress_translate_range_pct(true), (100.0, -250.0));
        // -100% of 40% bar = fully before track; 250% = fully past it.
        assert_eq!(progress_offset_px(200.0, -100.0), -80.0);
        assert_eq!(progress_offset_px(200.0, 250.0), 200.0);
    }
}

//! The stylesheet geometry of `WatchVideoRecommendations.css`
//! (`src/renderer/components/WatchVideoRecommendations/WatchVideoRecommendations.css`),
//! the recommendations column beside the watch page video, its
//! top bar, and the offline download rows.
//!
//! Caller boundary: Vue rendering, the recommendation data, the
//! fullscreen dock that hosts the fullscreen variant, and the
//! theme custom properties (`--secondary-text-color`,
//! `--shape-corner-small`, `--motion-fast-effects`,
//! `--scrollbar-track-width`, `--content-filter`) stay with the
//! caller. There is no JavaScript unit test for this stylesheet,
//! so the tests below follow its rules. Preserved quirks: the
//! heading margins are fractional (9.5px and 2.25px) to match the
//! visible gap around 67.5px thumbnails centered in 72px rows, and
//! the offline rule outranks the top bar rule when both apply.

/// Padding above the recommendations scroller.
pub const SCROLLER_PADDING_BLOCK_START_PX: f64 = 8.0;
/// Gap between recommendation rows.
pub const CONTENT_GAP_PX: f64 = 8.0;
/// Gap inside the top bar.
pub const TOP_BAR_GAP_PX: f64 = 8.0;

/// Filtered-empty note margins, block start and end, and its
/// line height.
pub const FILTERED_EMPTY_MARGIN_BLOCK_START_PX: f64 = 8.0;
pub const FILTERED_EMPTY_MARGIN_BLOCK_END_PX: f64 = 16.0;
pub const FILTERED_EMPTY_LINE_HEIGHT: f64 = 1.5;

/// Letter spacing of the top bar heading, in em.
pub const HEADING_LETTER_SPACING_EM: f64 = -0.01;
/// Heading block margins outside a fullscreen dock header: the
/// 17px includes the card's 3px top padding in the 20px item gap.
pub const HEADING_MARGIN_BLOCK_START_PX: f64 = 17.0;
pub const HEADING_MARGIN_BLOCK_END_PX: f64 = 6.0;
/// Heading block margins when offline download rows are present
/// outside fullscreen recommendations.
pub const HEADING_OFFLINE_MARGIN_BLOCK_START_PX: f64 = 9.5;
pub const HEADING_OFFLINE_MARGIN_BLOCK_END_PX: f64 = 2.25;

/// Fullscreen scroller inline margins, start and end.
pub const FULLSCREEN_SCROLLER_MARGIN_INLINE_START_PX: f64 = 16.0;
pub const FULLSCREEN_SCROLLER_MARGIN_INLINE_END_PX: f64 = 4.0;
/// Extra inline-end padding past the scrollbar track in the
/// fullscreen scroller.
pub const FULLSCREEN_SCROLLER_PADDING_EXTRA_PX: f64 = 4.0;

/// Gap inside an offline download row.
pub const OFFLINE_ROW_GAP_PX: f64 = 12.0;
/// Minimum block size of an offline download row.
pub const OFFLINE_ROW_MIN_BLOCK_PX: f64 = 72.0;
/// Share of the current color mixed into an offline row's
/// background on hover or focus-visible.
pub const OFFLINE_ROW_HOVER_MIX: f64 = 0.08;

/// Offline thumbnail inline size and aspect ratio, `16 / 9`, so
/// its block size is 67.5px.
pub const OFFLINE_THUMBNAIL_INLINE_PX: f64 = 120.0;
pub const OFFLINE_THUMBNAIL_ASPECT: f64 = 16.0 / 9.0;
/// Blur radius on a blurred offline thumbnail, before the
/// caller's `--content-filter`.
pub const OFFLINE_THUMBNAIL_BLUR_PX: f64 = 20.0;

/// The top bar heading's block margins, when a rule sets them.
/// The offline rule needs offline rows outside fullscreen
/// recommendations and wins over the plain top bar rule, which
/// needs the bar to not be a fullscreen dock header. Inside a
/// fullscreen dock header with no offline rows, neither applies.
pub fn heading_margin_block_px(
    fullscreen_dock_header: bool,
    fullscreen_recommendations: bool,
    has_offline_download: bool,
) -> Option<(f64, f64)> {
    if has_offline_download && !fullscreen_recommendations {
        Some((
            HEADING_OFFLINE_MARGIN_BLOCK_START_PX,
            HEADING_OFFLINE_MARGIN_BLOCK_END_PX,
        ))
    } else if !fullscreen_dock_header {
        Some((HEADING_MARGIN_BLOCK_START_PX, HEADING_MARGIN_BLOCK_END_PX))
    } else {
        None
    }
}

/// The fullscreen scroller's inline-end padding: the scrollbar
/// track plus 4px.
pub fn fullscreen_scroller_padding_inline_end_px(scrollbar_track_px: f64) -> f64 {
    scrollbar_track_px + FULLSCREEN_SCROLLER_PADDING_EXTRA_PX
}

/// An offline thumbnail's block size from its 120px inline size.
pub fn offline_thumbnail_block_px() -> f64 {
    OFFLINE_THUMBNAIL_INLINE_PX / OFFLINE_THUMBNAIL_ASPECT
}

/// The gap above and below a centered offline thumbnail in a
/// minimum-height row: (72 - 67.5) / 2 = 2.25px, the number the
/// heading's offline bottom margin matches.
pub fn offline_thumbnail_row_gap_px() -> f64 {
    (OFFLINE_ROW_MIN_BLOCK_PX - offline_thumbnail_block_px()) / 2.0
}

/// An offline row's background mix on hover or focus-visible;
/// at rest it is transparent.
pub fn offline_row_background_mix(hover_or_focus_visible: bool) -> Option<f64> {
    if hover_or_focus_visible {
        Some(OFFLINE_ROW_HOVER_MIX)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn heading_margins_follow_the_offline_and_dock_rules() {
        assert_eq!(
            heading_margin_block_px(false, false, false),
            Some((17.0, 6.0))
        );
        assert_eq!(
            heading_margin_block_px(false, false, true),
            Some((9.5, 2.25))
        );
        assert_eq!(
            heading_margin_block_px(true, false, true),
            Some((9.5, 2.25))
        );
        assert_eq!(heading_margin_block_px(true, false, false), None);
        assert_eq!(
            heading_margin_block_px(false, true, true),
            Some((17.0, 6.0))
        );
        assert_eq!(heading_margin_block_px(true, true, true), None);
    }

    #[test]
    fn fullscreen_scroller_pads_past_the_scrollbar_track() {
        assert_eq!(fullscreen_scroller_padding_inline_end_px(12.0), 16.0);
        assert_eq!(fullscreen_scroller_padding_inline_end_px(0.0), 4.0);
    }

    #[test]
    fn offline_thumbnail_is_67_5_tall_in_a_72_row() {
        assert_eq!(offline_thumbnail_block_px(), 67.5);
        assert_eq!(offline_thumbnail_row_gap_px(), 2.25);
        assert_eq!(
            offline_thumbnail_row_gap_px(),
            HEADING_OFFLINE_MARGIN_BLOCK_END_PX
        );
    }

    #[test]
    fn offline_row_tints_only_on_hover_or_focus() {
        assert_eq!(offline_row_background_mix(true), Some(0.08));
        assert_eq!(offline_row_background_mix(false), None);
    }
}

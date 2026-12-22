//! Stylesheet geometry of `src/renderer/views/Home/Home.css`: the home
//! page column, recommendation intro, tabs, section headings, media
//! grid, customizer rows, stats, and activity list.
//!
//! Caller boundary: Vue rendering, theme custom properties
//! (`--primary-color`, `--card-bg-color`, `--shape-corner-*`,
//! `--motion-fast-*`, `--home-shelf-columns`, `--page-title-offset`),
//! container queries, and text measurement stay with the caller. No
//! JavaScript unit test covers this stylesheet, so tests follow its
//! rules. Preserved quirks: unselected tab labels shrink to a clipped
//! 1px box at narrow widths instead of disappearing for assistive
//! technology, and the view-all link moves to a footer row there.

/// Page column maximum inline size as a share of dynamic viewport
/// inline size (`max-inline-size: 92dvi`), and its end padding.
pub const PAGE_MAX_INLINE_VIEWPORT_SHARE: f64 = 0.92;
pub const PAGE_PADDING_BLOCK_END_PX: f64 = 60.0;
/// Recommendation heading gap and info button minimum touch size.
pub const RECOMMENDATION_HEADING_GAP_PX: f64 = 4.0;
pub const INFO_BUTTON_MIN_PX: f64 = 44.0;
/// Recommendation introduction measure (`60ch`), privacy line size
/// relative to font, and its end margin.
pub const INTRO_MAX_MEASURE_CH: f64 = 60.0;
pub const INTRO_PRIVACY_FONT_EM: f64 = 0.875;
pub const INTRO_PRIVACY_MARGIN_BLOCK_END_PX: f64 = 16.0;
pub const INTRO_ICON_FONT_REM: f64 = 1.25;
pub const INTRO_ACTIONS_GAP_PX: f64 = 8.0;
/// Tabs top margin; narrow container breakpoint and tab padding.
pub const TABS_MARGIN_BLOCK_START_PX: f64 = 16.0;
pub const NARROW_CONTAINER_MAX_PX: f64 = 520.0;
pub const NARROW_TAB_PADDING_INLINE_PX: f64 = 12.0;
/// Clipped label box for unselected tabs at narrow widths.
pub const CLIPPED_LABEL_PX: f64 = 1.0;
/// View-all footer top margin (shown only at narrow widths).
pub const VIEW_ALL_FOOTER_MARGIN_BLOCK_START_PX: f64 = 8.0;
/// Section block end margin and heading gaps.
pub const SECTION_MARGIN_BLOCK_END_PX: f64 = 20.0;
pub const SECTION_HEADING_GAP_PX: f64 = 16.0;
pub const SECTION_HEADING_NARROW_GAP_PX: f64 = 8.0;
pub const HOME_HEADING_WRAP_MAX_PX: f64 = 760.0;
pub const HOME_HEADING_NARROW_GAP_PX: f64 = 8.0;
pub const HOME_HEADING_BUTTON_MAX_PX: f64 = 374.0;
pub const HOME_HEADING_BUTTON_PADDING_INLINE_PX: f64 = 8.0;
/// View-all link padding, gap, weight, and radius base
/// (`calc(20px * var(--ui-roundness))`).
pub const VIEW_ALL_GAP_PX: f64 = 6.0;
pub const VIEW_ALL_FONT_WEIGHT: u32 = 600;
pub const VIEW_ALL_PADDING_BLOCK_PX: f64 = 10.0;
pub const VIEW_ALL_PADDING_INLINE_START_PX: f64 = 12.0;
pub const VIEW_ALL_PADDING_INLINE_END_PX: f64 = 16.0;
pub const VIEW_ALL_RADIUS_BASE_PX: f64 = 20.0;
pub const VIEW_ALL_NARROW_PADDING_INLINE_PX: f64 = 8.0;
pub const VIEW_ALL_NARROW_MARGIN_INLINE_END_PX: f64 = -8.0;
/// Media grid card: thumbnail column, gap, minimum height, padding.
pub const MEDIA_THUMBNAIL_INLINE_PX: f64 = 144.0;
pub const MEDIA_THUMBNAIL_NARROW_INLINE_PX: f64 = 120.0;
pub const MEDIA_CARD_GAP_PX: f64 = 12.0;
pub const MEDIA_CARD_MIN_BLOCK_PX: f64 = 90.0;
pub const MEDIA_CARD_PADDING_BLOCK_PX: f64 = 6.0;
pub const MEDIA_GRID_GAP_PX: f64 = 12.0;
/// Thumbnail aspect ratio and blurred image scale / blur radius.
pub const THUMBNAIL_ASPECT_RATIO: f64 = 16.0 / 9.0;
pub const THUMBNAIL_BLUR_PX: f64 = 12.0;
pub const THUMBNAIL_BLUR_SCALE: f64 = 1.1;
/// Watch progress bar height; playlist overlay split: shade starts
/// at 55%, count occupies the trailing 45% at 65% black.
pub const WATCH_PROGRESS_BLOCK_PX: f64 = 3.0;
pub const PLAYLIST_SHADE_START_SHARE: f64 = 0.55;
pub const PLAYLIST_COUNT_INLINE_SHARE: f64 = 0.45;
pub const PLAYLIST_SHADE_ALPHA: f64 = 0.65;
pub const MEDIA_DETAILS_GAP_PX: f64 = 7.0;
pub const MEDIA_TITLE_LINE_CLAMP: u32 = 2;
/// Customizer list maximum width, row geometry, reorder buttons.
pub const CUSTOMIZER_MAX_INLINE_PX: f64 = 720.0;
pub const CUSTOMIZER_GAP_PX: f64 = 2.0;
pub const CUSTOMIZER_HANDLE_INLINE_PX: f64 = 44.0;
pub const CUSTOMIZER_ROW_MIN_BLOCK_PX: f64 = 56.0;
pub const CUSTOMIZER_ROW_PADDING_INLINE_END_PX: f64 = 8.0;
pub const REORDER_BUTTON_MIN_PX: f64 = 44.0;
/// Stats summary: two columns, card padding, value type.
pub const STATS_COLUMNS: u32 = 2;
pub const STATS_GAP_PX: f64 = 12.0;
pub const STATS_CARD_PADDING_PX: f64 = 18.0;
pub const STATS_VALUE_FONT_REM: f64 = 1.5;
pub const STATS_VALUE_FONT_WEIGHT: u32 = 700;
pub const STATS_VALUE_LETTER_SPACING_EM: f64 = -0.01;
pub const STATS_TINT_SHARE: f64 = 0.16;
/// New-content badge offsets, padding, type, and background alpha.
pub const NEW_BADGE_INSET_PX: f64 = 6.0;
pub const NEW_BADGE_PADDING_BLOCK_PX: f64 = 4.0;
pub const NEW_BADGE_PADDING_INLINE_PX: f64 = 6.0;
pub const NEW_BADGE_FONT_REM: f64 = 0.75;
pub const NEW_BADGE_ALPHA: f64 = 0.75;
/// Activity list gap, row padding, link minimum height, icon circle.
pub const ACTIVITY_GAP_PX: f64 = 10.0;
pub const ACTIVITY_ROW_GAP_PX: f64 = 12.0;
pub const ACTIVITY_ROW_PADDING_PX: f64 = 12.0;
pub const ACTIVITY_LINK_MIN_BLOCK_PX: f64 = 44.0;
pub const ACTIVITY_ICON_PX: f64 = 40.0;
pub const ACTIVITY_DETAILS_GAP_PX: f64 = 4.0;
/// Narrow media breakpoint (viewport, not container).
pub const NARROW_MEDIA_MAX_PX: f64 = 520.0;

/// Page column inline size: full container width capped at 92dvi.
pub fn page_inline_px(container_inline_px: f64, viewport_inline_px: f64) -> f64 {
    container_inline_px.min(PAGE_MAX_INLINE_VIEWPORT_SHARE * viewport_inline_px)
}

/// Centered page column inline offset (`margin-inline: auto`).
pub fn page_inline_offset_px(container_inline_px: f64, viewport_inline_px: f64) -> f64 {
    ((container_inline_px - page_inline_px(container_inline_px, viewport_inline_px)) / 2.0).max(0.0)
}

/// Whether the narrow container rules apply (inclusive breakpoint).
pub fn is_narrow_container(container_inline_px: f64) -> bool {
    container_inline_px <= NARROW_CONTAINER_MAX_PX
}

/// Whether unselected tab labels are clipped and the view-all link
/// moves to the footer row.
pub fn view_all_in_footer(container_inline_px: f64) -> bool {
    is_narrow_container(container_inline_px)
}

/// Section heading gap at a container width.
pub fn section_heading_gap_px(container_inline_px: f64) -> f64 {
    if is_narrow_container(container_inline_px) {
        SECTION_HEADING_NARROW_GAP_PX
    } else {
        SECTION_HEADING_GAP_PX
    }
}

/// Home heading gap: wraps with the narrow gap at 760px and below.
pub fn home_heading_gap_px(container_inline_px: f64) -> f64 {
    if container_inline_px <= HOME_HEADING_WRAP_MAX_PX {
        HOME_HEADING_NARROW_GAP_PX
    } else {
        SECTION_HEADING_GAP_PX
    }
}

/// View-all link radius at a UI roundness factor.
pub fn view_all_radius_px(ui_roundness: f64) -> f64 {
    VIEW_ALL_RADIUS_BASE_PX * ui_roundness
}

/// Media thumbnail inline size at a viewport width.
pub fn media_thumbnail_inline_px(viewport_inline_px: f64) -> f64 {
    if viewport_inline_px <= NARROW_MEDIA_MAX_PX {
        MEDIA_THUMBNAIL_NARROW_INLINE_PX
    } else {
        MEDIA_THUMBNAIL_INLINE_PX
    }
}

/// Media thumbnail block size from its 16:9 aspect ratio.
pub fn media_thumbnail_block_px(viewport_inline_px: f64) -> f64 {
    media_thumbnail_inline_px(viewport_inline_px) / THUMBNAIL_ASPECT_RATIO
}

/// Stats summary column count at a viewport width.
pub fn stats_columns(viewport_inline_px: f64) -> u32 {
    if viewport_inline_px <= NARROW_MEDIA_MAX_PX {
        1
    } else {
        STATS_COLUMNS
    }
}

/// Playlist count overlay inline size within a thumbnail.
pub fn playlist_count_inline_px(thumbnail_inline_px: f64) -> f64 {
    PLAYLIST_COUNT_INLINE_SHARE * thumbnail_inline_px
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_column_caps_at_92dvi_and_centers() {
        assert_eq!(page_inline_px(800.0, 1000.0), 800.0);
        assert_eq!(page_inline_px(1200.0, 1000.0), 920.0);
        assert_eq!(page_inline_offset_px(1200.0, 1000.0), 140.0);
        assert_eq!(page_inline_offset_px(800.0, 1000.0), 0.0);
    }

    #[test]
    fn narrow_breakpoints_are_inclusive() {
        assert!(is_narrow_container(520.0));
        assert!(!is_narrow_container(521.0));
        assert!(view_all_in_footer(400.0));
        assert_eq!(section_heading_gap_px(520.0), 8.0);
        assert_eq!(section_heading_gap_px(521.0), 16.0);
        assert_eq!(home_heading_gap_px(760.0), 8.0);
        assert_eq!(home_heading_gap_px(761.0), 16.0);
    }

    #[test]
    fn media_and_stats_shrink_on_narrow_viewports() {
        assert_eq!(media_thumbnail_inline_px(520.0), 120.0);
        assert_eq!(media_thumbnail_inline_px(521.0), 144.0);
        assert_eq!(media_thumbnail_block_px(800.0), 81.0);
        assert_eq!(stats_columns(520.0), 1);
        assert_eq!(stats_columns(800.0), 2);
    }

    #[test]
    fn overlay_and_radius_math() {
        assert_eq!(playlist_count_inline_px(200.0), 90.0);
        assert_eq!(view_all_radius_px(0.5), 10.0);
        assert_eq!(
            PLAYLIST_SHADE_START_SHARE + PLAYLIST_COUNT_INLINE_SHARE,
            1.0
        );
    }
}

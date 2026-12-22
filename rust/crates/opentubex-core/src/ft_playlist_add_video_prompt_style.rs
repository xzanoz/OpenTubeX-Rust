//! The stylesheet geometry of `FtPlaylistAddVideoPrompt.css`
//! (`src/renderer/components/FtPlaylistAddVideoPrompt/FtPlaylistAddVideoPrompt.css`),
//! the add-to-playlist prompt's summary, controls, and list.
//!
//! Caller boundary: Vue rendering, the playlist and video data,
//! teleporting the options into the search row outside the
//! phone layout, and the theme custom properties
//! (`--shape-corner-extra-small`, `--tertiary-text-color`,
//! `--secondary-card-bg-color`, `--shape-corner-large-increased`)
//! stay with the caller. There is no JavaScript unit test for
//! this stylesheet, so the tests below follow its rules.
//! Preserved quirks: a lone video shrinks to its content so it
//! centers, the search input grows 1000 to 1 but lets the
//! options wrap below before it gets too narrow, and short
//! landscape windows put the header in one row so the playlists
//! keep most of the height.

/// Video summary gaps: 8px between rows, 24px between items,
/// 8px below.
pub const SUMMARY_ROW_GAP_PX: f64 = 8.0;
pub const SUMMARY_COLUMN_GAP_PX: f64 = 24.0;
pub const SUMMARY_MARGIN_BOTTOM_PX: f64 = 8.0;
/// Summary item flex basis and maximum inline size; a lone item
/// instead shrinks to content up to the full row.
pub const SUMMARY_ITEM_BASIS_PX: f64 = 220.0;
pub const SUMMARY_ITEM_MAX_INLINE_PX: f64 = 360.0;
/// Gap between a summary item's thumbnail and text.
pub const SUMMARY_ITEM_GAP_PX: f64 = 10.0;
/// Summary thumbnail inline size at 16 by 9.
pub const SUMMARY_THUMBNAIL_INLINE_PX: f64 = 64.0;
/// Author font size, in em.
pub const SUMMARY_AUTHOR_FONT_EM: f64 = 0.85;

/// Controls row gaps, 12px by 16px, and its bottom margin,
/// which with the content's top padding leaves 20px above the
/// playlists.
pub const CONTROLS_ROW_GAP_PX: f64 = 12.0;
pub const CONTROLS_COLUMN_GAP_PX: f64 = 16.0;
pub const CONTROLS_MARGIN_BOTTOM_PX: f64 = 8.0;
/// Search input flex: grows 1000, shrinks 1, basis 240px.
pub const SEARCH_FLEX_GROW: f64 = 1000.0;
pub const SEARCH_BASIS_PX: f64 = 240.0;
/// Options column gap and bottom margin in the phone layout,
/// where the options scroll with the playlists.
pub const OPTIONS_GAP_PX: f64 = 12.0;
pub const OPTIONS_MARGIN_BOTTOM_PX: f64 = 20.0;
/// Sort select inline size when the options sit in the search
/// row.
pub const SORT_SELECT_INLINE_PX: f64 = 200.0;
/// Viewport width or height at or below which the compact
/// spacing applies.
pub const COMPACT_MAX_PX: f64 = 600.0;
/// Compact options gap and the toggles' top margin, which the
/// content's top padding offsets.
pub const COMPACT_OPTIONS_GAP_PX: f64 = 16.0;
pub const COMPACT_TOGGLES_MARGIN_TOP_PX: f64 = -4.0;
/// Short landscape header gaps and bottom margin, and the
/// controls flex basis in that row.
pub const LANDSCAPE_HEADER_ROW_GAP_PX: f64 = 8.0;
pub const LANDSCAPE_HEADER_COLUMN_GAP_PX: f64 = 16.0;
pub const LANDSCAPE_HEADER_MARGIN_BOTTOM_PX: f64 = 8.0;
pub const LANDSCAPE_CONTROLS_BASIS_PX: f64 = 280.0;
/// Gap keeping neighboring playlist tiles' rounded backgrounds
/// apart.
pub const PLAYLIST_TILE_GAP_PX: f64 = 8.0;
/// Opacity of a disabled playlist selector.
pub const SELECTOR_DISABLED_OPACITY: f64 = 0.5;
/// List layout padding and its auto-fill columns:
/// `repeat(auto-fill, minmax(min(100%, 360px), 1fr))` with 2px
/// row and 8px column gaps.
pub const LIST_PADDING_PX: f64 = 6.0;
pub const LIST_COLUMN_MIN_PX: f64 = 360.0;
pub const LIST_ROW_GAP_PX: f64 = 2.0;
pub const LIST_COLUMN_GAP_PX: f64 = 8.0;

/// A summary item's inline size: its basis grown to at most
/// 360px, or, for a lone item, its content up to the full row.
pub fn summary_item_inline_px(row_inline_px: f64, content_inline_px: f64, only_child: bool) -> f64 {
    if only_child {
        content_inline_px.min(row_inline_px)
    } else {
        SUMMARY_ITEM_MAX_INLINE_PX.min(row_inline_px)
    }
}

/// Summary thumbnail block size: 64px wide at 16 by 9.
pub fn summary_thumbnail_block_px() -> f64 {
    SUMMARY_THUMBNAIL_INLINE_PX * 9.0 / 16.0
}

/// Whether compact spacing applies: a narrow or short viewport.
pub fn is_compact(viewport_inline_px: f64, viewport_block_px: f64) -> bool {
    viewport_inline_px <= COMPACT_MAX_PX || viewport_block_px <= COMPACT_MAX_PX
}

/// Controls row bottom margin: dropped in compact viewports.
pub fn controls_margin_bottom_px(viewport_inline_px: f64, viewport_block_px: f64) -> f64 {
    if is_compact(viewport_inline_px, viewport_block_px) {
        0.0
    } else {
        CONTROLS_MARGIN_BOTTOM_PX
    }
}

/// Options gap: wider in compact viewports.
pub fn options_gap_px(viewport_inline_px: f64, viewport_block_px: f64) -> f64 {
    if is_compact(viewport_inline_px, viewport_block_px) {
        COMPACT_OPTIONS_GAP_PX
    } else {
        OPTIONS_GAP_PX
    }
}

/// Whether the header collapses into one row: landscape and
/// short.
pub fn landscape_header(landscape: bool, viewport_block_px: f64) -> bool {
    landscape && viewport_block_px <= COMPACT_MAX_PX
}

/// A playlist selector's opacity and cursor: dimmed and not
/// selectable while disabled.
pub fn selector_opacity(disabled: bool) -> f64 {
    if disabled {
        SELECTOR_DISABLED_OPACITY
    } else {
        1.0
    }
}

/// See [`selector_opacity`].
pub fn selector_cursor(disabled: bool) -> Option<&'static str> {
    (!disabled).then_some("pointer")
}

/// The list column minimum in a container: 360px, or the whole
/// container when it is narrower.
pub fn list_column_min_px(container_inline_px: f64) -> f64 {
    LIST_COLUMN_MIN_PX.min(container_inline_px)
}

/// How many auto-fill list columns fit a container, at least
/// one.
pub fn list_column_count(container_inline_px: f64) -> u32 {
    let min = list_column_min_px(container_inline_px);
    let fit = ((container_inline_px + LIST_COLUMN_GAP_PX) / (min + LIST_COLUMN_GAP_PX)).floor();
    (fit as u32).max(1)
}

/// One list column's inline size: the container minus the gaps
/// between columns, split evenly.
pub fn list_column_inline_px(container_inline_px: f64, columns: u32) -> f64 {
    (container_inline_px - LIST_COLUMN_GAP_PX * (columns - 1) as f64) / columns as f64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lone_video_shrinks_to_content_and_centers() {
        assert_eq!(summary_item_inline_px(800.0, 300.0, true), 300.0);
        assert_eq!(summary_item_inline_px(250.0, 300.0, true), 250.0);
        assert_eq!(summary_item_inline_px(800.0, 300.0, false), 360.0);
        assert_eq!(summary_item_inline_px(250.0, 300.0, false), 250.0);
        assert_eq!(summary_thumbnail_block_px(), 36.0);
    }

    #[test]
    fn compact_spacing_follows_width_or_height() {
        assert!(!is_compact(601.0, 601.0));
        assert!(is_compact(600.0, 900.0));
        assert!(is_compact(900.0, 600.0));
        assert_eq!(controls_margin_bottom_px(900.0, 900.0), 8.0);
        assert_eq!(controls_margin_bottom_px(600.0, 900.0), 0.0);
        assert_eq!(options_gap_px(900.0, 900.0), 12.0);
        assert_eq!(options_gap_px(900.0, 600.0), 16.0);
    }

    #[test]
    fn short_landscape_collapses_the_header() {
        assert!(landscape_header(true, 600.0));
        assert!(!landscape_header(true, 601.0));
        assert!(!landscape_header(false, 400.0));
    }

    #[test]
    fn selectors_and_list_columns_follow_the_rules() {
        assert_eq!(selector_opacity(true), 0.5);
        assert_eq!(selector_opacity(false), 1.0);
        assert_eq!(selector_cursor(false), Some("pointer"));
        assert_eq!(selector_cursor(true), None);
        assert_eq!(list_column_min_px(800.0), 360.0);
        assert_eq!(list_column_min_px(300.0), 300.0);
        assert_eq!(list_column_count(300.0), 1);
        assert_eq!(list_column_count(728.0), 2);
        assert_eq!(list_column_inline_px(728.0, 2), 360.0);
    }
}

//! The stylesheet geometry of `WatchTvUpNext.css`
//! (`src/renderer/components/WatchTvUpNext/WatchTvUpNext.css`),
//! the TV watch page's up-next strip: a heading over a horizontal
//! row of fixed-width video items, plus external queue items laid
//! out the same way.
//!
//! Caller boundary: Vue rendering, the queue data, focus-driven
//! scrolling, the deep-styled list-video internals, and the theme
//! custom properties it overrides (`--primary-text-color`,
//! `--secondary-text-color`, `--tertiary-text-color`,
//! `--card-bg-color`, `--tv-focus-ring-color`,
//! `--shape-corner-medium`) stay with the caller. There is no
//! JavaScript unit test for this stylesheet, so the tests below
//! follow its rules. Preserved quirks: over the video it keeps
//! light text in every theme by redefining the text colors to
//! white at full and 75% alpha; the row's negative margins cancel
//! its padding so the padding only leaves room for the focused
//! item to grow without being clipped; and items show only the
//! thumbnail and title, everything else in the info block hidden.

/// Alpha of the secondary and tertiary text colors over video:
/// white at 75%.
pub const SECONDARY_TEXT_WHITE_PERCENT: f64 = 75.0;
/// Alpha of the card background over video: white at 16%.
pub const CARD_BG_WHITE_PERCENT: f64 = 16.0;

/// Gap between the heading and the row in the column.
pub const COLUMN_GAP_PX: f64 = 6.0;
/// Heading font size in rem and weight; it has no margin and a
/// `0 1px 3px` black-at-80% text shadow.
pub const HEADING_FONT_REM: f64 = 1.05;
pub const HEADING_FONT_WEIGHT: u32 = 600;
pub const HEADING_SHADOW_OFFSET_Y_PX: f64 = 1.0;
pub const HEADING_SHADOW_BLUR_PX: f64 = 3.0;
pub const HEADING_SHADOW_BLACK_PERCENT: f64 = 80.0;

/// Row item column width (`grid-auto-columns`), flowing in a
/// single column-direction row.
pub const ITEM_INLINE_PX: f64 = 176.0;
/// Gap between row items.
pub const ROW_GAP_PX: f64 = 16.0;
/// Row padding on every side, canceled by equal negative margins
/// so it only gives the focused item room to grow.
pub const ROW_PADDING_PX: f64 = 12.0;
pub const ROW_MARGIN_PX: f64 = -12.0;
/// Inline scroll padding, keeping the focused item off the edges
/// as the row scrolls with the focus.
pub const ROW_SCROLL_PADDING_INLINE_PX: f64 = 48.0;

/// Item title font size; the heading title clamps to two lines.
pub const TITLE_FONT_PX: f64 = 15.0;
pub const TITLE_MAX_LINES: u32 = 2;

/// Gap inside an external item's title column, between its
/// thumbnail and heading.
pub const EXTERNAL_GAP_PX: f64 = 10.0;
/// External thumbnail aspect ratio, 16 / 9, at full item width.
pub const THUMBNAIL_ASPECT_WIDTH: f64 = 16.0;
pub const THUMBNAIL_ASPECT_HEIGHT: f64 = 9.0;

/// The heading font size at a given root font size.
pub fn heading_font_px(rem_px: f64) -> f64 {
    HEADING_FONT_REM * rem_px
}

/// The distance from one item's start to the next: item width
/// plus the row gap.
pub fn item_stride_px() -> f64 {
    ITEM_INLINE_PX + ROW_GAP_PX
}

/// The row's content inline size for a given item count: the
/// items plus the gaps between them. The padding and negative
/// margins cancel, so they add nothing.
pub fn row_content_inline_px(items: u32) -> f64 {
    if items == 0 {
        0.0
    } else {
        f64::from(items) * ITEM_INLINE_PX + f64::from(items - 1) * ROW_GAP_PX
    }
}

/// How many whole items fit in a container inline size.
pub fn items_fit(container_inline_px: f64) -> u32 {
    if container_inline_px < ITEM_INLINE_PX {
        0
    } else {
        ((container_inline_px + ROW_GAP_PX) / item_stride_px()).floor() as u32
    }
}

/// A thumbnail's block size at a given inline size: 16 / 9,
/// `object-fit: cover`.
pub fn thumbnail_block_px(inline_px: f64) -> f64 {
    inline_px * THUMBNAIL_ASPECT_HEIGHT / THUMBNAIL_ASPECT_WIDTH
}

/// The scroll offset that brings an item's start to the row's
/// scroll padding edge, as focus moves along the row.
pub fn item_scroll_offset_px(index: u32) -> f64 {
    (f64::from(index) * item_stride_px() - ROW_SCROLL_PADDING_INLINE_PX).max(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn heading_scales_with_the_root_font() {
        assert!((heading_font_px(16.0) - 16.8).abs() < 1e-9);
        assert!((heading_font_px(20.0) - 21.0).abs() < 1e-9);
    }

    #[test]
    fn row_content_is_items_plus_gaps() {
        assert_eq!(item_stride_px(), 192.0);
        assert_eq!(row_content_inline_px(0), 0.0);
        assert_eq!(row_content_inline_px(1), 176.0);
        assert_eq!(row_content_inline_px(5), 944.0);
    }

    #[test]
    fn whole_items_fit_by_stride() {
        assert_eq!(items_fit(175.0), 0);
        assert_eq!(items_fit(176.0), 1);
        assert_eq!(items_fit(944.0), 5);
        assert_eq!(items_fit(1920.0), 10);
    }

    #[test]
    fn thumbnail_keeps_sixteen_by_nine() {
        assert_eq!(thumbnail_block_px(ITEM_INLINE_PX), 99.0);
        assert_eq!(thumbnail_block_px(320.0), 180.0);
    }

    #[test]
    fn scroll_offset_respects_the_scroll_padding() {
        assert_eq!(item_scroll_offset_px(0), 0.0);
        assert_eq!(item_scroll_offset_px(1), 144.0);
        assert_eq!(item_scroll_offset_px(3), 528.0);
    }
}

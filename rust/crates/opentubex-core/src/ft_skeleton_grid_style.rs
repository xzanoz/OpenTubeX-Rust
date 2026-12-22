//! The stylesheet geometry of `FtSkeletonGrid.css`
//! (`src/renderer/components/FtSkeletonGrid/FtSkeletonGrid.css`),
//! the placeholder cards shown while a video grid loads: card,
//! thumbnail, details column, and text lines.
//!
//! Caller boundary: Vue rendering, which cards are list cards or
//! YouTube-style Shorts, and the theme custom properties
//! (`--ui-density`, `--shape-corner-medium`, `--shape-corner-full`)
//! stay with the caller. There is no JavaScript unit test for this
//! stylesheet, so the tests below follow its rules. Preserved
//! quirks: the list thumbnail keeps a fixed 262px inline size and
//! never shrinks, while the grid thumbnail fills the card, and the
//! Shorts aspect ratio (2/3) also applies inside list cards.

/// Gap between thumbnail and details in a grid card.
pub const CARD_GAP_PX: f64 = 8.0;
/// Gap between thumbnail and details in a list card.
pub const LIST_CARD_GAP_PX: f64 = 12.0;
/// Card padding before density scaling:
/// `padding: calc(6px * var(--ui-density))` on all sides.
pub const CARD_PADDING_BASE_PX: f64 = 6.0;

/// Fixed inline size of a list card's thumbnail, `flex-shrink: 0`.
pub const LIST_THUMBNAIL_INLINE_PX: f64 = 262.0;

/// Gap between the detail lines.
pub const DETAILS_GAP_PX: f64 = 8.0;
/// Block size of one skeleton text line.
pub const LINE_BLOCK_PX: f64 = 14.0;
/// Inline size of a full line, as a share of the details column.
pub const LINE_INLINE_RATIO: f64 = 0.90;
/// Inline size of a short line, as a share of the details column.
pub const SHORT_LINE_INLINE_RATIO: f64 = 0.60;

/// Card padding on each side at a given `--ui-density`.
pub fn card_padding_px(ui_density: f64) -> f64 {
    CARD_PADDING_BASE_PX * ui_density
}

/// Gap between thumbnail and details: wider in list cards.
pub fn card_gap_px(list_card: bool) -> f64 {
    if list_card {
        LIST_CARD_GAP_PX
    } else {
        CARD_GAP_PX
    }
}

/// Thumbnail block size from its inline size: `aspect-ratio: 16/9`,
/// or `2/3` for YouTube-style Shorts.
pub fn thumbnail_block_px(thumbnail_inline_px: f64, youtube_style_shorts: bool) -> f64 {
    if youtube_style_shorts {
        thumbnail_inline_px * 3.0 / 2.0
    } else {
        thumbnail_inline_px * 9.0 / 16.0
    }
}

/// Grid thumbnail inline size: `inline-size: 100%` of the card's
/// content box (the card is border-box).
pub fn grid_thumbnail_inline_px(card_inline_px: f64, ui_density: f64) -> f64 {
    card_inline_px - 2.0 * card_padding_px(ui_density)
}

/// Details column inline size. In a grid card it spans the content
/// box; in a list card it is `flex: 1` beside the fixed thumbnail.
pub fn details_inline_px(card_inline_px: f64, ui_density: f64, list_card: bool) -> f64 {
    let content = grid_thumbnail_inline_px(card_inline_px, ui_density);
    if list_card {
        content - LIST_THUMBNAIL_INLINE_PX - LIST_CARD_GAP_PX
    } else {
        content
    }
}

/// Skeleton line inline size inside the details column.
pub fn line_inline_px(details_inline_px: f64, short: bool) -> f64 {
    let ratio = if short {
        SHORT_LINE_INLINE_RATIO
    } else {
        LINE_INLINE_RATIO
    };
    details_inline_px * ratio
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn padding_scales_with_ui_density() {
        assert_eq!(card_padding_px(1.0), 6.0);
        assert_eq!(card_padding_px(0.5), 3.0);
        assert_eq!(card_padding_px(1.5), 9.0);
    }

    #[test]
    fn list_cards_widen_the_gap() {
        assert_eq!(card_gap_px(false), 8.0);
        assert_eq!(card_gap_px(true), 12.0);
    }

    #[test]
    fn thumbnail_follows_its_aspect_ratio() {
        assert_eq!(thumbnail_block_px(320.0, false), 180.0);
        assert_eq!(thumbnail_block_px(200.0, true), 300.0);
        assert_eq!(thumbnail_block_px(LIST_THUMBNAIL_INLINE_PX, false), 147.375);
    }

    #[test]
    fn grid_thumbnail_fills_the_content_box() {
        assert_eq!(grid_thumbnail_inline_px(332.0, 1.0), 320.0);
        assert_eq!(details_inline_px(332.0, 1.0, false), 320.0);
    }

    #[test]
    fn list_details_take_what_the_thumbnail_leaves() {
        assert_eq!(details_inline_px(600.0, 1.0, true), 314.0);
        assert_eq!(details_inline_px(600.0, 0.5, true), 320.0);
    }

    #[test]
    fn lines_are_shares_of_the_details_column() {
        assert_eq!(line_inline_px(200.0, false), 180.0);
        assert_eq!(line_inline_px(200.0, true), 120.0);
    }
}

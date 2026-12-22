//! The stylesheet layout of `FtCollaboratorsPrompt.css`
//! (`src/renderer/components/FtCollaboratorsPrompt/FtCollaboratorsPrompt.css`),
//! the collaborators prompt with its segmented channel list.
//!
//! Caller boundary: Vue rendering, the collaborator data and
//! subscribe button, and the theme tokens
//! (`--secondary-card-bg-color`, `--tertiary-text-color`,
//! `--shape-corner-extra-small`, `--shape-corner-large-increased`)
//! stay with the caller. There is no JavaScript unit test for
//! this stylesheet, so the tests below follow its rules.
//! Preserved quirks: rows form one segmented group (large outer
//! corners, extra-small inner ones, so a single row is large on
//! all corners), the list minimum shrinks from 420px to 300px at
//! widths up to and including 460px while always capping at
//! 80vi, and the non-link child (the button) keeps
//! `margin-inline-start: auto` so it stays at the end even when
//! it wraps onto its own line.

/// Extra top padding of the prompt card.
pub const CARD_PADDING_BLOCK_START_PX: f64 = 24.0;
/// Title size, weight, tracking and bottom margin.
pub const TITLE_FONT_SIZE_PX: f64 = 22.0;
pub const TITLE_FONT_WEIGHT: u32 = 700;
pub const TITLE_LETTER_SPACING_EM: f64 = -0.01;
pub const TITLE_MARGIN_BLOCK_END_PX: f64 = 12.0;
/// Gap between segmented rows.
pub const LIST_GAP_PX: f64 = 2.0;
/// List minimum inline size caps, wide and narrow.
pub const LIST_MIN_INLINE_PX: f64 = 420.0;
pub const LIST_MIN_INLINE_NARROW_PX: f64 = 300.0;
/// The viewport-inline cap both minima share: `80vi`.
pub const LIST_MIN_VIEWPORT_SHARE: f64 = 0.8;
/// Width at or below which the narrow minimum applies.
pub const NARROW_MAX_WIDTH_PX: f64 = 460.0;
/// Row gaps (`8px 16px`) and padding (`10px` block, `12px` inline).
pub const ROW_GAP_BLOCK_PX: f64 = 8.0;
pub const ROW_GAP_INLINE_PX: f64 = 16.0;
pub const ROW_PADDING_BLOCK_PX: f64 = 10.0;
pub const ROW_PADDING_INLINE_PX: f64 = 12.0;
/// Gap inside the channel link, and the round thumbnail size.
pub const LINK_GAP_PX: f64 = 12.0;
pub const THUMBNAIL_SIZE_PX: f64 = 40.0;
/// Name weight and subtitle size.
pub const NAME_FONT_WEIGHT: u32 = 600;
pub const SUBTITLE_FONT_SIZE_PX: f64 = 14.0;

/// The list minimum inline size: the cap for the width, limited
/// to 80% of the viewport inline size.
pub fn list_min_inline_px(viewport_width_px: f64, viewport_inline_px: f64) -> f64 {
    let cap = if viewport_width_px <= NARROW_MAX_WIDTH_PX {
        LIST_MIN_INLINE_NARROW_PX
    } else {
        LIST_MIN_INLINE_PX
    };
    cap.min(LIST_MIN_VIEWPORT_SHARE * viewport_inline_px)
}

/// A row's corner tokens as (start-start, start-end, end-start,
/// end-end): large-increased on the group's outer corners,
/// extra-small elsewhere. A single row is both first and last.
pub fn row_corner_tokens(index: usize, count: usize) -> [&'static str; 4] {
    let large = "--shape-corner-large-increased";
    let small = "--shape-corner-extra-small";
    let first = index == 0;
    let last = count > 0 && index + 1 == count;
    [
        if first { large } else { small },
        if first { large } else { small },
        if last { large } else { small },
        if last { large } else { small },
    ]
}

/// A row's content inline size: both inline paddings come off.
pub fn row_content_inline_px(row_inline_px: f64) -> f64 {
    row_inline_px - 2.0 * ROW_PADDING_INLINE_PX
}

/// The list's block size for uniform rows: rows plus the 2px
/// gaps between them.
pub fn list_block_px(row_block_px: f64, count: usize) -> f64 {
    if count == 0 {
        0.0
    } else {
        row_block_px * count as f64 + LIST_GAP_PX * (count - 1) as f64
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn list_minimum_caps_at_80vi_and_shrinks_narrow() {
        assert_eq!(list_min_inline_px(800.0, 800.0), 420.0);
        assert_eq!(list_min_inline_px(461.0, 461.0), 368.8);
        assert_eq!(list_min_inline_px(460.0, 460.0), 300.0);
        assert_eq!(list_min_inline_px(320.0, 320.0), 256.0);
    }

    #[test]
    fn outer_corners_are_large_inner_ones_small() {
        let large = "--shape-corner-large-increased";
        let small = "--shape-corner-extra-small";
        assert_eq!(row_corner_tokens(0, 3), [large, large, small, small]);
        assert_eq!(row_corner_tokens(1, 3), [small, small, small, small]);
        assert_eq!(row_corner_tokens(2, 3), [small, small, large, large]);
        assert_eq!(row_corner_tokens(0, 1), [large, large, large, large]);
    }

    #[test]
    fn row_and_list_geometry() {
        assert_eq!(row_content_inline_px(420.0), 396.0);
        assert_eq!(list_block_px(60.0, 3), 184.0);
        assert_eq!(list_block_px(60.0, 1), 60.0);
        assert_eq!(list_block_px(60.0, 0), 0.0);
        assert_eq!(THUMBNAIL_SIZE_PX, 40.0);
    }

    #[test]
    fn title_and_text_metrics() {
        assert_eq!(CARD_PADDING_BLOCK_START_PX, 24.0);
        assert_eq!(TITLE_FONT_SIZE_PX, 22.0);
        assert_eq!(TITLE_FONT_WEIGHT, 700);
        assert_eq!(TITLE_LETTER_SPACING_EM, -0.01);
        assert_eq!(NAME_FONT_WEIGHT, 600);
        assert_eq!(SUBTITLE_FONT_SIZE_PX, 14.0);
    }
}

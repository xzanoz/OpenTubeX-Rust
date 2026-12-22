//! The stylesheet geometry of `WatchVideoInfoSkeleton.css`
//! (`src/renderer/components/WatchVideoInfoSkeleton/WatchVideoInfoSkeleton.css`),
//! the placeholder card shown while video info loads.
//!
//! Caller boundary: Vue rendering, the skeleton shimmer itself, and
//! the theme custom properties (`--shape-corner-medium`,
//! `--card-bg-color`, `--card-bg-blur`,
//! `--shape-corner-extra-small`) stay with the caller. There is no
//! JavaScript unit test for this stylesheet, so the tests below
//! follow its rules. Preserved quirk: the avatar never shrinks
//! (`flex-shrink: 0`), so a narrow card squeezes the channel line
//! instead of the circle.

/// Card padding on every side; `box-sizing: border-box`, so the
/// padding comes out of the card's own size.
pub const CARD_PADDING_PX: f64 = 16.0;
/// Block size of a plain skeleton line.
pub const LINE_BLOCK_PX: f64 = 14.0;
/// Title line: 60% of the content inline size, taller than a plain
/// line, with space below it.
pub const TITLE_INLINE_FRACTION: f64 = 0.6;
pub const TITLE_BLOCK_PX: f64 = 22.0;
pub const TITLE_MARGIN_BLOCK_END_PX: f64 = 20.0;
/// Gap between the avatar and the channel line in the info row.
pub const INFO_ROW_GAP_PX: f64 = 12.0;
/// The circular avatar (`border-radius: 50%`), fixed size.
pub const AVATAR_SIZE_PX: f64 = 48.0;
/// Inline size of the channel name line.
pub const CHANNEL_INLINE_PX: f64 = 150.0;

/// The card's content inline size: both paddings come off its
/// width (border-box).
pub fn card_content_inline_px(card_inline_px: f64) -> f64 {
    card_inline_px - 2.0 * CARD_PADDING_PX
}

/// The title line's inline size: 60% of the content width.
pub fn title_inline_px(content_inline_px: f64) -> f64 {
    TITLE_INLINE_FRACTION * content_inline_px
}

/// The info row's natural inline size: avatar, gap, channel line.
/// The avatar does not shrink, so this is also its minimum.
pub fn info_row_inline_px() -> f64 {
    AVATAR_SIZE_PX + INFO_ROW_GAP_PX + CHANNEL_INLINE_PX
}

/// The card's natural block size: both paddings, the title line
/// and its bottom margin, then the info row, whose height is the
/// avatar (taller than the 14px channel line it centers).
pub fn card_block_px() -> f64 {
    2.0 * CARD_PADDING_PX + TITLE_BLOCK_PX + TITLE_MARGIN_BLOCK_END_PX + AVATAR_SIZE_PX
}

/// The backdrop filter: the card blur token, or `none` when the
/// theme does not set it.
pub fn backdrop_filter(card_bg_blur: Option<&str>) -> &str {
    card_bg_blur.unwrap_or("none")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn content_loses_both_paddings() {
        assert_eq!(card_content_inline_px(400.0), 368.0);
        assert_eq!(title_inline_px(368.0), 0.6 * 368.0);
    }

    #[test]
    fn info_row_is_avatar_gap_and_channel_line() {
        assert_eq!(info_row_inline_px(), 210.0);
        assert_eq!((AVATAR_SIZE_PX, LINE_BLOCK_PX), (48.0, 14.0));
    }

    #[test]
    fn card_height_stacks_title_margin_and_avatar() {
        assert_eq!(card_block_px(), 122.0);
    }

    #[test]
    fn backdrop_filter_falls_back_to_none() {
        assert_eq!(backdrop_filter(None), "none");
        assert_eq!(backdrop_filter(Some("blur(8px)")), "blur(8px)");
    }
}

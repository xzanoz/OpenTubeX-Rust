//! The stylesheet geometry of `FtListPlaylist.scss`
//! (`src/renderer/components/FtListPlaylist/FtListPlaylist.scss`):
//! the playlist thumbnail, its blurred variant, the pinned/YouTube
//! icons, the button stack, and the video-count badge.
//!
//! Caller boundary: Vue rendering, the theme colors
//! (`--primary-color`, `--secondary-text-color`), the
//! `--content-filter` custom property appended to the blur, and the
//! `thumbnail-hover-outline` mixin included from the `ft-list-item`
//! partial stay with the caller. There is no JavaScript unit test
//! for this stylesheet, so the tests below follow its rules.

/// Thumbnail aspect ratio numerator (`aspect-ratio: 16 / 9`),
/// `object-fit: cover`.
pub const THUMBNAIL_ASPECT_WIDTH: f64 = 16.0;
/// Thumbnail aspect ratio denominator.
pub const THUMBNAIL_ASPECT_HEIGHT: f64 = 9.0;
/// Blur radius of the `.blur` thumbnail variant, before the
/// caller's `--content-filter` is appended.
pub const BLUR_RADIUS_PX: f64 = 20.0;
/// Inline-end margin of the pinned and YouTube icons, in em.
pub const ICON_MARGIN_INLINE_END_EM: f64 = 0.3;
/// Video-count badge font size when it carries count text.
pub const COUNT_FONT_SIZE_PX: f64 = 14.0;
/// Video-count badge minimum inline size.
pub const COUNT_MIN_INLINE_PX: f64 = 60.0;
/// Inline padding on each side of the badge's inner label, which
/// never wraps (`white-space: nowrap`).
pub const COUNT_INNER_PADDING_INLINE_PX: f64 = 8.0;

/// Thumbnail block size at a given inline size: the 16/9 ratio.
pub fn thumbnail_block_px(inline_px: f64) -> f64 {
    inline_px * THUMBNAIL_ASPECT_HEIGHT / THUMBNAIL_ASPECT_WIDTH
}

/// Thumbnail inline size at a given block size: the 16/9 ratio.
pub fn thumbnail_inline_px(block_px: f64) -> f64 {
    block_px * THUMBNAIL_ASPECT_WIDTH / THUMBNAIL_ASPECT_HEIGHT
}

/// An icon's inline-end margin at a given font size: `0.3em`.
pub fn icon_margin_inline_end_px(font_size_px: f64) -> f64 {
    ICON_MARGIN_INLINE_END_EM * font_size_px
}

/// The count badge's inline size for a label of the given width:
/// `inline-size: max-content` (label plus both inner paddings),
/// floored at the 60px minimum.
pub fn count_container_inline_px(label_inline_px: f64) -> f64 {
    (label_inline_px + 2.0 * COUNT_INNER_PADDING_INLINE_PX).max(COUNT_MIN_INLINE_PX)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thumbnail_keeps_the_16_by_9_ratio() {
        assert_eq!(thumbnail_block_px(320.0), 180.0);
        assert_eq!(thumbnail_inline_px(180.0), 320.0);
        assert_eq!(thumbnail_block_px(thumbnail_inline_px(90.0)), 90.0);
    }

    #[test]
    fn icon_margin_scales_with_font_size() {
        assert_eq!(icon_margin_inline_end_px(20.0), 6.0);
        assert_eq!(icon_margin_inline_end_px(10.0), 3.0);
    }

    #[test]
    fn count_badge_floors_at_its_minimum() {
        assert_eq!(count_container_inline_px(30.0), 60.0);
        assert_eq!(count_container_inline_px(44.0), 60.0);
    }

    #[test]
    fn count_badge_grows_with_its_label() {
        assert_eq!(count_container_inline_px(80.0), 96.0);
        assert_eq!(count_container_inline_px(120.0), 136.0);
    }
}

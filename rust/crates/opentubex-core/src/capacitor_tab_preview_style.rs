//! The stylesheet geometry of `CapacitorTabPreview.css`
//! (`src/renderer/components/TabBar/CapacitorTabPreview.css`), the
//! 16:9 preview tile shown for a tab on Capacitor: a thumbnail, a
//! round avatar, or a placeholder glyph, with an optional pin badge
//! in the corner.
//!
//! Caller boundary: Vue rendering, the thumbnail/avatar sources,
//! and the theme custom properties (`--secondary-text-color`,
//! `--bg-color`, `--primary-text-color`, `--card-bg-color`) stay
//! with the caller. There is no JavaScript unit test for this
//! stylesheet, so the tests below follow its rules. Preserved
//! quirks: the tile's own font size is 40px so a fallback glyph
//! fills it, page thumbnails anchor to the top instead of the
//! center (`object-position: top`), and the organizer's swipe
//! preview keeps its layout box but is `visibility: hidden`.

/// The tile's aspect ratio, `16 / 9`, at `inline-size: 100%`.
pub const PREVIEW_ASPECT_RATIO: f64 = 16.0 / 9.0;
/// The tile's font size, which sizes a placeholder glyph.
pub const PREVIEW_FONT_PX: f64 = 40.0;
/// The avatar's inline size as a fraction of the tile's
/// (`inline-size: 40%`), square (`aspect-ratio: 1`).
pub const AVATAR_INLINE_FRACTION: f64 = 0.4;
/// The pin badge's inset from the inline-end and block-end edges.
pub const PIN_INSET_PX: f64 = 8.0;
/// The pin badge's padding on every side.
pub const PIN_PADDING_PX: f64 = 6.0;
/// The pin badge's font size, which sizes its glyph.
pub const PIN_FONT_PX: f64 = 14.0;

/// The tile's block size at a given inline size.
pub fn preview_block_px(inline_px: f64) -> f64 {
    inline_px / PREVIEW_ASPECT_RATIO
}

/// The avatar's box size: 40% of the tile's inline size, square,
/// so the same value is its block size.
pub fn avatar_px(preview_inline_px: f64) -> f64 {
    preview_inline_px * AVATAR_INLINE_FRACTION
}

/// The avatar's corner radius: `border-radius: 50%` of its box.
pub fn avatar_radius_px(preview_inline_px: f64) -> f64 {
    avatar_px(preview_inline_px) / 2.0
}

/// The pin badge's corner radius: `border-radius: 50%` of its box,
/// whatever size the caller gives the glyph inside the padding.
pub fn pin_radius_px(pin_box_px: f64) -> f64 {
    pin_box_px / 2.0
}

/// The scale `object-fit: cover` applies to a thumbnail so it fills
/// the tile on both axes, cropping the overflow (the tile is
/// `overflow: hidden`).
pub fn thumbnail_cover_scale(
    preview_inline_px: f64,
    image_inline_px: f64,
    image_block_px: f64,
) -> f64 {
    let inline_scale = preview_inline_px / image_inline_px;
    let block_scale = preview_block_px(preview_inline_px) / image_block_px;
    inline_scale.max(block_scale)
}

/// The block-axis crop offset of a page thumbnail:
/// `object-position: top` pins it to the tile's top edge, so the
/// offset is always zero however much of the image is cropped.
pub fn page_thumbnail_block_offset_px() -> f64 {
    0.0
}

/// Whether the organizer's swipe preview is painted: it keeps its
/// layout box but `visibility: hidden` hides it.
pub fn organizer_swipe_preview_visible() -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tile_is_sixteen_by_nine() {
        assert_eq!(preview_block_px(320.0), 180.0);
        assert_eq!(preview_block_px(160.0), 90.0);
    }

    #[test]
    fn avatar_is_a_circle_at_forty_percent_of_the_tile() {
        assert_eq!(avatar_px(320.0), 128.0);
        assert_eq!(avatar_radius_px(320.0), 64.0);
        assert_eq!(avatar_px(100.0), 40.0);
    }

    #[test]
    fn pin_badge_is_round() {
        // 14px glyph plus 6px padding on both sides.
        assert_eq!(pin_radius_px(PIN_FONT_PX + 2.0 * PIN_PADDING_PX), 13.0);
    }

    #[test]
    fn thumbnail_cover_scales_to_the_larger_axis() {
        // A 16:9 image in a 16:9 tile scales evenly.
        assert_eq!(thumbnail_cover_scale(320.0, 640.0, 360.0), 0.5);
        // A square image must grow until its block size fills 180px.
        assert_eq!(thumbnail_cover_scale(320.0, 200.0, 200.0), 1.6);
        // A tall image is driven by the inline axis.
        assert_eq!(thumbnail_cover_scale(320.0, 160.0, 640.0), 2.0);
    }

    #[test]
    fn page_thumbnail_anchors_to_the_top() {
        assert_eq!(page_thumbnail_block_offset_px(), 0.0);
    }

    #[test]
    fn organizer_swipe_preview_is_hidden() {
        assert!(!organizer_swipe_preview_visible());
    }
}

//! Minimum row heights of `FtListLazyWrapper.css`
//! (`src/renderer/components/FtListLazyWrapper/FtListLazyWrapper.css`),
//! the placeholders that reserve space for lazily mounted list
//! rows. The source notes `helpers/listFirstScreen.js` sizes the
//! rows a list mounts up front with these values.
//!
//! Caller boundary: mounting rows, the values behind
//! `--thumbnail-list-size`, `--thumbnail-list-max-size`,
//! `--thumbnail-list-mobile-max-size`, and `--ui-density`, and the
//! actual row content stay with the caller. A `None` custom
//! property below means the stylesheet fallback applies. There is
//! no JavaScript unit test for this stylesheet, so the tests below
//! follow its rules.

/// Grid placeholder minimum block size.
pub const GRID_MIN_BLOCK_PX: f64 = 264.0;
/// List placeholder minimum block size, at least as tall as the
/// shortest rows such as hashtags.
pub const LIST_MIN_BLOCK_PX: f64 = 131.0;
/// Viewport width at or below which the mobile caps apply:
/// `@media only screen and (width <= 680px)`.
pub const MOBILE_BREAKPOINT_PX: f64 = 680.0;
/// Fallback `--thumbnail-list-size`.
pub const THUMBNAIL_SIZE_FALLBACK_PX: f64 = 336.0;
/// Fallback thumbnail width caps as viewport inline shares:
/// `25vi` normally, `30vi` at the mobile breakpoint.
pub const THUMBNAIL_MAX_VIEWPORT_FRACTION: f64 = 0.25;
pub const THUMBNAIL_MOBILE_MAX_VIEWPORT_FRACTION: f64 = 0.30;
/// Channel image cap before the viewport share: `min(130px, ...)`.
pub const CHANNEL_IMAGE_MAX_PX: f64 = 130.0;
/// Block padding added per unit of `--ui-density` to thumbnail
/// and channel rows.
pub const ROW_PADDING_PER_DENSITY_PX: f64 = 12.0;

/// Whether the mobile caps apply at a viewport width; the media
/// query bound is inclusive.
pub fn is_mobile(viewport_width_px: f64) -> bool {
    viewport_width_px <= MOBILE_BREAKPOINT_PX
}

/// `--list-thumbnail-width`: the thumbnail size capped by the
/// desktop or mobile maximum, each falling back as in the source.
/// On mobile the desktop maximum is ignored entirely.
pub fn thumbnail_width_px(
    viewport_inline_px: f64,
    thumbnail_size_px: Option<f64>,
    max_size_px: Option<f64>,
    mobile_max_size_px: Option<f64>,
) -> f64 {
    let size = thumbnail_size_px.unwrap_or(THUMBNAIL_SIZE_FALLBACK_PX);
    let cap = if is_mobile(viewport_inline_px) {
        mobile_max_size_px.unwrap_or(THUMBNAIL_MOBILE_MAX_VIEWPORT_FRACTION * viewport_inline_px)
    } else {
        max_size_px.unwrap_or(THUMBNAIL_MAX_VIEWPORT_FRACTION * viewport_inline_px)
    };
    size.min(cap)
}

/// Minimum block size of a thumbnail row: the 16:9 thumbnail
/// height plus density-scaled block padding.
pub fn thumbnail_row_min_block_px(
    viewport_inline_px: f64,
    ui_density: f64,
    thumbnail_size_px: Option<f64>,
    max_size_px: Option<f64>,
    mobile_max_size_px: Option<f64>,
) -> f64 {
    thumbnail_width_px(
        viewport_inline_px,
        thumbnail_size_px,
        max_size_px,
        mobile_max_size_px,
    ) * 9.0
        / 16.0
        + ROW_PADDING_PER_DENSITY_PX * ui_density
}

/// Minimum block size of a channel row: the channel image, capped
/// at 130px or the viewport share, plus density-scaled padding.
/// The image keeps its own size instead of following the
/// thumbnail size.
pub fn channel_row_min_block_px(viewport_inline_px: f64, ui_density: f64) -> f64 {
    let fraction = if is_mobile(viewport_inline_px) {
        THUMBNAIL_MOBILE_MAX_VIEWPORT_FRACTION
    } else {
        THUMBNAIL_MAX_VIEWPORT_FRACTION
    };
    CHANNEL_IMAGE_MAX_PX.min(fraction * viewport_inline_px)
        + ROW_PADDING_PER_DENSITY_PX * ui_density
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_placeholders_have_fixed_minima() {
        assert_eq!(GRID_MIN_BLOCK_PX, 264.0);
        assert_eq!(LIST_MIN_BLOCK_PX, 131.0);
    }

    #[test]
    fn breakpoint_is_inclusive() {
        assert!(is_mobile(680.0));
        assert!(!is_mobile(681.0));
    }

    #[test]
    fn thumbnail_width_uses_fallbacks_and_caps() {
        // Desktop: 25vi of 1600 is 400, so the 336 fallback wins.
        assert_eq!(thumbnail_width_px(1600.0, None, None, None), 336.0);
        // Desktop: 25vi of 1000 is 250 and caps the fallback.
        assert_eq!(thumbnail_width_px(1000.0, None, None, None), 250.0);
        // Mobile: 30vi of 600 is 180; a desktop cap is ignored.
        assert_eq!(thumbnail_width_px(600.0, None, Some(90.0), None), 180.0);
        // Explicit size and mobile cap both honored.
        assert_eq!(
            thumbnail_width_px(600.0, Some(200.0), None, Some(150.0)),
            150.0
        );
    }

    #[test]
    fn thumbnail_row_adds_sixteen_nine_height_and_padding() {
        // Width 336, height 189, padding 12 at density 1.
        assert_eq!(
            thumbnail_row_min_block_px(1600.0, 1.0, None, None, None),
            201.0
        );
        assert_eq!(
            thumbnail_row_min_block_px(1600.0, 0.0, None, None, None),
            189.0
        );
    }

    #[test]
    fn channel_row_caps_image_at_130_or_viewport_share() {
        assert_eq!(channel_row_min_block_px(1600.0, 1.0), 142.0);
        // Mobile: 30vi of 400 is 120, below the 130 cap.
        assert_eq!(channel_row_min_block_px(400.0, 1.0), 132.0);
        // Desktop narrow-ish: 25vi of 800 is 200, cap wins.
        assert_eq!(channel_row_min_block_px(800.0, 0.5), 136.0);
    }
}

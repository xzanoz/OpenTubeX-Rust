//! The stylesheet geometry of `DesktopIconSettings.css`
//! (`src/renderer/components/Settings/Appearance/DesktopIconSettings.css`):
//! the desktop-icon preview tile, its masked glyph, the monochrome
//! variant, and the hint below.
//!
//! Caller boundary: Vue rendering, the theme colors (`--bg-color`,
//! `--logo-primary-color`, `--primary-text-color`), and the mask
//! image itself stay with the caller. There is no JavaScript unit
//! test for this stylesheet, so the tests below follow its rules.
//! Preserved quirks: the monochrome icon has no tile (transparent
//! background, text color) and its mask is sized to 140% so the
//! glyph fills the preview the way it matches the taskbar or
//! panel, while the tiled variant's mask fits inside (`contain`)
//! at 100%.

/// Preview tile size, square.
pub const PREVIEW_PX: f64 = 64.0;
/// Tile corner radius as a percentage of its size.
pub const PREVIEW_RADIUS_PERCENT: f64 = 22.5;
/// Mask size of the tiled variant, as a percentage of the tile.
pub const MASK_SIZE_PERCENT: f64 = 100.0;
/// Mask size of the monochrome variant, as a percentage.
pub const MONOCHROME_MASK_SIZE_PERCENT: f64 = 140.0;
/// Hint margin: `margin-block: 0 12px`, so only the block-end
/// margin is set.
pub const HINT_MARGIN_BLOCK_START_PX: f64 = 0.0;
pub const HINT_MARGIN_BLOCK_END_PX: f64 = 12.0;

/// The tile's corner radius: 22.5% of its 64px box.
pub fn preview_radius_px() -> f64 {
    PREVIEW_PX * PREVIEW_RADIUS_PERCENT / 100.0
}

/// The glyph span's size: `block-size`/`inline-size: 100%` of the
/// tile, square.
pub fn glyph_span_px() -> f64 {
    PREVIEW_PX
}

/// The mask size in px: 100% of the tile normally, 140% for the
/// monochrome variant, centered and not repeated either way.
pub fn mask_size_px(monochrome: bool) -> f64 {
    let percent = if monochrome {
        MONOCHROME_MASK_SIZE_PERCENT
    } else {
        MASK_SIZE_PERCENT
    };
    PREVIEW_PX * percent / 100.0
}

/// Block size of the preview plus the hint's block-end margin.
pub fn preview_with_hint_margin_block_px() -> f64 {
    PREVIEW_PX + HINT_MARGIN_BLOCK_END_PX
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tile_radius_is_22_and_a_half_percent() {
        assert_eq!(preview_radius_px(), 14.4);
    }

    #[test]
    fn glyph_span_fills_the_tile() {
        assert_eq!(glyph_span_px(), 64.0);
    }

    #[test]
    fn monochrome_mask_oversizes_the_glyph() {
        assert_eq!(mask_size_px(false), 64.0);
        assert!((mask_size_px(true) - 89.6).abs() < 1e-9);
    }

    #[test]
    fn hint_adds_only_its_block_end_margin() {
        assert_eq!(preview_with_hint_margin_block_px(), 76.0);
    }
}

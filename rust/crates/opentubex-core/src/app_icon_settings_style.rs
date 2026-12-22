//! The stylesheet geometry of `AppIconSettings.css`
//! (`src/renderer/components/Settings/Appearance/AppIconSettings.css`),
//! the app icon preset picker in appearance settings: the preset
//! grid and its tiles.
//!
//! Caller boundary: Vue rendering, the preset data and checked or
//! disabled state, applying the chosen icon, and the theme custom
//! properties (`--secondary-card-bg-color`, `--card-bg-color`,
//! `--primary-color`, `--shape-corner-medium`,
//! `--shape-corner-small`, `--motion-fast-effects`,
//! `--motion-fast-spatial`) stay with the caller. There is no
//! JavaScript unit test for this stylesheet, so the tests below
//! follow its rules. Preserved quirks: the grid column minimum is
//! `min(112px, 100%)` so a narrower container still gets one
//! full-width column, and the radio input inside a disabled tile
//! keeps full opacity because the tile already shows the disabled
//! state.

/// Gap between preset tiles in the grid.
pub const GRID_GAP_PX: f64 = 12.0;
/// The grid column minimum before the container cap:
/// `repeat(auto-fit, minmax(min(112px, 100%), 1fr))`.
pub const COLUMN_MIN_PX: f64 = 112.0;

/// Tile border width; the border color is the secondary card
/// background, or the primary color when checked.
pub const TILE_BORDER_PX: f64 = 2.0;
/// Gap between a tile's icon, label, and radio input.
pub const TILE_GAP_PX: f64 = 8.0;
/// Tile padding, block and inline.
pub const TILE_PADDING_BLOCK_PX: f64 = 12.0;
pub const TILE_PADDING_INLINE_PX: f64 = 8.0;
/// Opacity of a tile whose input is disabled.
pub const TILE_DISABLED_OPACITY: f64 = 0.6;
/// Share of the primary color mixed into the card background of a
/// checked tile, and of a checked tile under the pointer:
/// `color-mix(in srgb, var(--primary-color) 16%, ...)` and `26%`.
pub const CHECKED_PRIMARY_MIX: f64 = 0.16;
pub const CHECKED_HOVER_PRIMARY_MIX: f64 = 0.26;

/// The grid column minimum in a container: 112px, or the whole
/// container when it is narrower.
pub fn column_min_px(container_inline_px: f64) -> f64 {
    COLUMN_MIN_PX.min(container_inline_px)
}

/// How many auto-fit columns fit a container: as many minimum
/// columns plus gaps as fit, at least one.
pub fn column_count(container_inline_px: f64) -> u32 {
    let min = column_min_px(container_inline_px);
    let fit = ((container_inline_px + GRID_GAP_PX) / (min + GRID_GAP_PX)).floor();
    (fit as u32).max(1)
}

/// One column's inline size: the container minus the gaps between
/// columns, split evenly (`1fr` each).
pub fn column_inline_px(container_inline_px: f64, columns: u32) -> f64 {
    (container_inline_px - GRID_GAP_PX * (columns - 1) as f64) / columns as f64
}

/// A tile's content inline size: both inline paddings and both
/// borders come off its width.
pub fn tile_content_inline_px(tile_inline_px: f64) -> f64 {
    tile_inline_px - 2.0 * TILE_PADDING_INLINE_PX - 2.0 * TILE_BORDER_PX
}

/// A tile's content block size: both block paddings and both
/// borders come off its height. The radio input sits at the
/// bottom (`margin-block-start: auto`).
pub fn tile_content_block_px(tile_block_px: f64) -> f64 {
    tile_block_px - 2.0 * TILE_PADDING_BLOCK_PX - 2.0 * TILE_BORDER_PX
}

/// The primary-color share of a tile's background, when it is a
/// `color-mix` of the primary color into the card background:
/// checked tiles only, stronger under the pointer. Unchecked
/// tiles use the plain card or secondary card background instead.
pub fn background_primary_mix(checked: bool, hover: bool) -> Option<f64> {
    match (checked, hover) {
        (true, true) => Some(CHECKED_HOVER_PRIMARY_MIX),
        (true, false) => Some(CHECKED_PRIMARY_MIX),
        (false, _) => None,
    }
}

/// A tile's opacity: dimmed while its input is disabled.
pub fn tile_opacity(disabled: bool) -> f64 {
    if disabled {
        TILE_DISABLED_OPACITY
    } else {
        1.0
    }
}

/// A tile's cursor: `wait` while disabled, `pointer` otherwise.
pub fn tile_cursor(disabled: bool) -> &'static str {
    if disabled {
        "wait"
    } else {
        "pointer"
    }
}

/// The radio input's opacity: always full, even disabled, because
/// the tile already shows the disabled state.
pub fn input_opacity(_disabled: bool) -> f64 {
    1.0
}

/// A tile's corner radius token: the small token while pressed
/// and not disabled, the medium token otherwise.
pub fn tile_radius_token(active: bool, disabled: bool) -> &'static str {
    if active && !disabled {
        "--shape-corner-small"
    } else {
        "--shape-corner-medium"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn columns_auto_fit_at_the_minimum_plus_gap() {
        assert_eq!(column_min_px(400.0), 112.0);
        assert_eq!(column_min_px(80.0), 80.0);
        assert_eq!(column_count(80.0), 1);
        assert_eq!(column_count(112.0), 1);
        assert_eq!(column_count(236.0), 2);
        assert_eq!(column_count(400.0), 3);
    }

    #[test]
    fn columns_split_the_container_minus_gaps() {
        assert_eq!(column_inline_px(400.0, 3), 376.0 / 3.0);
        assert_eq!(column_inline_px(236.0, 2), 112.0);
        assert_eq!(column_inline_px(80.0, 1), 80.0);
    }

    #[test]
    fn tile_content_loses_padding_and_border() {
        assert_eq!(tile_content_inline_px(112.0), 92.0);
        assert_eq!(tile_content_block_px(140.0), 112.0);
    }

    #[test]
    fn checked_tiles_mix_primary_into_the_background() {
        assert_eq!(background_primary_mix(true, false), Some(0.16));
        assert_eq!(background_primary_mix(true, true), Some(0.26));
        assert_eq!(background_primary_mix(false, true), None);
        assert_eq!(background_primary_mix(false, false), None);
    }

    #[test]
    fn disabled_tile_dims_and_waits_but_input_stays_full() {
        assert_eq!(tile_opacity(true), 0.6);
        assert_eq!(tile_opacity(false), 1.0);
        assert_eq!(tile_cursor(true), "wait");
        assert_eq!(tile_cursor(false), "pointer");
        assert_eq!(input_opacity(true), 1.0);
        assert_eq!(input_opacity(false), 1.0);
    }

    #[test]
    fn radius_shrinks_only_while_pressed_and_enabled() {
        assert_eq!(tile_radius_token(true, false), "--shape-corner-small");
        assert_eq!(tile_radius_token(true, true), "--shape-corner-medium");
        assert_eq!(tile_radius_token(false, false), "--shape-corner-medium");
    }
}

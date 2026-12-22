//! The stylesheet layout of `FtAutoGrid.css`
//! (`src/renderer/components/FtAutoGrid/FtAutoGrid.css`), the
//! thumbnail grid and its list variant.
//!
//! Caller boundary: Vue rendering, which variant classes apply,
//! the `--ui-density`, `--thumbnail-grid-size`,
//! `--thumbnail-grid-stretch` and `--shorts-thumbnail-grid-min-size`
//! values, and actual grid placement stay with the caller. There
//! is no JavaScript unit test for this stylesheet, so the tests
//! below follow its rules. Preserved quirks: the plain grid
//! minimum is a fixed 262px with no container cap, the ready and
//! full-width sizes cap at the container, shorts switch back to
//! the ready sizing at widths up to and including 680px, and the
//! list gap is half the grid gap.

/// Grid gap at density 1: `calc(8px * var(--ui-density))`.
pub const GRID_GAP_BASE_PX: f64 = 8.0;
/// List gap at density 1: `calc(4px * var(--ui-density))`.
pub const LIST_GAP_BASE_PX: f64 = 4.0;
/// Plain grid column minimum: `minmax(262px, 1fr)`.
pub const COLUMN_MIN_PX: f64 = 262.0;
/// Width at or below which shorts use the ready sizing.
pub const SHORTS_READY_MAX_WIDTH_PX: f64 = 680.0;

/// The grid gap for a UI density.
pub fn grid_gap_px(ui_density: f64) -> f64 {
    GRID_GAP_BASE_PX * ui_density
}

/// The list gap for a UI density.
pub fn list_gap_px(ui_density: f64) -> f64 {
    LIST_GAP_BASE_PX * ui_density
}

/// The ready column size: the larger of the thumbnail size and
/// its stretch size, capped at the container
/// (`min(max(size, stretch), 100%)`).
pub fn ready_column_px(thumbnail_size_px: f64, stretch_px: f64, container_px: f64) -> f64 {
    thumbnail_size_px.max(stretch_px).min(container_px)
}

/// The full-width column: the whole container, or the ready size
/// once thumbnail sizing is ready (one centered card per row).
pub fn full_width_column_px(
    thumbnail_size_ready: bool,
    thumbnail_size_px: f64,
    stretch_px: f64,
    container_px: f64,
) -> f64 {
    if thumbnail_size_ready {
        ready_column_px(thumbnail_size_px, stretch_px, container_px)
    } else {
        container_px
    }
}

/// The shorts column minimum: capped at the container
/// (`minmax(min(min-size, 100%), 1fr)`), except at narrow widths
/// with ready sizing, where the ready column size takes over.
pub fn shorts_column_min_px(
    viewport_width_px: f64,
    thumbnail_size_ready: bool,
    shorts_min_px: f64,
    thumbnail_size_px: f64,
    stretch_px: f64,
    container_px: f64,
) -> f64 {
    if thumbnail_size_ready && viewport_width_px <= SHORTS_READY_MAX_WIDTH_PX {
        ready_column_px(thumbnail_size_px, stretch_px, container_px)
    } else {
        shorts_min_px.min(container_px)
    }
}

/// Shorts justification: `start`, except narrow ready grids,
/// which return to `space-evenly` like the plain grid.
pub fn shorts_justify_content(viewport_width_px: f64, thumbnail_size_ready: bool) -> &'static str {
    if thumbnail_size_ready && viewport_width_px <= SHORTS_READY_MAX_WIDTH_PX {
        "space-evenly"
    } else {
        "start"
    }
}

/// How many auto-fill columns of at least the minimum fit, at
/// least one. The plain 262px minimum is not capped, so a
/// narrower container still gets one overflowing column track.
pub fn column_count(container_px: f64, gap_px: f64, column_min_px: f64) -> u32 {
    let fit = ((container_px + gap_px) / (column_min_px + gap_px)).floor();
    (fit as u32).max(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gaps_scale_with_density_and_list_is_half() {
        assert_eq!(grid_gap_px(1.0), 8.0);
        assert_eq!(grid_gap_px(1.5), 12.0);
        assert_eq!(list_gap_px(1.0), 4.0);
        assert_eq!(list_gap_px(2.0), grid_gap_px(2.0) / 2.0);
    }

    #[test]
    fn ready_column_is_the_larger_size_capped() {
        assert_eq!(ready_column_px(200.0, 240.0, 800.0), 240.0);
        assert_eq!(ready_column_px(300.0, 240.0, 800.0), 300.0);
        assert_eq!(ready_column_px(300.0, 240.0, 250.0), 250.0);
    }

    #[test]
    fn full_width_is_container_until_ready() {
        assert_eq!(full_width_column_px(false, 200.0, 240.0, 800.0), 800.0);
        assert_eq!(full_width_column_px(true, 200.0, 240.0, 800.0), 240.0);
    }

    #[test]
    fn shorts_switch_at_680_inclusive_only_when_ready() {
        assert_eq!(
            shorts_column_min_px(681.0, true, 150.0, 200.0, 240.0, 800.0),
            150.0
        );
        assert_eq!(
            shorts_column_min_px(680.0, true, 150.0, 200.0, 240.0, 800.0),
            240.0
        );
        assert_eq!(
            shorts_column_min_px(680.0, false, 150.0, 200.0, 240.0, 800.0),
            150.0
        );
        assert_eq!(
            shorts_column_min_px(900.0, false, 150.0, 200.0, 240.0, 100.0),
            100.0
        );
        assert_eq!(shorts_justify_content(680.0, true), "space-evenly");
        assert_eq!(shorts_justify_content(681.0, true), "start");
        assert_eq!(shorts_justify_content(680.0, false), "start");
    }

    #[test]
    fn plain_columns_auto_fill_from_262() {
        assert_eq!(column_count(262.0, 8.0, COLUMN_MIN_PX), 1);
        assert_eq!(column_count(532.0, 8.0, COLUMN_MIN_PX), 2);
        assert_eq!(column_count(531.0, 8.0, COLUMN_MIN_PX), 1);
        assert_eq!(column_count(100.0, 8.0, COLUMN_MIN_PX), 1);
    }
}

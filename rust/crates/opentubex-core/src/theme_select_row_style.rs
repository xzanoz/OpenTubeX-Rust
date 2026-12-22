//! The stylesheet geometry of `themeSelectRow.css`
//! (`src/renderer/components/Settings/Appearance/themeSelectRow.css`),
//! the centered row of theme selects in appearance settings and
//! its two container-query breakpoints.
//!
//! Caller boundary: Vue rendering, the select components, their
//! caption widths, and the `settings-content` container itself stay
//! with the caller. There is no JavaScript unit test for this
//! stylesheet, so the tests below follow its rules. Preserved
//! quirks: both breakpoints are inclusive (`inline-size <= ...`),
//! and at the narrow breakpoint the selects stack in one grid
//! column sized to the widest caption so they share edges.

/// Column gap between selects in the row.
pub const COLUMN_GAP_PX: f64 = 12.0;
/// At or below this container inline size, selects stop shrinking
/// (`flex: 0 0 auto` instead of `flex: 0 1 auto`).
pub const NO_SHRINK_MAX_CONTAINER_PX: f64 = 760.0;
/// At or below this container inline size, the row becomes a
/// single centered grid column and the selects stretch.
pub const STACKED_MAX_CONTAINER_PX: f64 = 460.0;

/// Whether selects may shrink below their content size:
/// `flex: 0 1 auto` above the breakpoint, `flex: 0 0 auto` at or
/// below it. Either way `min-inline-size: 0` and
/// `max-inline-size: 100%` apply in the row layout.
pub fn select_can_shrink(container_inline_px: f64) -> bool {
    container_inline_px > NO_SHRINK_MAX_CONTAINER_PX
}

/// Whether the selects stack in the single grid column.
pub fn is_stacked(container_inline_px: f64) -> bool {
    container_inline_px <= STACKED_MAX_CONTAINER_PX
}

/// A select's inline size in the row: its content size, capped at
/// the container (`max-inline-size: 100%`), and shrunk to the space
/// left for it only where shrinking is allowed.
pub fn row_select_inline_px(
    container_inline_px: f64,
    content_inline_px: f64,
    space_left_px: f64,
) -> f64 {
    let capped = content_inline_px.min(container_inline_px);
    if select_can_shrink(container_inline_px) {
        capped.min(space_left_px)
    } else {
        capped
    }
}

/// The stacked grid column's inline size:
/// `grid-template-columns: minmax(0, max-content)`, so the widest
/// caption sets the width, capped by the container. Every select
/// stretches to this width, border-box.
pub fn stacked_column_inline_px(container_inline_px: f64, widest_caption_px: f64) -> f64 {
    widest_caption_px.min(container_inline_px)
}

/// Total inline size of the row's selects plus the gaps between
/// them, before the row centers them (`justify-content: center`).
pub fn row_inline_px(select_inline_px: &[f64]) -> f64 {
    if select_inline_px.is_empty() {
        return 0.0;
    }
    let gaps = COLUMN_GAP_PX * (select_inline_px.len() - 1) as f64;
    select_inline_px.iter().sum::<f64>() + gaps
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shrinking_stops_at_the_inclusive_breakpoint() {
        assert!(select_can_shrink(761.0));
        assert!(!select_can_shrink(760.0));
        assert!(!select_can_shrink(320.0));
    }

    #[test]
    fn stacking_starts_at_the_inclusive_breakpoint() {
        assert!(!is_stacked(461.0));
        assert!(is_stacked(460.0));
        assert!(is_stacked(320.0));
    }

    #[test]
    fn row_select_shrinks_only_above_the_breakpoint() {
        assert_eq!(row_select_inline_px(900.0, 300.0, 240.0), 240.0);
        assert_eq!(row_select_inline_px(700.0, 300.0, 240.0), 300.0);
        assert_eq!(row_select_inline_px(900.0, 300.0, 400.0), 300.0);
    }

    #[test]
    fn row_select_never_exceeds_the_container() {
        assert_eq!(row_select_inline_px(700.0, 800.0, 800.0), 700.0);
    }

    #[test]
    fn stacked_column_follows_the_widest_caption() {
        assert_eq!(stacked_column_inline_px(400.0, 280.0), 280.0);
        assert_eq!(stacked_column_inline_px(240.0, 280.0), 240.0);
    }

    #[test]
    fn row_total_adds_gaps_between_selects_only() {
        assert_eq!(row_inline_px(&[]), 0.0);
        assert_eq!(row_inline_px(&[200.0]), 200.0);
        assert_eq!(row_inline_px(&[200.0, 180.0, 160.0]), 564.0);
    }
}

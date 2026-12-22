//! The stylesheet layout of `ft-flex-box.css`
//! (`src/renderer/components/ft-flex-box/ft-flex-box.css`), the
//! generic wrapping flex row.
//!
//! Caller boundary: Vue rendering, the children and their sizes,
//! and line breaking stay with the caller. There is no JavaScript
//! unit test for this stylesheet, so the tests below follow its
//! rules. Preserved quirks: distribution is `space-evenly`, so the
//! edge spaces equal the spaces between items, and text inside is
//! not selectable.

/// `flex-flow: row wrap`.
pub const FLEX_DIRECTION: &str = "row";
pub const FLEX_WRAP: &str = "wrap";
/// `justify-content: space-evenly`.
pub const JUSTIFY_CONTENT: &str = "space-evenly";
/// `user-select: none`.
pub const USER_SELECT: &str = "none";

/// One `space-evenly` space on a line: the free inline size split
/// into `items + 1` equal spaces (both edges included). No items,
/// or items that already overflow, leave no space.
pub fn space_evenly_gap_px(container_inline_px: f64, items_inline_px: &[f64]) -> f64 {
    if items_inline_px.is_empty() {
        return 0.0;
    }
    let free = container_inline_px - items_inline_px.iter().sum::<f64>();
    (free / (items_inline_px.len() + 1) as f64).max(0.0)
}

/// Whether an item starts a new line: it wraps when it no longer
/// fits the remaining inline size of the current line. The first
/// item of a line never wraps, even if wider than the container.
pub fn wraps_to_next_line(
    line_used_px: f64,
    item_inline_px: f64,
    container_inline_px: f64,
) -> bool {
    line_used_px > 0.0 && line_used_px + item_inline_px > container_inline_px
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn row_wraps_with_even_spaces_and_no_selection() {
        assert_eq!(FLEX_DIRECTION, "row");
        assert_eq!(FLEX_WRAP, "wrap");
        assert_eq!(JUSTIFY_CONTENT, "space-evenly");
        assert_eq!(USER_SELECT, "none");
    }

    #[test]
    fn even_spaces_include_both_edges() {
        assert_eq!(space_evenly_gap_px(400.0, &[100.0, 100.0]), 200.0 / 3.0);
        assert_eq!(space_evenly_gap_px(400.0, &[100.0]), 150.0);
        assert_eq!(space_evenly_gap_px(400.0, &[]), 0.0);
        assert_eq!(space_evenly_gap_px(100.0, &[80.0, 80.0]), 0.0);
    }

    #[test]
    fn items_wrap_only_past_the_container() {
        assert!(!wraps_to_next_line(0.0, 500.0, 400.0));
        assert!(!wraps_to_next_line(300.0, 100.0, 400.0));
        assert!(wraps_to_next_line(300.0, 101.0, 400.0));
    }
}

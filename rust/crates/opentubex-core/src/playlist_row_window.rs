//! Row-window decisions for long playlists, ported from
//! `src/renderer/composables/usePlaylistRowWindow.js`.
//!
//! Only the part a drag depends on lives here: while rows must stay
//! (`keepsRows`, such as during a drag), rendered rows are never
//! released, so the window only grows by [`JOINING_ROWS`] at a time
//! toward whichever end the drag approaches. That is what lets a
//! drag pass the rows rendered when it started without stalling.
//! Measurement, placeholders, and the ordinary scroll trimming stay
//! with the caller.

/// How many rows join at a time while the others must stay, so that
/// a drag does not stall.
pub const JOINING_ROWS: usize = 100;

/// Rows render well before they come into view, at least this far
/// and twice the list's height.
pub const MIN_RENDER_DISTANCE: f64 = 1600.0;

/// How far beyond the view rows render.
pub fn render_distance(view_height: f64) -> f64 {
    MIN_RENDER_DISTANCE.max(view_height * 2.0)
}

/// Where the list's content starts on screen. A drag translates
/// rows, which their offsets leave out, so rendered bounds come
/// from offsets against this, not from row rects.
pub fn list_top(scroller_rect_top: f64, client_top: f64, scroll_top: f64) -> f64 {
    scroller_rect_top + client_top - scroll_top
}

/// The rendered rows' span on screen, from the first and last row
/// offsets against [`list_top`].
pub fn rendered_bounds(
    list_top: f64,
    first_offset_top: f64,
    last_offset_top: f64,
    last_offset_height: f64,
) -> (f64, f64) {
    (
        list_top + first_offset_top,
        list_top + last_offset_top + last_offset_height,
    )
}

/// Whether the rendered rows run out within render distance of the
/// view's start or end: `(near_start, near_end)`.
pub fn near_render_edges(
    view_top: f64,
    view_bottom: f64,
    rendered_top: f64,
    rendered_bottom: f64,
    view_height: f64,
) -> (bool, bool) {
    let distance = render_distance(view_height);
    (
        view_top - rendered_top < distance,
        rendered_bottom - view_bottom < distance,
    )
}

/// The range while rows must stay: it only grows, by
/// [`JOINING_ROWS`] toward each near end, clamped to the list.
/// Rows already rendered stay rendered, so their slots do not move
/// under the drag, and repeated growth reaches either end of a
/// list far longer than the initial render.
pub fn keeps_rows_range(
    start: usize,
    end: usize,
    length: usize,
    near_start: bool,
    near_end: bool,
) -> (usize, usize) {
    (
        if near_start {
            start.saturating_sub(JOINING_ROWS)
        } else {
            start
        },
        if near_end {
            (end + JOINING_ROWS).min(length)
        } else {
            end.min(length)
        },
    )
}

/// Whether `renderRow` may render one row on demand: never while
/// rows must stay, never outside the list, and not when every row
/// already renders.
pub fn render_row_allowed(
    keeps_rows: bool,
    index: usize,
    length: usize,
    start: usize,
    end: usize,
) -> bool {
    !keeps_rows && index < length && end - start < length
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_drag_grows_the_window_past_the_initial_render() {
        // 1000 rows, 500..600 rendered when the drag starts.
        let (mut start, mut end) = (500, 600);
        // Dragging down: each near-end growth joins 100 more, the
        // start never moves, and the end of the list is reached.
        for expected_end in [700, 800, 900, 1000] {
            (start, end) = keeps_rows_range(start, end, 1000, false, true);
            assert_eq!((start, end), (500, expected_end));
        }
        // Dragging up from there joins upward the same way.
        for expected_start in [400, 300, 200, 100, 0] {
            (start, end) = keeps_rows_range(start, end, 1000, true, false);
            assert_eq!((start, end), (expected_start, 1000));
        }
        // Not near either end, nothing joins.
        assert_eq!(keeps_rows_range(500, 600, 1000, false, false), (500, 600));
        // Growth clamps at both ends of a shorter list.
        assert_eq!(keeps_rows_range(50, 150, 180, true, true), (0, 180));
    }

    #[test]
    fn near_edges_use_offsets_so_drag_translations_do_not_count() {
        // Scroller rect at 100, scrolled 2000: content starts at
        // -1900 on screen whatever the dragged row's translate is.
        let top = list_top(100.0, 0.0, 2000.0);
        assert_eq!(top, -1900.0);
        let (rendered_top, rendered_bottom) = rendered_bounds(top, 1900.0, 2900.0, 50.0);
        assert_eq!((rendered_top, rendered_bottom), (0.0, 1050.0));
        // View 100..700, height 600: distance is the 1600 floor.
        assert_eq!(render_distance(600.0), 1600.0);
        assert_eq!(render_distance(1000.0), 2000.0);
        assert_eq!(
            near_render_edges(100.0, 700.0, rendered_top, rendered_bottom, 600.0),
            (true, true)
        );
        // Rendered far beyond the view on both sides: not near.
        assert_eq!(
            near_render_edges(100.0, 700.0, -2000.0, 3000.0, 600.0),
            (false, false)
        );
    }

    #[test]
    fn single_rows_do_not_render_while_rows_must_stay() {
        assert!(!render_row_allowed(true, 10, 1000, 500, 600));
        assert!(render_row_allowed(false, 10, 1000, 500, 600));
        assert!(!render_row_allowed(false, 1000, 1000, 500, 600));
        assert!(!render_row_allowed(false, 10, 100, 0, 100));
    }
}

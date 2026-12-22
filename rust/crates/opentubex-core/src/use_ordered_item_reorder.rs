//! Pure decisions of `useOrderedItemReorder`
//! (`src/renderer/composables/useOrderedItemReorder.js`), drag reordering
//! of sibling rows in place, committed only on release.
//!
//! Caller boundary: Vue refs and watchers, pointer capture, the DOM
//! rows and style writes, `ResizeObserver`, animation waiting, and the
//! `updateItems` and `announceMoved` callbacks stay with the caller; the
//! offset geometry itself lives in the `reorderOffsets` helper. There
//! is no JavaScript unit test for this composable, so the tests below
//! follow its rules. Preserved quirks: every resting position is a
//! candidate target so a tall row can pass a shorter one, and a resize
//! over 0.01px invalidates the session while fractional dimensions do
//! not.

/// Pointer movement under this many pixels is not a drag yet.
pub const DRAG_THRESHOLD_PX: f64 = 4.0;
/// Row transition while settling or while other rows make room.
pub const ROW_TRANSITION: &str = "transform 160ms ease";
/// Edge auto-scroll speed at full deflection, pixels per second.
pub const EDGE_SCROLL_PX_PER_SECOND: f64 = 600.0;
/// Widest edge band that triggers auto-scroll.
pub const EDGE_BAND_MAX_PX: f64 = 40.0;
/// Row size change past this many pixels stops the drag.
pub const RESIZE_TOLERANCE_PX: f64 = 0.01;

/// Style of a row in the reorder group (`rowStyle` in the source).
#[derive(Clone, Debug, PartialEq)]
pub struct RowStyle {
    pub transition: &'static str,
    pub z_index: u32,
    pub position: &'static str,
    pub background_color: &'static str,
    pub box_shadow: Option<&'static str>,
}

/// The dragged row rides above the others without a transition until
/// it settles; reduced motion removes every transition.
pub fn row_style(dragged: bool, settling: bool, reduced_motion: bool) -> RowStyle {
    RowStyle {
        transition: if reduced_motion || (dragged && !settling) {
            "none"
        } else {
            ROW_TRANSITION
        },
        z_index: if dragged { 2 } else { 1 },
        position: "relative",
        background_color: "var(--reorder-row-color, var(--card-bg-color))",
        box_shadow: dragged.then_some("0 4px 12px rgb(0 0 0 / 18%)"),
    }
}

/// Whether a pointer down starts a session: primary button and no
/// session already running.
pub fn can_start(is_primary: bool, button: i32, has_session: bool) -> bool {
    is_primary && button == 0 && !has_session
}

/// Whether movement is still under the drag threshold.
pub fn under_threshold(start_x: f64, start_y: f64, x: f64, y: f64) -> bool {
    (x - start_x).hypot(y - start_y) < DRAG_THRESHOLD_PX
}

/// Gap between rows, from the first two rects; a single row has none.
pub fn row_gap(first_start: f64, first_size: f64, second_start: Option<f64>) -> f64 {
    second_start.map_or(0.0, |start| start - first_start - first_size)
}

/// One row's geometry: start and size along the list axis.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RowRect {
    pub start: f64,
    pub size: f64,
}

/// Drag offset clamped so the dragged row stays inside the list.
pub fn clamped_offset(rects: &[RowRect], source_index: usize, delta: f64) -> f64 {
    let source = rects[source_index];
    let first = rects[0];
    let last = rects[rects.len() - 1];
    delta.clamp(
        first.start - source.start,
        last.start + last.size - source.start - source.size,
    )
}

/// Target index for a clamped offset: the resting position nearest the
/// dragged row, where positions below the source align by their end so
/// a tall row can pass a shorter one. Ties keep the earlier index, and
/// the source itself is the starting candidate.
pub fn target_index(rects: &[RowRect], source_index: usize, offset: f64) -> usize {
    let source = rects[source_index];
    let mut target = source_index;
    let mut nearest = offset.abs();
    for (index, rect) in rects.iter().enumerate() {
        let destination = if index > source_index {
            rect.start + rect.size - source.size
        } else {
            rect.start
        };
        let distance = (source.start + offset - destination).abs();
        if distance < nearest {
            target = index;
            nearest = distance;
        }
    }
    target
}

/// The order with the dragged id moved to the target index.
pub fn moved_order(ids: &[&str], dragged: &str, target: usize) -> Vec<String> {
    let mut order: Vec<String> = ids
        .iter()
        .filter(|id| **id != dragged)
        .map(|id| (*id).to_owned())
        .collect();
    order.insert(target, dragged.to_owned());
    order
}

/// Edge auto-scroll speed as a share of the maximum: negative near the
/// top edge, positive near the bottom, zero outside the scroller
/// horizontally or away from both edges. The band is at most 40px and
/// at most a third of the height.
pub fn edge_scroll_speed(
    current_x: f64,
    current_y: f64,
    left: f64,
    right: f64,
    top: f64,
    bottom: f64,
) -> f64 {
    let edge = EDGE_BAND_MAX_PX.min((bottom - top) / 3.0);
    if current_x < left || current_x > right {
        0.0
    } else if current_y < top + edge {
        -((top + edge - current_y) / edge).min(1.0)
    } else {
        ((current_y - bottom + edge) / edge).clamp(0.0, 1.0)
    }
}

/// Scroll distance for one frame: speed share of 600px/s over the
/// elapsed time, with the first frame counting 16ms and later frames
/// capped at 32ms.
pub fn scroll_distance(speed: f64, elapsed_ms: Option<f64>) -> f64 {
    let elapsed = elapsed_ms.map_or(16.0, |ms| ms.min(32.0));
    speed * EDGE_SCROLL_PX_PER_SECOND * elapsed / 1000.0
}

/// Whether a row resized enough to invalidate the drag geometry.
pub fn resize_invalidates(old_width: f64, old_height: f64, width: f64, height: f64) -> bool {
    (width - old_width).abs() > RESIZE_TOLERANCE_PX
        || (height - old_height).abs() > RESIZE_TOLERANCE_PX
}

/// Whether a key cancels the drag.
pub fn cancels_drag(key: &str) -> bool {
    key == "Escape"
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rects() -> Vec<RowRect> {
        vec![
            RowRect {
                start: 0.0,
                size: 50.0,
            },
            RowRect {
                start: 50.0,
                size: 50.0,
            },
            RowRect {
                start: 100.0,
                size: 50.0,
            },
        ]
    }

    #[test]
    fn dragged_row_rides_above_without_transition() {
        let dragged = row_style(true, false, false);
        assert_eq!(dragged.transition, "none");
        assert_eq!(dragged.z_index, 2);
        assert_eq!(dragged.box_shadow, Some("0 4px 12px rgb(0 0 0 / 18%)"));
        let settling = row_style(true, true, false);
        assert_eq!(settling.transition, ROW_TRANSITION);
        let other = row_style(false, false, true);
        assert_eq!(other.transition, "none");
        assert_eq!(other.z_index, 1);
        assert_eq!(other.box_shadow, None);
    }

    #[test]
    fn start_threshold_and_gap() {
        assert!(can_start(true, 0, false));
        assert!(!can_start(true, 0, true));
        assert!(under_threshold(0.0, 0.0, 3.0, 0.0));
        assert!(!under_threshold(0.0, 0.0, 4.0, 0.0));
        assert_eq!(row_gap(0.0, 50.0, Some(58.0)), 8.0);
        assert_eq!(row_gap(0.0, 50.0, None), 0.0);
    }

    #[test]
    fn offset_clamps_inside_the_list() {
        let rows = rects();
        assert_eq!(clamped_offset(&rows, 1, 500.0), 50.0);
        assert_eq!(clamped_offset(&rows, 1, -500.0), -50.0);
        assert_eq!(clamped_offset(&rows, 1, 20.0), 20.0);
    }

    #[test]
    fn target_is_the_nearest_resting_position() {
        let rows = rects();
        assert_eq!(target_index(&rows, 0, 0.0), 0);
        assert_eq!(target_index(&rows, 0, 60.0), 1);
        assert_eq!(target_index(&rows, 0, 100.0), 2);
        assert_eq!(target_index(&rows, 2, -60.0), 1);
        assert_eq!(moved_order(&["a", "b", "c"], "a", 2), ["b", "c", "a"]);
    }

    #[test]
    fn edge_scroll_ramps_and_caps() {
        assert_eq!(edge_scroll_speed(50.0, 200.0, 0.0, 100.0, 0.0, 300.0), 0.0);
        assert_eq!(edge_scroll_speed(50.0, 0.0, 0.0, 100.0, 0.0, 300.0), -1.0);
        assert_eq!(edge_scroll_speed(50.0, 300.0, 0.0, 100.0, 0.0, 300.0), 1.0);
        assert_eq!(edge_scroll_speed(150.0, 0.0, 0.0, 100.0, 0.0, 300.0), 0.0);
        assert_eq!(scroll_distance(1.0, None), 9.6);
        assert_eq!(scroll_distance(1.0, Some(100.0)), 19.2);
        assert_eq!(scroll_distance(-0.5, Some(10.0)), -3.0);
    }

    #[test]
    fn resize_and_escape_rules() {
        assert!(!resize_invalidates(100.0, 50.0, 100.005, 50.0));
        assert!(resize_invalidates(100.0, 50.0, 100.02, 50.0));
        assert!(cancels_drag("Escape"));
        assert!(!cancels_drag("Enter"));
    }
}

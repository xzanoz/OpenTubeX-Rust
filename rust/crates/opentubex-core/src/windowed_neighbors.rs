//! Port of `src/renderer/helpers/windowedNeighbors.js`. There is no
//! JavaScript unit test for this module; the tests below cover the
//! branches of the source functions.
//!
//! Windowed rows far from the viewport keep only an empty shell. Focus
//! can stay in a row after the page scrolls away from it, and Tab would
//! then skip the shells next to it, so the rows before and after the
//! focused one mount and stay mounted.
//!
//! The caller owns the DOM: it marks each row with [`ROW_ATTRIBUTE`],
//! mounts a row when [`REVEAL_EVENT`] reaches it, and identifies rows
//! by caller-assigned IDs. It reports rows joining or leaving through
//! [`WindowedNeighbors::refresh_neighbors`], runs the microtask that
//! asks for, and answers the focus questions the source asks the
//! document (whether the focused row is connected and contains the
//! active element, and a row's element siblings).

/// The event dispatched to a row that must mount.
pub const REVEAL_EVENT: &str = "opentubex:reveal-windowed-row";
/// The attribute marking an element as a windowed row.
pub const ROW_ATTRIBUTE: &str = "data-windowed-row";

/// The rows before and after `row` among `rows` in document order,
/// which crosses the sections of a feed. A row not among them has no
/// neighbors.
pub fn neighbor_rows(rows: &[u64], row: u64) -> Vec<u64> {
    let Some(index) = rows.iter().position(|candidate| *candidate == row) else {
        return Vec::new();
    };
    let mut neighbors = Vec::new();
    if index > 0 {
        neighbors.push(rows[index - 1]);
    }
    if index + 1 < rows.len() {
        neighbors.push(rows[index + 1]);
    }
    neighbors
}

/// The focused row and the rows next to it, as the source module keeps
/// them.
#[derive(Debug, Default)]
pub struct WindowedNeighbors {
    focused_row: Option<u64>,
    /// The rows next to the focused one, or `None` when rows changed
    /// since they were looked up.
    neighbor_rows: Option<Vec<u64>>,
    refresh_pending: bool,
}

impl WindowedNeighbors {
    pub fn new() -> Self {
        Self::default()
    }

    /// A row joined or left, which can change the focused row's
    /// neighbors. Returns whether the caller should queue the microtask
    /// that calls [`WindowedNeighbors::refresh_microtask`]; only one
    /// is queued at a time.
    pub fn refresh_neighbors(&mut self) -> bool {
        self.neighbor_rows = None;
        if self.refresh_pending {
            return false;
        }
        self.refresh_pending = true;
        true
    }

    /// The queued microtask ran, once the rows of the update have
    /// registered. Returns the focused row to reveal again when it is
    /// still connected and still contains the active element; the
    /// caller looks its neighbors up afresh and calls
    /// [`WindowedNeighbors::reveal`].
    pub fn refresh_microtask(&mut self, focused_connected_and_contains_focus: bool) -> Option<u64> {
        self.refresh_pending = false;
        if focused_connected_and_contains_focus {
            self.focused_row
        } else {
            None
        }
    }

    /// Mounts the rows before and after `row`, such as when focus
    /// enters it. Returns the neighbor rows to dispatch
    /// [`REVEAL_EVENT`] to, which the caller found with
    /// [`neighbor_rows`] over the page's rows in document order.
    pub fn reveal(&mut self, row: u64, neighbors: Vec<u64>) -> Vec<u64> {
        self.focused_row = Some(row);
        self.neighbor_rows = Some(neighbors.clone());
        neighbors
    }

    /// Whether focus is in a row next to `row`, which keeps it mounted.
    /// `focused_contains_active` is whether the focused row contains
    /// the document's active element; `previous_sibling` and
    /// `next_sibling` are `row`'s element siblings. When rows changed
    /// since focus entered, `recompute_neighbors` looks the focused
    /// row's neighbors up once and the result is kept.
    pub fn is_next_to_focus(
        &mut self,
        row: u64,
        focused_contains_active: bool,
        previous_sibling: Option<u64>,
        next_sibling: Option<u64>,
        recompute_neighbors: impl FnOnce() -> Vec<u64>,
    ) -> bool {
        let Some(focused_row) = self.focused_row else {
            return false;
        };
        if !focused_contains_active {
            return false;
        }
        if previous_sibling == Some(focused_row) || next_sibling == Some(focused_row) {
            return true;
        }
        let neighbors = self.neighbor_rows.get_or_insert_with(recompute_neighbors);
        neighbors.contains(&row)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn neighbors_are_the_rows_before_and_after() {
        let rows = [10, 20, 30, 40];
        assert_eq!(neighbor_rows(&rows, 20), [10, 30]);
        assert_eq!(neighbor_rows(&rows, 10), [20]);
        assert_eq!(neighbor_rows(&rows, 40), [30]);
        assert_eq!(neighbor_rows(&rows, 99), Vec::<u64>::new());
        assert_eq!(neighbor_rows(&[], 10), Vec::<u64>::new());
    }

    #[test]
    fn reveal_mounts_the_neighbors() {
        let mut neighbors = WindowedNeighbors::new();
        assert_eq!(neighbors.reveal(20, vec![10, 30]), [10, 30]);
        assert!(neighbors.is_next_to_focus(10, true, None, Some(20), Vec::new));
        assert!(neighbors.is_next_to_focus(30, true, Some(20), None, Vec::new));
        assert!(!neighbors.is_next_to_focus(40, true, Some(30), None, Vec::new));
    }

    #[test]
    fn nothing_is_next_to_focus_without_a_focused_row() {
        let mut neighbors = WindowedNeighbors::new();
        assert!(!neighbors.is_next_to_focus(10, true, None, Some(20), Vec::new));
    }

    #[test]
    fn focus_leaving_the_row_ends_the_neighborhood() {
        let mut neighbors = WindowedNeighbors::new();
        neighbors.reveal(20, vec![10, 30]);
        assert!(!neighbors.is_next_to_focus(10, false, None, Some(20), Vec::new));
    }

    #[test]
    fn siblings_count_even_when_rows_changed() {
        let mut neighbors = WindowedNeighbors::new();
        neighbors.reveal(20, vec![10, 30]);
        neighbors.refresh_neighbors();
        // The sibling check answers without recomputing neighbors.
        assert!(neighbors.is_next_to_focus(10, true, None, Some(20), || {
            panic!("neighbors recomputed")
        }));
    }

    #[test]
    fn changed_rows_recompute_neighbors_once() {
        let mut neighbors = WindowedNeighbors::new();
        neighbors.reveal(20, vec![10, 30]);
        neighbors.refresh_neighbors();
        let recomputations = Cell::new(0);
        let recompute = || {
            recomputations.set(recomputations.get() + 1);
            vec![15, 30]
        };
        assert!(neighbors.is_next_to_focus(15, true, None, None, recompute));
        assert!(!neighbors.is_next_to_focus(10, true, None, None, || {
            panic!("neighbors recomputed twice")
        }));
        assert_eq!(recomputations.get(), 1);
    }

    #[test]
    fn only_one_refresh_microtask_is_queued() {
        let mut neighbors = WindowedNeighbors::new();
        neighbors.reveal(20, vec![10, 30]);
        assert!(neighbors.refresh_neighbors());
        assert!(!neighbors.refresh_neighbors());
        assert_eq!(neighbors.refresh_microtask(true), Some(20));
        assert!(neighbors.refresh_neighbors());
    }

    #[test]
    fn the_microtask_reveals_only_a_still_focused_row() {
        let mut neighbors = WindowedNeighbors::new();
        neighbors.reveal(20, vec![10, 30]);
        neighbors.refresh_neighbors();
        assert_eq!(neighbors.refresh_microtask(false), None);

        let mut neighbors = WindowedNeighbors::new();
        neighbors.refresh_neighbors();
        assert_eq!(neighbors.refresh_microtask(true), None);
    }
}

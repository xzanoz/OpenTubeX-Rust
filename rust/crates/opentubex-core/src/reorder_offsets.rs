//! Port of `src/renderer/helpers/reorderOffsets.js`.
//! Exercised by `tests/unit/ordered-item-reorder.test.mjs` through the
//! reorder composable; the tests below pin the same arithmetic directly.

use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, Copy)]
pub struct ReorderRect<'a> {
    pub id: &'a str,
    pub start: f64,
    pub size: f64,
}

/// Transforms that visually place items in a proposed order. Items already
/// in place (offset zero) are left out; freely moving items take
/// `dragged_offset` instead of their slot offset but still advance the
/// cursor, as do unknown ids not at all.
pub fn compute_reorder_offsets(
    rects: &[ReorderRect<'_>],
    reordered_ids: &[&str],
    gap: f64,
    freely_moving_ids: &HashSet<&str>,
    dragged_offset: f64,
) -> HashMap<String, f64> {
    let mut offsets = HashMap::new();
    let rect_by_id: HashMap<&str, &ReorderRect<'_>> =
        rects.iter().map(|rect| (rect.id, rect)).collect();
    let mut cursor = rects.first().map_or(0.0, |rect| rect.start);

    for item_id in reordered_ids {
        let Some(rect) = rect_by_id.get(item_id) else {
            continue;
        };
        let offset = if freely_moving_ids.contains(item_id) {
            dragged_offset
        } else {
            cursor - rect.start
        };
        if offset != 0.0 {
            offsets.insert((*item_id).to_owned(), offset);
        }
        cursor += rect.size + gap;
    }

    offsets
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rects() -> [ReorderRect<'static>; 3] {
        [
            ReorderRect {
                id: "a",
                start: 0.0,
                size: 40.0,
            },
            ReorderRect {
                id: "b",
                start: 48.0,
                size: 40.0,
            },
            ReorderRect {
                id: "c",
                start: 96.0,
                size: 40.0,
            },
        ]
    }

    #[test]
    fn unchanged_order_needs_no_offsets() {
        let offsets =
            compute_reorder_offsets(&rects(), &["a", "b", "c"], 8.0, &HashSet::new(), 0.0);
        assert!(offsets.is_empty());
    }

    #[test]
    fn swapped_items_move_to_each_others_slots() {
        let offsets =
            compute_reorder_offsets(&rects(), &["b", "a", "c"], 8.0, &HashSet::new(), 0.0);
        assert_eq!(offsets.get("b"), Some(&-48.0));
        assert_eq!(offsets.get("a"), Some(&48.0));
        assert!(!offsets.contains_key("c"));
    }

    #[test]
    fn freely_moving_items_follow_the_drag_but_keep_their_slot() {
        let freely: HashSet<&str> = ["b"].into_iter().collect();
        let offsets = compute_reorder_offsets(&rects(), &["a", "b", "c"], 8.0, &freely, 12.5);
        assert_eq!(offsets.get("b"), Some(&12.5));
        assert_eq!(offsets.len(), 1);
    }

    #[test]
    fn unknown_ids_are_skipped_without_advancing_the_cursor() {
        let offsets =
            compute_reorder_offsets(&rects(), &["missing", "b", "a"], 8.0, &HashSet::new(), 0.0);
        assert_eq!(offsets.get("b"), Some(&-48.0));
        assert_eq!(offsets.get("a"), Some(&48.0));
    }

    #[test]
    fn cursor_starts_at_the_first_rect() {
        let rects = [ReorderRect {
            id: "a",
            start: 100.0,
            size: 40.0,
        }];
        let offsets = compute_reorder_offsets(&rects, &["a"], 8.0, &HashSet::new(), 0.0);
        assert!(offsets.is_empty());
        assert!(compute_reorder_offsets(&[], &["a"], 8.0, &HashSet::new(), 0.0).is_empty());
    }
}

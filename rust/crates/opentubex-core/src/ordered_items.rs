//! Ordered-list moves that preserve entries a view does not render,
//! ported from `src/orderedItems.js`. Behavior matches the JavaScript
//! original, including its no-op cases; where JavaScript returns the
//! input array unchanged, these functions return a clone of it.
//! The unit tests below mirror `tests/unit/ordered-items.test.mjs` and
//! the `moveItemByVisibleOffset` cases of
//! `tests/unit/ordered-item-reorder.test.mjs` (the pointer-drag,
//! scrolling, and announcement parts of that file live in the Vue
//! composable, not in `orderedItems.js`, so they are not ported here).

use std::collections::{HashMap, HashSet};

fn position(ids: &[String], id: &str) -> Option<usize> {
    ids.iter().position(|other| other == id)
}

/// JavaScript `splice(index, 0, item)`: a negative index counts back
/// from the end, and an index past the end appends.
fn splice_insert<T>(items: &mut Vec<T>, index: isize, item: T) {
    let len = items.len() as isize;
    let at = if index < 0 {
        (len + index).max(0)
    } else {
        index.min(len)
    };
    items.insert(at as usize, item);
}

/// Moves an item relative to its visible neighbors while preserving
/// entries that are unavailable in the current environment.
pub fn move_item_by_visible_offset(
    items: &[String],
    visible_items: &[String],
    item_id: &str,
    offset: isize,
) -> Vec<String> {
    let Some(visible_index) = position(visible_items, item_id) else {
        return items.to_vec();
    };
    let target_index = visible_index as isize + offset;
    let Some(target_id) = usize::try_from(target_index)
        .ok()
        .and_then(|index| visible_items.get(index))
    else {
        return items.to_vec();
    };

    let mut reordered = items.to_vec();
    let Some(source_index) = position(&reordered, item_id) else {
        return items.to_vec();
    };
    reordered.remove(source_index);
    // Like the original, a target missing from `items` gives index -1,
    // and the splice below then counts back from the end.
    let target_at = position(&reordered, target_id).map_or(-1, |index| index as isize);
    splice_insert(
        &mut reordered,
        target_at + if offset > 0 { 1 } else { 0 },
        item_id.to_string(),
    );
    reordered
}

/// Where a dropped item goes in the full list, which can hold items the
/// list does not render: right after the item rendered before it, or
/// right before the one rendered after it when it was dropped first.
/// `None` when its neighbors are missing (the original returns -1).
pub fn dropped_index(ids: &[String], id: &str, order: &[String]) -> Option<usize> {
    let rest: Vec<&String> = ids.iter().filter(|other| other.as_str() != id).collect();
    let rest_position = |wanted: &String| rest.iter().position(|other| *other == wanted);
    match position(order, id) {
        Some(at) if at > 0 => rest_position(&order[at - 1]).map(|index| index + 1),
        _ => order.get(1).and_then(rest_position),
    }
}

/// Moves an item next to its new rendered neighbors in the full list,
/// which can hold items the list does not render. Returns the list
/// unchanged when the item or its neighbors are missing, such as after
/// another window removed them.
pub fn move_item_to_rendered_order<T: Clone>(
    items: &[T],
    get_id: impl Fn(&T) -> &str,
    id: &str,
    order: &[String],
) -> Vec<T> {
    let ids: Vec<String> = items.iter().map(|item| get_id(item).to_string()).collect();
    let (Some(from), Some(to)) = (position(&ids, id), dropped_index(&ids, id, order)) else {
        return items.to_vec();
    };
    if to == from {
        return items.to_vec();
    }
    let mut moved = items.to_vec();
    let item = moved.remove(from);
    splice_insert(&mut moved, to as isize, item);
    moved
}

/// Puts playlist entries into the given order, in the positions they
/// hold now. Entries that the order leaves out, such as ones added
/// since it was taken, keep their positions. The playlist datastore
/// saves orders this way, and views show orders that are still being
/// saved the same way.
pub fn apply_entry_order<T: Clone>(
    entries: &[T],
    get_playlist_item_id: impl Fn(&T) -> &str,
    playlist_item_ids: &[String],
) -> Vec<T> {
    // A repeated ID keeps its last position, as in a JavaScript Map.
    let order: HashMap<&str, usize> = playlist_item_ids
        .iter()
        .enumerate()
        .map(|(index, id)| (id.as_str(), index))
        .collect();
    let mut moved: Vec<&T> = entries
        .iter()
        .filter(|entry| order.contains_key(get_playlist_item_id(entry)))
        .collect();
    moved.sort_by_key(|entry| order[get_playlist_item_id(entry)]);
    let mut next = moved.into_iter();
    entries
        .iter()
        .map(|entry| {
            if order.contains_key(get_playlist_item_id(entry)) {
                next.next()
                    .expect("one moved entry per ordered slot")
                    .clone()
            } else {
                entry.clone()
            }
        })
        .collect()
}

/// Puts items that are missing from a list back where a remembered
/// order had them: each right after the closest item before it in the
/// remembered order that the result holds, or first. A remembered
/// order that keeps removed items lets several removals be undone in
/// any order. Only missing items `include` accepts are put back.
pub fn merge_remembered_order_with(
    ids: &[String],
    remembered_ids: &[String],
    include: impl Fn(&str) -> bool,
) -> Vec<String> {
    let mut present: HashSet<&str> = ids.iter().map(String::as_str).collect();
    // Insertions grouped by the item they follow; `None` is the start.
    let mut insertions: HashMap<Option<&str>, Vec<&str>> = HashMap::new();
    let mut anchor: Option<&str> = None;
    for id in remembered_ids {
        if present.contains(id.as_str()) {
            anchor = Some(id);
        } else if include(id) {
            present.insert(id);
            insertions.entry(anchor).or_default().push(id);
        }
    }
    if insertions.is_empty() {
        return ids.to_vec();
    }
    let mut result: Vec<String> = insertions.get(&None).map_or_else(Vec::new, |group| {
        group.iter().map(|id| id.to_string()).collect()
    });
    for id in ids {
        result.push(id.clone());
        if let Some(group) = insertions.get(&Some(id.as_str())) {
            result.extend(group.iter().map(|inserted| inserted.to_string()));
        }
    }
    result
}

/// [`merge_remembered_order_with`] putting back every missing item,
/// the JavaScript default.
pub fn merge_remembered_order(ids: &[String], remembered_ids: &[String]) -> Vec<String> {
    merge_remembered_order_with(ids, remembered_ids, |_| true)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(list: &[&str]) -> Vec<String> {
        list.iter().map(|id| id.to_string()).collect()
    }

    #[test]
    fn moves_visible_items_without_dropping_unavailable_entries() {
        assert_eq!(
            move_item_by_visible_offset(
                &ids(&["home", "trending", "subscriptions", "history"]),
                &ids(&["home", "subscriptions", "history"]),
                "subscriptions",
                -1,
            ),
            ids(&["subscriptions", "home", "trending", "history"])
        );
    }

    #[test]
    fn pointer_reorders_preserve_hidden_entries_like_move_buttons() {
        // The (source, destination) pairs of ordered-item-reorder.test.mjs,
        // with the results moveItemByVisibleOffset gives for them.
        let items = ids(&["a", "hidden", "b", "other-category", "c"]);
        let visible = ids(&["a", "b", "c"]);
        for (source, destination, expected) in [
            (
                0isize,
                1isize,
                vec!["hidden", "b", "a", "other-category", "c"],
            ),
            (
                0isize,
                2isize,
                vec!["hidden", "b", "other-category", "c", "a"],
            ),
            (
                2isize,
                0isize,
                vec!["c", "a", "hidden", "b", "other-category"],
            ),
            (
                1isize,
                0isize,
                vec!["b", "a", "hidden", "other-category", "c"],
            ),
        ] {
            assert_eq!(
                move_item_by_visible_offset(
                    &items,
                    &visible,
                    &visible[source as usize],
                    destination - source,
                ),
                ids(&expected),
                "move {source} -> {destination}"
            );
        }
    }

    #[test]
    fn move_by_visible_offset_is_a_no_op_without_a_target() {
        let items = ids(&["a", "b"]);
        assert_eq!(move_item_by_visible_offset(&items, &items, "a", -1), items);
        assert_eq!(move_item_by_visible_offset(&items, &items, "b", 1), items);
        assert_eq!(
            move_item_by_visible_offset(&items, &items, "missing", 1),
            items
        );
        // Visible but absent from the full list.
        assert_eq!(
            move_item_by_visible_offset(&items, &ids(&["a", "gone"]), "gone", -1),
            items
        );
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    struct Pin {
        id: String,
    }

    fn pins(list: &[&str]) -> Vec<Pin> {
        list.iter().map(|id| Pin { id: id.to_string() }).collect()
    }

    #[test]
    fn moves_a_dropped_item_next_to_its_rendered_neighbors() {
        let moved = move_item_to_rendered_order(
            &pins(&["a", "hidden", "b", "c"]),
            |pin| &pin.id,
            "c",
            &ids(&["c", "a", "b"]),
        );
        assert_eq!(moved, pins(&["c", "a", "hidden", "b"]));
    }

    #[test]
    fn rejects_a_drop_whose_neighbor_another_window_removed() {
        // Rendered [a, b, c] became [c, a, b], but the saved list no longer has a.
        let saved = pins(&["b", "c"]);
        assert_eq!(
            move_item_to_rendered_order(&saved, |pin| &pin.id, "c", &ids(&["c", "a", "b"])),
            saved
        );
    }

    #[test]
    fn dropped_index_reports_missing_neighbors() {
        let full = ids(&["a", "hidden", "b"]);
        assert_eq!(dropped_index(&full, "b", &ids(&["b", "a"])), Some(0));
        assert_eq!(dropped_index(&full, "a", &ids(&["b", "a"])), Some(2));
        assert_eq!(dropped_index(&full, "a", &ids(&["gone", "a"])), None);
        assert_eq!(dropped_index(&full, "a", &ids(&["a"])), None);
    }

    #[test]
    fn apply_entry_order_keeps_unlisted_entries_in_place() {
        let entries = pins(&["a", "new", "b", "c"]);
        assert_eq!(
            apply_entry_order(&entries, |pin| &pin.id, &ids(&["c", "a", "b"])),
            pins(&["c", "new", "a", "b"])
        );
        assert_eq!(
            apply_entry_order(&entries, |pin| &pin.id, &ids(&[])),
            entries
        );
    }

    #[test]
    fn puts_removed_items_back_when_removals_are_undone_in_any_order() {
        let remembered = ids(&["a", "b", "c", "d"]);
        // b and then a were removed. Undoing b and then a restores the first order.
        let with_b = merge_remembered_order_with(&ids(&["c", "d"]), &remembered, |id| id == "b");
        assert_eq!(with_b, ids(&["b", "c", "d"]));
        assert_eq!(
            merge_remembered_order_with(&with_b, &remembered, |id| id == "a"),
            ids(&["a", "b", "c", "d"])
        );

        // b and then c were removed from [a, b, c]. Undoing b and then c keeps c after b.
        let without_c =
            merge_remembered_order_with(&ids(&["a"]), &ids(&["a", "b", "c"]), |id| id == "b");
        assert_eq!(
            merge_remembered_order_with(&without_c, &ids(&["a", "b", "c"]), |id| id == "c"),
            ids(&["a", "b", "c"])
        );
    }

    #[test]
    fn remembers_removed_items_against_a_list_that_changed_since() {
        // d was removed from [a, b, c, d], then the list was reordered and e was added.
        assert_eq!(
            merge_remembered_order(&ids(&["c", "a", "b", "e"]), &ids(&["a", "b", "c", "d"])),
            ids(&["c", "d", "a", "b", "e"])
        );
        // Nothing missing: the list comes back as it was.
        assert_eq!(
            merge_remembered_order(&ids(&["a", "b"]), &ids(&["a", "b"])),
            ids(&["a", "b"])
        );
    }
}

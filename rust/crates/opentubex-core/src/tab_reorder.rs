//! Tab strip reordering, ported from
//! `src/renderer/components/TabBar/tabReorder.js`. The unit tests mirror
//! the tabReorder tests in `tests/unit/tab-reorder.test.mjs`; the
//! pendingTabOrder tests there belong to a different module.
//!
//! JavaScript `Set`s become slices checked with `contains`, and the drop
//! slots `Map` becomes a `Vec` of pairs in run order.

use std::collections::HashMap;

/// A tab as the reorder logic sees it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tab {
    pub id: String,
    pub is_pinned: bool,
}

/// A strip item's position: `start` and `size` along the strip, growing
/// toward its end, also in right-to-left layouts.
#[derive(Debug, Clone, PartialEq)]
pub struct TabRect {
    pub id: String,
    pub start: f64,
    pub size: f64,
}

/// Whether a strip item is a tab or a group header.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StripItemKind {
    Tab,
    Group,
}

/// One item of the tab strip: a tab, or a group header carrying its group.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StripItem {
    pub id: String,
    pub kind: StripItemKind,
    pub is_pinned: bool,
    /// The header item of the group this tab belongs to, if any.
    pub group_item_id: Option<String>,
    /// For a tab, the group it belongs to.
    pub tab_group_id: Option<String>,
    /// For a group header, its group ID and whether it is collapsed.
    pub group: Option<(String, bool)>,
}

/// The units a drag moves past: a dragged group header carries its tabs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DragUnit {
    pub id: String,
    /// The strip items that move together.
    pub item_ids: Vec<String>,
    pub is_pinned: bool,
    pub kind: StripItemKind,
    /// The group a tab belongs to, or a header's group.
    pub group_id: Option<String>,
    /// Whether this is the header of a group whose tabs show.
    pub is_expanded_group: bool,
}

/// The group around a run of dragged units in the proposed order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DropSlot {
    pub group_id: Option<String>,
    pub at_group_end: bool,
}

/// The tabs that should move when a drag starts. A mixed pinned and
/// unpinned selection is split because those groups cannot cross each other.
pub fn get_dragged_tab_ids(
    tabs: &[Tab],
    selected_tab_ids: &[&str],
    source_tab_id: &str,
) -> Vec<String> {
    if !selected_tab_ids.contains(&source_tab_id) || selected_tab_ids.len() < 2 {
        return vec![source_tab_id.to_string()];
    }
    let source_is_pinned = tabs
        .iter()
        .find(|tab| tab.id == source_tab_id)
        .is_some_and(|tab| tab.is_pinned);
    tabs.iter()
        .filter(|tab| {
            selected_tab_ids.contains(&tab.id.as_str()) && tab.is_pinned == source_is_pinned
        })
        .map(|tab| tab.id.clone())
        .collect()
}

/// Build the tab order produced by shifting every dragged tab by the same
/// number of positions. Selected tabs keep the spacing between them.
pub fn build_shifted_tab_ids(
    tab_ids: &[String],
    dragged_tab_ids: &[String],
    index_shift: i64,
) -> Vec<String> {
    let remaining: Vec<&String> = tab_ids
        .iter()
        .filter(|id| !dragged_tab_ids.contains(id))
        .collect();
    let target_indexes: Vec<i64> = tab_ids
        .iter()
        .enumerate()
        .filter(|(_, id)| dragged_tab_ids.contains(id))
        .map(|(index, _)| index as i64 + index_shift)
        .collect();
    let (mut dragged_index, mut remaining_index) = (0, 0);
    (0..tab_ids.len() as i64)
        .map(|index| {
            if target_indexes.contains(&index) {
                let id = dragged_tab_ids[dragged_index].clone();
                dragged_index += 1;
                id
            } else {
                let id = remaining[remaining_index].clone();
                remaining_index += 1;
                id
            }
        })
        .collect()
}

/// Rebuild a pending drag against the current tab set. Tabs opened or closed
/// during the settle animation remain present and the shift is clamped again
/// to the current pinned or unpinned group.
pub fn build_current_shifted_tab_ids(
    tabs: &[Tab],
    dragged_tab_ids: &[&str],
    index_shift: i64,
    is_pinned: bool,
) -> Vec<String> {
    let tab_ids: Vec<String> = tabs.iter().map(|tab| tab.id.clone()).collect();
    let current_dragged: Vec<String> = tabs
        .iter()
        .filter(|tab| dragged_tab_ids.contains(&tab.id.as_str()) && tab.is_pinned == is_pinned)
        .map(|tab| tab.id.clone())
        .collect();
    if current_dragged.is_empty() {
        return tab_ids;
    }
    let dragged_indexes: Vec<i64> = current_dragged
        .iter()
        .map(|id| tab_ids.iter().position(|tab_id| tab_id == id).unwrap() as i64)
        .collect();
    let pinned_count = tabs.iter().filter(|tab| tab.is_pinned).count() as i64;
    let group_start = if is_pinned { 0 } else { pinned_count };
    let group_end = if is_pinned {
        pinned_count - 1
    } else {
        tabs.len() as i64 - 1
    };
    let min_shift = group_start - dragged_indexes.iter().min().unwrap();
    let max_shift = group_end - dragged_indexes.iter().max().unwrap();
    let clamped_shift = index_shift.clamp(min_shift, max_shift);
    build_shifted_tab_ids(&tab_ids, &current_dragged, clamped_shift)
}

/// Convert the source tab's dragged center into a shared positional shift for
/// all dragged tabs, retaining their spacing and the pinned boundary. The
/// dragged tab passes another once its center passes the other's center, or
/// once it reaches its resting position past the other, whichever comes
/// first. A dragged group longer than the item it passes thereby stays in
/// its slot instead of sliding over the items before it.
pub fn get_tab_index_shift(
    rects: &[TabRect],
    dragged_tab_ids: &[&str],
    source_index: usize,
    dragged_center: f64,
    group_start_index: usize,
    group_end_index: usize,
) -> i64 {
    let mut target_index = source_index as i64;
    let half_size = rects[source_index].size / 2.0;
    for (index, rect) in rects
        .iter()
        .enumerate()
        .take(group_end_index + 1)
        .skip(group_start_index)
    {
        if index == source_index {
            continue;
        }
        let center = rect.start + rect.size / 2.0;
        if index < source_index
            && (dragged_center <= center || dragged_center - half_size <= rect.start)
        {
            target_index = target_index.min(index as i64);
        } else if index > source_index
            && (dragged_center >= center || dragged_center + half_size >= rect.start + rect.size)
        {
            target_index = target_index.max(index as i64);
        }
    }
    let dragged_indexes: Vec<i64> = rects
        .iter()
        .enumerate()
        .filter(|(_, rect)| dragged_tab_ids.contains(&rect.id.as_str()))
        .map(|(index, _)| index as i64)
        .collect();
    let min_shift = group_start_index as i64 - dragged_indexes.iter().min().unwrap();
    let max_shift = group_end_index as i64 - dragged_indexes.iter().max().unwrap();
    (target_index - source_index as i64).clamp(min_shift, max_shift)
}

/// Split the strip into the units a drag moves past. A dragged group header
/// carries its tabs and passes other groups as a whole, while a dragged tab
/// passes one item at a time, so it can join a group.
pub fn build_drag_units(items: &[StripItem], dragged_item_ids: &[&str]) -> Vec<DragUnit> {
    let moves_groups = items.iter().any(|item| {
        item.kind == StripItemKind::Group && dragged_item_ids.contains(&item.id.as_str())
    });
    let mut units: Vec<DragUnit> = Vec::new();
    for item in items {
        if moves_groups {
            if let (Some(group_item_id), Some(previous)) = (&item.group_item_id, units.last_mut()) {
                if *group_item_id == previous.id {
                    previous.item_ids.push(item.id.clone());
                    continue;
                }
            }
        }
        units.push(DragUnit {
            id: item.id.clone(),
            item_ids: vec![item.id.clone()],
            is_pinned: item.is_pinned,
            kind: item.kind,
            group_id: match item.kind {
                StripItemKind::Group => item.group.as_ref().map(|(id, _)| id.clone()),
                StripItemKind::Tab => {
                    if item.group_item_id.is_none() {
                        None
                    } else {
                        item.tab_group_id.clone()
                    }
                }
            },
            is_expanded_group: item.kind == StripItemKind::Group
                && item.group.as_ref().is_some_and(|(_, collapsed)| !collapsed),
        });
    }
    units
}

/// The group around each run of dragged units in the proposed order. Between
/// a group's header and its last tab they join it. Right after its last tab,
/// a tab could belong to either side, which [`get_drop_group_id`] settles.
/// The units of one run share one slot.
pub fn get_drop_slots(
    ordered_units: &[DragUnit],
    dragged_unit_ids: &[&str],
) -> HashMap<String, DropSlot> {
    let mut slots = HashMap::new();
    let mut previous: Option<&DragUnit> = None;
    let mut run: Vec<&str> = Vec::new();
    let mut close_run = |run: &mut Vec<&str>,
                         previous: Option<&DragUnit>,
                         next: Option<&DragUnit>| {
        if run.is_empty() {
            return;
        }
        let slot = match next {
            Some(next) if next.kind == StripItemKind::Tab && next.group_id.is_some() => DropSlot {
                group_id: next.group_id.clone(),
                at_group_end: false,
            },
            _ => {
                let group_id = match previous {
                    Some(previous)
                        if previous.kind == StripItemKind::Tab || previous.is_expanded_group =>
                    {
                        previous.group_id.clone()
                    }
                    _ => None,
                };
                DropSlot {
                    at_group_end: group_id.is_some(),
                    group_id,
                }
            }
        };
        for unit_id in run.drain(..) {
            slots.insert(unit_id.to_string(), slot.clone());
        }
    };
    for unit in ordered_units {
        if dragged_unit_ids.contains(&unit.id.as_str()) {
            run.push(&unit.id);
            continue;
        }
        close_run(&mut run, previous, Some(unit));
        previous = Some(unit);
    }
    close_run(&mut run, previous, None);
    slots
}

/// At the end of a group, tabs join it only while held back from their
/// resting position in the slot: a tab from inside the group leaves once
/// pulled past it, and one from outside joins once pushed back before it.
/// `past_resting_position` is how far the dragged tab is past its resting
/// position, toward the end of the strip.
pub fn get_drop_group_id(
    slot: &DropSlot,
    source_group_id: Option<&str>,
    past_resting_position: f64,
    threshold: f64,
) -> Option<String> {
    if !slot.at_group_end {
        return slot.group_id.clone();
    }
    let stays_inside = if slot.group_id.as_deref() == source_group_id {
        past_resting_position <= threshold
    } else {
        past_resting_position < -threshold
    };
    if stays_inside {
        slot.group_id.clone()
    } else {
        None
    }
}

/// The tabs that end their group in the strip, where the group's line ends.
/// `get_group_id` gives the group a tab shows it belongs to.
pub fn get_group_end_tab_ids(
    ordered_items: &[StripItem],
    get_group_id: impl Fn(&StripItem) -> Option<&str>,
) -> Vec<&str> {
    let mut tab_ids = Vec::new();
    for (index, item) in ordered_items.iter().enumerate() {
        if item.kind != StripItemKind::Tab {
            continue;
        }
        let Some(group_id) = get_group_id(item) else {
            continue;
        };
        let next = ordered_items.get(index + 1);
        if next.is_none_or(|next| {
            next.kind != StripItemKind::Tab || get_group_id(next) != Some(group_id)
        }) {
            tab_ids.push(item.id.as_str());
        }
    }
    tab_ids
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tabs() -> Vec<Tab> {
        ["a", "b", "c", "d", "e"]
            .iter()
            .enumerate()
            .map(|(index, id)| Tab {
                id: id.to_string(),
                is_pinned: index == 0,
            })
            .collect()
    }

    fn ids(list: &[&str]) -> Vec<String> {
        list.iter().map(|id| id.to_string()).collect()
    }

    #[test]
    fn shifts_selected_tabs_together_without_collapsing_the_gaps() {
        let tabs = tabs();
        let dragged = get_dragged_tab_ids(&tabs, &["b", "d"], "d");
        let tab_ids: Vec<String> = tabs.iter().map(|tab| tab.id.clone()).collect();
        assert_eq!(dragged, ids(&["b", "d"]));
        assert_eq!(
            build_shifted_tab_ids(&tab_ids, &dragged, 1),
            ids(&["a", "c", "b", "e", "d"])
        );
    }

    #[test]
    fn moves_a_dragged_group_past_a_shorter_item_once_it_reaches_its_slot() {
        // Rows of 30 with gaps of 2: a, b, then a group of eight rows, then c
        let rects = vec![
            TabRect {
                id: "a".into(),
                start: 0.0,
                size: 30.0,
            },
            TabRect {
                id: "b".into(),
                start: 32.0,
                size: 30.0,
            },
            TabRect {
                id: "group".into(),
                start: 64.0,
                size: 254.0,
            },
            TabRect {
                id: "c".into(),
                start: 320.0,
                size: 30.0,
            },
        ];
        let shift_at =
            |offset: f64| get_tab_index_shift(&rects, &["group"], 2, 64.0 + 127.0 + offset, 0, 3);
        assert_eq!(shift_at(-31.0), 0);
        assert_eq!(shift_at(-32.0), -1);
        assert_eq!(shift_at(-63.0), -1);
        assert_eq!(shift_at(-64.0), -2);
        assert_eq!(shift_at(31.0), 0);
        assert_eq!(shift_at(32.0), 1);
        // A single item still passes the group once its center passes the group's
        let shift_of_c =
            |offset: f64| get_tab_index_shift(&rects, &["c"], 3, 320.0 + 15.0 + offset, 0, 3);
        assert_eq!(shift_of_c(-143.0), 0);
        assert_eq!(shift_of_c(-144.0), -1);
    }

    #[test]
    fn reconciles_a_pending_drag_with_tabs_opened_or_closed_while_settling() {
        let tabs = tabs();
        let mut opened = tabs.clone();
        opened.push(Tab {
            id: "f".into(),
            is_pinned: false,
        });
        assert_eq!(
            build_current_shifted_tab_ids(&opened, &["b", "d"], 1, false),
            ids(&["a", "c", "b", "e", "d", "f"])
        );
        let closed: Vec<Tab> = tabs.iter().filter(|tab| tab.id != "d").cloned().collect();
        assert_eq!(
            build_current_shifted_tab_ids(&closed, &["b", "d"], 1, false),
            ids(&["a", "c", "b", "e"])
        );
        let mut pinned = vec![Tab {
            id: "p".into(),
            is_pinned: true,
        }];
        pinned.extend(tabs);
        assert_eq!(
            build_current_shifted_tab_ids(&pinned, &["b", "d"], -10, false),
            ids(&["p", "a", "b", "c", "d", "e"])
        );
    }

    fn group_items() -> Vec<StripItem> {
        let tab = |id: &str, group: Option<&str>, header: Option<&str>| StripItem {
            id: id.into(),
            kind: StripItemKind::Tab,
            is_pinned: false,
            group_item_id: header.map(str::to_string),
            tab_group_id: group.map(str::to_string),
            group: None,
        };
        let header = |id: &str, group: &str, collapsed: bool| StripItem {
            id: id.into(),
            kind: StripItemKind::Group,
            is_pinned: false,
            group_item_id: None,
            tab_group_id: None,
            group: Some((group.into(), collapsed)),
        };
        vec![
            tab("loose", None, None),
            header("group:research", "research", false),
            tab("first", Some("research"), Some("group:research")),
            tab("last", Some("research"), Some("group:research")),
            header("group:music", "music", true),
            tab("after", None, None),
        ]
    }

    #[test]
    fn moves_a_dragged_group_header_with_its_tabs_past_whole_groups() {
        let items = group_items();
        let units = build_drag_units(&items, &["group:research"]);
        let unit_items: Vec<Vec<String>> = units.iter().map(|unit| unit.item_ids.clone()).collect();
        assert_eq!(
            unit_items,
            vec![
                ids(&["loose"]),
                ids(&["group:research", "first", "last"]),
                ids(&["group:music"]),
                ids(&["after"])
            ]
        );
        // A dragged tab passes the items of a group one at a time
        assert_eq!(build_drag_units(&items, &["after"]).len(), items.len());
    }

    #[test]
    fn joins_the_group_a_tab_is_dropped_into_and_settles_its_end() {
        let items = group_items();
        let units = build_drag_units(&items, &["loose"]);
        let order = |wanted: &[&str]| -> Vec<DragUnit> {
            wanted
                .iter()
                .map(|id| units.iter().find(|unit| unit.id == *id).unwrap().clone())
                .collect()
        };
        let slot = |wanted: &[&str]| get_drop_slots(&order(wanted), &["loose"])["loose"].clone();

        let between = slot(&[
            "group:research",
            "first",
            "loose",
            "last",
            "group:music",
            "after",
        ]);
        assert_eq!(
            get_drop_group_id(&between, None, 50.0, 10.0).as_deref(),
            Some("research")
        );
        let before_header = slot(&[
            "loose",
            "group:research",
            "first",
            "last",
            "group:music",
            "after",
        ]);
        assert_eq!(get_drop_group_id(&before_header, None, -50.0, 10.0), None);
        // Collapsed groups take no tabs
        let after_collapsed = slot(&[
            "group:research",
            "first",
            "last",
            "group:music",
            "loose",
            "after",
        ]);
        assert_eq!(get_drop_group_id(&after_collapsed, None, -50.0, 10.0), None);

        let at_end = slot(&[
            "group:research",
            "first",
            "last",
            "loose",
            "group:music",
            "after",
        ]);
        assert_eq!(
            at_end,
            DropSlot {
                group_id: Some("research".into()),
                at_group_end: true
            }
        );
        // A tab from outside joins once held back before its resting position
        assert_eq!(get_drop_group_id(&at_end, None, 0.0, 10.0), None);
        assert_eq!(
            get_drop_group_id(&at_end, None, -11.0, 10.0).as_deref(),
            Some("research")
        );
        // A tab from inside leaves once pulled past it
        assert_eq!(
            get_drop_group_id(&at_end, Some("research"), 10.0, 10.0).as_deref(),
            Some("research")
        );
        assert_eq!(
            get_drop_group_id(&at_end, Some("research"), 11.0, 10.0),
            None
        );

        // Each run of selected tabs gets the slot it lands in
        let two_runs = get_drop_slots(
            &order(&[
                "group:research",
                "first",
                "loose",
                "last",
                "group:music",
                "after",
            ]),
            &["first", "loose", "after"],
        );
        assert_eq!(two_runs["first"], two_runs["loose"]);
        assert_eq!(
            two_runs["loose"],
            DropSlot {
                group_id: Some("research".into()),
                at_group_end: false
            }
        );
        assert_eq!(
            two_runs["after"],
            DropSlot {
                group_id: None,
                at_group_end: false
            }
        );
    }
}

//! Port of the pure decisions in
//! `src/renderer/components/ActionListCustomizer/ActionListCustomizer.vue`:
//! which items are selected or still available, the add/remove/reset
//! lists, the item picker's open/focus decisions, and the reorder
//! announcement.
//!
//! Caller boundary: Vue rendering, i18n (labels arrive translated, keys
//! are returned), the settings overlay, outside-press listening, scroll
//! clamping, pointer dragging (`useOrderedItemReorder`), and saving via
//! `updateItems` stay with the caller. Moving an item by a visible
//! offset is the `ordered_items` port; the caller passes its result in,
//! with `None` for the original's same-array no-op return, which is how
//! `moveItem` tells a move from a no-op. Available items are sorted by
//! label here; the original sorts with `localeCompare` in the active
//! locale, so the caller re-sorts when its locale orders labels
//! differently from plain string order.

/// Translation key of the reset button.
pub const RESET_LABEL_KEY: &str = "KeyboardShortcutPrompt.Reset to Defaults";
/// Translation key announcing a moved item, with `section`, `position`,
/// and `total` values.
pub const SECTION_MOVED_KEY: &str = "Home Page.Section moved";
/// Translation key of a row's move-up title, with a `section` value.
pub const MOVE_UP_KEY: &str = "Home Page.Move section up";
/// Translation key of a row's move-down title, with a `section` value.
pub const MOVE_DOWN_KEY: &str = "Home Page.Move section down";
/// Translation key prefixing a row's remove title.
pub const REMOVE_KEY: &str = "Search Bar.Remove";

/// One selectable item: the source's `{ id, labelKey, icon, required? }`
/// with the label already translated. Required items cannot be removed
/// from the row's button, though `removeItem` itself does not check.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActionDefinition {
    pub id: String,
    pub label: String,
    pub icon: Vec<String>,
    pub required: bool,
}

impl ActionDefinition {
    pub fn new(id: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            icon: Vec::new(),
            required: false,
        }
    }
}

/// The picker's element ID: `action-picker-` plus Vue's `useId` value
/// with every colon removed.
pub fn item_picker_id(use_id: &str) -> String {
    format!("action-picker-{}", use_id.replace(':', ""))
}

/// Whether the selection is exactly the default list, order included.
pub fn is_default_items(items: &[String], default_items: &[String]) -> bool {
    items == default_items
}

/// The selected items in selection order. IDs with no definition are
/// dropped, a repeated ID repeats its row, and when definitions repeat
/// an ID the last one wins, as in the source's `Map`.
pub fn selected_items<'a>(
    definitions: &'a [ActionDefinition],
    items: &[String],
) -> Vec<&'a ActionDefinition> {
    items
        .iter()
        .filter_map(|id| definitions.iter().rev().find(|item| &item.id == id))
        .collect()
}

/// The items that can still be added, sorted by label. Every definition
/// whose ID is not selected is listed, including repeated IDs.
pub fn available_items<'a>(
    definitions: &'a [ActionDefinition],
    items: &[String],
) -> Vec<&'a ActionDefinition> {
    let mut available: Vec<&ActionDefinition> = definitions
        .iter()
        .filter(|item| !items.contains(&item.id))
        .collect();
    // `toSorted` is stable, and so is `sort_by`.
    available.sort_by(|left, right| left.label.cmp(&right.label));
    available
}

/// What toggling the picker does. The picker only opens while the
/// settings overlay is active.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PickerToggle {
    /// The overlay is inactive; nothing happens.
    Ignored,
    /// The picker was open and closes, without restoring focus.
    Close,
    /// The picker opens; after rendering, its first option is focused
    /// if the overlay is still active and it is still open.
    Open,
}

pub fn toggle_item_picker(settings_overlay_active: bool, picker_open: bool) -> PickerToggle {
    if !settings_overlay_active {
        PickerToggle::Ignored
    } else if picker_open {
        PickerToggle::Close
    } else {
        PickerToggle::Open
    }
}

/// Whether opening the picker focuses its first option once rendered.
pub fn focus_first_picker_option(settings_overlay_active: bool, picker_open: bool) -> bool {
    settings_overlay_active && picker_open
}

/// Whether closing the picker returns focus to the add button. The
/// source checks the overlay again on the next tick.
pub fn restore_focus_on_close(restore_focus: bool, settings_overlay_active: bool) -> bool {
    restore_focus && settings_overlay_active
}

/// Whether a press outside the picker closes it: only while it is open
/// and the press lands outside the anchor that holds it.
pub fn close_picker_from_outside(picker_open: bool, target_inside_anchor: bool) -> bool {
    picker_open && !target_inside_anchor
}

/// The picker option focused by an arrow key, wrapping around both
/// ends. `None` when the focused element is not an option or there are
/// no options, matching the source's early return.
pub fn adjacent_picker_option(
    option_count: usize,
    current: Option<usize>,
    offset: isize,
) -> Option<usize> {
    let current = current?;
    if option_count == 0 {
        return None;
    }
    let count = option_count as isize;
    Some((current as isize + offset).rem_euclid(count) as usize)
}

/// The selection after adding an item, appended at the end, or `None`
/// when the item is not available (already selected or unknown).
pub fn add_item(
    definitions: &[ActionDefinition],
    items: &[String],
    item_id: &str,
) -> Option<Vec<String>> {
    if !available_items(definitions, items)
        .iter()
        .any(|item| item.id == item_id)
    {
        return None;
    }
    let mut next = items.to_vec();
    next.push(item_id.to_string());
    Some(next)
}

/// Where focus goes after an item is added and the list re-renders.
/// The source does not check whether saving succeeded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AfterAdd {
    /// Another option remains; focus the first one and stay open.
    FocusNextOption,
    /// No options remain; close and restore focus to the add button.
    CloseAndRestoreFocus,
}

pub fn after_add(has_next_option: bool) -> AfterAdd {
    if has_next_option {
        AfterAdd::FocusNextOption
    } else {
        AfterAdd::CloseAndRestoreFocus
    }
}

/// The selection after removing an item: every occurrence goes. The
/// source does not refuse required items here; only the row's button
/// is disabled for them.
pub fn remove_item(items: &[String], item_id: &str) -> Vec<String> {
    items
        .iter()
        .filter(|id| id.as_str() != item_id)
        .cloned()
        .collect()
}

/// The selection after resetting: a copy of the defaults.
pub fn reset_items(default_items: &[String]) -> Vec<String> {
    default_items.to_vec()
}

/// The reorder announcement: the moved item's label (or its ID when it
/// has no definition), its 1-based position, and the full selection
/// length, unknown IDs included.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MovedAnnouncement {
    pub key: &'static str,
    pub section: String,
    pub position: usize,
    pub total: usize,
}

pub fn announce_item_moved(
    definitions: &[ActionDefinition],
    items: &[String],
    item_id: &str,
    position: usize,
) -> MovedAnnouncement {
    let section = definitions
        .iter()
        .rev()
        .find(|item| item.id == item_id)
        .map_or_else(|| item_id.to_string(), |item| item.label.clone());
    MovedAnnouncement {
        key: SECTION_MOVED_KEY,
        section,
        position: position + 1,
        total: items.len(),
    }
}

/// A move the caller should save and announce.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MovePlan {
    pub items: Vec<String>,
    pub announcement: MovedAnnouncement,
}

/// Plans a move-button press. `visible_items` are the rendered rows'
/// IDs and `reordered` is the `ordered_items` result for the same
/// offset, `None` when it returned the input unchanged. A no-op move
/// saves and announces nothing.
pub fn move_item(
    definitions: &[ActionDefinition],
    items: &[String],
    visible_items: &[String],
    item_id: &str,
    offset: isize,
    reordered: Option<Vec<String>>,
) -> Option<MovePlan> {
    let reordered = reordered?;
    let visible_index = visible_items.iter().position(|id| id == item_id)?;
    let target = visible_index as isize + offset;
    let target = usize::try_from(target).ok()?;
    Some(MovePlan {
        items: reordered,
        announcement: announce_item_moved(definitions, items, item_id, target),
    })
}

/// What the template shows around the list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ListChrome {
    /// The add button and picker render at all.
    pub show_picker: bool,
    /// The add button is disabled because nothing can be added.
    pub add_disabled: bool,
    /// The reset button is disabled because the selection is default.
    pub reset_disabled: bool,
    /// The selected rows render.
    pub show_selected: bool,
    /// The empty-state message renders.
    pub show_empty_state: bool,
}

pub fn list_chrome(
    reorder_only: bool,
    available_count: usize,
    selected_count: usize,
    is_default: bool,
) -> ListChrome {
    ListChrome {
        show_picker: !reorder_only,
        add_disabled: available_count == 0,
        reset_disabled: is_default,
        show_selected: selected_count > 0,
        show_empty_state: selected_count == 0,
    }
}

/// What one selected row shows. `index` and `selected_count` count the
/// rendered rows, so unknown IDs do not shift the ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RowChrome {
    pub dragging: bool,
    pub show_disabled_label: bool,
    pub move_up_disabled: bool,
    pub move_down_disabled: bool,
    pub show_remove: bool,
    pub remove_disabled: bool,
}

pub fn row_chrome(
    reorder_only: bool,
    item: &ActionDefinition,
    index: usize,
    selected_count: usize,
    dragged_item_id: Option<&str>,
    disabled_items: &[String],
) -> RowChrome {
    RowChrome {
        dragging: dragged_item_id == Some(item.id.as_str()),
        show_disabled_label: disabled_items.contains(&item.id),
        move_up_disabled: index == 0,
        move_down_disabled: index + 1 == selected_count,
        show_remove: !reorder_only,
        remove_disabled: item.required,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn definitions() -> Vec<ActionDefinition> {
        vec![
            ActionDefinition::new("share", "Share"),
            ActionDefinition::new("download", "Download"),
            ActionDefinition {
                required: true,
                ..ActionDefinition::new("play", "Play")
            },
        ]
    }

    fn ids(list: &[&str]) -> Vec<String> {
        list.iter().map(|id| id.to_string()).collect()
    }

    #[test]
    fn picker_id_strips_every_colon() {
        assert_eq!(item_picker_id(":r0:"), "action-picker-r0");
        assert_eq!(item_picker_id("plain"), "action-picker-plain");
        assert_eq!(item_picker_id(""), "action-picker-");
    }

    #[test]
    fn default_items_must_match_in_order() {
        assert!(is_default_items(&ids(&["a", "b"]), &ids(&["a", "b"])));
        assert!(!is_default_items(&ids(&["b", "a"]), &ids(&["a", "b"])));
        assert!(!is_default_items(&ids(&["a"]), &ids(&["a", "b"])));
        assert!(is_default_items(&[], &[]));
    }

    #[test]
    fn selected_items_skip_unknown_and_repeat_duplicates() {
        let definitions = definitions();
        let selected = selected_items(&definitions, &ids(&["play", "gone", "share", "play"]));
        let labels: Vec<&str> = selected.iter().map(|item| item.label.as_str()).collect();
        assert_eq!(labels, ["Play", "Share", "Play"]);
    }

    #[test]
    fn selected_items_use_the_last_duplicate_definition() {
        let definitions = vec![
            ActionDefinition::new("a", "First"),
            ActionDefinition::new("a", "Last"),
        ];
        let selected = selected_items(&definitions, &ids(&["a"]));
        assert_eq!(selected[0].label, "Last");
        // Both duplicates stay available while unselected, as in the
        // source, which filters the catalog rather than the map.
        assert_eq!(available_items(&definitions, &[]).len(), 2);
        assert!(available_items(&definitions, &ids(&["a"])).is_empty());
    }

    #[test]
    fn available_items_exclude_selected_and_sort_by_label() {
        let definitions = definitions();
        let available = available_items(&definitions, &ids(&["download"]));
        let labels: Vec<&str> = available.iter().map(|item| item.label.as_str()).collect();
        assert_eq!(labels, ["Play", "Share"]);
        assert!(available_items(&definitions, &ids(&["share", "download", "play"])).is_empty());
    }

    #[test]
    fn picker_toggle_needs_the_overlay() {
        assert_eq!(toggle_item_picker(false, false), PickerToggle::Ignored);
        assert_eq!(toggle_item_picker(false, true), PickerToggle::Ignored);
        assert_eq!(toggle_item_picker(true, true), PickerToggle::Close);
        assert_eq!(toggle_item_picker(true, false), PickerToggle::Open);
        assert!(focus_first_picker_option(true, true));
        assert!(!focus_first_picker_option(true, false));
        assert!(!focus_first_picker_option(false, true));
    }

    #[test]
    fn picker_close_focus_and_outside_press() {
        assert!(restore_focus_on_close(true, true));
        assert!(!restore_focus_on_close(true, false));
        assert!(!restore_focus_on_close(false, true));
        assert!(close_picker_from_outside(true, false));
        assert!(!close_picker_from_outside(true, true));
        assert!(!close_picker_from_outside(false, false));
    }

    #[test]
    fn adjacent_option_wraps_and_rejects_unknown_focus() {
        assert_eq!(adjacent_picker_option(3, Some(0), 1), Some(1));
        assert_eq!(adjacent_picker_option(3, Some(2), 1), Some(0));
        assert_eq!(adjacent_picker_option(3, Some(0), -1), Some(2));
        assert_eq!(adjacent_picker_option(1, Some(0), 1), Some(0));
        assert_eq!(adjacent_picker_option(3, None, 1), None);
        assert_eq!(adjacent_picker_option(0, Some(0), 1), None);
    }

    #[test]
    fn add_item_appends_only_available_items() {
        let definitions = definitions();
        assert_eq!(
            add_item(&definitions, &ids(&["play"]), "share"),
            Some(ids(&["play", "share"]))
        );
        assert_eq!(add_item(&definitions, &ids(&["play"]), "play"), None);
        assert_eq!(add_item(&definitions, &ids(&["play"]), "gone"), None);
        assert_eq!(after_add(true), AfterAdd::FocusNextOption);
        assert_eq!(after_add(false), AfterAdd::CloseAndRestoreFocus);
    }

    #[test]
    fn remove_item_drops_every_occurrence_even_required() {
        assert_eq!(
            remove_item(&ids(&["play", "share", "play"]), "play"),
            ids(&["share"])
        );
        assert_eq!(remove_item(&ids(&["share"]), "gone"), ids(&["share"]));
        assert_eq!(reset_items(&ids(&["a", "b"])), ids(&["a", "b"]));
    }

    #[test]
    fn announcement_falls_back_to_the_id_and_counts_unknown_items() {
        let definitions = definitions();
        let announcement =
            announce_item_moved(&definitions, &ids(&["gone", "play", "share"]), "play", 1);
        assert_eq!(announcement.section, "Play");
        assert_eq!(announcement.position, 2);
        assert_eq!(announcement.total, 3);
        let unknown = announce_item_moved(&definitions, &ids(&["gone"]), "gone", 0);
        assert_eq!(unknown.section, "gone");
        assert_eq!(unknown.position, 1);
    }

    #[test]
    fn move_item_announces_the_visible_target() {
        let definitions = definitions();
        let items = ids(&["gone", "share", "play"]);
        let visible = ids(&["share", "play"]);
        let plan = move_item(
            &definitions,
            &items,
            &visible,
            "share",
            1,
            Some(ids(&["gone", "play", "share"])),
        )
        .expect("move");
        assert_eq!(plan.items, ids(&["gone", "play", "share"]));
        assert_eq!(plan.announcement.position, 2);
        assert_eq!(plan.announcement.total, 3);
        // The same-array return is a no-op: nothing saved or announced.
        assert_eq!(
            move_item(&definitions, &items, &visible, "share", 1, None),
            None
        );
    }

    #[test]
    fn list_chrome_follows_reorder_only_and_counts() {
        assert_eq!(
            list_chrome(false, 2, 1, false),
            ListChrome {
                show_picker: true,
                add_disabled: false,
                reset_disabled: false,
                show_selected: true,
                show_empty_state: false,
            }
        );
        assert_eq!(
            list_chrome(true, 0, 0, true),
            ListChrome {
                show_picker: false,
                add_disabled: true,
                reset_disabled: true,
                show_selected: false,
                show_empty_state: true,
            }
        );
    }

    #[test]
    fn row_chrome_marks_ends_required_and_disabled() {
        let definitions = definitions();
        let play = &definitions[2];
        let first = row_chrome(false, play, 0, 2, Some("play"), &ids(&["play"]));
        assert!(first.dragging);
        assert!(first.show_disabled_label);
        assert!(first.move_up_disabled);
        assert!(!first.move_down_disabled);
        assert!(first.show_remove);
        assert!(first.remove_disabled);
        let last = row_chrome(true, play, 1, 2, None, &[]);
        assert!(!last.dragging);
        assert!(!last.move_up_disabled);
        assert!(last.move_down_disabled);
        assert!(!last.show_remove);
    }
}

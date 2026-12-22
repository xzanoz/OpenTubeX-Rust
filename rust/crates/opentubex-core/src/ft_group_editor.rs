//! Port of `src/renderer/components/FtGroupEditor/FtGroupEditor.vue`
//! (pure logic).
//!
//! Caller boundary: rendering the prompt, inputs and picker slot,
//! searching/filtering items (`filterBySearch`), pagination
//! (`useListPagination`), emoji picking (`pickEmoji`), focus, the
//! compact-layout media query, toasts and the async save/delete calls
//! stay with the caller. Item and member IDs are plain strings here;
//! the selected/initial sets are insertion-ordered `Vec`s, mirroring
//! JavaScript `Set` iteration order. There is no JS unit test for this
//! component; the tests below follow the source branches.

pub const PAGE_SIZE: usize = 100;
pub const MAX_INPUT_LENGTH: usize = 255;
pub const CUSTOM_EMOJI_PLACEHOLDER: &str = "🙂";
pub const COMPACT_LAYOUT_QUERY: &str =
    "(max-width: 680px), (orientation: landscape) and (max-height: 600px)";

pub const DELETE_OPTION_VALUES: [&str; 2] = ["delete", "cancel"];
pub const DELETE_OPTION_LABEL_KEYS: [&str; 2] = ["Yes, Delete", "Cancel"];
pub const DELETE_OPTION_ICONS: [&str; 2] = ["trash", "xmark"];

/// The `icon` value: a named group icon or a custom emoji object.
/// `None` mirrors the JS `null`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GroupIcon<'a> {
    Named(&'a str),
    Emoji(&'a str),
}

/// `title`: creating versus editing.
pub fn title_key(has_group: bool) -> &'static str {
    if has_group {
        "Subscription Groups.Edit Group"
    } else {
        "Subscription Groups.New Group"
    }
}

/// The footer save button label key.
pub fn save_label_key(has_group: bool) -> &'static str {
    if has_group {
        "Subscription Groups.Save"
    } else {
        "Subscription Groups.Create"
    }
}

/// The footer save button icon name.
pub fn save_icon_name(has_group: bool) -> &'static str {
    if has_group {
        "floppy-disk"
    } else {
        "plus"
    }
}

/// The delete button only renders for an existing group.
pub fn show_delete_button(has_group: bool) -> bool {
    has_group
}

/// `customEmoji`: only an emoji object contributes its value; a named
/// icon and `null` both read as the empty string.
pub fn custom_emoji(icon: Option<GroupIcon<'_>>) -> &str {
    match icon {
        Some(GroupIcon::Emoji(value)) => value,
        _ => "",
    }
}

/// `selectCustomEmoji`: `None` means the candidate equals the current
/// emoji and the source returns early; otherwise `Some(None)` clears
/// the icon and `Some(Some(..))` sets the emoji object.
pub fn select_custom_emoji<'a>(candidate: &'a str, current: &str) -> Option<Option<GroupIcon<'a>>> {
    if candidate == current {
        None
    } else if candidate.is_empty() {
        Some(None)
    } else {
        Some(Some(GroupIcon::Emoji(candidate)))
    }
}

/// `iconOptions`: the no-icon entry first, then the caller's named
/// icons with their labels, in `GROUP_ICONS` order.
pub fn icon_options<'a>(
    no_icon_label: &'a str,
    named: &[(&'a str, &'a str)],
) -> Vec<(Option<&'a str>, &'a str)> {
    let mut options = vec![(None, no_icon_label)];
    options.extend(named.iter().map(|(icon, label)| (Some(*icon), *label)));
    options
}

/// An icon option's glyph: the named icon, or `ban` for no icon.
/// Also the disclosure summary fallback when `getGroupIconProp`
/// returns nothing (the caller passes that result as `icon_prop`).
pub fn icon_glyph(icon: Option<&str>) -> &str {
    icon.unwrap_or("ban")
}

/// The custom-emoji placeholder span shows only while it is empty.
pub fn show_custom_emoji_placeholder(custom_emoji: &str) -> bool {
    custom_emoji.is_empty()
}

/// `sortedItems`: initial members first, each group keeping its
/// original order (JS `toSorted` is stable). Duplicate item IDs are
/// kept, as in the source array.
pub fn sorted_item_ids<'a>(item_ids: &[&'a str], initial_members: &[&str]) -> Vec<&'a str> {
    let mut sorted: Vec<&str> = item_ids
        .iter()
        .copied()
        .filter(|id| initial_members.contains(id))
        .collect();
    sorted.extend(
        item_ids
            .iter()
            .copied()
            .filter(|id| !initial_members.contains(id)),
    );
    sorted
}

/// `selectedCount`: counts items, so a selected member missing from
/// `items` is not counted and duplicate items count twice.
pub fn selected_count(item_ids: &[&str], selected: &[&str]) -> usize {
    item_ids.iter().filter(|id| selected.contains(id)).count()
}

/// `toggleItem` on the insertion-ordered selected set.
pub fn toggle_item(selected: &mut Vec<String>, id: &str) {
    if let Some(position) = selected.iter().position(|item| item == id) {
        selected.remove(position);
    } else {
        selected.push(id.to_string());
    }
}

/// `setDisplayedItemsSelected`: only the displayed items change;
/// members outside the current search stay selected.
pub fn set_displayed_items_selected(
    selected: &mut Vec<String>,
    displayed_ids: &[&str],
    included: bool,
) {
    for id in displayed_ids {
        if included {
            if !selected.iter().any(|item| item == id) {
                selected.push((*id).to_string());
            }
        } else if let Some(position) = selected.iter().position(|item| item == id) {
            selected.remove(position);
        }
    }
}

/// Select All is disabled when every displayed item is selected;
/// JS `every` on an empty list is `true`.
pub fn select_all_disabled(displayed_ids: &[&str], selected: &[&str]) -> bool {
    displayed_ids.iter().all(|id| selected.contains(id))
}

/// Select None is disabled when no displayed item is selected.
pub fn select_none_disabled(displayed_ids: &[&str], selected: &[&str]) -> bool {
    !displayed_ids.iter().any(|id| selected.contains(id))
}

/// The search input renders only with more than one item.
pub fn show_search(item_count: usize) -> bool {
    item_count > 1
}

/// The Select All/None group renders only with more than one
/// displayed item.
pub fn show_selection_actions(displayed_count: usize) -> bool {
    displayed_count > 1
}

/// The empty status message replaces the picker at zero items.
pub fn show_empty_message(item_count: usize) -> bool {
    item_count == 0
}

/// The editor is inert while the delete confirmation is open.
pub fn editor_inert(show_delete_prompt: bool) -> bool {
    show_delete_prompt
}

/// The options teleport is disabled off the compact layout or before
/// its target element exists.
pub fn options_teleport_disabled(is_compact_layout: bool, has_target: bool) -> bool {
    !is_compact_layout || !has_target
}

/// JavaScript `String.prototype.trim`, whose whitespace set includes
/// U+FEFF and the Unicode space separators Rust's `trim` also covers
/// except for U+FEFF.
pub fn js_trim(value: &str) -> &str {
    value.trim_matches(|c: char| {
        matches!(
            c,
            '\t' | '\n' | '\u{b}' | '\u{c}' | '\r' | ' ' | '\u{a0}' | '\u{1680}' | '\u{2000}'
                ..='\u{200a}'
                    | '\u{2028}'
                    | '\u{2029}'
                    | '\u{202f}'
                    | '\u{205f}'
                    | '\u{3000}'
                    | '\u{feff}'
        )
    })
}

/// The save button is disabled for a blank name; `save` also returns
/// early while a save or delete is already running.
pub fn can_save(name: &str, saving: bool) -> bool {
    !js_trim(name).is_empty() && !saving
}

/// The fields handed to the caller's `saveGroup`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SavePayload<'a> {
    pub name: &'a str,
    /// `None` means the `icon` key is omitted, as in the source spread.
    pub icon: Option<GroupIcon<'a>>,
    pub item_ids: Vec<&'a str>,
    pub added_ids: Vec<&'a str>,
    pub removed_ids: Vec<&'a str>,
}

fn dedup<'a>(ids: &[&'a str]) -> Vec<&'a str> {
    let mut unique = Vec::new();
    for id in ids {
        if !unique.contains(id) {
            unique.push(*id);
        }
    }
    unique
}

/// Builds the `saveGroup` argument, or `None` when the trimmed name
/// is empty and the source returns before saving. `added_ids` follows
/// selected-set order and `removed_ids` initial-set order; members
/// missing from `items` are preserved through both.
pub fn save_payload<'a>(
    name: &'a str,
    icon: Option<GroupIcon<'a>>,
    selected: &[&'a str],
    initial_members: &[&'a str],
) -> Option<SavePayload<'a>> {
    let trimmed = js_trim(name);
    if trimmed.is_empty() {
        return None;
    }
    let item_ids = dedup(selected);
    let initial = dedup(initial_members);
    Some(SavePayload {
        name: trimmed,
        icon,
        added_ids: item_ids
            .iter()
            .copied()
            .filter(|id| !initial.contains(id))
            .collect(),
        removed_ids: initial
            .iter()
            .copied()
            .filter(|id| !item_ids.contains(id))
            .collect(),
        item_ids,
    })
}

/// `handleDeletePrompt` proceeds only for the `delete` option;
/// `cancel` and a dismissed prompt (`None`) both stop.
pub fn delete_confirmed(option: Option<&str>) -> bool {
    option == Some("delete")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn create_and_edit_labels() {
        assert_eq!(title_key(false), "Subscription Groups.New Group");
        assert_eq!(title_key(true), "Subscription Groups.Edit Group");
        assert_eq!(save_label_key(false), "Subscription Groups.Create");
        assert_eq!(save_label_key(true), "Subscription Groups.Save");
        assert_eq!(save_icon_name(false), "plus");
        assert_eq!(save_icon_name(true), "floppy-disk");
        assert!(!show_delete_button(false));
        assert!(show_delete_button(true));
    }

    #[test]
    fn custom_emoji_reads_only_emoji_objects() {
        assert_eq!(custom_emoji(Some(GroupIcon::Emoji("🎧"))), "🎧");
        assert_eq!(custom_emoji(Some(GroupIcon::Named("music"))), "");
        assert_eq!(custom_emoji(None), "");
        assert!(show_custom_emoji_placeholder(""));
        assert!(!show_custom_emoji_placeholder("🎧"));
    }

    #[test]
    fn selecting_custom_emoji() {
        // Same candidate: early return, icon untouched.
        assert_eq!(select_custom_emoji("🎧", "🎧"), None);
        assert_eq!(select_custom_emoji("", ""), None);
        // Clearing a set emoji drops the icon entirely.
        assert_eq!(select_custom_emoji("", "🎧"), Some(None));
        assert_eq!(
            select_custom_emoji("🚀", ""),
            Some(Some(GroupIcon::Emoji("🚀")))
        );
    }

    #[test]
    fn icon_options_put_no_icon_first() {
        let options = icon_options("No Icon", &[("music", "Music"), ("gamepad", "Games")]);
        assert_eq!(
            options,
            [
                (None, "No Icon"),
                (Some("music"), "Music"),
                (Some("gamepad"), "Games")
            ]
        );
        assert_eq!(icon_glyph(None), "ban");
        assert_eq!(icon_glyph(Some("music")), "music");
    }

    #[test]
    fn sorted_items_move_initial_members_first_stably() {
        assert_eq!(
            sorted_item_ids(&["a", "b", "c", "d"], &["c", "a"]),
            ["a", "c", "b", "d"]
        );
        // A member missing from items simply does not appear.
        assert_eq!(sorted_item_ids(&["a", "b"], &["gone"]), ["a", "b"]);
        // Duplicate item IDs survive the sort.
        assert_eq!(sorted_item_ids(&["a", "a", "b"], &["b"]), ["b", "a", "a"]);
        assert!(sorted_item_ids(&[], &["a"]).is_empty());
    }

    #[test]
    fn selected_count_counts_items_not_the_set() {
        assert_eq!(selected_count(&["a", "b", "c"], &["a", "gone"]), 1);
        assert_eq!(selected_count(&["a", "a"], &["a"]), 2);
        assert_eq!(selected_count(&[], &["a"]), 0);
    }

    #[test]
    fn toggling_keeps_insertion_order() {
        let mut selected = vec!["a".to_string(), "b".to_string()];
        toggle_item(&mut selected, "a");
        assert_eq!(selected, ["b"]);
        toggle_item(&mut selected, "a");
        // Re-adding appends at the end, like a JS Set.
        assert_eq!(selected, ["b", "a"]);
    }

    #[test]
    fn setting_displayed_selection_leaves_others_alone() {
        let mut selected = vec!["hidden".to_string(), "a".to_string()];
        set_displayed_items_selected(&mut selected, &["a", "b"], true);
        assert_eq!(selected, ["hidden", "a", "b"]);
        set_displayed_items_selected(&mut selected, &["a", "b"], false);
        assert_eq!(selected, ["hidden"]);
    }

    #[test]
    fn select_all_and_none_disabled_states() {
        assert!(select_all_disabled(&["a", "b"], &["a", "b", "c"]));
        assert!(!select_all_disabled(&["a", "b"], &["a"]));
        // JS every/some on an empty displayed list.
        assert!(select_all_disabled(&[], &[]));
        assert!(select_none_disabled(&[], &["a"]));
        assert!(select_none_disabled(&["a"], &["b"]));
        assert!(!select_none_disabled(&["a"], &["a"]));
    }

    #[test]
    fn visibility_thresholds() {
        assert!(!show_search(1));
        assert!(show_search(2));
        assert!(!show_selection_actions(1));
        assert!(show_selection_actions(2));
        assert!(show_empty_message(0));
        assert!(!show_empty_message(1));
        assert!(editor_inert(true));
        assert!(!editor_inert(false));
        assert!(options_teleport_disabled(false, true));
        assert!(options_teleport_disabled(true, false));
        assert!(!options_teleport_disabled(true, true));
    }

    #[test]
    fn js_trim_matches_javascript_whitespace() {
        assert_eq!(js_trim("  name \t\n"), "name");
        assert_eq!(js_trim("\u{feff}name\u{a0}"), "name");
        assert_eq!(js_trim("\u{3000}\u{2028}"), "");
        // Zero-width space is not JS whitespace.
        assert_eq!(js_trim("\u{200b}"), "\u{200b}");
        assert!(can_save(" name ", false));
        assert!(!can_save(" \u{feff} ", false));
        assert!(!can_save("name", true));
    }

    #[test]
    fn save_payload_diffs_membership() {
        let payload = save_payload(
            "  Music ",
            Some(GroupIcon::Named("music")),
            &["b", "c", "gone"],
            &["a", "b", "gone"],
        )
        .unwrap();
        assert_eq!(payload.name, "Music");
        assert_eq!(payload.icon, Some(GroupIcon::Named("music")));
        assert_eq!(payload.item_ids, ["b", "c", "gone"]);
        assert_eq!(payload.added_ids, ["c"]);
        assert_eq!(payload.removed_ids, ["a"]);
    }

    #[test]
    fn save_payload_omits_icon_and_rejects_blank_names() {
        let payload = save_payload("New", None, &[], &[]).unwrap();
        assert_eq!(payload.icon, None);
        assert!(payload.item_ids.is_empty());
        assert_eq!(save_payload("   ", None, &["a"], &[]), None);
        // Set semantics: duplicate IDs collapse, first occurrence wins.
        let payload = save_payload("New", None, &["a", "a", "b"], &["b", "b"]).unwrap();
        assert_eq!(payload.item_ids, ["a", "b"]);
        assert_eq!(payload.added_ids, ["a"]);
        assert!(payload.removed_ids.is_empty());
    }

    #[test]
    fn delete_only_on_delete_option() {
        assert!(delete_confirmed(Some("delete")));
        assert!(!delete_confirmed(Some("cancel")));
        assert!(!delete_confirmed(None));
        assert!(!delete_confirmed(Some("Delete")));
    }
}

//! Port of the pure selection, grouping, search-shape, and dialog logic of
//! `src/renderer/components/TabOrganizer/TabOrganizer.vue`.
//!
//! Caller boundary: the caller owns Vue, the store, Electron window moves,
//! local-search matching, focus trapping, scroll locking, and i18n. It
//! supplies tab and group snapshots plus localized labels, and applies the
//! selections and store actions decided here.

pub const CLOSE_EVENT: &str = "close";
pub const UNGROUPED_VALUE: &str = "ungrouped";
pub const TAB_DRAG_MIME_TYPE: &str = "application/x-opentubex-tabs";
pub const TAB_DRAG_EFFECT: &str = "move";
pub const UNGROUPED_ICON: [&str; 2] = ["fas", "link-slash"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TabColor {
    pub value: &'static str,
    pub label_key: &'static str,
}

pub const TAB_COLORS: [TabColor; 7] = [
    TabColor {
        value: "red",
        label_key: "Settings.Theme Settings.Main Color Theme.Red",
    },
    TabColor {
        value: "orange",
        label_key: "Settings.Theme Settings.Main Color Theme.Orange",
    },
    TabColor {
        value: "yellow",
        label_key: "Settings.Theme Settings.Main Color Theme.Yellow",
    },
    TabColor {
        value: "green",
        label_key: "Settings.Theme Settings.Main Color Theme.Green",
    },
    TabColor {
        value: "blue",
        label_key: "Settings.Theme Settings.Main Color Theme.Blue",
    },
    TabColor {
        value: "purple",
        label_key: "Context Menu.Purple",
    },
    TabColor {
        value: "pink",
        label_key: "Settings.Theme Settings.Main Color Theme.Pink",
    },
];

pub const NO_COLOR_LABEL_KEY: &str = "Tab Organizer.No Color";

/// Editable group colors: no color first, then every tab color. The caller
/// resolves each accent color.
pub fn editable_group_color_values() -> Vec<&'static str> {
    std::iter::once("")
        .chain(TAB_COLORS.iter().map(|color| color.value))
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OrganizerTab<'a> {
    pub id: &'a str,
    pub group_id: Option<&'a str>,
    pub is_pinned: bool,
    pub is_unloaded: bool,
}

/// What the selected tabs allow, from their pinned and loaded states.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SelectionCapabilities {
    pub has_selected: bool,
    pub can_pin: bool,
    pub can_unpin: bool,
    pub can_load: bool,
    pub can_unload: bool,
}

pub fn selection_capabilities(selected: &[OrganizerTab]) -> SelectionCapabilities {
    SelectionCapabilities {
        has_selected: !selected.is_empty(),
        can_pin: selected.iter().any(|tab| !tab.is_pinned),
        can_unpin: selected.iter().any(|tab| tab.is_pinned),
        can_load: selected.iter().any(|tab| tab.is_unloaded),
        can_unload: selected.iter().any(|tab| !tab.is_unloaded),
    }
}

/// Group select values: choose, ungrouped, then each group.
pub fn group_select_values<'a>(group_ids: &[&'a str]) -> Vec<&'a str> {
    let mut values = vec!["", UNGROUPED_VALUE];
    values.extend_from_slice(group_ids);
    values
}

/// Window select values: choose, then each move target's window id. Group
/// and window selects share these values; only their first label differs.
pub fn window_select_values(window_ids: &[i64]) -> Vec<String> {
    std::iter::once(String::new())
        .chain(window_ids.iter().map(i64::to_string))
        .collect()
}

/// The search query, trimmed and lowercased. The caller lowercases with
/// the active locale when it differs from the default casing.
pub fn normalized_query(query: &str) -> String {
    query.trim().to_lowercase()
}

/// Titles match with typos, while addresses match a query they contain.
/// Untitled tabs have their address as their title, which is no title.
pub fn searchable_title<'a>(title: &'a str, route_full_path: Option<&str>) -> Option<&'a str> {
    if Some(title) == route_full_path {
        None
    } else {
        Some(title)
    }
}

/// A null search matches everything.
pub fn matches_search(has_search: bool, local_search_matches: bool) -> bool {
    !has_search || local_search_matches
}

/// One displayed section: a group, or the ungrouped remainder (`id` is
/// `None`, never collapsed, no color).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Section<'a> {
    pub group_id: Option<&'a str>,
    pub all_tab_ids: Vec<&'a str>,
    pub visible_tab_ids: Vec<&'a str>,
    pub is_collapsed: bool,
}

/// Sections in group order plus the ungrouped section; while searching,
/// sections without visible tabs are hidden.
pub fn displayed_sections<'a>(
    tabs: &[OrganizerTab<'a>],
    visible_tabs: &[OrganizerTab<'a>],
    groups: &[(&'a str, bool)],
    normalized_query: &str,
) -> Vec<Section<'a>> {
    let mut sections: Vec<Section<'a>> = groups
        .iter()
        .map(|(group_id, is_collapsed)| Section {
            group_id: Some(group_id),
            all_tab_ids: tabs
                .iter()
                .filter(|tab| tab.group_id == Some(group_id))
                .map(|tab| tab.id)
                .collect(),
            visible_tab_ids: visible_tabs
                .iter()
                .filter(|tab| tab.group_id == Some(group_id))
                .map(|tab| tab.id)
                .collect(),
            is_collapsed: *is_collapsed,
        })
        .collect();
    sections.push(Section {
        group_id: None,
        all_tab_ids: tabs
            .iter()
            .filter(|tab| tab.group_id.is_none())
            .map(|tab| tab.id)
            .collect(),
        visible_tab_ids: visible_tabs
            .iter()
            .filter(|tab| tab.group_id.is_none())
            .map(|tab| tab.id)
            .collect(),
        is_collapsed: false,
    });
    if normalized_query.is_empty() {
        sections
    } else {
        sections
            .into_iter()
            .filter(|section| !section.visible_tab_ids.is_empty())
            .collect()
    }
}

/// Synced sessions show only their tabs that match the search, and only
/// sessions with at least one such tab.
pub fn visible_synced_sessions<'a, T>(
    sessions: &'a [T],
    visible_tab_counts: &[usize],
) -> Vec<&'a T> {
    sessions
        .iter()
        .enumerate()
        .filter(|(index, _)| {
            visible_tab_counts
                .get(*index)
                .is_some_and(|count| *count > 0)
        })
        .map(|(_, session)| session)
        .collect()
}

/// Toggle a whole section's tabs in the selection, keeping set order.
pub fn toggle_group_selection<'a>(
    selected: &[&'a str],
    section_tab_ids: &[&'a str],
    checked: bool,
) -> Vec<&'a str> {
    let mut next: Vec<&'a str> = selected.to_vec();
    for id in section_tab_ids {
        if checked {
            if !next.contains(id) {
                next.push(id);
            }
        } else {
            next.retain(|selected_id| selected_id != id);
        }
    }
    next
}

pub fn toggle_tab_selection<'a>(
    selected: &[&'a str],
    tab_id: &'a str,
    checked: bool,
) -> Vec<&'a str> {
    toggle_group_selection(selected, &[tab_id], checked)
}

/// Tab ids a shift-click range runs over: visible tabs of expanded
/// sections, or of every section while searching.
pub fn displayed_tab_ids<'a>(sections: &[Section<'a>], normalized_query: &str) -> Vec<&'a str> {
    sections
        .iter()
        .filter(|section| !section.is_collapsed || !normalized_query.is_empty())
        .flat_map(|section| section.visible_tab_ids.iter().copied())
        .collect()
}

/// A shift-click selects the inclusive range between anchor and target;
/// `None` when either is not displayed, making the target the new anchor.
pub fn shift_selection_range<'a>(
    displayed_tab_ids: &[&'a str],
    anchor_id: Option<&str>,
    target_id: &str,
) -> Option<Vec<&'a str>> {
    let anchor = displayed_tab_ids
        .iter()
        .position(|id| Some(*id) == anchor_id)?;
    let target = displayed_tab_ids.iter().position(|id| *id == target_id)?;
    let (start, end) = if anchor <= target {
        (anchor, target)
    } else {
        (target, anchor)
    };
    Some(displayed_tab_ids[start..=end].to_vec())
}

/// Toggle-all clears a selection, or selects every visible tab.
pub fn toggle_all_selection<'a>(
    has_selected_tabs: bool,
    visible_tab_ids: &[&'a str],
) -> Vec<&'a str> {
    if has_selected_tabs {
        Vec::new()
    } else {
        visible_tab_ids.to_vec()
    }
}

/// An organizer action runs only with tabs to act on.
pub fn run_action(tab_count: usize) -> bool {
    tab_count > 0
}

/// Creating a group needs a non-blank name and no creation in flight.
pub fn can_create_group(new_group_name: &str, is_creating: bool) -> bool {
    !new_group_name.trim().is_empty() && !is_creating
}

/// A group created by an earlier attempt with the same name is reused, so
/// retrying does not create a second one.
pub fn reuse_pending_group<'a>(
    pending_name: Option<&str>,
    group_name: &str,
    pending_group_id: Option<&'a str>,
) -> Option<&'a str> {
    if pending_name == Some(group_name) {
        pending_group_id
    } else {
        None
    }
}

/// Selected tabs move into a freshly created group.
pub fn move_selected_into_new_group(selected_count: usize) -> bool {
    selected_count > 0
}

/// The group a move target names: empty chooses nothing, `ungrouped`
/// clears the group.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GroupMoveTarget<'a> {
    None,
    Ungrouped,
    Group(&'a str),
}

pub fn group_move_target(value: &str) -> GroupMoveTarget<'_> {
    match value {
        "" => GroupMoveTarget::None,
        UNGROUPED_VALUE => GroupMoveTarget::Ungrouped,
        group_id => GroupMoveTarget::Group(group_id),
    }
}

/// `Number.parseInt(value, 10)`: leading whitespace and sign, then digits;
/// `None` is the `NaN` the component rejects.
pub fn parse_window_id(value: &str) -> Option<i64> {
    let trimmed = value.trim_start();
    let (sign, digits) = match trimmed.strip_prefix('-') {
        Some(rest) => (-1i64, rest),
        None => (1i64, trimmed.strip_prefix('+').unwrap_or(trimmed)),
    };
    let digit_count = digits.chars().take_while(char::is_ascii_digit).count();
    if digit_count == 0 {
        return None;
    }
    digits[..digit_count]
        .parse::<i64>()
        .ok()
        .map(|number| sign * number)
}

/// Finishing a rename applies the trimmed name; a blank name, or a rename
/// that is no longer editing this group, changes nothing.
pub fn finished_group_name<'a>(
    editing_group_id: Option<&str>,
    group_id: &str,
    editing_name: &'a str,
) -> Option<&'a str> {
    if editing_group_id != Some(group_id) {
        return None;
    }
    let name = editing_name.trim();
    (!name.is_empty()).then_some(name)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RenameKeyAction {
    None,
    Finish,
    Cancel,
}

/// An IME confirms or cancels its composition with Enter and Escape, so
/// composing keystrokes never finish or cancel a rename.
pub fn rename_key_action(key: &str, is_composing: bool) -> RenameKeyAction {
    if is_composing {
        RenameKeyAction::None
    } else {
        match key {
            "Enter" => RenameKeyAction::Finish,
            "Escape" => RenameKeyAction::Cancel,
            _ => RenameKeyAction::None,
        }
    }
}

/// The icon picker toggles per group.
pub fn toggled_icon_group<'a>(
    editing_icon_group_id: Option<&'a str>,
    group_id: &'a str,
) -> Option<&'a str> {
    if editing_icon_group_id == Some(group_id) {
        None
    } else {
        Some(group_id)
    }
}

/// Focus leaving the icon picker closes it; focus moving inside does not.
pub fn icon_picker_closes_on_focus_out(
    editing_icon_group_id: Option<&str>,
    group_id: &str,
    focus_stays_inside: bool,
) -> bool {
    !focus_stays_inside && editing_icon_group_id == Some(group_id)
}

/// A group color of empty means no color.
pub fn group_color_value(color: &str) -> Option<&str> {
    (!color.is_empty()).then_some(color)
}

/// Dragging a selected tab drags the whole selection; any other tab drags
/// alone.
pub fn dragged_tab_ids<'a>(selected_tab_ids: &[&'a str], tab_id: &'a str) -> Vec<&'a str> {
    if selected_tab_ids.contains(&tab_id) {
        selected_tab_ids.to_vec()
    } else {
        vec![tab_id]
    }
}

pub fn tab_drag_payload(tab_ids: &[&str]) -> String {
    tab_ids.join(",")
}

/// Dropping applies only when tabs were dragged.
pub fn drop_applies(dragged_count: usize) -> bool {
    dragged_count > 0
}

/// Escape closes the organizer, unless an IME composition is using it.
pub fn escape_closes(key: &str, is_composing: bool) -> bool {
    key == "Escape" && !is_composing
}

/// A new search starts at the top; clearing it keeps the scroll position.
pub fn search_scrolls_to_top(normalized_query: &str) -> bool {
    !normalized_query.is_empty()
}

/// Dialog and prompt ids strip the colons from Vue's `useId`.
pub fn organizer_id(prefix: &str, use_id: &str) -> String {
    format!("{prefix}{}", use_id.replace(':', ""))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tab<'a>(id: &'a str, group_id: Option<&'a str>) -> OrganizerTab<'a> {
        OrganizerTab {
            id,
            group_id,
            is_pinned: false,
            is_unloaded: false,
        }
    }

    #[test]
    fn colors_and_select_values() {
        assert_eq!(editable_group_color_values().len(), 8);
        assert_eq!(editable_group_color_values()[0], "");
        assert_eq!(group_select_values(&["g1"]), ["", "ungrouped", "g1"]);
        assert_eq!(window_select_values(&[2, 3]), ["", "2", "3"]);
        assert_eq!(group_color_value("red"), Some("red"));
        assert_eq!(group_color_value(""), None);
    }

    #[test]
    fn selection_capabilities_follow_states() {
        let mut pinned = tab("a", None);
        pinned.is_pinned = true;
        let mut unloaded = tab("b", None);
        unloaded.is_unloaded = true;
        let caps = selection_capabilities(&[pinned, unloaded]);
        assert!(caps.has_selected);
        assert!(caps.can_pin);
        assert!(caps.can_unpin);
        assert!(caps.can_load);
        assert!(caps.can_unload);
        assert!(!selection_capabilities(&[]).has_selected);
    }

    #[test]
    fn search_shape() {
        assert_eq!(normalized_query("  Cats "), "cats");
        assert_eq!(searchable_title("/watch/x", Some("/watch/x")), None);
        assert_eq!(searchable_title("Cats", Some("/watch/x")), Some("Cats"));
        assert!(matches_search(false, false));
        assert!(!matches_search(true, false));
        assert!(search_scrolls_to_top("cats"));
        assert!(!search_scrolls_to_top(""));
        assert_eq!(visible_synced_sessions(&["a", "b"], &[0, 2]), [&"b"]);
    }

    #[test]
    fn sections_and_ranges() {
        let tabs = [tab("a", Some("g1")), tab("b", Some("g1")), tab("c", None)];
        let groups = [("g1", true)];
        let all = displayed_sections(&tabs, &tabs, &groups, "");
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].all_tab_ids, ["a", "b"]);
        assert_eq!(all[1].group_id, None);
        assert_eq!(displayed_tab_ids(&all, ""), ["c"]);
        assert_eq!(displayed_tab_ids(&all, "x"), ["a", "b", "c"]);
        let searching = displayed_sections(&tabs, &tabs[2..], &groups, "c");
        assert_eq!(searching.len(), 1);
        assert_eq!(searching[0].group_id, None);
        assert_eq!(
            shift_selection_range(&["a", "b", "c"], Some("c"), "a"),
            Some(vec!["a", "b", "c"])
        );
        assert_eq!(shift_selection_range(&["a"], None, "a"), None);
        assert_eq!(shift_selection_range(&["a"], Some("a"), "x"), None);
    }

    #[test]
    fn selection_toggles() {
        assert_eq!(
            toggle_group_selection(&["x"], &["a", "b"], true),
            ["x", "a", "b"]
        );
        assert_eq!(
            toggle_group_selection(&["x", "a", "b"], &["a", "b"], false),
            ["x"]
        );
        assert_eq!(toggle_tab_selection(&["a"], "a", true), ["a"]);
        assert_eq!(toggle_all_selection(true, &["a"]), Vec::<&str>::new());
        assert_eq!(toggle_all_selection(false, &["a"]), ["a"]);
        assert!(run_action(1));
        assert!(!run_action(0));
    }

    #[test]
    fn group_creation_and_moves() {
        assert!(can_create_group(" Work ", false));
        assert!(!can_create_group("  ", false));
        assert!(!can_create_group("Work", true));
        assert_eq!(
            reuse_pending_group(Some("Work"), "Work", Some("g1")),
            Some("g1")
        );
        assert_eq!(reuse_pending_group(Some("Old"), "Work", Some("g1")), None);
        assert!(move_selected_into_new_group(2));
        assert_eq!(group_move_target(""), GroupMoveTarget::None);
        assert_eq!(group_move_target("ungrouped"), GroupMoveTarget::Ungrouped);
        assert_eq!(group_move_target("g1"), GroupMoveTarget::Group("g1"));
        assert_eq!(parse_window_id(""), None);
        assert_eq!(parse_window_id("12"), Some(12));
        assert_eq!(parse_window_id("  -3x"), Some(-3));
        assert_eq!(parse_window_id("x3"), None);
    }

    #[test]
    fn rename_icon_and_drag() {
        assert_eq!(
            finished_group_name(Some("g1"), "g1", " Work "),
            Some("Work")
        );
        assert_eq!(finished_group_name(Some("g1"), "g1", "  "), None);
        assert_eq!(finished_group_name(Some("g2"), "g1", "Work"), None);
        assert_eq!(rename_key_action("Enter", false), RenameKeyAction::Finish);
        assert_eq!(rename_key_action("Escape", true), RenameKeyAction::None);
        assert_eq!(toggled_icon_group(Some("g1"), "g1"), None);
        assert_eq!(toggled_icon_group(None, "g1"), Some("g1"));
        assert!(icon_picker_closes_on_focus_out(Some("g1"), "g1", false));
        assert!(!icon_picker_closes_on_focus_out(Some("g1"), "g1", true));
        assert_eq!(dragged_tab_ids(&["a", "b"], "a"), ["a", "b"]);
        assert_eq!(dragged_tab_ids(&["a", "b"], "c"), ["c"]);
        assert_eq!(tab_drag_payload(&["a", "b"]), "a,b");
        assert!(drop_applies(1));
        assert!(!drop_applies(0));
        assert!(escape_closes("Escape", false));
        assert!(!escape_closes("Escape", true));
        assert_eq!(organizer_id("tab-organizer-", ":r1:"), "tab-organizer-r1");
    }
}

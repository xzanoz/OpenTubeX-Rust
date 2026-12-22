//! Port of `src/renderer/components/FtContextMenu/FtContextMenu.vue`.
//!
//! Caller boundary: building web and video menu items, positioning,
//! focus, favicon resolution, executing items, and rendering stay
//! with the caller, which passes item labels and types in. This
//! module holds the row-order, quick-action, role, and icon rules.

/// Items whose link opens a new tab, which morphs into that tab.
pub const NEW_TAB_LABEL_KEYS: &[&str] = &[
    "Context Menu.Open in a New Tab",
    "Context Menu.Open in an Incognito Tab",
];

pub fn opens_new_tab(label_key: Option<&str>) -> bool {
    label_key.is_some_and(|key| NEW_TAB_LABEL_KEYS.contains(&key))
}

/// The tab color menu is the item with this label key.
pub const TAB_COLOR_LABEL_KEY: &str = "Context Menu.Tab Color";

/// Quick-action label keys per header slot, in order. `Close Tab`
/// keeps its bare label; the rest carry the context-menu prefix.
pub const QUICK_ACTION_KEYS: &[&[&str]] = &[
    &["Context Menu.Reload Tab", "Context Menu.Reload Tabs"],
    &[
        "Context Menu.Duplicate Tab",
        "Context Menu.Duplicate Multiple Tabs",
    ],
    &[
        "Context Menu.Pin Tab",
        "Context Menu.Pin Tabs",
        "Context Menu.Unpin Tab",
        "Context Menu.Unpin Tabs",
    ],
    &["Close Tab", "Context Menu.Close Multiple Tabs"],
];

/// The first displayed item matching a slot's keys, by label key.
pub fn quick_action_for_slot<'a>(
    slot: usize,
    displayed_label_keys: &[Option<&'a str>],
) -> Option<&'a str> {
    let keys = QUICK_ACTION_KEYS.get(slot)?;
    displayed_label_keys
        .iter()
        .copied()
        .flatten()
        .find(|key| keys.contains(key))
}

/// The icon-only header has four columns; fewer video actions
/// would leave it half empty, so they stay regular rows. Local
/// items only.
pub fn video_quick_actions_shown(has_local_items: bool, quick_actions: usize) -> bool {
    has_local_items && quick_actions == 4
}

/// Local items and native items join with a separator when both
/// exist.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DisplayedItems {
    LocalOnly,
    LocalThenNative,
    NativeOnly,
}

pub fn displayed_items(has_local: bool, native_items: usize) -> DisplayedItems {
    match (has_local, native_items) {
        (true, 0) => DisplayedItems::LocalOnly,
        (true, _) => DisplayedItems::LocalThenNative,
        (false, _) => DisplayedItems::NativeOnly,
    }
}

/// Rows moved to the bottom when the menu opens above its trigger,
/// keeping `nearAnchor` rows closest to the pointer. A separator
/// joins the two groups; without pinned rows or a bottom anchor
/// the order stands. Separator collapsing stays with the caller.
pub fn order_near_anchor_rows<T: Clone>(
    rows: &[T],
    near_anchor: impl Fn(&T) -> bool,
    separator: T,
    near_bottom: bool,
) -> Vec<T> {
    if !near_bottom {
        return rows.to_vec();
    }
    let pinned: Vec<T> = rows
        .iter()
        .filter(|row| near_anchor(row))
        .cloned()
        .collect();
    if pinned.is_empty() {
        return rows.to_vec();
    }
    let mut ordered: Vec<T> = rows
        .iter()
        .filter(|row| !near_anchor(row))
        .cloned()
        .collect();
    ordered.push(separator);
    ordered.extend(pinned);
    ordered
}

pub fn is_checkable(item_type: Option<&str>) -> bool {
    matches!(item_type, Some("radio") | Some("checkbox"))
}

pub fn menu_item_role(item_type: Option<&str>) -> &'static str {
    match item_type {
        Some("radio") => "menuitemradio",
        Some("checkbox") => "menuitemcheckbox",
        _ => "menuitem",
    }
}

/// Tab color labels, shown with a filled circle in that color.
pub const COLOR_LABELS: &[&str] = &[
    "Default", "Red", "Orange", "Yellow", "Green", "Blue", "Purple", "Pink",
];

pub fn is_color_label(label: &str) -> bool {
    COLOR_LABELS.contains(&label)
}

/// The CSS class coloring a color item's icon.
pub fn color_icon_class(label: &str) -> Option<String> {
    is_color_label(label).then(|| format!("color-{}", label.to_lowercase()))
}

fn counted_tabs_icon(label: &str, verb: &str) -> bool {
    let Some(rest) = label
        .strip_prefix(verb)
        .and_then(|rest| rest.strip_prefix(' '))
    else {
        return false;
    };
    let Some(count) = rest.strip_suffix(" Tabs") else {
        return false;
    };
    !count.is_empty() && count.bytes().all(|byte| byte.is_ascii_digit())
}

/// The icon an item label maps to before the registry table: color
/// dots, list ends by layout direction, counted tab actions, and
/// search entries. `None` falls through to the caller's table,
/// whose own fallback is a circle.
pub fn label_icon(label: &str, vertical_tab_layout: bool) -> Option<&'static str> {
    if is_color_label(label) {
        return Some("circle");
    }
    match label {
        "To Beginning" => {
            return Some(if vertical_tab_layout {
                "arrow-up"
            } else {
                "arrow-left"
            })
        }
        "To End" => {
            return Some(if vertical_tab_layout {
                "arrow-down"
            } else {
                "arrow-right"
            })
        }
        _ => {}
    }
    if counted_tabs_icon(label, "Close") {
        return Some("rectangle-xmark");
    }
    if counted_tabs_icon(label, "Duplicate") {
        return Some("clone");
    }
    if label.starts_with("Search ") {
        return Some("magnifying-glass");
    }
    if label.contains("is too long for search") {
        return Some("circle-exclamation");
    }
    None
}

/// Icons inside the move-to-window and move-to-group submenus,
/// where entries are labeled by their own titles.
pub fn submenu_icon(parent_label: &str, label: &str, has_label_key: bool) -> Option<&'static str> {
    match parent_label {
        "Move Tab to Window" | "Move Tabs to Window" if !has_label_key => Some("display"),
        "Move Tab to Group" | "Move Tabs to Group" => Some(match label {
            "Manage Tab Groups…" => "pen-to-square",
            "Ungrouped" => "link-slash",
            _ => "layer-group",
        }),
        _ => None,
    }
}

pub const FALLBACK_ICON: &str = "circle";
/// Search engines show this until the main process resolves their
/// favicon.
pub const FAVICON_PENDING_ICON: &str = "magnifying-glass";

/// Keys the menu handles itself; other keys pass through.
pub const HANDLED_KEYS: &[&str] = &[
    "Escape",
    "Tab",
    "ArrowDown",
    "ArrowUp",
    "ArrowLeft",
    "ArrowRight",
    "Home",
    "End",
];

pub fn is_handled_key(key: &str) -> bool {
    HANDLED_KEYS.contains(&key)
}

/// Escape and Tab close the menu and return focus to the opener,
/// so tabbing continues from there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuKeyAction {
    CloseAndRestoreFocus,
    Navigate,
    Ignore,
}

pub fn menu_key_action(key: &str) -> MenuKeyAction {
    match key {
        "Escape" | "Tab" => MenuKeyAction::CloseAndRestoreFocus,
        "ArrowDown" | "ArrowUp" | "ArrowLeft" | "ArrowRight" | "Home" | "End" => {
            MenuKeyAction::Navigate
        }
        _ => MenuKeyAction::Ignore,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_tab_and_quick_actions() {
        assert!(opens_new_tab(Some("Context Menu.Open in a New Tab")));
        assert!(!opens_new_tab(Some("Context Menu.Copy Link")));
        assert!(!opens_new_tab(None));
        let displayed = [
            Some("Context Menu.Reload Tabs"),
            None,
            Some("Close Tab"),
            Some("Context Menu.Pin Tab"),
        ];
        assert_eq!(
            quick_action_for_slot(0, &displayed),
            Some("Context Menu.Reload Tabs")
        );
        assert_eq!(quick_action_for_slot(3, &displayed), Some("Close Tab"));
        assert_eq!(quick_action_for_slot(1, &displayed), None);
        assert_eq!(quick_action_for_slot(9, &displayed), None);
        assert!(video_quick_actions_shown(true, 4));
        assert!(!video_quick_actions_shown(true, 3));
        assert!(!video_quick_actions_shown(false, 4));
        assert_eq!(displayed_items(true, 2), DisplayedItems::LocalThenNative);
        assert_eq!(displayed_items(true, 0), DisplayedItems::LocalOnly);
        assert_eq!(displayed_items(false, 2), DisplayedItems::NativeOnly);
    }

    #[test]
    fn row_order_and_roles() {
        let rows = vec!["a", "pinned", "b"];
        let ordered = order_near_anchor_rows(&rows, |row| *row == "pinned", "sep", true);
        assert_eq!(ordered, vec!["a", "b", "sep", "pinned"]);
        assert_eq!(
            order_near_anchor_rows(&rows, |row| *row == "pinned", "sep", false),
            rows
        );
        assert_eq!(order_near_anchor_rows(&rows, |_| false, "sep", true), rows);
        assert!(is_checkable(Some("radio")));
        assert!(is_checkable(Some("checkbox")));
        assert!(!is_checkable(Some("separator")));
        assert_eq!(menu_item_role(Some("radio")), "menuitemradio");
        assert_eq!(menu_item_role(Some("checkbox")), "menuitemcheckbox");
        assert_eq!(menu_item_role(None), "menuitem");
    }

    #[test]
    fn icons_and_keys() {
        assert!(is_color_label("Purple"));
        assert_eq!(color_icon_class("Purple").as_deref(), Some("color-purple"));
        assert_eq!(color_icon_class("Copy"), None);
        assert_eq!(label_icon("Red", false), Some("circle"));
        assert_eq!(label_icon("To Beginning", true), Some("arrow-up"));
        assert_eq!(label_icon("To End", false), Some("arrow-right"));
        assert_eq!(label_icon("Close 3 Tabs", false), Some("rectangle-xmark"));
        assert_eq!(label_icon("Duplicate 12 Tabs", false), Some("clone"));
        assert_eq!(
            label_icon("Search the web", false),
            Some("magnifying-glass")
        );
        assert_eq!(
            label_icon("Selection is too long for search", false),
            Some("circle-exclamation")
        );
        assert_eq!(label_icon("Copy Link", false), None);
        assert_eq!(
            submenu_icon("Move Tab to Window", "Window 1", false),
            Some("display")
        );
        assert_eq!(submenu_icon("Move Tab to Window", "New", true), None);
        assert_eq!(
            submenu_icon("Move Tabs to Group", "Ungrouped", false),
            Some("link-slash")
        );
        assert_eq!(submenu_icon("Other", "Ungrouped", false), None);
        assert_eq!(
            menu_key_action("Escape"),
            MenuKeyAction::CloseAndRestoreFocus
        );
        assert_eq!(menu_key_action("Tab"), MenuKeyAction::CloseAndRestoreFocus);
        assert_eq!(menu_key_action("ArrowDown"), MenuKeyAction::Navigate);
        assert_eq!(menu_key_action("a"), MenuKeyAction::Ignore);
        assert!(is_handled_key("Home"));
    }
}

//! Pure label and serialization parts of `src/main/contextMenu.js`.
//!
//! Caller boundary: Electron, clipboard, windows, and click handlers stay
//! with the caller. A menu item carries `has_click` instead of its handler,
//! and serialization returns the action IDs the caller registers handlers
//! under, in registration order. `None` mirrors an absent JS property.

pub const MAX_LINK_TITLE_LENGTH: usize = 1000;

/// Label keys shared with other parts of the app instead of living under
/// `Context Menu.`
const SHARED_LABEL_KEYS: &[(&str, &str)] = &[
    ("Blue", "Settings.Theme Settings.Main Color Theme.Blue"),
    ("Close Tab", "Close Tab"),
    ("Copy", "Copy"),
    ("Cut", "Cut"),
    ("Green", "Settings.Theme Settings.Main Color Theme.Green"),
    ("Mark All as Seen", "Subscriptions.Mark All as Seen"),
    ("New Incognito Tab", "New Incognito Tab"),
    ("New Tab", "New Tab"),
    ("New Window", "New Window"),
    ("Orange", "Settings.Theme Settings.Main Color Theme.Orange"),
    ("Paste", "Paste"),
    ("Pink", "Settings.Theme Settings.Main Color Theme.Pink"),
    ("Red", "Settings.Theme Settings.Main Color Theme.Red"),
    ("Ungroup", "Tab Organizer.Ungroup"),
    ("Ungrouped", "Tab Organizer.Ungrouped"),
    ("Yellow", "Settings.Theme Settings.Main Color Theme.Yellow"),
];

#[derive(Clone, Debug, PartialEq)]
pub enum LabelParameter {
    Text(String),
    Number(f64),
}

#[derive(Clone, Debug, PartialEq)]
pub struct ContextMenuLabel {
    pub key: String,
    pub parameters: Vec<(String, LabelParameter)>,
    pub fallback: String,
}

/// `contextMenuLabel`: the translation key, parameters, and fallback text.
pub fn context_menu_label(
    key: &str,
    parameters: Vec<(String, LabelParameter)>,
    fallback: Option<&str>,
) -> ContextMenuLabel {
    let resolved = SHARED_LABEL_KEYS
        .iter()
        .find(|(name, _)| *name == key)
        .map_or_else(
            || format!("Context Menu.{key}"),
            |(_, shared)| shared.to_string(),
        );
    ContextMenuLabel {
        key: resolved,
        parameters,
        fallback: fallback.unwrap_or(key).to_string(),
    }
}

/// `getOpenTubeXRouteFromUrl` once the caller has parsed the address and
/// checked it is an OpenTubeX one: the route lives in the hash.
pub fn route_from_hash(hash: Option<&str>, is_opentubex_url: bool) -> Option<String> {
    if !is_opentubex_url {
        return None;
    }
    let hash = hash.unwrap_or("");
    if hash.is_empty() {
        return Some("/".to_string());
    }
    let route = hash.strip_prefix('#').unwrap_or(hash);
    Some(if route.is_empty() {
        "/".to_string()
    } else {
        route.to_string()
    })
}

/// A label as it reaches serialization: structured, plain text, or absent
/// (null/undefined, which stringifies to empty).
#[derive(Clone, Debug, PartialEq)]
pub enum MenuLabel {
    Structured(ContextMenuLabel),
    Text(String),
    Absent,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SerializedLabel {
    pub text: String,
    pub key: Option<String>,
    pub parameters: Option<Vec<(String, LabelParameter)>>,
}

/// `serializeContextMenuLabel`.
pub fn serialize_label(label: &MenuLabel) -> SerializedLabel {
    match label {
        MenuLabel::Structured(label) => SerializedLabel {
            text: label.fallback.clone(),
            key: Some(label.key.clone()),
            parameters: Some(label.parameters.clone()),
        },
        MenuLabel::Text(text) => SerializedLabel {
            text: text.clone(),
            key: None,
            parameters: None,
        },
        MenuLabel::Absent => SerializedLabel {
            text: String::new(),
            key: None,
            parameters: None,
        },
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct MenuItem {
    /// The JS `type`; `None` serializes as "normal".
    pub item_type: Option<String>,
    pub visible: Option<bool>,
    pub enabled: Option<bool>,
    /// Only `true` counts, as in the JS `item.checked === true`.
    pub checked: bool,
    pub label: MenuLabel,
    pub refreshing_label: Option<MenuLabel>,
    pub icon: Option<String>,
    pub group_color: Option<String>,
    pub favicon_source: Option<String>,
    pub has_click: bool,
    pub submenu: Option<Vec<MenuItem>>,
}

impl MenuItem {
    pub fn separator() -> Self {
        MenuItem {
            item_type: Some("separator".to_string()),
            visible: None,
            enabled: None,
            checked: false,
            label: MenuLabel::Absent,
            refreshing_label: None,
            icon: None,
            group_color: None,
            favicon_source: None,
            has_click: false,
            submenu: None,
        }
    }

    pub fn normal(label: MenuLabel) -> Self {
        MenuItem {
            item_type: None,
            visible: None,
            enabled: None,
            checked: false,
            label,
            refreshing_label: None,
            icon: None,
            group_color: None,
            favicon_source: None,
            has_click: false,
            submenu: None,
        }
    }

    fn is_separator(&self) -> bool {
        self.item_type.as_deref() == Some("separator")
    }
}

/// `removeUnusedContextMenuItems`: hidden items go, and separators never
/// lead, trail, or repeat. `None` entries are the falsy JS items.
pub fn remove_unused_items(items: Vec<Option<MenuItem>>) -> Vec<MenuItem> {
    let mut cleaned: Vec<MenuItem> = Vec::new();
    for item in items.into_iter().flatten() {
        if item.visible == Some(false) {
            continue;
        }
        if item.is_separator()
            && cleaned
                .last()
                .is_none_or(|last: &MenuItem| last.is_separator())
        {
            continue;
        }
        cleaned.push(item);
    }
    if cleaned.last().is_some_and(MenuItem::is_separator) {
        cleaned.pop();
    }
    cleaned
}

#[derive(Clone, Debug, PartialEq)]
pub struct SerializedItem {
    pub item_type: String,
    pub label: Option<String>,
    pub label_key: Option<String>,
    pub label_parameters: Option<Vec<(String, LabelParameter)>>,
    pub refreshing_label: Option<String>,
    pub refreshing_label_key: Option<String>,
    pub refreshing_label_parameters: Option<Vec<(String, LabelParameter)>>,
    pub enabled: Option<bool>,
    pub checked: Option<bool>,
    pub icon: Option<String>,
    pub group_color: Option<String>,
    pub favicon_source: Option<String>,
    pub action_id: Option<String>,
    pub submenu: Option<Vec<SerializedItem>>,
}

impl SerializedItem {
    fn separator() -> Self {
        SerializedItem {
            item_type: "separator".to_string(),
            label: None,
            label_key: None,
            label_parameters: None,
            refreshing_label: None,
            refreshing_label_key: None,
            refreshing_label_parameters: None,
            enabled: None,
            checked: None,
            icon: None,
            group_color: None,
            favicon_source: None,
            action_id: None,
            submenu: None,
        }
    }
}

/// `serializeContextMenuItems`: cleans the list, assigns action IDs by
/// position after cleaning (`item-0`, submenu items under their parent's
/// ID), and collects the IDs that have a handler to register. A disabled
/// item's handler is not registered and it gets no action ID.
pub fn serialize_items(
    items: Vec<Option<MenuItem>>,
    action_prefix: &str,
) -> (Vec<SerializedItem>, Vec<String>) {
    let mut action_ids = Vec::new();
    let serialized = serialize_cleaned(remove_unused_items(items), action_prefix, &mut action_ids);
    (serialized, action_ids)
}

fn serialize_cleaned(
    items: Vec<MenuItem>,
    action_prefix: &str,
    action_ids: &mut Vec<String>,
) -> Vec<SerializedItem> {
    items
        .into_iter()
        .enumerate()
        .map(|(index, item)| {
            if item.is_separator() {
                return SerializedItem::separator();
            }
            let action_id = format!("{action_prefix}-{index}");
            let has_action = item.enabled != Some(false) && item.has_click;
            if has_action {
                action_ids.push(action_id.clone());
            }
            let submenu = item
                .submenu
                .map(|submenu| serialize_items(submenu.into_iter().map(Some).collect(), &action_id))
                .map(|(submenu, mut ids)| {
                    action_ids.append(&mut ids);
                    submenu
                });
            let label = serialize_label(&item.label);
            let refreshing = item.refreshing_label.as_ref().map(serialize_label);
            SerializedItem {
                item_type: item.item_type.unwrap_or_else(|| "normal".to_string()),
                label: Some(label.text),
                label_key: label.key,
                label_parameters: label.parameters,
                refreshing_label: refreshing.as_ref().map(|label| label.text.clone()),
                refreshing_label_key: refreshing.as_ref().and_then(|label| label.key.clone()),
                refreshing_label_parameters: refreshing.and_then(|label| label.parameters),
                enabled: Some(item.enabled != Some(false)),
                checked: Some(item.checked),
                icon: item.icon,
                group_color: item.group_color,
                favicon_source: item.favicon_source,
                action_id: has_action.then_some(action_id),
                submenu,
            }
        })
        .collect()
}

/// The edit-menu parameters Electron reports, as `createDefaultContextMenuActions` reads them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EditParameters {
    pub selection_length: usize,
    pub is_editable: bool,
    pub is_image: bool,
    pub can_cut: bool,
    pub can_copy: bool,
    pub can_paste: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DefaultAction {
    pub name: &'static str,
    pub label: Option<ContextMenuLabel>,
    pub visible: Option<bool>,
    pub enabled: Option<bool>,
}

/// The default actions' labels and visibility/enabled state; the caller
/// attaches the web-contents handlers by name.
pub fn default_actions(parameters: &EditParameters) -> Vec<DefaultAction> {
    let has_selection = parameters.selection_length > 0;
    let action = |name, key: Option<&str>, visible, enabled| DefaultAction {
        name,
        label: key.map(|key| context_menu_label(key, Vec::new(), None)),
        visible,
        enabled,
    };
    vec![
        action("separator", None, None, None),
        action(
            "cut",
            Some("Cut"),
            Some(parameters.is_editable),
            Some(parameters.can_cut && has_selection),
        ),
        action(
            "copy",
            Some("Copy"),
            Some(parameters.is_editable || has_selection),
            Some(parameters.can_copy && has_selection),
        ),
        action(
            "paste",
            Some("Paste"),
            Some(parameters.is_editable),
            Some(parameters.can_paste),
        ),
        action("selectAll", Some("Select All"), None, None),
        action(
            "saveImageAs",
            Some("Save Image As…"),
            Some(parameters.is_image),
            None,
        ),
        action(
            "copyImage",
            Some("Copy Image"),
            Some(parameters.is_image),
            None,
        ),
        action(
            "copyImageAddress",
            Some("Copy Image Address"),
            Some(parameters.is_image),
            None,
        ),
    ]
}

/// Whether every selected tab is pinned (`allSelectedTabsPinned`); an empty
/// selection counts as pinned, as `Array.every` does.
pub fn all_tabs_pinned(pinned: &[bool]) -> bool {
    pinned.iter().all(|pinned| *pinned)
}

/// The color every selected tab shares, or the sentinel for mixed colors.
/// `None` entries are uncolored tabs. With no tabs the JS compares against
/// `undefined`, so only a selection of uncolored tabs matches `None` here
/// through the caller passing the first tab's color separately; this
/// helper covers the non-empty selection the menu is built for.
pub fn shared_tab_color<'a>(colors: &[Option<&'a str>]) -> Option<Option<&'a str>> {
    let first = *colors.first()?;
    colors.iter().all(|color| *color == first).then_some(first)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn label(key: &str) -> MenuLabel {
        MenuLabel::Structured(context_menu_label(key, Vec::new(), None))
    }

    #[test]
    fn label_keys() {
        assert_eq!(context_menu_label("Copy", Vec::new(), None).key, "Copy");
        assert_eq!(
            context_menu_label("Blue", Vec::new(), None).key,
            "Settings.Theme Settings.Main Color Theme.Blue"
        );
        assert_eq!(
            context_menu_label("Open Link", Vec::new(), None).key,
            "Context Menu.Open Link"
        );
        let with_fallback = context_menu_label("Copy", Vec::new(), Some("Copier"));
        assert_eq!(with_fallback.fallback, "Copier");
        assert_eq!(
            context_menu_label("Copy", Vec::new(), None).fallback,
            "Copy"
        );
    }

    #[test]
    fn route_from_hash_cases() {
        assert_eq!(
            route_from_hash(Some("#/watch?v=1"), true).as_deref(),
            Some("/watch?v=1")
        );
        assert_eq!(route_from_hash(Some(""), true).as_deref(), Some("/"));
        assert_eq!(route_from_hash(None, true).as_deref(), Some("/"));
        assert_eq!(route_from_hash(Some("#"), true).as_deref(), Some("/"));
        assert_eq!(
            route_from_hash(Some("/plain"), true).as_deref(),
            Some("/plain")
        );
        assert_eq!(route_from_hash(Some("#/watch"), false), None);
    }

    #[test]
    fn serialize_labels() {
        let structured = serialize_label(&label("Copy"));
        assert_eq!(structured.text, "Copy");
        assert_eq!(structured.key.as_deref(), Some("Copy"));
        assert_eq!(structured.parameters, Some(Vec::new()));

        let plain = serialize_label(&MenuLabel::Text("Group name".to_string()));
        assert_eq!(plain.text, "Group name");
        assert_eq!(plain.key, None);
        assert_eq!(plain.parameters, None);

        let absent = serialize_label(&MenuLabel::Absent);
        assert_eq!(absent.text, "");
        assert_eq!(absent.key, None);
    }

    #[test]
    fn remove_unused_separators_and_hidden() {
        let hidden = MenuItem {
            visible: Some(false),
            ..MenuItem::normal(label("Hidden"))
        };
        let items = vec![
            None,
            Some(MenuItem::separator()),
            Some(MenuItem::normal(label("Copy"))),
            Some(hidden),
            Some(MenuItem::separator()),
            Some(MenuItem::separator()),
            Some(MenuItem::normal(label("Paste"))),
            Some(MenuItem::separator()),
        ];
        let cleaned = remove_unused_items(items);
        let kinds: Vec<&str> = cleaned
            .iter()
            .map(|item| item.item_type.as_deref().unwrap_or("normal"))
            .collect();
        assert_eq!(kinds, vec!["normal", "separator", "normal"]);
        assert!(remove_unused_items(vec![Some(MenuItem::separator())]).is_empty());
        assert!(remove_unused_items(Vec::new()).is_empty());
    }

    #[test]
    fn serialize_items_action_ids() {
        let mut parent = MenuItem::normal(label("Move Tab to Group"));
        parent.has_click = true;
        parent.submenu = Some(vec![
            MenuItem {
                item_type: Some("radio".to_string()),
                checked: true,
                has_click: true,
                ..MenuItem::normal(label("Ungrouped"))
            },
            MenuItem::separator(),
            MenuItem {
                enabled: Some(false),
                has_click: true,
                ..MenuItem::normal(label("Manage Tab Groups…"))
            },
        ]);
        let items = vec![
            Some(MenuItem::separator()),
            Some(parent),
            Some(MenuItem::normal(MenuLabel::Text("Plain".to_string()))),
        ];
        let (serialized, action_ids) = serialize_items(items, "item");
        // The leading separator is cleaned, so the parent is item-0.
        assert_eq!(serialized.len(), 2);
        assert_eq!(serialized[0].action_id.as_deref(), Some("item-0"));
        assert_eq!(
            action_ids,
            vec!["item-0".to_string(), "item-0-0".to_string()]
        );
        let submenu = serialized[0].submenu.as_ref().unwrap();
        assert_eq!(submenu[0].item_type, "radio");
        assert_eq!(submenu[0].checked, Some(true));
        assert_eq!(submenu[0].action_id.as_deref(), Some("item-0-0"));
        assert_eq!(submenu[1].item_type, "separator");
        assert_eq!(submenu[1].label, None);
        // Disabled: no action ID, enabled false.
        assert_eq!(submenu[2].action_id, None);
        assert_eq!(submenu[2].enabled, Some(false));
        // No click handler: no action ID, still enabled.
        assert_eq!(serialized[1].action_id, None);
        assert_eq!(serialized[1].enabled, Some(true));
        assert_eq!(serialized[1].label.as_deref(), Some("Plain"));
        assert_eq!(serialized[1].label_key, None);
    }

    #[test]
    fn serialize_refreshing_label() {
        let item = MenuItem {
            refreshing_label: Some(label("Mark All as Seen")),
            icon: Some("check".to_string()),
            ..MenuItem::normal(label("Copy"))
        };
        let (serialized, _) = serialize_items(vec![Some(item)], "item");
        assert_eq!(
            serialized[0].refreshing_label.as_deref(),
            Some("Mark All as Seen")
        );
        assert_eq!(
            serialized[0].refreshing_label_key.as_deref(),
            Some("Subscriptions.Mark All as Seen")
        );
        assert_eq!(serialized[0].icon.as_deref(), Some("check"));

        let (serialized, _) = serialize_items(vec![Some(MenuItem::normal(label("Copy")))], "item");
        assert_eq!(serialized[0].refreshing_label, None);
    }

    #[test]
    fn default_action_states() {
        let actions = default_actions(&EditParameters {
            selection_length: 3,
            is_editable: true,
            is_image: false,
            can_cut: true,
            can_copy: false,
            can_paste: true,
        });
        let by_name = |name: &str| actions.iter().find(|a| a.name == name).unwrap();
        assert_eq!(by_name("separator").label, None);
        assert_eq!(by_name("cut").enabled, Some(true));
        assert_eq!(by_name("copy").visible, Some(true));
        assert_eq!(by_name("copy").enabled, Some(false));
        assert_eq!(by_name("paste").enabled, Some(true));
        assert_eq!(by_name("selectAll").visible, None);
        assert_eq!(by_name("saveImageAs").visible, Some(false));
        assert_eq!(
            by_name("copyImageAddress").label.as_ref().unwrap().key,
            "Context Menu.Copy Image Address"
        );

        // No selection and not editable: cut/copy hidden and disabled.
        let actions = default_actions(&EditParameters::default());
        let copy = actions.iter().find(|a| a.name == "copy").unwrap();
        assert_eq!(copy.visible, Some(false));
        assert_eq!(copy.enabled, Some(false));
    }

    #[test]
    fn tab_selection_helpers() {
        assert!(all_tabs_pinned(&[]));
        assert!(all_tabs_pinned(&[true, true]));
        assert!(!all_tabs_pinned(&[true, false]));
        assert_eq!(
            shared_tab_color(&[Some("red"), Some("red")]),
            Some(Some("red"))
        );
        assert_eq!(shared_tab_color(&[None, None]), Some(None));
        assert_eq!(shared_tab_color(&[Some("red"), None]), None);
        assert_eq!(shared_tab_color(&[]), None);
    }
}

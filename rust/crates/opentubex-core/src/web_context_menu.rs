//! The web version's context menu, ported from
//! `src/renderer/helpers/webContextMenu.js`, which replaces the
//! browser's menu. Electron builds the same entries in the main process.
//!
//! Caller boundary: the DOM is the caller's. It finds the editable and
//! the link under the pointer, reads the selection, truncates its label
//! to graphemes, resolves the app link and the shareable YouTube and
//! Invidious links, builds the external search addresses, and carries
//! out the [`MenuAction`] of the item the user picks: opening tabs,
//! copying, pasting, and the selection guard around Cut. This module
//! decides which items the menu has. No JavaScript unit test covers this
//! file, so the tests below follow the branches of the source.

/// How long a selection can be and still be searched in the app.
pub const SEARCH_CHAR_LIMIT: usize = 100;

// Email and number inputs hide their selection from scripts, so they keep
// the browser's menu.
const TEXT_INPUT_TYPES: [&str; 5] = ["text", "search", "url", "tel", "password"];

/// The editable element under the pointer, as the caller found it with
/// `closest('input, textarea, [contenteditable]')`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ClosestEditable {
    Input { input_type: String },
    TextArea,
    ContentEditable { is_content_editable: bool },
    Other,
}

/// An editable the menu can act on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Editable {
    Input { input_type: String },
    TextArea,
    ContentEditable,
}

/// The editable the menu works with, or `None` when the browser's menu
/// keeps the element.
pub fn get_editable(closest: Option<&ClosestEditable>) -> Option<Editable> {
    match closest {
        Some(ClosestEditable::Input { input_type }) => TEXT_INPUT_TYPES
            .contains(&input_type.as_str())
            .then(|| Editable::Input {
                input_type: input_type.clone(),
            }),
        Some(ClosestEditable::TextArea) => Some(Editable::TextArea),
        Some(ClosestEditable::ContentEditable {
            is_content_editable: true,
        }) => Some(Editable::ContentEditable),
        _ => None,
    }
}

/// The selected text of an input or textarea, by the UTF-16 offsets the
/// DOM reports. `None` when the element reports no selection start.
pub fn editable_selection_text(
    value: &str,
    selection_start: Option<usize>,
    selection_end: Option<usize>,
) -> Option<String> {
    let start = selection_start?;
    let end = selection_end.unwrap_or(start);
    let units: Vec<u16> = value.encode_utf16().collect();
    let start = start.min(units.len());
    let end = end.min(units.len()).max(start);
    Some(String::from_utf16_lossy(&units[start..end]))
}

/// Whatever identifies the editable's selection, to tell whether it
/// changed while copying: the value and its selection offsets, or the
/// text and the range's ends, which the caller names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SelectionState {
    Input {
        value: String,
        start: Option<usize>,
        end: Option<usize>,
    },
    ContentEditable {
        text: Option<String>,
        start_container: Option<u64>,
        start_offset: Option<usize>,
        end_container: Option<u64>,
        end_offset: Option<usize>,
    },
}

/// Whether the selection is still the one Cut copied, so deleting it
/// removes what was copied and nothing else.
pub fn selection_unchanged(before: &SelectionState, after: &SelectionState) -> bool {
    before == after
}

/// One external search engine, enabled or not, with the address searching
/// the selection opens, which the caller builds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchEngine {
    pub name: String,
    pub url: String,
    pub enabled: bool,
    pub search_url: String,
}

/// Everything the menu decision reads.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WebContextMenuInput {
    /// Without a secure connection, only the browser's menu can use the
    /// clipboard, so the menu is empty.
    pub is_secure_context: bool,
    /// The page address, before any `#`.
    pub app_url: String,
    pub editable: Option<Editable>,
    /// The editable matches `:disabled` or `[readonly]`.
    pub editable_disabled_or_readonly: bool,
    /// Leaves link commands to menus that provide their own.
    pub ignore_links: bool,
    /// The address the link opens in the app, empty when it opens
    /// nowhere the app knows.
    pub link_url: String,
    pub link_text: String,
    /// The selection text. Like browsers, a password's is never copied or
    /// searched, whatever the caller read.
    pub selection_text: String,
    /// The trimmed selection, truncated for a label by the caller.
    pub selection_label: String,
    pub search_engines: Vec<SearchEngine>,
    /// The in-app route can be shared as a YouTube or Invidious link.
    pub shareable_route: bool,
    pub youtube_link: Option<String>,
    pub invidious_link: Option<String>,
    pub uses_invidious_instance: bool,
    /// The clipboard can be read for Paste.
    pub can_read_clipboard: bool,
}

/// A label parameter, as the translations take them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LabelParameter {
    Text(String),
    Count(usize),
}

/// What picking an item does, for the caller to carry out.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MenuAction {
    OpenInNewTab {
        url: String,
    },
    SelectAll,
    /// Copy, then delete only if the selection is unchanged.
    Cut {
        selection: String,
    },
    Copy {
        selection: String,
    },
    Paste,
    CopyLink {
        url: String,
    },
    SearchInApp {
        url: String,
    },
    /// The disabled item that says the selection is too long.
    None,
}

/// One menu item. A submenu's items carry no label key, as the source
/// builds them.
#[derive(Clone, Debug, PartialEq)]
pub struct MenuItem {
    pub kind: MenuItemKind,
    pub label: String,
    pub label_key: Option<String>,
    pub label_parameters: Vec<(String, LabelParameter)>,
    pub enabled: bool,
    pub favicon_source: Option<String>,
    pub submenu: Vec<MenuItem>,
    pub action: MenuAction,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuItemKind {
    Normal,
    Separator,
}

fn menu_item(
    key: &str,
    fallback: String,
    action: MenuAction,
    label_parameters: Vec<(String, LabelParameter)>,
    enabled: bool,
) -> MenuItem {
    MenuItem {
        kind: MenuItemKind::Normal,
        label: fallback,
        label_key: Some(key.to_string()),
        label_parameters,
        enabled,
        favicon_source: None,
        submenu: Vec::new(),
        action,
    }
}

fn separator() -> MenuItem {
    MenuItem {
        kind: MenuItemKind::Separator,
        label: String::new(),
        label_key: None,
        label_parameters: Vec::new(),
        enabled: true,
        favicon_source: None,
        submenu: Vec::new(),
        action: MenuAction::None,
    }
}

/// `encodeURIComponent`, for the search route.
fn encode_uri_component(value: &str) -> String {
    let mut encoded = String::new();
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z'
            | b'a'..=b'z'
            | b'0'..=b'9'
            | b'-'
            | b'_'
            | b'.'
            | b'!'
            | b'~'
            | b'*'
            | b'\''
            | b'('
            | b')' => encoded.push(byte as char),
            _ => encoded.push_str(&format!("%{byte:02X}")),
        }
    }
    encoded
}

/// Whether the text holds a timestamp like `1:23` or `1:02:03`, which a
/// link's text shows when the selection is the timestamp itself.
fn has_timestamp(text: &str) -> bool {
    let bytes = text.as_bytes();
    let digit_run = |start: usize| {
        let mut end = start;
        while end < bytes.len() && bytes[end].is_ascii_digit() {
            end += 1;
        }
        end - start
    };
    for start in 0..bytes.len() {
        if !bytes[start].is_ascii_digit() {
            continue;
        }
        // `(\d{1,2}:)*\d{1,2}:\d{2}`, matched anywhere in the text.
        let mut position = start;
        loop {
            let run = digit_run(position);
            if run == 0 {
                break;
            }
            let taken = run.min(2);
            if bytes.get(position + taken) != Some(&b':') {
                break;
            }
            let after_colon = position + taken + 1;
            if digit_run(after_colon) >= 2 {
                return true;
            }
            position = after_colon;
        }
    }
    false
}

fn create_external_search_item(engines: &[SearchEngine]) -> Option<MenuItem> {
    let engines: Vec<&SearchEngine> = engines.iter().filter(|engine| engine.enabled).collect();
    match engines.len() {
        0 => None,
        1 => {
            let engine = engines[0];
            let mut item = menu_item(
                "Context Menu.Search With",
                format!("Search with {}", engine.name),
                MenuAction::OpenInNewTab {
                    url: engine.search_url.clone(),
                },
                vec![(
                    "engine".to_string(),
                    LabelParameter::Text(engine.name.clone()),
                )],
                true,
            );
            item.favicon_source = Some(engine.url.clone());
            Some(item)
        }
        _ => Some(MenuItem {
            kind: MenuItemKind::Normal,
            label: "Search with...".to_string(),
            label_key: Some("Context Menu.Search With Multiple".to_string()),
            label_parameters: Vec::new(),
            enabled: true,
            favicon_source: None,
            submenu: engines
                .iter()
                .map(|engine| MenuItem {
                    kind: MenuItemKind::Normal,
                    label: engine.name.clone(),
                    label_key: None,
                    label_parameters: Vec::new(),
                    enabled: true,
                    favicon_source: Some(engine.url.clone()),
                    submenu: Vec::new(),
                    action: MenuAction::OpenInNewTab {
                        url: engine.search_url.clone(),
                    },
                })
                .collect(),
            action: MenuAction::None,
        }),
    }
}

/// Separators that would lead, trail, or double up are dropped.
fn collapse_separators(items: Vec<MenuItem>) -> Vec<MenuItem> {
    items
        .iter()
        .enumerate()
        .filter(|(index, item)| {
            item.kind != MenuItemKind::Separator
                || (*index > 0
                    && items[index - 1].kind != MenuItemKind::Separator
                    && items[index + 1..]
                        .iter()
                        .any(|next| next.kind != MenuItemKind::Separator))
        })
        .map(|(_, item)| item.clone())
        .collect()
}

/// Builds the web version's context menu items.
pub fn get_web_context_menu_items(input: &WebContextMenuInput) -> Vec<MenuItem> {
    // Without a secure connection, only the browser's menu can use the
    // clipboard.
    if !input.is_secure_context {
        return Vec::new();
    }

    let is_editable = input.editable.is_some() && !input.editable_disabled_or_readonly;
    let link_url = if input.ignore_links {
        ""
    } else {
        input.link_url.as_str()
    };
    let (link_base, link_route) = match link_url.split_once('#') {
        Some((base, route)) => (base, Some(route)),
        None => (link_url, None),
    };
    let is_in_app_url = !link_url.is_empty()
        && link_base == input.app_url
        && link_route.is_some_and(|route| route.starts_with('/'));
    // Like browsers, never copy or search a password.
    let is_password = matches!(
        &input.editable,
        Some(Editable::Input { input_type }) if input_type == "password"
    );
    let selection_text = if is_password {
        ""
    } else {
        input.selection_text.as_str()
    };
    let trimmed_selection = selection_text.trim();
    let has_selection = !selection_text.is_empty();
    // The source counts UTF-16 units, as JavaScript strings do.
    let searchable = trimmed_selection.encode_utf16().count() <= SEARCH_CHAR_LIMIT;
    let selection_label = &input.selection_label;

    let mut items: Vec<MenuItem> = Vec::new();
    if is_in_app_url {
        items.push(menu_item(
            "Context Menu.Open in a New Tab",
            "Open in a New Tab".to_string(),
            MenuAction::OpenInNewTab {
                url: link_url.to_string(),
            },
            Vec::new(),
            true,
        ));
    }
    if is_editable {
        items.push(menu_item(
            "Context Menu.Select All",
            "Select All".to_string(),
            MenuAction::SelectAll,
            Vec::new(),
            true,
        ));
        items.push(menu_item(
            "Cut",
            "Cut".to_string(),
            MenuAction::Cut {
                selection: selection_text.to_string(),
            },
            Vec::new(),
            has_selection,
        ));
    }
    if is_editable || has_selection {
        items.push(menu_item(
            "Copy",
            "Copy".to_string(),
            MenuAction::Copy {
                selection: selection_text.to_string(),
            },
            Vec::new(),
            has_selection,
        ));
    }
    if is_editable {
        items.push(menu_item(
            "Paste",
            "Paste".to_string(),
            MenuAction::Paste,
            Vec::new(),
            input.is_secure_context && input.can_read_clipboard,
        ));
    }
    items.push(separator());
    if !link_url.is_empty() && !is_in_app_url {
        items.push(menu_item(
            "Context Menu.Copy Link",
            "Copy Link".to_string(),
            MenuAction::CopyLink {
                url: link_url.to_string(),
            },
            Vec::new(),
            true,
        ));
    }
    if is_in_app_url && input.shareable_route {
        if let Some(youtube_link) = &input.youtube_link {
            items.push(menu_item(
                "Context Menu.Copy YouTube Link",
                "Copy YouTube Link".to_string(),
                MenuAction::CopyLink {
                    url: youtube_link.clone(),
                },
                Vec::new(),
                true,
            ));
        }
        if input.uses_invidious_instance {
            if let Some(invidious_link) = &input.invidious_link {
                items.push(menu_item(
                    "Context Menu.Copy Invidious Link",
                    "Copy Invidious Link".to_string(),
                    MenuAction::CopyLink {
                        url: invidious_link.clone(),
                    },
                    Vec::new(),
                    true,
                ));
            }
        }
    }
    if !trimmed_selection.is_empty()
        && !is_in_app_url
        && !is_editable
        && !link_url.contains(selection_text)
        && !has_timestamp(&input.link_text)
    {
        if searchable {
            items.push(menu_item(
                "Context Menu.Search Selection in New Tab",
                format!("Search \"{selection_label}\" in a New Tab"),
                MenuAction::SearchInApp {
                    url: format!(
                        "{}#/search/{}",
                        input.app_url,
                        encode_uri_component(trimmed_selection)
                    ),
                },
                vec![(
                    "selection".to_string(),
                    LabelParameter::Text(selection_label.clone()),
                )],
                true,
            ));
        } else {
            items.push(menu_item(
                "Context Menu.Selection Too Long",
                format!(
                    "\"{selection_label}\" is too long for search (> {SEARCH_CHAR_LIMIT} chars)"
                ),
                MenuAction::None,
                vec![(
                    "count".to_string(),
                    LabelParameter::Count(SEARCH_CHAR_LIMIT),
                )],
                false,
            ));
        }
    }
    if !trimmed_selection.is_empty() {
        if let Some(item) = create_external_search_item(&input.search_engines) {
            items.push(item);
        }
    }

    collapse_separators(items)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base_input() -> WebContextMenuInput {
        WebContextMenuInput {
            is_secure_context: true,
            app_url: "https://yt.example.com/".to_string(),
            can_read_clipboard: true,
            ..WebContextMenuInput::default()
        }
    }

    fn labels(items: &[MenuItem]) -> Vec<&str> {
        items.iter().map(|item| item.label.as_str()).collect()
    }

    #[test]
    fn without_a_secure_connection_the_browsers_menu_keeps_it() {
        let mut input = base_input();
        input.is_secure_context = false;
        input.selection_text = "hello".to_string();
        assert_eq!(get_web_context_menu_items(&input), Vec::new());
        // Nothing selected and nothing editable is an empty menu too, its
        // lone separator collapsed away.
        assert_eq!(get_web_context_menu_items(&base_input()), Vec::new());
    }

    #[test]
    fn editable_elements_get_select_all_cut_copy_and_paste() {
        let mut input = base_input();
        input.editable = Some(Editable::TextArea);
        input.selection_text = "hello".to_string();
        input.selection_label = "hello".to_string();
        let items = get_web_context_menu_items(&input);
        assert_eq!(labels(&items), vec!["Select All", "Cut", "Copy", "Paste"]);
        assert!(items.iter().all(|item| item.enabled));

        // Without a selection, Cut and Copy wait.
        input.selection_text = String::new();
        let items = get_web_context_menu_items(&input);
        assert_eq!(labels(&items), vec!["Select All", "Cut", "Copy", "Paste"]);
        assert!(!items[1].enabled && !items[2].enabled && items[3].enabled);

        // A readonly editable is not editable, so only the selection's
        // own items remain, and a password's selection is never copied.
        input.editable_disabled_or_readonly = true;
        input.selection_text = "hello".to_string();
        assert_eq!(
            labels(&get_web_context_menu_items(&input)),
            vec!["Copy", "", "Search \"hello\" in a New Tab"]
        );
        input.editable_disabled_or_readonly = false;
        input.editable = Some(Editable::Input {
            input_type: "password".to_string(),
        });
        let items = get_web_context_menu_items(&input);
        assert_eq!(labels(&items), vec!["Select All", "Cut", "Copy", "Paste"]);
        assert!(!items[1].enabled && !items[2].enabled);
    }

    #[test]
    fn only_text_like_inputs_are_editable() {
        for input_type in ["text", "search", "url", "tel", "password"] {
            assert!(get_editable(Some(&ClosestEditable::Input {
                input_type: input_type.to_string(),
            }))
            .is_some());
        }
        // Email and number inputs hide their selection from scripts.
        for input_type in ["email", "number", "checkbox"] {
            assert_eq!(
                get_editable(Some(&ClosestEditable::Input {
                    input_type: input_type.to_string(),
                })),
                None
            );
        }
        assert_eq!(
            get_editable(Some(&ClosestEditable::ContentEditable {
                is_content_editable: false,
            })),
            None
        );
        assert_eq!(
            editable_selection_text("hello world", Some(6), Some(11)).as_deref(),
            Some("world")
        );
        assert_eq!(editable_selection_text("hello", None, None), None);
    }

    #[test]
    fn in_app_links_open_and_share_and_other_links_copy() {
        let mut input = base_input();
        input.link_url = "https://yt.example.com/#/watch/abcdefghijk".to_string();
        input.shareable_route = true;
        input.youtube_link = Some("https://www.youtube.com/watch?v=abcdefghijk".to_string());
        input.invidious_link = Some("https://inv.example.com/watch?v=abcdefghijk".to_string());
        let items = get_web_context_menu_items(&input);
        assert_eq!(
            labels(&items),
            vec!["Open in a New Tab", "", "Copy YouTube Link"]
        );
        // The Invidious link joins only while an instance is in use.
        input.uses_invidious_instance = true;
        let items = get_web_context_menu_items(&input);
        assert_eq!(
            labels(&items),
            vec![
                "Open in a New Tab",
                "",
                "Copy YouTube Link",
                "Copy Invidious Link"
            ]
        );

        input.link_url = "https://example.com/page".to_string();
        let items = get_web_context_menu_items(&input);
        assert_eq!(labels(&items), vec!["Copy Link"]);

        // Menus that provide their own link commands ignore links.
        input.ignore_links = true;
        assert_eq!(get_web_context_menu_items(&input), Vec::new());
    }

    #[test]
    fn selections_search_in_the_app_and_outside_it() {
        let mut input = base_input();
        input.selection_text = " lofi beats ".to_string();
        input.selection_label = "lofi beats".to_string();
        input.search_engines = vec![SearchEngine {
            name: "Example".to_string(),
            url: "https://search.example.com/?q=%s".to_string(),
            enabled: true,
            search_url: "https://search.example.com/?q=lofi%20beats".to_string(),
        }];
        let items = get_web_context_menu_items(&input);
        assert_eq!(
            labels(&items),
            vec![
                "Copy",
                "",
                "Search \"lofi beats\" in a New Tab",
                "Search with Example",
            ]
        );
        assert_eq!(items[1].kind, MenuItemKind::Separator);
        assert_eq!(
            items[2].action,
            MenuAction::SearchInApp {
                url: "https://yt.example.com/#/search/lofi%20beats".to_string()
            }
        );

        // Several engines share a submenu; disabled ones stay out.
        input.search_engines.push(SearchEngine {
            name: "Other".to_string(),
            url: "https://other.example.com/".to_string(),
            enabled: true,
            search_url: "https://other.example.com/?q=lofi".to_string(),
        });
        input.search_engines.push(SearchEngine {
            name: "Off".to_string(),
            url: "https://off.example.com/".to_string(),
            enabled: false,
            search_url: String::new(),
        });
        let items = get_web_context_menu_items(&input);
        assert_eq!(items.last().unwrap().label, "Search with...");
        assert_eq!(items.last().unwrap().submenu.len(), 2);
    }

    #[test]
    fn long_selections_and_timestamp_links_do_not_search() {
        let mut input = base_input();
        input.selection_text = "a".repeat(SEARCH_CHAR_LIMIT + 1);
        input.selection_label = "aaa…".to_string();
        let items = get_web_context_menu_items(&input);
        assert_eq!(
            labels(&items),
            vec!["Copy", "", "\"aaa…\" is too long for search (> 100 chars)"]
        );
        assert!(!items[2].enabled);

        // A selection that is a link's timestamp, or part of its address,
        // is not searched.
        input.selection_text = "1:23".to_string();
        input.selection_label = "1:23".to_string();
        input.link_url = "https://example.com/watch?t=83".to_string();
        input.link_text = "1:23".to_string();
        let items = get_web_context_menu_items(&input);
        assert_eq!(labels(&items), vec!["Copy", "", "Copy Link"]);
    }
}

//! Paste and Search decisions from upstream `b7b6493eaf`.
//!
//! Caller boundary: the context menu, clipboard read, DOM focus and
//! selection, link resolution, toasts, and search submission stay with
//! the caller. This module decides where the menu item goes, how the
//! clipboard text is normalized, and whether the replaced query may be
//! submitted after pasted links resolve.

/// The only field whose context menu gains Paste and Search.
pub const SEARCH_INPUT_SELECTOR: &str = ".topNav .searchInput .ft-input";
pub const PASTE_AND_SEARCH_LABEL_KEY: &str = "Context Menu.Paste and Search";
pub const PASTE_AND_SEARCH_ICON: &str = "magnifying-glass";
pub const PASTE_AND_SEARCH_EVENT: &str = "opentubex:paste-and-search";
pub const CLIPBOARD_UNAVAILABLE_LABEL_KEY: &str = "Color Picker.Clipboard Unavailable";

/// Where to insert Paste and Search in the search field's menu.
///
/// Upstream supports it only on Electron and only for the top
/// navigation search input, so Electron passes `supported: true` and
/// web and Capacitor pass `false` unless a custom web menu is added
/// deliberately. The item follows Paste; if Paste is absent,
/// upstream's `splice(findIndex(...) + 1, ...)` puts it first.
pub fn paste_and_search_insertion_index(
    supported: bool,
    target_is_search_input: bool,
    label_keys: &[Option<&str>],
) -> Option<usize> {
    if !supported || !target_is_search_input {
        return None;
    }
    Some(
        label_keys
            .iter()
            .position(|label_key| *label_key == Some("Paste"))
            .map_or(0, |paste_index| paste_index + 1),
    )
}

fn is_javascript_trim(character: char) -> bool {
    matches!(
        character,
        '\t' | '\u{000b}' | '\u{000c}' | ' ' | '\u{00a0}' | '\u{1680}' | '\u{2000}'
            ..='\u{200a}'
                | '\u{2028}'
                | '\u{2029}'
                | '\u{202f}'
                | '\u{205f}'
                | '\u{3000}'
                | '\u{feff}'
    )
}

/// Clipboard text as pasting it into the one-line search field leaves
/// it: each run of CR/LF characters becomes one space, then JavaScript
/// `trim()` removes the ends. Other internal whitespace is preserved.
pub fn normalize_paste_and_search_text(text: &str) -> String {
    let mut normalized = String::with_capacity(text.len());
    let mut characters = text.chars().peekable();
    while let Some(character) = characters.next() {
        if matches!(character, '\r' | '\n') {
            while matches!(characters.peek(), Some('\r' | '\n')) {
                characters.next();
            }
            normalized.push(' ');
        } else {
            normalized.push(character);
        }
    }
    normalized.trim_matches(is_javascript_trim).to_string()
}

/// What reading the clipboard produced. The caller logs the underlying
/// error itself; the decision only needs to know that it failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClipboardRead<'a> {
    Text(&'a str),
    Unavailable,
}

/// The first Paste and Search decision, before any links resolve.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PasteAndSearchDecision {
    /// Leave the field exactly as it is. A clipboard failure carries
    /// the announcement the caller must show; empty clipboard text is
    /// silent, as upstream.
    KeepQuery {
        query: String,
        announcement_label_key: Option<&'static str>,
    },
    /// Focus the search field, select its current text, clear any
    /// selected suggestion, and insert this query in its place.
    /// Clearing the suggestion matters when it has the same text, or
    /// the input change may not be emitted. When `check_link_batch`
    /// is set, resolve pasted links before deciding to submit.
    ReplaceQuery {
        query: String,
        check_link_batch: bool,
    },
}

pub fn paste_and_search_decision(
    current_query: &str,
    clipboard: ClipboardRead<'_>,
    may_contain_link_batch: bool,
) -> PasteAndSearchDecision {
    let text = match clipboard {
        ClipboardRead::Text(text) => text,
        ClipboardRead::Unavailable => {
            return PasteAndSearchDecision::KeepQuery {
                query: current_query.to_string(),
                announcement_label_key: Some(CLIPBOARD_UNAVAILABLE_LABEL_KEY),
            };
        }
    };
    let query = normalize_paste_and_search_text(text);
    if query.is_empty() {
        return PasteAndSearchDecision::KeepQuery {
            query: current_query.to_string(),
            announcement_label_key: None,
        };
    }
    PasteAndSearchDecision::ReplaceQuery {
        query,
        check_link_batch: may_contain_link_batch,
    }
}

/// Whether the replaced query is submitted once link resolution ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PasteAndSearchSubmitDecision<'a> {
    /// Several links: show their batch actions below the field and do
    /// not submit.
    ShowLinkBatch,
    /// Keep the replaced text without submitting: link resolution
    /// failed, or the viewer edited the text or switched tabs while
    /// it resolved.
    KeepReplacedQuery,
    Submit(&'a str),
}

/// `resolved_link_count` is `None` when resolving pasted links failed.
/// Callers whose text cannot contain a link batch pass `Some(0)`.
pub fn paste_and_search_after_link_check<'a, T: PartialEq>(
    query: &'a str,
    resolved_link_count: Option<usize>,
    current_query: &str,
    source_tab: &T,
    presented_tab: &T,
) -> PasteAndSearchSubmitDecision<'a> {
    match resolved_link_count {
        Some(count) if count >= 2 => PasteAndSearchSubmitDecision::ShowLinkBatch,
        Some(_) if current_query == query && presented_tab == source_tab => {
            PasteAndSearchSubmitDecision::Submit(query)
        }
        _ => PasteAndSearchSubmitDecision::KeepReplacedQuery,
    }
}

/// In the phone layout, the first press outside the focused search is
/// swallowed so it closes the search without reaching the page below.
/// The search field's own context menu is not outside it, so choosing
/// Paste and Search in a narrow window still works.
pub fn swallow_phone_search_outside_press(
    phone_layout: bool,
    search_shown: bool,
    active_element_inside_search: bool,
    target_inside_search: bool,
    target_inside_context_menu: bool,
) -> bool {
    phone_layout
        && search_shown
        && active_element_inside_search
        && !target_inside_search
        && !target_inside_context_menu
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_item_follows_paste_only_where_supported_in_the_search_menu() {
        let labels = [Some("Cut"), Some("Copy"), Some("Paste"), Some("Select All")];
        assert_eq!(
            paste_and_search_insertion_index(true, true, &labels),
            Some(3)
        );
        // Upstream's splice puts it first when Paste is absent.
        assert_eq!(
            paste_and_search_insertion_index(true, true, &[Some("Copy")]),
            Some(0)
        );
        assert_eq!(paste_and_search_insertion_index(false, true, &labels), None);
        assert_eq!(paste_and_search_insertion_index(true, false, &labels), None);
    }

    #[test]
    fn line_break_runs_become_one_space_and_the_ends_are_trimmed() {
        assert_eq!(
            normalize_paste_and_search_text("  first\r\n\r\nsecond\nthird  "),
            "first second third"
        );
        assert_eq!(normalize_paste_and_search_text("\r\n \n"), "");
        // JavaScript trim removes a byte order mark and no-break space,
        // but not NEL, and internal tabs stay.
        assert_eq!(
            normalize_paste_and_search_text("\u{feff}\u{00a0}a\tb\u{00a0}"),
            "a\tb"
        );
        assert_eq!(
            normalize_paste_and_search_text("\u{0085}query\u{0085}"),
            "\u{0085}query\u{0085}"
        );
    }

    #[test]
    fn clipboard_failure_keeps_the_query_and_must_be_announced() {
        assert_eq!(
            paste_and_search_decision("old text", ClipboardRead::Unavailable, false),
            PasteAndSearchDecision::KeepQuery {
                query: "old text".to_string(),
                announcement_label_key: Some("Color Picker.Clipboard Unavailable"),
            }
        );
        assert_eq!(
            paste_and_search_decision("old text", ClipboardRead::Text(" \n "), true),
            PasteAndSearchDecision::KeepQuery {
                query: "old text".to_string(),
                announcement_label_key: None,
            }
        );
        assert_eq!(
            paste_and_search_decision("old text", ClipboardRead::Text("first\nquery"), false),
            PasteAndSearchDecision::ReplaceQuery {
                query: "first query".to_string(),
                check_link_batch: false,
            }
        );
        assert!(matches!(
            paste_and_search_decision("old text", ClipboardRead::Text("a b"), true),
            PasteAndSearchDecision::ReplaceQuery {
                check_link_batch: true,
                ..
            }
        ));
    }

    #[test]
    fn several_links_offer_batch_actions_instead_of_submitting() {
        let links = "https://youtu.be/jNQXAC9IVRw https://youtu.be/aaaaaaaaaaa";
        assert_eq!(
            paste_and_search_after_link_check(links, Some(2), links, &1, &1),
            PasteAndSearchSubmitDecision::ShowLinkBatch
        );
        assert_eq!(
            paste_and_search_after_link_check("query", Some(1), "query", &1, &1),
            PasteAndSearchSubmitDecision::Submit("query")
        );
        assert_eq!(
            paste_and_search_after_link_check("query", Some(0), "query", &1, &1),
            PasteAndSearchSubmitDecision::Submit("query")
        );
        // Editing, switching tabs, or a failed resolution while links
        // resolve keeps the replaced text and submits nothing.
        for (count, current, presented) in [
            (Some(1), "edited", 1),
            (Some(1), "query", 2),
            (None, "query", 1),
        ] {
            assert_eq!(
                paste_and_search_after_link_check("query", count, current, &1, &presented),
                PasteAndSearchSubmitDecision::KeepReplacedQuery
            );
        }
    }

    #[test]
    fn the_context_menu_is_not_an_outside_press_in_narrow_windows() {
        assert!(swallow_phone_search_outside_press(
            true, true, true, false, false
        ));
        assert!(!swallow_phone_search_outside_press(
            true, true, true, false, true
        ));
        assert!(!swallow_phone_search_outside_press(
            true, true, true, true, false
        ));
        assert!(!swallow_phone_search_outside_press(
            false, true, true, false, false
        ));
        assert!(!swallow_phone_search_outside_press(
            true, false, true, false, false
        ));
        assert!(!swallow_phone_search_outside_press(
            true, true, false, false, false
        ));
    }
}

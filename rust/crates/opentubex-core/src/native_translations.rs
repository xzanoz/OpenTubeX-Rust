//! Native-string translation lookup, ported from
//! `_scripts/i18n/nativeTranslations.mjs`.
//!
//! Native strings outside the renderer (permission prompts, home screen
//! widgets) reuse the human translations, falling back to the AI overlays.
//! The caller reads `static/locales/activeLocales.json` and the locale
//! YAML files (a missing AI overlay counts as empty; any other read error
//! is the caller's to raise) and converts each document to a
//! [`TranslationNode`] tree, mapping falsy scalars (null, false, 0) to
//! [`TranslationNode::Falsy`] and other non-text values to
//! [`TranslationNode::Other`].

/// One node of a parsed locale document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TranslationNode {
    Text(String),
    Table(Vec<(String, TranslationNode)>),
    /// A truthy non-text value, such as a number or a list. The JavaScript
    /// returns it as the message unchanged.
    Other,
    /// A falsy non-text value: null, false, or 0.
    Falsy,
}

impl TranslationNode {
    fn is_truthy(&self) -> bool {
        match self {
            TranslationNode::Text(text) => !text.is_empty(),
            // Even an empty object is truthy in JavaScript.
            TranslationNode::Table(_) | TranslationNode::Other => true,
            TranslationNode::Falsy => false,
        }
    }
}

/// Walks `path` through `root`, as
/// `path.reduce((value, key) => value?.[key], root)` does: a missing key
/// or a non-table node along the way yields `None`. (Indexing a string or
/// list by a property name, such as `length`, has no counterpart here.)
pub fn lookup_translation<'a>(
    root: &'a TranslationNode,
    path: &[&str],
) -> Option<&'a TranslationNode> {
    let mut node = root;
    for key in path {
        match node {
            TranslationNode::Table(entries) => {
                node = &entries.iter().find(|(name, _)| name == key)?.1;
            }
            _ => return None,
        }
    }
    Some(node)
}

/// The message at `path`: the human translation when truthy, else the AI
/// overlay's, else an error naming the path and locale, as the JavaScript
/// throws.
pub fn translate<'a>(
    human: &'a TranslationNode,
    ai: &'a TranslationNode,
    locale: &str,
    path: &[&str],
) -> Result<&'a TranslationNode, String> {
    for root in [human, ai] {
        if let Some(message) = lookup_translation(root, path) {
            if message.is_truthy() {
                return Ok(message);
            }
        }
    }
    Err(format!(
        "Missing {} translation: {locale}",
        path.join(" > ")
    ))
}

/// Android resource names mapped to their keys under "Home Widgets".
pub const HOME_WIDGET_STRINGS: [(&str, &str); 20] = [
    ("widget_continue_watching_name", "Continue Watching"),
    (
        "widget_continue_watching_description",
        "Continue Watching Description",
    ),
    ("widget_continue_watching_empty", "Continue Watching Empty"),
    ("widget_quick_access_name", "Quick Access"),
    (
        "widget_quick_access_description",
        "Quick Access Description",
    ),
    ("widget_quick_access_choose", "Choose Pages"),
    ("widget_quick_access_pages", "Pages"),
    ("widget_search", "Search"),
    ("widget_subscriptions", "Subscriptions"),
    ("widget_watch_later", "Watch Later"),
    ("widget_history", "History"),
    ("widget_playlists", "Playlists"),
    ("widget_downloads", "Downloads"),
    ("widget_watch_time_name", "Watch Time"),
    ("widget_watch_time_description", "Watch Time Description"),
    ("widget_today", "Today"),
    ("widget_last_7_days", "Last 7 Days"),
    ("widget_recent_downloads_name", "Recent Downloads"),
    (
        "widget_recent_downloads_description",
        "Recent Downloads Description",
    ),
    ("widget_recent_downloads_empty", "Recent Downloads Empty"),
];

/// Android resource names mapped to their keys under "Share Menu". The iOS
/// share extension uses all of them.
pub const SHARE_MENU_STRINGS: [(&str, &str); 5] = [
    ("share_save_to_favorites", "Save to Favorites"),
    ("share_save_to_watch_later", "Save to Watch Later"),
    ("share_save_to_playlist", "Save to Playlist"),
    ("share_add_to_queue", "Add to Queue"),
    ("share_download", "Download"),
];

/// Keys under "Share Menu" that the iOS share extension shows. It uses the
/// en-US messages as its keys, like the widgets.
pub const SHARE_EXTENSION_STRINGS: [&str; 9] = [
    "Save to Favorites",
    "Save to Playlist",
    "Save to Named Playlist",
    "Add to Queue",
    "Download",
    "Open",
    "Cancel",
    "No Link",
    "Queued",
];

/// Android resource names mapped to their keys under "App Lock".
pub const APP_LOCK_STRINGS: [(&str, &str); 3] = [
    ("app_lock_locked", "Locked"),
    ("app_lock_unlock", "Unlock"),
    ("app_lock_prompt_title", "Prompt Title"),
];

/// Android resource names mapped to top-level keys. The outdated WebView
/// warning appears before the renderer starts, see `OutdatedWebView.java`.
pub const OUTDATED_WEBVIEW_STRINGS: [(&str, &str); 3] = [
    ("outdated_webview_message", "Outdated WebView"),
    ("outdated_webview_update", "Update WebView"),
    ("outdated_webview_dismiss", "Dismiss"),
];

#[cfg(test)]
mod tests {
    use super::*;

    fn table(entries: Vec<(&str, TranslationNode)>) -> TranslationNode {
        TranslationNode::Table(
            entries
                .into_iter()
                .map(|(name, node)| (name.to_owned(), node))
                .collect(),
        )
    }

    fn text(value: &str) -> TranslationNode {
        TranslationNode::Text(value.to_owned())
    }

    #[test]
    fn human_translation_wins_over_the_ai_overlay() {
        let human = table(vec![(
            "Home Widgets",
            table(vec![("Search", text("Suche"))]),
        )]);
        let ai = table(vec![("Home Widgets", table(vec![("Search", text("AI"))]))]);
        assert_eq!(
            translate(&human, &ai, "de", &["Home Widgets", "Search"]),
            Ok(&text("Suche"))
        );
    }

    #[test]
    fn missing_or_empty_human_falls_back_to_ai() {
        let human = table(vec![("Home Widgets", table(vec![("Search", text(""))]))]);
        let ai = table(vec![("Home Widgets", table(vec![("Search", text("AI"))]))]);
        assert_eq!(
            translate(&human, &ai, "de", &["Home Widgets", "Search"]),
            Ok(&text("AI"))
        );
        assert_eq!(
            translate(&table(vec![]), &ai, "de", &["Home Widgets", "Search"]),
            Ok(&text("AI"))
        );
    }

    #[test]
    fn falsy_human_falls_back_and_truthy_non_text_is_returned() {
        let human = table(vec![("Count", TranslationNode::Falsy)]);
        let ai = table(vec![("Count", TranslationNode::Other)]);
        assert_eq!(
            translate(&human, &ai, "de", &["Count"]),
            Ok(&TranslationNode::Other)
        );
        assert_eq!(
            translate(&ai, &human, "de", &["Count"]),
            Ok(&TranslationNode::Other)
        );
    }

    #[test]
    fn missing_everywhere_errors_with_path_and_locale() {
        let empty = table(vec![]);
        assert_eq!(
            translate(&empty, &empty, "de", &["Home Widgets", "Search"]),
            Err("Missing Home Widgets > Search translation: de".to_owned())
        );
    }

    #[test]
    fn walking_through_a_non_table_misses() {
        let human = table(vec![("Search", text("Suche"))]);
        assert_eq!(lookup_translation(&human, &["Search", "deeper"]), None);
        assert_eq!(lookup_translation(&human, &["Nope"]), None);
        assert_eq!(lookup_translation(&human, &[]), Some(&human));
    }

    #[test]
    fn string_tables_cover_their_surfaces() {
        assert_eq!(HOME_WIDGET_STRINGS.len(), 20);
        assert!(HOME_WIDGET_STRINGS.contains(&("widget_search", "Search")));
        assert!(SHARE_MENU_STRINGS.contains(&("share_download", "Download")));
        assert!(SHARE_EXTENSION_STRINGS.contains(&"No Link"));
        assert!(APP_LOCK_STRINGS.contains(&("app_lock_unlock", "Unlock")));
        assert!(
            OUTDATED_WEBVIEW_STRINGS.contains(&("outdated_webview_message", "Outdated WebView"))
        );
    }
}

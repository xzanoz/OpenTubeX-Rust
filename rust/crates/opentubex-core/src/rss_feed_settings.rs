//! Pure decisions of `src/renderer/components/Settings/Subscriptions/RssFeedSettings.vue`.
//!
//! Caller boundary: Vue reactivity, i18n, store dispatch, feed fetching,
//! file pickers, OPML parsing/building, drag/focus handling and toasts stay
//! with the caller. It hands in urls, titles and timestamps.

pub const RSSHUB_NAME: &str = "RSSHub";
pub const RSSHUB_URL: &str = "https://github.com/DIYgod/RSSHub";
pub const SORT_BY_VALUES: [&str; 5] = [
    "custom",
    "name_ascending",
    "name_descending",
    "last_upload_descending",
    "last_upload_ascending",
];
pub const INITIALLY_VISIBLE_ROWS: usize = 20;
pub const OPML_DIRECTORY_ID: &str = "rss-feeds-opml";
pub const PHONE_CONTROLS_MAX_WIDTH_PX: u32 = 680;

/// Untitled feeds show their address.
pub fn feed_name<'a>(title: Option<&'a str>, url: &'a str) -> &'a str {
    title.filter(|title| !title.is_empty()).unwrap_or(url)
}
/// Unknown stored sort falls back to custom order.
pub fn sort_by(value: &str) -> &str {
    if SORT_BY_VALUES.contains(&value) {
        value
    } else {
        "custom"
    }
}
/// A search stays removable however few feeds it leaves.
pub fn show_list_controls(feed_count: usize, query: &str) -> bool {
    feed_count > 1 || !query.is_empty()
}
/// Disabling RSS feeds closes the manager.
pub fn manager_open_after_toggle(enabled: bool, was_open: bool) -> bool {
    enabled && was_open
}
/// Last-upload compare: feeds without items come last either way, then
/// name order (caller supplies the collator result as `name_order`).
/// `direction` is -1 descending, 1 ascending.
pub fn compare_last_upload(
    first: Option<i64>,
    second: Option<i64>,
    direction: i64,
    name_order: i64,
) -> i64 {
    match (first, second) {
        (None, None) => name_order,
        (None, Some(_)) => 1,
        (Some(_), None) => -1,
        (Some(a), Some(b)) => {
            let by_time = (a - b) * direction;
            if by_time != 0 {
                by_time
            } else {
                name_order
            }
        }
    }
}
pub fn last_upload_direction(sort: &str) -> i64 {
    if sort == "last_upload_descending" {
        -1
    } else {
        1
    }
}
/// Only shown feeds can be selected, so search narrows Remove.
pub fn selected_shown<'a>(shown_urls: &[&'a str], selected: &[&str]) -> Vec<&'a str> {
    shown_urls
        .iter()
        .copied()
        .filter(|url| selected.contains(url))
        .collect()
}
pub fn all_selected(shown_count: usize, selected_shown_count: usize) -> bool {
    shown_count > 0 && selected_shown_count == shown_count
}
/// Selection after toggling `changed` on/off, order preserved, no dupes.
pub fn with_selection<'a>(selected: &[&'a str], changed: &[&'a str], on: bool) -> Vec<&'a str> {
    if on {
        let mut out = selected.to_vec();
        for url in changed {
            if !out.contains(url) {
                out.push(url);
            }
        }
        out
    } else {
        selected
            .iter()
            .copied()
            .filter(|url| !changed.contains(url))
            .collect()
    }
}
/// Removed feeds leave the selection, whoever removed them.
pub fn prune_selection<'a>(selected: &[&'a str], current_urls: &[&str]) -> Vec<&'a str> {
    selected
        .iter()
        .copied()
        .filter(|url| current_urls.contains(url))
        .collect()
}
/// Focus target after removal: next surviving shown feed after the
/// focused one, else the last surviving one before it.
pub fn next_focus_url<'a>(
    shown_urls: &[&'a str],
    removed: &[&str],
    focused: &str,
) -> Option<&'a str> {
    if !removed.contains(&focused) {
        return None;
    }
    let index = shown_urls.iter().position(|url| *url == focused)?;
    shown_urls[index..]
        .iter()
        .copied()
        .find(|url| !removed.contains(url))
        .or_else(|| {
            shown_urls[..index]
                .iter()
                .rev()
                .copied()
                .find(|url| !removed.contains(url))
        })
}
/// Bells only where the app shows notifications.
pub fn show_bells(is_electron: bool, is_capacitor: bool, notification_mode: &str) -> bool {
    (is_electron || is_capacitor) && notification_mode != "off"
}
/// Reorder needs custom order, no search, and more than one feed.
pub fn can_reorder(sort: &str, normalized_query: &str, feed_count: usize) -> bool {
    sort == "custom" && normalized_query.is_empty() && feed_count > 1
}
/// Keyboard move target; modified keys and unknown keys do nothing
/// (caller checks modifiers, passes `None` key then).
pub fn keyboard_target(key: Option<&str>, index: usize, last_index: usize) -> Option<usize> {
    match key? {
        "ArrowUp" => index.checked_sub(1),
        "ArrowDown" => Some(index + 1),
        "Home" => Some(0),
        "End" => Some(last_index),
        _ => None,
    }
}
/// A keyboard move applies only in range and actually moving.
pub fn keyboard_move_applies(index: Option<usize>, target: Option<usize>, len: usize) -> bool {
    match (index, target) {
        (Some(index), Some(target)) => target != index && target < len,
        _ => false,
    }
}
/// OPML import outcome messages, in order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImportMessage {
    Imported,
    AllAlreadyFollowed,
    YouTubeChannelsSkipped,
    InvalidFile,
}
pub fn import_messages(
    added: usize,
    imported: usize,
    youtube_channels: usize,
) -> Vec<ImportMessage> {
    if imported == 0 && youtube_channels == 0 {
        return vec![ImportMessage::InvalidFile];
    }
    let mut out = Vec::new();
    if added > 0 {
        out.push(ImportMessage::Imported);
    }
    if added == 0 && imported > 0 {
        out.push(ImportMessage::AllAlreadyFollowed);
    }
    if youtube_channels > 0 {
        out.push(ImportMessage::YouTubeChannelsSkipped);
    }
    out
}
/// Import toast icon/urgency: check only when something was added;
/// skipped YouTube channels make it important.
pub fn import_toast_icon(added: usize) -> &'static str {
    if added > 0 {
        "check"
    } else {
        "circle-exclamation"
    }
}
pub fn import_toast_important(youtube_channels: usize) -> bool {
    youtube_channels > 0
}
/// New imported feeds not already followed, deduped within the import.
pub fn new_imported<'a>(followed_urls: &[&str], imported_urls: &[&'a str]) -> Vec<&'a str> {
    let mut seen: Vec<&str> = followed_urls.to_vec();
    let mut out = Vec::new();
    for url in imported_urls {
        if !seen.contains(url) {
            seen.push(url);
            out.push(*url);
        }
    }
    out
}
/// Export file name for a date string from the caller.
pub fn export_file_name(date: &str) -> String {
    format!("rss-feeds-{date}.opml")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn basics() {
        assert_eq!(feed_name(Some(""), "https://x"), "https://x");
        assert_eq!(sort_by("bogus"), "custom");
        assert!(show_list_controls(1, "q") && !show_list_controls(1, ""));
        assert!(!manager_open_after_toggle(false, true));
        assert!(show_bells(true, false, "all") && !show_bells(false, false, "all"));
        assert!(can_reorder("custom", "", 2) && !can_reorder("custom", "q", 2));
    }
    #[test]
    fn sorting_and_selection() {
        assert_eq!(compare_last_upload(None, Some(5), -1, 0), 1);
        assert_eq!(compare_last_upload(Some(5), None, 1, 0), -1);
        assert_eq!(compare_last_upload(Some(10), Some(5), -1, 0), -5);
        assert_eq!(compare_last_upload(Some(5), Some(5), 1, 3), 3);
        assert_eq!(selected_shown(&["a", "b"], &["b", "gone"]), vec!["b"]);
        assert!(all_selected(2, 2) && !all_selected(0, 0));
        assert_eq!(with_selection(&["a"], &["a", "b"], true), vec!["a", "b"]);
        assert_eq!(with_selection(&["a", "b"], &["a"], false), vec!["b"]);
        assert_eq!(prune_selection(&["a", "b"], &["b"]), vec!["b"]);
        assert_eq!(next_focus_url(&["a", "b", "c"], &["b"], "b"), Some("c"));
        assert_eq!(next_focus_url(&["a", "b"], &["b"], "b"), Some("a"));
        assert_eq!(next_focus_url(&["a", "b"], &["a"], "b"), None);
    }
    #[test]
    fn keyboard_and_import() {
        assert_eq!(keyboard_target(Some("ArrowUp"), 0, 4), None);
        assert_eq!(keyboard_target(Some("End"), 0, 4), Some(4));
        assert!(keyboard_move_applies(Some(1), Some(2), 3));
        assert!(!keyboard_move_applies(Some(2), Some(3), 3));
        assert_eq!(import_messages(0, 0, 0), vec![ImportMessage::InvalidFile]);
        assert_eq!(
            import_messages(0, 2, 1),
            vec![
                ImportMessage::AllAlreadyFollowed,
                ImportMessage::YouTubeChannelsSkipped
            ]
        );
        assert_eq!(new_imported(&["a"], &["a", "b", "b", "c"]), vec!["b", "c"]);
        assert_eq!(export_file_name("2026-12-23"), "rss-feeds-2026-12-23.opml");
    }
}

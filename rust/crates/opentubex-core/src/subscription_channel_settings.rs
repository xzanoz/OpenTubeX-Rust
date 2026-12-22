//! Pure rules of
//! `src/renderer/components/Settings/Subscriptions/SubscriptionChannelSettings.vue`:
//! channel ordering, selection set operations, toolbar states,
//! empty states, and per-row preference visibility.
//!
//! Caller boundary: Vue rendering, i18n, the store, local search,
//! pagination/scroll clamping, and the shared
//! `useSubscriptionChannelSettings` composable stay with the
//! caller.

use std::collections::HashSet;

/// Editors mount in batches so large lists open quickly.
pub const CHANNELS_PER_PAGE: usize = 24;
/// Search matches name and handle, with id as identifier.
pub const SEARCH_FIELDS: [&str; 2] = ["name", "handle"];
pub const SEARCH_IDENTIFIER_FIELDS: [&str; 1] = ["id"];
/// Synced-setting indicator key, shown on the button and in the
/// subpage breadcrumb.
pub const SYNC_KEY: &str = "subscriptionChannelSettings";

/// Display name falls back to the channel id.
pub fn display_name<'a>(name: &'a str, id: &'a str) -> &'a str {
    if name.is_empty() {
        id
    } else {
        name
    }
}

/// Channels sort by display name; the caller supplies the
/// locale collator comparison (base sensitivity).
pub fn sort_channels<T>(
    channels: &mut [T],
    name_of: impl Fn(&T) -> &str,
    id_of: impl Fn(&T) -> &str,
    compare: impl Fn(&str, &str) -> std::cmp::Ordering,
) {
    channels.sort_by(|a, b| {
        compare(
            display_name(name_of(a), id_of(a)),
            display_name(name_of(b), id_of(b)),
        )
    });
}

/// Toggle one channel in the selection, returning the new set
/// (the source replaces the set so Vue sees the change).
pub fn toggle_selection(selected: &HashSet<String>, channel_id: &str) -> HashSet<String> {
    let mut next = selected.clone();
    if !next.remove(channel_id) {
        next.insert(channel_id.to_string());
    }
    next
}

/// Select-all adds the visible channels to the existing selection
/// (hidden selections are kept); select-none empties it.
pub fn select_all_visible(selected: &HashSet<String>, visible_ids: &[&str]) -> HashSet<String> {
    let mut next = selected.clone();
    next.extend(visible_ids.iter().map(|id| id.to_string()));
    next
}

pub fn clear_selection() -> HashSet<String> {
    HashSet::new()
}

/// Selection is pruned to channels that still exist; the caller
/// only replaces the set when the size actually changed.
pub fn prune_selection(
    selected: &HashSet<String>,
    existing_ids: &HashSet<String>,
) -> Option<HashSet<String>> {
    let next: HashSet<String> = selected.intersection(existing_ids).cloned().collect();
    (next.len() != selected.len()).then_some(next)
}

/// Selected channels in list order (not selection order).
pub fn selected_channels<'a, T>(
    channels: &'a [T],
    selected: &HashSet<String>,
    id_of: impl Fn(&T) -> &str,
) -> Vec<&'a T> {
    channels
        .iter()
        .filter(|channel| selected.contains(id_of(channel)))
        .collect()
}

pub fn all_visible_selected(visible_ids: &[&str], selected: &HashSet<String>) -> bool {
    !visible_ids.is_empty() && visible_ids.iter().all(|id| selected.contains(*id))
}

/// Toolbar shows only with channels at all; the bulk editor only
/// with a non-empty selection. Select-all disables with nothing
/// visible or everything visible already selected; select-none
/// disables with an empty selection.
pub fn toolbar_shown(channel_count: usize) -> bool {
    channel_count > 0
}

pub fn bulk_editor_shown(selected_count: usize) -> bool {
    selected_count > 0
}

pub fn select_all_disabled(visible_count: usize, all_visible_selected: bool) -> bool {
    visible_count == 0 || all_visible_selected
}

pub fn select_none_disabled(selected_count: usize) -> bool {
    selected_count == 0
}

/// List area: empty library, no search matches, or the list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListState {
    EmptyLibrary,
    NoMatches,
    List,
}

pub fn list_state(channel_count: usize, visible_count: usize) -> ListState {
    if channel_count == 0 {
        ListState::EmptyLibrary
    } else if visible_count == 0 {
        ListState::NoMatches
    } else {
        ListState::List
    }
}

/// Thumbnail image shows when present, else the placeholder icon.
pub fn thumbnail_shown(thumbnail: &str) -> bool {
    !thumbnail.is_empty()
}

/// Optional preference groups pass `null` (hidden) unless their
/// feature is available: upload notifications, members-only
/// (restricted playback configured), removed-video tracking.
pub fn optional_group_shown(available: bool) -> bool {
    available
}

/// Refresh-errors-hidden flag is the inverse of the stored
/// show-refresh-errors setting.
pub fn refresh_errors_hidden(show_refresh_errors: bool) -> bool {
    !show_refresh_errors
}

/// Aria ids: selection summary and per-channel group labels.
pub fn selection_summary_id(id: &str) -> String {
    format!("{id}-selection-summary")
}

pub fn channel_label_id(id: &str, index: usize) -> String {
    format!("{id}-channel-{index}")
}

/// Opening the manager resets pagination to the first page.
pub fn resets_page_on_open(opening: bool) -> bool {
    opening
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(ids: &[&str]) -> HashSet<String> {
        ids.iter().map(|id| id.to_string()).collect()
    }

    #[test]
    fn ordering_and_names() {
        assert_eq!(display_name("", "UC1"), "UC1");
        assert_eq!(display_name("Name", "UC1"), "Name");
        let mut channels = vec![("beta", "2"), ("", "alpha"), ("Alpha", "3")];
        sort_channels(
            &mut channels,
            |c| c.0,
            |c| c.1,
            |a, b| a.to_lowercase().cmp(&b.to_lowercase()),
        );
        let ids: Vec<&str> = channels.iter().map(|c| c.1).collect();
        assert_eq!(ids, vec!["alpha", "3", "2"]);
    }

    #[test]
    fn selection_operations() {
        let selected = set(&["a"]);
        assert_eq!(toggle_selection(&selected, "b"), set(&["a", "b"]));
        assert_eq!(toggle_selection(&selected, "a"), set(&[]));
        assert_eq!(
            select_all_visible(&selected, &["b", "c"]),
            set(&["a", "b", "c"])
        );
        assert!(clear_selection().is_empty());
        assert_eq!(
            prune_selection(&set(&["a", "gone"]), &set(&["a", "b"])),
            Some(set(&["a"]))
        );
        assert_eq!(prune_selection(&selected, &set(&["a"])), None);
        let channels = vec!["a", "b", "c"];
        assert_eq!(
            selected_channels(&channels, &set(&["c", "a"]), |c| c),
            vec![&"a", &"c"]
        );
        assert!(all_visible_selected(&["a", "b"], &set(&["a", "b", "c"])));
        assert!(!all_visible_selected(&[], &set(&[])));
        assert!(!all_visible_selected(&["a", "b"], &set(&["a"])));
    }

    #[test]
    fn toolbar_and_list_states() {
        assert!(toolbar_shown(1));
        assert!(!toolbar_shown(0));
        assert!(bulk_editor_shown(2));
        assert!(select_all_disabled(0, false));
        assert!(select_all_disabled(3, true));
        assert!(!select_all_disabled(3, false));
        assert!(select_none_disabled(0));
        assert_eq!(list_state(0, 0), ListState::EmptyLibrary);
        assert_eq!(list_state(5, 0), ListState::NoMatches);
        assert_eq!(list_state(5, 2), ListState::List);
        assert!(thumbnail_shown("https://example.com/t.jpg"));
        assert!(!thumbnail_shown(""));
        assert!(refresh_errors_hidden(false));
        assert!(!refresh_errors_hidden(true));
        assert_eq!(selection_summary_id(":r0:"), ":r0:-selection-summary");
        assert_eq!(channel_label_id(":r0:", 4), ":r0:-channel-4");
        assert_eq!(std::hint::black_box(CHANNELS_PER_PAGE), 24);
        assert_eq!(SYNC_KEY, "subscriptionChannelSettings");
    }
}

//! Subscriptions RSS feeds panel rules, ported from
//! `src/renderer/components/SubscriptionsFeeds/SubscriptionsFeeds.vue`.
//!
//! Caller boundary: Vue rendering, the feed store and refresh,
//! session storage, filtering, and focus handling stay with the
//! caller. This module owns paging, banner, and empty-state
//! decisions. Preserved quirks: each tab keeps its own shown count
//! in session storage, the error banner already explains an empty
//! list when every shown feed failed, and full-width list type
//! still renders as grid cards.

/// Items shown per page.
pub const PAGE_SIZE: usize = 100;
/// Close-button icon size and padding in the error banner.
pub const BANNER_CLOSE_SIZE: u32 = 16;
pub const BANNER_CLOSE_PADDING: u32 = 6;

/// Session-storage key for a tab's shown count.
pub fn data_limit_storage_key(tab_id: Option<&str>) -> String {
    match tab_id {
        Some(tab_id) => format!("Subscriptions/{tab_id}/rss/dataLimit"),
        None => "subscriptionLimit/rss".to_string(),
    }
}

/// Starting shown count from a stored value: only a positive
/// parsed integer wins over one page. The caller parses with
/// `parseInt(..., 10)`, so trailing junk is already dropped.
pub fn initial_data_limit(stored: Option<i64>) -> usize {
    match stored {
        Some(value) if value > 0 => value as usize,
        _ => PAGE_SIZE,
    }
}

/// Items actually shown: capped at the data limit.
pub fn shown_count(item_count: usize, data_limit: usize) -> usize {
    item_count.min(data_limit)
}

/// Whether the load-more wrapper shows.
pub fn load_more_visible(item_count: usize, data_limit: usize) -> bool {
    item_count > data_limit
}

/// Data limit after loading another page.
pub fn load_more_limit(data_limit: usize) -> usize {
    data_limit + PAGE_SIZE
}

/// Whether the active filter is the all-feeds filter.
pub fn is_all_filter(active_filter: &str) -> bool {
    active_filter == "all"
}

/// Whether the feeds the filter shows all failed, so the banner
/// explains the empty list. `error_count` counts only errors for
/// feeds that still exist.
pub fn shown_feeds_failed(
    active_filter: &str,
    error_count: usize,
    feed_count: usize,
    active_feed_failed: bool,
) -> bool {
    if is_all_filter(active_filter) {
        error_count == feed_count
    } else {
        active_feed_failed
    }
}

/// Loading while refreshing or while the cache still loads, so
/// feeds the cache lacks do not flash empty first.
pub fn is_loading(refreshing: bool, cache_loading: bool) -> bool {
    refreshing || cache_loading
}

/// Error banner visibility.
pub fn banner_shown(loading: bool, error_count: usize, dismissed: bool) -> bool {
    !loading && error_count > 0 && !dismissed
}

/// What the panel body shows above the grid.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PanelState {
    /// No feeds at all: manage-feeds prompt.
    NoFeeds,
    /// Loading with nothing yet: skeleton grid.
    Skeleton,
    /// Loaded but empty: empty message.
    Empty,
    /// The grid (possibly still loading more).
    Grid,
}

pub fn panel_state(
    feed_count: usize,
    loading: bool,
    item_count: usize,
    shown_failed: bool,
    dismissed: bool,
) -> PanelState {
    if feed_count == 0 {
        PanelState::NoFeeds
    } else if loading && item_count == 0 {
        PanelState::Skeleton
    } else if !loading && item_count == 0 && (!shown_failed || dismissed) {
        PanelState::Empty
    } else {
        PanelState::Grid
    }
}

/// Empty-message i18n key for the active filter.
pub fn empty_message_key(active_filter: &str) -> &'static str {
    if is_all_filter(active_filter) {
        "Subscriptions.RSS Feeds.Empty Items"
    } else {
        "Subscriptions.RSS Feeds.Empty Feed Items"
    }
}

/// Layout name: only the list type is a list; full width is a
/// single-column grid of cards.
pub fn layout(list_type: &str) -> &'static str {
    if list_type == "list" {
        "list"
    } else {
        "grid"
    }
}

/// Whether the grid renders as a grid for a layout.
pub fn grid_is_grid(layout: &str) -> bool {
    layout == "grid"
}

/// Refresh shortcut availability.
pub fn refresh_shortcut_enabled(feed_count: usize, loading: bool) -> bool {
    feed_count > 0 && !loading
}

/// Whether any shown item is new, for mark-all-as-seen.
pub fn has_new_content(new_item_count: usize) -> bool {
    new_item_count > 0
}

/// Whether hiding the banner must return focus to the panel: it
/// hid while focus was inside it.
pub fn restore_focus_on_banner_hide(shown: bool, focus_inside_banner: bool) -> bool {
    !shown && focus_inside_banner
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paging_rules() {
        assert_eq!(
            data_limit_storage_key(Some("t1")),
            "Subscriptions/t1/rss/dataLimit"
        );
        assert_eq!(data_limit_storage_key(None), "subscriptionLimit/rss");
        assert_eq!(initial_data_limit(Some(250)), 250);
        assert_eq!(initial_data_limit(Some(0)), PAGE_SIZE);
        assert_eq!(initial_data_limit(None), PAGE_SIZE);
        assert_eq!(shown_count(250, 100), 100);
        assert_eq!(shown_count(50, 100), 50);
        assert!(load_more_visible(101, 100));
        assert!(!load_more_visible(100, 100));
        assert_eq!(load_more_limit(100), 200);
    }

    #[test]
    fn failure_and_banner_rules() {
        assert!(is_all_filter("all"));
        assert!(shown_feeds_failed("all", 3, 3, false));
        assert!(!shown_feeds_failed("all", 2, 3, false));
        assert!(shown_feeds_failed("https://feed", 1, 3, true));
        assert!(is_loading(true, false));
        assert!(is_loading(false, true));
        assert!(!is_loading(false, false));
        assert!(banner_shown(false, 1, false));
        assert!(!banner_shown(true, 1, false));
        assert!(!banner_shown(false, 0, false));
        assert!(!banner_shown(false, 1, true));
        assert!(restore_focus_on_banner_hide(false, true));
        assert!(!restore_focus_on_banner_hide(true, true));
    }

    #[test]
    fn panel_states() {
        assert_eq!(panel_state(0, false, 0, false, false), PanelState::NoFeeds);
        assert_eq!(panel_state(2, true, 0, false, false), PanelState::Skeleton);
        assert_eq!(panel_state(2, false, 0, false, false), PanelState::Empty);
        assert_eq!(panel_state(2, false, 0, true, false), PanelState::Grid);
        assert_eq!(panel_state(2, false, 0, true, true), PanelState::Empty);
        assert_eq!(panel_state(2, false, 5, false, false), PanelState::Grid);
        assert_eq!(
            empty_message_key("all"),
            "Subscriptions.RSS Feeds.Empty Items"
        );
        assert_eq!(
            empty_message_key("https://feed"),
            "Subscriptions.RSS Feeds.Empty Feed Items"
        );
    }

    #[test]
    fn layout_and_misc() {
        assert_eq!(layout("list"), "list");
        assert_eq!(layout("grid"), "grid");
        assert_eq!(layout("fullWidth"), "grid");
        assert!(grid_is_grid("grid"));
        assert!(!grid_is_grid("list"));
        assert!(refresh_shortcut_enabled(1, false));
        assert!(!refresh_shortcut_enabled(0, false));
        assert!(!refresh_shortcut_enabled(1, true));
        assert!(has_new_content(1));
        assert!(!has_new_content(0));
        assert_eq!((BANNER_CLOSE_SIZE, BANNER_CLOSE_PADDING), (16, 6));
    }
}

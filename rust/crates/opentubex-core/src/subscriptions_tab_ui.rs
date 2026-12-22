//! Pure feed-display rules of
//! `src/renderer/components/SubscriptionsTabUi/SubscriptionsTabUi.vue`.
//!
//! Caller boundary: Vue props/reactivity, the store, session storage,
//! entry filtering helpers, and rendering stay with the caller. This
//! module only decides keys, limits, visibility, and empty states from
//! values the caller already read.

pub const DEFAULT_INITIAL_DATA_LIMIT: i64 = 100;
pub const REFRESH_EVENT: &str = "refresh";
pub const FOCUS_SEARCH_EVENT: &str = "opentubex:focus-search";
pub const IMPORT_SETTINGS_SECTION: &str = "data";
pub const UNGROUPED_SUBSCRIPTION_GROUP_ID: &str = "ungrouped";

/// `paginationKey`: the refresh tab wins, then the New feed, then the
/// plain subscriptions feed.
pub fn pagination_key(refresh_tab: Option<&str>, only_show_new: bool) -> &str {
    match refresh_tab {
        Some(tab) => tab,
        None if only_show_new => "new",
        None => "subscriptions",
    }
}

/// Where the page size is remembered for this tab instance. An empty
/// tab id is falsy in the source, like a missing one.
pub fn subscription_limit_storage_key(tab_id: Option<&str>, pagination_key: &str) -> String {
    match tab_id {
        Some(id) if !id.is_empty() => format!("Subscriptions/{id}/{pagination_key}/dataLimit"),
        _ => format!("subscriptionLimit/{pagination_key}"),
    }
}

/// JavaScript `parseInt` on a stored limit: leading whitespace and a
/// sign are allowed, trailing junk is ignored, and no digits at all
/// gives `NaN`, represented here as `None`.
pub fn parse_stored_limit(stored: &str) -> Option<i64> {
    let trimmed = stored.trim_start();
    let (sign, digits) = match trimmed.strip_prefix('-') {
        Some(rest) => (-1i64, rest),
        None => (1, trimmed.strip_prefix('+').unwrap_or(trimmed)),
    };
    let digit_count = digits.bytes().take_while(u8::is_ascii_digit).count();
    if digit_count == 0 {
        return None;
    }
    digits[..digit_count]
        .parse::<i64>()
        .ok()
        .map(|value| sign * value)
}

/// The starting page size: the stored limit when one was saved, even
/// an unparsable one, otherwise the prop.
pub fn initial_data_limit(stored: Option<&str>, initial: i64) -> Option<i64> {
    match stored {
        Some(value) => parse_stored_limit(value),
        None => Some(initial),
    }
}

/// How many filtered entries render. Mirrors the source comparison
/// plus `slice(0, limit)`: a `NaN` limit renders nothing and a
/// negative limit counts back from the end.
pub fn active_entry_count(filtered_len: usize, limit: Option<i64>) -> usize {
    let Some(limit) = limit else {
        return 0;
    };
    if limit < 0 {
        return filtered_len.saturating_sub(limit.unsigned_abs() as usize);
    }
    filtered_len.min(limit as usize)
}

/// Loading the next page grows the limit by one initial page.
pub fn increased_limit(current: i64, initial: i64) -> i64 {
    current + initial
}

/// The feeds whose channel errors are listed: the explicit prop, or
/// just the refresh tab, or none.
pub fn channel_error_feeds<'a>(
    error_feeds: Option<&'a [&'a str]>,
    refresh_tab: Option<&'a str>,
) -> Vec<&'a str> {
    match error_feeds {
        Some(feeds) => feeds.to_vec(),
        None => refresh_tab.into_iter().collect(),
    }
}

/// A group is selected but holds no channel for this feed.
pub fn active_group_is_empty(group_selected: bool, feed_subscription_count: usize) -> bool {
    group_selected && feed_subscription_count == 0
}

/// No group is selected and groups hide every channel from All.
pub fn all_feed_hidden_by_groups(group_selected: bool, feed_subscription_count: usize) -> bool {
    !group_selected && feed_subscription_count == 0
}

/// The spinner shows for the tab's own load, or for a tracked global
/// refresh of this tab (or of every tab when none is named).
pub fn display_is_loading(
    is_loading: bool,
    track_global_refresh: bool,
    global_refresh_in_progress: bool,
    refresh_tab: Option<&str>,
    global_refresh_tab: Option<&str>,
) -> bool {
    let relevant_global = track_global_refresh
        && global_refresh_in_progress
        && (refresh_tab.is_none() || global_refresh_tab == refresh_tab);
    is_loading || relevant_global
}

/// No channel can fill the feed, so it explains itself at once
/// instead of showing a placeholder. Other refresh sources such as
/// RSS always count as a possible source.
pub fn has_no_channels(
    has_other_refresh_sources: bool,
    refresh_tab_feed_subscription_count: Option<usize>,
    active_profile_has_subscriptions: bool,
    active_group_is_empty: bool,
    all_feed_hidden_by_groups: bool,
) -> bool {
    if has_other_refresh_sources {
        return false;
    }
    match refresh_tab_feed_subscription_count {
        Some(count) => count == 0,
        None => {
            !active_profile_has_subscriptions || active_group_is_empty || all_feed_hidden_by_groups
        }
    }
}

/// A skeleton replaces the empty state only while an empty feed
/// loads and channels exist that could fill it.
pub fn shows_loading_placeholder(
    show_loading_placeholder: bool,
    display_is_loading: bool,
    active_entry_count: usize,
    has_no_channels: bool,
) -> bool {
    show_loading_placeholder && display_is_loading && active_entry_count == 0 && !has_no_channels
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EmptyState {
    pub icon: [&'static str; 2],
    pub message_key: &'static str,
    pub description_key: Option<&'static str>,
}

/// Why the feed is empty, in the source's priority order.
#[allow(clippy::too_many_arguments)]
pub fn empty_state(
    active_profile_has_subscriptions: bool,
    active_group_is_empty: bool,
    active_group_id: Option<&str>,
    all_feed_hidden_by_groups: bool,
    only_show_new: bool,
    fetch_subscriptions_automatically: bool,
    attempted_fetch: bool,
    is_community: bool,
) -> EmptyState {
    if !active_profile_has_subscriptions {
        EmptyState {
            icon: ["fas", "users"],
            message_key: "Subscriptions.No Subscriptions",
            description_key: Some("Subscriptions.No Subscriptions Description"),
        }
    } else if active_group_is_empty {
        if active_group_id == Some(UNGROUPED_SUBSCRIPTION_GROUP_ID) {
            EmptyState {
                icon: ["fas", "check"],
                message_key: "Subscription Groups.No Ungrouped Channels",
                description_key: None,
            }
        } else {
            EmptyState {
                icon: ["fas", "layer-group"],
                message_key: "Subscription Groups.Empty Group",
                description_key: None,
            }
        }
    } else if all_feed_hidden_by_groups {
        EmptyState {
            icon: ["fas", "eye-slash"],
            message_key: "Subscription Groups.All Hidden From All",
            description_key: None,
        }
    } else if only_show_new {
        EmptyState {
            icon: ["fas", "check"],
            message_key: "Subscriptions.No New Content",
            description_key: None,
        }
    } else if !fetch_subscriptions_automatically && !attempted_fetch {
        EmptyState {
            icon: ["fas", "arrows-rotate"],
            message_key: "Subscriptions.Disabled Automatic Fetching",
            description_key: None,
        }
    } else if is_community {
        EmptyState {
            icon: ["fas", "rss"],
            message_key: "Subscriptions.Empty Posts",
            description_key: None,
        }
    } else {
        EmptyState {
            icon: ["fas", "video"],
            message_key: "Subscriptions.Empty Channels",
            description_key: None,
        }
    }
}

/// The empty state shows when entries are hidden on purpose, or when
/// nothing renders and loading cannot still fill the feed. A failed
/// cache load says nothing about the channels, so it never shows.
#[allow(clippy::too_many_arguments)]
pub fn shows_empty_state(
    subscription_cache_load_failed: bool,
    hide_entries: bool,
    active_entry_count: usize,
    has_additional_content: bool,
    show_loading_placeholder: bool,
    display_is_loading: bool,
    has_no_channels: bool,
    subscription_cache_ready: bool,
) -> bool {
    !subscription_cache_load_failed
        && (hide_entries
            || (active_entry_count == 0
                && !has_additional_content
                && if show_loading_placeholder {
                    !display_is_loading || has_no_channels
                } else {
                    subscription_cache_ready
                }))
}

/// The per-channel cap, only when "latest from channel" is on.
pub fn global_video_limit(only_show_latest_from_channel: bool, number: i64) -> Option<i64> {
    only_show_latest_from_channel.then_some(number)
}

/// Whether the preference filter (live, premieres, forbidden titles)
/// runs at all.
pub fn filters_by_preferences(
    hide_live_streams: bool,
    hide_upcoming_premieres: bool,
    forbidden_title_count: usize,
) -> bool {
    hide_live_streams || hide_upcoming_premieres || forbidden_title_count > 0
}

/// Members-only filtering and the per-channel limit apply to video
/// feeds, never to the community feed.
pub fn applies_video_feed_filters(is_community: bool) -> bool {
    !is_community
}

/// Only the New feed copies its list when seen marks changed, so its
/// filter reruns; other feeds keep the cached list.
pub fn copies_list_for_seen_marks(only_show_new: bool, subscription_entry_version: u64) -> bool {
    only_show_new && subscription_entry_version != 0
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SeenWatchedFilter {
    /// The New feed keeps only entries marked new.
    OnlyNew,
    /// Other video feeds drop watched entries when asked.
    HideWatched,
    None,
}

pub fn seen_watched_filter(
    only_show_new: bool,
    is_community: bool,
    hide_watched_subs: bool,
) -> SeenWatchedFilter {
    if only_show_new {
        SeenWatchedFilter::OnlyNew
    } else if !is_community && hide_watched_subs {
        SeenWatchedFilter::HideWatched
    } else {
        SeenWatchedFilter::None
    }
}

/// The feed holds new content when some entry is unseen and not
/// watched. Entries without an id count as unwatched; the caller
/// passes that as `watched == false`.
pub fn has_new_content(entries: impl IntoIterator<Item = (bool, bool)>) -> bool {
    entries
        .into_iter()
        .any(|(is_new, watched)| is_new && !watched)
}

/// The refresh shortcut works while idle and something can refresh.
pub fn refresh_shortcut_enabled(
    display_is_loading: bool,
    active_profile_has_subscriptions: bool,
    has_other_refresh_sources: bool,
) -> bool {
    !display_is_loading && (active_profile_has_subscriptions || has_other_refresh_sources)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_follow_refresh_tab_then_new() {
        assert_eq!(pagination_key(Some("live"), true), "live");
        assert_eq!(pagination_key(None, true), "new");
        assert_eq!(pagination_key(None, false), "subscriptions");
        assert_eq!(
            subscription_limit_storage_key(Some("tab1"), "new"),
            "Subscriptions/tab1/new/dataLimit"
        );
        assert_eq!(
            subscription_limit_storage_key(Some(""), "new"),
            "subscriptionLimit/new"
        );
        assert_eq!(
            subscription_limit_storage_key(None, "subscriptions"),
            "subscriptionLimit/subscriptions"
        );
    }

    #[test]
    fn stored_limit_parses_like_parse_int() {
        assert_eq!(parse_stored_limit(" 250"), Some(250));
        assert_eq!(parse_stored_limit("-30junk"), Some(-30));
        assert_eq!(parse_stored_limit("+7"), Some(7));
        assert_eq!(parse_stored_limit("junk"), None);
        assert_eq!(initial_data_limit(None, 100), Some(100));
        assert_eq!(initial_data_limit(Some("junk"), 100), None);
        assert_eq!(increased_limit(100, DEFAULT_INITIAL_DATA_LIMIT), 200);
    }

    #[test]
    fn active_count_mirrors_slice() {
        assert_eq!(active_entry_count(50, Some(100)), 50);
        assert_eq!(active_entry_count(150, Some(100)), 100);
        assert_eq!(active_entry_count(150, None), 0);
        assert_eq!(active_entry_count(150, Some(-30)), 120);
        assert_eq!(active_entry_count(10, Some(-30)), 0);
    }

    #[test]
    fn error_feeds_and_group_emptiness() {
        assert_eq!(
            channel_error_feeds(Some(&["videos", "live"]), Some("new")),
            vec!["videos", "live"]
        );
        assert_eq!(channel_error_feeds(None, Some("live")), vec!["live"]);
        assert!(channel_error_feeds(None, None).is_empty());
        assert!(active_group_is_empty(true, 0));
        assert!(!active_group_is_empty(false, 0));
        assert!(all_feed_hidden_by_groups(false, 0));
        assert!(!all_feed_hidden_by_groups(true, 0));
    }

    #[test]
    fn loading_tracks_only_relevant_global_refresh() {
        assert!(display_is_loading(true, false, false, None, None));
        assert!(display_is_loading(false, true, true, None, Some("live")));
        assert!(display_is_loading(
            false,
            true,
            true,
            Some("live"),
            Some("live")
        ));
        assert!(!display_is_loading(
            false,
            true,
            true,
            Some("live"),
            Some("videos")
        ));
        assert!(!display_is_loading(false, false, true, None, None));
        assert!(shows_loading_placeholder(true, true, 0, false));
        assert!(!shows_loading_placeholder(true, true, 0, true));
        assert!(!shows_loading_placeholder(true, true, 3, false));
    }

    #[test]
    fn has_no_channels_rules() {
        assert!(!has_no_channels(true, Some(0), false, true, true));
        assert!(has_no_channels(false, Some(0), true, false, false));
        assert!(!has_no_channels(false, Some(2), false, true, true));
        assert!(has_no_channels(false, None, false, false, false));
        assert!(has_no_channels(false, None, true, true, false));
        assert!(!has_no_channels(false, None, true, false, false));
    }

    #[test]
    fn empty_state_priority() {
        let no_subs = empty_state(false, true, None, true, true, false, false, true);
        assert_eq!(no_subs.message_key, "Subscriptions.No Subscriptions");
        assert!(no_subs.description_key.is_some());
        let ungrouped = empty_state(
            true,
            true,
            Some(UNGROUPED_SUBSCRIPTION_GROUP_ID),
            false,
            false,
            true,
            false,
            false,
        );
        assert_eq!(
            ungrouped.message_key,
            "Subscription Groups.No Ungrouped Channels"
        );
        let group = empty_state(true, true, Some("g1"), false, false, true, false, false);
        assert_eq!(group.icon, ["fas", "layer-group"]);
        let hidden = empty_state(true, false, None, true, true, false, false, false);
        assert_eq!(hidden.icon, ["fas", "eye-slash"]);
        let new = empty_state(true, false, None, false, true, false, false, false);
        assert_eq!(new.message_key, "Subscriptions.No New Content");
        let disabled = empty_state(true, false, None, false, false, false, false, false);
        assert_eq!(
            disabled.message_key,
            "Subscriptions.Disabled Automatic Fetching"
        );
        let attempted = empty_state(true, false, None, false, false, false, true, true);
        assert_eq!(attempted.message_key, "Subscriptions.Empty Posts");
        let plain = empty_state(true, false, None, false, false, true, false, false);
        assert_eq!(plain.message_key, "Subscriptions.Empty Channels");
    }

    #[test]
    fn shows_empty_state_rules() {
        assert!(!shows_empty_state(
            true, true, 0, false, true, false, false, true
        ));
        assert!(shows_empty_state(
            false, true, 5, true, true, true, false, false
        ));
        assert!(shows_empty_state(
            false, false, 0, false, true, false, false, false
        ));
        assert!(!shows_empty_state(
            false, false, 0, false, true, true, false, true
        ));
        assert!(shows_empty_state(
            false, false, 0, false, true, true, true, false
        ));
        assert!(!shows_empty_state(
            false, false, 0, false, false, false, false, false
        ));
        assert!(shows_empty_state(
            false, false, 0, false, false, true, false, true
        ));
        assert!(!shows_empty_state(
            false, false, 0, true, true, false, false, true
        ));
    }

    #[test]
    fn filter_selection_rules() {
        assert_eq!(global_video_limit(true, 3), Some(3));
        assert_eq!(global_video_limit(false, 3), None);
        assert!(filters_by_preferences(false, false, 1));
        assert!(!filters_by_preferences(false, false, 0));
        assert!(applies_video_feed_filters(false));
        assert!(!applies_video_feed_filters(true));
        assert!(copies_list_for_seen_marks(true, 2));
        assert!(!copies_list_for_seen_marks(true, 0));
        assert!(!copies_list_for_seen_marks(false, 2));
        assert_eq!(
            seen_watched_filter(true, true, true),
            SeenWatchedFilter::OnlyNew
        );
        assert_eq!(
            seen_watched_filter(false, false, true),
            SeenWatchedFilter::HideWatched
        );
        assert_eq!(
            seen_watched_filter(false, true, true),
            SeenWatchedFilter::None
        );
    }

    #[test]
    fn new_content_and_shortcut() {
        assert!(has_new_content([(false, false), (true, false)]));
        assert!(!has_new_content([(true, true), (false, false)]));
        assert!(refresh_shortcut_enabled(false, true, false));
        assert!(refresh_shortcut_enabled(false, false, true));
        assert!(!refresh_shortcut_enabled(true, true, true));
        assert!(!refresh_shortcut_enabled(false, false, false));
    }
}

//! Port of `src/renderer/views/Channel/Channel.vue`.
//!
//! Caller boundary: fetching channel tabs from either backend, the
//! store, routing, saved-channel indexing, and rendering stay with
//! the caller, which passes tab lists and counts in. This module
//! holds the tab, sort, search-filter, and visibility rules.

/// Every tab a channel can have, home first.
pub const SUPPORTED_CHANNEL_TABS: &[&str] = &[
    "home",
    "videos",
    "shorts",
    "live",
    "releases",
    "shows",
    "podcasts",
    "courses",
    "playlists",
    "community",
    "about",
];

/// Tabs before the home shelf is known; home joins only with data.
pub const INITIAL_CHANNEL_TABS: &[&str] = &[
    "videos",
    "shorts",
    "live",
    "releases",
    "shows",
    "podcasts",
    "courses",
    "playlists",
    "community",
    "about",
];

pub const DEFAULT_CHANNEL_TAB: &str = "videos";
pub const PLAYLIST_SELECT_VALUES: &[&str] = &["newest", "last"];
pub const SEARCH_SORT_VALUES: &[&str] = &["relevance", "newest", "oldest"];
pub const DEFAULT_SEARCH_SORT: &str = "relevance";
pub const PLAYLIST_LOCAL_SORT_VALUES: &[&str] = &[
    "name_ascending",
    "name_descending",
    "most_videos",
    "fewest_videos",
];
/// The list search inputs cap their query at this length.
pub const LIST_SEARCH_MAX_LENGTH: usize = 255;

/// Video, live, and shorts sorts; an artist topic channel has no
/// oldest sort.
pub fn video_live_short_sort_values(is_artist_topic_channel: bool) -> &'static [&'static str] {
    if is_artist_topic_channel {
        &["newest", "popular"]
    } else {
        &["newest", "popular", "oldest"]
    }
}

/// Which tabs user settings hide.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HiddenChannelTabs {
    pub home: bool,
    pub shorts: bool,
    pub playlists: bool,
    pub community: bool,
    pub podcasts: bool,
    pub releases: bool,
    pub courses: bool,
    pub shows: bool,
}

/// The tabs shown: the channel's tabs minus the hidden ones. Home
/// also drops out while it has no data.
pub fn visible_channel_tabs<'a>(
    tabs: &[&'a str],
    hidden: &HiddenChannelTabs,
    home_has_data: bool,
) -> Vec<&'a str> {
    tabs.iter()
        .copied()
        .filter(|tab| match *tab {
            "home" => !hidden.home && home_has_data,
            "shorts" => !hidden.shorts,
            "playlists" => !hidden.playlists,
            "community" => !hidden.community,
            "podcasts" => !hidden.podcasts,
            "releases" => !hidden.releases,
            "courses" => !hidden.courses,
            "shows" => !hidden.shows,
            _ => true,
        })
        .collect()
}

/// The current tab when it is still shown, else the first shown tab.
pub fn current_or_first_tab<'a>(current: &'a str, shown: &[&'a str]) -> Option<&'a str> {
    if shown.contains(&current) {
        Some(current)
    } else {
        shown.first().copied()
    }
}

/// The fetch-more button shows while a continuation exists.
pub fn show_fetch_more_button(has_continuation: bool) -> bool {
    has_continuation
}

/// The hide-watched switch, per tab. Shorts also need their tab on.
pub fn show_hide_watched_switch(
    tab: &str,
    fetch_more: bool,
    loaded: usize,
    hide_channel_shorts: bool,
) -> bool {
    match tab {
        "videos" | "live" => fetch_more || loaded > 0,
        "shorts" => !hide_channel_shorts && (fetch_more || loaded > 0),
        _ => false,
    }
}

/// Hide-watched removed every loaded video, which would otherwise
/// leave the tab blank. For live, `loaded` counts the streams the
/// live filter itself keeps.
pub fn all_loaded_videos_watched(
    tab: &str,
    hide_watched: bool,
    filtered: usize,
    loaded: usize,
    hide_channel_shorts: bool,
) -> bool {
    if !hide_watched {
        return false;
    }
    match tab {
        "videos" | "live" => filtered == 0 && loaded > 0,
        "shorts" => !hide_channel_shorts && filtered == 0 && loaded > 0,
        _ => false,
    }
}

/// View-all needs a newest or popular sort and more than one video,
/// or a continuation to fetch.
pub fn show_view_all_button(tab: &str, sort_by: &str, fetch_more: bool, filtered: usize) -> bool {
    matches!(tab, "videos" | "shorts" | "live")
        && matches!(sort_by, "newest" | "popular")
        && (fetch_more || filtered > 1)
}

/// The sort a tab's list is indexed under; only newest and oldest
/// keep their name.
pub fn list_order(sort_by: &str) -> &str {
    match sort_by {
        "newest" | "oldest" => sort_by,
        _ => "other",
    }
}

/// Playlist sorts offered: YouTube's pair, or only newest when its
/// sorting is unavailable, then the local sorts.
pub fn playlist_sort_values(show_playlist_sort: bool) -> Vec<&'static str> {
    let remote = if show_playlist_sort {
        PLAYLIST_SELECT_VALUES
    } else {
        &PLAYLIST_SELECT_VALUES[..1]
    };
    remote
        .iter()
        .chain(PLAYLIST_LOCAL_SORT_VALUES)
        .copied()
        .collect()
}

/// Choosing a sort: a local value sorts locally and clears nothing
/// else; any other value is YouTube's and clears the local sort.
/// Returns the new local sort, or `None` for YouTube's order.
pub fn playlist_local_sort_for(value: &str) -> Option<&str> {
    PLAYLIST_LOCAL_SORT_VALUES.contains(&value).then_some(value)
}

/// Search filters offered for the channel's tabs. The unlisted
/// filter joins only when a result is unlisted.
pub fn available_search_filters(
    tabs: &[&str],
    hide_channel_shorts: bool,
    hide_channel_playlists: bool,
    has_unlisted_result: bool,
) -> Vec<&'static str> {
    let mut filters = vec!["all"];
    if tabs.contains(&"videos") {
        filters.push("videos");
    }
    if tabs.contains(&"shorts") && !hide_channel_shorts {
        filters.push("shorts");
    }
    if tabs.contains(&"live") {
        filters.push("live");
    }
    if tabs.contains(&"playlists") && !hide_channel_playlists {
        filters.push("playlists");
    }
    if has_unlisted_result {
        filters.push("unlisted");
    }
    filters
}

/// The result type a saved-search tab maps to; other tabs count as
/// playlists. The unlisted tab name comes from the caller.
pub fn search_result_type(tab: &str, unlisted_tab: &str) -> &'static str {
    match tab {
        "videos" => "videos",
        "shorts" => "shorts",
        "live" => "live",
        _ if tab == unlisted_tab => "unlisted",
        _ => "playlists",
    }
}

/// Tabs a saved search reads; playlist-like tabs drop out when
/// playlists are hidden.
pub fn saved_search_tabs(hide_channel_playlists: bool) -> Vec<&'static str> {
    let mut tabs = vec!["videos", "shorts", "live"];
    if !hide_channel_playlists {
        tabs.extend(["playlists", "releases", "podcasts", "courses", "shows"]);
    }
    tabs
}

/// A sort select shows when sorting is on, its tab is current, and
/// there is more than one item or more to fetch.
pub fn sort_select_shown(
    sort_enabled: bool,
    tab_current: bool,
    fetch_more: bool,
    filtered: usize,
) -> bool {
    sort_enabled && tab_current && (fetch_more || filtered > 1)
}

/// A list search input shows past one item, or while a query stands.
pub fn list_search_shown(tab_current: bool, loaded: usize, query: &str) -> bool {
    tab_current && (loaded > 1 || !query.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tabs_and_sorts() {
        assert_eq!(SUPPORTED_CHANNEL_TABS.first(), Some(&"home"));
        assert!(!INITIAL_CHANNEL_TABS.contains(&"home"));
        assert_eq!(video_live_short_sort_values(true), ["newest", "popular"]);
        assert_eq!(video_live_short_sort_values(false).len(), 3);
        let hidden = HiddenChannelTabs {
            shorts: true,
            playlists: true,
            ..HiddenChannelTabs::default()
        };
        let shown = visible_channel_tabs(SUPPORTED_CHANNEL_TABS, &hidden, false);
        assert!(!shown.contains(&"home"));
        assert!(!shown.contains(&"shorts"));
        assert!(shown.contains(&"videos"));
        assert_eq!(current_or_first_tab("shorts", &shown), Some("videos"));
        assert_eq!(current_or_first_tab("live", &shown), Some("live"));
        assert_eq!(current_or_first_tab("live", &[]), None);
    }

    #[test]
    fn watched_and_view_all() {
        assert!(show_hide_watched_switch("videos", false, 1, false));
        assert!(!show_hide_watched_switch("shorts", true, 1, true));
        assert!(!show_hide_watched_switch("about", true, 9, false));
        assert!(all_loaded_videos_watched("videos", true, 0, 3, false));
        assert!(!all_loaded_videos_watched("videos", false, 0, 3, false));
        assert!(!all_loaded_videos_watched("shorts", true, 0, 3, true));
        assert!(show_view_all_button("live", "popular", false, 2));
        assert!(!show_view_all_button("live", "oldest", true, 9));
        assert!(!show_view_all_button("playlists", "newest", true, 9));
        assert_eq!(list_order("oldest"), "oldest");
        assert_eq!(list_order("popular"), "other");
    }

    #[test]
    fn playlist_and_search_rules() {
        assert_eq!(
            playlist_sort_values(true),
            vec![
                "newest",
                "last",
                "name_ascending",
                "name_descending",
                "most_videos",
                "fewest_videos"
            ]
        );
        assert_eq!(playlist_sort_values(false).len(), 5);
        assert_eq!(playlist_local_sort_for("most_videos"), Some("most_videos"));
        assert_eq!(playlist_local_sort_for("newest"), None);
        assert_eq!(
            available_search_filters(INITIAL_CHANNEL_TABS, true, false, true),
            vec!["all", "videos", "live", "playlists", "unlisted"]
        );
        assert_eq!(search_result_type("shorts", "unlistedVideos"), "shorts");
        assert_eq!(
            search_result_type("unlistedVideos", "unlistedVideos"),
            "unlisted"
        );
        assert_eq!(
            search_result_type("releases", "unlistedVideos"),
            "playlists"
        );
        assert_eq!(saved_search_tabs(true), vec!["videos", "shorts", "live"]);
        assert_eq!(saved_search_tabs(false).len(), 8);
    }

    #[test]
    fn toolbar_visibility() {
        assert!(sort_select_shown(true, true, false, 2));
        assert!(!sort_select_shown(true, true, false, 1));
        assert!(sort_select_shown(true, true, true, 0));
        assert!(list_search_shown(true, 1, "query"));
        assert!(!list_search_shown(true, 1, ""));
        assert!(show_fetch_more_button(true));
    }
}

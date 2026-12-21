//! Port of `src/pageListTypes.js`.
//! The unit tests below mirror `tests/unit/page-list-types.test.mjs`.
//!
//! The JavaScript original takes loosely typed values: a non-string `path`
//! and a missing or non-string setting. Here `path` is an `Option`, settings
//! are key/value pairs holding only the string values, and a missing global
//! `listType` resolves to `None` where the original returns `undefined`.
//! A path without a `/` also resolves to no setting, where the original
//! throws reading the segment after the first `/`.

/// The video view types, in the order their selects list them.
pub const VIEW_TYPE_VALUES: [&str; 3] = ["grid", "fullWidth", "list"];

/// The pages that can replace the global video view type, by navigation item
/// id, with the setting that holds their own. An empty setting follows the
/// global one. Channels and Stats list no videos, so they have none.
pub const PAGE_LIST_TYPE_SETTINGS: [(&str, &str); 8] = [
    ("home", "homeListType"),
    ("subscriptions", "subscriptionsListType"),
    ("userplaylists", "userPlaylistsListType"),
    ("history", "historyListType"),
    ("trending", "trendingListType"),
    ("popular", "popularListType"),
    ("twitch", "twitchListType"),
    ("search", "searchListType"),
];

/// A page with its own video view type setting, with the label and icon
/// that the navigation shows for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ListTypePage {
    pub id: &'static str,
    pub label_key: &'static str,
    pub icon: [&'static str; 2],
    pub setting_id: &'static str,
}

/// The pages with their own video view type setting, in navigation order:
/// the `NAVIGATION_ITEM_DEFINITIONS` of `src/navigationItems.js` that have
/// one, with Search appended as in the JavaScript original.
pub const LIST_TYPE_PAGES: [ListTypePage; 8] = [
    ListTypePage {
        id: "home",
        label_key: "Home Page.Home",
        icon: ["fas", "house"],
        setting_id: "homeListType",
    },
    ListTypePage {
        id: "subscriptions",
        label_key: "Subscriptions.Subscriptions",
        icon: ["fas", "subscriptions"],
        setting_id: "subscriptionsListType",
    },
    ListTypePage {
        id: "userplaylists",
        label_key: "Playlists",
        icon: ["far", "bookmark"],
        setting_id: "userPlaylistsListType",
    },
    ListTypePage {
        id: "history",
        label_key: "History.History",
        icon: ["fas", "clock-rotate-left"],
        setting_id: "historyListType",
    },
    ListTypePage {
        id: "trending",
        label_key: "Trending.Trending",
        icon: ["fas", "fire"],
        setting_id: "trendingListType",
    },
    ListTypePage {
        id: "popular",
        label_key: "Most Popular",
        icon: ["fas", "users"],
        setting_id: "popularListType",
    },
    ListTypePage {
        id: "twitch",
        label_key: "Twitch Page.Twitch",
        icon: ["fab", "twitch"],
        setting_id: "twitchListType",
    },
    ListTypePage {
        id: "search",
        label_key: "Search Bar.Search",
        icon: ["fas", "magnifying-glass"],
        setting_id: "searchListType",
    },
];

/// The setting that holds the video view type of the page at a route path,
/// or `None` if the page always follows the global one.
pub fn get_page_list_type_setting(path: Option<&str>) -> Option<&'static str> {
    let path = path?;
    // '/' shows Subscriptions until startup replaces it with the landing page.
    let page = if path == "/" {
        "subscriptions"
    } else {
        path.split('/').nth(1)?
    };
    PAGE_LIST_TYPE_SETTINGS
        .iter()
        .find(|(id, _)| id.eq_ignore_ascii_case(page))
        .map(|(_, setting_id)| *setting_id)
}

/// The video view type that the page at a route path shows.
pub fn resolve_page_list_type<'a>(
    settings: &[(&str, &'a str)],
    path: Option<&str>,
) -> Option<&'a str> {
    let setting = |id: &str| {
        settings
            .iter()
            .find(|(key, _)| *key == id)
            .map(|(_, value)| *value)
    };
    let own = get_page_list_type_setting(path)
        .and_then(setting)
        .unwrap_or("");
    if VIEW_TYPE_VALUES.contains(&own) {
        Some(own)
    } else {
        setting("listType")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SETTINGS: [(&str, &str); 6] = [
        ("listType", "grid"),
        ("historyListType", "list"),
        ("searchListType", "fullWidth"),
        ("subscriptionsListType", "list"),
        ("homeListType", ""),
        ("popularListType", "unknown"),
    ];

    #[test]
    fn pages_with_their_own_view_type_show_it_including_every_search_and_the_start_page() {
        assert_eq!(
            resolve_page_list_type(&SETTINGS, Some("/history")),
            Some("list")
        );
        assert_eq!(
            resolve_page_list_type(&SETTINGS, Some("/search/some%20query")),
            Some("fullWidth")
        );
        assert_eq!(resolve_page_list_type(&SETTINGS, Some("/")), Some("list"));
    }

    #[test]
    fn pages_follow_the_global_view_type_when_theirs_is_empty_or_invalid_or_they_have_none() {
        assert_eq!(
            resolve_page_list_type(&SETTINGS, Some("/home")),
            Some("grid")
        );
        assert_eq!(
            resolve_page_list_type(&SETTINGS, Some("/popular")),
            Some("grid")
        );
        assert_eq!(
            resolve_page_list_type(&SETTINGS, Some("/channel/UC-history/videos")),
            Some("grid")
        );
        assert_eq!(
            resolve_page_list_type(&SETTINGS, Some("/playlist/history")),
            Some("grid")
        );
        assert_eq!(resolve_page_list_type(&SETTINGS, None), Some("grid"));
    }
}

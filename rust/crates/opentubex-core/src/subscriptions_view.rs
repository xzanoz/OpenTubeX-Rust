//! Pure decisions of `src/renderer/views/Subscriptions/Subscriptions.vue`.
//!
//! Caller boundary: Vue rendering, store getters, routing, storage, DOM
//! events and async tab components stay with the caller. It hands in tab
//! ids, stored values, dataset flags and refresh state.

pub const TABS: [&str; 7] = [
    "videos",
    "shorts",
    "live",
    "community",
    "new",
    "feeds",
    "platforms",
];
/// Tabs backed by an async component, with the component name.
pub const ASYNC_TABS: [(&str, &str); 5] = [
    ("live", "SubscriptionsLive"),
    ("shorts", "SubscriptionsShorts"),
    ("community", "SubscriptionsPosts"),
    ("feeds", "SubscriptionsFeeds"),
    ("platforms", "SubscriptionsPlatforms"),
];
pub const FEED_TAB_SELECTOR: &str = "[data-subscription-feed-tab], [data-new-feed-tab], [data-rss-feeds-tab], [data-new-feed-rss-tab], [data-platforms-tab], [data-new-feed-platforms-tab]";
pub const HEADER_REVEAL_THRESHOLD: f64 = 64.0;
pub const MOBILE_HEADER_QUERY: &str =
    "(max-width: 680px), (orientation: landscape) and (max-height: 600px)";
pub const CURRENT_NEW_FEED_TAB_STORAGE_KEY: &str = "Subscriptions/currentNewFeedTab";
pub const PLATFORM_FEED_TAB_STORAGE_KEY: &str = "subscriptionsPlatformFeedTab";
pub const NEW_FEED_SORT_BY_VALUES: [&str; 2] = ["newest", "oldest"];
pub const PLATFORM_FEED_TABS: [&str; 3] = ["videos", "live", "clips"];
pub const TAB_PRELOAD_IDLE_TIMEOUT_MS: u64 = 2000;
pub const TAB_PRELOAD_FALLBACK_DELAY_MS: u64 = 1000;
/// A held feed tab opens its menu; moving further than this cancels it.
pub const FEED_TAB_HOLD_MOVE_LIMIT: f64 = 10.0;

pub fn async_tab_component(tab: &str) -> Option<&'static str> {
    ASYNC_TABS
        .iter()
        .find(|(name, _)| *name == tab)
        .map(|(_, component)| *component)
}
pub fn hold_moved_too_far(dx: f64, dy: f64) -> bool {
    dx.hypot(dy) > FEED_TAB_HOLD_MOVE_LIMIT
}

/// Feed tab a context-menu target belongs to, from its dataset flags.
pub fn feed_tab_from_dataset<'a>(
    subscription_feed_tab: Option<&'a str>,
    new_feed_tab: Option<&'a str>,
    is_platforms_tab: bool,
) -> &'a str {
    subscription_feed_tab
        .or(new_feed_tab)
        .unwrap_or(if is_platforms_tab {
            "platforms"
        } else {
            "feeds"
        })
}

/// Feeds a tab's reload cancels: its own, plus RSS or platform feeds the
/// combined New feed also refreshed.
pub fn canceled_feeds(
    feed_tab: &str,
    rss_enabled: bool,
    has_rss_feeds: bool,
    has_platform_channels: bool,
    rss_refreshing: bool,
    platform_refreshing: bool,
    subscription_refreshing: bool,
) -> Vec<&'static str> {
    let new_feed_has_rss = feed_tab == "all" && rss_enabled && has_rss_feeds;
    let new_feed_has_platforms = feed_tab == "all" && has_platform_channels;
    let mut canceled = Vec::new();
    if (feed_tab == "feeds" || new_feed_has_rss) && rss_refreshing {
        canceled.push("feeds");
    }
    if (feed_tab == "platforms" || new_feed_has_platforms) && platform_refreshing {
        canceled.push("platforms");
    }
    if feed_tab != "feeds" && feed_tab != "platforms" && subscription_refreshing {
        canceled.push("subscriptions");
    }
    canceled
}

/// The single feed a tab maps to, when it has one.
pub fn tab_feed(feed_tab: &str) -> Option<&str> {
    match feed_tab {
        "feeds" | "platforms" => Some(feed_tab),
        "all" => None,
        _ => Some("subscriptions"),
    }
}

pub fn new_feed_sort_by(stored: &str) -> &'static str {
    if NEW_FEED_SORT_BY_VALUES.contains(&stored) {
        if stored == "oldest" {
            "oldest"
        } else {
            "newest"
        }
    } else {
        "newest"
    }
}
/// Combined or tabbed view; anything else stored means combined.
pub fn feed_view(stored: &str) -> &'static str {
    if stored == "tabbed" {
        "tabbed"
    } else {
        "combined"
    }
}
pub fn toggled_feed_view(view: &str) -> &'static str {
    if view == "tabbed" {
        "combined"
    } else {
        "tabbed"
    }
}
pub fn current_tab_view<'a>(
    current_tab: &str,
    platform_view: &'a str,
    new_feed_view: &'a str,
) -> &'a str {
    if current_tab == "platforms" {
        platform_view
    } else {
        new_feed_view
    }
}

/// Stored platform tab, or the first shown category while the shown
/// platforms have no such items.
pub fn current_platform_feed_tab<'a>(stored: &'a str, categories: &[&'a str]) -> Option<&'a str> {
    if categories.contains(&stored) {
        Some(stored)
    } else {
        categories.first().copied()
    }
}

/// Keyboard navigation across a tab list: Home, End and wrapping arrows.
/// Other keys leave the focused tab unchanged.
pub fn keyboard_tab_target<'a>(tabs: &[&'a str], focused: &str, key: &str) -> Option<&'a str> {
    if tabs.is_empty() {
        return None;
    }
    let index = tabs.iter().position(|tab| *tab == focused).unwrap_or(0);
    let target = match key {
        "Home" => 0,
        "End" => tabs.len() - 1,
        "ArrowLeft" => {
            if index == 0 {
                tabs.len() - 1
            } else {
                index - 1
            }
        }
        "ArrowRight" => {
            if index >= tabs.len() - 1 {
                0
            } else {
                index + 1
            }
        }
        _ => index,
    };
    tabs.get(target).copied()
}

/// Feed type behind a tab for the active subscription list; the New feed
/// spans every type.
pub fn tab_feed_type(tab: &str) -> Option<&str> {
    match tab {
        "community" => Some("posts"),
        "new" => None,
        other => Some(other),
    }
}

/// Whether the current tab shows a running refresh.
pub fn current_tab_refreshing(
    current_tab: &str,
    refreshing_tab: Option<&str>,
    rss_tab_shown: bool,
    new_feed_tabbed: bool,
    current_new_feed_tab: &str,
) -> bool {
    if current_tab == "feeds" || rss_tab_shown {
        return refreshing_tab == Some("feeds");
    }
    if current_tab == "new" {
        return if new_feed_tabbed {
            refreshing_tab == Some(current_new_feed_tab)
        } else {
            refreshing_tab.is_some()
        };
    }
    let feed = if current_tab == "community" {
        "posts"
    } else {
        current_tab
    };
    refreshing_tab == Some(feed)
}

/// Tab a change request lands on: the requested tab when visible, else the
/// first visible tab, else no tab.
pub fn change_tab_target<'a>(requested: &'a str, visible_tabs: &[&'a str]) -> Option<&'a str> {
    if visible_tabs.contains(&requested) {
        Some(requested)
    } else {
        visible_tabs.first().copied()
    }
}

/// Header scroll hiding only applies pinned, on the mobile layout, while
/// the tab is presented.
pub fn header_scroll_applies(
    pinned: bool,
    mobile_layout: bool,
    tab_presented: Option<bool>,
) -> bool {
    pinned && mobile_layout && tab_presented != Some(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tabs_and_dataset() {
        assert_eq!(async_tab_component("community"), Some("SubscriptionsPosts"));
        assert_eq!(async_tab_component("videos"), None);
        assert!(hold_moved_too_far(8.0, 8.0));
        assert!(!hold_moved_too_far(3.0, 4.0));
        assert_eq!(feed_tab_from_dataset(Some("live"), None, false), "live");
        assert_eq!(feed_tab_from_dataset(None, None, true), "platforms");
        assert_eq!(feed_tab_from_dataset(None, None, false), "feeds");
        assert_eq!(tab_feed("all"), None);
        assert_eq!(tab_feed("videos"), Some("subscriptions"));
    }

    #[test]
    fn canceled_and_views() {
        assert_eq!(
            canceled_feeds("all", true, true, true, true, true, true),
            ["feeds", "platforms", "subscriptions"]
        );
        assert_eq!(
            canceled_feeds("feeds", true, true, true, true, true, true),
            ["feeds"]
        );
        assert!(canceled_feeds("videos", false, false, false, true, true, false).is_empty());
        assert_eq!(new_feed_sort_by("oldest"), "oldest");
        assert_eq!(new_feed_sort_by("bogus"), "newest");
        assert_eq!(feed_view("tabbed"), "tabbed");
        assert_eq!(feed_view("bogus"), "combined");
        assert_eq!(toggled_feed_view("combined"), "tabbed");
        assert_eq!(
            current_tab_view("platforms", "tabbed", "combined"),
            "tabbed"
        );
        assert_eq!(
            current_platform_feed_tab("clips", &["videos", "live"]),
            Some("videos")
        );
        assert_eq!(
            current_platform_feed_tab("live", &["videos", "live"]),
            Some("live")
        );
    }

    #[test]
    fn navigation_and_refresh() {
        let tabs = ["videos", "live", "clips"];
        assert_eq!(
            keyboard_tab_target(&tabs, "videos", "ArrowLeft"),
            Some("clips")
        );
        assert_eq!(
            keyboard_tab_target(&tabs, "clips", "ArrowRight"),
            Some("videos")
        );
        assert_eq!(keyboard_tab_target(&tabs, "live", "End"), Some("clips"));
        assert_eq!(keyboard_tab_target(&tabs, "live", "x"), Some("live"));
        assert_eq!(tab_feed_type("community"), Some("posts"));
        assert_eq!(tab_feed_type("new"), None);
        assert!(current_tab_refreshing(
            "community",
            Some("posts"),
            false,
            false,
            "videos"
        ));
        assert!(current_tab_refreshing(
            "new",
            Some("live"),
            false,
            false,
            "videos"
        ));
        assert!(!current_tab_refreshing(
            "new",
            Some("live"),
            false,
            true,
            "videos"
        ));
        assert_eq!(change_tab_target("live", &tabs), Some("live"));
        assert_eq!(change_tab_target("gone", &tabs), Some("videos"));
        assert!(header_scroll_applies(true, true, None));
        assert!(!header_scroll_applies(true, true, Some(false)));
    }
}

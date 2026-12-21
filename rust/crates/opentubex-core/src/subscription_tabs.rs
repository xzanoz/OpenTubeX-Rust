//! Subscription-page tab order and visibility, ported from
//! `src/renderer/helpers/subscriptionTabs.js`. The unit tests below
//! mirror `tests/unit/subscription-tabs.test.mjs`.

/// `(id, labelKey, icon)` for each tab, in default order.
pub const SUBSCRIPTION_TAB_DEFINITIONS: &[(&str, &str, [&str; 2])] = &[
    ("videos", "Global.Videos", ["fa", "video"]),
    ("shorts", "Global.Shorts", ["fa", "clapperboard"]),
    ("live", "Global.Live", ["fa", "tower-broadcast"]),
    ("community", "Global.Posts", ["fa", "message"]),
    ("new", "Global.New", ["fa", "fire"]),
    ("platforms", "Subscriptions.Platforms.Tab", ["fas", "globe"]),
    ("feeds", "Subscriptions.RSS Feeds.Tab", ["fas", "rss"]),
];

pub const DEFAULT_SUBSCRIPTION_TABS: &[&str] = &[
    "videos",
    "shorts",
    "live",
    "community",
    "new",
    "platforms",
    "feeds",
];

/// Where the subscriptions page remembers its feed, which it opens to
/// next time.
pub const SUBSCRIPTIONS_CURRENT_TAB_STORAGE_KEY: &str = "Subscriptions/currentTab";

/// Keeps the saved order of the known tabs and appends missing ones, so
/// every tab can be shown. `None` is a stored value that is not an
/// array.
pub fn normalize_subscription_tabs(value: Option<&[&str]>) -> Vec<&'static str> {
    let mut tabs: Vec<&'static str> = Vec::new();
    let saved = value
        .into_iter()
        .flatten()
        .filter_map(|id| DEFAULT_SUBSCRIPTION_TABS.iter().find(|known| *known == id))
        .copied();
    for id in saved.chain(DEFAULT_SUBSCRIPTION_TABS.iter().copied()) {
        if !tabs.contains(&id) {
            tabs.push(id);
        }
    }
    tabs
}

#[derive(Debug, Clone, Copy, Default)]
pub struct VisibleSubscriptionTabOptions<'a> {
    pub hide_videos: bool,
    pub hide_shorts: bool,
    pub hide_live: bool,
    pub hide_community: bool,
    pub show_new_feed: bool,
    pub enable_rss_feeds: bool,
    pub has_followed_channels: bool,
    pub use_rss_feeds: bool,
    pub new_feed_excluded_types: &'a [&'a str],
}

/// The tabs the subscriptions page shows, in the saved order.
pub fn get_visible_subscription_tabs(
    order: Option<&[&str]>,
    options: &VisibleSubscriptionTabOptions,
) -> Vec<&'static str> {
    // The New feed lists the new RSS and platform items too, and only
    // the types the user includes.
    let new_feed_types: [(&str, bool); 6] = [
        ("videos", !options.hide_videos),
        ("shorts", !options.hide_shorts),
        ("live", !options.hide_live),
        // YouTube's RSS feeds have no posts.
        ("posts", !options.hide_community && !options.use_rss_feeds),
        ("platforms", options.has_followed_channels),
        ("feeds", options.enable_rss_feeds),
    ];
    let visible = |id: &str| match id {
        "videos" => !options.hide_videos,
        "shorts" => !options.hide_shorts,
        "live" => !options.hide_live,
        "community" => !options.hide_community,
        "new" => {
            options.show_new_feed
                && new_feed_types.iter().any(|(type_, available)| {
                    *available && !options.new_feed_excluded_types.contains(type_)
                })
        }
        "platforms" => options.has_followed_channels,
        "feeds" => options.enable_rss_feeds,
        _ => false,
    };
    normalize_subscription_tabs(order)
        .into_iter()
        .filter(|id| visible(id))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_a_saved_order_drops_invalid_entries_and_appends_missing_tabs() {
        assert_eq!(normalize_subscription_tabs(None), DEFAULT_SUBSCRIPTION_TABS);
        assert_eq!(
            normalize_subscription_tabs(Some(&["new", "live", "videos", "new", "unknown"])),
            vec![
                "new",
                "live",
                "videos",
                "shorts",
                "community",
                "platforms",
                "feeds"
            ]
        );
    }

    #[test]
    fn shows_the_enabled_tabs_in_the_saved_order() {
        let options = VisibleSubscriptionTabOptions {
            hide_shorts: true,
            show_new_feed: true,
            ..Default::default()
        };
        let order = [
            "new",
            "live",
            "videos",
            "shorts",
            "community",
            "platforms",
            "feeds",
        ];
        assert_eq!(
            get_visible_subscription_tabs(Some(&order), &options),
            vec!["new", "live", "videos", "community"]
        );

        // The New feed needs content from another tab, an RSS feed or
        // another platform.
        let only_new = VisibleSubscriptionTabOptions {
            hide_videos: true,
            hide_live: true,
            hide_community: true,
            ..options
        };
        assert_eq!(
            get_visible_subscription_tabs(Some(&["new", "feeds"]), &only_new),
            Vec::<&str>::new()
        );
        assert_eq!(
            get_visible_subscription_tabs(
                Some(&["feeds", "new"]),
                &VisibleSubscriptionTabOptions {
                    enable_rss_feeds: true,
                    ..only_new
                }
            ),
            vec!["feeds", "new"]
        );

        // It also needs a type that the user includes in it.
        let included = VisibleSubscriptionTabOptions {
            hide_live: true,
            hide_community: true,
            enable_rss_feeds: true,
            ..options
        };
        assert_eq!(
            get_visible_subscription_tabs(
                Some(&["new", "videos", "feeds"]),
                &VisibleSubscriptionTabOptions {
                    new_feed_excluded_types: &["videos", "feeds"],
                    ..included
                }
            ),
            vec!["videos", "feeds"]
        );
        assert_eq!(
            get_visible_subscription_tabs(
                Some(&["new", "videos", "feeds"]),
                &VisibleSubscriptionTabOptions {
                    new_feed_excluded_types: &["videos"],
                    ..included
                }
            ),
            vec!["new", "videos", "feeds"]
        );

        // YouTube's RSS feeds have no posts for it.
        assert_eq!(
            get_visible_subscription_tabs(
                Some(&["new", "community"]),
                &VisibleSubscriptionTabOptions {
                    use_rss_feeds: true,
                    new_feed_excluded_types: &["videos", "live"],
                    ..options
                }
            ),
            vec!["community", "videos", "live"]
        );
    }
}

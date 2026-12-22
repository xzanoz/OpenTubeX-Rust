//! Port of `src/renderer/composables/useSubscriptionsHoldRefresh.js`.
//!
//! Caller boundary: reading `localStorage`, the visible-tab list, the
//! store getters, and actually starting each refresh (plus catching its
//! rejection and logging it) stay with the caller. This module owns
//! which feed a hold-refresh starts for the tab the subscriptions page
//! would open to, including the guards that keep a second refresh from
//! aborting a running one.

/// Message the caller logs when a started refresh rejects:
/// `console.error('Failed to refresh the subscriptions', error)`.
pub const REFRESH_ERROR_MESSAGE: &str = "Failed to refresh the subscriptions";

/// The feed a hold-refresh starts, if any.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HoldRefresh {
    /// Nothing: an unknown tab, an empty feed, or a refresh already
    /// running that a second one would abort.
    None,
    /// The `new` tab: refresh every subscription feed.
    All,
    /// The `feeds` tab: refresh the followed RSS feeds.
    RssFeeds,
    /// The `platforms` tab: refresh the other-platform feed.
    Platforms,
    /// A subscription feed tab, carrying the feed name the source maps
    /// the tab to (`community` becomes `posts`, the rest keep theirs).
    SubscriptionFeed(&'static str),
}

/// The state the decision reads, gathered by the caller.
#[derive(Debug, Clone, Copy, Default)]
pub struct HoldRefreshState<'a> {
    /// The saved current-tab value, if any.
    pub saved_tab: Option<&'a str>,
    /// The tabs currently visible, in order.
    pub visible_tabs: &'a [&'a str],
    /// How many RSS feeds are followed.
    pub rss_feed_count: usize,
    /// Whether an RSS refresh is already running.
    pub rss_refreshing: bool,
    /// How many channels are followed on other platforms.
    pub platform_channel_count: usize,
    /// Whether a platform-feed refresh is already running.
    pub platform_refreshing: bool,
    /// Whether a subscription-feed refresh is already running.
    pub subscription_refresh_in_progress: bool,
    /// How many subscriptions the active profile has.
    pub subscription_count: usize,
}

/// Decide the refresh. The tab is the saved one while it is still
/// visible, otherwise the first visible tab; with no visible tab the
/// source's `tab` is `undefined` and nothing refreshes.
pub fn decide(state: &HoldRefreshState) -> HoldRefresh {
    let tab = match state.saved_tab {
        Some(saved) if state.visible_tabs.contains(&saved) => Some(saved),
        _ => state.visible_tabs.first().copied(),
    };
    match tab {
        Some("new") => HoldRefresh::All,
        Some("feeds") if state.rss_feed_count > 0 && !state.rss_refreshing => HoldRefresh::RssFeeds,
        Some("platforms") if state.platform_channel_count > 0 && !state.platform_refreshing => {
            HoldRefresh::Platforms
        }
        Some(tab @ ("videos" | "shorts" | "live"))
            if !state.subscription_refresh_in_progress && state.subscription_count > 0 =>
        {
            HoldRefresh::SubscriptionFeed(match tab {
                "videos" => "videos",
                "shorts" => "shorts",
                _ => "live",
            })
        }
        Some("community")
            if !state.subscription_refresh_in_progress && state.subscription_count > 0 =>
        {
            HoldRefresh::SubscriptionFeed("posts")
        }
        _ => HoldRefresh::None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state<'a>(saved: Option<&'a str>, visible: &'a [&'a str]) -> HoldRefreshState<'a> {
        HoldRefreshState {
            saved_tab: saved,
            visible_tabs: visible,
            rss_feed_count: 2,
            platform_channel_count: 3,
            subscription_count: 4,
            ..Default::default()
        }
    }

    #[test]
    fn saved_tab_wins_while_visible_and_falls_back_otherwise() {
        let visible = ["new", "videos"];
        assert_eq!(
            decide(&state(Some("videos"), &visible)),
            HoldRefresh::SubscriptionFeed("videos")
        );
        assert_eq!(decide(&state(Some("feeds"), &visible)), HoldRefresh::All);
        assert_eq!(decide(&state(None, &visible)), HoldRefresh::All);
        assert_eq!(decide(&state(Some("new"), &[])), HoldRefresh::None);
    }

    #[test]
    fn community_maps_to_posts_and_other_tabs_keep_their_feed() {
        for (tab, feed) in [
            ("videos", "videos"),
            ("shorts", "shorts"),
            ("live", "live"),
            ("community", "posts"),
        ] {
            assert_eq!(
                decide(&state(Some(tab), &[tab])),
                HoldRefresh::SubscriptionFeed(feed)
            );
        }
        assert_eq!(
            decide(&state(Some("playlists"), &["playlists"])),
            HoldRefresh::None
        );
    }

    #[test]
    fn empty_feeds_and_running_refreshes_start_nothing() {
        let mut s = state(Some("feeds"), &["feeds"]);
        s.rss_feed_count = 0;
        assert_eq!(decide(&s), HoldRefresh::None);
        s.rss_feed_count = 1;
        s.rss_refreshing = true;
        assert_eq!(decide(&s), HoldRefresh::None);

        let mut s = state(Some("platforms"), &["platforms"]);
        s.platform_refreshing = true;
        assert_eq!(decide(&s), HoldRefresh::None);
        s.platform_refreshing = false;
        s.platform_channel_count = 0;
        assert_eq!(decide(&s), HoldRefresh::None);

        let mut s = state(Some("live"), &["live"]);
        s.subscription_refresh_in_progress = true;
        assert_eq!(decide(&s), HoldRefresh::None);
        s.subscription_refresh_in_progress = false;
        s.subscription_count = 0;
        assert_eq!(decide(&s), HoldRefresh::None);
    }
}

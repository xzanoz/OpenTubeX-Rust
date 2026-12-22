//! Port of `src/renderer/composables/useRssFeedAutoRefresh.js`.
//! There is no JS unit test for this module; the tests below pin the
//! wiring the source hands to `useFeedAutoRefresh`.
//!
//! Caller boundary: the interval, deadline storage, refreshing flag,
//! and the refresh itself come from `src/renderer/helpers/rssFeeds.js`
//! and stay with the caller, as does the shared scheduling in
//! `useFeedAutoRefresh`. The followed-feed list is read from the
//! store by the caller at refresh time, as in the source closure.

/// Lock held by the window that refreshes the feed.
pub const LOCK_NAME: &str = "opentubex-rss-feeds-auto-refresh";

/// The `rssFeeds` helpers the caller plugs into the shared
/// auto-refresh scheduling, named as in the source imports.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RssFeedAutoRefresh {
    /// Whether the settings have loaded, passed through unchanged.
    pub data_ready: bool,
    pub lock_name: &'static str,
    pub get_interval: &'static str,
    pub next_auto_refresh: &'static str,
    pub load_next_auto_refresh: &'static str,
    pub set_next_auto_refresh: &'static str,
    pub refreshing: &'static str,
    pub refresh: &'static str,
    /// The refresh closure reads `store.getters.getFollowedRssFeeds`
    /// when it runs, not when the composable is set up.
    pub refresh_reads_followed_feeds_at_call_time: bool,
    /// The refresh closure passes `{ automatic: true }`.
    pub refresh_automatic: bool,
}

/// Refreshes the followed RSS feeds on their configured interval.
pub fn use_rss_feed_auto_refresh(data_ready: bool) -> RssFeedAutoRefresh {
    RssFeedAutoRefresh {
        data_ready,
        lock_name: LOCK_NAME,
        get_interval: "getRssFeedsAutoRefreshInterval",
        next_auto_refresh: "rssFeedsNextAutoRefresh",
        load_next_auto_refresh: "loadRssFeedsNextAutoRefresh",
        set_next_auto_refresh: "setRssFeedsNextAutoRefresh",
        refreshing: "rssFeedsRefreshing",
        refresh: "refreshRssFeeds",
        refresh_reads_followed_feeds_at_call_time: true,
        refresh_automatic: true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wiring_matches_the_source() {
        let feed = use_rss_feed_auto_refresh(true);
        assert!(feed.data_ready);
        assert_eq!(feed.lock_name, "opentubex-rss-feeds-auto-refresh");
        assert_eq!(feed.get_interval, "getRssFeedsAutoRefreshInterval");
        assert_eq!(feed.next_auto_refresh, "rssFeedsNextAutoRefresh");
        assert_eq!(feed.load_next_auto_refresh, "loadRssFeedsNextAutoRefresh");
        assert_eq!(feed.set_next_auto_refresh, "setRssFeedsNextAutoRefresh");
        assert_eq!(feed.refreshing, "rssFeedsRefreshing");
        assert_eq!(feed.refresh, "refreshRssFeeds");
    }

    #[test]
    fn refresh_is_automatic_over_current_followed_feeds() {
        let feed = use_rss_feed_auto_refresh(false);
        assert!(!feed.data_ready);
        assert!(feed.refresh_automatic);
        assert!(feed.refresh_reads_followed_feeds_at_call_time);
    }
}

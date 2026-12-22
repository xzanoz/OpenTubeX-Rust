//! Port of `src/renderer/composables/usePlatformFeedAutoRefresh.js`.
//! There is no JS unit test for this module; the tests below pin the
//! wiring the source hands to `useFeedAutoRefresh`.
//!
//! Caller boundary: the interval, deadline storage, refreshing flag,
//! and the refresh itself come from `src/renderer/helpers/platformFeed.js`
//! and stay with the caller, as does the shared scheduling in
//! `useFeedAutoRefresh`. This module only fixes which feed is wired
//! up and under which lock name.

/// Lock held by the window that refreshes the feed.
pub const LOCK_NAME: &str = "opentubex-platform-feed-auto-refresh";

/// The `platformFeed` helpers the caller plugs into the shared
/// auto-refresh scheduling, named as in the source imports.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlatformFeedAutoRefresh {
    /// Whether the settings have loaded, passed through unchanged.
    pub data_ready: bool,
    pub lock_name: &'static str,
    pub get_interval: &'static str,
    pub next_auto_refresh: &'static str,
    pub load_next_auto_refresh: &'static str,
    pub set_next_auto_refresh: &'static str,
    pub refreshing: &'static str,
    /// Called with no arguments: the platform feed refresh needs no
    /// feed list or options from the caller.
    pub refresh: &'static str,
}

/// Refreshes the feed of the channels followed on other platforms on
/// its configured interval.
pub fn use_platform_feed_auto_refresh(data_ready: bool) -> PlatformFeedAutoRefresh {
    PlatformFeedAutoRefresh {
        data_ready,
        lock_name: LOCK_NAME,
        get_interval: "getPlatformFeedAutoRefreshInterval",
        next_auto_refresh: "platformFeedNextAutoRefresh",
        load_next_auto_refresh: "loadPlatformFeedNextAutoRefresh",
        set_next_auto_refresh: "setPlatformFeedNextAutoRefresh",
        refreshing: "platformFeedRefreshing",
        refresh: "refreshPlatformFeed",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wiring_matches_the_source() {
        let feed = use_platform_feed_auto_refresh(true);
        assert!(feed.data_ready);
        assert_eq!(feed.lock_name, "opentubex-platform-feed-auto-refresh");
        assert_eq!(feed.get_interval, "getPlatformFeedAutoRefreshInterval");
        assert_eq!(feed.next_auto_refresh, "platformFeedNextAutoRefresh");
        assert_eq!(
            feed.load_next_auto_refresh,
            "loadPlatformFeedNextAutoRefresh"
        );
        assert_eq!(feed.set_next_auto_refresh, "setPlatformFeedNextAutoRefresh");
        assert_eq!(feed.refreshing, "platformFeedRefreshing");
        assert_eq!(feed.refresh, "refreshPlatformFeed");
    }

    #[test]
    fn data_ready_passes_through() {
        assert!(!use_platform_feed_auto_refresh(false).data_ready);
        assert!(use_platform_feed_auto_refresh(true).data_ready);
    }
}

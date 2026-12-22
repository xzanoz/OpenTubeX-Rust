//! Port of `src/renderer/composables/useVisibleSubscriptionTabs.js`.
//!
//! Caller boundary: the Vuex store getters, `getFollowedChannels()` and
//! `getVisibleSubscriptionTabs` itself (already ported as
//! `subscription_tabs`) stay with the caller. This assembles the options
//! object the composable passes, including its three derivations:
//! live is hidden by either live setting, RSS feeds need both yt-dlp
//! support and the setting, and followed channels count by presence.

/// Raw values read from the store and helpers, before derivation.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SubscriptionTabSettings {
    pub hide_videos: bool,
    pub hide_shorts: bool,
    /// `getHideLiveStreams`.
    pub hide_live_streams: bool,
    /// `getHideSubscriptionsLive`.
    pub hide_subscriptions_live: bool,
    pub hide_community: bool,
    pub show_new_feed: bool,
    /// `supportsYtDlp`: items from other platforms open through yt-dlp.
    pub supports_yt_dlp: bool,
    /// `getEnableRssFeeds`.
    pub enable_rss_feeds_setting: bool,
    /// `getFollowedChannels().length`.
    pub followed_channels_count: usize,
    pub use_rss_feeds: bool,
    pub new_feed_excluded_types: Vec<String>,
}

/// The options object passed to `getVisibleSubscriptionTabs`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct VisibleSubscriptionTabOptions {
    pub hide_videos: bool,
    pub hide_shorts: bool,
    pub hide_live: bool,
    pub hide_community: bool,
    pub show_new_feed: bool,
    pub enable_rss_feeds: bool,
    pub has_followed_channels: bool,
    pub use_rss_feeds: bool,
    pub new_feed_excluded_types: Vec<String>,
}

pub fn visible_subscription_tab_options(
    settings: SubscriptionTabSettings,
) -> VisibleSubscriptionTabOptions {
    VisibleSubscriptionTabOptions {
        hide_videos: settings.hide_videos,
        hide_shorts: settings.hide_shorts,
        hide_live: settings.hide_live_streams || settings.hide_subscriptions_live,
        hide_community: settings.hide_community,
        show_new_feed: settings.show_new_feed,
        enable_rss_feeds: settings.supports_yt_dlp && settings.enable_rss_feeds_setting,
        has_followed_channels: settings.followed_channels_count > 0,
        use_rss_feeds: settings.use_rss_feeds,
        new_feed_excluded_types: settings.new_feed_excluded_types,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_settings_pass_through() {
        let options = visible_subscription_tab_options(SubscriptionTabSettings {
            hide_videos: true,
            hide_community: true,
            show_new_feed: true,
            use_rss_feeds: true,
            new_feed_excluded_types: vec!["shorts".to_string()],
            ..Default::default()
        });
        assert!(options.hide_videos);
        assert!(!options.hide_shorts);
        assert!(!options.hide_live);
        assert!(options.hide_community);
        assert!(options.show_new_feed);
        assert!(!options.enable_rss_feeds);
        assert!(!options.has_followed_channels);
        assert!(options.use_rss_feeds);
        assert_eq!(options.new_feed_excluded_types, ["shorts"]);
    }

    #[test]
    fn either_live_setting_hides_live() {
        for (streams, subscriptions) in [(true, false), (false, true), (true, true)] {
            let options = visible_subscription_tab_options(SubscriptionTabSettings {
                hide_live_streams: streams,
                hide_subscriptions_live: subscriptions,
                ..Default::default()
            });
            assert!(options.hide_live, "{streams} {subscriptions}");
        }
    }

    #[test]
    fn rss_feeds_need_yt_dlp_support_and_the_setting() {
        for (supports, setting, expected) in [
            (true, true, true),
            (true, false, false),
            (false, true, false),
            (false, false, false),
        ] {
            let options = visible_subscription_tab_options(SubscriptionTabSettings {
                supports_yt_dlp: supports,
                enable_rss_feeds_setting: setting,
                ..Default::default()
            });
            assert_eq!(options.enable_rss_feeds, expected, "{supports} {setting}");
        }
    }

    #[test]
    fn followed_channels_count_by_presence() {
        let none = visible_subscription_tab_options(SubscriptionTabSettings::default());
        assert!(!none.has_followed_channels);
        let some = visible_subscription_tab_options(SubscriptionTabSettings {
            followed_channels_count: 1,
            ..Default::default()
        });
        assert!(some.has_followed_channels);
    }
}

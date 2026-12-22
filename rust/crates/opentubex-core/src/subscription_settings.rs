//! Pure rules of
//! `src/renderer/components/Settings/Subscriptions/SubscriptionSettings.vue`:
//! row visibility by platform, the per-channel video limit, and
//! the New-content feed type list with its locked last type.
//!
//! Caller boundary: Vue rendering, i18n, the store, hidden-feed
//! and followed-channel lookups, and auto-refresh interval names
//! stay with the caller.

/// Switch rows in template order (setting key, icon). Conditional
/// rows are filtered by the predicates below.
pub const SWITCH_ROWS: [(&str, &str); 9] = [
    ("fetchSubscriptionsAutomatically", "power-off"),
    ("enableClosedAppSubscriptionRefresh", "clock-rotate-left"),
    ("showNewSubscriptionFeed", "list"),
    ("showNewSubscriptionFeedIndicators", "circle"),
    ("pinSubscriptionsHeader", "thumbtack"),
    ("showScheduledLiveStreamsFirst", "calendar-day"),
    ("includeSubscriptionCollaborations", "users"),
    ("unsubscriptionPopupStatus", "user-minus"),
    ("onlyShowLatestFromChannel", "list-ol"),
];

/// Closed-app refresh shows on Electron, and on Capacitor except
/// iOS.
pub fn closed_app_refresh_shown(is_capacitor: bool, is_ios: bool, is_electron: bool) -> bool {
    (is_capacitor && !is_ios) || is_electron
}

/// The TV layout never pins the header, so its row hides there.
pub fn pin_header_shown(tv_layout: bool) -> bool {
    !tv_layout
}

/// Collaborations row needs the local API.
pub fn collaborations_shown(supports_local_api: bool) -> bool {
    supports_local_api
}

/// Customize-subscription-tabs subpage entry.
pub const CUSTOMIZE_TABS_SUBPAGE: &str = "customize-subscription-tabs";
pub const CUSTOMIZE_TABS_TAB_IDS: [&str; 1] = ["subscriptionTabs"];

/// Per-channel limit slider: 1..=30, but RSS feeds list fewer
/// videos per channel so the max drops to 15 with RSS on. The
/// slider itself shows only while the limit switch is on.
pub const LATEST_MIN: u32 = 1;
pub const LATEST_MAX: u32 = 30;
pub const LATEST_MAX_RSS: u32 = 15;
pub const LATEST_STEP: u32 = 1;

pub fn latest_max(use_rss_feeds: bool) -> u32 {
    if use_rss_feeds {
        LATEST_MAX_RSS
    } else {
        LATEST_MAX
    }
}

pub fn latest_slider_shown(only_show_latest: bool) -> bool {
    only_show_latest
}

/// Auto-refresh selects, one per feed category in order, sharing
/// the same interval values (caller-supplied).
pub const AUTO_REFRESH_FEEDS: [(&str, &str, &str); 4] = [
    (
        "subscriptionFeedAutoRefreshInterval",
        "Global.Videos",
        "video",
    ),
    (
        "subscriptionShortsAutoRefreshInterval",
        "Global.Shorts",
        "clapperboard",
    ),
    (
        "subscriptionLiveAutoRefreshInterval",
        "Global.Live",
        "tower-broadcast",
    ),
    (
        "subscriptionPostsAutoRefreshInterval",
        "Global.Posts",
        "message",
    ),
];

/// Feed categories always listed for the New feed, and every
/// content type it can ever show.
pub const FEED_CATEGORIES: [&str; 4] = ["videos", "shorts", "live", "posts"];
pub const ALL_CONTENT_TYPES: [&str; 6] =
    ["videos", "shorts", "live", "posts", "platforms", "feeds"];

/// Types listed right now: the categories, plus `platforms` once
/// the user follows other-platform channels, plus `feeds` when
/// yt-dlp is supported and RSS feeds are enabled (RSS items open
/// through yt-dlp).
pub fn new_feed_type_values(
    followed_platform_channels: usize,
    supports_yt_dlp: bool,
    rss_feeds_enabled: bool,
) -> Vec<&'static str> {
    let mut values: Vec<&'static str> = FEED_CATEGORIES.to_vec();
    if followed_platform_channels > 0 {
        values.push("platforms");
    }
    if supports_yt_dlp && rss_feeds_enabled {
        values.push("feeds");
    }
    values
}

/// Label key per type.
pub fn new_feed_type_label_key(feed_type: &str) -> Option<&'static str> {
    Some(match feed_type {
        "videos" => "Global.Videos",
        "shorts" => "Global.Shorts",
        "live" => "Global.Live",
        "posts" => "Global.Posts",
        "platforms" => "Subscriptions.Platforms.Tab",
        "feeds" => "Subscriptions.RSS Feeds.Tab",
        _ => return None,
    })
}

/// Checked types: listed types that are currently shown in the
/// New feed (caller resolves shown-ness per type).
pub fn checked_new_feed_types<'a>(
    listed: &[&'a str],
    is_shown: impl Fn(&str) -> bool,
) -> Vec<&'a str> {
    listed.iter().copied().filter(|t| is_shown(t)).collect()
}

/// Excluded types to store after a checkbox change: listed types
/// are excluded when unchecked; types not listed right now keep
/// their previous choice.
pub fn excluded_after_change(
    listed: &[&str],
    checked: &[&str],
    was_shown: impl Fn(&str) -> bool,
) -> Vec<&'static str> {
    ALL_CONTENT_TYPES
        .iter()
        .copied()
        .filter(|feed_type| {
            if listed.contains(feed_type) {
                !checked.contains(feed_type)
            } else {
                !was_shown(feed_type)
            }
        })
        .collect()
}

/// The New feed needs at least one type with content, so when a
/// single shown type remains (hidden feeds don't count) it is
/// locked against unchecking.
pub fn locked_new_feed_types<'a>(checked: &[&'a str], hidden: &[&str]) -> Vec<&'a str> {
    let shown: Vec<&str> = checked
        .iter()
        .copied()
        .filter(|t| !hidden.contains(t))
        .collect();
    if shown.len() == 1 {
        shown
    } else {
        Vec::new()
    }
}

/// The type checkbox list shows only while the New feed is on.
/// Opening the profile manager routes to the profile settings.
pub fn new_feed_types_shown(show_new_feed: bool) -> bool {
    show_new_feed
}

pub const PROFILE_MANAGER_TARGET: &str = "profile";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn row_visibility() {
        assert!(closed_app_refresh_shown(false, false, true));
        assert!(closed_app_refresh_shown(true, false, false));
        assert!(!closed_app_refresh_shown(true, true, false));
        assert!(!closed_app_refresh_shown(false, false, false));
        assert!(pin_header_shown(false));
        assert!(!pin_header_shown(true));
        assert!(collaborations_shown(true));
        assert_eq!(SWITCH_ROWS.len(), 9);
        assert_eq!(
            AUTO_REFRESH_FEEDS[0].0,
            "subscriptionFeedAutoRefreshInterval"
        );
    }

    #[test]
    fn latest_limit() {
        assert_eq!(latest_max(false), 30);
        assert_eq!(latest_max(true), 15);
        assert!(latest_slider_shown(true));
        assert!(!latest_slider_shown(false));
        assert_eq!(std::hint::black_box(LATEST_MIN), 1);
        assert_eq!(std::hint::black_box(LATEST_STEP), 1);
    }

    #[test]
    fn new_feed_types() {
        assert_eq!(
            new_feed_type_values(0, false, false),
            FEED_CATEGORIES.to_vec()
        );
        assert_eq!(
            new_feed_type_values(2, true, true),
            ALL_CONTENT_TYPES.to_vec()
        );
        assert_eq!(
            new_feed_type_values(0, true, false),
            FEED_CATEGORIES.to_vec()
        );
        assert_eq!(
            new_feed_type_label_key("feeds"),
            Some("Subscriptions.RSS Feeds.Tab")
        );
        assert_eq!(new_feed_type_label_key("nope"), None);
        let listed = ["videos", "shorts", "live", "posts"];
        assert_eq!(
            checked_new_feed_types(&listed, |t| t != "shorts"),
            vec!["videos", "live", "posts"]
        );
        // Unlisted platforms/feeds keep their choice: platforms was
        // shown, feeds was not, so only feeds stays excluded.
        assert_eq!(
            excluded_after_change(&listed, &["videos", "live", "posts"], |t| t == "platforms"),
            vec!["shorts", "feeds"]
        );
        assert_eq!(
            locked_new_feed_types(&["videos", "shorts"], &["shorts"]),
            vec!["videos"]
        );
        assert!(locked_new_feed_types(&["videos", "shorts"], &[]).is_empty());
        assert!(locked_new_feed_types(&[], &[]).is_empty());
    }
}

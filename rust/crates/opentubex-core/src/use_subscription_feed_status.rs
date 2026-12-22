//! Port of the pure logic in
//! `src/renderer/composables/useSubscriptionFeedStatus.js`: the refresh
//! status a subscription feed tab shows in its header.
//!
//! Caller boundary: timestamps are JS numbers (`f64` milliseconds),
//! `None` is `null`/`undefined`; the caller reads the store getters named
//! by `feed_status_sources`, formats the chosen timestamp relatively and
//! supplies cache-entry timestamps (NaN for an invalid persisted date).

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SubscriptionFeed {
    Videos,
    Shorts,
    Live,
    Posts,
}

/// The store getters with a feed's refresh state, and the field of a
/// cache entry that holds its items.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FeedStatusSources {
    pub last_refresh: &'static str,
    pub next_auto_refresh: &'static str,
    pub auto_refresh_interval: &'static str,
    pub entries: &'static str,
}

pub fn feed_status_sources(feed: SubscriptionFeed) -> FeedStatusSources {
    match feed {
        SubscriptionFeed::Videos => FeedStatusSources {
            last_refresh: "getSubscriptionFeedLastRefreshTimestamp",
            next_auto_refresh: "getSubscriptionFeedNextAutoRefreshTimestamp",
            auto_refresh_interval: "getSubscriptionFeedAutoRefreshInterval",
            entries: "videos",
        },
        SubscriptionFeed::Shorts => FeedStatusSources {
            last_refresh: "getSubscriptionShortsLastRefreshTimestamp",
            next_auto_refresh: "getSubscriptionShortsNextAutoRefreshTimestamp",
            auto_refresh_interval: "getSubscriptionShortsAutoRefreshInterval",
            entries: "videos",
        },
        SubscriptionFeed::Live => FeedStatusSources {
            last_refresh: "getSubscriptionLiveLastRefreshTimestamp",
            next_auto_refresh: "getSubscriptionLiveNextAutoRefreshTimestamp",
            auto_refresh_interval: "getSubscriptionLiveAutoRefreshInterval",
            entries: "videos",
        },
        SubscriptionFeed::Posts => FeedStatusSources {
            last_refresh: "getSubscriptionPostsLastRefreshTimestamp",
            next_auto_refresh: "getSubscriptionPostsNextAutoRefreshTimestamp",
            auto_refresh_interval: "getSubscriptionPostsAutoRefreshInterval",
            entries: "posts",
        },
    }
}

/// A refresh of this feed, or an import into it, is running.
pub fn is_refresh_or_import_active(
    feed: SubscriptionFeed,
    refresh_in_progress: bool,
    refresh_tab: Option<SubscriptionFeed>,
    import_tab: Option<SubscriptionFeed>,
) -> bool {
    (refresh_in_progress && refresh_tab == Some(feed)) || import_tab == Some(feed)
}

/// Whether every active channel has a cache entry with items. A group
/// can leave no channels for this feed, which has nothing to fetch, so
/// an empty list counts as present. `cache_entry_has_items` holds one
/// flag per cache entry (`entry[entries] != null`).
pub fn cache_for_all_active_channels_present(
    active_channel_count: usize,
    cache_entry_has_items: &[bool],
) -> bool {
    if active_channel_count == 0 {
        return true;
    }
    if cache_entry_has_items.len() < active_channel_count {
        return false;
    }
    cache_entry_has_items.iter().all(|has_items| *has_items)
}

/// What the last-refresh label shows.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum LastRefresh {
    /// An empty label.
    Empty,
    /// Keep the previous label, avoiding a cache scan mid-refresh.
    Previous,
    /// Format this timestamp relatively.
    Timestamp(f64),
}

#[derive(Debug, Clone, Copy)]
pub struct LastRefreshInput<'a> {
    pub channel_count: usize,
    /// The channel list is the same object as last time.
    pub same_channels: bool,
    /// A previous label exists (`previous !== undefined`).
    pub has_previous: bool,
    pub refresh_or_import_active: bool,
    /// When this tab last refreshed the feed from remote.
    pub last_remote_refresh_success: Option<f64>,
    /// The stored last-refresh getter value.
    pub stored_last_refresh: Option<f64>,
    pub cache_present: bool,
    pub cache_entry_timestamps: &'a [f64],
}

fn js_max(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else if a > b {
        a
    } else {
        b
    }
}

/// The timestamp behind the last-refresh label, following the source's
/// branch order.
pub fn last_refresh(input: LastRefreshInput<'_>) -> LastRefresh {
    // A feed without channels has nothing that could be updated, even
    // though refreshing it completes.
    if input.channel_count == 0 {
        return LastRefresh::Empty;
    }
    // Cache is not ready when data is just loaded from remote. A later
    // refresh elsewhere, such as an imported closed-app one, completes
    // the feed too. A falsy remote timestamp (null, 0, NaN) skips this.
    if let Some(remote) = input.last_remote_refresh_success {
        if remote != 0.0 && !remote.is_nan() {
            return LastRefresh::Timestamp(js_max(
                remote,
                input.stored_last_refresh.unwrap_or(0.0),
            ));
        }
    }
    // Avoid scanning every channel's cache entry on every channel update
    // during a refresh, unless another profile or group shows other
    // channels.
    if input.refresh_or_import_active && input.has_previous && input.same_channels {
        return LastRefresh::Previous;
    }
    if !input.cache_present || input.cache_entry_timestamps.is_empty() {
        return LastRefresh::Empty;
    }
    // Closed-app refreshes skip unchanged channels, so their cache
    // entries keep the previous fetch time while the completed refresh
    // is newer. An invalid persisted date (NaN) compares false instead
    // of hiding valid ones.
    let mut latest = input.stored_last_refresh.unwrap_or(0.0);
    for timestamp in input.cache_entry_timestamps {
        if *timestamp > latest {
            latest = *timestamp;
        }
    }
    if latest == 0.0 {
        LastRefresh::Empty
    } else {
        LastRefresh::Timestamp(latest)
    }
}

/// JS `parseInt(value, 10)`: leading whitespace and sign, then digits;
/// anything else (including a hex prefix past the `0`) stops the parse.
/// `None` is NaN.
pub fn parse_js_int(value: &str) -> Option<f64> {
    let text = value.trim_start();
    let (sign, digits) = match text.strip_prefix('-') {
        Some(rest) => (-1.0, rest),
        None => (1.0, text.strip_prefix('+').unwrap_or(text)),
    };
    let digit_count = digits.chars().take_while(|c| c.is_ascii_digit()).count();
    if digit_count == 0 {
        return None;
    }
    digits[..digit_count]
        .parse::<f64>()
        .ok()
        .map(|parsed| sign * parsed)
}

/// The next automatic refresh, or `None` when the feed does not refresh
/// automatically: no timestamp (null, 0 or NaN) or a non-positive or
/// unparseable interval.
pub fn next_auto_refresh(timestamp: Option<f64>, interval: &str) -> Option<f64> {
    let timestamp = timestamp?;
    if timestamp == 0.0 || timestamp.is_nan() {
        return None;
    }
    match parse_js_int(interval) {
        Some(interval) if interval > 0.0 => Some(timestamp),
        _ => None,
    }
}

/// The RSS/platform feed variant: the next refresh only counts while the
/// auto-refresh interval is positive (0 while it does not refresh
/// automatically; NaN is not positive).
pub fn feed_next_auto_refresh(next_auto_refresh: Option<f64>, interval: f64) -> Option<f64> {
    if interval > 0.0 {
        next_auto_refresh
    } else {
        None
    }
}

/// The RSS/platform last-refresh label is empty only for `null`; a 0
/// timestamp still formats.
pub fn feed_last_refresh_shown(last_refresh: Option<f64>) -> bool {
    last_refresh.is_some()
}

#[cfg(test)]
mod tests {
    use super::*;
    use SubscriptionFeed::*;

    fn base_input<'a>() -> LastRefreshInput<'a> {
        LastRefreshInput {
            channel_count: 2,
            same_channels: true,
            has_previous: true,
            refresh_or_import_active: false,
            last_remote_refresh_success: None,
            stored_last_refresh: None,
            cache_present: true,
            cache_entry_timestamps: &[100.0, 200.0],
        }
    }

    #[test]
    fn sources_per_feed() {
        assert_eq!(feed_status_sources(Videos).entries, "videos");
        assert_eq!(feed_status_sources(Posts).entries, "posts");
        assert_eq!(
            feed_status_sources(Live).last_refresh,
            "getSubscriptionLiveLastRefreshTimestamp"
        );
        assert_eq!(
            feed_status_sources(Shorts).auto_refresh_interval,
            "getSubscriptionShortsAutoRefreshInterval"
        );
    }

    #[test]
    fn refresh_or_import_activity() {
        assert!(is_refresh_or_import_active(
            Videos,
            true,
            Some(Videos),
            None
        ));
        assert!(!is_refresh_or_import_active(
            Videos,
            false,
            Some(Videos),
            None
        ));
        assert!(!is_refresh_or_import_active(Videos, true, Some(Live), None));
        assert!(is_refresh_or_import_active(
            Videos,
            false,
            None,
            Some(Videos)
        ));
        assert!(!is_refresh_or_import_active(Videos, false, None, None));
    }

    #[test]
    fn cache_presence() {
        assert!(cache_for_all_active_channels_present(0, &[]));
        assert!(cache_for_all_active_channels_present(0, &[false]));
        assert!(!cache_for_all_active_channels_present(2, &[true]));
        assert!(!cache_for_all_active_channels_present(2, &[true, false]));
        assert!(cache_for_all_active_channels_present(2, &[true, true]));
        // Extra entries are all checked, as with `every`.
        assert!(!cache_for_all_active_channels_present(1, &[true, false]));
    }

    #[test]
    fn last_refresh_without_channels_is_empty() {
        let mut input = base_input();
        input.channel_count = 0;
        input.last_remote_refresh_success = Some(500.0);
        assert_eq!(last_refresh(input), LastRefresh::Empty);
    }

    #[test]
    fn last_refresh_remote_wins_over_cache() {
        let mut input = base_input();
        input.last_remote_refresh_success = Some(150.0);
        input.stored_last_refresh = Some(300.0);
        assert_eq!(last_refresh(input), LastRefresh::Timestamp(300.0));
        input.stored_last_refresh = None;
        assert_eq!(last_refresh(input), LastRefresh::Timestamp(150.0));
        // Falsy remote timestamps fall through to the cache scan.
        input.last_remote_refresh_success = Some(0.0);
        assert_eq!(last_refresh(input), LastRefresh::Timestamp(200.0));
        input.last_remote_refresh_success = Some(f64::NAN);
        assert_eq!(last_refresh(input), LastRefresh::Timestamp(200.0));
    }

    #[test]
    fn last_refresh_keeps_previous_during_refresh() {
        let mut input = base_input();
        input.refresh_or_import_active = true;
        assert_eq!(last_refresh(input), LastRefresh::Previous);
        input.same_channels = false;
        assert_eq!(last_refresh(input), LastRefresh::Timestamp(200.0));
        input.same_channels = true;
        input.has_previous = false;
        assert_eq!(last_refresh(input), LastRefresh::Timestamp(200.0));
    }

    #[test]
    fn last_refresh_cache_scan() {
        let mut input = base_input();
        input.cache_present = false;
        assert_eq!(last_refresh(input), LastRefresh::Empty);
        input.cache_present = true;
        input.cache_entry_timestamps = &[];
        assert_eq!(last_refresh(input), LastRefresh::Empty);
        // The stored refresh can be newer than every cache entry.
        input.cache_entry_timestamps = &[100.0, f64::NAN, 50.0];
        input.stored_last_refresh = Some(400.0);
        assert_eq!(last_refresh(input), LastRefresh::Timestamp(400.0));
        // Nothing ever refreshed: 0 means an empty label.
        input.stored_last_refresh = None;
        input.cache_entry_timestamps = &[0.0, f64::NAN];
        assert_eq!(last_refresh(input), LastRefresh::Empty);
    }

    #[test]
    fn parse_js_int_semantics() {
        assert_eq!(parse_js_int("3600"), Some(3600.0));
        assert_eq!(parse_js_int("  -12abc"), Some(-12.0));
        assert_eq!(parse_js_int("+7.9"), Some(7.0));
        assert_eq!(parse_js_int("0x10"), Some(0.0));
        assert_eq!(parse_js_int("1e3"), Some(1.0));
        assert_eq!(parse_js_int(""), None);
        assert_eq!(parse_js_int("abc"), None);
        assert_eq!(parse_js_int("-"), None);
    }

    #[test]
    fn next_auto_refresh_gating() {
        assert_eq!(next_auto_refresh(Some(1000.0), "3600"), Some(1000.0));
        assert_eq!(next_auto_refresh(None, "3600"), None);
        assert_eq!(next_auto_refresh(Some(0.0), "3600"), None);
        assert_eq!(next_auto_refresh(Some(1000.0), "0"), None);
        assert_eq!(next_auto_refresh(Some(1000.0), "-5"), None);
        assert_eq!(next_auto_refresh(Some(1000.0), "never"), None);
        assert_eq!(feed_next_auto_refresh(Some(1000.0), 60.0), Some(1000.0));
        assert_eq!(feed_next_auto_refresh(Some(1000.0), 0.0), None);
        assert_eq!(feed_next_auto_refresh(Some(1000.0), f64::NAN), None);
        assert!(feed_last_refresh_shown(Some(0.0)));
        assert!(!feed_last_refresh_shown(None));
    }
}

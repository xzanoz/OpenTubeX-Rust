//! Pure decisions of `src/renderer/helpers/subscriptions.js`.
//!
//! Caller boundary: store access, fetching, RSS parsing, refresh locks,
//! events, toasts and timers stay with the caller. It hands in channel ids,
//! response statuses, timestamps and refresh flags.

pub const AUTO_REFRESH_TOAST_DURATION_MS: u64 = 5000;
pub const SUBSCRIPTION_REFRESH_CHANNEL_EVENT: &str = "opentubex-subscription-refresh-channel";
pub const SUBSCRIPTION_REFRESH_CANCELLED_EVENT: &str = "opentubex-subscription-refresh-cancelled";
pub const SUBSCRIPTION_REFRESH_COMPLETED_EVENT: &str = "opentubex-subscription-refresh-completed";
pub const SUBSCRIPTION_REFRESH_FINISHED_EVENT: &str = "opentubex-subscription-refresh-finished";
pub const SUBSCRIPTION_REFRESH_LOCK_NAME: &str = "opentubex-subscription-refresh";
pub const SUBSCRIPTION_REFRESH_PROGRESS_EVENT: &str = "opentubex-subscription-refresh-progress";
pub const SUBSCRIPTION_REFRESH_STARTED_EVENT: &str = "opentubex-subscription-refresh-started";
pub const SUBSCRIPTION_REFRESH_RESERVED_EVENT: &str = "opentubex-subscription-refresh-reserved";
pub const SUBSCRIPTION_REFRESH_CANCEL_STORAGE_KEY: &str =
    "opentubex.subscriptionAutoRefresh.cancel";
pub const SUBSCRIPTION_FETCH_BATCH_SIZE: usize = 80;
pub const SUBSCRIPTION_FETCH_BATCH_DELAY_MS: f64 = 2000.0;
pub const RSS_ENRICHMENT_CONCURRENCY: usize = 3;
pub const RSS_ENRICHMENT_TIMEOUT_MS: u64 = 15_000;
pub const COLLABORATION_CHECK_CONCURRENCY: usize = 2;
pub const COLLABORATION_CHECK_TIMEOUT_MS: u64 = 30_000;
pub const YOUTUBE_FEED_PAUSE_MS: i64 = 15 * 60 * 1000;
pub const YOUTUBE_FEED_OUTAGE_FAILURES: u32 = 3;
pub const FEED_TABS: [&str; 4] = ["videos", "shorts", "live", "posts"];

/// Fewer concurrent fetches on mobile WebViews keep touch input smooth.
pub fn subscription_fetch_concurrency(is_capacitor: bool) -> usize {
    if is_capacitor {
        4
    } else {
        8
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FeedPauseState {
    pub paused_until_ms: i64,
    pub consecutive_failures: u32,
}
/// YouTube feed health after one response. A 404 only counts as an outage
/// for channel feeds; playlist feeds of tabs a channel lacks are missing.
/// Rate limits pause at once, outages after repeated failures.
pub fn feed_pause_after_response(
    state: FeedPauseState,
    status: u16,
    query_is_channel_feed: bool,
    now_ms: i64,
) -> FeedPauseState {
    if (200..300).contains(&status) {
        return FeedPauseState {
            consecutive_failures: 0,
            ..state
        };
    }
    let outage_failure = status >= 500 || (status == 404 && query_is_channel_feed);
    let failures = if outage_failure {
        state.consecutive_failures + 1
    } else {
        state.consecutive_failures
    };
    if status == 429 || (outage_failure && failures >= YOUTUBE_FEED_OUTAGE_FAILURES) {
        FeedPauseState {
            paused_until_ms: now_ms + YOUTUBE_FEED_PAUSE_MS,
            consecutive_failures: 0,
        }
    } else {
        FeedPauseState {
            consecutive_failures: failures,
            ..state
        }
    }
}
pub fn feeds_paused(state: FeedPauseState, now_ms: i64) -> bool {
    now_ms < state.paused_until_ms
}

/// Only the requested channels, or all of them when no list was given.
pub fn only_requested_channels<'a>(
    channel_ids: &[&'a str],
    requested: Option<&[&str]>,
) -> Vec<&'a str> {
    match requested {
        None => channel_ids.to_vec(),
        Some(requested) => channel_ids
            .iter()
            .copied()
            .filter(|id| requested.contains(id))
            .collect(),
    }
}

/// Posts are never downloaded, so their refresh skips download channels.
pub fn includes_download_channels(feed: &str) -> bool {
    feed != "posts"
}

/// An empty refresh only completes; starting would show progress and, on
/// Android, a notification for nothing. Completion fires only when the
/// whole feed was asked for, not a named subset.
pub fn empty_refresh_completes(channel_count: usize, requested_subset: bool) -> bool {
    channel_count == 0 && !requested_subset
}
/// Partial refreshes do not count as a refresh of the feed.
pub fn refresh_completion_announced(partial: bool) -> bool {
    !partial
}

/// Pause between batches, in proportion to channels fetched in full.
pub fn batch_delay_ms(fetched_in_batch: usize) -> f64 {
    if fetched_in_batch == 0 {
        0.0
    } else {
        SUBSCRIPTION_FETCH_BATCH_DELAY_MS
            * (fetched_in_batch as f64 / SUBSCRIPTION_FETCH_BATCH_SIZE as f64).min(1.0)
    }
}
pub fn refresh_progress_percent(settled: usize, total: usize) -> f64 {
    if total == 0 {
        0.0
    } else {
        settled as f64 / total as f64 * 100.0
    }
}
/// Batch slices of a channel list, as (start, end) ranges.
pub fn batch_ranges(total: usize) -> Vec<(usize, usize)> {
    let mut ranges = Vec::new();
    let mut start = 0;
    while start < total {
        let end = (start + SUBSCRIPTION_FETCH_BATCH_SIZE).min(total);
        ranges.push((start, end));
        start = end;
    }
    ranges
}

/// Cancellation marker other tabs watch in storage.
pub fn cancel_storage_value(now_ms: i64, cancel_count: u64) -> String {
    format!("{now_ms}-{cancel_count}")
}

/// Routine fallback notices stay quiet during bulk refreshes.
pub fn fallback_toast_shown(refresh_active: bool) -> bool {
    !refresh_active
}

/// Whether a channel error is hidden from the user and worth a toast: in
/// the active profile, listed for its feed, still recorded, not shown.
pub fn error_needs_toast(
    in_active_profile: bool,
    listed_for_feed: bool,
    still_recorded: bool,
    already_shown: bool,
) -> bool {
    in_active_profile && listed_for_feed && still_recorded && !already_shown
}

/// Feed tab named in the subscriptions route for an error-box jump.
pub fn error_route_tab(feed: &str) -> &str {
    if feed == "posts" {
        "community"
    } else {
        feed
    }
}

/// Channel label in error diagnostics.
pub fn channel_label(name: Option<&str>, id: &str) -> String {
    match name.filter(|name| !name.is_empty()) {
        Some(name) => format!("{name} ({id})"),
        None => id.to_string(),
    }
}

/// Faster-refresh omission applies only to automatic local-API refreshes.
pub fn omit_recently_fetched_applies(
    automatic: bool,
    fast_refresh_enabled: bool,
    supports_local_api: bool,
    uses_invidious: bool,
) -> bool {
    automatic && fast_refresh_enabled && supports_local_api && !uses_invidious
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn feed_pause_rules() {
        let state = FeedPauseState {
            paused_until_ms: 0,
            consecutive_failures: 2,
        };
        let paused = feed_pause_after_response(state, 503, true, 1000);
        assert_eq!(paused.paused_until_ms, 1000 + YOUTUBE_FEED_PAUSE_MS);
        assert!(feeds_paused(paused, 2000));
        let playlist_404 = feed_pause_after_response(state, 404, false, 1000);
        assert_eq!(playlist_404.consecutive_failures, 2);
        assert_eq!(playlist_404.paused_until_ms, 0);
        let rate_limited = feed_pause_after_response(state, 429, false, 1000);
        assert!(rate_limited.paused_until_ms > 1000);
        let recovered = feed_pause_after_response(state, 200, true, 1000);
        assert_eq!(recovered.consecutive_failures, 0);
    }

    #[test]
    fn channel_selection_and_batches() {
        assert_eq!(
            only_requested_channels(&["a", "b", "c"], Some(&["c", "a"])),
            ["a", "c"]
        );
        assert_eq!(only_requested_channels(&["a"], None), ["a"]);
        assert!(includes_download_channels("videos"));
        assert!(!includes_download_channels("posts"));
        assert!(empty_refresh_completes(0, false));
        assert!(!empty_refresh_completes(0, true));
        assert!(!refresh_completion_announced(true));
        assert_eq!(batch_delay_ms(0), 0.0);
        assert_eq!(batch_delay_ms(40), 1000.0);
        assert_eq!(batch_delay_ms(160), 2000.0);
        assert_eq!(refresh_progress_percent(1, 4), 25.0);
        assert_eq!(batch_ranges(170), [(0, 80), (80, 160), (160, 170)]);
        assert_eq!(subscription_fetch_concurrency(true), 4);
        assert_eq!(subscription_fetch_concurrency(false), 8);
    }

    #[test]
    fn notices_and_labels() {
        assert_eq!(cancel_storage_value(123, 4), "123-4");
        assert!(!fallback_toast_shown(true));
        assert!(error_needs_toast(true, true, true, false));
        assert!(!error_needs_toast(true, true, true, true));
        assert_eq!(error_route_tab("posts"), "community");
        assert_eq!(error_route_tab("live"), "live");
        assert_eq!(channel_label(Some("Chan"), "UC1"), "Chan (UC1)");
        assert_eq!(channel_label(None, "UC1"), "UC1");
        assert!(omit_recently_fetched_applies(true, true, true, false));
        assert!(!omit_recently_fetched_applies(true, true, true, true));
    }
}

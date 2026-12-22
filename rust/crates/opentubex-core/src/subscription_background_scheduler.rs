//! The scheduling rules of background subscription refresh
//! (`src/main/subscriptionBackgroundScheduler.js`), independent
//! of renderer timers and visibility.
//!
//! Caller boundary: fetching channels, saving results, aborting
//! a run, and the clock stay with the caller. There is no
//! JavaScript unit test for this scheduler, so the tests below
//! follow its rules. Preserved quirks: a channel that fails is
//! retried once after the others, except one YouTube reports as
//! gone or rate limits, and a failed feed's next deadline is the
//! sooner of its interval and five minutes.

/// Feed types refreshed, in order.
pub const FEED_TYPES: [&str; 4] = ["videos", "shorts", "live", "posts"];

/// Channels fetched at once, bounding concurrent HTTP and
/// memory while each response is shared across profiles.
pub const FETCH_CHUNK: usize = 4;

/// The longest wait before a failed feed is due again.
pub const FAILED_RETRY_CAP_MS: i64 = 300_000;

/// The diagnostic category naming a feed type.
pub fn feed_category(feed_type: &str) -> Option<&'static str> {
    match feed_type {
        "videos" => Some("subscription videos"),
        "shorts" => Some("subscription Shorts"),
        "live" => Some("subscription live streams"),
        "posts" => Some("subscription posts"),
        _ => None,
    }
}

/// The deadline key for a profile's feed.
pub fn feed_key(profile_id: &str, feed_type: &str) -> String {
    format!("{profile_id}:{feed_type}")
}

/// Whether a profile feed is scheduled at all: a positive finite
/// interval and at least one channel.
pub fn feed_is_scheduled(interval_ms: f64, channel_count: usize) -> bool {
    interval_ms.is_finite() && interval_ms > 0.0 && channel_count > 0
}

/// The deadline a feed gets on configure: pushed a full interval
/// out when its interval changed (or it is new), kept when the
/// same interval is configured again.
pub fn configured_deadline(
    previous_interval_ms: Option<i64>,
    interval_ms: i64,
    previous_deadline_ms: Option<i64>,
    now_ms: i64,
) -> i64 {
    if previous_interval_ms == Some(interval_ms) {
        previous_deadline_ms.unwrap_or(now_ms + interval_ms)
    } else {
        now_ms + interval_ms
    }
}

/// The deadline after a foreground completion: the later of the
/// standing deadline and one interval past the completion, and
/// only for a scheduled feed with a finite timestamp.
pub fn completed_deadline(
    scheduled: bool,
    timestamp_ms: Option<i64>,
    interval_ms: i64,
    standing_deadline_ms: Option<i64>,
) -> Option<i64> {
    let timestamp = timestamp_ms.filter(|_| scheduled)?;
    Some(
        standing_deadline_ms
            .unwrap_or(0)
            .max(timestamp + interval_ms),
    )
}

/// Whether a tick runs: backgrounded, configured, and no run
/// already active.
pub fn tick_runs(background: bool, active: bool, configured: bool) -> bool {
    background && !active && configured
}

/// Whether a feed is due at a moment.
pub fn feed_is_due(deadline_ms: i64, now_ms: i64) -> bool {
    deadline_ms <= now_ms
}

/// Channel IDs shared across due profiles, deduplicated in
/// first-seen order so each response is fetched once.
pub fn shared_channel_ids<'a>(profiles: &[&[&'a str]]) -> Vec<&'a str> {
    let mut ids: Vec<&str> = Vec::new();
    for profile in profiles {
        for id in *profile {
            if !ids.contains(id) {
                ids.push(id);
            }
        }
    }
    ids
}

/// Whether a failed channel is fetched again after the others:
/// errors such as HTTP 404 or 500 often go away on their own,
/// but a channel YouTube reports as gone fails again, and so
/// does one it rate limits, as retrying keeps the limit going.
pub fn retry_after_others(
    retry_pass_allowed: bool,
    channel_unavailable: bool,
    status: Option<u16>,
) -> bool {
    retry_pass_allowed && !channel_unavailable && status != Some(429)
}

/// The deadline a feed gets after a run: a full interval out, or
/// the sooner retry cap when it failed.
pub fn next_deadline(now_ms: i64, interval_ms: i64, failed: bool) -> i64 {
    let wait = if failed {
        interval_ms.min(FAILED_RETRY_CAP_MS)
    } else {
        interval_ms
    };
    now_ms + wait
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn feed_types_have_diagnostic_categories() {
        assert_eq!(feed_category("videos"), Some("subscription videos"));
        assert_eq!(feed_category("shorts"), Some("subscription Shorts"));
        assert_eq!(feed_category("live"), Some("subscription live streams"));
        assert_eq!(feed_category("posts"), Some("subscription posts"));
        assert_eq!(feed_category("community"), None);
        assert_eq!(FEED_TYPES.len(), 4);
    }

    #[test]
    fn only_positive_intervals_with_channels_schedule() {
        assert!(feed_is_scheduled(3_600_000.0, 2));
        assert!(!feed_is_scheduled(0.0, 2));
        assert!(!feed_is_scheduled(-5.0, 2));
        assert!(!feed_is_scheduled(f64::NAN, 2));
        assert!(!feed_is_scheduled(f64::INFINITY, 2));
        assert!(!feed_is_scheduled(3_600_000.0, 0));
    }

    #[test]
    fn deadlines_move_only_when_the_interval_changes() {
        // New feed, and changed interval: a full interval out.
        assert_eq!(configured_deadline(None, 1000, None, 500), 1500);
        assert_eq!(configured_deadline(Some(500), 1000, Some(900), 500), 1500);
        // Same interval again: the standing deadline stands.
        assert_eq!(configured_deadline(Some(1000), 1000, Some(900), 500), 900);
    }

    #[test]
    fn completions_push_the_deadline_out_not_back() {
        assert_eq!(
            completed_deadline(true, Some(2000), 1000, Some(2500)),
            Some(3000)
        );
        assert_eq!(
            completed_deadline(true, Some(2000), 1000, Some(4000)),
            Some(4000)
        );
        assert_eq!(completed_deadline(true, Some(2000), 1000, None), Some(3000));
        // Unscheduled feeds and non-finite timestamps are ignored.
        assert_eq!(completed_deadline(false, Some(2000), 1000, None), None);
        assert_eq!(completed_deadline(true, None, 1000, None), None);
    }

    #[test]
    fn ticks_need_background_configuration_and_no_active_run() {
        assert!(tick_runs(true, false, true));
        assert!(!tick_runs(false, false, true));
        assert!(!tick_runs(true, true, true));
        assert!(!tick_runs(true, false, false));
    }

    #[test]
    fn due_feeds_share_each_channel_once() {
        assert!(feed_is_due(1000, 1000));
        assert!(!feed_is_due(1001, 1000));
        let shared = shared_channel_ids(&[&["a", "b"], &["b", "c"], &["a"]]);
        assert_eq!(shared, ["a", "b", "c"]);
        assert_eq!(feed_key("profile-1", "shorts"), "profile-1:shorts");
    }

    #[test]
    fn gone_and_rate_limited_channels_are_not_retried() {
        assert!(retry_after_others(true, false, Some(500)));
        assert!(retry_after_others(true, false, None));
        assert!(!retry_after_others(true, true, Some(404)));
        assert!(!retry_after_others(true, false, Some(429)));
        assert!(!retry_after_others(false, false, Some(500)));
    }

    #[test]
    fn failed_feeds_retry_within_five_minutes() {
        assert_eq!(next_deadline(1000, 3_600_000, false), 3_601_000);
        assert_eq!(next_deadline(1000, 3_600_000, true), 301_000);
        // An interval already under the cap stays itself.
        assert_eq!(next_deadline(1000, 60_000, true), 61_000);
    }
}

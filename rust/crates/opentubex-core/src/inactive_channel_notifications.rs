//! Inactive channel and feed notifications, ported from
//! `src/renderer/helpers/inactiveChannelNotifications.js`.
//!
//! Caller boundary: Vue `watch`, timers, `localStorage`, i18n, the
//! store, toasts and the last-upload loaders stay with the caller,
//! which passes their values in and performs the effects. The
//! `isInactive` formula from helpers/lastUploads.js is reproduced
//! because `findNewlyInactive` depends on it. No JS unit test covers
//! this module; the tests below come from the source branches.

/// The local storage key holding the last upload each inactive channel
/// or feed was notified about, by key.
pub const STORAGE_KEY: &str = "inactiveChannelsNotified";

/// How often the checks repeat while the setting is on: six hours.
pub const CHECK_INTERVAL_MS: i64 = 6 * 60 * 60 * 1000;

const DAY_MS: i64 = 24 * 60 * 60 * 1000;

/// Whether something that last published at `last_upload` counts as
/// inactive after `days` days. A missing last upload never does.
pub fn is_inactive(last_upload: Option<i64>, days: i64, now: i64) -> bool {
    match last_upload {
        Some(last_upload) => days > 0 && now - last_upload >= days * DAY_MS,
        None => false,
    }
}

/// The shape of the stored notified record after `JSON.parse`: only a
/// plain object is kept, anything else (or a parse failure, which the
/// caller reports as `Other`) starts empty.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StoredNotified {
    Record(Vec<(String, i64)>),
    /// `null`, an array, a non-object, or unparseable.
    Other,
}

pub fn load_notified(stored: StoredNotified) -> Vec<(String, i64)> {
    match stored {
        StoredNotified::Record(record) => record,
        StoredNotified::Other => Vec::new(),
    }
}

/// The result of [`find_newly_inactive`]: the keys to notify about,
/// and what to keep for the next check.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct NewlyInactive {
    pub newly: Vec<String>,
    pub keep: Vec<(String, i64)>,
}

/// The keys that became inactive since the last notification, and what
/// to keep for the next one: only the inactive keys, so that a channel
/// that uploads again is notified about when it stops again.
/// `last_uploads` keeps the caller's map order.
pub fn find_newly_inactive(
    last_uploads: &[(String, i64)],
    days: i64,
    notified: &[(String, i64)],
    now: i64,
) -> NewlyInactive {
    let mut result = NewlyInactive::default();
    for (key, last_upload) in last_uploads {
        if !is_inactive(Some(*last_upload), days, now) {
            continue;
        }
        result.keep.push((key.clone(), *last_upload));
        let already = notified
            .iter()
            .find(|(notified_key, _)| notified_key == key)
            .map(|(_, notified_upload)| *notified_upload);
        if already != Some(*last_upload) {
            result.newly.push(key.clone());
        }
    }
    result
}

/// The record stored after a check: the kept channels and feeds
/// together, feeds winning a shared key as the original's spread does.
pub fn notified_to_store(
    channel_keep: &[(String, i64)],
    feed_keep: &[(String, i64)],
) -> Vec<(String, i64)> {
    let mut stored: Vec<(String, i64)> = channel_keep.to_vec();
    for (key, last_upload) in feed_keep {
        match stored.iter_mut().find(|(stored_key, _)| stored_key == key) {
            Some(slot) => slot.1 = *last_upload,
            None => stored.push((key.clone(), *last_upload)),
        }
    }
    stored
}

/// Whether notifications are on; the desktop and mobile apps can turn
/// them off. Without notification history they are always on.
pub fn notifications_on(supports_notification_history: bool, notification_mode: &str) -> bool {
    !supports_notification_history || notification_mode != "off"
}

/// Whether a check proceeds at all: the setting is a positive number
/// of days, the subscription cache is ready, and notifications are on.
/// A fractional or missing setting is the caller's `days > 0` result;
/// `days` here is the whole-day value used for the comparisons.
pub fn check_may_run(days: i64, subscription_cache_ready: bool, notifications_on: bool) -> bool {
    days > 0 && subscription_cache_ready && notifications_on
}

/// Whether a check that waited for the loaders still notifies: the
/// setting did not change or stop meanwhile, and notifications stayed
/// on.
pub fn check_still_current(is_current: bool, notifications_on: bool) -> bool {
    is_current && notifications_on
}

/// The unique subscription channel ids, in first-seen order, as the
/// original's `[...new Set(...)]` gives.
pub fn unique_channel_ids(channel_ids: &[String]) -> Vec<String> {
    let mut unique: Vec<String> = Vec::new();
    for id in channel_ids {
        if !unique.contains(id) {
            unique.push(id.clone());
        }
    }
    unique
}

/// The storage key of a followed RSS feed in the notified record.
pub fn rss_feed_key(url: &str) -> String {
    format!("rss:{url}")
}

/// A notification to show, before i18n fills the title and body. The
/// caller translates `title_key`/`body_key` with `count` and the
/// formatted period, and records the notification with the toast.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InactiveNotification {
    pub kind: &'static str,
    pub path: &'static str,
    pub query: Vec<(&'static str, String)>,
    pub title_key: &'static str,
    pub body_key: &'static str,
    pub count: usize,
}

/// The notifications for one check: channels first, then feeds, each
/// only when something newly went inactive.
pub fn inactive_notifications(
    newly_inactive_channels: usize,
    newly_inactive_feeds: usize,
    days: i64,
) -> Vec<InactiveNotification> {
    let mut notifications = Vec::new();
    if newly_inactive_channels > 0 {
        notifications.push(InactiveNotification {
            kind: "channels-inactive",
            path: "/subscribedchannels",
            query: vec![("inactiveFor", days.to_string())],
            title_key: "Channels.Inactive Channels",
            body_key: "Channels.Inactive Notification",
            count: newly_inactive_channels,
        });
    }
    if newly_inactive_feeds > 0 {
        notifications.push(InactiveNotification {
            kind: "feeds-inactive",
            // The channel list shows only the inactive feeds.
            path: "/subscribedchannels",
            query: vec![
                ("platform", "rss".to_string()),
                ("inactiveFor", days.to_string()),
            ],
            title_key: "Subscriptions.RSS Feeds.Followed Feeds",
            body_key: "Subscriptions.RSS Feeds.Inactive Notification",
            count: newly_inactive_feeds,
        });
    }
    notifications
}

/// The watch value that (re)starts the checks: the chosen days while
/// notifications are on, the setting is positive and the cache is
/// ready, otherwise nothing. The caller watches this value; every
/// change clears the timer and bumps the generation, and a present
/// value runs a check now and every [`CHECK_INTERVAL_MS`].
pub fn watched_days(
    notifications_on: bool,
    days: i64,
    subscription_cache_ready: bool,
) -> Option<i64> {
    (notifications_on && days > 0 && subscription_cache_ready).then_some(days)
}

/// The generation counter that tells a running check whether the
/// setting changed or the checks stopped while it waited.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct CheckGeneration {
    generation: u64,
}

impl CheckGeneration {
    pub fn new() -> Self {
        Self::default()
    }

    /// A check starting now captures this; it is current until the
    /// next change or stop.
    pub fn current(&self) -> u64 {
        self.generation
    }

    pub fn is_current(&self, captured: u64) -> bool {
        captured == self.generation
    }

    /// The watched value changed, or the checks stopped: either way a
    /// running check is no longer current.
    pub fn invalidate(&mut self) {
        self.generation += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 100 * DAY_MS;

    fn pairs(values: &[(&str, i64)]) -> Vec<(String, i64)> {
        values
            .iter()
            .map(|(key, value)| (key.to_string(), *value))
            .collect()
    }

    #[test]
    fn inactivity_needs_a_last_upload_and_positive_days() {
        assert!(is_inactive(Some(NOW - 30 * DAY_MS), 30, NOW));
        assert!(!is_inactive(Some(NOW - 30 * DAY_MS + 1), 30, NOW));
        assert!(!is_inactive(None, 30, NOW));
        assert!(!is_inactive(Some(0), 0, NOW));
    }

    #[test]
    fn newly_inactive_notifies_once_per_last_upload() {
        let uploads = pairs(&[
            ("old", NOW - 40 * DAY_MS),
            ("recent", NOW - DAY_MS),
            ("older", NOW - 90 * DAY_MS),
        ]);
        let result = find_newly_inactive(&uploads, 30, &[], NOW);
        assert_eq!(result.newly, vec!["old", "older"]);
        // Only inactive keys are kept for the next check.
        assert_eq!(
            result.keep,
            pairs(&[("old", NOW - 40 * DAY_MS), ("older", NOW - 90 * DAY_MS)])
        );

        // Already notified about the same last upload: no repeat.
        let result = find_newly_inactive(&uploads, 30, &result.keep, NOW);
        assert!(result.newly.is_empty());

        // It uploaded again, then stopped: the new last upload notifies.
        let uploads = pairs(&[("old", NOW - 31 * DAY_MS)]);
        let notified = pairs(&[("old", NOW - 40 * DAY_MS)]);
        assert_eq!(
            find_newly_inactive(&uploads, 30, &notified, NOW).newly,
            vec!["old"]
        );
    }

    #[test]
    fn stored_record_must_be_a_plain_object() {
        assert_eq!(
            load_notified(StoredNotified::Record(pairs(&[("a", 1)]))),
            pairs(&[("a", 1)])
        );
        assert!(load_notified(StoredNotified::Other).is_empty());
    }

    #[test]
    fn stored_record_merges_channels_and_feeds() {
        let stored = notified_to_store(
            &pairs(&[("a", 1), ("rss:x", 2)]),
            &pairs(&[("rss:x", 3), ("rss:y", 4)]),
        );
        assert_eq!(stored, pairs(&[("a", 1), ("rss:x", 3), ("rss:y", 4)]));
        assert_eq!(
            rss_feed_key("https://example.com/feed"),
            "rss:https://example.com/feed"
        );
    }

    #[test]
    fn gates_follow_setting_cache_and_notifications() {
        assert!(notifications_on(false, "off"));
        assert!(notifications_on(true, "all"));
        assert!(!notifications_on(true, "off"));
        assert!(check_may_run(30, true, true));
        assert!(!check_may_run(0, true, true));
        assert!(!check_may_run(30, false, true));
        assert!(!check_may_run(30, true, false));
        assert!(check_still_current(true, true));
        assert!(!check_still_current(false, true));
        assert!(!check_still_current(true, false));
        assert_eq!(watched_days(true, 30, true), Some(30));
        assert_eq!(watched_days(false, 30, true), None);
        assert_eq!(watched_days(true, 0, true), None);
        assert_eq!(watched_days(true, 30, false), None);
    }

    #[test]
    fn channel_ids_dedupe_in_order() {
        let ids = vec!["a".to_string(), "b".to_string(), "a".to_string()];
        assert_eq!(unique_channel_ids(&ids), vec!["a", "b"]);
    }

    #[test]
    fn notifications_cover_channels_then_feeds() {
        assert!(inactive_notifications(0, 0, 30).is_empty());
        let both = inactive_notifications(2, 1, 30);
        assert_eq!(both.len(), 2);
        assert_eq!(both[0].kind, "channels-inactive");
        assert_eq!(both[0].query, vec![("inactiveFor", "30".to_string())]);
        assert_eq!(both[0].count, 2);
        assert_eq!(both[1].kind, "feeds-inactive");
        assert_eq!(
            both[1].query,
            vec![
                ("platform", "rss".to_string()),
                ("inactiveFor", "30".to_string())
            ]
        );
        assert_eq!(inactive_notifications(0, 3, 90).len(), 1);
    }

    #[test]
    fn generation_invalidates_running_checks() {
        let mut generation = CheckGeneration::new();
        let captured = generation.current();
        assert!(generation.is_current(captured));
        generation.invalidate();
        assert!(!generation.is_current(captured));
        assert!(generation.is_current(generation.current()));
    }
}

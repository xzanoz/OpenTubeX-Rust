//! Last-upload tracking, ported from `src/renderer/helpers/lastUploads.js`.
//!
//! Caller boundary: the Vuex subscription caches, the channel index,
//! the platform/RSS feed stores and their cache-loaded promises, and
//! `Intl.NumberFormat` stay with the caller. It converts a published
//! value to epoch milliseconds (`None` for anything that is neither a
//! number nor a `Date`, as the JS type check rejects it), supplies
//! platform channel keys, and formats the period unit returned here.
//! No JS unit test covers this module directly; the tests below cover
//! the branches of its source.

/// The periods without uploads that the inactivity filter and
/// notifications offer, in days.
pub const INACTIVITY_PERIODS: [i64; 5] = [30, 90, 180, 365, 730];

const DAY_MS: f64 = 24.0 * 60.0 * 60.0 * 1000.0;

/// Newest publication time per key, in first-recorded key order, as
/// the JS `Map` keeps it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LatestUploads {
    entries: Vec<(String, f64)>,
}

impl LatestUploads {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn get(&self, key: &str) -> Option<f64> {
        self.entries
            .iter()
            .find(|(known, _)| known == key)
            .map(|(_, time)| *time)
    }

    pub fn entries(&self) -> &[(String, f64)] {
        &self.entries
    }

    /// Records `published` for `key` when it is a usable past time and
    /// newer than what is known. Future, non-positive and non-finite
    /// times are ignored, as in the JS `record`.
    pub fn record(&mut self, key: &str, published: Option<f64>, now: f64) {
        let Some(time) = published else { return };
        if !time.is_finite() || time <= 0.0 || time > now {
            return;
        }
        match self.entries.iter_mut().find(|(known, _)| known == key) {
            Some((_, known_time)) => {
                if *known_time < time {
                    *known_time = time;
                }
            }
            None => self.entries.push((key.to_string(), time)),
        }
    }

    /// A subscription-cache video: collaborations and upcoming videos
    /// do not count as the channel's own last upload.
    pub fn record_youtube_video(
        &mut self,
        channel_id: &str,
        is_collaboration: bool,
        is_upcoming: bool,
        published: Option<f64>,
        now: f64,
    ) {
        if is_collaboration || is_upcoming {
            return;
        }
        self.record(channel_id, published, now);
    }
}

/// The last uploads of followed channels of other platforms, keyed by
/// the caller's platform channel key. A running stream counts, since
/// its recording is not among the videos yet; the caller passes live,
/// video and clip items together, in that order.
pub fn platform_last_uploads(
    items: impl IntoIterator<Item = (String, Option<f64>)>,
    now: f64,
) -> LatestUploads {
    let mut latest = LatestUploads::new();
    for (key, published) in items {
        latest.record(&key, published, now);
    }
    latest
}

/// The newest items of the followed RSS feeds, by feed URL.
pub fn rss_feed_last_items(
    items: impl IntoIterator<Item = (String, Option<f64>)>,
    now: f64,
) -> LatestUploads {
    platform_last_uploads(items, now)
}

/// Whether something that last published at `last_upload` counts as
/// inactive for a period of `days`.
pub fn is_inactive(last_upload: Option<f64>, days: f64, now: f64) -> bool {
    match last_upload {
        Some(last_upload) => days > 0.0 && now - last_upload >= days * DAY_MS,
        None => false,
    }
}

/// How recently something last published: within the shortest
/// inactivity period, within half a year, longer ago, or not known.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActivityLevel {
    Recent,
    Slowing,
    Inactive,
    Unknown,
}

impl ActivityLevel {
    pub fn as_str(self) -> &'static str {
        match self {
            ActivityLevel::Recent => "recent",
            ActivityLevel::Slowing => "slowing",
            ActivityLevel::Inactive => "inactive",
            ActivityLevel::Unknown => "unknown",
        }
    }
}

pub fn activity_level(last_upload: Option<f64>, now: f64) -> ActivityLevel {
    let Some(last_upload) = last_upload else {
        return ActivityLevel::Unknown;
    };
    if !is_inactive(Some(last_upload), INACTIVITY_PERIODS[0] as f64, now) {
        return ActivityLevel::Recent;
    }
    if is_inactive(Some(last_upload), INACTIVITY_PERIODS[2] as f64, now) {
        ActivityLevel::Inactive
    } else {
        ActivityLevel::Slowing
    }
}

/// A period of days as the inactivity options name it: the value and
/// unit the caller formats with `Intl.NumberFormat`, like 3 months.
pub fn inactivity_period_unit(days: i64) -> (i64, &'static str) {
    if days % 365 == 0 {
        (days / 365, "year")
    } else {
        // JavaScript `Math.round` rounds halves toward positive infinity.
        (((days as f64 / 30.0) + 0.5).floor() as i64, "month")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: f64 = 1_000_000_000_000.0;

    #[test]
    fn record_keeps_the_newest_usable_past_time() {
        let mut latest = LatestUploads::new();
        latest.record("a", Some(NOW - 10.0), NOW);
        latest.record("a", Some(NOW - 20.0), NOW);
        latest.record("a", Some(NOW - 5.0), NOW);
        latest.record("b", None, NOW);
        latest.record("b", Some(f64::NAN), NOW);
        latest.record("b", Some(f64::INFINITY), NOW);
        latest.record("b", Some(0.0), NOW);
        latest.record("b", Some(-1.0), NOW);
        latest.record("b", Some(NOW + 1.0), NOW);
        latest.record("b", Some(NOW), NOW);
        assert_eq!(latest.get("a"), Some(NOW - 5.0));
        assert_eq!(latest.get("b"), Some(NOW));
        assert_eq!(latest.get("missing"), None);
        // Updating a key keeps its first-recorded position.
        assert_eq!(latest.entries()[0].0, "a");
        assert_eq!(latest.entries()[1].0, "b");
    }

    #[test]
    fn youtube_videos_skip_collaborations_and_upcoming() {
        let mut latest = LatestUploads::new();
        latest.record_youtube_video("c", true, false, Some(NOW), NOW);
        latest.record_youtube_video("c", false, true, Some(NOW), NOW);
        assert_eq!(latest.get("c"), None);
        latest.record_youtube_video("c", false, false, Some(NOW - 1.0), NOW);
        assert_eq!(latest.get("c"), Some(NOW - 1.0));
    }

    #[test]
    fn platform_and_rss_items_fold_by_key() {
        let items = vec![
            ("k".to_string(), Some(NOW - 2.0)),
            ("k".to_string(), Some(NOW - 1.0)),
            ("x".to_string(), None),
        ];
        assert_eq!(
            platform_last_uploads(items.clone(), NOW).get("k"),
            Some(NOW - 1.0)
        );
        assert_eq!(rss_feed_last_items(items, NOW).entries().len(), 1);
    }

    #[test]
    fn inactivity_and_activity_levels() {
        let day = DAY_MS;
        assert!(!is_inactive(None, 30.0, NOW));
        assert!(!is_inactive(Some(NOW - 40.0 * day), 0.0, NOW));
        assert!(!is_inactive(Some(NOW - 40.0 * day), -1.0, NOW));
        assert!(!is_inactive(Some(f64::NAN), 30.0, NOW));
        assert!(is_inactive(Some(NOW - 30.0 * day), 30.0, NOW));
        assert!(!is_inactive(Some(NOW - 30.0 * day + 1.0), 30.0, NOW));

        assert_eq!(activity_level(None, NOW), ActivityLevel::Unknown);
        assert_eq!(activity_level(Some(NOW), NOW), ActivityLevel::Recent);
        assert_eq!(
            activity_level(Some(NOW - 90.0 * day), NOW),
            ActivityLevel::Slowing
        );
        assert_eq!(
            activity_level(Some(NOW - 180.0 * day), NOW),
            ActivityLevel::Inactive
        );
        assert_eq!(ActivityLevel::Slowing.as_str(), "slowing");
    }

    #[test]
    fn period_units_match_the_offered_periods() {
        assert_eq!(inactivity_period_unit(30), (1, "month"));
        assert_eq!(inactivity_period_unit(90), (3, "month"));
        assert_eq!(inactivity_period_unit(180), (6, "month"));
        assert_eq!(inactivity_period_unit(365), (1, "year"));
        assert_eq!(inactivity_period_unit(730), (2, "year"));
        assert_eq!(INACTIVITY_PERIODS, [30, 90, 180, 365, 730]);
    }
}

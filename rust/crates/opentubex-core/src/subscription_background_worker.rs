//! The bookkeeping rules of the background subscription worker
//! (`src/main/subscriptionBackgroundWorker.js`), which refreshes
//! feeds while the app is closed.
//!
//! Caller boundary: parent-port messaging, fetching, parsing
//! feeds, the thumbnail rule itself, and the scheduler stay with
//! the caller. There is no JavaScript unit test for this worker,
//! so the tests below follow its rules. Preserved quirks: Shorts
//! dates merge across runs because RSS lists fewer Shorts than
//! the playlist, keeping the newest hundred, and a configuration
//! identical to the last one is dropped by comparing its JSON.

/// How often the worker ticks its scheduler.
pub const TICK_INTERVAL_MS: u32 = 30_000;

/// Shorts publication dates kept per channel: the playlist, the
/// longest Shorts source, lists the newest hundred.
pub const SHORT_DATES_KEPT: usize = 100;

/// Operations the parent can ask for; anything else is an
/// unknown background operation.
pub const METHODS: [&str; 7] = [
    "processFeed",
    "configure",
    "configureUploads",
    "background",
    "completed",
    "next",
    "acknowledge",
];

/// Whether a requested operation exists.
pub fn is_known_method(method: &str) -> bool {
    METHODS.contains(&method)
}

/// Whether a configuration is applied: one whose JSON matches
/// the last applied configuration is dropped.
pub fn configuration_applies(previous_json: Option<&str>, next_json: &str) -> bool {
    previous_json != Some(next_json)
}

/// Whether upload notifications are armed: only an explicitly
/// enabled configuration keeps its channel list.
pub fn uploads_armed(enabled: bool) -> bool {
    enabled
}

/// Whether a channel's next Shorts refresh asks its Shorts tab
/// before the RSS feed and playlist, which are missing for
/// channels whose last refresh found none. Only a Shorts refresh
/// with parsed entries updates the mark.
pub fn without_shorts_after(marked: bool, feed_type: &str, entries: Option<usize>) -> bool {
    match entries {
        Some(count) if feed_type == "shorts" => count == 0,
        _ => marked,
    }
}

/// Whether the Shorts dates cached for a channel are handed to
/// the fetch: for the Shorts feed only. Without them, every
/// refresh that falls back to the undated Shorts playlist or tab
/// reloads a watch page per Short.
pub fn use_cached_short_dates(feed_type: &str) -> bool {
    feed_type == "shorts"
}

/// Merge cached Shorts dates with a refresh's entries: a fresh
/// date replaces the cached one for the same video, undated
/// entries are skipped, and the newest hundred survive, newest
/// first. Equal dates keep their earlier-seen order, as the
/// map and stable sort do.
pub fn merge_short_dates<'a>(
    cached: &[(&'a str, i64)],
    entries: &[(&'a str, Option<i64>)],
) -> Vec<(&'a str, i64)> {
    let mut merged: Vec<(&str, i64)> = cached.to_vec();
    for &(video_id, published) in entries {
        let Some(published) = published else { continue };
        match merged.iter_mut().find(|(id, _)| *id == video_id) {
            Some(slot) => slot.1 = published,
            None => merged.push((video_id, published)),
        }
    }
    merged.sort_by(|a, b| b.1.cmp(&a.1));
    merged.truncate(SHORT_DATES_KEPT);
    merged
}

/// Whether a feed's entries are reported for upload
/// notifications: the channel has them turned on for this feed
/// type. Other channels' feeds are not reported, as the notifier
/// would discard them.
pub fn report_uploads(
    armed: bool,
    channel_feed_types: Option<&[&str]>,
    feed_type: &str,
    entries_parsed: bool,
) -> bool {
    armed && entries_parsed && channel_feed_types.is_some_and(|types| types.contains(&feed_type))
}

/// Whether an entry is a thumbnail candidate: posts never are,
/// and entries whose kind is unknown wait for a later refresh
/// unless the rule takes every kind. The rule match itself is
/// the caller's.
pub fn thumbnail_candidate(
    feed_type: &str,
    entries_parsed: bool,
    include_videos: bool,
    include_livestreams: bool,
    unresolved: bool,
    rule_matches: bool,
) -> bool {
    let takes_all_kinds = include_videos && include_livestreams;
    entries_parsed && feed_type != "posts" && (takes_all_kinds || !unresolved) && rule_matches
}

/// What a fetch response from the parent does to its request:
/// resolve with the text, or reject carrying the status when one
/// came back, so Shorts date lookups can pause on a rate limit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FetchOutcome {
    Resolve,
    Reject { status: Option<u16> },
}

/// Classify a fetch response.
pub fn fetch_outcome(error: bool, status: Option<u16>) -> FetchOutcome {
    if error {
        FetchOutcome::Reject {
            // A zero status is dropped, as the truthiness check does.
            status: status.filter(|&status| status != 0),
        }
    } else {
        FetchOutcome::Resolve
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_listed_operations_exist() {
        for method in METHODS {
            assert!(is_known_method(method));
        }
        assert!(!is_known_method("fetch"));
        assert!(!is_known_method(""));
    }

    #[test]
    fn identical_configurations_are_dropped() {
        assert!(configuration_applies(None, "{}"));
        assert!(configuration_applies(Some("{}"), "{\"a\":1}"));
        assert!(!configuration_applies(Some("{}"), "{}"));
        assert!(uploads_armed(true));
        assert!(!uploads_armed(false));
    }

    #[test]
    fn empty_shorts_refreshes_mark_the_channel() {
        assert!(without_shorts_after(false, "shorts", Some(0)));
        assert!(!without_shorts_after(true, "shorts", Some(3)));
        // Other feeds and unparsed payloads leave the mark alone.
        assert!(without_shorts_after(true, "videos", Some(0)));
        assert!(without_shorts_after(true, "shorts", None));
        assert!(use_cached_short_dates("shorts"));
        assert!(!use_cached_short_dates("videos"));
    }

    #[test]
    fn short_dates_merge_newest_first() {
        let merged = merge_short_dates(
            &[("a", 100), ("b", 300)],
            &[("a", Some(400)), ("c", Some(200)), ("d", None)],
        );
        assert_eq!(merged, [("a", 400), ("b", 300), ("c", 200)]);
    }

    #[test]
    fn short_dates_keep_only_the_newest_hundred() {
        let entries: Vec<(String, Option<i64>)> =
            (0..150).map(|i| (format!("v{i}"), Some(i))).collect();
        let borrowed: Vec<(&str, Option<i64>)> = entries
            .iter()
            .map(|(id, published)| (id.as_str(), *published))
            .collect();
        let merged = merge_short_dates(&[], &borrowed);
        assert_eq!(merged.len(), 100);
        assert_eq!(merged[0], ("v149", 149));
        assert_eq!(merged[99], ("v50", 50));
    }

    #[test]
    fn uploads_report_only_for_armed_channels_and_feeds() {
        let types = ["videos", "shorts"];
        assert!(report_uploads(true, Some(&types), "shorts", true));
        assert!(!report_uploads(true, Some(&types), "live", true));
        assert!(!report_uploads(false, Some(&types), "shorts", true));
        assert!(!report_uploads(true, None, "shorts", true));
        assert!(!report_uploads(true, Some(&types), "shorts", false));
    }

    #[test]
    fn unknown_kinds_wait_unless_the_rule_takes_all() {
        // Resolved entry matching the rule.
        assert!(thumbnail_candidate(
            "videos", true, true, false, false, true
        ));
        // Unresolved entry, rule takes one kind: waits.
        assert!(!thumbnail_candidate(
            "videos", true, true, false, true, true
        ));
        // Unresolved entry, rule takes every kind: candidate.
        assert!(thumbnail_candidate("videos", true, true, true, true, true));
        // Posts and rule misses never are.
        assert!(!thumbnail_candidate("posts", true, true, true, false, true));
        assert!(!thumbnail_candidate(
            "videos", true, true, true, false, false
        ));
        assert!(!thumbnail_candidate(
            "videos", false, true, true, false, true
        ));
    }

    #[test]
    fn fetch_errors_carry_their_status() {
        assert_eq!(fetch_outcome(false, None), FetchOutcome::Resolve);
        assert_eq!(
            fetch_outcome(true, Some(429)),
            FetchOutcome::Reject { status: Some(429) }
        );
        assert_eq!(
            fetch_outcome(true, None),
            FetchOutcome::Reject { status: None }
        );
        assert_eq!(
            fetch_outcome(true, Some(0)),
            FetchOutcome::Reject { status: None }
        );
    }
}

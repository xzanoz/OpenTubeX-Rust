//! Port of the pure rules in `src/datastores/opentubex/api.js`: the
//! datastore methods OpenTubeX added, one table per collection. The
//! protocol machinery, store calls, IPC transport and record validation in
//! other modules stay in the caller; this decides validation gates,
//! broadcast shapes and worker routing.

/// Copying more videos than this across the context bridge blocks the
/// window noticeably, so they are serialized in a worker first.
pub const LARGE_PLAYLIST_VIDEO_COUNT: usize = 1000;
pub const RSS_SEEN_ITEMS_SETTING: &str = "rssFeedSeenItems";
pub const MAX_SIGN_IN_ID_LENGTH: usize = 256;

/// Collection names passed to `defineDatastoreApi`, in source order.
pub const COLLECTIONS: [&str; 10] = [
    "settings",
    "history",
    "watch stats",
    "profile",
    "playlist",
    "search history",
    "comment pins",
    "subscriptionCache",
    "feed cache",
    "channel index",
];

pub fn large_playlist_in_worker(video_count: Option<usize>) -> bool {
    video_count.unwrap_or(0) > LARGE_PLAYLIST_VIDEO_COUNT
}

/// A cutoff must be a finite, non-negative timestamp not in the future.
pub fn valid_cutoff(cutoff: f64, now_ms: f64) -> bool {
    cutoff.is_finite() && cutoff >= 0.0 && cutoff <= now_ms
}

/// RSS seen marks are shared across profiles; other seen marks follow the
/// active data scope.
pub fn seen_marks_setting_is_shared(setting_id: &str) -> bool {
    setting_id == RSS_SEEN_ITEMS_SETTING
}

/// `findValue` reads one setting only for a string ID.
pub fn find_value_allowed(id_is_string: bool) -> bool {
    id_is_string
}

/// Deleting a setting resets it to its default, which the write guard
/// treats like an empty value.
pub const SETTING_DELETE_GUARD_VALUE: &str = "";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HistoryBroadcast {
    None,
    UpsertOne,
    ApplySyncChanges,
}

pub fn history_subscription_broadcast(record_count: usize) -> HistoryBroadcast {
    match record_count {
        0 => HistoryBroadcast::None,
        1 => HistoryBroadcast::UpsertOne,
        _ => HistoryBroadcast::ApplySyncChanges,
    }
}

/// Sync insertions the store skipped as stale are dropped from the
/// broadcast so other windows keep their newer records.
pub fn keep_sync_insertion(video_id: &str, skipped_ids: &[&str]) -> bool {
    !skipped_ids.contains(&video_id)
}

/// Dedupe a list preserving first occurrence (skipped-ID reply).
pub fn dedupe<'a>(values: &[&'a str]) -> Vec<&'a str> {
    let mut out: Vec<&str> = Vec::new();
    for value in values {
        if !out.contains(value) {
            out.push(value);
        }
    }
    out
}

pub fn broadcast_delete_multiple(count: usize) -> bool {
    count > 0
}

/// A saved profile is broadcast only when it did not change meanwhile
/// (non-null); merged profiles always broadcast.
pub fn broadcast_saved_profile(profile_present: bool) -> bool {
    profile_present
}

pub fn broadcast_profile_details(num_affected: u64) -> bool {
    num_affected > 0
}

pub fn broadcast_channel_settings(profile_count: usize) -> bool {
    profile_count > 0
}

pub fn broadcast_playlist(saved: bool) -> bool {
    saved
}

pub fn broadcast_reorder(videos_present: bool) -> bool {
    videos_present
}

/// Synced search history shape: entries and removals arrays, removals with
/// string keys and finite times, finite clearedAt, optional valid cutoff.
pub fn valid_synced_search_history(
    is_object: bool,
    entries_is_array: bool,
    removals: &[(bool, f64)], // (key is string, at)
    cleared_at: f64,
    cutoff: Option<f64>,
    now_ms: f64,
) -> bool {
    is_object
        && entries_is_array
        && removals
            .iter()
            .all(|(key_is_string, at)| *key_is_string && at.is_finite())
        && cleared_at.is_finite()
        && cutoff.is_none_or(|value| valid_cutoff(value, now_ms))
}

pub fn valid_comment_pins_key(id: &str) -> bool {
    !id.is_empty()
}

pub fn valid_remove_profile(profile_id: &str, profile_ids: &[bool]) -> bool {
    // profile_ids holds "is string" per entry.
    !profile_id.is_empty() && profile_ids.iter().all(|is_string| *is_string)
}

pub fn subscription_feed_mutation(field: &str) -> Option<&'static str> {
    match field {
        "videos" => Some("updateVideoCacheByChannel"),
        "shorts" => Some("updateShortsCacheByChannel"),
        "liveStreams" => Some("updateLiveCacheByChannel"),
        "communityPosts" => Some("updatePostsCacheByChannel"),
        _ => None,
    }
}

/// Only updates the store applied are recorded and broadcast.
pub fn applied_update_indexes(applied: &[bool]) -> Vec<usize> {
    applied
        .iter()
        .enumerate()
        .filter_map(|(index, ok)| ok.then_some(index))
        .collect()
}

pub fn valid_sign_in_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= MAX_SIGN_IN_ID_LENGTH
}

/// Methods whose reply holds nothing, whatever the base handler returns.
pub const NOTHING_REPLY_METHODS: [&str; 7] = [
    "profiles.updateDetails",
    "commentPins.deleteAll",
    "subscriptionCache.markEntriesAsSeen",
    "subscriptionCache.markEntriesAsSeenMany",
    "feedCache.write",
    "feedCache.deleteAll",
    "accountRatings.delete",
];

/// Methods serialized as JSON strings because strings cross IPC and the
/// context bridge far faster than records.
pub const STRINGIFIED_REPLY_METHODS: [&str; 4] = [
    "history.mergeBackup",
    "history.importRecords",
    "playlists.mergeBackup",
    "commentPins.find",
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn large_playlist_threshold() {
        assert!(!large_playlist_in_worker(Some(LARGE_PLAYLIST_VIDEO_COUNT)));
        assert!(large_playlist_in_worker(Some(
            LARGE_PLAYLIST_VIDEO_COUNT + 1
        )));
        assert!(!large_playlist_in_worker(None));
    }

    #[test]
    fn cutoff_validation() {
        assert!(valid_cutoff(0.0, 100.0));
        assert!(valid_cutoff(100.0, 100.0));
        assert!(!valid_cutoff(101.0, 100.0));
        assert!(!valid_cutoff(-1.0, 100.0));
        assert!(!valid_cutoff(f64::NAN, 100.0));
        assert!(!valid_cutoff(f64::INFINITY, 100.0));
    }

    #[test]
    fn history_broadcast_shapes() {
        assert_eq!(history_subscription_broadcast(0), HistoryBroadcast::None);
        assert_eq!(
            history_subscription_broadcast(1),
            HistoryBroadcast::UpsertOne
        );
        assert_eq!(
            history_subscription_broadcast(3),
            HistoryBroadcast::ApplySyncChanges
        );
        assert!(keep_sync_insertion("v1", &["v2"]));
        assert!(!keep_sync_insertion("v2", &["v2"]));
        assert_eq!(dedupe(&["a", "b", "a"]), vec!["a", "b"]);
        assert!(!broadcast_delete_multiple(0));
        assert!(broadcast_delete_multiple(2));
    }

    #[test]
    fn profile_and_playlist_broadcasts() {
        assert!(broadcast_saved_profile(true));
        assert!(!broadcast_saved_profile(false));
        assert!(!broadcast_profile_details(0));
        assert!(broadcast_profile_details(1));
        assert!(!broadcast_channel_settings(0));
        assert!(broadcast_playlist(true));
        assert!(!broadcast_reorder(false));
    }

    #[test]
    fn synced_search_history_validation() {
        assert!(valid_synced_search_history(
            true,
            true,
            &[(true, 1.0)],
            2.0,
            None,
            100.0
        ));
        assert!(!valid_synced_search_history(
            true,
            true,
            &[(false, 1.0)],
            2.0,
            None,
            100.0
        ));
        assert!(!valid_synced_search_history(
            true,
            true,
            &[],
            f64::NAN,
            None,
            100.0
        ));
        assert!(!valid_synced_search_history(
            true,
            true,
            &[],
            2.0,
            Some(200.0),
            100.0
        ));
        assert!(!valid_synced_search_history(
            false,
            true,
            &[],
            2.0,
            None,
            100.0
        ));
    }

    #[test]
    fn comment_pin_and_sign_in_validation() {
        assert!(valid_comment_pins_key("video1"));
        assert!(!valid_comment_pins_key(""));
        assert!(valid_remove_profile("p1", &[true, true]));
        assert!(!valid_remove_profile("", &[true]));
        assert!(!valid_remove_profile("p1", &[true, false]));
        assert!(valid_sign_in_id("abc"));
        assert!(!valid_sign_in_id(""));
        assert!(!valid_sign_in_id(&"x".repeat(MAX_SIGN_IN_ID_LENGTH + 1)));
    }

    #[test]
    fn feed_mutations_and_applied_updates() {
        assert_eq!(
            subscription_feed_mutation("liveStreams"),
            Some("updateLiveCacheByChannel")
        );
        assert_eq!(subscription_feed_mutation("unknown"), None);
        assert_eq!(applied_update_indexes(&[true, false, true]), vec![0, 2]);
        assert!(seen_marks_setting_is_shared(RSS_SEEN_ITEMS_SETTING));
        assert!(!seen_marks_setting_is_shared("subscriptionSeenVideos"));
        assert!(find_value_allowed(true));
        assert!(!find_value_allowed(false));
    }
}

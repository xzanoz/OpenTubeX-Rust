//! Port of `src/renderer/helpers/sync-server-live.js`.
//!
//! Caller boundary: HTTP long polling, Web Locks, timers, JSON
//! diffing of whole collections, and the per-collection activity
//! describers (which need the other sync helpers) stay with the
//! caller; this module captures the cache identity rule, the
//! activity bounds and skip rules, the device-request validation,
//! and the watch loop's retry/cursor rules as pure decisions.

use std::collections::HashMap;

/// Settings too noisy for the activity feed: per-channel playback
/// state and draft segments change constantly.
pub const NOISY_ACTIVITY_SETTINGS: [&str; 6] = [
    "channelPlaybackSpeeds",
    "channelVolumes",
    "channelSubtitlesStates",
    "channelVideoQualities",
    "playlistReverseStates",
    "sponsorBlockDraftSegmentsByVideoId",
];

/// A bounded batch stays below the server's encrypted-event size
/// limit on large imports.
pub const MAX_ACTIVITY_CHANGES: usize = 64;
/// Activity item names and shortcut values are capped at this
/// many UTF-8 bytes; longer text falls back to a summary entry.
pub const MAX_ACTIVITY_TEXT_BYTES: usize = 128;
/// A plain string setting longer than this is summary-only too.
pub const MAX_ACTIVITY_VALUE_BYTES: usize = 128;

/// Whether a setting key is excluded from activity as noisy.
pub fn is_noisy_activity_setting(key: &str) -> bool {
    NOISY_ACTIVITY_SETTINGS.contains(&key)
}

/// The activity text for a value: the string itself when it is
/// non-empty and within the byte cap, else `None` (the caller
/// then writes a summary change instead).
pub fn activity_text(value: Option<&str>) -> Option<&str> {
    value.filter(|text| !text.is_empty() && text.len() <= MAX_ACTIVITY_TEXT_BYTES)
}

/// Whether a changed setting value is recorded in full or as a
/// summary (`value: null`): objects and long strings summarize,
/// so the feed never fills with configuration data.
pub fn activity_value_is_summary_only(is_object: bool, string_byte_len: Option<usize>) -> bool {
    is_object || string_byte_len.is_some_and(|len| len > MAX_ACTIVITY_VALUE_BYTES)
}

/// Truncates an over-long change list the way the source does:
/// keep the first 63 changes and replace the rest with one
/// summary change for the collection, for 64 total. Returns how
/// many leading changes to keep and whether a summary follows.
pub fn truncate_activity_changes(change_count: usize) -> (usize, bool) {
    if change_count > MAX_ACTIVITY_CHANGES {
        (MAX_ACTIVITY_CHANGES - 1, true)
    } else {
        (change_count, false)
    }
}

/// Caption setting details as they appear in activity changes,
/// mapped to their label keys.
pub const CAPTION_DETAIL_KEYS: [(&str, &str); 8] = [
    ("fontFamily", "Font Family.Font Family"),
    ("fontColor", "Text Color"),
    ("fontOpacity", "Text Opacity"),
    ("fontScaleFactor", "Font Size"),
    ("backgroundColor", "Background Color"),
    ("backgroundOpacity", "Background Opacity"),
    ("characterEdgeStyle", "Edge Style.Edge Style"),
    ("positionArea", "Anchor.Anchor"),
];

/// The activity detail label for a caption setting field.
pub fn caption_detail_label(field: &str) -> Option<&'static str> {
    CAPTION_DETAIL_KEYS
        .iter()
        .find(|(name, _)| *name == field)
        .map(|(_, label)| *label)
}

/// Subscription-channel setting details described individually
/// in activity, in order.
pub const SUBSCRIPTION_SETTING_DETAILS: [&str; 6] = [
    "feedTypes",
    "notificationFeedTypes",
    "dailyVideoLimit",
    "showMembersOnly",
    "showRefreshErrors",
    "trackRemovedVideos",
];

/// How a `dailyVideoLimit` value reads in activity: absent means
/// the global setting, explicit null means unlimited, and a
/// number stands for itself (returned as `None` here).
pub fn daily_video_limit_label(present: bool, is_null: bool) -> Option<&'static str> {
    if !present {
        Some("global")
    } else if is_null {
        Some("unlimited")
    } else {
        None
    }
}

/// Whether two id sequences hold the same items in a different
/// order (a pure reorder, reported as one update). The caller
/// passes the before/after id lists in map order.
pub fn same_items_reordered(before: &[&str], after: &[&str]) -> bool {
    before.len() == after.len()
        && before.iter().zip(after.iter()).any(|(old, new)| old != new)
        && before.iter().all(|id| after.contains(id))
}

/// Decrypted collections cached for one renderer session. A new
/// account, key, or token (a new identity) starts empty;
/// snapshots remain merge baselines. Collections are shared with
/// sync documents, which never edit them in place, so entries
/// are stored as given.
#[derive(Default)]
pub struct SyncCollectionCache<T> {
    identity: String,
    collections: HashMap<String, (i64, T)>,
    synced_revisions: HashMap<String, i64>,
}

impl<T> SyncCollectionCache<T> {
    pub fn new() -> Self {
        Self {
            identity: String::new(),
            collections: HashMap::new(),
            synced_revisions: HashMap::new(),
        }
    }

    /// Switches identity, clearing everything when it changes.
    pub fn use_identity(&mut self, identity: &str) {
        if identity != self.identity {
            self.identity = identity.to_string();
            self.collections.clear();
            self.synced_revisions.clear();
        }
    }

    pub fn is_synced(&self, collection: &str, revision: i64) -> bool {
        self.synced_revisions.get(collection) == Some(&revision)
    }

    /// Marks collections synced at their cached revision. A
    /// collection cleared mid-sync (identity change) is skipped.
    pub fn mark_synced<'a>(&mut self, collections: impl IntoIterator<Item = &'a str>) {
        for collection in collections {
            if let Some((revision, _)) = self.collections.get(collection) {
                let revision = *revision;
                self.synced_revisions
                    .insert(collection.to_string(), revision);
            }
        }
    }

    /// The newest cached revision and data, which a server may
    /// extend with its changes.
    pub fn latest(&self, collection: &str) -> Option<&(i64, T)> {
        self.collections.get(collection)
    }

    /// Stores a collection. A sync passes the identity it started
    /// with, so a late write after an account change is dropped;
    /// `None` means the current identity.
    pub fn put(&mut self, collection: &str, revision: i64, data: T, identity: Option<&str>) {
        if identity.is_none_or(|identity| identity == self.identity) {
            self.collections
                .insert(collection.to_string(), (revision, data));
        }
    }
}

/// Device-request ("open this video on that device") bounds.
pub const DEVICE_REQUEST_VERSION: i64 = 1;
pub const DEVICE_REQUEST_TYPE: &str = "openVideo";
pub const DEVICE_REQUEST_MAX_TITLE_CHARS: usize = 500;
/// Expiry may run past now by the server's 24-hour TTL plus
/// five minutes of ordinary device clock skew.
pub const DEVICE_REQUEST_MAX_EXPIRY_AHEAD_MS: i64 = (24 * 60 + 5) * 60 * 1000;
/// Playback position cap: one week of seconds.
pub const DEVICE_REQUEST_MAX_POSITION_SECONDS: f64 = 7.0 * 24.0 * 60.0 * 60.0;

/// The fields of a device request the validation reads. The
/// caller checks the video id's shape (`isVideoId`) and passes
/// the result; `title_chars` counts UTF-16 code units like JS
/// `length`.
pub struct DeviceRequest<'a> {
    pub version: i64,
    pub request_type: &'a str,
    pub recipient: &'a str,
    pub video_id_valid: bool,
    pub title_chars: Option<usize>,
    pub expires_at: Option<i64>,
    pub position: f64,
}

/// Whether a device request is acceptable for this recipient at
/// `now` (epoch milliseconds).
pub fn validate_device_request(request: &DeviceRequest, recipient: &str, now: i64) -> bool {
    request.version == DEVICE_REQUEST_VERSION
        && request.request_type == DEVICE_REQUEST_TYPE
        && request.recipient == recipient
        && request.video_id_valid
        && request
            .title_chars
            .is_some_and(|chars| chars <= DEVICE_REQUEST_MAX_TITLE_CHARS)
        && request.expires_at.is_some_and(|expires_at| {
            expires_at > now && expires_at <= now + DEVICE_REQUEST_MAX_EXPIRY_AHEAD_MS
        })
        && request.position.is_finite()
        && request.position >= 0.0
        && request.position <= DEVICE_REQUEST_MAX_POSITION_SECONDS
}

/// Web Lock name sharing connection health across renderer tabs;
/// it disappears automatically if its owner closes.
pub const SYNC_LIVE_LOCK_NAME: &str = "opentubex-sync-server-live-connected";

/// Whether any held lock is the live-connection lock.
pub fn live_lock_held(held_lock_names: &[&str]) -> bool {
    held_lock_names.contains(&SYNC_LIVE_LOCK_NAME)
}

/// Connection health without Web Locks is the local flag; with
/// them it is the held lock, and a failed query reports
/// disconnected so the periodic fallback keeps running.
pub fn sync_live_connected(has_locks: bool, local_connected: bool, held: Option<&[&str]>) -> bool {
    if !has_locks {
        return local_connected;
    }
    held.is_some_and(live_lock_held)
}

/// Long-poll retry backoff: starts at 1s, doubles per failure,
/// capped at 30s, and resets after a successful poll.
pub const WATCH_RETRY_START_MS: u64 = 1000;
pub const WATCH_RETRY_MAX_MS: u64 = 30000;

pub fn next_watch_retry_ms(current_ms: u64) -> u64 {
    (current_ms * 2).min(WATCH_RETRY_MAX_MS)
}

/// Whether a poll response cursor is usable: a non-empty string.
/// Anything else is an error the watch loop retries.
pub fn is_valid_sync_cursor(cursor: Option<&str>) -> bool {
    cursor.is_some_and(|cursor| !cursor.is_empty())
}

/// The cursor advances only after the change was processed
/// successfully; failures retry the same change, so an unchanged
/// or failed cursor stays where it was.
pub fn advanced_cursor<'a>(current: &'a str, response: &'a str, processed: bool) -> &'a str {
    if processed && response != current {
        response
    } else {
        current
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn noisy_settings_and_activity_text_bounds() {
        assert!(is_noisy_activity_setting("channelVolumes"));
        assert!(!is_noisy_activity_setting("volume"));
        assert_eq!(activity_text(Some("Playlist")), Some("Playlist"));
        assert_eq!(activity_text(Some("")), None);
        assert_eq!(activity_text(None), None);
        let at_cap = "a".repeat(MAX_ACTIVITY_TEXT_BYTES);
        assert_eq!(activity_text(Some(&at_cap)), Some(at_cap.as_str()));
        let over_cap = "a".repeat(MAX_ACTIVITY_TEXT_BYTES + 1);
        assert_eq!(activity_text(Some(&over_cap)), None);
        // The cap counts UTF-8 bytes, not characters.
        let multibyte = "é".repeat(65);
        assert_eq!(activity_text(Some(&multibyte)), None);
    }

    #[test]
    fn summary_only_values_and_truncation() {
        assert!(activity_value_is_summary_only(true, None));
        assert!(activity_value_is_summary_only(false, Some(129)));
        assert!(!activity_value_is_summary_only(false, Some(128)));
        assert!(!activity_value_is_summary_only(false, None));
        assert_eq!(truncate_activity_changes(0), (0, false));
        assert_eq!(truncate_activity_changes(64), (64, false));
        assert_eq!(truncate_activity_changes(65), (63, true));
        assert_eq!(truncate_activity_changes(500), (63, true));
    }

    #[test]
    fn caption_and_subscription_detail_rules() {
        assert_eq!(caption_detail_label("fontColor"), Some("Text Color"));
        assert_eq!(
            caption_detail_label("characterEdgeStyle"),
            Some("Edge Style.Edge Style")
        );
        assert_eq!(caption_detail_label("volume"), None);
        assert_eq!(daily_video_limit_label(false, false), Some("global"));
        assert_eq!(daily_video_limit_label(true, true), Some("unlimited"));
        assert_eq!(daily_video_limit_label(true, false), None);
    }

    #[test]
    fn reorder_detection_needs_same_items_moved() {
        assert!(same_items_reordered(&["a", "b", "c"], &["c", "a", "b"]));
        assert!(!same_items_reordered(&["a", "b"], &["a", "b"]));
        assert!(!same_items_reordered(&["a", "b"], &["a", "c"]));
        assert!(!same_items_reordered(&["a"], &["a", "b"]));
        assert!(!same_items_reordered(&[], &[]));
    }

    #[test]
    fn cache_clears_on_identity_change_and_drops_late_writes() {
        let mut cache = SyncCollectionCache::new();
        cache.use_identity("account-a");
        cache.put("history", 3, "data", None);
        assert_eq!(cache.latest("history"), Some(&(3, "data")));
        cache.mark_synced(["history", "missing"]);
        assert!(cache.is_synced("history", 3));
        assert!(!cache.is_synced("history", 4));
        // Same identity keeps the cache.
        cache.use_identity("account-a");
        assert!(cache.latest("history").is_some());
        // A late write from the old identity is dropped after a switch.
        cache.use_identity("account-b");
        assert_eq!(cache.latest("history"), None);
        assert!(!cache.is_synced("history", 3));
        cache.put("history", 4, "stale", Some("account-a"));
        assert_eq!(cache.latest("history"), None);
        cache.put("history", 4, "fresh", Some("account-b"));
        assert_eq!(cache.latest("history"), Some(&(4, "fresh")));
    }

    fn request() -> DeviceRequest<'static> {
        DeviceRequest {
            version: 1,
            request_type: "openVideo",
            recipient: "device-1",
            video_id_valid: true,
            title_chars: Some(20),
            expires_at: Some(1_000_000),
            position: 42.0,
        }
    }

    #[test]
    fn device_request_validation_bounds() {
        let now = 900_000;
        assert!(validate_device_request(&request(), "device-1", now));
        assert!(!validate_device_request(&request(), "device-2", now));
        let mut bad = request();
        bad.version = 2;
        assert!(!validate_device_request(&bad, "device-1", now));
        let mut bad = request();
        bad.video_id_valid = false;
        assert!(!validate_device_request(&bad, "device-1", now));
        let mut bad = request();
        bad.title_chars = Some(501);
        assert!(!validate_device_request(&bad, "device-1", now));
        let mut bad = request();
        bad.title_chars = None;
        assert!(!validate_device_request(&bad, "device-1", now));
        // Expiry must be ahead of now, within TTL plus skew.
        let mut bad = request();
        bad.expires_at = Some(now);
        assert!(!validate_device_request(&bad, "device-1", now));
        let mut edge = request();
        edge.expires_at = Some(now + DEVICE_REQUEST_MAX_EXPIRY_AHEAD_MS);
        assert!(validate_device_request(&edge, "device-1", now));
        edge.expires_at = Some(now + DEVICE_REQUEST_MAX_EXPIRY_AHEAD_MS + 1);
        assert!(!validate_device_request(&edge, "device-1", now));
        let mut bad = request();
        bad.position = f64::NAN;
        assert!(!validate_device_request(&bad, "device-1", now));
        bad.position = DEVICE_REQUEST_MAX_POSITION_SECONDS + 1.0;
        assert!(!validate_device_request(&bad, "device-1", now));
    }

    #[test]
    fn live_connection_and_watch_retry_rules() {
        assert!(sync_live_connected(false, true, None));
        assert!(!sync_live_connected(
            false,
            false,
            Some(&[SYNC_LIVE_LOCK_NAME])
        ));
        assert!(sync_live_connected(
            true,
            false,
            Some(&["other", SYNC_LIVE_LOCK_NAME])
        ));
        // A failed lock query keeps the periodic fallback running.
        assert!(!sync_live_connected(true, true, None));
        assert_eq!(next_watch_retry_ms(WATCH_RETRY_START_MS), 2000);
        assert_eq!(next_watch_retry_ms(16000), WATCH_RETRY_MAX_MS);
        assert_eq!(next_watch_retry_ms(WATCH_RETRY_MAX_MS), WATCH_RETRY_MAX_MS);
        assert!(is_valid_sync_cursor(Some("abc")));
        assert!(!is_valid_sync_cursor(Some("")));
        assert!(!is_valid_sync_cursor(None));
        assert_eq!(advanced_cursor("a", "b", true), "b");
        assert_eq!(advanced_cursor("a", "b", false), "a");
        assert_eq!(advanced_cursor("a", "a", true), "a");
    }
}

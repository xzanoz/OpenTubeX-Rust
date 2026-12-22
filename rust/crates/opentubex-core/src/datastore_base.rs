//! Port of `src/datastores/handlers/base.js`.
//!
//! Caller boundary: the datastores themselves, their queues, profile
//! scopes, migrations, and every read or write stay with the caller,
//! which passes results in. This module holds the handler names, the
//! startup and compaction lists, the seen-marks ids, and the history
//! batching rules.

pub const HISTORY_WATCHED_STATUS_MIGRATION_ID: &str = "historyWatchedStatusMigrated";
pub const SYNC_SNAPSHOT_SETTING_ID: &str = "syncServerSnapshot";
/// Bounds each transaction and, on mobile, each bridge message.
pub const HISTORY_UPDATE_BATCH_SIZE: usize = 100;
/// Long enough for startup to reach the read, short enough not to keep
/// an unused copy of the seen marks in memory.
pub const PREFETCH_LIFETIME_MS: u64 = 30_000;
pub const DEFAULT_CHANNEL_KEY: &str = "__default__";

/// Settings the startup read leaves out.
pub const STARTUP_SETTINGS_EXCLUDED_IDS: &[&str] = &[
    "bounds",
    "syncServerSnapshot",
    "subscriptionSeenVideos",
    "subscriptionSeenPosts",
];

/// The seen-marks settings, queried together.
pub const SEEN_MARKS_IDS: &[&str] = &["subscriptionSeenVideos", "subscriptionSeenPosts"];

pub fn is_startup_excluded(id: &str) -> bool {
    STARTUP_SETTINGS_EXCLUDED_IDS.contains(&id)
}

pub fn is_seen_marks_id(id: &str) -> bool {
    SEEN_MARKS_IDS.contains(&id)
}

/// The handler classes, in export order.
pub const HANDLER_NAMES: &[&str] = &[
    "settings",
    "history",
    "watchStats",
    "recommendations",
    "profiles",
    "playlists",
    "searchHistory",
    "commentPins",
    "subscriptionCache",
    "feedCache",
    "channelIndex",
    "accountRatings",
    "tabSession",
];

/// Handlers kept per data scope: the shared one, or a separate
/// profile's. A missing scope means the shared data.
pub const SCOPED_HANDLER_NAMES: &[&str] = &[
    "history",
    "watchStats",
    "recommendations",
    "playlists",
    "searchHistory",
    "commentPins",
];

pub fn is_scoped_handler(name: &str) -> bool {
    SCOPED_HANDLER_NAMES.contains(&name)
}

/// A scope of `None` (null or undefined in the source) is the shared
/// data; any profile id gets its own handlers.
pub fn uses_shared_scope(scope: Option<&str>) -> bool {
    scope.is_none()
}

/// Datastores loaded at startup, before the deferred ones.
pub const STARTUP_DATASTORES: &[&str] = &["settings", "tabSession"];

/// Datastores whose loading is deferred past startup.
pub const DEFERRED_DATASTORES: &[&str] = &[
    "history",
    "watchStats",
    "recommendations",
    "profiles",
    "playlists",
    "searchHistory",
    "commentPins",
    "subscriptionCache",
    "liveReminders",
    "videoMetadataCache",
    "feedCache",
];

/// Datastores compaction runs over. IndexedDB stores each browser
/// cache record directly and needs no compaction, so the subscription
/// cache joins only when it exists.
pub const COMPACTED_DATASTORES: &[&str] = &[
    "settings",
    "history",
    "watchStats",
    "recommendations",
    "profiles",
    "playlists",
    "searchHistory",
    "commentPins",
    "tabSession",
    "liveReminders",
    "videoMetadataCache",
    "feedCache",
    "channelIndex",
    "syncSnapshot",
    "accountRatings",
];

pub fn compacted_datastores(has_subscription_cache: bool) -> Vec<&'static str> {
    let mut names: Vec<&str> = COMPACTED_DATASTORES[..8].to_vec();
    if has_subscription_cache {
        names.push("subscriptionCache");
    }
    names.extend_from_slice(&COMPACTED_DATASTORES[8..]);
    names
}

/// Feed cache fields kept per channel.
pub const FEED_FIELDS: &[&str] = &["videos", "shorts", "liveStreams", "communityPosts"];

pub fn is_feed_field(field: &str) -> bool {
    FEED_FIELDS.contains(&field)
}

/// History updates apply in batches of at most the batch size; this
/// gives each batch's start index for `total` updates.
pub fn history_batch_starts(total: usize) -> Vec<usize> {
    (0..total).step_by(HISTORY_UPDATE_BATCH_SIZE).collect()
}

pub fn history_batch_range(start: usize, total: usize) -> (usize, usize) {
    (start, (start + HISTORY_UPDATE_BATCH_SIZE).min(total))
}

/// The first failed update's error, which the source throws. A failed
/// batch gives every update in it the same error.
pub fn first_history_error<'a>(errors: &[Option<&'a str>]) -> Option<&'a str> {
    errors.iter().copied().flatten().next()
}

/// A history replacement drops the record id and keeps the fields.
pub fn history_replacement_fields<'a>(fields: &[(&'a str, &'a str)]) -> Vec<(&'a str, &'a str)> {
    fields
        .iter()
        .copied()
        .filter(|(name, _)| *name != "_id")
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn startup_and_seen_marks_ids() {
        assert!(is_startup_excluded("bounds"));
        assert!(is_startup_excluded(SYNC_SNAPSHOT_SETTING_ID));
        assert!(!is_startup_excluded("theme"));
        assert!(is_seen_marks_id("subscriptionSeenVideos"));
        assert!(!is_seen_marks_id("bounds"));
        assert_eq!(
            HISTORY_WATCHED_STATUS_MIGRATION_ID,
            "historyWatchedStatusMigrated"
        );
    }

    #[test]
    fn handlers_and_scopes() {
        assert_eq!(HANDLER_NAMES.first(), Some(&"settings"));
        assert_eq!(HANDLER_NAMES.last(), Some(&"tabSession"));
        assert!(is_scoped_handler("history"));
        assert!(is_scoped_handler("commentPins"));
        assert!(!is_scoped_handler("settings"));
        assert!(uses_shared_scope(None));
        assert!(!uses_shared_scope(Some("profile-1")));
    }

    #[test]
    fn loading_and_compaction_lists() {
        assert_eq!(STARTUP_DATASTORES, ["settings", "tabSession"]);
        assert!(DEFERRED_DATASTORES.contains(&"profiles"));
        assert!(!DEFERRED_DATASTORES.contains(&"settings"));
        let without = compacted_datastores(false);
        assert!(!without.contains(&"subscriptionCache"));
        let with = compacted_datastores(true);
        assert_eq!(with.len(), without.len() + 1);
        assert_eq!(with[8], "subscriptionCache");
        assert!(is_feed_field("liveStreams"));
        assert!(!is_feed_field("playlists"));
    }

    #[test]
    fn history_batches_and_errors() {
        assert_eq!(history_batch_starts(0), Vec::<usize>::new());
        assert_eq!(history_batch_starts(250), vec![0, 100, 200]);
        assert_eq!(history_batch_range(200, 250), (200, 250));
        assert_eq!(history_batch_range(0, 40), (0, 40));
        assert_eq!(
            first_history_error(&[None, Some("boom"), Some("later")]),
            Some("boom")
        );
        assert_eq!(first_history_error(&[None, None]), None);
        assert_eq!(
            history_replacement_fields(&[("_id", "v1"), ("title", "T")]),
            vec![("title", "T")]
        );
    }
}

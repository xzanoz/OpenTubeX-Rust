//! Port of the pure decisions in `src/main/backupArchiveWorker.js`, the
//! worker thread that reads a profile's datastores into a backup archive.
//!
//! Caller boundary: `worker_threads` messaging, opening SQLite databases
//! read-only, the datastore queries, settings migrations/defaults, and
//! building/posting the archive stay with the caller. This module fixes
//! which sections default in, datastore naming, when a missing database
//! reads as empty, the snapshot pragma, and the settings-resolution
//! branches. No JS unit test covers the worker directly (backup reader
//! and scheduled-backup tests exercise it), so tests follow the source.

/// Sections backed up when `workerData.sections` is absent
/// (`BACKUP_SECTIONS` in `unifiedBackup.js`).
pub const DEFAULT_SECTIONS: &[&str] = &[
    "settings",
    "profiles",
    "playlists",
    "history",
    "searchHistory",
    "watchStats",
    "commentPins",
];

/// Busy timeout before the read snapshot opens, in milliseconds.
pub const BUSY_TIMEOUT_MS: u32 = 5000;
/// Statement run on each opened database: timeout, then one read
/// snapshot (`BEGIN`) covering every collection read from it.
pub const SNAPSHOT_PRAGMA: &str = "PRAGMA busy_timeout = 5000; BEGIN";

/// Datastore base name for a per-profile collection key
/// (`PROFILE_DATASTORES`); unknown keys have no datastore.
pub fn profile_datastore_base(collection: &str) -> Option<&'static str> {
    match collection {
        "history" => Some("history"),
        "watchStats" => Some("watch-stats"),
        "recommendations" => Some("recommendations"),
        "playlists" => Some("playlists"),
        "searchHistory" => Some("search-history"),
        "commentPins" => Some("comment-pins"),
        _ => None,
    }
}

/// `profileDatastorePrefix`: `profile-` plus the ID's UTF-8 bytes as
/// hex. `None` where JS throws `TypeError('Invalid profile ID')`: empty,
/// over 64 characters, or over 64 UTF-8 bytes. (JS also rejects unpaired
/// surrogates, which a Rust `&str` cannot hold.)
pub fn profile_datastore_prefix(profile_id: &str) -> Option<String> {
    if profile_id.is_empty() || profile_id.chars().count() > 64 || profile_id.len() > 64 {
        return None;
    }
    let mut prefix = String::with_capacity(8 + profile_id.len() * 2);
    prefix.push_str("profile-");
    for byte in profile_id.bytes() {
        prefix.push(char::from_digit(u32::from(byte >> 4), 16)?);
        prefix.push(char::from_digit(u32::from(byte & 0x0f), 16)?);
    }
    Some(prefix)
}

/// Datastore name `openDatastore(scope, collection)` opens: the bare base
/// for the main profile (`scope` is `None`), else prefixed per profile.
/// `None` for an unknown collection or an invalid profile ID.
pub fn datastore_name(scope: Option<&str>, collection: &str) -> Option<String> {
    let base = profile_datastore_base(collection)?;
    match scope {
        None => Some(base.to_string()),
        Some(profile_id) => Some(format!("{}-{base}", profile_datastore_prefix(profile_id)?)),
    }
}

/// Child field a collection's datastore nests: only playlists nest their
/// videos; every other collection passes `undefined`.
pub fn child_field(collection: &str) -> Option<&'static str> {
    if collection == "playlists" {
        Some("videos")
    } else {
        None
    }
}

/// Whether a missing database file reads as the empty datastore instead
/// of being opened: a separate profile's datastore only exists once the
/// profile used it, and the comment pins' once the app started with
/// them. Any other missing database is opened (and errors) as usual.
pub fn reads_as_empty_when_missing(name: &str, file_exists: bool) -> bool {
    !file_exists && (name.starts_with("profile-") || name == "comment-pins")
}

/// Whether `open` reuses the cached datastore for a name instead of
/// opening the database again.
pub fn reuses_cached_datastore(already_open: bool) -> bool {
    already_open
}

/// The empty datastore's `findAsync`: no documents, whatever the query.
pub fn empty_find<T>() -> Vec<T> {
    Vec::new()
}

/// The empty datastore's `findOneAsync`: no document, whatever the query.
pub fn empty_find_one<T>() -> Option<T> {
    None
}

/// Whether settings the window sent win over resolving the saved ones:
/// a present `workerData.settings` is returned as-is.
pub fn uses_sent_settings<T>(sent: &Option<T>) -> bool {
    sent.is_some()
}

/// Fresh installation: no saved settings and no saved profiles, which
/// decides the default landing page.
pub fn is_fresh_installation(saved_settings: usize, saved_profiles: usize) -> bool {
    saved_settings == 0 && saved_profiles == 0
}

/// Whether a migrated saved setting survives into the resolved settings:
/// only keys the defaults know, so tutorial state and the like stay out
/// of the backup (a restore would report them as unknown).
pub fn keeps_saved_setting(key: &str, default_keys: &[&str]) -> bool {
    default_keys.contains(&key)
}

/// Whether one profile's own settings ride along: only for profile IDs
/// that still exist.
pub fn keeps_profile_settings(profile_id: &str, existing_profile_ids: &[&str]) -> bool {
    existing_profile_ids.contains(&profile_id)
}

/// Whether the resolved settings carry a `profileSettings` entry at all:
/// only when at least one profile contributed settings.
pub fn includes_profile_settings(contributing_profiles: usize) -> bool {
    contributing_profiles > 0
}

/// The message posted back to the parent: the archive bytes, with the
/// underlying buffer transferred rather than copied.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ArchiveMessage {
    pub byte_len: usize,
    pub transfers_buffer: bool,
}

/// Message shape for an archive of `byte_len` bytes.
pub fn archive_message(byte_len: usize) -> ArchiveMessage {
    ArchiveMessage {
        byte_len,
        transfers_buffer: true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_sections_match_backup_sections() {
        assert_eq!(
            DEFAULT_SECTIONS,
            [
                "settings",
                "profiles",
                "playlists",
                "history",
                "searchHistory",
                "watchStats",
                "commentPins"
            ]
        );
        assert_eq!(SNAPSHOT_PRAGMA, "PRAGMA busy_timeout = 5000; BEGIN");
        assert_eq!(BUSY_TIMEOUT_MS, 5000);
    }

    #[test]
    fn datastore_names() {
        assert_eq!(
            datastore_name(None, "watchStats").as_deref(),
            Some("watch-stats")
        );
        assert_eq!(
            datastore_name(Some("ab"), "playlists").as_deref(),
            Some("profile-6162-playlists")
        );
        assert_eq!(datastore_name(None, "nope"), None);
        assert_eq!(profile_datastore_prefix(""), None);
        assert_eq!(profile_datastore_prefix(&"a".repeat(65)), None);
        // 33 two-byte characters: within 64 chars, over 64 bytes.
        assert_eq!(profile_datastore_prefix(&"é".repeat(33)), None);
        assert_eq!(child_field("playlists"), Some("videos"));
        assert_eq!(child_field("history"), None);
    }

    #[test]
    fn missing_databases() {
        assert!(reads_as_empty_when_missing("profile-6162-history", false));
        assert!(reads_as_empty_when_missing("comment-pins", false));
        assert!(!reads_as_empty_when_missing("comment-pins", true));
        assert!(!reads_as_empty_when_missing("history", false));
        assert!(reuses_cached_datastore(true));
        assert!(!reuses_cached_datastore(false));
        assert!(empty_find::<u8>().is_empty());
        assert_eq!(empty_find_one::<u8>(), None);
    }

    #[test]
    fn settings_resolution() {
        assert!(uses_sent_settings(&Some(1)));
        assert!(!uses_sent_settings(&None::<u8>));
        assert!(is_fresh_installation(0, 0));
        assert!(!is_fresh_installation(1, 0));
        assert!(!is_fresh_installation(0, 1));
        assert!(keeps_saved_setting("theme", &["theme", "volume"]));
        assert!(!keeps_saved_setting("tutorialState", &["theme"]));
        assert!(keeps_profile_settings("p1", &["p1", "p2"]));
        assert!(!keeps_profile_settings("gone", &["p1"]));
        assert!(includes_profile_settings(1));
        assert!(!includes_profile_settings(0));
    }

    #[test]
    fn archive_message_transfers_buffer() {
        assert_eq!(
            archive_message(42),
            ArchiveMessage {
                byte_len: 42,
                transfers_buffer: true
            }
        );
    }
}

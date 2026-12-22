//! Port of `src/renderer/components/Settings/Data/DataSettings.vue`.
//!
//! Caller boundary: file picking, ZIP reading, parsing each import
//! format, the store and datastores, toasts, and rendering stay
//! with the caller, which passes parsed facts in. This module
//! holds the data-item, backup-section, import-scope, and
//! format-detection rules.

pub const IMPORT_DIRECTORY_ID: &str = "data-settings-import";
pub const START_IN_DIRECTORY: &str = "downloads";
pub const PROFILE_CHANGED_MESSAGE: &str = "The profile changed during the import";
/// NewPipe history imports merge under the takeout rule.
pub const NEWPIPE_HISTORY_RULE: &str = "takeout";
/// A subscription cache file warning stays up longer than a toast.
pub const SUBSCRIPTION_CACHE_TOAST_MS: u64 = 15_000;

/// The kinds of data that import and export on their own, apart
/// from backups, with their icons.
pub const DATA_ITEMS: &[(&str, &str)] = &[
    ("subscriptions", "users"),
    ("history", "clock-rotate-left"),
    ("playlists", "list"),
    ("searchHistory", "magnifying-glass"),
    ("settings", "sliders"),
];

/// Backup sections in label order.
pub const BACKUP_LABEL_KEYS: &[&str] = &[
    "Settings.Settings",
    "Settings.Data Settings.Profiles and subscriptions",
    "Playlists",
    "History.History",
    "Settings.Data Settings.Search history",
    "Home Page.Watch statistics",
    "Settings.Storage Settings.Comment Pins",
];

/// Sections a NewPipe backup can hold, in import order.
pub const NEWPIPE_IMPORT_SECTIONS: &[&str] =
    &["subscriptions", "history", "playlists", "searchHistory"];

/// The sections an import offers: a NewPipe backup offers whatever
/// it holds; a unified backup offers its known sections that are
/// present, in backup order.
pub fn backup_import_sections<'a>(
    source: &str,
    present: &[&'a str],
    known: &[&'a str],
) -> Vec<&'a str> {
    if source == "newpipe" {
        present.to_vec()
    } else {
        known
            .iter()
            .copied()
            .filter(|section| present.contains(section))
            .collect()
    }
}

/// A takeout import is ready once a type is picked and every picked
/// type has a preview.
pub fn takeout_preview_ready(selected: usize, all_previewed: bool) -> bool {
    selected > 0 && all_previewed
}

/// Imports write to the active profile's data, so one stops when
/// the user switches profiles meanwhile instead of splitting
/// across both profiles.
pub fn import_scope_changed(
    scope: Option<&str>,
    current_scope: Option<&str>,
    active_scope: Option<&str>,
    scope_loading: bool,
) -> bool {
    scope != current_scope || scope != active_scope || scope_loading
}

/// A ZIP read failure names unsupported compression apart from a
/// plain unreadable file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ZipReadError {
    UnsupportedCompression,
    Unreadable,
}

pub fn zip_read_error(error_name: Option<&str>) -> ZipReadError {
    if error_name == Some("UnsupportedZipEntryError") {
        ZipReadError::UnsupportedCompression
    } else {
        ZipReadError::Unreadable
    }
}

/// Line-delimited imports keep their records; none at all reads as
/// an invalid file. Only the first bad row is named, so a file
/// that is not JSON at all cannot raise a toast per line.
pub fn line_delimited_records<T>(records: Vec<T>) -> Option<Vec<T>> {
    if records.is_empty() {
        None
    } else {
        Some(records)
    }
}

pub fn first_bad_row(rows: &[usize]) -> Option<usize> {
    rows.first().copied()
}

/// Each warning of one import shows once; a file of the wrong kind
/// can have thousands of rows, and a toast for each freezes the
/// app.
pub fn unseen_warnings<'a>(shown: &[&str], warnings: &[&'a str]) -> Vec<&'a str> {
    let mut seen: Vec<&str> = shown.to_vec();
    let mut fresh = Vec::new();
    for warning in warnings {
        if !seen.contains(warning) {
            seen.push(warning);
            fresh.push(*warning);
        }
    }
    fresh
}

/// Feed timestamp keys that mark a subscription cache file.
pub const SUBSCRIPTION_CACHE_FEED_KEYS: &[&str] = &[
    "videosTimestamp",
    "liveStreamsTimestamp",
    "shortsTimestamp",
    "communityPostsTimestamp",
];

/// A subscription cache file holds feed timestamps and no profile
/// subscriptions.
pub fn is_subscription_cache_file(records: &[&[&str]]) -> bool {
    let has_feed = records.iter().any(|keys| {
        keys.iter()
            .any(|key| SUBSCRIPTION_CACHE_FEED_KEYS.contains(key))
    });
    let has_subscriptions = records.iter().any(|keys| keys.contains(&"subscriptions"));
    has_feed && !has_subscriptions
}

/// The channels of an imported profile that can be read: records
/// with a non-empty string id. `None` when subscriptions is not a
/// list at all.
pub fn imported_profile_channels<'a>(
    subscriptions: Option<&[Option<&'a str>]>,
) -> Option<Vec<&'a str>> {
    subscriptions.map(|channels| {
        channels
            .iter()
            .copied()
            .flatten()
            .filter(|id| !id.is_empty())
            .collect()
    })
}

/// Settings import outcome: silent when all applied, one message
/// when all failed, a counted one when some did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsImportOutcome {
    AllApplied,
    AllFailed,
    SomeFailed { failed: usize, total: usize },
}

pub fn settings_import_outcome(total: usize, failed: usize) -> SettingsImportOutcome {
    if failed == 0 {
        SettingsImportOutcome::AllApplied
    } else if failed == total {
        SettingsImportOutcome::AllFailed
    } else {
        SettingsImportOutcome::SomeFailed { failed, total }
    }
}

/// Import kinds that save through the shared import path.
pub const IMPORT_KINDS: &[&str] = &["history", "searchHistory", "playlists"];

pub fn is_import_kind(kind: &str) -> bool {
    IMPORT_KINDS.contains(&kind)
}

/// An undated search-history import drops entries already saved.
pub fn undated_search_entries<'a>(entries: &[&'a str], saved: &[&str]) -> Vec<&'a str> {
    entries
        .iter()
        .copied()
        .filter(|entry| !saved.contains(entry))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn items_and_sections() {
        assert_eq!(DATA_ITEMS.len(), 5);
        assert_eq!(DATA_ITEMS[0], ("subscriptions", "users"));
        let present = ["history", "settings", "unknown"];
        let known = ["settings", "profiles", "history"];
        assert_eq!(
            backup_import_sections("opentubex", &present, &known),
            vec!["settings", "history"]
        );
        assert_eq!(
            backup_import_sections("newpipe", &present, &known),
            present.to_vec()
        );
        assert!(takeout_preview_ready(2, true));
        assert!(!takeout_preview_ready(0, true));
        assert!(!takeout_preview_ready(2, false));
    }

    #[test]
    fn scope_and_zip_errors() {
        assert!(!import_scope_changed(
            Some("p1"),
            Some("p1"),
            Some("p1"),
            false
        ));
        assert!(import_scope_changed(
            Some("p1"),
            Some("p2"),
            Some("p1"),
            false
        ));
        assert!(import_scope_changed(None, None, None, true));
        assert_eq!(
            zip_read_error(Some("UnsupportedZipEntryError")),
            ZipReadError::UnsupportedCompression
        );
        assert_eq!(zip_read_error(Some("Error")), ZipReadError::Unreadable);
        assert_eq!(zip_read_error(None), ZipReadError::Unreadable);
    }

    #[test]
    fn records_warnings_and_cache_detection() {
        assert_eq!(line_delimited_records(vec![1, 2]), Some(vec![1, 2]));
        assert_eq!(line_delimited_records(Vec::<i32>::new()), None);
        assert_eq!(first_bad_row(&[4, 9]), Some(4));
        assert_eq!(first_bad_row(&[]), None);
        assert_eq!(
            unseen_warnings(&["a"], &["a", "b", "b", "c"]),
            vec!["b", "c"]
        );
        let cache: &[&[&str]] = &[&["channelId", "videosTimestamp"]];
        assert!(is_subscription_cache_file(cache));
        let profiles: &[&[&str]] = &[&["subscriptions"], &["videosTimestamp"]];
        assert!(!is_subscription_cache_file(profiles));
        assert!(!is_subscription_cache_file(&[&["name"]]));
    }

    #[test]
    fn profile_channels_and_settings_outcome() {
        assert_eq!(
            imported_profile_channels(Some(&[Some("a"), None, Some(""), Some("b")])),
            Some(vec!["a", "b"])
        );
        assert_eq!(imported_profile_channels(None), None);
        assert_eq!(
            settings_import_outcome(5, 0),
            SettingsImportOutcome::AllApplied
        );
        assert_eq!(
            settings_import_outcome(5, 5),
            SettingsImportOutcome::AllFailed
        );
        assert_eq!(
            settings_import_outcome(5, 2),
            SettingsImportOutcome::SomeFailed {
                failed: 2,
                total: 5
            }
        );
        assert!(is_import_kind("playlists"));
        assert!(!is_import_kind("settings"));
        assert_eq!(
            undated_search_entries(&["a", "b", "c"], &["b"]),
            vec!["a", "c"]
        );
    }
}

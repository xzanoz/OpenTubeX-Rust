//! Pure categorization of `src/main/storage.js`: which user-data
//! entries belong to which storage category, and the usage math.
//!
//! Caller boundary: Electron `app`/`session`, filesystem sizing and
//! deletion, tab preview cache, yt-dlp cache, datastore compaction,
//! and IPC registration stay with the caller. No JS unit test
//! exists, so tests follow the source rules. Preserved quirks: the
//! legacy NeDB `.db` file counts with its SQLite replacement,
//! per-profile datastores add into their category, unknown clear
//! categories return false, and `otherProfileData` never goes
//! negative and is unknown when any size is unknown.

use std::collections::BTreeMap;

/// Custom themes directory inside user data (`src/customTheme.js`).
pub const CUSTOM_THEMES_DIRECTORY: &str = "themes";

/// Files of one datastore: SQLite, its WAL/SHM, and the legacy
/// NeDB file that stays until the start after its import.
pub fn sqlite_files(name: &str) -> [String; 4] {
    [
        format!("{name}.sqlite"),
        format!("{name}.sqlite-wal"),
        format!("{name}.sqlite-shm"),
        format!("{name}.db"),
    ]
}

/// Category of a separate-profile datastore file
/// `profile-<hex ID>-<name>.sqlite[-wal|-shm]`, if it is one.
/// The legacy `.db` form is not matched, as in the source regex.
pub fn profile_datastore_category(entry: &str) -> Option<&'static str> {
    let rest = entry.strip_prefix("profile-")?;
    let (id, name) = rest.split_once('-')?;
    if id.is_empty()
        || !id
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
    {
        return None;
    }
    let base = name
        .strip_suffix(".sqlite-wal")
        .or_else(|| name.strip_suffix(".sqlite-shm"))
        .or_else(|| name.strip_suffix(".sqlite"))?;
    match base {
        "history" => Some("history"),
        "watch-stats" => Some("watchStats"),
        "recommendations" => Some("recommendations"),
        "playlists" => Some("playlists"),
        "search-history" => Some("searchHistory"),
        "comment-pins" => Some("commentPins"),
        _ => None,
    }
}

/// User-data file categories, in source order. Values are entry
/// names; `settings` also holds the themes directory.
pub fn user_data_files() -> Vec<(&'static str, Vec<String>)> {
    let mut files: Vec<(&'static str, Vec<String>)> = vec![
        ("downloadRecords", vec!["downloads.json".to_string()]),
        ("videoMetadata", sqlite_files("video-metadata-cache").into()),
        (
            "subscriptionCache",
            [
                sqlite_files("subscription-cache"),
                sqlite_files("feed-cache"),
            ]
            .concat(),
        ),
        ("channelIndex", sqlite_files("channel-index").into()),
        ("searchHistory", sqlite_files("search-history").into()),
        ("commentPins", sqlite_files("comment-pins").into()),
        ("history", sqlite_files("history").into()),
        ("watchStats", sqlite_files("watch-stats").into()),
        ("recommendations", sqlite_files("recommendations").into()),
        ("playlists", sqlite_files("playlists").into()),
        ("profiles", sqlite_files("profiles").into()),
        (
            "settings",
            [
                sqlite_files("settings").as_slice(),
                sqlite_files("sync-snapshot").as_slice(),
                sqlite_files("account-ratings").as_slice(),
                &[CUSTOM_THEMES_DIRECTORY.to_string()],
            ]
            .concat(),
        ),
        (
            "tabSessions",
            [
                sqlite_files("tab-session").as_slice(),
                &["closed-windows.json".to_string()],
            ]
            .concat(),
        ),
        ("liveReminders", sqlite_files("live-reminders").into()),
        (
            "ytDlpPlayback",
            vec![
                "yt-dlp-playback-cache".to_string(),
                "yt-dlp-playback-cache.json".to_string(),
            ],
        ),
    ];
    files.shrink_to_fit();
    files
}

/// Chromium cache entries counted as browser cache data.
pub const BROWSER_CACHE_ENTRIES: &[&str] = &[
    "Code Cache",
    "DawnGraphiteCache",
    "DawnWebGPUCache",
    "Dictionaries",
    "GPUCache",
    "GPUPersistentCache",
    "GrShaderCache",
    "Safe Browsing",
    "Service Worker",
    "ShaderCache",
    "Shared Dictionary",
    "component_crx_cache",
    "extensions_crx_cache",
];

/// Chromium runtime entries counted as browser runtime data.
pub const BROWSER_RUNTIME_ENTRIES: &[&str] = &[
    "AutofillStrikeDatabase",
    "BrowserMetrics",
    "Cookies",
    "Cookies-journal",
    "Crash Reports",
    "Crashpad",
    "DIPS",
    "DIPS-journal",
    "DIPS-shm",
    "DIPS-wal",
    "DevToolsActivePort",
    "Favicons",
    "Favicons-journal",
    "File System",
    "History",
    "History-journal",
    "IndexedDB",
    "Local State",
    "Local Storage",
    "Login Data",
    "Login Data-journal",
    "Network",
    "Network Persistent State",
    "Origin Bound Certs",
    "Origin Bound Certs-journal",
    "Preferences",
    "QuotaManager",
    "QuotaManager-journal",
    "Reporting and NEL",
    "Reporting and NEL-journal",
    "Secure Preferences",
    "Session Storage",
    "SharedStorage",
    "SharedStorage-wal",
    "Shortcuts",
    "Shortcuts-journal",
    "Site Characteristics Database",
    "Top Sites",
    "Top Sites-journal",
    "TransportSecurity",
    "Trust Tokens",
    "Trust Tokens-journal",
    "VideoDecodeStats",
    "Visited Links",
    "Web Data",
    "Web Data-journal",
    "WebStorage",
    "blob_storage",
    "databases",
    "segmentation_platform",
    "shared_proto_db",
];

/// Sum named entries; missing entries count as zero. `None` sizes
/// (the directory could not be read) stay unknown.
pub fn sum_entries(
    entry_sizes: Option<&BTreeMap<String, u64>>,
    entry_names: &[String],
) -> Option<u64> {
    let sizes = entry_sizes?;
    Some(
        entry_names
            .iter()
            .map(|name| sizes.get(name).copied().unwrap_or(0))
            .sum(),
    )
}

/// Uncategorized remainder: profile total minus categorized sizes,
/// floored at zero, unknown when any input is unknown.
pub fn other_profile_data(profile_total: Option<u64>, categorized: &[Option<u64>]) -> Option<u64> {
    let total = profile_total?;
    let mut sum = 0u64;
    for size in categorized {
        sum += (*size)?;
    }
    Some(total.saturating_sub(sum))
}

/// What clearing a category does; unknown categories are refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClearAction {
    HttpCache,
    TabPreviews,
    YtDlpPlayback,
    PlayerCache,
}

pub fn clear_action(category: &str) -> Option<ClearAction> {
    match category {
        "http-cache" => Some(ClearAction::HttpCache),
        "tab-previews" => Some(ClearAction::TabPreviews),
        "yt-dlp-playback" => Some(ClearAction::YtDlpPlayback),
        "player-cache" => Some(ClearAction::PlayerCache),
        _ => None,
    }
}

/// Compaction succeeds only when every datastore fulfilled.
pub fn compaction_succeeded(fulfilled: &[bool]) -> bool {
    fulfilled.iter().all(|done| *done)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sqlite_files_include_legacy_nedb() {
        assert_eq!(
            sqlite_files("history"),
            [
                "history.sqlite",
                "history.sqlite-wal",
                "history.sqlite-shm",
                "history.db"
            ]
        );
    }

    #[test]
    fn profile_datastore_names_map_to_categories() {
        assert_eq!(
            profile_datastore_category("profile-abc123-history.sqlite"),
            Some("history")
        );
        assert_eq!(
            profile_datastore_category("profile-0f-watch-stats.sqlite-wal"),
            Some("watchStats")
        );
        assert_eq!(
            profile_datastore_category("profile-0f-comment-pins.sqlite-shm"),
            Some("commentPins")
        );
        assert_eq!(profile_datastore_category("profile-0f-history.db"), None);
        assert_eq!(
            profile_datastore_category("profile-XYZ-history.sqlite"),
            None
        );
        assert_eq!(profile_datastore_category("history.sqlite"), None);
        assert_eq!(profile_datastore_category("profile--history.sqlite"), None);
    }

    #[test]
    fn user_data_categories_cover_settings_extras() {
        let files = user_data_files();
        let settings = &files.iter().find(|(key, _)| *key == "settings").unwrap().1;
        assert!(settings.contains(&"themes".to_string()));
        assert!(settings.contains(&"sync-snapshot.sqlite".to_string()));
        let cache = &files
            .iter()
            .find(|(key, _)| *key == "subscriptionCache")
            .unwrap()
            .1;
        assert_eq!(cache.len(), 8);
    }

    #[test]
    fn sums_and_remainder_handle_unknowns() {
        let sizes = BTreeMap::from([("Cache".to_string(), 10), ("player_cache".to_string(), 5)]);
        assert_eq!(
            sum_entries(Some(&sizes), &["Cache".to_string(), "missing".to_string()]),
            Some(10)
        );
        assert_eq!(sum_entries(None, &["Cache".to_string()]), None);
        assert_eq!(
            other_profile_data(Some(100), &[Some(10), Some(5)]),
            Some(85)
        );
        assert_eq!(other_profile_data(Some(10), &[Some(20)]), Some(0));
        assert_eq!(other_profile_data(Some(100), &[Some(10), None]), None);
        assert_eq!(other_profile_data(None, &[Some(10)]), None);
    }

    #[test]
    fn clear_categories_and_compaction() {
        assert_eq!(clear_action("http-cache"), Some(ClearAction::HttpCache));
        assert_eq!(clear_action("history"), None);
        assert!(compaction_succeeded(&[true, true]));
        assert!(!compaction_succeeded(&[true, false]));
        assert!(compaction_succeeded(&[]));
    }
}

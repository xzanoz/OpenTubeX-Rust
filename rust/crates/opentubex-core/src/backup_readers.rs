//! Port of `src/datastores/backupReaders.js`.
//!
//! Caller boundary: the datastores stay with the caller, which runs the
//! queries and filters named here against them and owns the records. A
//! playlist's `youTube` field arrives as its truthiness, a comment-pin
//! record's `commentIds` as its length (`None` when not an array), and a
//! profile as its `_id` plus whether `separate === true`.

/// The watch-stats document that keeps the historical watch time's adjustment.
pub const WATCH_STATS_MIGRATION_ID: &str = "history-watch-time-v1";

/// `PROFILE_DATA_SECTIONS` from `src/renderer/helpers/unifiedBackup.js`:
/// the sections each separate profile holds its own copy of.
pub const PROFILE_DATA_SECTIONS: &[&str] = &[
    "playlists",
    "history",
    "searchHistory",
    "watchStats",
    "commentPins",
];

/// A collection `backupReaders` can read, by its section name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BackupCollection {
    Playlists,
    History,
    SearchHistory,
    WatchStats,
    CommentPins,
}

impl BackupCollection {
    pub fn as_str(self) -> &'static str {
        match self {
            BackupCollection::Playlists => "playlists",
            BackupCollection::History => "history",
            BackupCollection::SearchHistory => "searchHistory",
            BackupCollection::WatchStats => "watchStats",
            BackupCollection::CommentPins => "commentPins",
        }
    }

    pub fn from_section(section: &str) -> Option<Self> {
        [
            BackupCollection::Playlists,
            BackupCollection::History,
            BackupCollection::SearchHistory,
            BackupCollection::WatchStats,
            BackupCollection::CommentPins,
        ]
        .into_iter()
        .find(|collection| collection.as_str() == section)
    }
}

/// One datastore read the caller runs: `findAsync` with this filter field
/// and sort, as the original's query objects.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BackupQuery {
    pub collection: BackupCollection,
    /// The filtered field, when the query is not `{}`.
    pub filter_field: Option<&'static str>,
    /// Whether the filter is `{ $exists: true }` rather than an `_id` match.
    pub filter_exists: bool,
    /// The sort field and direction (`1` oldest first, `-1` newest first).
    pub sort: Option<(&'static str, i32)>,
}

/// Watch statistics by day, oldest first.
pub fn watch_stats_days_query() -> BackupQuery {
    BackupQuery {
        collection: BackupCollection::WatchStats,
        filter_field: Some("date"),
        filter_exists: true,
        sort: Some(("date", 1)),
    }
}

/// Searches, newest first.
pub fn search_history_query() -> BackupQuery {
    BackupQuery {
        collection: BackupCollection::SearchHistory,
        filter_field: None,
        filter_exists: false,
        sort: Some(("lastUpdatedAt", -1)),
    }
}

/// The unfiltered reads: playlists, history, and comment pins.
pub fn collection_query(collection: BackupCollection) -> BackupQuery {
    BackupQuery {
        collection,
        filter_field: None,
        filter_exists: false,
        sort: None,
    }
}

/// How much the estimated historical watch time was adjusted, or null: the
/// `adjustment` of the migration document the caller found by
/// [`WATCH_STATS_MIGRATION_ID`], `None` when there is none.
pub fn historical_adjustment<T>(adjustment: Option<T>) -> Option<T> {
    adjustment
}

/// Playlists synced from YouTube stay on YouTube. One whose sync ended keeps
/// `youTube: null` and is a regular playlist again. `you_tube` is the
/// truthiness of the playlist's `youTube` field.
pub fn is_backed_up_playlist(you_tube: bool) -> bool {
    !you_tube
}

/// The records that only tell sync about removed pins restore nothing:
/// kept only when `commentIds` is an array with entries.
pub fn is_backed_up_comment_pin(comment_ids_len: Option<usize>) -> bool {
    comment_ids_len.is_some_and(|len| len > 0)
}

/// The sections of one scope `readScope` reads: those with a reader, in
/// the order given.
pub fn scope_sections(sections: &[&str]) -> Vec<BackupCollection> {
    sections
        .iter()
        .filter_map(|section| BackupCollection::from_section(section))
        .collect()
}

/// What `readBackupData` reads for the selected sections.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BackupReadPlan {
    /// The selected profile-data sections, in the order given.
    pub data_sections: Vec<String>,
    /// Whether profiles are read at all.
    pub reads_profiles: bool,
    /// Whether settings are read and included.
    pub includes_settings: bool,
    /// Whether profiles are included in the result.
    pub includes_profiles: bool,
}

pub fn backup_read_plan(sections: &[&str]) -> BackupReadPlan {
    let data_sections: Vec<String> = sections
        .iter()
        .filter(|section| PROFILE_DATA_SECTIONS.contains(section))
        .map(|section| (*section).to_string())
        .collect();
    BackupReadPlan {
        reads_profiles: sections.contains(&"profiles") || !data_sections.is_empty(),
        includes_settings: sections.contains(&"settings"),
        includes_profiles: sections.contains(&"profiles"),
        data_sections,
    }
}

/// The separate profiles whose own data a complete backup holds, by `_id`:
/// none when no profile-data section is selected.
pub fn separate_profile_ids(profiles: &[(&str, bool)], has_data_sections: bool) -> Vec<String> {
    if !has_data_sections {
        return Vec::new();
    }
    profiles
        .iter()
        .filter(|(_, separate)| *separate)
        .map(|(id, _)| (*id).to_string())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    // Mirrors the reader behavior in tests/unit/backup-readers.test.mjs.
    #[test]
    fn playlists_whose_youtube_sync_ended_are_backed_up() {
        // Local and unlinked (`youTube: null`) yes, synced no.
        assert!(is_backed_up_playlist(false));
        assert!(!is_backed_up_playlist(true));
    }

    #[test]
    fn comment_pins_need_pinned_comments() {
        assert!(is_backed_up_comment_pin(Some(1)));
        assert!(!is_backed_up_comment_pin(Some(0)));
        assert!(!is_backed_up_comment_pin(None));
    }

    #[test]
    fn queries_match_the_original_reads() {
        let days = watch_stats_days_query();
        assert_eq!(days.collection.as_str(), "watchStats");
        assert_eq!(days.filter_field, Some("date"));
        assert!(days.filter_exists);
        assert_eq!(days.sort, Some(("date", 1)));
        assert_eq!(search_history_query().sort, Some(("lastUpdatedAt", -1)));
        assert_eq!(collection_query(BackupCollection::History).sort, None);
        assert_eq!(historical_adjustment(Some(3)), Some(3));
        assert_eq!(historical_adjustment::<i32>(None), None);
        assert_eq!(WATCH_STATS_MIGRATION_ID, "history-watch-time-v1");
    }

    #[test]
    fn scope_sections_keep_only_readable_ones_in_order() {
        assert_eq!(
            scope_sections(&["settings", "history", "profiles", "playlists", "bogus"]),
            vec![BackupCollection::History, BackupCollection::Playlists]
        );
        assert!(scope_sections(&[]).is_empty());
    }

    #[test]
    fn read_plan_selects_data_settings_and_profiles() {
        let all = backup_read_plan(&[
            "settings",
            "profiles",
            "playlists",
            "history",
            "searchHistory",
            "watchStats",
            "commentPins",
        ]);
        assert_eq!(all.data_sections, PROFILE_DATA_SECTIONS);
        assert!(all.reads_profiles && all.includes_settings && all.includes_profiles);

        let settings_only = backup_read_plan(&["settings"]);
        assert!(settings_only.data_sections.is_empty());
        assert!(!settings_only.reads_profiles);
        assert!(settings_only.includes_settings && !settings_only.includes_profiles);

        // Data sections alone still read profiles, to find the separate ones.
        let data_only = backup_read_plan(&["history"]);
        assert!(data_only.reads_profiles && !data_only.includes_profiles);
    }

    #[test]
    fn separate_profiles_only_with_data_sections() {
        let profiles = [("allChannels", false), ("kids", true)];
        assert_eq!(separate_profile_ids(&profiles, true), vec!["kids"]);
        assert!(separate_profile_ids(&profiles, false).is_empty());
    }
}

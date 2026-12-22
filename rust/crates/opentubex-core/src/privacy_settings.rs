//! Port of the pure settings logic in
//! `src/renderer/components/Settings/Privacy/PrivacySettings.vue`:
//! which privacy rows render, the select values, and history
//! retention parsing/saving decisions.
//!
//! Caller boundary: Vue rendering, the store, toasts, datastore
//! compaction, and locale weekday formatting stay with the caller;
//! this module only decides visibility and validates retention input
//! from the values the caller resolved.

pub const SECTION_TITLE_KEY: &str = "Settings.Privacy Settings.Privacy Settings";
pub const SECTION_ICON: [&str; 2] = ["fas", "user-lock"];
/// Week-start select values, Sunday first (`'0'`..`'6'`); the caller
/// labels them with the locale's long weekday names starting from
/// Sunday 2024-01-07.
pub const WEEK_START_VALUES: [&str; 7] = ["0", "1", "2", "3", "4", "5", "6"];
pub const WEEK_START_REFERENCE_DATE: (i32, u32, u32) = (2024, 1, 7);
pub const EXTERNAL_LINK_HANDLING_VALUES: [&str; 3] = ["", "openLinkAfterPrompt", "doNothing"];
pub const EXTERNAL_LINK_HANDLING_ICONS: [[&str; 2]; 3] = [
    ["fas", "arrow-up-right-from-square"],
    ["fas", "circle-question"],
    ["fas", "ban"],
];
pub const WATCHED_PROGRESS_SAVING_MODE_VALUES: [&str; 3] = ["auto", "semi-auto", "never"];
/// Watched-percentage threshold slider bounds.
pub const THRESHOLD_MIN: u32 = 0;
pub const THRESHOLD_MAX: u32 = 100;
pub const THRESHOLD_STEP: u32 = 1;
pub const THRESHOLD_EXTENSION: &str = "%";
/// Retention day inputs are number fields with this minimum.
pub const RETENTION_MIN_DAYS: u32 = 1;
pub const RELATED_SETTINGS_TOPIC: &str = "history";

/// One row of the section, in template order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrivacyRow {
    RememberHistory,
    WatchedProgressSavingMode,
    SaveVideoHistoryWithLastViewedPlaylist,
    EnableWatchStats,
    WeekStartsOn,
    RememberSearchHistory,
    EnableSearchSuggestions,
    RememberTabNavigationHistory,
    ExternalLinkHandling,
    InternetConnectivityChecks,
    AutomaticHistoryDeletion,
    WatchedPercentageThreshold,
}

/// The settings the row visibility depends on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PrivacyFlags {
    pub remember_history: bool,
    pub enable_watch_stats: bool,
    pub remember_search_history: bool,
    pub using_electron: bool,
    pub is_capacitor: bool,
    /// Some playlist removes watched videos without its own threshold.
    pub playlist_removes_watched_videos: bool,
}

/// Whether one row renders under these flags, following the
/// template's `v-if`s.
pub fn row_visible(row: PrivacyRow, flags: PrivacyFlags) -> bool {
    match row {
        PrivacyRow::RememberHistory
        | PrivacyRow::RememberSearchHistory
        | PrivacyRow::EnableSearchSuggestions
        | PrivacyRow::ExternalLinkHandling
        | PrivacyRow::InternetConnectivityChecks => true,
        PrivacyRow::WatchedProgressSavingMode
        | PrivacyRow::SaveVideoHistoryWithLastViewedPlaylist
        | PrivacyRow::EnableWatchStats => flags.remember_history,
        PrivacyRow::WeekStartsOn => flags.remember_history && flags.enable_watch_stats,
        PrivacyRow::RememberTabNavigationHistory => flags.using_electron || flags.is_capacitor,
        PrivacyRow::AutomaticHistoryDeletion => {
            flags.remember_history || flags.remember_search_history
        }
        // Playlists that remove watched videos use the threshold even
        // without history, unless they have their own.
        PrivacyRow::WatchedPercentageThreshold => {
            flags.remember_history || flags.playlist_removes_watched_videos
        }
    }
}

/// All rows in template order.
pub const ROWS: [PrivacyRow; 12] = [
    PrivacyRow::RememberHistory,
    PrivacyRow::WatchedProgressSavingMode,
    PrivacyRow::SaveVideoHistoryWithLastViewedPlaylist,
    PrivacyRow::EnableWatchStats,
    PrivacyRow::WeekStartsOn,
    PrivacyRow::RememberSearchHistory,
    PrivacyRow::EnableSearchSuggestions,
    PrivacyRow::RememberTabNavigationHistory,
    PrivacyRow::ExternalLinkHandling,
    PrivacyRow::InternetConnectivityChecks,
    PrivacyRow::AutomaticHistoryDeletion,
    PrivacyRow::WatchedPercentageThreshold,
];

pub fn visible_rows(flags: PrivacyFlags) -> Vec<PrivacyRow> {
    ROWS.into_iter()
        .filter(|row| row_visible(*row, flags))
        .collect()
}

/// Whether a playlist counts toward showing the threshold slider: it
/// removes watched videos and has no threshold of its own (the caller
/// normalizes the playlist threshold; `None` means none of its own).
pub fn playlist_uses_shared_threshold(
    remove_watched_videos: bool,
    own_threshold: Option<f64>,
) -> bool {
    remove_watched_videos && own_threshold.is_none()
}

/// Which retention field is being saved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RetentionKind {
    Watch,
    Search,
}

/// Store actions and setting key for a retention kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RetentionSetting {
    pub setting_key: &'static str,
    pub update_action: &'static str,
    pub remove_action: &'static str,
}

pub fn retention_setting(kind: RetentionKind) -> RetentionSetting {
    match kind {
        RetentionKind::Watch => RetentionSetting {
            setting_key: "historyRetentionDays",
            update_action: "updateHistoryRetentionDays",
            remove_action: "removeHistoryOlderThan",
        },
        RetentionKind::Search => RetentionSetting {
            setting_key: "searchHistoryRetentionDays",
            update_action: "updateSearchHistoryRetentionDays",
            remove_action: "removeSearchHistoryOlderThan",
        },
    }
}

/// Whether a retention input renders inside the deletion group.
pub fn retention_input_visible(kind: RetentionKind, flags: PrivacyFlags) -> bool {
    match kind {
        RetentionKind::Watch => flags.remember_history,
        RetentionKind::Search => flags.remember_search_history,
    }
}

/// Parses a retention field like the source's `parseDays`: empty
/// keeps everything (`Some("")`), a positive whole number of days is
/// normalized to its decimal string, anything else is `None`.
/// Follows JavaScript `Number(...)` for decimal, exponent, and
/// surrounding-whitespace forms.
pub fn parse_days(value: &str) -> Option<String> {
    if value.is_empty() {
        return Some(String::new());
    }
    let days: f64 = value.trim().parse().ok()?;
    if days.is_finite() && days.fract() == 0.0 && days > 0.0 {
        Some(format!("{}", days as i64))
    } else {
        None
    }
}

/// What saving a retention field does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SaveRetention {
    /// Invalid input: toast the error, change nothing.
    Invalid,
    /// Store the (possibly empty) value; when days are set, also
    /// remove older entries and compact the datastores.
    Save { days: String, remove_older: bool },
}

pub fn save_retention(input: &str) -> SaveRetention {
    match parse_days(input) {
        None => SaveRetention::Invalid,
        Some(days) => {
            let remove_older = !days.is_empty();
            SaveRetention::Save { days, remove_older }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn row_visibility_follows_history_flags() {
        let none = PrivacyFlags::default();
        assert_eq!(
            visible_rows(none),
            vec![
                PrivacyRow::RememberHistory,
                PrivacyRow::RememberSearchHistory,
                PrivacyRow::EnableSearchSuggestions,
                PrivacyRow::ExternalLinkHandling,
                PrivacyRow::InternetConnectivityChecks,
            ]
        );
        let history = PrivacyFlags {
            remember_history: true,
            enable_watch_stats: true,
            ..none
        };
        assert!(row_visible(PrivacyRow::WeekStartsOn, history));
        assert!(row_visible(PrivacyRow::AutomaticHistoryDeletion, history));
        assert!(row_visible(PrivacyRow::WatchedPercentageThreshold, history));
        let stats_off = PrivacyFlags {
            enable_watch_stats: false,
            ..history
        };
        assert!(!row_visible(PrivacyRow::WeekStartsOn, stats_off));
    }

    #[test]
    fn platform_and_playlist_gates() {
        let web = PrivacyFlags::default();
        assert!(!row_visible(PrivacyRow::RememberTabNavigationHistory, web));
        assert!(row_visible(
            PrivacyRow::RememberTabNavigationHistory,
            PrivacyFlags {
                using_electron: true,
                ..web
            }
        ));
        assert!(row_visible(
            PrivacyRow::RememberTabNavigationHistory,
            PrivacyFlags {
                is_capacitor: true,
                ..web
            }
        ));
        let playlist_only = PrivacyFlags {
            playlist_removes_watched_videos: true,
            ..web
        };
        assert!(row_visible(
            PrivacyRow::WatchedPercentageThreshold,
            playlist_only
        ));
        assert!(!row_visible(
            PrivacyRow::AutomaticHistoryDeletion,
            playlist_only
        ));
        let search_only = PrivacyFlags {
            remember_search_history: true,
            ..web
        };
        assert!(row_visible(
            PrivacyRow::AutomaticHistoryDeletion,
            search_only
        ));
        assert!(retention_input_visible(RetentionKind::Search, search_only));
        assert!(!retention_input_visible(RetentionKind::Watch, search_only));
    }

    #[test]
    fn shared_threshold_rule() {
        assert!(playlist_uses_shared_threshold(true, None));
        assert!(!playlist_uses_shared_threshold(true, Some(90.0)));
        assert!(!playlist_uses_shared_threshold(false, None));
    }

    #[test]
    fn parse_days_rules() {
        assert_eq!(parse_days(""), Some(String::new()));
        assert_eq!(parse_days("30"), Some("30".to_string()));
        assert_eq!(parse_days(" 7 "), Some("7".to_string()));
        assert_eq!(parse_days("7.0"), Some("7".to_string()));
        assert_eq!(parse_days("1e2"), Some("100".to_string()));
        assert_eq!(parse_days("0"), None);
        assert_eq!(parse_days("-3"), None);
        assert_eq!(parse_days("2.5"), None);
        assert_eq!(parse_days("abc"), None);
        assert_eq!(parse_days(" "), None);
    }

    #[test]
    fn save_retention_plan() {
        assert_eq!(save_retention("x"), SaveRetention::Invalid);
        assert_eq!(
            save_retention(""),
            SaveRetention::Save {
                days: String::new(),
                remove_older: false
            }
        );
        assert_eq!(
            save_retention("14"),
            SaveRetention::Save {
                days: "14".to_string(),
                remove_older: true
            }
        );
        assert_eq!(
            retention_setting(RetentionKind::Watch).remove_action,
            "removeHistoryOlderThan"
        );
        assert_eq!(
            retention_setting(RetentionKind::Search).update_action,
            "updateSearchHistoryRetentionDays"
        );
    }

    #[test]
    fn select_values() {
        assert_eq!(WEEK_START_VALUES, ["0", "1", "2", "3", "4", "5", "6"]);
        assert_eq!(EXTERNAL_LINK_HANDLING_VALUES[1], "openLinkAfterPrompt");
        assert_eq!(
            WATCHED_PROGRESS_SAVING_MODE_VALUES,
            ["auto", "semi-auto", "never"]
        );
        assert_eq!(
            EXTERNAL_LINK_HANDLING_ICONS.len(),
            EXTERNAL_LINK_HANDLING_VALUES.len()
        );
    }
}

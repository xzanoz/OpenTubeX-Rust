//! Scheduled backup settings logic, ported from
//! `src/renderer/components/Settings/Data/ScheduledBackupSettings.vue`.
//!
//! Caller boundary: the caller owns the store, the folder picker,
//! date formatting, translation, and the toast. It passes the getter
//! values in and applies the decisions below; defaults come from
//! `DEFAULT_SETTINGS` in `src/settingsDefaults.js`. No JavaScript
//! unit test covers this component, so the tests cover the source
//! branches directly.

/// `DEFAULT_SETTINGS.scheduledBackupEnabled`.
pub const DEFAULT_ENABLED: bool = false;
/// `DEFAULT_SETTINGS.scheduledBackupInterval`, in days.
pub const DEFAULT_INTERVAL: f64 = 7.0;
/// `DEFAULT_SETTINGS.scheduledBackupKeepCount`.
pub const DEFAULT_KEEP_COUNT: f64 = 5.0;

/// Backup frequency choices: select value and label key, in order.
pub const INTERVAL_OPTIONS: &[(&str, &str)] = &[
    ("1", "Settings.Data Settings.Daily"),
    ("7", "Settings.Data Settings.Weekly"),
    ("30", "Settings.Data Settings.Every 30 days"),
];

/// Backups-to-keep choices; the label is the value itself.
pub const KEEP_COUNT_OPTIONS: &[&str] = &["1", "3", "5", "10", "20"];

/// Toast message key when writing a setting or choosing a folder
/// fails.
pub const UNABLE_TO_WRITE_KEY: &str = "Settings.Data Settings.Unable to write file";

/// The folder line: the chosen directory, or the "none selected"
/// message key when the path is empty. A whitespace path is truthy
/// in JavaScript and shows as-is.
pub fn directory_label(directory: &str) -> &str {
    if directory.is_empty() {
        "Settings.Data Settings.No backup folder selected"
    } else {
        directory
    }
}

/// The enable switch is disabled until a folder is chosen.
pub fn enable_switch_disabled(directory: &str) -> bool {
    directory.is_empty()
}

/// The choose-folder button is disabled while the picker is open.
pub fn choose_folder_disabled(choosing_folder: bool) -> bool {
    choosing_folder
}

/// `is-changed` for the enable switch: the switch passes `enabled`
/// itself, so it only counts as changed while on.
pub fn enabled_is_changed(enabled: bool) -> bool {
    enabled
}

/// `is-changed` for the interval select.
pub fn interval_is_changed(interval: f64) -> bool {
    interval != DEFAULT_INTERVAL
}

/// `is-changed` for the keep-count select.
pub fn keep_count_is_changed(keep_count: f64) -> bool {
    keep_count != DEFAULT_KEEP_COUNT
}

/// JavaScript `String(number)` for the select values: integers print
/// without a fraction, `NaN` and the infinities print by name, and
/// negative zero prints as `0`.
pub fn js_number_string(value: f64) -> String {
    if value.is_nan() {
        "NaN".to_string()
    } else if value == f64::INFINITY {
        "Infinity".to_string()
    } else if value == f64::NEG_INFINITY {
        "-Infinity".to_string()
    } else if value == 0.0 {
        "0".to_string()
    } else {
        format!("{value}")
    }
}

/// JavaScript `Number(string)` for a select change: surrounding
/// whitespace is ignored, an empty string is `0`, and anything
/// unparseable is `NaN`.
pub fn js_number_from_string(value: &str) -> f64 {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        0.0
    } else {
        trimmed.parse::<f64>().unwrap_or(f64::NAN)
    }
}

/// The dispatched action name for `update(key, value)`:
/// `update` plus the key with its first character uppercased.
pub fn update_action_name(key: &str) -> String {
    let mut chars = key.chars();
    match chars.next() {
        Some(first) => format!(
            "update{}{}",
            first.to_uppercase().collect::<String>(),
            chars.as_str()
        ),
        None => "update".to_string(),
    }
}

/// The stored backup status as the component reads it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct BackupStatus {
    pub directory: Option<String>,
    pub last_backup_at: Option<f64>,
    pub has_error: bool,
}

/// The `status` computed: the stored status only counts when its
/// directory is exactly the current one, otherwise it reads as the
/// empty object.
pub fn effective_status<'a>(status: &'a BackupStatus, directory: &str) -> Option<&'a BackupStatus> {
    match &status.directory {
        Some(dir) if dir == directory => Some(status),
        _ => None,
    }
}

/// Whether the last-backup line shows a formatted date instead of
/// the "no backup yet" message: `lastBackupAt` must be truthy, so a
/// missing value and the epoch `0` both read as none.
pub fn shows_last_backup(status: Option<&BackupStatus>) -> bool {
    match status.and_then(|s| s.last_backup_at) {
        Some(at) => at != 0.0 && !at.is_nan(),
        None => false,
    }
}

/// Whether the failure line under the status shows.
pub fn shows_backup_error(status: Option<&BackupStatus>) -> bool {
    status.is_some_and(|s| s.has_error)
}

/// The choose-folder failure toast: message key, colon, error text.
pub fn choose_folder_error_message(error: &str) -> String {
    format!("{UNABLE_TO_WRITE_KEY}: {error}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn directory_label_and_enable_gate_use_emptiness() {
        assert_eq!(
            directory_label(""),
            "Settings.Data Settings.No backup folder selected"
        );
        assert_eq!(directory_label("/backups"), "/backups");
        assert_eq!(directory_label(" "), " ");
        assert!(enable_switch_disabled(""));
        assert!(!enable_switch_disabled(" "));
        assert!(choose_folder_disabled(true));
        assert!(!choose_folder_disabled(false));
    }

    #[test]
    fn changed_flags_compare_against_defaults() {
        assert!(!enabled_is_changed(DEFAULT_ENABLED));
        assert!(enabled_is_changed(true));
        assert!(!interval_is_changed(7.0));
        assert!(interval_is_changed(1.0));
        assert!(interval_is_changed(f64::NAN));
        assert!(!keep_count_is_changed(5.0));
        assert!(keep_count_is_changed(10.0));
    }

    #[test]
    fn options_match_the_template() {
        assert_eq!(
            INTERVAL_OPTIONS,
            &[
                ("1", "Settings.Data Settings.Daily"),
                ("7", "Settings.Data Settings.Weekly"),
                ("30", "Settings.Data Settings.Every 30 days"),
            ]
        );
        assert_eq!(KEEP_COUNT_OPTIONS, &["1", "3", "5", "10", "20"]);
    }

    #[test]
    fn js_number_string_matches_string_conversion() {
        assert_eq!(js_number_string(7.0), "7");
        assert_eq!(js_number_string(30.0), "30");
        assert_eq!(js_number_string(2.5), "2.5");
        assert_eq!(js_number_string(-0.0), "0");
        assert_eq!(js_number_string(f64::NAN), "NaN");
        assert_eq!(js_number_string(f64::INFINITY), "Infinity");
        assert_eq!(js_number_string(f64::NEG_INFINITY), "-Infinity");
    }

    #[test]
    fn js_number_from_string_matches_number_conversion() {
        assert_eq!(js_number_from_string("7"), 7.0);
        assert_eq!(js_number_from_string(" 30 "), 30.0);
        assert_eq!(js_number_from_string(""), 0.0);
        assert_eq!(js_number_from_string("   "), 0.0);
        assert!(js_number_from_string("7x").is_nan());
        assert!(js_number_from_string("daily").is_nan());
    }

    #[test]
    fn update_action_name_uppercases_the_first_character() {
        assert_eq!(
            update_action_name("scheduledBackupEnabled"),
            "updateScheduledBackupEnabled"
        );
        assert_eq!(
            update_action_name("scheduledBackupInterval"),
            "updateScheduledBackupInterval"
        );
        assert_eq!(update_action_name(""), "update");
        assert_eq!(update_action_name("x"), "updateX");
    }

    #[test]
    fn status_only_counts_for_the_current_directory() {
        let status = BackupStatus {
            directory: Some("/backups".to_string()),
            last_backup_at: Some(1_700_000_000_000.0),
            has_error: true,
        };
        let effective = effective_status(&status, "/backups");
        assert!(effective.is_some());
        assert!(shows_last_backup(effective));
        assert!(shows_backup_error(effective));

        let stale = effective_status(&status, "/elsewhere");
        assert!(stale.is_none());
        assert!(!shows_last_backup(stale));
        assert!(!shows_backup_error(stale));

        let empty = BackupStatus::default();
        assert!(effective_status(&empty, "").is_none());
    }

    #[test]
    fn last_backup_needs_a_truthy_timestamp() {
        let epoch = BackupStatus {
            directory: Some(String::new()),
            last_backup_at: Some(0.0),
            has_error: false,
        };
        assert!(!shows_last_backup(Some(&epoch)));
        let missing = BackupStatus {
            directory: Some(String::new()),
            last_backup_at: None,
            has_error: false,
        };
        assert!(!shows_last_backup(Some(&missing)));
        assert!(!shows_last_backup(None));
    }

    #[test]
    fn choose_folder_error_joins_key_and_error() {
        assert_eq!(
            choose_folder_error_message("denied"),
            "Settings.Data Settings.Unable to write file: denied"
        );
    }
}

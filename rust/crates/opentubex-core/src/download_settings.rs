//! Port of the pure logic of
//! `src/renderer/components/Settings/Downloads/DownloadSettings.vue`:
//! which rows show, the folder picker's required/placeholder states, the
//! concurrent-download options, and the folder-picker error message.
//!
//! Caller boundary: the store, i18n (label keys are returned), the
//! platform folder picker, Android path display, and toasts stay with
//! the caller.

/// Concurrent-download select values; names are their decimal strings.
pub const CONCURRENT_DOWNLOAD_VALUES: [i64; 8] = [1, 2, 3, 4, 5, 6, 8, 10];

pub fn concurrent_download_options() -> Vec<(String, i64)> {
    CONCURRENT_DOWNLOAD_VALUES
        .iter()
        .map(|value| (value.to_string(), *value))
        .collect()
}

/// The settings and platform flags the section reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DownloadSettingsState<'a> {
    pub enable_downloads: bool,
    /// Only RSS feeds have episodes.
    pub enable_rss_feeds: bool,
    pub is_capacitor: bool,
    pub is_ios: bool,
    pub download_folder_path: &'a str,
}

/// Which parts of the section render. Everything past the enable toggle
/// needs downloads on; automatic downloads are absent on iOS and the
/// listened-episodes row needs RSS feeds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DownloadSectionVisibility {
    pub actions: bool,
    pub automatic_download_settings: bool,
    pub folder_picker: bool,
    pub remove_watched_row: bool,
    pub remove_listened_row: bool,
    pub advanced_settings: bool,
}

pub fn section_visibility(state: &DownloadSettingsState<'_>) -> DownloadSectionVisibility {
    let enabled = state.enable_downloads;
    DownloadSectionVisibility {
        actions: enabled,
        automatic_download_settings: enabled && !state.is_ios,
        folder_picker: enabled,
        remove_watched_row: enabled,
        remove_listened_row: enabled && state.enable_rss_feeds,
        advanced_settings: enabled,
    }
}

/// On Capacitor there is no system downloads folder to fall back to, so
/// an empty path is an error state instead of a placeholder.
pub fn download_folder_required(state: &DownloadSettingsState<'_>) -> bool {
    state.is_capacitor && state.download_folder_path.is_empty()
}

/// The folder picker's placeholder key, or `None` for the empty
/// placeholder shown while a folder is required.
pub fn folder_placeholder_key(state: &DownloadSettingsState<'_>) -> Option<&'static str> {
    if download_folder_required(state) {
        None
    } else {
        Some("Downloads.System Downloads Folder")
    }
}

/// The folder picker's supporting-text key, shown only while required.
pub fn folder_supporting_text_key(state: &DownloadSettingsState<'_>) -> Option<&'static str> {
    if download_folder_required(state) {
        Some("Downloads.Folder Required")
    } else {
        None
    }
}

/// Clearing the folder dispatches an empty path.
pub const CLEAR_FOLDER_ACTION: &str = "updateYtDlpDownloadFolderPath";
pub const CLEAR_FOLDER_VALUE: &str = "";

/// Opening the downloads view from settings.
pub const OPEN_DOWNLOADS_ACTION: &str = "showSettingsViewFromSettings";
pub const OPEN_DOWNLOADS_VALUE: &str = "downloads";

/// Queue setting dispatches, in template order.
pub const MAX_CONCURRENT_ACTION: &str = "updateYtDlpMaxConcurrentDownloads";
pub const BANDWIDTH_LIMIT_ACTION: &str = "updateYtDlpDownloadBandwidthLimit";

/// The remove-watched description: Capacitor deletes outright, desktop
/// moves to trash.
pub fn remove_watched_description_key(is_capacitor: bool) -> &'static str {
    if is_capacitor {
        "Tooltips.Download Settings.Remove Watched Videos"
    } else {
        "Tooltips.Download Settings.Remove Watched Videos To Trash"
    }
}

pub fn remove_listened_description_key(is_capacitor: bool) -> &'static str {
    if is_capacitor {
        "Tooltips.Download Settings.Remove Listened Episodes"
    } else {
        "Tooltips.Download Settings.Remove Listened Episodes To Trash"
    }
}

/// The toast message for a failed folder pick: `error?.message ||`
/// the fallback key. An empty message is falsy in JS and falls back,
/// as does a missing error.
pub fn choose_folder_error_message<'a>(
    error_message: Option<&'a str>,
    fallback: &'a str,
) -> &'a str {
    match error_message {
        Some(message) if !message.is_empty() => message,
        _ => fallback,
    }
}

pub const CHOOSE_FOLDER_ERROR_FALLBACK_KEY: &str = "Settings.Data Settings.Unable to write file";
pub const CHOOSE_FOLDER_ERROR_ICON: &str = "circle-exclamation";

#[cfg(test)]
mod tests {
    use super::*;

    fn state() -> DownloadSettingsState<'static> {
        DownloadSettingsState {
            enable_downloads: true,
            enable_rss_feeds: false,
            is_capacitor: false,
            is_ios: false,
            download_folder_path: "",
        }
    }

    #[test]
    fn concurrent_options_pair_names_with_values() {
        let options = concurrent_download_options();
        assert_eq!(options.len(), 8);
        assert_eq!(options[0], ("1".to_owned(), 1));
        assert_eq!(options[7], ("10".to_owned(), 10));
        // 7 and 9 are not offered.
        assert!(!options.iter().any(|(_, value)| *value == 7));
    }

    #[test]
    fn disabled_downloads_hide_everything_else() {
        let mut current = state();
        current.enable_downloads = false;
        current.enable_rss_feeds = true;
        assert_eq!(
            section_visibility(&current),
            DownloadSectionVisibility {
                actions: false,
                automatic_download_settings: false,
                folder_picker: false,
                remove_watched_row: false,
                remove_listened_row: false,
                advanced_settings: false,
            }
        );
    }

    #[test]
    fn ios_and_rss_gate_their_rows() {
        let mut current = state();
        let visibility = section_visibility(&current);
        assert!(visibility.automatic_download_settings);
        assert!(!visibility.remove_listened_row);

        current.is_ios = true;
        current.enable_rss_feeds = true;
        let visibility = section_visibility(&current);
        assert!(!visibility.automatic_download_settings);
        assert!(visibility.remove_listened_row);
        assert!(visibility.actions);
    }

    #[test]
    fn folder_required_only_on_capacitor_without_a_path() {
        let mut current = state();
        assert!(!download_folder_required(&current));
        assert_eq!(
            folder_placeholder_key(&current),
            Some("Downloads.System Downloads Folder")
        );
        assert_eq!(folder_supporting_text_key(&current), None);

        current.is_capacitor = true;
        assert!(download_folder_required(&current));
        assert_eq!(folder_placeholder_key(&current), None);
        assert_eq!(
            folder_supporting_text_key(&current),
            Some("Downloads.Folder Required")
        );

        current.download_folder_path = "/storage/emulated/0/Download";
        assert!(!download_folder_required(&current));
        assert_eq!(
            folder_placeholder_key(&current),
            Some("Downloads.System Downloads Folder")
        );
    }

    #[test]
    fn whitespace_path_is_not_empty() {
        // The original compares against '' exactly; no trimming.
        let mut current = state();
        current.is_capacitor = true;
        current.download_folder_path = " ";
        assert!(!download_folder_required(&current));
    }

    #[test]
    fn description_keys_split_on_capacitor() {
        assert_eq!(
            remove_watched_description_key(true),
            "Tooltips.Download Settings.Remove Watched Videos"
        );
        assert_eq!(
            remove_watched_description_key(false),
            "Tooltips.Download Settings.Remove Watched Videos To Trash"
        );
        assert!(remove_listened_description_key(false).ends_with("To Trash"));
        assert!(!remove_listened_description_key(true).ends_with("To Trash"));
    }

    #[test]
    fn folder_error_message_falls_back_on_falsy() {
        let fallback = "Unable to write file";
        assert_eq!(
            choose_folder_error_message(Some("Permission denied"), fallback),
            "Permission denied"
        );
        assert_eq!(choose_folder_error_message(Some(""), fallback), fallback);
        assert_eq!(choose_folder_error_message(None, fallback), fallback);
    }

    #[test]
    fn dispatch_constants_match_the_template() {
        assert_eq!(CLEAR_FOLDER_ACTION, "updateYtDlpDownloadFolderPath");
        assert_eq!(CLEAR_FOLDER_VALUE, "");
        assert_eq!(OPEN_DOWNLOADS_VALUE, "downloads");
        assert_eq!(MAX_CONCURRENT_ACTION, "updateYtDlpMaxConcurrentDownloads");
        assert_eq!(BANDWIDTH_LIMIT_ACTION, "updateYtDlpDownloadBandwidthLimit");
    }
}

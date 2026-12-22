//! Main-process notifications, ported from `src/main/notifications.js`.
//!
//! This wires the notification history behind the bell to the system
//! notifications, including while no window is open: which windows count
//! as foreground or visible, when thumbnails may appear, what a finished
//! download records, which IPC arguments are accepted, and how comment
//! and feed-item notifications are validated and truncated.
//!
//! There is no direct JavaScript unit test for this module, so the tests
//! below cover each branch of the source instead.
//!
//! Caller boundary: the caller owns Electron windows, the history files,
//! IPC registration, translation, and image loading, and supplies the
//! already-ported decisions this file composes (notification mode,
//! targets, recorded-notification parsing). Entry, window, and
//! notification identities are opaque ids here. Truncation follows the
//! source's `String.slice`, which counts UTF-16 code units; a cut
//! through a surrogate pair yields a replacement character here where
//! JavaScript would keep a lone surrogate.

/// History files under the user data path.
pub const NOTIFICATION_HISTORY_FILE: &str = "notification-history.json";
pub const NOTIFICATION_DISMISSALS_FILE: &str = "notification-dismissals.json";

/// The notification modes `applySetting` accepts, from
/// `src/notificationModes.js` (ported in `notification_modes`).
pub const NOTIFICATION_MODES: [&str; 4] = ["both", "inApp", "system", "off"];
/// Mode before any setting is applied.
pub const DEFAULT_NOTIFICATION_MODE: &str = "both";

/// Title and body length caps for comment and feed-item notifications.
pub const MAX_TITLE_LENGTH: usize = 200;
pub const MAX_BODY_LENGTH: usize = 500;

/// One window's own thumbnail settings; `None` means the window has no
/// own value and the global setting applies.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct WindowThumbnailSettings<'a> {
    pub thumbnail_preference: Option<&'a str>,
    pub blur_thumbnails: Option<bool>,
}

/// Whether notifications may show thumbnails. They show only while
/// every shown window would show them, so a profile that hides or blurs
/// thumbnails in one window keeps them out of notifications. With no
/// shown windows, the global settings alone decide.
pub fn notification_images_allowed(
    shown_windows: &[WindowThumbnailSettings<'_>],
    global_thumbnail_preference: &str,
    global_blur_thumbnails: bool,
) -> bool {
    let defaults = [WindowThumbnailSettings::default()];
    let windows = if shown_windows.is_empty() {
        &defaults[..]
    } else {
        shown_windows
    };
    windows.iter().all(|settings| {
        settings
            .thumbnail_preference
            .unwrap_or(global_thumbnail_preference)
            != "hidden"
            && !settings.blur_thumbnails.unwrap_or(global_blur_thumbnails)
    })
}

/// What the caller reports about one window.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct WindowState {
    pub destroyed: bool,
    pub visible: bool,
    pub minimized: bool,
    /// Whether the window shows an OpenTubeX URL.
    pub is_opentubex_url: bool,
}

/// The focused window counts as foreground only while it is alive and
/// showing the app.
pub fn is_foreground_window(window: Option<WindowState>) -> bool {
    window.is_some_and(|window| !window.destroyed && window.is_opentubex_url)
}

/// A window counts as visible for in-app notifications while it is
/// alive, visible, not minimized, and showing the app, including on
/// another display.
pub fn is_visible_window(window: WindowState) -> bool {
    !window.destroyed && window.visible && !window.minimized && window.is_opentubex_url
}

/// One history entry as the download cleanup needs it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HistoryEntry<'a> {
    pub id: &'a str,
    pub kind: &'a str,
    pub read: bool,
    /// The entry's `query.downloadId`, already stringified by the
    /// caller as the source stringifies the ended download's id.
    pub query_download_id: Option<&'a str>,
}

/// Ids of the `download-started` entries for one ended download, which
/// the bell removes once the download ends, even with no window open.
pub fn started_download_entry_ids<'a>(
    entries: &[HistoryEntry<'a>],
    ended_download_id: &str,
) -> Vec<&'a str> {
    entries
        .iter()
        .filter(|entry| {
            entry.kind == "download-started" && entry.query_download_id == Some(ended_download_id)
        })
        .map(|entry| entry.id)
        .collect()
}

/// Ids of unread entries about the route a new background tab shows,
/// which are marked read for it. The caller decides `about_route` per
/// entry (the `isNotificationAboutRoute` decision) and swallows errors,
/// as the source does.
pub fn background_tab_read_entry_ids<'a>(entries: &[(HistoryEntry<'a>, bool)]) -> Vec<&'a str> {
    entries
        .iter()
        .filter(|(entry, about_route)| !entry.read && *about_route)
        .map(|(entry, _)| entry.id)
        .collect()
}

/// A finished download as the notifier needs it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FinishedDownload<'a> {
    pub status: &'a str,
    pub title: &'a str,
    pub error_message: Option<&'a str>,
}

/// Body of the finished-download notification, by translation key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FinishedDownloadBody<'a> {
    /// `Downloads.Download Complete Template` with the download title.
    CompleteTemplate { title: &'a str },
    /// `Downloads.Download Failed Template` with the download title.
    FailedTemplate { title: &'a str },
    /// `Downloads.yt-dlp Not Found`, for an `ENOENT` failure.
    YtDlpNotFound,
}

/// What a finished download records in the bell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FinishedDownloadNotification<'a> {
    /// Target kind for the history entry: `"completed"` or `"failed"`.
    pub target_kind: &'a str,
    /// `Downloads.Download Complete` or `Downloads.Download Failed`.
    pub title_key: &'a str,
    pub body: FinishedDownloadBody<'a>,
    /// Include the download's thumbnail, only while notification
    /// images are allowed.
    pub include_thumbnail: bool,
}

/// The finished-download notification, or `None` while in-app
/// notifications do not show: the mode can change while translations
/// load, so the caller checks it at record time and passes the result.
pub fn finished_download_notification(
    download: FinishedDownload<'_>,
    shows_in_app: bool,
    images_allowed: bool,
) -> Option<FinishedDownloadNotification<'_>> {
    if !shows_in_app {
        return None;
    }
    let completed = download.status == "completed";
    Some(FinishedDownloadNotification {
        target_kind: if completed { "completed" } else { "failed" },
        title_key: if completed {
            "Downloads.Download Complete"
        } else {
            "Downloads.Download Failed"
        },
        body: if completed {
            FinishedDownloadBody::CompleteTemplate {
                title: download.title,
            }
        } else if download.error_message == Some("ENOENT") {
            FinishedDownloadBody::YtDlpNotFound
        } else {
            FinishedDownloadBody::FailedTemplate {
                title: download.title,
            }
        },
        include_thumbnail: images_allowed,
    })
}

/// IPC argument shapes the history handlers accept. Mark-read takes an
/// optional id (`undefined` marks all), remove requires a string id,
/// and anything else is ignored.
pub fn mark_read_argument_accepted(is_undefined: bool, is_string: bool) -> bool {
    is_undefined || is_string
}

pub fn remove_argument_accepted(is_string: bool) -> bool {
    is_string
}

/// A recorded notification is kept only while the bell shows, like
/// system notifications.
pub fn record_accepted(parsed: bool, shows_in_app: bool) -> bool {
    parsed && shows_in_app
}

/// Truncates as the source's `String.slice(0, max)` does, counting
/// UTF-16 code units.
pub fn truncate_utf16(text: &str, max_units: usize) -> String {
    let units: Vec<u16> = text.encode_utf16().take(max_units).collect();
    String::from_utf16_lossy(&units)
}

/// A comment or feed-item notification after validation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UrlNotification {
    pub title: String,
    pub body: String,
    pub thumbnail: Option<String>,
    pub silent: bool,
}

/// Validates a comment notification: title and body must be strings
/// (the caller checks the target first, as the source does), then both
/// are truncated and a non-string thumbnail is dropped. Comment
/// notifications are never silent.
pub fn comment_notification(
    title: Option<&str>,
    body: Option<&str>,
    thumbnail: Option<&str>,
) -> Option<UrlNotification> {
    Some(UrlNotification {
        title: truncate_utf16(title?, MAX_TITLE_LENGTH),
        body: truncate_utf16(body?, MAX_BODY_LENGTH),
        thumbnail: thumbnail.map(str::to_string),
        silent: false,
    })
}

/// Validates a feed-item notification like a comment one, except
/// `silent` is honored only when it is exactly `true`.
pub fn feed_item_notification(
    title: Option<&str>,
    body: Option<&str>,
    thumbnail: Option<&str>,
    silent_is_true: bool,
) -> Option<UrlNotification> {
    Some(UrlNotification {
        title: truncate_utf16(title?, MAX_TITLE_LENGTH),
        body: truncate_utf16(body?, MAX_BODY_LENGTH),
        thumbnail: thumbnail.map(str::to_string),
        silent: silent_is_true,
    })
}

/// Whether a system notification is shown once its thumbnail loaded:
/// native notifications must be supported and still wanted.
pub fn show_system_notification(supports_native: bool, is_wanted: bool) -> bool {
    supports_native && is_wanted
}

/// System notifications still on screen, by opaque id. Showing adds
/// one; closing removes it; clicking removes it and opens its link.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ActiveNotifications {
    ids: Vec<u64>,
}

impl ActiveNotifications {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn shown(&mut self, id: u64) {
        self.ids.push(id);
    }

    pub fn closed(&mut self, id: u64) {
        self.ids.retain(|active| *active != id);
    }

    /// Removes the clicked notification and reports that its link
    /// opens, as the source's click handler always opens it.
    pub fn clicked(&mut self, id: u64) -> bool {
        self.closed(id);
        true
    }

    pub fn is_active(&self, id: u64) -> bool {
        self.ids.contains(&id)
    }
}

/// A setting value as `applySetting` receives it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingValue<'a> {
    Text(&'a str),
    Bool(bool),
    Other,
}

/// The settings `setupNotifications` keeps.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotificationSettings {
    pub notification_mode: String,
    pub thumbnail_preference: String,
    pub blur_thumbnails: bool,
}

impl Default for NotificationSettings {
    fn default() -> Self {
        Self {
            notification_mode: DEFAULT_NOTIFICATION_MODE.to_string(),
            thumbnail_preference: String::new(),
            blur_thumbnails: false,
        }
    }
}

impl NotificationSettings {
    pub fn new() -> Self {
        Self::default()
    }

    /// Applies one setting, ignoring unknown ids. The mode only changes
    /// to a known mode, the thumbnail preference is stored as given
    /// (non-text values clear it here, where JavaScript would store
    /// them and the `!== 'hidden'` check would pass), and blur is on
    /// only for exactly `true`.
    pub fn apply_setting(&mut self, id: &str, value: SettingValue<'_>) {
        match id {
            "notificationMode" => {
                if let SettingValue::Text(mode) = value {
                    if NOTIFICATION_MODES.contains(&mode) {
                        self.notification_mode = mode.to_string();
                    }
                }
            }
            "thumbnailPreference" => {
                self.thumbnail_preference = match value {
                    SettingValue::Text(preference) => preference.to_string(),
                    _ => String::new(),
                };
            }
            "blurThumbnails" => {
                self.blur_thumbnails = value == SettingValue::Bool(true);
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry<'a>(id: &'a str, kind: &'a str, read: bool) -> HistoryEntry<'a> {
        HistoryEntry {
            id,
            kind,
            read,
            query_download_id: None,
        }
    }

    #[test]
    fn images_allowed_only_while_every_window_shows_them() {
        let shown = WindowThumbnailSettings {
            thumbnail_preference: Some("shown"),
            blur_thumbnails: Some(false),
        };
        let hidden = WindowThumbnailSettings {
            thumbnail_preference: Some("hidden"),
            blur_thumbnails: None,
        };
        let blurred = WindowThumbnailSettings {
            thumbnail_preference: None,
            blur_thumbnails: Some(true),
        };
        assert!(notification_images_allowed(&[shown], "hidden", true));
        assert!(!notification_images_allowed(
            &[shown, hidden],
            "shown",
            false
        ));
        assert!(!notification_images_allowed(&[blurred], "shown", false));
        // A window without own values falls back to the globals.
        let plain = WindowThumbnailSettings::default();
        assert!(notification_images_allowed(&[plain], "shown", false));
        assert!(!notification_images_allowed(&[plain], "hidden", false));
        assert!(!notification_images_allowed(&[plain], "shown", true));
        // No shown windows: the globals alone decide.
        assert!(notification_images_allowed(&[], "shown", false));
        assert!(!notification_images_allowed(&[], "hidden", false));
        assert!(!notification_images_allowed(&[], "shown", true));
    }

    #[test]
    fn foreground_and_visible_window_predicates() {
        let alive = WindowState {
            destroyed: false,
            visible: true,
            minimized: false,
            is_opentubex_url: true,
        };
        assert!(is_foreground_window(Some(alive)));
        assert!(!is_foreground_window(None));
        assert!(!is_foreground_window(Some(WindowState {
            destroyed: true,
            ..alive
        })));
        assert!(!is_foreground_window(Some(WindowState {
            is_opentubex_url: false,
            ..alive
        })));

        assert!(is_visible_window(alive));
        assert!(!is_visible_window(WindowState {
            visible: false,
            ..alive
        }));
        assert!(!is_visible_window(WindowState {
            minimized: true,
            ..alive
        }));
        assert!(!is_visible_window(WindowState {
            destroyed: true,
            ..alive
        }));
        assert!(!is_visible_window(WindowState {
            is_opentubex_url: false,
            ..alive
        }));
    }

    #[test]
    fn started_entries_for_the_ended_download_are_removed() {
        let mut started = entry("a", "download-started", false);
        started.query_download_id = Some("7");
        let mut other = entry("b", "download-started", false);
        other.query_download_id = Some("8");
        let entries = [started, other, entry("c", "upload", false)];
        assert_eq!(started_download_entry_ids(&entries, "7"), ["a"]);
        assert!(started_download_entry_ids(&entries, "9").is_empty());
    }

    #[test]
    fn background_tab_marks_unread_route_entries_read() {
        let entries = [
            (entry("a", "upload", false), true),
            (entry("b", "upload", true), true),
            (entry("c", "upload", false), false),
        ];
        assert_eq!(background_tab_read_entry_ids(&entries), ["a"]);
    }

    #[test]
    fn finished_download_records_by_status_and_mode() {
        let completed = FinishedDownload {
            status: "completed",
            title: "Video",
            error_message: None,
        };
        assert_eq!(
            finished_download_notification(completed, true, true),
            Some(FinishedDownloadNotification {
                target_kind: "completed",
                title_key: "Downloads.Download Complete",
                body: FinishedDownloadBody::CompleteTemplate { title: "Video" },
                include_thumbnail: true,
            })
        );
        // In-app notifications off: nothing is recorded.
        assert_eq!(finished_download_notification(completed, false, true), None);

        let failed = FinishedDownload {
            status: "failed",
            title: "Video",
            error_message: Some("network"),
        };
        let notification = finished_download_notification(failed, true, false).unwrap();
        assert_eq!(notification.target_kind, "failed");
        assert_eq!(notification.title_key, "Downloads.Download Failed");
        assert_eq!(
            notification.body,
            FinishedDownloadBody::FailedTemplate { title: "Video" }
        );
        assert!(!notification.include_thumbnail);

        let missing = FinishedDownload {
            error_message: Some("ENOENT"),
            ..failed
        };
        assert_eq!(
            finished_download_notification(missing, true, false)
                .unwrap()
                .body,
            FinishedDownloadBody::YtDlpNotFound
        );
    }

    #[test]
    fn ipc_arguments_and_recording_are_gated() {
        assert!(mark_read_argument_accepted(true, false));
        assert!(mark_read_argument_accepted(false, true));
        assert!(!mark_read_argument_accepted(false, false));
        assert!(remove_argument_accepted(true));
        assert!(!remove_argument_accepted(false));
        assert!(record_accepted(true, true));
        assert!(!record_accepted(true, false));
        assert!(!record_accepted(false, true));
    }

    #[test]
    fn comment_and_feed_notifications_validate_and_truncate() {
        let long_title = "x".repeat(250);
        let comment = comment_notification(Some(&long_title), Some("body"), None).unwrap();
        assert_eq!(comment.title.len(), MAX_TITLE_LENGTH);
        assert_eq!(comment.body, "body");
        assert_eq!(comment.thumbnail, None);
        assert!(!comment.silent);
        assert_eq!(comment_notification(None, Some("body"), None), None);
        assert_eq!(comment_notification(Some("t"), None, None), None);

        let feed = feed_item_notification(Some("t"), Some("b"), Some("img"), true).unwrap();
        assert!(feed.silent);
        assert_eq!(feed.thumbnail.as_deref(), Some("img"));
        let feed = feed_item_notification(Some("t"), Some("b"), None, false).unwrap();
        assert!(!feed.silent);
        assert_eq!(feed_item_notification(None, Some("b"), None, true), None);
    }

    #[test]
    fn truncation_counts_utf16_units() {
        // One astral character is two UTF-16 units.
        assert_eq!(truncate_utf16("a\u{1F600}b", 3), "a\u{1F600}");
        assert_eq!(truncate_utf16("abc", 10), "abc");
        assert_eq!(truncate_utf16("abc", 0), "");
    }

    #[test]
    fn system_notification_shows_only_when_supported_and_wanted() {
        assert!(show_system_notification(true, true));
        assert!(!show_system_notification(false, true));
        assert!(!show_system_notification(true, false));
    }

    #[test]
    fn active_notifications_close_and_click_open() {
        let mut active = ActiveNotifications::new();
        active.shown(1);
        active.shown(2);
        assert!(active.is_active(1));
        active.closed(1);
        assert!(!active.is_active(1));
        assert!(active.clicked(2));
        assert!(!active.is_active(2));
    }

    #[test]
    fn apply_setting_validates_mode_and_blur() {
        let mut settings = NotificationSettings::new();
        assert_eq!(settings.notification_mode, "both");
        assert_eq!(settings.thumbnail_preference, "");
        assert!(!settings.blur_thumbnails);

        settings.apply_setting("notificationMode", SettingValue::Text("system"));
        assert_eq!(settings.notification_mode, "system");
        settings.apply_setting("notificationMode", SettingValue::Text("bogus"));
        assert_eq!(settings.notification_mode, "system");
        settings.apply_setting("notificationMode", SettingValue::Bool(true));
        assert_eq!(settings.notification_mode, "system");

        settings.apply_setting("thumbnailPreference", SettingValue::Text("hidden"));
        assert_eq!(settings.thumbnail_preference, "hidden");

        settings.apply_setting("blurThumbnails", SettingValue::Bool(true));
        assert!(settings.blur_thumbnails);
        settings.apply_setting("blurThumbnails", SettingValue::Text("true"));
        assert!(!settings.blur_thumbnails);

        settings.apply_setting("unknown", SettingValue::Text("x"));
        assert_eq!(settings.notification_mode, "system");
    }
}

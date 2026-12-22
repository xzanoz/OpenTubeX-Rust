//! Sync progress label keys, ported from
//! `src/renderer/helpers/syncProgressLabel.js`.
//!
//! Caller boundary: the JavaScript original takes the translator `t` and
//! returns the translated label. Translation stays with the caller; this
//! module returns the i18n key for a sync stage, which the caller passes to
//! its translator. No JS parity test exists for this module, so the tests
//! below cover the branches of the source directly.

/// The i18n key labelling a sync `stage`. Unknown or missing stages fall
/// back to the generic sync-settings label, as in the original.
pub fn sync_progress_label_key(stage: Option<&str>) -> &'static str {
    match stage {
        Some("download") => "Settings.Sync Settings.Downloading encrypted data",
        Some("subscriptions") => "Settings.Sync Settings.Syncing subscriptions",
        Some("playlists") | Some("playlistBookmarks") => "Settings.Sync Settings.Syncing playlists",
        Some("history") => "Settings.Sync Settings.Syncing history",
        Some("watchStats") => "Settings.Sync Settings.Syncing statistics",
        Some("liveReminders") => "Home Page.Upcoming reminders",
        Some("notificationDismissals") => "Notification Center.Notifications",
        Some("searchHistory") => "Settings.Sync Settings.Syncing search history",
        Some("commentPins") => "Settings.Sync Settings.Syncing pinned comments",
        Some("profiles") => "Settings.Sync Settings.Syncing profiles",
        Some("sessions") | Some("sessionsV2") => "Settings.Sync Settings.Syncing open tabs",
        Some("settings") => "Settings.Sync Settings.Syncing settings",
        Some("upload") => "Settings.Sync Settings.Uploading encrypted data",
        Some("finishing") => "Settings.Sync Settings.Finishing sync",
        _ => "Settings.Sync Settings.Sync Settings",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_stages_have_their_labels() {
        assert_eq!(
            sync_progress_label_key(Some("download")),
            "Settings.Sync Settings.Downloading encrypted data"
        );
        assert_eq!(
            sync_progress_label_key(Some("liveReminders")),
            "Home Page.Upcoming reminders"
        );
        assert_eq!(
            sync_progress_label_key(Some("finishing")),
            "Settings.Sync Settings.Finishing sync"
        );
    }

    #[test]
    fn paired_stages_share_a_label() {
        assert_eq!(
            sync_progress_label_key(Some("playlists")),
            sync_progress_label_key(Some("playlistBookmarks"))
        );
        assert_eq!(
            sync_progress_label_key(Some("sessions")),
            sync_progress_label_key(Some("sessionsV2"))
        );
    }

    #[test]
    fn unknown_or_missing_stages_fall_back() {
        assert_eq!(
            sync_progress_label_key(Some("somethingElse")),
            "Settings.Sync Settings.Sync Settings"
        );
        assert_eq!(
            sync_progress_label_key(None),
            "Settings.Sync Settings.Sync Settings"
        );
    }
}

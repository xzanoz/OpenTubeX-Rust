//! Port of `src/main/libraryNotices.js`.
//!
//! Caller boundary: Electron windows, the trusted IPC handlers, the
//! datastore change/import subscriptions, and broadcasting
//! `LIBRARY_NOTICES_CHANGED` to every window stay with the caller. This
//! module owns the notice state the original keeps in its closure: each
//! notice shows once per start, stays pending until a window dismisses
//! it, and the E2E opt-in gate. A `true` return means the original
//! calls `sendNoticesChanged()`. There is no direct JavaScript unit
//! test for this module; the tests below follow the branches of the
//! source.

/// Console warning logged when an older version changed the library,
/// before the change itself.
pub const OLDER_VERSION_CHANGES_WARNING: &str = "Applied library changes made by an older version";

/// A library notice, by the key the renderer knows it under.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LibraryNotice {
    OlderVersionChanges,
    LibraryFormatChanged,
}

impl LibraryNotice {
    pub fn as_str(self) -> &'static str {
        match self {
            LibraryNotice::OlderVersionChanges => "olderVersionChanges",
            LibraryNotice::LibraryFormatChanged => "libraryFormatChanged",
        }
    }

    /// The notice a dismissal key names, or `None` for any other key,
    /// which the original's `pendingNotices.includes(key)` never matches.
    pub fn from_key(key: &str) -> Option<Self> {
        match key {
            "olderVersionChanges" => Some(LibraryNotice::OlderVersionChanges),
            "libraryFormatChanged" => Some(LibraryNotice::LibraryFormatChanged),
            _ => None,
        }
    }
}

/// The shown and pending notices of one app start.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LibraryNotices {
    shown: Vec<LibraryNotice>,
    pending: Vec<LibraryNotice>,
}

impl LibraryNotices {
    pub fn new() -> Self {
        Self::default()
    }

    /// `showNotice`: queues the notice and reports whether windows must
    /// be told. E2E profiles start from seeded NeDB files, so every test
    /// would import them; only tests that opt in with
    /// `OPENTUBEX_E2E_LIBRARY_NOTICES=true` see these notices, and a
    /// notice already shown this start never queues again, even after
    /// dismissal.
    pub fn show_notice(
        &mut self,
        key: LibraryNotice,
        e2e_user_data_dir_set: bool,
        e2e_library_notices: Option<&str>,
    ) -> bool {
        if e2e_user_data_dir_set && e2e_library_notices != Some("true") {
            return false;
        }
        if self.shown.contains(&key) {
            return false;
        }
        self.shown.push(key);
        self.pending.push(key);
        true
    }

    /// An older version changed the library: the caller logs
    /// [`OLDER_VERSION_CHANGES_WARNING`] with the change, then this
    /// queues the notice as [`LibraryNotices::show_notice`] does.
    pub fn on_older_version_changes(
        &mut self,
        e2e_user_data_dir_set: bool,
        e2e_library_notices: Option<&str>,
    ) -> bool {
        self.show_notice(
            LibraryNotice::OlderVersionChanges,
            e2e_user_data_dir_set,
            e2e_library_notices,
        )
    }

    /// The library format changed and was imported.
    pub fn on_library_format_changed(
        &mut self,
        e2e_user_data_dir_set: bool,
        e2e_library_notices: Option<&str>,
    ) -> bool {
        self.show_notice(
            LibraryNotice::LibraryFormatChanged,
            e2e_user_data_dir_set,
            e2e_library_notices,
        )
    }

    /// The `GET_LIBRARY_NOTICES` answer: the pending notices for an app
    /// window, nothing for any other sender. Windows that have not
    /// loaded yet get the notices once they mount, so this is read
    /// fresh each time rather than pushed once.
    pub fn pending_notices(&self, is_app_window: bool) -> &[LibraryNotice] {
        if is_app_window {
            &self.pending
        } else {
            &[]
        }
    }

    /// The `DISMISS_LIBRARY_NOTICE` handler: one window dismissing a
    /// pending notice removes it for every window and reports whether
    /// windows must be told. Dismissals from other senders, of unknown
    /// keys, or of notices not pending change nothing.
    pub fn dismiss_notice(&mut self, is_app_window: bool, key: Option<LibraryNotice>) -> bool {
        let Some(key) = key else {
            return false;
        };
        if !is_app_window || !self.pending.contains(&key) {
            return false;
        }
        self.pending.retain(|notice| *notice != key);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notice_keys_round_trip_and_unknown_keys_match_nothing() {
        for notice in [
            LibraryNotice::OlderVersionChanges,
            LibraryNotice::LibraryFormatChanged,
        ] {
            assert_eq!(LibraryNotice::from_key(notice.as_str()), Some(notice));
        }
        assert_eq!(LibraryNotice::from_key(""), None);
        assert_eq!(LibraryNotice::from_key("olderVersionChange"), None);
    }

    #[test]
    fn each_notice_shows_once_per_start() {
        let mut notices = LibraryNotices::new();
        assert!(notices.on_older_version_changes(false, None));
        assert!(!notices.on_older_version_changes(false, None));
        assert!(notices.on_library_format_changed(false, None));
        assert_eq!(
            notices.pending_notices(true),
            &[
                LibraryNotice::OlderVersionChanges,
                LibraryNotice::LibraryFormatChanged
            ]
        );
        // Dismissing does not let the same notice show again this start.
        assert!(notices.dismiss_notice(true, Some(LibraryNotice::OlderVersionChanges)));
        assert!(!notices.on_older_version_changes(false, None));
        assert_eq!(
            notices.pending_notices(true),
            &[LibraryNotice::LibraryFormatChanged]
        );
    }

    #[test]
    fn e2e_profiles_see_notices_only_when_they_opt_in() {
        let mut notices = LibraryNotices::new();
        assert!(!notices.on_library_format_changed(true, None));
        assert!(!notices.on_library_format_changed(true, Some("false")));
        assert!(!notices.on_library_format_changed(true, Some("TRUE")));
        assert!(notices.pending_notices(true).is_empty());
        // The gated attempts did not mark it shown.
        assert!(notices.on_library_format_changed(true, Some("true")));
        // Outside E2E the opt-in value does not matter.
        let mut notices = LibraryNotices::new();
        assert!(notices.on_library_format_changed(false, Some("false")));
    }

    #[test]
    fn only_app_windows_read_and_dismiss() {
        let mut notices = LibraryNotices::new();
        assert!(notices.on_older_version_changes(false, None));
        assert!(notices.pending_notices(false).is_empty());
        assert!(!notices.dismiss_notice(false, Some(LibraryNotice::OlderVersionChanges)));
        assert!(!notices.dismiss_notice(true, None));
        assert!(!notices.dismiss_notice(true, Some(LibraryNotice::LibraryFormatChanged)));
        assert_eq!(
            notices.pending_notices(true),
            &[LibraryNotice::OlderVersionChanges]
        );
        assert!(notices.dismiss_notice(true, Some(LibraryNotice::OlderVersionChanges)));
        assert!(notices.pending_notices(true).is_empty());
        // A second dismissal of the same notice changes nothing.
        assert!(!notices.dismiss_notice(true, Some(LibraryNotice::OlderVersionChanges)));
    }
}

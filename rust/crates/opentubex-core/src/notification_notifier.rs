//! Port of `createNotifier` and `createSystemNotificationLinks` in
//! `src/main/notificationHistory.js`, reduced to their decisions. The name
//! differs from the source basename because `notification_history` is the
//! port of `src/notificationHistory.js` and `main_notification_history`
//! holds the desktop history from the same file.
//!
//! Caller boundary: showing the system notification (including its
//! thumbnail load), showing in-app, the history `add`/`list` calls, and
//! the notification objects' events and `close()` stay with the caller,
//! which re-reads the mode and windows at the points the source does and
//! feeds the answers in. Modes are inlined from `src/notificationModes.js`
//! (ported in `notification_modes`). The unit tests below mirror the
//! notifier and link cases of `tests/unit/notification-history.test.mjs`.

/// How notifications reach the user (`NotificationMode`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotificationMode {
    Both,
    InApp,
    System,
    Off,
}

impl NotificationMode {
    /// The bell keeps it, and a window in use shows it.
    pub fn shows_in_app(self) -> bool {
        matches!(self, NotificationMode::Both | NotificationMode::InApp)
    }

    pub fn shows_system(self) -> bool {
        matches!(self, NotificationMode::Both | NotificationMode::System)
    }
}

/// The saved entry as `history.add` resolves it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SavedEntry {
    /// Another device removed it, or already read it: stay silent.
    Dismissed,
    /// Saved unread; the bell keeps it.
    Unread,
    /// It could not be saved: the system still shows it, unlinked.
    Unsaved,
}

/// First decision of `notify`: what to do before anything is shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotifyStart {
    /// Mode is `off`: nothing at all.
    Silent,
    /// Save to the history first (in-app modes with a target).
    SaveToHistory,
    /// No history entry: go straight to the system check.
    SystemOnly,
}

pub fn notify_start(mode: NotificationMode, has_target: bool) -> NotifyStart {
    if mode == NotificationMode::Off {
        NotifyStart::Silent
    } else if mode.shows_in_app() && has_target {
        NotifyStart::SaveToHistory
    } else {
        NotifyStart::SystemOnly
    }
}

/// Which window shows the notification in the app, after the entry was
/// saved. The mode and windows are re-read here, as they may have changed
/// while saving. With both, only a focused window takes it from the
/// system; in-app only also uses a visible one, as the system shows
/// nothing. `W` is the caller's window handle.
pub fn in_app_window<W: Copy>(
    mode_now: NotificationMode,
    foreground: Option<W>,
    visible: Option<W>,
) -> Option<W> {
    if !mode_now.shows_in_app() {
        return None;
    }
    foreground.or(if mode_now.shows_system() {
        None
    } else {
        visible
    })
}

/// After the in-app check, whether the system shows it. The mode is read
/// again: turning notifications off while the bell saves silences it.
pub fn show_system(mode_now: NotificationMode) -> bool {
    mode_now.shows_system()
}

/// The `isWanted` callback handed to `showSystemNotification`, consulted
/// once a thumbnail loaded, as the mode may have changed meanwhile.
pub fn system_still_wanted(mode_now: NotificationMode) -> bool {
    mode_now.shows_system()
}

/// What to do with a shown system notification once it exists.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinkDecision {
    /// No saved entry, no notification, or no linker: leave it alone.
    Leave,
    /// Link it to its entry, so opening or dismissing marks it read.
    Link,
    /// The entry was read or removed while it loaded: close it.
    Close,
}

/// `current` is the entry as the history lists it now (`None` when gone).
pub fn link_decision(
    has_entry: bool,
    has_notification: bool,
    has_linker: bool,
    current_read: Option<bool>,
) -> LinkDecision {
    if !has_entry || !has_notification || !has_linker {
        LinkDecision::Leave
    } else if current_read == Some(false) {
        LinkDecision::Link
    } else {
        LinkDecision::Close
    }
}

/// Keeps system notifications in step with their entries: opening or
/// dismissing one marks its entry read, and reading or removing the entry
/// closes it. Notification handles are caller-chosen ids.
#[derive(Clone, Debug, Default)]
pub struct SystemNotificationLinks {
    links: Vec<(String, u64)>,
}

impl SystemNotificationLinks {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn link(&mut self, entry_id: &str, notification: u64) {
        self.links.retain(|(id, _)| id != entry_id);
        self.links.push((entry_id.to_string(), notification));
    }

    fn take(&mut self, entry_id: &str, notification: u64) -> bool {
        if self
            .links
            .iter()
            .any(|(id, linked)| id == entry_id && *linked == notification)
        {
            self.links.retain(|(id, _)| id != entry_id);
            true
        } else {
            false
        }
    }

    /// A click marks the entry read, once.
    pub fn on_click(&mut self, entry_id: &str, notification: u64) -> bool {
        self.take(entry_id, notification)
    }

    /// A close marks the entry read only when the user dismissed it.
    /// Windows also reports notifications that time out into the action
    /// center, where closing them still removes them; macOS only reports
    /// dismissals, while Linux also reports expired ones without a reason.
    pub fn on_close(
        &mut self,
        entry_id: &str,
        notification: u64,
        reason: Option<&str>,
        platform: &str,
    ) -> bool {
        let dismissed = match reason {
            Some(reason) => reason == "userCanceled",
            None => platform == "darwin",
        };
        dismissed && self.take(entry_id, notification)
    }

    /// Reading or removing entries closes their notifications. Returns the
    /// handles to close; closing one does not mark its entry read again,
    /// as the link is already gone.
    pub fn close(&mut self, entry_ids: &[&str]) -> Vec<u64> {
        let mut closing = Vec::new();
        for id in entry_ids {
            if let Some(position) = self.links.iter().position(|(linked, _)| linked == id) {
                closing.push(self.links.remove(position).1);
            }
        }
        closing
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use NotificationMode::*;

    #[test]
    fn the_mode_decides_between_the_system_the_app_and_the_bell() {
        // Mirrors the mode matrix of the JS test of the same name.
        assert_eq!(notify_start(Both, true), NotifyStart::SaveToHistory);
        assert_eq!(notify_start(InApp, true), NotifyStart::SaveToHistory);
        assert_eq!(notify_start(System, true), NotifyStart::SystemOnly);
        assert_eq!(notify_start(Off, true), NotifyStart::Silent);
        // Without a target there is nothing for the bell to keep.
        assert_eq!(notify_start(Both, false), NotifyStart::SystemOnly);

        // Both, in the background: the system shows it, the bell keeps it.
        assert_eq!(in_app_window(Both, None, Some("visible")), None);
        assert!(show_system(Both));
        // Both, focused: the window shows it instead of the system.
        assert_eq!(
            in_app_window(Both, Some("window"), Some("visible")),
            Some("window")
        );
        // System only never shows in the app.
        assert_eq!(in_app_window(System, Some("window"), Some("visible")), None);
        assert!(show_system(System));
        // In-app only: focused, else visible, else the bell alone.
        assert_eq!(
            in_app_window(InApp, Some("window"), Some("visible")),
            Some("window")
        );
        assert_eq!(in_app_window(InApp, None, Some("visible")), Some("visible"));
        assert_eq!(in_app_window::<&str>(InApp, None, None), None);
        assert!(!show_system(InApp));
        // Off shows nothing anywhere.
        assert_eq!(in_app_window(Off, Some("window"), Some("visible")), None);
        assert!(!show_system(Off));
    }

    #[test]
    fn changes_while_saving_or_loading_are_honored() {
        // A window that loses focus while the bell saves gets a system
        // notification instead.
        assert_eq!(in_app_window::<&str>(Both, None, None), None);
        assert!(show_system(Both));
        // Turning notifications off while the bell saves, or while the
        // thumbnail loads, shows no system notification.
        assert!(!show_system(Off));
        assert!(!system_still_wanted(Off));
        assert!(system_still_wanted(System));
    }

    #[test]
    fn dismissed_entries_reach_neither_the_app_nor_the_system() {
        // `add` resolving null or read ends `notify` before either shows;
        // only an unsaved entry still reaches the system, unlinked.
        assert_eq!(link_decision(false, true, true, None), LinkDecision::Leave);
        assert_eq!(
            link_decision(true, false, true, Some(false)),
            LinkDecision::Leave
        );
        assert_eq!(
            link_decision(true, true, false, Some(false)),
            LinkDecision::Leave
        );
    }

    #[test]
    fn an_entry_read_or_removed_while_loading_closes_instead_of_staying() {
        assert_eq!(
            link_decision(true, true, true, Some(true)),
            LinkDecision::Close
        );
        assert_eq!(link_decision(true, true, true, None), LinkDecision::Close);
        assert_eq!(
            link_decision(true, true, true, Some(false)),
            LinkDecision::Link
        );
    }

    #[test]
    fn system_notifications_and_their_entries_stay_in_step() {
        let mut links = SystemNotificationLinks::new();
        for (index, id) in ["clicked", "dismissed", "timed out", "read in the app"]
            .iter()
            .enumerate()
        {
            links.link(id, index as u64);
        }
        let mut read = Vec::new();
        if links.on_click("clicked", 0) {
            read.push("clicked");
        }
        if links.on_close("dismissed", 1, Some("userCanceled"), "win32") {
            read.push("dismissed");
        }
        if links.on_close("timed out", 2, Some("timedOut"), "win32") {
            read.push("timed out");
        }
        assert_eq!(read, ["clicked", "dismissed"]);

        // Windows keeps notifications that timed out in its action center,
        // so it can still be closed; the clicked one is already gone.
        assert_eq!(
            links.close(&["read in the app", "clicked", "timed out"]),
            [3, 2]
        );
        // Closing it does not mark the entry read again.
        assert!(!links.on_close("read in the app", 3, Some("userCanceled"), "win32"));
    }

    #[test]
    fn only_dismissals_mark_entries_read_which_linux_cannot_tell_from_expired() {
        for (platform, expected) in [("darwin", true), ("linux", false), ("win32", false)] {
            let mut links = SystemNotificationLinks::new();
            links.link("1", 7);
            assert_eq!(
                links.on_close("1", 7, None, platform),
                expected,
                "{platform}"
            );
        }
        // A close from a notification that is no longer the linked one is
        // ignored, as is a second click.
        let mut links = SystemNotificationLinks::new();
        links.link("1", 7);
        links.link("1", 8);
        assert!(!links.on_close("1", 7, Some("userCanceled"), "win32"));
        assert!(links.on_click("1", 8));
        assert!(!links.on_click("1", 8));
    }
}

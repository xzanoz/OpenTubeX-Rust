//! Mobile feed notifications, ported from
//! `src/renderer/helpers/mobileFeedNotifications.js`.
//!
//! Caller boundary: the store, the Capacitor local-notifications plugin,
//! the notification history, and showing notifications stay with the
//! caller, which feeds this module the values it reads at each step, in
//! the source's order, because some can change during the checks: whether
//! the notification is still wanted, the notification mode, whether the
//! app is hidden, the history entry that was added, and whether it is
//! quiet time. `shows_in_app_notifications` and
//! `shows_system_notifications` are inlined from `src/notificationModes.js`
//! so this file stands alone. No JavaScript unit test covers this file, so
//! the tests below follow the branches of the source.

/// Whether the bell keeps notifications, and the app shows them while it
/// is in use. An unknown mode shows neither, as in the source.
pub fn shows_in_app_notifications(mode: &str) -> bool {
    mode == "both" || mode == "inApp"
}

/// Whether notifications can appear as system notifications.
pub fn shows_system_notifications(mode: &str) -> bool {
    mode == "both" || mode == "system"
}

/// What showing a feed notification does first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FeedNotificationStep {
    /// Not wanted any more; show nothing.
    Skip,
    /// Android shows it like an upload, or leaves it to the visible app,
    /// which adds it to the history. Quiet time is passed as a function
    /// there, so the caller reads it when it delivers.
    DeliverAndroid,
    /// iOS: check the system permission first, as the system suspends
    /// hidden apps, also during the check, so the app may be visible
    /// again once it returns.
    CheckIosPermission,
}

pub fn feed_notification_step(is_android: bool, is_wanted: bool) -> FeedNotificationStep {
    if !is_wanted {
        FeedNotificationStep::Skip
    } else if is_android {
        FeedNotificationStep::DeliverAndroid
    } else {
        FeedNotificationStep::CheckIosPermission
    }
}

/// The history entry iOS added, as the source reads it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HistoryEntry {
    /// No entry was added.
    Missing,
    /// Read on another device already.
    Read,
    Unread,
}

/// What iOS does after the permission check.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IosFeedNotificationStep {
    /// Add the notification to the history, then continue with
    /// [`ios_after_history`].
    AddToHistory,
    /// Show it as a system notification if [`ios_system_notification`]
    /// allows it.
    MaybeSystem,
    Skip,
}

pub fn ios_after_permission(mode: &str) -> IosFeedNotificationStep {
    if shows_in_app_notifications(mode) {
        IosFeedNotificationStep::AddToHistory
    } else {
        IosFeedNotificationStep::MaybeSystem
    }
}

/// What iOS does with the history entry it added: show it in the app
/// while that is visible, otherwise fall through to the system check.
pub fn ios_after_history(entry: HistoryEntry, app_hidden: bool) -> IosFeedNotificationStep {
    match entry {
        HistoryEntry::Missing | HistoryEntry::Read => IosFeedNotificationStep::Skip,
        HistoryEntry::Unread if !app_hidden => IosFeedNotificationStep::Skip,
        HistoryEntry::Unread => IosFeedNotificationStep::MaybeSystem,
    }
}

/// Whether iOS shows the system notification, after the checks, during
/// which quiet time can begin. `silent` is read by the caller at that
/// point and decides the interruption level below.
pub fn ios_system_notification(granted: bool, is_wanted: bool, mode: &str) -> bool {
    granted && is_wanted && shows_system_notifications(mode)
}

/// The interruption level of the scheduled iOS notification: during quiet
/// hours iOS adds it to the list without lighting up the screen, and it
/// plays no sound for notifications that name none either way.
pub fn ios_interruption_level(silent: bool) -> Option<&'static str> {
    silent.then_some("passive")
}

/// The scheduled iOS notification never needs an exact alarm, as it is
/// shown right away, so the system does not ask the user to allow one.
pub const IOS_IS_EXACT_NOTIFICATION: bool = false;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unwanted_notifications_are_skipped_on_both_platforms() {
        assert_eq!(
            feed_notification_step(true, false),
            FeedNotificationStep::Skip
        );
        assert_eq!(
            feed_notification_step(false, false),
            FeedNotificationStep::Skip
        );
    }

    #[test]
    fn android_delivers_and_ios_checks_permission_first() {
        assert_eq!(
            feed_notification_step(true, true),
            FeedNotificationStep::DeliverAndroid
        );
        assert_eq!(
            feed_notification_step(false, true),
            FeedNotificationStep::CheckIosPermission
        );
    }

    #[test]
    fn ios_adds_to_history_only_for_in_app_modes() {
        assert_eq!(
            ios_after_permission("both"),
            IosFeedNotificationStep::AddToHistory
        );
        assert_eq!(
            ios_after_permission("inApp"),
            IosFeedNotificationStep::AddToHistory
        );
        assert_eq!(
            ios_after_permission("system"),
            IosFeedNotificationStep::MaybeSystem
        );
        assert_eq!(
            ios_after_permission("off"),
            IosFeedNotificationStep::MaybeSystem
        );
    }

    #[test]
    fn ios_history_entry_decides_between_app_and_system() {
        // Missing or already read: nothing more happens.
        assert_eq!(
            ios_after_history(HistoryEntry::Missing, true),
            IosFeedNotificationStep::Skip
        );
        assert_eq!(
            ios_after_history(HistoryEntry::Read, true),
            IosFeedNotificationStep::Skip
        );
        // Unread and visible: shown in the app, so no system notification.
        assert_eq!(
            ios_after_history(HistoryEntry::Unread, false),
            IosFeedNotificationStep::Skip
        );
        // Unread and hidden: falls through to the system check.
        assert_eq!(
            ios_after_history(HistoryEntry::Unread, true),
            IosFeedNotificationStep::MaybeSystem
        );
    }

    #[test]
    fn ios_system_notification_needs_grant_want_and_mode() {
        assert!(ios_system_notification(true, true, "both"));
        assert!(ios_system_notification(true, true, "system"));
        assert!(!ios_system_notification(false, true, "both"));
        assert!(!ios_system_notification(true, false, "both"));
        assert!(!ios_system_notification(true, true, "inApp"));
        assert!(!ios_system_notification(true, true, "off"));
        assert_eq!(ios_interruption_level(true), Some("passive"));
        assert_eq!(ios_interruption_level(false), None);
        assert!(!std::hint::black_box(IOS_IS_EXACT_NOTIFICATION));
    }
}

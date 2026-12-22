//! Capacitor live-reminder action routing, ported from
//! `initializeCapacitorLiveReminderActions` and
//! `takeFiredReminderEntry` in
//! `src/renderer/helpers/liveReminders.js`. The stored records are
//! ported in `live_reminder_records`, the scheduling decisions in
//! `live_reminder_scheduling`; the mode checks are inlined from
//! `src/notificationModes.js` (ported in `notification_modes`).
//!
//! Caller boundary: the Capacitor local-notifications plugin, the
//! notification history, timers, and app visibility stay with the
//! caller, which feeds each action's facts in and performs the
//! effects each plan names. There is no direct JavaScript unit test
//! for these decisions (the Capacitor tests drive the whole module
//! through a transformed source), so the tests follow the branches
//! of the source.

/// Whether the mode shows reminders in the app.
fn shows_in_app_notifications(mode: &str) -> bool {
    mode == "both" || mode == "inApp"
}

/// Whether the mode shows reminders as system notifications.
fn shows_system_notifications(mode: &str) -> bool {
    mode == "both" || mode == "system"
}

/// What taking a fired reminder's history entry does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TakeFiredEntryPlan {
    /// A stored record exists: record it as fired at
    /// `effective_start` (the earlier of its start and the due time
    /// it was taken at), then drop the record. Reading the reminders
    /// after they are due may have moved it already, so that entry
    /// is reused.
    RecordStored { effective_start: i64 },
    /// No record, and the mode shows nothing in the app: there is no
    /// entry to take (`undefined` in the original).
    NoEntry,
    /// No record, but the history already holds the reminder's
    /// entry: reuse it.
    ExistingEntry,
    /// No record and no entry: add one from the system
    /// notification's title and body.
    AddEntry,
    /// No record, no entry, and no usable notification text: the
    /// existing-entry lookup's `undefined` stands.
    NoEntryWithoutText,
}

/// The facts `takeFiredReminderEntry` reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TakeFiredFacts {
    /// The stored record's start, when one exists for the video.
    pub record_start: Option<i64>,
    /// When the reminder was taken as fired.
    pub due: i64,
    pub mode_shows_in_app: bool,
    /// Whether the history already holds a live-reminder entry for
    /// the video's target.
    pub existing_entry: bool,
    /// Whether the system notification carried string title and body.
    pub notification_has_text: bool,
}

/// Plan taking a fired reminder's entry.
pub fn take_fired_entry_plan(facts: &TakeFiredFacts) -> TakeFiredEntryPlan {
    if let Some(record_start) = facts.record_start {
        return TakeFiredEntryPlan::RecordStored {
            effective_start: record_start.min(facts.due),
        };
    }
    if !facts.mode_shows_in_app {
        return TakeFiredEntryPlan::NoEntry;
    }
    if facts.existing_entry {
        TakeFiredEntryPlan::ExistingEntry
    } else if facts.notification_has_text {
        TakeFiredEntryPlan::AddEntry
    } else {
        TakeFiredEntryPlan::NoEntryWithoutText
    }
}

/// What a recorded stored reminder resolves to when recording it
/// produced no entry: another device removed it (`null`) when the
/// mode shows in the app and the record had notification text, else
/// there is simply no entry (`undefined`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecordedEntryFallback {
    /// Removed on another device.
    Removed,
    /// No entry to show.
    NoEntry,
}

/// Decide the fallback for a stored record that recorded no entry.
pub fn recorded_entry_fallback(
    mode_shows_in_app: bool,
    record_has_text: bool,
) -> RecordedEntryFallback {
    if mode_shows_in_app && record_has_text {
        RecordedEntryFallback::Removed
    } else {
        RecordedEntryFallback::NoEntry
    }
}

/// Whether an added history entry stands or reads as removed: the
/// add can return nothing when another device removed the reminder.
pub fn added_entry_removed(entry_added: bool) -> bool {
    !entry_added
}

/// What a performed notification action does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActionPerformedPlan {
    /// Not a live reminder's action: the other-action handler's.
    OtherAction,
    /// Mark the reminder's history entry read and open the video.
    MarkReadAndOpen,
    /// A dismissal: mark read, open nothing.
    MarkReadOnly,
}

/// Route a performed action. The action can arrive before the app
/// moved the reminder to the history, so the caller collects fired
/// reminders before marking read either way.
pub fn action_performed_plan(video_id_is_string: bool, action_id: &str) -> ActionPerformedPlan {
    if !video_id_is_string {
        ActionPerformedPlan::OtherAction
    } else if action_id == "dismiss" {
        ActionPerformedPlan::MarkReadOnly
    } else {
        ActionPerformedPlan::MarkReadAndOpen
    }
}

/// Whether a received reminder stays a system notification without
/// further handling: system mode always, and both mode while the app
/// is not visible, including deliveries Android reports in the
/// background. The caller still collects fired reminders and emits
/// the update.
pub fn received_keeps_system(mode: &str, app_visible: bool) -> bool {
    mode == "system" || (mode == "both" && !app_visible)
}

/// The entry a received reminder took, as the routing sees it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReceivedEntry {
    /// No entry could be taken (`undefined`).
    Undefined,
    /// Another device removed the reminder (`null`).
    Removed,
    /// The history entry, read or not. Read entries were dismissed
    /// on another device.
    Present { read: bool },
}

/// What a received reminder does after its entry is taken.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReceivedPlan {
    /// Keep the system notification and forget the alarm was
    /// handled, so it can still fire there; emit the update.
    KeepSystem,
    /// Remove the delivered notification, collect fired reminders,
    /// and emit the update, showing the entry in the app when
    /// `show_in_app`.
    RemoveDelivered { show_in_app: bool },
}

/// Route a received reminder whose entry was taken. Without an entry
/// to show, the system notification stays, unless another device
/// removed the reminder; it also stays for an unread reminder when
/// the app left the screen while the history was read.
/// `shows_reminders_in_app` is the caller's full check (a foreground
/// handler is registered, the mode shows in the app, and the app is
/// visible).
pub fn received_plan(
    mode: &str,
    entry: ReceivedEntry,
    app_visible: bool,
    shows_reminders_in_app: bool,
) -> ReceivedPlan {
    let keep = shows_system_notifications(mode)
        && match entry {
            ReceivedEntry::Undefined => true,
            ReceivedEntry::Present { read: false } => !app_visible,
            ReceivedEntry::Removed | ReceivedEntry::Present { read: true } => false,
        };
    if keep {
        return ReceivedPlan::KeepSystem;
    }
    ReceivedPlan::RemoveDelivered {
        show_in_app: matches!(entry, ReceivedEntry::Present { read: false })
            && shows_reminders_in_app,
    }
}

/// Whether a received reminder was already handled, so its delivered
/// notification is simply removed: the foreground timer and the
/// system delivery race for the same alarm.
pub fn received_already_handled(handled: bool) -> bool {
    handled
}

/// Whether the in-app mode check a take reads holds for a mode,
/// exposed for the caller's facts.
pub fn mode_shows_in_app(mode: &str) -> bool {
    shows_in_app_notifications(mode)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts() -> TakeFiredFacts {
        TakeFiredFacts {
            record_start: None,
            due: 5_000,
            mode_shows_in_app: true,
            existing_entry: false,
            notification_has_text: true,
        }
    }

    #[test]
    fn stored_record_records_at_the_earlier_time() {
        assert_eq!(
            take_fired_entry_plan(&TakeFiredFacts {
                record_start: Some(4_000),
                ..facts()
            }),
            TakeFiredEntryPlan::RecordStored {
                effective_start: 4_000
            }
        );
        assert_eq!(
            take_fired_entry_plan(&TakeFiredFacts {
                record_start: Some(6_000),
                ..facts()
            }),
            TakeFiredEntryPlan::RecordStored {
                effective_start: 5_000
            }
        );
        // The record wins even when the mode shows nothing in app.
        assert_eq!(
            take_fired_entry_plan(&TakeFiredFacts {
                record_start: Some(4_000),
                mode_shows_in_app: false,
                ..facts()
            }),
            TakeFiredEntryPlan::RecordStored {
                effective_start: 4_000
            }
        );
    }

    #[test]
    fn without_a_record_the_history_decides() {
        assert_eq!(
            take_fired_entry_plan(&facts()),
            TakeFiredEntryPlan::AddEntry
        );
        assert_eq!(
            take_fired_entry_plan(&TakeFiredFacts {
                existing_entry: true,
                notification_has_text: false,
                ..facts()
            }),
            TakeFiredEntryPlan::ExistingEntry
        );
        assert_eq!(
            take_fired_entry_plan(&TakeFiredFacts {
                notification_has_text: false,
                ..facts()
            }),
            TakeFiredEntryPlan::NoEntryWithoutText
        );
        assert_eq!(
            take_fired_entry_plan(&TakeFiredFacts {
                mode_shows_in_app: false,
                existing_entry: true,
                ..facts()
            }),
            TakeFiredEntryPlan::NoEntry
        );
    }

    #[test]
    fn recorded_fallback_distinguishes_removed() {
        assert_eq!(
            recorded_entry_fallback(true, true),
            RecordedEntryFallback::Removed
        );
        assert_eq!(
            recorded_entry_fallback(true, false),
            RecordedEntryFallback::NoEntry
        );
        assert_eq!(
            recorded_entry_fallback(false, true),
            RecordedEntryFallback::NoEntry
        );
        assert!(added_entry_removed(false));
        assert!(!added_entry_removed(true));
        assert!(mode_shows_in_app("both"));
        assert!(mode_shows_in_app("inApp"));
        assert!(!mode_shows_in_app("system"));
        assert!(!mode_shows_in_app("off"));
    }

    #[test]
    fn performed_actions_route_by_video_and_dismiss() {
        assert_eq!(
            action_performed_plan(true, "tap"),
            ActionPerformedPlan::MarkReadAndOpen
        );
        assert_eq!(
            action_performed_plan(true, "dismiss"),
            ActionPerformedPlan::MarkReadOnly
        );
        assert_eq!(
            action_performed_plan(false, "dismiss"),
            ActionPerformedPlan::OtherAction
        );
        assert_eq!(
            action_performed_plan(false, "tap"),
            ActionPerformedPlan::OtherAction
        );
    }

    #[test]
    fn received_keeps_system_in_background_modes() {
        assert!(received_keeps_system("system", true));
        assert!(received_keeps_system("system", false));
        assert!(received_keeps_system("both", false));
        assert!(!received_keeps_system("both", true));
        assert!(!received_keeps_system("inApp", false));
        assert!(!received_keeps_system("off", false));
        assert!(received_already_handled(true));
        assert!(!received_already_handled(false));
    }

    #[test]
    fn received_plan_keeps_or_shows() {
        // No entry in a system-showing mode: the system keeps it.
        assert_eq!(
            received_plan("both", ReceivedEntry::Undefined, true, true),
            ReceivedPlan::KeepSystem
        );
        // In-app only has no system fallback.
        assert_eq!(
            received_plan("inApp", ReceivedEntry::Undefined, true, true),
            ReceivedPlan::RemoveDelivered { show_in_app: false }
        );
        // Removed elsewhere: take the delivered notification away.
        assert_eq!(
            received_plan("both", ReceivedEntry::Removed, true, true),
            ReceivedPlan::RemoveDelivered { show_in_app: false }
        );
        // Unread and visible: show it in the app.
        assert_eq!(
            received_plan("both", ReceivedEntry::Present { read: false }, true, true),
            ReceivedPlan::RemoveDelivered { show_in_app: true }
        );
        // Unread but the app left the screen: the system shows it.
        assert_eq!(
            received_plan("both", ReceivedEntry::Present { read: false }, false, false),
            ReceivedPlan::KeepSystem
        );
        // Read elsewhere: remove, show nothing, even hidden.
        assert_eq!(
            received_plan("both", ReceivedEntry::Present { read: true }, false, false),
            ReceivedPlan::RemoveDelivered { show_in_app: false }
        );
        // Unread and visible but no foreground handler: remove only.
        assert_eq!(
            received_plan("inApp", ReceivedEntry::Present { read: false }, true, false),
            ReceivedPlan::RemoveDelivered { show_in_app: false }
        );
    }
}

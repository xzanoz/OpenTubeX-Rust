//! The Capacitor live-reminder API surface of
//! `src/renderer/helpers/liveReminders.js`: `scheduleSystemReminder`'s
//! payload, the `capacitorLiveReminder` and `unavailableLiveReminder`
//! objects and the `liveReminder` selection between them and Electron,
//! the `afterModeChange` queue, `collectFiredCapacitorReminders`, and
//! the registration wiring of `initializeCapacitorLiveReminderActions`.
//! The stored records, scheduling decisions, and action routing are
//! already ported in `live_reminder_records`,
//! `live_reminder_scheduling`, and `live_reminder_actions`; none of
//! them names `capacitorLiveReminder`, `unavailableLiveReminder`, or
//! the system-notification payload, so this surface was not yet
//! ported.
//!
//! Caller boundary: `localStorage`, the Capacitor local-notifications
//! plugin, timers, and the notification history stay with the caller,
//! which performs each payload and queue step. Records are reduced to
//! the fields these plans read. No JavaScript unit test covers this
//! surface directly (the Capacitor tests drive the whole module
//! through a transformed source), so the tests below follow the
//! branches of the source.

/// The notification channel system reminders are scheduled on (also
/// in `live_reminder_records`).
pub const CHANNEL_ID: &str = "live-reminders";
/// The action type registered for reminder taps and dismissals.
pub const ACTION_TYPE_ID: &str = "live-reminder";

/// One system reminder as `scheduleSystemReminder` hands it to the
/// plugin. The previous alarm with the same ID is cancelled first, so
/// a reschedule replaces it instead of stacking. The alarm is not
/// exact, shows in the foreground, and may fire while the device
/// idles; the video ID rides in `extra` for the action handler.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SystemReminder {
    pub cancel_id_first: i64,
    pub id: i64,
    pub title: String,
    pub body: String,
    pub channel_id: &'static str,
    pub action_type_id: &'static str,
    pub is_exact_notification: bool,
    pub foreground: bool,
    pub at_ms: i64,
    pub allow_while_idle: bool,
    pub extra_video_id: String,
}

pub fn system_reminder(
    notification_id: i64,
    title: &str,
    body: &str,
    start_timestamp_ms: i64,
    video_id: &str,
) -> SystemReminder {
    SystemReminder {
        cancel_id_first: notification_id,
        id: notification_id,
        title: title.to_string(),
        body: body.to_string(),
        channel_id: CHANNEL_ID,
        action_type_id: ACTION_TYPE_ID,
        is_exact_notification: false,
        foreground: true,
        at_ms: start_timestamp_ms,
        allow_while_idle: true,
        extra_video_id: video_id.to_string(),
    }
}

/// Which `liveReminder` implementation a build gets: Electron's
/// bridge where present, the Capacitor one on Capacitor, and the
/// unavailable stub everywhere else. Electron wins even on a
/// Capacitor build, as the source's ternary order has it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LiveReminderKind {
    Electron,
    Capacitor,
    Unavailable,
}

pub fn live_reminder_kind(is_electron: bool, is_capacitor: bool) -> LiveReminderKind {
    if is_electron {
        LiveReminderKind::Electron
    } else if is_capacitor {
        LiveReminderKind::Capacitor
    } else {
        LiveReminderKind::Unavailable
    }
}

/// The unavailable stub's answers: no reminder, an empty list, and
/// schedule/cancel both report that nothing was done. Its
/// `onUpdated` still returns an unsubscribe function, so callers need
/// no platform check.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UnavailableAnswers {
    pub get_found: bool,
    pub list_len: usize,
    pub schedule_scheduled: bool,
    pub cancel_cancelled: bool,
    pub on_updated_returns_unsubscribe: bool,
}

pub const UNAVAILABLE_ANSWERS: UnavailableAnswers = UnavailableAnswers {
    get_found: false,
    list_len: 0,
    schedule_scheduled: false,
    cancel_cancelled: false,
    on_updated_returns_unsubscribe: true,
};

/// A stored record reduced to what `get` and `list` read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ApiRecord {
    pub video_id: String,
    pub start_timestamp_ms: i64,
}

/// `capacitorLiveReminder.get`: reading the records also writes them
/// back, which is what collects the fired ones, so the caller writes
/// even when nothing is found. `None` is the source's `null`.
pub fn api_get<'a>(records: &'a [ApiRecord], video_id: &str) -> Option<&'a ApiRecord> {
    records.iter().find(|record| record.video_id == video_id)
}

/// Whether `get` and `list` write the records back: always, as the
/// write is what drops the fired reminders from storage.
pub const API_READS_WRITE_BACK: bool = true;

/// `capacitorLiveReminder.list`: the records sorted by start time,
/// earliest first. The sort is the source's numeric subtraction, so
/// equal starts keep their stored order.
pub fn api_list(records: &[ApiRecord]) -> Vec<ApiRecord> {
    let mut sorted = records.to_vec();
    sorted.sort_by_key(|record| record.start_timestamp_ms);
    sorted
}

/// The `afterModeChange` queue that `schedule` and `cancel` run
/// through, so turning notifications off also cancels a reminder that
/// was being scheduled meanwhile and a resume cannot schedule a
/// cancelled reminder again. Each task's own result or failure goes
/// to its caller, but the chain itself swallows both, so one failed
/// task never blocks or fails the next.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ModeChangeQueue {
    queued: usize,
}

impl ModeChangeQueue {
    pub fn new() -> Self {
        Self::default()
    }

    /// Queue a task behind the ones already waiting; returns how many
    /// tasks run before it.
    pub fn enqueue(&mut self) -> usize {
        let before = self.queued;
        self.queued += 1;
        before
    }

    /// A task finished, successfully or not: the chain moves on
    /// either way.
    pub fn finish(&mut self, _succeeded: bool) {
        self.queued = self.queued.saturating_sub(1);
    }

    pub fn waiting(&self) -> usize {
        self.queued
    }
}

/// `collectFiredCapacitorReminders` reads the stored reminders only
/// on Capacitor; elsewhere it does nothing.
pub fn collect_fired_runs(is_capacitor: bool) -> bool {
    is_capacitor
}

/// The action type `initializeCapacitorLiveReminderActions`
/// registers before listening: no buttons, and iOS reports dismissals
/// as their own action. A failed registration is only logged; the
/// listeners are still added.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ActionTypeRegistration {
    pub id: &'static str,
    pub actions_len: usize,
    pub ios_custom_dismiss_action: bool,
    pub failure_is_only_logged: bool,
}

pub const ACTION_TYPE_REGISTRATION: ActionTypeRegistration = ActionTypeRegistration {
    id: ACTION_TYPE_ID,
    actions_len: 0,
    ios_custom_dismiss_action: true,
    failure_is_only_logged: true,
};

/// The plugin listeners initialization adds, in order: taps and
/// dismissals first (including the ones from before the app started,
/// which the system holds for the first listener only), then
/// deliveries.
pub const PLUGIN_LISTENERS: [&str; 2] = [
    "localNotificationActionPerformed",
    "localNotificationReceived",
];

/// The initialization wiring beyond the listeners, and its teardown.
/// Off Capacitor, initialization returns a no-op teardown and does
/// none of this. On Capacitor it also arms the foreground timers,
/// re-arms them on every reminder update and visibility change, and
/// the teardown removes both plugin listeners, the update listener,
/// and the visibility listener, clears the in-app shower, and arms
/// the timers one last time, in that order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InitializeWiring {
    pub registers_action_type: bool,
    pub adds_plugin_listeners: bool,
    pub sets_foreground_shower: bool,
    pub rearms_on_update: bool,
    pub rearms_on_visibility_change: bool,
    pub arms_foreground_timers: bool,
}

pub fn initialize_wiring(is_capacitor: bool) -> InitializeWiring {
    InitializeWiring {
        registers_action_type: is_capacitor,
        adds_plugin_listeners: is_capacitor,
        sets_foreground_shower: is_capacitor,
        rearms_on_update: is_capacitor,
        rearms_on_visibility_change: is_capacitor,
        arms_foreground_timers: is_capacitor,
    }
}

/// The teardown steps, in source order; empty off Capacitor, where
/// the returned function does nothing.
pub fn teardown_steps(is_capacitor: bool) -> Vec<&'static str> {
    if !is_capacitor {
        return Vec::new();
    }
    vec![
        "removeActionListener",
        "removeReceivedListener",
        "removeUpdateListener",
        "removeVisibilityListener",
        "clearForegroundShower",
        "armForegroundReminders",
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(video_id: &str, start: i64) -> ApiRecord {
        ApiRecord {
            video_id: video_id.to_string(),
            start_timestamp_ms: start,
        }
    }

    #[test]
    fn a_system_reminder_cancels_its_old_alarm_first() {
        let reminder = system_reminder(42, "Title", "Body", 1_700_000_000_000, "abc123");
        assert_eq!(reminder.cancel_id_first, 42);
        assert_eq!(reminder.id, 42);
        assert_eq!(reminder.channel_id, "live-reminders");
        assert_eq!(reminder.action_type_id, "live-reminder");
        assert!(!reminder.is_exact_notification);
        assert!(reminder.foreground);
        assert!(reminder.allow_while_idle);
        assert_eq!(reminder.at_ms, 1_700_000_000_000);
        assert_eq!(reminder.extra_video_id, "abc123");
    }

    #[test]
    fn electron_wins_the_implementation_selection() {
        assert_eq!(live_reminder_kind(true, true), LiveReminderKind::Electron);
        assert_eq!(live_reminder_kind(true, false), LiveReminderKind::Electron);
        assert_eq!(live_reminder_kind(false, true), LiveReminderKind::Capacitor);
        assert_eq!(
            live_reminder_kind(false, false),
            LiveReminderKind::Unavailable
        );
        assert_eq!(
            UNAVAILABLE_ANSWERS,
            UnavailableAnswers {
                get_found: false,
                list_len: 0,
                schedule_scheduled: false,
                cancel_cancelled: false,
                on_updated_returns_unsubscribe: true,
            }
        );
    }

    #[test]
    fn get_finds_by_video_and_list_sorts_by_start() {
        let records = vec![record("b", 200), record("a", 100), record("c", 100)];
        assert_eq!(
            api_get(&records, "a").map(|r| r.start_timestamp_ms),
            Some(100)
        );
        assert_eq!(api_get(&records, "missing"), None);
        let listed = api_list(&records);
        let ids: Vec<&str> = listed.iter().map(|r| r.video_id.as_str()).collect();
        // Equal starts keep their stored order.
        assert_eq!(ids, vec!["a", "c", "b"]);
        assert_eq!([API_READS_WRITE_BACK], [true]);
    }

    #[test]
    fn the_mode_change_queue_serializes_and_swallows_failures() {
        let mut queue = ModeChangeQueue::new();
        assert_eq!(queue.enqueue(), 0);
        assert_eq!(queue.enqueue(), 1);
        assert_eq!(queue.waiting(), 2);
        queue.finish(false);
        assert_eq!(queue.waiting(), 1);
        assert_eq!(queue.enqueue(), 1);
        queue.finish(true);
        queue.finish(true);
        assert_eq!(queue.waiting(), 0);
    }

    #[test]
    fn collecting_fired_reminders_is_capacitor_only() {
        assert!(collect_fired_runs(true));
        assert!(!collect_fired_runs(false));
    }

    #[test]
    fn initialization_registers_then_listens_and_teardown_reverses_it() {
        assert_eq!(ACTION_TYPE_REGISTRATION.id, "live-reminder");
        assert_eq!(ACTION_TYPE_REGISTRATION.actions_len, 0);
        assert_eq!(
            ACTION_TYPE_REGISTRATION,
            ActionTypeRegistration {
                id: "live-reminder",
                actions_len: 0,
                ios_custom_dismiss_action: true,
                failure_is_only_logged: true,
            }
        );
        assert_eq!(
            PLUGIN_LISTENERS,
            [
                "localNotificationActionPerformed",
                "localNotificationReceived"
            ]
        );
        let wiring = initialize_wiring(true);
        assert!(wiring.registers_action_type);
        assert!(wiring.arms_foreground_timers);
        let off = initialize_wiring(false);
        assert!(!off.registers_action_type);
        assert!(!off.adds_plugin_listeners);
        assert_eq!(teardown_steps(false), Vec::<&str>::new());
        assert_eq!(teardown_steps(true).len(), 6);
        assert_eq!(teardown_steps(true)[5], "armForegroundReminders");
    }
}

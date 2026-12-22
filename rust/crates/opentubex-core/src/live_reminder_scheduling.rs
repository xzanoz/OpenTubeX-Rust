//! Scheduling decisions of `src/renderer/helpers/liveReminders.js`
//! beyond the stored records already ported in `live_reminder_records`:
//! how a notification-mode change pauses or resumes the system schedule,
//! which reminders the foreground timers arm, which overdue alarms move
//! to the history, and when the permission is prompted. The mode checks
//! are inlined from `src/notificationModes.js` (ported in
//! `notification_modes`).
//!
//! Caller boundary: `localStorage`, the Capacitor local-notifications
//! plugin, timers, the notification history, and app visibility stay
//! with the caller, which feeds records, alarms, the current time, and
//! permission results in and performs the effects each plan names.
//!
//! No JavaScript unit test covers these decisions directly (the
//! Capacitor tests drive the whole module through a transformed source),
//! so the tests below follow the branches of the source.

pub fn shows_in_app_notifications(mode: &str) -> bool {
    mode == "both" || mode == "inApp"
}

pub fn shows_system_notifications(mode: &str) -> bool {
    mode == "both" || mode == "system"
}

/// Whether applying `mode` first collects the reminders that expired in
/// the previous mode, before reads in the new mode remove them.
pub fn collect_expired_before_mode_change(
    is_capacitor: bool,
    mode_applied: bool,
    previous: &str,
    mode: &str,
) -> bool {
    is_capacitor && mode_applied && previous != mode
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PausedStatePlan {
    /// The system schedule is paused in the new mode.
    pub paused: bool,
    /// Ask for the notification permission first: turning system
    /// notifications on needs it, off and in-app only never did.
    pub request_permission: bool,
    /// Read the pending reminders at all (pausing always cancels, since
    /// a resume that failed partway can leave alarms scheduled).
    pub read_pending: bool,
    /// Expired reminders leave without a history entry, because they
    /// never fired while notifications were off.
    pub drop_expired_without_history: bool,
    /// Record overdue undelivered alarms before cancelling them.
    pub record_overdue_before_cancel: bool,
    /// Cancel every pending system notification.
    pub cancel_all_pending: bool,
}

/// The shape of `applyPausedState` before the caller reads storage or
/// talks to the plugin. `was_paused` is the saved paused flag.
pub fn paused_state_plan(mode: &str, previous: &str, was_paused: bool) -> PausedStatePlan {
    let paused = !shows_system_notifications(mode);
    PausedStatePlan {
        paused,
        request_permission: !paused && !shows_system_notifications(previous),
        read_pending: paused || was_paused,
        drop_expired_without_history: mode == "off" || previous == "off",
        record_overdue_before_cancel: paused
            && shows_in_app_notifications(mode)
            && previous != "off",
        cancel_all_pending: paused,
    }
}

/// Whether the paused flag is saved after the change: only once the
/// system accepted it, so a failed change, or one without the
/// permission, is tried again at the next start.
pub fn save_paused_flag(paused: bool, pending_count: usize, granted: bool) -> bool {
    paused || pending_count == 0 || granted
}

/// Whether scheduling one reminder proceeds, given the checks in source
/// order: the premiere may have started before the toggle or while the
/// permission prompt was open, and synced reminders are kept while the
/// system schedules none. `permission_granted` is only consulted when
/// not paused.
pub fn schedule_reminder_proceeds(
    start_timestamp: i64,
    now: i64,
    paused: bool,
    permission_granted: bool,
    start_after_permission: i64,
    now_after_permission: i64,
) -> bool {
    if start_timestamp <= now {
        return false;
    }
    if !paused && !permission_granted {
        return false;
    }
    start_after_permission > now_after_permission
}

/// Whether the permission prompt is shown: only while the system still
/// allows it, so a denied permission is not requested again by every
/// automatic sync.
pub fn should_prompt_permission(status: &str) -> bool {
    status == "prompt" || status == "prompt-with-rationale"
}

pub const FOREGROUND_LEAD_MS: i64 = 3_000;
pub const MAX_TIMER_DELAY_MS: i64 = 2_147_483_647;

/// One reminder the foreground could show: a system alarm, or a stored
/// record without one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ForegroundCandidate {
    pub notification_id: i64,
    pub video_id: Option<&'static str>,
    /// When the reminder is due, epoch milliseconds; `None` for an
    /// unparseable schedule time.
    pub due_at: Option<i64>,
    /// How early the app shows it: the lead for system alarms, 0 for
    /// records without an alarm.
    pub lead_ms: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ForegroundTimer {
    pub notification_id: i64,
    /// When the timer fires, epoch milliseconds.
    pub at: i64,
    /// The delay to hand `setTimeout`, clamped at 0.
    pub delay_ms: i64,
}

/// Which foreground timers to arm. Nothing arms without a foreground
/// shower, in-app notifications, and a visible app; already-handled
/// alarms and timers beyond `setTimeout`'s range are skipped.
pub fn foreground_timers(
    candidates: &[ForegroundCandidate],
    handled_ids: &[i64],
    has_foreground_shower: bool,
    mode: &str,
    app_visible: bool,
    now: i64,
) -> Vec<ForegroundTimer> {
    if !has_foreground_shower || !shows_in_app_notifications(mode) || !app_visible {
        return Vec::new();
    }
    let mut timers = Vec::new();
    for candidate in candidates {
        let Some(due_at) = candidate.due_at else {
            continue;
        };
        if candidate.video_id.is_none() || handled_ids.contains(&candidate.notification_id) {
            continue;
        }
        let at = due_at - candidate.lead_ms;
        let delay = at - now;
        if delay > MAX_TIMER_DELAY_MS {
            continue;
        }
        timers.push(ForegroundTimer {
            notification_id: candidate.notification_id,
            at,
            delay_ms: delay.max(0),
        });
    }
    timers
}

/// The pending list `armForegroundReminders` builds: system alarms with
/// the lead, plus future stored records that have no alarm, without it.
/// Records are `(notification_id, start_timestamp)`; alarms are
/// `(notification_id, due_at)`.
pub fn foreground_candidates(
    alarms: &[(i64, Option<i64>)],
    records: &[(i64, i64)],
    mode: &str,
    now: i64,
) -> Vec<(i64, Option<i64>, i64)> {
    let mut pending: Vec<(i64, Option<i64>, i64)> = Vec::new();
    let alarm_ids: Vec<i64> = if shows_system_notifications(mode) {
        alarms.iter().map(|(id, _)| *id).collect()
    } else {
        Vec::new()
    };
    if shows_system_notifications(mode) {
        pending.extend(
            alarms
                .iter()
                .map(|(id, due)| (*id, *due, FOREGROUND_LEAD_MS)),
        );
    }
    pending.extend(
        records
            .iter()
            .filter(|(id, start)| *start > now && !alarm_ids.contains(id))
            .map(|(id, start)| (*id, Some(*start), 0)),
    );
    pending
}

/// Whether a fired reminder is recorded to the history at all: without
/// system alarms, as while System only waits for the permission, the
/// history is all that keeps them.
pub fn record_fired_reminders(mode: &str, paused: bool) -> bool {
    shows_in_app_notifications(mode) || mode != "off" && paused
}

/// One overdue alarm candidate from the plugin's pending list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OverdueAlarm<'a> {
    pub video_id: Option<&'a str>,
    pub has_title: bool,
    pub has_body: bool,
    pub due_at: Option<i64>,
}

/// The alarms that are due but undelivered, which move to the history
/// before cancelling leaves the app to show them.
pub fn overdue_alarms<'a>(alarms: &[OverdueAlarm<'a>], now: i64) -> Vec<OverdueAlarm<'a>> {
    alarms
        .iter()
        .copied()
        .filter(|alarm| {
            alarm.video_id.is_some()
                && alarm.has_title
                && alarm.has_body
                && alarm.due_at.is_some_and(|due| due <= now)
        })
        .collect()
}

/// Whether an overdue entry is already in the history: an entry for the
/// same video at or after `created_at - FOREGROUND_LEAD_MS` covers it,
/// since earlier entries are about an earlier premiere.
pub fn overdue_already_recorded(recorded: &[(bool, i64)], created_at: i64) -> bool {
    recorded
        .iter()
        .any(|(same_path, at)| *same_path && *at >= created_at - FOREGROUND_LEAD_MS)
}

/// What showing a reminder in the app does next, after the history
/// entry is taken. `entry` is `None` for no entry (another device
/// removed it), `Some(read)` otherwise.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShowInAppOutcome {
    /// Keep the system notification; the reminder can still fire there.
    KeepSystemNotification,
    /// Cancel the system alarm and show the entry in the app.
    CancelAndShow,
    /// Cancel the system alarm; the entry was read elsewhere, or there
    /// is nothing to show.
    CancelOnly,
    /// The app left the screen while the alarm was cancelled, so the
    /// system shows it after all, one second later.
    RescheduleSystem,
}

pub fn show_in_app_outcome(
    entry: Option<Option<bool>>,
    shows_in_app: bool,
    mode: &str,
) -> ShowInAppOutcome {
    // `entry` outer None: recording failed or no entry could be taken.
    let Some(entry) = entry else {
        return ShowInAppOutcome::KeepSystemNotification;
    };
    if entry.is_none() && !shows_in_app {
        return ShowInAppOutcome::KeepSystemNotification;
    }
    match entry {
        None => ShowInAppOutcome::CancelOnly,
        Some(true) => ShowInAppOutcome::CancelOnly,
        Some(false) => {
            if shows_in_app {
                ShowInAppOutcome::CancelAndShow
            } else if shows_system_notifications(mode) {
                ShowInAppOutcome::RescheduleSystem
            } else {
                ShowInAppOutcome::CancelOnly
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mode_checks() {
        assert!(shows_in_app_notifications("both"));
        assert!(shows_in_app_notifications("inApp"));
        assert!(!shows_in_app_notifications("system"));
        assert!(!shows_in_app_notifications("off"));
        assert!(shows_system_notifications("both"));
        assert!(shows_system_notifications("system"));
        assert!(!shows_system_notifications("inApp"));
        assert!(collect_expired_before_mode_change(
            true, true, "both", "off"
        ));
        assert!(!collect_expired_before_mode_change(
            true, true, "both", "both"
        ));
        assert!(!collect_expired_before_mode_change(
            true, false, "both", "off"
        ));
        assert!(!collect_expired_before_mode_change(
            false, true, "both", "off"
        ));
    }

    #[test]
    fn paused_state_plans() {
        let plan = paused_state_plan("off", "both", false);
        assert!(plan.paused && plan.read_pending && plan.cancel_all_pending);
        assert!(plan.drop_expired_without_history);
        assert!(!plan.request_permission);
        assert!(!plan.record_overdue_before_cancel);

        let plan = paused_state_plan("inApp", "both", false);
        assert!(plan.paused && plan.record_overdue_before_cancel);
        assert!(!plan.drop_expired_without_history);

        let plan = paused_state_plan("both", "inApp", true);
        assert!(!plan.paused && plan.request_permission && plan.read_pending);
        assert!(!plan.cancel_all_pending);

        let plan = paused_state_plan("system", "both", false);
        assert!(!plan.paused && !plan.request_permission && !plan.read_pending);

        assert!(save_paused_flag(true, 3, false));
        assert!(save_paused_flag(false, 0, false));
        assert!(save_paused_flag(false, 3, true));
        assert!(!save_paused_flag(false, 3, false));
    }

    #[test]
    fn schedule_gate_and_permission_prompt() {
        assert!(schedule_reminder_proceeds(
            2000, 1000, false, true, 2000, 1500
        ));
        assert!(!schedule_reminder_proceeds(
            1000, 1000, false, true, 2000, 1500
        ));
        assert!(!schedule_reminder_proceeds(
            2000, 1000, false, false, 2000, 1500
        ));
        // Paused reminders are kept without the permission.
        assert!(schedule_reminder_proceeds(
            2000, 1000, true, false, 2000, 1500
        ));
        // Started while the prompt was open.
        assert!(!schedule_reminder_proceeds(
            2000, 1000, false, true, 2000, 2000
        ));
        assert!(should_prompt_permission("prompt"));
        assert!(should_prompt_permission("prompt-with-rationale"));
        assert!(!should_prompt_permission("denied"));
        assert!(!should_prompt_permission("granted"));
    }

    #[test]
    fn foreground_timer_arming() {
        let candidates = [
            ForegroundCandidate {
                notification_id: 1,
                video_id: Some("a"),
                due_at: Some(10_000),
                lead_ms: FOREGROUND_LEAD_MS,
            },
            ForegroundCandidate {
                notification_id: 2,
                video_id: Some("b"),
                due_at: Some(5_000),
                lead_ms: 0,
            },
            ForegroundCandidate {
                notification_id: 3,
                video_id: None,
                due_at: Some(5_000),
                lead_ms: 0,
            },
            ForegroundCandidate {
                notification_id: 4,
                video_id: Some("d"),
                due_at: None,
                lead_ms: 0,
            },
            ForegroundCandidate {
                notification_id: 5,
                video_id: Some("e"),
                due_at: Some(i64::MAX / 2),
                lead_ms: 0,
            },
        ];
        let timers = foreground_timers(&candidates, &[2], true, "both", true, 1_000);
        assert_eq!(
            timers,
            [ForegroundTimer {
                notification_id: 1,
                at: 7_000,
                delay_ms: 6_000
            }]
        );
        assert!(foreground_timers(&candidates, &[], false, "both", true, 1_000).is_empty());
        assert!(foreground_timers(&candidates, &[], true, "system", true, 1_000).is_empty());
        assert!(foreground_timers(&candidates, &[], true, "both", false, 1_000).is_empty());
        // A due timer clamps its delay at 0.
        let timers = foreground_timers(&candidates[1..2], &[], true, "inApp", true, 9_000);
        assert_eq!(timers[0].delay_ms, 0);
    }

    #[test]
    fn foreground_candidate_list() {
        let alarms = [(1, Some(10_000)), (2, Some(20_000))];
        let records = [(2, 20_000), (3, 30_000), (4, 500)];
        assert_eq!(
            foreground_candidates(&alarms, &records, "both", 1_000),
            [
                (1, Some(10_000), FOREGROUND_LEAD_MS),
                (2, Some(20_000), FOREGROUND_LEAD_MS),
                (3, Some(30_000), 0),
            ]
        );
        // In-app only: no system alarms are read, records carry it.
        assert_eq!(
            foreground_candidates(&alarms, &records, "inApp", 1_000),
            [(2, Some(20_000), 0), (3, Some(30_000), 0)]
        );
    }

    #[test]
    fn fired_and_overdue_recording() {
        assert!(record_fired_reminders("both", false));
        assert!(record_fired_reminders("inApp", true));
        assert!(!record_fired_reminders("off", true));
        assert!(!record_fired_reminders("system", false));
        assert!(record_fired_reminders("system", true));

        let alarms = [
            OverdueAlarm {
                video_id: Some("a"),
                has_title: true,
                has_body: true,
                due_at: Some(500),
            },
            OverdueAlarm {
                video_id: Some("b"),
                has_title: true,
                has_body: true,
                due_at: Some(2_000),
            },
            OverdueAlarm {
                video_id: None,
                has_title: true,
                has_body: true,
                due_at: Some(500),
            },
        ];
        assert_eq!(overdue_alarms(&alarms, 1_000).len(), 1);
        assert!(overdue_already_recorded(&[(true, 8_000)], 10_000));
        assert!(!overdue_already_recorded(&[(true, 6_999)], 10_000));
        assert!(!overdue_already_recorded(&[(false, 10_000)], 10_000));
    }

    #[test]
    fn show_in_app_outcomes() {
        assert_eq!(
            show_in_app_outcome(None, true, "both"),
            ShowInAppOutcome::KeepSystemNotification
        );
        assert_eq!(
            show_in_app_outcome(Some(None), false, "both"),
            ShowInAppOutcome::KeepSystemNotification
        );
        assert_eq!(
            show_in_app_outcome(Some(None), true, "both"),
            ShowInAppOutcome::CancelOnly
        );
        assert_eq!(
            show_in_app_outcome(Some(Some(true)), true, "both"),
            ShowInAppOutcome::CancelOnly
        );
        assert_eq!(
            show_in_app_outcome(Some(Some(false)), true, "both"),
            ShowInAppOutcome::CancelAndShow
        );
        assert_eq!(
            show_in_app_outcome(Some(Some(false)), false, "both"),
            ShowInAppOutcome::RescheduleSystem
        );
        assert_eq!(
            show_in_app_outcome(Some(Some(false)), false, "inApp"),
            ShowInAppOutcome::CancelOnly
        );
    }
}

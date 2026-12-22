//! The pure scheduling decisions of `sync-server-scheduler.js`
//! (`src/renderer/helpers/sync-server-scheduler.js`), which decides
//! when to sync with the sync server: per-collection debounce
//! delays, one sync at a time, periodic checks, and replaying
//! edits that came due while the app was hidden.
//!
//! Caller boundary: timers, promises, the abort controller, the
//! sync lock, Android background holds and periodic tasks, live
//! connection state, settings and sync-state reads, and
//! `sync-server-scheduling.js` (which changes need a sync, recent
//! sync checks, reason toggles) stay with the caller; this module
//! decides from already-read state. Tests follow the scheduler
//! cases in `tests/unit/sync-server-scheduling.test.mjs`: history
//! waits for inactivity with a maximum wait, playback progress
//! syncs minutes apart while it continues, a manual sync cancels
//! pending event syncs, and stopping automatic sync cancels
//! pending changes. Preserved quirks: a full sync queued behind a
//! remote-only check re-checks the abort signal when it runs, and
//! the periodic check only skips recent syncs when nothing is
//! waiting to retry.

/// Debounce delay for collections without their own entry, with
/// no maximum wait.
pub const EVENT_SYNC_DEBOUNCE_MS: u64 = 1500;

/// Per-collection debounce: wait this long after the last change,
/// but never longer than the maximum wait from the first.
/// Playback records watch time and progress every few seconds and
/// each upload replaces the whole collection, so those sync soon
/// after playback stops and only every few minutes while it
/// continues. `None` maximum means unbounded.
pub fn event_sync_delay(reason: &str) -> (u64, Option<u64>) {
    match reason {
        "sessions" => (10_000, Some(30_000)),
        "history" => (30_000, Some(60_000)),
        "watchStats" | "playbackHistory" => (30_000, Some(10 * 60 * 1000)),
        _ => (EVENT_SYNC_DEBOUNCE_MS, None),
    }
}

/// How long from `now_ms` until a pending event sync is due: the
/// debounce delay, cut short by the maximum wait measured from
/// the first change, and never negative.
pub fn event_sync_due_in_ms(reason: &str, first_change_at_ms: i64, now_ms: i64) -> i64 {
    let (delay, max_wait) = event_sync_delay(reason);
    let by_delay = delay as i64;
    let due = match max_wait {
        Some(max_wait) => by_delay.min(first_change_at_ms + max_wait as i64 - now_ms),
        None => by_delay,
    };
    due.max(0)
}

/// Whether automatic sync may run at all: enabled, automatic, and
/// connected with a token.
pub fn auto_sync_enabled(enabled: bool, automatic: bool, has_token: bool) -> bool {
    enabled && automatic && has_token
}

/// What a `sync()` call does before any locking.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SyncGate {
    /// Sync is off: reject with "Enable sync first".
    RejectEnableFirst,
    /// No server connection: reject with "Connect to a sync
    /// server first".
    RejectConnectFirst,
    /// Offline, or an automatic sync whose signal already
    /// aborted: resolve to null without syncing.
    ResolveNull,
    /// A remote-only check is running and this call needs local
    /// work done, which the check cannot consume: queue behind it
    /// and re-enter `sync()` when it finishes.
    QueueBehindRemoteOnly,
    /// A sync that covers this call is already running: return
    /// its promise.
    JoinActive,
    /// Start a new sync under the lock.
    Start,
}

pub fn sync_gate(
    enabled: bool,
    has_token: bool,
    offline: bool,
    automatic: bool,
    auto_sync_aborted: bool,
    active_remote_only: Option<bool>,
    remote_only: bool,
) -> SyncGate {
    if !enabled {
        return SyncGate::RejectEnableFirst;
    }
    if !has_token {
        return SyncGate::RejectConnectFirst;
    }
    if offline || (automatic && auto_sync_aborted) {
        return SyncGate::ResolveNull;
    }
    match active_remote_only {
        Some(true) if !remote_only => SyncGate::QueueBehindRemoteOnly,
        Some(_) => SyncGate::JoinActive,
        None => SyncGate::Start,
    }
}

/// What the locked section of a starting sync does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LockedSync {
    /// State changed while waiting for the lock, or the last sync
    /// finished recently and this call asked to skip then: no
    /// sync runs, and automatic sync restarts without counting
    /// this as a sync that consumed pending edits.
    Skip,
    /// A remote-only check runs; pending event syncs stay.
    RunRemoteOnly,
    /// A full sync runs and consumes all pending edits, so their
    /// event timers are cleared first.
    RunFull,
}

pub fn locked_sync(
    enabled: bool,
    offline: bool,
    automatic: bool,
    auto_sync_aborted: bool,
    skip_if_recent: bool,
    recent_sync: bool,
    remote_only: bool,
) -> LockedSync {
    if !enabled || offline || (automatic && auto_sync_aborted) {
        return LockedSync::Skip;
    }
    if skip_if_recent && recent_sync {
        return LockedSync::Skip;
    }
    if remote_only {
        LockedSync::RunRemoteOnly
    } else {
        LockedSync::RunFull
    }
}

/// Whether `waitForActiveSync` had a sync to wait for.
pub fn wait_for_active_sync(has_active: bool) -> bool {
    has_active
}

/// Whether the periodic automatic check may start its timer:
/// automatic sync on, the `automatic` reason enabled, and no
/// timer already running. Starting always starts the live
/// connection first, whatever this decides.
pub fn periodic_timer_starts(
    timer_running: bool,
    auto_sync_on: bool,
    automatic_reason_enabled: bool,
) -> bool {
    !timer_running && auto_sync_on && automatic_reason_enabled
}

/// Whether the periodic check requests a sync when its timer
/// fires, and with which `skipIfRecent`. Live notifications
/// replace periodic downloads, but failed uploads, unshared
/// deletions, and reminders awaiting permission still retry; a
/// retry never skips for recency. `None` requests nothing: the
/// signal aborted, automatic sync turned off, the app went
/// offline, or a hidden Capacitor app leaves it to the visibility
/// handler.
#[allow(clippy::too_many_arguments)]
pub fn periodic_request(
    aborted: bool,
    auto_sync_on: bool,
    offline: bool,
    hidden_capacitor_app: bool,
    live_connected: bool,
    status_is_error: bool,
    deletion_marks_pending: bool,
    live_reminders_pending: bool,
    live_reminders_enabled: bool,
) -> Option<bool> {
    if aborted || !auto_sync_on || offline || hidden_capacitor_app {
        return None;
    }
    let retry_pending = status_is_error
        || deletion_marks_pending
        || (live_reminders_pending && live_reminders_enabled);
    if live_connected && !retry_pending {
        return None;
    }
    Some(!retry_pending)
}

/// Whether `schedule(reason)` arms an event timer: not aborted,
/// online, automatic sync on, and the reason enabled.
pub fn schedule_arms(
    auto_sync_aborted: bool,
    offline: bool,
    auto_sync_on: bool,
    reason_enabled: bool,
) -> bool {
    !auto_sync_aborted && !offline && auto_sync_on && reason_enabled
}

/// What a due event sync does once it has waited out any running
/// sync and confirmed it is still the pending one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EventSyncRun {
    /// Offline, automatic sync off, or the reason disabled since
    /// it was scheduled: drop it.
    Drop,
    /// iOS suspends a hidden app and would stall the sync until
    /// it resumes: remember the reason for `resumeHidden`.
    DeferHidden,
    /// Request the sync now; `skip_if_recent` only for the
    /// `automatic` reason, never for local edits.
    Request { skip_if_recent: bool },
}

pub fn event_sync_run(
    offline: bool,
    auto_sync_on: bool,
    reason_enabled: bool,
    hidden_ios_app: bool,
    reason: &str,
) -> EventSyncRun {
    if offline || !auto_sync_on || !reason_enabled {
        return EventSyncRun::Drop;
    }
    if hidden_ios_app {
        return EventSyncRun::DeferHidden;
    }
    EventSyncRun::Request {
        skip_if_recent: reason == "automatic",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn playback_collections_wait_minutes_history_a_minute() {
        assert_eq!(event_sync_delay("sessions"), (10_000, Some(30_000)));
        assert_eq!(event_sync_delay("history"), (30_000, Some(60_000)));
        assert_eq!(event_sync_delay("watchStats"), (30_000, Some(600_000)));
        assert_eq!(event_sync_delay("playbackHistory"), (30_000, Some(600_000)));
        assert_eq!(event_sync_delay("profiles"), (1500, None));
    }

    #[test]
    fn maximum_wait_cuts_the_debounce_short() {
        // History edited continuously: due 60s after the first edit.
        assert_eq!(event_sync_due_in_ms("history", 0, 10_000), 30_000);
        assert_eq!(event_sync_due_in_ms("history", 0, 45_000), 15_000);
        assert_eq!(event_sync_due_in_ms("history", 0, 90_000), 0);
        // No maximum wait: always the plain debounce.
        assert_eq!(event_sync_due_in_ms("profiles", 0, 90_000), 1500);
    }

    #[test]
    fn sync_gate_rejects_then_resolves_then_queues() {
        assert_eq!(
            sync_gate(false, false, false, false, false, None, false),
            SyncGate::RejectEnableFirst
        );
        assert_eq!(
            sync_gate(true, false, false, false, false, None, false),
            SyncGate::RejectConnectFirst
        );
        assert_eq!(
            sync_gate(true, true, true, false, false, None, false),
            SyncGate::ResolveNull
        );
        assert_eq!(
            sync_gate(true, true, false, true, true, None, false),
            SyncGate::ResolveNull
        );
        // A manual sync is not cancelled by the automatic abort.
        assert_eq!(
            sync_gate(true, true, false, false, true, None, false),
            SyncGate::Start
        );
    }

    #[test]
    fn full_sync_queues_behind_remote_only_check() {
        assert_eq!(
            sync_gate(true, true, false, false, false, Some(true), false),
            SyncGate::QueueBehindRemoteOnly
        );
        assert_eq!(
            sync_gate(true, true, false, false, false, Some(true), true),
            SyncGate::JoinActive
        );
        assert_eq!(
            sync_gate(true, true, false, false, false, Some(false), false),
            SyncGate::JoinActive
        );
    }

    #[test]
    fn locked_sync_skips_recent_and_clears_pending_only_when_full() {
        assert_eq!(
            locked_sync(true, false, true, false, true, true, false),
            LockedSync::Skip
        );
        assert_eq!(
            locked_sync(true, false, true, false, true, false, false),
            LockedSync::RunFull
        );
        assert_eq!(
            locked_sync(true, false, false, false, false, true, true),
            LockedSync::RunRemoteOnly
        );
        assert_eq!(
            locked_sync(false, false, false, false, false, false, false),
            LockedSync::Skip
        );
    }

    #[test]
    fn periodic_check_retries_pending_work_despite_live_connection() {
        // Live and nothing pending: no periodic download.
        assert_eq!(
            periodic_request(false, true, false, false, true, false, false, false, true),
            None
        );
        // Not live: check, skipping if a sync just finished.
        assert_eq!(
            periodic_request(false, true, false, false, false, false, false, false, true),
            Some(true)
        );
        // Error, deletions, or permitted reminders retry at once.
        assert_eq!(
            periodic_request(false, true, false, false, true, true, false, false, true),
            Some(false)
        );
        assert_eq!(
            periodic_request(false, true, false, false, true, false, true, false, true),
            Some(false)
        );
        assert_eq!(
            periodic_request(false, true, false, false, true, false, false, true, true),
            Some(false)
        );
        // Reminders without their toggle do not force a retry.
        assert_eq!(
            periodic_request(false, true, false, false, true, false, false, true, false),
            None
        );
        // Hidden Capacitor app and aborted signal request nothing.
        assert_eq!(
            periodic_request(false, true, false, true, false, true, false, false, true),
            None
        );
        assert_eq!(
            periodic_request(true, true, false, false, false, true, false, false, true),
            None
        );
    }

    #[test]
    fn event_sync_drops_defers_or_requests() {
        assert_eq!(
            event_sync_run(false, true, true, false, "history"),
            EventSyncRun::Request {
                skip_if_recent: false
            }
        );
        assert_eq!(
            event_sync_run(false, true, true, false, "automatic"),
            EventSyncRun::Request {
                skip_if_recent: true
            }
        );
        assert_eq!(
            event_sync_run(false, true, true, true, "history"),
            EventSyncRun::DeferHidden
        );
        assert_eq!(
            event_sync_run(true, true, true, false, "history"),
            EventSyncRun::Drop
        );
        assert_eq!(
            event_sync_run(false, false, true, false, "history"),
            EventSyncRun::Drop
        );
        assert_eq!(
            event_sync_run(false, true, false, false, "history"),
            EventSyncRun::Drop
        );
    }

    #[test]
    fn arming_and_timer_gates() {
        assert!(auto_sync_enabled(true, true, true));
        assert!(!auto_sync_enabled(true, true, false));
        assert!(schedule_arms(false, false, true, true));
        assert!(!schedule_arms(true, false, true, true));
        assert!(!schedule_arms(false, true, true, true));
        assert!(periodic_timer_starts(false, true, true));
        assert!(!periodic_timer_starts(true, true, true));
        assert!(!periodic_timer_starts(false, true, false));
        assert!(wait_for_active_sync(true));
        assert!(!wait_for_active_sync(false));
    }
}

//! Port of the pure decisions in
//! `src/renderer/composables/useFeedAutoRefresh.js`.
//!
//! Caller boundary: Vue watchers, timers, the Web Lock, storage of
//! the shared deadline, visibility and online events, and the
//! refresh itself stay with the caller. This module owns the run
//! state, when a deadline is (re)set, how long a timer waits, and
//! what a due refresh does. Times are milliseconds since the epoch,
//! as `Date.now()` gives; the interval is 0 while it doesn't apply.

/// The longest delay that `setTimeout` takes; later deadlines would
/// overflow the timer, which then fires right away.
pub const MAX_TIMER_DELAY_MS: i64 = (1 << 31) - 1;

/// The deadline a changed interval sets, once the settings have
/// loaded: a changed interval starts over, while a deadline from
/// before a restart stays because this only runs on change. Before
/// the data is ready, and the new interval does not apply, the
/// stored deadline is cleared or left alone as shown.
pub fn interval_change_deadline(
    data_ready: bool,
    interval_ms: i64,
    now_ms: i64,
) -> Option<Option<i64>> {
    if !data_ready {
        return None;
    }
    if interval_ms > 0 {
        Some(Some(now_ms + interval_ms))
    } else {
        Some(None)
    }
}

/// What scheduling does after clearing any pending timer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Schedule {
    /// Not active, settings not loaded, or no interval: no timer.
    Idle,
    /// No shared deadline yet: store this one, which schedules
    /// again through the watcher.
    StoreDeadline(i64),
    /// Wait this long, then refresh if due.
    SetTimer(i64),
}

/// Decide scheduling. The delay is clamped to `0..=MAX_TIMER_DELAY_MS`
/// so an overdue deadline fires at once and a far one cannot
/// overflow.
pub fn schedule(
    active: bool,
    data_ready: bool,
    interval_ms: i64,
    deadline: Option<i64>,
    now_ms: i64,
) -> Schedule {
    if !active || !data_ready || interval_ms <= 0 {
        return Schedule::Idle;
    }
    match deadline {
        None => Schedule::StoreDeadline(now_ms + interval_ms),
        Some(deadline) => Schedule::SetTimer((deadline - now_ms).clamp(0, MAX_TIMER_DELAY_MS)),
    }
}

/// Whether a due refresh may proceed, checked before taking the
/// lock and again after waiting for it: the same run, settings
/// loaded, the app visible, and online (`navigator.onLine` is only
/// `false` when definitely offline).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RefreshGate {
    pub same_run: bool,
    pub data_ready: bool,
    pub app_hidden: bool,
    pub definitely_offline: bool,
}

/// Evaluate the gate.
pub fn can_refresh(gate: RefreshGate) -> bool {
    gate.same_run && gate.data_ready && !gate.app_hidden && !gate.definitely_offline
}

/// What a due refresh does once it holds the lock.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DueAction {
    /// Another window refreshed first: adopt its stored deadline
    /// and schedule from it.
    AdoptDeadline(i64),
    /// The interval no longer applies.
    Skip,
    /// A running refresh counts as this one: only push the shared
    /// deadline out. It sets the next deadline again if it
    /// refreshes everything; a partial or cancelled one keeps this.
    PushDeadline(i64),
    /// Claim the next deadline, then refresh. Claiming first means
    /// a failed refresh, or one replaced by a manual refresh, does
    /// not make every window retry at once.
    ClaimAndRefresh(i64),
}

/// Decide the due action from the deadline reloaded from storage
/// under the lock, the current interval, and whether a refresh is
/// already running.
pub fn due_action(
    stored_deadline: Option<i64>,
    interval_ms: i64,
    refreshing: bool,
    now_ms: i64,
) -> DueAction {
    if let Some(deadline) = stored_deadline {
        if deadline > now_ms {
            return DueAction::AdoptDeadline(deadline);
        }
    }
    if interval_ms <= 0 {
        return DueAction::Skip;
    }
    if refreshing {
        return DueAction::PushDeadline(now_ms + interval_ms);
    }
    DueAction::ClaimAndRefresh(now_ms + interval_ms)
}

/// Whether becoming visible or coming online reschedules: only
/// while no timer is pending, so an overdue refresh catches up
/// without disturbing a scheduled one.
pub fn refresh_if_overdue(app_hidden: bool, timer_pending: bool) -> bool {
    !app_hidden && !timer_pending
}

/// The composable's run state. The run counter changes with each
/// start and stop, so work from before a stop is dropped.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FeedAutoRefresh {
    pub active: bool,
    pub run: u64,
    pub timer_pending: bool,
}

impl FeedAutoRefresh {
    pub fn new() -> Self {
        Self::default()
    }

    /// `start`: become active, begin a new run, and schedule. The
    /// caller adds the visibility and online listeners.
    pub fn start(&mut self) {
        self.active = true;
        self.run += 1;
    }

    /// `stop`: become inactive, end the run, and clear the timer.
    /// The caller removes the listeners.
    pub fn stop(&mut self) {
        self.active = false;
        self.run += 1;
        self.timer_pending = false;
    }

    /// A timer firing clears itself before refreshing.
    pub fn timer_fired(&mut self) {
        self.timer_pending = false;
    }

    /// Whether work captured in `run` is still current.
    pub fn is_current(&self, run: u64) -> bool {
        run == self.run
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interval_change_starts_over_only_when_ready() {
        assert_eq!(interval_change_deadline(false, 60_000, 1_000), None);
        assert_eq!(
            interval_change_deadline(true, 60_000, 1_000),
            Some(Some(61_000))
        );
        assert_eq!(interval_change_deadline(true, 0, 1_000), Some(None));
        assert_eq!(interval_change_deadline(true, -5, 1_000), Some(None));
    }

    #[test]
    fn schedule_idles_without_active_ready_interval() {
        assert_eq!(
            schedule(false, true, 60_000, Some(2_000), 1_000),
            Schedule::Idle
        );
        assert_eq!(
            schedule(true, false, 60_000, Some(2_000), 1_000),
            Schedule::Idle
        );
        assert_eq!(schedule(true, true, 0, Some(2_000), 1_000), Schedule::Idle);
        assert_eq!(schedule(true, true, -1, None, 1_000), Schedule::Idle);
    }

    #[test]
    fn schedule_stores_a_missing_deadline() {
        assert_eq!(
            schedule(true, true, 60_000, None, 1_000),
            Schedule::StoreDeadline(61_000)
        );
    }

    #[test]
    fn schedule_clamps_the_timer_delay() {
        assert_eq!(
            schedule(true, true, 60_000, Some(31_000), 1_000),
            Schedule::SetTimer(30_000)
        );
        // Overdue fires right away.
        assert_eq!(
            schedule(true, true, 60_000, Some(500), 1_000),
            Schedule::SetTimer(0)
        );
        assert_eq!(
            schedule(true, true, 60_000, Some(1_000), 1_000),
            Schedule::SetTimer(0)
        );
        // Far deadlines clamp instead of overflowing.
        assert_eq!(
            schedule(true, true, 60_000, Some(i64::MAX / 2), 1_000),
            Schedule::SetTimer(MAX_TIMER_DELAY_MS)
        );
        assert_eq!(MAX_TIMER_DELAY_MS, 2_147_483_647);
    }

    #[test]
    fn refresh_gate_needs_every_condition() {
        let open = RefreshGate {
            same_run: true,
            data_ready: true,
            app_hidden: false,
            definitely_offline: false,
        };
        assert!(can_refresh(open));
        assert!(!can_refresh(RefreshGate {
            same_run: false,
            ..open
        }));
        assert!(!can_refresh(RefreshGate {
            data_ready: false,
            ..open
        }));
        assert!(!can_refresh(RefreshGate {
            app_hidden: true,
            ..open
        }));
        assert!(!can_refresh(RefreshGate {
            definitely_offline: true,
            ..open
        }));
    }

    #[test]
    fn due_action_adopts_a_future_stored_deadline() {
        assert_eq!(
            due_action(Some(5_000), 60_000, false, 1_000),
            DueAction::AdoptDeadline(5_000)
        );
        // A deadline exactly now is due, not adopted.
        assert_eq!(
            due_action(Some(1_000), 60_000, false, 1_000),
            DueAction::ClaimAndRefresh(61_000)
        );
        assert_eq!(
            due_action(Some(999), 60_000, false, 1_000),
            DueAction::ClaimAndRefresh(61_000)
        );
        assert_eq!(
            due_action(None, 60_000, false, 1_000),
            DueAction::ClaimAndRefresh(61_000)
        );
    }

    #[test]
    fn due_action_skips_without_interval_and_pushes_while_refreshing() {
        assert_eq!(due_action(None, 0, false, 1_000), DueAction::Skip);
        assert_eq!(due_action(None, 0, true, 1_000), DueAction::Skip);
        assert_eq!(
            due_action(None, 60_000, true, 1_000),
            DueAction::PushDeadline(61_000)
        );
    }

    #[test]
    fn overdue_reschedule_only_when_visible_without_timer() {
        assert!(refresh_if_overdue(false, false));
        assert!(!refresh_if_overdue(true, false));
        assert!(!refresh_if_overdue(false, true));
    }

    #[test]
    fn start_and_stop_advance_the_run() {
        let mut feed = FeedAutoRefresh::new();
        assert!(!feed.active);
        feed.start();
        assert!(feed.active);
        let run = feed.run;
        assert!(feed.is_current(run));
        feed.timer_pending = true;
        feed.stop();
        assert!(!feed.active);
        assert!(!feed.timer_pending);
        assert!(!feed.is_current(run));
        feed.start();
        assert!(!feed.is_current(run));
        feed.timer_pending = true;
        feed.timer_fired();
        assert!(!feed.timer_pending);
    }
}

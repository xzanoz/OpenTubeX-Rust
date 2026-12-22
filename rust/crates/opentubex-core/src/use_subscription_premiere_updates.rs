//! Port of `src/renderer/composables/useSubscriptionPremiereUpdates.js`.
//! Caller boundary: Vue lifecycle hooks, `visibilitychange`, timers, the
//! tab-context/app-visibility reads, and the dynamic import of
//! `refreshSubscriptionPremieres` stay with the caller. It feeds events and
//! the current time (ms) in and arms a timer for the delay returned; the
//! generation it gets back is the `isCurrent` guard for the async refresh.

pub const PREMIERE_POLL_INTERVAL_MS: i64 = 60_000;

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct PremiereUpdatePoller {
    active: bool,
    generation: u64,
    last_refresh_at: i64,
    timer_generation: Option<u64>,
}

impl PremiereUpdatePoller {
    pub fn new() -> Self {
        Self::default()
    }

    /// JS `stop()`: invalidate any in-flight refresh and clear the timer.
    pub fn stop(&mut self) {
        self.generation += 1;
        self.timer_generation = None;
    }

    /// JS `schedule()`: always stops first (bumping the generation), then
    /// arms a timer only while active, presented, and not app-hidden.
    /// Returns `(delay_ms, generation)` for the caller to arm.
    pub fn schedule(
        &mut self,
        is_tab_presented: Option<bool>,
        app_hidden: bool,
        now_ms: i64,
    ) -> Option<(i64, u64)> {
        self.stop();
        if !self.active || is_tab_presented == Some(false) || app_hidden {
            return None;
        }
        self.timer_generation = Some(self.generation);
        let delay = (self.last_refresh_at + PREMIERE_POLL_INTERVAL_MS - now_ms).max(0);
        Some((delay, self.generation))
    }

    /// JS `start()` (mount/activate): the page loaded its premieres when it
    /// was created, so the first poll waits a full interval.
    pub fn start(
        &mut self,
        is_tab_presented: Option<bool>,
        app_hidden: bool,
        now_ms: i64,
    ) -> Option<(i64, u64)> {
        self.active = true;
        if self.last_refresh_at == 0 {
            self.last_refresh_at = now_ms;
        }
        self.schedule(is_tab_presented, app_hidden, now_ms)
    }

    /// Deactivate/unmount: `active = false; stop()`.
    pub fn deactivate(&mut self) {
        self.active = false;
        self.stop();
    }

    pub fn is_current(&self, generation: u64) -> bool {
        self.active && self.generation == generation
    }

    /// The timer fired: stamp the refresh time and report whether this
    /// generation may still refresh. A superseded timer never runs in JS
    /// (it was cleared), so a stale generation changes nothing.
    pub fn timer_fired(&mut self, generation: u64, now_ms: i64) -> bool {
        if self.timer_generation != Some(generation) {
            return false;
        }
        self.timer_generation = None;
        self.last_refresh_at = now_ms;
        self.is_current(generation)
    }

    /// The refresh settled (`finally`): reschedule only if still current.
    pub fn refresh_finished(
        &mut self,
        generation: u64,
        is_tab_presented: Option<bool>,
        app_hidden: bool,
        now_ms: i64,
    ) -> Option<(i64, u64)> {
        if self.is_current(generation) {
            self.schedule(is_tab_presented, app_hidden, now_ms)
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_start_waits_a_full_interval() {
        let mut poller = PremiereUpdatePoller::new();
        let armed = poller.start(Some(true), false, 1_000_000);
        assert_eq!(
            armed.map(|(delay, _)| delay),
            Some(PREMIERE_POLL_INTERVAL_MS)
        );
    }

    #[test]
    fn overdue_refresh_runs_immediately_and_partial_waits_the_rest() {
        let mut poller = PremiereUpdatePoller::new();
        let (_, generation) = poller.start(None, false, 100_000).unwrap();
        // now = 100_000 stamps last_refresh_at; jump past the interval.
        assert!(poller.timer_fired(generation, 200_000));
        let armed = poller
            .refresh_finished(generation, None, false, 200_000)
            .unwrap();
        assert_eq!(armed.0, PREMIERE_POLL_INTERVAL_MS);
        // Rescheduling 45s after the stamp leaves 15s.
        let armed = poller.schedule(None, false, 245_000).unwrap();
        assert_eq!(armed.0, 15_000);
        // Long overdue clamps to zero, never negative.
        let armed = poller.schedule(None, false, 999_999).unwrap();
        assert_eq!(armed.0, 0);
    }

    #[test]
    fn hidden_or_unpresented_tabs_do_not_arm_but_still_bump_generation() {
        let mut poller = PremiereUpdatePoller::new();
        let (_, generation) = poller.start(Some(true), false, 500_000).unwrap();
        assert_eq!(poller.schedule(Some(false), false, 500_000), None);
        assert!(!poller.is_current(generation));
        assert_eq!(poller.schedule(Some(true), true, 500_000), None);
        // No tab context (null) counts as presented.
        assert!(poller.schedule(None, false, 500_000).is_some());
    }

    #[test]
    fn inactive_poller_never_arms() {
        let mut poller = PremiereUpdatePoller::new();
        assert_eq!(poller.schedule(Some(true), false, 0), None);
        poller.start(Some(true), false, 100_000);
        poller.deactivate();
        assert_eq!(poller.schedule(Some(true), false, 100_000), None);
    }

    #[test]
    fn stale_generation_cannot_fire_or_reschedule() {
        let mut poller = PremiereUpdatePoller::new();
        let (_, first) = poller.start(Some(true), false, 100_000).unwrap();
        let (_, second) = poller.schedule(Some(true), false, 100_000).unwrap();
        assert_ne!(first, second);
        assert!(!poller.timer_fired(first, 160_000));
        assert_eq!(
            poller.refresh_finished(first, Some(true), false, 160_000),
            None
        );
        assert!(poller.timer_fired(second, 160_000));
        assert!(poller
            .refresh_finished(second, Some(true), false, 160_000)
            .is_some());
    }

    #[test]
    fn restart_after_deactivate_keeps_the_last_refresh_stamp() {
        let mut poller = PremiereUpdatePoller::new();
        let (_, generation) = poller.start(Some(true), false, 100_000).unwrap();
        assert!(poller.timer_fired(generation, 160_000));
        poller.deactivate();
        // Reactivating 30s after the stamp waits only the remaining 30s.
        let armed = poller.start(Some(true), false, 190_000).unwrap();
        assert_eq!(armed.0, 30_000);
    }
}

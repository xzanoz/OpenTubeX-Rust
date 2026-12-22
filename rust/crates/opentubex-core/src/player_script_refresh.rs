//! Port of `src/renderer/helpers/api/playerScriptRefresh.js`.
//!
//! No JS unit test covers this module directly, so the tests below follow
//! the branches of the source. Caller boundary: `requestIdleCallback` /
//! `setTimeout`, the interval timer, `shouldRefresh`, the refresh itself
//! and its error logging stay with the caller; this module only decides
//! when a refresh is scheduled, run, and cancelled.

// YouTube publishes new player scripts several times a week.
pub const PLAYER_SCRIPT_REFRESH_INTERVAL_MS: u64 = 6 * 60 * 60 * 1000;
/// Idle callbacks get this long before they run anyway.
pub const IDLE_TIMEOUT_MS: u64 = 10_000;
/// The fallback delay where `requestIdleCallback` is missing.
pub const FALLBACK_DELAY_MS: u64 = 1000;

/// How the caller schedules the next refresh run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Schedule {
    Idle { timeout_ms: u64 },
    Timeout { delay_ms: u64 },
}

/// Keeps YouTube's current player script cached while the app runs, so
/// the first video after YouTube updates it does not wait for it to
/// download and be parsed. Each refresh waits until the app is idle.
pub struct PlayerScriptRefresh {
    use_idle_callback: bool,
    interval_ms: u64,
    pending: bool,
    stopped: bool,
}

impl PlayerScriptRefresh {
    /// `use_idle_callback` mirrors
    /// `typeof globalThis.requestIdleCallback === 'function'`.
    pub fn new(use_idle_callback: bool, interval_ms: Option<u64>) -> Self {
        Self {
            use_idle_callback,
            interval_ms: interval_ms.unwrap_or(PLAYER_SCRIPT_REFRESH_INTERVAL_MS),
            pending: false,
            stopped: false,
        }
    }

    pub fn interval_ms(&self) -> u64 {
        self.interval_ms
    }

    /// Starts refreshing: schedule one run now; the caller then ticks
    /// [`PlayerScriptRefresh::interval_tick`] every `interval_ms`.
    pub fn start(&mut self) -> Option<Schedule> {
        self.schedule()
    }

    /// An interval tick tries to schedule another run.
    pub fn interval_tick(&mut self) -> Option<Schedule> {
        self.schedule()
    }

    fn schedule(&mut self) -> Option<Schedule> {
        if self.pending || self.stopped {
            return None;
        }
        self.pending = true;
        Some(if self.use_idle_callback {
            Schedule::Idle {
                timeout_ms: IDLE_TIMEOUT_MS,
            }
        } else {
            Schedule::Timeout {
                delay_ms: FALLBACK_DELAY_MS,
            }
        })
    }

    /// The scheduled run fired. Returns whether the caller should
    /// refresh now, given its `shouldRefresh` answer.
    pub fn run(&mut self, should_refresh: bool) -> bool {
        self.pending = false;
        should_refresh
    }

    /// Stops refreshing. Returns the pending schedule to cancel, if any;
    /// the caller also clears its interval timer.
    pub fn stop(&mut self) -> Option<Schedule> {
        self.stopped = true;
        if !self.pending {
            return None;
        }
        self.pending = false;
        Some(if self.use_idle_callback {
            Schedule::Idle {
                timeout_ms: IDLE_TIMEOUT_MS,
            }
        } else {
            Schedule::Timeout {
                delay_ms: FALLBACK_DELAY_MS,
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn idle_callbacks_are_preferred_with_their_timeout() {
        let mut refresh = PlayerScriptRefresh::new(true, None);
        assert_eq!(refresh.interval_ms(), PLAYER_SCRIPT_REFRESH_INTERVAL_MS);
        assert_eq!(refresh.start(), Some(Schedule::Idle { timeout_ms: 10_000 }));
    }

    #[test]
    fn without_idle_callbacks_a_short_timeout_is_used() {
        let mut refresh = PlayerScriptRefresh::new(false, Some(60_000));
        assert_eq!(refresh.interval_ms(), 60_000);
        assert_eq!(refresh.start(), Some(Schedule::Timeout { delay_ms: 1000 }));
    }

    #[test]
    fn a_pending_run_is_not_scheduled_twice() {
        let mut refresh = PlayerScriptRefresh::new(true, None);
        assert!(refresh.start().is_some());
        assert_eq!(refresh.interval_tick(), None);
        // Once it ran, the next tick schedules again.
        assert!(refresh.run(true));
        assert!(refresh.interval_tick().is_some());
    }

    #[test]
    fn a_run_refreshes_only_when_the_caller_says_so() {
        let mut refresh = PlayerScriptRefresh::new(true, None);
        refresh.start();
        assert!(!refresh.run(false));
        // Even a skipped run clears the pending slot.
        assert!(refresh.interval_tick().is_some());
        assert!(refresh.run(true));
    }

    #[test]
    fn stopping_cancels_the_pending_run_and_later_ticks() {
        let mut refresh = PlayerScriptRefresh::new(false, None);
        refresh.start();
        assert_eq!(refresh.stop(), Some(Schedule::Timeout { delay_ms: 1000 }));
        assert_eq!(refresh.interval_tick(), None);
        // Stopping again, or with nothing pending, cancels nothing.
        assert_eq!(refresh.stop(), None);
        let mut idle = PlayerScriptRefresh::new(true, None);
        assert_eq!(idle.stop(), None);
    }
}

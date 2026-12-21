//! Active timeouts, ported from `src/renderer/helpers/activeTimeout.js`.
//! The unit tests below mirror `tests/unit/active-timeout.test.mjs` (the
//! background-job case there belongs to `background-job-client.js`).
//!
//! There is no timer here: the caller schedules each delay this module
//! returns and calls [`ActiveTimeout::on_timer`] when it elapses. Like
//! `setTimeout`, but counting only time the page was running. Mobile
//! systems freeze a hidden app and run its overdue timers first when it
//! resumes, which would otherwise expire work that never had a chance to
//! run. A timer never fires early, so each tick counts its interval even
//! when it fired late. Desktop apps are not frozen, while hidden browser
//! tabs throttle chained timers, so they keep an ordinary timeout.

const TICK_MS: f64 = 1000.0;

/// What the caller should do next.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TimerAction {
    /// Schedule the next timer after this many milliseconds.
    Schedule(f64),
    /// Run the callback.
    Fire,
    /// Do nothing; the timeout was cancelled or already fired.
    None,
}

#[derive(Debug, Clone)]
pub struct ActiveTimeout {
    is_capacitor: bool,
    remaining_ms: f64,
    cancelled: bool,
    fired: bool,
}

impl ActiveTimeout {
    /// Start a timeout of `ms` milliseconds, returning it with the first
    /// action (the JS helper runs its first tick synchronously, so an
    /// already-expired Capacitor timeout fires at once).
    pub fn new(is_capacitor: bool, ms: f64) -> (Self, TimerAction) {
        let mut timeout = Self {
            is_capacitor,
            remaining_ms: ms,
            cancelled: false,
            fired: false,
        };
        let action = if is_capacitor {
            timeout.tick()
        } else {
            TimerAction::Schedule(ms)
        };
        (timeout, action)
    }

    /// The scheduled timer elapsed.
    pub fn on_timer(&mut self) -> TimerAction {
        if self.cancelled || self.fired {
            return TimerAction::None;
        }
        if self.is_capacitor {
            self.tick()
        } else {
            self.fired = true;
            TimerAction::Fire
        }
    }

    /// Cancel the timeout; it never fires afterwards.
    pub fn cancel(&mut self) {
        self.cancelled = true;
    }

    fn tick(&mut self) -> TimerAction {
        if self.remaining_ms <= 0.0 {
            self.fired = true;
            return TimerAction::Fire;
        }
        let interval = self.remaining_ms.min(TICK_MS);
        self.remaining_ms -= interval;
        TimerAction::Schedule(interval)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A fake clock: `run` advances in steps no longer than the helper's
    /// tick, `suspend` moves the clock alone so the next timer is overdue,
    /// like a frozen app running its overdue timers once on resume.
    struct Clock {
        timeout: ActiveTimeout,
        pending_ms: Option<f64>,
        fired: u32,
    }

    impl Clock {
        fn new(ms: f64) -> Self {
            let (timeout, action) = ActiveTimeout::new(true, ms);
            let mut clock = Self {
                timeout,
                pending_ms: None,
                fired: 0,
            };
            clock.apply(action);
            clock
        }

        fn apply(&mut self, action: TimerAction) {
            match action {
                TimerAction::Schedule(ms) => self.pending_ms = Some(ms),
                TimerAction::Fire => {
                    self.pending_ms = None;
                    self.fired += 1;
                }
                TimerAction::None => self.pending_ms = None,
            }
        }

        fn run(&mut self, mut ms: f64) {
            while ms > 0.0 {
                let step = ms.min(500.0);
                ms -= step;
                if let Some(pending) = self.pending_ms {
                    if step >= pending {
                        let action = self.timeout.on_timer();
                        self.apply(action);
                    } else {
                        self.pending_ms = Some(pending - step);
                    }
                }
            }
        }

        fn suspend(&mut self) {
            // The overdue tick counts as one interval.
            if self.pending_ms.is_some() {
                let action = self.timeout.on_timer();
                self.apply(action);
            }
        }
    }

    #[test]
    fn active_timeouts_expire_after_their_running_time() {
        let mut clock = Clock::new(5000.0);
        clock.run(4999.0);
        assert_eq!(clock.fired, 0);
        clock.run(1.0);
        assert_eq!(clock.fired, 1);
    }

    #[test]
    fn active_timeouts_do_not_count_time_the_app_was_suspended() {
        let mut clock = Clock::new(5000.0);
        clock.run(2000.0);
        clock.suspend();
        assert_eq!(clock.fired, 0);
        clock.run(1999.0);
        assert_eq!(clock.fired, 0);
        clock.run(1.0);
        assert_eq!(clock.fired, 1);
    }

    #[test]
    fn cancelled_active_timeouts_never_fire() {
        let mut clock = Clock::new(5000.0);
        clock.timeout.cancel();
        clock.run(10000.0);
        assert_eq!(clock.fired, 0);
    }

    #[test]
    fn non_capacitor_timeouts_are_ordinary_timeouts() {
        let (mut timeout, action) = ActiveTimeout::new(false, 5000.0);
        assert_eq!(action, TimerAction::Schedule(5000.0));
        assert_eq!(timeout.on_timer(), TimerAction::Fire);
    }
}

//! Port of `tests/helpers/fake-timers.mjs`.
//!
//! The helper waits for a promise started with mocked timers, running
//! every timer it schedules immediately, so retry and back-off delays do
//! not cost real time. The promise, the mocked timer queue, and the real
//! clock stay with the caller; this module keeps the settle loop's
//! decisions: when to run the timers again, when the wait is done, and
//! when to give up. There is no JS unit test for the helper itself; the
//! tests below come from the source branches.

/// Real-time budget before the wait gives up: 30 seconds. Real I/O can
/// still be in flight, so the deadline is generous; a promise that
/// nothing settles then fails the test instead of hanging the run.
pub const DEADLINE_MS: f64 = 30_000.0;

/// The error thrown when the deadline passes with the promise unsettled.
pub const UNSETTLED_MESSAGE: &str = "The promise did not settle after running every pending timer";

/// What the caller should do next in the settle loop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// Yield to real I/O once (`setImmediate`), then run every pending
    /// mocked timer (`t.mock.timers.runAll()`), then ask again.
    RunTimers,
    /// The promise settled; return it to the caller.
    Done,
}

/// The settle loop's state: whether the promise settled, and the
/// real-time deadline it must settle by.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SettleRunningTimers {
    deadline_ms: f64,
    settled: bool,
}

impl SettleRunningTimers {
    /// Starts the wait at `now_ms` on the unmocked `performance.now()`
    /// clock.
    pub fn new(now_ms: f64) -> Self {
        Self {
            deadline_ms: now_ms + DEADLINE_MS,
            settled: false,
        }
    }

    /// The promise fulfilled or rejected; either way it settled.
    pub fn mark_settled(&mut self) {
        self.settled = true;
    }

    pub fn is_settled(&self) -> bool {
        self.settled
    }

    pub fn deadline_ms(&self) -> f64 {
        self.deadline_ms
    }

    /// One turn of the loop at `now_ms`. The deadline is checked before
    /// yielding, exactly as the JavaScript checks it at the top of each
    /// iteration, so a promise still unsettled past the deadline fails
    /// even if a pending timer would have settled it.
    pub fn step(&self, now_ms: f64) -> Result<Step, &'static str> {
        if self.settled {
            Ok(Step::Done)
        } else if now_ms > self.deadline_ms {
            Err(UNSETTLED_MESSAGE)
        } else {
            Ok(Step::RunTimers)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runs_timers_until_the_promise_settles() {
        let mut wait = SettleRunningTimers::new(1_000.0);
        assert_eq!(wait.deadline_ms(), 31_000.0);
        assert!(!wait.is_settled());
        assert_eq!(wait.step(1_000.0), Ok(Step::RunTimers));
        assert_eq!(wait.step(20_000.0), Ok(Step::RunTimers));
        wait.mark_settled();
        assert!(wait.is_settled());
        assert_eq!(wait.step(20_000.0), Ok(Step::Done));
    }

    #[test]
    fn gives_up_after_the_deadline() {
        let wait = SettleRunningTimers::new(0.0);
        // Exactly at the deadline the loop still runs the timers; the
        // JavaScript comparison is strictly greater.
        assert_eq!(wait.step(30_000.0), Ok(Step::RunTimers));
        assert_eq!(wait.step(30_000.1), Err(UNSETTLED_MESSAGE));
    }

    #[test]
    fn settling_before_the_check_wins_over_the_deadline() {
        let mut wait = SettleRunningTimers::new(0.0);
        wait.mark_settled();
        assert_eq!(wait.step(60_000.0), Ok(Step::Done));
    }
}

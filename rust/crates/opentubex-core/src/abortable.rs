//! Waiting on work that may be abandoned, ported from
//! `src/renderer/helpers/abortable.js` (`waitUnlessAborted`).
//!
//! The caller owns the promise and the abort signal and forwards their
//! events here; the first event wins and later ones are ignored, as the
//! JavaScript removes its abort listener once the promise settles and a
//! settled promise ignores the abort. Aborting only stops the waiting:
//! the work behind the promise keeps running, and its late failure is
//! swallowed by the handlers the caller attached, like the original's
//! `promise.then` pair. The unit tests mirror the abort case in
//! `tests/unit/subscription-network-recovery.test.mjs`; the remaining
//! branches have no JavaScript test and are covered from the source.

/// How a wait ended: JavaScript's `undefined` for an abort, the value,
/// or the rejection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WaitOutcome<T, E> {
    Aborted,
    Value(T),
    Error(E),
}

/// One wait. Feed it the abort and the settlement, in arrival order.
#[derive(Debug, Clone, Copy, Default)]
pub struct AbortableWait {
    settled: bool,
}

impl AbortableWait {
    /// Start waiting. An already-aborted signal ends the wait at once,
    /// without the promise being awaited, so the outcome comes back with
    /// the wait itself.
    pub fn new<T, E>(already_aborted: bool) -> (Self, Option<WaitOutcome<T, E>>) {
        let wait = Self {
            settled: already_aborted,
        };
        let outcome = already_aborted.then_some(WaitOutcome::Aborted);
        (wait, outcome)
    }

    /// The signal aborted.
    pub fn on_abort<T, E>(&mut self) -> Option<WaitOutcome<T, E>> {
        self.settle(WaitOutcome::Aborted)
    }

    /// The promise resolved.
    pub fn on_resolve<T, E>(&mut self, value: T) -> Option<WaitOutcome<T, E>> {
        self.settle(WaitOutcome::Value(value))
    }

    /// The promise rejected.
    pub fn on_reject<T, E>(&mut self, error: E) -> Option<WaitOutcome<T, E>> {
        self.settle(WaitOutcome::Error(error))
    }

    fn settle<T, E>(&mut self, outcome: WaitOutcome<T, E>) -> Option<WaitOutcome<T, E>> {
        if self.settled {
            return None;
        }
        self.settled = true;
        Some(outcome)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_abort_stops_waiting_without_cancelling_the_work() {
        // Mirrors the subscription-network-recovery test: the wait ends
        // `undefined` on abort, and the work still finishes afterwards,
        // its late value no longer reaching this wait.
        let (mut wait, outcome) = AbortableWait::new::<&str, &str>(false);
        assert_eq!(outcome, None);
        assert_eq!(wait.on_abort::<&str, &str>(), Some(WaitOutcome::Aborted));
        assert_eq!(wait.on_resolve::<&str, &str>("done"), None);
    }

    #[test]
    fn an_already_aborted_signal_ends_the_wait_at_once() {
        let (mut wait, outcome) = AbortableWait::new::<&str, &str>(true);
        assert_eq!(outcome, Some(WaitOutcome::Aborted));
        assert_eq!(wait.on_resolve::<&str, &str>("done"), None);
        assert_eq!(wait.on_abort::<&str, &str>(), None);
    }

    #[test]
    fn a_resolution_or_rejection_wins_over_a_later_abort() {
        let (mut wait, _) = AbortableWait::new::<i32, &str>(false);
        assert_eq!(wait.on_resolve::<i32, &str>(7), Some(WaitOutcome::Value(7)));
        assert_eq!(wait.on_abort::<i32, &str>(), None);

        let (mut wait, _) = AbortableWait::new::<i32, &str>(false);
        assert_eq!(
            wait.on_reject::<i32, &str>("failed"),
            Some(WaitOutcome::Error("failed"))
        );
        assert_eq!(wait.on_resolve::<i32, &str>(7), None);
    }
}

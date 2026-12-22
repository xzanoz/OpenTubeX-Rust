//! Waiting for a request, ported from
//! `src/renderer/helpers/api/requestWait.js`: a request raced against
//! an abort signal, aborting the native side too when there is one.
//! There is no direct JavaScript unit test for this module (it is
//! exercised through the fetch tests that import it), so the tests
//! below cover the source branches.
//!
//! Caller boundary: the caller owns the request promise, the abort
//! signal and its listener, and the native abort. This module only
//! decides what each event does, in the source's order: which side
//! wins, when the native abort runs, and when the listener comes off.

/// The name of the error an aborted wait rejects with, from
/// `createAbortError` in `src/renderer/helpers/api/requestErrors.js`.
pub const ABORT_ERROR_NAME: &str = "AbortError";
/// The message of the error an aborted wait rejects with.
pub const ABORT_ERROR_MESSAGE: &str = "The operation was aborted.";

/// What starting a wait decided.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WaitStart {
    /// No signal: the request is returned as it is. No listener is
    /// registered and the native abort never runs.
    PassThrough,
    /// The signal was already aborted: run the native abort if there
    /// is one, and reject with the abort error at once. The request
    /// settling later changes nothing.
    RejectAborted {
        /// Whether the caller runs its native abort now.
        abort_native: bool,
    },
    /// The signal may still abort: register the abort listener
    /// (`{ once: true }`) and race it against the request.
    Listening,
}

/// What an abort did to a listening wait.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AbortOutcome {
    /// Whether the caller runs its native abort now.
    pub abort_native: bool,
    // The wait rejects with the abort error
    // ([`ABORT_ERROR_NAME`]/[`ABORT_ERROR_MESSAGE`]); the once-only
    // listener removes itself, so there is nothing to unregister.
}

/// What the request settling did to a wait.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettleOutcome {
    /// The request won the race: remove the abort listener, then
    /// resolve with its response, or reject with its error when
    /// `succeeded` is false. The value passes through untouched.
    Deliver {
        /// Whether the request resolved rather than rejected.
        succeeded: bool,
    },
    /// The wait had already rejected on abort, so the settlement is
    /// ignored, as settling an already-settled promise is. The
    /// JavaScript still tries to remove the listener, which was never
    /// added or has already fired, so that is a no-op.
    Ignored,
}

/// One wait for one request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RequestWait {
    has_abort_native: bool,
    state: WaitState,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WaitState {
    PassThrough,
    Listening,
    Aborted,
    Settled,
}

impl RequestWait {
    /// Starts waiting. `has_signal` is whether an abort signal was
    /// passed at all, `signal_aborted` whether it has already
    /// aborted, and `has_abort_native` whether there is a native
    /// request to abort alongside.
    pub fn start(
        has_signal: bool,
        signal_aborted: bool,
        has_abort_native: bool,
    ) -> (Self, WaitStart) {
        if !has_signal {
            // The JavaScript returns the request itself here, before
            // looking at anything else.
            return (
                Self {
                    has_abort_native,
                    state: WaitState::PassThrough,
                },
                WaitStart::PassThrough,
            );
        }
        if signal_aborted {
            return (
                Self {
                    has_abort_native,
                    state: WaitState::Aborted,
                },
                WaitStart::RejectAborted {
                    abort_native: has_abort_native,
                },
            );
        }
        (
            Self {
                has_abort_native,
                state: WaitState::Listening,
            },
            WaitStart::Listening,
        )
    }

    /// Whether the wait is still racing the request against the
    /// signal.
    pub fn listening(&self) -> bool {
        self.state == WaitState::Listening
    }

    /// The signal aborted. Only a listening wait answers, and only
    /// once, as the listener is registered with `{ once: true }`.
    pub fn on_abort(&mut self) -> Option<AbortOutcome> {
        if self.state != WaitState::Listening {
            return None;
        }
        self.state = WaitState::Aborted;
        Some(AbortOutcome {
            abort_native: self.has_abort_native,
        })
    }

    /// The request settled. A listening wait delivers the outcome and
    /// the caller removes the abort listener; a wait that already
    /// rejected on abort ignores the settlement. A pass-through wait
    /// is the caller's own promise, so reporting a settlement to it,
    /// or reporting one twice, changes nothing and returns `None`.
    pub fn on_request_settled(&mut self, succeeded: bool) -> Option<SettleOutcome> {
        match self.state {
            WaitState::Listening => {
                self.state = WaitState::Settled;
                Some(SettleOutcome::Deliver { succeeded })
            }
            WaitState::Aborted => {
                self.state = WaitState::Settled;
                Some(SettleOutcome::Ignored)
            }
            WaitState::PassThrough | WaitState::Settled => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn without_a_signal_the_request_passes_through() {
        let (mut wait, start) = RequestWait::start(false, false, true);
        assert_eq!(start, WaitStart::PassThrough);
        assert!(!wait.listening());
        assert_eq!(wait.on_abort(), None);
        assert_eq!(wait.on_request_settled(true), None);
    }

    #[test]
    fn an_already_aborted_signal_rejects_and_aborts_the_native_side() {
        let (mut wait, start) = RequestWait::start(true, true, true);
        assert_eq!(start, WaitStart::RejectAborted { abort_native: true });
        assert!(!wait.listening());
        // The request settling later is ignored, once.
        assert_eq!(wait.on_request_settled(true), Some(SettleOutcome::Ignored));
        assert_eq!(wait.on_request_settled(false), None);
        assert_eq!(wait.on_abort(), None);
    }

    #[test]
    fn an_already_aborted_signal_without_a_native_side_still_rejects() {
        let (_wait, start) = RequestWait::start(true, true, false);
        assert_eq!(
            start,
            WaitStart::RejectAborted {
                abort_native: false
            }
        );
    }

    #[test]
    fn aborting_mid_wait_wins_the_race_once() {
        let (mut wait, start) = RequestWait::start(true, false, true);
        assert_eq!(start, WaitStart::Listening);
        assert!(wait.listening());

        assert_eq!(wait.on_abort(), Some(AbortOutcome { abort_native: true }));
        assert!(!wait.listening());
        // The once-only listener does not fire again.
        assert_eq!(wait.on_abort(), None);
        assert_eq!(wait.on_request_settled(false), Some(SettleOutcome::Ignored));
    }

    #[test]
    fn aborting_without_a_native_side_only_rejects() {
        let (mut wait, _) = RequestWait::start(true, false, false);
        assert_eq!(
            wait.on_abort(),
            Some(AbortOutcome {
                abort_native: false
            })
        );
    }

    #[test]
    fn a_settled_request_is_delivered_and_stops_listening() {
        for succeeded in [true, false] {
            let (mut wait, _) = RequestWait::start(true, false, true);
            assert_eq!(
                wait.on_request_settled(succeeded),
                Some(SettleOutcome::Deliver { succeeded })
            );
            assert!(!wait.listening());
            // A late abort finds no listener, and a second settlement
            // is not reported.
            assert_eq!(wait.on_abort(), None);
            assert_eq!(wait.on_request_settled(succeeded), None);
        }
    }
}

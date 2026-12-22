//! Subscription refresh network-recovery policy, ported from
//! `src/renderer/helpers/subscriptionNetworkRecovery.js` (pure
//! logic).
//!
//! Caller boundary: the recovery queue itself
//! (`initializeNetworkRecovery`), abort signals, and running the
//! refresh task stay with the caller. It reports each task failure
//! as a network error (`SubscriptionNetworkError`, the transport
//! failures the source distinguishes from parsing or cache errors)
//! or another error, and acts on the decision returned here. This
//! module owns the retry/fallback state: the first network failure
//! of a run is rethrown so the queue retries, a later one may run
//! the task on the other backend and adopt it for the rest of the
//! refresh. `tests/unit/subscription-network-recovery.test.mjs`
//! covers the integrated behavior; the tests below follow the
//! source branches.

/// The error the source raises for transport failures:
/// "Subscription refresh is waiting for the network", with the
/// original error as its cause. The caller maps its errors to this
/// distinction.
pub const SUBSCRIPTION_NETWORK_ERROR_MESSAGE: &str =
    "Subscription refresh is waiting for the network";

/// What the caller does after a task failure inside the recovery
/// queue.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SubscriptionTaskFailure {
    /// Rethrow the network error so the recovery queue retries the
    /// run (the first network failure of a run, or fallback not
    /// allowed, or the refresh was cancelled).
    RetryAfterNetworkError,
    /// Run the task once on the other backend; on success call
    /// [`SubscriptionNetworkRecovery::fallback_succeeded`] to adopt
    /// that backend for the rest of the refresh. A failure of that
    /// run propagates, as in the source.
    RunFallback,
    /// Rethrow a non-network error unchanged.
    Propagate,
}

/// Retry/fallback state of one subscription refresh, mirroring the
/// closure state of `createSubscriptionNetworkRecovery`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SubscriptionNetworkRecovery {
    allow_fallback: bool,
    use_fallback: bool,
    retrying: bool,
    cancelled: bool,
}

impl SubscriptionNetworkRecovery {
    /// `allow_fallback` defaults to `false` in the source.
    pub fn new(allow_fallback: bool) -> Self {
        Self {
            allow_fallback,
            use_fallback: false,
            retrying: false,
            cancelled: false,
        }
    }

    /// `cancel()`: aborts the refresh and releases its requests
    /// (the release itself stays with the caller).
    pub fn cancel(&mut self) {
        self.cancelled = true;
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancelled
    }

    /// Starts one `run(task)`: the retrying flag is per run, while
    /// the adopted backend persists across runs of the refresh.
    /// Returns which backend the task runs on (`useFallback`).
    pub fn begin_run(&mut self) -> bool {
        self.retrying = false;
        self.use_fallback
    }

    /// Which backend the task currently runs on.
    pub fn use_fallback(&self) -> bool {
        self.use_fallback
    }

    /// A task failure that is not a network error propagates.
    pub fn other_error(&self) -> SubscriptionTaskFailure {
        SubscriptionTaskFailure::Propagate
    }

    /// A `SubscriptionNetworkError` from the task. The first one in
    /// a run marks the run as retrying and is rethrown for the
    /// recovery queue; a later one runs the fallback when allowed
    /// and not cancelled, and is rethrown otherwise.
    pub fn network_error(&mut self) -> SubscriptionTaskFailure {
        if self.retrying && self.allow_fallback && !self.cancelled {
            SubscriptionTaskFailure::RunFallback
        } else {
            self.retrying = true;
            SubscriptionTaskFailure::RetryAfterNetworkError
        }
    }

    /// The fallback run succeeded: reuse the working backend for
    /// the rest of the refresh. Returns the backend now in use.
    pub fn fallback_succeeded(&mut self) -> bool {
        self.use_fallback = !self.use_fallback;
        self.use_fallback
    }

    /// How a finished `run` settles: an error is swallowed when the
    /// refresh was cancelled, and rethrown otherwise. Returns
    /// whether the error propagates.
    pub fn error_propagates(&self) -> bool {
        !self.cancelled
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_network_error_retries_on_the_same_backend() {
        let mut recovery = SubscriptionNetworkRecovery::new(true);
        assert!(!recovery.begin_run());
        assert_eq!(
            recovery.network_error(),
            SubscriptionTaskFailure::RetryAfterNetworkError
        );
        assert!(!recovery.use_fallback());
    }

    #[test]
    fn second_network_error_runs_the_fallback_and_adopts_it() {
        let mut recovery = SubscriptionNetworkRecovery::new(true);
        recovery.begin_run();
        recovery.network_error();
        assert_eq!(
            recovery.network_error(),
            SubscriptionTaskFailure::RunFallback
        );
        // Adoption happens only after the fallback succeeds.
        assert!(!recovery.use_fallback());
        assert!(recovery.fallback_succeeded());
        // The next run starts on the adopted backend, retry flag reset.
        assert!(recovery.begin_run());
        assert_eq!(
            recovery.network_error(),
            SubscriptionTaskFailure::RetryAfterNetworkError
        );
        assert_eq!(
            recovery.network_error(),
            SubscriptionTaskFailure::RunFallback
        );
        // Falling back again returns to the original backend.
        assert!(!recovery.fallback_succeeded());
    }

    #[test]
    fn without_fallback_permission_every_network_error_retries() {
        let mut recovery = SubscriptionNetworkRecovery::new(false);
        recovery.begin_run();
        for _ in 0..3 {
            assert_eq!(
                recovery.network_error(),
                SubscriptionTaskFailure::RetryAfterNetworkError
            );
        }
        assert!(!recovery.use_fallback());
    }

    #[test]
    fn cancelled_refresh_never_falls_back_and_swallows_errors() {
        let mut recovery = SubscriptionNetworkRecovery::new(true);
        recovery.begin_run();
        recovery.network_error();
        recovery.cancel();
        assert!(recovery.is_cancelled());
        assert_eq!(
            recovery.network_error(),
            SubscriptionTaskFailure::RetryAfterNetworkError
        );
        assert!(!recovery.error_propagates());
    }

    #[test]
    fn non_network_errors_propagate_and_uncancelled_errors_rethrow() {
        let mut recovery = SubscriptionNetworkRecovery::new(true);
        recovery.begin_run();
        assert_eq!(recovery.other_error(), SubscriptionTaskFailure::Propagate);
        assert!(recovery.error_propagates());
        // A non-network error does not mark the run as retrying.
        assert_eq!(
            recovery.network_error(),
            SubscriptionTaskFailure::RetryAfterNetworkError
        );
    }

    #[test]
    fn retry_flag_resets_each_run_but_backend_persists() {
        let mut recovery = SubscriptionNetworkRecovery::new(true);
        recovery.begin_run();
        recovery.network_error();
        // A new run's first network error retries instead of falling back.
        recovery.begin_run();
        assert_eq!(
            recovery.network_error(),
            SubscriptionTaskFailure::RetryAfterNetworkError
        );
    }
}

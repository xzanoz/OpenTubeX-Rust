//! The app-level facade of `src/renderer/helpers/networkRecovery.js`:
//! the `connectionEvents` target, the singleton accessors
//! (`getConnectionState`, `checkConnection`, `getWaitingOrigins`,
//! `retryWaitingRequests`, `retryWaitingRequestsVisibly`),
//! `createFailOverSignal`, `anyRequestSignal`, `delegateRequests`,
//! and `initializeNetworkRecovery`. The recovery queue and its
//! decisions are already ported in `network_recovery`; that module
//! names none of these facade functions, so their defaults and
//! lifecycle were not yet ported.
//!
//! Caller boundary: timers, `AbortSignal`s, the event target, and the
//! singleton itself stay with the caller, which supplies whether the
//! app recovery exists and performs each plan. Before initialization
//! every accessor answers as if online with nothing waiting, which is
//! what keeps early callers working. No JavaScript unit test covers
//! the facade directly, so the tests below follow the branches of the
//! source.

/// The event `connectionEvents` dispatches when the published
/// connection state changes, with the state as its detail.
pub const CHANGE_EVENT: &str = "change";
/// The event dispatched when the set of waiting origins changes, with
/// the origins as its detail.
pub const WAITING_EVENT: &str = "waiting";

/// The state before initialization: online, so nothing waits.
pub const UNINITIALIZED_STATE: &str = "online";

/// `getConnectionState`: the singleton's state, or online before it
/// exists.
pub fn connection_state(initialized_state: Option<&str>) -> &str {
    initialized_state.unwrap_or(UNINITIALIZED_STATE)
}

/// `checkConnection` before initialization resolves reachable without
/// probing; afterwards the singleton's own check runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CheckConnection {
    ResolveReachable,
    DelegateToRecovery,
}

pub fn check_connection(initialized: bool) -> CheckConnection {
    if initialized {
        CheckConnection::DelegateToRecovery
    } else {
        CheckConnection::ResolveReachable
    }
}

/// `getWaitingOrigins` before initialization is an empty list, never
/// the singleton's live one.
pub fn waiting_origins(initialized: Option<Vec<String>>) -> Vec<String> {
    initialized.unwrap_or_default()
}

/// `retryWaitingRequests` before initialization resolves at once,
/// having started no retries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RetryWaiting {
    ResolveAtOnce,
    DelegateToRecovery,
}

pub fn retry_waiting(initialized: bool) -> RetryWaiting {
    if initialized {
        RetryWaiting::DelegateToRecovery
    } else {
        RetryWaiting::ResolveAtOnce
    }
}

/// A failure can come back at once, so a Retry button keeps its
/// spinner long enough to notice: `retryWaitingRequestsVisibly`
/// waits for both the retries and this long, whichever ends last
/// (also in `network_recovery`).
pub const RETRY_FEEDBACK_MS: u64 = 1000;

/// How long the visible retry takes: the longer of the retries
/// themselves and the feedback floor.
pub fn visible_retry_ms(retries_ms: u64) -> u64 {
    retries_ms.max(RETRY_FEEDBACK_MS)
}

/// `createFailOverSignal`'s lifecycle. The new signal follows the
/// caller's: an already-aborted caller aborts it at once with the
/// caller's reason, otherwise a once-only abort listener forwards the
/// abort. Failing over is registered only when the singleton exists;
/// without it `stopFailingOver` is a no-op. `release` removes the
/// abort listener and stops failing over; `stopFailingOver` alone
/// lets later requests wait for their server again while the signal
/// keeps following the caller's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FailOverSignalPlan {
    pub abort_at_once: bool,
    pub listen_for_abort_once: bool,
    pub register_fail_over: bool,
}

pub fn fail_over_signal_plan(
    has_caller_signal: bool,
    caller_aborted: bool,
    initialized: bool,
) -> FailOverSignalPlan {
    FailOverSignalPlan {
        abort_at_once: has_caller_signal && caller_aborted,
        listen_for_abort_once: has_caller_signal && !caller_aborted,
        register_fail_over: initialized,
    }
}

/// What releasing a fail-over signal does, in source order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FailOverRelease {
    pub remove_abort_listener: bool,
    pub stop_failing_over: bool,
}

pub const FAIL_OVER_RELEASE: FailOverRelease = FailOverRelease {
    remove_abort_listener: true,
    stop_failing_over: true,
};

/// `anyRequestSignal` keeps the request handling of its signals only
/// when the singleton exists to inherit it; the combined signal is
/// built either way.
pub fn inherits_request_handling(initialized: bool) -> bool {
    initialized
}

/// `delegateRequests` before initialization hands back a no-op
/// release instead of the singleton's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DelegateRequests {
    NoOpRelease,
    DelegateToRecovery,
}

pub fn delegate_requests(initialized: bool) -> DelegateRequests {
    if initialized {
        DelegateRequests::DelegateToRecovery
    } else {
        DelegateRequests::NoOpRelease
    }
}

/// `initializeNetworkRecovery` creates the singleton only once; later
/// calls return the existing one and ignore their options. The
/// visibility target is the document, or absent where there is no
/// document.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InitializePlan {
    pub create: bool,
    pub visibility_target_is_document: bool,
}

pub fn initialize_plan(already_initialized: bool, has_document: bool) -> InitializePlan {
    InitializePlan {
        create: !already_initialized,
        visibility_target_is_document: has_document,
    }
}

/// The singleton's visibility predicate: Android reports a hidden
/// activity to the page only after Chromium has already hidden the
/// document, so both the app-hidden flag and the document's hidden
/// flag must be clear. Without a document only the app flag counts,
/// as the source's optional chain reads it.
pub fn is_visible(app_hidden: bool, document_hidden: Option<bool>) -> bool {
    !app_hidden && !document_hidden.unwrap_or(false)
}

/// The singleton's online predicate: only an explicit `false` from
/// `navigator.onLine` counts as offline.
pub fn is_online(navigator_on_line: Option<bool>) -> bool {
    navigator_on_line != Some(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn before_initialization_everything_reads_online_and_idle() {
        assert_eq!(connection_state(None), "online");
        assert_eq!(connection_state(Some("offline")), "offline");
        assert_eq!(check_connection(false), CheckConnection::ResolveReachable);
        assert_eq!(check_connection(true), CheckConnection::DelegateToRecovery);
        assert!(waiting_origins(None).is_empty());
        assert_eq!(
            waiting_origins(Some(vec!["https://a.example".into()])),
            vec!["https://a.example".to_string()]
        );
        assert_eq!(retry_waiting(false), RetryWaiting::ResolveAtOnce);
        assert_eq!(retry_waiting(true), RetryWaiting::DelegateToRecovery);
        assert_eq!(delegate_requests(false), DelegateRequests::NoOpRelease);
        assert_eq!(
            delegate_requests(true),
            DelegateRequests::DelegateToRecovery
        );
    }

    #[test]
    fn the_visible_retry_keeps_its_spinner_a_second() {
        assert_eq!(visible_retry_ms(0), 1000);
        assert_eq!(visible_retry_ms(999), 1000);
        assert_eq!(visible_retry_ms(2500), 2500);
    }

    #[test]
    fn an_aborted_caller_aborts_the_fail_over_signal_at_once() {
        let plan = fail_over_signal_plan(true, true, true);
        assert!(plan.abort_at_once);
        assert!(!plan.listen_for_abort_once);
        assert!(plan.register_fail_over);
    }

    #[test]
    fn a_live_caller_is_followed_once_and_release_detaches_both() {
        let plan = fail_over_signal_plan(true, false, false);
        assert!(!plan.abort_at_once);
        assert!(plan.listen_for_abort_once);
        // No singleton yet: stopFailingOver is the no-op.
        assert!(!plan.register_fail_over);
        assert_eq!(
            FAIL_OVER_RELEASE,
            FailOverRelease {
                remove_abort_listener: true,
                stop_failing_over: true,
            }
        );
        // No caller signal at all: nothing to follow.
        let plan = fail_over_signal_plan(false, false, true);
        assert!(!plan.abort_at_once);
        assert!(!plan.listen_for_abort_once);
        assert!(plan.register_fail_over);
    }

    #[test]
    fn initialization_happens_once() {
        assert!(initialize_plan(false, true).create);
        assert!(!initialize_plan(true, true).create);
        assert!(initialize_plan(false, true).visibility_target_is_document);
        assert!(!initialize_plan(false, false).visibility_target_is_document);
        assert!(!inherits_request_handling(false));
        assert!(inherits_request_handling(true));
    }

    #[test]
    fn visibility_and_online_read_their_flags_strictly() {
        assert!(is_visible(false, Some(false)));
        assert!(!is_visible(true, Some(false)));
        assert!(!is_visible(false, Some(true)));
        // No document: only the app flag counts.
        assert!(is_visible(false, None));
        assert!(!is_visible(true, None));
        assert!(is_online(Some(true)));
        assert!(!is_online(Some(false)));
        assert!(is_online(None));
        assert_eq!(CHANGE_EVENT, "change");
        assert_eq!(WAITING_EVENT, "waiting");
    }
}

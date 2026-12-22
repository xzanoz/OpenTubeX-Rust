//! Port of `src/renderer/helpers/networkRecovery.js`, reduced to its
//! decisions and state: which errors are recoverable, which requests may
//! be replayed, when a response proves internet reachability, the
//! published connection state, and the per-origin recovery queue (one
//! probe per origin, backoff, fail-over, delegation, retry-now). The
//! recoverable check was already inlined in `invidious_errors` for its
//! tests; this is the whole module.
//! The unit tests below mirror the decision-level cases of
//! `tests/unit/network-recovery.test.mjs` and the `isReadOnlyRequest` use
//! in the sync-server and Capacitor HTTP tests; the timing and transport
//! cases there run against the caller's machinery.
//!
//! Caller boundary: timers, event targets, `AbortSignal`s, fetch, the
//! internet connectivity probe, and the Android local-network permission
//! stay with the caller. Signals and errors are opaque IDs here, the
//! caller reports the facts each decision reads (online, aborted, whether
//! a probe's backoff wait is registered), and performs the effects the
//! decisions name: waiting, waking, resolving waiters, and publishing
//! state changes. Request failure classification
//! (`classifyRequestFailure`, ported in `invidious_errors`) is supplied by
//! the caller.

use std::collections::HashSet;

/// Chromium errors that retrying the same request cannot fix.
pub const PERMANENT_REQUEST_ERRORS: [&str; 8] = [
    "net::ERR_TOO_MANY_REDIRECTS",
    "net::ERR_UNSAFE_REDIRECT",
    "net::ERR_INVALID_REDIRECT",
    "net::ERR_BLOCKED_BY_CLIENT",
    "net::ERR_BLOCKED_BY_RESPONSE",
    "net::ERR_INVALID_URL",
    "net::ERR_DISALLOWED_URL_SCHEME",
    "net::ERR_UNKNOWN_URL_SCHEME",
];

/// The first backoff before a probe retries its origin.
pub const INITIAL_BACKOFF_MS: u64 = 5000;
/// The longest backoff between probe attempts.
pub const MAX_BACKOFF_MS: u64 = 60000;
/// How long the restored state shows before settling back to online.
pub const RESTORED_STATE_MS: u64 = 3000;
/// A failure can come back at once, so a Retry button keeps its spinner
/// long enough to notice.
pub const RETRY_FEEDBACK_MS: u64 = 1000;
/// The bound on waiting for response headers in the installed fetch;
/// media response bodies keep their streaming behavior.
pub const HEADER_TIMEOUT_MS: u64 = 30000;

/// The next probe backoff: doubled, capped.
pub fn next_backoff_ms(delay_ms: u64) -> u64 {
    (delay_ms * 2).min(MAX_BACKOFF_MS)
}

/// Errors marked as not network failures, by caller-assigned ID: the
/// JavaScript `WeakSet`. Only objects can be marked.
#[derive(Clone, Debug, Default)]
pub struct NonNetworkErrors {
    ids: HashSet<u64>,
}

impl NonNetworkErrors {
    pub fn mark(&mut self, error_id: u64) {
        self.ids.insert(error_id);
    }

    pub fn contains(&self, error_id: u64) -> bool {
        self.ids.contains(&error_id)
    }
}

/// A caught error as the recoverable check reads it. `classified_network`
/// is `classifyRequestFailure(error) === 'network'` from the caller.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ErrorInfo {
    pub non_network: bool,
    pub classified_network: bool,
    pub cause: Option<Box<ErrorInfo>>,
}

pub fn is_recoverable_network_error(error: &ErrorInfo) -> bool {
    if error.non_network {
        return false;
    }
    if error.classified_network {
        return true;
    }
    // The source also stops when the cause is the error itself; a boxed
    // cause cannot be its own parent here.
    error
        .cause
        .as_deref()
        .is_some_and(is_recoverable_network_error)
}

/// Whether sending the request again cannot change anything on the server.
/// YouTube's metadata and chat APIs use POST for read-only queries.
pub fn is_read_only_request(hostname: &str, pathname: &str, method: Option<&str>) -> bool {
    let method = method.unwrap_or("GET").to_ascii_uppercase();
    if method == "GET" || method == "HEAD" {
        return true;
    }
    method == "POST"
        && (hostname == "youtube.com" || hostname.ends_with(".youtube.com"))
        && matches!(
            pathname,
            "/youtubei/v1/browse"
                | "/youtubei/v1/search"
                | "/youtubei/v1/player"
                | "/youtubei/v1/next"
                | "/youtubei/v1/guide"
                | "/youtubei/v1/get_transcript"
                | "/youtubei/v1/navigation/resolve_url"
                | "/youtubei/v1/updated_metadata"
                | "/youtubei/v1/live_chat/get_live_chat"
                | "/youtubei/v1/live_chat/get_live_chat_replay"
        )
}

fn is_local_hostname(hostname: &str) -> bool {
    let host = hostname
        .strip_prefix('[')
        .unwrap_or(hostname)
        .strip_suffix(']')
        .unwrap_or_else(|| hostname.strip_prefix('[').unwrap_or(hostname))
        .to_ascii_lowercase();
    if host.contains(':') {
        return host == "::1"
            || host.starts_with("::ffff:")
            || host.starts_with("fc")
            || host.starts_with("fd")
            || ["fe8", "fe9", "fea", "feb"]
                .iter()
                .any(|prefix| host.starts_with(prefix));
    }
    let octets: Vec<&str> = host.split('.').collect();
    if octets.len() == 4
        && octets
            .iter()
            .all(|octet| !octet.is_empty() && octet.chars().all(|c| c.is_ascii_digit()))
    {
        let first: u32 = octets[0].parse().unwrap_or(0);
        let second: u32 = octets[1].parse().unwrap_or(0);
        return first == 127
            || first == 10
            || (first == 192 && second == 168)
            || (first == 169 && second == 254)
            || (first == 172 && (16..=31).contains(&second))
            || (first == 100 && (64..=127).contains(&second));
    }
    host == "localhost"
        || [".localhost", ".local", ".lan", ".home.arpa"]
            .iter()
            .any(|suffix| host.ends_with(suffix))
}

/// Whether a response proves internet reachability. A captive portal can
/// answer plain HTTP, but not HTTPS with a valid certificate. A response
/// from the HTTP cache proves nothing either, so only requests that
/// bypass it count, unless their transport keeps no cache (`uncached`).
pub fn confirms_internet_reachability(
    protocol: &str,
    hostname: &str,
    method: Option<&str>,
    cache: Option<&str>,
    uncached: bool,
) -> bool {
    let method = method.unwrap_or("GET").to_ascii_uppercase();
    let cache = cache.unwrap_or("default");
    protocol == "https:"
        && !is_local_hostname(hostname)
        && (uncached
            || !["GET", "HEAD"].contains(&method.as_str())
            || ["no-store", "reload", "no-cache"].contains(&cache))
}

/// Whether a request reads one of the app's own static files, which the
/// web build's service worker keeps for offline use. The caller parses the
/// addresses and supplies the static directory's pathname.
pub fn is_app_static_file(
    origin: &str,
    pathname: &str,
    location_origin: &str,
    static_pathname: &str,
) -> bool {
    origin == location_origin && pathname.starts_with(static_pathname)
}

/// The published connection state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConnectionState {
    Online,
    Offline,
    Restored,
}

impl ConnectionState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Online => "online",
            Self::Offline => "offline",
            Self::Restored => "restored",
        }
    }
}

/// A state change for the caller to publish. Publishing cancels any
/// pending restored timer; entering restored schedules one for
/// [`RESTORED_STATE_MS`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PublishEffect {
    pub state: ConnectionState,
    pub schedule_restored_timer: bool,
}

/// The global connection state: only OS status and independent
/// reachability checks set it, so an individual origin can keep retrying
/// without declaring an outage.
#[derive(Clone, Debug)]
pub struct ConnectionPublisher {
    state: Option<ConnectionState>,
    online: bool,
}

impl ConnectionPublisher {
    /// Starts from whether the internet is reachable, publishing the first
    /// state.
    pub fn new(online: bool) -> (Self, Option<PublishEffect>) {
        let mut publisher = Self {
            state: None,
            online,
        };
        let effect = publisher.update();
        (publisher, effect)
    }

    pub fn state(&self) -> Option<ConnectionState> {
        self.state
    }

    pub fn online(&self) -> bool {
        self.online
    }

    fn publish(&mut self, next: ConnectionState) -> Option<PublishEffect> {
        if self.state == Some(next) {
            return None;
        }
        self.state = Some(next);
        Some(PublishEffect {
            state: next,
            schedule_restored_timer: next == ConnectionState::Restored,
        })
    }

    fn update(&mut self) -> Option<PublishEffect> {
        if !self.online {
            self.publish(ConnectionState::Offline)
        } else if self.state == Some(ConnectionState::Offline) {
            self.publish(ConnectionState::Restored)
        } else if self.state.is_none() {
            self.publish(ConnectionState::Online)
        } else {
            None
        }
    }

    /// An online/offline event arrived; the caller re-reads reachability.
    pub fn connectivity_changed(&mut self, online: bool) -> Option<PublishEffect> {
        self.online = online;
        self.update()
    }

    /// The restored timer fired.
    pub fn restored_timer_fired(&mut self) -> Option<PublishEffect> {
        self.publish(ConnectionState::Online)
    }

    /// Internet checks were switched; disabling them while online settles
    /// the state back to online at once. The connectivity checker itself
    /// is the caller's.
    pub fn set_internet_checks_enabled(&mut self, enabled: bool) -> Option<PublishEffect> {
        if !enabled && self.online {
            self.publish(ConnectionState::Online)
        } else {
            None
        }
    }
}

#[derive(Clone, Debug)]
struct Origin {
    failed: bool,
    probe: bool,
    users: usize,
    wake: bool,
    retry_now: bool,
    retry_waiters: usize,
    delay_ms: u64,
}

impl Default for Origin {
    fn default() -> Self {
        Self {
            failed: false,
            probe: false,
            users: 0,
            wake: false,
            retry_now: false,
            retry_waiters: 0,
            delay_ms: INITIAL_BACKOFF_MS,
        }
    }
}

/// The facts one run of the queue reads.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RunOptions {
    pub aborted: bool,
    /// Keep attempting while the internet check fails, as long as the
    /// device itself is online, so a blocked check endpoint cannot stop
    /// reachable services.
    pub retry_during_outage: bool,
    /// The caller has another backend and wants an unreachable server's
    /// failure at once, but waits out an internet outage.
    pub fail_over: bool,
    pub device_online: bool,
    pub internet_online: bool,
}

impl RunOptions {
    fn can_attempt(&self) -> bool {
        if self.retry_during_outage {
            self.device_online
        } else {
            self.internet_online
        }
    }

    fn fails_over(&self) -> bool {
        self.fail_over && self.internet_online
    }
}

/// What a run does next at the top of the queue loop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RunDecision {
    /// Throw the abort error.
    Abort,
    /// Wait behind the origin's probe. A fail-over caller also stops
    /// waiting once the internet is reachable again.
    WaitForProbe { stop_when_internet_returns: bool },
    /// Become the origin's probe: report waiting, then back off and
    /// attempt. The caller calls `begin_probe` first.
    StartProbe,
    /// Attempt the task now.
    Attempt,
}

/// What a probe does before its next attempt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BackoffDecision {
    /// Retry-now was asked during the last attempt; skip the wait.
    SkipWait,
    /// Wait this long, waking early if connectivity returns.
    Wait { delay_ms: u64 },
}

/// The outcome of a task that succeeded.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SuccessEffect {
    /// A waiting probe's backoff ends now: its server answered a
    /// fail-over request.
    pub wake_probe: bool,
    /// The probe was mid-attempt, so its next backoff is skipped instead.
    pub skip_next_backoff: bool,
    /// Retry-now waiters the caller resolves.
    pub retry_waiters_resolved: usize,
    /// The waiting origins to report after a probe ends, when one did.
    pub waiting_origins: Option<Vec<String>>,
}

/// How a failed task continues.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FailureDecision {
    /// Throw the abort error.
    ThrowAbort,
    /// Throw the original error.
    ThrowOriginal,
    /// The probe backs off and attempts again after this delay.
    RetryAfterBackoff { delay_ms: u64 },
    /// The origin is marked failed; the run loops back to the queue top,
    /// which starts a probe.
    MarkFailedAndRequeue,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FailureEffect {
    pub decision: FailureDecision,
    /// Check internet reachability before continuing, as the source does
    /// while it believes it is online and has a connectivity checker.
    pub check_connectivity_first: bool,
    pub retry_waiters_resolved: usize,
    pub waiting_origins: Option<Vec<String>>,
}

/// What retry-now did to one waiting origin.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RetryNowAction {
    pub origin: String,
    pub action: RetryNowKind,
    /// Waiters resolved at once because nothing was attempted.
    pub waiters_resolved: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RetryNowKind {
    /// The backoff wait ended; the attempt it started settles the waiters.
    WokeProbe,
    /// Still waiting: the connection is down, so nothing was attempted.
    StillWaiting,
    /// The probe is mid-attempt; its next backoff is skipped.
    SkipNextBackoff,
}

/// The per-origin recovery queue and the request-handling registries.
/// One connectivity listener serves the app; each origin gets one
/// recovery probe, so an unavailable optional service cannot block
/// YouTube or another backend.
#[derive(Clone, Debug, Default)]
pub struct NetworkRecovery {
    origins: Vec<(String, Origin)>,
    delegated: Vec<(u64, bool)>,
    fail_over: Vec<(u64, usize)>,
    bypasses: usize,
    disposed: bool,
}

impl NetworkRecovery {
    pub fn new() -> Self {
        Self::default()
    }

    fn origin_mut(&mut self, key: &str) -> &mut Origin {
        if let Some(index) = self.origins.iter().position(|(name, _)| name == key) {
            &mut self.origins[index].1
        } else {
            self.origins.push((key.to_string(), Origin::default()));
            &mut self.origins.last_mut().unwrap().1
        }
    }

    fn origin(&self, key: &str) -> Option<&Origin> {
        self.origins
            .iter()
            .find(|(name, _)| name == key)
            .map(|(_, origin)| origin)
    }

    /// A run joins its origin; the origin is forgotten when its last run
    /// leaves.
    pub fn join_origin(&mut self, key: &str) {
        self.origin_mut(key).users += 1;
    }

    pub fn leave_origin(&mut self, key: &str) {
        if let Some(index) = self.origins.iter().position(|(name, _)| name == key) {
            self.origins[index].1.users = self.origins[index].1.users.saturating_sub(1);
            if self.origins[index].1.users == 0 {
                self.origins.remove(index);
            }
        }
    }

    /// Origins whose requests wait for a recovery probe, in the order
    /// they were first seen.
    pub fn waiting_origins(&self) -> Vec<String> {
        self.origins
            .iter()
            .filter(|(_, origin)| origin.probe)
            .map(|(name, _)| name.clone())
            .collect()
    }

    pub fn run_decision(&self, key: &str, options: RunOptions) -> RunDecision {
        if options.aborted || self.disposed {
            return RunDecision::Abort;
        }
        let origin = self.origin(key);
        let probe = origin.is_some_and(|origin| origin.probe);
        let failed = origin.is_some_and(|origin| origin.failed);
        // A caller with another backend doesn't wait behind other
        // requests' retries.
        if probe && !options.fails_over() {
            return RunDecision::WaitForProbe {
                stop_when_internet_returns: options.fail_over,
            };
        }
        if !options.can_attempt() || (failed && !options.fails_over()) {
            return RunDecision::StartProbe;
        }
        RunDecision::Attempt
    }

    /// The run becomes its origin's probe. Returns the waiting origins to
    /// report.
    pub fn begin_probe(&mut self, key: &str) -> Vec<String> {
        let origin = self.origin_mut(key);
        origin.failed = true;
        origin.probe = true;
        origin.delay_ms = INITIAL_BACKOFF_MS;
        self.waiting_origins()
    }

    /// The caller reports whether the probe's backoff wait is registered
    /// (its wake callback), as opposed to the probe being mid-attempt.
    pub fn set_probe_wake(&mut self, key: &str, wake: bool) {
        self.origin_mut(key).wake = wake;
    }

    /// Before a probe attempt: skip the wait if retry-now asked during
    /// the last attempt, else wait the current backoff. After waiting,
    /// the caller attempts only if it still can; otherwise it waits again
    /// at the same delay.
    pub fn probe_backoff(&mut self, key: &str) -> BackoffDecision {
        let origin = self.origin_mut(key);
        if origin.retry_now {
            origin.retry_now = false;
            BackoffDecision::SkipWait
        } else {
            BackoffDecision::Wait {
                delay_ms: origin.delay_ms,
            }
        }
    }

    fn finish_probe(&mut self, key: &str) -> (usize, Vec<String>) {
        let origin = self.origin_mut(key);
        origin.probe = false;
        origin.retry_now = false;
        origin.wake = false;
        let waiters = std::mem::take(&mut origin.retry_waiters);
        (waiters, self.waiting_origins())
    }

    /// A task succeeded. `was_probe` is whether this run was the origin's
    /// probe; a fail-over success instead wakes a waiting probe.
    pub fn task_succeeded(&mut self, key: &str, was_probe: bool) -> SuccessEffect {
        self.origin_mut(key).failed = false;
        if was_probe {
            let (waiters, waiting) = self.finish_probe(key);
            return SuccessEffect {
                wake_probe: false,
                skip_next_backoff: false,
                retry_waiters_resolved: waiters,
                waiting_origins: Some(waiting),
            };
        }
        // Its answer shows the server is back for the requests that wait,
        // so a probe waiting for its next attempt tries again now.
        let origin = self.origin_mut(key);
        let (wake_probe, skip_next_backoff) = if origin.probe {
            if origin.wake {
                origin.wake = false;
                (true, false)
            } else {
                origin.retry_now = true;
                (false, true)
            }
        } else {
            (false, false)
        };
        SuccessEffect {
            wake_probe,
            skip_next_backoff,
            retry_waiters_resolved: 0,
            waiting_origins: None,
        }
    }

    /// A task failed. The caller classifies the error (`network_error`,
    /// possibly asynchronously, as CORS checks need) and reports whether
    /// a connectivity checker exists.
    pub fn task_failed(
        &mut self,
        key: &str,
        was_probe: bool,
        options: RunOptions,
        retry: bool,
        network_error: bool,
        has_connectivity: bool,
    ) -> FailureEffect {
        let check = options.internet_online && has_connectivity;
        if was_probe {
            if options.aborted {
                let (waiters, waiting) = self.finish_probe(key);
                return FailureEffect {
                    decision: FailureDecision::ThrowAbort,
                    check_connectivity_first: false,
                    retry_waiters_resolved: waiters,
                    waiting_origins: Some(waiting),
                };
            }
            if !network_error {
                self.origin_mut(key).failed = false;
                let (waiters, waiting) = self.finish_probe(key);
                return FailureEffect {
                    decision: FailureDecision::ThrowOriginal,
                    check_connectivity_first: false,
                    retry_waiters_resolved: waiters,
                    waiting_origins: Some(waiting),
                };
            }
            if !retry || options.fails_over() {
                let (waiters, waiting) = self.finish_probe(key);
                return FailureEffect {
                    decision: FailureDecision::ThrowOriginal,
                    check_connectivity_first: check,
                    retry_waiters_resolved: waiters,
                    waiting_origins: Some(waiting),
                };
            }
            let origin = self.origin_mut(key);
            origin.failed = true;
            origin.delay_ms = next_backoff_ms(origin.delay_ms);
            return FailureEffect {
                decision: FailureDecision::RetryAfterBackoff {
                    delay_ms: origin.delay_ms,
                },
                check_connectivity_first: check,
                retry_waiters_resolved: 0,
                waiting_origins: None,
            };
        }
        if options.aborted {
            return FailureEffect {
                decision: FailureDecision::ThrowAbort,
                check_connectivity_first: false,
                retry_waiters_resolved: 0,
                waiting_origins: None,
            };
        }
        if !network_error {
            return FailureEffect {
                decision: FailureDecision::ThrowOriginal,
                check_connectivity_first: false,
                retry_waiters_resolved: 0,
                waiting_origins: None,
            };
        }
        if !retry || options.fails_over() {
            return FailureEffect {
                decision: FailureDecision::ThrowOriginal,
                check_connectivity_first: check,
                retry_waiters_resolved: 0,
                waiting_origins: None,
            };
        }
        self.origin_mut(key).failed = true;
        FailureEffect {
            decision: FailureDecision::MarkFailedAndRequeue,
            check_connectivity_first: check,
            retry_waiters_resolved: 0,
            waiting_origins: None,
        }
    }

    /// Ends the backoff of every waiting origin, for a user who wants to
    /// retry now. `can_attempt` answers per origin whether an attempt can
    /// start; waiters of attempts that start settle when they end, which
    /// `task_succeeded` and `task_failed` report.
    pub fn retry_now(&mut self, can_attempt: impl Fn(&str) -> bool) -> Vec<RetryNowAction> {
        let mut actions = Vec::new();
        for (name, origin) in &mut self.origins {
            if !origin.probe {
                continue;
            }
            origin.retry_waiters += 1;
            if origin.wake {
                if can_attempt(name) {
                    origin.wake = false;
                    actions.push(RetryNowAction {
                        origin: name.clone(),
                        action: RetryNowKind::WokeProbe,
                        waiters_resolved: 0,
                    });
                } else {
                    // Still waiting: the connection is down, so nothing
                    // was attempted.
                    let waiters = std::mem::take(&mut origin.retry_waiters);
                    actions.push(RetryNowAction {
                        origin: name.clone(),
                        action: RetryNowKind::StillWaiting,
                        waiters_resolved: waiters,
                    });
                }
            } else {
                origin.retry_now = true;
                actions.push(RetryNowAction {
                    origin: name.clone(),
                    action: RetryNowKind::SkipNextBackoff,
                    waiters_resolved: 0,
                });
            }
        }
        actions
    }

    /// A whole-operation retry can own its transport calls, including
    /// backend fallback; those calls must not wait in a second, nested
    /// recovery queue. Callers that also set their own deadline, such as
    /// long polls, skip the default wait for response headers.
    pub fn delegate_requests(&mut self, signal: u64, own_deadline: bool) {
        if let Some(entry) = self.delegated.iter_mut().find(|(id, _)| *id == signal) {
            entry.1 = own_deadline;
        } else {
            self.delegated.push((signal, own_deadline));
        }
    }

    pub fn release_delegation(&mut self, signal: u64) {
        self.delegated.retain(|(id, _)| *id != signal);
    }

    pub fn owns_requests(&self, signal: u64) -> bool {
        self.delegated.iter().any(|(id, _)| *id == signal)
    }

    pub fn owns_deadline(&self, signal: u64) -> bool {
        self.delegated
            .iter()
            .any(|(id, own_deadline)| *id == signal && *own_deadline)
    }

    /// Fails the requests with this signal when only their server is
    /// unreachable. Counted: each allow needs its own release.
    pub fn allow_fail_over(&mut self, signal: u64) {
        if let Some(entry) = self.fail_over.iter_mut().find(|(id, _)| *id == signal) {
            entry.1 += 1;
        } else {
            self.fail_over.push((signal, 1));
        }
    }

    pub fn release_fail_over(&mut self, signal: u64) {
        if let Some(index) = self.fail_over.iter().position(|(id, _)| *id == signal) {
            self.fail_over[index].1 -= 1;
            if self.fail_over[index].1 == 0 {
                self.fail_over.remove(index);
            }
        }
    }

    pub fn fails_over(&self, signal: u64) -> bool {
        self.fail_over.iter().any(|(id, _)| *id == signal)
    }

    /// Gives a combined signal the request handling of its parts:
    /// delegation and failing over. Nested clients combine a caller's
    /// signal with their own.
    pub fn inherit_request_handling(&mut self, combined: u64, signals: &[u64]) {
        if signals.iter().any(|signal| self.fails_over(*signal)) {
            // Set, not counted, as in the source.
            if let Some(entry) = self.fail_over.iter_mut().find(|(id, _)| *id == combined) {
                entry.1 = 1;
            } else {
                self.fail_over.push((combined, 1));
            }
        }
        if let Some((_, own_deadline)) = signals
            .iter()
            .find_map(|signal| self.delegated.iter().find(|(id, _)| id == signal))
            .copied()
        {
            self.delegate_requests(combined, own_deadline);
        }
    }

    /// Requests the caller sends straight to the network, for clients
    /// with their own retries, deadlines, and reconnect handling, such as
    /// Shaka Player. Counted, as bypasses nest.
    pub fn enter_bypass(&mut self) {
        self.bypasses += 1;
    }

    pub fn exit_bypass(&mut self) {
        self.bypasses = self.bypasses.saturating_sub(1);
    }

    pub fn bypassing(&self) -> bool {
        self.bypasses > 0
    }

    /// Ends the queue: later runs abort, as the shutdown signal does. The
    /// caller disposes the connectivity checker and listeners.
    pub fn dispose(&mut self) {
        self.disposed = true;
    }

    pub fn disposed(&self) -> bool {
        self.disposed
    }
}

/// How a request through `withNetworkRecovery` is sent. Malformed
/// addresses are rejected by the caller before routing, as the source
/// rejects them asynchronously.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RequestRoute {
    /// Straight to the task: no window, a non-web scheme, or the app's
    /// own origin.
    Direct,
    /// The caller owns the retry policy; transport classification still
    /// runs on failure, and a confirming response still counts.
    Delegated,
    /// Through the origin's queue. Requests that reach a real host keep
    /// their own backoff while the internet check fails.
    Queued {
        retry: bool,
        retry_during_outage: bool,
        fail_over: bool,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RouteInputs<'a> {
    pub has_window: bool,
    pub protocol: &'a str,
    pub same_origin: bool,
    pub delegated: bool,
    pub has_signal: bool,
    pub signal_fails_over: bool,
    pub hostname: &'a str,
    pub pathname: &'a str,
    pub method: Option<&'a str>,
}

pub fn with_network_recovery_route(inputs: RouteInputs) -> RequestRoute {
    if !inputs.has_window {
        return RequestRoute::Direct;
    }
    if inputs.delegated {
        return RequestRoute::Delegated;
    }
    if (inputs.protocol != "http:" && inputs.protocol != "https:") || inputs.same_origin {
        return RequestRoute::Direct;
    }
    RequestRoute::Queued {
        retry: is_read_only_request(inputs.hostname, inputs.pathname, inputs.method),
        retry_during_outage: true,
        fail_over: inputs.has_signal && inputs.signal_fails_over,
    }
}

/// During an outage, the HTTP cache could answer a read without the
/// network, so the installed fetch revalidates it with the server and its
/// success proves the internet is reachable again. The app's own files
/// are left to the web build's offline cache. Returns whether the cache
/// mode becomes `no-cache`.
pub fn offline_cache_rewrite(
    state: Option<ConnectionState>,
    method: Option<&str>,
    cache: Option<&str>,
    app_static_file: bool,
) -> bool {
    state == Some(ConnectionState::Offline)
        && ["GET", "HEAD"].contains(&method.unwrap_or("GET").to_ascii_uppercase().as_str())
        && cache.unwrap_or("default") == "default"
        && !app_static_file
}

/// Fetch hides the network error behind a `TypeError`; when the transport
/// names a permanent one, the error is marked so it is not retried like a
/// lost connection.
pub fn fetch_error_marks_non_network(error_name: &str, request_error: Option<&str>) -> bool {
    error_name == "TypeError"
        && request_error.is_some_and(|error| PERMANENT_REQUEST_ERRORS.contains(&error))
}

/// How the installed fetch classifies a failure.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FetchErrorDecision {
    NetworkError,
    NotNetworkError,
    /// Browsers hide CORS failures behind the same `TypeError` as a lost
    /// route; check connectivity to distinguish an internet outage, and
    /// mark the error non-network if the internet answers.
    CheckConnectivity,
}

pub fn fetch_network_error_decision(
    non_network: bool,
    classified_network: bool,
    error_name: &str,
    navigator_online: bool,
    cors_disabled: bool,
) -> FetchErrorDecision {
    if non_network || !classified_network {
        return FetchErrorDecision::NotNetworkError;
    }
    if error_name != "TypeError" || !navigator_online || cors_disabled {
        return FetchErrorDecision::NetworkError;
    }
    FetchErrorDecision::CheckConnectivity
}

/// A bypassed request that fails still notices an outage: when its
/// failure classifies as network, connectivity is checked again.
pub fn bypass_failure_checks_connectivity(classified_network: bool) -> bool {
    classified_network
}

#[cfg(test)]
mod tests {
    use super::*;

    fn online() -> RunOptions {
        RunOptions {
            device_online: true,
            internet_online: true,
            ..Default::default()
        }
    }

    #[test]
    fn recoverable_errors_follow_the_cause_chain() {
        let network = ErrorInfo {
            classified_network: true,
            ..Default::default()
        };
        assert!(is_recoverable_network_error(&network));
        assert!(!is_recoverable_network_error(&ErrorInfo::default()));
        let wrapped = ErrorInfo {
            cause: Some(Box::new(network.clone())),
            ..Default::default()
        };
        assert!(is_recoverable_network_error(&wrapped));
        // A marked error is not recoverable even when classified network.
        let marked = ErrorInfo {
            non_network: true,
            ..network
        };
        assert!(!is_recoverable_network_error(&marked));

        let mut registry = NonNetworkErrors::default();
        assert!(!registry.contains(7));
        registry.mark(7);
        assert!(registry.contains(7));
    }

    #[test]
    fn read_only_requests_may_be_replayed() {
        assert!(is_read_only_request("example.com", "/anything", None));
        assert!(is_read_only_request(
            "example.com",
            "/anything",
            Some("head")
        ));
        assert!(!is_read_only_request(
            "example.com",
            "/anything",
            Some("POST")
        ));
        assert!(is_read_only_request(
            "www.youtube.com",
            "/youtubei/v1/player",
            Some("POST")
        ));
        assert!(is_read_only_request(
            "youtube.com",
            "/youtubei/v1/live_chat/get_live_chat_replay",
            Some("post")
        ));
        assert!(!is_read_only_request(
            "notyoutube.com",
            "/youtubei/v1/player",
            Some("POST")
        ));
        assert!(!is_read_only_request(
            "www.youtube.com",
            "/youtubei/v1/feedback",
            Some("POST")
        ));
        assert!(!is_read_only_request(
            "www.youtube.com",
            "/youtubei/v1/player",
            Some("DELETE")
        ));
    }

    #[test]
    fn local_addresses_do_not_prove_reachability() {
        for host in [
            "localhost",
            "printer.local",
            "nas.lan",
            "router.home.arpa",
            "127.0.0.1",
            "10.0.0.5",
            "192.168.1.2",
            "169.254.1.1",
            "172.16.0.1",
            "172.31.255.1",
            "100.64.0.1",
            "100.127.0.1",
            "::1",
            "[::1]",
            "fd00::1",
            "fe80::1",
        ] {
            assert!(
                !confirms_internet_reachability("https:", host, Some("POST"), None, false),
                "{host}"
            );
        }
        for host in ["example.com", "172.32.0.1", "100.128.0.1", "8.8.8.8"] {
            assert!(
                confirms_internet_reachability("https:", host, Some("POST"), None, false),
                "{host}"
            );
        }
    }

    #[test]
    fn cached_or_plain_http_responses_do_not_confirm() {
        // Possibly cached reads prove nothing.
        assert!(!confirms_internet_reachability(
            "https:",
            "example.com",
            None,
            None,
            false
        ));
        assert!(confirms_internet_reachability(
            "https:",
            "example.com",
            None,
            Some("no-cache"),
            false
        ));
        // Native HTTP keeps no cache, so its responses always prove it.
        assert!(confirms_internet_reachability(
            "https:",
            "example.com",
            None,
            None,
            true
        ));
        assert!(!confirms_internet_reachability(
            "http:",
            "example.com",
            Some("POST"),
            None,
            true
        ));
    }

    #[test]
    fn connection_state_publishes_offline_restored_online() {
        let (mut publisher, effect) = ConnectionPublisher::new(true);
        assert_eq!(
            effect,
            Some(PublishEffect {
                state: ConnectionState::Online,
                schedule_restored_timer: false
            })
        );
        // No change, no publish.
        assert_eq!(publisher.connectivity_changed(true), None);
        assert_eq!(
            publisher.connectivity_changed(false).unwrap().state,
            ConnectionState::Offline
        );
        let restored = publisher.connectivity_changed(true).unwrap();
        assert_eq!(restored.state, ConnectionState::Restored);
        assert!(restored.schedule_restored_timer);
        assert_eq!(
            publisher.restored_timer_fired().unwrap().state,
            ConnectionState::Online
        );

        let (mut publisher, effect) = ConnectionPublisher::new(false);
        assert_eq!(effect.unwrap().state, ConnectionState::Offline);
        // Disabling checks while offline changes nothing.
        assert_eq!(publisher.set_internet_checks_enabled(false), None);
        publisher.connectivity_changed(true);
        assert_eq!(
            publisher.set_internet_checks_enabled(false).unwrap().state,
            ConnectionState::Online
        );
    }

    #[test]
    fn one_probe_per_origin_and_followers_wait() {
        let mut recovery = NetworkRecovery::new();
        recovery.join_origin("https://a.example");
        recovery.join_origin("https://b.example");
        assert_eq!(
            recovery.run_decision("https://a.example", online()),
            RunDecision::Attempt
        );
        // The first failure marks the origin and requeues into a probe.
        let effect = recovery.task_failed("https://a.example", false, online(), true, true, true);
        assert_eq!(effect.decision, FailureDecision::MarkFailedAndRequeue);
        assert!(effect.check_connectivity_first);
        assert_eq!(
            recovery.run_decision("https://a.example", online()),
            RunDecision::StartProbe
        );
        assert_eq!(
            recovery.begin_probe("https://a.example"),
            vec!["https://a.example".to_string()]
        );
        // Followers wait; another origin is unaffected.
        assert_eq!(
            recovery.run_decision("https://a.example", online()),
            RunDecision::WaitForProbe {
                stop_when_internet_returns: false
            }
        );
        assert_eq!(
            recovery.run_decision("https://b.example", online()),
            RunDecision::Attempt
        );
        // The probe backs off, then succeeds and releases the queue.
        assert_eq!(
            recovery.probe_backoff("https://a.example"),
            BackoffDecision::Wait { delay_ms: 5000 }
        );
        let effect = recovery.task_succeeded("https://a.example", true);
        assert_eq!(effect.waiting_origins, Some(Vec::new()));
        assert_eq!(
            recovery.run_decision("https://a.example", online()),
            RunDecision::Attempt
        );
    }

    #[test]
    fn probe_backoff_doubles_to_the_cap() {
        let mut recovery = NetworkRecovery::new();
        recovery.join_origin("https://a.example");
        recovery.begin_probe("https://a.example");
        let mut delays = Vec::new();
        for _ in 0..6 {
            let effect =
                recovery.task_failed("https://a.example", true, online(), true, true, false);
            match effect.decision {
                FailureDecision::RetryAfterBackoff { delay_ms } => delays.push(delay_ms),
                other => panic!("{other:?}"),
            }
        }
        assert_eq!(delays, vec![10000, 20000, 40000, 60000, 60000, 60000]);
    }

    #[test]
    fn non_network_and_unretryable_failures_throw() {
        let mut recovery = NetworkRecovery::new();
        recovery.join_origin("https://a.example");
        // A non-network failure outside a probe leaves the origin alone.
        let effect = recovery.task_failed("https://a.example", false, online(), true, false, true);
        assert_eq!(effect.decision, FailureDecision::ThrowOriginal);
        assert!(!effect.check_connectivity_first);
        assert_eq!(
            recovery.run_decision("https://a.example", online()),
            RunDecision::Attempt
        );
        // Non-idempotent operations are never automatically replayed.
        let effect = recovery.task_failed("https://a.example", false, online(), false, true, true);
        assert_eq!(effect.decision, FailureDecision::ThrowOriginal);
        // Cancelling the probe releases its followers.
        recovery.begin_probe("https://a.example");
        let aborted = RunOptions {
            aborted: true,
            ..online()
        };
        let effect = recovery.task_failed("https://a.example", true, aborted, true, true, true);
        assert_eq!(effect.decision, FailureDecision::ThrowAbort);
        assert_eq!(effect.waiting_origins, Some(Vec::new()));
        assert_eq!(
            recovery.run_decision("https://a.example", aborted),
            RunDecision::Abort
        );
    }

    #[test]
    fn fail_over_waits_out_an_outage_but_not_a_dead_server() {
        let mut recovery = NetworkRecovery::new();
        recovery.join_origin("https://a.example");
        recovery.begin_probe("https://a.example");
        let fail_over = RunOptions {
            fail_over: true,
            ..online()
        };
        // Internet up, server down: attempt at once, and a network failure
        // is thrown for the fallback instead of queueing.
        assert_eq!(
            recovery.run_decision("https://a.example", fail_over),
            RunDecision::Attempt
        );
        let effect = recovery.task_failed("https://a.example", false, fail_over, true, true, true);
        assert_eq!(effect.decision, FailureDecision::ThrowOriginal);

        // During an outage the fallback cannot answer either, so it waits
        // behind the probe and stops waiting when the internet returns.
        let outage = RunOptions {
            fail_over: true,
            device_online: false,
            internet_online: false,
            ..Default::default()
        };
        assert_eq!(
            recovery.run_decision("https://a.example", outage),
            RunDecision::WaitForProbe {
                stop_when_internet_returns: true
            }
        );
    }

    #[test]
    fn a_fail_over_answer_wakes_the_probe() {
        let mut recovery = NetworkRecovery::new();
        recovery.join_origin("https://a.example");
        recovery.begin_probe("https://a.example");
        recovery.set_probe_wake("https://a.example", true);
        let effect = recovery.task_succeeded("https://a.example", false);
        assert!(effect.wake_probe);
        assert!(!effect.skip_next_backoff);

        // Mid-attempt, the next backoff is skipped instead.
        let effect = recovery.task_succeeded("https://a.example", false);
        assert!(!effect.wake_probe);
        assert!(effect.skip_next_backoff);
        assert_eq!(
            recovery.probe_backoff("https://a.example"),
            BackoffDecision::SkipWait
        );
    }

    #[test]
    fn retry_now_ends_backoffs_and_reports_waiters() {
        let mut recovery = NetworkRecovery::new();
        recovery.join_origin("https://a.example");
        recovery.join_origin("https://b.example");
        recovery.begin_probe("https://a.example");
        recovery.set_probe_wake("https://a.example", true);
        recovery.begin_probe("https://b.example");
        let actions = recovery.retry_now(|_| true);
        assert_eq!(
            actions,
            vec![
                RetryNowAction {
                    origin: "https://a.example".into(),
                    action: RetryNowKind::WokeProbe,
                    waiters_resolved: 0
                },
                RetryNowAction {
                    origin: "https://b.example".into(),
                    action: RetryNowKind::SkipNextBackoff,
                    waiters_resolved: 0
                },
            ]
        );
        // The woken probe's waiter settles when its attempt ends.
        let effect = recovery.task_succeeded("https://a.example", true);
        assert_eq!(effect.retry_waiters_resolved, 1);

        // Offline, retry-now ends at once with nothing attempted.
        recovery.set_probe_wake("https://b.example", true);
        let actions = recovery.retry_now(|_| false);
        assert_eq!(actions[0].action, RetryNowKind::StillWaiting);
        assert_eq!(actions[0].waiters_resolved, 2);
    }

    #[test]
    fn delegation_and_fail_over_registries() {
        let mut recovery = NetworkRecovery::new();
        recovery.delegate_requests(1, true);
        assert!(recovery.owns_requests(1));
        assert!(recovery.owns_deadline(1));
        recovery.delegate_requests(2, false);
        assert!(recovery.owns_requests(2));
        assert!(!recovery.owns_deadline(2));
        recovery.release_delegation(1);
        assert!(!recovery.owns_requests(1));

        recovery.allow_fail_over(3);
        recovery.allow_fail_over(3);
        assert!(recovery.fails_over(3));
        recovery.release_fail_over(3);
        assert!(recovery.fails_over(3));
        recovery.release_fail_over(3);
        assert!(!recovery.fails_over(3));

        // A combined signal inherits both handlings.
        recovery.allow_fail_over(4);
        recovery.inherit_request_handling(5, &[2, 4]);
        assert!(recovery.fails_over(5));
        assert!(recovery.owns_requests(5));
        assert!(!recovery.owns_deadline(5));

        recovery.enter_bypass();
        recovery.enter_bypass();
        recovery.exit_bypass();
        assert!(recovery.bypassing());
        recovery.exit_bypass();
        assert!(!recovery.bypassing());
    }

    #[test]
    fn requests_route_direct_delegated_or_queued() {
        let base = RouteInputs {
            has_window: true,
            protocol: "https:",
            same_origin: false,
            delegated: false,
            has_signal: false,
            signal_fails_over: false,
            hostname: "example.com",
            pathname: "/feed",
            method: None,
        };
        assert_eq!(
            with_network_recovery_route(base),
            RequestRoute::Queued {
                retry: true,
                retry_during_outage: true,
                fail_over: false
            }
        );
        // A non-idempotent request queues but is not replayed.
        assert_eq!(
            with_network_recovery_route(RouteInputs {
                method: Some("POST"),
                ..base
            }),
            RequestRoute::Queued {
                retry: false,
                retry_during_outage: true,
                fail_over: false
            }
        );
        assert_eq!(
            with_network_recovery_route(RouteInputs {
                has_signal: true,
                signal_fails_over: true,
                ..base
            }),
            RequestRoute::Queued {
                retry: true,
                retry_during_outage: true,
                fail_over: true
            }
        );
        assert_eq!(
            with_network_recovery_route(RouteInputs {
                delegated: true,
                ..base
            }),
            RequestRoute::Delegated
        );
        assert_eq!(
            with_network_recovery_route(RouteInputs {
                same_origin: true,
                ..base
            }),
            RequestRoute::Direct
        );
        assert_eq!(
            with_network_recovery_route(RouteInputs {
                protocol: "file:",
                ..base
            }),
            RequestRoute::Direct
        );
        assert_eq!(
            with_network_recovery_route(RouteInputs {
                has_window: false,
                ..base
            }),
            RequestRoute::Direct
        );
    }

    #[test]
    fn offline_reads_revalidate_unless_they_are_app_files() {
        assert!(offline_cache_rewrite(
            Some(ConnectionState::Offline),
            None,
            None,
            false
        ));
        assert!(!offline_cache_rewrite(
            Some(ConnectionState::Offline),
            None,
            None,
            true
        ));
        assert!(!offline_cache_rewrite(
            Some(ConnectionState::Online),
            None,
            None,
            false
        ));
        assert!(!offline_cache_rewrite(
            Some(ConnectionState::Offline),
            Some("POST"),
            None,
            false
        ));
        assert!(!offline_cache_rewrite(
            Some(ConnectionState::Offline),
            None,
            Some("no-store"),
            false
        ));
        assert!(is_app_static_file(
            "https://app.example",
            "/static/icon.png",
            "https://app.example",
            "/static/"
        ));
        assert!(!is_app_static_file(
            "https://cdn.example",
            "/static/icon.png",
            "https://app.example",
            "/static/"
        ));
    }

    #[test]
    fn permanent_fetch_errors_are_marked_not_retried() {
        assert!(fetch_error_marks_non_network(
            "TypeError",
            Some("net::ERR_TOO_MANY_REDIRECTS")
        ));
        assert!(!fetch_error_marks_non_network(
            "TypeError",
            Some("net::ERR_CONNECTION_RESET")
        ));
        assert!(!fetch_error_marks_non_network(
            "AbortError",
            Some("net::ERR_TOO_MANY_REDIRECTS")
        ));
        assert!(!fetch_error_marks_non_network("TypeError", None));
    }

    #[test]
    fn cors_failures_check_connectivity() {
        // A browser TypeError while online may be CORS.
        assert_eq!(
            fetch_network_error_decision(false, true, "TypeError", true, false),
            FetchErrorDecision::CheckConnectivity
        );
        assert_eq!(
            fetch_network_error_decision(false, true, "TypeError", false, false),
            FetchErrorDecision::NetworkError
        );
        assert_eq!(
            fetch_network_error_decision(false, true, "TypeError", true, true),
            FetchErrorDecision::NetworkError
        );
        assert_eq!(
            fetch_network_error_decision(false, true, "Error", true, false),
            FetchErrorDecision::NetworkError
        );
        assert_eq!(
            fetch_network_error_decision(true, true, "TypeError", true, false),
            FetchErrorDecision::NotNetworkError
        );
        assert_eq!(
            fetch_network_error_decision(false, false, "TypeError", true, false),
            FetchErrorDecision::NotNetworkError
        );
        assert!(bypass_failure_checks_connectivity(true));
        assert!(!bypass_failure_checks_connectivity(false));
    }

    #[test]
    fn disposed_queue_aborts_runs() {
        let mut recovery = NetworkRecovery::new();
        recovery.join_origin("https://a.example");
        recovery.dispose();
        assert!(recovery.disposed());
        assert_eq!(
            recovery.run_decision("https://a.example", online()),
            RunDecision::Abort
        );
        recovery.leave_origin("https://a.example");
        assert!(recovery.waiting_origins().is_empty());
    }
}

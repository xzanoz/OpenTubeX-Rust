//! The process and fetch rules of the background subscription service
//! (`src/main/subscriptionBackground.js`), which owns the separate
//! worker process that refreshes feeds while the app is closed.
//!
//! Caller boundary: forking the utility process, Electron's `net`
//! fetch with its proxy/session, timers, and the filesystem stay with
//! the caller; the tests below follow the rules exercised by
//! `tests/unit/subscription-background.test.mjs` and
//! `tests/unit/subscription-background-reliability.test.mjs`.
//! Preserved quirks: a response is only posted back while the worker
//! that asked for it is still the current one, thumbnails are saved
//! only when the current configuration asks for them, and a disabled
//! feature's worker lingers briefly to drain saved results before an
//! idle timer stops it.

/// Directory under the user data path holding saved results.
pub const RESULT_DIRECTORY: &str = "background-subscription-results";
/// Worker script forked beside this module, and its service name.
pub const WORKER_SCRIPT: &str = "subscriptionBackgroundWorker.js";
pub const SERVICE_NAME: &str = "Subscription refresh";
/// A fetch the worker asked for is aborted after this long.
pub const FETCH_TIMEOUT_MS: u64 = 20_000;
/// A call into the worker times out after this long.
pub const CALL_TIMEOUT_MS: u64 = 30_000;
/// How long a disabled feature's worker idles before stopping.
pub const IDLE_STOP_MS: u64 = 15_000;
/// How often the service checks the worker needs restarting or its
/// background state needs refreshing (for example back online).
pub const SUPERVISE_INTERVAL_MS: u64 = 30_000;
/// Largest subscription response accepted, in bytes.
pub const MAX_RESPONSE_BYTES: usize = 8 * 1024 * 1024;

/// Messages from the worker, by their `type`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkerMessage {
    Uploads,
    Thumbnails,
    Abort,
    Fetch,
    /// A reply to a pending call, carrying its id and value or error.
    Reply,
}

pub fn classify_message(message_type: Option<&str>) -> WorkerMessage {
    match message_type {
        Some("uploads") => WorkerMessage::Uploads,
        Some("thumbnails") => WorkerMessage::Thumbnails,
        Some("abort") => WorkerMessage::Abort,
        Some("fetch") => WorkerMessage::Fetch,
        _ => WorkerMessage::Reply,
    }
}

/// Thumbnails are saved only when the current configuration asks.
pub fn should_save_thumbnails(configuration_asks: Option<bool>) -> bool {
    configuration_asks == Some(true)
}

/// The background flag sent to the worker: background mode, an enabled
/// configuration, and being online must all hold.
pub fn background_flag(background: bool, enabled: Option<bool>, online: bool) -> bool {
    background && enabled == Some(true) && online
}

/// What a freshly started worker must be told, in order, so every
/// replacement restores its scheduler and upload channels regardless
/// of which call started it. Each step runs only when its value is set.
pub fn restore_steps(has_uploads: bool, has_configuration: bool) -> Vec<&'static str> {
    let mut steps = Vec::new();
    if has_uploads {
        steps.push("configureUploads");
    }
    if has_configuration {
        steps.push("configure");
        steps.push("background");
    }
    steps
}

/// A worker is started only when none runs and the service is not
/// stopped; a call with no worker after starting has been stopped.
pub fn should_start(worker_running: bool, stopped: bool) -> bool {
    !worker_running && !stopped
}

/// Call ids count up from 1.
pub fn next_sequence(sequence: u64) -> u64 {
    sequence + 1
}

/// Releasing a worker (exit or stop) only affects the current one: a
/// stale child's exit must not clear its replacement. Releasing
/// aborts its fetches and rejects its pending calls.
pub fn should_release(is_current_worker: bool) -> bool {
    is_current_worker
}

/// A fetch reply is posted only while the asking worker is current.
pub fn should_post_response(is_current_worker: bool) -> bool {
    is_current_worker
}

/// The request the worker asked the main process to make.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FetchPlan {
    pub method: String,
    pub headers: Vec<(&'static str, String)>,
    /// Redirects are an error, never followed.
    pub redirect: &'static str,
}

/// Only HTTP(S) URLs are fetched for the worker.
pub fn fetch_plan(
    protocol: &str,
    method: Option<&str>,
    has_body: bool,
    authorization: Option<&str>,
) -> Result<FetchPlan, &'static str> {
    if protocol != "http:" && protocol != "https:" {
        return Err("Background refresh requires an HTTP URL");
    }
    let mut headers = Vec::new();
    if has_body {
        headers.push(("Content-Type", "application/json".to_string()));
    }
    if let Some(authorization) = authorization {
        headers.push(("Authorization", authorization.to_string()));
    }
    Ok(FetchPlan {
        method: method.unwrap_or("GET").to_string(),
        headers,
        redirect: "error",
    })
}

/// A non-OK response fails with its status kept for the scheduler.
pub fn http_error(status: u16, ok: bool) -> Option<String> {
    (!ok).then(|| format!("HTTP {status}"))
}

/// A response body growing past the cap aborts the fetch; exactly at
/// the cap is still accepted.
pub fn response_too_large(size: usize) -> bool {
    size > MAX_RESPONSE_BYTES
}

/// After a call, a disabled feature's worker is stopped once idle:
/// still running, configuration disabled (or absent), nothing pending.
/// The idle timer rechecks the last two before stopping.
pub fn should_schedule_idle_stop(
    worker_running: bool,
    enabled: Option<bool>,
    pending: usize,
) -> bool {
    worker_running && enabled != Some(true) && pending == 0
}

pub fn idle_stop_due(enabled: Option<bool>, pending: usize) -> bool {
    enabled != Some(true) && pending == 0
}

/// What the supervisor interval does: restart a crashed worker for an
/// enabled configuration (reconfiguring it and restoring background
/// state), refresh the background state of a running one (online
/// changes), or nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SuperviseAction {
    RestartAndConfigure,
    RefreshBackground,
    Nothing,
}

pub fn supervise(
    worker_running: bool,
    enabled: Option<bool>,
    background: bool,
    stopped: bool,
) -> SuperviseAction {
    if !worker_running && enabled == Some(true) && !stopped {
        SuperviseAction::RestartAndConfigure
    } else if worker_running && enabled == Some(true) && background {
        SuperviseAction::RefreshBackground
    } else {
        SuperviseAction::Nothing
    }
}

/// Configuring a disabled feature with no worker running does nothing
/// at all; after configuring, an unchanged disabled configuration with
/// nothing pending stops the worker at once.
pub fn configure_is_noop(worker_running: bool, enabled: bool) -> bool {
    !worker_running && !enabled
}

pub fn stop_after_configure(configuration_unchanged: bool, enabled: bool, pending: usize) -> bool {
    configuration_unchanged && !enabled && pending == 0
}

/// Upload configuration is forwarded only to a running worker; it is
/// remembered for the next start either way.
pub fn forward_uploads(worker_running: bool) -> bool {
    worker_running
}

/// A completed-refresh note needs no worker: without one it resolves
/// immediately instead of starting the process.
pub fn completed_needs_worker(worker_running: bool) -> bool {
    worker_running
}

/// Asking for the next saved result starts the worker only when there
/// are results to drain; afterwards a disabled feature whose results
/// are drained stops its worker.
pub fn next_needs_worker(worker_running: bool, result_path_exists: bool) -> bool {
    worker_running || result_path_exists
}

pub fn stop_after_next(enabled: Option<bool>, result_is_null: bool, pending: usize) -> bool {
    enabled != Some(true) && result_is_null && pending == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_classify_by_type_with_replies_as_the_rest() {
        assert_eq!(classify_message(Some("fetch")), WorkerMessage::Fetch);
        assert_eq!(classify_message(Some("abort")), WorkerMessage::Abort);
        assert_eq!(classify_message(Some("uploads")), WorkerMessage::Uploads);
        assert_eq!(
            classify_message(Some("thumbnails")),
            WorkerMessage::Thumbnails
        );
        assert_eq!(classify_message(None), WorkerMessage::Reply);
        assert!(should_save_thumbnails(Some(true)));
        assert!(!should_save_thumbnails(Some(false)));
        assert!(!should_save_thumbnails(None));
    }

    #[test]
    fn background_needs_mode_enabled_and_online() {
        assert!(background_flag(true, Some(true), true));
        assert!(!background_flag(true, Some(true), false));
        assert!(!background_flag(true, None, true));
        assert!(!background_flag(false, Some(true), true));
    }

    #[test]
    fn restore_replays_uploads_then_configuration_then_background() {
        assert_eq!(
            restore_steps(true, true),
            ["configureUploads", "configure", "background"]
        );
        assert_eq!(restore_steps(false, true), ["configure", "background"]);
        assert!(restore_steps(false, false).is_empty());
        assert!(should_start(false, false));
        assert!(!should_start(false, true));
        assert!(!should_start(true, false));
        assert_eq!(next_sequence(0), 1);
    }

    #[test]
    fn fetch_plan_guards_protocol_and_builds_headers() {
        assert_eq!(
            fetch_plan("file:", None, false, None),
            Err("Background refresh requires an HTTP URL")
        );
        let plan = fetch_plan("https:", None, false, None).unwrap();
        assert_eq!(plan.method, "GET");
        assert!(plan.headers.is_empty());
        assert_eq!(plan.redirect, "error");
        let plan = fetch_plan("http:", Some("POST"), true, Some("Bearer x")).unwrap();
        assert_eq!(
            plan.headers,
            [
                ("Content-Type", "application/json".to_string()),
                ("Authorization", "Bearer x".to_string()),
            ]
        );
        assert_eq!(http_error(429, false).as_deref(), Some("HTTP 429"));
        assert_eq!(http_error(200, true), None);
        assert!(!response_too_large(MAX_RESPONSE_BYTES));
        assert!(response_too_large(MAX_RESPONSE_BYTES + 1));
    }

    #[test]
    fn supervisor_restarts_crashes_and_refreshes_background() {
        assert_eq!(
            supervise(false, Some(true), false, false),
            SuperviseAction::RestartAndConfigure
        );
        assert_eq!(
            supervise(false, Some(true), false, true),
            SuperviseAction::Nothing
        );
        assert_eq!(
            supervise(true, Some(true), true, false),
            SuperviseAction::RefreshBackground
        );
        assert_eq!(
            supervise(true, Some(true), false, false),
            SuperviseAction::Nothing
        );
        assert_eq!(
            supervise(false, Some(false), true, false),
            SuperviseAction::Nothing
        );
    }

    #[test]
    fn disabled_feature_stops_its_worker_once_drained() {
        assert!(configure_is_noop(false, false));
        assert!(!configure_is_noop(false, true));
        assert!(stop_after_configure(true, false, 0));
        assert!(!stop_after_configure(false, false, 0));
        assert!(should_schedule_idle_stop(true, None, 0));
        assert!(!should_schedule_idle_stop(true, Some(true), 0));
        assert!(!should_schedule_idle_stop(true, None, 1));
        assert!(idle_stop_due(Some(false), 0));
        assert!(!next_needs_worker(false, false));
        assert!(next_needs_worker(false, true));
        assert!(stop_after_next(None, true, 0));
        assert!(!stop_after_next(None, false, 0));
        assert!(!completed_needs_worker(false));
        assert!(forward_uploads(true));
        assert!(should_release(true));
        assert!(!should_post_response(false));
    }
}

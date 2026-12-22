//! The KWin backend connection decisions of
//! `src/main/kdeWaylandWindowState.js`
//! (`createKdeWaylandWindowStateBackend`,
//! `connectKdeWaylandWindowStateBackend`, `queryKwinWindows`, and the
//! reporter script it loads), beyond the window matching ported in
//! `kde_wayland_window_state` and the monitor in `kde_wayland_monitor`.
//!
//! Caller boundary: the D-Bus session, KWin scripting, timers, and the
//! script file stay with the caller, which performs each step these
//! decisions name and feeds results back. Window ownership
//! (`isKwinWindowOwnedBy`, ported in `kwin_scripts`) arrives as a flag
//! per window. The unit tests mirror the backend cases of
//! `tests/unit/kde-wayland-window-state.test.mjs`; the retry branches
//! have no JavaScript test and are covered from the source.

/// The KWin service and its scripting interface.
pub const KWIN_SERVICE: &str = "org.kde.KWin";
pub const KWIN_SCRIPTING_PATH: &str = "/Scripting";
pub const KWIN_SCRIPTING_INTERFACE: &str = "org.kde.kwin.Scripting";
/// The active-window reporter script's plugin-name prefix; the owner
/// suffix comes from `getKwinScriptPluginName` (ported in
/// `kwin_scripts`).
pub const KWIN_ACTIVE_WINDOW_SCRIPT_PREFIX: &str = "opentubex-active-window";
/// Where the reporter script calls back into the app.
pub const ACTIVE_WINDOW_REPORT_PATH: &str = "/io/github/OpenTubeX/KWinActiveWindow";
pub const ACTIVE_WINDOW_REPORT_INTERFACE: &str = "io.github.OpenTubeX.KWinActiveWindow";
/// How long the first active-window report may take.
pub const ACTIVE_WINDOW_QUERY_TIMEOUT_MS: u64 = 1_500;
/// The term the window runner is searched with.
pub const WINDOW_SEARCH_TERM: &str = "OpenTubeX";
/// D-Bus can still be starting when the session restores the app at
/// login, so a timed-out connect is retried after these delays.
pub const BACKEND_RETRY_DELAYS_MS: [u64; 3] = [3_000, 10_000, 30_000];
/// The session bus timeout.
pub const BUS_TIMEOUT_MS: u64 = 2_000;

/// The interfaces verified before the reporter script loads, as
/// `(path, interface)` pairs, in the source's order.
pub const BACKEND_INTERFACES: [(&str, &str); 3] = [
    ("/KWin", "org.kde.KWin"),
    ("/WindowsRunner", "org.kde.krunner1"),
    (KWIN_SCRIPTING_PATH, KWIN_SCRIPTING_INTERFACE),
];

/// The exported report methods, as `(name, signature, argument names)`.
pub const REPORT_METHODS: [(&str, &str, &[&str]); 2] = [
    (
        "ReportActiveWindow",
        "sbs",
        &["uuid", "skipTaskbar", "resourceClass"],
    ),
    ("ReportWindowMinimized", "sb", &["uuid", "minimized"]),
];

/// Why a connect attempt failed, reduced to what the retry rule reads:
/// the error's own code and its cause's code.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ConnectError<'a> {
    pub code: Option<&'a str>,
    pub cause_code: Option<&'a str>,
}

/// A slow bus can answer later. A missing or refusing KWin fails at
/// once and stays that way, so only timeouts are retried; anything else
/// makes the backend `null` at once.
pub fn connect_error_is_retryable(error: &ConnectError) -> bool {
    error.code == Some("ETIMEDOUT") || error.cause_code == Some("ETIMEDOUT")
}

/// What one connect attempt in the retry loop leads to. `attempt`
/// counts the attempts already made against `retry_delays`; the source
/// tries once per delay, waiting that delay after a retryable failure,
/// then makes one last attempt whose failure of any kind is `null`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConnectStep {
    /// Wait this long, then attempt again.
    WaitThenRetry(u64),
    /// Make the final attempt; its result stands either way.
    FinalAttempt,
    /// Give up: the backend is `null`.
    GiveUp,
}

pub fn connect_step(
    attempt: usize,
    retry_delays: &[u64],
    error: Option<&ConnectError>,
) -> ConnectStep {
    match error {
        // A non-retryable failure already returned null inside the
        // connect, so the loop never sees it; a success ends the loop.
        None => ConnectStep::GiveUp,
        Some(error) if !connect_error_is_retryable(error) => ConnectStep::GiveUp,
        Some(_) => match retry_delays.get(attempt) {
            Some(delay) => ConnectStep::WaitThenRetry(*delay),
            None => ConnectStep::FinalAttempt,
        },
    }
}

/// Whether the bus connection can host the reporter: it must have a
/// unique name, both at connect time and at every script reload.
pub fn bus_name_usable(name: Option<&str>) -> bool {
    name.is_some()
}

/// The error thrown without a unique bus name.
pub const NO_BUS_NAME_ERROR: &str = "D-Bus connection has no unique name";
/// The error thrown when KWin assigns no usable script ID.
pub const SCRIPT_REJECTED_ERROR: &str = "KWin rejected the active-window script";
/// The error thrown when the first report never arrives.
pub const NO_INITIAL_REPORT_ERROR: &str = "KWin did not report its active window";

/// Whether a `loadScript` reply is a usable script ID: an integer of
/// zero or more. The script is then started through the manager, since
/// after an unload an ID's D-Bus path can still belong to another
/// running script.
pub fn script_id_accepted(script_id: f64) -> bool {
    script_id.fract() == 0.0 && script_id >= 0.0
}

/// The reporter script loaded into KWin, reporting to `destination`
/// (the bus's unique name). The destination and the report path and
/// interface are JSON-quoted, as `JSON.stringify` quotes them; a bus
/// name needs no escaping beyond the quotes.
pub fn active_window_script(destination: &str) -> String {
    let report = format!(
        "callDBus(\"{destination}\", \"{ACTIVE_WINDOW_REPORT_PATH}\", \
         \"{ACTIVE_WINDOW_REPORT_INTERFACE}\""
    );
    format!(
        "\nconst reportActiveWindow = activeWindow => {{\n  {report},\n    \
         \"ReportActiveWindow\",\n    \
         activeWindow ? activeWindow.internalId.toString() : \"\",\n    \
         activeWindow ? activeWindow.skipTaskbar : false,\n    \
         activeWindow ? activeWindow.resourceClass.toString() : \"\"\n  )\n}}\n\
         reportActiveWindow(workspace.activeWindow)\n\
         workspace.windowActivated.connect(reportActiveWindow)\n\
         const watchMinimized = window => {{\n  \
         const reportMinimized = () => {{\n    \
         {report}, \"ReportWindowMinimized\", window.internalId.toString(), window.minimized)\n  }}\n  \
         window.minimizedChanged.connect(reportMinimized)\n  \
         return reportMinimized\n}}\n\
         // A reload after a D-Bus reconnect misses changes made while no script ran\n\
         workspace.stackingOrder.forEach(window => watchMinimized(window)())\n\
         workspace.windowAdded.connect(watchMinimized)\n"
    )
}

/// How long a failed script reload waits before trying again: doubling
/// from one second, capped at thirty. Closing ends the wait instead of
/// holding up shutdown, and a closed backend does not reload.
pub fn script_reload_delay_ms(attempt: u32) -> u64 {
    (1_000u64 << attempt.min(15)).min(30_000)
}

/// The handles to query from a runner reply: duplicates dropped, first
/// occurrence order kept, as the source's `Set` keeps it.
pub fn unique_window_handles(handles: &[&str]) -> Vec<String> {
    let mut seen: Vec<&str> = Vec::new();
    for handle in handles {
        if !seen.contains(handle) {
            seen.push(handle);
        }
    }
    seen.iter().map(|handle| handle.to_string()).collect()
}

/// One queried window: `None` when it did not normalize, with whether
/// the app owns it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct QueriedWindow<T> {
    pub window: Option<T>,
    pub owned: bool,
}

/// The windows a query keeps: the ones that normalized and are owned
/// by the app, in handle order.
pub fn owned_windows<T: Clone>(queried: &[QueriedWindow<T>]) -> Vec<T> {
    queried
        .iter()
        .filter(|entry| entry.owned)
        .filter_map(|entry| entry.window.clone())
        .collect()
}

/// Whether a watch registration takes effect: a closed backend hands
/// back an inert watch with no active window instead.
pub fn watch_registers(closed: bool) -> bool {
    !closed
}

/// Whether closing runs its teardown: only the first close does. It
/// removes the reconnect listener, settles the initial report with
/// `null`, clears both listener sets, ends any reload wait, waits out
/// the reload chain, unloads the script, unexports the report
/// interface, removes the script file, and closes the bus, in that
/// order.
pub fn close_runs_teardown(already_closed: bool) -> bool {
    !already_closed
}

#[cfg(test)]
mod tests {
    use super::*;

    fn timeout() -> ConnectError<'static> {
        ConnectError {
            code: Some("ETIMEDOUT"),
            cause_code: None,
        }
    }

    #[test]
    fn only_timeouts_are_retried() {
        assert!(connect_error_is_retryable(&timeout()));
        assert!(connect_error_is_retryable(&ConnectError {
            code: Some("ECONNREFUSED"),
            cause_code: Some("ETIMEDOUT"),
        }));
        assert!(!connect_error_is_retryable(&ConnectError {
            code: Some("ECONNREFUSED"),
            cause_code: None,
        }));
        assert!(!connect_error_is_retryable(&ConnectError::default()));
    }

    #[test]
    fn the_retry_loop_waits_each_delay_then_tries_once_more() {
        let delays = BACKEND_RETRY_DELAYS_MS;
        let error = timeout();
        assert_eq!(
            connect_step(0, &delays, Some(&error)),
            ConnectStep::WaitThenRetry(3_000)
        );
        assert_eq!(
            connect_step(2, &delays, Some(&error)),
            ConnectStep::WaitThenRetry(30_000)
        );
        assert_eq!(
            connect_step(3, &delays, Some(&error)),
            ConnectStep::FinalAttempt
        );
        // No delays at all still makes the final attempt.
        assert_eq!(
            connect_step(0, &[], Some(&error)),
            ConnectStep::FinalAttempt
        );
        let refused = ConnectError {
            code: Some("ECONNREFUSED"),
            cause_code: None,
        };
        assert_eq!(
            connect_step(0, &delays, Some(&refused)),
            ConnectStep::GiveUp
        );
        assert_eq!(connect_step(0, &delays, None), ConnectStep::GiveUp);
    }

    #[test]
    fn the_bus_needs_a_unique_name() {
        assert!(bus_name_usable(Some(":1.10")));
        assert!(!bus_name_usable(None));
    }

    #[test]
    fn script_ids_must_be_non_negative_integers() {
        assert!(script_id_accepted(0.0));
        assert!(script_id_accepted(7.0));
        assert!(!script_id_accepted(-1.0));
        assert!(!script_id_accepted(1.5));
        assert!(!script_id_accepted(f64::NAN));
        assert!(!script_id_accepted(f64::INFINITY));
    }

    #[test]
    fn the_reporter_script_reports_to_the_bus_name() {
        // Mirrors the backend test: the script names the connection's
        // unique name and watches minimized changes and new windows.
        let script = active_window_script(":1.10");
        assert!(script.contains("\":1.10\""));
        assert!(script.contains("\"ReportActiveWindow\""));
        assert!(script.contains("minimizedChanged.connect"));
        assert!(script.contains("workspace.windowAdded.connect"));
        assert!(script.contains("workspace.stackingOrder.forEach"));
        let reloaded = active_window_script(":1.11");
        assert!(reloaded.contains("\":1.11\""));
        assert!(!reloaded.contains("\":1.10\""));
    }

    #[test]
    fn reload_waits_double_up_to_thirty_seconds() {
        assert_eq!(script_reload_delay_ms(0), 1_000);
        assert_eq!(script_reload_delay_ms(1), 2_000);
        assert_eq!(script_reload_delay_ms(4), 16_000);
        assert_eq!(script_reload_delay_ms(5), 30_000);
        assert_eq!(script_reload_delay_ms(40), 30_000);
    }

    #[test]
    fn handles_are_deduplicated_in_order() {
        assert_eq!(
            unique_window_handles(&["b", "a", "b", "c", "a"]),
            ["b", "a", "c"]
        );
        assert!(unique_window_handles(&[]).is_empty());
    }

    #[test]
    fn only_owned_normalized_windows_are_kept() {
        let queried = [
            QueriedWindow {
                window: Some("mine"),
                owned: true,
            },
            QueriedWindow {
                window: Some("theirs"),
                owned: false,
            },
            QueriedWindow {
                window: None,
                owned: true,
            },
        ];
        assert_eq!(owned_windows(&queried), ["mine"]);
    }

    #[test]
    fn a_closed_backend_registers_no_watch_and_closes_once() {
        assert!(watch_registers(false));
        assert!(!watch_registers(true));
        assert!(close_runs_teardown(false));
        assert!(!close_runs_teardown(true));
    }
}

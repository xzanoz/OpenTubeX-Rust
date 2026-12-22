//! Port of the pure logic in `src/renderer/helpers/historyRepair.js`:
//! the repair state shape and its run transitions, the cookie
//! configuration decision, which backend a metadata fetch routes to, and
//! the Invidious metadata validation and unit conversion. The repair
//! engine itself is ported separately from `src/historyRepair.js`.
//!
//! Caller boundary: Vue reactivity (`ref`/`reactive`/`computed`), the
//! store getters and dispatch, `AbortController` and signal plumbing, the
//! yt-dlp and API calls, and the `process.env` flags stay with the caller,
//! which passes their already-read values in. There is no JavaScript unit
//! test for this helper (the history-repair tests cover
//! `src/historyRepair.js`); the tests below come from the source
//! branches.

/// The phase a repair run reports, as the JavaScript `state.phase`
/// strings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RepairPhase {
    Checking,
    Waiting,
    Retrying,
    Finished,
    Stopped,
}

impl RepairPhase {
    /// The JavaScript phase string.
    pub fn as_str(self) -> &'static str {
        match self {
            RepairPhase::Checking => "checking",
            RepairPhase::Waiting => "waiting",
            RepairPhase::Retrying => "retrying",
            RepairPhase::Finished => "finished",
            RepairPhase::Stopped => "stopped",
        }
    }
}

/// The repair progress state the UI binds to, the JavaScript
/// `initialRepairState` shape.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RepairState {
    pub running: bool,
    pub total: u64,
    pub checked: u64,
    pub repaired: u64,
    pub failed: u64,
    pub started: bool,
    pub phase: RepairPhase,
    pub error: String,
}

/// A fresh repair state, the JavaScript `createRepairState` result before
/// Vue makes it reactive.
pub fn create_repair_state() -> RepairState {
    RepairState {
        running: false,
        total: 0,
        checked: 0,
        repaired: 0,
        failed: 0,
        started: false,
        phase: RepairPhase::Checking,
        error: String::new(),
    }
}

/// The progress counters `repairHistory` reports through `onProgress`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RepairProgress {
    pub total: u64,
    pub checked: u64,
    pub repaired: u64,
    pub failed: u64,
}

impl RepairState {
    /// `Object.assign(state, progress)`: only the counters move.
    pub fn apply_progress(&mut self, progress: RepairProgress) {
        self.total = progress.total;
        self.checked = progress.checked;
        self.repaired = progress.repaired;
        self.failed = progress.failed;
    }
}

/// Start a run unless one is already busy, the guard at the top of
/// `runMetadataRepair`. Returns whether the run started; when it does,
/// `busy` is set and the state resets to running and started. The caller
/// owns the busy flag (the JavaScript `metadataRepairBusy` ref) and
/// creates the abort controller.
pub fn begin_run(state: &mut RepairState, busy: &mut bool) -> bool {
    if *busy {
        return false;
    }
    *busy = true;
    *state = RepairState {
        running: true,
        started: true,
        ..create_repair_state()
    };
    true
}

/// Settle a run that returned normally: the phase is `stopped` when the
/// signal was aborted and `finished` otherwise, and the run stops being
/// busy either way.
pub fn finish_run(state: &mut RepairState, busy: &mut bool, aborted: bool) {
    state.phase = if aborted {
        RepairPhase::Stopped
    } else {
        RepairPhase::Finished
    };
    state.running = false;
    *busy = false;
}

/// Settle a run that threw: the phase is `stopped`, the error message is
/// recorded, and the run stops being busy.
pub fn fail_run(state: &mut RepairState, busy: &mut bool, error: &str) {
    state.phase = RepairPhase::Stopped;
    state.error = error.to_string();
    state.running = false;
    *busy = false;
}

/// The message a thrown value records, the JavaScript
/// `error.message || String(error)`: a non-empty `message` wins, anything
/// else falls back to the stringified error the caller provides.
pub fn error_message<'a>(message: Option<&'a str>, stringified: &'a str) -> &'a str {
    match message {
        Some(message) if !message.is_empty() => message,
        _ => stringified,
    }
}

/// Whether yt-dlp repair cookies are configured, the
/// `repairCookiesConfigured` computed: yt-dlp must be supported at all,
/// then either a non-blank cookie file path in `file` mode, or, on
/// Electron only, a non-blank browser name in `browser` mode. `None` is
/// an absent getter value.
pub fn repair_cookies_configured(
    supports_yt_dlp: bool,
    auth_mode: Option<&str>,
    cookies_path: Option<&str>,
    is_electron: bool,
    cookies_browser: Option<&str>,
) -> bool {
    if !supports_yt_dlp {
        return false;
    }
    if auth_mode == Some("file") {
        cookies_path.is_some_and(|path| !path.trim().is_empty())
    } else {
        is_electron
            && auth_mode == Some("browser")
            && cookies_browser.is_some_and(|browser| !browser.trim().is_empty())
    }
}

/// Which backend `fetchRepairMetadata` routes a video to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FetchRoute {
    /// yt-dlp with the configured cookies; native extraction has its own
    /// timeout, so no deadline applies.
    YtDlpCookies,
    /// The Invidious API.
    Invidious,
    /// The local Innertube API.
    Local,
}

/// The deadline for the API routes, the JavaScript
/// `AbortSignal.timeout(20_000)`.
pub const FETCH_TIMEOUT_MS: u64 = 20_000;

/// Pick the fetch route: cookies always win, then Invidious when the
/// local API is unsupported or the backend preference uses it, and the
/// local API otherwise.
pub fn fetch_route(
    use_cookies: bool,
    supports_local_api: bool,
    uses_invidious_api: bool,
) -> FetchRoute {
    if use_cookies {
        FetchRoute::YtDlpCookies
    } else if !supports_local_api || uses_invidious_api {
        FetchRoute::Invidious
    } else {
        FetchRoute::Local
    }
}

/// What cancelling does, `cancelMetadataRepair`: the abort controller is
/// always aborted, and the yt-dlp cancellation call only happens on
/// Electron. Returns whether the caller should make that call.
pub fn cancel_calls_yt_dlp(is_electron: bool) -> bool {
    is_electron
}

/// The error message recorded when Invidious metadata is unusable.
pub const METADATA_UNAVAILABLE: &str = "Video metadata unavailable";

/// The Invidious metadata fields this helper inspects and converts. The
/// remaining fields pass through untouched with the caller.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InvidiousMetadata<'a> {
    /// Whether the response carried a truthy `error`.
    pub has_error: bool,
    /// The response `videoId`, `None` when absent.
    pub video_id: Option<&'a str>,
    /// `published` in seconds, as Invidious reports it.
    pub published_seconds: f64,
    /// `liveNow`.
    pub live_now: bool,
}

/// The converted fields: `published` in milliseconds and `isLive` copied
/// from `liveNow`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ConvertedMetadata {
    pub published_ms: f64,
    pub is_live: bool,
}

/// Validate and convert an Invidious response for `video_id`: an error
/// response, or one for a different video, is unavailable; otherwise the
/// publish time converts from seconds to milliseconds.
pub fn convert_invidious_metadata(
    info: InvidiousMetadata<'_>,
    video_id: &str,
) -> Result<ConvertedMetadata, &'static str> {
    if info.has_error || info.video_id != Some(video_id) {
        return Err(METADATA_UNAVAILABLE);
    }
    Ok(ConvertedMetadata {
        published_ms: info.published_seconds * 1000.0,
        is_live: info.live_now,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn initial_state_matches_the_source() {
        let state = create_repair_state();
        assert!(!state.running);
        assert_eq!(
            (state.total, state.checked, state.repaired, state.failed),
            (0, 0, 0, 0)
        );
        assert!(!state.started);
        assert_eq!(state.phase.as_str(), "checking");
        assert_eq!(state.error, "");
    }

    #[test]
    fn begin_run_resets_and_guards_on_busy() {
        let mut state = create_repair_state();
        state.total = 9;
        state.error = "old".to_string();
        let mut busy = false;
        assert!(begin_run(&mut state, &mut busy));
        assert!(busy);
        assert!(state.running && state.started);
        assert_eq!(state.total, 0);
        assert_eq!(state.error, "");

        state.total = 4;
        assert!(!begin_run(&mut state, &mut busy));
        assert_eq!(state.total, 4);
    }

    #[test]
    fn progress_and_phase_updates() {
        let mut state = create_repair_state();
        state.apply_progress(RepairProgress {
            total: 10,
            checked: 3,
            repaired: 2,
            failed: 1,
        });
        assert_eq!(
            (state.total, state.checked, state.repaired, state.failed),
            (10, 3, 2, 1)
        );
        assert_eq!(RepairPhase::Waiting.as_str(), "waiting");
        assert_eq!(RepairPhase::Retrying.as_str(), "retrying");
    }

    #[test]
    fn finish_and_fail_settle_the_run() {
        let mut state = create_repair_state();
        let mut busy = true;
        state.running = true;
        finish_run(&mut state, &mut busy, false);
        assert_eq!(state.phase, RepairPhase::Finished);
        assert!(!state.running && !busy);

        busy = true;
        state.running = true;
        finish_run(&mut state, &mut busy, true);
        assert_eq!(state.phase, RepairPhase::Stopped);
        assert!(!state.running && !busy);

        busy = true;
        state.running = true;
        fail_run(&mut state, &mut busy, "boom");
        assert_eq!(state.phase, RepairPhase::Stopped);
        assert_eq!(state.error, "boom");
        assert!(!state.running && !busy);
    }

    #[test]
    fn error_message_falls_back_to_the_stringified_error() {
        assert_eq!(error_message(Some("boom"), "Error: boom"), "boom");
        assert_eq!(error_message(Some(""), "Error"), "Error");
        assert_eq!(error_message(None, "plain failure"), "plain failure");
    }

    #[test]
    fn cookies_need_support_and_a_non_blank_value() {
        assert!(!repair_cookies_configured(
            false,
            Some("file"),
            Some("/tmp/c.txt"),
            true,
            None
        ));
        assert!(repair_cookies_configured(
            true,
            Some("file"),
            Some(" /tmp/c.txt "),
            false,
            None
        ));
        assert!(!repair_cookies_configured(
            true,
            Some("file"),
            Some("  "),
            true,
            Some("firefox")
        ));
        assert!(!repair_cookies_configured(
            true,
            Some("file"),
            None,
            true,
            None
        ));
        assert!(repair_cookies_configured(
            true,
            Some("browser"),
            None,
            true,
            Some("firefox")
        ));
        assert!(!repair_cookies_configured(
            true,
            Some("browser"),
            None,
            false,
            Some("firefox")
        ));
        assert!(!repair_cookies_configured(
            true,
            Some("browser"),
            None,
            true,
            Some(" ")
        ));
        assert!(!repair_cookies_configured(
            true,
            None,
            Some("/tmp/c.txt"),
            true,
            Some("firefox")
        ));
        assert!(!repair_cookies_configured(
            true,
            Some("none"),
            None,
            true,
            Some("firefox")
        ));
    }

    #[test]
    fn fetch_routes_by_cookies_then_backend() {
        assert_eq!(fetch_route(true, true, false), FetchRoute::YtDlpCookies);
        assert_eq!(fetch_route(true, false, true), FetchRoute::YtDlpCookies);
        assert_eq!(fetch_route(false, false, false), FetchRoute::Invidious);
        assert_eq!(fetch_route(false, true, true), FetchRoute::Invidious);
        assert_eq!(fetch_route(false, true, false), FetchRoute::Local);
        assert_eq!(FETCH_TIMEOUT_MS, 20_000);
    }

    #[test]
    fn cancel_only_calls_yt_dlp_on_electron() {
        assert!(cancel_calls_yt_dlp(true));
        assert!(!cancel_calls_yt_dlp(false));
    }

    #[test]
    fn invidious_metadata_converts_or_is_unavailable() {
        let info = InvidiousMetadata {
            has_error: false,
            video_id: Some("abc"),
            published_seconds: 1_700_000_000.0,
            live_now: true,
        };
        let converted = convert_invidious_metadata(info, "abc").unwrap();
        assert_eq!(converted.published_ms, 1_700_000_000_000.0);
        assert!(converted.is_live);

        let errored = InvidiousMetadata {
            has_error: true,
            ..info
        };
        assert_eq!(
            convert_invidious_metadata(errored, "abc"),
            Err(METADATA_UNAVAILABLE)
        );
        assert_eq!(
            convert_invidious_metadata(info, "other"),
            Err(METADATA_UNAVAILABLE)
        );
        let missing = InvidiousMetadata {
            video_id: None,
            ..info
        };
        assert_eq!(
            convert_invidious_metadata(missing, "abc"),
            Err(METADATA_UNAVAILABLE)
        );
    }
}

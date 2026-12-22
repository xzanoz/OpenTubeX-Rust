//! Port of `src/renderer/helpers/platformFetch.js`: how the app
//! requests the pages and APIs of a platform, and the error state
//! of a failed request.
//!
//! Caller boundary: the actual fetch (`appFetch`, the Electron
//! `fetchRumblePage`, the mobile `fetchMobileRumblePage`), abort
//! signals, `Response` construction, and opening the browser-check
//! browser stay with the caller. It resolves the build-time
//! `process.env.IS_NATIVE` / `IS_ELECTRON` flags and the platform
//! metadata (`findPlatformMetadata`: `sessionFetch`, `browserCheck`)
//! to the booleans below; a missing platform is `None`. The cases
//! in `tests/unit/platform-fetch.test.mjs` are mirrored below.

/// Which fetch a platform's pages and APIs go through.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlatformFetchRoute {
    /// `appFetch`, in the renderer.
    AppFetch,
    /// `fetchSessionPage`: outside the renderer, in the session of
    /// the main process or the mobile helpers, which only load
    /// Rumble's pages.
    SessionPage,
}

/// `getPlatformFetch`: session fetch only on native builds, for
/// platforms whose metadata asks for it.
pub fn platform_fetch_route(is_native: bool, session_fetch: Option<bool>) -> PlatformFetchRoute {
    if is_native && session_fetch == Some(true) {
        PlatformFetchRoute::SessionPage
    } else {
        PlatformFetchRoute::AppFetch
    }
}

/// Which bridge loads a session page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionPageLoader {
    /// `window.ftElectron.fetchRumblePage`.
    Electron,
    /// `fetchMobileRumblePage` from `ytDlp.js`, loaded dynamically.
    Mobile,
}

pub fn session_page_loader(is_electron: bool) -> SessionPageLoader {
    if is_electron {
        SessionPageLoader::Electron
    } else {
        SessionPageLoader::Mobile
    }
}

/// Where a session-page load stands when its request aborts. The
/// main process and the mobile helpers can't cancel a page they
/// load, and give up on it after their own time limit; an aborted
/// request stops waiting for it right away.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionFetchPhase {
    /// The mobile bridge module is still loading.
    LoadingBridge,
    /// The page load was handed to the bridge.
    WaitingForPage,
    /// The page arrived.
    Settled,
}

/// What an abort does in each phase: before the bridge loads, the
/// page is never requested; while waiting, waiting stops at once
/// (the load itself runs on); after settling, nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AbortOutcome {
    RejectWithoutRequesting,
    RejectWhileWaiting,
    Ignore,
}

pub fn abort_outcome(phase: SessionFetchPhase) -> AbortOutcome {
    match phase {
        SessionFetchPhase::LoadingBridge => AbortOutcome::RejectWithoutRequesting,
        SessionFetchPhase::WaitingForPage => AbortOutcome::RejectWhileWaiting,
        SessionFetchPhase::Settled => AbortOutcome::Ignore,
    }
}

/// The `Response` a loaded session page becomes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionPageResponse {
    pub status: u16,
    /// `page.text || null`: responses without content, like 204,
    /// can't have a body, and neither can an empty text.
    pub body: Option<String>,
    pub headers: Vec<(&'static str, &'static str)>,
}

pub fn session_page_response(status: u16, text: &str, challenge: bool) -> SessionPageResponse {
    let mut headers = vec![("Content-Type", "text/html")];
    if challenge {
        // Cloudflare's check reaches the platform as the header it
        // answers with.
        headers.push(("cf-mitigated", "challenge"));
    }
    SessionPageResponse {
        status,
        body: if text.is_empty() {
            None
        } else {
            Some(text.to_string())
        },
        headers,
    }
}

/// A `PlatformBrowserCheckError`, reduced to what this module
/// reads: the platform it failed on. Any other error is `None`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BrowserCheckError<'a> {
    pub platform: &'a str,
    pub url: &'a str,
}

/// `canPassBrowserCheck`: only native builds, only a browser-check
/// error, and only platforms whose metadata offers a browser to
/// pass it in.
pub fn can_pass_browser_check(
    is_native: bool,
    error: Option<BrowserCheckError<'_>>,
    browser_check: Option<bool>,
) -> bool {
    is_native && error.is_some() && browser_check == Some(true)
}

/// The tone of a failed platform request's error state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorTone {
    Error,
    Neutral,
}

/// `platformErrorAppearance`: the tone and icon of the error state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ErrorAppearance {
    pub tone: ErrorTone,
    pub icon: [&'static str; 2],
}

pub fn platform_error_appearance(not_found: bool, can_pass: bool) -> ErrorAppearance {
    if not_found {
        ErrorAppearance {
            tone: ErrorTone::Neutral,
            icon: ["fas", "link-slash"],
        }
    } else if can_pass {
        ErrorAppearance {
            tone: ErrorTone::Neutral,
            icon: ["fas", "shield-halved"],
        }
    } else {
        ErrorAppearance {
            tone: ErrorTone::Error,
            icon: ["fas", "circle-exclamation"],
        }
    }
}

/// Which bridge lets the user pass a browser check.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BrowserCheckBridge {
    /// `window.ftElectron.passRumbleChallenge(url)`.
    Electron,
    /// `passMobileRumbleChallenge(url)` from `ytDlp.js`.
    Mobile,
}

/// What `passBrowserCheck` decides.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PassBrowserCheckPlan {
    /// Open the check browser through this bridge; it settles once
    /// the user passed it or closed the browser.
    Start(BrowserCheckBridge),
    /// A check is already open: share its promise. Pages that hit
    /// the check meanwhile share it.
    SharePending,
}

/// The `pendingBrowserCheck` promise, as state.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct BrowserCheckGate {
    pending: bool,
}

impl BrowserCheckGate {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn pass(&mut self, is_electron: bool) -> PassBrowserCheckPlan {
        if self.pending {
            return PassBrowserCheckPlan::SharePending;
        }
        self.pending = true;
        PassBrowserCheckPlan::Start(if is_electron {
            BrowserCheckBridge::Electron
        } else {
            BrowserCheckBridge::Mobile
        })
    }

    /// The `finally`: the next check opens a fresh browser.
    pub fn finish(&mut self) {
        self.pending = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Mirrors tests/unit/platform-fetch.test.mjs: Rumble loads pages
    // in a session and offers its browser check; Twitch and RSS do
    // neither, so their metadata flags arrive as false.
    #[test]
    fn only_session_platforms_fetch_outside_the_renderer() {
        assert_eq!(
            platform_fetch_route(true, Some(true)),
            PlatformFetchRoute::SessionPage
        );
        assert_eq!(
            platform_fetch_route(true, Some(false)),
            PlatformFetchRoute::AppFetch
        );
        assert_eq!(
            platform_fetch_route(true, None),
            PlatformFetchRoute::AppFetch
        );
        assert_eq!(
            platform_fetch_route(false, Some(true)),
            PlatformFetchRoute::AppFetch
        );
    }

    #[test]
    fn only_platforms_with_a_browser_offer_to_pass_checks() {
        let rumble = Some(BrowserCheckError {
            platform: "rumble",
            url: "https://rumble.com/c/Example",
        });
        assert!(can_pass_browser_check(true, rumble, Some(true)));
        assert!(!can_pass_browser_check(true, rumble, Some(false)));
        assert!(!can_pass_browser_check(true, rumble, None));
        assert!(!can_pass_browser_check(false, rumble, Some(true)));
        assert!(!can_pass_browser_check(true, None, Some(true)));
    }

    #[test]
    fn aborting_stops_waiting_without_cancelling_the_load() {
        assert_eq!(
            abort_outcome(SessionFetchPhase::LoadingBridge),
            AbortOutcome::RejectWithoutRequesting
        );
        assert_eq!(
            abort_outcome(SessionFetchPhase::WaitingForPage),
            AbortOutcome::RejectWhileWaiting
        );
        assert_eq!(
            abort_outcome(SessionFetchPhase::Settled),
            AbortOutcome::Ignore
        );
    }

    #[test]
    fn session_page_becomes_a_response() {
        let page = session_page_response(200, "<html></html>", false);
        assert_eq!(page.status, 200);
        assert_eq!(page.body.as_deref(), Some("<html></html>"));
        assert_eq!(page.headers, vec![("Content-Type", "text/html")]);

        let check = session_page_response(403, "Just a moment...", true);
        assert_eq!(check.status, 403);
        assert!(check.headers.contains(&("cf-mitigated", "challenge")));

        assert_eq!(session_page_response(204, "", false).body, None);
    }

    #[test]
    fn error_appearance_by_cause() {
        assert_eq!(
            platform_error_appearance(true, true).icon,
            ["fas", "link-slash"]
        );
        assert_eq!(
            platform_error_appearance(false, true),
            ErrorAppearance {
                tone: ErrorTone::Neutral,
                icon: ["fas", "shield-halved"],
            }
        );
        assert_eq!(
            platform_error_appearance(false, false),
            ErrorAppearance {
                tone: ErrorTone::Error,
                icon: ["fas", "circle-exclamation"],
            }
        );
    }

    #[test]
    fn browser_checks_are_shared_while_open() {
        let mut gate = BrowserCheckGate::new();
        assert_eq!(
            gate.pass(true),
            PassBrowserCheckPlan::Start(BrowserCheckBridge::Electron)
        );
        assert_eq!(gate.pass(false), PassBrowserCheckPlan::SharePending);
        gate.finish();
        assert_eq!(
            gate.pass(false),
            PassBrowserCheckPlan::Start(BrowserCheckBridge::Mobile)
        );
    }
}

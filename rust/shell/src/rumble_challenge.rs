//! Rumble challenge window for the shell, the counterpart of
//! `passRumbleChallenge` in `src/main/rumblePages.js`. The pure
//! decisions live in `opentubex_core::rumble_pages::RumbleChallenge`
//! (one shared pending window, navigation only to Rumble pages,
//! new windows denied, close once the page itself loads); this
//! module only executes them in a real webview window.
//!
//! Caller boundary: the coordinator registers
//! `mod rumble_challenge;`, manages one [`RumbleChallengeState`],
//! and adds `pass_rumble_challenge` to `generate_handler!`. The
//! renderer calls it when `rumble_fetch` answered
//! `challenge: true`, with the same page URL, and retries the
//! fetch once the command settles. Settling mirrors Electron:
//! the page loading (which closes the window) or the user
//! closing it resolves; an invalid URL rejects before anything
//! opens, even while a window is already pending, and calls
//! that arrive while one is open share that window and settle
//! with it, whatever URL they asked for.
//!
//! Session cookies: the window is built with no `incognito`
//! and no `data_directory` override, so it shares the app's
//! default webview data store with the main window, as the
//! Electron window shared the app session. Cookies Rumble or
//! Cloudflare already set there are sent, and the clearance
//! cookie earned by passing the check persists in that store
//! for the next challenge window. `rumble_fetch` reads that
//! same store for the page it is about to load and seeds its
//! session jar with what it finds, so the clearance reaches
//! the retry. The window is also built with the calling
//! window's own user agent, and `rumble_fetch` sends that same
//! agent, because Cloudflare ties the clearance to the agent
//! that earned it; only a webview that will not report its
//! agent leaves the fetch on its fallback name and the retry
//! may then stay challenged, which the renderer names instead
//! of looping. The stored session proxy is applied like on
//! every other shell window, so the check runs from the same
//! egress the rest of the app uses.
//!
//! Status: Tauri's page-load hook reports no HTTP status, so
//! `should_close_on_navigate` cannot be fed the way Electron's
//! `did-navigate` fed it. After each finished load the window
//! probes its own URL with a same-origin `fetch` (cookies
//! included, body cancelled at the headers) and the reported
//! status decides: under 400 closes, the Cloudflare 403 and
//! other errors stay open to read. A probe that fails or whose
//! page has since navigated elsewhere closes nothing. The
//! probe is one extra request per finished load.
//!
//! Safety: the label stays outside the `main` / `window-*`
//! capability patterns, so the remote page keeps no core
//! permissions, and the command itself rejects any caller that
//! is not a shell window, so the challenge page cannot invoke
//! it. `lib.rs` also skips the renderer injection script and
//! the window-geometry save for this label. Navigation is
//! guarded on every hop, and `window.open` is denied.
//!
//! Timeout: Electron waited for the user forever. Here every
//! caller settles within [`CHALLENGE_TIMEOUT`]; on timeout the
//! window is closed and all waiters get the same error, rather
//! than a command hanging for the life of the app. Desktop
//! only, like the Electron window: on Android/iOS
//! `on_new_window` is unsupported, so the deny cannot be
//! enforced and the command refuses instead of pretending.
//!
//! Other honest limits: the page title replaces the `Rumble`
//! title (Tauri has no page-title-updated hook to suppress),
//! and Electron's `autoHideMenuBar`, `safeDialogs`, and
//! spellcheck switches have no Tauri equivalent here. Whether
//! Cloudflare's check passes in this webview is a runtime
//! question only the packaged app on real hardware can answer.

#[cfg(not(any(target_os = "android", target_os = "ios")))]
use std::sync::mpsc::Receiver;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use std::time::Duration;

#[cfg(any(target_os = "android", target_os = "ios"))]
use opentubex_core::rumble_pages::rumble_page_url;
use opentubex_core::rumble_pages::RumbleChallenge;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use opentubex_core::rumble_pages::{
    ChallengeAction, CHALLENGE_WINDOW_HEIGHT, CHALLENGE_WINDOW_TITLE, CHALLENGE_WINDOW_WIDTH,
};

/// Label of the challenge window. Deliberately outside the
/// `main` / `window-*` capability patterns. Mobile builds never
/// open it, so nothing there reads the label.
#[cfg_attr(any(target_os = "android", target_os = "ios"), allow(dead_code))]
pub const WINDOW_LABEL: &str = "rumble-challenge";

/// How long callers wait for the user to pass the check before
/// the window is closed and they settle with an error. Long
/// enough for an interactive check, bounded so no command
/// hangs forever.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
const CHALLENGE_TIMEOUT: Duration = Duration::from_secs(300);

/// How long one status probe polls for its fetch to answer.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
const PROBE_TIMEOUT: Duration = Duration::from_secs(15);
#[cfg(not(any(target_os = "android", target_os = "ios")))]
const PROBE_INTERVAL: Duration = Duration::from_millis(250);

type Waiter = Sender<Result<(), String>>;

/// The one pending challenge window and everyone waiting on it.
/// `challenge` is the core decision state; `waiters` settle
/// together exactly once, when the window closes, fails to
/// open, or times out.
#[derive(Default)]
#[cfg_attr(any(target_os = "android", target_os = "ios"), allow(dead_code))]
struct Inner {
    challenge: RumbleChallenge,
    waiters: Vec<Waiter>,
}

/// Managed state: the shared pending window of
/// `passRumbleChallenge`. One per app run.
#[cfg_attr(any(target_os = "android", target_os = "ios"), allow(dead_code))]
pub struct RumbleChallengeState {
    inner: Arc<Mutex<Inner>>,
}

impl RumbleChallengeState {
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(Inner::default())),
        }
    }
}

impl Default for RumbleChallengeState {
    fn default() -> Self {
        Self::new()
    }
}

/// Settles every waiter with `result` and frees the pending
/// slot, so the next request opens a new window. Returns
/// whether anyone was waiting; a second settle (the destroyed
/// event after a timeout close, say) is a no-op.
#[cfg_attr(any(target_os = "android", target_os = "ios"), allow(dead_code))]
fn settle(inner: &Mutex<Inner>, result: Result<(), String>) -> bool {
    let waiters = {
        let Ok(mut inner) = inner.lock() else {
            return false;
        };
        inner.challenge.on_closed();
        std::mem::take(&mut inner.waiters)
    };
    let settled = !waiters.is_empty();
    for waiter in waiters {
        let _ = waiter.send(result.clone());
    }
    settled
}

/// Whether `label` is a shell renderer window (`main` or
/// `window-<n>`), the only callers allowed to open the
/// challenge window or spend its session cookies in
/// `rumble_fetch`. Same shape as the PO-token command guard.
pub(crate) fn renderer_window(label: &str) -> bool {
    label == "main"
        || label
            .strip_prefix("window-")
            .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

/// What one status probe reported: the URL it fetched and the
/// status it got, `None` when the fetch itself failed.
#[derive(Debug, PartialEq, Eq)]
#[cfg_attr(any(target_os = "android", target_os = "ios"), allow(dead_code))]
struct Probe {
    href: String,
    status: Option<u16>,
}

/// Parses the probe slot the injected script writes: a JSON
/// string `{"href": ..., "status": ...}`, or anything else
/// (`undefined`, `null`, a torn write) for "not answered yet".
#[cfg_attr(any(target_os = "android", target_os = "ios"), allow(dead_code))]
fn parse_probe(raw: &str) -> Option<Probe> {
    // `eval_with_callback` hands back the JSON encoding of the
    // slot value, so the probe JSON arrives quoted once more.
    let slot: String = serde_json::from_str(raw).ok()?;
    let value: serde_json::Value = serde_json::from_str(&slot).ok()?;
    Some(Probe {
        href: value.get("href")?.as_str()?.to_owned(),
        status: value
            .get("status")
            .and_then(serde_json::Value::as_u64)
            .and_then(|status| u16::try_from(status).ok()),
    })
}

/// Whether a finished probe closes the window: only when it
/// probed the page the window still shows and the core says
/// that status means the page itself loaded.
#[cfg_attr(any(target_os = "android", target_os = "ios"), allow(dead_code))]
fn probe_closes(probe: &Probe, current_url: &str) -> bool {
    probe.href == current_url
        && probe
            .status
            .is_some_and(RumbleChallenge::should_close_on_navigate)
}

/// Script evaluated after each finished load: fetch the page's
/// own URL same-origin (session cookies included), record the
/// status in a slot for the host to poll, and cancel the body
/// at the headers so the page is not downloaded twice. No URL
/// is interpolated; the page names itself.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
const PROBE_SCRIPT: &str = "window.__rumbleProbe=null;\
    (()=>{const href=location.href;\
    fetch(href,{credentials:'same-origin',cache:'no-store'})\
    .then(r=>{window.__rumbleProbe=JSON.stringify({href,status:r.status});\
    if(r.body)r.body.cancel();})\
    .catch(()=>{window.__rumbleProbe=JSON.stringify({href,status:null});});})();";

/// Polls the probe slot until the fetch answers, then closes
/// the window when the core decision says the page loaded.
/// Runs on its own thread per finished load; a window that
/// closed or navigated meanwhile just ends the poll.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn poll_probe(window: tauri::WebviewWindow) {
    let deadline = std::time::Instant::now() + PROBE_TIMEOUT;
    loop {
        let (sender, receiver) = std::sync::mpsc::channel::<String>();
        if window
            .eval_with_callback("window.__rumbleProbe", move |result| {
                let _ = sender.send(result);
            })
            .is_err()
        {
            return;
        }
        if let Ok(raw) = receiver.recv_timeout(PROBE_INTERVAL) {
            if let Some(probe) = parse_probe(&raw) {
                if let Ok(current) = window.url() {
                    if probe_closes(&probe, current.as_str()) {
                        let _ = window.close();
                    }
                }
                return;
            }
        }
        if std::time::Instant::now() >= deadline {
            return;
        }
        std::thread::sleep(PROBE_INTERVAL);
    }
}

/// Builds the visible challenge window on the validated target,
/// parented to the calling shell window like Electron's
/// `parent`. Must run on the main thread; the caller arranges
/// that. The destroyed event settles every waiter, whether the
/// page loaded and closed the window or the user did.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn build_window(
    app: &tauri::AppHandle,
    parent: &tauri::WebviewWindow,
    inner: Arc<Mutex<Inner>>,
    target: &str,
    user_agent: Option<&str>,
) -> Result<(), String> {
    let url = tauri::Url::parse(target).map_err(|_| "Not a Rumble page".to_string())?;
    // The core's window-open decision is the deny below; keep
    // the two from drifting apart silently.
    debug_assert_eq!(RumbleChallenge::window_open_action(), "deny");
    let mut builder =
        tauri::WebviewWindowBuilder::new(app, WINDOW_LABEL, tauri::WebviewUrl::External(url))
            .title(CHALLENGE_WINDOW_TITLE)
            .inner_size(
                f64::from(CHALLENGE_WINDOW_WIDTH),
                f64::from(CHALLENGE_WINDOW_HEIGHT),
            )
            .visible(true)
            .parent(parent)
            .map_err(|e| e.to_string())?
            .on_navigation(|url| RumbleChallenge::navigation_allowed(Some(url.as_str())))
            .on_new_window(|_url, _features| tauri::webview::NewWindowResponse::Deny)
            .on_page_load(|window, payload| {
                if payload.event() == tauri::webview::PageLoadEvent::Finished
                    && RumbleChallenge::navigation_allowed(Some(payload.url().as_str()))
                {
                    let _ = window.eval(PROBE_SCRIPT);
                    std::thread::spawn(move || poll_probe(window));
                }
            });
    // The calling window's agent, the one `rumble_fetch`
    // spends the clearance under; without it this window's
    // default agent would earn a cookie the retry cannot use.
    if let Some(user_agent) = user_agent {
        builder = builder.user_agent(user_agent);
    }
    if let Some(proxy) = crate::validated_proxy_url(crate::tray::session_proxy_url(app)) {
        if crate::po_token::proxy_url_supported() {
            builder = builder.proxy_url(proxy);
        } else {
            eprintln!(
                "OpenTubeX: proxy is configured but not applied to the Rumble \
                 challenge window on this macOS (webview proxy needs \
                 macOS 14+); the check runs without a proxy"
            );
        }
    }
    let window = builder.build().map_err(|e| e.to_string())?;
    window.on_window_event(move |event| {
        if matches!(event, tauri::WindowEvent::Destroyed) {
            settle(&inner, Ok(()));
        }
    });
    let _ = window.set_focus();
    Ok(())
}

/// Opens the shared challenge window (or joins the pending
/// one) and waits for it to settle. The build runs on the main
/// thread; the wait runs off it, bounded by
/// [`CHALLENGE_TIMEOUT`], after which the window is closed and
/// every waiter settles with the timeout error.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
async fn pass_challenge(
    app: tauri::AppHandle,
    parent: tauri::WebviewWindow,
    state: &RumbleChallengeState,
    url: &str,
) -> Result<(), String> {
    let (sender, receiver) = std::sync::mpsc::channel();
    let action = {
        let mut inner = state.inner.lock().map_err(|e| e.to_string())?;
        // Validates even while a window is pending, as the
        // JavaScript validates before checking the pending one.
        let action = inner
            .challenge
            .request(Some(url))
            .map_err(|error| error.message().to_string())?;
        inner.waiters.push(sender);
        action
    };
    if let ChallengeAction::Open(target) = action {
        // Read the calling window's agent off the main thread
        // before building, so the window earns its clearance
        // under the agent the retry fetch sends.
        let agent_window = parent.clone();
        let user_agent = tauri::async_runtime::spawn_blocking(move || {
            crate::rumble_session::window_user_agent(&agent_window)
        })
        .await
        .ok()
        .flatten();
        let inner = Arc::clone(&state.inner);
        let build_app = app.clone();
        let (built_sender, built_receiver) = std::sync::mpsc::channel();
        if let Err(error) = app.run_on_main_thread(move || {
            let result = build_window(&build_app, &parent, inner, &target, user_agent.as_deref());
            let _ = built_sender.send(result);
        }) {
            // Nothing will open; settle everyone instead of
            // leaving the pending slot stuck until a timeout.
            settle(&state.inner, Err(error.to_string()));
        }
        // A failed build settles everyone waiting, this caller
        // included, instead of leaving them for the timeout.
        let build_inner = Arc::clone(&state.inner);
        std::thread::spawn(move || {
            if let Ok(Err(error)) = built_receiver.recv() {
                settle(&build_inner, Err(error));
            }
        });
    }
    wait_for_settle(app, Arc::clone(&state.inner), receiver).await
}

/// Waits for the shared window to settle, off the async
/// runtime. On timeout the window is closed and every waiter
/// (this one included, through the same settle) gets the
/// error; a settle that already happened wins.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
async fn wait_for_settle(
    app: tauri::AppHandle,
    inner: Arc<Mutex<Inner>>,
    receiver: Receiver<Result<(), String>>,
) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        use tauri::Manager;
        match receiver.recv_timeout(CHALLENGE_TIMEOUT) {
            Ok(result) => result,
            Err(_) => {
                settle(&inner, Err("Rumble challenge timed out".to_string()));
                if let Some(window) = app.get_webview_window(WINDOW_LABEL) {
                    let _ = window.close();
                }
                // The settle above answers this waiter too,
                // unless the destroyed event beat it to it.
                receiver
                    .recv_timeout(Duration::from_secs(5))
                    .unwrap_or_else(|_| Err("Rumble challenge timed out".to_string()))
            }
        }
    })
    .await
    .map_err(|_| "Rumble challenge failed".to_string())?
}

/// `passRumbleChallenge` for the renderer: open the Rumble
/// page in the shared challenge window so the user can pass
/// Cloudflare's check there, settling once the page loads or
/// the window closes. Only shell windows may call it; the
/// challenge page itself cannot.
#[tauri::command]
pub async fn pass_rumble_challenge(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
    state: tauri::State<'_, RumbleChallengeState>,
    url: String,
) -> Result<(), String> {
    if !renderer_window(window.label()) {
        return Err(format!("unknown window label {:?}", window.label()));
    }
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        pass_challenge(app, window, &state, &url).await
    }
    #[cfg(any(target_os = "android", target_os = "ios"))]
    {
        let _ = (&app, &state);
        // The URL is still validated first, as in Electron;
        // only then does the platform refusal apply.
        rumble_page_url(Some(&url)).map_err(|error| error.message().to_string())?;
        Err("Rumble challenge window is desktop-only".to_string())
    }
}

#[cfg(all(test, not(any(target_os = "android", target_os = "ios"))))]
mod tests {
    use super::*;

    #[test]
    fn only_shell_windows_may_open_the_challenge() {
        assert!(renderer_window("main"));
        assert!(renderer_window("window-1"));
        assert!(renderer_window("window-12"));
        for label in [WINDOW_LABEL, "po-token", "window-", "window-x", "main2", ""] {
            assert!(!renderer_window(label), "{label}");
        }
        // The label must stay outside the capability patterns.
        assert!(!WINDOW_LABEL.starts_with("window-"));
    }

    #[test]
    fn probe_answers_parse_and_garbage_waits() {
        let raw = serde_json::to_string(
            &serde_json::json!({"href": "https://rumble.com/c/X", "status": 200}).to_string(),
        )
        .unwrap();
        assert_eq!(
            parse_probe(&raw),
            Some(Probe {
                href: "https://rumble.com/c/X".to_string(),
                status: Some(200),
            })
        );
        let failed = serde_json::to_string(
            &serde_json::json!({"href": "https://rumble.com/c/X", "status": null}).to_string(),
        )
        .unwrap();
        assert_eq!(parse_probe(&failed).unwrap().status, None);
        for raw in ["undefined", "null", "\"null\"", "{}", "not json"] {
            assert_eq!(parse_probe(raw), None, "{raw}");
        }
    }

    #[test]
    #[cfg_attr(any(target_os = "android", target_os = "ios"), allow(dead_code))]
    fn probe_closes_only_on_the_loaded_page() {
        let page = "https://rumble.com/c/X";
        let probe = |href: &str, status: Option<u16>| Probe {
            href: href.to_string(),
            status,
        };
        assert!(probe_closes(&probe(page, Some(200)), page));
        assert!(probe_closes(&probe(page, Some(302)), page));
        // The check, and other errors, keep the window open.
        assert!(!probe_closes(&probe(page, Some(403)), page));
        assert!(!probe_closes(&probe(page, Some(404)), page));
        assert!(!probe_closes(&probe(page, None), page));
        // A stale probe for a page the window left closes nothing.
        assert!(!probe_closes(
            &probe(page, Some(200)),
            "https://rumble.com/c/Y"
        ));
    }

    #[test]
    fn waiters_share_one_window_and_settle_once() {
        let inner = Mutex::new(Inner::default());
        let (first_sender, first_receiver) = std::sync::mpsc::channel();
        let (second_sender, second_receiver) = std::sync::mpsc::channel();
        {
            let mut locked = inner.lock().unwrap();
            assert_eq!(
                locked.challenge.request(Some("https://rumble.com/c/X")),
                Ok(ChallengeAction::Open("https://rumble.com/c/X".to_string()))
            );
            locked.waiters.push(first_sender);
            // The second caller shares the pending window.
            assert_eq!(
                locked.challenge.request(Some("https://rumble.com/c/Y")),
                Ok(ChallengeAction::SharePending)
            );
            locked.waiters.push(second_sender);
        }
        assert!(settle(&inner, Ok(())));
        assert_eq!(first_receiver.recv().unwrap(), Ok(()));
        assert_eq!(second_receiver.recv().unwrap(), Ok(()));
        // Settling again is a no-op, and the next request opens
        // a fresh window.
        assert!(!settle(&inner, Ok(())));
        let mut locked = inner.lock().unwrap();
        assert_eq!(
            locked.challenge.request(Some("https://rumble.com/c/Z")),
            Ok(ChallengeAction::Open("https://rumble.com/c/Z".to_string()))
        );
    }

    #[test]
    fn settle_error_reaches_every_waiter() {
        let inner = Mutex::new(Inner::default());
        let (sender, receiver) = std::sync::mpsc::channel();
        inner.lock().unwrap().waiters.push(sender);
        assert!(settle(
            &inner,
            Err("Rumble challenge timed out".to_string())
        ));
        assert_eq!(
            receiver.recv().unwrap(),
            Err("Rumble challenge timed out".to_string())
        );
    }
}

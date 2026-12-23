//! PO-token minting in an isolated Tauri webview: the shell host
//! half of `src/main/poTokenGenerator.js` (audit gap 2,
//! `.batch/audit-paritas-20261223.md`). The pure decisions already
//! live in `opentubex_core::po_token_generator` and
//! `opentubex_core::attested_po_token`; the BotGuard run itself is
//! the bridge's `mintPoToken` / `mintFromAttestation` /
//! `discardAttestation` in `rust/bridge/player-bridge.js`, whose
//! README makes isolation, queueing, and expiry the host's job.
//! This module is that host.
//!
//! Caller boundary: the coordinator registers `mod po_token;`,
//! manages one [`PoTokenState`], and adds the three commands to
//! `generate_handler!`. The renderer supplies the session context,
//! attestation data, yt config, and the shipped bgutils-js URLs,
//! exactly as the Electron renderer supplied the first three. No
//! capability entry is wanted for the `po-token` window: it must
//! keep no core permissions, and results come back by polling
//! `eval_with_callback`, never by IPC from that window. The
//! commands also reject any caller that is not a shell window
//! (`main` / `window-<n>`), so the minting window cannot invoke
//! them itself even if an ACL entry ever lets it reach IPC.
//!
//! The re-mint loop is bounded in the core: `generate` runs
//! `mint_attested_po_token`, at most three attempts while the
//! token is pending attestation, each retry discarding the
//! attestation first. A failed first mint propagates, as in
//! Electron; there is no unbounded shell-side retry.
//!
//! On top of that, the host timer re-mints before the attestation
//! expires (the source only discarded at expiry), so the next
//! video does not pay a BotGuard run. The timer reuses the last
//! successful generate arguments, drops the token it mints
//! without printing or storing it, and only refreshes the
//! attestation. A failed timer re-mint retries on a bounded
//! backoff (30s, 60s, 120s, then gives up until the next
//! generate); an explicit discard cancels the timer, and a
//! generate the caller saw fail arms no hidden retry.
//!
//! Isolation, mirroring the Electron partition: a hidden,
//! unfocusable window on the core data URL, `incognito(true)`, a
//! dedicated data directory under the app cache (never the user
//! data directory), navigation denied except the initial page,
//! and browsing data cleared plus the directory removed whenever
//! an attestation is discarded. One worker thread owns the queue
//! (the source's `queueGuardian`), so attestations never overlap
//! and the one session is reused until expiry, proxy change, or
//! discard. The queue is bounded; a full queue is an error, not
//! unbounded waiting.
//!
//! Honest limits, not hidden: Tauri exposes no session header
//! rewrite, so the Electron referer/CORS injection, permission
//! handlers, and spellchecker switch have no equivalent here;
//! whether the bridge's fetches pass CORS from the data-page
//! origin is a runtime question CI cannot answer, and live minting
//! in this webview is unproven until run in the packaged app.
//! `proxy_url` needs the `macos-proxy` Tauri feature to take
//! effect on macOS (not enabled; `Cargo.toml` is the
//! coordinator's), and `incognito` is unsupported on Android,
//! where this module refuses instead of pretending. The main
//! session's user agent is not copied; BotGuard sees the webview's
//! own. Deleting the Tauri globals in the initialization script is
//! best-effort hardening, not a proven boundary.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, SyncSender, TrySendError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use opentubex_core::attested_po_token::{is_attested_po_token, mint_attested_po_token};
use opentubex_core::po_token_generator as policy;
use serde_json::Value;

/// Label of the isolated minting window. Deliberately outside the
/// `main` / `window-*` capability patterns.
pub const WINDOW_LABEL: &str = "po-token";
/// Jobs waiting behind the running one. Playback needs one token
/// at a time; eight absorbs a burst of window opens without
/// letting stale requests pile up behind 30-second BotGuard runs.
pub const QUEUE_CAPACITY: usize = 8;
/// How often the worker polls the webview for a mint result.
const POLL_INTERVAL: Duration = Duration::from_millis(100);
/// Shortest attestation lifetime worth a timer re-mint; below
/// this the expiry discard plus the next generate is cheaper
/// than background BotGuard churn.
const REMINT_MIN_LIFETIME_MS: i64 = 30_000;
/// Timer re-mint failures retried before giving up until the
/// next generate arms the timer again.
const REMINT_MAX_FAILURES: u32 = 3;
/// How long a fresh minting window gets to load the bridge
/// initialization script before the mint script is evaluated.
/// Evaluating first would throw on the missing `__poBridge`
/// and leave the result pending until the generate timeout.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
const BRIDGE_READY_TIMEOUT: Duration = Duration::from_secs(10);

/// Managed state: the queue sender (worker spawned on first use,
/// like the source's first-call `sharedInit`) and whether a live
/// attestation exists, so mint-from-attestation can resolve
/// `null` at once instead of queueing behind a BotGuard run.
pub struct PoTokenState {
    queue: Mutex<Option<SyncSender<Job>>>,
    attested: Arc<AtomicBool>,
}

impl PoTokenState {
    pub fn new() -> Self {
        Self {
            queue: Mutex::new(None),
            attested: Arc::new(AtomicBool::new(false)),
        }
    }

    fn enqueue(&self, app: &tauri::AppHandle, job: Job) -> Result<(), String> {
        let mut queue = self.queue.lock().map_err(|e| e.to_string())?;
        if queue.is_none() {
            let (sender, receiver) = std::sync::mpsc::sync_channel(QUEUE_CAPACITY);
            let app = app.clone();
            let attested = Arc::clone(&self.attested);
            std::thread::spawn(move || worker(app, receiver, attested));
            *queue = Some(sender);
        }
        try_enqueue(queue.as_ref().expect("just spawned"), job)
    }

    fn has_worker(&self) -> bool {
        self.queue
            .lock()
            .map(|queue| queue.is_some())
            .unwrap_or(false)
    }
}

impl Default for PoTokenState {
    fn default() -> Self {
        Self::new()
    }
}

fn try_enqueue(queue: &SyncSender<Job>, job: Job) -> Result<(), String> {
    queue.try_send(job).map_err(|error| match error {
        TrySendError::Full(_) => "PO token queue is full".to_string(),
        TrySendError::Disconnected(_) => "PO token worker is gone".to_string(),
    })
}

/// Whether an `eval_with_callback` reply for
/// `typeof window.__poBridge?.mintPoToken` says the bridge
/// initialization script has run. The reply is JSON-serialized,
/// so a string arrives quoted; accept it bare too.
#[cfg(any(test, not(any(target_os = "android", target_os = "ios"))))]
fn bridge_ready(raw: &str) -> bool {
    raw.trim().trim_matches('"') == "function"
}

/// One queued unit of work, with its reply channel. The worker
/// runs these strictly in order, as `enqueueAsyncFunction` did.
enum Job {
    Generate {
        args: Box<GenerateArgs>,
        reply: Sender<Result<String, String>>,
    },
    MintFromAttestation {
        video_id: String,
        proxy_url: Option<String>,
        reply: Sender<Result<Option<String>, String>>,
    },
    Discard {
        reply: Sender<Result<(), String>>,
    },
}

/// A validated generate request. Values stay plain JSON and are
/// re-serialized into the mint script, so nothing from the
/// renderer runs as code in the isolated window.
#[derive(Debug, Clone)]
struct GenerateArgs {
    video_id: String,
    context: Value,
    initial_attestation_data: Value,
    yt_config: Value,
    bgutils_urls: Value,
    proxy_url: Option<String>,
}

/// The live attestation the worker reuses: the proxy it was made
/// under and when it expires. The window itself is looked up by
/// label, so a window closed elsewhere reads as not open.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Attestation {
    proxy_url: Option<String>,
    started_at_ms: i64,
    expires_at_ms: i64,
}

/// One armed host-timer re-mint. `failures` counts timer re-mints
/// that already failed; zero means the first, pre-expiry firing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Remint {
    due_at_ms: i64,
    failures: u32,
}

/// What a mint-from-attestation request does, decided purely.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MintPlan {
    /// Nothing attested yet: resolve `null` without waiting.
    ResolveNull,
    /// Stale attestation: discard it, then resolve `null`.
    DiscardAndResolveNull,
    Mint,
}

fn mint_plan(
    first_time: bool,
    attestation: Option<&Attestation>,
    proxy_url: Option<&str>,
    now_ms: i64,
    view_open: bool,
) -> MintPlan {
    if !policy::can_mint_from_attestation(first_time, attestation.is_some()) {
        return MintPlan::ResolveNull;
    }
    let attestation = attestation.expect("checked above");
    if policy::attestation_stale(
        attestation.proxy_url.as_deref(),
        proxy_url,
        now_ms,
        attestation.expires_at_ms,
        view_open,
    ) {
        MintPlan::DiscardAndResolveNull
    } else {
        MintPlan::Mint
    }
}

/// When the timer re-mints for this attestation: a tenth of its
/// lifetime before expiry, clamped to 5-120 seconds of margin.
/// `None` for a lifetime too short to bother, or when that moment
/// is already past (arming late would fire a BotGuard run at
/// once; the expiry discard and next generate handle it).
fn arm_remint(attestation: &Attestation, now_ms: i64) -> Option<Remint> {
    let lifetime_ms = attestation.expires_at_ms - attestation.started_at_ms;
    if lifetime_ms < REMINT_MIN_LIFETIME_MS {
        return None;
    }
    let margin_ms = (lifetime_ms / 10).clamp(5_000, 120_000);
    let due_at_ms = attestation.expires_at_ms - margin_ms;
    (due_at_ms > now_ms).then_some(Remint {
        due_at_ms,
        failures: 0,
    })
}

/// Bounded backoff after a failed timer re-mint: 30s, 60s, 120s,
/// then `None` (give up until the next generate). Never an
/// unbounded background retry against BotGuard.
fn remint_retry(failures: u32, now_ms: i64) -> Option<Remint> {
    (failures < REMINT_MAX_FAILURES).then_some(Remint {
        due_at_ms: now_ms + 30_000 * (1_i64 << failures),
        failures: failures + 1,
    })
}

/// Delay until the worker must wake on its own: whichever comes
/// first, the timer re-mint or releasing an expired attestation
/// even if no other video needs a token (the source's expiry
/// timer). `None` waits for the next job instead.
fn wake_delay_ms(
    attestation: Option<&Attestation>,
    remint: Option<&Remint>,
    now_ms: i64,
) -> Option<i64> {
    let expiry = attestation
        .map(|attestation| policy::expiry_delay_ms(attestation.expires_at_ms, now_ms).max(0));
    let remint = remint.map(|remint| (remint.due_at_ms - now_ms).max(0));
    match (expiry, remint) {
        (Some(expiry), Some(remint)) => Some(expiry.min(remint)),
        (Some(expiry), None) => Some(expiry),
        (None, Some(remint)) => Some(remint),
        (None, None) => None,
    }
}

/// What a timer wake does, decided purely.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WakeAction {
    /// Nothing due yet (the clock moved, or a job raced the wake).
    Wait,
    /// Run the timer re-mint now.
    Remint,
    /// Release the expired attestation; a first firing missed
    /// past expiry is dropped with it instead of re-minting from
    /// stale arguments, while a backoff retry stays armed.
    DiscardExpired,
}

fn wake_action(
    attestation: Option<&Attestation>,
    remint: Option<&Remint>,
    now_ms: i64,
) -> WakeAction {
    let expired = attestation.is_some_and(|attestation| now_ms >= attestation.expires_at_ms);
    if let Some(remint) = remint.filter(|remint| now_ms >= remint.due_at_ms) {
        // A backoff retry fires even after expiry; the first
        // firing only while its attestation is still live.
        if remint.failures > 0 || !expired {
            return WakeAction::Remint;
        }
    }
    if expired {
        WakeAction::DiscardExpired
    } else {
        WakeAction::Wait
    }
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis() as i64)
        .unwrap_or(0)
}

/// Only the initial blank/data page may load; BotGuard needs
/// fetches, not navigation, and nothing in that window may wander
/// to a real site with the session.
fn navigation_allowed(url: &str) -> bool {
    url == "about:blank" || url.starts_with("data:text/html")
}

/// Tauri's `proxy_url` accepts `http://` and `socks5://` only,
/// narrower than Electron's proxy rules; anything else is refused
/// here instead of silently minting over the wrong route, which
/// would attest the wrong IP.
fn validate_proxy(proxy_url: Option<String>) -> Result<Option<String>, String> {
    let Some(proxy_url) = proxy_url.filter(|url| !url.trim().is_empty()) else {
        return Ok(None);
    };
    let parsed = tauri::Url::parse(proxy_url.trim())
        .map_err(|_| format!("invalid PO token proxy URL: {proxy_url:?}"))?;
    if !matches!(parsed.scheme(), "http" | "socks5") {
        return Err(format!(
            "PO token proxy must be http:// or socks5://: {proxy_url:?}"
        ));
    }
    Ok(Some(proxy_url.trim().to_string()))
}

fn require_object(value: &Value, name: &str) -> Result<(), String> {
    if value.is_object() {
        Ok(())
    } else {
        Err(format!("{name} must be an object"))
    }
}

/// The bridge's own argument checks, done before enqueueing so a
/// bad call never starts a BotGuard run or opens the window.
fn validate_generate(
    video_id: String,
    context: Value,
    initial_attestation_data: Value,
    yt_config: Value,
    bgutils_urls: Value,
    proxy_url: Option<String>,
) -> Result<GenerateArgs, String> {
    if video_id.trim().is_empty() {
        return Err("videoId must be a non-empty string".to_string());
    }
    require_object(&context, "context")?;
    require_object(&yt_config, "ytConfig")?;
    if !initial_attestation_data
        .get("R")
        .is_some_and(Value::is_object)
    {
        return Err("initialAttestationData.R must be an object".to_string());
    }
    let bgutils_urls = validate_bgutils_urls(&bgutils_urls)?;
    Ok(GenerateArgs {
        video_id,
        context,
        initial_attestation_data,
        yt_config,
        bgutils_urls,
        proxy_url: validate_proxy(proxy_url)?,
    })
}

/// The bgutils-js module URLs, validated before they reach the
/// bridge's dynamic `import()` in the isolated window. Only
/// `https://` (the shipped CDN build) and the app's own local
/// schemes (`tauri://`, `asset://`, `tauri.localhost`) may load
/// code there; `data:`, `blob:`, `file:`, plain `http://`, and
/// credential-bearing URLs are refused, so a compromised
/// renderer cannot run arbitrary code in the minting session.
/// Returns a fresh object with exactly the three keys, trimmed,
/// so nothing extra is forwarded.
fn validate_bgutils_urls(urls: &Value) -> Result<Value, String> {
    let mut validated = serde_json::Map::new();
    for key in ["botguard", "utils", "webpo"] {
        let raw = urls
            .get(key)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|url| !url.is_empty())
            .ok_or_else(|| format!("bgutilsUrls.{key} must be a non-empty string"))?;
        let parsed = tauri::Url::parse(raw)
            .map_err(|_| format!("bgutilsUrls.{key} must be a valid URL: {raw:?}"))?;
        let local = matches!(parsed.scheme(), "tauri" | "asset")
            || parsed.host_str() == Some("tauri.localhost");
        if !(parsed.scheme() == "https" || local)
            || !parsed.username().is_empty()
            || parsed.password().is_some()
            || (parsed.scheme() == "https" && parsed.host_str().is_none())
        {
            return Err(format!(
                "bgutilsUrls.{key} must be an https:// or app-local URL: {raw:?}"
            ));
        }
        validated.insert(key.to_string(), Value::String(raw.to_string()));
    }
    Ok(Value::Object(validated))
}

/// Shell windows a renderer command may come from, mirroring
/// `valid_window_label` in `lib.rs`; the `po-token` window
/// itself is not one.
fn renderer_window(label: &str) -> bool {
    label == "main"
        || label
            .strip_prefix("window-")
            .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

fn require_renderer_window(window: &tauri::WebviewWindow) -> Result<(), String> {
    if renderer_window(window.label()) {
        Ok(())
    } else {
        Err(format!("unknown window label {:?}", window.label()))
    }
}

/// Turns the bridge module into a classic script for the isolated
/// window: its exports are all line-start `export ` prefixes, so
/// stripping them and exposing the PO-token surface on
/// `window.__poBridge` is the whole transform, the same trick the
/// source used for the bundled BotGuard script. The Tauri globals
/// are deleted first, best-effort, so BotGuard code has no IPC
/// handle to reach for.
fn expose_bridge(source: &str) -> String {
    let mut script = String::from("delete window.__TAURI__;delete window.__TAURI_INTERNALS__;\n");
    for line in source.lines() {
        script.push_str(line.strip_prefix("export ").unwrap_or(line));
        script.push('\n');
    }
    script.push_str(
        "window.__poBridge={mintPoToken:mintPoToken,\
         mintFromAttestation:mintFromAttestation,\
         discardAttestation:discardAttestation,\
         poTokenValidForSecs:poTokenValidForSecs};\n",
    );
    script
}

fn bridge_script() -> String {
    expose_bridge(include_str!("../../bridge/player-bridge.js"))
}

/// Script that starts a full BotGuard mint and stores the outcome
/// on `window.__poTokenResult` for the worker to poll. Arguments
/// cross as one re-serialized JSON value.
fn generate_script(args: &GenerateArgs) -> String {
    let payload = serde_json::json!({
        "bgutilsUrls": args.bgutils_urls,
        "videoId": args.video_id,
        "context": args.context,
        "initialAttestationData": args.initial_attestation_data,
        "ytConfig": args.yt_config,
    });
    format!(
        "window.__poTokenResult={{status:'pending'}};\
         window.__poBridge.mintPoToken({payload})\
         .then(function(token){{window.__poTokenResult=\
         {{status:'ok',token:token,\
         validForSecs:window.__poBridge.poTokenValidForSecs()}};}})\
         .catch(function(error){{window.__poTokenResult=\
         {{status:'error',code:(error&&error.code)||null,\
         message:String((error&&error.message)||error)}};}});"
    )
}

/// Script that mints from the live attestation, same result slot.
fn mint_from_attestation_script(video_id: &str) -> String {
    let video_id = serde_json::to_string(video_id).unwrap_or_else(|_| "\"\"".to_string());
    format!(
        "window.__poTokenResult={{status:'pending'}};\
         window.__poBridge.mintFromAttestation({video_id})\
         .then(function(token){{window.__poTokenResult=\
         {{status:'ok',token:token}};}})\
         .catch(function(error){{window.__poTokenResult=\
         {{status:'error',code:(error&&error.code)||null,\
         message:String((error&&error.message)||error)}};}});"
    )
}

/// One poll of the result slot.
#[derive(Debug, Clone, PartialEq)]
enum MintPoll {
    Pending,
    /// Token is `None` when the bridge had no attestation.
    Done {
        token: Option<String>,
        valid_for_secs: f64,
    },
    Failed(String),
}

/// Parses what `eval_with_callback` hands back for
/// `JSON.stringify(window.__poTokenResult||null)`: the result is
/// JSON-serialized once by the webview, so a string payload is
/// parsed again; a direct object is accepted as-is.
fn parse_mint_result(raw: &str) -> MintPoll {
    let outer: Value = match serde_json::from_str(raw) {
        Ok(value) => value,
        Err(_) => return MintPoll::Pending,
    };
    let value = match &outer {
        Value::String(text) => match serde_json::from_str::<Value>(text) {
            Ok(value) => value,
            Err(_) => return MintPoll::Pending,
        },
        other => other.clone(),
    };
    match value.get("status").and_then(Value::as_str) {
        Some("ok") => MintPoll::Done {
            token: value
                .get("token")
                .and_then(Value::as_str)
                .map(str::to_string),
            valid_for_secs: value
                .get("validForSecs")
                .and_then(Value::as_f64)
                .filter(|secs| secs.is_finite() && *secs >= 0.0)
                .unwrap_or(0.0),
        },
        Some("error") => {
            let code = value.get("code").and_then(Value::as_str);
            let message = value
                .get("message")
                .and_then(Value::as_str)
                .unwrap_or("PO token minting failed");
            MintPoll::Failed(match code {
                Some(code) => format!("{code}: {message}"),
                None => message.to_string(),
            })
        }
        _ => MintPoll::Pending,
    }
}

/// The queue owner. Runs jobs one at a time, wakes at attestation
/// expiry to release the window, and keeps the shared `attested`
/// flag in step with the attestation it holds.
fn worker(app: tauri::AppHandle, receiver: Receiver<Job>, attested: Arc<AtomicBool>) {
    let mut host = Host {
        app,
        attested,
        first_time: true,
        attestation: None,
        last_args: None,
        remint: None,
    };
    loop {
        let job = match wake_delay_ms(host.attestation.as_ref(), host.remint.as_ref(), now_ms()) {
            Some(delay) => match receiver.recv_timeout(Duration::from_millis(delay as u64)) {
                Ok(job) => job,
                Err(RecvTimeoutError::Timeout) => {
                    match wake_action(host.attestation.as_ref(), host.remint.as_ref(), now_ms()) {
                        WakeAction::Remint => host.timer_remint(),
                        WakeAction::DiscardExpired => {
                            // A missed first firing dies with its
                            // attestation; a backoff retry survives.
                            if host.remint.is_some_and(|remint| remint.failures == 0) {
                                host.remint = None;
                                host.last_args = None;
                            }
                            host.discard();
                        }
                        WakeAction::Wait => {}
                    }
                    continue;
                }
                Err(RecvTimeoutError::Disconnected) => break,
            },
            None => match receiver.recv() {
                Ok(job) => job,
                Err(_) => break,
            },
        };
        match job {
            Job::Generate { args, reply } => {
                let _ = reply.send(host.generate(&args));
            }
            Job::MintFromAttestation {
                video_id,
                proxy_url,
                reply,
            } => {
                let _ = reply.send(Ok(
                    host.mint_from_attestation(&video_id, proxy_url.as_deref())
                ));
            }
            Job::Discard { reply } => {
                // An explicit discard (proxy/IP change) also
                // cancels the timer: its arguments are stale.
                host.remint = None;
                host.last_args = None;
                host.discard();
                let _ = reply.send(Ok(()));
            }
        }
    }
}

struct Host {
    app: tauri::AppHandle,
    attested: Arc<AtomicBool>,
    first_time: bool,
    attestation: Option<Attestation>,
    /// Arguments of the last successful generate, kept only so
    /// the timer can re-attest; cleared with the timer.
    last_args: Option<GenerateArgs>,
    remint: Option<Remint>,
}

impl Host {
    /// `generatePoToken`: attested-token attempts around one mint,
    /// which reuses the live attestation when it can and runs
    /// BotGuard when it cannot.
    fn generate(&mut self, args: &GenerateArgs) -> Result<String, String> {
        self.first_time = false;
        let result = mint_attested_po_token(|| self.mint_once(args));
        match &result {
            // Arm the timer for the attestation now held, with
            // the newest arguments. No live attestation (a token
            // pending attestation discarded it) arms nothing.
            Ok(_) => match &self.attestation {
                Some(attestation) => {
                    self.remint = arm_remint(attestation, now_ms());
                    self.last_args = self.remint.map(|_| args.clone());
                }
                None => {
                    self.remint = None;
                    self.last_args = None;
                }
            },
            // The caller saw this failure; no hidden retry.
            Err(_) => {
                self.remint = None;
                self.last_args = None;
            }
        }
        result
    }

    /// Host-timer re-mint: a fresh BotGuard run from the last
    /// generate arguments, refreshing the attestation before it
    /// expires. The minted token is dropped, never printed or
    /// stored; only the attestation is the point. Failure
    /// retries on the bounded backoff, then gives up.
    fn timer_remint(&mut self) {
        let Some(remint) = self.remint.take() else {
            return;
        };
        let Some(args) = self.last_args.clone() else {
            return;
        };
        if !self.app_window_open() {
            // Nobody needs a token; do not burn BotGuard runs
            // (or backoff attempts) for a closed app.
            self.last_args = None;
            return;
        }
        // The error is dropped with the token: nothing from a
        // background run is printed, and the next generate
        // reports its own failure to its caller.
        match self.attest(&args) {
            Ok(_token) => match &self.attestation {
                Some(attestation) => {
                    self.remint = arm_remint(attestation, now_ms());
                    if self.remint.is_none() {
                        self.last_args = None;
                    }
                }
                None => self.last_args = None,
            },
            Err(_) => {
                self.remint = remint_retry(remint.failures, now_ms());
                if self.remint.is_none() {
                    self.last_args = None;
                }
            }
        }
    }

    fn app_window_open(&self) -> bool {
        use tauri::Manager;
        self.app
            .webview_windows()
            .keys()
            .any(|label| label.as_str() != WINDOW_LABEL)
    }

    fn mint_once(&mut self, args: &GenerateArgs) -> Result<String, String> {
        if let Some(token) = self.mint_from_live(&args.video_id, args.proxy_url.as_deref()) {
            if !is_attested_po_token(&token) {
                self.discard();
            }
            return Ok(token);
        }
        self.attest(args)
    }

    /// `mintPoTokenFromAttestation`: `None` without a usable
    /// attestation, and a token pending attestation discards it
    /// and resolves `None`, as the source does.
    fn mint_from_attestation(&mut self, video_id: &str, proxy_url: Option<&str>) -> Option<String> {
        let token = self.mint_from_live(video_id, proxy_url)?;
        if is_attested_po_token(&token) {
            Some(token)
        } else {
            self.discard();
            None
        }
    }

    /// Mint from the held attestation if the plan allows it. Any
    /// failure discards the attestation and resolves `None`; the
    /// generate path then falls through to a BotGuard run.
    fn mint_from_live(&mut self, video_id: &str, proxy_url: Option<&str>) -> Option<String> {
        match mint_plan(
            self.first_time,
            self.attestation.as_ref(),
            proxy_url,
            now_ms(),
            self.window_open(),
        ) {
            MintPlan::ResolveNull => None,
            MintPlan::DiscardAndResolveNull => {
                self.discard();
                None
            }
            MintPlan::Mint => match self.eval_mint(&mint_from_attestation_script(video_id)) {
                Ok(MintPoll::Done { token, .. }) => {
                    if token.is_none() {
                        self.discard();
                    }
                    token
                }
                _ => {
                    self.discard();
                    None
                }
            },
        }
    }

    /// Drops the attestation and its window, clearing the session
    /// so the next run starts from nothing, as `cleanupSession`
    /// did. Best-effort: a failed clear only means the next
    /// attestation reuses some session data, and the data
    /// directory removal below is retried before the next build.
    fn discard(&mut self) {
        self.attestation = None;
        self.attested.store(false, Ordering::Relaxed);
        clear_and_close(&self.app);
    }

    fn window_open(&self) -> bool {
        use tauri::Manager;
        self.app.get_webview_window(WINDOW_LABEL).is_some()
    }

    /// Full BotGuard run in a fresh isolated window. The window is
    /// kept only while its attestation is live; a token pending
    /// attestation discards it at once.
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    fn attest(&mut self, args: &GenerateArgs) -> Result<String, String> {
        let app_windows = usize::from(self.app_window_open());
        if !policy::can_attest(app_windows) {
            return Err("No app window needs a PO token".to_string());
        }
        self.discard();
        // Closing is asynchronous; the label must be free before
        // the same label can be built again.
        for _ in 0..20 {
            if !self.window_open() {
                break;
            }
            std::thread::sleep(POLL_INTERVAL);
        }
        let data_dir = po_token_data_dir(&self.app)?;
        let _ = std::fs::remove_dir_all(&data_dir);
        std::fs::create_dir_all(&data_dir).map_err(|e| e.to_string())?;
        let url = tauri::Url::parse(policy::VIEW_DATA_URL).map_err(|e| e.to_string())?;
        let mut builder = tauri::WebviewWindowBuilder::new(
            &self.app,
            WINDOW_LABEL,
            tauri::WebviewUrl::External(url),
        )
        .title("")
        .inner_size(
            f64::from(policy::VIEW_WIDTH),
            f64::from(policy::VIEW_HEIGHT),
        )
        .visible(false)
        .focused(false)
        .focusable(false)
        .skip_taskbar(true)
        .decorations(false)
        .incognito(true)
        .data_directory(data_dir)
        .initialization_script(bridge_script())
        .on_navigation(|url| navigation_allowed(url.as_str()));
        if let Some(proxy_url) = &args.proxy_url {
            let proxy = tauri::Url::parse(proxy_url).map_err(|e| e.to_string())?;
            builder = builder.proxy_url(proxy);
        }
        let window = builder.build().map_err(|e| e.to_string())?;
        if let Err(message) = self.wait_for_bridge(&window) {
            self.discard();
            return Err(message);
        }
        // The attestation's lifetime starts during the run, so
        // count it from before the mint script is evaluated.
        let started_at = now_ms();
        let outcome = window
            .eval(generate_script(args))
            .map_err(|e| e.to_string())
            .and_then(|()| self.poll_result());
        match outcome {
            Ok(MintPoll::Done {
                token: Some(token),
                valid_for_secs,
            }) => {
                let expires_at = policy::expires_at_ms(started_at, valid_for_secs);
                if policy::keep_attestation(expires_at, now_ms()) {
                    self.attestation = Some(Attestation {
                        proxy_url: args.proxy_url.clone(),
                        started_at_ms: started_at,
                        expires_at_ms: expires_at,
                    });
                    self.attested.store(true, Ordering::Relaxed);
                } else {
                    self.discard();
                }
                if !is_attested_po_token(&token) {
                    self.discard();
                }
                Ok(token)
            }
            Ok(MintPoll::Done { token: None, .. }) => {
                self.discard();
                Err("PO token generation returned no token".to_string())
            }
            Ok(MintPoll::Failed(message)) => {
                self.discard();
                Err(message)
            }
            Ok(MintPoll::Pending) => {
                self.discard();
                Err(policy::generate_timeout_message())
            }
            Err(message) => {
                self.discard();
                Err(message)
            }
        }
    }

    #[cfg(any(target_os = "android", target_os = "ios"))]
    fn attest(&mut self, _args: &GenerateArgs) -> Result<String, String> {
        Err("PO token minting needs the desktop isolated webview".to_string())
    }

    /// Polls until the bridge initialization script has run in
    /// a freshly built window, bounded by `BRIDGE_READY_TIMEOUT`.
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    fn wait_for_bridge(&self, window: &tauri::WebviewWindow) -> Result<(), String> {
        let deadline = std::time::Instant::now() + BRIDGE_READY_TIMEOUT;
        loop {
            let (sender, receiver) = std::sync::mpsc::channel::<String>();
            window
                .eval_with_callback("typeof window.__poBridge?.mintPoToken", move |result| {
                    let _ = sender.send(result);
                })
                .map_err(|e| e.to_string())?;
            if let Ok(raw) = receiver.recv_timeout(POLL_INTERVAL) {
                if bridge_ready(&raw) {
                    return Ok(());
                }
            }
            if std::time::Instant::now() >= deadline {
                return Err("PO token bridge did not load in the isolated webview".to_string());
            }
            std::thread::sleep(POLL_INTERVAL);
        }
    }

    /// Evaluates a mint script in the live window and polls its
    /// result slot until it settles or the generation timeout
    /// passes; bgutils-js can leave a snapshot pending forever.
    fn eval_mint(&self, script: &str) -> Result<MintPoll, String> {
        use tauri::Manager;
        let window = self
            .app
            .get_webview_window(WINDOW_LABEL)
            .ok_or_else(|| "PO token window is gone".to_string())?;
        window.eval(script).map_err(|e| e.to_string())?;
        self.poll_result()
    }

    fn poll_result(&self) -> Result<MintPoll, String> {
        use tauri::Manager;
        let deadline =
            std::time::Instant::now() + Duration::from_millis(policy::GENERATE_TIMEOUT_MS);
        loop {
            let window = self
                .app
                .get_webview_window(WINDOW_LABEL)
                .ok_or_else(|| "PO token window is gone".to_string())?;
            let (sender, receiver) = std::sync::mpsc::channel::<String>();
            window
                .eval_with_callback(
                    "JSON.stringify(window.__poTokenResult||null)",
                    move |result| {
                        let _ = sender.send(result);
                    },
                )
                .map_err(|e| e.to_string())?;
            if let Ok(raw) = receiver.recv_timeout(POLL_INTERVAL) {
                match parse_mint_result(&raw) {
                    MintPoll::Pending => {}
                    settled => return Ok(settled),
                }
            }
            if std::time::Instant::now() >= deadline {
                return Ok(MintPoll::Pending);
            }
            std::thread::sleep(POLL_INTERVAL);
        }
    }
}

/// Dedicated webview data directory under the app cache, apart
/// from user data; removed on discard and before each build.
fn po_token_data_dir(app: &tauri::AppHandle) -> Result<std::path::PathBuf, String> {
    use tauri::Manager;
    app.path()
        .app_cache_dir()
        .map(|dir| dir.join("po-token-webview"))
        .map_err(|e| e.to_string())
}

/// Clears browsing data, closes the minting window, and removes
/// its data directory, all best-effort.
fn clear_and_close(app: &tauri::AppHandle) {
    use tauri::Manager;
    if let Some(window) = app.get_webview_window(WINDOW_LABEL) {
        let _ = window.clear_all_browsing_data();
        let _ = window.close();
    }
    if let Ok(data_dir) = po_token_data_dir(app) {
        let _ = std::fs::remove_dir_all(data_dir);
    }
}

/// Mints a content-bound PO token, running BotGuard in the
/// isolated webview when no live attestation can serve it.
/// Arguments mirror the bridge's `mintPoToken` options plus the
/// optional proxy the attestation must be made under.
#[tauri::command]
#[allow(clippy::too_many_arguments)] // flat Tauri command arguments
pub async fn po_token_generate(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
    state: tauri::State<'_, PoTokenState>,
    video_id: String,
    context: Value,
    initial_attestation_data: Value,
    yt_config: Value,
    bgutils_urls: Value,
    proxy_url: Option<String>,
) -> Result<String, String> {
    require_renderer_window(&window)?;
    let args = validate_generate(
        video_id,
        context,
        initial_attestation_data,
        yt_config,
        bgutils_urls,
        proxy_url,
    )?;
    let (reply, receiver) = std::sync::mpsc::channel();
    state.enqueue(
        &app,
        Job::Generate {
            args: Box::new(args),
            reply,
        },
    )?;
    tauri::async_runtime::spawn_blocking(move || {
        receiver
            .recv()
            .map_err(|_| "PO token worker is gone".to_string())?
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Mints from the current attestation without a BotGuard run;
/// `null` when there is no usable attestation, resolved at once
/// rather than queued behind one in progress.
#[tauri::command]
pub async fn po_token_mint_from_attestation(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
    state: tauri::State<'_, PoTokenState>,
    video_id: String,
    proxy_url: Option<String>,
) -> Result<Option<String>, String> {
    require_renderer_window(&window)?;
    if video_id.trim().is_empty() {
        return Err("videoId must be a non-empty string".to_string());
    }
    let proxy_url = validate_proxy(proxy_url)?;
    if !state.attested.load(Ordering::Relaxed) {
        return Ok(None);
    }
    let (reply, receiver) = std::sync::mpsc::channel();
    state.enqueue(
        &app,
        Job::MintFromAttestation {
            video_id,
            proxy_url,
            reply,
        },
    )?;
    tauri::async_runtime::spawn_blocking(move || {
        receiver
            .recv()
            .map_err(|_| "PO token worker is gone".to_string())?
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Discards the current attestation, queued so one still in
/// progress is discarded too (after a proxy/IP change, say).
#[tauri::command]
pub async fn po_token_discard_attestation(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
    state: tauri::State<'_, PoTokenState>,
) -> Result<(), String> {
    require_renderer_window(&window)?;
    if !state.has_worker() {
        return Ok(());
    }
    let (reply, receiver) = std::sync::mpsc::channel();
    state.enqueue(&app, Job::Discard { reply })?;
    tauri::async_runtime::spawn_blocking(move || {
        receiver
            .recv()
            .map_err(|_| "PO token worker is gone".to_string())?
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    fn attestation(proxy_url: Option<&str>, expires_at_ms: i64) -> Attestation {
        Attestation {
            proxy_url: proxy_url.map(str::to_string),
            started_at_ms: 0,
            expires_at_ms,
        }
    }

    fn valid_args() -> GenerateArgs {
        validate_generate(
            "dQw4w9WgXcQ".to_string(),
            serde_json::json!({"client": {"clientName": "WEB"}}),
            serde_json::json!({"R": {"bgChallenge": {}}}),
            serde_json::json!({"EVENT_ID": "x"}),
            serde_json::json!({
                "botguard": "https://example.invalid/botguard.js",
                "utils": "https://example.invalid/utils.js",
                "webpo": "https://example.invalid/webpo.js",
            }),
            None,
        )
        .expect("valid")
    }

    #[test]
    fn mint_plan_mirrors_the_source() {
        let live = attestation(None, 1_000);
        // Nothing attested yet resolves null at once.
        assert_eq!(
            mint_plan(true, Some(&live), None, 0, true),
            MintPlan::ResolveNull
        );
        assert_eq!(mint_plan(false, None, None, 0, true), MintPlan::ResolveNull);
        // Proxy change, expiry, and a closed view each discard.
        assert_eq!(
            mint_plan(false, Some(&live), Some("http://127.0.0.1:8080"), 0, true),
            MintPlan::DiscardAndResolveNull
        );
        assert_eq!(
            mint_plan(false, Some(&live), None, 1_000, true),
            MintPlan::DiscardAndResolveNull
        );
        assert_eq!(
            mint_plan(false, Some(&live), None, 999, false),
            MintPlan::DiscardAndResolveNull
        );
        assert_eq!(
            mint_plan(false, Some(&live), None, 999, true),
            MintPlan::Mint
        );
    }

    #[test]
    fn wake_delay_releases_at_expiry() {
        assert_eq!(wake_delay_ms(None, None, 0), None);
        assert_eq!(
            wake_delay_ms(Some(&attestation(None, 1_500)), None, 1_000),
            Some(500)
        );
        // Already expired wakes immediately, never negative.
        assert_eq!(
            wake_delay_ms(Some(&attestation(None, 900)), None, 1_000),
            Some(0)
        );
        // The timer re-mint wakes the worker before expiry, and
        // a backoff retry wakes it with no attestation at all.
        let remint = Remint {
            due_at_ms: 1_200,
            failures: 0,
        };
        assert_eq!(
            wake_delay_ms(Some(&attestation(None, 1_500)), Some(&remint), 1_000),
            Some(200)
        );
        assert_eq!(wake_delay_ms(None, Some(&remint), 1_000), Some(200));
        assert_eq!(wake_delay_ms(None, Some(&remint), 1_300), Some(0));
    }

    #[test]
    fn remint_arms_before_expiry_with_bounded_backoff() {
        // One hour attested at t=0: margin clamps to 120s.
        let hour = attestation(None, 3_600_000);
        assert_eq!(
            arm_remint(&hour, 0),
            Some(Remint {
                due_at_ms: 3_480_000,
                failures: 0,
            })
        );
        // Ten minutes: a tenth of the lifetime, 60s.
        assert_eq!(
            arm_remint(&attestation(None, 600_000), 0).map(|r| r.due_at_ms),
            Some(540_000)
        );
        // Too short, or arming after the due moment, arms nothing.
        assert_eq!(arm_remint(&attestation(None, 20_000), 0), None);
        assert_eq!(arm_remint(&hour, 3_480_000), None);
        // Backoff doubles from 30s and stops after three retries.
        assert_eq!(
            remint_retry(0, 1_000),
            Some(Remint {
                due_at_ms: 31_000,
                failures: 1,
            })
        );
        assert_eq!(remint_retry(1, 0).map(|r| r.due_at_ms), Some(60_000));
        assert_eq!(remint_retry(2, 0).map(|r| r.due_at_ms), Some(120_000));
        assert_eq!(remint_retry(3, 0), None);
    }

    #[test]
    fn wake_action_fires_remint_then_expiry() {
        let live = attestation(None, 1_500);
        let first = Remint {
            due_at_ms: 1_200,
            failures: 0,
        };
        let retry = Remint {
            due_at_ms: 1_200,
            failures: 1,
        };
        assert_eq!(
            wake_action(Some(&live), Some(&first), 1_100),
            WakeAction::Wait
        );
        assert_eq!(
            wake_action(Some(&live), Some(&first), 1_200),
            WakeAction::Remint
        );
        // A first firing missed past expiry discards instead of
        // re-minting from stale arguments.
        assert_eq!(
            wake_action(Some(&live), Some(&first), 1_500),
            WakeAction::DiscardExpired
        );
        // A backoff retry still fires after expiry, and with the
        // attestation already gone.
        assert_eq!(
            wake_action(Some(&live), Some(&retry), 1_500),
            WakeAction::Remint
        );
        assert_eq!(wake_action(None, Some(&retry), 1_200), WakeAction::Remint);
        assert_eq!(
            wake_action(Some(&live), None, 1_500),
            WakeAction::DiscardExpired
        );
        assert_eq!(wake_action(None, None, 1_500), WakeAction::Wait);
    }

    #[test]
    fn navigation_stays_on_the_blank_page() {
        assert!(navigation_allowed("about:blank"));
        assert!(navigation_allowed(policy::VIEW_DATA_URL));
        assert!(!navigation_allowed("https://www.youtube.com/"));
        assert!(!navigation_allowed("https://example.invalid/"));
        assert!(!navigation_allowed("file:///etc/passwd"));
    }

    #[test]
    fn proxy_must_be_http_or_socks5() {
        assert_eq!(validate_proxy(None), Ok(None));
        assert_eq!(validate_proxy(Some("  ".to_string())), Ok(None));
        assert_eq!(
            validate_proxy(Some("http://127.0.0.1:8080".to_string())),
            Ok(Some("http://127.0.0.1:8080".to_string()))
        );
        assert_eq!(
            validate_proxy(Some("socks5://127.0.0.1:1080".to_string())),
            Ok(Some("socks5://127.0.0.1:1080".to_string()))
        );
        assert!(validate_proxy(Some("https://127.0.0.1:8080".to_string())).is_err());
        assert!(validate_proxy(Some("not a url".to_string())).is_err());
    }

    #[test]
    fn generate_validation_matches_the_bridge() {
        let args = valid_args();
        assert_eq!(args.video_id, "dQw4w9WgXcQ");
        let bad = |video_id: &str, context: Value, initial: Value, urls: Value| {
            validate_generate(
                video_id.to_string(),
                context,
                initial,
                serde_json::json!({}),
                urls,
                None,
            )
        };
        let urls = serde_json::json!({
            "botguard": "https://example.invalid/botguard.js",
            "utils": "https://example.invalid/utils.js",
            "webpo": "https://example.invalid/webpo.js",
        });
        let initial = serde_json::json!({"R": {}});
        assert!(bad("", serde_json::json!({}), initial.clone(), urls.clone()).is_err());
        assert!(bad("v", serde_json::json!([]), initial.clone(), urls.clone()).is_err());
        assert!(bad(
            "v",
            serde_json::json!({}),
            serde_json::json!({}),
            urls.clone()
        )
        .is_err());
        assert!(bad(
            "v",
            serde_json::json!({}),
            initial,
            serde_json::json!({"botguard": "https://example.invalid/b.js", "utils": "https://example.invalid/u.js"})
        )
        .is_err());
    }

    #[test]
    fn bgutils_urls_only_load_https_or_app_local_code() {
        let urls = |botguard: &str| {
            serde_json::json!({
                "botguard": botguard,
                "utils": "https://esm.sh/bgutils-js@4.0.3/utils",
                "webpo": "https://esm.sh/bgutils-js@4.0.3/webpo",
                "extra": "https://example.invalid/extra.js",
            })
        };
        // Shipped CDN and app-local builds pass, trimmed, with
        // extra keys dropped instead of forwarded.
        let ok = validate_bgutils_urls(&urls(" https://esm.sh/bgutils-js@4.0.3/botguard "))
            .expect("https");
        assert_eq!(ok["botguard"], "https://esm.sh/bgutils-js@4.0.3/botguard");
        assert!(ok.get("extra").is_none());
        assert!(validate_bgutils_urls(&urls("tauri://localhost/bgutils/botguard.js")).is_ok());
        assert!(validate_bgutils_urls(&urls("http://tauri.localhost/bgutils/botguard.js")).is_ok());
        // Anything that would run other code in the isolated
        // session is refused before enqueueing.
        for bad in [
            "data:text/javascript,evil()",
            "blob:https://example.invalid/id",
            "file:///etc/passwd",
            "javascript:evil()",
            "http://example.invalid/botguard.js",
            "https://user:pass@example.invalid/botguard.js",
            "not a url",
            "",
        ] {
            assert!(validate_bgutils_urls(&urls(bad)).is_err(), "{bad}");
        }
        assert!(validate_bgutils_urls(&serde_json::json!([])).is_err());
    }

    #[test]
    fn commands_only_come_from_shell_windows() {
        assert!(renderer_window("main"));
        assert!(renderer_window("window-2"));
        assert!(!renderer_window(WINDOW_LABEL));
        assert!(!renderer_window("window-"));
        assert!(!renderer_window(""));
    }

    #[test]
    #[cfg(any(test, not(any(target_os = "android", target_os = "ios"))))]
    fn bridge_ready_parsing() {
        assert!(bridge_ready("\"function\""));
        assert!(bridge_ready("function"));
        assert!(!bridge_ready("\"undefined\""));
        assert!(!bridge_ready("null"));
        assert!(!bridge_ready(""));
    }

    #[test]
    fn bridge_exposure_strips_exports_only() {
        let script = expose_bridge(
            "export const A = 1\nexport async function mintPoToken() {}\nconst B = 'export x'\n",
        );
        assert!(!script.contains("\nexport "));
        assert!(script.contains("const A = 1"));
        assert!(script.contains("const B = 'export x'"));
        assert!(script.contains("window.__poBridge={mintPoToken:mintPoToken,"));
        // The shipped bridge transforms cleanly too.
        let shipped = bridge_script();
        assert!(!shipped.lines().any(|line| line.starts_with("export ")));
        assert!(shipped.contains("async function mintPoToken"));
        assert!(shipped.contains("function discardAttestation"));
    }

    #[test]
    fn mint_scripts_reserialize_arguments() {
        let mut args = valid_args();
        args.video_id = "x\";evil();//".to_string();
        let script = generate_script(&args);
        assert!(script.contains("window.__poBridge.mintPoToken({"));
        // The quote is escaped inside the JSON payload, not code.
        assert!(script.contains("\\\";evil();//"));
        assert!(!script.contains("\"x\";evil()"));
        let from_attestation = mint_from_attestation_script("a\"b");
        assert!(from_attestation.contains("mintFromAttestation(\"a\\\"b\")"));
    }

    #[test]
    fn mint_result_parsing() {
        assert_eq!(parse_mint_result("null"), MintPoll::Pending);
        assert_eq!(
            parse_mint_result("\"{\\\"status\\\":\\\"pending\\\"}\""),
            MintPoll::Pending
        );
        assert_eq!(
            parse_mint_result(
                "\"{\\\"status\\\":\\\"ok\\\",\\\"token\\\":\\\"abc\\\",\\\"validForSecs\\\":3600}\""
            ),
            MintPoll::Done {
                token: Some("abc".to_string()),
                valid_for_secs: 3600.0,
            }
        );
        // No attestation in the bridge resolves a null token.
        assert_eq!(
            parse_mint_result("{\"status\":\"ok\",\"token\":null}"),
            MintPoll::Done {
                token: None,
                valid_for_secs: 0.0,
            }
        );
        assert_eq!(
            parse_mint_result(
                "{\"status\":\"error\",\"code\":\"po-token/mint-failed\",\"message\":\"boom\"}"
            ),
            MintPoll::Failed("po-token/mint-failed: boom".to_string())
        );
        // Garbage and a bogus lifetime never settle as success.
        assert_eq!(parse_mint_result("not json"), MintPoll::Pending);
        assert_eq!(
            parse_mint_result("{\"status\":\"ok\",\"token\":\"t\",\"validForSecs\":-5}"),
            MintPoll::Done {
                token: Some("t".to_string()),
                valid_for_secs: 0.0,
            }
        );
    }

    #[test]
    fn queue_is_bounded() {
        let (sender, _receiver) = std::sync::mpsc::sync_channel::<Job>(1);
        let job = || {
            let (reply, _receiver) = std::sync::mpsc::channel();
            Job::Discard { reply }
        };
        assert!(try_enqueue(&sender, job()).is_ok());
        assert_eq!(
            try_enqueue(&sender, job()),
            Err("PO token queue is full".to_string())
        );
    }
}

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
//! manages one [`PoTokenState`], and adds the five commands to
//! `generate_handler!` (`po_token_status` included, so the
//! renderer can learn the mobile fallback before minting, and
//! `po_token_fetch`, the mint window's one shell fetch below).
//! The renderer supplies the session context,
//! attestation data, and yt config, exactly as the Electron
//! renderer did. It does not choose what code runs in the
//! minting window: the bgutils-js URLs are the shell's, injected
//! as `window.OpenTubeXHost.bgutilsUrls` by the initialization
//! script and filled in here when the renderer omits them; a
//! renderer-supplied URL is accepted only when it is exactly the
//! canonical app-local asset for that module, the vendored
//! bgutils-js build shipped in the frontend dist (see
//! `validate_bgutils_urls`). No
//! capability entry is wanted for the `po-token` window: it must
//! keep no core permissions, and results come back by polling
//! `eval_with_callback`. The renderer commands reject any caller
//! that is not a shell window (`main` / `window-<n>`), so the
//! minting window cannot invoke them itself even if an ACL entry
//! ever lets it reach IPC. The one IPC from that window is
//! `po_token_fetch`, the shell half of the bridge's mint
//! requests: the initialization script captures the Tauri
//! `invoke` handle in a closure, replaces `window.fetch` with a
//! shim that forwards only https requests to that command, and
//! the bridge script then deletes the Tauri globals. That
//! deletion is best-effort (Tauri defines the internals object
//! non-configurable), so the bound is the command itself, not
//! the hiding: page code that reaches an `invoke` handle anyway
//! (the evaluated BotGuard interpreter included) can ask for
//! nothing the shim could not. The command
//! accepts calls from the `po-token` window alone, only while
//! an attest is in flight, and only the three request shapes
//! the bridge makes (the `/att/get` and `GenerateIT` POSTs on
//! `www.youtube.com`, and a GET of the interpreter on a pinned
//! host), with allowlisted headers and capped bodies both ways,
//! over the attest's own proxy route. Anything refused before
//! sending answers `po-token/fetch-unavailable`, and the shim
//! then falls back to the webview's native fetch, which is also
//! what serves the data page, whose non-local origin Tauri's
//! ACL refuses custom commands from.
//!
//! The re-mint loop lives in the bridge: its `mintPoToken`
//! retries a token pending attestation up to three BotGuard
//! runs under one deadline, so `generate` attests at most once
//! per call and accepts that result as final. Wrapping it in
//! the core's `mint_attested_po_token` as well composed the
//! two loops into up to nine BotGuard runs per generate. The
//! one shell-side retry left is a pending token minted from
//! the live attestation, which no BotGuard run produced yet:
//! it earns one fresh attest, and a failed attest keeps the
//! pending token, as in Electron. A failed first mint with
//! nothing pending propagates; there is no other retry.
//!
//! On top of that, the host timer re-mints before the attestation
//! expires (the source only discarded at expiry), so the next
//! video does not pay a BotGuard run. The timer reuses the last
//! successful generate arguments, drops the token it mints
//! without printing or storing it, and only refreshes the
//! attestation. A failed timer re-mint retries on a bounded
//! backoff (30s, 60s, 120s, then gives up until the next
//! generate); any discard cancels the timer and drops those
//! arguments, so a stale or pending attestation can never
//! resurrect itself under the old proxy (only a backoff retry
//! already in flight survives the expiry discard), and a
//! generate the caller saw fail arms no hidden retry.
//!
//! Result handling never trusts the webview slot blindly: the
//! poll script extracts only the known fields and caps each
//! one in the mint window before anything is serialized or
//! crosses to the shell, and each mint carries a generation
//! id the poll must match, so a stale
//! result from an earlier mint cannot satisfy a later request,
//! a synchronous bridge throw settles as an error instead of a
//! 30-second timeout, and the slot is cleared once read so the
//! token does not sit in the live attestation window. Errors
//! never echo a proxy or module URL (either can carry a
//! password), and the token-bearing types have no `Debug` that
//! prints their contents. A panicking job is caught, answered
//! with an error, and the worker keeps serving the queue
//! instead of leaving every caller waiting forever; a worker
//! that dies outside that guard is replaced once on the next
//! enqueue, with the attested flag reset, instead of failing
//! every later command for the life of the process.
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
//! unbounded waiting, and a command's wait for the worker is
//! bounded too, so a worker stuck in a synchronous webview call
//! fails its caller instead of hanging it forever. The worker
//! clears any stale mint session on startup, so a data
//! directory a crashed previous process left behind does not
//! sit in the cache until the next mint.
//!
//! Honest limits, not hidden: the scanned bgutils-js 4.0.3 build
//! is vendored at `rust/bridge/vendor/bgutils-js-4.0.3/` (origin
//! and SHA-256 checksums in its README) and `build-dist.sh`
//! copies it into the frontend dist as `bgutils/botguard.js`,
//! `bgutils/utils.js`, and `bgutils/webpo.js`, so the defaults
//! are the app-local asset URLs and no remote code loads at mint
//! time; a renderer-supplied remote URL is refused outright.
//! The mint page itself is served from the app-local origin
//! (`tauri://localhost`, `http://tauri.localhost` on
//! Windows/Android): the window loads the dist `index.html`
//! asset and `on_web_resource_request` swaps its body for a
//! blank page and drops the app CSP before any app code runs,
//! so the bgutils dynamic `import()` is same-origin instead of
//! a cross-origin module load from the opaque (`null`) origin
//! of a `data:` page. That removes the import half of the CORS
//! question by construction. The fetch half is answered by
//! routing the bridge's three mint requests through the shell
//! (`po_token_fetch` above): the vendored bgutils-js makes no
//! fetch of its own (its `getChallenge` takes an injected
//! `fetchFunction` the bridge never passes; the bridge fetches
//! att/get, the interpreter, and GenerateIT itself through the
//! global `fetch` the shim replaces), so no mint request needs
//! a CORS answer from YouTube/Google on the app-local page.
//! What the shim cannot govern is the evaluated interpreter's
//! own network surface (XHR, beacons, a fresh native fetch):
//! that code already ran with the webview's network, and the
//! shim only adds the bounded, allowlisted channel above.
//! Tauri exposes no session header rewrite, so the
//! Electron referer/CORS injection, permission handlers, and
//! spellchecker switch have no equivalent here, and whether
//! the data page's native fetches are answered with CORS
//! headers for the `null` origin is still a runtime question
//! CI cannot answer.
//! So a mint that fails at the import or challenge stage
//! (`po-token/library-missing`, `po-token/challenge-failed`),
//! on a network-shaped failure later in the run (a CORS
//! refusal at the GenerateIT fetch surfaces as
//! `po-token/mint-failed` with a fetch-shaped cause), or by
//! hanging past the host timeout is retried exactly once on
//! the old data page, whose `null` origin is the other
//! spelling a CORS answer might accept, and a double failure
//! says both origins were refused instead of reporting one
//! opaque error. Each attempt also leaves one sanitized
//! diagnostic line on stderr (origin, elapsed, coded cause;
//! never the token, a URL, or the proxy), so a packaged run
//! records which stage refused, and a success line records
//! that a live mint happened and from which origin. In dev the
//! app-local page is skipped: `on_web_resource_request` does
//! not run for the dev server, so `WebviewUrl::App` would load
//! the real app into the mint window; dev mints on the data
//! page only. Live minting in this webview is still unproven
//! until run in the packaged app.
//! `proxy_url` needs the `macos-proxy` Tauri feature to take
//! effect on macOS. The shell enables it by default (Cargo
//! feature of the same name): wry's macOS proxy calls
//! `nw_proxy_config_create_*` (macOS 14+) with no runtime
//! version guard of its own, so [`proxy_url_supported`] checks
//! the running macOS version before any window in the shell
//! applies a proxy, and a proxied mint on a pre-14 Mac (or a
//! build without the feature) is refused here instead of
//! silently attesting the direct IP. The bundle floor is not
//! raised to 14, so pre-14 Macs keep running without a webview
//! proxy. `incognito` is unsupported on
//! Android, and Tauri's mobile multi-window is a visible
//! scene/activity (iPad, Android 12L+ tablets), not a hidden
//! isolated mint window, so the renderer learns the
//! fallback up front from `po_token_status`
//! (`supported: false`, code `po-token/unsupported-platform`,
//! fallback `play-without-po-token`), mobile generate still
//! refuses with that coded error if called anyway, and
//! mint-from-attestation resolves `null`: the renderer's
//! fallback is to play without a PO token, never to mint in
//! the main window's user session, never a fabricated token,
//! and nothing attests the current or proxy IP silently.
//! Refused mobile generate/attestation attempts, and
//! mint-from-attestation probes (permanently `null` there),
//! are also negative-cached (shared, bounded backoff,
//! reported as `retryAfterMs` in the status, cleared by
//! discard), so a
//! renderer that ignores the status cannot re-ask a mint
//! that can never run on every video; the cache expires,
//! repeat calls never extend it, and the refusal itself
//! stays the same coded error with no network request.
//! The main session's user agent is not copied; BotGuard
//! sees the webview's own. Deleting the Tauri globals in the
//! initialization script is
//! best-effort hardening, not a proven boundary.

#![cfg_attr(any(target_os = "android", target_os = "ios"), allow(dead_code))]

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, SyncSender, TrySendError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use opentubex_core::attested_po_token::is_attested_po_token;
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
/// Longest attestation lifetime the host trusts from the bridge.
/// A bogus or hostile `validForSecs` must not keep one
/// attestation (and its window) alive effectively forever; a
/// day is far beyond a real integrity token, and expiring early
/// only costs one more BotGuard run.
const MAX_VALID_FOR_SECS: f64 = 86_400.0;
/// Longest video id accepted, matching `attestation_command`.
/// Real YouTube ids are 11 characters; anything longer, or
/// carrying characters no id has, is not a video id and must
/// not ride into the mint script or the bridge.
const MAX_VIDEO_ID_BYTES: usize = 64;
/// Cap on the serialized generate payload (context, attestation
/// data, yt config) crossing into the queue. The attestation
/// producer caps its result at 4 MiB (`attestation_command`);
/// a renderer handing over more is not carrying a watch
/// document, and the payload is cloned for the timer re-mint
/// and re-serialized into the mint script, so it is refused
/// before enqueueing instead of amplified.
const MAX_GENERATE_PAYLOAD_BYTES: usize = 4 * 1024 * 1024;
/// Longest token accepted from the result slot. A websafe PO
/// token is a few hundred characters; a slot carrying more is
/// not a token and must not cross IPC to the renderer.
const MAX_TOKEN_BYTES: usize = 16 * 1024;
/// Cap on one raw result-slot reply, enforced here before
/// parsing; the poll script's per-field caps keep a reply it
/// builds well under this, so this is the second line for a
/// reply that did not come from that script. The slot is
/// written by code running in the mint window (BotGuard's
/// interpreter included), so its size is not trusted: a
/// legitimate reply is a token under [`MAX_TOKEN_BYTES`] (six
/// bytes per character once JSON escaping is counted twice
/// over) plus a short message, and anything past this is
/// refused instead of transferred and parsed into memory on
/// every poll.
const MAX_RESULT_SLOT_BYTES: usize = 256 * 1024;
/// Longest slot error message the poll script forwards, in
/// UTF-16 units (the unit JS `length` and `slice` count). The
/// shell sanitizes a message down to [`MAX_ERROR_CHARS`]
/// anyway; this bound exists so the poll script truncates
/// before serializing instead of copying a slot-sized string,
/// and token plus message at their caps, six escaped bytes
/// per unit, stay under [`MAX_RESULT_SLOT_BYTES`].
const MAX_SLOT_MESSAGE_UNITS: usize = 16 * 1024;
/// Longest proxy URL accepted. A proxy URL is scheme, host,
/// port, and maybe credentials; anything longer is not one and
/// must not be parsed, stored, or compared as the attestation's
/// proxy identity.
const MAX_PROXY_URL_BYTES: usize = 2 * 1024;
/// Longest a command waits for the worker's reply. Every stage
/// a job can legitimately spend time in is bounded (bridge
/// load, the generation timeout, at most three attested
/// attempts over at most two mint pages, a bounded queue), and
/// even a full queue of worst-case generates answers well
/// inside this; the bound exists for a worker stuck in a
/// synchronous webview or filesystem call, which no poll
/// deadline can interrupt, so the caller fails instead of
/// waiting (and holding a blocking thread) forever. The job
/// itself is not cancelled: if the worker recovers, its result
/// is dropped with the reply channel.
const REPLY_TIMEOUT: Duration = Duration::from_secs(60 * 60);
/// How long a fresh minting window gets to load the bridge
/// initialization script before the mint script is evaluated.
/// Evaluating first would throw on the missing `__poBridge`
/// and leave the result pending until the generate timeout.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
const BRIDGE_READY_TIMEOUT: Duration = Duration::from_secs(10);

/// The route `po_token_fetch` must take: `None` while no attest
/// is in flight (the command refuses, and the shim falls back to
/// the webview fetch), `Some(proxy)` during one, carrying that
/// attest's proxy so the shell fetch attests the same IP the
/// webview would have. The proxy URL can carry a password; it
/// is never logged or returned.
type FetchRoute = Arc<Mutex<Option<Option<String>>>>;

/// Managed state: the queue sender (worker spawned on first use,
/// like the source's first-call `sharedInit`), whether a live
/// attestation exists, so mint-from-attestation can resolve
/// `null` at once instead of queueing behind a BotGuard run,
/// and the in-flight attest's fetch route.
pub struct PoTokenState {
    queue: Mutex<Option<SyncSender<Job>>>,
    attested: Arc<AtomicBool>,
    fetch_route: FetchRoute,
}

impl PoTokenState {
    pub fn new() -> Self {
        Self {
            queue: Mutex::new(None),
            attested: Arc::new(AtomicBool::new(false)),
            fetch_route: Arc::new(Mutex::new(None)),
        }
    }

    fn enqueue(&self, app: &tauri::AppHandle, job: Job) -> Result<(), String> {
        let mut queue = self
            .queue
            .lock()
            .map_err(|_| "PO token queue is unavailable".to_string())?;
        enqueue_recovering(&mut queue, job, || {
            // A fresh worker holds no attestation (its startup
            // clears any stale mint session), so the shared
            // flag must not keep claiming one a dead worker
            // left behind.
            self.attested.store(false, Ordering::Relaxed);
            let (sender, receiver) = std::sync::mpsc::sync_channel(QUEUE_CAPACITY);
            let app = app.clone();
            let attested = Arc::clone(&self.attested);
            let fetch_route = Arc::clone(&self.fetch_route);
            std::thread::spawn(move || worker(app, receiver, attested, fetch_route));
            sender
        })
    }
}

impl Default for PoTokenState {
    fn default() -> Self {
        Self::new()
    }
}

/// Enqueues `job`, spawning the worker on first use. A
/// disconnected queue means the worker thread died outside its
/// per-job panic guard (its startup clear, or the discard in
/// panic recovery); that must not fail every later command for
/// the life of the process, so spawn one replacement worker
/// and retry the same job on it exactly once. A full queue is
/// backpressure, not death, and never respawns.
fn enqueue_recovering(
    queue: &mut Option<SyncSender<Job>>,
    job: Job,
    mut spawn: impl FnMut() -> SyncSender<Job>,
) -> Result<(), String> {
    if queue.is_none() {
        *queue = Some(spawn());
    }
    let job = match queue.as_ref().expect("just spawned").try_send(job) {
        Ok(()) => return Ok(()),
        Err(TrySendError::Full(_)) => return Err("PO token queue is full".to_string()),
        Err(TrySendError::Disconnected(job)) => job,
    };
    *queue = Some(spawn());
    queue
        .as_ref()
        .expect("just spawned")
        .try_send(job)
        .map_err(|error| match error {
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
    // Mobile refuses generate before enqueueing (no isolated
    // mint session), so the variant is desktop-constructed only.
    #[cfg_attr(any(target_os = "android", target_os = "ios"), allow(dead_code))]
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
/// renderer runs as code in the isolated window. No `Debug`:
/// the context and attestation data carry session identifiers
/// that must not reach a log or panic message.
#[derive(Clone)]
#[cfg_attr(any(target_os = "android", target_os = "ios"), allow(dead_code))]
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
/// label, so a window closed elsewhere reads as not open. No
/// `Debug`: the proxy URL can carry a password.
#[derive(Clone, PartialEq, Eq)]
struct Attestation {
    proxy_url: Option<String>,
    started_at_ms: i64,
    expires_at_ms: i64,
    /// Mints served from this attestation, capped by
    /// `policy::MAX_MINTS_PER_ATTESTATION` in `mint_plan`.
    mint_count: u32,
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
    ) || attestation.mint_count >= policy::MAX_MINTS_PER_ATTESTATION
        // A mint may take the whole generation timeout, so one
        // started inside the refresh margin could finish against
        // an expired attestation; discard and re-attest instead,
        // as the core state machine's `take_mint_slot` decides.
        || attestation.expires_at_ms.saturating_sub(now_ms) <= policy::REFRESH_MARGIN_MS
    {
        MintPlan::DiscardAndResolveNull
    } else {
        MintPlan::Mint
    }
}

/// What one generate does with the live attestation's answer,
/// decided purely. `live_attested` is whether minting from the
/// held attestation produced a token, and whether that token
/// is attested. A fresh attest is final either way: the
/// bridge's `mintPoToken` already retries a pending token up
/// to three BotGuard runs under one deadline, so re-attesting
/// its result here would multiply those runs. Only a pending
/// token from the live attestation, which no BotGuard run
/// produced yet, earns the one fresh attest, keeping the
/// pending token if that attest fails.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum GeneratePlan {
    /// Attested token in hand; no BotGuard run.
    Live,
    /// Nothing usable held; attest once.
    Attest,
    /// Pending token held; attest once, keep it on failure.
    AttestKeepingPending,
}

fn generate_plan(live_attested: Option<bool>) -> GeneratePlan {
    match live_attested {
        Some(true) => GeneratePlan::Live,
        Some(false) => GeneratePlan::AttestKeepingPending,
        None => GeneratePlan::Attest,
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
    // Lazy `then`: `then_some` would evaluate the shift even
    // past the cap, where a large failure count overflows it.
    (failures < REMINT_MAX_FAILURES).then(|| Remint {
        due_at_ms: now_ms + 30_000 * (1_i64 << failures),
        failures: failures + 1,
    })
}

/// What survives the expiry discard: only a backoff retry that
/// already failed once, with the arguments it retries from. A
/// first firing missed past expiry, and a retry whose arguments
/// are gone, die with the attestation instead of re-minting
/// from stale arguments.
fn preserved_retry(
    remint: Option<Remint>,
    last_args: Option<GenerateArgs>,
) -> (Option<Remint>, Option<GenerateArgs>) {
    match (remint, last_args) {
        (Some(remint), Some(args)) if remint.failures > 0 => (Some(remint), Some(args)),
        _ => (None, None),
    }
}

/// Longest the worker sleeps in one `recv_timeout` while an
/// attestation or re-mint is armed. The delay is computed once
/// from the wall clock but the wait itself runs on a monotonic
/// clock, so a wall-clock jump forward, a long suspend, or a
/// rollback before arming would otherwise stretch one sleep
/// far past expiry (or the re-mint due moment), keeping the
/// expired attestation, its window, and its session directory
/// alive until the next job. Capping the sleep makes the
/// worker re-read the wall clock at least this often and act
/// within one cap of the real due moment; a wake that finds
/// nothing due is `WakeAction::Wait` and sleeps again.
const MAX_WAKE_DELAY_MS: i64 = 60_000;

/// Delay until the worker must wake on its own: whichever comes
/// first, the timer re-mint or releasing an expired attestation
/// even if no other video needs a token (the source's expiry
/// timer), capped at [`MAX_WAKE_DELAY_MS`]. `None` waits for
/// the next job instead.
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
    .map(|delay| delay.min(MAX_WAKE_DELAY_MS))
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

pub(crate) fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis() as i64)
        .unwrap_or(0)
}

/// Only the initial blank/data page may load; BotGuard needs
/// fetches, not navigation, and nothing in that window may wander
/// to a real site with the session. The data page must be the
/// exact core page (in either its written or URL-canonical
/// form), not any `data:text/html` document a script in the
/// window tries to navigate to.
#[cfg(any(test, not(any(target_os = "android", target_os = "ios"))))]
fn navigation_allowed(url: &str) -> bool {
    url == "about:blank"
        || url == policy::VIEW_DATA_URL
        || tauri::Url::parse(policy::VIEW_DATA_URL).is_ok_and(|parsed| parsed.as_str() == url)
        || MINT_PAGE_URLS.contains(&url)
}

/// The exact app-local URLs the mint window may load: the dist
/// `index.html` asset in both origin spellings. Its body is
/// swapped for [`MINT_PAGE_HTML`] by the resource handler, so
/// this is a blank page at the app origin, never the app UI;
/// any other app path (including `/` and the bgutils assets,
/// which are fetched, not navigated to) stays denied.
#[cfg(any(test, not(any(target_os = "android", target_os = "ios"))))]
const MINT_PAGE_URLS: [&str; 2] = [
    "tauri://localhost/index.html",
    "http://tauri.localhost/index.html",
];

/// Blank mint page served at the app-local origin in place of
/// the dist `index.html` body. No script of its own: the
/// bridge arrives by initialization script and mint scripts by
/// `eval`, exactly as on the data page.
#[cfg(any(test, not(any(target_os = "android", target_os = "ios"))))]
const MINT_PAGE_HTML: &str =
    "<!DOCTYPE html><html lang=\"en\"><head><title></title></head><body></body></html>";

/// Whether a `tauri`-protocol resource request is the mint
/// page load whose body and CSP the handler replaces. Only
/// the exact asset path qualifies; bgutils module loads and
/// every other asset pass through untouched.
#[cfg(any(test, not(any(target_os = "android", target_os = "ios"))))]
fn is_mint_page_request(path: &str) -> bool {
    path == "/index.html"
}

/// Which page a mint attempt runs on, in attempt order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg(any(test, not(any(target_os = "android", target_os = "ios"))))]
enum MintPage {
    /// Blank page at the app-local origin: same-origin bgutils
    /// import, app-origin fetches.
    AppLocal,
    /// The core `data:` page: opaque (`null`) origin, the
    /// Electron-parity spelling.
    Data,
}

#[cfg(any(test, not(any(target_os = "android", target_os = "ios"))))]
impl MintPage {
    fn origin(self) -> &'static str {
        match self {
            MintPage::AppLocal => "the app-local origin",
            MintPage::Data => "the data-page (null) origin",
        }
    }
}

/// Pages one attest tries, in order. Production tries the
/// app-local page first and the data page once as the CORS
/// fallback; dev tries the data page only, because the
/// resource handler does not run for the dev server and the
/// app-local URL would load the real app UI into the mint
/// window.
#[cfg(any(test, not(any(target_os = "android", target_os = "ios"))))]
fn mint_page_attempts(dev: bool) -> &'static [MintPage] {
    if dev {
        &[MintPage::Data]
    } else {
        &[MintPage::AppLocal, MintPage::Data]
    }
}

/// Whether a bridge error message reads like the webview
/// refusing or failing a network request, the shape a CORS
/// refusal takes in each engine (Chromium `Failed to fetch`,
/// WebKit `Load failed`, Gecko `NetworkError ...`), a dynamic
/// import the engine would not load, or a bridge request that
/// timed out (a hung CORS preflight reads the same). The
/// bridge appends the cause's message, so this is the only
/// signal distinguishing a network refusal at the GenerateIT
/// stage, which the bridge codes `po-token/mint-failed`, from
/// a deterministic mint failure under the same code.
#[cfg(any(test, not(any(target_os = "android", target_os = "ios"))))]
fn network_shaped(message: &str) -> bool {
    let message = message.to_ascii_lowercase();
    [
        "failed to fetch",
        "load failed",
        "networkerror",
        "dynamically imported module",
        "importing a module script failed",
        "timed out",
    ]
    .iter()
    .any(|shape| message.contains(shape))
}

/// Whether a failed mint is worth the one fallback attempt on
/// the other origin: it died loading bgutils, fetching the
/// BotGuard challenge, or on a network-shaped failure later
/// in the run (the GenerateIT fetch is a different host from
/// att/get, so its CORS answer can differ by origin spelling
/// even after the challenge stage passed), or the whole run
/// hung past the host timeout (an import that never resolves
/// on one origin). Deterministic failures (no integrity
/// token, a rejected mint) would fail the same way on either
/// origin and are not retried, so the fallback never doubles
/// a BotGuard run the network already answered.
#[cfg(any(test, not(any(target_os = "android", target_os = "ios"))))]
fn origin_fallback_worthwhile(message: &str) -> bool {
    message.starts_with("po-token/library-missing:")
        || message.starts_with("po-token/challenge-failed:")
        || (message.starts_with("po-token/mint-failed:") && network_shaped(message))
        || message.starts_with("PO token generation timed out")
}

/// Longest bridge error kept for the caller and the log; the
/// coded prefix and cause shape survive well inside this.
const MAX_ERROR_CHARS: usize = 300;

/// A bridge error made safe to return and to log: the bridge
/// appends the cause's message, and a dynamic-import or fetch
/// failure there can carry the module or interpreter URL
/// (which can ride session parameters), so URL-shaped words
/// are dropped, as is any word long enough to be a token or
/// session value rather than error prose (the slot is written
/// by code in the mint window, so a bare token there must not
/// reach the caller or the log either), whitespace collapses
/// to single spaces and a word carrying a non-whitespace
/// control character is redacted whole (no forged log lines
/// or terminal escapes), and the result is capped. URL-shaped
/// includes the spellings without a scheme (protocol-relative,
/// a bare host carrying a query or a fragment, or a dotted host
/// carrying a path, whose segments can be session values even
/// with no query to mark them), and an assignment-shaped
/// word (`name=value`, or `name:value` with the colon not
/// merely trailing prose punctuation) is redacted at any
/// length, since a short session value rides one as easily as
/// a long token rides a bare word; so are userinfo (`@`), a
/// `host:port` endpoint, path-shaped words (a leading `/`
/// or any `\`), which can carry a proxy credential, the proxy
/// endpoint, or a local path, and a token-shaped word (32+
/// websafe characters carrying a digit, punctuation at the
/// edges aside): a PO token under the length cap is still a
/// token, while long prose identifiers carry no digit and
/// survive. The token is never in an error
/// to begin with; this keeps it that way for everything else.
fn sanitize_mint_error(message: &str) -> String {
    fn token_shaped(word: &str) -> bool {
        let core = word
            .trim_matches(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '=')));
        core.len() >= 32
            && core.bytes().any(|b| b.is_ascii_digit())
            && core
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'='))
    }
    let mut sanitized = String::new();
    for word in message.split_whitespace() {
        if !sanitized.is_empty() {
            sanitized.push(' ');
        }
        sanitized.push_str(
            if word.contains("://")
                || word.starts_with("//")
                || word.contains('?')
                || word.contains('#')
                || word
                    .split_once('/')
                    .is_some_and(|(host, _)| host.contains('.'))
            {
                "<url>"
            } else if word.len() > 64
                || token_shaped(word)
                || word.contains('=')
                || word.contains('@')
                || word.contains('\\')
                || word.starts_with('/')
                || word.chars().any(char::is_control)
                || word.trim_end_matches(':').contains(':')
            {
                "<redacted>"
            } else {
                word
            },
        );
    }
    if sanitized.chars().count() > MAX_ERROR_CHARS {
        sanitized = sanitized.chars().take(MAX_ERROR_CHARS).collect();
        sanitized.push_str("...");
    }
    sanitized
}

/// Whether a result-slot `code` is a bridge code worth
/// forwarding; anything else the webview put there (a URL, a
/// forged log line) is dropped rather than echoed. The length
/// is capped too: the longest real code is 22 characters past
/// the prefix, and an uncapped one would ride into the caller
/// error at whatever length the slot carried.
fn valid_bridge_code(code: &str) -> bool {
    code.strip_prefix("po-token/").is_some_and(|rest| {
        !rest.is_empty()
            && rest.len() <= 64
            && rest
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b == b'-' || b.is_ascii_digit())
    })
}

/// The error when both origins were refused: names both
/// failures and the likely cause, so the caller can tell a
/// CORS wall from a broken mint. Both messages passed
/// `sanitize_mint_error` on their way out of the result slot,
/// so neither can carry a URL or token and both ride along.
#[cfg(any(test, not(any(target_os = "android", target_os = "ios"))))]
fn both_origins_refused(first: &str, second: &str) -> String {
    format!(
        "PO token minting was refused from both {} ({first}) and {} ({second}); the bridge's import/fetch is likely being rejected by CORS, and Tauri offers no session header rewrite to answer it",
        MintPage::AppLocal.origin(),
        MintPage::Data.origin(),
    )
}

/// Whether wry's macOS proxy path may run: the `macos-proxy`
/// feature compiled in and macOS 14 or newer running, because
/// that path calls `nw_proxy_config_create_*` (macOS 14+) with
/// no version guard of its own. An unknown version fails
/// closed.
#[cfg(any(test, target_os = "macos"))]
fn macos_proxy_supported_for(feature_enabled: bool, macos_major: Option<u32>) -> bool {
    feature_enabled && macos_major.is_some_and(|major| major >= 14)
}

/// The major version out of a `kern.osproductversion` answer
/// (`14.4.1`, `10.15.7`); anything else is unknown.
#[cfg(any(test, target_os = "macos"))]
fn parse_macos_major(version: &str) -> Option<u32> {
    version.trim().split('.').next()?.parse().ok()
}

/// Whether any shell window may apply `proxy_url` on this
/// machine. Every platform but macOS always may; macOS only
/// through [`macos_proxy_supported_for`], checked once per
/// process. All `proxy_url` call sites (the mint window here,
/// the app windows in `lib.rs`, the Rumble challenge window)
/// go through this, so enabling the feature by default cannot
/// reach the macOS 14 symbols on an older Mac.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(crate) fn proxy_url_supported() -> bool {
    #[cfg(not(target_os = "macos"))]
    {
        true
    }
    #[cfg(target_os = "macos")]
    {
        use std::sync::OnceLock;
        static SUPPORTED: OnceLock<bool> = OnceLock::new();
        *SUPPORTED.get_or_init(|| {
            let major = std::process::Command::new("/usr/sbin/sysctl")
                .args(["-n", "kern.osproductversion"])
                .output()
                .ok()
                .filter(|output| output.status.success())
                .and_then(|output| String::from_utf8(output.stdout).ok())
                .and_then(|version| parse_macos_major(&version));
            macos_proxy_supported_for(cfg!(feature = "macos-proxy"), major)
        })
    }
}

/// Why a proxied mint is refused on this platform, if it is.
/// macOS where [`proxy_url_supported`] is false would mint
/// over the direct route while claiming the proxy's IP, so it
/// refuses; every other platform applies `proxy_url` (or, on
/// mobile, refuses minting outright before this matters).
#[cfg(any(test, not(any(target_os = "android", target_os = "ios"))))]
fn proxy_refusal_for(proxy_unsupported: bool, has_proxy: bool) -> Option<&'static str> {
    (proxy_unsupported && has_proxy).then_some(
        "po-token/proxy-unsupported: a proxied PO token mint needs macOS 14+ with the shell's macos-proxy feature on macOS; refusing to attest the direct IP",
    )
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn proxy_refusal(has_proxy: bool) -> Option<&'static str> {
    proxy_refusal_for(!proxy_url_supported(), has_proxy)
}

/// Why mobile minting is refused, per platform. The renderer
/// fallback this names is playing without a PO token
/// (mint-from-attestation already resolves `null`); minting
/// in the main window would run BotGuard in the user's
/// session, which is the one thing this module exists to
/// avoid, so it is never offered as the fallback. Android
/// WebView has no incognito mode at all (Tauri documents
/// `incognito` as unsupported there), even where Android 12L+
/// multi-window exists; iOS has an incognito data store, but
/// its multi-window is a visible iPad scene and on iPhone a
/// new scene replaces the app UI, so there is no hidden
/// isolated mint window to put it in. Neither platform gets
/// an isolated session and neither attests anything.
pub(crate) fn mobile_mint_refusal_for(os: &str) -> &'static str {
    match os {
        "android" => {
            "po-token/unsupported-platform: Android WebView has no incognito mode, so no isolated mint session exists; play without a PO token"
        }
        "ios" => {
            "po-token/unsupported-platform: Tauri iOS multi-window is a visible scene, not a hidden isolated mint window, so no isolated mint session exists; play without a PO token"
        }
        _ => {
            "po-token/unsupported-platform: no isolated mint window on this platform; play without a PO token"
        }
    }
}

/// Structured mint availability for the renderer, so mobile
/// branches on fields instead of parsing the generate error
/// string or mistaking mint-from-attestation's `null` for
/// "no attestation yet, retry generate". Mobile reports
/// `supported: false` with the coded reason and the one
/// honest fallback, `play-without-po-token`: no token is
/// fabricated, no BotGuard run happens in the main window's
/// user session, and nothing attests the current IP (or a
/// proxy's) silently, plus `retryAfterMs`: how long the
/// negative cache below still suppresses repeat refusals
/// (0 before the first refused generate/attestation or
/// mint-from-attestation probe, and asking for status
/// never arms or extends it). Desktop
/// reports `supported: true` with no code, no fallback, and
/// no retry delay; a desktop mint can still fail per
/// attempt, which generate reports as before.
fn po_token_status_for(os: &str, retry_after_ms: i64) -> Value {
    if matches!(os, "android" | "ios") {
        serde_json::json!({
            "supported": false,
            "platform": os,
            "code": "po-token/unsupported-platform",
            "fallback": "play-without-po-token",
            "retryAfterMs": retry_after_ms.clamp(0, MOBILE_REFUSAL_BACKOFF_MAX_MS),
            "message": mobile_mint_refusal_for(os),
        })
    } else {
        serde_json::json!({
            "supported": true,
            "platform": os,
            "code": null,
            "fallback": null,
            "retryAfterMs": null,
            "message": "isolated PO token mint session is available",
        })
    }
}

#[cfg(any(target_os = "android", target_os = "ios"))]
fn mobile_mint_refusal() -> &'static str {
    mobile_mint_refusal_for(if cfg!(target_os = "android") {
        "android"
    } else {
        "ios"
    })
}

/// First negative-cache window after a refused mobile mint
/// attempt. The platform cannot gain an isolated mint window
/// at runtime, so this is not a retry hint for a transient
/// failure: it bounds how often a renderer that ignores
/// `po_token_status` can re-ask generate/attestation (once
/// per video, say) before the shell re-evaluates, and it
/// tells that renderer through `retryAfterMs` when asking
/// again is even meaningful.
const MOBILE_REFUSAL_BACKOFF_BASE_MS: i64 = 60_000;
/// Longest negative-cache window. The cache always expires:
/// a refusal is never latched for the life of the process,
/// and repeat calls inside a window neither extend it nor
/// count toward the next one, so a call loop cannot push
/// the expiry out forever.
const MOBILE_REFUSAL_BACKOFF_MAX_MS: i64 = 60 * 60_000;

/// Pure negative cache for mobile mint refusals, shared by
/// generate and mint-from-attestation here and
/// `attestation_produce` (one cache, so alternating the
/// commands cannot dodge the backoff).
/// It changes no outcome: every mobile attempt still gets
/// the same coded refusal, with no network request, no
/// BotGuard run, and no token. It only records that the
/// refusal happened, for how long repeats are suppressed,
/// and when the next attempt is re-evaluated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct MobileRefusalCache {
    refusals: u32,
    blocked_until_ms: i64,
}

#[cfg_attr(not(any(target_os = "android", target_os = "ios")), allow(dead_code))]
impl MobileRefusalCache {
    const fn new() -> Self {
        Self {
            refusals: 0,
            blocked_until_ms: 0,
        }
    }

    /// Milliseconds until the next attempt is re-evaluated;
    /// 0 when no window is running. A remainder past the
    /// maximum window cannot come from a recorded refusal
    /// (no window is longer), only from the clock moving
    /// backwards after one: that window counts as expired,
    /// so a rolled-back clock cannot report or enforce a
    /// suppression longer than one maximum window while it
    /// catches back up to the recorded expiry.
    fn retry_after_ms(&self, now_ms: i64) -> i64 {
        let remaining = self.blocked_until_ms.saturating_sub(now_ms);
        if remaining > MOBILE_REFUSAL_BACKOFF_MAX_MS {
            0
        } else {
            remaining.max(0)
        }
    }

    /// Records one refused attempt and returns the running
    /// window. Inside a window the call is suppressed: the
    /// window is returned unchanged, never extended, and the
    /// attempt does not count toward escalation. After a
    /// window expires (including by the clock moving
    /// backwards past it, see [`Self::retry_after_ms`]) the
    /// next refusal doubles it (60s, 120s, ...), capped at
    /// [`MOBILE_REFUSAL_BACKOFF_MAX_MS`], and re-arms from
    /// the current time instead of the stale expiry.
    fn record(&mut self, now_ms: i64) -> i64 {
        let remaining = self.retry_after_ms(now_ms);
        if remaining > 0 {
            return remaining;
        }
        self.refusals = self.refusals.saturating_add(1);
        let shift = (self.refusals - 1).min(6);
        let backoff_ms =
            (MOBILE_REFUSAL_BACKOFF_BASE_MS << shift).min(MOBILE_REFUSAL_BACKOFF_MAX_MS);
        self.blocked_until_ms = now_ms.saturating_add(backoff_ms);
        backoff_ms
    }

    fn reset(&mut self) {
        *self = Self::new();
    }
}

static MOBILE_REFUSAL_CACHE: Mutex<MobileRefusalCache> = Mutex::new(MobileRefusalCache::new());

/// Records a refused mobile generate/attestation attempt in
/// the shared negative cache. A poisoned lock still refuses
/// (the caller returns the coded error regardless) and
/// reports the base window instead of panicking.
#[cfg_attr(not(any(target_os = "android", target_os = "ios")), allow(dead_code))]
pub(crate) fn record_mobile_refusal(now_ms: i64) -> i64 {
    MOBILE_REFUSAL_CACHE
        .lock()
        .map(|mut cache| cache.record(now_ms))
        .unwrap_or(MOBILE_REFUSAL_BACKOFF_BASE_MS)
}

/// Mobile mint-from-attestation outcome: `null`, always,
/// because no attestation can ever exist there. Recorded
/// in the shared negative cache like a refused generate:
/// the probe is the renderer's per-video first ask, and
/// without recording it a renderer that never calls
/// generate (or reads the status) re-probes every video
/// while `retryAfterMs` dishonestly stays 0. Recording
/// changes no outcome and spends no network request; it
/// only makes the status report the suppression window.
#[cfg_attr(not(any(target_os = "android", target_os = "ios")), allow(dead_code))]
fn mobile_mint_from_attestation(now_ms: i64) -> Option<String> {
    record_mobile_refusal(now_ms);
    None
}

/// Running negative-cache window for `po_token_status`;
/// reading it never arms or extends the cache.
fn mobile_refusal_retry_after_ms(now_ms: i64) -> i64 {
    MOBILE_REFUSAL_CACHE
        .lock()
        .map(|cache| cache.retry_after_ms(now_ms))
        .unwrap_or(0)
}

/// Clears the negative cache. Discard is the renderer's
/// explicit reset (proxy/IP change), so the next attempt
/// after one is re-evaluated at once instead of suppressed
/// by a refusal recorded under the old route.
#[cfg_attr(not(any(target_os = "android", target_os = "ios")), allow(dead_code))]
fn reset_mobile_refusal_cache() {
    if let Ok(mut cache) = MOBILE_REFUSAL_CACHE.lock() {
        cache.reset();
    }
}

/// Tauri's `proxy_url` accepts `http://` and `socks5://` only,
/// narrower than Electron's proxy rules; anything else is refused
/// here instead of silently minting over the wrong route, which
/// would attest the wrong IP. The URL is canonicalized so the
/// attestation's proxy comparison is not fooled by spelling
/// (`http://host:8080` vs `http://host:8080/`), a path, query,
/// or fragment is refused instead of silently ignored, and no
/// error echoes the URL: it can carry a proxy password.
fn validate_proxy(proxy_url: Option<String>) -> Result<Option<String>, String> {
    let Some(proxy_url) = proxy_url.filter(|url| !url.trim().is_empty()) else {
        return Ok(None);
    };
    if proxy_url.len() > MAX_PROXY_URL_BYTES {
        return Err("invalid PO token proxy URL".to_string());
    }
    let parsed = tauri::Url::parse(proxy_url.trim())
        .map_err(|_| "invalid PO token proxy URL".to_string())?;
    if !matches!(parsed.scheme(), "http" | "socks5") {
        return Err("PO token proxy must be http:// or socks5://".to_string());
    }
    if parsed.host_str().is_none()
        || parsed.query().is_some()
        || parsed.fragment().is_some()
        || !matches!(parsed.path(), "" | "/")
    {
        return Err("PO token proxy URL must be scheme://host[:port]".to_string());
    }
    Ok(Some(parsed.to_string()))
}

/// The video id shape both mint commands accept: the
/// `attestation_command` rule, so an id the producer would
/// refuse cannot enter through generate either. Errors never
/// echo the input.
fn validate_video_id(video_id: &str) -> Result<(), String> {
    if video_id.trim().is_empty() {
        return Err("videoId must be a non-empty string".to_string());
    }
    if video_id.len() > MAX_VIDEO_ID_BYTES
        || !video_id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
    {
        return Err("videoId is not a valid video id".to_string());
    }
    Ok(())
}

fn require_object(value: &Value, name: &str) -> Result<(), String> {
    if value.is_object() {
        Ok(())
    } else {
        Err(format!("{name} must be an object"))
    }
}

/// Whether a parsed interpreter host is one the interpreter is
/// served from (`www.youtube.com` in every captured challenge),
/// matched exactly, never by domain suffix: a suffix match on
/// `google.com` also admits its user-content subdomains
/// (`drive.google.com`, `docs.google.com`, `sites.google.com`),
/// which serve files someone else uploaded, and the youtube and
/// gstatic wildcards are likewise wider than any captured
/// challenge. That is the same uploaded-code class
/// `googleusercontent.com` and `googleapis.com` are absent for:
/// its storage hosts (`storage.googleapis.com`, a bucket's own
/// `<bucket>.storage.googleapis.com`, `firebasestorage.googleapis.com`,
/// the `www.googleapis.com` download endpoint) serve raw
/// user-uploaded files with no redirect, so a renderer-chosen
/// challenge naming one would run arbitrary uploaded code in
/// the mint window. The URL parser has already lowercased and
/// punycoded the host, so case and Unicode spellings cannot
/// slip past the exact match, and lookalikes (`evilyoutube.com`,
/// `youtube.com.evil.invalid`) fail it outright. Widening this
/// list is a deliberate shell change backed by a captured
/// challenge naming the new host, never a renderer choice. The
/// GenerateIT API host (`jnn-pa.googleapis.com`) is unaffected:
/// the bridge builds that URL itself, it never arrives as an
/// interpreter URL.
const INTERPRETER_HOSTS: [&str; 11] = [
    "youtube.com",
    "www.youtube.com",
    "m.youtube.com",
    "music.youtube.com",
    "youtube-nocookie.com",
    "www.youtube-nocookie.com",
    "google.com",
    "www.google.com",
    "gstatic.com",
    "www.gstatic.com",
    "ssl.gstatic.com",
];

fn interpreter_host(host: &str) -> bool {
    INTERPRETER_HOSTS.contains(&host)
}

/// The challenge the bridge will run, judged before enqueueing.
/// The renderer can hand over attestation data straight from a
/// watch document, bypassing the net crate producer's checks
/// (`opentubex_net::attestation`), so the same shape is required
/// here: `R.bgChallenge` an object; with an interpreter URL,
/// `program`/`globalName` present and the URL HTTPS (a
/// protocol-relative one is pinned by the bridge) on a
/// YouTube/Google host, with no userinfo, non-default port,
/// whitespace, control byte, or backslash, because the bridge
/// fetches it and evaluates the answer in the mint window: the
/// renderer handing over attestation data straight from a watch
/// document must no more choose that code than it chooses the
/// bgutils modules (`validate_bgutils_urls`), and a challenge
/// the shell itself fetched needs no such pin because its URL
/// arrived over TLS from YouTube, not over IPC. Without an
/// interpreter URL, the bridge's `/att/get` fallback
/// needs the `T` eacrToken and a `context.client` object whose
/// `clientVersion` it sends as a header. The bridge's own caps
/// apply here too (program within the whole-attestation budget,
/// `globalName` a short visible name, a parseable interpreter
/// URL): a challenge the bridge would refuse deterministically
/// must fail before enqueueing, not after opening the mint
/// window and again on the fallback origin. Errors name the
/// field, never its value: the URL can carry session parameters.
fn validate_challenge(initial: &Value, context: &Value) -> Result<(), String> {
    let challenge = &initial["R"]["bgChallenge"];
    if !challenge.is_object() {
        return Err("initialAttestationData.R.bgChallenge must be an object".to_string());
    }
    let wrapped =
        &challenge["interpreterUrl"]["privateDoNotAccessOrElseTrustedResourceUrlWrappedValue"];
    let interpreter_url = match wrapped {
        Value::Null => None,
        Value::String(url) if url.is_empty() => None,
        Value::String(url) => Some(url.as_str()),
        _ => return Err("bgChallenge interpreterUrl is not a string".to_string()),
    };
    let Some(url) = interpreter_url else {
        let has_token = initial
            .get("T")
            .and_then(Value::as_str)
            .is_some_and(|token| !token.is_empty() && token.len() <= 16 * 1024);
        if !has_token {
            return Err(
                "initialAttestationData.T is missing, so /att/get cannot be asked".to_string(),
            );
        }
        if !context.get("client").is_some_and(Value::is_object) {
            return Err("context.client must be an object".to_string());
        }
        // The bridge sends this as the X-Youtube-Client-Version
        // header and refuses a missing or line-broken one; judge
        // it here so that refusal does not cost a mint window.
        if !context["client"]["clientVersion"]
            .as_str()
            .is_some_and(|value| {
                !value.is_empty()
                    && value.len() <= 256
                    && value.bytes().all(|byte| (0x21..=0x7e).contains(&byte))
            })
        {
            return Err("context.client.clientVersion is missing".to_string());
        }
        return Ok(());
    };
    if !challenge["program"]
        .as_str()
        .is_some_and(|value| !value.is_empty() && value.len() <= 1024 * 1024)
    {
        return Err("bgChallenge program is missing".to_string());
    }
    if !challenge["globalName"].as_str().is_some_and(|value| {
        !value.is_empty()
            && value.len() <= 256
            && value.bytes().all(|byte| (0x21..=0x7e).contains(&byte))
    }) {
        return Err("bgChallenge globalName is missing".to_string());
    }
    let pinned;
    let url = match url.strip_prefix("//") {
        Some(rest) => {
            pinned = format!("https://{rest}");
            pinned.as_str()
        }
        None => url,
    };
    let authority = url
        .strip_prefix("https://")
        .map(|rest| rest.split(['/', '?', '#']).next().unwrap_or_default());
    // Parseable, as the bridge's `new URL` judges it: an
    // authority like `:443`, `host:99999`, or `[::1` passes the
    // shape check alone, then fails deterministically in the
    // bridge as challenge-failed and burns the fallback origin.
    let parsed = tauri::Url::parse(url).ok();
    let valid = url.len() <= 8 * 1024
        && authority.is_some_and(|host| !host.is_empty() && !host.contains('@'))
        && parsed.is_some_and(|parsed| {
            parsed.scheme() == "https"
                && parsed.host_str().is_some_and(interpreter_host)
                // A non-default port is a different service on
                // that host, never where YouTube serves the
                // interpreter; the parser already folds an
                // explicit `:443` away.
                && parsed.port().is_none()
                && parsed.username().is_empty()
                && parsed.password().is_none()
        })
        && url
            .bytes()
            .all(|byte| (0x21..=0x7e).contains(&byte) && byte != b'\\');
    if !valid {
        return Err("bgChallenge interpreterUrl is not a YouTube https URL".to_string());
    }
    Ok(())
}

/// Refusal prefix for a mint fetch the shell will not send at
/// all: the shim reads it and falls back to the webview's
/// native fetch, so it must only ever mark pre-send refusals,
/// never a request that may already have reached YouTube.
const FETCH_UNAVAILABLE: &str = "po-token/fetch-unavailable";

fn fetch_unavailable(reason: &str) -> String {
    format!("{FETCH_UNAVAILABLE}: {reason}")
}

/// One validated mint fetch: exactly a request shape the bridge
/// makes, nothing the mint window invents. No `Debug`: the
/// headers and body carry session identifiers and the
/// BotGuard response.
struct MintFetch {
    url: String,
    host: &'static str,
    method: &'static str,
    headers: Vec<(String, String)>,
    body: Option<String>,
    max_response_bytes: usize,
}

/// The headers the bridge's three mint requests carry, matched
/// lowercase as `Headers` normalizes them. Anything else (a
/// cookie, an authorization, a referer) is refused, so the
/// shell fetch can never be aimed with credentials attached.
const MINT_FETCH_HEADERS: [&str; 8] = [
    "accept",
    "user-agent",
    "content-type",
    "x-goog-api-key",
    "x-goog-visitor-id",
    "x-user-agent",
    "x-youtube-client-name",
    "x-youtube-client-version",
];

/// Judges one `po_token_fetch` call before anything is sent.
/// The vendored bgutils-js fetches nothing itself; the bridge's
/// `poRequest` makes exactly three requests, and only those
/// shapes pass: the `/att/get` POST (context plus eacrToken,
/// within the bridge's serialized caps) and the `GenerateIT`
/// POST on `www.youtube.com`, and the interpreter GET on a
/// pinned [`INTERPRETER_HOSTS`] host, the same pin
/// `validate_challenge` applies to the URL the renderer hands
/// over. Response caps mirror the bridge's `PO_MAX_*_BYTES`.
/// Errors name the refusal class only, never the URL, a header
/// value, or the body.
fn validate_mint_fetch(
    url: &str,
    method: &str,
    headers: &Value,
    body: Option<String>,
) -> Result<MintFetch, String> {
    let refuse = |reason: &str| -> Result<MintFetch, String> { Err(fetch_unavailable(reason)) };
    if url.len() > 8 * 1024
        || !url
            .bytes()
            .all(|byte| (0x21..=0x7e).contains(&byte) && byte != b'\\')
    {
        return refuse("mint fetch URL is not allowed");
    }
    let parsed = match tauri::Url::parse(url) {
        Ok(parsed) => parsed,
        Err(_) => return refuse("mint fetch URL is not allowed"),
    };
    let host = parsed.host_str().and_then(|host| {
        INTERPRETER_HOSTS
            .iter()
            .find(|pinned| **pinned == host)
            .copied()
    });
    let Some(host) = host else {
        return refuse("mint fetch host is not allowed");
    };
    if parsed.scheme() != "https"
        || parsed.port().is_some()
        || !parsed.username().is_empty()
        || parsed.password().is_some()
        || parsed.fragment().is_some()
    {
        return refuse("mint fetch URL is not allowed");
    }
    let (method, max_response_bytes, max_body_bytes) = match (method, host, parsed.path()) {
        ("POST", "www.youtube.com", "/youtubei/v1/att/get")
            if parsed.query() == Some("prettyPrint=false&alt=json") =>
        {
            ("POST", 1024 * 1024, 1024 * 1024)
        }
        ("POST", "www.youtube.com", "/api/jnn/v1/GenerateIT") if parsed.query().is_none() => {
            ("POST", 512 * 1024, 1024 * 1024)
        }
        ("GET", _, _) => ("GET", 4 * 1024 * 1024, 0),
        _ => return refuse("mint fetch request is not allowed"),
    };
    match &body {
        Some(body) if method == "POST" && body.len() <= max_body_bytes => {}
        None if method == "GET" => {}
        _ => return refuse("mint fetch body is not allowed"),
    }
    let Some(entries) = headers.as_array() else {
        return refuse("mint fetch headers are not allowed");
    };
    if entries.len() > MINT_FETCH_HEADERS.len() {
        return refuse("mint fetch headers are not allowed");
    }
    let mut validated: Vec<(String, String)> = Vec::with_capacity(entries.len());
    for entry in entries {
        let Some(pair) = entry.as_array() else {
            return refuse("mint fetch headers are not allowed");
        };
        let (Some(name), Some(value)) = (
            pair.first().and_then(Value::as_str),
            pair.get(1).and_then(Value::as_str),
        ) else {
            return refuse("mint fetch headers are not allowed");
        };
        if pair.len() != 2
            || !MINT_FETCH_HEADERS.contains(&name)
            || validated.iter().any(|(seen, _)| seen == name)
            || value.len() > 16 * 1024
            || !value.bytes().all(|byte| (0x20..=0x7e).contains(&byte))
        {
            return refuse("mint fetch headers are not allowed");
        }
        validated.push((name.to_string(), value.to_string()));
    }
    Ok(MintFetch {
        url: url.to_string(),
        host,
        method,
        headers: validated,
        body,
        max_response_bytes,
    })
}

/// Serialized length of `value` when it fits `cap`, judged by
/// serializing into a counting writer that refuses past the cap
/// instead of materializing the whole string to measure it:
/// the payload cap must bite before the copy it exists to
/// prevent, not after a renderer-sized `to_string()`.
fn serialized_len_capped(value: &Value, cap: usize) -> Option<usize> {
    struct CapWriter {
        written: usize,
        cap: usize,
    }
    impl std::io::Write for CapWriter {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            if buf.len() > self.cap - self.written {
                return Err(std::io::Error::from(std::io::ErrorKind::InvalidData));
            }
            self.written += buf.len();
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let mut writer = CapWriter { written: 0, cap };
    serde_json::to_writer(&mut writer, value).ok()?;
    Some(writer.written)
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
    validate_video_id(&video_id)?;
    require_object(&context, "context")?;
    require_object(&yt_config, "ytConfig")?;
    let mut remaining = MAX_GENERATE_PAYLOAD_BYTES;
    for value in [&context, &initial_attestation_data, &yt_config] {
        match serialized_len_capped(value, remaining) {
            Some(len) => remaining -= len,
            None => {
                return Err("PO token generate payload exceeds the size limit".to_string());
            }
        }
    }
    if !initial_attestation_data
        .get("R")
        .is_some_and(Value::is_object)
    {
        return Err("initialAttestationData.R must be an object".to_string());
    }
    validate_challenge(&initial_attestation_data, &context)?;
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

/// The bgutils-js build this shell pins: the version
/// `package.json` declares and `pnpm-lock.yaml` locks, vendored
/// scanned at `rust/bridge/vendor/bgutils-js-4.0.3/` and shipped
/// in the frontend dist as `bgutils/<key>.js`. Bumping it is a
/// deliberate shell change (scan, vendor, and this constant
/// together), never a renderer choice.
const BGUTILS_VERSION: &str = "4.0.3";
/// The three bgutils-js subpath modules, in bridge order.
const BGUTILS_KEYS: [&str; 3] = ["botguard", "utils", "webpo"];

/// The shell's own bgutils-js URL for one module: the vendored
/// bundle's app-local asset in the frontend dist, spelled with
/// this platform's app origin (`http://tauri.localhost` on
/// Windows/Android) so the import from the app-local mint page
/// is same-origin there too, not merely CORS-answered.
fn default_bgutils_url(key: &str) -> String {
    if cfg!(any(windows, target_os = "android")) {
        format!("http://tauri.localhost/bgutils/{key}.js")
    } else {
        format!("tauri://localhost/bgutils/{key}.js")
    }
}

/// The canonical app-local asset URLs for one module, vendored
/// as `bgutils/<key>.js` in the frontend dist:
/// `tauri://localhost` serves the embedded assets, and
/// `http://tauri.localhost` is its Windows/Android spelling.
/// (`asset://` is not one: the shell does not enable Tauri's
/// `protocol-asset` feature, so it would load nothing.)
fn local_bgutils_urls(key: &str) -> [String; 2] {
    [
        format!("tauri://localhost/bgutils/{key}.js"),
        format!("http://tauri.localhost/bgutils/{key}.js"),
    ]
}

/// The bgutils-js module URLs, settled before they reach the
/// bridge's dynamic `import()` in the isolated window. The
/// renderer does not pick code for that window: a missing or
/// `null` key takes the shell's vendored app-local asset, and a
/// supplied one is accepted only as exactly that asset (either
/// canonical spelling) for the same module, then stored in this
/// platform's spelling ([`default_bgutils_url`]): Tauri serves
/// the asset as `http://tauri.localhost` on Windows/Android and
/// `tauri://localhost` elsewhere, so forwarding the other
/// spelling (the renderer injection hardcodes `tauri://`)
/// would import from an origin this platform does not serve,
/// on both mint pages. Any remote URL, and
/// any other host, path, query, fragment, credential, or scheme
/// (`data:`, `blob:`, `file:`, plain `http://` elsewhere), is
/// refused, so a compromised renderer cannot run arbitrary,
/// swapped, or remote code in the minting session. Returns a
/// fresh object with exactly the three keys, so nothing extra
/// is forwarded.
fn validate_bgutils_urls(urls: &Value) -> Result<Value, String> {
    if !urls.is_object() && !urls.is_null() {
        return Err("bgutilsUrls must be an object".to_string());
    }
    // Extra keys are dropped below, but an object carrying
    // unbounded extras is not a module map; the generate
    // payload cap does not count this value, so bound it here.
    if urls.as_object().is_some_and(|object| object.len() > 16) {
        return Err("bgutilsUrls must be an object".to_string());
    }
    let mut validated = serde_json::Map::new();
    for key in BGUTILS_KEYS {
        let url = match urls.get(key) {
            None | Some(Value::Null) => default_bgutils_url(key),
            Some(value) => {
                let raw = value
                    .as_str()
                    .map(str::trim)
                    .filter(|url| !url.is_empty())
                    .ok_or_else(|| format!("bgutilsUrls.{key} must be a non-empty string"))?;
                // The pinned asset URL is about forty bytes; a
                // longer value is refused before the URL parser
                // spends time on it, since the generate payload
                // cap does not count this value.
                if raw.len() > 512 {
                    return Err(format!(
                        "bgutilsUrls.{key} must be the app-local bgutils-js \
                         {BGUTILS_VERSION} asset"
                    ));
                }
                // Errors never echo the URL: a refused one can
                // carry a password, and it must not ride back
                // to the renderer. Comparing the parsed,
                // canonical form keeps spelling tricks
                // (default ports, dot segments, case) from
                // smuggling a different URL past the pin.
                let parsed = tauri::Url::parse(raw)
                    .map_err(|_| format!("bgutilsUrls.{key} must be a valid URL"))?;
                let canonical = parsed.to_string();
                if !local_bgutils_urls(key).contains(&canonical) {
                    return Err(format!(
                        "bgutilsUrls.{key} must be the app-local bgutils-js \
                         {BGUTILS_VERSION} asset"
                    ));
                }
                default_bgutils_url(key)
            }
        };
        validated.insert(key.to_string(), Value::String(url));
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
#[cfg(any(test, not(any(target_os = "android", target_os = "ios"))))]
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

/// The mint window's `window.fetch`, replaced before the bridge
/// script deletes the Tauri globals: the `invoke` handle is
/// captured in this closure and never exposed, https requests
/// with a string body forward to `po_token_fetch`, and anything
/// the shell refuses before sending (`po-token/fetch-unavailable`,
/// or the ACL refusal the data page's non-local origin earns)
/// falls back to the native fetch, so the data page and dev
/// mint exactly as before. A failure after sending surfaces as
/// the `TypeError: Failed to fetch` a CORS refusal takes, never
/// a second send of the att/get or GenerateIT body. The answer
/// is rebuilt as a `Response` with the upstream status and the
/// capped body text; cookies are never sent and redirects never
/// followed, matching the bridge's `credentials: 'omit'` and
/// `redirect: 'error'` by construction. The bridge's abort
/// signal is not forwarded: its own timeout race settles the
/// call, and the shell request is bounded on its side.
#[cfg(any(test, not(any(target_os = "android", target_os = "ios"))))]
const MINT_FETCH_SHIM: &str = r#"(function(){var invoke=window.__TAURI_INTERNALS__&&window.__TAURI_INTERNALS__.invoke;if(!invoke)return;var nativeFetch=window.fetch.bind(window);window.fetch=async function(input,init){init=init||{};var url=typeof input==='string'?input:(input&&input.url);var method=String(init.method||(input&&input.method)||'GET').toUpperCase();if(typeof url!=='string'||!/^https:\/\//i.test(url))return nativeFetch(input,init);if(init.body!=null&&typeof init.body!=='string')return nativeFetch(input,init);if(typeof input!=='string'&&method!=='GET'&&method!=='HEAD'&&init.body==null)return nativeFetch(input,init);var headers=[];var given=init.headers||{};if(typeof Headers!=='undefined'&&given instanceof Headers){given.forEach(function(value,name){headers.push([name,value]);});}else if(Array.isArray(given)){headers=given;}else{Object.keys(given).forEach(function(name){headers.push([name,given[name]]);});}if(!headers.some(function(pair){return String(pair[0]).toLowerCase()==='user-agent';}))headers.push(['user-agent',navigator.userAgent]);var answer;try{answer=await invoke('po_token_fetch',{url:url,method:method,headers:headers,body:typeof init.body==='string'?init.body:null});}catch(error){var message=String((error&&error.message)||error);if(message.indexOf('po-token/fetch-unavailable')===0||message.indexOf('not allowed by ACL')>=0)return nativeFetch(input,init);throw new TypeError('Failed to fetch');}return new Response(answer.text?answer.text:null,{status:answer.status});};})();
"#;

/// The initialization script for the minting window: the bridge
/// plus the shell's own bgutils-js URLs injected as
/// `window.OpenTubeXHost.bgutilsUrls`, the bridge's documented
/// host fallback, frozen so page code cannot repoint it. The
/// generate payload carries the same validated URLs, so the
/// injection is the fallback, not a second source of truth.
/// The fetch shim runs before the bridge script deletes the
/// Tauri globals it captures its `invoke` handle from.
#[cfg(any(test, not(any(target_os = "android", target_os = "ios"))))]
fn bridge_script() -> String {
    let urls = serde_json::Value::Object(
        BGUTILS_KEYS
            .iter()
            .map(|key| (key.to_string(), default_bgutils_url(key).into()))
            .collect(),
    );
    format!(
        "window.OpenTubeXHost=Object.freeze({{bgutilsUrls:Object.freeze({urls})}});\n{}\n{}",
        MINT_FETCH_SHIM,
        expose_bridge(include_str!("../../bridge/player-bridge.js"))
    )
}

/// Script that starts a full BotGuard mint and stores the outcome
/// on `window.__poTokenResult` for the worker to poll. Arguments
/// cross as one re-serialized JSON value. Every result carries
/// the mint's generation `id`, so the poll can tell this mint's
/// outcome from a stale slot an earlier mint left behind, and
/// the call goes through `Promise.resolve().then(...)` so a
/// synchronous throw (a missing bridge, say) settles as an
/// error result instead of leaving the slot pending until the
/// generate timeout.
#[cfg(any(test, not(any(target_os = "android", target_os = "ios"))))]
fn generate_script(args: &GenerateArgs, id: u64) -> String {
    let payload = serde_json::json!({
        "bgutilsUrls": args.bgutils_urls,
        "videoId": args.video_id,
        "context": args.context,
        "initialAttestationData": args.initial_attestation_data,
        "ytConfig": args.yt_config,
    });
    format!(
        "window.__poTokenResult={{status:'pending',id:{id}}};\
         Promise.resolve()\
         .then(function(){{return window.__poBridge.mintPoToken({payload});}})\
         .then(function(token){{window.__poTokenResult=\
         {{status:'ok',id:{id},token:token,\
         validForSecs:window.__poBridge.poTokenValidForSecs()}};}})\
         .catch(function(error){{window.__poTokenResult=\
         {{status:'error',id:{id},code:(error&&error.code)||null,\
         message:String((error&&error.message)||error)}};}});"
    )
}

/// Script that mints from the live attestation, same result slot
/// and generation-id discipline.
fn mint_from_attestation_script(video_id: &str, id: u64) -> String {
    let video_id = serde_json::to_string(video_id).unwrap_or_else(|_| "\"\"".to_string());
    format!(
        "window.__poTokenResult={{status:'pending',id:{id}}};\
         Promise.resolve()\
         .then(function(){{return window.__poBridge.mintFromAttestation({video_id});}})\
         .then(function(token){{window.__poTokenResult=\
         {{status:'ok',id:{id},token:token}};}})\
         .catch(function(error){{window.__poTokenResult=\
         {{status:'error',id:{id},code:(error&&error.code)||null,\
         message:String((error&&error.message)||error)}};}});"
    )
}

/// One poll of the result slot.
#[derive(Clone, PartialEq)]
enum MintPoll {
    Pending,
    /// Token is `None` when the bridge had no attestation.
    Done {
        token: Option<String>,
        valid_for_secs: f64,
    },
    Failed(String),
}

/// The token itself is never printed, even in a test failure or
/// a panic message.
impl std::fmt::Debug for MintPoll {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            MintPoll::Pending => f.write_str("Pending"),
            MintPoll::Done {
                token,
                valid_for_secs,
            } => f
                .debug_struct("Done")
                .field("token", &token.as_ref().map(|_| "<redacted>"))
                .field("valid_for_secs", valid_for_secs)
                .finish(),
            MintPoll::Failed(message) => f.debug_tuple("Failed").field(message).finish(),
        }
    }
}

/// Whether a slot token has the websafe-base64 shape the
/// bridge's `isPoToken` requires (`[A-Za-z0-9_-]+` plus at
/// most two `=` padding). The slot is written by code in the
/// mint window, BotGuard's interpreter included, so the host
/// judges the shape itself instead of forwarding whatever
/// string is there into the renderer and segment requests.
fn valid_po_token(token: &str) -> bool {
    let body = token
        .strip_suffix("==")
        .or_else(|| token.strip_suffix('='))
        .unwrap_or(token);
    !body.is_empty()
        && body
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
}

/// Poll script for the result slot. The caps are judged in
/// the mint window, before the reply crosses to the shell and
/// before anything slot-sized is allocated there: checking
/// only in [`parse_mint_result`] would still transfer and
/// allocate a slot of any size on every 100ms poll for the
/// whole generation timeout, and stringifying the slot to
/// measure it would allocate that same string in the webview
/// first. So the script extracts only the fields
/// `parse_mint_result` reads, each read once: an overlong
/// token answers the fixed sentinel `oversized` (a legitimate
/// reply is `null` or an object, never that word), the
/// message and code are truncated to bounds the shell would
/// cut them to anyway, and only that small object is
/// serialized. Extra fields a hostile slot carries are never
/// copied. Truncation drops a trailing high surrogate it
/// split, so the reply stays parseable JSON instead of
/// reading as pending until the timeout. The shell-side byte
/// cap in `parse_mint_result` stays as the second line, since
/// JS length counts UTF-16 units, not bytes.
fn result_slot_script() -> String {
    format!(
        "(function(){{var r=window.__poTokenResult;\
         if(!r||typeof r!=='object')return 'null';\
         function cap(s,n){{s=s.slice(0,n);\
         var c=s.charCodeAt(s.length-1);\
         return c>=0xd800&&c<=0xdbff?s.slice(0,-1):s;}}\
         var t=typeof r.token==='string'?r.token:null;\
         if(t!==null&&t.length>{MAX_TOKEN_BYTES})return 'oversized';\
         return JSON.stringify({{\
         status:typeof r.status==='string'?cap(r.status,32):null,\
         id:typeof r.id==='number'?r.id:null,token:t,\
         validForSecs:typeof r.validForSecs==='number'?r.validForSecs:null,\
         code:typeof r.code==='string'?cap(r.code,128):null,\
         message:typeof r.message==='string'?\
         cap(r.message,{MAX_SLOT_MESSAGE_UNITS}):null}});}})()"
    )
}

/// Parses what `eval_with_callback` hands back for
/// [`result_slot_script`]: the result is
/// JSON-serialized once by the webview, so a string payload is
/// parsed again; a direct object is accepted as-is. A result
/// whose generation id is not `expected_id` is a stale slot
/// from another mint and reads as pending, never as this
/// mint's token. An empty token is no token, an oversized one
/// is a failure (never forwarded), a token without the
/// websafe shape [`valid_po_token`] requires is not a token
/// and fails the same way, an oversized raw reply fails
/// before it is parsed, and the lifetime is capped at
/// [`MAX_VALID_FOR_SECS`].
fn parse_mint_result(raw: &str, expected_id: u64) -> MintPoll {
    if raw.len() > MAX_RESULT_SLOT_BYTES || matches!(raw.trim(), "oversized" | "\"oversized\"") {
        return MintPoll::Failed("PO token minting returned an oversized result".to_string());
    }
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
    if value.get("id").and_then(Value::as_u64) != Some(expected_id) {
        return MintPoll::Pending;
    }
    match value.get("status").and_then(Value::as_str) {
        Some("ok")
            if value
                .get("token")
                .and_then(Value::as_str)
                .is_some_and(|token| token.len() > MAX_TOKEN_BYTES) =>
        {
            MintPoll::Failed("PO token minting returned an oversized token".to_string())
        }
        Some("ok")
            if value
                .get("token")
                .and_then(Value::as_str)
                .is_some_and(|token| !token.is_empty() && !valid_po_token(token)) =>
        {
            MintPoll::Failed("PO token minting returned a malformed token".to_string())
        }
        Some("ok") => MintPoll::Done {
            token: value
                .get("token")
                .and_then(Value::as_str)
                .filter(|token| !token.trim().is_empty())
                .map(str::to_string),
            valid_for_secs: value
                .get("validForSecs")
                .and_then(Value::as_f64)
                .filter(|secs| secs.is_finite() && *secs >= 0.0)
                .map(|secs| secs.min(MAX_VALID_FOR_SECS))
                .unwrap_or(0.0),
        },
        Some("error") => {
            let code = value
                .get("code")
                .and_then(Value::as_str)
                .filter(|code| valid_bridge_code(code));
            let message = sanitize_mint_error(
                value
                    .get("message")
                    .and_then(Value::as_str)
                    .unwrap_or("PO token minting failed"),
            );
            let message = if message.is_empty() {
                "PO token minting failed".to_string()
            } else {
                message
            };
            MintPoll::Failed(match code {
                Some(code) => format!("{code}: {message}"),
                None => message,
            })
        }
        _ => MintPoll::Pending,
    }
}

/// A clone of a job's reply channel, kept outside the job so a
/// panicking job can still be answered with an error instead of
/// leaving its caller waiting on a reply that never comes.
enum Reply {
    Generate(Sender<Result<String, String>>),
    Mint(Sender<Result<Option<String>, String>>),
    Discard(Sender<Result<(), String>>),
}

impl Reply {
    fn send_error(self, message: String) {
        match self {
            Reply::Generate(reply) => {
                let _ = reply.send(Err(message));
            }
            Reply::Mint(reply) => {
                let _ = reply.send(Err(message));
            }
            Reply::Discard(reply) => {
                let _ = reply.send(Err(message));
            }
        }
    }
}

fn job_reply(job: &Job) -> Reply {
    match job {
        Job::Generate { reply, .. } => Reply::Generate(reply.clone()),
        Job::MintFromAttestation { reply, .. } => Reply::Mint(reply.clone()),
        Job::Discard { reply } => Reply::Discard(reply.clone()),
    }
}

/// The queue owner. Runs jobs one at a time, wakes at attestation
/// expiry to release the window, and keeps the shared `attested`
/// flag in step with the attestation it holds.
fn worker(
    app: tauri::AppHandle,
    receiver: Receiver<Job>,
    attested: Arc<AtomicBool>,
    fetch_route: FetchRoute,
) {
    // A previous process may have died with the mint window's
    // data directory on disk (crash, kill); no attestation
    // exists yet in this process, so clear any stale session
    // before the first job instead of leaving it in the cache
    // until a mint happens to run.
    clear_and_close(&app);
    let mut host = Host {
        app,
        attested,
        fetch_route,
        first_time: true,
        attestation: None,
        last_args: None,
        remint: None,
        next_mint_id: 0,
    };
    loop {
        let job = match wake_delay_ms(host.attestation.as_ref(), host.remint.as_ref(), now_ms()) {
            Some(delay) => match receiver.recv_timeout(Duration::from_millis(delay as u64)) {
                Ok(job) => job,
                Err(RecvTimeoutError::Timeout) => {
                    // A panicking timer wake must not kill the
                    // queue: drop the attestation and keep serving.
                    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        match wake_action(host.attestation.as_ref(), host.remint.as_ref(), now_ms())
                        {
                            WakeAction::Remint => host.timer_remint(),
                            WakeAction::DiscardExpired => {
                                // A missed first firing dies with
                                // its attestation; a backoff retry
                                // survives the discard.
                                let (remint, last_args) =
                                    preserved_retry(host.remint.take(), host.last_args.take());
                                host.discard();
                                host.remint = remint;
                                host.last_args = last_args;
                            }
                            WakeAction::Wait => {}
                        }
                    }));
                    if outcome.is_err() {
                        host.clear_fetch_route();
                        host.discard();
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
        let reply = job_reply(&job);
        let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| match job {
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
                host.discard();
                let _ = reply.send(Ok(()));
            }
        }));
        if outcome.is_err() {
            // The host may be mid-mint; start from nothing and
            // answer honestly instead of hanging the caller and
            // every job queued behind it.
            host.clear_fetch_route();
            host.discard();
            reply.send_error("PO token worker recovered from an internal error".to_string());
        }
    }
}

struct Host {
    app: tauri::AppHandle,
    attested: Arc<AtomicBool>,
    /// Shared with `po_token_fetch`; armed only while `attest`
    /// runs, so the mint window's shell fetch exists exactly as
    /// long as the BotGuard run it serves.
    fetch_route: FetchRoute,
    first_time: bool,
    attestation: Option<Attestation>,
    /// Arguments of the last successful generate, kept only so
    /// the timer can re-attest; cleared with the timer.
    last_args: Option<GenerateArgs>,
    remint: Option<Remint>,
    /// Generation id of the last mint script evaluated; the poll
    /// only accepts a result carrying the id it issued.
    next_mint_id: u64,
}

impl Host {
    /// `generatePoToken`: reuses the live attestation when it
    /// can and runs BotGuard when it cannot, at most one
    /// attest per call (see [`generate_plan`]).
    fn generate(&mut self, args: &GenerateArgs) -> Result<String, String> {
        self.first_time = false;
        let live = self.mint_from_live(&args.video_id, args.proxy_url.as_deref());
        let result = match generate_plan(live.as_deref().map(is_attested_po_token)) {
            GeneratePlan::Live => Ok(live.expect("plan checked a token is held")),
            GeneratePlan::Attest => self.attest(args),
            GeneratePlan::AttestKeepingPending => {
                let pending = live.expect("plan checked a token is held");
                self.discard();
                self.attest(args).or(Ok(pending))
            }
        };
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
        // The error is dropped with the token: `attest` has
        // already logged its sanitized diagnostic line, and
        // the next generate reports its own failure to its
        // caller.
        // `attest` discards first, which cancels the timer and
        // drops the kept arguments; restore them only while a
        // timer (first firing or backoff retry) is armed again.
        match self.attest(&args) {
            Ok(_token) => {
                self.remint = self
                    .attestation
                    .as_ref()
                    .and_then(|attestation| arm_remint(attestation, now_ms()));
                self.last_args = self.remint.map(|_| args);
            }
            Err(_) => {
                self.remint = remint_retry(remint.failures, now_ms());
                self.last_args = self.remint.map(|_| args);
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
            MintPlan::Mint => {
                // The slot is consumed by the attempt, as in
                // the core's `take_mint_slot`; a failure below
                // discards the attestation anyway.
                if let Some(attestation) = &mut self.attestation {
                    attestation.mint_count += 1;
                }
                let id = self.next_id();
                match self.eval_mint(&mint_from_attestation_script(video_id, id), id) {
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
                }
            }
        }
    }

    /// Next mint generation id; never zero, so a slot without an
    /// id can never match.
    fn next_id(&mut self) -> u64 {
        self.next_mint_id = self.next_mint_id.wrapping_add(1).max(1);
        self.next_mint_id
    }

    /// Drops the attestation and its window, clearing the session
    /// so the next run starts from nothing, as `cleanupSession`
    /// did. Also cancels the timer re-mint and drops its kept
    /// arguments, whichever path discarded: a stale, pending, or
    /// failed attestation must not resurrect itself later under
    /// the old proxy and context. Callers that re-arm (generate,
    /// the timer itself, the expiry backoff) restore what they
    /// still need after discarding. Best-effort: a failed clear
    /// only means the next attestation reuses some session data,
    /// and the data directory removal below is retried before
    /// the next build.
    fn discard(&mut self) {
        self.attestation = None;
        self.remint = None;
        self.last_args = None;
        self.attested.store(false, Ordering::Relaxed);
        clear_and_close(&self.app);
    }

    fn window_open(&self) -> bool {
        use tauri::Manager;
        self.app.get_webview_window(WINDOW_LABEL).is_some()
    }

    /// Full BotGuard run in a fresh isolated window. The window is
    /// kept only while its attestation is live; a token pending
    /// attestation discards it at once. A failure CORS can
    /// explain (bgutils import or challenge fetch refused) is
    /// retried exactly once on the other origin's page; see
    /// [`mint_page_attempts`].
    /// Disarms the mint window's shell fetch. Called when an
    /// attest settles and after a worker panic, so a stale route
    /// never serves a later window or a different proxy.
    fn clear_fetch_route(&self) {
        if let Ok(mut route) = self.fetch_route.lock() {
            *route = None;
        }
    }

    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    fn attest(&mut self, args: &GenerateArgs) -> Result<String, String> {
        if let Some(refusal) = proxy_refusal(args.proxy_url.is_some()) {
            return Err(refusal.to_string());
        }
        // Arm the shell fetch for exactly this run, on this
        // run's proxy route; cleared on every settle below.
        if let Ok(mut route) = self.fetch_route.lock() {
            *route = Some(args.proxy_url.clone());
        }
        let result = self.attest_pages(args);
        self.clear_fetch_route();
        result
    }

    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    fn attest_pages(&mut self, args: &GenerateArgs) -> Result<String, String> {
        let attempts = mint_page_attempts(tauri::is_dev());
        let mut first_failure: Option<String> = None;
        for page in attempts {
            let started = std::time::Instant::now();
            match self.attest_on_page(args, *page) {
                Ok(token) => {
                    // The one record a packaged run leaves that
                    // a live mint happened, and from which
                    // origin; the token itself is never logged.
                    eprintln!(
                        "OpenTubeX: PO token mint succeeded from {} in {}ms",
                        page.origin(),
                        started.elapsed().as_millis()
                    );
                    return Ok(token);
                }
                Err(message) => {
                    // Sanitized, so the stage and cause shape
                    // are on record (timer re-mints included)
                    // without a URL, proxy, or token riding
                    // along.
                    eprintln!(
                        "OpenTubeX: PO token mint failed from {} in {}ms: {}",
                        page.origin(),
                        started.elapsed().as_millis(),
                        sanitize_mint_error(&message)
                    );
                    let fallback_left = first_failure.is_none() && attempts.len() > 1;
                    if fallback_left && origin_fallback_worthwhile(&message) {
                        first_failure = Some(message);
                        continue;
                    }
                    return Err(match first_failure {
                        Some(first) => both_origins_refused(&first, &message),
                        None => message,
                    });
                }
            }
        }
        // The attempt list is never empty and its last failure
        // returns above; this is unreachable, not a silent mint.
        Err("PO token minting did not run".to_string())
    }

    /// One attest attempt on one mint page, in a fresh isolated
    /// window.
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    fn attest_on_page(&mut self, args: &GenerateArgs, page: MintPage) -> Result<String, String> {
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
        let _ = remove_session_dir(&data_dir);
        std::fs::create_dir_all(&data_dir)
            .map_err(|_| "PO token webview data directory could not be created".to_string())?;
        let webview_url = match page {
            MintPage::AppLocal => tauri::WebviewUrl::App("index.html".into()),
            MintPage::Data => tauri::WebviewUrl::External(
                tauri::Url::parse(policy::VIEW_DATA_URL)
                    .map_err(|_| "PO token mint page URL is invalid".to_string())?,
            ),
        };
        let mut builder = tauri::WebviewWindowBuilder::new(&self.app, WINDOW_LABEL, webview_url)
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
            .on_navigation(|url| navigation_allowed(url.as_str()))
            // App-local mint page: swap the dist index.html body
            // for the blank mint page and drop the app CSP (the
            // data page has none either; BotGuard's interpreter
            // needs eval and https fetches the app CSP would
            // shape differently) before any app code can run in
            // this window. Every other asset, bgutils included,
            // is served untouched. Only the tauri protocol
            // reaches this handler, so the data page is unaffected.
            .on_web_resource_request(|request, response| {
                if is_mint_page_request(request.uri().path()) {
                    *response.body_mut() = std::borrow::Cow::Borrowed(MINT_PAGE_HTML.as_bytes());
                    response.headers_mut().remove("Content-Security-Policy");
                }
            });
        if let Some(proxy_url) = &args.proxy_url {
            let proxy = tauri::Url::parse(proxy_url)
                .map_err(|_| "invalid PO token proxy URL".to_string())?;
            builder = builder.proxy_url(proxy);
        }
        // A failed build can leave a partially created window
        // (or the previous one still closing under the same
        // label); discard so no mint session outlives the error.
        // The error itself is fixed text: Tauri's can carry the
        // data-directory path, and the proxy must never ride an
        // error back to the renderer or the log.
        let window = match builder.build() {
            Ok(window) => window,
            Err(_) => {
                self.discard();
                return Err("PO token webview could not be created".to_string());
            }
        };
        if let Err(message) = self.wait_for_bridge(&window) {
            self.discard();
            return Err(message);
        }
        // The attestation's lifetime starts during the run, so
        // count it from before the mint script is evaluated.
        let started_at = now_ms();
        let id = self.next_id();
        let outcome = window
            .eval(generate_script(args, id))
            .map_err(|_| "PO token mint script could not be evaluated".to_string())
            .and_then(|()| self.poll_result(id));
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
                        mint_count: 0,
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
        Err(mobile_mint_refusal().to_string())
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
                .map_err(|_| "PO token webview could not be evaluated".to_string())?;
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
    fn eval_mint(&self, script: &str, id: u64) -> Result<MintPoll, String> {
        use tauri::Manager;
        let window = self
            .app
            .get_webview_window(WINDOW_LABEL)
            .ok_or_else(|| "PO token window is gone".to_string())?;
        window
            .eval(script)
            .map_err(|_| "PO token mint script could not be evaluated".to_string())?;
        self.poll_result(id)
    }

    /// Polls for the result of mint generation `id` only. Once
    /// the outcome is read (or the timeout passes) the slot is
    /// cleared, so the token does not stay readable in a window
    /// whose attestation lives on; a late completion writes its
    /// old id, which the next mint's poll ignores.
    fn poll_result(&self, id: u64) -> Result<MintPoll, String> {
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
                .eval_with_callback(result_slot_script(), move |result| {
                    let _ = sender.send(result);
                })
                .map_err(|_| "PO token webview could not be evaluated".to_string())?;
            if let Ok(raw) = receiver.recv_timeout(POLL_INTERVAL) {
                match parse_mint_result(&raw, id) {
                    MintPoll::Pending => {}
                    settled => {
                        let _ = window.eval("window.__poTokenResult=null");
                        return Ok(settled);
                    }
                }
            }
            if std::time::Instant::now() >= deadline {
                let _ = window.eval("window.__poTokenResult=null");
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
        .map_err(|_| "PO token webview data directory is unavailable".to_string())
}

/// Removes the mint session directory, retrying briefly: the
/// window close above is asynchronous, so a first removal can
/// lose to files the closing webview still holds (locked on
/// Windows), and without a retry that stale session sits in
/// the cache until some later mint happens to clear it. The
/// retry is bounded, so a directory that cannot be removed
/// delays the worker by under half a second, never wedges it.
/// A symlink at the path is unlinked, never followed: the
/// directory is shell-owned, so a link there is stale or
/// planted, and removing through it would delete whatever it
/// points at (and building on it would write the mint session
/// there). Returns whether the path is gone.
fn remove_session_dir(path: &std::path::Path) -> bool {
    for attempt in 0..10 {
        if attempt > 0 {
            std::thread::sleep(Duration::from_millis(50));
        }
        let removed = match std::fs::symlink_metadata(path) {
            Ok(metadata) if metadata.file_type().is_symlink() => std::fs::remove_file(path),
            Ok(_) => std::fs::remove_dir_all(path),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return true,
            Err(_) => continue,
        };
        match removed {
            Ok(()) => return true,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return true,
            Err(_) => {}
        }
    }
    !path.exists()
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
        let _ = remove_session_dir(&data_dir);
    }
}

/// Why a reply wait ended without a reply, as fixed text.
fn reply_wait_error(error: RecvTimeoutError) -> String {
    match error {
        RecvTimeoutError::Timeout => "PO token worker did not answer in time".to_string(),
        RecvTimeoutError::Disconnected => "PO token worker is gone".to_string(),
    }
}

/// Waits for one job's reply off the async runtime, bounded by
/// [`REPLY_TIMEOUT`] so a worker stuck in a synchronous call
/// fails the command instead of hanging it forever. A dropped
/// reply channel (the worker died) is its own error, and the
/// join error is fixed text: it can carry a panic payload.
async fn await_reply<T: Send + 'static>(
    receiver: Receiver<Result<T, String>>,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(move || {
        receiver
            .recv_timeout(REPLY_TIMEOUT)
            .map_err(reply_wait_error)?
    })
    .await
    .map_err(|_| "PO token worker is gone".to_string())?
}

/// A ureq resolver that only ever returns the addresses already
/// validated as public, so a direct mint fetch cannot be
/// rebound between check and connect; the URI host still drives
/// SNI and certificate verification. Same shape as
/// `bilibili_proxy`'s.
#[derive(Debug)]
struct MintPinnedResolver(Vec<std::net::SocketAddr>);

impl ureq::unversioned::resolver::Resolver for MintPinnedResolver {
    fn resolve(
        &self,
        _uri: &ureq::http::Uri,
        _config: &ureq::config::Config,
        _timeout: ureq::unversioned::transport::NextTimeout,
    ) -> Result<ureq::unversioned::resolver::ResolvedSocketAddrs, ureq::Error> {
        let mut result = self.empty();
        for address in self.0.iter().take(16) {
            result.push(*address);
        }
        if result.is_empty() {
            Err(ureq::Error::HostNotFound)
        } else {
            Ok(result)
        }
    }
}

/// Blocking send of one validated mint fetch on the attest's
/// route, answering `{status, text}` as the bridge's
/// `poRequest` settles it: an error status carries no body (the
/// bridge cancels it unread and reports the status), redirects
/// are never followed (the bridge's `redirect: 'error'`), and
/// no cookie, origin, or referer is added. Direct requests
/// resolve once, refuse any non-public answer, and connect
/// pinned to the validated addresses, like `bilibili_fetch`;
/// proxied ones resolve at the proxy, as the webview's would.
/// The 10 second budget is the bridge's per-request timeout.
/// Pre-send refusals answer [`FETCH_UNAVAILABLE`] so the shim
/// may fall back; failures after sending never do, so the
/// att/get eacrToken and GenerateIT body are never re-sent by
/// the fallback. Error text never echoes the URL, a header, or
/// the proxy.
fn fetch_mint(request: &MintFetch, proxy_url: Option<&str>) -> Result<Value, String> {
    use std::io::Read;
    use std::net::ToSocketAddrs;
    let proxy = match proxy_url {
        Some(proxy_url) => Some(
            ureq::Proxy::new(proxy_url)
                .map_err(|_| fetch_unavailable("mint fetch proxy is not usable"))?,
        ),
        None => None,
    };
    let config = ureq::Agent::config_builder()
        .max_redirects(0)
        .http_status_as_error(false)
        .proxy(proxy)
        .timeout_global(Some(Duration::from_secs(10)))
        .build();
    let agent = if proxy_url.is_some() {
        ureq::Agent::with_parts(
            config,
            ureq::unversioned::transport::DefaultConnector::default(),
            ureq::unversioned::resolver::DefaultResolver::default(),
        )
    } else {
        let addresses: Vec<std::net::SocketAddr> = (request.host, 443)
            .to_socket_addrs()
            .map_err(|_| "cannot resolve mint fetch host".to_string())?
            .collect();
        if addresses.is_empty()
            || addresses
                .iter()
                .any(|address| crate::bilibili_proxy::is_non_public(address.ip()))
        {
            return Err("mint fetch address is not allowed".to_string());
        }
        ureq::Agent::with_parts(
            config,
            ureq::unversioned::transport::DefaultConnector::default(),
            MintPinnedResolver(addresses),
        )
    };
    let failed = |_: ureq::Error| "mint fetch failed".to_string();
    let response = match (request.method, &request.body) {
        ("POST", Some(body)) => {
            let mut call = agent.post(&request.url);
            for (name, value) in &request.headers {
                call = call.header(name.as_str(), value.as_str());
            }
            call = call.header("accept-encoding", "identity");
            call.send(body.as_bytes()).map_err(failed)?
        }
        _ => {
            let mut call = agent.get(&request.url);
            for (name, value) in &request.headers {
                call = call.header(name.as_str(), value.as_str());
            }
            call = call.header("accept-encoding", "identity");
            call.call().map_err(failed)?
        }
    };
    let status = response.status().as_u16();
    if !(200..300).contains(&status) {
        return Ok(serde_json::json!({"status": status, "text": ""}));
    }
    if let Some(length) = response
        .headers()
        .get("content-length")
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.trim().parse::<usize>().ok())
    {
        if length > request.max_response_bytes {
            return Err("mint fetch response exceeds the size limit".to_string());
        }
    }
    let (_, body) = response.into_parts();
    let mut bytes = Vec::new();
    body.into_reader()
        .take(request.max_response_bytes as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "cannot read mint fetch response".to_string())?;
    if bytes.len() > request.max_response_bytes {
        return Err("mint fetch response exceeds the size limit".to_string());
    }
    Ok(serde_json::json!({
        "status": status,
        "text": String::from_utf8_lossy(&bytes),
    }))
}

/// The mint window's one shell fetch (see the module docs):
/// only that window, only while an attest is in flight, and
/// only the bridge's three request shapes, sent on the
/// attest's proxy route. Renderer windows are refused before
/// validation, so this never becomes a general YouTube proxy
/// for page code; the refusal is pre-send, so the shim's
/// native-fetch fallback stays sound.
#[tauri::command]
pub async fn po_token_fetch(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, PoTokenState>,
    url: String,
    method: String,
    headers: Value,
    body: Option<String>,
) -> Result<Value, String> {
    if window.label() != WINDOW_LABEL {
        return Err(fetch_unavailable("mint fetch is for the mint window"));
    }
    let request = validate_mint_fetch(&url, &method, &headers, body)?;
    let route = state
        .fetch_route
        .lock()
        .map_err(|_| fetch_unavailable("mint fetch route is unavailable"))?
        .clone();
    let Some(proxy_url) = route else {
        return Err(fetch_unavailable("no mint is in flight"));
    };
    tauri::async_runtime::spawn_blocking(move || fetch_mint(&request, proxy_url.as_deref()))
        .await
        .map_err(|_| "mint fetch failed".to_string())?
}

/// Structured mint availability (see [`po_token_status_for`]).
/// The renderer asks once, before any generate: on mobile it
/// gets `supported: false`, the coded reason, and the
/// `play-without-po-token` fallback, and skips generate and
/// mint-from-attestation entirely instead of retrying a mint
/// that can never run or reading their refusal/`null` as a
/// transient failure. No token, attestation, or IP claim is
/// made by this status on any platform.
#[tauri::command]
pub fn po_token_status(window: tauri::WebviewWindow) -> Result<Value, String> {
    require_renderer_window(&window)?;
    Ok(po_token_status_for(
        std::env::consts::OS,
        mobile_refusal_retry_after_ms(now_ms()),
    ))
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
    // No isolated mint session exists on mobile; refuse before
    // validating (or queueing) a payload that can never mint,
    // so the coded refusal is what every mobile caller sees,
    // not a validation error it might retry. The renderer's
    // fallback is tokenless playback (see
    // `mobile_mint_refusal_for`). The refusal is recorded in
    // the shared negative cache, so a renderer that keeps
    // asking per video is suppressed for a bounded window
    // (and told so via `po_token_status`) instead of
    // re-asking a mint that can never run; the error text
    // is the same inside and outside the window.
    #[cfg(any(target_os = "android", target_os = "ios"))]
    {
        let _ = (
            app,
            state,
            video_id,
            context,
            initial_attestation_data,
            yt_config,
            bgutils_urls,
            proxy_url,
        );
        record_mobile_refusal(now_ms());
        Err(mobile_mint_refusal().to_string())
    }
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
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
        await_reply(receiver).await
    }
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
    // Mobile never holds an attestation; resolve `null` at
    // once instead of validating a proxy/video id for a mint
    // that cannot run, so the tokenless fallback is the only
    // mobile outcome. The probe is recorded in the shared
    // negative cache (see `mobile_mint_from_attestation`),
    // so `po_token_status` reports a real `retryAfterMs`
    // instead of inviting a re-probe on every video.
    #[cfg(any(target_os = "android", target_os = "ios"))]
    {
        let _ = (app, state, video_id, proxy_url);
        Ok(mobile_mint_from_attestation(now_ms()))
    }
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        validate_video_id(&video_id)?;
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
        await_reply(receiver).await
    }
}

/// Discards the current attestation, queued so one still in
/// progress is discarded too (after a proxy/IP change, say).
/// Always enqueued, even before any generate: spawning the
/// worker is what clears a stale mint session a crashed
/// previous process left in the cache, so an early discard
/// must not report success while that session is still on
/// disk.
#[tauri::command]
pub async fn po_token_discard_attestation(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
    state: tauri::State<'_, PoTokenState>,
) -> Result<(), String> {
    require_renderer_window(&window)?;
    // Mobile holds no attestation and never built the mint
    // window, so there is no session to discard and the
    // worker is not spawned (or the cache touched) just to
    // say so. Discard is still the explicit reset, so it
    // clears the refusal negative cache: the next attempt
    // after a proxy/IP change is re-evaluated at once.
    #[cfg(any(target_os = "android", target_os = "ios"))]
    {
        let _ = (app, state);
        reset_mobile_refusal_cache();
        Ok(())
    }
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        let (reply, receiver) = std::sync::mpsc::channel();
        state.enqueue(&app, Job::Discard { reply })?;
        await_reply(receiver).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn attestation(proxy_url: Option<&str>, expires_at_ms: i64) -> Attestation {
        Attestation {
            proxy_url: proxy_url.map(str::to_string),
            started_at_ms: 0,
            expires_at_ms,
            mint_count: 0,
        }
    }

    fn valid_args() -> GenerateArgs {
        validate_generate(
            "dQw4w9WgXcQ".to_string(),
            serde_json::json!({"client": {"clientName": "WEB"}}),
            serde_json::json!({"R": {"bgChallenge": {
                "program": "p",
                "globalName": "BgVm",
                "interpreterUrl": {
                    "privateDoNotAccessOrElseTrustedResourceUrlWrappedValue":
                        "//www.youtube.com/s/player/botguard.js"
                }
            }}}),
            serde_json::json!({"EVENT_ID": "x"}),
            serde_json::json!({
                "botguard": "tauri://localhost/bgutils/botguard.js",
                "utils": "tauri://localhost/bgutils/utils.js",
                "webpo": "tauri://localhost/bgutils/webpo.js",
            }),
            None,
        )
        .expect("valid")
    }

    #[test]
    fn mint_plan_mirrors_the_source() {
        let live = attestation(None, 3_600_000);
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
            mint_plan(false, Some(&live), None, 3_600_000, true),
            MintPlan::DiscardAndResolveNull
        );
        assert_eq!(
            mint_plan(false, Some(&live), None, 0, false),
            MintPlan::DiscardAndResolveNull
        );
        assert_eq!(mint_plan(false, Some(&live), None, 0, true), MintPlan::Mint);
        // Inside the refresh margin a mint could finish against
        // an expired attestation, so it discards and re-attests;
        // just outside it still mints.
        assert_eq!(
            mint_plan(
                false,
                Some(&live),
                None,
                3_600_000 - policy::REFRESH_MARGIN_MS,
                true
            ),
            MintPlan::DiscardAndResolveNull
        );
        assert_eq!(
            mint_plan(
                false,
                Some(&live),
                None,
                3_600_000 - policy::REFRESH_MARGIN_MS - 1,
                true
            ),
            MintPlan::Mint
        );
        // The per-attestation mint cap discards instead of
        // serving one BotGuard run without limit; one below the
        // cap still mints.
        let mut capped = attestation(None, 3_600_000);
        capped.mint_count = policy::MAX_MINTS_PER_ATTESTATION;
        assert_eq!(
            mint_plan(false, Some(&capped), None, 0, true),
            MintPlan::DiscardAndResolveNull
        );
        capped.mint_count -= 1;
        assert_eq!(
            mint_plan(false, Some(&capped), None, 0, true),
            MintPlan::Mint
        );
    }

    #[test]
    fn generate_attests_at_most_once() {
        // An attested live token needs no BotGuard run, and
        // nothing held attests once: the bridge retries a
        // pending result internally, so the shell must not
        // wrap that in a second retry loop (three shell
        // attests over three bridge runs each was nine
        // BotGuard runs per generate).
        assert_eq!(generate_plan(Some(true)), GeneratePlan::Live);
        assert_eq!(generate_plan(None), GeneratePlan::Attest);
        // A pending live token is the one case earning a
        // fresh attest, with the pending token kept if it
        // fails, as the core loop it replaces behaved.
        assert_eq!(
            generate_plan(Some(false)),
            GeneratePlan::AttestKeepingPending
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
        // Expiry earlier than the re-mint wakes first, so a
        // re-mint armed past expiry cannot keep the attestation
        // (and its window) alive until its own due moment.
        let late = Remint {
            due_at_ms: 2_000,
            failures: 0,
        };
        assert_eq!(
            wake_delay_ms(Some(&attestation(None, 1_500)), Some(&late), 1_000),
            Some(500)
        );
        // One sleep is capped however far expiry or the re-mint
        // sits: the wait runs on a monotonic clock, so a
        // wall-clock jump or suspend during an uncapped sleep
        // would keep the expired attestation (and its window)
        // alive until the next job instead of releasing it at
        // expiry. The capped wake re-reads the wall clock and
        // waits again while nothing is due.
        let hour = attestation(None, 3_600_000);
        assert_eq!(wake_delay_ms(Some(&hour), None, 0), Some(MAX_WAKE_DELAY_MS));
        let far = Remint {
            due_at_ms: 3_600_000,
            failures: 1,
        };
        assert_eq!(wake_delay_ms(None, Some(&far), 0), Some(MAX_WAKE_DELAY_MS));
        // A rolled-back clock cannot stretch the sleep either:
        // expiry a day past the (rolled-back) now still caps.
        assert_eq!(
            wake_delay_ms(Some(&hour), None, -86_400_000),
            Some(MAX_WAKE_DELAY_MS)
        );
        // Inside the cap the exact delay stands.
        assert_eq!(
            wake_delay_ms(Some(&hour), None, 3_600_000 - MAX_WAKE_DELAY_MS),
            Some(MAX_WAKE_DELAY_MS)
        );
        assert_eq!(
            wake_delay_ms(Some(&hour), None, 3_600_000 - MAX_WAKE_DELAY_MS + 1),
            Some(MAX_WAKE_DELAY_MS - 1)
        );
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
        // The margin floor is 5s: a 40s lifetime re-mints 5s
        // early, not a tenth (4s) early.
        assert_eq!(
            arm_remint(&attestation(None, 40_000), 0).map(|r| r.due_at_ms),
            Some(35_000)
        );
        // Lifetime is measured from the start, not from zero.
        let shifted = Attestation {
            proxy_url: None,
            started_at_ms: 100_000,
            expires_at_ms: 700_000,
            mint_count: 0,
        };
        assert_eq!(
            arm_remint(&shifted, 100_000).map(|r| r.due_at_ms),
            Some(640_000)
        );
        // Exactly the minimum lifetime arms; below it, or arming
        // after the due moment, arms nothing.
        assert_eq!(
            arm_remint(&attestation(None, REMINT_MIN_LIFETIME_MS), 0).map(|r| r.due_at_ms),
            Some(25_000)
        );
        assert_eq!(
            arm_remint(&attestation(None, REMINT_MIN_LIFETIME_MS - 1), 0),
            None
        );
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
        // Past the cap the answer stays `None` however large the
        // count; computing the backoff shift anyway would
        // overflow it.
        assert_eq!(remint_retry(64, 0), None);
        assert_eq!(remint_retry(u32::MAX, 0), None);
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
        // Expired with a re-mint not yet due still discards at
        // expiry instead of waiting for the timer.
        let late = Remint {
            due_at_ms: 2_000,
            failures: 0,
        };
        assert_eq!(
            wake_action(Some(&live), Some(&late), 1_500),
            WakeAction::DiscardExpired
        );
        assert_eq!(wake_action(None, None, 1_500), WakeAction::Wait);
    }

    #[test]
    fn navigation_stays_on_the_blank_page() {
        assert!(navigation_allowed("about:blank"));
        assert!(navigation_allowed(policy::VIEW_DATA_URL));
        // The URL-canonical spelling of the same page is allowed.
        let canonical = tauri::Url::parse(policy::VIEW_DATA_URL)
            .expect("core data URL parses")
            .to_string();
        assert!(navigation_allowed(&canonical));
        // Any other data document is not the initial page.
        assert!(!navigation_allowed(
            "data:text/html,<script>evil()</script>"
        ));
        // The app-local mint page is allowed in both origin
        // spellings, exactly; no other app path is a navigation
        // target, and lookalikes stay denied.
        assert!(navigation_allowed("tauri://localhost/index.html"));
        assert!(navigation_allowed("http://tauri.localhost/index.html"));
        assert!(!navigation_allowed("tauri://localhost/"));
        assert!(!navigation_allowed("tauri://localhost/bgutils/botguard.js"));
        assert!(!navigation_allowed("tauri://localhost/index.html?x=1"));
        assert!(!navigation_allowed("https://tauri.localhost/index.html"));
        assert!(!navigation_allowed("https://www.youtube.com/"));
        assert!(!navigation_allowed("https://example.invalid/"));
        assert!(!navigation_allowed("file:///etc/passwd"));
    }

    #[test]
    fn mint_page_fallback_is_one_bounded_retry() {
        // Production: app-local first, data page once. Dev:
        // data page only, so the dev server's real app UI can
        // never load into the mint window.
        assert_eq!(
            mint_page_attempts(false),
            &[MintPage::AppLocal, MintPage::Data]
        );
        assert_eq!(mint_page_attempts(true), &[MintPage::Data]);
        // The stages CORS can refuse earn the fallback: the
        // bgutils import, the challenge fetch, and a
        // network-shaped failure later in the run, which is
        // how a CORS refusal at the GenerateIT fetch surfaces
        // (each engine's fetch-refusal wording, and a bridge
        // request timeout). A hung run earns it too.
        assert!(origin_fallback_worthwhile(
            "po-token/library-missing: Could not load bgutils-js"
        ));
        assert!(origin_fallback_worthwhile(
            "po-token/challenge-failed: Failed to get BotGuard challenge"
        ));
        for network in [
            "po-token/mint-failed: PO-token minting failed: Failed to fetch",
            "po-token/mint-failed: PO-token minting failed: Load failed",
            "po-token/mint-failed: PO-token minting failed: NetworkError when attempting to fetch resource.",
            "po-token/mint-failed: PO-token minting failed: BotGuard request to jnn-pa.googleapis.com timed out",
        ] {
            assert!(origin_fallback_worthwhile(network), "{network}");
        }
        assert!(origin_fallback_worthwhile(
            "PO token generation timed out after 30000ms"
        ));
        // Deterministic failures the network already answered
        // are not retried into a second BotGuard run.
        assert!(!origin_fallback_worthwhile(
            "po-token/mint-failed: Could not get integrity token"
        ));
        assert!(!origin_fallback_worthwhile(
            "po-token/mint-failed: PO-token minting returned no token"
        ));
        assert!(!origin_fallback_worthwhile("PO token queue is full"));
        assert!(!origin_fallback_worthwhile(
            "po-token/invalid-argument: context must be an object"
        ));
        // A double refusal names both origins and keeps both
        // coded causes, without inventing a URL or token.
        let refused = both_origins_refused(
            "po-token/library-missing: Could not load bgutils-js",
            "po-token/challenge-failed: Failed to get BotGuard challenge",
        );
        assert!(refused.contains("app-local origin"), "{refused}");
        assert!(refused.contains("data-page (null) origin"), "{refused}");
        assert!(refused.contains("library-missing"), "{refused}");
        assert!(refused.contains("challenge-failed"), "{refused}");
        assert!(refused.contains("CORS"), "{refused}");
        // The resource handler swaps only the exact mint page
        // asset; bgutils loads pass through untouched, and the
        // swapped-in page carries no script of its own.
        assert!(is_mint_page_request("/index.html"));
        assert!(!is_mint_page_request("/bgutils/botguard.js"));
        assert!(!is_mint_page_request("/"));
        assert!(!is_mint_page_request("/index.html/extra"));
        assert!(!MINT_PAGE_HTML.contains("<script"));
    }

    #[test]
    fn platform_refusals_are_honest_and_coded() {
        // macOS where proxy_url cannot run refuses a proxied
        // mint rather than attesting the direct IP; unproxied
        // macOS and proxied elsewhere proceed.
        assert!(proxy_refusal_for(true, true)
            .expect("refused")
            .starts_with("po-token/proxy-unsupported:"));
        assert_eq!(proxy_refusal_for(true, false), None);
        assert_eq!(proxy_refusal_for(false, true), None);
        // The macOS 14 gate: feature and version both required,
        // an unknown version fails closed.
        assert!(macos_proxy_supported_for(true, Some(14)));
        assert!(macos_proxy_supported_for(true, Some(26)));
        assert!(!macos_proxy_supported_for(true, Some(13)));
        assert!(!macos_proxy_supported_for(true, None));
        assert!(!macos_proxy_supported_for(false, Some(14)));
        assert_eq!(parse_macos_major("14.4.1\n"), Some(14));
        assert_eq!(parse_macos_major("10.15.7"), Some(10));
        assert_eq!(parse_macos_major(""), None);
        assert_eq!(parse_macos_major("unknown"), None);
        // Android names the missing incognito session and the
        // tokenless fallback; neither mobile refusal offers
        // minting in the main window.
        let android = mobile_mint_refusal_for("android");
        assert!(android.starts_with("po-token/unsupported-platform:"));
        assert!(android.contains("incognito"), "{android}");
        assert!(android.contains("without a PO token"), "{android}");
        let ios = mobile_mint_refusal_for("ios");
        assert!(ios.starts_with("po-token/unsupported-platform:"));
        assert!(ios.contains("without a PO token"), "{ios}");
    }

    #[test]
    fn mobile_status_is_structured_tokenless_fallback() {
        // The renderer branches on these fields, not on the
        // generate error string: unsupported, coded, and the
        // one honest fallback, with no token field at all
        // (nothing fabricated, nothing attested).
        for os in ["android", "ios"] {
            let status = po_token_status_for(os, 45_000);
            assert_eq!(status["supported"], false, "{os}");
            assert_eq!(status["platform"], os);
            assert_eq!(status["code"], "po-token/unsupported-platform");
            assert_eq!(status["fallback"], "play-without-po-token");
            // The negative-cache window rides along, so the
            // renderer knows when asking again is meaningful
            // instead of re-asking per video.
            assert_eq!(status["retryAfterMs"], 45_000, "{os}");
            assert_eq!(status["message"], mobile_mint_refusal_for(os));
            assert!(status.get("token").is_none(), "{os}: {status}");
        }
        // A bogus window is clamped, never reported as-is.
        assert_eq!(po_token_status_for("android", -1)["retryAfterMs"], 0);
        assert_eq!(
            po_token_status_for("ios", i64::MAX)["retryAfterMs"],
            MOBILE_REFUSAL_BACKOFF_MAX_MS
        );
        // Android names the missing incognito mode; iOS the
        // missing second isolated window. Neither offers the
        // main window's user session as the fallback.
        assert!(po_token_status_for("android", 0)["message"]
            .as_str()
            .expect("message")
            .contains("incognito"));
        assert!(po_token_status_for("ios", 0)["message"]
            .as_str()
            .expect("message")
            .contains("isolated mint window"));
        // Desktop: supported, no code, no fallback, no retry
        // delay, still no token promised by the status itself.
        for os in ["linux", "macos", "windows"] {
            let status = po_token_status_for(os, 45_000);
            assert_eq!(status["supported"], true, "{os}");
            assert_eq!(status["platform"], os);
            assert_eq!(status["code"], Value::Null);
            assert_eq!(status["fallback"], Value::Null);
            assert_eq!(status["retryAfterMs"], Value::Null);
            assert!(status.get("token").is_none(), "{os}: {status}");
        }
    }

    #[test]
    fn mobile_refusal_negative_cache_is_bounded() {
        let mut cache = MobileRefusalCache::new();
        // Nothing recorded yet: no suppression.
        assert_eq!(cache.retry_after_ms(1_000), 0);
        // First refusal arms the base window.
        assert_eq!(cache.record(1_000), MOBILE_REFUSAL_BACKOFF_BASE_MS);
        assert_eq!(cache.retry_after_ms(1_000), MOBILE_REFUSAL_BACKOFF_BASE_MS);
        // Repeat calls inside the window are suppressed: they
        // return the shrinking remainder, never extend the
        // window, and never count toward escalation.
        assert_eq!(cache.record(31_000), 30_000);
        assert_eq!(cache.record(60_999), 1);
        assert_eq!(cache.retry_after_ms(61_000), 0);
        // The next refusal after expiry doubles exactly once,
        // however many suppressed calls happened inside.
        assert_eq!(cache.record(61_000), 2 * MOBILE_REFUSAL_BACKOFF_BASE_MS);
        // Escalation caps at the maximum window and stays
        // there; the cache always expires, never latches.
        let mut now = 61_000 + 2 * MOBILE_REFUSAL_BACKOFF_BASE_MS;
        for _ in 0..20 {
            let backoff = cache.record(now);
            assert!(backoff <= MOBILE_REFUSAL_BACKOFF_MAX_MS);
            now += backoff;
            assert_eq!(cache.retry_after_ms(now), 0);
        }
        assert_eq!(cache.record(now), MOBILE_REFUSAL_BACKOFF_MAX_MS);
        // A clock that moved backwards past the window cannot
        // stretch the suppression while it catches back up to
        // the recorded expiry: the window counts as expired,
        // status reports no delay, and the next refusal
        // re-arms from the rolled-back time, ending within
        // one maximum window of it instead of at the stale
        // expiry.
        let rolled_back = now - 10 * MOBILE_REFUSAL_BACKOFF_MAX_MS;
        assert_eq!(cache.retry_after_ms(rolled_back), 0);
        assert_eq!(cache.record(rolled_back), MOBILE_REFUSAL_BACKOFF_MAX_MS);
        assert_eq!(
            cache.blocked_until_ms,
            rolled_back + MOBILE_REFUSAL_BACKOFF_MAX_MS
        );
        assert_eq!(
            cache.retry_after_ms(rolled_back),
            MOBILE_REFUSAL_BACKOFF_MAX_MS
        );
        now = rolled_back + MOBILE_REFUSAL_BACKOFF_MAX_MS;
        // Discard's reset clears both the window and the
        // escalation, so the next attempt re-evaluates at the
        // base window.
        cache.reset();
        assert_eq!(cache.retry_after_ms(now), 0);
        assert_eq!(cache.record(now), MOBILE_REFUSAL_BACKOFF_BASE_MS);
    }

    #[test]
    fn mobile_mint_from_attestation_probe_is_negative_cached() {
        // The probe resolves null (no attestation can exist
        // on mobile, no token fabricated) and records the
        // refusal, so the status retry window is honest even
        // when the renderer only ever probes this command
        // per video and never calls generate.
        reset_mobile_refusal_cache();
        assert_eq!(mobile_refusal_retry_after_ms(1_000), 0);
        assert_eq!(mobile_mint_from_attestation(1_000), None);
        assert_eq!(
            mobile_refusal_retry_after_ms(1_000),
            MOBILE_REFUSAL_BACKOFF_BASE_MS
        );
        // A repeat probe inside the window neither extends
        // it nor changes the null outcome.
        assert_eq!(mobile_mint_from_attestation(31_000), None);
        assert_eq!(mobile_refusal_retry_after_ms(31_000), 30_000);
        // Discard's reset clears it, as for generate.
        reset_mobile_refusal_cache();
        assert_eq!(mobile_refusal_retry_after_ms(31_000), 0);
    }

    #[test]
    fn proxy_must_be_http_or_socks5() {
        assert_eq!(validate_proxy(None), Ok(None));
        assert_eq!(validate_proxy(Some("  ".to_string())), Ok(None));
        // Canonicalized, so spelling cannot fake a proxy change
        // or hide a real one from the attestation comparison.
        assert_eq!(
            validate_proxy(Some("http://127.0.0.1:8080".to_string())),
            validate_proxy(Some(" http://127.0.0.1:8080/ ".to_string()))
        );
        assert!(validate_proxy(Some("socks5://127.0.0.1:1080".to_string())).is_ok());
        assert!(validate_proxy(Some("https://127.0.0.1:8080".to_string())).is_err());
        assert!(validate_proxy(Some("not a url".to_string())).is_err());
        // A path, query, or fragment would be silently ignored by
        // the webview; refuse it instead of minting over a route
        // the caller did not describe.
        assert!(validate_proxy(Some("http://127.0.0.1:8080/path".to_string())).is_err());
        assert!(validate_proxy(Some("http://127.0.0.1:8080/?x=1".to_string())).is_err());
        assert!(validate_proxy(Some("socks5://127.0.0.1:1080#x".to_string())).is_err());
        // An overlong proxy value is refused before parsing or
        // storage, without echoing it.
        let overlong = format!("http://127.0.0.1:8080/{}", "x".repeat(MAX_PROXY_URL_BYTES));
        assert_eq!(
            validate_proxy(Some(overlong)),
            Err("invalid PO token proxy URL".to_string())
        );
        // Errors never echo the URL: it can carry a password.
        let error = validate_proxy(Some("https://user:secret@127.0.0.1:8080".to_string()))
            .expect_err("https proxy refused");
        assert!(!error.contains("secret"), "{error}");
    }

    #[test]
    fn expiry_discard_keeps_only_a_backoff_retry() {
        let first = Remint {
            due_at_ms: 1_200,
            failures: 0,
        };
        let retry = Remint {
            due_at_ms: 1_200,
            failures: 1,
        };
        // A first firing missed past expiry dies with its
        // attestation; a backoff retry keeps its arguments.
        let (remint, args) = preserved_retry(Some(first), Some(valid_args()));
        assert_eq!(remint, None);
        assert!(args.is_none());
        let (remint, args) = preserved_retry(Some(retry), Some(valid_args()));
        assert_eq!(remint, Some(retry));
        assert!(args.is_some());
        // A retry without arguments cannot re-mint from nothing.
        let (remint, args) = preserved_retry(Some(retry), None);
        assert_eq!(remint, None);
        assert!(args.is_none());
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
            "botguard": "tauri://localhost/bgutils/botguard.js",
            "utils": "tauri://localhost/bgutils/utils.js",
            "webpo": "tauri://localhost/bgutils/webpo.js",
        });
        let initial = serde_json::json!({"R": {"bgChallenge": {
            "program": "p",
            "globalName": "BgVm",
            "interpreterUrl": {
                "privateDoNotAccessOrElseTrustedResourceUrlWrappedValue":
                    "https://www.youtube.com/s/player/botguard.js"
            }
        }}});
        assert!(bad("", serde_json::json!({}), initial.clone(), urls.clone()).is_err());
        // The attestation producer's video id shape applies here
        // too: no overlong id, no characters no id carries, and
        // the refusal never echoes the input.
        for video_id in ["a b", "a/b", "a?x=1", &"a".repeat(65)] {
            let error = bad(
                video_id,
                serde_json::json!({}),
                initial.clone(),
                urls.clone(),
            )
            .map(|_| ())
            .expect_err("bad video id refused");
            assert_eq!(error, "videoId is not a valid video id");
            assert!(!error.contains(video_id));
        }
        // A payload past the producer's own result cap is not a
        // watch document; it is refused before it can be queued,
        // cloned for the timer, or serialized into the script.
        let oversized = serde_json::json!({"pad": "x".repeat(MAX_GENERATE_PAYLOAD_BYTES)});
        assert_eq!(
            bad("v", oversized, initial.clone(), urls.clone())
                .map(|_| ())
                .expect_err("oversized payload refused"),
            "PO token generate payload exceeds the size limit"
        );
        // The cap is cumulative across the three values and is
        // judged without materializing the serialization: at
        // the cap fits, one byte past it does not.
        let value = serde_json::json!({"pad": "xxxx"});
        let len = value.to_string().len();
        assert_eq!(serialized_len_capped(&value, len), Some(len));
        assert_eq!(serialized_len_capped(&value, len - 1), None);
        let half = serde_json::json!({"pad": "x".repeat(MAX_GENERATE_PAYLOAD_BYTES / 2)});
        assert_eq!(
            validate_generate(
                "v".to_string(),
                half.clone(),
                initial.clone(),
                half,
                urls.clone(),
                None,
            )
            .map(|_| ())
            .expect_err("cumulative payload refused"),
            "PO token generate payload exceeds the size limit"
        );
        assert!(bad("v", serde_json::json!([]), initial.clone(), urls.clone()).is_err());
        assert!(bad(
            "v",
            serde_json::json!({}),
            serde_json::json!({}),
            urls.clone()
        )
        .is_err());
        // A missing module takes the shell's vendored asset; the
        // renderer never has to (or gets to) choose the code.
        let defaulted = bad(
            "v",
            serde_json::json!({}),
            initial,
            serde_json::json!({"botguard": "tauri://localhost/bgutils/botguard.js"}),
        )
        .expect("missing keys default to the vendored asset");
        assert_eq!(
            defaulted.bgutils_urls["botguard"],
            default_bgutils_url("botguard")
        );
        assert_eq!(
            defaulted.bgutils_urls["webpo"],
            default_bgutils_url("webpo")
        );
        // A challenge the bridge would fetch and evaluate is
        // judged here first: only an https interpreter (or the
        // /att/get fallback's T plus context.client) may queue,
        // so a watch document naming http/data/credentialed
        // interpreter code never opens the mint window, and the
        // refusal never echoes the URL.
        let challenge = |url: Value| {
            serde_json::json!({"R": {"bgChallenge": {
                "program": "p",
                "globalName": "BgVm",
                "interpreterUrl": {
                    "privateDoNotAccessOrElseTrustedResourceUrlWrappedValue": url
                }
            }}})
        };
        for url in [
            serde_json::json!("http://example.invalid/i.js"),
            // The interpreter is evaluated in the mint window,
            // so a renderer-chosen host is remote code of its
            // choosing, exactly what the bgutils pin refuses:
            // only YouTube/Google hosts queue, however the
            // suffix is spelled, and never on another port.
            serde_json::json!("https://example.invalid/i.js"),
            serde_json::json!("//example.invalid/i.js"),
            serde_json::json!("https://www.youtube.com.example.invalid/i.js"),
            serde_json::json!("https://evilyoutube.com/i.js"),
            // Google storage hosts serve raw user-uploaded files
            // with no redirect for the bridge to refuse, so a
            // challenge naming one is uploaded code, not the
            // interpreter, in every spelling of that service.
            serde_json::json!("https://storage.googleapis.com/bucket/i.js"),
            serde_json::json!("https://bucket.storage.googleapis.com/i.js"),
            serde_json::json!(
                "https://firebasestorage.googleapis.com/v0/b/bucket/o/i.js?alt=media"
            ),
            serde_json::json!(
                "https://www.googleapis.com/download/storage/v1/b/bucket/o/i.js?alt=media"
            ),
            // The same uploaded-code class under google.com
            // itself: a domain-suffix pin admitted its
            // user-content subdomains, so the pin is the exact
            // host list, and every other subdomain of an allowed
            // domain is refused however trusted it looks.
            serde_json::json!("https://drive.google.com/uc?export=download&id=x"),
            serde_json::json!("https://docs.google.com/document/d/x/export?format=txt"),
            serde_json::json!("https://sites.google.com/site/x/i.js"),
            serde_json::json!("https://accounts.google.com/i.js"),
            serde_json::json!("https://studio.youtube.com/i.js"),
            serde_json::json!("https://encrypted-tbn0.gstatic.com/i.js"),
            serde_json::json!("https://www.youtube.com:8443/i.js"),
            serde_json::json!("data:text/javascript,evil()"),
            serde_json::json!("https://user:secret@example.invalid/i.js"),
            serde_json::json!("https://example.invalid\\@evil.invalid/i.js"),
            // Shape-valid but unparseable authorities the
            // bridge's `new URL` refuses deterministically.
            serde_json::json!("https://:443/i.js"),
            serde_json::json!("https://example.invalid:99999/i.js"),
            serde_json::json!("https://example.invalid:abc/i.js"),
            serde_json::json!("https://[::1/i.js"),
            serde_json::json!(123),
        ] {
            let error = bad("v", serde_json::json!({}), challenge(url), urls.clone())
                .map(|_| ())
                .expect_err("bad interpreter refused");
            assert!(!error.contains("secret"), "{error}");
        }
        // YouTube/Google interpreter hosts queue, protocol-
        // relative and explicit-443 spellings included.
        for url in [
            "//www.youtube.com/s/player/botguard.js",
            "https://music.youtube.com/s/player/botguard.js",
            "https://m.youtube.com/s/player/botguard.js",
            "https://www.youtube-nocookie.com/s/player/botguard.js",
            "https://www.youtube.com:443/s/player/botguard.js",
            "https://www.google.com/js/th/botguard.js",
            "https://www.gstatic.com/js/th/botguard.js",
            "https://ssl.gstatic.com/js/th/botguard.js",
        ] {
            assert!(
                bad(
                    "v",
                    serde_json::json!({}),
                    challenge(serde_json::json!(url)),
                    urls.clone()
                )
                .is_ok(),
                "{url}"
            );
        }
        // No program/globalName with an interpreter, and no
        // bgChallenge at all, are refused by field.
        assert!(bad(
            "v",
            serde_json::json!({}),
            serde_json::json!({"R": {"bgChallenge": {
                "interpreterUrl": {
                    "privateDoNotAccessOrElseTrustedResourceUrlWrappedValue":
                        "https://example.invalid/i.js"
                }
            }}}),
            urls.clone()
        )
        .is_err());
        assert!(bad(
            "v",
            serde_json::json!({}),
            serde_json::json!({"R": {}}),
            urls.clone()
        )
        .is_err());
        // Program/globalName past the bridge's caps are refused
        // here, not as a deterministic challenge-failed in the
        // mint window (which would also burn the fallback origin).
        for challenge in [
            serde_json::json!({"R": {"bgChallenge": {
                "program": "x".repeat(1024 * 1024 + 1),
                "globalName": "BgVm",
                "interpreterUrl": {
                    "privateDoNotAccessOrElseTrustedResourceUrlWrappedValue":
                        "https://example.invalid/i.js"
                }
            }}}),
            serde_json::json!({"R": {"bgChallenge": {
                "program": "p",
                "globalName": "Bg Vm",
                "interpreterUrl": {
                    "privateDoNotAccessOrElseTrustedResourceUrlWrappedValue":
                        "https://example.invalid/i.js"
                }
            }}}),
            serde_json::json!({"R": {"bgChallenge": {
                "program": "p",
                "globalName": "x".repeat(257),
                "interpreterUrl": {
                    "privateDoNotAccessOrElseTrustedResourceUrlWrappedValue":
                        "https://example.invalid/i.js"
                }
            }}}),
            // An empty globalName is not a name: the bridge's
            // `^[!-~]+$` refuses it as challenge-failed, which
            // would also burn the fallback origin.
            serde_json::json!({"R": {"bgChallenge": {
                "program": "p",
                "globalName": "",
                "interpreterUrl": {
                    "privateDoNotAccessOrElseTrustedResourceUrlWrappedValue":
                        "https://example.invalid/i.js"
                }
            }}}),
        ] {
            assert!(bad("v", serde_json::json!({}), challenge, urls.clone()).is_err());
        }
        // Without an interpreter the /att/get fallback needs T,
        // context.client, and the clientVersion header value the
        // bridge sends; with all three it queues.
        let no_interpreter = serde_json::json!({
            "R": {"bgChallenge": {"program": "p", "globalName": "BgVm"}},
            "T": "eacr"
        });
        assert!(bad(
            "v",
            serde_json::json!({}),
            no_interpreter.clone(),
            urls.clone()
        )
        .is_err());
        assert!(bad(
            "v",
            serde_json::json!({"client": {}}),
            serde_json::json!({"R": {"bgChallenge": {}}}),
            urls.clone()
        )
        .is_err());
        // A client object without a usable clientVersion is
        // refused here; the bridge would only refuse it after
        // the mint window opened and bgutils imported.
        for client in [
            serde_json::json!({}),
            serde_json::json!({"clientVersion": ""}),
            serde_json::json!({"clientVersion": "2.0\nInjected: x"}),
            serde_json::json!({"clientVersion": "x".repeat(257)}),
        ] {
            assert!(bad(
                "v",
                serde_json::json!({ "client": client }),
                no_interpreter.clone(),
                urls.clone()
            )
            .is_err());
        }
        assert!(bad(
            "v",
            serde_json::json!({"client": {"clientVersion": "2.20260101.00.00"}}),
            no_interpreter,
            urls
        )
        .is_ok());
    }

    #[test]
    fn bgutils_urls_are_the_shells_vendored_local_asset() {
        let urls = |botguard: &str| {
            serde_json::json!({
                "botguard": botguard,
                "utils": "tauri://localhost/bgutils/utils.js",
                "webpo": "tauri://localhost/bgutils/webpo.js",
                "extra": "https://example.invalid/extra.js",
            })
        };
        // The canonical app-local asset passes in either
        // spelling, trimmed, with extra keys dropped, not
        // forwarded, and is stored in this platform's spelling:
        // the renderer injection hardcodes `tauri://`, which
        // Windows/Android do not serve (their asset origin is
        // `http://tauri.localhost`), so forwarding it verbatim
        // would fail the import on both mint pages there.
        for spelling in [
            " tauri://localhost/bgutils/botguard.js ",
            "http://tauri.localhost/bgutils/botguard.js",
        ] {
            let ok = validate_bgutils_urls(&urls(spelling)).expect(spelling);
            assert_eq!(
                ok["botguard"],
                default_bgutils_url("botguard"),
                "{spelling}"
            );
            assert!(ok.get("extra").is_none());
        }
        // Spellings that canonicalize to exactly the app-local
        // asset (scheme/host case, the default port, dot
        // segments, backslashes on the special http scheme)
        // fetch that same asset, so they pass and are stored as
        // this platform's spelling of it, never as supplied.
        for spelling in [
            "HTTP://TAURI.LOCALHOST/bgutils/botguard.js",
            "http://tauri.localhost:80/bgutils/botguard.js",
            "http://tauri.localhost/bgutils/./botguard.js",
            "http://tauri.localhost/bgutils/x/../botguard.js",
            "http:\\\\tauri.localhost\\bgutils\\botguard.js",
        ] {
            let ok = validate_bgutils_urls(&urls(spelling)).expect(spelling);
            assert_eq!(
                ok["botguard"],
                default_bgutils_url("botguard"),
                "{spelling}"
            );
        }
        // Same canonicalization on the `tauri://` spelling:
        // scheme case and dot segments fetch the same asset and
        // are stored as this platform's spelling, which is also
        // a spelling the bridge's `isLocalBgutilsUrl` accepts.
        // (Host case is not canonicalized for this non-special
        // scheme, so `tauri://LOCALHOST/...` is refused below.)
        for spelling in [
            "TAURI://localhost/bgutils/botguard.js",
            "tauri://localhost/bgutils/./botguard.js",
            "tauri://localhost/bgutils/x/../botguard.js",
        ] {
            let ok = validate_bgutils_urls(&urls(spelling)).expect(spelling);
            assert_eq!(
                ok["botguard"],
                default_bgutils_url("botguard"),
                "{spelling}"
            );
        }
        // Omitted entirely, the shell injects its vendored
        // asset; an
        // empty object and per-key `null` default the same way,
        // for every module, not just the first.
        let defaulted = validate_bgutils_urls(&Value::Null).expect("null defaults");
        assert_eq!(defaulted["utils"], default_bgutils_url("utils"));
        for omitted in [
            serde_json::json!({}),
            serde_json::json!({"botguard": null, "utils": null, "webpo": null}),
        ] {
            let defaulted = validate_bgutils_urls(&omitted).expect("omitted defaults");
            for key in BGUTILS_KEYS {
                assert_eq!(defaulted[key], default_bgutils_url(key), "{key}");
            }
        }
        // Every key is checked against its own module: a swapped
        // or foreign utils/webpo is refused even with a valid
        // botguard beside it.
        for swapped in [
            serde_json::json!({
                "botguard": "tauri://localhost/bgutils/botguard.js",
                "utils": "tauri://localhost/bgutils/webpo.js",
                "webpo": "tauri://localhost/bgutils/webpo.js",
            }),
            serde_json::json!({
                "botguard": "tauri://localhost/bgutils/botguard.js",
                "utils": "tauri://localhost/bgutils/utils.js",
                "webpo": "tauri://localhost/bgutils/utils.js",
            }),
            serde_json::json!({"utils": "   "}),
            serde_json::json!({"webpo": true}),
            serde_json::json!({"webpo": ["tauri://localhost/bgutils/webpo.js"]}),
        ] {
            assert!(validate_bgutils_urls(&swapped).is_err(), "{swapped}");
        }
        // Anything else would run other or remote code in the
        // isolated session and is refused before enqueueing:
        // the former CDN pin itself, another host or version, a
        // swapped module, a query or credential riding a remote
        // host, a lookalike local asset, or a scheme that loads
        // inline or local files.
        for bad in [
            "https://esm.sh/bgutils-js@4.0.3/botguard",
            "https://example.invalid/botguard.js",
            "https://esm.sh/bgutils-js@4.0.2/botguard",
            "https://esm.sh/bgutils-js/botguard",
            "https://esm.sh/bgutils-js@4.0.3/utils",
            "https://esm.sh/bgutils-js@4.0.3/botguard?x=1",
            "https://esm.sh/bgutils-js@4.0.3/botguard#x",
            "https://user:pass@esm.sh/bgutils-js@4.0.3/botguard",
            "https://esm.sh:8443/bgutils-js@4.0.3/botguard",
            "tauri://localhost/bgutils/utils.js",
            "tauri://localhost/other/botguard.js",
            "asset://localhost/bgutils/botguard.js",
            "ftp://tauri.localhost/bgutils/botguard.js",
            "data:text/javascript,evil()",
            "blob:https://example.invalid/id",
            "file:///etc/passwd",
            "javascript:evil()",
            "http://example.invalid/botguard.js",
            // Near-misses of the local asset: a
            // percent-encoded or doubled path segment, a
            // trailing slash, a lookalike host, and spellings
            // whose canonical form is not the accepted one.
            "https://esm.sh/bgutils-js@4.0.3/%62otguard",
            "https://esm.sh//bgutils-js@4.0.3/botguard",
            "https://esm.sh/bgutils-js@4.0.3/botguard/",
            "https://esm.sh.evil.invalid/bgutils-js@4.0.3/botguard",
            "tauri://localhost/bgutils/%62otguard.js",
            "tauri://LOCALHOST/bgutils/botguard.js",
            "tauri://localhost:443/bgutils/botguard.js",
            "https://tauri.localhost/bgutils/botguard.js",
            "http://tauri.localhost./bgutils/botguard.js",
            // The local asset itself with anything riding on it:
            // a query or fragment (even an empty one), credentials,
            // a non-default port, a doubled slash, path case, or
            // the other module under the Windows/Android spelling.
            // None canonicalizes to the pinned asset, so all are
            // refused rather than trimmed into acceptance.
            "tauri://localhost/bgutils/botguard.js?x=1",
            "tauri://localhost/bgutils/botguard.js#x",
            "tauri://localhost/bgutils/botguard.js?",
            "http://tauri.localhost/bgutils/botguard.js?x=1",
            "http://tauri.localhost/bgutils/botguard.js#x",
            "http://user:pass@tauri.localhost/bgutils/botguard.js",
            "tauri://user:pass@localhost/bgutils/botguard.js",
            "http://tauri.localhost:443/bgutils/botguard.js",
            "tauri://localhost:80/bgutils/botguard.js",
            "tauri://localhost//bgutils/botguard.js",
            "http://tauri.localhost/bgutils//botguard.js",
            "tauri://localhost/bgutils/BOTGUARD.js",
            "http://tauri.localhost/BGUTILS/botguard.js",
            "http://tauri.localhost/bgutils/utils.js",
            "not a url",
            "",
            "   ",
        ] {
            assert!(validate_bgutils_urls(&urls(bad)).is_err(), "{bad}");
        }
        assert!(validate_bgutils_urls(&serde_json::json!([])).is_err());
        // Unbounded extra keys are not a module map, even though
        // a few extras are dropped above.
        let mut many = serde_json::Map::new();
        for index in 0..17 {
            many.insert(format!("extra{index}"), Value::Null);
        }
        assert!(validate_bgutils_urls(&Value::Object(many)).is_err());
        assert!(validate_bgutils_urls(&serde_json::json!({"botguard": 1})).is_err());
        // An overlong value is refused before URL parsing; the
        // pinned asset is about forty bytes and the generate
        // payload cap does not count this value.
        assert!(validate_bgutils_urls(&urls(&"x".repeat(513))).is_err());
        // The refusal never echoes the credential-bearing URL,
        // remote or local.
        for credentialed in [
            "https://user:secret@esm.sh/b.js",
            "http://user:secret@tauri.localhost/bgutils/botguard.js",
        ] {
            let error =
                validate_bgutils_urls(&urls(credentialed)).expect_err("credential URL refused");
            assert!(!error.contains("secret"), "{error}");
        }
        // The initialization script injects the same vendored
        // asset for all three modules as the bridge's host
        // fallback, frozen against repointing. Only the injected
        // line is checked for remote URLs: the embedded bridge
        // source legitimately mentions the old esm.sh pin in its
        // comments, so a whole-script search would fail on
        // prose, not on a live URL.
        let script = bridge_script();
        let injected = script.lines().next().expect("injection line");
        assert_eq!(
            injected,
            format!(
                "window.OpenTubeXHost=Object.freeze({{bgutilsUrls:Object.freeze(\
                 {{\"botguard\":\"{}\",\"utils\":\"{}\",\"webpo\":\"{}\"}})}});",
                default_bgutils_url("botguard"),
                default_bgutils_url("utils"),
                default_bgutils_url("webpo"),
            )
        );
        assert!(!injected.contains("esm.sh"), "{injected}");
        assert!(!injected.contains("https://"), "{injected}");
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
    fn mint_fetch_accepts_only_the_bridge_request_shapes() {
        let headers = serde_json::json!([["content-type", "application/json"]]);
        let att_get = validate_mint_fetch(
            "https://www.youtube.com/youtubei/v1/att/get?prettyPrint=false&alt=json",
            "POST",
            &headers,
            Some("{}".to_string()),
        )
        .expect("att/get shape");
        assert_eq!(att_get.host, "www.youtube.com");
        assert_eq!(att_get.max_response_bytes, 1024 * 1024);
        let generate_it = validate_mint_fetch(
            "https://www.youtube.com/api/jnn/v1/GenerateIT",
            "POST",
            &serde_json::json!([["x-goog-api-key", "key"]]),
            Some("[\"k\",\"response\"]".to_string()),
        )
        .expect("GenerateIT shape");
        assert_eq!(generate_it.max_response_bytes, 512 * 1024);
        let interpreter = validate_mint_fetch(
            "https://www.gstatic.com/botguard/interpreter.js?x=1",
            "GET",
            &serde_json::json!([]),
            None,
        )
        .expect("interpreter shape");
        assert_eq!(interpreter.max_response_bytes, 4 * 1024 * 1024);
        // Every refusal is pre-send, so the shim may fall back,
        // and none echoes the URL or a header value.
        for (url, method, headers, body) in [
            // Off-pin host, suffix lookalike, user-content host.
            (
                "https://evil.example/api/jnn/v1/GenerateIT",
                "POST",
                headers.clone(),
                Some("{}".to_string()),
            ),
            (
                "https://www.youtube.com.evil.example/api/jnn/v1/GenerateIT",
                "POST",
                headers.clone(),
                Some("{}".to_string()),
            ),
            (
                "https://drive.google.com/interpreter.js",
                "GET",
                serde_json::json!([]),
                None,
            ),
            // Right host, wrong shape: another youtubei path, a
            // GenerateIT query, a POST to an interpreter host.
            (
                "https://www.youtube.com/youtubei/v1/player",
                "POST",
                headers.clone(),
                Some("{}".to_string()),
            ),
            (
                "https://www.youtube.com/api/jnn/v1/GenerateIT?x=1",
                "POST",
                headers.clone(),
                Some("{}".to_string()),
            ),
            (
                "https://www.gstatic.com/interpreter.js",
                "POST",
                headers.clone(),
                Some("{}".to_string()),
            ),
            // Plain http, explicit port, credentials, fragment.
            (
                "http://www.youtube.com/api/jnn/v1/GenerateIT",
                "POST",
                headers.clone(),
                Some("{}".to_string()),
            ),
            (
                "https://www.youtube.com:8443/api/jnn/v1/GenerateIT",
                "POST",
                headers.clone(),
                Some("{}".to_string()),
            ),
            (
                "https://user:secret@www.youtube.com/api/jnn/v1/GenerateIT",
                "POST",
                headers.clone(),
                Some("{}".to_string()),
            ),
            // Credential-bearing and duplicate headers, a GET
            // body, and a missing POST body.
            (
                "https://www.youtube.com/api/jnn/v1/GenerateIT",
                "POST",
                serde_json::json!([["cookie", "secret"]]),
                Some("{}".to_string()),
            ),
            (
                "https://www.youtube.com/api/jnn/v1/GenerateIT",
                "POST",
                serde_json::json!([["accept", "*/*"], ["accept", "text/html"]]),
                Some("{}".to_string()),
            ),
            (
                "https://www.gstatic.com/interpreter.js",
                "GET",
                serde_json::json!([]),
                Some("{}".to_string()),
            ),
            (
                "https://www.youtube.com/api/jnn/v1/GenerateIT",
                "POST",
                headers.clone(),
                None,
            ),
        ] {
            let error = match validate_mint_fetch(url, method, &headers, body) {
                Ok(_) => panic!("refused mint fetch"),
                Err(error) => error,
            };
            assert!(error.starts_with(FETCH_UNAVAILABLE), "{error}");
            assert!(!error.contains("secret"), "{error}");
        }
        // The shim forwards https to the command and falls back
        // only on the pre-send refusal or the ACL refusal.
        assert!(MINT_FETCH_SHIM.contains("invoke('po_token_fetch'"));
        assert!(MINT_FETCH_SHIM.contains("po-token/fetch-unavailable"));
        assert!(MINT_FETCH_SHIM.contains("not allowed by ACL"));
        assert!(bridge_script().contains(MINT_FETCH_SHIM));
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
        let script = generate_script(&args, 7);
        assert!(script.contains("window.__poBridge.mintPoToken({"));
        // The quote is escaped inside the JSON payload, not code.
        assert!(script.contains("\\\";evil();//"));
        assert!(!script.contains("\"x\";evil()"));
        // The generation id rides every result, and a synchronous
        // bridge throw settles through the catch, not a timeout.
        assert!(script.contains("{status:'pending',id:7}"));
        assert!(script.contains("{status:'ok',id:7,token:token,"));
        assert!(script.contains("{status:'error',id:7,"));
        assert!(script.contains("Promise.resolve()"));
        let from_attestation = mint_from_attestation_script("a\"b", 8);
        assert!(from_attestation.contains("mintFromAttestation(\"a\\\"b\")"));
        assert!(from_attestation.contains("{status:'pending',id:8}"));
        assert!(from_attestation.contains("Promise.resolve()"));
    }

    #[test]
    fn mint_result_parsing() {
        assert_eq!(parse_mint_result("null", 1), MintPoll::Pending);
        assert_eq!(
            parse_mint_result("\"{\\\"status\\\":\\\"pending\\\",\\\"id\\\":1}\"", 1),
            MintPoll::Pending
        );
        assert_eq!(
            parse_mint_result(
                "\"{\\\"status\\\":\\\"ok\\\",\\\"id\\\":1,\\\"token\\\":\\\"abc\\\",\\\"validForSecs\\\":3600}\"",
                1
            ),
            MintPoll::Done {
                token: Some("abc".to_string()),
                valid_for_secs: 3600.0,
            }
        );
        // A stale slot from an earlier mint, or one with no id,
        // never satisfies this mint's poll.
        assert_eq!(
            parse_mint_result("{\"status\":\"ok\",\"id\":1,\"token\":\"stale\"}", 2),
            MintPoll::Pending
        );
        assert_eq!(
            parse_mint_result("{\"status\":\"ok\",\"token\":\"stale\"}", 1),
            MintPoll::Pending
        );
        // No attestation in the bridge resolves a null token, and
        // an empty token is no token, not a successful mint. A
        // token carrying whitespace or control characters is not
        // a token at all and fails instead of crossing IPC.
        assert_eq!(
            parse_mint_result("{\"status\":\"ok\",\"id\":1,\"token\":null}", 1),
            MintPoll::Done {
                token: None,
                valid_for_secs: 0.0,
            }
        );
        assert_eq!(
            parse_mint_result("{\"status\":\"ok\",\"id\":1,\"token\":\"\"}", 1),
            MintPoll::Done {
                token: None,
                valid_for_secs: 0.0,
            }
        );
        // Not websafe-base64 shaped is not a token either, the
        // bridge's `isPoToken` rule judged again at the slot:
        // standard-base64 characters, padding in the middle or
        // past two, a path, and non-ASCII all fail instead of
        // crossing IPC as a fabricated token.
        for malformed in [
            "  ", "abc def", "abc\ndef", "abc+def", "abc/def", "abc=def", "abc===", "../etc", "é",
        ] {
            let raw = serde_json::json!({"status": "ok", "id": 1, "token": malformed}).to_string();
            assert_eq!(
                parse_mint_result(&raw, 1),
                MintPoll::Failed("PO token minting returned a malformed token".to_string()),
                "{malformed:?}"
            );
        }
        assert_eq!(
            parse_mint_result(
                "{\"status\":\"error\",\"id\":1,\"code\":\"po-token/mint-failed\",\"message\":\"boom\"}",
                1
            ),
            MintPoll::Failed("po-token/mint-failed: boom".to_string())
        );
        // A cause message carrying a module or interpreter URL
        // (dynamic-import failures name the URL) is sanitized
        // before it reaches the caller or a log, control
        // characters cannot forge a second log line, an
        // overlong message is capped, and a code that is not a
        // bridge code is dropped, not echoed.
        assert_eq!(
            parse_mint_result(
                "{\"status\":\"error\",\"id\":1,\"code\":\"po-token/library-missing\",\"message\":\"Could not load bgutils-js: Failed to fetch dynamically imported module: tauri://localhost/bgutils/botguard.js\"}",
                1
            ),
            MintPoll::Failed(
                "po-token/library-missing: Could not load bgutils-js: Failed to fetch \
                 dynamically imported module: <url>"
                    .to_string()
            )
        );
        assert_eq!(
            sanitize_mint_error("failed\nOpenTubeX: forged https://example.invalid/x?k=secret"),
            "failed OpenTubeX: forged <url>"
        );
        let capped = sanitize_mint_error(&"x ".repeat(400));
        assert!(capped.chars().count() <= MAX_ERROR_CHARS + 3, "{capped}");
        assert!(capped.ends_with("..."), "{capped}");
        assert_eq!(
            parse_mint_result(
                "{\"status\":\"error\",\"id\":1,\"code\":\"https://example.invalid/\",\"message\":\"boom\"}",
                1
            ),
            MintPoll::Failed("boom".to_string())
        );
        // Garbage never settles, a bogus lifetime reads as zero,
        // and a huge one is capped instead of attesting forever.
        assert_eq!(parse_mint_result("not json", 1), MintPoll::Pending);
        assert_eq!(
            parse_mint_result(
                "{\"status\":\"ok\",\"id\":1,\"token\":\"t\",\"validForSecs\":-5}",
                1
            ),
            MintPoll::Done {
                token: Some("t".to_string()),
                valid_for_secs: 0.0,
            }
        );
        assert_eq!(
            parse_mint_result(
                "{\"status\":\"ok\",\"id\":1,\"token\":\"t\",\"validForSecs\":1e15}",
                1
            ),
            MintPoll::Done {
                token: Some("t".to_string()),
                valid_for_secs: MAX_VALID_FOR_SECS,
            }
        );
        // An oversized slot value is a failure, never a token
        // forwarded to the renderer.
        let oversized = format!(
            "{{\"status\":\"ok\",\"id\":1,\"token\":\"{}\"}}",
            "t".repeat(MAX_TOKEN_BYTES + 1)
        );
        assert_eq!(
            parse_mint_result(&oversized, 1),
            MintPoll::Failed("PO token minting returned an oversized token".to_string())
        );
        // An oversized raw reply fails before parsing, however
        // valid its prefix: the slot is written by code in the
        // mint window, so its size is not trusted on every poll.
        let oversized_raw = format!(
            "{{\"status\":\"ok\",\"id\":1,\"token\":\"{}\"}}",
            "t".repeat(MAX_RESULT_SLOT_BYTES)
        );
        assert_eq!(
            parse_mint_result(&oversized_raw, 1),
            MintPoll::Failed("PO token minting returned an oversized result".to_string())
        );
        // The poll script judges its caps in the mint window,
        // before serializing: it never stringifies the slot
        // itself (that would allocate a slot-sized string in
        // the webview on every poll, the allocation the cap
        // exists to prevent), an overlong token answers the
        // fixed sentinel, and the message is truncated to its
        // bound before the small extracted object is
        // serialized. The sentinel settles as the same failure,
        // quoted or bare.
        let script = result_slot_script();
        assert!(
            !script.contains("JSON.stringify(window.__poTokenResult"),
            "{script}"
        );
        let token_cap = script
            .find(&format!("t.length>{MAX_TOKEN_BYTES}"))
            .expect("token cap in poll script");
        let serialize = script
            .find("JSON.stringify({")
            .expect("extracted object serialized");
        assert!(token_cap < serialize, "{script}");
        assert!(
            script.contains(&format!("cap(r.message,{MAX_SLOT_MESSAGE_UNITS})")),
            "{script}"
        );
        assert!(script.contains("'oversized'"));
        for sentinel in ["oversized", "\"oversized\""] {
            assert_eq!(
                parse_mint_result(sentinel, 1),
                MintPoll::Failed("PO token minting returned an oversized result".to_string())
            );
        }
        // A bare token-shaped word in a cause message is
        // redacted, not only URL-shaped words.
        let bare = "s".repeat(100);
        assert_eq!(
            sanitize_mint_error(&format!("mint failed {bare}")),
            "mint failed <redacted>"
        );
        // The schemeless spellings leak the same session
        // parameters: protocol-relative and bare-host query
        // words read as URLs, and a short assignment value is
        // redacted at any length.
        assert_eq!(
            sanitize_mint_error("failed //www.youtube.com/s/x?k=secret"),
            "failed <url>"
        );
        assert_eq!(
            sanitize_mint_error("failed www.youtube.com/s/x?k=secret"),
            "failed <url>"
        );
        assert_eq!(
            sanitize_mint_error("failed eacrToken=secret"),
            "failed <redacted>"
        );
        // The same values in their other spellings: userinfo, a
        // bare proxy endpoint, a colon assignment, a local path,
        // and a non-whitespace control character (a terminal
        // escape) are redacted whole, while coded stage prose
        // with a trailing colon and the att/get stage survive.
        for leaked in [
            "failed user:pass@127.0.0.1:8080",
            "failed 127.0.0.1:8080",
            "failed token:secret",
            "failed /home/user/secret",
            "failed C:\\Users\\secret",
            "failed \u{1b}[31mforged",
        ] {
            assert_eq!(
                sanitize_mint_error(leaked),
                "failed <redacted>",
                "{leaked:?}"
            );
        }
        assert_eq!(
            sanitize_mint_error("po-token/challenge-failed: att/get failed with status 403"),
            "po-token/challenge-failed: att/get failed with status 403"
        );
        // A dotted host carrying a path is a URL even with no
        // scheme or query to mark it; its segments can be
        // session values. The att/get stage above has no dot
        // and stays prose.
        assert_eq!(
            sanitize_mint_error("failed www.youtube.com/s/player/abc123"),
            "failed <url>"
        );
        // A fragment carries session values the same way a query
        // does, so the bare-host spelling with one is a URL too,
        // even with no scheme, path, or query to mark it.
        assert_eq!(
            sanitize_mint_error("failed www.youtube.com#session"),
            "failed <url>"
        );
        // A token under the length cap is still a token:
        // token-shaped words redact at 32 websafe characters
        // carrying a digit, edge punctuation aside, while a
        // long prose identifier with no digit survives.
        assert_eq!(
            sanitize_mint_error("failed Ab3dEf6hIjKlMnOpQrStUvWxYz0123456789-_"),
            "failed <redacted>"
        );
        assert_eq!(
            sanitize_mint_error("failed (Ab3dEf6hIjKlMnOpQrStUvWxYz0123456789-_),"),
            "failed <redacted>"
        );
        assert_eq!(
            sanitize_mint_error("failed privateDoNotAccessOrElseTrustedResourceUrlWrappedValue"),
            "failed privateDoNotAccessOrElseTrustedResourceUrlWrappedValue"
        );
        // A bridge code is short; one past the cap is dropped
        // like any other forged code instead of riding into
        // the caller error at slot length, and one at the cap
        // still forwards.
        let at_cap = format!("po-token/{}", "a".repeat(64));
        let raw =
            serde_json::json!({"status": "error", "id": 1, "code": at_cap, "message": "boom"})
                .to_string();
        assert_eq!(
            parse_mint_result(&raw, 1),
            MintPoll::Failed(format!("{at_cap}: boom"))
        );
        let over_cap = format!("po-token/{}", "a".repeat(65));
        let raw =
            serde_json::json!({"status": "error", "id": 1, "code": over_cap, "message": "boom"})
                .to_string();
        assert_eq!(
            parse_mint_result(&raw, 1),
            MintPoll::Failed("boom".to_string())
        );
        // Debug output never carries the token.
        let done = MintPoll::Done {
            token: Some("secret-token".to_string()),
            valid_for_secs: 1.0,
        };
        assert!(!format!("{done:?}").contains("secret-token"));
    }

    #[test]
    fn session_dir_removal_clears_stale_and_never_follows_a_link() {
        let base =
            std::env::temp_dir().join(format!("opentubex-po-token-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        // A stale session tree is removed whole; an absent one
        // is already clean, not an error to retry.
        let session = base.join("po-token-webview");
        std::fs::create_dir_all(session.join("nested")).unwrap();
        std::fs::write(session.join("nested").join("cookies"), "x").unwrap();
        assert!(remove_session_dir(&session));
        assert!(!session.exists());
        assert!(remove_session_dir(&session));
        // A symlink at the session path is unlinked, and what
        // it points at is untouched.
        #[cfg(unix)]
        {
            let target = base.join("elsewhere");
            std::fs::create_dir_all(&target).unwrap();
            std::fs::write(target.join("keep"), "x").unwrap();
            std::os::unix::fs::symlink(&target, &session).unwrap();
            assert!(remove_session_dir(&session));
            assert!(!session.exists());
            assert!(target.join("keep").exists());
        }
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn queue_is_bounded_and_serial() {
        fn no_spawn() -> SyncSender<Job> {
            panic!("a live queue must not respawn its worker")
        }
        let (sender, receiver) = std::sync::mpsc::sync_channel::<Job>(1);
        let mut queue = Some(sender);
        let job = || {
            let (reply, _receiver) = std::sync::mpsc::channel();
            Job::Discard { reply }
        };
        assert!(enqueue_recovering(&mut queue, job(), no_spawn).is_ok());
        // A full queue is backpressure: refused, and the worker
        // is not respawned for it.
        assert_eq!(
            enqueue_recovering(&mut queue, job(), no_spawn),
            Err("PO token queue is full".to_string())
        );
        // A refused job neither displaces the queued one nor
        // wedges the queue: once the worker takes the queued
        // job, the next enqueue succeeds.
        assert!(matches!(receiver.recv(), Ok(Job::Discard { .. })));
        assert!(enqueue_recovering(&mut queue, job(), no_spawn).is_ok());
        assert!(matches!(receiver.recv(), Ok(Job::Discard { .. })));
        // A dead worker (its receiver dropped outside the
        // per-job panic guard) does not fail every later
        // command: one replacement is spawned and the same job
        // is delivered to it.
        drop(receiver);
        let replacement = std::rc::Rc::new(std::cell::RefCell::new(None));
        let spawns = std::rc::Rc::new(std::cell::Cell::new(0));
        let (slot, count) = (replacement.clone(), spawns.clone());
        assert!(enqueue_recovering(&mut queue, job(), move || {
            count.set(count.get() + 1);
            let (sender, receiver) = std::sync::mpsc::sync_channel::<Job>(1);
            *slot.borrow_mut() = Some(receiver);
            sender
        })
        .is_ok());
        assert_eq!(spawns.get(), 1);
        let receiver = replacement.borrow_mut().take().expect("replacement queue");
        assert!(matches!(receiver.recv(), Ok(Job::Discard { .. })));
        // A replacement that is already gone too is the old
        // error after exactly one respawn, never a spawn loop.
        drop(receiver);
        let spawns = std::rc::Rc::new(std::cell::Cell::new(0));
        let count = spawns.clone();
        assert_eq!(
            enqueue_recovering(&mut queue, job(), move || {
                count.set(count.get() + 1);
                std::sync::mpsc::sync_channel::<Job>(1).0
            }),
            Err("PO token worker is gone".to_string())
        );
        assert_eq!(spawns.get(), 1);

        // Jobs reach the one worker in enqueue order, whatever
        // their kind, so a discard queued after a generate can
        // never overtake it and a mint never runs ahead of the
        // attestation it depends on.
        let (sender, receiver) = std::sync::mpsc::sync_channel::<Job>(QUEUE_CAPACITY);
        let mut queue = Some(sender);
        let (reply, _receiver) = std::sync::mpsc::channel();
        let mut args = valid_args();
        args.video_id = "first".to_string();
        assert!(enqueue_recovering(
            &mut queue,
            Job::Generate {
                args: Box::new(args),
                reply,
            },
            no_spawn
        )
        .is_ok());
        let (reply, _receiver) = std::sync::mpsc::channel();
        assert!(enqueue_recovering(
            &mut queue,
            Job::MintFromAttestation {
                video_id: "second".to_string(),
                proxy_url: None,
                reply,
            },
            no_spawn
        )
        .is_ok());
        let (reply, _receiver) = std::sync::mpsc::channel();
        assert!(enqueue_recovering(&mut queue, Job::Discard { reply }, no_spawn).is_ok());
        match receiver.recv() {
            Ok(Job::Generate { args, .. }) => assert_eq!(args.video_id, "first"),
            _ => panic!("generate must come first"),
        }
        match receiver.recv() {
            Ok(Job::MintFromAttestation { video_id, .. }) => assert_eq!(video_id, "second"),
            _ => panic!("mint must come second"),
        }
        assert!(matches!(receiver.recv(), Ok(Job::Discard { .. })));

        // The reply clone kept outside a job answers its caller
        // with the panic error for every job kind, so no caller
        // waits on a reply a panicking job never sends.
        let (reply, answer) = std::sync::mpsc::channel();
        job_reply(&Job::Discard { reply }).send_error("boom".to_string());
        assert_eq!(answer.recv(), Ok(Err("boom".to_string())));
        let (reply, answer) = std::sync::mpsc::channel();
        job_reply(&Job::MintFromAttestation {
            video_id: "v".to_string(),
            proxy_url: None,
            reply,
        })
        .send_error("boom".to_string());
        assert_eq!(answer.recv(), Ok(Err("boom".to_string())));
        let (reply, answer) = std::sync::mpsc::channel();
        job_reply(&Job::Generate {
            args: Box::new(valid_args()),
            reply,
        })
        .send_error("boom".to_string());
        assert_eq!(answer.recv(), Ok(Err("boom".to_string())));

        // A reply wait that times out (worker stuck in a
        // synchronous call) and one whose channel dropped
        // (worker gone) are distinct fixed errors, so a command
        // never hangs waiting for either.
        assert_eq!(
            reply_wait_error(RecvTimeoutError::Timeout),
            "PO token worker did not answer in time"
        );
        assert_eq!(
            reply_wait_error(RecvTimeoutError::Disconnected),
            "PO token worker is gone"
        );
    }
}

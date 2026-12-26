//! Shell commands discovering Google Cast and FCast receivers
//! for the web cast picker and running their sessions: the
//! caller half of `native_media::discover_cast_devices` and
//! `PresentationHost`, which had no Tauri command while the
//! picker could only list both protocols beside DLNA's
//! `cast_discover` session in `lib.rs`.
//!
//! Caller boundary: `lib.rs` registers this module and its
//! five commands in `generate_handler!`. No state needs
//! managing: the one `PresentationHost` lives in this module,
//! so the devices a discovery round remembers are the ones
//! `remote_cast_start` presents to, as the Electron managers
//! keep theirs. The
//! picker invokes `remote_cast_discover` with `{ protocol }`
//! (`google` or `fcast`, its `CastProtocol::id` values, the
//! same strings Electron's `CAST_DISCOVER` takes) and reads
//! the reply with the parser it already uses for DLNA:
//! `[{id, name}]`, empty when nothing answered. A failed
//! browse is an error string, like `cast_discover`, never an
//! empty list dressed up as "no devices found".
//! `remote_cast_start` takes `{ protocol, deviceId, mediaUrl,
//! title }` (the DLNA `cast_start` fields plus the protocol)
//! and answers the host's `{castId, deviceName, status}` or
//! `{error, errorCode}` shape; `remote_cast_status`,
//! `remote_cast_control`, and `remote_cast_stop` take
//! `{ protocol, castId }` (control adds `{ action, value }`)
//! and answer the host's media-state or error shape. A
//! session belongs to the window that started it, so another
//! window's status/control/stop sees it as disconnected, and
//! destroying that window stops its sessions (the host's
//! `stop_owner`, as `castIpc.js` does on `destroyed`) instead
//! of leaving the protocol busy for every other window.
//!
//! While a session plays or buffers, this module also holds
//! the shell power-save inhibitor under
//! `tray::REMOTE_CAST_POWER_SAVE_HOLDER`, as the Electron
//! sessions hold `prevent-app-suspension` (the machine relays
//! the stream, so it must not sleep mid-cast). Every start,
//! status, control, stop, and window-destroy path resyncs
//! the hold from the host's current `power_save_wanted`
//! after the session call, so pause, end, receiver error,
//! stop, and destroy all release it and no path leaves a
//! hold behind; a failed sync is retried on the next
//! session call instead of being recorded as done.
//!
//! Only shell windows may ask (`main` / `window-<n>`, checked
//! like the `po_token` commands), so the isolated mint window
//! cannot probe the LAN. The browse itself is the mDNS query in
//! `native_media`; it runs off the main thread and the host
//! lock is taken only to remember the result, so a three-second
//! browse blocks neither the other protocol nor a session
//! status call. Session calls hold the host lock for their
//! (bounded, socket-timed-out) duration on a blocking thread:
//! a second start then waits and gets the host's busy answer
//! instead of racing the first.
//!
//! The LAN answers are untrusted input, so this boundary caps
//! and cleans them before they are remembered or returned:
//! at most [`MAX_DEVICES`] receivers, deduplicated by id, with
//! bounded control-character-free id/name fields and a private
//! or link-local LAN address and usable port: a spoofed mDNS
//! source must not aim a later start at a loopback service or
//! an internet host. One browse per protocol may run
//! at a time, the caller waits at most [`DISCOVERY_DEADLINE`]
//! for it, and browse errors reach the renderer as a fixed
//! category string, never with the OS error detail (which can
//! carry local addresses) attached.
//!
//! The session commands apply the same boundary discipline in
//! both directions. Inbound, a control action must be one of
//! the six the host implements, with the value shape that
//! action takes (the bounds the web `cast_control_args`
//! already enforces), and a cast id must be short and
//! whitespace-free; anything else is refused before it can
//! queue behind the host lock. At most
//! [`MAX_SESSION_CALLS`] start/status/control/stop calls may be in
//! flight or queued at once, so a renderer flooding them
//! cannot pile up blocking threads behind a slow receiver
//! and delay another window's stop. Outbound, a session reply
//! is rebuilt from the media-state fields the UI reads, with
//! error text passed through only when it is one of the
//! host's own fixed messages: a receiver-supplied playback
//! error (which can echo the media proxy URL and its token,
//! or a LAN address) collapses to a fixed message per error
//! code, like a browse error.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{mpsc, Mutex, OnceLock};
use std::time::Duration;

use serde_json::{json, Value};
use tauri::Manager;

use opentubex_core::chromecast_session::{CastControlValue, CastSource, CastStartRequest};

use crate::native_media::{discover_cast_devices, CastDevice, CastKind, PresentationHost};

/// How long one browse listens, mirroring the Go helper's
/// three-second browse the Electron shell runs.
const DISCOVERY_TIMEOUT: Duration = Duration::from_secs(3);

/// How long the caller waits for a browse, grace included: a
/// browse that somehow outlives its own timeout (a stuck socket
/// call) must not hang the command with it.
const DISCOVERY_DEADLINE: Duration = Duration::from_secs(5);

/// Most receivers one round remembers or returns. A LAN with
/// more answering than this is flooding, not a picker list.
const MAX_DEVICES: usize = 64;

/// Most browse results examined per round, so cleaning a flood
/// of duplicates or junk stays bounded work.
const MAX_SCANNED: usize = 512;

/// Longest accepted id/name/model, in characters, mirroring
/// the bound `native_media` already applies to mDNS answers.
const MAX_FIELD_CHARS: usize = 256;

/// The one presentation host: remembered receivers plus, once
/// start commands land here, its sessions.
fn host() -> &'static Mutex<PresentationHost> {
    static HOST: OnceLock<Mutex<PresentationHost>> = OnceLock::new();
    HOST.get_or_init(|| Mutex::new(PresentationHost::default()))
}

/// Locks the host, recovering a poisoned lock like the DLNA
/// slot in `lib.rs`: honoring the poison would refuse every
/// later discovery and session call for the app's lifetime,
/// and a starting mark the panicking start left set is
/// stale once the lock is free (see `clear_starting`).
fn lock_host() -> std::sync::MutexGuard<'static, PresentationHost> {
    match host().lock() {
        Ok(host) => host,
        Err(poisoned) => {
            let mut host = poisoned.into_inner();
            host.clear_starting();
            host
        }
    }
}

/// Shell windows a renderer command may come from, mirroring
/// `renderer_window` in `attestation_command.rs`; the
/// `po-token` mint window is not one. The numbered form must
/// be canonical (no leading zeros), so `window-01` cannot
/// alias `window-1`'s session owner below.
pub(crate) fn renderer_window(label: &str) -> bool {
    label == "main"
        || label.strip_prefix("window-").is_some_and(|n| {
            !n.is_empty()
                && n.bytes().all(|b| b.is_ascii_digit())
                && (n == "0" || !n.starts_with('0'))
        })
}

/// The picker's protocol id as a receiver kind. DLNA is refused
/// by name: it has its own command and session slot, and
/// answering here would split its remembered devices in two.
/// Anything else is refused without echoing it back.
fn parse_protocol(protocol: &str) -> Result<CastKind, String> {
    // The longest real id is "google"; refuse oversized input
    // without comparing or echoing all of it.
    if protocol.len() > 16 {
        return Err("unknown cast protocol; expected google or fcast".to_string());
    }
    match protocol {
        "google" => Ok(CastKind::Chromecast),
        "fcast" => Ok(CastKind::Fcast),
        "dlna" => Err("DLNA discovery uses cast_discover".to_string()),
        _ => Err("unknown cast protocol; expected google or fcast".to_string()),
    }
}

/// A browse error as the renderer may see it: the fixed
/// category `native_media` prefixes its failures with, and
/// nothing after it, so OS error detail (local addresses,
/// interface names) stays in the shell. Anything unrecognized
/// collapses to one generic failure.
fn browse_error(raw: &str) -> String {
    for category in [
        "cannot open mDNS socket",
        "cannot send mDNS query",
        "cast discovery timed out",
    ] {
        if raw.starts_with(category) {
            return category.to_string();
        }
    }
    "cast discovery failed".to_string()
}

/// One text field from the LAN as the picker may show it:
/// present, bounded, and free of control characters (a name
/// is rendered, and an id is matched against later).
fn clean_field(field: &str) -> bool {
    !field.is_empty()
        && field.chars().count() <= MAX_FIELD_CHARS
        && !field.chars().any(char::is_control)
}

/// The receivers a round may remember and return: this
/// protocol only, a private or link-local LAN address (the
/// only places an mDNS answer can really come from; loopback,
/// `0.0.0.0/8`, public, and reserved sources are spoofs or
/// junk, and remembering one would let a start connect the
/// shell to a local service or internet host at the SRV port
/// the answer named) and usable port, clean bounded fields,
/// first answer per id, at most
/// [`MAX_DEVICES`] of them. A bad model string is dropped
/// rather than losing an otherwise usable receiver; the
/// model is not part of the picker reply.
fn sanitize(kind: CastKind, devices: Vec<CastDevice>) -> Vec<CastDevice> {
    let mut kept: Vec<CastDevice> = Vec::new();
    for mut device in devices.into_iter().take(MAX_SCANNED) {
        if kept.len() >= MAX_DEVICES {
            break;
        }
        if device.kind != kind
            || device.port == 0
            || !(device.address.is_private() || device.address.is_link_local())
            || !clean_field(&device.id)
            || !clean_field(&device.name)
            || kept.iter().any(|known| known.id == device.id)
        {
            continue;
        }
        if device
            .model
            .as_deref()
            .is_some_and(|model| !clean_field(model))
        {
            device.model = None;
        }
        kept.push(device);
    }
    kept
}

/// Remembers one cleaned round, replacing this protocol's
/// previous receivers, and returns the picker list.
fn remember(kind: CastKind, devices: Vec<CastDevice>) -> Result<Value, String> {
    Ok(lock_host().register_devices(kind, sanitize(kind, devices)))
}

/// One discovery round: browse, then remember what answered.
/// A failed browse leaves the previously remembered devices in
/// place; only a completed round replaces them.
fn discover_with(
    kind: CastKind,
    browse: impl FnOnce(CastKind) -> Result<Vec<CastDevice>, String>,
) -> Result<Value, String> {
    let devices = browse(kind).map_err(|raw| browse_error(&raw))?;
    remember(kind, devices)
}

/// The one running browse per protocol. Holding the slot in
/// the browse thread means a browse that outlives the caller
/// deadline still occupies its slot until it really ends, so
/// repeated calls cannot pile up stuck browses or LAN queries.
struct DiscoverySlot(&'static AtomicBool);

impl DiscoverySlot {
    fn try_acquire(kind: CastKind) -> Option<Self> {
        static RUNNING: [AtomicBool; 2] = [AtomicBool::new(false), AtomicBool::new(false)];
        let slot = &RUNNING[match kind {
            CastKind::Chromecast => 0,
            CastKind::Fcast => 1,
        }];
        slot.compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .ok()
            .map(|_| Self(slot))
    }
}

impl Drop for DiscoverySlot {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

/// Runs one browse on its own thread and waits at most
/// `deadline` for it. On timeout the caller gets an error
/// instead of hanging; the thread keeps its slot (above)
/// until the browse itself ends.
fn browse_before_deadline(
    kind: CastKind,
    slot: DiscoverySlot,
    deadline: Duration,
    browse: impl FnOnce(CastKind) -> Result<Vec<CastDevice>, String> + Send + 'static,
) -> Result<Vec<CastDevice>, String> {
    let (sender, receiver) = mpsc::channel();
    // A failed spawn is a failed browse, not a panic in the
    // blocking thread; the slot frees with the closure.
    std::thread::Builder::new()
        .spawn(move || {
            let _slot = slot;
            let _ = sender.send(browse(kind));
        })
        .map_err(|_| "cast discovery failed".to_string())?;
    receiver
        .recv_timeout(deadline)
        .map_err(|_| "cast discovery timed out".to_string())?
}

/// Discovers Google Cast (`google`) or FCast (`fcast`)
/// receivers on the local network (mDNS, about three seconds)
/// and remembers them for a later start. Returns
/// `[{id, name}]` sorted by name; an empty list means nothing
/// answered, which is reported as-is.
#[tauri::command]
pub async fn remote_cast_discover(
    window: tauri::WebviewWindow,
    protocol: String,
) -> Result<Value, String> {
    if !renderer_window(window.label()) {
        return Err("unknown window".to_string());
    }
    let kind = parse_protocol(&protocol)?;
    let Some(slot) = DiscoverySlot::try_acquire(kind) else {
        return Err("cast discovery already in progress".to_string());
    };
    tauri::async_runtime::spawn_blocking(move || {
        discover_with(kind, move |kind| {
            browse_before_deadline(kind, slot, DISCOVERY_DEADLINE, |kind| {
                discover_cast_devices(kind, DISCOVERY_TIMEOUT)
            })
        })
    })
    .await
    .map_err(|_| "cast discovery failed".to_string())?
}

/// Longest accepted media URL. The host accepts far longer
/// inline manifests, but this command only ever carries the
/// progressive MP4 URL the picker selected.
const MAX_MEDIA_URL_CHARS: usize = 16_384;

/// The session owner a window label maps to: `main` is 0 and
/// `window-<n>` is `n + 1`, so no two shell windows share an
/// owner and one window cannot stop another's session.
fn owner_id(label: &str) -> Option<u64> {
    if label == "main" {
        return Some(0);
    }
    if !renderer_window(label) {
        return None;
    }
    label
        .strip_prefix("window-")
        .and_then(|n| n.parse::<u64>().ok())
        .and_then(|n| n.checked_add(1))
}

/// The protocol a session command may run. DLNA keeps its own
/// commands and session slot, refused by name like discovery.
fn parse_session_protocol(protocol: &str) -> Result<CastKind, String> {
    if protocol == "dlna" {
        return Err("DLNA casting uses cast_start and cast_stop".to_string());
    }
    parse_protocol(protocol)
}

/// The start request the picker fields build: the progressive
/// MP4 it selected, from the beginning, playing at normal
/// rate, no captions (the host refuses those anyway). Fields
/// are bounded here so a renderer cannot hand the host an
/// unbounded string; the host still validates the device,
/// source, and title itself. Errors never echo the input.
fn start_request(
    device_id: String,
    media_url: String,
    title: String,
) -> Result<CastStartRequest, String> {
    if !clean_field(&device_id)
        || media_url.chars().count() > MAX_MEDIA_URL_CHARS
        || media_url
            .chars()
            .any(|c| c.is_control() || c.is_whitespace())
        || title.chars().count() > 500
        || title.chars().any(char::is_control)
    {
        return Err("invalid cast start request".to_string());
    }
    Ok(CastStartRequest {
        device_id: Some(device_id),
        source: Some(CastSource {
            content_type: "video/mp4".to_string(),
            url: Some(media_url),
        }),
        title: Some(title),
        start_seconds: 0.0,
        paused: Some(false),
        playback_rate: 1.0,
        captions: None,
        caption_index: None,
        is_live: false,
    })
}

/// One control from the renderer, validated at the boundary:
/// only the six actions the host implements, each with the
/// value shape it takes, mirroring the web
/// `cast_control_args` bounds and the host's own checks (the
/// host still bounds `caption` by the session's track count
/// and refuses it for FCast). Refusing here keeps junk from
/// queueing behind the host lock, and the refusal never echoes
/// the action or value back.
fn control_request(action: &str, value: Option<Value>) -> Result<CastControlValue, String> {
    let invalid = || "invalid cast control".to_string();
    let number = match &value {
        Some(Value::Number(number)) => number.as_f64(),
        _ => None,
    };
    match action {
        "play" | "pause" if matches!(value, None | Some(Value::Null)) => Ok(CastControlValue::None),
        "seek" => number
            .filter(|seconds| seconds.is_finite() && *seconds >= 0.0)
            .map(CastControlValue::Number)
            .ok_or_else(invalid),
        "volume" => number
            .filter(|level| (0.0..=1.0).contains(level))
            .map(CastControlValue::Number)
            .ok_or_else(invalid),
        "mute" => match value {
            Some(Value::Bool(muted)) => Ok(CastControlValue::Bool(muted)),
            _ => Err(invalid()),
        },
        "caption" => number
            .filter(|track| {
                track.is_finite()
                    && *track >= 0.0
                    && *track <= i64::MAX as f64
                    && track.fract() == 0.0
            })
            .map(CastControlValue::Number)
            .ok_or_else(invalid),
        _ => Err(invalid()),
    }
}

/// A cast id as the host issued it: short (the web control
/// bound), whitespace- and control-free. The host still
/// matches it exactly against the owner's session; this only
/// keeps junk from queueing behind the host lock.
fn clean_cast_id(cast_id: &str) -> Result<(), String> {
    if cast_id.len() <= 128 && !cast_id.chars().any(char::is_whitespace) && clean_field(cast_id) {
        Ok(())
    } else {
        Err("invalid cast id".to_string())
    }
}

/// Most start/status/control/stop calls in flight or queued
/// behind the host lock at once. The UI runs one at a time; this
/// leaves headroom for both protocols and windows while
/// bounding the blocking threads a flooding renderer can
/// stack up behind a receiver that takes seconds to answer.
const MAX_SESSION_CALLS: usize = 8;

/// One admitted session call, held inside its blocking thread
/// until the host answers, like [`DiscoverySlot`].
struct SessionCall(&'static AtomicUsize);

impl SessionCall {
    fn try_acquire() -> Option<Self> {
        static RUNNING: AtomicUsize = AtomicUsize::new(0);
        loop {
            let running = RUNNING.load(Ordering::Acquire);
            if running >= MAX_SESSION_CALLS {
                return None;
            }
            if RUNNING
                .compare_exchange(running, running + 1, Ordering::AcqRel, Ordering::Acquire)
                .is_ok()
            {
                return Some(Self(&RUNNING));
            }
        }
    }
}

impl Drop for SessionCall {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

/// The host's own fixed session error messages, the only error
/// text a session reply may carry to the renderer.
const SESSION_ERROR_MESSAGES: [&str; 19] = [
    "Another window is already casting",
    "Invalid Cast device or media",
    "Invalid Cast subtitles",
    "Cast session is unavailable",
    "FCast session is unavailable",
    "Invalid Cast seek position",
    "Invalid Cast volume",
    "Invalid Cast mute state",
    "Invalid Cast subtitle track",
    "Unsupported Cast control",
    "Invalid FCast seek position",
    "Invalid FCast volume",
    "Invalid FCast mute state",
    "Unsupported FCast control",
    "Chromecast disconnected",
    "Cast device disconnected",
    "Cast device did not respond",
    "FCast receiver disconnected",
    "FCast message is too large",
];

/// The error codes a session reply may carry; anything else
/// is dropped rather than passed through.
const SESSION_ERROR_CODES: [&str; 7] = [
    "CAST_BUSY",
    "CAST_DISCONNECTED",
    "CAST_INVALID_REQUEST",
    "CAST_INVALID_SUBTITLES",
    "CAST_TIMEOUT",
    "CAST_LOAD_FAILED",
    "CAST_LAUNCH_FAILED",
];

/// A session reply as the renderer may see it, rebuilt from
/// the media-state fields the UI reads with their expected
/// types. Error text passes only when it is one of the
/// host's fixed messages above; a receiver-supplied playback
/// error, which can echo the media proxy URL (and its token)
/// or a LAN address, collapses to a fixed message for its
/// code. A reply that is not an object at all reads as
/// disconnected, never as success.
fn sanitize_session_reply(reply: Value) -> Value {
    let Value::Object(fields) = reply else {
        return json!({"connected": false});
    };
    let mut clean = serde_json::Map::new();
    for key in ["connected", "paused", "buffering", "ended", "muted"] {
        if let Some(flag) = fields.get(key).and_then(Value::as_bool) {
            clean.insert(key.to_string(), json!(flag));
        }
    }
    for key in ["currentTime", "duration", "volume"] {
        if let Some(number) = fields
            .get(key)
            .and_then(Value::as_f64)
            .filter(|number| number.is_finite())
        {
            clean.insert(key.to_string(), json!(number));
        }
    }
    if let Some(tracks) = fields.get("activeTrackIds").and_then(Value::as_array) {
        let tracks: Vec<Value> = tracks
            .iter()
            .take(128)
            .filter_map(Value::as_i64)
            .map(|track| json!(track))
            .collect();
        clean.insert("activeTrackIds".to_string(), Value::Array(tracks));
    }
    let code = fields
        .get("errorCode")
        .and_then(Value::as_str)
        .filter(|code| SESSION_ERROR_CODES.contains(code));
    if let Some(error) = fields.get("error") {
        if !error.is_null() {
            let message = error
                .as_str()
                .filter(|message| SESSION_ERROR_MESSAGES.contains(message))
                .unwrap_or(match code {
                    Some("CAST_LOAD_FAILED") => "Cast playback failed",
                    Some("CAST_LAUNCH_FAILED") => "Cast launch failed",
                    Some("CAST_TIMEOUT") => "Cast device did not respond",
                    Some("CAST_DISCONNECTED") => "Cast session is unavailable",
                    _ => "Cast session failed",
                });
            clean.insert("error".to_string(), json!(message));
        }
    }
    if let Some(code) = code {
        clean.insert("errorCode".to_string(), json!(code));
    }
    Value::Object(clean)
}

/// A start reply as the renderer may see it: the session
/// error discipline above (a receiver load error can echo the
/// media proxy URL and its token, exactly as in a status
/// reply), plus the issued cast id, the remembered device
/// name, and the sanitized initial status. Anything else the
/// host put in the reply stays in the shell.
fn sanitize_start_reply(reply: Value) -> Value {
    let Value::Object(fields) = &reply else {
        return json!({"error": "Cast session failed"});
    };
    let mut clean = match sanitize_session_reply(reply.clone()) {
        Value::Object(clean) => clean,
        _ => serde_json::Map::new(),
    };
    if let Some(cast_id) = fields
        .get("castId")
        .and_then(Value::as_str)
        .filter(|id| id.len() <= 128 && clean_field(id))
    {
        clean.insert("castId".to_string(), json!(cast_id));
    }
    if let Some(name) = fields
        .get("deviceName")
        .and_then(Value::as_str)
        .filter(|name| clean_field(name))
    {
        clean.insert("deviceName".to_string(), json!(name));
    }
    if let Some(status) = fields.get("status") {
        clean.insert("status".to_string(), sanitize_session_reply(status.clone()));
    }
    Value::Object(clean)
}

/// The cast power-save hold as last successfully applied.
/// Only transitions touch the inhibitor, so status polling
/// does not dispatch to the main thread on every call; a
/// failed transition is not recorded, so the next session
/// call retries it instead of leaking or missing the hold.
#[derive(Default)]
#[cfg_attr(any(target_os = "android", target_os = "ios"), allow(dead_code))]
struct CastHoldSync {
    held: bool,
}

#[cfg_attr(any(target_os = "android", target_os = "ios"), allow(dead_code))]
impl CastHoldSync {
    /// The transition to apply for `wanted`, if it differs
    /// from the hold already in force.
    fn plan(&self, wanted: bool) -> Option<bool> {
        (wanted != self.held).then_some(wanted)
    }

    fn record(&mut self, wanted: bool, applied: bool) {
        if applied {
            self.held = wanted;
        }
    }
}

#[cfg_attr(any(target_os = "android", target_os = "ios"), allow(dead_code))]
fn cast_hold() -> &'static Mutex<CastHoldSync> {
    static HOLD: OnceLock<Mutex<CastHoldSync>> = OnceLock::new();
    HOLD.get_or_init(|| Mutex::new(CastHoldSync::default()))
}

/// Resyncs the cast power-save hold with the sessions as
/// they stand now. The wanted state is re-read from the
/// host under the sync lock, never taken from the caller's
/// reply, so two session calls finishing out of order
/// cannot leave a stale hold: the last sync always matches
/// the host. A host lock that cannot be taken reads as
/// nothing wanted, releasing rather than leaking. Runs on
/// the caller's blocking thread; the inhibitor transition
/// itself hops to the main thread in `tray`.
fn sync_cast_power_save(app: &tauri::AppHandle) {
    // No inhibitor exists on mobile (the tray blocker is
    // desktop only); skipping keeps status polling from
    // dispatching a transition that can only fail.
    #[cfg(any(target_os = "android", target_os = "ios"))]
    let _ = app;
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        // One bool: recover a poisoned lock instead of
        // never syncing the hold again.
        let mut hold = cast_hold()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let wanted = with_host(|host| host.power_save_wanted()).unwrap_or(false);
        let Some(wanted) = hold.plan(wanted) else {
            return;
        };
        let applied = crate::tray::cast_power_save_sync(
            app,
            crate::tray::REMOTE_CAST_POWER_SAVE_HOLDER,
            wanted,
        )
        .is_ok();
        hold.record(wanted, applied);
    }
}

/// Runs one validated status/control/stop call against the
/// host: admitted under [`MAX_SESSION_CALLS`], serialized on
/// the host lock on a blocking thread, and answered with the
/// sanitized reply. The power-save hold resyncs after the
/// call whatever it answered, so a pause, an ended or
/// errored receiver, and a stop all release it.
async fn run_session_call(
    app: tauri::AppHandle,
    call: impl FnOnce(&mut PresentationHost) -> Value + Send + 'static,
    failure: &'static str,
) -> Result<Value, String> {
    let Some(guard) = SessionCall::try_acquire() else {
        return Err("cast session busy".to_string());
    };
    tauri::async_runtime::spawn_blocking(move || {
        let _guard = guard;
        let reply = with_host(call);
        sync_cast_power_save(&app);
        reply
    })
    .await
    .map_err(|_| failure.to_string())?
    .map(sanitize_session_reply)
}

/// Runs one session call against the one host. The lock is
/// held for the call, so session calls serialize instead of
/// racing the host's per-protocol slot.
fn with_host<T>(call: impl FnOnce(&mut PresentationHost) -> T) -> Result<T, String> {
    Ok(call(&mut lock_host()))
}

/// Window labels already carrying the destroy hook below, so
/// repeated starts from one window register it once. A label
/// leaves the set when its window is destroyed, so a later
/// window reusing the label is watched again.
fn watched() -> &'static Mutex<Vec<String>> {
    static WATCHED: OnceLock<Mutex<Vec<String>>> = OnceLock::new();
    WATCHED.get_or_init(|| Mutex::new(Vec::new()))
}

/// Claims the destroy hook for `label`: true only for the
/// first claim until [`release_watch`] runs.
fn claim_watch(label: &str) -> bool {
    // Plain labels: recover a poisoned lock instead of
    // never watching another window's destroy again.
    let mut watched = watched()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if watched.iter().any(|known| known == label) {
        return false;
    }
    watched.push(label.to_string());
    true
}

fn release_watch(label: &str) {
    watched()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .retain(|known| known != label);
}

/// Stops `owner`'s sessions when its window is destroyed, as
/// `castIpc.js` does on `destroyed`; without this the host
/// keeps the protocol busy for every other window until the
/// receiver itself closes. Registered before the start runs,
/// so a window destroyed mid-start still stops the session
/// the start goes on to create: the stop waits on the host
/// lock the start holds, then finds it. The stop itself runs
/// off the event thread, since it talks to the receiver.
fn watch_window(window: &tauri::WebviewWindow, owner: u64) {
    let label = window.label().to_string();
    if !claim_watch(&label) {
        return;
    }
    let app = window.app_handle().clone();
    window.on_window_event(move |event| {
        if matches!(event, tauri::WindowEvent::Destroyed) {
            release_watch(&label);
            let app = app.clone();
            // A failed spawn leaves the session for the
            // receiver to close; panicking in the window
            // event handler would take the app with it.
            let spawned = std::thread::Builder::new().spawn(move || {
                let _ = with_host(|host| host.stop_owner(owner));
                // The destroyed window's sessions are stopped;
                // release the hold unless another window's
                // session still wants it.
                sync_cast_power_save(&app);
            });
            if let Err(error) = spawned {
                eprintln!("OpenTubeX: cannot stop cast of destroyed window: {error}");
            }
        }
    });
}

/// Starts casting `media_url` to a receiver `remote_cast_discover`
/// remembered for `protocol` (`google`/`fcast`). Answers
/// `{castId, deviceName, status}`, or the host's
/// `{error, errorCode}` when the device is unknown, the
/// protocol is already casting, or the receiver refuses.
#[tauri::command]
pub async fn remote_cast_start(
    window: tauri::WebviewWindow,
    protocol: String,
    device_id: String,
    media_url: String,
    title: String,
) -> Result<Value, String> {
    let owner = owner_id(window.label()).ok_or_else(|| "unknown window".to_string())?;
    let kind = parse_session_protocol(&protocol)?;
    let request = start_request(device_id, media_url, title)?;
    // Starts queue behind the host lock like the other session
    // calls, so they share their cap: a flooding renderer must
    // not stack unbounded blocking threads (each holding its
    // media URL) behind a slow receiver.
    let Some(guard) = SessionCall::try_acquire() else {
        return Err("cast session busy".to_string());
    };
    watch_window(&window, owner);
    let app = window.app_handle().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let _guard = guard;
        let reply = with_host(|host| host.start(owner, kind, &request, &mut |_| {}));
        // A started session takes the hold; a refused or
        // failed start leaves it exactly as the surviving
        // sessions want it.
        sync_cast_power_save(&app);
        reply
    })
    .await
    .map_err(|_| "cast start failed".to_string())
    .and_then(|reply| reply.map(sanitize_start_reply))
}

/// The media state of this window's `protocol` session, or
/// `{connected: false}` when it has none under `cast_id`.
#[tauri::command]
pub async fn remote_cast_status(
    window: tauri::WebviewWindow,
    protocol: String,
    cast_id: String,
) -> Result<Value, String> {
    let owner = owner_id(window.label()).ok_or_else(|| "unknown window".to_string())?;
    let kind = parse_session_protocol(&protocol)?;
    clean_cast_id(&cast_id)?;
    run_session_call(
        window.app_handle().clone(),
        move |host| host.status(owner, kind, &cast_id),
        "cast status failed",
    )
    .await
}

/// One control (`play`, `pause`, `seek`, `volume`, `mute`,
/// `caption`) on this window's `protocol` session, answering
/// the media state or the host's `{error, errorCode}`.
#[tauri::command]
pub async fn remote_cast_control(
    window: tauri::WebviewWindow,
    protocol: String,
    cast_id: String,
    action: String,
    value: Option<Value>,
) -> Result<Value, String> {
    let owner = owner_id(window.label()).ok_or_else(|| "unknown window".to_string())?;
    let kind = parse_session_protocol(&protocol)?;
    clean_cast_id(&cast_id)?;
    let value = control_request(&action, value)?;
    run_session_call(
        window.app_handle().clone(),
        move |host| host.control(owner, kind, &cast_id, &action, value),
        "cast control failed",
    )
    .await
}

/// Stops this window's `protocol` session and its media proxy,
/// answering the last media state with `connected: false`;
/// no such session answers `{connected: false}` as-is.
#[tauri::command]
pub async fn remote_cast_stop(
    window: tauri::WebviewWindow,
    protocol: String,
    cast_id: String,
) -> Result<Value, String> {
    let owner = owner_id(window.label()).ok_or_else(|| "unknown window".to_string())?;
    let kind = parse_session_protocol(&protocol)?;
    clean_cast_id(&cast_id)?;
    run_session_call(
        window.app_handle().clone(),
        move |host| host.stop(owner, kind, &cast_id),
        "cast stop failed",
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::net::Ipv4Addr;

    fn device(kind: CastKind, id: &str, name: &str) -> CastDevice {
        CastDevice {
            kind,
            id: id.to_string(),
            name: name.to_string(),
            address: Ipv4Addr::new(192, 168, 1, 20),
            port: 8009,
            model: None,
        }
    }

    #[test]
    fn only_shell_windows_may_ask() {
        assert!(renderer_window("main"));
        assert!(renderer_window("window-2"));
        assert!(renderer_window("window-0"));
        assert!(!renderer_window("po-token"));
        assert!(!renderer_window("window-"));
        assert!(!renderer_window("window-x"));
        // A leading zero would alias another window's owner.
        assert!(!renderer_window("window-01"));
        assert!(!renderer_window(""));
    }

    #[test]
    fn picker_protocol_ids_parse_and_others_refuse() {
        assert_eq!(parse_protocol("google").unwrap(), CastKind::Chromecast);
        assert_eq!(parse_protocol("fcast").unwrap(), CastKind::Fcast);
        // DLNA keeps its own command; case variants and junk are
        // refused, and the refusal does not echo the input.
        assert_eq!(
            parse_protocol("dlna").unwrap_err(),
            "DLNA discovery uses cast_discover"
        );
        for protocol in ["Google", "chromecast", "", "google "] {
            assert_eq!(
                parse_protocol(protocol).unwrap_err(),
                "unknown cast protocol; expected google or fcast"
            );
        }
        // Oversized input is refused the same way, not echoed.
        assert_eq!(
            parse_protocol(&"g".repeat(1000)).unwrap_err(),
            "unknown cast protocol; expected google or fcast"
        );
    }

    #[test]
    fn browse_errors_keep_the_category_and_drop_the_detail() {
        assert_eq!(
            browse_error("cannot open mDNS socket: Address in use (os error 98)"),
            "cannot open mDNS socket"
        );
        assert_eq!(
            browse_error("cannot send mDNS query: Network unreachable"),
            "cannot send mDNS query"
        );
        // Unrecognized failures collapse instead of passing
        // addresses or other detail to the renderer.
        assert_eq!(
            browse_error("connect 192.168.1.20:8009 refused"),
            "cast discovery failed"
        );
        let error = discover_with(CastKind::Fcast, |_| {
            Err("cannot open mDNS socket: 192.168.1.20".to_string())
        })
        .unwrap_err();
        assert_eq!(error, "cannot open mDNS socket");
    }

    #[test]
    fn sanitize_dedupes_caps_and_drops_unusable_receivers() {
        let kind = CastKind::Fcast;
        let mut junk = vec![
            device(kind, "receiver-1", "Bedroom"),
            // Same id again: the first answer wins, so the
            // picker list cannot carry duplicates the
            // remembered map would silently collapse.
            device(kind, "receiver-1", "Bedroom clone"),
            device(CastKind::Chromecast, "receiver-2", "Wrong protocol"),
            device(kind, "", "No id"),
            device(kind, "receiver-3", ""),
            device(kind, "receiver-4", "Bad\nname"),
            device(kind, &"x".repeat(MAX_FIELD_CHARS + 1), "Oversized id"),
            device(kind, "receiver-5", &"y".repeat(MAX_FIELD_CHARS + 1)),
        ];
        let mut no_port = device(kind, "receiver-6", "No port");
        no_port.port = 0;
        junk.push(no_port);
        // Only private or link-local sources are LAN receivers:
        // unspecified, broadcast, and multicast are unusable,
        // and loopback, 0.0.0.0/8 (which reaches loopback on
        // Linux), public, CGNAT, and documentation sources are
        // spoofed or junk answers a start must never connect
        // to at the port they named.
        for (n, address) in [
            Ipv4Addr::UNSPECIFIED,
            Ipv4Addr::BROADCAST,
            Ipv4Addr::new(224, 0, 0, 251),
            Ipv4Addr::LOCALHOST,
            Ipv4Addr::new(0, 1, 2, 3),
            Ipv4Addr::new(8, 8, 8, 8),
            Ipv4Addr::new(100, 64, 1, 1),
            Ipv4Addr::new(192, 0, 2, 1),
        ]
        .into_iter()
        .enumerate()
        {
            let mut unusable = device(kind, &format!("spoof-{n}"), "Unusable address");
            unusable.address = address;
            junk.push(unusable);
        }
        let mut bad_model = device(kind, "receiver-8", "Kitchen");
        bad_model.model = Some("bad\u{7}model".to_string());
        junk.push(bad_model);
        // A link-local receiver (no DHCP on the segment) is
        // still a real LAN answer and stays.
        let mut link_local = device(kind, "receiver-9", "Hallway");
        link_local.address = Ipv4Addr::new(169, 254, 1, 20);
        junk.push(link_local);

        let kept = sanitize(kind, junk);
        let ids: Vec<&str> = kept.iter().map(|device| device.id.as_str()).collect();
        assert_eq!(ids, ["receiver-1", "receiver-8", "receiver-9"]);
        assert_eq!(kept[0].name, "Bedroom");
        assert_eq!(kept[1].model, None);

        // A flood is capped, keeping the first answers.
        let flood: Vec<CastDevice> = (0..MAX_DEVICES * 3)
            .map(|n| device(kind, &format!("receiver-{n}"), "Flood"))
            .collect();
        let kept = sanitize(kind, flood);
        assert_eq!(kept.len(), MAX_DEVICES);
        assert_eq!(kept[0].id, "receiver-0");
    }

    #[test]
    fn a_stuck_browse_times_out_and_holds_its_slot() {
        let slot = DiscoverySlot::try_acquire(CastKind::Fcast).expect("slot free");
        let (release, released) = mpsc::channel::<()>();
        let error = browse_before_deadline(
            CastKind::Fcast,
            slot,
            Duration::from_millis(50),
            move |_| {
                // Blocked until the test releases it, so the
                // deadline must fire first however fast this
                // machine is.
                let _ = released.recv();
                Ok(Vec::new())
            },
        )
        .unwrap_err();
        assert_eq!(error, "cast discovery timed out");
        // The stuck browse still holds the protocol's slot;
        // the other protocol is unaffected.
        assert!(DiscoverySlot::try_acquire(CastKind::Fcast).is_none());
        assert!(DiscoverySlot::try_acquire(CastKind::Chromecast).is_some());
        drop(release);
        // Once it ends, the slot frees for the next round.
        for _ in 0..200 {
            if DiscoverySlot::try_acquire(CastKind::Fcast).is_some() {
                return;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        panic!("slot never freed after the browse ended");
    }

    #[test]
    fn discovery_reply_is_the_picker_shape_and_replaces_remembered() {
        // The shape `cast_options_from_discover` in the web crate
        // parses: an array of {id, name}, sorted by name.
        let reply = discover_with(CastKind::Fcast, |kind| {
            Ok(vec![
                device(kind, "receiver-2", "Kitchen"),
                device(kind, "receiver-1", "Bedroom"),
            ])
        })
        .unwrap();
        assert_eq!(
            reply,
            json!([
                {"id": "receiver-1", "name": "Bedroom"},
                {"id": "receiver-2", "name": "Kitchen"},
            ])
        );

        // A completed round with nothing answering is an empty
        // list, and it replaces what was remembered.
        let reply = discover_with(CastKind::Fcast, |_| Ok(Vec::new())).unwrap();
        assert_eq!(reply, json!([]));

        // A failed browse is an error, not an empty list, and
        // the other protocol's remembered devices survive it.
        discover_with(CastKind::Chromecast, |kind| {
            Ok(vec![device(kind, "receiver-9", "Living room")])
        })
        .unwrap();
        let error = discover_with(CastKind::Chromecast, |_| {
            Err("cannot open mDNS socket".to_string())
        })
        .unwrap_err();
        assert_eq!(error, "cannot open mDNS socket");
        let reply = discover_with(CastKind::Chromecast, |kind| {
            Ok(vec![device(kind, "receiver-9", "Living room")])
        })
        .unwrap();
        assert_eq!(reply, json!([{"id": "receiver-9", "name": "Living room"}]));
    }
    #[test]
    fn session_owners_are_per_window() {
        assert_eq!(owner_id("main"), Some(0));
        assert_eq!(owner_id("window-0"), Some(1));
        assert_eq!(owner_id("window-2"), Some(3));
        // The mint window and junk labels own nothing, and a
        // leading zero does not alias `window-1`'s owner.
        for label in ["po-token", "window-", "window-x", "window-01", ""] {
            assert_eq!(owner_id(label), None, "{label}");
        }
        // DLNA sessions keep their own commands, by name.
        assert_eq!(
            parse_session_protocol("dlna").unwrap_err(),
            "DLNA casting uses cast_start and cast_stop"
        );
        assert_eq!(
            parse_session_protocol("google").unwrap(),
            CastKind::Chromecast
        );
        assert_eq!(parse_session_protocol("fcast").unwrap(), CastKind::Fcast);
    }

    #[test]
    fn destroy_hook_is_claimed_once_per_window_label() {
        // A label no other test claims, since the set is
        // process-wide like the host.
        let label = "window-987654";
        assert!(claim_watch(label));
        // Repeated starts from the same window do not stack
        // another hook on it.
        assert!(!claim_watch(label));
        release_watch(label);
        // After destruction the label can be reused by a new
        // window, which must be watched again.
        assert!(claim_watch(label));
        release_watch(label);
    }

    #[test]
    fn start_request_bounds_its_fields() {
        let request = start_request(
            "receiver-1".to_string(),
            "https://example.com/video.mp4".to_string(),
            "Title".to_string(),
        )
        .unwrap();
        assert_eq!(request.device_id.as_deref(), Some("receiver-1"));
        let source = request.source.unwrap();
        assert_eq!(source.content_type, "video/mp4");
        assert_eq!(source.url.as_deref(), Some("https://example.com/video.mp4"));
        assert_eq!(request.paused, Some(false));
        // Oversized or control-bearing fields refuse without
        // echoing them; the host validates the rest itself.
        for (device, url, title) in [
            (
                "".to_string(),
                "https://e.com/v.mp4".to_string(),
                "T".to_string(),
            ),
            (
                "r".to_string(),
                "https://e.com/a b.mp4".to_string(),
                "T".to_string(),
            ),
            (
                "r".to_string(),
                format!("https://e.com/{}", "x".repeat(MAX_MEDIA_URL_CHARS)),
                "T".to_string(),
            ),
            (
                "r".to_string(),
                "https://e.com/v.mp4".to_string(),
                "x".repeat(501),
            ),
            (
                "r".to_string(),
                "https://e.com/v.mp4".to_string(),
                "bad\ntitle".to_string(),
            ),
        ] {
            assert_eq!(
                start_request(device, url, title).unwrap_err(),
                "invalid cast start request"
            );
        }
    }

    #[test]
    fn control_actions_and_values_are_whitelisted() {
        // The six host actions with the value shape each takes,
        // mirroring the web `cast_control_args` bounds.
        assert_eq!(
            control_request("play", None).unwrap(),
            CastControlValue::None
        );
        assert_eq!(
            control_request("pause", Some(json!(null))).unwrap(),
            CastControlValue::None
        );
        assert_eq!(
            control_request("seek", Some(json!(12.5))).unwrap(),
            CastControlValue::Number(12.5)
        );
        assert_eq!(
            control_request("volume", Some(json!(0.5))).unwrap(),
            CastControlValue::Number(0.5)
        );
        assert_eq!(
            control_request("mute", Some(json!(true))).unwrap(),
            CastControlValue::Bool(true)
        );
        assert_eq!(
            control_request("caption", Some(json!(2))).unwrap(),
            CastControlValue::Number(2.0)
        );
        // Unknown actions, stray values on play/pause, and
        // out-of-shape values refuse without echoing the input.
        for (action, value) in [
            ("stop", None),
            ("PLAY", None),
            ("play ", None),
            ("", None),
            ("play", Some(json!(1))),
            ("pause", Some(json!(true))),
            ("seek", None),
            ("seek", Some(json!(-1))),
            ("seek", Some(json!("12"))),
            ("volume", Some(json!(1.5))),
            ("volume", Some(json!(-0.1))),
            ("volume", Some(json!(true))),
            ("mute", Some(json!(1))),
            ("mute", None),
            ("caption", Some(json!(1.5))),
            ("caption", Some(json!(-1))),
            ("caption", Some(json!(true))),
        ] {
            assert_eq!(
                control_request(action, value).unwrap_err(),
                "invalid cast control",
                "{action}"
            );
        }
        assert!(clean_cast_id("cast-1").is_ok());
        assert!(clean_cast_id("").is_err());
        assert!(clean_cast_id("bad\nid").is_err());
        assert!(clean_cast_id("bad id").is_err());
        assert!(clean_cast_id(&"x".repeat(129)).is_err());
    }

    #[test]
    fn session_replies_keep_only_known_fields_and_fixed_errors() {
        // A media state passes with its fields; anything the
        // host did not mean for the renderer is dropped.
        let reply = sanitize_session_reply(json!({
            "connected": true,
            "currentTime": 12.5,
            "duration": 60.0,
            "paused": false,
            "buffering": false,
            "ended": false,
            "volume": 0.5,
            "muted": false,
            "activeTrackIds": [1, "junk", 2],
            "proxyUrl": "http://192.168.1.20:9000/secret-token",
        }));
        assert_eq!(reply["connected"], true);
        assert_eq!(reply["currentTime"], 12.5);
        assert_eq!(reply["activeTrackIds"], json!([1, 2]));
        assert!(reply.get("proxyUrl").is_none());

        // The host's fixed messages pass; a receiver-supplied
        // playback error echoing the proxy URL collapses to the
        // fixed message for its code.
        let reply = sanitize_session_reply(json!({
            "error": "Invalid Cast seek position",
            "errorCode": "CAST_INVALID_REQUEST",
        }));
        assert_eq!(reply["error"], "Invalid Cast seek position");
        assert_eq!(reply["errorCode"], "CAST_INVALID_REQUEST");
        let reply = sanitize_session_reply(json!({
            "connected": false,
            "error": "failed http://192.168.1.20:9000/secret-token\nretry",
            "errorCode": "CAST_LOAD_FAILED",
        }));
        assert_eq!(reply["error"], "Cast playback failed");
        assert_eq!(reply["errorCode"], "CAST_LOAD_FAILED");
        // An unknown code is dropped, not passed through.
        let reply = sanitize_session_reply(json!({
            "error": "boom 192.168.1.20",
            "errorCode": "CAST_WHATEVER",
        }));
        assert_eq!(reply["error"], "Cast session failed");
        assert!(reply.get("errorCode").is_none());
        // A non-object reply reads as disconnected.
        assert_eq!(
            sanitize_session_reply(json!("nope")),
            json!({"connected": false})
        );
    }

    #[test]
    fn start_replies_keep_id_name_status_and_fixed_errors() {
        // Success keeps the issued id, device name and a
        // sanitized status; junk fields stay in the shell.
        let reply = sanitize_start_reply(json!({
            "castId": "cast-1",
            "deviceName": "Living room TV",
            "status": {"connected": true, "proxyUrl": "http://192.168.1.20:9000/t"},
            "proxyUrl": "http://192.168.1.20:9000/secret-token",
        }));
        assert_eq!(reply["castId"], "cast-1");
        assert_eq!(reply["deviceName"], "Living room TV");
        assert_eq!(reply["status"]["connected"], true);
        assert!(reply["status"].get("proxyUrl").is_none());
        assert!(reply.get("proxyUrl").is_none());
        // The busy refusal the renderer shows passes as-is.
        let reply = sanitize_start_reply(json!({
            "error": "Another window is already casting",
            "errorCode": "CAST_BUSY",
        }));
        assert_eq!(reply["error"], "Another window is already casting");
        assert_eq!(reply["errorCode"], "CAST_BUSY");
        // A receiver load error echoing the proxy URL collapses
        // like a status reply's, never reaching the renderer.
        let reply = sanitize_start_reply(json!({
            "error": "failed http://192.168.1.20:9000/secret-token",
            "errorCode": "CAST_LOAD_FAILED",
        }));
        assert_eq!(reply["error"], "Cast playback failed");
        assert!(reply.get("castId").is_none());
    }

    #[test]
    fn session_calls_are_bounded_in_flight() {
        let guards: Vec<SessionCall> = (0..MAX_SESSION_CALLS)
            .map(|_| SessionCall::try_acquire().expect("under the cap"))
            .collect();
        // One more would queue unboundedly behind the host
        // lock; it is refused instead.
        assert!(SessionCall::try_acquire().is_none());
        drop(guards);
        assert!(SessionCall::try_acquire().is_some());
    }

    #[test]
    fn cast_hold_sync_applies_transitions_and_retries_failures() {
        let mut hold = CastHoldSync::default();
        // Nothing wanted, nothing held: no transition, so
        // status polling stays off the main thread.
        assert_eq!(hold.plan(false), None);
        // Playing takes the hold once; repeats are no-ops.
        assert_eq!(hold.plan(true), Some(true));
        hold.record(true, true);
        assert_eq!(hold.plan(true), None);
        // Pause, end, error, stop, and destroy all read as
        // not wanted and release it once.
        assert_eq!(hold.plan(false), Some(false));
        hold.record(false, true);
        assert_eq!(hold.plan(false), None);
        // A failed acquire is not recorded: the next session
        // call retries it instead of casting without a hold.
        assert_eq!(hold.plan(true), Some(true));
        hold.record(true, false);
        assert_eq!(hold.plan(true), Some(true));
        hold.record(true, true);
        // A failed release is not recorded either: the next
        // call retries it instead of leaking the hold.
        assert_eq!(hold.plan(false), Some(false));
        hold.record(false, false);
        assert_eq!(hold.plan(false), Some(false));
        hold.record(false, true);
        assert_eq!(hold.plan(false), None);
    }

    #[test]
    fn unknown_sessions_answer_disconnected_not_success() {
        // No session was started under this id, so status and
        // stop say disconnected and control says unavailable,
        // for both protocols, without touching the network.
        for kind in [CastKind::Chromecast, CastKind::Fcast] {
            let status = with_host(|host| host.status(0, kind, "no-such-cast")).unwrap();
            assert_eq!(status, json!({"connected": false}));
            let stopped = with_host(|host| host.stop(0, kind, "no-such-cast")).unwrap();
            assert_eq!(stopped, json!({"connected": false}));
            let control = with_host(|host| {
                host.control(0, kind, "no-such-cast", "play", CastControlValue::None)
            })
            .unwrap();
            assert_eq!(control["errorCode"], "CAST_DISCONNECTED");
        }
        // An undiscovered device is the host's invalid-request
        // shape, never a pretend start.
        let request = start_request(
            "no-such-receiver".to_string(),
            "https://example.com/video.mp4".to_string(),
            "Title".to_string(),
        )
        .unwrap();
        let started =
            with_host(|host| host.start(0, CastKind::Fcast, &request, &mut |_| {})).unwrap();
        assert_eq!(started["errorCode"], "CAST_INVALID_REQUEST");
        assert!(started.get("castId").is_none());
    }
}

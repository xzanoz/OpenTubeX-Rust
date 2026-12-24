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
//! bounded control-character-free id/name fields and a usable
//! unicast address and port. One browse per protocol may run
//! at a time, the caller waits at most [`DISCOVERY_DEADLINE`]
//! for it, and browse errors reach the renderer as a fixed
//! category string, never with the OS error detail (which can
//! carry local addresses) attached.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Mutex, OnceLock};
use std::time::Duration;

use serde_json::Value;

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

/// Shell windows a renderer command may come from, mirroring
/// `renderer_window` in `attestation_command.rs`; the
/// `po-token` mint window is not one. The numbered form must
/// be canonical (no leading zeros), so `window-01` cannot
/// alias `window-1`'s session owner below.
fn renderer_window(label: &str) -> bool {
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
/// protocol only, usable unicast address and port, clean
/// bounded fields, first answer per id, at most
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
            || device.address.is_unspecified()
            || device.address.is_broadcast()
            || device.address.is_multicast()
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
    let mut host = host()
        .lock()
        .map_err(|_| "cast discovery is unavailable".to_string())?;
    Ok(host.register_devices(kind, sanitize(kind, devices)))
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
    std::thread::spawn(move || {
        let _slot = slot;
        let _ = sender.send(browse(kind));
    });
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

/// A control value from the renderer: a finite number, a
/// boolean, or nothing. Anything else is refused here instead
/// of reaching the host as a made-up default.
fn control_value(value: Option<Value>) -> Result<CastControlValue, String> {
    match value {
        None | Some(Value::Null) => Ok(CastControlValue::None),
        Some(Value::Bool(muted)) => Ok(CastControlValue::Bool(muted)),
        Some(Value::Number(number)) => number
            .as_f64()
            .filter(|number| number.is_finite())
            .map(CastControlValue::Number)
            .ok_or_else(|| "invalid cast control value".to_string()),
        Some(_) => Err("invalid cast control value".to_string()),
    }
}

/// A cast id as the host issued it: bounded and control-free,
/// like the device fields discovery remembers.
fn clean_cast_id(cast_id: &str) -> Result<(), String> {
    if clean_field(cast_id) {
        Ok(())
    } else {
        Err("invalid cast id".to_string())
    }
}

/// Runs one session call against the one host. The lock is
/// held for the call, so session calls serialize instead of
/// racing the host's per-protocol slot.
fn with_host<T>(call: impl FnOnce(&mut PresentationHost) -> T) -> Result<T, String> {
    let mut host = host()
        .lock()
        .map_err(|_| "cast session is unavailable".to_string())?;
    Ok(call(&mut host))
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
    let Ok(mut watched) = watched().lock() else {
        return false;
    };
    if watched.iter().any(|known| known == label) {
        return false;
    }
    watched.push(label.to_string());
    true
}

fn release_watch(label: &str) {
    if let Ok(mut watched) = watched().lock() {
        watched.retain(|known| known != label);
    }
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
    window.on_window_event(move |event| {
        if matches!(event, tauri::WindowEvent::Destroyed) {
            release_watch(&label);
            std::thread::spawn(move || {
                let _ = with_host(|host| host.stop_owner(owner));
            });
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
    watch_window(&window, owner);
    tauri::async_runtime::spawn_blocking(move || {
        with_host(|host| host.start(owner, kind, &request, &mut |_| {}))
    })
    .await
    .map_err(|_| "cast start failed".to_string())?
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
    tauri::async_runtime::spawn_blocking(move || {
        with_host(|host| host.status(owner, kind, &cast_id))
    })
    .await
    .map_err(|_| "cast status failed".to_string())?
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
    if action.len() > 16 {
        return Err("invalid cast control".to_string());
    }
    let value = control_value(value)?;
    tauri::async_runtime::spawn_blocking(move || {
        with_host(|host| host.control(owner, kind, &cast_id, &action, value))
    })
    .await
    .map_err(|_| "cast control failed".to_string())?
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
    tauri::async_runtime::spawn_blocking(move || with_host(|host| host.stop(owner, kind, &cast_id)))
        .await
        .map_err(|_| "cast stop failed".to_string())?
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
        for address in [
            Ipv4Addr::UNSPECIFIED,
            Ipv4Addr::BROADCAST,
            Ipv4Addr::new(224, 0, 0, 251),
        ] {
            let mut unusable = device(kind, "receiver-7", "Unusable address");
            unusable.address = address;
            junk.push(unusable);
        }
        let mut bad_model = device(kind, "receiver-8", "Kitchen");
        bad_model.model = Some("bad\u{7}model".to_string());
        junk.push(bad_model);

        let kept = sanitize(kind, junk);
        let ids: Vec<&str> = kept.iter().map(|device| device.id.as_str()).collect();
        assert_eq!(ids, ["receiver-1", "receiver-8"]);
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
    fn control_values_and_cast_ids_are_checked() {
        assert_eq!(control_value(None).unwrap(), CastControlValue::None);
        assert_eq!(
            control_value(Some(json!(null))).unwrap(),
            CastControlValue::None
        );
        assert_eq!(
            control_value(Some(json!(true))).unwrap(),
            CastControlValue::Bool(true)
        );
        assert_eq!(
            control_value(Some(json!(0.5))).unwrap(),
            CastControlValue::Number(0.5)
        );
        for value in [json!("play"), json!([1]), json!({"level": 1})] {
            assert_eq!(
                control_value(Some(value)).unwrap_err(),
                "invalid cast control value"
            );
        }
        assert!(clean_cast_id("cast-1").is_ok());
        assert!(clean_cast_id("").is_err());
        assert!(clean_cast_id("bad\nid").is_err());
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

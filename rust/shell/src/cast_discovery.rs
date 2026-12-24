//! Shell command discovering Google Cast and FCast receivers for
//! the web cast picker: the caller half of
//! `native_media::discover_cast_devices` and
//! `PresentationHost::register_devices`, which until now had no
//! Tauri command, so the picker named both protocols unavailable
//! in this shell (`cast_picker_unavailable_protocols` in
//! `rust/crates/opentubex-web/src/screens/extra.rs`) and only DLNA
//! refreshed, through `cast_discover` in `lib.rs`.
//!
//! Caller boundary: the coordinator registers
//! `mod cast_discovery;` and adds
//! `cast_discovery::remote_cast_discover` to `generate_handler!`
//! in `lib.rs`. No state needs managing: the one
//! `PresentationHost` lives in this module, so the devices a
//! discovery round remembers are the ones a later start command
//! in this module presents to, as the Electron managers keep
//! theirs. The picker then invokes `remote_cast_discover` with
//! `{ protocol }` (`google` or `fcast`, its `CastProtocol::id`
//! values, the same strings Electron's `CAST_DISCOVER` takes)
//! and reads the reply with the parser it already uses for
//! DLNA: `[{id, name}]`, empty when nothing answered. A failed
//! browse is an error string, like `cast_discover`, never an
//! empty list dressed up as "no devices found".
//!
//! Only shell windows may ask (`main` / `window-<n>`, checked
//! like the `po_token` commands), so the isolated mint window
//! cannot probe the LAN. The browse itself is the mDNS query in
//! `native_media`; it runs off the main thread and the host
//! lock is taken only to remember the result, so a three-second
//! browse blocks neither the other protocol nor a session
//! status call. Nothing here starts a session: discovery only
//! lists receivers, and the picker stays honest about that
//! until start/control/stop commands land beside this one.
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
/// `po-token` mint window is not one.
fn renderer_window(label: &str) -> bool {
    label == "main"
        || label
            .strip_prefix("window-")
            .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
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
        assert!(!renderer_window("po-token"));
        assert!(!renderer_window("window-"));
        assert!(!renderer_window("window-x"));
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
}

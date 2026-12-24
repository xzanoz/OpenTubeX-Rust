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

use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use serde_json::Value;

use crate::native_media::{discover_cast_devices, CastDevice, CastKind, PresentationHost};

/// How long one browse listens, mirroring the Go helper's
/// three-second browse the Electron shell runs.
const DISCOVERY_TIMEOUT: Duration = Duration::from_secs(3);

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
    match protocol {
        "google" => Ok(CastKind::Chromecast),
        "fcast" => Ok(CastKind::Fcast),
        "dlna" => Err("DLNA discovery uses cast_discover".to_string()),
        _ => Err("unknown cast protocol; expected google or fcast".to_string()),
    }
}

/// One discovery round: browse, then remember what answered.
/// A failed browse leaves the previously remembered devices in
/// place; only a completed round replaces them.
fn discover_with(
    kind: CastKind,
    browse: impl FnOnce(CastKind) -> Result<Vec<CastDevice>, String>,
) -> Result<Value, String> {
    let devices = browse(kind)?;
    let mut host = host()
        .lock()
        .map_err(|_| "cast discovery is unavailable".to_string())?;
    Ok(host.register_devices(kind, devices))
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
        return Err(format!("unknown window label {:?}", window.label()));
    }
    let kind = parse_protocol(&protocol)?;
    tauri::async_runtime::spawn_blocking(move || {
        discover_with(kind, |kind| discover_cast_devices(kind, DISCOVERY_TIMEOUT))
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

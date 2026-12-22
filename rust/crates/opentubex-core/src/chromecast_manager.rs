//! Port of the pure wiring in `src/main/chromecast.js`: how the Electron
//! `ChromecastManager` feeds the shared `ChromecastSession`.
//!
//! Caller boundary: the session itself (`src/chromecastSession.js`,
//! ported as its own module), spawning the native sender
//! (`castSender.js`), the media relay (`castMediaServer.js`), the
//! power-save blocker, and drawing random bytes all stay with the
//! caller. It constructs those pieces with the arguments fixed here and
//! re-exports `castSourceAvailable` unchanged. No JavaScript unit test
//! covers this file directly, so the tests below follow the source.

/// The session option keys the manager supplies, in source order:
/// `discover`, `createSender`, `createMedia`, `randomId` and
/// `powerSaveBlocker`.
pub const SESSION_OPTION_KEYS: [&str; 5] = [
    "discover",
    "createSender",
    "createMedia",
    "randomId",
    "powerSaveBlocker",
];

/// The helper mode discovery runs in: `discoverCastDevices(executable,
/// 'discover', discoveryTimeoutMs)`.
pub const DISCOVERY_MODE: &str = "discover";

/// Random bytes behind one session ID: `randomBytes(24)`.
pub const RANDOM_ID_BYTES: usize = 24;

/// The fields the media relay is created from, in source order. The
/// caller destructures exactly these from the session's request and
/// passes them positionally to `createCastMediaServer`.
pub const MEDIA_FIELDS: [&str; 6] = [
    "source",
    "deviceAddress",
    "token",
    "getHeaders",
    "isAllowedUrl",
    "fetchMedia",
];

/// The name re-exported from the session module for the main process:
/// `export { castSourceAvailable } from '../chromecastSession.js'`. Its
/// logic lives with the session; this module only fixes that the main
/// process exposes it under the same name.
pub const RE_EXPORTED: &str = "castSourceAvailable";

/// The manager's constructor inputs: the native helper executable, the
/// power-save blocker (opaque here, handed to the session as-is), and
/// the optional discovery and response deadlines that override the
/// helper's own. A missing deadline is `undefined` in the original and
/// is passed through untouched, so the helper applies its default;
/// deadlines are JS numbers and are never clamped or rounded here.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChromecastManager<'a> {
    pub executable: &'a str,
    pub discovery_timeout_ms: Option<f64>,
    pub response_timeout_ms: Option<f64>,
}

/// One discovery run: `discoverCastDevices(executable, 'discover',
/// discoveryTimeoutMs)`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DiscoveryCall<'a> {
    pub executable: &'a str,
    pub mode: &'static str,
    pub timeout_ms: Option<f64>,
}

/// One native sender: `new CastSender(executable, device,
/// responseTimeoutMs)`. The device is opaque here.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SenderCall<'a, D> {
    pub executable: &'a str,
    pub device: D,
    pub timeout_ms: Option<f64>,
}

impl<'a> ChromecastManager<'a> {
    /// A manager with no deadline overrides, as `new ChromecastManager(
    /// executable, powerSaveBlocker)` constructs one.
    pub fn new(executable: &'a str) -> Self {
        ChromecastManager {
            executable,
            discovery_timeout_ms: None,
            response_timeout_ms: None,
        }
    }

    /// The discovery call the session's `discover` option makes. The
    /// response deadline plays no part in it.
    pub fn discovery_call(&self) -> DiscoveryCall<'a> {
        DiscoveryCall {
            executable: self.executable,
            mode: DISCOVERY_MODE,
            timeout_ms: self.discovery_timeout_ms,
        }
    }

    /// The sender construction the session's `createSender` option
    /// makes for one device. The discovery deadline plays no part in it.
    pub fn sender_call<D>(&self, device: D) -> SenderCall<'a, D> {
        SenderCall {
            executable: self.executable,
            device,
            timeout_ms: self.response_timeout_ms,
        }
    }
}

/// One session ID from the caller's random bytes:
/// `randomBytes(24).toString('hex')`, lowercase hex, two characters per
/// byte, so always 48 characters.
pub fn random_id_hex(bytes: &[u8; RANDOM_ID_BYTES]) -> String {
    let mut id = String::with_capacity(RANDOM_ID_BYTES * 2);
    for byte in bytes {
        id.push_str(&format!("{byte:02x}"));
    }
    id
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn discovery_and_sender_get_their_own_deadlines() {
        let manager = ChromecastManager {
            executable: "/app/cast-sender",
            discovery_timeout_ms: Some(1500.0),
            response_timeout_ms: Some(250.5),
        };
        assert_eq!(
            manager.discovery_call(),
            DiscoveryCall {
                executable: "/app/cast-sender",
                mode: "discover",
                timeout_ms: Some(1500.0),
            }
        );
        assert_eq!(
            manager.sender_call("living-room-tv"),
            SenderCall {
                executable: "/app/cast-sender",
                device: "living-room-tv",
                timeout_ms: Some(250.5),
            }
        );
    }

    #[test]
    fn missing_deadlines_pass_through_as_undefined() {
        let manager = ChromecastManager::new("/app/cast-sender");
        assert_eq!(manager.discovery_call().timeout_ms, None);
        assert_eq!(manager.sender_call(7).timeout_ms, None);
        // Overrides are JS numbers, passed exactly as given.
        let manager = ChromecastManager {
            discovery_timeout_ms: Some(f64::NAN),
            ..manager
        };
        assert!(manager.discovery_call().timeout_ms.unwrap().is_nan());
        let manager = ChromecastManager {
            response_timeout_ms: Some(0.0),
            ..ChromecastManager::new("/app/cast-sender")
        };
        assert_eq!(manager.sender_call("tv").timeout_ms, Some(0.0));
    }

    #[test]
    fn random_ids_are_48_lowercase_hex_characters() {
        assert_eq!(random_id_hex(&[0; RANDOM_ID_BYTES]), "0".repeat(48));
        let mut bytes = [0xff; RANDOM_ID_BYTES];
        bytes[0] = 0x0a;
        bytes[1] = 0xbc;
        let id = random_id_hex(&bytes);
        assert_eq!(id.len(), 48);
        assert!(id.starts_with("0abc"));
        assert!(id.ends_with("ff"));
        assert_eq!(id, id.to_lowercase());
    }

    #[test]
    fn wiring_names_match_the_source() {
        assert_eq!(
            SESSION_OPTION_KEYS,
            [
                "discover",
                "createSender",
                "createMedia",
                "randomId",
                "powerSaveBlocker"
            ]
        );
        assert_eq!(
            MEDIA_FIELDS,
            [
                "source",
                "deviceAddress",
                "token",
                "getHeaders",
                "isAllowedUrl",
                "fetchMedia"
            ]
        );
        assert_eq!(RE_EXPORTED, "castSourceAvailable");
        assert_eq!(DISCOVERY_MODE, "discover");
    }
}

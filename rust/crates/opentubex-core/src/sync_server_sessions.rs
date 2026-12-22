//! Port of `src/renderer/helpers/sync-server-sessions.js`: the
//! validation and ordering rules for sync-server account sessions and
//! their encrypted device info.
//!
//! Caller boundary: Capacitor/Electron device probing, WebCrypto
//! AES-GCM, base64 codecs for the envelope, the sync client, and
//! random device-ID generation stay with the caller. This module
//! decides what device info is well-formed, builds and parses the
//! padded plaintext the caller encrypts, and orders sessions. The
//! device-name rule is inlined from `sync-server-protocol.js`, which
//! the source re-exports. Tests follow
//! `tests/unit/sync-server-account-sessions.test.mjs` where it covers
//! this file (current session first, stable order) and the source
//! branches elsewhere.

/// Envelope and device-info format version.
pub const SESSION_INFO_VERSION: u32 = 1;
/// Caps for a system field (platform, architecture, release) and for
/// the device name: characters and UTF-8 bytes.
pub const MAX_SYSTEM_FIELD_CHARS: usize = 80;
pub const MAX_SYSTEM_FIELD_BYTES: usize = 240;
pub const MAX_DEVICE_NAME_CHARS: usize = 80;
pub const MAX_DEVICE_NAME_BYTES: usize = 240;
/// Encoded device info is padded to this many bytes before
/// encryption, so its length does not leak.
pub const PADDED_DEVICE_INFO_BYTES: usize = 512;
/// AES-GCM IV length and tag length in the envelope.
pub const IV_BYTES: usize = 12;
pub const GCM_TAG_BYTES: usize = 16;
/// Raw device-ID length; its base64url form is 22 characters.
pub const DEVICE_ID_BYTES: usize = 16;

/// A text field is valid when it is already trimmed, within the
/// character and byte caps, and free of control characters
/// (`\p{Cc}`). Empty is allowed here; the name rule forbids it.
pub fn is_valid_text(value: &str, max_chars: usize, max_bytes: usize) -> bool {
    value.trim() == value
        && value.chars().count() <= max_chars
        && value.len() <= max_bytes
        && !value.chars().any(|c| c.is_control())
}

pub fn is_valid_system_field(value: &str) -> bool {
    is_valid_text(value, MAX_SYSTEM_FIELD_CHARS, MAX_SYSTEM_FIELD_BYTES)
}

/// A device name follows the text rule and must not be empty.
pub fn is_valid_device_name(value: &str) -> bool {
    !value.is_empty() && is_valid_text(value, MAX_DEVICE_NAME_CHARS, MAX_DEVICE_NAME_BYTES)
}

/// Device info as stored in a session. `key_count` is the number of
/// keys the decoded object had; exactly the five known keys are
/// accepted, so unknown fields reject the whole record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceInfo {
    pub version: u32,
    pub name: String,
    pub platform: String,
    pub architecture: String,
    pub release: String,
}

pub fn validate_device_info(info: &DeviceInfo, key_count: usize) -> bool {
    key_count == 5
        && info.version == SESSION_INFO_VERSION
        && is_valid_device_name(&info.name)
        && is_valid_system_field(&info.platform)
        && is_valid_system_field(&info.architecture)
        && is_valid_system_field(&info.release)
}

/// Whether a string is the canonical unpadded base64url form of a
/// 16-byte device ID: 22 word or `-` characters whose last character
/// carries only the final two bits, so its index is a multiple of 16
/// (`A`, `Q`, `g`, or `w`).
pub fn is_valid_device_id(value: &str) -> bool {
    value.len() == 22
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        && matches!(value.as_bytes()[21], b'A' | b'Q' | b'g' | b'w')
}

/// The name a device presents: a valid saved name wins, unless it is
/// just the fallback and a valid system name exists; an invalid
/// saved name falls back to the system name, then the fallback. The
/// saved name is trimmed first; the system name is not.
pub fn resolve_device_name(
    saved_name: Option<&str>,
    system_name: &str,
    fallback_name: &str,
) -> String {
    let name = saved_name.map_or("", str::trim);
    if (!is_valid_device_name(name) || name == fallback_name) && is_valid_device_name(system_name) {
        return system_name.to_string();
    }
    if is_valid_device_name(name) {
        name.to_string()
    } else {
        fallback_name.to_string()
    }
}

/// The current device's presentation name and system fields from raw
/// probe results: an invalid name becomes empty, a missing platform
/// falls back to the caller's platform, then `web`. System fields
/// that fail validation reject the whole result (`None`).
pub fn current_device_info(
    raw_name: Option<&str>,
    raw_platform: Option<&str>,
    fallback_platform: &str,
    architecture: Option<&str>,
    release: Option<&str>,
) -> Option<(String, String, String, String)> {
    let name = raw_name.map_or("", str::trim);
    let name = if is_valid_device_name(name) { name } else { "" };
    let platform = raw_platform
        .filter(|p| !p.is_empty())
        .unwrap_or(fallback_platform);
    let platform = if platform.is_empty() { "web" } else { platform };
    let architecture = architecture.unwrap_or("");
    let release = release.unwrap_or("");
    (is_valid_system_field(platform)
        && is_valid_system_field(architecture)
        && is_valid_system_field(release))
    .then(|| {
        (
            name.to_string(),
            platform.to_string(),
            architecture.to_string(),
            release.to_string(),
        )
    })
}

/// Additional authenticated data binding the ciphertext to one
/// device: the fixed label, a NUL, and the device ID. An invalid ID
/// rejects (`None`).
pub fn additional_data(device_id: &str) -> Option<Vec<u8>> {
    is_valid_device_id(device_id)
        .then(|| format!("OpenTubeX account session info v1\0{device_id}").into_bytes())
}

/// Builds the padded plaintext: a big-endian u16 length, the encoded
/// info, and zero padding to 514 bytes. Encoded info over 512 bytes
/// rejects.
pub fn padded_plaintext(encoded: &[u8]) -> Option<Vec<u8>> {
    if encoded.len() > PADDED_DEVICE_INFO_BYTES {
        return None;
    }
    let mut plaintext = vec![0u8; PADDED_DEVICE_INFO_BYTES + 2];
    plaintext[..2].copy_from_slice(&(encoded.len() as u16).to_be_bytes());
    plaintext[2..2 + encoded.len()].copy_from_slice(encoded);
    Some(plaintext)
}

/// Parses a decrypted padded plaintext back to the encoded info:
/// the length must be 1..=512 and every padding byte zero.
pub fn unpadded_info(plaintext: &[u8]) -> Option<&[u8]> {
    if plaintext.len() != PADDED_DEVICE_INFO_BYTES + 2 {
        return None;
    }
    let length = u16::from_be_bytes([plaintext[0], plaintext[1]]) as usize;
    if length == 0 || length > PADDED_DEVICE_INFO_BYTES {
        return None;
    }
    plaintext[2 + length..]
        .iter()
        .all(|byte| *byte == 0)
        .then_some(&plaintext[2..2 + length])
}

/// Whether a decoded envelope has the exact shape decryption
/// accepts: three keys, the current version, a 12-byte IV, and a
/// ciphertext of the padded plaintext plus the GCM tag.
pub fn is_valid_envelope(
    key_count: usize,
    version: u32,
    iv_len: usize,
    ciphertext_len: usize,
) -> bool {
    key_count == 3
        && version == SESSION_INFO_VERSION
        && iv_len == IV_BYTES
        && ciphertext_len == PADDED_DEVICE_INFO_BYTES + 2 + GCM_TAG_BYTES
}

/// Whether one listed session is even attempted: a valid device ID
/// and a string payload. Failures drop the session, not the list.
pub fn session_attempted(device_id: &str, has_string_payload: bool) -> bool {
    is_valid_device_id(device_id) && has_string_payload
}

/// The icon for a session's platform: web is a globe, Android a
/// smartphone, everything else a display.
pub fn device_icon(platform: &str) -> (&'static str, &'static str) {
    match platform {
        "web" => ("fas", "globe"),
        "android" => ("fas", "smartphone"),
        _ => ("fas", "display"),
    }
}

/// Places the current device's session first while preserving the
/// relative order of all other sessions; the input order of the
/// rest, and of multiple current sessions, is kept (stable sort).
pub fn order_sessions<T: Clone>(sessions: &[T], is_current: impl Fn(&T) -> bool) -> Vec<T> {
    let mut ordered = sessions.to_vec();
    ordered.sort_by_key(|session| !is_current(session));
    ordered
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_and_name_validation_edges() {
        assert!(is_valid_system_field(""));
        assert!(!is_valid_device_name(""));
        assert!(is_valid_device_name("Pixel"));
        assert!(!is_valid_device_name(" Pixel"));
        assert!(!is_valid_device_name("Pixel "));
        assert!(!is_valid_device_name("a\tb"));
        assert!(!is_valid_device_name(&"x".repeat(81)));
        // 80 three-byte characters fit the char cap but not 240 bytes
        // only at exactly 240; 81 of them break both.
        assert!(is_valid_device_name(&"€".repeat(80)));
        assert!(!is_valid_system_field(&"€".repeat(81)));
    }

    #[test]
    fn device_info_needs_exactly_five_keys_and_version_one() {
        let info = DeviceInfo {
            version: 1,
            name: "Desktop".into(),
            platform: "linux".into(),
            architecture: "x64".into(),
            release: "6.0".into(),
        };
        assert!(validate_device_info(&info, 5));
        assert!(!validate_device_info(&info, 6));
        assert!(!validate_device_info(&info, 4));
        let mut wrong = info.clone();
        wrong.version = 2;
        assert!(!validate_device_info(&wrong, 5));
        wrong = info;
        wrong.platform = " linux".into();
        assert!(!validate_device_info(&wrong, 5));
    }

    #[test]
    fn device_id_is_canonical_base64url_of_sixteen_bytes() {
        assert!(is_valid_device_id("AAAAAAAAAAAAAAAAAAAAAA"));
        assert!(is_valid_device_id("abcdefghijklmnopqrstuQ"));
        assert!(!is_valid_device_id("abcdefghijklmnopqrstuB"));
        assert!(!is_valid_device_id("short"));
        assert!(!is_valid_device_id("AAAAAAAAAAAAAAAAAAAAA="));
        assert!(!is_valid_device_id("AAAAAAAAAAAAAAAAAAAAA+"));
    }

    #[test]
    fn name_resolution_prefers_saved_then_system_then_fallback() {
        assert_eq!(resolve_device_name(Some(" Mine "), "Sys", "Device"), "Mine");
        assert_eq!(resolve_device_name(Some("Device"), "Sys", "Device"), "Sys");
        assert_eq!(resolve_device_name(Some(""), "Sys", "Device"), "Sys");
        assert_eq!(resolve_device_name(None, "", "Device"), "Device");
        assert_eq!(resolve_device_name(Some("Mine"), "", "Device"), "Mine");
        // The system name is not trimmed, so a padded one is invalid.
        assert_eq!(resolve_device_name(None, " Sys", "Device"), "Device");
    }

    #[test]
    fn current_info_falls_back_and_rejects_bad_system_fields() {
        let info = current_device_info(Some(" bad\tname "), None, "", None, None).unwrap();
        assert_eq!(
            info,
            (String::new(), "web".into(), String::new(), String::new())
        );
        let info =
            current_device_info(Some("Mine"), Some("android"), "web", Some("arm64"), None).unwrap();
        assert_eq!(info.1, "android");
        assert!(current_device_info(None, Some("a\tb"), "web", None, None).is_none());
    }

    #[test]
    fn padding_round_trips_and_rejects_tampering() {
        let padded = padded_plaintext(b"{\"version\":1}").unwrap();
        assert_eq!(padded.len(), 514);
        assert_eq!(unpadded_info(&padded), Some(&b"{\"version\":1}"[..]));
        assert!(padded_plaintext(&vec![0u8; 513]).is_none());
        let mut tampered = padded.clone();
        tampered[513] = 1;
        assert_eq!(unpadded_info(&tampered), None);
        let mut zero_len = padded;
        zero_len[0] = 0;
        zero_len[1] = 0;
        assert_eq!(unpadded_info(&zero_len), None);
        assert!(is_valid_envelope(3, 1, 12, 530));
        assert!(!is_valid_envelope(3, 1, 12, 529));
        assert!(!is_valid_envelope(2, 1, 12, 530));
    }

    #[test]
    fn additional_data_binds_to_a_valid_device() {
        let data = additional_data("AAAAAAAAAAAAAAAAAAAAAA").unwrap();
        assert!(data.starts_with(b"OpenTubeX account session info v1\0"));
        assert!(additional_data("nope").is_none());
    }

    #[test]
    fn current_session_first_stable_like_the_js_test() {
        let input = [
            ("phone", false),
            ("tablet", false),
            ("desktop", true),
            ("laptop", false),
        ];
        let ordered = order_sessions(&input, |s| s.1);
        assert_eq!(
            ordered.iter().map(|s| s.0).collect::<Vec<_>>(),
            ["desktop", "phone", "tablet", "laptop"]
        );
        assert_eq!(input[0].0, "phone");
        assert_eq!(device_icon("web"), ("fas", "globe"));
        assert_eq!(device_icon("android"), ("fas", "smartphone"));
        assert_eq!(device_icon("linux"), ("fas", "display"));
    }
}

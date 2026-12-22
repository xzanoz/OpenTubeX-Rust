//! Port of `src/renderer/helpers/api/capacitor-voice-over.js`.
//!
//! Caller boundary: building the `Request`, calling the native
//! plugin, and building the `Response` stay with the caller, as does
//! wiring the fetch into the voice-over translation client. This
//! module keeps the plugin name and the byte handling that must
//! survive the native bridge intact: VOT exchanges small protobuf
//! messages, so request and response bodies cross as base64 (the
//! source's `btoa`/`atob` over a binary string), audio validation
//! asks for headers only, and null-body statuses carry no body. The
//! tests mirror `tests/unit/capacitor-voice-over.test.mjs`.

/// The Capacitor plugin the fetch registers.
pub const VOICE_OVER_HTTP_PLUGIN: &str = "VoiceOverHttp";

/// Whether the request asks for headers only, so audio validation
/// does not transfer media through the bridge. The caller passes the
/// `range` header value (`None` when absent); the header name lookup
/// is case-insensitive in the source, the value comparison is not.
pub fn headers_only(range: Option<&str>) -> bool {
    range == Some("bytes=0-0")
}

/// The response body for a status: `None` for the null-body
/// statuses 204, 205, and 304, which the source passes to
/// `Response` as `null`, and the decoded bytes otherwise.
pub fn response_body(status: u16, body: Vec<u8>) -> Option<Vec<u8>> {
    if matches!(status, 204 | 205 | 304) {
        None
    } else {
        Some(body)
    }
}

const BASE64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Base64 of the raw bytes, as the source's `btoa` over a binary
/// string produces for the bridge.
pub fn encode_body(bytes: &[u8]) -> String {
    let mut encoded = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let value = chunk
            .iter()
            .fold(0u32, |value, byte| (value << 8) | u32::from(*byte))
            << (8 * (3 - chunk.len()));
        for index in 0..4 {
            if index <= chunk.len() {
                encoded.push(BASE64[(value >> (18 - 6 * index)) as usize & 63] as char);
            } else {
                encoded.push('=');
            }
        }
    }
    encoded
}

/// The raw bytes of a base64 body, as the source's `atob` produces.
/// ASCII whitespace is ignored and padding may be omitted, matching
/// `atob`; anything else invalid returns `None`, where `atob`
/// throws.
pub fn decode_body(encoded: &str) -> Option<Vec<u8>> {
    let symbols: Vec<u8> = encoded
        .bytes()
        .filter(|byte| !byte.is_ascii_whitespace())
        .collect();
    let symbols = match symbols.iter().position(|byte| *byte == b'=') {
        Some(padding) => {
            if symbols[padding..].iter().any(|byte| *byte != b'=') || symbols.len() % 4 != 0 {
                return None;
            }
            &symbols[..padding]
        }
        None => &symbols[..],
    };
    if symbols.len() % 4 == 1 {
        return None;
    }
    let mut bytes = Vec::with_capacity(symbols.len() * 3 / 4);
    for chunk in symbols.chunks(4) {
        let mut value = 0u32;
        for symbol in chunk {
            value = (value << 6) | BASE64.iter().position(|known| known == symbol)? as u32;
        }
        value <<= 6 * (4 - chunk.len());
        bytes.extend_from_slice(&value.to_be_bytes()[1..chunk.len()]);
    }
    Some(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    // Mirrors tests/unit/capacitor-voice-over.test.mjs: binary
    // protobuf bytes survive the bridge unchanged, and a
    // `Range: bytes=0-0` validation request is headers-only.
    #[test]
    fn binary_protobuf_bytes_survive_the_bridge() {
        let bytes = [0, 127, 128, 255, 195, 169];
        let encoded = encode_body(&bytes);
        assert_eq!(decode_body(&encoded).as_deref(), Some(&bytes[..]));
        assert!(!headers_only(None));
    }

    #[test]
    fn audio_validation_requests_headers_only() {
        assert!(headers_only(Some("bytes=0-0")));
        assert!(!headers_only(Some("bytes=0-1")));
        assert_eq!(response_body(302, Vec::new()), Some(Vec::new()));
    }

    #[test]
    fn null_body_statuses_carry_no_body() {
        for status in [204, 205, 304] {
            assert_eq!(response_body(status, vec![1, 2, 3]), None);
        }
        assert_eq!(response_body(200, vec![1, 2, 3]), Some(vec![1, 2, 3]));
    }

    #[test]
    fn base64_matches_btoa_and_atob() {
        assert_eq!(encode_body(b""), "");
        assert_eq!(encode_body(b"M"), "TQ==");
        assert_eq!(encode_body(b"Ma"), "TWE=");
        assert_eq!(encode_body(b"Man"), "TWFu");
        assert_eq!(decode_body("TWFu").as_deref(), Some(&b"Man"[..]));
        assert_eq!(decode_body("TWE=").as_deref(), Some(&b"Ma"[..]));
        assert_eq!(decode_body("TQ").as_deref(), Some(&b"M"[..]));
        assert_eq!(decode_body(" TW\nFu ").as_deref(), Some(&b"Man"[..]));
        assert_eq!(decode_body("T"), None);
        assert_eq!(decode_body("TW=u"), None);
        assert_eq!(decode_body("TW$u"), None);
    }
}

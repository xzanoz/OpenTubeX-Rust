//! Pure pairing-protocol rules of
//! `src/renderer/helpers/sync-server-pairing.js`: field sets, value
//! validation, payload framing, and the comparison/verification
//! codes.
//!
//! Caller boundary: HPKE (X25519/HKDF-SHA256/AES-256-GCM), SHA-256,
//! randomness, JSON parsing/serialization of whole payloads, and
//! device-name validation stay with the caller. This module decides
//! what shapes and values are acceptable before any of that runs.

pub const PAIRING_PROTOCOL_VERSION: u8 = 1;
pub const PAIRING_QR_PREFIX: &str = "opentubex-pairing:";
pub const PAIRING_INVITE_PREFIX: &str = "opentubex-pairing-invite:";
pub const INVALID_PAIRING_CODE_MESSAGE: &str = "This is not a valid OpenTubeX pairing code";
pub const UNAUTHENTICATED_RESPONSE_MESSAGE: &str =
    "The pairing response could not be authenticated";
pub const UNSUPPORTED_PRIVACY_FORMAT_MESSAGE: &str = "Unsupported privacy format";
pub const HPKE_INFO: &[u8] = b"OpenTubeX key pairing v1";

pub const SESSION_ID_BYTES: usize = 32;
pub const DEVICE_ID_BYTES: usize = 16;
pub const PAIRING_SECRET_BYTES: usize = 32;
pub const RECIPIENT_TOKEN_BYTES: usize = 32;
pub const X25519_PUBLIC_KEY_BYTES: usize = 32;
pub const AES_256_KEY_BYTES: usize = 32;
pub const PRIVACY_SALT_BYTES: usize = 16;
pub const MAX_ORIGIN_LENGTH: usize = 512;
pub const MAX_QR_LENGTH: usize = 2048;
pub const MAX_USERNAME_BYTES: usize = 512;
pub const MAX_TOKEN_LENGTH: usize = 4096;
pub const MIN_ENCRYPTED_PAYLOAD_BYTES: usize = 96;
pub const MAX_ENCRYPTED_PAYLOAD_BYTES: usize = 1536;
pub const PRIVACY_FORMAT_VERSION: u8 = 1;

pub const QR_FIELDS: &[&str] = &[
    "version",
    "origin",
    "sessionId",
    "recipientPublicKey",
    "recipientDeviceId",
    "recipientDeviceName",
    "pairingSecret",
];
pub const BOUND_REQUEST_FIELDS: &[&str] = &[
    "version",
    "origin",
    "sessionId",
    "recipientPublicKey",
    "recipientDeviceId",
    "recipientDeviceName",
    "pairingSecret",
    "accountId",
];
pub const INVITE_FIELDS: &[&str] = &[
    "version",
    "origin",
    "sessionId",
    "pairingSecret",
    "recipientToken",
    "accountId",
];
pub const KEY_FIELDS: &[&str] = &[
    "version",
    "username",
    "token",
    "privacyKey",
    "privacySalt",
    "privacyFormat",
    "verificationCode",
];
pub const SESSION_FIELDS: &[&str] = &[
    "version",
    "id",
    "account_id",
    "recipient_public_key",
    "recipient_device_id",
    "recipient_device_name",
    "approving_device_id",
    "expires_at",
    "approved",
];

/// An object has exactly the expected fields, no more, no fewer.
pub fn has_exact_fields(keys: &[&str], fields: &[&str]) -> bool {
    keys.len() == fields.len() && fields.iter().all(|field| keys.contains(field))
}

const BASE64_URL_ALPHABET: &[u8; 64] =
    b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

/// Unpadded base64url encoding, as the protocol writes it.
pub fn bytes_to_base64_url(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let first = chunk[0] as u32;
        let second = *chunk.get(1).unwrap_or(&0) as u32;
        let third = *chunk.get(2).unwrap_or(&0) as u32;
        let triple = (first << 16) | (second << 8) | third;
        out.push(BASE64_URL_ALPHABET[(triple >> 18) as usize & 63] as char);
        out.push(BASE64_URL_ALPHABET[(triple >> 12) as usize & 63] as char);
        if chunk.len() > 1 {
            out.push(BASE64_URL_ALPHABET[(triple >> 6) as usize & 63] as char);
        }
        if chunk.len() > 2 {
            out.push(BASE64_URL_ALPHABET[triple as usize & 63] as char);
        }
    }
    out
}

/// Canonical unpadded base64url decoding: only `[\w-]` characters,
/// and re-encoding the bytes must reproduce the input exactly, which
/// rejects padding and non-zero trailing bits. `expected_length`
/// pins the decoded size when given.
pub fn base64_url_to_bytes(value: &str, expected_length: Option<usize>) -> Option<Vec<u8>> {
    if value.is_empty()
        || !value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
    {
        return None;
    }
    let mut bytes = Vec::with_capacity(value.len() * 3 / 4);
    let mut accumulator: u32 = 0;
    let mut bits = 0u32;
    for byte in value.bytes() {
        let digit = BASE64_URL_ALPHABET.iter().position(|&c| c == byte)? as u32;
        accumulator = (accumulator << 6) | digit;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            bytes.push((accumulator >> bits) as u8);
        }
    }
    if expected_length.is_some_and(|length| bytes.len() != length) {
        return None;
    }
    (bytes_to_base64_url(&bytes) == value).then_some(bytes)
}

pub fn is_canonical_base64_url(value: &str, expected_length: usize) -> bool {
    base64_url_to_bytes(value, Some(expected_length)).is_some()
}

/// A pairing origin must already be in normalized form: the source
/// parses it as a URL, strips credentials, query, fragment, a
/// trailing `/docs` or `/v1`, and a trailing slash, then requires
/// the result to equal the input, be `https`, and fit the cap. So
/// anything the URL parser would rewrite is rejected here too.
pub fn is_normalized_pairing_origin(origin: &str) -> bool {
    if origin.len() > MAX_ORIGIN_LENGTH || !origin.starts_with("https://") {
        return false;
    }
    let rest = &origin["https://".len()..];
    if rest.is_empty()
        || rest.ends_with('/')
        || rest.contains(['?', '#', '@', '\\', ' ', '\t', '\n', '\r'])
        || rest.chars().any(char::is_control)
    {
        return false;
    }
    let (authority, path) = match rest.find('/') {
        Some(index) => (&rest[..index], &rest[index..]),
        None => (rest, ""),
    };
    if authority.is_empty() || authority != authority.to_ascii_lowercase() {
        return false;
    }
    if let Some((host, port)) = authority.rsplit_once(':') {
        // A default or zero-padded port would be rewritten away.
        if host.is_empty()
            || port.is_empty()
            || !port.bytes().all(|byte| byte.is_ascii_digit())
            || (port.len() > 1 && port.starts_with('0'))
            || port
                .parse::<u32>()
                .is_ok_and(|port| port == 443 || port > 65535)
        {
            return false;
        }
    }
    // Dot segments resolve away in URL parsing, and the stripped
    // suffixes may not be present at all.
    !path
        .split('/')
        .any(|segment| segment == "." || segment == "..")
        && !path.ends_with("/docs")
        && !path.ends_with("/v1")
}

/// Account IDs are lowercase UUIDs.
pub fn is_valid_account_id(account_id: &str) -> bool {
    let groups = [8usize, 4, 4, 4, 12];
    let mut parts = account_id.split('-');
    groups.iter().all(|&length| {
        parts.next().is_some_and(|part| {
            part.len() == length
                && part
                    .bytes()
                    .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
        })
    }) && parts.next().is_none()
}

/// A username is non-empty, untrimmed, within the byte cap, and
/// free of control characters.
pub fn is_valid_username(username: &str) -> bool {
    !username.is_empty()
        && username.trim() == username
        && username.len() <= MAX_USERNAME_BYTES
        && !username.chars().any(is_control_character)
}

fn is_control_character(character: char) -> bool {
    matches!(character, '\u{0}'..='\u{1f}' | '\u{7f}'..='\u{9f}')
}

/// A session token is `[\w.-]+` within the length cap.
pub fn is_valid_token(token: &str) -> bool {
    !token.is_empty()
        && token.len() <= MAX_TOKEN_LENGTH
        && token
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'.' | b'-'))
}

/// Six digits, leading zeros kept.
pub fn is_valid_verification_code(code: &str) -> bool {
    code.len() == 6 && code.bytes().all(|byte| byte.is_ascii_digit())
}

/// The six-digit code both devices show: the first big-endian u32
/// of the request digest modulo a million, zero-padded. The caller
/// hashes the serialized request.
pub fn comparison_code(digest_prefix: [u8; 4]) -> String {
    format!("{:06}", u32::from_be_bytes(digest_prefix) % 1_000_000)
}

/// Rejection-sampling bound for an unbiased verification code from
/// a random u32; values at or above it are redrawn.
pub const VERIFICATION_CODE_LIMIT: u32 = (u32::MAX as u64 / 1_000_000 * 1_000_000) as u32;

pub fn verification_code_from_random(value: u32) -> Option<String> {
    (value < VERIFICATION_CODE_LIMIT).then(|| format!("{:06}", value % 1_000_000))
}

/// The framed encrypted payload: version byte, encapsulated key,
/// ciphertext, within the size bounds. The caller base64url-encodes
/// the result.
pub fn serialize_encrypted_payload(encapsulated_key: &[u8], ciphertext: &[u8]) -> Option<Vec<u8>> {
    if encapsulated_key.len() != X25519_PUBLIC_KEY_BYTES {
        return None;
    }
    let mut payload = Vec::with_capacity(1 + encapsulated_key.len() + ciphertext.len());
    payload.push(PAIRING_PROTOCOL_VERSION);
    payload.extend_from_slice(encapsulated_key);
    payload.extend_from_slice(ciphertext);
    (MIN_ENCRYPTED_PAYLOAD_BYTES..=MAX_ENCRYPTED_PAYLOAD_BYTES)
        .contains(&payload.len())
        .then_some(payload)
}

/// Splits a framed payload back into encapsulated key and
/// ciphertext, checking version and size bounds.
pub fn parse_encrypted_payload(payload: &[u8]) -> Option<(&[u8], &[u8])> {
    if !(MIN_ENCRYPTED_PAYLOAD_BYTES..=MAX_ENCRYPTED_PAYLOAD_BYTES).contains(&payload.len())
        || payload.first() != Some(&PAIRING_PROTOCOL_VERSION)
    {
        return None;
    }
    Some(payload[1..].split_at(X25519_PUBLIC_KEY_BYTES))
}

/// A QR/invite payload fits when prefix plus encoded body stays
/// within the cap; the same cap applies when decoding.
pub fn payload_fits(prefix: &str, encoded_body_length: usize) -> bool {
    prefix.len() + encoded_body_length <= MAX_QR_LENGTH
}

/// The body of a prefixed payload, when the prefix matches and the
/// whole payload fits the cap.
pub fn payload_body<'a>(prefix: &str, payload: &'a str) -> Option<&'a str> {
    if payload.len() > MAX_QR_LENGTH {
        return None;
    }
    payload.strip_prefix(prefix)
}

/// The claims segment of a dotted session token, whose `sub` the
/// caller reads as the account ID.
pub fn token_claims_segment(token: &str) -> Option<&str> {
    token.split('.').nth(1)
}

/// The HPKE additional data binding a sealed key to its request, in
/// the source's exact JSON field order. Field values are validated
/// base64url/UUID/origin strings; quotes and backslashes are escaped
/// the JSON way regardless.
pub fn encryption_context_json(
    origin: &str,
    account_id: &str,
    session_id: &str,
    recipient_public_key: &str,
    recipient_device_id: &str,
    approving_device_id: &str,
) -> String {
    format!(
        "{{\"version\":{},\"origin\":\"{}\",\"accountId\":\"{}\",\"sessionId\":\"{}\",\"recipientPublicKey\":\"{}\",\"recipientDeviceId\":\"{}\",\"approvingDeviceId\":\"{}\"}}",
        PAIRING_PROTOCOL_VERSION,
        escape_json(origin),
        escape_json(account_id),
        escape_json(session_id),
        escape_json(recipient_public_key),
        escape_json(recipient_device_id),
        escape_json(approving_device_id),
    )
}

fn escape_json(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for character in value.chars() {
        match character {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            character if is_control_character(character) => {
                out.push_str(&format!("\\u{:04x}", character as u32));
            }
            character => out.push(character),
        }
    }
    out
}

/// The request fields a session must echo back, as the caller read
/// them from the session record.
#[derive(Debug, Clone, Copy)]
pub struct PairingSession<'a> {
    pub keys: &'a [&'a str],
    pub version: u8,
    pub id: &'a str,
    pub account_id: Option<&'a str>,
    pub recipient_public_key: &'a str,
    pub recipient_device_id: &'a str,
    pub recipient_device_name: &'a str,
    pub approving_device_id: Option<&'a str>,
    pub expires_at_ms: i64,
    pub approved: bool,
}

#[derive(Debug, Clone, Copy)]
pub struct PairingRequest<'a> {
    pub session_id: &'a str,
    pub account_id: Option<&'a str>,
    pub recipient_public_key: &'a str,
    pub recipient_device_id: &'a str,
    pub recipient_device_name: &'a str,
}

/// A session matches its request when every echoed field agrees, the
/// approval state is the expected one (with a canonical approving
/// device id only once approved), and it has not expired. The
/// caller validates the request itself first; an invalid request
/// never matches.
pub fn pairing_session_matches_request(
    session: &PairingSession<'_>,
    request: &PairingRequest<'_>,
    approved: bool,
    now_ms: i64,
) -> bool {
    has_exact_fields(session.keys, SESSION_FIELDS)
        && session.version == PAIRING_PROTOCOL_VERSION
        && session.id == request.session_id
        && session.account_id == request.account_id
        && session.recipient_public_key == request.recipient_public_key
        && session.recipient_device_id == request.recipient_device_id
        && session.recipient_device_name == request.recipient_device_name
        && session.approved == approved
        && if approved {
            session
                .approving_device_id
                .is_some_and(|id| is_canonical_base64_url(id, DEVICE_ID_BYTES))
        } else {
            session.approving_device_id.is_none()
        }
        && session.expires_at_ms > now_ms
}

/// Which device id a new recipient uses: the saved one when it is
/// canonical, otherwise a fresh random one the caller generates.
pub fn saved_device_id_is_reusable(saved_device_id: Option<&str>) -> bool {
    saved_device_id.is_some_and(|id| is_canonical_base64_url(id, DEVICE_ID_BYTES))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn field_sets_are_exact() {
        assert!(has_exact_fields(QR_FIELDS, QR_FIELDS));
        let mut shuffled = QR_FIELDS.to_vec();
        shuffled.reverse();
        assert!(has_exact_fields(&shuffled, QR_FIELDS));
        assert!(!has_exact_fields(&QR_FIELDS[..6], QR_FIELDS));
        assert!(!has_exact_fields(BOUND_REQUEST_FIELDS, QR_FIELDS));
        assert_eq!(BOUND_REQUEST_FIELDS.len(), QR_FIELDS.len() + 1);
    }

    #[test]
    fn base64_url_round_trip_and_canonical_form() {
        assert_eq!(bytes_to_base64_url(&[0xff, 0xee]), "_-4");
        assert_eq!(bytes_to_base64_url(b"hello"), "aGVsbG8");
        assert_eq!(base64_url_to_bytes("aGVsbG8", Some(5)).unwrap(), b"hello");
        assert_eq!(base64_url_to_bytes("aGVsbG8=", None), None);
        assert_eq!(base64_url_to_bytes("aGVsbG8", Some(4)), None);
        // Non-zero trailing bits are not canonical.
        assert_eq!(base64_url_to_bytes("_-5", None), None);
        assert_eq!(base64_url_to_bytes("", None), None);
        assert_eq!(base64_url_to_bytes("a b", None), None);
        let id = bytes_to_base64_url(&[7u8; DEVICE_ID_BYTES]);
        assert!(is_canonical_base64_url(&id, DEVICE_ID_BYTES));
        assert!(saved_device_id_is_reusable(Some(&id)));
        assert!(!saved_device_id_is_reusable(Some("short")));
        assert!(!saved_device_id_is_reusable(None));
    }

    #[test]
    fn origins_must_be_normalized_https() {
        assert!(is_normalized_pairing_origin("https://sync.example.com"));
        assert!(is_normalized_pairing_origin(
            "https://sync.example.com:8443/base"
        ));
        assert!(!is_normalized_pairing_origin("http://sync.example.com"));
        assert!(!is_normalized_pairing_origin("https://sync.example.com/"));
        assert!(!is_normalized_pairing_origin(
            "https://sync.example.com/docs"
        ));
        assert!(!is_normalized_pairing_origin("https://sync.example.com/v1"));
        assert!(!is_normalized_pairing_origin(
            "https://user@sync.example.com"
        ));
        assert!(!is_normalized_pairing_origin(
            "https://sync.example.com?x=1"
        ));
        assert!(!is_normalized_pairing_origin("https://SYNC.example.com"));
        assert!(!is_normalized_pairing_origin(
            "https://sync.example.com:443"
        ));
        assert!(!is_normalized_pairing_origin(
            "https://sync.example.com/a/../b"
        ));
        let long = format!("https://{}.example.com", "a".repeat(520));
        assert!(!is_normalized_pairing_origin(&long));
    }

    #[test]
    fn value_validators() {
        assert!(is_valid_account_id("123e4567-e89b-12d3-a456-426614174000"));
        assert!(!is_valid_account_id("123E4567-e89b-12d3-a456-426614174000"));
        assert!(!is_valid_account_id("123e4567e89b12d3a456426614174000"));
        assert!(is_valid_username("zan"));
        assert!(!is_valid_username(" zan"));
        assert!(!is_valid_username(""));
        assert!(!is_valid_username("a\u{7}b"));
        assert!(!is_valid_username(&"a".repeat(MAX_USERNAME_BYTES + 1)));
        assert!(is_valid_token("abc.DEF-123_"));
        assert!(!is_valid_token(""));
        assert!(!is_valid_token("a/b"));
        assert!(!is_valid_token(&"a".repeat(MAX_TOKEN_LENGTH + 1)));
        assert!(is_valid_verification_code("012345"));
        assert!(!is_valid_verification_code("12345"));
        assert!(!is_valid_verification_code("12345a"));
    }

    #[test]
    fn codes_are_six_digits() {
        assert_eq!(comparison_code([0, 0, 0, 42]), "000042");
        assert_eq!(comparison_code(u32::MAX.to_be_bytes()), "967295");
        assert_eq!(verification_code_from_random(42).as_deref(), Some("000042"));
        assert_eq!(verification_code_from_random(VERIFICATION_CODE_LIMIT), None);
        assert!(verification_code_from_random(VERIFICATION_CODE_LIMIT - 1).is_some());
    }

    #[test]
    fn encrypted_payload_framing() {
        let enc = [9u8; X25519_PUBLIC_KEY_BYTES];
        let ciphertext = [1u8; 80];
        let payload = serialize_encrypted_payload(&enc, &ciphertext).unwrap();
        assert_eq!(payload.len(), 1 + 32 + 80);
        assert_eq!(payload[0], PAIRING_PROTOCOL_VERSION);
        let (parsed_enc, parsed_ciphertext) = parse_encrypted_payload(&payload).unwrap();
        assert_eq!(parsed_enc, &enc);
        assert_eq!(parsed_ciphertext, &ciphertext);
        // Too short, too long, wrong key size, wrong version.
        assert_eq!(serialize_encrypted_payload(&enc, &[1u8; 10]), None);
        assert_eq!(serialize_encrypted_payload(&enc, &[1u8; 2000]), None);
        assert_eq!(serialize_encrypted_payload(&[9u8; 31], &ciphertext), None);
        let mut wrong_version = payload.clone();
        wrong_version[0] = 2;
        assert_eq!(parse_encrypted_payload(&wrong_version), None);
        assert_eq!(parse_encrypted_payload(&payload[..50]), None);
    }

    #[test]
    fn payload_prefix_and_cap() {
        assert!(payload_fits(
            PAIRING_QR_PREFIX,
            MAX_QR_LENGTH - PAIRING_QR_PREFIX.len()
        ));
        assert!(!payload_fits(PAIRING_QR_PREFIX, MAX_QR_LENGTH));
        let payload = format!("{PAIRING_INVITE_PREFIX}abc");
        assert_eq!(payload_body(PAIRING_INVITE_PREFIX, &payload), Some("abc"));
        assert_eq!(payload_body(PAIRING_QR_PREFIX, &payload), None);
        let huge = format!("{PAIRING_QR_PREFIX}{}", "a".repeat(MAX_QR_LENGTH));
        assert_eq!(payload_body(PAIRING_QR_PREFIX, &huge), None);
        assert_eq!(token_claims_segment("head.claims.sig"), Some("claims"));
        assert_eq!(token_claims_segment("nodots"), None);
    }

    #[test]
    fn encryption_context_is_exact_json() {
        let json = encryption_context_json(
            "https://sync.example.com",
            "123e4567-e89b-12d3-a456-426614174000",
            "session",
            "key",
            "recipient",
            "approver",
        );
        assert_eq!(
            json,
            "{\"version\":1,\"origin\":\"https://sync.example.com\",\"accountId\":\"123e4567-e89b-12d3-a456-426614174000\",\"sessionId\":\"session\",\"recipientPublicKey\":\"key\",\"recipientDeviceId\":\"recipient\",\"approvingDeviceId\":\"approver\"}"
        );
    }

    #[test]
    fn session_matching() {
        let approver = bytes_to_base64_url(&[3u8; DEVICE_ID_BYTES]);
        let request = PairingRequest {
            session_id: "session",
            account_id: Some("account"),
            recipient_public_key: "key",
            recipient_device_id: "device",
            recipient_device_name: "Phone",
        };
        let session = PairingSession {
            keys: SESSION_FIELDS,
            version: 1,
            id: "session",
            account_id: Some("account"),
            recipient_public_key: "key",
            recipient_device_id: "device",
            recipient_device_name: "Phone",
            approving_device_id: None,
            expires_at_ms: 2000,
            approved: false,
        };
        assert!(pairing_session_matches_request(
            &session, &request, false, 1000
        ));
        assert!(!pairing_session_matches_request(
            &session, &request, false, 2000
        ));
        assert!(!pairing_session_matches_request(
            &session, &request, true, 1000
        ));
        let approved = PairingSession {
            approving_device_id: Some(&approver),
            approved: true,
            ..session
        };
        assert!(pairing_session_matches_request(
            &approved, &request, true, 1000
        ));
        let wrong_name = PairingSession {
            recipient_device_name: "Tablet",
            ..session
        };
        assert!(!pairing_session_matches_request(
            &wrong_name,
            &request,
            false,
            1000
        ));
    }
}

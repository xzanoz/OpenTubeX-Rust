//! Canonical QR and invite payload codec of
//! `src/renderer/helpers/sync-server-pairing.js`:
//! `createPairingQrPayload`, `parsePairingQrPayload`,
//! `createPairingInvitePayload`, and `parsePairingInvitePayload`,
//! with the composite `validatePairingRequest` and
//! `validatePairingInvite` checks behind them, plus
//! `pairingComparisonCode` over an inlined SHA-256. The bound request
//! (`bindPairingRequestToAccount`), the request rebuilt from an
//! invite session (`pairingRequestFromInviteSession`, expiry
//! included), and the key payload plaintext validation inside
//! `encryptPairingKey`/`decryptPairingKey` live here too.
//!
//! Caller boundary: randomness and HPKE key transfer live in
//! [`crate::sync_pairing_transfer`] behind caller-supplied
//! traits; mapping a `None` parse result to
//! [`crate::sync_server_pairing::INVALID_PAIRING_CODE_MESSAGE`].
//! `syncServerTokenAccountId` also stays with the caller: its
//! claims are general JSON, not one of these canonical payloads.
//! The protocol version is fixed at
//! [`crate::sync_server_pairing::PAIRING_PROTOCOL_VERSION`] and the
//! privacy format at
//! [`crate::sync_server_pairing::PRIVACY_FORMAT_VERSION`], so the
//! structs below do not carry them. Accepted divergences, all
//! stricter than the source: a device name containing a lone
//! UTF-16 surrogate escape, which JavaScript strings can hold and
//! Rust strings cannot, is rejected here, as are IPv6-literal
//! origins and an `@` in the origin path, which
//! [`crate::sync_server_pairing::is_normalized_pairing_origin`]
//! does not accept. None can come from a real device name field or
//! a sync server origin the app itself produced.

use crate::sync_server_pairing::{
    base64_url_to_bytes, bytes_to_base64_url, has_exact_fields, is_normalized_pairing_origin,
    is_valid_account_id, is_valid_token, is_valid_username, is_valid_verification_code,
    pairing_session_matches_request, payload_body, payload_fits, PairingRequest, PairingSession,
    AES_256_KEY_BYTES, DEVICE_ID_BYTES, INVITE_FIELDS, KEY_FIELDS, MAX_ENCRYPTED_PAYLOAD_BYTES,
    PAIRING_INVITE_PREFIX, PAIRING_PROTOCOL_VERSION, PAIRING_QR_PREFIX, PAIRING_SECRET_BYTES,
    PRIVACY_FORMAT_VERSION, PRIVACY_SALT_BYTES, QR_FIELDS, RECIPIENT_TOKEN_BYTES, SESSION_ID_BYTES,
    X25519_PUBLIC_KEY_BYTES,
};
use crate::sync_server_protocol::is_valid_sync_server_device_name;

/// The request a device being added shows as a QR code
/// (`validatePairingRequest`).
#[derive(Clone, PartialEq, Eq)]
pub struct PairingQrRequest {
    pub origin: String,
    pub session_id: String,
    pub recipient_public_key: String,
    pub recipient_device_id: String,
    pub recipient_device_name: String,
    pub pairing_secret: String,
}

/// The invite a connected device shows to the device being added
/// (`validatePairingInvite`).
#[derive(Clone, PartialEq, Eq)]
pub struct PairingInvite {
    pub origin: String,
    pub session_id: String,
    pub pairing_secret: String,
    pub recipient_token: String,
    pub account_id: String,
}

// Secrets never reach logs through Debug.
impl std::fmt::Debug for PairingQrRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PairingQrRequest")
            .field("origin", &self.origin)
            .field("session_id", &self.session_id)
            .field("recipient_public_key", &"[redacted]")
            .field("recipient_device_id", &self.recipient_device_id)
            .field("recipient_device_name", &self.recipient_device_name)
            .field("pairing_secret", &"[redacted]")
            .finish()
    }
}
impl std::fmt::Debug for PairingInvite {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PairingInvite")
            .field("origin", &self.origin)
            .field("session_id", &self.session_id)
            .field("pairing_secret", &"[redacted]")
            .field("recipient_token", &"[redacted]")
            .field("account_id", &self.account_id)
            .finish()
    }
}
impl std::fmt::Debug for PairingKeyPayload {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PairingKeyPayload")
            .field("username", &self.username)
            .field("token", &"[redacted]")
            .field("privacy_key", &"[redacted]")
            .field("privacy_salt", &"[redacted]")
            .field("verification_code", &"[redacted]")
            .finish()
    }
}

fn is_canonical_base64_url(value: &str, expected_length: usize) -> bool {
    base64_url_to_bytes(value, Some(expected_length)).is_some()
}

/// The source's `normalizePairingOrigin` requires the URL parser's
/// serialization to reproduce the input, so anything the parser
/// would rewrite is rejected. `is_normalized_pairing_origin`
/// covers most of that; this adds the rewrites it misses:
/// non-ASCII (percent-encoded path, punycoded host), the path
/// percent-encode set, a percent-encoded host, percent-encoded
/// dot segments, a port past 65535, and a host that ends in a
/// number without being a canonical dotted quad, which the parser
/// reads as an IPv4 address in some other spelling.
fn is_wire_pairing_origin(origin: &str) -> bool {
    if !is_normalized_pairing_origin(origin)
        || !origin.is_ascii()
        || origin.contains(['"', '<', '>', '`', '^', '{', '}'])
    {
        return false;
    }
    let rest = &origin["https://".len()..];
    let (authority, path) = match rest.find('/') {
        Some(index) => (&rest[..index], &rest[index..]),
        None => (rest, ""),
    };
    if authority.contains('%')
        || path.split('/').any(|segment| {
            [".%2e", "%2e.", "%2e", "%2e%2e"]
                .iter()
                .any(|dot| segment.eq_ignore_ascii_case(dot))
        })
    {
        return false;
    }
    let (host, port) = if let Some(end) = authority.find(']') {
        (&authority[..=end], authority[end + 1..].strip_prefix(':'))
    } else {
        match authority.rsplit_once(':') {
            Some((host, port)) => (host, Some(port)),
            None => (authority, None),
        }
    };
    if port.is_some_and(|port| port.parse::<u64>().map_or(true, |port| port > 65535)) {
        return false;
    }
    is_canonical_host(host)
}

fn is_canonical_host(host: &str) -> bool {
    if host.starts_with('[') {
        // IPv6 literals are already rejected upstream; do not
        // second-guess that check here.
        return true;
    }
    let parts: Vec<&str> = host.split('.').collect();
    let mut checked = parts.as_slice();
    if checked.len() > 1 && checked.last() == Some(&"") {
        checked = &checked[..checked.len() - 1];
    }
    let ends_in_number = checked.last().is_some_and(|last| {
        !last.is_empty()
            && (last.bytes().all(|byte| byte.is_ascii_digit())
                || last
                    .strip_prefix("0x")
                    .is_some_and(|hex| hex.bytes().all(|byte| byte.is_ascii_hexdigit())))
    });
    !ends_in_number
        || (parts.len() == 4
            && parts.iter().all(|part| {
                !part.is_empty()
                    && part.bytes().all(|byte| byte.is_ascii_digit())
                    && (part.len() == 1 || !part.starts_with('0'))
                    && part.parse::<u16>().is_ok_and(|octet| octet <= 255)
            }))
}

/// JavaScript `trim` also strips U+FEFF, which Rust `trim` keeps,
/// so a name or username edged with it is untrimmed in the source
/// and rejected there.
fn has_no_bom_edges(value: &str) -> bool {
    !value.starts_with('\u{feff}') && !value.ends_with('\u{feff}')
}

fn is_wire_device_name(name: &str) -> bool {
    is_valid_sync_server_device_name(name) && has_no_bom_edges(name)
}

/// Every field of a QR request in its accepted shape: normalized
/// HTTPS origin, canonical base64url identifiers of the protocol
/// sizes, and a valid device name.
pub fn is_valid_pairing_qr_request(request: &PairingQrRequest) -> bool {
    is_wire_pairing_origin(&request.origin)
        && is_canonical_base64_url(&request.session_id, SESSION_ID_BYTES)
        && is_canonical_base64_url(&request.recipient_public_key, X25519_PUBLIC_KEY_BYTES)
        && is_canonical_base64_url(&request.recipient_device_id, DEVICE_ID_BYTES)
        && is_wire_device_name(&request.recipient_device_name)
        && is_canonical_base64_url(&request.pairing_secret, PAIRING_SECRET_BYTES)
}

/// Every field of an invite in its accepted shape.
pub fn is_valid_pairing_invite(invite: &PairingInvite) -> bool {
    is_wire_pairing_origin(&invite.origin)
        && is_canonical_base64_url(&invite.session_id, SESSION_ID_BYTES)
        && is_canonical_base64_url(&invite.pairing_secret, PAIRING_SECRET_BYTES)
        && is_canonical_base64_url(&invite.recipient_token, RECIPIENT_TOKEN_BYTES)
        && is_valid_account_id(&invite.account_id)
}

/// A QR request bound to the account that may approve it
/// (`validateBoundPairingRequest`, the `BOUND_REQUEST_FIELDS`
/// shape). Never a wire payload itself; it is what the encryption
/// context and the session match are checked against.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoundPairingQrRequest {
    pub request: PairingQrRequest,
    pub account_id: String,
}

pub fn is_valid_bound_pairing_qr_request(bound: &BoundPairingQrRequest) -> bool {
    is_valid_pairing_qr_request(&bound.request) && is_valid_account_id(&bound.account_id)
}

/// `bindPairingRequestToAccount`.
pub fn bind_pairing_request_to_account(
    request: PairingQrRequest,
    account_id: String,
) -> Option<BoundPairingQrRequest> {
    let bound = BoundPairingQrRequest {
        request,
        account_id,
    };
    is_valid_bound_pairing_qr_request(&bound).then_some(bound)
}

/// The largest integer JavaScript represents exactly; the source
/// requires `expires_at` to be a safe integer.
const MAX_SAFE_INTEGER_MS: i64 = 9_007_199_254_740_991;

/// `pairingRequestFromInviteSession`: rebuilds the pairing request
/// from an unclaimed session a new device created for this
/// device's invite. The session must echo the invite, still be
/// unclaimed and unapproved, and not have expired at `now_ms`
/// (the source compares against `Date.now()`).
pub fn pairing_request_from_invite_session(
    invite: &PairingInvite,
    session: &PairingSession<'_>,
    now_ms: i64,
) -> Option<PairingQrRequest> {
    if !is_valid_pairing_invite(invite) || session.expires_at_ms > MAX_SAFE_INTEGER_MS {
        return None;
    }
    let request = PairingQrRequest {
        origin: invite.origin.clone(),
        session_id: invite.session_id.clone(),
        recipient_public_key: session.recipient_public_key.to_owned(),
        recipient_device_id: session.recipient_device_id.to_owned(),
        recipient_device_name: session.recipient_device_name.to_owned(),
        pairing_secret: invite.pairing_secret.clone(),
    };
    if !is_valid_pairing_qr_request(&request) {
        return None;
    }
    let expected = PairingRequest {
        session_id: &request.session_id,
        account_id: None,
        recipient_public_key: &request.recipient_public_key,
        recipient_device_id: &request.recipient_device_id,
        recipient_device_name: &request.recipient_device_name,
    };
    pairing_session_matches_request(session, &expected, false, now_ms).then_some(request)
}

/// The plaintext sealed by HPKE in `encryptPairingKey` and checked
/// after opening in `decryptPairingKey` (the `KEY_FIELDS` shape).
/// Key and salt are canonical base64url here; the caller converts
/// to and from the standard base64 the privacy store keeps.
#[derive(Clone, PartialEq, Eq)]
pub struct PairingKeyPayload {
    pub username: String,
    pub token: String,
    pub privacy_key: String,
    pub privacy_salt: String,
    pub verification_code: String,
}

pub fn is_valid_pairing_key_payload(payload: &PairingKeyPayload) -> bool {
    is_valid_username(&payload.username)
        && has_no_bom_edges(&payload.username)
        && is_valid_token(&payload.token)
        && is_canonical_base64_url(&payload.privacy_key, AES_256_KEY_BYTES)
        && is_canonical_base64_url(&payload.privacy_salt, PRIVACY_SALT_BYTES)
        && is_valid_verification_code(&payload.verification_code)
}

/// `JSON.stringify` escaping: quotes, backslashes, and control
/// characters, everything else raw.
fn escape_json_string(value: &str, out: &mut String) {
    out.push('"');
    for character in value.chars() {
        match character {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            character if (character as u32) < 0x20 => {
                out.push_str(&format!("\\u{:04x}", character as u32));
            }
            character => out.push(character),
        }
    }
    out.push('"');
}

enum FieldValue {
    Text(String),
    Number(f64),
}

/// Serializes fields in the given order exactly as `JSON.stringify`
/// would: the version as a bare number, the rest as strings.
fn serialize_fields(fields: &[(&str, FieldValue)]) -> String {
    let mut out = String::from("{");
    for (index, (key, value)) in fields.iter().enumerate() {
        if index > 0 {
            out.push(',');
        }
        escape_json_string(key, &mut out);
        out.push(':');
        match value {
            FieldValue::Text(text) => escape_json_string(text, &mut out),
            // The only numbers in these payloads are the version
            // and the privacy format, both pinned to 1 by
            // validation. Any other value formats to something the
            // canonical comparison rejects, as `JSON.stringify`
            // would not reproduce its spelling either.
            FieldValue::Number(number) => out.push_str(&number.to_string()),
        }
    }
    out.push('}');
    out
}

/// The canonical JSON of a QR request, in `QR_FIELDS` order. This is
/// the payload body before base64url encoding and the exact input
/// `pairingComparisonCode` hashes, so a request parsed from a
/// shuffled-field payload still hashes the same on both devices.
pub fn pairing_qr_request_json(request: &PairingQrRequest) -> String {
    serialize_fields(&[
        (
            "version",
            FieldValue::Number(PAIRING_PROTOCOL_VERSION as f64),
        ),
        ("origin", FieldValue::Text(request.origin.clone())),
        ("sessionId", FieldValue::Text(request.session_id.clone())),
        (
            "recipientPublicKey",
            FieldValue::Text(request.recipient_public_key.clone()),
        ),
        (
            "recipientDeviceId",
            FieldValue::Text(request.recipient_device_id.clone()),
        ),
        (
            "recipientDeviceName",
            FieldValue::Text(request.recipient_device_name.clone()),
        ),
        (
            "pairingSecret",
            FieldValue::Text(request.pairing_secret.clone()),
        ),
    ])
}

fn pairing_invite_json(invite: &PairingInvite) -> String {
    serialize_fields(&[
        (
            "version",
            FieldValue::Number(PAIRING_PROTOCOL_VERSION as f64),
        ),
        ("origin", FieldValue::Text(invite.origin.clone())),
        ("sessionId", FieldValue::Text(invite.session_id.clone())),
        (
            "pairingSecret",
            FieldValue::Text(invite.pairing_secret.clone()),
        ),
        (
            "recipientToken",
            FieldValue::Text(invite.recipient_token.clone()),
        ),
        ("accountId", FieldValue::Text(invite.account_id.clone())),
    ])
}

/// The canonical JSON of a key payload, in `KEY_FIELDS` order:
/// the exact plaintext `encryptPairingKey` seals, for a payload
/// that passes [`is_valid_pairing_key_payload`]. A privacy format
/// other than [`PRIVACY_FORMAT_VERSION`] is the caller's
/// unsupported-format error, checked before this is built.
pub fn pairing_key_payload_json(payload: &PairingKeyPayload) -> String {
    serialize_fields(&[
        (
            "version",
            FieldValue::Number(PAIRING_PROTOCOL_VERSION as f64),
        ),
        ("username", FieldValue::Text(payload.username.clone())),
        ("token", FieldValue::Text(payload.token.clone())),
        ("privacyKey", FieldValue::Text(payload.privacy_key.clone())),
        (
            "privacySalt",
            FieldValue::Text(payload.privacy_salt.clone()),
        ),
        (
            "privacyFormat",
            FieldValue::Number(PRIVACY_FORMAT_VERSION as f64),
        ),
        (
            "verificationCode",
            FieldValue::Text(payload.verification_code.clone()),
        ),
    ])
}

/// SHA-256 (FIPS 180-4), inlined so the comparison code needs no
/// dependency and no caller-provided digest. Verified against the
/// NIST example vectors in the tests below.
pub(crate) fn sha256(data: &[u8]) -> [u8; 32] {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut state: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut message = data.to_vec();
    message.push(0x80);
    while message.len() % 64 != 56 {
        message.push(0);
    }
    message.extend_from_slice(&bit_len.to_be_bytes());

    for block in message.chunks_exact(64) {
        let mut w = [0u32; 64];
        for (i, word) in block.chunks_exact(4).enumerate() {
            w[i] = u32::from_be_bytes(word.try_into().unwrap());
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = state;
        for i in 0..64 {
            let sum1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let choose = (e & f) ^ (!e & g);
            let temp1 = h
                .wrapping_add(sum1)
                .wrapping_add(choose)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let sum0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let majority = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = sum0.wrapping_add(majority);
            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }
        for (slot, value) in state.iter_mut().zip([a, b, c, d, e, f, g, h]) {
            *slot = slot.wrapping_add(value);
        }
    }
    let mut digest = [0u8; 32];
    for (slot, word) in digest.chunks_exact_mut(4).zip(state) {
        slot.copy_from_slice(&word.to_be_bytes());
    }
    digest
}

/// `pairingComparisonCode`: the six-digit code both devices show
/// before an invite is approved. The source rebuilds the request
/// in `QR_FIELDS` order, validates it, hashes the UTF-8 JSON with
/// SHA-256, and takes the first big-endian u32 modulo a million,
/// zero-padded. An invalid request is the source's throw, here
/// `None`.
pub fn pairing_comparison_code(request: &PairingQrRequest) -> Option<String> {
    if !is_valid_pairing_qr_request(request) {
        return None;
    }
    let digest = sha256(pairing_qr_request_json(request).as_bytes());
    let value = u32::from_be_bytes(digest[..4].try_into().unwrap());
    Some(format!("{:06}", value % 1_000_000))
}

fn encode_payload(prefix: &str, json: &str) -> Option<String> {
    let body = bytes_to_base64_url(json.as_bytes());
    payload_fits(prefix, body.len()).then(|| format!("{prefix}{body}"))
}

/// `createPairingQrPayload`: validates, then frames the request.
pub fn create_pairing_qr_payload(request: &PairingQrRequest) -> Option<String> {
    is_valid_pairing_qr_request(request)
        .then(|| encode_payload(PAIRING_QR_PREFIX, &pairing_qr_request_json(request)))
        .flatten()
}

/// `createPairingInvitePayload`: validates, then frames the invite.
pub fn create_pairing_invite_payload(invite: &PairingInvite) -> Option<String> {
    is_valid_pairing_invite(invite)
        .then(|| encode_payload(PAIRING_INVITE_PREFIX, &pairing_invite_json(invite)))
        .flatten()
}

/// A strict parser for the one JSON shape these payloads carry: a
/// flat object whose values are strings or numbers, keys unique.
/// Anything else is rejected, as the source's field validation
/// rejects it too.
struct FlatObjectParser<'a> {
    chars: std::iter::Peekable<std::str::Chars<'a>>,
}

impl FlatObjectParser<'_> {
    fn skip_whitespace(&mut self) {
        while matches!(self.chars.peek(), Some(' ' | '\t' | '\n' | '\r')) {
            self.chars.next();
        }
    }

    fn expect(&mut self, expected: char) -> Option<()> {
        self.skip_whitespace();
        (self.chars.next() == Some(expected)).then_some(())
    }

    fn parse_string(&mut self) -> Option<String> {
        self.skip_whitespace();
        if self.chars.next() != Some('"') {
            return None;
        }
        let mut out = String::new();
        loop {
            match self.chars.next()? {
                '"' => return Some(out),
                '\\' => match self.chars.next()? {
                    '"' => out.push('"'),
                    '\\' => out.push('\\'),
                    '/' => out.push('/'),
                    'b' => out.push('\u{8}'),
                    'f' => out.push('\u{c}'),
                    'n' => out.push('\n'),
                    'r' => out.push('\r'),
                    't' => out.push('\t'),
                    'u' => out.push(self.parse_unicode_escape()?),
                    _ => return None,
                },
                character if (character as u32) < 0x20 => return None,
                character => out.push(character),
            }
        }
    }

    fn parse_hex4(&mut self) -> Option<u32> {
        let mut value = 0u32;
        for _ in 0..4 {
            value = value * 16 + self.chars.next()?.to_digit(16)?;
        }
        Some(value)
    }

    fn parse_unicode_escape(&mut self) -> Option<char> {
        let first = self.parse_hex4()?;
        if (0xd800..0xdc00).contains(&first) {
            // A high surrogate must pair with a low one.
            if self.chars.next() != Some('\\') || self.chars.next() != Some('u') {
                return None;
            }
            let second = self.parse_hex4()?;
            if !(0xdc00..0xe000).contains(&second) {
                return None;
            }
            char::from_u32(0x10000 + ((first - 0xd800) << 10) + (second - 0xdc00))
        } else if (0xdc00..0xe000).contains(&first) {
            None
        } else {
            char::from_u32(first)
        }
    }

    fn parse_number(&mut self) -> Option<f64> {
        let mut token = String::new();
        while matches!(
            self.chars.peek(),
            Some('-' | '+' | '.' | 'e' | 'E' | '0'..='9')
        ) {
            token.push(self.chars.next()?);
        }
        // JSON number grammar, which `f64::from_str` alone is looser
        // than (it accepts a leading `+` and a bare fraction).
        let digits = token.strip_prefix('-').unwrap_or(&token);
        let (mantissa, exponent) = match digits.split_once(['e', 'E']) {
            Some((mantissa, exponent)) => (mantissa, Some(exponent)),
            None => (digits, None),
        };
        let integer = mantissa.split('.').next()?;
        if integer.is_empty()
            || !integer.bytes().all(|byte| byte.is_ascii_digit())
            || (integer.len() > 1 && integer.starts_with('0'))
            || mantissa.split_once('.').is_some_and(|(_, fraction)| {
                fraction.is_empty() || !fraction.bytes().all(|byte| byte.is_ascii_digit())
            })
            || exponent.is_some_and(|exponent| {
                let exponent = exponent.strip_prefix(['-', '+']).unwrap_or(exponent);
                exponent.is_empty() || !exponent.bytes().all(|byte| byte.is_ascii_digit())
            })
        {
            return None;
        }
        token.parse().ok()
    }

    fn parse_value(&mut self) -> Option<FieldValue> {
        self.skip_whitespace();
        match self.chars.peek()? {
            '"' => self.parse_string().map(FieldValue::Text),
            '-' | '0'..='9' => self.parse_number().map(FieldValue::Number),
            _ => None,
        }
    }

    fn parse_object(&mut self) -> Option<Vec<(String, FieldValue)>> {
        self.expect('{')?;
        let mut fields = Vec::new();
        self.skip_whitespace();
        if self.chars.peek() == Some(&'}') {
            self.chars.next();
            return Some(fields);
        }
        loop {
            let key = self.parse_string()?;
            if fields.iter().any(|(existing, _)| *existing == key) {
                // JavaScript keeps the last duplicate, then the
                // canonical re-serialization no longer matches the
                // input and the payload is rejected either way.
                return None;
            }
            self.expect(':')?;
            let value = self.parse_value()?;
            fields.push((key, value));
            self.skip_whitespace();
            match self.chars.next()? {
                ',' => {}
                '}' => break,
                _ => return None,
            }
        }
        self.skip_whitespace();
        self.chars.next().is_none().then_some(fields)
    }
}

/// `decodePayload`: prefix and size cap, canonical base64url,
/// fatal UTF-8, then the canonical-object rule below.
fn decode_payload(prefix: &str, payload: &str) -> Option<Vec<(String, FieldValue)>> {
    let body = payload_body(prefix, payload)?;
    let bytes = base64_url_to_bytes(body, None)?;
    let serialized = String::from_utf8(bytes).ok()?;
    parse_canonical_flat_object(&serialized)
}

/// The source's strictness rule shared by every payload here:
/// re-serializing the parsed value reproduces the input byte for
/// byte, which rejects whitespace, non-canonical escapes, and
/// alternate number spellings. Field order is the sender's, as in
/// the source; exact-field and value validation happen in the
/// callers.
fn parse_canonical_flat_object(serialized: &str) -> Option<Vec<(String, FieldValue)>> {
    let fields = FlatObjectParser {
        chars: serialized.chars().peekable(),
    }
    .parse_object()?;
    let reserialized = serialize_fields(
        &fields
            .iter()
            .map(|(key, value)| {
                (
                    key.as_str(),
                    match value {
                        FieldValue::Text(text) => FieldValue::Text(text.clone()),
                        FieldValue::Number(number) => FieldValue::Number(*number),
                    },
                )
            })
            .collect::<Vec<_>>(),
    );
    (reserialized == serialized).then_some(fields)
}

fn text_field<'a>(fields: &'a [(String, FieldValue)], name: &str) -> Option<&'a str> {
    fields.iter().find_map(|(key, value)| match value {
        FieldValue::Text(text) if key == name => Some(text.as_str()),
        _ => None,
    })
}

fn has_number_field(fields: &[(String, FieldValue)], name: &str, expected: u8) -> bool {
    fields.iter().any(|(key, value)| {
        key == name && matches!(value, FieldValue::Number(number) if *number == expected as f64)
    })
}

fn has_protocol_version(fields: &[(String, FieldValue)]) -> bool {
    has_number_field(fields, "version", PAIRING_PROTOCOL_VERSION)
}

/// `parsePairingQrPayload`.
pub fn parse_pairing_qr_payload(payload: &str) -> Option<PairingQrRequest> {
    let fields = decode_payload(PAIRING_QR_PREFIX, payload)?;
    let keys: Vec<&str> = fields.iter().map(|(key, _)| key.as_str()).collect();
    if !has_exact_fields(&keys, QR_FIELDS) || !has_protocol_version(&fields) {
        return None;
    }
    let request = PairingQrRequest {
        origin: text_field(&fields, "origin")?.to_owned(),
        session_id: text_field(&fields, "sessionId")?.to_owned(),
        recipient_public_key: text_field(&fields, "recipientPublicKey")?.to_owned(),
        recipient_device_id: text_field(&fields, "recipientDeviceId")?.to_owned(),
        recipient_device_name: text_field(&fields, "recipientDeviceName")?.to_owned(),
        pairing_secret: text_field(&fields, "pairingSecret")?.to_owned(),
    };
    is_valid_pairing_qr_request(&request).then_some(request)
}

/// `parsePairingInvitePayload`.
pub fn parse_pairing_invite_payload(payload: &str) -> Option<PairingInvite> {
    let fields = decode_payload(PAIRING_INVITE_PREFIX, payload)?;
    let keys: Vec<&str> = fields.iter().map(|(key, _)| key.as_str()).collect();
    if !has_exact_fields(&keys, INVITE_FIELDS) || !has_protocol_version(&fields) {
        return None;
    }
    let invite = PairingInvite {
        origin: text_field(&fields, "origin")?.to_owned(),
        session_id: text_field(&fields, "sessionId")?.to_owned(),
        pairing_secret: text_field(&fields, "pairingSecret")?.to_owned(),
        recipient_token: text_field(&fields, "recipientToken")?.to_owned(),
        account_id: text_field(&fields, "accountId")?.to_owned(),
    };
    is_valid_pairing_invite(&invite).then_some(invite)
}

/// The plaintext check inside `decryptPairingKey`, after the
/// caller has opened the HPKE payload and decoded fatal UTF-8:
/// exact `KEY_FIELDS`, canonical serialization, protocol version
/// and privacy format, then every field value. The framed payload
/// cap bounds the plaintext, so anything longer is rejected
/// before parsing.
pub fn parse_pairing_key_plaintext(serialized: &str) -> Option<PairingKeyPayload> {
    if serialized.len() > MAX_ENCRYPTED_PAYLOAD_BYTES {
        return None;
    }
    let fields = parse_canonical_flat_object(serialized)?;
    let keys: Vec<&str> = fields.iter().map(|(key, _)| key.as_str()).collect();
    if !has_exact_fields(&keys, KEY_FIELDS)
        || !has_protocol_version(&fields)
        || !has_number_field(&fields, "privacyFormat", PRIVACY_FORMAT_VERSION)
    {
        return None;
    }
    let payload = PairingKeyPayload {
        username: text_field(&fields, "username")?.to_owned(),
        token: text_field(&fields, "token")?.to_owned(),
        privacy_key: text_field(&fields, "privacyKey")?.to_owned(),
        privacy_salt: text_field(&fields, "privacySalt")?.to_owned(),
        verification_code: text_field(&fields, "verificationCode")?.to_owned(),
    };
    is_valid_pairing_key_payload(&payload).then_some(payload)
}

#[cfg(test)]
mod tests {
    use super::*;

    // Field values from the protocol v1 vector in
    // `tests/unit/sync-server-pairing.test.mjs`; the payloads are
    // `prefix + base64url(JSON.stringify(object))` over them, the
    // source's `encodePayload`.
    fn qr_request() -> PairingQrRequest {
        PairingQrRequest {
            origin: "https://sync.example.com".to_owned(),
            session_id: "ICEiIyQlJicoKSorLC0uLzAxMjM0NTY3ODk6Ozw9Pj8".to_owned(),
            recipient_public_key: "sfG4QN56MkGwJ0jPmwW3TcjF6EUSmHOIF712qo6-jCs".to_owned(),
            recipient_device_id: "MDEyMzQ1Njc4OTo7PD0-Pw".to_owned(),
            recipient_device_name: "Büro-Laptop".to_owned(),
            pairing_secret: "oKGio6SlpqeoqaqrrK2ur7CxsrO0tba3uLm6u7y9vr8".to_owned(),
        }
    }

    const QR_PAYLOAD: &str = "opentubex-pairing:eyJ2ZXJzaW9uIjoxLCJvcmlnaW4iOiJodHRwczovL3N5bmMuZXhhbXBsZS5jb20iLCJzZXNzaW9uSWQiOiJJQ0VpSXlRbEppY29LU29yTEMwdUx6QXhNak0wTlRZM09EazZPenc5UGo4IiwicmVjaXBpZW50UHVibGljS2V5Ijoic2ZHNFFONTZNa0d3SjBqUG13VzNUY2pGNkVVU21IT0lGNzEycW82LWpDcyIsInJlY2lwaWVudERldmljZUlkIjoiTURFeU16UTFOamM0T1RvN1BEMC1QdyIsInJlY2lwaWVudERldmljZU5hbWUiOiJCw7xyby1MYXB0b3AiLCJwYWlyaW5nU2VjcmV0Ijoib0tHaW82U2xwcWVvcWFxcnJLMnVyN0N4c3JPMHRiYTN1TG02dTd5OXZyOCJ9";

    fn invite() -> PairingInvite {
        PairingInvite {
            origin: "https://sync.example.com".to_owned(),
            session_id: "ICEiIyQlJicoKSorLC0uLzAxMjM0NTY3ODk6Ozw9Pj8".to_owned(),
            pairing_secret: "oKGio6SlpqeoqaqrrK2ur7CxsrO0tba3uLm6u7y9vr8".to_owned(),
            recipient_token: "AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8".to_owned(),
            account_id: "0198e2d4-8ad2-7f73-8d6e-4f076707ce25".to_owned(),
        }
    }

    const INVITE_PAYLOAD: &str = "opentubex-pairing-invite:eyJ2ZXJzaW9uIjoxLCJvcmlnaW4iOiJodHRwczovL3N5bmMuZXhhbXBsZS5jb20iLCJzZXNzaW9uSWQiOiJJQ0VpSXlRbEppY29LU29yTEMwdUx6QXhNak0wTlRZM09EazZPenc5UGo4IiwicGFpcmluZ1NlY3JldCI6Im9LR2lvNlNscHFlb3FhcXJySzJ1cjdDeHNyTzB0YmEzdUxtNnU3eTl2cjgiLCJyZWNpcGllbnRUb2tlbiI6IkFBRUNBd1FGQmdjSUNRb0xEQTBPRHhBUkVoTVVGUllYR0JrYUd4d2RIaDgiLCJhY2NvdW50SWQiOiIwMTk4ZTJkNC04YWQyLTdmNzMtOGQ2ZS00ZjA3NjcwN2NlMjUifQ";

    fn payload_of(prefix: &str, json: &str) -> String {
        format!("{prefix}{}", bytes_to_base64_url(json.as_bytes()))
    }

    #[test]
    fn qr_payload_matches_source_encoding_and_round_trips() {
        assert_eq!(
            create_pairing_qr_payload(&qr_request()).as_deref(),
            Some(QR_PAYLOAD)
        );
        assert_eq!(parse_pairing_qr_payload(QR_PAYLOAD), Some(qr_request()));
    }

    #[test]
    fn invite_payload_matches_source_encoding_and_round_trips() {
        assert_eq!(
            create_pairing_invite_payload(&invite()).as_deref(),
            Some(INVITE_PAYLOAD)
        );
        assert_eq!(parse_pairing_invite_payload(INVITE_PAYLOAD), Some(invite()));
    }

    #[test]
    fn shuffled_field_order_parses_but_reencodes_canonically() {
        // The source's exact-field check is order-insensitive and
        // its re-serialization keeps the sender's order, so this
        // parses; the comparison-code input is rebuilt in QR_FIELDS
        // order regardless.
        let shuffled = "opentubex-pairing:eyJwYWlyaW5nU2VjcmV0Ijoib0tHaW82U2xwcWVvcWFxcnJLMnVyN0N4c3JPMHRiYTN1TG02dTd5OXZyOCIsInJlY2lwaWVudERldmljZU5hbWUiOiJCw7xyby1MYXB0b3AiLCJyZWNpcGllbnREZXZpY2VJZCI6Ik1ERXlNelExTmpjNE9UbzdQRDAtUHciLCJyZWNpcGllbnRQdWJsaWNLZXkiOiJzZkc0UU41Nk1rR3dKMGpQbXdXM1RjakY2RVVTbUhPSUY3MTJxbzYtakNzIiwic2Vzc2lvbklkIjoiSUNFaUl5UWxKaWNvS1NvckxDMHVMekF4TWpNME5UWTNPRGs2T3p3OVBqOCIsIm9yaWdpbiI6Imh0dHBzOi8vc3luYy5leGFtcGxlLmNvbSIsInZlcnNpb24iOjF9";
        let parsed = parse_pairing_qr_payload(shuffled).expect("shuffled fields parse");
        assert_eq!(parsed, qr_request());
        assert_eq!(
            create_pairing_qr_payload(&parsed).as_deref(),
            Some(QR_PAYLOAD)
        );
        assert!(pairing_qr_request_json(&parsed).starts_with("{\"version\":1,\"origin\":"));
    }

    #[test]
    fn prefixes_do_not_cross_and_trailing_data_rejects() {
        // From the source test: an invite is not a QR code, a QR
        // code is not an invite, and one appended character breaks
        // the canonical body.
        assert_eq!(parse_pairing_qr_payload(INVITE_PAYLOAD), None);
        assert_eq!(parse_pairing_invite_payload(QR_PAYLOAD), None);
        assert_eq!(
            parse_pairing_invite_payload(&format!("{INVITE_PAYLOAD}A")),
            None
        );
        assert_eq!(
            parse_pairing_qr_payload("https://sync.example.com/pairing?key=secret"),
            None
        );
    }

    #[test]
    fn non_canonical_serializations_reject() {
        let json = pairing_qr_request_json(&qr_request());
        for variant in [
            // Whitespace JSON.parse tolerates but JSON.stringify
            // never emits.
            json.replacen('{', "{ ", 1),
            // Version spelled as a float.
            json.replacen("\"version\":1", "\"version\":1.0", 1),
            // Escaped form of a character stringify emits raw.
            json.replacen('ü', "\\u00fc", 1),
            // An unexpected field, as in the source test.
            json.replacen('}', ",\"unexpected\":true}", 1),
            // A duplicated field.
            json.replacen('{', "{\"version\":1,", 1),
            // A missing field.
            json.replacen(
                ",\"pairingSecret\":\"oKGio6SlpqeoqaqrrK2ur7CxsrO0tba3uLm6u7y9vr8\"",
                "",
                1,
            ),
            // A future protocol version.
            json.replacen("\"version\":1", "\"version\":2", 1),
        ] {
            assert_eq!(
                parse_pairing_qr_payload(&payload_of(PAIRING_QR_PREFIX, &variant)),
                None,
                "{variant}"
            );
        }
    }

    #[test]
    fn invalid_field_values_reject_on_encode_and_parse() {
        let mut http_origin = qr_request();
        http_origin.origin = "http://sync.example.com".to_owned();
        assert_eq!(create_pairing_qr_payload(&http_origin), None);
        assert_eq!(
            parse_pairing_qr_payload(&payload_of(
                PAIRING_QR_PREFIX,
                &pairing_qr_request_json(&http_origin)
            )),
            None
        );

        let mut short_session = qr_request();
        short_session.session_id = "short".to_owned();
        assert_eq!(create_pairing_qr_payload(&short_session), None);

        let mut padded_name = qr_request();
        padded_name.recipient_device_name = " Phone".to_owned();
        assert_eq!(create_pairing_qr_payload(&padded_name), None);

        let mut bad_account = invite();
        bad_account.account_id = "not-an-account".to_owned();
        assert_eq!(create_pairing_invite_payload(&bad_account), None);
        assert_eq!(
            parse_pairing_invite_payload(&payload_of(
                PAIRING_INVITE_PREFIX,
                &pairing_invite_json(&bad_account)
            )),
            None
        );
    }

    #[test]
    fn oversized_and_non_utf8_bodies_reject() {
        let huge = format!("{PAIRING_QR_PREFIX}{}", "a".repeat(2048));
        assert_eq!(parse_pairing_qr_payload(&huge), None);
        let non_utf8 = format!(
            "{PAIRING_QR_PREFIX}{}",
            bytes_to_base64_url(&[0xff, 0xfe, 0xfd])
        );
        assert_eq!(parse_pairing_qr_payload(&non_utf8), None);
        assert_eq!(parse_pairing_qr_payload(PAIRING_QR_PREFIX), None);
        assert_eq!(parse_pairing_qr_payload(""), None);
    }

    #[test]
    fn origins_the_url_parser_would_rewrite_reject() {
        // Each of these serializes to something else under the
        // source's `new URL`, so `normalizePairingOrigin` throws.
        for origin in [
            "https://example.com/café",
            "https://büro.example.com",
            "https://example.com/a/%2e%2e/b",
            "https://example.com/%2E",
            "https://example.com/a\"b",
            "https://example.com/a<b",
            "https://example.com/a`b",
            "https://example.com/a^b",
            "https://example.com/a{b}",
            "https://%65xample.com",
            "https://0x7f.1",
            "https://127.1",
            "https://2130706433",
            "https://127.0.0.1.",
            "https://01.2.3.4",
            "https://256.0.0.1",
            "https://example.123",
            "https://example.com:65536",
            "https://example.com:99999999999999999999",
        ] {
            let mut request = qr_request();
            request.origin = origin.to_owned();
            assert_eq!(create_pairing_qr_payload(&request), None, "{origin}");
            assert_eq!(
                parse_pairing_qr_payload(&payload_of(
                    PAIRING_QR_PREFIX,
                    &pairing_qr_request_json(&request)
                )),
                None,
                "{origin}"
            );
        }
        // And these the parser reproduces exactly.
        for origin in [
            "https://127.0.0.1",
            "https://example.com.",
            "https://example.com/a|b",
            "https://example.com/%41",
            "https://exa_mple.com",
            "https://example.com:65535",
        ] {
            let mut request = qr_request();
            request.origin = origin.to_owned();
            let payload = create_pairing_qr_payload(&request).expect(origin);
            assert_eq!(parse_pairing_qr_payload(&payload), Some(request));
        }
    }

    #[test]
    fn bom_edged_device_name_rejects() {
        // JavaScript trim strips U+FEFF; the source sees an
        // untrimmed name and throws.
        for name in ["\u{feff}Phone", "Phone\u{feff}"] {
            let mut request = qr_request();
            request.recipient_device_name = name.to_owned();
            assert_eq!(create_pairing_qr_payload(&request), None);
            assert_eq!(
                parse_pairing_qr_payload(&payload_of(
                    PAIRING_QR_PREFIX,
                    &pairing_qr_request_json(&request)
                )),
                None
            );
        }
    }

    #[test]
    fn malformed_json_shapes_reject() {
        let json = pairing_qr_request_json(&qr_request());
        for variant in [
            // Version with the wrong type or spelling.
            json.replacen("\"version\":1", "\"version\":\"1\"", 1),
            json.replacen("\"version\":1", "\"version\":01", 1),
            json.replacen("\"version\":1", "\"version\":-1", 1),
            json.replacen("\"version\":1", "\"version\":1e0", 1),
            json.replacen("\"version\":1", "\"version\":true", 1),
            json.replacen("\"version\":1", "\"version\":null", 1),
            // Nested and array values where strings belong.
            json.replacen(
                "\"origin\":\"https://sync.example.com\"",
                "\"origin\":[\"https://sync.example.com\"]",
                1,
            ),
            json.replacen(
                "\"origin\":\"https://sync.example.com\"",
                "\"origin\":{\"host\":\"sync.example.com\"}",
                1,
            ),
            // Trailing data after the object.
            format!("{json} "),
            format!("{json}{{}}"),
            // Not an object at all.
            "[]".to_owned(),
            "\"opentubex-pairing\"".to_owned(),
            "1".to_owned(),
            String::new(),
        ] {
            assert_eq!(
                parse_pairing_qr_payload(&payload_of(PAIRING_QR_PREFIX, &variant)),
                None,
                "{variant}"
            );
        }
        // Padded and standard-alphabet bodies are not canonical
        // base64url.
        assert_eq!(parse_pairing_qr_payload(&format!("{QR_PAYLOAD}=")), None);
        let body = QR_PAYLOAD.strip_prefix(PAIRING_QR_PREFIX).unwrap();
        assert_eq!(
            parse_pairing_qr_payload(&format!("{PAIRING_QR_PREFIX}+{}", &body[1..])),
            None
        );
    }

    #[test]
    fn bound_request_requires_valid_request_and_account() {
        let account_id = invite().account_id;
        let bound =
            bind_pairing_request_to_account(qr_request(), account_id.clone()).expect("binds");
        assert!(is_valid_bound_pairing_qr_request(&bound));
        assert_eq!(bound.request, qr_request());
        assert_eq!(
            bind_pairing_request_to_account(qr_request(), "not-an-account".to_owned()),
            None
        );
        assert_eq!(
            bind_pairing_request_to_account(qr_request(), account_id.to_uppercase()),
            None
        );
        let mut broken = qr_request();
        broken.pairing_secret = "short".to_owned();
        assert_eq!(bind_pairing_request_to_account(broken, account_id), None);
    }

    fn invite_session<'a>(
        invite: &'a PairingInvite,
        request: &'a PairingQrRequest,
    ) -> PairingSession<'a> {
        PairingSession {
            keys: crate::sync_server_pairing::SESSION_FIELDS,
            version: PAIRING_PROTOCOL_VERSION,
            id: &invite.session_id,
            account_id: None,
            recipient_public_key: &request.recipient_public_key,
            recipient_device_id: &request.recipient_device_id,
            recipient_device_name: &request.recipient_device_name,
            approving_device_id: None,
            expires_at_ms: 2_000,
            approved: false,
        }
    }

    #[test]
    fn request_rebuilds_only_from_a_live_unclaimed_invite_session() {
        let invite = invite();
        let request = qr_request();
        let session = invite_session(&invite, &request);
        assert_eq!(
            pairing_request_from_invite_session(&invite, &session, 1_000),
            Some(request.clone())
        );
        // Expired at and past the deadline, and past the largest
        // safe integer even while still in the future.
        assert_eq!(
            pairing_request_from_invite_session(&invite, &session, 2_000),
            None
        );
        let unsafe_expiry = PairingSession {
            expires_at_ms: MAX_SAFE_INTEGER_MS + 1,
            ..session
        };
        assert_eq!(
            pairing_request_from_invite_session(&invite, &unsafe_expiry, 1_000),
            None
        );
        let max_expiry = PairingSession {
            expires_at_ms: MAX_SAFE_INTEGER_MS,
            ..session
        };
        assert!(pairing_request_from_invite_session(&invite, &max_expiry, 1_000).is_some());
        // Claimed, approved, foreign, malformed, or wrong-version
        // sessions, as in the source test.
        let claimed = PairingSession {
            account_id: Some(&invite.account_id),
            ..session
        };
        assert_eq!(
            pairing_request_from_invite_session(&invite, &claimed, 1_000),
            None
        );
        let approved = PairingSession {
            approved: true,
            ..session
        };
        assert_eq!(
            pairing_request_from_invite_session(&invite, &approved, 1_000),
            None
        );
        let foreign = PairingSession {
            id: "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA",
            ..session
        };
        assert_eq!(
            pairing_request_from_invite_session(&invite, &foreign, 1_000),
            None
        );
        let short_key = PairingSession {
            recipient_public_key: "short",
            ..session
        };
        assert_eq!(
            pairing_request_from_invite_session(&invite, &short_key, 1_000),
            None
        );
        let wrong_version = PairingSession {
            version: 2,
            ..session
        };
        assert_eq!(
            pairing_request_from_invite_session(&invite, &wrong_version, 1_000),
            None
        );
        let extra_field = PairingSession {
            keys: &["version"],
            ..session
        };
        assert_eq!(
            pairing_request_from_invite_session(&invite, &extra_field, 1_000),
            None
        );
    }

    fn hex(bytes: &[u8]) -> String {
        use std::fmt::Write as _;
        bytes.iter().fold(String::new(), |mut out, byte| {
            let _ = write!(out, "{byte:02x}");
            out
        })
    }

    #[test]
    fn sha256_matches_the_nist_vectors() {
        // FIPS 180-4 / NIST CSRC example messages: empty, "abc",
        // the 56-byte message whose padding crosses into a second
        // block, and a million "a"s.
        assert_eq!(
            hex(&sha256(b"")),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            hex(&sha256(b"abc")),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            hex(&sha256(
                b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"
            )),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
        assert_eq!(
            hex(&sha256(&vec![b'a'; 1_000_000])),
            "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0"
        );
    }

    #[test]
    fn comparison_code_matches_the_source_derivation() {
        // SHA-256 of the fixture's canonical JSON starts
        // dac3ece5..., so the code is 0xdac3ece5 % 1_000_000.
        assert_eq!(
            pairing_comparison_code(&qr_request()).as_deref(),
            Some("273253")
        );
        // The same request parsed from a shuffled-field payload
        // shows the same code on both devices, as in the source
        // test.
        let shuffled = "opentubex-pairing:eyJwYWlyaW5nU2VjcmV0Ijoib0tHaW82U2xwcWVvcWFxcnJLMnVyN0N4c3JPMHRiYTN1TG02dTd5OXZyOCIsInJlY2lwaWVudERldmljZU5hbWUiOiJCw7xyby1MYXB0b3AiLCJyZWNpcGllbnREZXZpY2VJZCI6Ik1ERXlNelExTmpjNE9UbzdQRDAtUHciLCJyZWNpcGllbnRQdWJsaWNLZXkiOiJzZkc0UU41Nk1rR3dKMGpQbXdXM1RjakY2RVVTbUhPSUY3MTJxbzYtakNzIiwic2Vzc2lvbklkIjoiSUNFaUl5UWxKaWNvS1NvckxDMHVMekF4TWpNME5UWTNPRGs2T3p3OVBqOCIsIm9yaWdpbiI6Imh0dHBzOi8vc3luYy5leGFtcGxlLmNvbSIsInZlcnNpb24iOjF9";
        let parsed = parse_pairing_qr_payload(shuffled).expect("shuffled fields parse");
        assert_eq!(pairing_comparison_code(&parsed).as_deref(), Some("273253"));
        // Zero-padded to six digits, the source's padStart.
        let mut padded = qr_request();
        padded.recipient_device_name = "Phone 208".to_owned();
        assert_eq!(pairing_comparison_code(&padded).as_deref(), Some("000527"));
        // A different key under the same invite shows a different
        // code, and an invalid request is rejected, not hashed.
        let mut other = qr_request();
        other.recipient_device_name = "Phone".to_owned();
        assert_ne!(
            pairing_comparison_code(&other),
            pairing_comparison_code(&qr_request())
        );
        let mut invalid = qr_request();
        invalid.pairing_secret = "short".to_owned();
        assert_eq!(pairing_comparison_code(&invalid), None);
    }

    fn key_payload() -> PairingKeyPayload {
        PairingKeyPayload {
            username: "sync-user".to_owned(),
            token: "header.payload.signature".to_owned(),
            privacy_key: "AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8".to_owned(),
            privacy_salt: "AAECAwQFBgcICQoLDA0ODw".to_owned(),
            verification_code: "042731".to_owned(),
        }
    }

    #[test]
    fn key_plaintext_matches_source_shape_and_round_trips() {
        let payload = key_payload();
        assert!(is_valid_pairing_key_payload(&payload));
        let json = pairing_key_payload_json(&payload);
        assert_eq!(
            json,
            "{\"version\":1,\"username\":\"sync-user\",\"token\":\"header.payload.signature\",\"privacyKey\":\"AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8\",\"privacySalt\":\"AAECAwQFBgcICQoLDA0ODw\",\"privacyFormat\":1,\"verificationCode\":\"042731\"}"
        );
        assert_eq!(parse_pairing_key_plaintext(&json), Some(payload));
    }

    #[test]
    fn key_plaintext_rejects_wrong_version_format_and_fields() {
        let json = pairing_key_payload_json(&key_payload());
        for variant in [
            json.replacen("\"version\":1", "\"version\":2", 1),
            json.replacen("\"privacyFormat\":1", "\"privacyFormat\":2", 1),
            json.replacen("\"privacyFormat\":1", "\"privacyFormat\":\"1\"", 1),
            json.replacen("\"privacyFormat\":1", "\"privacyFormat\":1.0", 1),
            json.replacen('{', "{ ", 1),
            json.replacen('}', ",\"unexpected\":1}", 1),
            json.replacen(",\"verificationCode\":\"042731\"", "", 1),
            json.replacen(
                "\"verificationCode\":\"042731\"",
                "\"verificationCode\":\"42731\"",
                1,
            ),
            json.replacen(
                "\"verificationCode\":\"042731\"",
                "\"verificationCode\":\"04273a\"",
                1,
            ),
            // Padded standard base64 is not the wire form.
            json.replacen(
                "\"privacyKey\":\"AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8\"",
                "\"privacyKey\":\"AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8=\"",
                1,
            ),
            json.replacen(
                "\"privacySalt\":\"AAECAwQFBgcICQoLDA0ODw\"",
                "\"privacySalt\":\"AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8\"",
                1,
            ),
            json.replacen(
                "\"username\":\"sync-user\"",
                "\"username\":\" sync-user\"",
                1,
            ),
            json.replacen(
                "\"token\":\"header.payload.signature\"",
                "\"token\":\"a/b\"",
                1,
            ),
        ] {
            assert_eq!(parse_pairing_key_plaintext(&variant), None, "{variant}");
        }
        let mut bom_username = key_payload();
        bom_username.username = "\u{feff}sync-user".to_owned();
        assert!(!is_valid_pairing_key_payload(&bom_username));
        assert_eq!(
            parse_pairing_key_plaintext(&pairing_key_payload_json(&bom_username)),
            None
        );
        // Longer than any framed payload could carry.
        let mut long_token = key_payload();
        long_token.token = "a".repeat(MAX_ENCRYPTED_PAYLOAD_BYTES);
        assert_eq!(
            parse_pairing_key_plaintext(&pairing_key_payload_json(&long_token)),
            None
        );
    }
}

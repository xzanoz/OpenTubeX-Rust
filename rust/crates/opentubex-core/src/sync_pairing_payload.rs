//! Canonical QR and invite payload codec of
//! `src/renderer/helpers/sync-server-pairing.js`:
//! `createPairingQrPayload`, `parsePairingQrPayload`,
//! `createPairingInvitePayload`, and `parsePairingInvitePayload`,
//! with the composite `validatePairingRequest` and
//! `validatePairingInvite` checks behind them.
//!
//! Caller boundary: randomness (`createPairingInvite`,
//! `createPairingRecipient`), HPKE key transfer, and the SHA-256
//! behind the comparison code stay with the caller, as does mapping
//! a `None` parse result to
//! [`crate::sync_server_pairing::INVALID_PAIRING_CODE_MESSAGE`].
//! The protocol version is fixed at
//! [`crate::sync_server_pairing::PAIRING_PROTOCOL_VERSION`], so the
//! structs below do not carry it. One accepted divergence: a device
//! name containing a lone UTF-16 surrogate escape, which JavaScript
//! strings can hold and Rust strings cannot, is rejected here; it
//! cannot come from a real device name field.

use crate::sync_server_pairing::{
    base64_url_to_bytes, bytes_to_base64_url, has_exact_fields, is_normalized_pairing_origin,
    is_valid_account_id, payload_body, payload_fits, DEVICE_ID_BYTES, INVITE_FIELDS,
    PAIRING_INVITE_PREFIX, PAIRING_PROTOCOL_VERSION, PAIRING_QR_PREFIX, PAIRING_SECRET_BYTES,
    QR_FIELDS, RECIPIENT_TOKEN_BYTES, SESSION_ID_BYTES, X25519_PUBLIC_KEY_BYTES,
};
use crate::sync_server_protocol::is_valid_sync_server_device_name;

/// The request a device being added shows as a QR code
/// (`validatePairingRequest`).
#[derive(Debug, Clone, PartialEq, Eq)]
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
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PairingInvite {
    pub origin: String,
    pub session_id: String,
    pub pairing_secret: String,
    pub recipient_token: String,
    pub account_id: String,
}

fn is_canonical_base64_url(value: &str, expected_length: usize) -> bool {
    base64_url_to_bytes(value, Some(expected_length)).is_some()
}

/// Every field of a QR request in its accepted shape: normalized
/// HTTPS origin, canonical base64url identifiers of the protocol
/// sizes, and a valid device name.
pub fn is_valid_pairing_qr_request(request: &PairingQrRequest) -> bool {
    is_normalized_pairing_origin(&request.origin)
        && is_canonical_base64_url(&request.session_id, SESSION_ID_BYTES)
        && is_canonical_base64_url(&request.recipient_public_key, X25519_PUBLIC_KEY_BYTES)
        && is_canonical_base64_url(&request.recipient_device_id, DEVICE_ID_BYTES)
        && is_valid_sync_server_device_name(&request.recipient_device_name)
        && is_canonical_base64_url(&request.pairing_secret, PAIRING_SECRET_BYTES)
}

/// Every field of an invite in its accepted shape.
pub fn is_valid_pairing_invite(invite: &PairingInvite) -> bool {
    is_normalized_pairing_origin(&invite.origin)
        && is_canonical_base64_url(&invite.session_id, SESSION_ID_BYTES)
        && is_canonical_base64_url(&invite.pairing_secret, PAIRING_SECRET_BYTES)
        && is_canonical_base64_url(&invite.recipient_token, RECIPIENT_TOKEN_BYTES)
        && is_valid_account_id(&invite.account_id)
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
            // The only number in either payload is the version, and
            // validation has already pinned it to the protocol one.
            FieldValue::Number(_) => out.push_str(&PAIRING_PROTOCOL_VERSION.to_string()),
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
/// fatal UTF-8, then the source's strictness rule that
/// re-serializing the parsed value reproduces the input byte for
/// byte, which rejects whitespace, non-canonical escapes, and
/// alternate number spellings. Field order is the sender's, as in
/// the source; exact-field and value validation happen in the
/// callers below.
fn decode_payload(prefix: &str, payload: &str) -> Option<Vec<(String, FieldValue)>> {
    let body = payload_body(prefix, payload)?;
    let bytes = base64_url_to_bytes(body, None)?;
    let serialized = String::from_utf8(bytes).ok()?;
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

fn has_protocol_version(fields: &[(String, FieldValue)]) -> bool {
    fields.iter().any(|(key, value)| {
        key == "version"
            && matches!(value, FieldValue::Number(number) if *number == PAIRING_PROTOCOL_VERSION as f64)
    })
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
}

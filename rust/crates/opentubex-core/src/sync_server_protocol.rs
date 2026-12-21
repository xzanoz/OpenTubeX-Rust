//! Port of `src/renderer/helpers/sync-server-protocol.js`.
//! Tests mirror `tests/unit/sync-server-protocol.test.mjs`.
//! Random bytes for `randomBase64Url` stay with the caller's CSPRNG; pass
//! them to [`bytes_to_base64_url`].

pub const SYNC_SERVER_DEVICE_ID_BYTES: usize = 16;

const MAX_DEVICE_NAME_CHARS: usize = 80;
const MAX_DEVICE_NAME_BYTES: usize = 240;

const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

#[allow(clippy::result_unit_err)]
pub fn bytes_to_base64(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = chunk
            .iter()
            .fold(0u32, |acc, &byte| (acc << 8) | byte as u32)
            << (8 * (3 - chunk.len()));
        for index in 0..4 {
            if index <= chunk.len() {
                out.push(ALPHABET[(n >> (18 - 6 * index)) as usize & 63] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

fn value_of(byte: u8) -> Option<u32> {
    ALPHABET.iter().position(|&c| c == byte).map(|i| i as u32)
}

/// Like `atob`, accepts unpadded input; callers needing canonical input
/// check it with [`canonical_base64_to_bytes`].
#[allow(clippy::result_unit_err)]
pub fn base64_to_bytes(value: &str) -> Result<Vec<u8>, ()> {
    let mut cleaned: Vec<u8> = value
        .bytes()
        .filter(|byte| !matches!(byte, b' ' | b'\t' | b'\n' | 0x0c | b'\r'))
        .collect();
    if cleaned.len() % 4 == 0 {
        for _ in 0..2 {
            if cleaned.last() == Some(&b'=') {
                cleaned.pop();
            }
        }
    }
    if cleaned.len() % 4 == 1 {
        return Err(());
    }
    let mut bytes = Vec::with_capacity(cleaned.len() * 3 / 4);
    let mut acc = 0u32;
    let mut bits = 0;
    for byte in cleaned {
        acc = (acc << 6) | value_of(byte).ok_or(())?;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            bytes.push((acc >> bits) as u8);
        }
    }
    Ok(bytes)
}

#[allow(clippy::result_unit_err)]
pub fn canonical_base64_to_bytes(
    value: &str,
    expected_length: Option<usize>,
) -> Result<Vec<u8>, ()> {
    let core = value.trim_end_matches('=');
    if core.is_empty()
        || value.len() - core.len() > 2
        || !core.bytes().all(|byte| value_of(byte).is_some())
    {
        return Err(());
    }
    let bytes = base64_to_bytes(value)?;
    if expected_length.is_some_and(|length| bytes.len() != length)
        || bytes_to_base64(&bytes) != value
    {
        return Err(());
    }
    Ok(bytes)
}

pub fn bytes_to_base64_url(bytes: &[u8]) -> String {
    bytes_to_base64(bytes)
        .replace('+', "-")
        .replace('/', "_")
        .trim_end_matches('=')
        .to_string()
}

#[allow(clippy::result_unit_err)]
pub fn base64_url_to_bytes(value: &str, expected_length: Option<usize>) -> Result<Vec<u8>, ()> {
    if value.is_empty()
        || !value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
    {
        return Err(());
    }
    let mut standard = value.replace('-', "+").replace('_', "/");
    while standard.len() % 4 != 0 {
        standard.push('=');
    }
    let bytes = base64_to_bytes(&standard)?;
    if expected_length.is_some_and(|length| bytes.len() != length)
        || bytes_to_base64_url(&bytes) != value
    {
        return Err(());
    }
    Ok(bytes)
}

pub fn is_canonical_base64_url(value: &str, expected_length: Option<usize>) -> bool {
    base64_url_to_bytes(value, expected_length).is_ok()
}

#[allow(clippy::result_unit_err)]
pub fn standard_base64_to_base64_url(
    value: &str,
    expected_length: Option<usize>,
) -> Result<String, ()> {
    Ok(bytes_to_base64_url(&canonical_base64_to_bytes(
        value,
        expected_length,
    )?))
}

#[allow(clippy::result_unit_err)]
pub fn base64_url_to_standard_base64(
    value: &str,
    expected_length: Option<usize>,
) -> Result<String, ()> {
    Ok(bytes_to_base64(&base64_url_to_bytes(
        value,
        expected_length,
    )?))
}

#[allow(clippy::result_unit_err)]
pub fn validate_sync_server_device_name(value: &str) -> Result<&str, ()> {
    if value.trim() != value
        || value.is_empty()
        || value.chars().count() > MAX_DEVICE_NAME_CHARS
        || value.len() > MAX_DEVICE_NAME_BYTES
        || value.chars().any(|character| character.is_control())
    {
        return Err(());
    }
    Ok(value)
}

pub fn is_valid_sync_server_device_name(value: &str) -> bool {
    validate_sync_server_device_name(value).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_decoding_preserves_every_byte_in_large_encrypted_payloads() {
        for length in [0, 1, 2, 3, 256, 65_537, 1_048_576] {
            let bytes: Vec<u8> = (0..length).map(|index| (index % 256) as u8).collect();
            let encoded = bytes_to_base64(&bytes);
            assert_eq!(base64_to_bytes(&encoded), Ok(bytes.clone()));
            // Buffer's encoding of the 256-byte pattern, as an oracle.
            if length == 256 {
                assert!(encoded.starts_with(
                    "AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8gISIjJCUmJygpKissLS4vMDEyMzQ1Njc4OTo7PD0+P0BB"
                ));
            }
            if length > 0 {
                assert_eq!(
                    canonical_base64_to_bytes(&encoded, Some(length)),
                    Ok(bytes.clone())
                );
                assert_eq!(
                    base64_url_to_bytes(&bytes_to_base64_url(&bytes), Some(length)),
                    Ok(bytes)
                );
            }
        }
    }

    #[test]
    fn base64_decoding_retains_permissive_decoding_and_strict_validation() {
        assert_eq!(base64_to_bytes(" Y Q\n"), Ok(vec![97]));
        // JS also throws for non-strings (null, undefined, 42, {}), which
        // the `&str` signature rules out.
        for value in ["!", "a", "Y==="] {
            assert!(base64_to_bytes(value).is_err(), "{value}");
        }
        for value in ["YQ", "Y Q==", "YR=="] {
            assert!(canonical_base64_to_bytes(value, None).is_err(), "{value}");
        }
        assert!(canonical_base64_to_bytes("YQ==", Some(2)).is_err());
    }
}

//! Stored passwords, ported from `src/renderer/helpers/passwords.js`:
//! the `pbkdf2-sha256$iterations$salt$hash` format, which stored values
//! count as hashed, and how a typed password is checked against one.
//! There is no JavaScript unit test for this module, so the tests below
//! cover the source branches.
//!
//! The caller owns the cryptography and the randomness: it supplies the
//! random salt and a `derive` that runs PBKDF2-HMAC-SHA256 for
//! [`KEY_BYTES`] bytes (WebCrypto in the JavaScript), returning `None`
//! where the JavaScript would throw. It also supplies the candidates to
//! try when verifying, the typed password and its NFC and NFD forms
//! deduplicated, since keyboards and devices enter characters such as
//! ä composed or decomposed; this crate has no Unicode normalization.
//! The password is hashed as typed, like older versions, so they can
//! still verify it.

pub const HASH_PREFIX: &str = "pbkdf2-sha256";
pub const HASH_ITERATIONS: u32 = 210_000;
pub const SALT_BYTES: usize = 16;
pub const KEY_BYTES: usize = 32;

/// Whether a stored value is a hashed password. `None` stands in for a
/// non-string stored value, which is not. Only the first four
/// `$`-separated parts are read, as the JavaScript destructures them,
/// and the salt and hash parts only have to be present, not non-empty.
pub fn is_hashed_password(stored_password: Option<&str>) -> bool {
    let Some(stored_password) = stored_password else {
        return false;
    };
    let mut parts = stored_password.split('$');
    let prefix = parts.next().unwrap_or("");
    let iterations = parts.next().and_then(parse_int_js);
    let salt_base64 = parts.next();
    let hash_base64 = parts.next();
    prefix == HASH_PREFIX
        && iterations.is_some_and(|iterations| iterations > 0)
        && salt_base64.is_some()
        && hash_base64.is_some()
}

/// Hash a password for storing. An empty password stays empty. The
/// caller supplies a fresh random salt of [`SALT_BYTES`] bytes and the
/// key derivation; `None` from `derive` is the JavaScript's rejected
/// promise, handed back as `None`.
pub fn hash_password(
    password: &str,
    salt: &[u8],
    derive: impl FnOnce(&str, &[u8], u32) -> Option<Vec<u8>>,
) -> Option<String> {
    if password.is_empty() {
        return Some(String::new());
    }
    let hash = derive(password, salt, HASH_ITERATIONS)?;
    Some(format!(
        "{HASH_PREFIX}${HASH_ITERATIONS}${}${}",
        base64_encode(salt),
        base64_encode(&hash)
    ))
}

/// Whether a typed password matches the stored one. An empty stored
/// password matches only an empty typed one, and a plaintext stored
/// password (unlocking replaces it with a hash of the entered one)
/// matches only its exact text. A hashed one is tried against each
/// candidate in order; a derivation failure ends the check at once, as
/// the JavaScript's `catch` does, instead of trying the next candidate.
pub fn verify_password(
    password: &str,
    stored_password: &str,
    candidates: &[&str],
    mut derive: impl FnMut(&str, &[u8], u32) -> Option<Vec<u8>>,
) -> bool {
    if stored_password.is_empty() {
        return password.is_empty();
    }
    if !is_hashed_password(Some(stored_password)) {
        return password == stored_password;
    }
    let mut parts = stored_password.split('$');
    let _prefix = parts.next();
    let iterations = parts.next().and_then(parse_int_js);
    let salt_base64 = parts.next().unwrap_or("");
    let hash_base64 = parts.next().unwrap_or("");
    let Some(iterations) = iterations.filter(|iterations| *iterations > 0) else {
        return false;
    };
    if salt_base64.is_empty() || hash_base64.is_empty() {
        return false;
    }
    let (Some(salt), Some(expected_hash)) =
        (base64_decode(salt_base64), base64_decode(hash_base64))
    else {
        return false;
    };
    for candidate in candidates {
        let Some(derived) = derive(candidate, &salt, iterations as u32) else {
            return false;
        };
        if constant_time_equal(&derived, &expected_hash) {
            return true;
        }
    }
    false
}

/// `Number.parseInt(text, 10)`: leading whitespace and an optional sign
/// are skipped, then decimal digits are read until the first character
/// that is not one; no digits is `NaN`, here `None`. A long digit run
/// saturates instead of becoming a float, which only matters to the
/// `> 0` checks and the iteration count handed to `derive`.
fn parse_int_js(text: &str) -> Option<i64> {
    let text = text.trim_start_matches(|ch: char| ch.is_whitespace());
    let (sign, digits) = match text.strip_prefix('-') {
        Some(rest) => (-1i64, rest),
        None => (1, text.strip_prefix('+').unwrap_or(text)),
    };
    let mut value: i64 = 0;
    let mut seen_digit = false;
    for ch in digits.chars() {
        let Some(digit) = ch.to_digit(10) else { break };
        seen_digit = true;
        value = value.saturating_mul(10).saturating_add(digit as i64);
    }
    seen_digit.then_some(sign * value)
}

fn constant_time_equal(actual: &[u8], expected: &[u8]) -> bool {
    if actual.len() != expected.len() {
        return false;
    }
    let mut difference = 0u8;
    for index in 0..actual.len() {
        difference |= actual[index] ^ expected[index];
    }
    difference == 0
}

fn base64_encode(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let padded = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let triple = u32::from_be_bytes([0, padded[0], padded[1], padded[2]]);
        for index in 0..4 {
            if index <= chunk.len() {
                out.push(ALPHABET[(triple >> (18 - 6 * index)) as usize & 0x3f] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// `atob`, the forgiving base64 decode: ASCII whitespace is removed,
/// missing padding is supplied, and anything else invalid is `None`,
/// where the JavaScript throws and `verifyPassword` catches it.
fn base64_decode(text: &str) -> Option<Vec<u8>> {
    let cleaned: Vec<u8> = text
        .bytes()
        .filter(|byte| !byte.is_ascii_whitespace())
        .collect();
    let mut end = cleaned.len();
    while end > 0 && cleaned[end - 1] == b'=' {
        end -= 1;
    }
    let body = &cleaned[..end];
    if cleaned.len() - end > 2 || body.len() % 4 == 1 {
        return None;
    }
    let mut out = Vec::new();
    let mut accumulator: u32 = 0;
    let mut bits = 0;
    for &byte in body {
        let value = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        accumulator = (accumulator << 6) | value as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((accumulator >> bits) as u8);
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A stand-in derivation: the password bytes, salted by length, so
    /// the tests can build stored values without real cryptography.
    fn fake_derive(password: &str, salt: &[u8], _iterations: u32) -> Option<Vec<u8>> {
        let mut key = password.as_bytes().to_vec();
        key.push(salt.len() as u8);
        Some(key)
    }

    #[test]
    fn hashed_password_shape() {
        assert!(is_hashed_password(Some(
            "pbkdf2-sha256$210000$c2FsdA==$aGFzaA=="
        )));
        // Extra parts are not read, and empty salt and hash parts count.
        assert!(is_hashed_password(Some("pbkdf2-sha256$1$$$extra")));
        // parseInt reads a leading integer and ignores the rest.
        assert!(is_hashed_password(Some(
            "pbkdf2-sha256$210000abc$c2FsdA==$aGFzaA=="
        )));
        assert!(is_hashed_password(Some(
            "pbkdf2-sha256$ 12$c2FsdA==$aGFzaA=="
        )));
    }

    #[test]
    fn not_hashed_passwords() {
        assert!(!is_hashed_password(None));
        assert!(!is_hashed_password(Some("")));
        assert!(!is_hashed_password(Some("plaintext")));
        assert!(!is_hashed_password(Some(
            "pbkdf2-sha256$0$c2FsdA==$aGFzaA=="
        )));
        assert!(!is_hashed_password(Some(
            "pbkdf2-sha256$-5$c2FsdA==$aGFzaA=="
        )));
        assert!(!is_hashed_password(Some(
            "pbkdf2-sha256$abc$c2FsdA==$aGFzaA=="
        )));
        assert!(!is_hashed_password(Some("pbkdf2-sha256$210000$c2FsdA==")));
        assert!(!is_hashed_password(Some("sha256$210000$c2FsdA==$aGFzaA==")));
    }

    #[test]
    fn hash_password_formats_the_stored_value() {
        // Salt [1, 2, 3] is AQID; the fake key of "pw" is [112, 119, 3].
        let stored = hash_password("pw", &[1, 2, 3], fake_derive).unwrap();
        assert_eq!(stored, format!("pbkdf2-sha256${HASH_ITERATIONS}$AQID$cHcD"));
        assert!(is_hashed_password(Some(&stored)));
    }

    #[test]
    fn hash_password_keeps_an_empty_password_empty() {
        assert_eq!(
            hash_password("", &[1, 2, 3], fake_derive),
            Some(String::new())
        );
        assert_eq!(hash_password("pw", &[1, 2, 3], |_, _, _| None), None);
    }

    #[test]
    fn verify_empty_and_plaintext_stored_passwords() {
        assert!(verify_password("", "", &[""], fake_derive));
        assert!(!verify_password("pw", "", &["pw"], fake_derive));
        assert!(verify_password("pw", "pw", &["pw"], fake_derive));
        assert!(!verify_password("PW", "pw", &["PW"], fake_derive));
    }

    #[test]
    fn verify_hashed_password_tries_each_candidate() {
        let stored = hash_password("päss", &[1, 2, 3], fake_derive).unwrap();
        assert!(verify_password("päss", &stored, &["päss"], fake_derive));
        assert!(!verify_password("pass", &stored, &["pass"], fake_derive));
        // The composed form matches on the second candidate, as the
        // NFC or NFD form would.
        assert!(verify_password(
            "pa\u{0308}ss",
            &stored,
            &["pa\u{0308}ss", "päss"],
            fake_derive
        ));
    }

    #[test]
    fn verify_rejects_unusable_hashed_values() {
        // Empty salt or hash parts pass isHashedPassword but not verify.
        assert!(!verify_password(
            "pw",
            "pbkdf2-sha256$1$$aGFzaA==",
            &["pw"],
            fake_derive
        ));
        assert!(!verify_password(
            "pw",
            "pbkdf2-sha256$1$c2FsdA==$",
            &["pw"],
            fake_derive
        ));
        // Invalid base64 is the atob throw the JavaScript catches.
        assert!(!verify_password(
            "pw",
            "pbkdf2-sha256$1$!!!$aGFzaA==",
            &["pw"],
            fake_derive
        ));
        // A derivation failure ends the check instead of trying on.
        let stored = hash_password("pw", &[1, 2, 3], fake_derive).unwrap();
        assert!(!verify_password("pw", &stored, &["pw", "pw"], |_, _, _| {
            None
        }));
    }
}

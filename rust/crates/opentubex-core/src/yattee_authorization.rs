//! Port of `createYatteeAuthorization` in
//! `src/renderer/helpers/api/yatteeAuthorization.js`. The tests below mirror
//! the Basic Auth cases in `tests/unit/yattee.test.mjs`, plus the
//! one-sided-credential branches of the source function.
//!
//! The caller supplies the configured username and password as strings
//! (empty when unset) and omits the `Authorization` header when this
//! returns `None`.

const BASE64_ALPHABET: &[u8; 64] =
    b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn base64_encode(bytes: &[u8]) -> String {
    let mut encoded = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let first = chunk[0] as u32;
        let second = *chunk.get(1).unwrap_or(&0) as u32;
        let third = *chunk.get(2).unwrap_or(&0) as u32;
        let triple = (first << 16) | (second << 8) | third;
        encoded.push(BASE64_ALPHABET[(triple >> 18) as usize & 63] as char);
        encoded.push(BASE64_ALPHABET[(triple >> 12) as usize & 63] as char);
        encoded.push(if chunk.len() > 1 {
            BASE64_ALPHABET[(triple >> 6) as usize & 63] as char
        } else {
            '='
        });
        encoded.push(if chunk.len() > 2 {
            BASE64_ALPHABET[triple as usize & 63] as char
        } else {
            '='
        });
    }
    encoded
}

/// The `Authorization` header value for a Yattee server, or `None` when
/// neither credential is set. Credentials are encoded as UTF-8, as the JS
/// `TextEncoder` does.
pub fn create_yattee_authorization(username: &str, password: &str) -> Option<String> {
    if username.is_empty() && password.is_empty() {
        return None;
    }
    let credentials = format!("{username}:{password}");
    Some(format!("Basic {}", base64_encode(credentials.as_bytes())))
}

#[cfg(test)]
mod tests {
    use super::*;

    // Mirrors tests/unit/yattee.test.mjs.
    #[test]
    fn basic_auth_encodes_utf8_credentials_and_is_omitted_without_credentials() {
        assert_eq!(
            create_yattee_authorization("user", "password").as_deref(),
            Some("Basic dXNlcjpwYXNzd29yZA==")
        );
        assert_eq!(
            create_yattee_authorization("jürgen", "pässwort").as_deref(),
            Some("Basic asO8cmdlbjpww6Rzc3dvcnQ=")
        );
        assert_eq!(create_yattee_authorization("", ""), None);
    }

    #[test]
    fn one_sided_credentials_still_produce_a_header() {
        assert_eq!(
            create_yattee_authorization("", "pass").as_deref(),
            Some("Basic OnBhc3M=")
        );
        assert_eq!(
            create_yattee_authorization("user", "").as_deref(),
            Some("Basic dXNlcjo=")
        );
    }
}

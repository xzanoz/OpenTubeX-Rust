//! Port of `tests/helpers/encrypt-legacy-sync-document.mjs`.
//!
//! The helper builds a legacy (v1) encrypted sync document the way old
//! clients did, so tests can prove the current code still reads them:
//! the JSON document padded with spaces to 64 KiB, AES-GCM encrypted
//! under the privacy key with a fixed additional-data string, wrapped in
//! a JSON envelope naming the PBKDF2 parameters. Importing the key,
//! drawing the random IV, and the AES-GCM encryption itself stay with
//! the caller; this module keeps the padding, the base64, and the
//! envelope. There is no JS unit test for the helper itself; the tests
//! below come from the source branches.

/// Additional data bound into every v1 ciphertext.
pub const ADDITIONAL_DATA: &[u8] = b"OpenTubeX encrypted sync v1";

/// Envelope format version.
pub const VERSION: u32 = 1;

/// Key derivation the envelope declares.
pub const KDF_NAME: &str = "PBKDF2";
pub const KDF_HASH: &str = "SHA-256";
pub const KDF_ITERATIONS: u32 = 600_000;

/// Cipher the envelope declares.
pub const CIPHER_NAME: &str = "AES-GCM";

/// IV length the helper draws, in bytes.
pub const IV_LEN: usize = 12;

/// Padded plaintext length: every v1 document encrypts 64 KiB, so the
/// ciphertext size does not leak the document size.
pub const PLAINTEXT_LEN: usize = 64 * 1024;

/// The padding byte: a space, which JSON parsers skip after the
/// document.
pub const PAD_BYTE: u8 = 0x20;

/// The encoded document does not fit the padded plaintext; the
/// JavaScript `Uint8Array.set` throws in this case.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DocumentTooLarge {
    pub encoded_len: usize,
}

/// The plaintext to encrypt: the encoded JSON document at the start of a
/// space-filled 64 KiB buffer.
pub fn padded_plaintext(encoded_document: &[u8]) -> Result<Vec<u8>, DocumentTooLarge> {
    if encoded_document.len() > PLAINTEXT_LEN {
        return Err(DocumentTooLarge {
            encoded_len: encoded_document.len(),
        });
    }
    let mut plaintext = vec![PAD_BYTE; PLAINTEXT_LEN];
    plaintext[..encoded_document.len()].copy_from_slice(encoded_document);
    Ok(plaintext)
}

const BASE64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Standard base64 with padding, as `Buffer.toString('base64')`.
pub fn bytes_to_base64(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b = [
            chunk[0],
            chunk.get(1).copied().unwrap_or(0),
            chunk.get(2).copied().unwrap_or(0),
        ];
        out.push(BASE64[(b[0] >> 2) as usize] as char);
        out.push(BASE64[(((b[0] & 0x03) << 4) | (b[1] >> 4)) as usize] as char);
        out.push(if chunk.len() > 1 {
            BASE64[(((b[1] & 0x0f) << 2) | (b[2] >> 6)) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            BASE64[(b[2] & 0x3f) as usize] as char
        } else {
            '='
        });
    }
    out
}

fn json_string(value: &str, out: &mut String) {
    out.push('"');
    for ch in value.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            ch if (ch as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", ch as u32)),
            ch => out.push(ch),
        }
    }
    out.push('"');
}

/// The envelope JSON the helper returns, in the JavaScript object's key
/// order. `salt` is the privacy salt string as stored; `iv` and
/// `ciphertext` are the raw bytes the caller encrypted with.
pub fn envelope_json(salt: &str, iv: &[u8], ciphertext: &[u8]) -> String {
    let mut out = format!(
        "{{\"version\":{VERSION},\"kdf\":{{\"name\":\"{KDF_NAME}\",\"hash\":\"{KDF_HASH}\",\"iterations\":{KDF_ITERATIONS},\"salt\":"
    );
    json_string(salt, &mut out);
    out.push_str(&format!(
        "}},\"cipher\":{{\"name\":\"{CIPHER_NAME}\",\"iv\":\"{}\"}},\"ciphertext\":\"{}\"}}",
        bytes_to_base64(iv),
        bytes_to_base64(ciphertext)
    ));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pads_the_document_with_spaces_to_64_kib() {
        let plaintext = padded_plaintext(b"{\"a\":1}").unwrap();
        assert_eq!(plaintext.len(), 64 * 1024);
        assert_eq!(&plaintext[..7], b"{\"a\":1}");
        assert!(plaintext[7..].iter().all(|byte| *byte == 0x20));
        // An exactly-full document fits; one byte more throws.
        assert!(padded_plaintext(&vec![b'x'; PLAINTEXT_LEN]).is_ok());
        assert_eq!(
            padded_plaintext(&vec![b'x'; PLAINTEXT_LEN + 1]),
            Err(DocumentTooLarge {
                encoded_len: PLAINTEXT_LEN + 1
            })
        );
        assert_eq!(ADDITIONAL_DATA, b"OpenTubeX encrypted sync v1");
    }

    #[test]
    fn base64_matches_buffer_encoding() {
        assert_eq!(bytes_to_base64(b""), "");
        assert_eq!(bytes_to_base64(b"f"), "Zg==");
        assert_eq!(bytes_to_base64(b"fo"), "Zm8=");
        assert_eq!(bytes_to_base64(b"foo"), "Zm9v");
        assert_eq!(bytes_to_base64(&[0xff, 0x00, 0x7f]), "/wB/");
    }

    #[test]
    fn envelope_keeps_the_legacy_shape() {
        let iv = [0u8; IV_LEN];
        assert_eq!(
            envelope_json("c2FsdA==", &iv, b"cipher"),
            "{\"version\":1,\"kdf\":{\"name\":\"PBKDF2\",\"hash\":\"SHA-256\",\"iterations\":600000,\"salt\":\"c2FsdA==\"},\"cipher\":{\"name\":\"AES-GCM\",\"iv\":\"AAAAAAAAAAAAAAAA\"},\"ciphertext\":\"Y2lwaGVy\"}"
        );
    }
}

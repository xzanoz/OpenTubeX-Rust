//! Blob data URLs, ported from `src/renderer/helpers/fileData.js`.
//!
//! Caller boundary: the `Blob` and `FileReader` stay with the caller.
//! It reads the blob's bytes (and reports a read failure the way the
//! original's promise rejection does); this module builds the data
//! URL `readAsDataURL` would produce from the blob's type and bytes:
//! `data:<type>;base64,<base64>`, with an empty type for a blob
//! without one. No JS unit test covers this module directly (other
//! tests mock it with the same format); the tests below cover its
//! source and the base64 padding branches.

const BASE64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// The data URL for a blob with this type and these bytes.
pub fn blob_to_data_url(mime_type: &str, bytes: &[u8]) -> String {
    let mut url = String::with_capacity(mime_type.len() + 13 + bytes.len().div_ceil(3) * 4);
    url.push_str("data:");
    url.push_str(mime_type);
    url.push_str(";base64,");
    for chunk in bytes.chunks(3) {
        let first = u32::from(chunk[0]);
        let second = chunk.get(1).map_or(0, |&byte| u32::from(byte));
        let third = chunk.get(2).map_or(0, |&byte| u32::from(byte));
        let triple = (first << 16) | (second << 8) | third;
        url.push(BASE64[(triple >> 18) as usize & 63] as char);
        url.push(BASE64[(triple >> 12) as usize & 63] as char);
        url.push(if chunk.len() > 1 {
            BASE64[(triple >> 6) as usize & 63] as char
        } else {
            '='
        });
        url.push(if chunk.len() > 2 {
            BASE64[triple as usize & 63] as char
        } else {
            '='
        });
    }
    url
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn data_url_format() {
        assert_eq!(
            blob_to_data_url("text/plain", b"hello"),
            "data:text/plain;base64,aGVsbG8="
        );
        // A blob without a type gives an empty mediatype.
        assert_eq!(blob_to_data_url("", b"hi"), "data:;base64,aGk=");
        assert_eq!(blob_to_data_url("image/png", b""), "data:image/png;base64,");
    }

    #[test]
    fn base64_padding_branches() {
        // One leftover byte pads twice, two pad once, three not at all.
        assert_eq!(blob_to_data_url("", b"f"), "data:;base64,Zg==");
        assert_eq!(blob_to_data_url("", b"fo"), "data:;base64,Zm8=");
        assert_eq!(blob_to_data_url("", b"foo"), "data:;base64,Zm9v");
        assert_eq!(blob_to_data_url("", b"foobar"), "data:;base64,Zm9vYmFy");
        // Binary bytes use the full alphabet, including + and /.
        assert_eq!(blob_to_data_url("", &[0xff, 0xef]), "data:;base64,/+8=");
    }
}

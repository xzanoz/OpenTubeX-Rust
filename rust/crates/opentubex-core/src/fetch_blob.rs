//! `Blob`, `File`, and `extractBody` from `src/tvos/runtime/fetch.js`.
//!
//! Caller boundary: recognizing JavaScript values (`ArrayBuffer` views,
//! `URLSearchParams`, streams), UTF-8 encoding of strings the caller
//! already holds as text, and reading a stream stay with the caller.
//! This module owns byte assembly, `Blob.slice` index math, the type
//! normalization, and which content type each body kind implies.

/// One `Blob` part, already classified by the caller.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BlobPart {
    Blob(Blob),
    Bytes(Vec<u8>),
    /// Any other value, stringified by the caller (`String(part)`).
    Text(String),
}

fn normalize_type(content_type: Option<&str>) -> String {
    match content_type {
        Some(value) if !value.is_empty() => value.to_lowercase(),
        _ => String::new(),
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Blob {
    bytes: Vec<u8>,
    pub content_type: String,
}

impl Blob {
    pub fn new(parts: Vec<BlobPart>, content_type: Option<&str>) -> Self {
        let mut bytes = Vec::new();
        for part in parts {
            match part {
                BlobPart::Blob(blob) => bytes.extend_from_slice(&blob.bytes),
                BlobPart::Bytes(chunk) => bytes.extend_from_slice(&chunk),
                BlobPart::Text(text) => bytes.extend_from_slice(text.as_bytes()),
            }
        }
        Self {
            bytes,
            content_type: normalize_type(content_type),
        }
    }

    pub fn size(&self) -> usize {
        self.bytes.len()
    }

    pub fn bytes(&self) -> Vec<u8> {
        self.bytes.clone()
    }

    /// `TextDecoder` decoding: invalid sequences become U+FFFD.
    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.bytes).into_owned()
    }

    /// `Uint8Array.prototype.slice` index rules: fractional indexes
    /// truncate, negatives count from the end, both clamp to the
    /// length, and an end before the start yields an empty blob. The
    /// slice's type comes only from the argument, never the original.
    pub fn slice(&self, start: Option<f64>, end: Option<f64>, content_type: Option<&str>) -> Blob {
        let len = self.bytes.len() as f64;
        let resolve = |index: f64| -> usize {
            let index = if index.is_nan() { 0.0 } else { index.trunc() };
            if index < 0.0 {
                (len + index).max(0.0) as usize
            } else {
                index.min(len) as usize
            }
        };
        let from = resolve(start.unwrap_or(0.0));
        let to = resolve(end.unwrap_or(len));
        let bytes = if to > from {
            self.bytes[from..to].to_vec()
        } else {
            Vec::new()
        };
        Blob {
            bytes,
            content_type: normalize_type(content_type),
        }
    }
}

/// A `File` is a blob with a name and modification time.
#[derive(Debug, Clone, PartialEq)]
pub struct FileBlob {
    pub blob: Blob,
    pub name: String,
    pub last_modified: f64,
}

impl FileBlob {
    /// `last_modified` falls back to `now_ms` (the caller's
    /// `Date.now()`) only when absent; an explicit 0 is kept.
    pub fn new(
        parts: Vec<BlobPart>,
        name: &str,
        content_type: Option<&str>,
        last_modified: Option<f64>,
        now_ms: f64,
    ) -> Self {
        Self {
            blob: Blob::new(parts, content_type),
            name: name.to_string(),
            last_modified: last_modified.unwrap_or(now_ms),
        }
    }
}

/// A request/response body, already classified by the caller.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BodyInput {
    Null,
    /// A `ReadableStream`; the caller reads it lazily, at most once.
    Stream,
    Text(String),
    /// A serialized `URLSearchParams` (`body.toString()`).
    UrlSearchParams(String),
    Blob(Blob),
    Buffer(Vec<u8>),
    /// Any other value, stringified by the caller.
    Other(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BodyBytes {
    None,
    Stream,
    Bytes(Vec<u8>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtractedBody {
    pub bytes: BodyBytes,
    pub content_type: Option<String>,
}

/// `extractBody`: the bytes plus the content type the body implies
/// (`None` leaves any caller-set header alone).
pub fn extract_body(body: BodyInput) -> ExtractedBody {
    let (bytes, content_type) = match body {
        BodyInput::Null => (BodyBytes::None, None),
        BodyInput::Stream => (BodyBytes::Stream, None),
        BodyInput::Text(text) | BodyInput::Other(text) => (
            BodyBytes::Bytes(text.into_bytes()),
            Some("text/plain;charset=UTF-8".to_string()),
        ),
        BodyInput::UrlSearchParams(serialized) => (
            BodyBytes::Bytes(serialized.into_bytes()),
            Some("application/x-www-form-urlencoded;charset=UTF-8".to_string()),
        ),
        BodyInput::Blob(blob) => {
            let content_type = if blob.content_type.is_empty() {
                None
            } else {
                Some(blob.content_type.clone())
            };
            (BodyBytes::Bytes(blob.bytes), content_type)
        }
        BodyInput::Buffer(bytes) => (BodyBytes::Bytes(bytes), None),
    };
    ExtractedBody {
        bytes,
        content_type,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn blob() -> Blob {
        Blob::new(
            vec![
                BlobPart::Text("ab".into()),
                BlobPart::Bytes(vec![0x63]),
                BlobPart::Blob(Blob::new(vec![BlobPart::Text("de".into())], None)),
            ],
            Some("Text/Plain"),
        )
    }

    #[test]
    fn parts_concatenate_and_type_lowercases() {
        let blob = blob();
        assert_eq!(blob.size(), 5);
        assert_eq!(blob.text(), "abcde");
        assert_eq!(blob.content_type, "text/plain");
        assert_eq!(Blob::new(vec![], Some("")).content_type, "");
        assert_eq!(Blob::new(vec![], None).size(), 0);
    }

    #[test]
    fn slice_uses_typed_array_index_rules() {
        let blob = blob();
        assert_eq!(blob.slice(None, None, None).text(), "abcde");
        assert_eq!(blob.slice(Some(-3.0), Some(-1.0), None).text(), "cd");
        assert_eq!(blob.slice(Some(1.9), Some(4.9), None).text(), "bcd");
        assert_eq!(blob.slice(Some(-99.0), Some(99.0), None).text(), "abcde");
        assert_eq!(blob.slice(Some(3.0), Some(2.0), None).size(), 0);
        assert_eq!(blob.slice(Some(f64::NAN), Some(2.0), None).text(), "ab");
        let typed = blob.slice(Some(0.0), Some(1.0), Some("TEXT/HTML"));
        assert_eq!(typed.content_type, "text/html");
        assert_eq!(blob.slice(None, None, None).content_type, "");
    }

    #[test]
    fn text_replaces_invalid_utf8() {
        let blob = Blob::new(vec![BlobPart::Bytes(vec![0x61, 0xff, 0x62])], None);
        assert_eq!(blob.text(), "a\u{fffd}b");
    }

    #[test]
    fn file_keeps_explicit_zero_last_modified() {
        let file = FileBlob::new(vec![], "a.txt", None, Some(0.0), 1234.0);
        assert_eq!(file.last_modified, 0.0);
        let file = FileBlob::new(vec![], "a.txt", None, None, 1234.0);
        assert_eq!(file.last_modified, 1234.0);
        assert_eq!(file.name, "a.txt");
    }

    #[test]
    fn extract_body_content_types() {
        assert_eq!(
            extract_body(BodyInput::Null),
            ExtractedBody {
                bytes: BodyBytes::None,
                content_type: None
            }
        );
        assert_eq!(extract_body(BodyInput::Stream).bytes, BodyBytes::Stream);
        assert_eq!(
            extract_body(BodyInput::Text("hi".into()))
                .content_type
                .as_deref(),
            Some("text/plain;charset=UTF-8")
        );
        assert_eq!(
            extract_body(BodyInput::Other("42".into()))
                .content_type
                .as_deref(),
            Some("text/plain;charset=UTF-8")
        );
        let params = extract_body(BodyInput::UrlSearchParams("a=1".into()));
        assert_eq!(params.bytes, BodyBytes::Bytes(b"a=1".to_vec()));
        assert_eq!(
            params.content_type.as_deref(),
            Some("application/x-www-form-urlencoded;charset=UTF-8")
        );
        assert_eq!(extract_body(BodyInput::Buffer(vec![1])).content_type, None);
    }

    #[test]
    fn extract_body_blob_type_only_when_nonempty() {
        let typed = Blob::new(vec![BlobPart::Text("x".into())], Some("image/png"));
        assert_eq!(
            extract_body(BodyInput::Blob(typed)).content_type.as_deref(),
            Some("image/png")
        );
        let untyped = Blob::new(vec![], None);
        assert_eq!(extract_body(BodyInput::Blob(untyped)).content_type, None);
    }
}

//! JPEG XL screenshot encoding decisions, ported from
//! `src/renderer/helpers/jxl-encoder.js`.
//!
//! Canvas cannot encode JPEG XL, so the JavaScript encodes it with
//! WebAssembly in a fresh worker per call and terminates the worker
//! afterwards, which frees the encoder's memory between the occasional
//! screenshots. The caller owns the worker, the `ImageData`, and the
//! resulting `Blob`; this module only describes the request the caller
//! posts and interprets the messages that come back.

/// The worker script, relative to the helper that spawns it, as in
/// `new URL('../workers/jxl-encoder.worker.js', import.meta.url)`.
pub const JXL_WORKER_URL: &str = "../workers/jxl-encoder.worker.js";
pub const JXL_WORKER_NAME: &str = "jxl-encoder";
pub const JXL_WORKER_TYPE: &str = "module";
pub const JXL_BLOB_TYPE: &str = "image/jxl";
/// Used when a worker `error` event carries no message.
pub const JXL_FALLBACK_ERROR: &str = "JPEG XL encoder failed";

/// One encode request. `quality` is passed through unchecked, as in the
/// JavaScript: 0-100, where 100 is lossless.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct JxlRequest {
    pub quality: f64,
    /// The caller transfers `imageData.data.buffer` with the message, so
    /// the pixel buffer is moved, not copied, and is detached afterwards.
    pub transfer_pixel_buffer: bool,
    /// The worker is terminated when the call settles, success or failure
    /// (the JavaScript `finally`).
    pub terminate_worker_after: bool,
}

pub fn encode_jxl_request(quality: f64) -> JxlRequest {
    JxlRequest {
        quality,
        transfer_pixel_buffer: true,
        terminate_worker_after: true,
    }
}

/// A `message` event's data from the worker. Either field may be absent.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct JxlWorkerMessage {
    pub error: Option<String>,
    pub buffer: Option<Vec<u8>>,
}

/// Interprets a worker message: a non-empty `error` rejects with that
/// message, anything else resolves with the encoded bytes. An absent
/// buffer resolves with the bytes of `"undefined"`, matching
/// `new Blob([undefined])` stringifying its part.
pub fn interpret_jxl_message(message: JxlWorkerMessage) -> Result<Vec<u8>, String> {
    match message.error {
        Some(error) if !error.is_empty() => Err(error),
        _ => Ok(message.buffer.unwrap_or_else(|| b"undefined".to_vec())),
    }
}

/// Interprets a worker `error` event: its message, or the fallback when
/// the event carries none (or an empty one).
pub fn interpret_jxl_worker_error(message: Option<&str>) -> String {
    match message {
        Some(message) if !message.is_empty() => message.to_owned(),
        _ => JXL_FALLBACK_ERROR.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn request_transfers_buffer_and_terminates_worker() {
        let request = encode_jxl_request(90.0);
        assert_eq!(request.quality, 90.0);
        assert!(request.transfer_pixel_buffer);
        assert!(request.terminate_worker_after);
        assert_eq!(JXL_WORKER_NAME, "jxl-encoder");
        assert_eq!(JXL_BLOB_TYPE, "image/jxl");
    }

    #[test]
    fn quality_is_not_validated() {
        assert_eq!(encode_jxl_request(250.0).quality, 250.0);
        assert!(encode_jxl_request(f64::NAN).quality.is_nan());
    }

    #[test]
    fn buffer_message_resolves() {
        let message = JxlWorkerMessage {
            error: None,
            buffer: Some(vec![0xff, 0x0a]),
        };
        assert_eq!(interpret_jxl_message(message), Ok(vec![0xff, 0x0a]));
    }

    #[test]
    fn error_message_rejects_even_with_a_buffer() {
        let message = JxlWorkerMessage {
            error: Some("encode failed".to_owned()),
            buffer: Some(vec![1]),
        };
        assert_eq!(
            interpret_jxl_message(message),
            Err("encode failed".to_owned())
        );
    }

    #[test]
    fn empty_error_is_falsy_and_resolves() {
        let message = JxlWorkerMessage {
            error: Some(String::new()),
            buffer: Some(vec![2]),
        };
        assert_eq!(interpret_jxl_message(message), Ok(vec![2]));
    }

    #[test]
    fn missing_buffer_resolves_as_undefined_blob_part() {
        assert_eq!(
            interpret_jxl_message(JxlWorkerMessage::default()),
            Ok(b"undefined".to_vec())
        );
    }

    #[test]
    fn worker_error_falls_back_without_a_message() {
        assert_eq!(interpret_jxl_worker_error(Some("boom")), "boom");
        assert_eq!(interpret_jxl_worker_error(Some("")), JXL_FALLBACK_ERROR);
        assert_eq!(interpret_jxl_worker_error(None), JXL_FALLBACK_ERROR);
    }
}

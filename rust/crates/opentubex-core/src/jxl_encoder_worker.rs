//! Port of `src/renderer/workers/jxl-encoder.worker.js`.
//!
//! The JavaScript module has no direct unit test, so the tests below cover
//! each branch of the source instead.
//!
//! Caller boundary: the WebAssembly JPEG XL encoder
//! (`@jsquash/jxl/codec/enc/jxl_enc.js`), the worker's `message` listener,
//! and `postMessage` stay with the caller. The single-threaded build
//! avoids bundling the threaded variants, which need a cross-origin
//! isolated context the app does not have. This module holds the worker's
//! decisions: how the encoder is created, which options one encode runs
//! with, and what message goes back for a result, a missing result, or a
//! thrown error. The request side lives in `jxl_encoder`.

/// The encoder is created per message with `noInitialRun: true`, so the
/// module does not run its `main` on load.
pub const JXL_ENCODER_NO_INITIAL_RUN: bool = true;

/// Encode effort. The `@jsquash/jxl` default is 7, which takes about
/// 20 seconds for a 4K frame, so the worker lowers it to 3.
pub const JXL_ENCODE_EFFORT: u32 = 3;

/// The error thrown when the encoder returns no result.
pub const JXL_ENCODE_FAILED_ERROR: &str = "JPEG XL encoding failed";

/// The options one encode runs with: the caller's `defaultOptions` from
/// `@jsquash/jxl/meta.js`, with `effort`, `quality`, and `lossless`
/// overridden as in the source. `quality` passes through unchecked.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct JxlEncodeOptions {
    pub effort: u32,
    pub quality: f64,
    /// Lossless exactly when quality is 100 (`quality === 100`).
    pub lossless: bool,
}

pub fn jxl_encode_options(quality: f64) -> JxlEncodeOptions {
    JxlEncodeOptions {
        effort: JXL_ENCODE_EFFORT,
        quality,
        lossless: quality == 100.0,
    }
}

/// What the worker posts back for one message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum JxlWorkerReply {
    /// `{ buffer }`, with the buffer transferred, not copied.
    Buffer {
        buffer: Vec<u8>,
        transfer_buffer: bool,
    },
    /// `{ error }`, the thrown error's message.
    Error(String),
}

/// Interprets an encode result: its bytes are posted back (transferred),
/// and a missing result throws, which the worker reports as an error
/// message instead.
pub fn jxl_worker_reply(result: Option<Vec<u8>>) -> JxlWorkerReply {
    match result {
        Some(buffer) => JxlWorkerReply::Buffer {
            buffer,
            transfer_buffer: true,
        },
        None => JxlWorkerReply::Error(JXL_ENCODE_FAILED_ERROR.to_owned()),
    }
}

/// Interprets a thrown value for the error message: an `Error` contributes
/// its `message`, anything else is stringified (`String(error)`). The
/// caller says which of the two it caught.
pub fn jxl_worker_error_message(error_message: Option<&str>, stringified: &str) -> String {
    match error_message {
        Some(message) => message.to_owned(),
        None => stringified.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encoder_creation_and_effort_match_source() {
        assert!(std::hint::black_box(JXL_ENCODER_NO_INITIAL_RUN));
        assert_eq!(JXL_ENCODE_EFFORT, 3);
    }

    #[test]
    fn quality_100_is_lossless_and_others_are_not() {
        assert!(jxl_encode_options(100.0).lossless);
        assert!(!jxl_encode_options(99.0).lossless);
        assert!(!jxl_encode_options(100.5).lossless);
        assert!(!jxl_encode_options(f64::NAN).lossless);
    }

    #[test]
    fn options_carry_quality_unchecked_and_fixed_effort() {
        let options = jxl_encode_options(85.0);
        assert_eq!(options.quality, 85.0);
        assert_eq!(options.effort, 3);
        assert_eq!(jxl_encode_options(250.0).quality, 250.0);
    }

    #[test]
    fn result_buffer_is_posted_back_transferred() {
        assert_eq!(
            jxl_worker_reply(Some(vec![0xff, 0x0a])),
            JxlWorkerReply::Buffer {
                buffer: vec![0xff, 0x0a],
                transfer_buffer: true,
            }
        );
        // An empty buffer is still a result, not a failure.
        assert_eq!(
            jxl_worker_reply(Some(Vec::new())),
            JxlWorkerReply::Buffer {
                buffer: Vec::new(),
                transfer_buffer: true,
            }
        );
    }

    #[test]
    fn missing_result_reports_the_thrown_error() {
        assert_eq!(
            jxl_worker_reply(None),
            JxlWorkerReply::Error("JPEG XL encoding failed".to_owned())
        );
    }

    #[test]
    fn error_message_prefers_error_message_over_stringified() {
        assert_eq!(
            jxl_worker_error_message(Some("boom"), "Error: boom"),
            "boom"
        );
        // An Error with an empty message still contributes that message.
        assert_eq!(jxl_worker_error_message(Some(""), "Error"), "");
        assert_eq!(jxl_worker_error_message(None, "boom"), "boom");
        assert_eq!(jxl_worker_error_message(None, "undefined"), "undefined");
    }
}

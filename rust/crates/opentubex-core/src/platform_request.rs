//! Port of the pure decisions in `src/platforms/request.js`.
//!
//! Caller boundary: the fetch itself, abort signals and their
//! timeout, reading and cancelling response bodies, and JSON
//! parsing stay with the caller, which passes what they answered
//! in and carries out the plan these decisions name. No JavaScript
//! unit test covers this module directly, so the tests follow the
//! source branches.

/// How long a platform request may take before it gives up.
pub const PLATFORM_REQUEST_TIMEOUT_MS: u64 = 15_000;

/// Which abort signals a platform request combines: the one in its
/// init, the separate one, both through `AbortSignal.any`, or
/// neither. The timeout then wraps whichever that is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SignalSource {
    Neither,
    Init,
    Caller,
    Both,
}

pub fn signal_source(init_signal: bool, caller_signal: bool) -> SignalSource {
    match (init_signal, caller_signal) {
        (true, true) => SignalSource::Both,
        (true, false) => SignalSource::Init,
        (false, true) => SignalSource::Caller,
        (false, false) => SignalSource::Neither,
    }
}

/// The credentials and referrer policy a platform request sends:
/// none and no referrer, unless its init asks for them, as the
/// init spreads over the defaults.
pub fn request_defaults(
    init_credentials: Option<&str>,
    init_referrer_policy: Option<&str>,
) -> (String, String) {
    (
        init_credentials.unwrap_or("omit").to_string(),
        init_referrer_policy.unwrap_or("no-referrer").to_string(),
    )
}

/// How a platform response is read, before its body is touched.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ResponsePlan {
    /// A 404 the caller asked to read as `null`.
    Null,
    /// The error to throw, naming the platform and status.
    Error(String),
    /// Read the body as text.
    Text,
    /// Read the body as JSON, which must be an object or array.
    Json,
}

/// `readPlatformResponse` up to the body: a 404 is `null` only
/// with `null_on_404`, any other unsuccessful response throws, and
/// a successful one reads as text only when asked.
pub fn response_plan(
    status: u16,
    ok: bool,
    platform: &str,
    as_text: bool,
    null_on_404: bool,
) -> ResponsePlan {
    if null_on_404 && status == 404 {
        return ResponsePlan::Null;
    }
    if !ok {
        return ResponsePlan::Error(format!("{platform} returned HTTP {status}"));
    }
    if as_text {
        ResponsePlan::Text
    } else {
        ResponsePlan::Json
    }
}

/// What a JSON body read came to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum JsonOutcome {
    /// An object or array, ready to hand back.
    Data,
    /// A cancelled or timed out body read, which is not malformed
    /// data and rejects as it was.
    Rethrow,
    /// The error to throw: the platform returned no data.
    Error(String),
}

/// Judges a JSON body read. `parsed_is_object` is whether the
/// parsed value is an object or array; a failed parse leaves no
/// data, unless it was cancelled or timed out.
pub fn json_outcome(
    platform: &str,
    parsed_is_object: bool,
    error_name: Option<&str>,
) -> JsonOutcome {
    if matches!(error_name, Some("AbortError" | "TimeoutError")) {
        return JsonOutcome::Rethrow;
    }
    if error_name.is_none() && parsed_is_object {
        JsonOutcome::Data
    } else {
        JsonOutcome::Error(format!("{platform} returned no data"))
    }
}

/// The message of `ResponseTooLargeError`, thrown for responses
/// larger than their reader takes.
pub const RESPONSE_TOO_LARGE_MESSAGE: &str = "The response is too large";

/// Whether a declared `content-length` already exceeds the limit,
/// as `Number(header) > maxBytes` judges it: a missing or empty
/// header is zero, and one that is not a number never exceeds.
pub fn declared_too_large(content_length: Option<&str>, max_bytes: f64) -> bool {
    let declared = match content_length {
        None => 0.0,
        Some(value) => {
            let value = value.trim();
            if value.is_empty() {
                0.0
            } else {
                value.parse::<f64>().unwrap_or(f64::NAN)
            }
        }
    };
    declared > max_bytes
}

/// Decodes bytes as a streaming `TextDecoder` leaves them: invalid
/// sequences become replacement characters, while a multi-byte
/// character cut off at the end is still held back unless
/// `flush` ends the stream.
fn decode_streaming(bytes: &[u8], flush: bool) -> String {
    let mut text = String::new();
    let mut rest = bytes;
    loop {
        match std::str::from_utf8(rest) {
            Ok(valid) => {
                text.push_str(valid);
                return text;
            }
            Err(error) => {
                let valid_up_to = error.valid_up_to();
                text.push_str(std::str::from_utf8(&rest[..valid_up_to]).unwrap_or_default());
                match error.error_len() {
                    Some(len) => {
                        text.push('\u{fffd}');
                        rest = &rest[valid_up_to + len..];
                    }
                    None => {
                        if flush {
                            text.push('\u{fffd}');
                        }
                        return text;
                    }
                }
            }
        }
    }
}

/// `readUpTo` over the body's chunks: the text read so far and
/// whether it is complete. The chunk that passes `max_bytes` is
/// included whole, as the reader delivers it, and the caller
/// cancels the rest; a body with no chunks is empty and complete.
pub fn read_up_to(chunks: &[&[u8]], max_bytes: usize) -> (String, bool) {
    let mut bytes = Vec::new();
    for chunk in chunks {
        bytes.extend_from_slice(chunk);
        if bytes.len() > max_bytes {
            return (decode_streaming(&bytes, false), false);
        }
    }
    (decode_streaming(&bytes, true), true)
}

/// `readLimitedText`: the whole text, or `Err` once the response
/// declares or turns out larger than `max_bytes`, which the
/// caller cancels either way.
pub fn read_limited_text(
    chunks: &[&[u8]],
    content_length: Option<&str>,
    max_bytes: usize,
) -> Result<String, &'static str> {
    if declared_too_large(content_length, max_bytes as f64) {
        return Err(RESPONSE_TOO_LARGE_MESSAGE);
    }
    let (text, complete) = read_up_to(chunks, max_bytes);
    if complete {
        Ok(text)
    } else {
        Err(RESPONSE_TOO_LARGE_MESSAGE)
    }
}

/// `readTextPrefix`: the start of the text, about `max_bytes` of
/// it, rounded up to whole chunks of the body.
pub fn read_text_prefix(chunks: &[&[u8]], max_bytes: usize) -> String {
    read_up_to(chunks, max_bytes).0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requests_send_no_credentials_or_referrer_unless_asked() {
        assert_eq!(
            request_defaults(None, None),
            ("omit".to_string(), "no-referrer".to_string())
        );
        assert_eq!(
            request_defaults(Some("include"), Some("origin")),
            ("include".to_string(), "origin".to_string())
        );
        assert_eq!(signal_source(true, true), SignalSource::Both);
        assert_eq!(signal_source(true, false), SignalSource::Init);
        assert_eq!(signal_source(false, true), SignalSource::Caller);
        assert_eq!(signal_source(false, false), SignalSource::Neither);
    }

    #[test]
    fn responses_must_be_successful_or_a_tolerated_404() {
        assert_eq!(
            response_plan(404, false, "PeerTube", false, true),
            ResponsePlan::Null
        );
        assert_eq!(
            response_plan(404, false, "PeerTube", false, false),
            ResponsePlan::Error("PeerTube returned HTTP 404".to_string())
        );
        assert_eq!(
            response_plan(500, false, "Rumble", true, true),
            ResponsePlan::Error("Rumble returned HTTP 500".to_string())
        );
        assert_eq!(
            response_plan(200, true, "Rumble", true, true),
            ResponsePlan::Text
        );
        assert_eq!(
            response_plan(200, true, "Rumble", false, true),
            ResponsePlan::Json
        );
    }

    #[test]
    fn json_bodies_must_hold_an_object() {
        assert_eq!(json_outcome("Odysee", true, None), JsonOutcome::Data);
        assert_eq!(
            json_outcome("Odysee", false, None),
            JsonOutcome::Error("Odysee returned no data".to_string())
        );
        assert_eq!(
            json_outcome("Odysee", false, Some("SyntaxError")),
            JsonOutcome::Error("Odysee returned no data".to_string())
        );
        // A cancelled or timed out read is not malformed data.
        assert_eq!(
            json_outcome("Odysee", false, Some("AbortError")),
            JsonOutcome::Rethrow
        );
        assert_eq!(
            json_outcome("Odysee", false, Some("TimeoutError")),
            JsonOutcome::Rethrow
        );
    }

    #[test]
    fn declared_lengths_are_judged_as_numbers() {
        assert!(declared_too_large(Some("101"), 100.0));
        assert!(!declared_too_large(Some("100"), 100.0));
        assert!(!declared_too_large(None, 100.0));
        assert!(!declared_too_large(Some(""), 100.0));
        assert!(!declared_too_large(Some("many"), 100.0));
        assert!(declared_too_large(Some(" 101 "), 100.0));
    }

    #[test]
    fn limited_reads_stop_at_the_chunk_that_passes_the_limit() {
        assert_eq!(
            read_limited_text(&[b"hello ", b"world"], Some("11"), 11),
            Ok("hello world".to_string())
        );
        assert_eq!(
            read_limited_text(&[b"hello ", b"world"], None, 10),
            Err(RESPONSE_TOO_LARGE_MESSAGE)
        );
        // A declared length over the limit fails before any read.
        assert_eq!(
            read_limited_text(&[b"hi"], Some("999"), 10),
            Err(RESPONSE_TOO_LARGE_MESSAGE)
        );
        assert_eq!(read_limited_text(&[], None, 0), Ok(String::new()));
        // The prefix rounds up to whole chunks.
        assert_eq!(
            read_text_prefix(&[b"hello ", b"world", b"!"], 8),
            "hello world"
        );
    }

    #[test]
    fn split_characters_survive_chunk_boundaries() {
        // "é" split across chunks decodes once both halves arrive.
        let chunks: [&[u8]; 2] = [b"caf\xc3", b"\xa9"];
        assert_eq!(read_up_to(&chunks, 10), ("café".to_string(), true));
        // Cut off by the limit, the held half stays out of the text.
        assert_eq!(read_up_to(&chunks[..1], 3), ("caf".to_string(), false));
        // Invalid bytes become replacement characters.
        assert_eq!(
            read_up_to(&[b"a\xffb"], 10),
            ("a\u{fffd}b".to_string(), true)
        );
        // An unfinished character at the end of the body flushes
        // as one replacement character.
        assert_eq!(
            read_up_to(&[b"caf\xc3"], 10),
            ("caf\u{fffd}".to_string(), true)
        );
    }
}

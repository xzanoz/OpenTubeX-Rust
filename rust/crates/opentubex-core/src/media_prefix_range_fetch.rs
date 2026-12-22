//! Fetching one cached media range, ported from `startRangeFetch` in
//! `src/renderer/helpers/player/mediaPrefixCache.js`. The cache
//! bookkeeping is ported in `media_prefix_cache_state`, the stream
//! keys and redirect normalization in `media_prefix_range`, and the
//! range slicing in `media_prefix_segment`.
//!
//! Caller boundary: fetching, streaming the body, aborting, and
//! holding the cached bytes stay with the caller (the player bridge),
//! which feeds each response's facts in and performs the step each
//! decision names. Byte counts are `i64`, the JavaScript numbers the
//! original computes with; a missing or unparsable content length is
//! `f64::NAN`, as `Number(...)` leaves it. There is no direct
//! JavaScript unit test for these decisions, so the tests follow the
//! source branches.

/// How long one range fetch may take before it is given up on.
pub const PREFETCH_TIMEOUT_MS: u64 = 8_000;
/// The largest application-level redirect body accepted.
pub const MAX_REDIRECT_BODY_BYTES: i64 = 16_384;
/// How many redirect hops one fetch follows.
pub const MAX_REDIRECT_HOPS: u32 = 3;
/// The body of the redirecting POST: YouTube's two-byte prefix.
pub const YOUTUBE_POST_BODY: [u8; 2] = [0x78, 0];

/// The errors the fetch fails a range with.
pub const RANGE_IGNORED_ERROR: &str = "Range ignored";
pub const OVERSIZED_REDIRECT_ERROR: &str = "Oversized redirect body";
pub const INVALID_REDIRECT_ERROR: &str = "Invalid ALR redirect";
pub const TOO_MANY_REDIRECTS_ERROR: &str = "Too many ALR redirects";
pub const CACHE_EVICTED_ERROR: &str = "Cache evicted";
pub const ABORTED_ERROR: &str = "Aborted";

/// How a range request is sent on this platform.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RangeRequestKind {
    /// iOS: prepared by the SabrHttp plugin, fetched from its local
    /// path with the desktop user agent.
    IosPlugin,
    /// Elsewhere off Capacitor: a POST asking for the
    /// application-level redirect (`alr=yes`).
    RedirectingPost,
    /// Capacitor: a plain GET, whose redirects the platform follows.
    PlainGet,
}

pub fn range_request_kind(is_ios: bool, is_capacitor: bool) -> RangeRequestKind {
    if is_ios {
        RangeRequestKind::IosPlugin
    } else if is_capacitor {
        RangeRequestKind::PlainGet
    } else {
        RangeRequestKind::RedirectingPost
    }
}

/// Whether a response body can be an application-level redirect:
/// only the redirecting POST path gets one.
pub fn redirect_body_possible(kind: RangeRequestKind) -> bool {
    kind == RangeRequestKind::RedirectingPost
}

/// The `range` query value for a fetch.
pub fn range_query_value(start: i64, end: i64) -> String {
    format!("{start}-{end}")
}

/// How many bytes a fetch wants.
pub fn wanted_bytes(start: i64, end: i64) -> i64 {
    end - start + 1
}

/// The error for a non-OK response.
pub fn http_error(status: u16) -> String {
    format!("HTTP {status}")
}

/// Whether the declared content length already proves the range was
/// ignored: more than wanted, where a redirect body can be larger
/// than a small range, so on the redirecting path only bodies too
/// large for one count.
pub fn declared_length_ignores_range(content_length: f64, wanted: i64, is_capacitor: bool) -> bool {
    content_length > wanted as f64
        && (is_capacitor || content_length > MAX_REDIRECT_BODY_BYTES as f64)
}

/// Whether the first chunk may be kept: a server that ignored the
/// range sends more than asked for, which only misplaces bytes for a
/// range that does not start the file, so such a range needs a
/// declared length that proves it before any byte is kept. Later
/// chunks are simply trimmed to the range.
#[allow(clippy::neg_cmp_op_on_partial_ord)] // NaN length means range ignored, as in JS
pub fn first_chunk_ignores_range(
    start: i64,
    declared_length: f64,
    wanted: i64,
    received: i64,
) -> bool {
    received == 0 && (declared_length > wanted as f64 || (start > 0 && !(declared_length > 0.0)))
}

/// How much of a chunk is kept: at most what the range still wants,
/// as a server that ignored the range would send the whole file.
pub fn kept_chunk_bytes(chunk_bytes: i64, wanted: i64, received: i64) -> i64 {
    chunk_bytes.min(wanted - received).max(0)
}

/// Whether appending `kept` bytes completes the range.
pub fn range_complete(received: i64, kept: i64, wanted: i64) -> bool {
    received + kept >= wanted
}

/// What the redirect probe does with the bytes so far. The probe
/// holds chunks until five bytes tell whether the body starts with
/// `http`; a tiny response that ends first is kept as media.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProbeStep {
    /// Fewer than five bytes: keep probing.
    Hold,
    /// It starts with `http`: collect the redirect body.
    RedirectBody,
    /// Media: append the held chunks.
    AppendHeld,
}

pub fn probe_step(probe_bytes: i64, starts_with_http: bool) -> ProbeStep {
    if probe_bytes < 5 {
        ProbeStep::Hold
    } else if starts_with_http {
        ProbeStep::RedirectBody
    } else {
        ProbeStep::AppendHeld
    }
}

/// Whether a redirect body has grown past what is accepted.
pub fn redirect_body_oversized(probe_bytes: i64) -> bool {
    probe_bytes > MAX_REDIRECT_BODY_BYTES
}

/// What a finished redirect body leads to: follow it to the
/// normalized base, fail on an unusable one, or give up after the
/// hop limit. `hop` counts the hops already followed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RedirectStep {
    Follow,
    Invalid,
    TooMany,
}

pub fn redirect_step(normalized: bool, hop: u32) -> RedirectStep {
    if !normalized {
        RedirectStep::Invalid
    } else if hop + 1 >= MAX_REDIRECT_HOPS {
        RedirectStep::TooMany
    } else {
        RedirectStep::Follow
    }
}

/// Whether a whole-buffer response ignored the range: more bytes than
/// wanted, where the streaming path trims instead.
pub fn buffer_ignores_range(buffer_bytes: i64, wanted: i64) -> bool {
    buffer_bytes > wanted
}

/// The final URI a range records: the media URL header the platform
/// reports, else the response URL, else the request URL. The header
/// itself is dropped from the recorded headers.
pub fn final_uri<'a>(
    media_url_header: Option<&'a str>,
    response_url: Option<&'a str>,
    request_url: &'a str,
) -> &'a str {
    match media_url_header {
        Some(url) if !url.is_empty() => url,
        _ => match response_url {
            Some(url) if !url.is_empty() => url,
            _ => request_url,
        },
    }
}

/// The cache accounting after a failed fetch releases its bytes: the
/// total never drops below zero.
pub fn total_after_release(total_cached_bytes: i64, released: i64) -> i64 {
    (total_cached_bytes - released).max(0)
}

/// Whether a failure cleanup runs: a range already failed (evicted)
/// was detached first, so its reader neither adds bytes nor releases
/// them again.
pub fn failure_cleanup_runs(already_failed: bool) -> bool {
    !already_failed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_request_shape_follows_the_platform() {
        assert_eq!(range_request_kind(true, true), RangeRequestKind::IosPlugin);
        assert_eq!(
            range_request_kind(false, false),
            RangeRequestKind::RedirectingPost
        );
        assert_eq!(range_request_kind(false, true), RangeRequestKind::PlainGet);
        assert!(redirect_body_possible(RangeRequestKind::RedirectingPost));
        assert!(!redirect_body_possible(RangeRequestKind::PlainGet));
        assert!(!redirect_body_possible(RangeRequestKind::IosPlugin));
        assert_eq!(range_query_value(10, 19), "10-19");
        assert_eq!(wanted_bytes(10, 19), 10);
        assert_eq!(http_error(416), "HTTP 416");
    }

    #[test]
    fn a_declared_length_can_prove_the_range_ignored() {
        // Capacitor follows redirects itself, so any excess counts.
        assert!(declared_length_ignores_range(11.0, 10, true));
        assert!(!declared_length_ignores_range(10.0, 10, true));
        // On the redirecting path a redirect-sized body is allowed.
        assert!(!declared_length_ignores_range(11.0, 10, false));
        assert!(declared_length_ignores_range(16_385.0, 10, false));
        assert!(!declared_length_ignores_range(f64::NAN, 10, true));
    }

    #[test]
    fn the_first_chunk_needs_proof_for_a_mid_file_range() {
        // More declared than wanted is ignored anywhere.
        assert!(first_chunk_ignores_range(0, 11.0, 10, 0));
        // Mid-file without a declared length cannot be trusted.
        assert!(first_chunk_ignores_range(100, f64::NAN, 10, 0));
        assert!(first_chunk_ignores_range(100, 0.0, 10, 0));
        assert!(!first_chunk_ignores_range(100, 10.0, 10, 0));
        // From the start of the file, an undeclared length is fine.
        assert!(!first_chunk_ignores_range(0, f64::NAN, 10, 0));
        // Later chunks are trimmed, not rejected.
        assert!(!first_chunk_ignores_range(100, f64::NAN, 10, 5));
    }

    #[test]
    fn chunks_are_trimmed_to_the_range() {
        assert_eq!(kept_chunk_bytes(4, 10, 0), 4);
        assert_eq!(kept_chunk_bytes(40, 10, 8), 2);
        assert_eq!(kept_chunk_bytes(4, 10, 10), 0);
        assert!(range_complete(8, 2, 10));
        assert!(!range_complete(8, 1, 10));
        assert!(buffer_ignores_range(11, 10));
        assert!(!buffer_ignores_range(10, 10));
    }

    #[test]
    fn the_probe_waits_for_five_bytes() {
        assert_eq!(probe_step(4, true), ProbeStep::Hold);
        assert_eq!(probe_step(5, true), ProbeStep::RedirectBody);
        assert_eq!(probe_step(9, false), ProbeStep::AppendHeld);
        assert!(!redirect_body_oversized(16_384));
        assert!(redirect_body_oversized(16_385));
    }

    #[test]
    fn redirects_are_followed_up_to_the_hop_limit() {
        assert_eq!(redirect_step(true, 0), RedirectStep::Follow);
        assert_eq!(redirect_step(true, 1), RedirectStep::Follow);
        assert_eq!(redirect_step(true, 2), RedirectStep::TooMany);
        assert_eq!(redirect_step(false, 0), RedirectStep::Invalid);
    }

    #[test]
    fn the_final_uri_prefers_the_reported_media_url() {
        assert_eq!(
            final_uri(Some("https://cdn/x"), Some("https://r/x"), "https://q/x"),
            "https://cdn/x"
        );
        assert_eq!(
            final_uri(Some(""), Some("https://r/x"), "https://q/x"),
            "https://r/x"
        );
        assert_eq!(final_uri(None, None, "https://q/x"), "https://q/x");
    }

    #[test]
    fn failure_accounting_never_goes_negative() {
        assert_eq!(total_after_release(100, 30), 70);
        assert_eq!(total_after_release(20, 30), 0);
        assert!(failure_cleanup_runs(false));
        assert!(!failure_cleanup_runs(true));
    }
}

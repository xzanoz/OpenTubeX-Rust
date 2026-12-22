//! Port of the pure request/redirect/response decisions in
//! `src/main/dlnaMediaServer.js`.
//!
//! The caller owns the HTTP server, sockets, timers, abort signals,
//! address/proxy resolution, credential lookup per hop, URL parsing and
//! resolution, fetching, and streaming/cancelling bodies. It hands this
//! module the already-parsed request line, remote address, upstream
//! status/headers, and the protocol of each resolved redirect target.
//! Behavioural cases mirror `tests/unit/dlna-cast.test.mjs` (token/device
//! gate, byte ranges, decoded-response headers, redirect handling);
//! the remaining branches follow the source. No JS test exercises this
//! file in isolation.

/// How long the caller waits for the upstream response headers.
pub const UPSTREAM_TIMEOUT_MS: u64 = 10_000;
/// Redirects followed before `Too many media redirects` is thrown: the
/// source checks `redirects >= 5` on a redirect response, so five hops
/// are followed and the sixth redirect response fails.
pub const MAX_REDIRECTS: u32 = 5;
pub const RESPONSE_CONTENT_TYPE: &str = "video/mp4";
pub const RESPONSE_TRANSFER_MODE: &str = "Streaming";

/// Whether a request may be served at all. Anything else is a 404: the
/// exact `/{token}/video.mp4` path, `GET` or `HEAD`, and the selected
/// device's address (an IPv4-mapped IPv6 remote address loses its
/// `::ffff:` prefix, as in the source's anchored replace).
pub fn request_allowed(
    url: Option<&str>,
    method: Option<&str>,
    remote_address: Option<&str>,
    token: &str,
    device_address: &str,
) -> bool {
    let expected = format!("/{token}/video.mp4");
    url == Some(expected.as_str())
        && matches!(method, Some("GET") | Some("HEAD"))
        && remote_address.map(|address| address.strip_prefix("::ffff:").unwrap_or(address))
            == Some(device_address)
}

/// The headers for one upstream hop: the caller's per-URL headers with
/// `Accept-Encoding: identity` set (replacing any existing value,
/// case-insensitively, like `Headers.set`) and the device's `Range`
/// forwarded when present and non-empty (an empty string is falsy in JS).
pub fn upstream_headers(
    caller_headers: &[(String, String)],
    range: Option<&str>,
) -> Vec<(String, String)> {
    let mut headers: Vec<(String, String)> = caller_headers
        .iter()
        .filter(|(name, _)| !name.eq_ignore_ascii_case("accept-encoding"))
        .cloned()
        .collect();
    headers.push(("Accept-Encoding".to_string(), "identity".to_string()));
    if let Some(range) = range.filter(|range| !range.is_empty()) {
        headers.retain(|(name, _)| !name.eq_ignore_ascii_case("range"));
        headers.push(("Range".to_string(), range.to_string()));
    }
    headers
}

/// What to do with an upstream response, before the redirect target is
/// resolved. `location` is the raw `Location` header, if any.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RedirectDecision {
    /// Not a redirect status, or no (or an empty) `Location`: serve it.
    Serve,
    /// Follow it: cancel this body, resolve the target, re-validate.
    Follow,
    /// A redirect response after [`MAX_REDIRECTS`] hops.
    TooManyRedirects,
}

pub fn redirect_decision(status: u16, location: Option<&str>, redirects: u32) -> RedirectDecision {
    if !matches!(status, 301 | 302 | 303 | 307 | 308)
        || location.is_none_or(|location| location.is_empty())
    {
        RedirectDecision::Serve
    } else if redirects >= MAX_REDIRECTS {
        RedirectDecision::TooManyRedirects
    } else {
        RedirectDecision::Follow
    }
}

/// Whether a resolved redirect target may be followed: only `http:` and
/// `https:` (the caller parses the URL and passes its protocol).
pub fn redirect_protocol_allowed(protocol: &str) -> bool {
    matches!(protocol, "http:" | "https:")
}

/// The response headers sent to the device. Length/range headers are
/// copied only when the body was not content-encoded (compared
/// case-sensitively, as in the source): a decoded body's lengths and
/// ranges do not describe the encoded response. Missing or empty
/// upstream values are skipped.
pub fn response_headers(
    content_encoding: Option<&str>,
    content_length: Option<&str>,
    content_range: Option<&str>,
    accept_ranges: Option<&str>,
) -> Vec<(&'static str, String)> {
    let mut headers = vec![
        ("content-type", RESPONSE_CONTENT_TYPE.to_string()),
        ("transfermode.dlna.org", RESPONSE_TRANSFER_MODE.to_string()),
    ];
    let encoded =
        content_encoding.is_some_and(|encoding| !encoding.is_empty() && encoding != "identity");
    if !encoded {
        for (name, value) in [
            ("content-length", content_length),
            ("content-range", content_range),
            ("accept-ranges", accept_ranges),
        ] {
            if let Some(value) = value.filter(|value| !value.is_empty()) {
                headers.push((name, value.to_string()));
            }
        }
    }
    headers
}

/// What to do with the upstream body once headers are written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BodyAction {
    /// `HEAD`, or no body: cancel it and end the response.
    CancelAndEnd,
    /// Stream it to the device, destroying each side when the other ends.
    Pipe,
}

pub fn body_action(method: &str, has_body: bool) -> BodyAction {
    if method == "HEAD" || !has_body {
        BodyAction::CancelAndEnd
    } else {
        BodyAction::Pipe
    }
}

/// What to do when anything in the relay throws.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ErrorAction {
    /// Nothing sent yet: answer `502` and end.
    BadGateway,
    /// Headers already sent: destroy the response.
    Destroy,
}

pub fn error_action(headers_sent: bool) -> ErrorAction {
    if headers_sent {
        ErrorAction::Destroy
    } else {
        ErrorAction::BadGateway
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_selected_device_and_token_are_served() {
        assert!(request_allowed(
            Some("/secret/video.mp4"),
            Some("GET"),
            Some("127.0.0.1"),
            "secret",
            "127.0.0.1"
        ));
        assert!(request_allowed(
            Some("/secret/video.mp4"),
            Some("HEAD"),
            Some("::ffff:127.0.0.1"),
            "secret",
            "127.0.0.1"
        ));
        // Wrong token, wrong device, wrong method, missing pieces: 404.
        assert!(!request_allowed(
            Some("/wrong/video.mp4"),
            Some("GET"),
            Some("127.0.0.1"),
            "secret",
            "127.0.0.1"
        ));
        assert!(!request_allowed(
            Some("/secret/video.mp4"),
            Some("GET"),
            Some("127.0.0.2"),
            "secret",
            "127.0.0.1"
        ));
        assert!(!request_allowed(
            Some("/secret/video.mp4"),
            Some("POST"),
            Some("127.0.0.1"),
            "secret",
            "127.0.0.1"
        ));
        assert!(!request_allowed(None, None, None, "secret", "127.0.0.1"));
        // The prefix strip is anchored and applied once.
        assert!(!request_allowed(
            Some("/secret/video.mp4"),
            Some("GET"),
            Some("::ffff:::ffff:127.0.0.1"),
            "secret",
            "127.0.0.1"
        ));
    }

    #[test]
    fn upstream_headers_force_identity_and_forward_range() {
        let caller = vec![
            ("Cookie".to_string(), "private=cookie".to_string()),
            ("accept-encoding".to_string(), "gzip".to_string()),
        ];
        assert_eq!(
            upstream_headers(&caller, Some("bytes=2-5")),
            vec![
                ("Cookie".to_string(), "private=cookie".to_string()),
                ("Accept-Encoding".to_string(), "identity".to_string()),
                ("Range".to_string(), "bytes=2-5".to_string()),
            ]
        );
        // No range, or an empty one, forwards nothing.
        assert_eq!(upstream_headers(&[], None).len(), 1);
        assert_eq!(upstream_headers(&[], Some("")).len(), 1);
    }

    #[test]
    fn redirect_decisions_follow_the_source() {
        for status in [301, 302, 303, 307, 308] {
            assert_eq!(
                redirect_decision(status, Some("/other"), 0),
                RedirectDecision::Follow
            );
        }
        assert_eq!(
            redirect_decision(200, Some("/other"), 0),
            RedirectDecision::Serve
        );
        assert_eq!(redirect_decision(302, None, 0), RedirectDecision::Serve);
        assert_eq!(redirect_decision(302, Some(""), 0), RedirectDecision::Serve);
        assert_eq!(
            redirect_decision(302, Some("/other"), MAX_REDIRECTS - 1),
            RedirectDecision::Follow
        );
        assert_eq!(
            redirect_decision(302, Some("/other"), MAX_REDIRECTS),
            RedirectDecision::TooManyRedirects
        );
        assert!(redirect_protocol_allowed("https:"));
        assert!(redirect_protocol_allowed("http:"));
        assert!(!redirect_protocol_allowed("file:"));
    }

    #[test]
    fn decoded_responses_drop_length_and_range_headers() {
        let plain = response_headers(None, Some("4"), Some("bytes 2-5/10"), Some("bytes"));
        assert_eq!(
            plain,
            vec![
                ("content-type", "video/mp4".to_string()),
                ("transfermode.dlna.org", "Streaming".to_string()),
                ("content-length", "4".to_string()),
                ("content-range", "bytes 2-5/10".to_string()),
                ("accept-ranges", "bytes".to_string()),
            ]
        );
        // gzip: the compressed length must not be advertised.
        assert_eq!(
            response_headers(Some("gzip"), Some("20"), None, Some("bytes")).len(),
            2
        );
        // identity and empty encodings keep them; empty values are skipped.
        assert_eq!(
            response_headers(Some("identity"), Some("4"), Some(""), None).len(),
            3
        );
        assert_eq!(response_headers(Some(""), Some("4"), None, None).len(), 3);
    }

    #[test]
    fn body_and_error_actions() {
        assert_eq!(body_action("HEAD", true), BodyAction::CancelAndEnd);
        assert_eq!(body_action("GET", false), BodyAction::CancelAndEnd);
        assert_eq!(body_action("GET", true), BodyAction::Pipe);
        assert_eq!(error_action(false), ErrorAction::BadGateway);
        assert_eq!(error_action(true), ErrorAction::Destroy);
    }
}

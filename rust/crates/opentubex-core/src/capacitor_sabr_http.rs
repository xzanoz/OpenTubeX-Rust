//! Port of `src/renderer/helpers/api/capacitor-sabr-http.js`.
//!
//! Caller boundary: registering the Capacitor `SabrHttp` plugin, the
//! native prepare/abort calls, the same-origin fetch intercepted by the
//! WebView, abort signals, and streaming the response body stay with the
//! caller. This module only validates the request, prepares its headers
//! and plugin payload, and builds the intercepted URL. `DESKTOP_USER_AGENT`
//! is inlined from `capacitor-http.js` and the base64 encoding from
//! `sync-server-protocol.js`, so this file stands alone. Parity: the
//! header and URL cases mirror `tests/unit/capacitor-sabr-http.test.mjs`;
//! the rest follows the branches of the source.

/// Metadata uses the WEB client; keep its identity when native HTTP
/// fetches the stream instead of Android's default user agent.
pub const DESKTOP_USER_AGENT: &str = "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 \
    (KHTML, like Gecko) Chrome/140.0.0.0 Safari/537.36";

/// The Capacitor plugin name registered by the original.
pub const SABR_HTTP_PLUGIN: &str = "SabrHttp";

/// Why a SABR request cannot start, worded as in the original.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SabrRequestError {
    /// The body is not a `Uint8Array`.
    BodyNotBytes,
    /// The signal was already aborted (`createAbortError`).
    Aborted,
}

impl SabrRequestError {
    pub fn message(self) -> &'static str {
        match self {
            SabrRequestError::BodyNotBytes => "SABR requests require a Uint8Array body",
            SabrRequestError::Aborted => "The operation was aborted.",
        }
    }
}

/// Checks a request before preparing it natively, in the original's
/// order: body type first, then the abort signal.
pub fn check_sabr_request(
    body_is_bytes: bool,
    signal_aborted: bool,
) -> Result<(), SabrRequestError> {
    if !body_is_bytes {
        return Err(SabrRequestError::BodyNotBytes);
    }
    if signal_aborted {
        return Err(SabrRequestError::Aborted);
    }
    Ok(())
}

/// The only headers a SABR POST carries, the same allowlist the
/// net transport sends (`SABR_HEADERS` in `opentubex-net`) plus
/// the user agent this module owns. Anything else the caller
/// passes (`Cookie`, `Authorization`, a smuggled name with spaces
/// or CRLF) never reaches the native fetch: the stream request
/// is anonymous by construction.
const SABR_HEADER_ALLOWLIST: [&str; 4] =
    ["content-type", "accept-encoding", "accept", "user-agent"];

/// Longest header value kept. The real values are short tokens
/// and one user-agent string; the cap stops a caller value from
/// crossing the Capacitor bridge unbounded.
const MAX_SABR_HEADER_VALUE_BYTES: usize = 2048;

/// Prepares the headers for the native fetch: the allowlisted
/// caller headers (the caller's own stay unchanged) with
/// lowercased names, as `Headers` normalizes them, plus the
/// desktop user agent when the caller did not set a usable one.
/// An explicit user agent is preserved. The first usable value
/// of a name wins (a duplicate would merge into an invalid
/// `content-type` under `Headers`); blank, over-cap, or
/// control/CRLF-bearing values are dropped, so an empty
/// user-agent falls back to the desktop one instead of sending
/// no identity at all.
pub fn prepare_sabr_headers(headers: &[(String, String)]) -> Vec<(String, String)> {
    let mut prepared: Vec<(String, String)> = Vec::new();
    for (name, value) in headers {
        let name = name.to_ascii_lowercase();
        let value = value.trim();
        if !SABR_HEADER_ALLOWLIST.contains(&name.as_str())
            || value.is_empty()
            || value.len() > MAX_SABR_HEADER_VALUE_BYTES
            || value.bytes().any(|byte| byte < 0x20 || byte == 0x7f)
            || prepared.iter().any(|(kept, _)| *kept == name)
        {
            continue;
        }
        prepared.push((name, value.to_owned()));
    }
    if !prepared.iter().any(|(name, _)| name == "user-agent") {
        prepared.push(("user-agent".to_owned(), DESKTOP_USER_AGENT.to_owned()));
    }
    prepared
}

/// The `SabrHttp.prepare` payload: the stream URL, the protobuf body
/// base64-encoded so it can cross the Capacitor bridge, and the
/// prepared headers. Response bytes never cross the bridge; they are
/// streamed from [`sabr_stream_url`].
#[derive(Clone, PartialEq, Eq)]
pub struct SabrPrepareRequest {
    pub url: String,
    pub body_base64: String,
    pub headers: Vec<(String, String)>,
}

/// Redacted: the URL query is session material and the body
/// carries the PO token, so neither reaches a log via `{:?}`.
impl std::fmt::Debug for SabrPrepareRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SabrPrepareRequest")
            .field("url", &"<redacted>")
            .field("body_base64_bytes", &self.body_base64.len())
            .field("headers", &self.headers.len())
            .finish()
    }
}

pub fn sabr_prepare_request(
    url: impl Into<String>,
    body: &[u8],
    headers: &[(String, String)],
) -> SabrPrepareRequest {
    SabrPrepareRequest {
        url: url.into(),
        body_base64: bytes_to_base64(body),
        headers: prepare_sabr_headers(headers),
    }
}

/// The same-origin URL the WebView intercepts for a prepared request.
/// It is relative, so it resolves against the WebView even with an
/// opaque URL origin, and the request id is percent-encoded as
/// `encodeURIComponent` does.
pub fn sabr_stream_url(request_id: &str) -> String {
    // `encodeURIComponent` leaves dots bare, so a "." or ".."
    // id would resolve as a path segment and escape the
    // intercepted prefix when the WebView normalizes it.
    let encoded = match request_id {
        "." => "%2E".to_string(),
        ".." => "%2E%2E".to_string(),
        _ => encode_uri_component(request_id),
    };
    format!("/_opentubex_sabr/{encoded}")
}

/// What to do when a prepared request's stream fetch settles or is
/// cancelled: always drop the abort listener, and abort the native
/// request unless the response simply has no body to stream.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SabrCleanup {
    /// Fetch failed, stream errored, or the reader was cancelled.
    AbortNative,
    /// The response had no body; return it as-is.
    KeepResponse,
}

/// How a prepared request ended, for [`sabr_cleanup`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SabrEnding {
    FetchFailed,
    StreamErroredOrCancelled,
    BodylessResponse,
}

pub fn sabr_cleanup(ending: SabrEnding) -> SabrCleanup {
    match ending {
        SabrEnding::FetchFailed | SabrEnding::StreamErroredOrCancelled => SabrCleanup::AbortNative,
        SabrEnding::BodylessResponse => SabrCleanup::KeepResponse,
    }
}

const BASE64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn bytes_to_base64(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let n = u32::from_be_bytes([0, b[0], b[1], b[2]]);
        out.push(BASE64[(n >> 18) as usize & 63] as char);
        out.push(BASE64[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 {
            BASE64[(n >> 6) as usize & 63] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            BASE64[n as usize & 63] as char
        } else {
            '='
        });
    }
    out
}

fn encode_uri_component(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z'
            | b'a'..=b'z'
            | b'0'..=b'9'
            | b'-'
            | b'_'
            | b'.'
            | b'!'
            | b'~'
            | b'*'
            | b'\''
            | b'('
            | b')' => out.push(byte as char),
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn headers(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
        pairs
            .iter()
            .map(|(name, value)| (name.to_string(), value.to_string()))
            .collect()
    }

    #[test]
    fn request_needs_a_byte_body_and_a_live_signal() {
        assert_eq!(check_sabr_request(true, false), Ok(()));
        assert_eq!(
            check_sabr_request(false, false),
            Err(SabrRequestError::BodyNotBytes)
        );
        assert_eq!(
            check_sabr_request(false, true),
            Err(SabrRequestError::BodyNotBytes)
        );
        assert_eq!(
            check_sabr_request(true, true),
            Err(SabrRequestError::Aborted)
        );
        assert_eq!(
            SabrRequestError::BodyNotBytes.message(),
            "SABR requests require a Uint8Array body"
        );
    }

    #[test]
    fn desktop_user_agent_is_added_without_touching_caller_headers() {
        // Mirrors capacitor-sabr-http.test.mjs.
        let caller = headers(&[("content-type", "application/x-protobuf")]);
        let prepared = prepare_sabr_headers(&caller);
        assert!(prepared.contains(&("user-agent".to_owned(), DESKTOP_USER_AGENT.to_owned())));
        assert!(prepared.contains(&(
            "content-type".to_owned(),
            "application/x-protobuf".to_owned()
        )));
        assert_eq!(caller.len(), 1);
    }

    #[test]
    fn explicit_user_agent_is_preserved() {
        // Mirrors capacitor-sabr-http.test.mjs.
        let prepared = prepare_sabr_headers(&headers(&[("User-Agent", "explicit-client")]));
        assert_eq!(prepared, headers(&[("user-agent", "explicit-client")]));
    }

    #[test]
    fn credential_and_smuggled_headers_never_reach_the_native_fetch() {
        let prepared = prepare_sabr_headers(&headers(&[
            ("content-type", "application/x-protobuf"),
            ("Content-Type", "text/html"),
            ("cookie", "session=secret"),
            ("Authorization", "Bearer secret"),
            ("user-agent ", "smuggled"),
            ("accept", "application/vnd.yt-ump\r\nx-injected: 1"),
            ("accept-encoding", "identity"),
            ("user-agent", ""),
        ]));
        assert_eq!(
            prepared,
            headers(&[
                ("content-type", "application/x-protobuf"),
                ("accept-encoding", "identity"),
                ("user-agent", DESKTOP_USER_AGENT),
            ])
        );
        // An over-cap value is dropped, not truncated into a
        // different identity.
        let long_ua = "u".repeat(MAX_SABR_HEADER_VALUE_BYTES + 1);
        let prepared = prepare_sabr_headers(&[("user-agent".to_owned(), long_ua)]);
        assert_eq!(prepared, headers(&[("user-agent", DESKTOP_USER_AGENT)]));
    }

    #[test]
    fn prepare_payload_base64_encodes_the_body() {
        let request = sabr_prepare_request(
            "https://example.googlevideo.com/videoplayback",
            &[4, 5, 6],
            &[],
        );
        assert_eq!(request.body_base64, "BAUG");
        assert_eq!(bytes_to_base64(&[1]), "AQ==");
        assert_eq!(bytes_to_base64(&[1, 2]), "AQI=");
        assert_eq!(bytes_to_base64(&[]), "");
    }

    #[test]
    fn stream_url_is_relative_and_encodes_the_request_id() {
        // Mirrors capacitor-sabr-http.test.mjs.
        assert_eq!(
            sabr_stream_url("ios-request"),
            "/_opentubex_sabr/ios-request"
        );
        assert_eq!(sabr_stream_url("a/b c"), "/_opentubex_sabr/a%2Fb%20c");
        assert_eq!(sabr_stream_url(".."), "/_opentubex_sabr/%2E%2E");
        let shown = format!(
            "{:?}",
            sabr_prepare_request(
                "https://rr.example/videoplayback?cpn=secret",
                b"token-bytes",
                &[]
            )
        );
        assert!(!shown.contains("secret"), "{shown}");
        assert!(!shown.contains("dG9rZW4"), "{shown}");
    }

    #[test]
    fn cleanup_aborts_native_except_for_a_bodyless_response() {
        assert_eq!(
            sabr_cleanup(SabrEnding::FetchFailed),
            SabrCleanup::AbortNative
        );
        assert_eq!(
            sabr_cleanup(SabrEnding::StreamErroredOrCancelled),
            SabrCleanup::AbortNative
        );
        assert_eq!(
            sabr_cleanup(SabrEnding::BodylessResponse),
            SabrCleanup::KeepResponse
        );
    }
}

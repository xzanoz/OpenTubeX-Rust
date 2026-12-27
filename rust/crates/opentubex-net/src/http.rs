//! HTTP transport behind the renderer's `fetch` calls.
//!
//! Source behavior this preserves (`src/renderer/helpers/api/`):
//! - `invidious.js` `invidiousFetch` sends GETs with an optional
//!   `Authorization` header and no explicit timeout; cancellation and
//!   fail-over timing come from the caller's `AbortSignal`
//!   (`requestWait.js`, `fallback.js`). Here the caller passes a
//!   per-request timeout instead; there is no abort of a blocking call.
//!   DNS and connection setup additionally carry explicit phase
//!   timeouts ([`RESOLVE_TIMEOUT`], [`CONNECT_TIMEOUT`]) so a request
//!   without a caller timeout cannot hang in either phase.
//! - `fetch` does not throw on HTTP error statuses. `invidiousAPICall`
//!   checks `response.ok`, still parses a JSON body on error statuses
//!   (returning it, so a payload `error` field is reported by the
//!   caller), and only raises an HTTP error carrying the status when
//!   the error body is not JSON (`invidiousErrors.js`
//!   `createInvidiousHttpError`). A non-JSON body on a success status
//!   is an invalid-response error wrapping the parse error.
//! - A transport failure is a distinct error from an HTTP status
//!   (`formatApiFetchError` wraps it as "unreachable" with the original
//!   as cause), so [`Error::Network`] and [`Error::Timeout`] stay
//!   separate from [`Error::Http`].
//! - Nothing retries at this layer. `fallback.js` retries a failed
//!   request once on the other API, which is the caller's decision,
//!   and a cancelled request never falls back.
//! - Response headers travel only when asked for
//!   ([`Transport::send_with_headers`]): the JS source reads none,
//!   but a conditional RSS refresh needs `ETag`/`Last-Modified` in
//!   and a 304 back (see `crate::rss`). A 304 is a response here,
//!   not an error, and its body is empty.

use std::fmt;
use std::time::Duration;

use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    Get,
    Post,
}

#[derive(Clone)]
pub struct Request {
    pub method: Method,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: Option<String>,
    /// Whole-operation budget (connect through body read), the
    /// blocking equivalent of the caller's abort deadline.
    pub timeout: Option<Duration>,
    /// Follow HTTP redirects, as `fetch` does by default. Callers
    /// whose body carries session material (attestation, Innertube
    /// PO token) or who must see the redirect itself (watch-page
    /// block detection, host allowlists) turn this off with
    /// [`Request::manual_redirects`]: a followed 307/308 would
    /// re-send the body to a `Location` host nobody checked.
    pub follow_redirects: bool,
    /// Refuse a response body over this many bytes while reading
    /// it, instead of after it is fully in memory. `None` keeps
    /// ureq's own default limit. A capped body is decoded as
    /// lossy UTF-8, so this is for text formats that are UTF-8
    /// by construction (HTML, JSON), not arbitrary charsets.
    pub max_body_bytes: Option<usize>,
}

/// Redacted: the URL query can carry an API key, header values
/// credentials or visitor data, and the body a PO token, so
/// `Debug` reports only header names and the body length.
impl fmt::Debug for Request {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Request")
            .field("method", &self.method)
            .field("url", &"<redacted>")
            .field(
                "header_names",
                &self
                    .headers
                    .iter()
                    .map(|(name, _)| name.as_str())
                    .collect::<Vec<_>>(),
            )
            .field("body_bytes", &self.body.as_ref().map(String::len))
            .field("timeout", &self.timeout)
            .field("follow_redirects", &self.follow_redirects)
            .field("max_body_bytes", &self.max_body_bytes)
            .finish()
    }
}

impl Request {
    pub fn get(url: impl Into<String>) -> Self {
        Self {
            method: Method::Get,
            url: url.into(),
            headers: Vec::new(),
            body: None,
            timeout: None,
            follow_redirects: true,
            max_body_bytes: None,
        }
    }

    pub fn post(url: impl Into<String>, body: impl Into<String>) -> Self {
        Self {
            method: Method::Post,
            url: url.into(),
            headers: Vec::new(),
            body: Some(body.into()),
            timeout: None,
            follow_redirects: true,
            max_body_bytes: None,
        }
    }

    pub fn header(mut self, name: &str, value: &str) -> Self {
        self.headers.push((name.to_owned(), value.to_owned()));
        self
    }

    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.timeout = Some(timeout);
        self
    }

    /// Return a 3xx answer as the response instead of following
    /// it (`fetch`'s `redirect: 'manual'`).
    pub fn manual_redirects(mut self) -> Self {
        self.follow_redirects = false;
        self
    }

    /// Cap the response body at `bytes` while it is read; over
    /// the cap is [`Error::TooLarge`], never a truncated body.
    pub fn max_body_bytes(mut self, bytes: usize) -> Self {
        self.max_body_bytes = Some(bytes);
        self
    }

    fn has_header(&self, name: &str) -> bool {
        self.headers
            .iter()
            .any(|(key, _)| key.eq_ignore_ascii_case(name))
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct Response {
    pub status: u16,
    pub body: String,
}

/// Redacted: a body can carry session material (visitor data,
/// stream URLs), so `Debug` reports only its length.
impl fmt::Debug for Response {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Response")
            .field("status", &self.status)
            .field("body_bytes", &self.body.len())
            .finish()
    }
}

impl Response {
    /// `fetch`'s `response.ok`: 200-299.
    pub fn ok(&self) -> bool {
        (200..300).contains(&self.status)
    }

    /// Parse the body as JSON with the source's error mapping: a
    /// non-JSON body on an error status is [`Error::Http`] (status
    /// and raw body kept for the caller, e.g. a proxy error page),
    /// on a success status it is [`Error::InvalidJson`]. A JSON body
    /// is returned whatever the status, like `invidiousAPICall`.
    pub fn json(&self) -> Result<Value, Error> {
        serde_json::from_str(&self.body).map_err(|error| {
            if self.ok() {
                Error::InvalidJson {
                    status: self.status,
                    body: self.body.clone(),
                    message: error.to_string(),
                }
            } else {
                Error::Http {
                    status: self.status,
                    body: self.body.clone(),
                }
            }
        })
    }
}

/// A [`Response`] plus its headers, in wire order, names as sent.
/// Separate from `Response` so existing constructions and callers
/// that never read headers stay untouched.
#[derive(Clone, PartialEq, Eq)]
pub struct ResponseWithHeaders {
    pub response: Response,
    pub headers: Vec<(String, String)>,
}

/// Redacted like [`Response`]: header values can be cookies or
/// other session material, so only their names are reported.
impl fmt::Debug for ResponseWithHeaders {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ResponseWithHeaders")
            .field("response", &self.response)
            .field(
                "header_names",
                &self
                    .headers
                    .iter()
                    .map(|(name, _)| name.as_str())
                    .collect::<Vec<_>>(),
            )
            .finish()
    }
}

impl ResponseWithHeaders {
    /// First value of `name`, matched case-insensitively, as
    /// `fetch`'s `headers.get` reads a single-valued header.
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }
}

#[derive(Clone, PartialEq, Eq)]
pub enum Error {
    /// Non-JSON body on a non-2xx status; `status` is what the
    /// renderer branches on (401, 429, 404, ...).
    Http {
        status: u16,
        body: String,
    },
    /// Non-JSON body on a 2xx status (bot-check or rate-limit page).
    InvalidJson {
        status: u16,
        body: String,
        message: String,
    },
    /// Connection, DNS, TLS, or protocol failure before a usable
    /// response; the renderer's "unreachable" case.
    Network(String),
    Timeout,
    /// Body over the request's [`Request::max_body_bytes`] cap,
    /// refused while reading. Carries no body bytes.
    TooLarge,
}

/// Redacted: bodies and messages can echo session material the
/// `Display` impl deliberately leaves out, so `Debug` reports
/// only the status and body length.
impl fmt::Debug for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Http { status, body } => f
                .debug_struct("Http")
                .field("status", status)
                .field("body_bytes", &body.len())
                .finish(),
            Error::InvalidJson { status, body, .. } => f
                .debug_struct("InvalidJson")
                .field("status", status)
                .field("body_bytes", &body.len())
                .finish_non_exhaustive(),
            Error::Network(_) => f.debug_tuple("Network").field(&"<redacted>").finish(),
            Error::Timeout => f.write_str("Timeout"),
            Error::TooLarge => f.write_str("TooLarge"),
        }
    }
}

impl Error {
    pub fn status(&self) -> Option<u16> {
        match self {
            Error::Http { status, .. } | Error::InvalidJson { status, .. } => Some(*status),
            Error::Network(_) | Error::Timeout | Error::TooLarge => None,
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Http { status, .. } => write!(f, "HTTP {status}"),
            Error::InvalidJson { message, .. } => write!(f, "invalid JSON response: {message}"),
            Error::Network(message) => write!(f, "network error: {message}"),
            Error::Timeout => write!(f, "request timed out"),
            Error::TooLarge => write!(f, "response body exceeds the size limit"),
        }
    }
}

impl std::error::Error for Error {}

/// One blocking HTTP exchange. Clients take `&dyn Transport` (or a
/// generic) so tests substitute a fake and never touch the network.
pub trait Transport {
    /// Send one request. Any HTTP status is a response, not an
    /// error, matching `fetch`; only transport failures error.
    fn send(&self, request: &Request) -> Result<Response, Error>;

    /// Send one request and keep the response headers, for callers
    /// doing conditional requests (`If-None-Match` out, `ETag` and
    /// 304 in). The default drops headers a transport does not
    /// surface; [`UreqTransport`] overrides it with the real ones,
    /// so a fake that only implements `send` reports none rather
    /// than inventing any.
    fn send_with_headers(&self, request: &Request) -> Result<ResponseWithHeaders, Error> {
        Ok(ResponseWithHeaders {
            response: self.send(request)?,
            headers: Vec::new(),
        })
    }

    fn get_json(
        &self,
        url: &str,
        headers: &[(&str, &str)],
        timeout: Option<Duration>,
    ) -> Result<Value, Error> {
        let mut request = Request::get(url);
        request.headers = owned_headers(headers);
        request.timeout = timeout;
        self.send(&request)?.json()
    }

    fn post_json(
        &self,
        url: &str,
        body: &Value,
        headers: &[(&str, &str)],
        timeout: Option<Duration>,
    ) -> Result<Value, Error> {
        let mut request = Request::post(url, body.to_string());
        request.headers = owned_headers(headers);
        if !request.has_header("content-type") {
            request
                .headers
                .push(("Content-Type".to_owned(), "application/json".to_owned()));
        }
        request.timeout = timeout;
        self.send(&request)?.json()
    }

    fn get_text(
        &self,
        url: &str,
        headers: &[(&str, &str)],
        timeout: Option<Duration>,
    ) -> Result<String, Error> {
        let mut request = Request::get(url);
        request.headers = owned_headers(headers);
        request.timeout = timeout;
        text(self.send(&request)?)
    }

    fn post_text(
        &self,
        url: &str,
        body: &str,
        headers: &[(&str, &str)],
        timeout: Option<Duration>,
    ) -> Result<String, Error> {
        let mut request = Request::post(url, body);
        request.headers = owned_headers(headers);
        request.timeout = timeout;
        text(self.send(&request)?)
    }
}

fn owned_headers(headers: &[(&str, &str)]) -> Vec<(String, String)> {
    headers
        .iter()
        .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
        .collect()
}

fn text(response: Response) -> Result<String, Error> {
    if response.ok() {
        Ok(response.body)
    } else {
        Err(Error::Http {
            status: response.status,
            body: response.body,
        })
    }
}

/// DNS resolution budget for every request. ureq defaults this to
/// no limit, so a dead resolver would hang a blocking call forever
/// when the caller set no whole-operation timeout.
pub const RESOLVE_TIMEOUT: Duration = Duration::from_secs(10);

/// Connection setup budget (socket, proxy negotiation, TLS) for
/// every request, for the same reason as [`RESOLVE_TIMEOUT`]. A
/// shorter per-request timeout still wins: ureq applies the
/// shortest applicable budget.
pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

/// Real transport over ureq. No proxy is read from the environment
/// and no cookies are kept, matching the renderer's credential-free
/// API calls; the only credential is an explicit `Authorization`
/// header the caller adds for its own server.
#[derive(Debug, Clone)]
pub struct UreqTransport {
    agent: ureq::Agent,
}

impl UreqTransport {
    pub fn new() -> Self {
        let config = ureq::Agent::config_builder()
            // fetch semantics: error statuses are responses.
            .http_status_as_error(false)
            // ureq reads a proxy from the environment by default;
            // the module contract above is that none is used, and
            // a SABR body carrying the PO token must never be
            // routed through an environment-named proxy.
            .proxy(None)
            .timeout_resolve(Some(RESOLVE_TIMEOUT))
            .timeout_connect(Some(CONNECT_TIMEOUT))
            .build();
        Self {
            agent: ureq::Agent::new_with_config(config),
        }
    }
}

impl UreqTransport {
    /// POST raw bytes and read the response body as bytes, refusing
    /// a body over `cap` bytes. Used by the SABR segment transport;
    /// error mapping matches [`Transport::send`].
    pub fn post_bytes_capped(
        &self,
        url: &str,
        headers: &[(&str, &str)],
        body: &[u8],
        timeout: Option<Duration>,
        cap: usize,
    ) -> Result<crate::sabr::BytesResponse, crate::sabr::Error> {
        let mut builder = self.agent.post(url);
        for (name, value) in headers {
            builder = builder.header(*name, *value);
        }
        // SABR bodies carry the PO token: never follow an HTTP
        // redirect past the caller's URL allowlist, and send no
        // automatic User-Agent beyond the caller's header allowlist
        // (an empty value disables ureq's auto header).
        let builder = builder
            .config()
            .timeout_global(timeout)
            .max_redirects(0)
            .user_agent("")
            .build();
        let mut response = builder.send(body).map_err(|error| {
            match map_ureq_error(error) {
                Error::Timeout => crate::sabr::Error::Timeout,
                Error::Http { status, .. } => crate::sabr::Error::Http { status },
                // ureq error text can embed the request URI (whose
                // query is session material) or a proxy URI; the
                // SABR error carries no such detail.
                _ => crate::sabr::Error::Network("network error".to_owned()),
            }
        })?;
        let status = response.status().as_u16();
        use std::io::Read as _;
        let mut bytes = Vec::new();
        response
            .body_mut()
            .as_reader()
            .take((cap as u64).saturating_add(1))
            .read_to_end(&mut bytes)
            .map_err(|_| crate::sabr::Error::Network("network error".to_owned()))?;
        if bytes.len() > cap {
            return Err(crate::sabr::Error::TooLarge);
        }
        Ok(crate::sabr::BytesResponse {
            status,
            body: bytes,
        })
    }
}

impl Default for UreqTransport {
    fn default() -> Self {
        Self::new()
    }
}

impl UreqTransport {
    fn exchange(&self, request: &Request) -> Result<ResponseWithHeaders, Error> {
        let result = match request.method {
            Method::Get => {
                let mut builder = self.agent.get(&request.url);
                for (name, value) in &request.headers {
                    builder = builder.header(name, value);
                }
                let mut config = builder.config().timeout_global(request.timeout);
                if !request.follow_redirects {
                    config = config.max_redirects(0);
                }
                config.build().call()
            }
            Method::Post => {
                let mut builder = self.agent.post(&request.url);
                for (name, value) in &request.headers {
                    builder = builder.header(name, value);
                }
                let mut config = builder.config().timeout_global(request.timeout);
                if !request.follow_redirects {
                    // A followed 307/308 re-sends the body; the
                    // attestation and Innertube bodies carry tokens
                    // that must not reach an unchecked Location.
                    config = config.max_redirects(0);
                }
                let builder = config.build();
                match &request.body {
                    Some(body) => builder.send(body.as_str()),
                    None => builder.send_empty(),
                }
            }
        };
        let mut response = result.map_err(map_ureq_error)?;
        let status = response.status().as_u16();
        // Header values are bytes on the wire; validators are
        // ASCII, and anything else is kept lossily rather than
        // dropped silently.
        let headers = response
            .headers()
            .iter()
            .map(|(name, value)| {
                (
                    name.as_str().to_owned(),
                    String::from_utf8_lossy(value.as_bytes()).into_owned(),
                )
            })
            .collect();
        let body = match request.max_body_bytes {
            Some(cap) => {
                // Read at most cap+1 bytes: the cap is enforced
                // while reading, so an over-cap body is refused
                // without first holding all of it (the attestation
                // caps were previously checked only afterwards).
                use std::io::Read as _;
                let mut bytes = Vec::new();
                response
                    .body_mut()
                    .as_reader()
                    .take((cap as u64).saturating_add(1))
                    .read_to_end(&mut bytes)
                    .map_err(|error| {
                        if error.kind() == std::io::ErrorKind::TimedOut {
                            Error::Timeout
                        } else {
                            Error::Network("network error".to_owned())
                        }
                    })?;
                if bytes.len() > cap {
                    return Err(Error::TooLarge);
                }
                String::from_utf8_lossy(&bytes).into_owned()
            }
            None => response
                .body_mut()
                .read_to_string()
                .map_err(map_ureq_error)?,
        };
        Ok(ResponseWithHeaders {
            response: Response { status, body },
            headers,
        })
    }
}

impl Transport for UreqTransport {
    fn send(&self, request: &Request) -> Result<Response, Error> {
        Ok(self.exchange(request)?.response)
    }

    fn send_with_headers(&self, request: &Request) -> Result<ResponseWithHeaders, Error> {
        self.exchange(request)
    }
}

fn map_ureq_error(error: ureq::Error) -> Error {
    match error {
        ureq::Error::Timeout(_) => Error::Timeout,
        // Unreachable with http_status_as_error(false), kept so a
        // config change cannot silently lose the status.
        ureq::Error::StatusCode(status) => Error::Http {
            status,
            body: String::new(),
        },
        // BadUri echoes the URL, which can carry credentials (the
        // Innertube `key` query parameter, a proxy userinfo); the
        // proxy and https-only errors embed URIs the same way,
        // and the remaining variants wrap io/protocol/TLS text
        // that can name the host or echo request material. Like
        // the attestation and SABR transports, no ureq text is
        // carried at all: only fixed labels.
        ureq::Error::BadUri(_) => Error::Network("bad URI".to_owned()),
        ureq::Error::RequireHttpsOnly(_) => Error::Network("https only".to_owned()),
        ureq::Error::ConnectProxyFailed(_) => Error::Network("proxy connection failed".to_owned()),
        _ => Error::Network("network error".to_owned()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::Mutex;
    use std::thread;

    #[derive(Default)]
    struct FakeTransport {
        responses: Mutex<VecDeque<Result<Response, Error>>>,
        requests: Mutex<Vec<Request>>,
    }

    impl FakeTransport {
        fn with(responses: Vec<Result<Response, Error>>) -> Self {
            Self {
                responses: Mutex::new(responses.into()),
                requests: Mutex::new(Vec::new()),
            }
        }
    }

    impl Transport for FakeTransport {
        fn send(&self, request: &Request) -> Result<Response, Error> {
            self.requests.lock().unwrap().push(request.clone());
            self.responses
                .lock()
                .unwrap()
                .pop_front()
                .expect("fake ran out of canned responses")
        }
    }

    fn response(status: u16, body: &str) -> Result<Response, Error> {
        Ok(Response {
            status,
            body: body.to_owned(),
        })
    }

    #[test]
    fn get_json_records_method_headers_and_timeout() {
        let fake = FakeTransport::with(vec![response(200, r#"{"title":"x"}"#)]);
        let value = fake
            .get_json(
                "https://instance.example/api/v1/videos/abc",
                &[("Authorization", "Basic secret")],
                Some(Duration::from_secs(5)),
            )
            .unwrap();
        assert_eq!(value["title"], "x");
        let requests = fake.requests.lock().unwrap();
        assert_eq!(requests[0].method, Method::Get);
        assert_eq!(
            requests[0].headers,
            vec![("Authorization".to_owned(), "Basic secret".to_owned())]
        );
        assert_eq!(requests[0].timeout, Some(Duration::from_secs(5)));
        assert_eq!(requests[0].body, None);
    }

    #[test]
    fn json_error_body_on_error_status_is_returned_like_source() {
        // invidiousAPICall returns the parsed JSON even when !ok;
        // the caller then reports its `error` field.
        let fake = FakeTransport::with(vec![response(404, r#"{"error":"Video unavailable"}"#)]);
        let value = fake.get_json("https://i.example/x", &[], None).unwrap();
        assert_eq!(value["error"], "Video unavailable");
    }

    #[test]
    fn non_json_error_body_maps_to_http_with_status_and_body() {
        let fake = FakeTransport::with(vec![response(503, "<html>down</html>")]);
        let error = fake.get_json("https://i.example/x", &[], None).unwrap_err();
        assert_eq!(
            error,
            Error::Http {
                status: 503,
                body: "<html>down</html>".to_owned()
            }
        );
        assert_eq!(error.status(), Some(503));
    }

    #[test]
    fn non_json_success_body_maps_to_invalid_json() {
        let fake = FakeTransport::with(vec![response(200, "<html>bot check</html>")]);
        let error = fake.get_json("https://i.example/x", &[], None).unwrap_err();
        assert!(matches!(error, Error::InvalidJson { status: 200, .. }));
    }

    #[test]
    fn post_json_serializes_body_and_sets_content_type_once() {
        let fake = FakeTransport::with(vec![response(200, "{}"), response(200, "{}")]);
        let body = serde_json::json!({"query": "cats"});
        fake.post_json("https://i.example/search", &body, &[], None)
            .unwrap();
        fake.post_json(
            "https://i.example/search",
            &body,
            &[("content-type", "application/json; charset=utf-8")],
            None,
        )
        .unwrap();
        let requests = fake.requests.lock().unwrap();
        assert_eq!(requests[0].method, Method::Post);
        assert_eq!(requests[0].body.as_deref(), Some(r#"{"query":"cats"}"#));
        assert_eq!(
            requests[0].headers,
            vec![("Content-Type".to_owned(), "application/json".to_owned())]
        );
        assert_eq!(requests[1].headers.len(), 1);
    }

    #[test]
    fn text_helpers_error_on_non_ok_and_pass_network_errors_through() {
        let fake = FakeTransport::with(vec![
            response(200, "<rss/>"),
            response(429, "slow down"),
            Err(Error::Network("connection refused".to_owned())),
        ]);
        assert_eq!(
            fake.get_text("https://i.example/feed", &[], None).unwrap(),
            "<rss/>"
        );
        assert_eq!(
            fake.post_text("https://i.example/x", "body", &[], None)
                .unwrap_err(),
            Error::Http {
                status: 429,
                body: "slow down".to_owned()
            }
        );
        assert_eq!(
            fake.get_text("https://i.example/feed", &[], None)
                .unwrap_err()
                .status(),
            None
        );
    }

    /// One-shot HTTP server on loopback; returns the base URL and a
    /// handle yielding the raw request it received.
    fn serve_once(status_line: &str, body: &str) -> (String, thread::JoinHandle<String>) {
        serve_once_headed(status_line, "", body)
    }

    fn serve_once_headed(
        status_line: &str,
        extra_headers: &str,
        body: &str,
    ) -> (String, thread::JoinHandle<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let reply = format!(
            "HTTP/1.1 {status_line}\r\n{extra_headers}Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        let handle = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            let mut raw = Vec::new();
            let mut chunk = [0u8; 1024];
            loop {
                let read = stream.read(&mut chunk).unwrap();
                if read == 0 {
                    break;
                }
                raw.extend_from_slice(&chunk[..read]);
                if request_complete(&raw) {
                    break;
                }
            }
            stream.write_all(reply.as_bytes()).unwrap();
            String::from_utf8_lossy(&raw).into_owned()
        });
        (url, handle)
    }

    fn request_complete(raw: &[u8]) -> bool {
        let text = String::from_utf8_lossy(raw);
        let Some((headers, body)) = text.split_once("\r\n\r\n") else {
            return false;
        };
        let content_length = headers
            .lines()
            .find_map(|line| {
                line.to_ascii_lowercase()
                    .strip_prefix("content-length:")
                    .and_then(|value| value.trim().parse::<usize>().ok())
            })
            .unwrap_or(0);
        body.len() >= content_length
    }

    #[test]
    fn ureq_get_sends_authorization_and_parses_json() {
        let (url, server) = serve_once("200 OK", r#"{"ok":true}"#);
        let transport = UreqTransport::new();
        let value = transport
            .get_json(
                &format!("{url}/api/v1/stats"),
                &[("Authorization", "Basic secret")],
                Some(Duration::from_secs(5)),
            )
            .unwrap();
        assert_eq!(value["ok"], true);
        let raw = server.join().unwrap().to_ascii_lowercase();
        assert!(raw.starts_with("get /api/v1/stats http/1.1"), "{raw}");
        assert!(raw.contains("authorization: basic secret"), "{raw}");
    }

    #[test]
    fn ureq_post_json_sends_body_and_content_type() {
        let (url, server) = serve_once("201 Created", r#"{"id":1}"#);
        let transport = UreqTransport::new();
        let value = transport
            .post_json(
                &format!("{url}/api/v1/auth/tokens"),
                &serde_json::json!({"scopes": ["GET:feed"]}),
                &[],
                Some(Duration::from_secs(5)),
            )
            .unwrap();
        assert_eq!(value["id"], 1);
        let raw = server.join().unwrap();
        assert!(
            raw.starts_with("POST /api/v1/auth/tokens HTTP/1.1"),
            "{raw}"
        );
        assert!(
            raw.to_ascii_lowercase()
                .contains("content-type: application/json"),
            "{raw}"
        );
        assert!(raw.ends_with(r#"{"scopes":["GET:feed"]}"#), "{raw}");
    }

    #[test]
    fn ureq_error_status_is_a_response_not_an_error() {
        let (url, server) = serve_once("503 Service Unavailable", "<html>down</html>");
        let transport = UreqTransport::new();
        let response = transport
            .send(&Request::get(format!("{url}/api/v1/stats")))
            .unwrap();
        assert_eq!(response.status, 503);
        assert!(!response.ok());
        assert_eq!(
            response.json().unwrap_err(),
            Error::Http {
                status: 503,
                body: "<html>down</html>".to_owned()
            }
        );
        server.join().unwrap();
    }

    #[test]
    fn ureq_conditional_request_round_trips_validators_and_304() {
        // First fetch: validators come back with the body.
        let (url, server) = serve_once_headed(
            "200 OK",
            "ETag: \"abc\"\r\nLast-Modified: Wed, 23 Dec 2026 00:00:00 GMT\r\n",
            "<feed/>",
        );
        let transport = UreqTransport::new();
        let headed = transport
            .send_with_headers(&Request::get(format!("{url}/feeds/videos.xml")))
            .unwrap();
        assert_eq!(headed.response.status, 200);
        assert_eq!(headed.response.body, "<feed/>");
        assert_eq!(headed.header("etag"), Some("\"abc\""));
        assert_eq!(
            headed.header("LAST-MODIFIED"),
            Some("Wed, 23 Dec 2026 00:00:00 GMT")
        );
        assert_eq!(headed.header("x-absent"), None);
        server.join().unwrap();

        // Conditional refresh: validators go out, 304 is a response
        // with an empty body, not an error.
        let (url, server) = serve_once_headed("304 Not Modified", "ETag: \"abc\"\r\n", "");
        let request = Request::get(format!("{url}/feeds/videos.xml"))
            .header("If-None-Match", "\"abc\"")
            .header("If-Modified-Since", "Wed, 23 Dec 2026 00:00:00 GMT");
        let headed = transport.send_with_headers(&request).unwrap();
        assert_eq!(headed.response.status, 304);
        assert!(!headed.response.ok());
        assert_eq!(headed.response.body, "");
        assert_eq!(headed.header("ETag"), Some("\"abc\""));
        let raw = server.join().unwrap().to_ascii_lowercase();
        assert!(raw.contains("if-none-match: \"abc\""), "{raw}");
        assert!(
            raw.contains("if-modified-since: wed, 23 dec 2026 00:00:00 gmt"),
            "{raw}"
        );
    }

    #[test]
    fn send_with_headers_defaults_to_no_headers() {
        // A transport that only implements `send` surfaces none.
        let fake = FakeTransport::with(vec![response(200, "ok")]);
        let headed = fake
            .send_with_headers(&Request::get("https://i.example/feed"))
            .unwrap();
        assert_eq!(headed.response.body, "ok");
        assert!(headed.headers.is_empty());
        assert_eq!(headed.header("etag"), None);
    }

    #[test]
    fn ureq_agent_bounds_dns_and_connect_phases() {
        // Without these, a request with no caller timeout hangs
        // forever on a dead resolver or an unresponsive address;
        // ureq's phase defaults are unlimited. Agent settings are
        // the defaults each request inherits, so a per-request
        // global timeout does not clear them.
        let transport = UreqTransport::new();
        let timeouts = transport.agent.config().timeouts();
        assert_eq!(timeouts.resolve, Some(RESOLVE_TIMEOUT));
        assert_eq!(timeouts.connect, Some(CONNECT_TIMEOUT));
        assert!(!RESOLVE_TIMEOUT.is_zero() && !CONNECT_TIMEOUT.is_zero());
    }

    #[test]
    fn ureq_agent_reads_no_proxy_from_the_environment() {
        // ureq's default config picks a proxy up from the
        // environment; this transport's contract is that none is
        // used, so a SABR body never routes through one.
        let transport = UreqTransport::new();
        assert!(transport.agent.config().proxy().is_none());
    }

    #[test]
    fn post_bytes_capped_refuses_redirect_and_over_cap_body() {
        let transport = UreqTransport::new();
        // A redirect is returned as the response, never followed
        // past the caller's allowlist: following this one would
        // fail to connect instead of answering 302.
        let (url, server) =
            serve_once_headed("302 Found", "Location: http://127.0.0.1:1/evil\r\n", "");
        let response = transport
            .post_bytes_capped(
                &format!("{url}/videoplayback?cpn=secret"),
                &crate::sabr::SABR_HEADERS,
                b"protobuf",
                Some(Duration::from_secs(5)),
                1024,
            )
            .unwrap();
        assert_eq!(response.status, 302);
        let raw = server.join().unwrap().to_ascii_lowercase();
        // Exactly the caller's headers: no automatic User-Agent,
        // no Cookie.
        assert!(!raw.contains("user-agent:"), "{raw}");
        assert!(!raw.contains("cookie:"), "{raw}");
        assert!(raw.contains("accept-encoding: identity"), "{raw}");
        assert!(raw.contains("accept: application/vnd.yt-ump"), "{raw}");

        // Exactly at the cap passes; one byte over is TooLarge.
        let (url, server) = serve_once("200 OK", "abcd");
        let response = transport
            .post_bytes_capped(&url, &[], b"", Some(Duration::from_secs(5)), 4)
            .unwrap();
        assert_eq!(response.body, b"abcd");
        server.join().unwrap();
        let (url, server) = serve_once("200 OK", "abcde");
        assert_eq!(
            transport.post_bytes_capped(&url, &[], b"", Some(Duration::from_secs(5)), 4),
            Err(crate::sabr::Error::TooLarge)
        );
        server.join().unwrap();

        // A transport failure carries no URI detail.
        let error = transport
            .post_bytes_capped(
                "http://127.0.0.1:1/videoplayback?cpn=secret",
                &[],
                b"",
                Some(Duration::from_secs(5)),
                4,
            )
            .unwrap_err();
        assert!(!error.to_string().contains("secret"), "{error}");
        assert!(!error.to_string().contains("127.0.0.1"), "{error}");
    }

    #[test]
    fn manual_redirects_and_body_cap_bind_at_the_transport() {
        let transport = UreqTransport::new();
        // Manual: the 302 is the response, never followed to the
        // dead Location (following it would fail to connect).
        // This is what makes attestation's Blocked detection and
        // the Rumble allowlist wrapper reachable in production.
        let (url, server) =
            serve_once_headed("302 Found", "Location: http://127.0.0.1:1/evil\r\n", "");
        let response = transport
            .send(&Request::get(format!("{url}/watch")).manual_redirects())
            .unwrap();
        assert_eq!(response.status, 302);
        server.join().unwrap();

        // Manual POST: a 307 must not re-send the token body to
        // the Location host; exactly one request is made.
        let (url, server) = serve_once_headed(
            "307 Temporary Redirect",
            "Location: http://127.0.0.1:1/evil\r\n",
            "",
        );
        let response = transport
            .send(
                &Request::post(format!("{url}/att/get"), "{\"eacrToken\":\"secret\"}")
                    .manual_redirects(),
            )
            .unwrap();
        assert_eq!(response.status, 307);
        let raw = server.join().unwrap();
        assert!(raw.contains("eacrToken"), "{raw}");

        // Default stays fetch-like: redirects are followed, so
        // RSS/Invidious callers that rely on it are unchanged.
        let (target, target_server) = serve_once("200 OK", "landed");
        let (url, server) =
            serve_once_headed("302 Found", &format!("Location: {target}/feed\r\n"), "");
        let response = transport
            .send(&Request::get(format!("{url}/feed")))
            .unwrap();
        assert_eq!(response.status, 200);
        assert_eq!(response.body, "landed");
        server.join().unwrap();
        target_server.join().unwrap();

        // Body cap: exactly at the cap passes, one byte over is
        // TooLarge with no status and no body carried.
        let (url, server) = serve_once("200 OK", "abcd");
        let response = transport
            .send(&Request::get(url).max_body_bytes(4))
            .unwrap();
        assert_eq!(response.body, "abcd");
        server.join().unwrap();
        let (url, server) = serve_once("200 OK", "abcde");
        let error = transport
            .send(&Request::get(url).max_body_bytes(4))
            .unwrap_err();
        assert_eq!(error, Error::TooLarge);
        assert_eq!(error.status(), None);
        server.join().unwrap();
    }

    #[test]
    fn ureq_error_text_and_debug_never_carry_request_material() {
        // Every ureq variant whose text can embed the request URL
        // (with its `key` query parameter), a proxy URI, or other
        // request material maps to a fixed label.
        let secret = "https://www.youtube.com/youtubei/v1/player?key=secret-key";
        for error in [
            ureq::Error::BadUri(secret.into()),
            ureq::Error::RequireHttpsOnly(secret.into()),
            ureq::Error::ConnectProxyFailed(secret.into()),
            ureq::Error::Io(std::io::Error::other(secret)),
            ureq::Error::Other(secret.into()),
        ] {
            let mapped = map_ureq_error(error);
            assert!(matches!(mapped, Error::Network(_)), "{mapped:?}");
            assert!(!mapped.to_string().contains("secret"), "{mapped}");
            assert!(!format!("{mapped:?}").contains("secret"), "{mapped:?}");
        }
        // Request/response/error Debug is redacted the same way:
        // URL query, credential header values, token body, and
        // response body/headers never print.
        let request = Request::post(
            secret,
            r#"{"serviceIntegrityDimensions":{"poToken":"secret-token"}}"#,
        )
        .header("Authorization", "Basic secret-credential")
        .header("X-Goog-Visitor-Id", "secret-visitor");
        let printed = format!("{request:?}");
        assert!(!printed.contains("secret"), "{printed}");
        assert!(printed.contains("Authorization"), "{printed}");
        let headed = ResponseWithHeaders {
            response: Response {
                status: 200,
                body: "secret-body".into(),
            },
            headers: vec![("Set-Cookie".into(), "secret-cookie".into())],
        };
        let printed = format!("{headed:?}");
        assert!(!printed.contains("secret"), "{printed}");
        assert!(printed.contains("200"), "{printed}");
        for error in [
            Error::Http {
                status: 403,
                body: "secret-body".into(),
            },
            Error::InvalidJson {
                status: 200,
                body: "secret-body".into(),
                message: "secret-message".into(),
            },
            Error::Network("secret-cause".into()),
        ] {
            let printed = format!("{error:?}");
            assert!(!printed.contains("secret"), "{printed}");
        }
    }

    #[test]
    fn ureq_timeout_maps_to_timeout_error() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/slow", listener.local_addr().unwrap());
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            thread::sleep(Duration::from_millis(500));
            let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\n{}");
        });
        let transport = UreqTransport::new();
        let error = transport
            .get_json(&url, &[], Some(Duration::from_millis(100)))
            .unwrap_err();
        assert_eq!(error, Error::Timeout);
        server.join().unwrap();
    }
}

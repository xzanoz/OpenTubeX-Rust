//! Local Innertube backend types and response parsing, phase 4/7 of the
//! Rust migration. This is the Rust side of the local API whose session
//! the JS side creates in `src/renderer/helpers/api/local.js`
//! (`createInnertube`) and whose bridge surface is documented in
//! `rust/bridge/README.md`.
//!
//! Boundary, decided 2026-12-22 and confirmed by the anonymous Node
//! harness run of 2026-12-23 (`rust/bridge/youtubei-harness.mjs`):
//!
//! Rust owns, here: request bodies for `/player` and `/search`, parsing
//! the raw (unparsed, `parse: false`) Innertube JSON into plain types,
//! and classifying what came back — direct format URLs, ciphered formats
//! awaiting decipher, or a SABR-only answer.
//!
//! The thin JS bridge keeps: session creation (visitor data, API key,
//! client build), retrieving the player script and deciphering with it
//! (signature cipher, `n` parameter, manifest and server-ABR URLs),
//! PO-token minting through BotGuard in an isolated webview, and running
//! the SABR protocol into Shaka. None of that is reimplemented here;
//! this module only carries the values across (`po_token`,
//! `signature_timestamp`, `server_abr_streaming_url`, and the raw
//! SABR document of init/index ranges beside it) and says which
//! bridge step a response still needs.
//!
//! The harness result this encodes: a public video answered playability
//! `OK` with 14 adaptive formats, 0 direct URLs, and a
//! `serverAbrStreamingUrl` — SABR-only without a PO token. Search
//! returned a page. The PO-token mint failed against a stub window
//! and then succeeded under jsdom (128-char token, attestation valid
//! 43100s; the token itself was not kept). Feeding a minted token
//! back is this module's side: [`PlayerRequest::with_po_token`] for
//! the next `/player` call, `pot` on direct format, manifest and
//! caption URLs, and [`VideoInfo::retry_with_po_token`] for whether
//! a re-request could change the answer at all.
//!
//! Transport is a local trait, like `invidious::Transport`: the bridge
//! `execute` can perform the POST, and [`HttpTransport`] performs it
//! directly over [`crate::http::Transport`] (ureq on native targets),
//! so a shell without the bridge session still reaches `/player` and
//! `/search`. The renderer side of the same wire shape (request spec
//! plus Invidious-shaped documents, with the Invidious fallback order)
//! lives in `opentubex-web`'s `data` module, which cannot depend on
//! this crate yet.

use std::fmt;

use serde_json::{json, Map, Value};

/// Innertube client identities the local API switches between
/// (`client_type` in `local.js`, per-call `client:` overrides).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClientKind {
    Web,
    VisionOs,
    YtMusic,
}

impl ClientKind {
    pub fn as_str(self) -> &'static str {
        match self {
            ClientKind::Web => "WEB",
            ClientKind::VisionOs => "VISIONOS",
            ClientKind::YtMusic => "YTMUSIC",
        }
    }
}

/// Request-field budgets for hand-built and bridge-supplied values.
/// The fields are public, so a struct literal bypasses the builders;
/// [`Client`] validates before either transport (the bridge one has
/// no total-body cap of its own, unlike [`HttpTransport`]), and the
/// `validate` methods are public for callers that build a body
/// themselves. Caps follow the shapes the app already accepts: the
/// shell/web client-version form, the shell's 256-byte videoId bound,
/// and short locale/client tokens; a search query gets room for a
/// long paste without letting a broken bridge copy megabytes into
/// every request.
const MAX_CLIENT_VERSION_BYTES: usize = 32;
const MAX_LOCALE_BYTES: usize = 32;
const MAX_VIDEO_ID_BYTES: usize = 256;
const MAX_QUERY_BYTES: usize = 4096;
const MAX_CAPTION_CLIENT_BYTES: usize = 64;

/// A required request field is missing, malformed, or over its cap.
/// The value itself is never echoed: it can be session-shaped.
fn invalid_request(field: &str) -> Error {
    Error::InvalidRequest(format!(
        "{field} is missing, malformed, or over its size cap"
    ))
}

/// The `context.client` block every Innertube request carries. The values
/// come from the bridge-created session (`getContext()`); Rust only
/// serializes them. `visitor_data` links requests to that session, so it
/// stays optional and is never invented here.
#[derive(Clone, PartialEq)]
pub struct ClientContext {
    pub client: ClientKind,
    pub client_version: String,
    /// Content language (`hl`), e.g. `"en"`.
    pub hl: String,
    /// Content region (`gl`), e.g. `"US"`.
    pub gl: String,
    pub visitor_data: Option<String>,
}

/// Redacted: visitor data links requests to the session, so
/// `Debug` reports only its presence, like the PO token on
/// [`PlayerRequest`].
impl fmt::Debug for ClientContext {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ClientContext")
            .field("client", &self.client)
            .field("client_version", &self.client_version)
            .field("hl", &self.hl)
            .field("gl", &self.gl)
            .field(
                "visitor_data",
                &self.visitor_data.as_ref().map(|_| "<redacted>"),
            )
            .finish()
    }
}

impl ClientContext {
    /// The session values are bridge products, but a hand-built or
    /// broken-bridge context must fail here instead of sending a
    /// malformed or unbounded `clientVersion`/`hl`/`gl` upstream.
    /// Surrounding whitespace is trimmed (a copy/paste artifact, as
    /// with tokens); the inside must be the token shape the shell
    /// and web crate already accept.
    pub fn validate(&self) -> Result<()> {
        let version = self.client_version.trim();
        let segments: Vec<&str> = version.split('.').collect();
        let version_ok = version.len() <= MAX_CLIENT_VERSION_BYTES
            && (2..=5).contains(&segments.len())
            && segments
                .iter()
                .all(|segment| !segment.is_empty() && segment.bytes().all(|b| b.is_ascii_digit()));
        if !version_ok {
            return Err(invalid_request("clientVersion"));
        }
        for (field, value) in [("hl", &self.hl), ("gl", &self.gl)] {
            let value = value.trim();
            let locale_ok = !value.is_empty()
                && value.len() <= MAX_LOCALE_BYTES
                && value
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_');
            if !locale_ok {
                return Err(invalid_request(field));
            }
        }
        Ok(())
    }

    pub fn to_json(&self) -> Value {
        let mut client = Map::new();
        client.insert("clientName".into(), json!(self.client.as_str()));
        // Trimmed, as validated, so the body and the version header
        // the transport derives from it cannot disagree on padding.
        client.insert("clientVersion".into(), json!(self.client_version.trim()));
        client.insert("hl".into(), json!(self.hl.trim()));
        client.insert("gl".into(), json!(self.gl.trim()));
        if let Some(visitor_data) = clean_token(self.visitor_data.as_deref()) {
            client.insert("visitorData".into(), json!(visitor_data));
        }
        json!({ "client": client })
    }
}

/// One `/player` request. `po_token` and `signature_timestamp` are
/// bridge products (BotGuard mint, retrieved player script); without a
/// PO token YouTube may answer SABR-only, which [`VideoInfo`] reports
/// instead of hiding.
#[derive(Clone, PartialEq)]
pub struct PlayerRequest {
    pub video_id: String,
    pub po_token: Option<String>,
    pub signature_timestamp: Option<u64>,
}

// The PO token is carried in the request body, never printed:
// `Debug` reports only its presence, like the SABR URL below.
impl fmt::Debug for PlayerRequest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PlayerRequest")
            .field("video_id", &self.video_id)
            .field("po_token", &self.po_token.as_ref().map(|_| "<redacted>"))
            .field("signature_timestamp", &self.signature_timestamp)
            .finish()
    }
}

impl PlayerRequest {
    pub fn new(video_id: impl Into<String>) -> Self {
        Self {
            video_id: video_id.into(),
            po_token: None,
            signature_timestamp: None,
        }
    }

    /// Feed a bridge-minted PO token back into the request (the step
    /// after a successful mint). An empty or whitespace-only token is
    /// no token: sending `poToken: ""` would claim attestation the
    /// request does not have.
    pub fn with_po_token(mut self, po_token: Option<String>) -> Self {
        self.po_token = clean_token(po_token.as_deref()).map(str::to_owned);
        self
    }

    pub fn with_signature_timestamp(mut self, signature_timestamp: Option<u64>) -> Self {
        self.signature_timestamp = signature_timestamp.filter(|stamp| *stamp > 0);
        self
    }

    pub fn has_po_token(&self) -> bool {
        clean_token(self.po_token.as_deref()).is_some()
    }

    /// A real video ID is 11 token characters; the bound matches
    /// the shell's `/next` check. Without it the bridge transport
    /// would carry an unbounded ID the HTTP transport's total-body
    /// cap alone used to catch.
    pub fn validate(&self) -> Result<()> {
        let id_ok = !self.video_id.is_empty()
            && self.video_id.len() <= MAX_VIDEO_ID_BYTES
            && !self
                .video_id
                .chars()
                .any(|c| c.is_whitespace() || c.is_control());
        if id_ok {
            Ok(())
        } else {
            Err(invalid_request("videoId"))
        }
    }

    pub fn endpoint(&self) -> &'static str {
        "/player"
    }

    pub fn body(&self, context: &ClientContext) -> Value {
        let mut body = Map::new();
        body.insert("context".into(), context.to_json());
        body.insert("videoId".into(), json!(self.video_id));
        // Same checks local.js passes on every /player execute.
        body.insert("racyCheckOk".into(), json!(true));
        body.insert("contentCheckOk".into(), json!(true));
        // Fields are public, so normalize here too, not only in the
        // builders: a direct struct literal must not send an empty
        // token or a zero timestamp either.
        if let Some(signature_timestamp) = self.signature_timestamp.filter(|stamp| *stamp > 0) {
            body.insert(
                "playbackContext".into(),
                json!({ "contentPlaybackContext": {
                    "signatureTimestamp": signature_timestamp
                } }),
            );
        }
        if let Some(po_token) = clean_token(self.po_token.as_deref()) {
            body.insert(
                "serviceIntegrityDimensions".into(),
                json!({ "poToken": po_token }),
            );
        }
        Value::Object(body)
    }
}

/// One `/search` request. `params` is the opaque encoded filter string
/// youtubei.js builds from the filter set; Rust carries it, the bridge
/// (or a future Rust encoder) produces it. A continuation request
/// carries only the token, no query or params.
#[derive(Clone, PartialEq)]
pub struct SearchRequest {
    pub query: String,
    pub params: Option<String>,
    pub continuation: Option<String>,
}

/// Redacted: `params` and the continuation token are opaque
/// session-shaped values, so `Debug` reports only their presence.
impl fmt::Debug for SearchRequest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SearchRequest")
            .field("query", &self.query)
            .field("params", &self.params.as_ref().map(|_| "<redacted>"))
            .field(
                "continuation",
                &self.continuation.as_ref().map(|_| "<redacted>"),
            )
            .finish()
    }
}

impl SearchRequest {
    pub fn new(query: impl Into<String>) -> Self {
        Self {
            query: query.into(),
            params: None,
            continuation: None,
        }
    }

    pub fn continuation(token: impl Into<String>) -> Self {
        Self {
            query: String::new(),
            params: None,
            continuation: Some(token.into()),
        }
    }

    pub fn endpoint(&self) -> &'static str {
        "/search"
    }

    /// Only the query that would actually be sent is bounded: a
    /// continuation request carries no query, so a stale oversized
    /// field beside a valid token is not an error. An empty query
    /// stays allowed, as before; only its size is capped.
    pub fn validate(&self) -> Result<()> {
        if clean_token(self.continuation.as_deref()).is_none() && self.query.len() > MAX_QUERY_BYTES
        {
            Err(invalid_request("query"))
        } else {
            Ok(())
        }
    }

    pub fn body(&self, context: &ClientContext) -> Value {
        let mut body = Map::new();
        body.insert("context".into(), context.to_json());
        // A blank or over-cap continuation is no continuation:
        // sending `continuation: ""` asks for a page that does
        // not exist instead of the query page. Same for params.
        if let Some(continuation) = clean_token(self.continuation.as_deref()) {
            body.insert("continuation".into(), json!(continuation));
        } else {
            body.insert("query".into(), json!(self.query));
            if let Some(params) = clean_token(self.params.as_deref()) {
                body.insert("params".into(), json!(params));
            }
        }
        Value::Object(body)
    }
}

/// Performs one Innertube POST and returns the raw response JSON. The
/// bridge's `execute(endpoint, payload)` is the production impl; tests
/// use a fake, so nothing here calls the network.
pub trait Transport {
    fn post_json(&self, endpoint: &str, body: &Value) -> Result<Value>;
}

#[derive(Debug, Clone, PartialEq)]
pub enum Error {
    /// A required request field is missing, malformed, or over
    /// its size cap; nothing was sent. The message names the
    /// field, never its value.
    InvalidRequest(String),
    /// The transport itself failed (network, bridge rejection).
    Transport(String),
    /// Innertube answered with its `{ error: { code, message, status } }`
    /// shape instead of a payload.
    Api {
        code: Option<u64>,
        message: String,
        status: Option<String>,
        /// `Retry-After` delta-seconds the HTTP layer sent, when it
        /// sent one; `None` from the bridge transport, which returns
        /// only the JSON body, and for the HTTP-date form.
        retry_after: Option<std::time::Duration>,
    },
    /// JSON arrived but is not the response shape this module parses.
    InvalidResponse(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::InvalidRequest(message) => {
                write!(f, "invalid Innertube request: {message}")
            }
            Error::Transport(message) => write!(f, "Innertube transport failed: {message}"),
            Error::Api { message, .. } => write!(f, "Innertube error: {message}"),
            Error::InvalidResponse(message) => {
                write!(f, "unexpected Innertube response: {message}")
            }
        }
    }
}

impl std::error::Error for Error {}

impl Error {
    /// How long to wait before retrying this same backend, or
    /// `None` when waiting cannot change the answer. `attempt` is
    /// the retries already made (0 after the first failure); at
    /// most [`MAX_RETRY_ATTEMPTS`] retries, so a caller looping on
    /// this alone still stops. Transport failures and
    /// rate-limit/server API errors back off exponentially
    /// (1s, 2s, 4s), honoring a server `Retry-After` over the
    /// computed delay. Auth, quota-without-`RESOURCE_EXHAUSTED`,
    /// invalid-argument and not-found errors are final here (the
    /// other backend is [`Error::retryable_on_other_backend`]'s
    /// question), and an unparseable shape will not parse better
    /// after a wait.
    pub fn retry_delay(&self, attempt: u32) -> Option<std::time::Duration> {
        if attempt >= MAX_RETRY_ATTEMPTS {
            return None;
        }
        let backoff = std::time::Duration::from_secs(1u64 << attempt);
        match self {
            Error::Transport(_) => Some(backoff),
            // Waiting does not fix a malformed field or an
            // unparseable shape.
            Error::InvalidRequest(_) | Error::InvalidResponse(_) => None,
            Error::Api {
                code,
                status,
                retry_after,
                ..
            } => {
                let transient = matches!(code, Some(408 | 429 | 500..=599))
                    || matches!(
                        status.as_deref(),
                        Some(
                            "RESOURCE_EXHAUSTED"
                                | "UNAVAILABLE"
                                | "DEADLINE_EXCEEDED"
                                | "ABORTED"
                                | "INTERNAL"
                        )
                    );
                // A hostile or broken Retry-After must not park
                // the caller for years; backoff caps at 4s.
                transient.then(|| {
                    retry_after
                        .unwrap_or(backoff)
                        .min(std::time::Duration::from_secs(60))
                })
            }
        }
    }

    /// Whether retrying on the other backend could change the
    /// answer: the `canFallBack` decision of `fallback.js` ("false
    /// for errors the other API would repeat"), mirroring
    /// `invidious::is_failed_channel_lookup`. Transport and
    /// unparseable answers never reached a verdict, and
    /// auth/quota/rate-limit/server API errors are this backend's
    /// own, so the other backend may still answer. A 400/404 API
    /// error indicts the request or the target itself and would
    /// repeat anywhere, so it is final, as is a locally rejected
    /// request field. Cancellation is the caller's signal, not
    /// an `Error`, and never falls back.
    pub fn retryable_on_other_backend(&self) -> bool {
        match self {
            Error::InvalidRequest(_) => false,
            Error::Transport(_) | Error::InvalidResponse(_) => true,
            Error::Api { code, status, .. } => {
                !matches!(code, Some(400 | 404))
                    && !matches!(status.as_deref(), Some("INVALID_ARGUMENT" | "NOT_FOUND"))
            }
        }
    }
}

/// Same-backend retries [`Error::retry_delay`] will ever advise.
pub const MAX_RETRY_ATTEMPTS: u32 = 3;

pub type Result<T> = std::result::Result<T, Error>;

/// The local backend: a session context plus a transport. Parsing and
/// classification are pure functions below; this only joins them.
pub struct Client<T: Transport> {
    transport: T,
    context: ClientContext,
}

impl<T: Transport> Client<T> {
    pub fn new(transport: T, context: ClientContext) -> Self {
        Self { transport, context }
    }

    pub fn video_info(&self, request: &PlayerRequest) -> Result<VideoInfo> {
        // Validated before either transport: the bridge path has
        // no total-body cap, so the field caps are its only bound.
        self.context.validate()?;
        request.validate()?;
        let raw = self
            .transport
            .post_json(request.endpoint(), &request.body(&self.context))?;
        parse_player_response(&raw)
    }

    pub fn search(&self, request: &SearchRequest) -> Result<SearchPage> {
        self.context.validate()?;
        request.validate()?;
        let raw = self
            .transport
            .post_json(request.endpoint(), &request.body(&self.context))?;
        parse_search_response(&raw)
    }
}

/// Innertube API root the JS local API posts to
/// (`https://www.youtube.com/youtubei/v1/player?...` in `local.js`).
pub const INNERTUBE_BASE_URL: &str = "https://www.youtube.com/youtubei/v1";

/// Transport budgets for [`HttpTransport`]. The shell caps its own
/// Innertube calls tighter (256 KiB request, 30 s); these bounds keep
/// a direct `ureq_client` caller from hanging on a dead peer, posting
/// an unbounded body (search query, continuation, PO token), or
/// buffering an unbounded answer before it is parsed. A player or
/// search answer is well under the response cap; the request cap
/// leaves room for a long continuation token.
const MAX_REQUEST_BYTES: usize = 1024 * 1024;
const MAX_RESPONSE_BYTES: usize = 8 * 1024 * 1024;
const DEFAULT_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(30);
const MAX_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(60);

/// Parser budgets for one player/search answer. Real answers carry
/// tens of formats, a handful of caption tracks and thumbnails, and
/// one page of search items; the caps only bite on a hostile or
/// broken answer, whose arrays would otherwise be cloned whole into
/// the renderer. The search walk also bounds depth and node count:
/// a bridge-built `Value` never passed serde_json's own recursion
/// limit, so nesting alone must not overflow the stack.
const MAX_FORMATS: usize = 1024;
const MAX_CAPTION_TRACKS: usize = 256;
const MAX_THUMBNAILS: usize = 32;
const MAX_SEARCH_ITEMS: usize = 500;
const MAX_SEARCH_DEPTH: usize = 64;
const MAX_SEARCH_NODES: usize = 100_000;
const MAX_TEXT_BYTES: usize = 16 * 1024;
/// Longest single string field cloned out of a response. URLs,
/// ciphers, descriptions and continuation tokens are all far
/// under this; a longer value is dropped, not truncated, so a
/// cut URL or token never poses as the real one.
const MAX_FIELD_BYTES: usize = 64 * 1024;

/// Real transport: one POST per request over [`crate::http::Transport`]
/// (ureq native; a shell can supply its own). The session values stay
/// the bridge's: `api_key` is the session's `INNERTUBE_API_KEY` when it
/// has one (the endpoint also answers without it), and the client
/// name/version plus visitor data are read back out of the request
/// body's `context.client`, so headers and body cannot disagree.
/// `client_name_id` overrides the numeric `X-Youtube-Client-Name`
/// header; without it only `WEB` (`"1"`, as the player bridge sends)
/// is known here and other clients send no such header rather than a
/// guessed ID.
pub struct HttpTransport<T: crate::http::Transport> {
    inner: T,
    base_url: String,
    api_key: Option<String>,
    client_name_id: Option<String>,
    timeout: Option<std::time::Duration>,
}

impl<T: crate::http::Transport> HttpTransport<T> {
    pub fn new(inner: T) -> Self {
        Self {
            inner,
            base_url: INNERTUBE_BASE_URL.to_owned(),
            api_key: None,
            client_name_id: None,
            timeout: Some(DEFAULT_TIMEOUT),
        }
    }

    /// Session API key, sent as the `key` query parameter like
    /// youtubei.js does. Empty clears it. The key is percent-encoded
    /// into the query, so only its length needs a bound.
    pub fn api_key(mut self, api_key: Option<String>) -> Self {
        self.api_key = api_key.filter(|key| !key.is_empty() && key.len() <= 512);
        self
    }

    /// Numeric `X-Youtube-Client-Name` id; anything that is not a
    /// short digit string is dropped rather than sent as a header.
    pub fn client_name_id(mut self, id: Option<String>) -> Self {
        self.client_name_id = id.filter(|id| {
            !id.is_empty() && id.len() <= 8 && id.bytes().all(|byte| byte.is_ascii_digit())
        });
        self
    }

    /// Whole-operation budget. `None` and zero mean the default,
    /// not "wait forever": a blocking transport with no deadline
    /// hangs the caller on a dead peer. Longer budgets clamp.
    pub fn timeout(mut self, timeout: Option<std::time::Duration>) -> Self {
        self.timeout = Some(match timeout {
            Some(timeout) if !timeout.is_zero() => timeout.min(MAX_TIMEOUT),
            _ => DEFAULT_TIMEOUT,
        });
        self
    }

    /// Point at another Innertube root (tests use loopback).
    pub fn base_url(mut self, base_url: impl Into<String>) -> Self {
        self.base_url = base_url.into().trim_end_matches('/').to_owned();
        self
    }

    fn url(&self, endpoint: &str) -> Result<String> {
        validate_base_url(&self.base_url)?;
        // Endpoints are this module's own ("/player", "/search");
        // anything else is a caller bug, not a URL to guess at.
        if !endpoint.starts_with('/')
            || endpoint.starts_with("//")
            || endpoint.contains(['?', '#', ' ', '\\'])
            || endpoint.contains("..")
            || endpoint.chars().any(char::is_control)
        {
            // Never echo the endpoint: a rejected one can carry a
            // query string with the session key in it.
            return Err(Error::Transport("bad Innertube endpoint".into()));
        }
        let mut url = format!("{}{endpoint}?prettyPrint=false&alt=json", self.base_url);
        if let Some(api_key) = &self.api_key {
            url.push_str("&key=");
            url.push_str(&percent_encode(api_key));
        }
        Ok(url)
    }
}

impl<T: crate::http::Transport> Transport for HttpTransport<T> {
    fn post_json(&self, endpoint: &str, body: &Value) -> Result<Value> {
        let client = body
            .get("context")
            .and_then(|context| context.get("client"));
        let mut headers: Vec<(String, String)> = vec![
            ("Accept".into(), "*/*".into()),
            ("Content-Type".into(), "application/json".into()),
        ];
        let name_id = self.client_name_id.clone().or_else(|| {
            client
                .and_then(|client| str_field(client, "clientName"))
                .filter(|name| name == "WEB")
                .map(|_| "1".to_owned())
        });
        if let Some(name_id) = name_id {
            headers.push(("X-Youtube-Client-Name".into(), name_id));
        }
        // Header values come out of the request body, which a
        // renderer or bridge can shape: only short visible-ASCII
        // tokens ride as headers, so a CRLF or an oversized value
        // is dropped instead of reaching the wire (or the HTTP
        // library's header parser).
        if let Some(version) = header_token(
            client.and_then(|client| str_field(client, "clientVersion")),
            64,
        ) {
            headers.push(("X-Youtube-Client-Version".into(), version));
        }
        if let Some(visitor) = header_token(
            client.and_then(|client| str_field(client, "visitorData")),
            8 * 1024,
        ) {
            headers.push(("X-Goog-Visitor-Id".into(), visitor));
        }
        let serialized = body.to_string();
        if serialized.len() > MAX_REQUEST_BYTES {
            return Err(Error::Transport(format!(
                "Innertube request over {MAX_REQUEST_BYTES} bytes"
            )));
        }
        // Manual redirects: the player body can carry a PO token,
        // and a followed 307/308 would re-send it to an unchecked
        // Location host.
        let mut request =
            crate::http::Request::post(self.url(endpoint)?, serialized).manual_redirects();
        request.headers = headers;
        request.timeout = self.timeout;
        request.max_body_bytes = Some(MAX_RESPONSE_BYTES);
        // Fetch semantics from http::Transport: a JSON body comes
        // back whatever the status. An Innertube `{error}` payload
        // is classified here, not by the parsers, so the
        // `Retry-After` header survives into the structured error;
        // the bridge transport still hands the raw payload to the
        // parsers, which classify it without a header. A non-JSON
        // error status (rate-limit or proxy page) keeps its HTTP
        // code instead of flattening into a transport string, so
        // 404 stays final and 429 keeps its backoff.
        let response = self
            .inner
            .send_with_headers(&request)
            .map_err(transport_error)?;
        let retry_after = response.header("Retry-After").and_then(parse_retry_after);
        match response.response.json() {
            Ok(raw) => match api_error(&raw, retry_after) {
                Some(error) => Err(error),
                None => Ok(raw),
            },
            Err(crate::http::Error::Http { status, .. }) => Err(Error::Api {
                code: Some(u64::from(status)),
                message: format!("HTTP {status} with a non-JSON response"),
                status: None,
                retry_after,
            }),
            Err(error) => Err(transport_error(error)),
        }
    }
}

/// A transport failure, sanitized like the attestation and SABR
/// transports: the underlying message can embed the request URL,
/// whose query carries the session `key`, or a response body, so
/// only a fixed label (and an HTTP status, which is safe) is
/// carried. A non-JSON success body stays `InvalidResponse`, as
/// before, without the parser's message.
fn transport_error(error: crate::http::Error) -> Error {
    match error {
        crate::http::Error::Timeout => Error::Transport("request timed out".into()),
        crate::http::Error::TooLarge => {
            Error::Transport("response body exceeds the size limit".into())
        }
        crate::http::Error::Http { status, .. } => Error::Transport(format!("HTTP {status}")),
        crate::http::Error::InvalidJson { .. } => {
            Error::InvalidResponse("non-JSON response".into())
        }
        crate::http::Error::Network(_) => Error::Transport("network error".into()),
    }
}

/// The native client: ureq transport plus a session context. This is
/// the whole wiring a Tauri shell needs for player/search; decipher,
/// PO token and SABR stay bridge work (see module docs).
pub fn ureq_client(
    context: ClientContext,
    api_key: Option<String>,
) -> Client<HttpTransport<crate::http::UreqTransport>> {
    Client::new(
        HttpTransport::new(crate::http::UreqTransport::new()).api_key(api_key),
        context,
    )
}

/// Longest bridge token worth sending. Real PO tokens and visitor
/// data are a few hundred bytes; the cap stops a broken bridge
/// value from being copied into every stream/manifest/caption URL
/// (the request-body cap alone does not bound those).
const MAX_TOKEN_BYTES: usize = 16 * 1024;

/// A bridge value worth sending: present, not blank, and within
/// [`MAX_TOKEN_BYTES`]. Tokens are opaque, so only surrounding
/// whitespace (a copy/paste artifact) is trimmed; the inside is
/// never touched.
fn clean_token(value: Option<&str>) -> Option<&str> {
    value
        .map(str::trim)
        .filter(|text| !text.is_empty() && text.len() <= MAX_TOKEN_BYTES)
}

/// Whether a stream/manifest/caption URL may carry the PO token
/// as `pot`: https on a googlevideo/youtube host, no userinfo,
/// no non-443 port. These URLs come from the player response or
/// the bridge decipher, so a hostile or broken one must not
/// receive the token the way an unchecked SABR redirect would
/// (see `sabr::validate_sabr_url`); the URL itself is returned
/// unchanged, only the token is withheld.
fn po_token_target(url: &str) -> bool {
    if url
        .bytes()
        .any(|byte| byte <= b' ' || byte == b'\\' || byte == 0x7f)
    {
        return false;
    }
    let Some(rest) = url
        .get(..8)
        .filter(|scheme| scheme.eq_ignore_ascii_case("https://"))
        .map(|_| &url[8..])
    else {
        return false;
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    if authority.is_empty() || authority.contains('@') || authority.contains('[') {
        return false;
    }
    let (host, port) = match authority.rsplit_once(':') {
        Some((host, port)) => (host, Some(port)),
        None => (authority, None),
    };
    if port.is_some_and(|port| port != "443") || host.len() > 253 {
        return false;
    }
    let host = host.to_ascii_lowercase();
    host.split('.').all(|label| {
        !label.is_empty()
            && label.len() <= 63
            && !label.starts_with('-')
            && !label.ends_with('-')
            && label
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
    }) && ["googlevideo.com", "youtube.com", "youtube-nocookie.com"]
        .iter()
        .any(|domain| host == *domain || host.ends_with(&format!(".{domain}")))
}

/// Set or remove query parameters on a stream/caption/manifest URL,
/// mirroring `URLSearchParams.set/delete` in `local.js`: existing
/// parameters keep their order and encoding, a replaced key keeps its
/// first position, new keys append, and the fragment stays last.
/// `None` removes the key. Values are percent-encoded on the way in.
fn with_query_params(url: &str, params: &[(&str, Option<&str>)]) -> String {
    let (base, fragment) = match url.split_once('#') {
        Some((base, fragment)) => (base, Some(fragment)),
        None => (url, None),
    };
    let (path, query) = match base.split_once('?') {
        Some((path, query)) => (path, query),
        None => (base, ""),
    };
    let mut pairs: Vec<(String, Option<String>)> = query
        .split('&')
        .filter(|pair| !pair.is_empty())
        .map(|pair| match pair.split_once('=') {
            Some((key, value)) => (key.to_owned(), Some(value.to_owned())),
            None => (pair.to_owned(), None),
        })
        .collect();
    for (key, value) in params {
        let first = pairs.iter().position(|(existing, _)| existing == key);
        pairs.retain(|(existing, _)| existing != key);
        if let Some(value) = value {
            let pair = ((*key).to_owned(), Some(percent_encode(value)));
            match first {
                Some(index) => pairs.insert(index.min(pairs.len()), pair),
                None => pairs.push(pair),
            }
        }
    }
    let mut out = path.to_owned();
    if !pairs.is_empty() {
        out.push('?');
        out.push_str(
            &pairs
                .iter()
                .map(|(key, value)| match value {
                    Some(value) => format!("{key}={value}"),
                    None => key.clone(),
                })
                .collect::<Vec<_>>()
                .join("&"),
        );
    }
    if let Some(fragment) = fragment {
        out.push('#');
        out.push_str(fragment);
    }
    out
}

fn percent_encode(value: &str) -> String {
    let mut encoded = String::with_capacity(value.len());
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                encoded.push(byte as char)
            }
            _ => encoded.push_str(&format!("%{byte:02X}")),
        }
    }
    encoded
}

/// A body-derived header value worth sending: present, within
/// `max` bytes, and visible ASCII only (no spaces, controls, or
/// CRLF). Client versions and visitor data are such tokens.
fn header_token(value: Option<String>, max: usize) -> Option<String> {
    value.filter(|text| {
        !text.is_empty()
            && text.len() <= max
            && text.bytes().all(|byte| (0x21..=0x7e).contains(&byte))
    })
}

/// The Innertube root must be https, or http on loopback for tests:
/// the request body can carry a PO token, so a plaintext or
/// credential-bearing root must never receive it. No userinfo,
/// query, fragment, or dot segments; the error never echoes the
/// URL, which may itself carry credentials.
fn validate_base_url(base_url: &str) -> Result<()> {
    let bad = || Error::Transport("bad Innertube base URL".into());
    if base_url.is_empty()
        || base_url.len() > 2048
        || base_url.contains(['?', '#', ' ', '\\'])
        || base_url.contains("..")
        || base_url.chars().any(char::is_control)
    {
        return Err(bad());
    }
    let (https, rest) = match base_url.strip_prefix("https://") {
        Some(rest) => (true, rest),
        None => (false, base_url.strip_prefix("http://").ok_or_else(bad)?),
    };
    let authority = rest.split('/').next().unwrap_or_default();
    if authority.is_empty() || authority.contains('@') {
        return Err(bad());
    }
    // Host and optional port judged separately: `[::1]evil`, a
    // non-numeric or out-of-range port, and empty DNS labels
    // must not slip past on the strength of a loopback prefix.
    let (host, port) = if let Some(bracketed) = authority.strip_prefix('[') {
        let (host, tail) = bracketed.split_once(']').ok_or_else(bad)?;
        let port = match tail {
            "" => None,
            _ => Some(tail.strip_prefix(':').ok_or_else(bad)?),
        };
        (host, port)
    } else {
        match authority.rsplit_once(':') {
            Some((host, port)) => (host, Some(port)),
            None => (authority, None),
        }
    };
    let host_ok = if host.contains(':') {
        // Only a bracketed IPv6 literal reaches here with colons.
        authority.starts_with('[')
            && host
                .bytes()
                .all(|byte| byte.is_ascii_hexdigit() || byte == b':')
    } else {
        !host.is_empty()
            && host.split('.').all(|label| {
                !label.is_empty()
                    && label.len() <= 63
                    && !label.starts_with('-')
                    && !label.ends_with('-')
                    && label
                        .bytes()
                        .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
            })
    };
    let port_ok = port.is_none_or(|port| {
        !port.is_empty()
            && port.bytes().all(|byte| byte.is_ascii_digit())
            && port.parse::<u32>().is_ok_and(|port| port <= 65_535)
    });
    if !host_ok || !port_ok {
        return Err(bad());
    }
    if !https && !matches!(host, "localhost" | "127.0.0.1" | "::1") {
        return Err(bad());
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq)]
pub struct Playability {
    /// Raw status string: `OK`, `LOGIN_REQUIRED`, `UNPLAYABLE`, ...
    pub status: String,
    pub reason: Option<String>,
    /// `desktopLegacyAgeGateReason`: nonzero on age-restricted
    /// answers whatever language `reason` is in, which is how
    /// `local.js` recognizes them beside the English reason text.
    pub desktop_legacy_age_gate_reason: Option<u64>,
}

/// What a playability answer actually asks for. `LOGIN_REQUIRED`
/// alone does not say: the bot check wants attestation, an age
/// restriction wants a signed-in account, and a private video
/// wants its owner; retrying all three with a PO token loops on
/// the last two. Raw `status`/`reason` stay on [`Playability`]
/// for anything this does not name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlayabilityClass {
    Ok,
    /// `LOGIN_REQUIRED` with a "not a bot" reason: attestation
    /// (PO token) or a different client may clear it.
    BotCheck,
    /// Age-restricted: only a signed-in account clears it.
    AgeRestricted,
    /// Any other `LOGIN_REQUIRED` (private, members-only, ...):
    /// a PO token is not a sign-in.
    LoginRequired,
    Unplayable,
    /// `ERROR`, `LIVE_STREAM_OFFLINE`, an empty or future status.
    Other,
}

impl Playability {
    pub fn is_ok(&self) -> bool {
        self.status == "OK"
    }

    pub fn is_login_required(&self) -> bool {
        self.status == "LOGIN_REQUIRED"
    }

    pub fn class(&self) -> PlayabilityClass {
        if self.is_ok() {
            return PlayabilityClass::Ok;
        }
        let age_restricted = matches!(self.status.as_str(), "LOGIN_REQUIRED" | "UNPLAYABLE")
            && (self.reason.as_deref() == Some("Sign in to confirm your age")
                || self
                    .desktop_legacy_age_gate_reason
                    .is_some_and(|gate| gate > 0));
        if age_restricted {
            return PlayabilityClass::AgeRestricted;
        }
        if self.is_login_required() {
            let bot_check = self
                .reason
                .as_deref()
                .is_some_and(|reason| reason.to_ascii_lowercase().contains("not a bot"));
            return if bot_check {
                PlayabilityClass::BotCheck
            } else {
                PlayabilityClass::LoginRequired
            };
        }
        if self.status == "UNPLAYABLE" {
            return PlayabilityClass::Unplayable;
        }
        PlayabilityClass::Other
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Thumbnail {
    pub url: String,
    pub width: Option<u64>,
    pub height: Option<u64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct VideoDetails {
    pub video_id: String,
    pub title: String,
    pub author: String,
    pub channel_id: String,
    pub length_seconds: Option<u64>,
    pub view_count: Option<u64>,
    pub is_live: bool,
    pub short_description: Option<String>,
    pub thumbnails: Vec<Thumbnail>,
}

/// Where a format's stream address stands. `Ciphered` and the manifest
/// URLs are bridge decipher work; `Absent` on every format plus a
/// server-ABR URL is the SABR-only answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FormatUrl {
    Direct,
    Ciphered,
    Absent,
}

#[derive(Clone, PartialEq)]
pub struct Format {
    pub itag: u64,
    pub mime_type: String,
    pub bitrate: Option<u64>,
    pub width: Option<u64>,
    pub height: Option<u64>,
    pub fps: Option<u64>,
    pub quality_label: Option<String>,
    pub audio_quality: Option<String>,
    pub approx_duration_ms: Option<u64>,
    /// `targetDurationSec`: nominal segment duration, present on
    /// live/post-live formats (youtubei.js `Format.target_duration_sec`).
    /// Only a finite positive value is kept; anything else cannot
    /// pace segment references.
    pub target_duration_sec: Option<f64>,
    pub content_length: Option<u64>,
    pub url: Option<String>,
    pub signature_cipher: Option<String>,
}

/// Redacted: the direct URL carries signed query parameters and
/// the cipher is the material that produces one, so `Debug`
/// reports only their presence.
impl fmt::Debug for Format {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Format")
            .field("itag", &self.itag)
            .field("mime_type", &self.mime_type)
            .field("bitrate", &self.bitrate)
            .field("width", &self.width)
            .field("height", &self.height)
            .field("fps", &self.fps)
            .field("quality_label", &self.quality_label)
            .field("audio_quality", &self.audio_quality)
            .field("approx_duration_ms", &self.approx_duration_ms)
            .field("target_duration_sec", &self.target_duration_sec)
            .field("content_length", &self.content_length)
            .field("url", &self.url.as_ref().map(|_| "<redacted>"))
            .field(
                "signature_cipher",
                &self.signature_cipher.as_ref().map(|_| "<redacted>"),
            )
            .finish()
    }
}

impl Format {
    pub fn url_state(&self) -> FormatUrl {
        if self.url.is_some() {
            FormatUrl::Direct
        } else if self.signature_cipher.is_some() {
            FormatUrl::Ciphered
        } else {
            FormatUrl::Absent
        }
    }

    /// Direct URL with the PO token attached as `pot`, as `local.js`
    /// does for deciphered legacy formats. `None` when this format has
    /// no direct URL to attach it to; a blank token leaves the URL
    /// unchanged rather than claiming attestation.
    pub fn url_with_po_token(&self, po_token: Option<&str>) -> Option<String> {
        let url = self.url.as_ref()?;
        Some(
            match clean_token(po_token).filter(|_| po_token_target(url)) {
                Some(token) => with_query_params(url, &[("pot", Some(token))]),
                None => url.clone(),
            },
        )
    }

    pub fn is_audio_only(&self) -> bool {
        self.mime_type.starts_with("audio/")
    }

    pub fn has_video(&self) -> bool {
        self.mime_type.starts_with("video/")
    }
}

#[derive(Clone, Default, PartialEq)]
pub struct StreamingData {
    pub expires_in_seconds: Option<u64>,
    pub dash_manifest_url: Option<String>,
    pub hls_manifest_url: Option<String>,
    /// SABR entry point. Present (after bridge decipher) when formats
    /// carry no URLs of their own; feeding it to Shaka through the SABR
    /// scheme is bridge/app work, not parsing.
    pub server_abr_streaming_url: Option<String>,
}

// The manifest and server-ABR URLs carry session/token query
// parameters, so `Debug` reports only their presence, never a value.
impl fmt::Debug for StreamingData {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("StreamingData")
            .field("expires_in_seconds", &self.expires_in_seconds)
            .field(
                "dash_manifest_url",
                &self.dash_manifest_url.as_ref().map(|_| "<redacted>"),
            )
            .field(
                "hls_manifest_url",
                &self.hls_manifest_url.as_ref().map(|_| "<redacted>"),
            )
            .field(
                "server_abr_streaming_url",
                &self.server_abr_streaming_url.as_ref().map(|_| "<redacted>"),
            )
            .finish()
    }
}

impl StreamingData {
    pub fn has_sabr(&self) -> bool {
        clean_token(self.server_abr_streaming_url.as_deref()).is_some()
    }

    /// DASH manifest URL with `pot` (and `mpd_version=7`) attached,
    /// the query-string branch of `decipherManifestUrl` in `local.js`.
    /// Deciphering itself stays bridge work; this only carries the
    /// token into the URL the bridge or player will fetch.
    pub fn dash_manifest_url_with_po_token(&self, po_token: Option<&str>) -> Option<String> {
        let url = self.dash_manifest_url.as_ref()?;
        let mut params = vec![("mpd_version", Some("7"))];
        if let Some(token) = clean_token(po_token).filter(|_| po_token_target(url)) {
            params.insert(0, ("pot", Some(token)));
        }
        Some(with_query_params(url, &params))
    }

    pub fn hls_manifest_url_with_po_token(&self, po_token: Option<&str>) -> Option<String> {
        let url = self.hls_manifest_url.as_ref()?;
        Some(
            match clean_token(po_token).filter(|_| po_token_target(url)) {
                Some(token) => with_query_params(url, &[("pot", Some(token))]),
                None => url.clone(),
            },
        )
    }
}

/// Inclusive byte range, the raw `initRange`/`indexRange` shape
/// (`{ "start": "0", "end": "600" }` in the player response;
/// youtubei.js `Format` parses both to numbers the same way).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ByteRange {
    pub start: u64,
    pub end: u64,
}

/// The raw SABR fields of one format: its identity plus the
/// init/index ranges the SABR manifest and segment fetch need.
/// Kept beside [`Format`] instead of on it so the parsed format
/// stays the playback view and this stays the raw document view.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SabrFormatRanges {
    pub itag: u64,
    pub init_range: Option<ByteRange>,
    pub index_range: Option<ByteRange>,
}

/// The raw SABR document of a player response: the
/// `serverAbrStreamingUrl` plus every format's init/index ranges,
/// in raw `streamingData` order. Present only when the response
/// carries a non-blank server-ABR URL. The URL value is carried
/// for the bridge/SABR caller but never printed: `Debug` redacts
/// it, like [`StreamingData`].
#[derive(Clone, PartialEq)]
pub struct SabrDocument {
    pub server_abr_streaming_url: String,
    pub formats: Vec<SabrFormatRanges>,
    pub adaptive_formats: Vec<SabrFormatRanges>,
}

impl fmt::Debug for SabrDocument {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SabrDocument")
            .field("server_abr_streaming_url", &"<redacted>")
            .field("formats", &self.formats)
            .field("adaptive_formats", &self.adaptive_formats)
            .finish()
    }
}

#[derive(Clone, PartialEq)]
pub struct CaptionTrack {
    pub base_url: String,
    pub language_code: String,
    pub name: String,
    /// `asr` for auto-generated captions, absent for manual ones.
    pub kind: Option<String>,
    pub is_translatable: bool,
}

/// Redacted: the caption URL carries signed query parameters, so
/// `Debug` never prints it.
impl fmt::Debug for CaptionTrack {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CaptionTrack")
            .field("base_url", &"<redacted>")
            .field("language_code", &self.language_code)
            .field("name", &self.name)
            .field("kind", &self.kind)
            .field("is_translatable", &self.is_translatable)
            .finish()
    }
}

impl CaptionTrack {
    /// Caption URL as `prepareCaptionUrls` in `local.js` leaves it:
    /// `potc=1` + `pot` when a token exists, `c` naming the caption
    /// client, and `xosf` removed (it adds subtitle positioning the
    /// app does not want). A blank, oversized, or whitespace/control
    /// `client_name` is omitted like an absent one (real names are
    /// short tokens: `WEB`, `VISIONOS`) instead of being copied
    /// unbounded into every caption URL.
    pub fn url_with_po_token(&self, po_token: Option<&str>, client_name: &str) -> String {
        let mut params: Vec<(&str, Option<&str>)> = Vec::new();
        if let Some(token) = clean_token(po_token).filter(|_| po_token_target(&self.base_url)) {
            params.push(("potc", Some("1")));
            params.push(("pot", Some(token)));
        }
        let client_name = client_name.trim();
        if !client_name.is_empty()
            && client_name.len() <= MAX_CAPTION_CLIENT_BYTES
            && !client_name
                .chars()
                .any(|c| c.is_whitespace() || c.is_control())
        {
            params.push(("c", Some(client_name)));
        }
        params.push(("xosf", None));
        with_query_params(&self.base_url, &params)
    }
}

/// What playback can do with a [`VideoInfo`] as parsed, before any
/// bridge step. This is the decision the harness result forces: SABR
/// is a route, not an error, and it needs a PO token for attestation.
#[derive(Clone, PartialEq)]
pub enum PlaybackRoute {
    /// At least one format has a direct URL.
    Direct,
    /// No direct URL, but ciphered formats the bridge can decipher
    /// with the retrieved player script.
    NeedsDecipher,
    /// No format URLs at all; only the server-ABR streaming URL.
    Sabr { server_abr_streaming_url: String },
    /// Only a DASH/HLS manifest URL (live streams answer this way).
    Manifest,
    /// Playability is not `OK`; see [`Playability::reason`].
    Unplayable,
    /// Playable on paper but no stream address of any kind came back.
    NoStreams,
}

// Same redaction as `StreamingData`: the SABR URL is not printed.
impl fmt::Debug for PlaybackRoute {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PlaybackRoute::Direct => f.write_str("Direct"),
            PlaybackRoute::NeedsDecipher => f.write_str("NeedsDecipher"),
            PlaybackRoute::Sabr { .. } => f
                .debug_struct("Sabr")
                .field("server_abr_streaming_url", &"<redacted>")
                .finish(),
            PlaybackRoute::Manifest => f.write_str("Manifest"),
            PlaybackRoute::Unplayable => f.write_str("Unplayable"),
            PlaybackRoute::NoStreams => f.write_str("NoStreams"),
        }
    }
}

#[derive(Clone, PartialEq)]
pub struct VideoInfo {
    /// `responseContext.visitorData`: the session value YouTube
    /// answered with, for the caller to fold back into its
    /// [`ClientContext`] before the next request or PO-token mint.
    pub visitor_data: Option<String>,
    pub playability: Playability,
    pub details: Option<VideoDetails>,
    pub formats: Vec<Format>,
    pub adaptive_formats: Vec<Format>,
    pub streaming: StreamingData,
    /// Raw SABR document (ranges + server-ABR URL), when the
    /// response carries one; see [`SabrDocument`].
    pub sabr: Option<SabrDocument>,
    pub captions: Vec<CaptionTrack>,
}

/// Redacted: visitor data is session material; the nested format,
/// streaming, SABR, and caption values redact themselves.
impl fmt::Debug for VideoInfo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("VideoInfo")
            .field(
                "visitor_data",
                &self.visitor_data.as_ref().map(|_| "<redacted>"),
            )
            .field("playability", &self.playability)
            .field("details", &self.details)
            .field("formats", &self.formats)
            .field("adaptive_formats", &self.adaptive_formats)
            .field("streaming", &self.streaming)
            .field("sabr", &self.sabr)
            .field("captions", &self.captions)
            .finish()
    }
}

impl VideoInfo {
    pub fn all_formats(&self) -> impl Iterator<Item = &Format> {
        self.formats.iter().chain(&self.adaptive_formats)
    }

    pub fn direct_url_count(&self) -> usize {
        self.all_formats()
            .filter(|format| format.url_state() == FormatUrl::Direct)
            .count()
    }

    pub fn ciphered_count(&self) -> usize {
        self.all_formats()
            .filter(|format| format.url_state() == FormatUrl::Ciphered)
            .count()
    }

    pub fn absent_url_count(&self) -> usize {
        self.all_formats()
            .filter(|format| format.url_state() == FormatUrl::Absent)
            .count()
    }

    /// A SABR entry point exists even when another route wins, so a
    /// failed decipher can fall back to it instead of re-requesting.
    pub fn has_sabr_fallback(&self) -> bool {
        self.streaming.has_sabr()
    }

    /// Whether minting a PO token and re-requesting once could
    /// change this answer: the bot check, a SABR-only answer
    /// (attested SABR or direct URLs may follow), or playable with
    /// no streams at all. Direct/ciphered/manifest answers gain
    /// nothing from a retry; the token still rides those URLs via
    /// `pot`. Age-restricted and other `LOGIN_REQUIRED` answers
    /// want a sign-in, not attestation, so they never qualify.
    /// `request_had_po_token` is the loop guard: if the request
    /// already carried a token, this answer is what attestation
    /// gets and re-requesting repeats it.
    pub fn retry_with_po_token(&self, request_had_po_token: bool) -> bool {
        !request_had_po_token
            && (self.playability.class() == PlayabilityClass::BotCheck
                || matches!(
                    self.playback_route(),
                    PlaybackRoute::Sabr { .. } | PlaybackRoute::NoStreams
                ))
    }

    pub fn playback_route(&self) -> PlaybackRoute {
        if !self.playability.is_ok() {
            return PlaybackRoute::Unplayable;
        }
        if self.direct_url_count() > 0 {
            return PlaybackRoute::Direct;
        }
        if self
            .all_formats()
            .any(|format| format.url_state() == FormatUrl::Ciphered)
        {
            return PlaybackRoute::NeedsDecipher;
        }
        if let Some(url) = &self.streaming.server_abr_streaming_url {
            return PlaybackRoute::Sabr {
                server_abr_streaming_url: url.clone(),
            };
        }
        if self.streaming.dash_manifest_url.is_some() || self.streaming.hls_manifest_url.is_some() {
            return PlaybackRoute::Manifest;
        }
        PlaybackRoute::NoStreams
    }
}

/// Parse a raw `/player` response (`parse: false` through the bridge).
pub fn parse_player_response(raw: &Value) -> Result<VideoInfo> {
    check_api_error(raw)?;
    let playability = raw
        .get("playabilityStatus")
        .ok_or_else(|| Error::InvalidResponse("missing playabilityStatus".into()))?;
    let streaming = raw.get("streamingData");
    Ok(VideoInfo {
        visitor_data: response_visitor_data(raw),
        playability: Playability {
            status: str_field(playability, "status").unwrap_or_default(),
            reason: playability_reason(playability),
            desktop_legacy_age_gate_reason: u64_field(playability, "desktopLegacyAgeGateReason"),
        },
        details: raw.get("videoDetails").map(parse_video_details),
        formats: parse_formats(streaming.and_then(|data| data.get("formats"))),
        adaptive_formats: parse_formats(streaming.and_then(|data| data.get("adaptiveFormats"))),
        streaming: StreamingData {
            expires_in_seconds: streaming.and_then(|data| u64_field(data, "expiresInSeconds")),
            dash_manifest_url: streaming.and_then(|data| str_field(data, "dashManifestUrl")),
            hls_manifest_url: streaming.and_then(|data| str_field(data, "hlsManifestUrl")),
            server_abr_streaming_url: streaming
                .and_then(|data| str_field(data, "serverAbrStreamingUrl")),
        },
        sabr: streaming.and_then(parse_sabr_document),
        captions: parse_captions(raw),
    })
}

fn parse_video_details(details: &Value) -> VideoDetails {
    VideoDetails {
        video_id: str_field(details, "videoId").unwrap_or_default(),
        title: str_field(details, "title").unwrap_or_default(),
        author: str_field(details, "author").unwrap_or_default(),
        channel_id: str_field(details, "channelId").unwrap_or_default(),
        length_seconds: u64_field(details, "lengthSeconds"),
        view_count: u64_field(details, "viewCount"),
        is_live: details
            .get("isLive")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        short_description: str_field(details, "shortDescription"),
        thumbnails: details
            .get("thumbnail")
            .and_then(|thumbnail| thumbnail.get("thumbnails"))
            .map(parse_thumbnails)
            .unwrap_or_default(),
    }
}

fn parse_formats(formats: Option<&Value>) -> Vec<Format> {
    let Some(formats) = formats.and_then(Value::as_array) else {
        return Vec::new();
    };
    formats
        .iter()
        .take(MAX_FORMATS)
        .filter_map(|format| {
            Some(Format {
                itag: u64_field(format, "itag")?,
                mime_type: str_field(format, "mimeType").unwrap_or_default(),
                bitrate: u64_field(format, "bitrate"),
                width: u64_field(format, "width"),
                height: u64_field(format, "height"),
                fps: u64_field(format, "fps"),
                quality_label: str_field(format, "qualityLabel"),
                audio_quality: str_field(format, "audioQuality"),
                approx_duration_ms: u64_field(format, "approxDurationMs"),
                target_duration_sec: f64_field(format, "targetDurationSec")
                    .filter(|sec| sec.is_finite() && *sec > 0.0),
                content_length: u64_field(format, "contentLength"),
                url: str_field(format, "url"),
                // Older clients name the same field `cipher`.
                signature_cipher: str_field(format, "signatureCipher")
                    .or_else(|| str_field(format, "cipher")),
            })
        })
        .collect()
}

/// The raw SABR document, or `None` when the response has no
/// usable server-ABR URL (absent, empty, or whitespace): ranges
/// without the entry point cannot be fetched, so they are not
/// carried on their own.
fn parse_sabr_document(streaming: &Value) -> Option<SabrDocument> {
    let url = clean_token(
        streaming
            .get("serverAbrStreamingUrl")
            .and_then(Value::as_str),
    )?;
    Some(SabrDocument {
        server_abr_streaming_url: url.to_owned(),
        formats: parse_sabr_ranges(streaming.get("formats")),
        adaptive_formats: parse_sabr_ranges(streaming.get("adaptiveFormats")),
    })
}

fn parse_sabr_ranges(formats: Option<&Value>) -> Vec<SabrFormatRanges> {
    let Some(formats) = formats.and_then(Value::as_array) else {
        return Vec::new();
    };
    formats
        .iter()
        .take(MAX_FORMATS)
        .filter_map(|format| {
            Some(SabrFormatRanges {
                itag: u64_field(format, "itag")?,
                init_range: byte_range_field(format, "initRange"),
                index_range: byte_range_field(format, "indexRange"),
            })
        })
        .collect()
}

/// One raw range object. Both bounds must parse (string or number,
/// as Innertube sends them) and `end` must not precede `start`;
/// anything else is no range, not a guessed one.
fn byte_range_field(format: &Value, field: &str) -> Option<ByteRange> {
    let range = format.get(field)?;
    let start = u64_field(range, "start")?;
    let end = u64_field(range, "end")?;
    (end >= start).then_some(ByteRange { start, end })
}

/// Like [`u64_field`] for fractional values (`targetDurationSec`
/// may arrive as `5`, `5.0`, or `"5"`).
fn f64_field(value: &Value, field: &str) -> Option<f64> {
    match value.get(field)? {
        Value::Number(number) => number.as_f64(),
        Value::String(text) => text.trim().parse().ok(),
        _ => None,
    }
}

fn parse_captions(raw: &Value) -> Vec<CaptionTrack> {
    let Some(tracks) = raw
        .get("captions")
        .and_then(|captions| captions.get("playerCaptionsTracklistRenderer"))
        .and_then(|renderer| renderer.get("captionTracks"))
        .and_then(Value::as_array)
    else {
        return Vec::new();
    };
    tracks
        .iter()
        .take(MAX_CAPTION_TRACKS)
        .filter_map(|track| {
            Some(CaptionTrack {
                base_url: str_field(track, "baseUrl")?,
                language_code: str_field(track, "languageCode").unwrap_or_default(),
                name: track.get("name").map(text_of).unwrap_or_default(),
                kind: str_field(track, "kind"),
                is_translatable: track
                    .get("isTranslatable")
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
            })
        })
        .collect()
}

#[derive(Debug, Clone, PartialEq)]
pub enum SearchItem {
    Video {
        video_id: String,
        title: String,
        author: String,
        channel_id: Option<String>,
        duration_seconds: Option<u64>,
        view_count: Option<u64>,
        published_text: Option<String>,
        is_live: bool,
        thumbnails: Vec<Thumbnail>,
    },
    Channel {
        channel_id: String,
        title: String,
        subscriber_count_text: Option<String>,
        thumbnails: Vec<Thumbnail>,
    },
    Playlist {
        playlist_id: String,
        title: String,
        video_count: Option<u64>,
        thumbnails: Vec<Thumbnail>,
    },
}

#[derive(Clone, PartialEq)]
pub struct SearchPage {
    /// `responseContext.visitorData`, as on [`VideoInfo`].
    pub visitor_data: Option<String>,
    pub items: Vec<SearchItem>,
    /// Token for the next page, fed back as
    /// [`SearchRequest::continuation`].
    pub continuation: Option<String>,
    pub estimated_results: Option<u64>,
}

/// Redacted: visitor data and the continuation token are session
/// material, so `Debug` reports only their presence.
impl fmt::Debug for SearchPage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SearchPage")
            .field(
                "visitor_data",
                &self.visitor_data.as_ref().map(|_| "<redacted>"),
            )
            .field("items", &self.items)
            .field(
                "continuation",
                &self.continuation.as_ref().map(|_| "<redacted>"),
            )
            .field("estimated_results", &self.estimated_results)
            .finish()
    }
}

/// Parse a raw `/search` response, first page or continuation. Item
/// renderers are collected wherever they sit in the tree: the first
/// page nests them under `twoColumnSearchResultsRenderer`, a
/// continuation under `onResponseReceivedCommands`, and both shapes
/// keep moving upstream.
pub fn parse_search_response(raw: &Value) -> Result<SearchPage> {
    check_api_error(raw)?;
    let mut page = SearchPage {
        visitor_data: response_visitor_data(raw),
        items: Vec::new(),
        continuation: None,
        estimated_results: u64_field(raw, "estimatedResults"),
    };
    let mut nodes = MAX_SEARCH_NODES;
    collect_search_items(raw, &mut page, 0, &mut nodes);
    Ok(page)
}

fn collect_search_items(value: &Value, page: &mut SearchPage, depth: usize, nodes: &mut usize) {
    if depth > MAX_SEARCH_DEPTH || *nodes == 0 {
        return;
    }
    *nodes -= 1;
    match value {
        Value::Object(map) => {
            if let Some(renderer) = map.get("videoRenderer") {
                if page.items.len() < MAX_SEARCH_ITEMS {
                    if let Some(item) = parse_search_video(renderer) {
                        page.items.push(item);
                    }
                }
                return;
            }
            if let Some(renderer) = map.get("channelRenderer") {
                if page.items.len() < MAX_SEARCH_ITEMS {
                    if let Some(item) = parse_search_channel(renderer) {
                        page.items.push(item);
                    }
                }
                return;
            }
            if let Some(renderer) = map.get("playlistRenderer") {
                if page.items.len() < MAX_SEARCH_ITEMS {
                    if let Some(item) = parse_search_playlist(renderer) {
                        page.items.push(item);
                    }
                }
                return;
            }
            if let Some(renderer) = map.get("continuationItemRenderer") {
                page.continuation = renderer
                    .get("continuationEndpoint")
                    .and_then(|endpoint| endpoint.get("continuationCommand"))
                    .and_then(|command| str_field(command, "token"))
                    .or_else(|| page.continuation.take());
                return;
            }
            for child in map.values() {
                collect_search_items(child, page, depth + 1, nodes);
            }
        }
        Value::Array(items) => {
            for child in items {
                collect_search_items(child, page, depth + 1, nodes);
            }
        }
        _ => {}
    }
}

fn parse_search_video(renderer: &Value) -> Option<SearchItem> {
    let badges_live = renderer
        .get("badges")
        .and_then(Value::as_array)
        .is_some_and(|badges| {
            badges.iter().any(|badge| {
                badge
                    .get("metadataBadgeRenderer")
                    .and_then(|badge| str_field(badge, "style"))
                    .is_some_and(|style| style.contains("LIVE"))
            })
        });
    Some(SearchItem::Video {
        video_id: str_field(renderer, "videoId")?,
        title: renderer.get("title").map(text_of).unwrap_or_default(),
        author: renderer.get("ownerText").map(text_of).unwrap_or_default(),
        channel_id: renderer
            .get("ownerText")
            .and_then(|owner| owner.get("runs"))
            .and_then(Value::as_array)
            .and_then(|runs| runs.first())
            .and_then(|run| run.get("navigationEndpoint"))
            .and_then(|endpoint| endpoint.get("browseEndpoint"))
            .and_then(|browse| str_field(browse, "browseId")),
        duration_seconds: renderer
            .get("lengthText")
            .map(text_of)
            .and_then(|text| parse_duration(&text)),
        view_count: renderer
            .get("viewCountText")
            .map(text_of)
            .and_then(|text| parse_count(&text)),
        published_text: renderer.get("publishedTimeText").map(text_of),
        is_live: badges_live,
        thumbnails: renderer
            .get("thumbnail")
            .and_then(|thumbnail| thumbnail.get("thumbnails"))
            .map(parse_thumbnails)
            .unwrap_or_default(),
    })
}

fn parse_search_channel(renderer: &Value) -> Option<SearchItem> {
    Some(SearchItem::Channel {
        channel_id: str_field(renderer, "channelId")?,
        title: renderer.get("title").map(text_of).unwrap_or_default(),
        subscriber_count_text: renderer.get("subscriberCountText").map(text_of),
        thumbnails: renderer
            .get("thumbnail")
            .and_then(|thumbnail| thumbnail.get("thumbnails"))
            .map(parse_thumbnails)
            .unwrap_or_default(),
    })
}

fn parse_search_playlist(renderer: &Value) -> Option<SearchItem> {
    Some(SearchItem::Playlist {
        playlist_id: str_field(renderer, "playlistId")?,
        title: renderer.get("title").map(text_of).unwrap_or_default(),
        video_count: u64_field(renderer, "videoCount"),
        thumbnails: renderer
            .get("thumbnails")
            .and_then(Value::as_array)
            .and_then(|groups| groups.first())
            .and_then(|group| group.get("thumbnails"))
            .map(parse_thumbnails)
            .unwrap_or_default(),
    })
}

/// The harness `verdict.streamingMode`, derived there from measured
/// counts so the consumer does not re-derive policy from step
/// internals. `Unknown` when the with-player step failed or an older
/// summary carried no verdict.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum StreamingMode {
    DirectUrls,
    SabrOnly,
    CipheredNoUrl,
    NoUrls,
    #[default]
    Unknown,
}

impl StreamingMode {
    fn from_verdict(value: Option<&str>) -> Self {
        match value {
            Some("direct-urls") => StreamingMode::DirectUrls,
            Some("sabr-only") => StreamingMode::SabrOnly,
            Some("ciphered-no-url") => StreamingMode::CipheredNoUrl,
            Some("no-urls") => StreamingMode::NoUrls,
            _ => StreamingMode::Unknown,
        }
    }
}

/// The JSON summary `rust/bridge/youtubei-harness.mjs` prints, reduced
/// to the fields a routing decision reads. Lengths and counts only,
/// matching the harness: tokens and streaming URLs never appear in it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct HarnessSummary {
    pub schema_version: Option<u64>,
    pub video_id: String,
    pub streaming_mode: StreamingMode,
    pub playability: Option<String>,
    pub title: Option<String>,
    pub formats: usize,
    pub adaptive_formats: usize,
    pub formats_with_url: usize,
    pub formats_with_signature_cipher: usize,
    pub server_abr_streaming_url_length: usize,
    pub search_ok: bool,
    /// `Some(true)` when a PO token was minted, `Some(false)` when the
    /// mint step ran and failed, `None` when it was not attempted.
    pub po_token_minted: Option<bool>,
    /// The mint ran against a stub window, so its failure says nothing
    /// about the bridge mint path.
    pub po_token_window_stub: bool,
    /// Length only, never the token: a minted token is a credential
    /// for its attestation window and stays out of summaries/logs.
    pub po_token_length: Option<usize>,
    /// Attestation lifetime the mint reported (`validForSecs`).
    pub po_token_valid_for_secs: Option<u64>,
    pub po_token_bot_check_suspected: bool,
}

impl HarnessSummary {
    /// Playable, no direct URLs, no ciphers to decipher, server-ABR
    /// URL present: YouTube answered SABR-only, so playback needs the
    /// SABR route plus a PO token from a real window.
    pub fn sabr_only(&self) -> bool {
        // A measured verdict decides; without one, fall back to the
        // same three measured facts the harness derives it from.
        if self.streaming_mode != StreamingMode::Unknown {
            return self.streaming_mode == StreamingMode::SabrOnly;
        }
        self.playability.as_deref() == Some("OK")
            && self.formats_with_url == 0
            && self.formats_with_signature_cipher == 0
            && self.server_abr_streaming_url_length > 0
    }
}

pub fn parse_harness_summary(raw: &Value) -> HarnessSummary {
    let steps = raw.get("steps");
    let with_player = steps.and_then(|steps| steps.get("extractor-with-player"));
    let no_player = steps.and_then(|steps| steps.get("extractor-no-player"));
    let mint = steps.and_then(|steps| steps.get("po-token-mint"));
    let count = |step: Option<&Value>, field: &str| {
        step.and_then(|step| step.get(field))
            .and_then(Value::as_u64)
            .unwrap_or(0) as usize
    };
    let verdict = raw.get("verdict");
    HarnessSummary {
        schema_version: u64_field(raw, "schemaVersion"),
        video_id: str_field(raw, "videoId").unwrap_or_default(),
        streaming_mode: StreamingMode::from_verdict(
            verdict
                .and_then(|verdict| verdict.get("streamingMode"))
                .and_then(Value::as_str),
        ),
        playability: verdict
            .and_then(|verdict| str_field(verdict, "playability"))
            .or_else(|| with_player.and_then(|step| str_field(step, "playability")))
            .or_else(|| no_player.and_then(|step| str_field(step, "playability"))),
        title: no_player.and_then(|step| str_field(step, "title")),
        formats: count(with_player, "formats"),
        adaptive_formats: count(with_player, "adaptiveFormats"),
        formats_with_url: count(with_player, "formatsWithUrl"),
        formats_with_signature_cipher: count(with_player, "formatsWithSignatureCipher"),
        server_abr_streaming_url_length: count(with_player, "serverAbrStreamingUrlLength"),
        search_ok: steps
            .and_then(|steps| steps.get("search"))
            .and_then(|step| step.get("ok"))
            .and_then(Value::as_bool)
            .unwrap_or(false),
        po_token_minted: mint
            .and_then(|step| step.get("ok"))
            .and_then(Value::as_bool)
            .or_else(|| {
                verdict
                    .and_then(|verdict| verdict.get("poToken"))
                    .and_then(|po| po.get("ok"))
                    .and_then(Value::as_bool)
            }),
        po_token_window_stub: mint
            .and_then(|step| step.get("windowStub"))
            .and_then(Value::as_bool)
            .or_else(|| {
                verdict
                    .and_then(|verdict| verdict.get("poToken"))
                    .and_then(|po| po.get("windowStub"))
                    .and_then(Value::as_bool)
            })
            .unwrap_or(false),
        po_token_length: mint
            .and_then(|step| step.get("tokenLength"))
            .and_then(Value::as_u64)
            .map(|length| length as usize),
        po_token_valid_for_secs: mint.and_then(|step| u64_field(step, "validForSecs")),
        po_token_bot_check_suspected: mint
            .and_then(|step| step.get("botCheckSuspected"))
            .and_then(Value::as_bool)
            .unwrap_or(false),
    }
}

fn response_visitor_data(raw: &Value) -> Option<String> {
    raw.get("responseContext")
        .and_then(|context| str_field(context, "visitorData"))
}

/// `reason` is absent on some refusals; the human text then lives in
/// the error screen's reason/subreason runs.
fn playability_reason(playability: &Value) -> Option<String> {
    if let Some(reason) = str_field(playability, "reason") {
        return Some(reason);
    }
    let screen = playability
        .get("errorScreen")
        .and_then(|screen| screen.get("playerErrorMessageRenderer"))?;
    for field in ["reason", "subreason"] {
        if let Some(text) = screen
            .get(field)
            .map(text_of)
            .filter(|text| !text.is_empty())
        {
            return Some(text);
        }
    }
    None
}

/// `Retry-After` in its delta-seconds form; the HTTP-date form is
/// not parsed rather than guessed at.
fn parse_retry_after(value: &str) -> Option<std::time::Duration> {
    value
        .trim()
        .parse::<u64>()
        .ok()
        .map(std::time::Duration::from_secs)
}

fn check_api_error(raw: &Value) -> Result<()> {
    match api_error(raw, None) {
        Some(error) => Err(error),
        None => Ok(()),
    }
}

fn api_error(raw: &Value, retry_after: Option<std::time::Duration>) -> Option<Error> {
    // JS `if (data.error)`: null/""/false/0 are not errors.
    if let Some(error) = raw.get("error").filter(|error| {
        !error.is_null()
            && error.as_str() != Some("")
            && error.as_bool() != Some(false)
            && error.as_f64() != Some(0.0)
    }) {
        // Usually `{ code, message, status }`; a bare string and the
        // `errors: [{ message }]` list shape also occur. The bare
        // string is capped at the same field budget `str_field`
        // applies to the other shapes, judged on the borrowed
        // slice so an oversized message is never copied whole
        // into an error `Display` then prints entire.
        let message = error
            .as_str()
            .map(|text| {
                let mut end = text.len().min(MAX_FIELD_BYTES);
                while !text.is_char_boundary(end) {
                    end -= 1;
                }
                text[..end].to_owned()
            })
            .or_else(|| str_field(error, "message"))
            .or_else(|| {
                error
                    .get("errors")
                    .and_then(Value::as_array)
                    .and_then(|errors| errors.first())
                    .and_then(|first| str_field(first, "message"))
            })
            .unwrap_or_default();
        return Some(Error::Api {
            code: u64_field(error, "code"),
            message,
            status: str_field(error, "status"),
            retry_after,
        });
    }
    None
}

fn str_field(value: &Value, field: &str) -> Option<String> {
    value
        .get(field)
        .and_then(Value::as_str)
        // Blank is absent: a whitespace URL or id must not read
        // as a direct stream or a real identifier downstream.
        .filter(|text| !text.trim().is_empty() && text.len() <= MAX_FIELD_BYTES)
        .map(str::to_owned)
}

/// Innertube sends most numbers as strings (`"lengthSeconds": "19"`);
/// accept both shapes.
fn u64_field(value: &Value, field: &str) -> Option<u64> {
    match value.get(field)? {
        Value::Number(number) => number.as_u64().or_else(|| {
            // A float that is exactly an integer (`140.0`) still counts.
            number
                .as_f64()
                // Below 2^64 exactly: at or above it `as u64`
                // saturates, so a huge float itag would alias
                // u64::MAX instead of being refused.
                .filter(|float| {
                    float.fract() == 0.0 && *float >= 0.0 && *float < 18_446_744_073_709_551_616.0
                })
                .map(|float| float as u64)
        }),
        Value::String(text) => text.trim().parse().ok(),
        _ => None,
    }
}

/// Innertube text is `{ simpleText }` or `{ runs: [{ text }] }`.
fn text_of(value: &Value) -> String {
    // Titles and labels, never descriptions: cap what one renderer
    // can clone into the page, on a char boundary.
    // Copy only up to the cap: pushing a hostile megabyte run
    // whole and truncating after would allocate it anyway.
    fn push_capped(text: &mut String, part: &str) {
        let room = MAX_TEXT_BYTES.saturating_sub(text.len());
        let mut end = part.len().min(room);
        while !part.is_char_boundary(end) {
            end -= 1;
        }
        text.push_str(&part[..end]);
    }
    let mut text = String::new();
    if let Some(simple) = value.get("simpleText").and_then(Value::as_str) {
        push_capped(&mut text, simple);
    } else if let Some(runs) = value.get("runs").and_then(Value::as_array) {
        for run in runs.iter().take(256) {
            if text.len() >= MAX_TEXT_BYTES {
                break;
            }
            if let Some(part) = run.get("text").and_then(Value::as_str) {
                push_capped(&mut text, part);
            }
        }
    }
    text
}

fn parse_thumbnails(thumbnails: &Value) -> Vec<Thumbnail> {
    let Some(thumbnails) = thumbnails.as_array() else {
        return Vec::new();
    };
    thumbnails
        .iter()
        .take(MAX_THUMBNAILS)
        .filter_map(|thumbnail| {
            Some(Thumbnail {
                url: str_field(thumbnail, "url")?,
                width: u64_field(thumbnail, "width"),
                height: u64_field(thumbnail, "height"),
            })
        })
        .collect()
}

/// `"3:33"` / `"1:02:03"` to seconds; anything else is not a duration.
fn parse_duration(text: &str) -> Option<u64> {
    let mut seconds = 0u64;
    for part in text.trim().split(':') {
        seconds = seconds
            .checked_mul(60)?
            .checked_add(part.parse::<u64>().ok()?)?;
    }
    Some(seconds)
}

/// Leading number of `"1,234 views"`; abbreviated counts (`"1.2M"`)
/// stay unparsed rather than guessed.
fn parse_count(text: &str) -> Option<u64> {
    let digits: String = text
        .trim()
        .chars()
        .take_while(|char| char.is_ascii_digit() || *char == ',')
        .filter(|char| *char != ',')
        .collect();
    digits.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    fn context() -> ClientContext {
        ClientContext {
            client: ClientKind::Web,
            client_version: "2.20261223.00.00".into(),
            hl: "en".into(),
            gl: "US".into(),
            visitor_data: Some("visitor-1".into()),
        }
    }

    /// The harness answer shape: playability OK, adaptive formats with
    /// neither url nor signatureCipher, one server-ABR URL.
    fn sabr_player_fixture(adaptive_count: usize) -> Value {
        let adaptive: Vec<Value> = (0..adaptive_count)
            .map(|index| {
                json!({
                    "itag": 140 + index,
                    "mimeType": if index % 2 == 0 {
                        "audio/mp4; codecs=\"mp4a.40.2\""
                    } else {
                        "video/webm; codecs=\"vp9\""
                    },
                    "bitrate": 128000,
                    "approxDurationMs": "19000"
                })
            })
            .collect();
        json!({
            "playabilityStatus": { "status": "OK" },
            "videoDetails": {
                "videoId": "jNQXAC9IVRw",
                "title": "Me at the zoo",
                "author": "jawed",
                "channelId": "UC4QobU6STFB0P71PMvOGN5A",
                "lengthSeconds": "19",
                "viewCount": "400000000",
                "isLive": false,
                "thumbnail": { "thumbnails": [
                    { "url": "https://i.ytimg.com/vi/jNQXAC9IVRw/default.jpg",
                      "width": 120, "height": 90 }
                ] }
            },
            "streamingData": {
                "expiresInSeconds": "21540",
                "adaptiveFormats": adaptive,
                "serverAbrStreamingUrl": "https://rr.example/videoplayback?sabr=1"
            },
            "captions": { "playerCaptionsTracklistRenderer": { "captionTracks": [
                { "baseUrl": "https://www.youtube.com/api/timedtext?v=jNQXAC9IVRw",
                  "name": { "simpleText": "English" },
                  "languageCode": "en", "isTranslatable": true }
            ] } }
        })
    }

    #[test]
    fn target_duration_sec_parses_number_string_and_rejects_junk() {
        let mut fixture = sabr_player_fixture(3);
        let formats = fixture["streamingData"]["adaptiveFormats"]
            .as_array_mut()
            .unwrap();
        formats[0]["targetDurationSec"] = json!(5);
        formats[1]["targetDurationSec"] = json!("2.5");
        formats[2]["targetDurationSec"] = json!(0);
        let info = parse_player_response(&fixture).unwrap();
        assert_eq!(info.adaptive_formats[0].target_duration_sec, Some(5.0));
        assert_eq!(info.adaptive_formats[1].target_duration_sec, Some(2.5));
        assert_eq!(info.adaptive_formats[2].target_duration_sec, None);
    }

    #[test]
    fn sabr_only_answer_routes_to_sabr() {
        // 14 adaptive formats, 0 direct URLs: the 2026-12-23 harness run.
        let info = parse_player_response(&sabr_player_fixture(14)).unwrap();
        assert!(info.playability.is_ok());
        assert_eq!(info.adaptive_formats.len(), 14);
        assert_eq!(info.direct_url_count(), 0);
        assert!(info
            .adaptive_formats
            .iter()
            .all(|format| format.url_state() == FormatUrl::Absent));
        assert_eq!(
            info.playback_route(),
            PlaybackRoute::Sabr {
                server_abr_streaming_url: "https://rr.example/videoplayback?sabr=1".into()
            }
        );
        let details = info.details.unwrap();
        assert_eq!(details.title, "Me at the zoo");
        assert_eq!(details.length_seconds, Some(19));
        assert_eq!(details.view_count, Some(400_000_000));
        assert_eq!(info.streaming.expires_in_seconds, Some(21540));
        assert_eq!(info.captions.len(), 1);
        assert_eq!(info.captions[0].language_code, "en");
    }

    #[test]
    fn sabr_document_carries_raw_ranges_without_printing_the_url() {
        // SABR-only answer whose formats carry raw init/index
        // ranges (string bounds, as Innertube sends them) and a
        // server-ABR URL with a session token in its query.
        let mut raw = sabr_player_fixture(0);
        raw["streamingData"]["serverAbrStreamingUrl"] =
            json!("https://rr.example/videoplayback?sabr=1&token=secret-token");
        raw["streamingData"]["formats"] = json!([
            { "itag": 18, "mimeType": "video/mp4",
              "initRange": { "start": "0", "end": "599" },
              "indexRange": { "start": "600", "end": "899" } }
        ]);
        raw["streamingData"]["adaptiveFormats"] = json!([
            { "itag": 140, "mimeType": "audio/mp4",
              "initRange": { "start": "0", "end": "740" },
              "indexRange": { "start": 741, "end": 1200 } },
            // Malformed ranges are dropped, not guessed: reversed
            // bounds, a missing bound, a non-numeric bound.
            { "itag": 251, "mimeType": "audio/webm",
              "initRange": { "start": "900", "end": "100" },
              "indexRange": { "start": "901" } },
            { "itag": 248, "mimeType": "video/webm",
              "initRange": { "start": "x", "end": "100" } }
        ]);
        let info = parse_player_response(&raw).unwrap();

        // Classification is unchanged: no format URLs, so SABR.
        assert!(matches!(info.playback_route(), PlaybackRoute::Sabr { .. }));
        let sabr = info.sabr.as_ref().expect("SABR document present");
        assert_eq!(
            sabr.server_abr_streaming_url,
            "https://rr.example/videoplayback?sabr=1&token=secret-token"
        );
        assert_eq!(
            sabr.formats,
            [SabrFormatRanges {
                itag: 18,
                init_range: Some(ByteRange { start: 0, end: 599 }),
                index_range: Some(ByteRange {
                    start: 600,
                    end: 899
                }),
            }]
        );
        assert_eq!(
            sabr.adaptive_formats[0],
            SabrFormatRanges {
                itag: 140,
                init_range: Some(ByteRange { start: 0, end: 740 }),
                index_range: Some(ByteRange {
                    start: 741,
                    end: 1200
                }),
            }
        );
        assert_eq!(sabr.adaptive_formats[1].init_range, None);
        assert_eq!(sabr.adaptive_formats[1].index_range, None);
        assert_eq!(sabr.adaptive_formats[2].init_range, None);
        assert_eq!(sabr.adaptive_formats[2].index_range, None);

        // The token-bearing URL is carried, never printed.
        for printed in [
            format!("{info:?}"),
            format!("{:?}", info.streaming),
            format!("{:?}", info.playback_route()),
            format!("{sabr:?}"),
        ] {
            assert!(!printed.contains("secret-token"), "{printed}");
            assert!(!printed.contains("rr.example"), "{printed}");
        }

        // A direct URL outranks SABR, but the document stays as
        // the fallback; without a server-ABR URL there is no
        // document at all, ranges or not.
        raw["streamingData"]["formats"][0]["url"] = json!("https://rr.example/v18");
        let info = parse_player_response(&raw).unwrap();
        assert_eq!(info.playback_route(), PlaybackRoute::Direct);
        assert!(info.sabr.is_some());

        raw["streamingData"]["serverAbrStreamingUrl"] = json!("  ");
        let info = parse_player_response(&raw).unwrap();
        assert!(info.sabr.is_none());
        assert!(!info.has_sabr_fallback());
    }

    #[test]
    fn direct_and_ciphered_formats_route_apart() {
        let mut raw = sabr_player_fixture(0);
        raw["streamingData"]["formats"] = json!([
            { "itag": 18, "mimeType": "video/mp4", "width": 640, "height": 360,
              "qualityLabel": "360p", "url": "https://rr.example/v18" }
        ]);
        let info = parse_player_response(&raw).unwrap();
        assert_eq!(info.direct_url_count(), 1);
        assert_eq!(info.playback_route(), PlaybackRoute::Direct);
        assert!(info.formats[0].has_video());

        raw["streamingData"]["formats"] = json!([
            { "itag": 18, "mimeType": "video/mp4",
              "signatureCipher": "s=abc&sp=sig&url=https://rr.example/v18" }
        ]);
        let info = parse_player_response(&raw).unwrap();
        assert_eq!(info.formats[0].url_state(), FormatUrl::Ciphered);
        assert_eq!(info.playback_route(), PlaybackRoute::NeedsDecipher);
    }

    #[test]
    fn unplayable_and_api_error_are_distinct() {
        let raw = json!({
            "playabilityStatus": {
                "status": "LOGIN_REQUIRED",
                "reason": "Sign in to confirm you're not a bot"
            }
        });
        let info = parse_player_response(&raw).unwrap();
        assert!(info.playability.is_login_required());
        assert_eq!(info.playback_route(), PlaybackRoute::Unplayable);
        assert!(info.details.is_none());

        let raw = json!({ "error": {
            "code": 400, "message": "Invalid request", "status": "INVALID_ARGUMENT"
        } });
        assert_eq!(
            parse_player_response(&raw),
            Err(Error::Api {
                code: Some(400),
                message: "Invalid request".into(),
                status: Some("INVALID_ARGUMENT".into()),
                retry_after: None
            })
        );
        assert!(matches!(
            parse_player_response(&json!({})),
            Err(Error::InvalidResponse(_))
        ));
    }

    #[test]
    fn retryable_on_other_backend_splits_final_from_backend_own() {
        let api = |code: Option<u64>, status: Option<&str>| Error::Api {
            code,
            message: "m".into(),
            status: status.map(str::to_owned),
            retry_after: None,
        };
        // Never reached a verdict: the other backend may answer.
        assert!(Error::Transport("unreachable".into()).retryable_on_other_backend());
        assert!(Error::InvalidResponse("shape".into()).retryable_on_other_backend());
        // This backend's own auth/quota/rate-limit/server failures.
        for code in [401, 403, 429, 500, 503] {
            assert!(api(Some(code), None).retryable_on_other_backend(), "{code}");
        }
        // No code or status to indict the request: fallback.js
        // defaults canFallBack to true.
        assert!(api(None, None).retryable_on_other_backend());
        // The request or target itself is wrong; it would repeat.
        assert!(!api(Some(400), Some("INVALID_ARGUMENT")).retryable_on_other_backend());
        assert!(!api(Some(404), Some("NOT_FOUND")).retryable_on_other_backend());
        // Either signal alone is enough to call it final.
        assert!(!api(None, Some("NOT_FOUND")).retryable_on_other_backend());
        assert!(!api(Some(404), None).retryable_on_other_backend());
    }

    #[test]
    fn login_required_splits_bot_age_and_sign_in() {
        let class = |playability: Value| {
            let info = parse_player_response(&json!({ "playabilityStatus": playability })).unwrap();
            (
                info.playability.class(),
                info.retry_with_po_token(false),
                info.retry_with_po_token(true),
            )
        };
        // Bot check, both apostrophes: one attested retry, never a second.
        for reason in [
            "Sign in to confirm you're not a bot",
            "Sign in to confirm you\u{2019}re not a bot",
        ] {
            assert_eq!(
                class(json!({ "status": "LOGIN_REQUIRED", "reason": reason })),
                (PlayabilityClass::BotCheck, true, false)
            );
        }
        // Age restriction by English reason and by the language-free
        // gate field: a PO token is not a sign-in.
        assert_eq!(
            class(json!({ "status": "LOGIN_REQUIRED", "reason": "Sign in to confirm your age" })),
            (PlayabilityClass::AgeRestricted, false, false)
        );
        assert_eq!(
            class(
                json!({ "status": "UNPLAYABLE", "reason": "localized", "desktopLegacyAgeGateReason": 1 })
            ),
            (PlayabilityClass::AgeRestricted, false, false)
        );
        // Private and reason-less login walls, plain unplayable, and
        // statuses this module does not name: no token retry.
        assert_eq!(
            class(json!({ "status": "LOGIN_REQUIRED", "reason": "Private video" })),
            (PlayabilityClass::LoginRequired, false, false)
        );
        assert_eq!(
            class(json!({ "status": "LOGIN_REQUIRED" })),
            (PlayabilityClass::LoginRequired, false, false)
        );
        assert_eq!(
            class(json!({ "status": "UNPLAYABLE", "reason": "Video unavailable" })),
            (PlayabilityClass::Unplayable, false, false)
        );
        for status in ["ERROR", "LIVE_STREAM_OFFLINE", ""] {
            assert_eq!(
                class(json!({ "status": status })),
                (PlayabilityClass::Other, false, false),
                "{status}"
            );
        }
        assert_eq!(class(json!({ "status": "OK" })).0, PlayabilityClass::Ok);
        // SABR-only with a token already spent does not retry either.
        let info = parse_player_response(&sabr_player_fixture(2)).unwrap();
        assert!(info.retry_with_po_token(false));
        assert!(!info.retry_with_po_token(true));
    }

    #[test]
    fn retry_delay_backs_off_then_stops() {
        use std::time::Duration;
        let api =
            |code: Option<u64>, status: Option<&str>, retry_after: Option<Duration>| Error::Api {
                code,
                message: "m".into(),
                status: status.map(str::to_owned),
                retry_after,
            };
        let transport = Error::Transport("unreachable".into());
        assert_eq!(transport.retry_delay(0), Some(Duration::from_secs(1)));
        assert_eq!(transport.retry_delay(1), Some(Duration::from_secs(2)));
        assert_eq!(transport.retry_delay(2), Some(Duration::from_secs(4)));
        assert_eq!(transport.retry_delay(MAX_RETRY_ATTEMPTS), None);
        // Rate limit honors the server delay over the computed one.
        let limited = api(
            Some(429),
            Some("RESOURCE_EXHAUSTED"),
            Some(Duration::from_secs(7)),
        );
        assert_eq!(limited.retry_delay(0), Some(Duration::from_secs(7)));
        assert_eq!(limited.retry_delay(MAX_RETRY_ATTEMPTS), None);
        // Server and quota shapes without a code still back off.
        assert_eq!(
            api(Some(503), None, None).retry_delay(1),
            Some(Duration::from_secs(2))
        );
        assert_eq!(
            api(None, Some("UNAVAILABLE"), None).retry_delay(0),
            Some(Duration::from_secs(1))
        );
        assert_eq!(
            api(Some(403), Some("RESOURCE_EXHAUSTED"), None).retry_delay(0),
            Some(Duration::from_secs(1))
        );
        // Waiting fixes none of these on this backend.
        for error in [
            api(Some(400), Some("INVALID_ARGUMENT"), None),
            api(Some(401), Some("UNAUTHENTICATED"), None),
            api(Some(403), Some("PERMISSION_DENIED"), None),
            api(Some(404), Some("NOT_FOUND"), None),
            Error::InvalidResponse("shape".into()),
        ] {
            assert_eq!(error.retry_delay(0), None, "{error}");
        }
    }

    #[test]
    fn http_error_status_keeps_code_and_retry_after() {
        use std::time::Duration;
        let client = |status: u16, body: &str, headers: Vec<(String, String)>| {
            Client::new(
                HttpTransport::new(FakeHttp {
                    requests: RefCell::new(Vec::new()),
                    headers,
                    response: Ok(crate::http::Response {
                        status,
                        body: body.into(),
                    }),
                }),
                context(),
            )
        };
        let retry_after = vec![("Retry-After".to_owned(), "7".to_owned())];
        // Non-JSON rate-limit page: code and header survive.
        let error = client(429, "<html>slow down</html>", retry_after.clone())
            .search(&SearchRequest::new("cats"))
            .unwrap_err();
        assert!(
            matches!(error, Error::Api { code: Some(429), retry_after: Some(d), .. } if d == Duration::from_secs(7))
        );
        assert_eq!(error.retry_delay(0), Some(Duration::from_secs(7)));
        // JSON error payload on an error status: same preservation.
        let error = client(
            429,
            r#"{"error":{"code":429,"message":"quota","status":"RESOURCE_EXHAUSTED"}}"#,
            retry_after,
        )
        .search(&SearchRequest::new("cats"))
        .unwrap_err();
        assert!(
            matches!(error, Error::Api { code: Some(429), retry_after: Some(d), .. } if d == Duration::from_secs(7))
        );
        // Non-JSON 404 is final, not a transport failure to fall back on.
        let error = client(404, "not found", Vec::new())
            .search(&SearchRequest::new("cats"))
            .unwrap_err();
        assert!(matches!(
            error,
            Error::Api {
                code: Some(404),
                ..
            }
        ));
        assert!(!error.retryable_on_other_backend());
        assert_eq!(error.retry_delay(0), None);
        // Non-JSON success body is a shape failure, not transport.
        let error = client(200, "<html>bot check</html>", Vec::new())
            .search(&SearchRequest::new("cats"))
            .unwrap_err();
        assert!(matches!(error, Error::InvalidResponse(_)));
    }

    #[test]
    fn player_request_body_carries_bridge_values_only_when_present() {
        let plain = PlayerRequest::new("jNQXAC9IVRw").body(&context());
        assert_eq!(plain["videoId"], "jNQXAC9IVRw");
        assert_eq!(plain["context"]["client"]["clientName"], "WEB");
        assert_eq!(plain["context"]["client"]["visitorData"], "visitor-1");
        assert!(plain.get("serviceIntegrityDimensions").is_none());
        assert!(plain.get("playbackContext").is_none());

        let attested = PlayerRequest {
            video_id: "jNQXAC9IVRw".into(),
            po_token: Some("token-1".into()),
            signature_timestamp: Some(20000),
        };
        // The token rides in the body, never in `Debug` output a
        // log line could carry; presence still shows.
        for printed in [format!("{attested:?}"), format!("{attested:#?}")] {
            assert!(!printed.contains("token-1"), "{printed}");
            assert!(printed.contains("<redacted>"), "{printed}");
        }
        let attested = attested.body(&context());
        assert_eq!(attested["serviceIntegrityDimensions"]["poToken"], "token-1");
        assert_eq!(
            attested["playbackContext"]["contentPlaybackContext"]["signatureTimestamp"],
            20000
        );
    }

    fn search_fixture() -> Value {
        json!({
            "estimatedResults": "12345",
            "contents": { "twoColumnSearchResultsRenderer": {
                "primaryContents": { "sectionListRenderer": { "contents": [
                    { "itemSectionRenderer": { "contents": [
                        { "videoRenderer": {
                            "videoId": "aqz-KE-bpKQ",
                            "title": { "runs": [{ "text": "Big Buck Bunny" }] },
                            "ownerText": { "runs": [{
                                "text": "Blender",
                                "navigationEndpoint": { "browseEndpoint": {
                                    "browseId": "UCSMOQeBJ2RAnuFungnQOxLg"
                                } }
                            }] },
                            "lengthText": { "simpleText": "10:34" },
                            "viewCountText": { "simpleText": "1,234,567 views" },
                            "publishedTimeText": { "simpleText": "16 years ago" },
                            "thumbnail": { "thumbnails": [
                                { "url": "https://i.ytimg.com/vi/aqz-KE-bpKQ/default.jpg",
                                  "width": 120, "height": 90 }
                            ] }
                        } },
                        { "channelRenderer": {
                            "channelId": "UCSMOQeBJ2RAnuFungnQOxLg",
                            "title": { "simpleText": "Blender" },
                            "subscriberCountText": { "simpleText": "1.2M subscribers" }
                        } },
                        { "playlistRenderer": {
                            "playlistId": "PL123",
                            "title": { "simpleText": "Open movies" },
                            "videoCount": "12"
                        } }
                    ] } },
                    { "continuationItemRenderer": {
                        "continuationEndpoint": { "continuationCommand": {
                            "token": "continuation-1"
                        } }
                    } }
                ] } }
            } }
        })
    }

    #[test]
    fn search_page_parses_items_and_continuation() {
        let page = parse_search_response(&search_fixture()).unwrap();
        assert_eq!(page.estimated_results, Some(12345));
        assert_eq!(page.continuation.as_deref(), Some("continuation-1"));
        assert_eq!(page.items.len(), 3);
        match &page.items[0] {
            SearchItem::Video {
                video_id,
                title,
                author,
                channel_id,
                duration_seconds,
                view_count,
                ..
            } => {
                assert_eq!(video_id, "aqz-KE-bpKQ");
                assert_eq!(title, "Big Buck Bunny");
                assert_eq!(author, "Blender");
                assert_eq!(channel_id.as_deref(), Some("UCSMOQeBJ2RAnuFungnQOxLg"));
                assert_eq!(*duration_seconds, Some(634));
                assert_eq!(*view_count, Some(1_234_567));
            }
            other => panic!("expected video, got {other:?}"),
        }
        assert!(matches!(&page.items[1], SearchItem::Channel { .. }));
        match &page.items[2] {
            SearchItem::Playlist { video_count, .. } => {
                assert_eq!(*video_count, Some(12));
            }
            other => panic!("expected playlist, got {other:?}"),
        }
    }

    #[test]
    fn search_continuation_response_and_request() {
        let raw = json!({
            "onResponseReceivedCommands": [{
                "appendContinuationItemsAction": { "continuationItems": [
                    { "itemSectionRenderer": { "contents": [
                        { "videoRenderer": {
                            "videoId": "eRsGy_F2vJk",
                            "title": { "simpleText": "Sintel" },
                            "lengthText": { "simpleText": "14:48" }
                        } }
                    ] } },
                    { "continuationItemRenderer": {
                        "continuationEndpoint": { "continuationCommand": {
                            "token": "continuation-2"
                        } }
                    } }
                ] }
            }]
        });
        let page = parse_search_response(&raw).unwrap();
        assert_eq!(page.items.len(), 1);
        assert_eq!(page.continuation.as_deref(), Some("continuation-2"));

        let body = SearchRequest::continuation("continuation-2").body(&context());
        assert_eq!(body["continuation"], "continuation-2");
        assert!(body.get("query").is_none());
        assert!(body.get("params").is_none());

        let mut request = SearchRequest::new("big buck bunny");
        request.params = Some("EgIQAQ==".into());
        let body = request.body(&context());
        assert_eq!(body["query"], "big buck bunny");
        assert_eq!(body["params"], "EgIQAQ==");
    }

    #[test]
    fn harness_summary_reads_the_2026_12_23_result() {
        let raw = json!({
            "videoId": "jNQXAC9IVRw",
            "steps": {
                "extractor-no-player": {
                    "ok": true, "playability": "OK", "title": "Me at the zoo",
                    "formats": 0, "adaptiveFormats": 14
                },
                "extractor-with-player": {
                    "ok": true, "playability": "OK", "formats": 0,
                    "adaptiveFormats": 14, "formatsWithUrl": 0,
                    "formatsWithSignatureCipher": 0,
                    "serverAbrStreamingUrlLength": 512
                },
                "search": { "ok": true },
                "po-token-mint": {
                    "ok": false, "windowStub": true,
                    "errors": [{ "message": "Could not get integrity token" }]
                }
            }
        });
        let summary = parse_harness_summary(&raw);
        assert_eq!(summary.adaptive_formats, 14);
        assert_eq!(summary.formats_with_url, 0);
        assert!(summary.search_ok);
        assert_eq!(summary.po_token_minted, Some(false));
        assert!(summary.po_token_window_stub);
        assert!(summary.sabr_only());
    }

    struct FakeTransport {
        calls: RefCell<Vec<(String, Value)>>,
        response: Value,
    }

    impl Transport for FakeTransport {
        fn post_json(&self, endpoint: &str, body: &Value) -> Result<Value> {
            self.calls
                .borrow_mut()
                .push((endpoint.to_owned(), body.clone()));
            Ok(self.response.clone())
        }
    }

    struct FakeHttp {
        requests: RefCell<Vec<crate::http::Request>>,
        response: std::result::Result<crate::http::Response, crate::http::Error>,
        headers: Vec<(String, String)>,
    }

    impl crate::http::Transport for FakeHttp {
        fn send(
            &self,
            request: &crate::http::Request,
        ) -> std::result::Result<crate::http::Response, crate::http::Error> {
            self.requests.borrow_mut().push(request.clone());
            self.response.clone()
        }

        fn send_with_headers(
            &self,
            request: &crate::http::Request,
        ) -> std::result::Result<crate::http::ResponseWithHeaders, crate::http::Error> {
            Ok(crate::http::ResponseWithHeaders {
                response: self.send(request)?,
                headers: self.headers.clone(),
            })
        }
    }

    #[test]
    fn http_transport_posts_player_and_search_with_session_headers() {
        let client = Client::new(
            HttpTransport::new(FakeHttp {
                requests: RefCell::new(Vec::new()),
                headers: Vec::new(),
                response: Ok(crate::http::Response {
                    status: 200,
                    body: sabr_player_fixture(2).to_string(),
                }),
            })
            .api_key(Some("key/1".into())),
            context(),
        );
        let info = client
            .video_info(&PlayerRequest::new("jNQXAC9IVRw"))
            .unwrap();
        assert!(matches!(info.playback_route(), PlaybackRoute::Sabr { .. }));
        let requests = client.transport.inner.requests.borrow();
        assert_eq!(
            requests[0].url,
            "https://www.youtube.com/youtubei/v1/player?prettyPrint=false&alt=json&key=key%2F1"
        );
        assert_eq!(requests[0].method, crate::http::Method::Post);
        let header = |name: &str| {
            requests[0]
                .headers
                .iter()
                .find(|(key, _)| key == name)
                .map(|(_, value)| value.as_str())
        };
        assert_eq!(header("Content-Type"), Some("application/json"));
        assert_eq!(header("X-Youtube-Client-Name"), Some("1"));
        assert_eq!(header("X-Youtube-Client-Version"), Some("2.20261223.00.00"));
        assert_eq!(header("X-Goog-Visitor-Id"), Some("visitor-1"));
        let sent: Value = serde_json::from_str(requests[0].body.as_deref().unwrap()).unwrap();
        assert_eq!(sent["videoId"], "jNQXAC9IVRw");
        drop(requests);

        // Search rides the same transport; a JSON error payload on an
        // error status is classified by the parser, not hidden.
        let client = Client::new(
            HttpTransport::new(FakeHttp {
                requests: RefCell::new(Vec::new()),
                headers: Vec::new(),
                response: Ok(crate::http::Response {
                    status: 400,
                    body: r#"{"error":{"code":400,"message":"bad","status":"INVALID_ARGUMENT"}}"#
                        .into(),
                }),
            }),
            context(),
        );
        assert!(matches!(
            client.search(&SearchRequest::new("cats")),
            Err(Error::Api {
                code: Some(400),
                ..
            })
        ));
        assert!(client.transport.inner.requests.borrow()[0]
            .url
            .contains("/youtubei/v1/search?prettyPrint=false&alt=json"));
        assert!(!client.transport.inner.requests.borrow()[0]
            .url
            .contains("key="));

        // Non-JSON and unreachable answers are transport failures;
        // a foreign endpoint never becomes a URL.
        let client = Client::new(
            HttpTransport::new(FakeHttp {
                requests: RefCell::new(Vec::new()),
                headers: Vec::new(),
                response: Err(crate::http::Error::Network("refused".into())),
            }),
            context(),
        );
        assert!(matches!(
            client.search(&SearchRequest::new("cats")),
            Err(Error::Transport(_))
        ));
        assert!(matches!(
            client
                .transport
                .post_json("https://evil.example/x", &json!({})),
            Err(Error::Transport(_))
        ));
        assert!(client.transport.inner.requests.borrow().len() == 1);
    }

    #[test]
    fn http_transport_bounds_timeout_headers_base_url_and_bodies() {
        use std::time::Duration;
        let fake = || FakeHttp {
            requests: RefCell::new(Vec::new()),
            headers: Vec::new(),
            response: Ok(crate::http::Response {
                status: 200,
                body: "{}".into(),
            }),
        };
        // Default and clamped timeouts, response cap on the wire
        // request, and CRLF/oversized body-derived headers dropped.
        let transport = HttpTransport::new(fake()).timeout(Some(Duration::from_secs(3600)));
        let body = json!({"context": {"client": {
            "clientName": "WEB",
            "clientVersion": "2.0\r\nX-Injected: 1",
            "visitorData": "v".repeat(9000),
        }}});
        transport.post_json("/search", &body).unwrap();
        let requests = transport.inner.requests.borrow();
        assert_eq!(requests[0].timeout, Some(Duration::from_secs(60)));
        assert_eq!(requests[0].max_body_bytes, Some(MAX_RESPONSE_BYTES));
        assert!(!requests[0]
            .headers
            .iter()
            .any(|(name, _)| name == "X-Youtube-Client-Version" || name == "X-Goog-Visitor-Id"));
        drop(requests);
        let transport = HttpTransport::new(fake()).timeout(None);
        transport.post_json("/search", &json!({})).unwrap();
        assert_eq!(
            transport.inner.requests.borrow()[0].timeout,
            Some(DEFAULT_TIMEOUT)
        );
        // Plaintext non-loopback, userinfo, and query roots never
        // receive the body; loopback http stays usable for tests.
        for base in [
            "http://www.youtube.com/youtubei/v1",
            "https://user:secret@www.youtube.com/youtubei/v1",
            "https://www.youtube.com/youtubei/v1?key=x",
            "https://www.youtube.com/../youtubei/v1",
        ] {
            let transport = HttpTransport::new(fake()).base_url(base);
            let error = transport.post_json("/player", &json!({})).unwrap_err();
            assert!(matches!(error, Error::Transport(_)), "{base}");
            assert!(!error.to_string().contains("secret"), "{error}");
            assert!(transport.inner.requests.borrow().is_empty(), "{base}");
        }
        // An over-cap request is refused before anything is sent.
        let transport = HttpTransport::new(fake());
        let body = json!({"query": "x".repeat(MAX_REQUEST_BYTES)});
        assert!(matches!(
            transport.post_json("/search", &body),
            Err(Error::Transport(_))
        ));
        assert!(transport.inner.requests.borrow().is_empty());
    }

    #[test]
    fn parsers_cap_arrays_search_walk_and_float_saturation() {
        // Formats/captions/thumbnails stop at their caps; a float
        // itag at 2^64 is refused instead of saturating.
        let format = json!({"itag": 18, "mimeType": "video/mp4"});
        let mut formats = vec![format; MAX_FORMATS + 5];
        formats.push(json!({"itag": 18_446_744_073_709_551_616.0_f64}));
        let track = json!({"baseUrl": "https://www.youtube.com/api/timedtext?v=x",
                            "languageCode": "en"});
        let thumb = json!({"url": "https://i.ytimg.com/x.jpg", "width": 120});
        let raw = json!({
            "playabilityStatus": {"status": "OK"},
            "videoDetails": {"videoId": "x", "thumbnail": {
                "thumbnails": vec![thumb; MAX_THUMBNAILS + 5]}},
            "streamingData": {"formats": formats},
            "captions": {"playerCaptionsTracklistRenderer": {
                "captionTracks": vec![track; MAX_CAPTION_TRACKS + 5]}},
        });
        let info = parse_player_response(&raw).unwrap();
        assert_eq!(info.formats.len(), MAX_FORMATS);
        assert_eq!(info.captions.len(), MAX_CAPTION_TRACKS);
        assert_eq!(info.details.unwrap().thumbnails.len(), MAX_THUMBNAILS);
        // Deep nesting and item floods stay bounded.
        let mut deep = json!({"videoRenderer": {"videoId": "deep"}});
        for _ in 0..500 {
            deep = json!({"contents": [deep]});
        }
        assert!(parse_search_response(&deep).unwrap().items.is_empty());
        let item = json!({"videoRenderer": {"videoId": "x"}});
        let page =
            parse_search_response(&json!({"contents": vec![item; MAX_SEARCH_ITEMS + 5]})).unwrap();
        assert_eq!(page.items.len(), MAX_SEARCH_ITEMS);
    }

    #[test]
    fn blank_and_oversized_fields_are_absent() {
        // A whitespace format URL is not a direct stream, an
        // over-cap title is dropped whole, and a blank search
        // continuation falls back to the query page.
        let raw = json!({
            "playabilityStatus": {"status": "OK"},
            "videoDetails": {"videoId": "x", "title": "t".repeat(MAX_FIELD_BYTES + 1)},
            "streamingData": {"formats": [
                {"itag": 18, "mimeType": "video/mp4", "url": "  "}
            ]},
        });
        let info = parse_player_response(&raw).unwrap();
        assert_eq!(info.formats[0].url_state(), FormatUrl::Absent);
        assert_eq!(info.details.unwrap().title, "");
        let mut request = SearchRequest::new("cats");
        request.continuation = Some("  ".into());
        request.params = Some(String::new());
        let body = request.body(&context());
        assert_eq!(body["query"], "cats");
        assert!(body.get("continuation").is_none());
        assert!(body.get("params").is_none());
        // Bracket-suffix and bad-port authorities are refused;
        // real loopback forms still pass.
        for base in [
            "http://[::1]evil/youtubei/v1",
            "https://www.youtube.com:99999/youtubei/v1",
            "https://www.youtube.com:abc/youtubei/v1",
            "https://.youtube.com/youtubei/v1",
        ] {
            assert!(validate_base_url(base).is_err(), "{base}");
        }
        assert!(validate_base_url("http://[::1]:8080/youtubei/v1").is_ok());
        assert!(validate_base_url("http://localhost:8080/youtubei/v1").is_ok());
    }

    #[test]
    fn ureq_transport_reaches_a_loopback_innertube() {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let body = search_fixture().to_string();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(std::time::Duration::from_secs(5)))
                .unwrap();
            let mut raw = Vec::new();
            let mut chunk = [0u8; 1024];
            loop {
                let read = stream.read(&mut chunk).unwrap();
                if read == 0 {
                    break;
                }
                raw.extend_from_slice(&chunk[..read]);
                let text = String::from_utf8_lossy(&raw);
                if let Some((headers, sent)) = text.split_once("\r\n\r\n") {
                    let length = headers
                        .lines()
                        .find_map(|line| {
                            line.to_ascii_lowercase()
                                .strip_prefix("content-length:")
                                .and_then(|value| value.trim().parse::<usize>().ok())
                        })
                        .unwrap_or(0);
                    if sent.len() >= length {
                        break;
                    }
                }
            }
            let reply = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            stream.write_all(reply.as_bytes()).unwrap();
            String::from_utf8_lossy(&raw).into_owned()
        });
        let client = Client::new(
            HttpTransport::new(crate::http::UreqTransport::new())
                .base_url(base)
                .timeout(Some(std::time::Duration::from_secs(5))),
            context(),
        );
        let page = client
            .search(&SearchRequest::new("big buck bunny"))
            .unwrap();
        assert_eq!(page.items.len(), 3);
        assert_eq!(page.continuation.as_deref(), Some("continuation-1"));
        let raw = server.join().unwrap();
        assert!(
            raw.starts_with("POST /search?prettyPrint=false&alt=json HTTP/1.1"),
            "{raw}"
        );
        assert!(raw.contains(r#""query":"big buck bunny""#), "{raw}");
    }

    #[test]
    fn blank_po_token_and_zero_timestamp_never_reach_the_body() {
        for request in [
            PlayerRequest::new("jNQXAC9IVRw").with_po_token(Some("  ".into())),
            PlayerRequest {
                video_id: "jNQXAC9IVRw".into(),
                po_token: Some(String::new()),
                signature_timestamp: Some(0),
            },
        ] {
            assert!(!request.has_po_token());
            let body = request.body(&context());
            assert!(body.get("serviceIntegrityDimensions").is_none());
            assert!(body.get("playbackContext").is_none());
        }
        // Surrounding whitespace is trimmed, the token itself is not.
        let request = PlayerRequest::new("jNQXAC9IVRw")
            .with_po_token(Some(" token-1 ".into()))
            .with_signature_timestamp(Some(20000));
        assert!(request.has_po_token());
        assert_eq!(
            request.body(&context())["serviceIntegrityDimensions"]["poToken"],
            "token-1"
        );
        // An over-cap token is no token, in the body or a URL.
        let huge = "t".repeat(MAX_TOKEN_BYTES + 1);
        let request = PlayerRequest::new("jNQXAC9IVRw").with_po_token(Some(huge.clone()));
        assert!(!request.has_po_token());
        assert!(request
            .body(&context())
            .get("serviceIntegrityDimensions")
            .is_none());
        assert_eq!(clean_token(Some(&huge)), None);
    }

    #[test]
    fn po_token_rides_format_manifest_and_caption_urls() {
        let mut raw = sabr_player_fixture(0);
        raw["streamingData"]["formats"] = json!([
            { "itag": 18, "mimeType": "video/mp4",
              "url": "https://rr1---sn-abc.googlevideo.com/v18?pot=old&x=1#frag" },
            { "itag": 140, "mimeType": "audio/mp4", "cipher": "s=abc&url=https://rr1---sn-abc.googlevideo.com/a" }
        ]);
        raw["streamingData"]["dashManifestUrl"] =
            json!("https://rr1---sn-abc.googlevideo.com/api/manifest/dash/id/1");
        raw["streamingData"]["hlsManifestUrl"] =
            json!("https://rr1---sn-abc.googlevideo.com/api/manifest/hls_variant/id/1/playlist/index.m3u8");
        raw["captions"]["playerCaptionsTracklistRenderer"]["captionTracks"][0]["baseUrl"] =
            json!("https://www.youtube.com/api/timedtext?v=jNQXAC9IVRw&xosf=1&lang=en");
        let info = parse_player_response(&raw).unwrap();

        // Legacy `cipher` classifies as ciphered, direct URL wins the
        // route, and the SABR entry point remains as fallback.
        assert_eq!(info.ciphered_count(), 1);
        assert_eq!(info.absent_url_count(), 0);
        assert_eq!(info.playback_route(), PlaybackRoute::Direct);
        assert!(info.has_sabr_fallback());
        assert!(!info.retry_with_po_token(false));
        assert_eq!(
            info.formats[0].url_with_po_token(Some("tok/en")).as_deref(),
            Some("https://rr1---sn-abc.googlevideo.com/v18?pot=tok%2Fen&x=1#frag")
        );
        assert_eq!(
            info.formats[0].url_with_po_token(Some(" ")).as_deref(),
            Some("https://rr1---sn-abc.googlevideo.com/v18?pot=old&x=1#frag")
        );
        assert_eq!(info.formats[1].url_with_po_token(Some("token-1")), None);
        assert_eq!(
            info.streaming
                .dash_manifest_url_with_po_token(Some("token-1"))
                .as_deref(),
            Some("https://rr1---sn-abc.googlevideo.com/api/manifest/dash/id/1?pot=token-1&mpd_version=7")
        );
        assert_eq!(
            info.streaming
                .hls_manifest_url_with_po_token(Some("token-1"))
                .as_deref(),
            Some(
                "https://rr1---sn-abc.googlevideo.com/api/manifest/hls_variant/id/1/playlist/index.m3u8?pot=token-1"
            )
        );
        assert_eq!(
            info.captions[0].url_with_po_token(Some("token-1"), "WEB"),
            "https://www.youtube.com/api/timedtext?v=jNQXAC9IVRw&lang=en&potc=1&pot=token-1&c=WEB"
        );
        assert_eq!(
            info.captions[0].url_with_po_token(None, "WEB"),
            "https://www.youtube.com/api/timedtext?v=jNQXAC9IVRw&lang=en&c=WEB"
        );

        // The token rides only to an https googlevideo/youtube
        // host: a plaintext, off-allowlist, userinfo-bearing, or
        // suffix-spoofed URL from the response (or a hand-built
        // struct) comes back unchanged, never with `pot` attached.
        let mut format = info.formats[0].clone();
        for url in [
            "http://rr1---sn-abc.googlevideo.com/v18",
            "https://evil.example/v18",
            "https://rr1.googlevideo.com.evil.example/v18",
            "https://evilgooglevideo.com/v18",
            "https://user@rr1---sn-abc.googlevideo.com/v18",
            "https://rr1---sn-abc.googlevideo.com:8443/v18",
            "https://rr1---sn-abc.googlevideo.com\\@evil.example/v18",
        ] {
            format.url = Some(url.into());
            assert_eq!(
                format.url_with_po_token(Some("token-1")).as_deref(),
                Some(url),
                "{url}"
            );
        }
        let mut streaming = info.streaming.clone();
        streaming.dash_manifest_url = Some("https://evil.example/api/manifest/dash/id/1".into());
        streaming.hls_manifest_url = Some("https://evil.example/live.m3u8".into());
        assert_eq!(
            streaming
                .dash_manifest_url_with_po_token(Some("token-1"))
                .as_deref(),
            Some("https://evil.example/api/manifest/dash/id/1?mpd_version=7")
        );
        assert_eq!(
            streaming
                .hls_manifest_url_with_po_token(Some("token-1"))
                .as_deref(),
            Some("https://evil.example/live.m3u8")
        );
        let mut caption = info.captions[0].clone();
        caption.base_url = "https://evil.example/api/timedtext?v=x&xosf=1".into();
        assert_eq!(
            caption.url_with_po_token(Some("token-1"), "WEB"),
            "https://evil.example/api/timedtext?v=x&c=WEB"
        );
    }

    #[test]
    fn mixed_answers_classify_by_strongest_route() {
        // Ciphered formats plus a SABR URL: decipher first, SABR is
        // the fallback, and a token retry is not the next step.
        let mut raw = sabr_player_fixture(0);
        raw["streamingData"]["adaptiveFormats"] = json!([
            { "itag": 140, "mimeType": "audio/mp4", "signatureCipher": "s=abc" }
        ]);
        let info = parse_player_response(&raw).unwrap();
        assert_eq!(info.playback_route(), PlaybackRoute::NeedsDecipher);
        assert!(info.has_sabr_fallback());
        assert!(!info.retry_with_po_token(false));

        // Manifest plus SABR: SABR wins, token retry may attest it.
        let mut raw = sabr_player_fixture(2);
        raw["streamingData"]["hlsManifestUrl"] = json!("https://rr.example/live.m3u8");
        let info = parse_player_response(&raw).unwrap();
        assert!(matches!(info.playback_route(), PlaybackRoute::Sabr { .. }));
        assert!(info.retry_with_po_token(false));

        // Empty strings are absent values, not URLs: no streams.
        let raw = json!({
            "playabilityStatus": { "status": "OK" },
            "streamingData": {
                "formats": [{ "itag": 18.0, "mimeType": "video/mp4",
                              "url": "", "signatureCipher": "" }],
                "serverAbrStreamingUrl": ""
            }
        });
        let info = parse_player_response(&raw).unwrap();
        assert_eq!(info.formats[0].itag, 18);
        assert_eq!(info.playback_route(), PlaybackRoute::NoStreams);
        assert!(info.retry_with_po_token(false));

        // Bot check: reason from the error screen, token retry helps.
        let raw = json!({
            "responseContext": { "visitorData": "visitor-2" },
            "playabilityStatus": {
                "status": "LOGIN_REQUIRED",
                "errorScreen": { "playerErrorMessageRenderer": {
                    "subreason": { "runs": [{ "text": "Sign in to confirm " },
                                            { "text": "you're not a bot" }] }
                } }
            }
        });
        let info = parse_player_response(&raw).unwrap();
        assert_eq!(info.visitor_data.as_deref(), Some("visitor-2"));
        assert_eq!(
            info.playability.reason.as_deref(),
            Some("Sign in to confirm you're not a bot")
        );
        assert!(info.retry_with_po_token(false));

        // API error shapes beyond the usual object.
        for raw in [
            json!({ "error": "quota exceeded" }),
            json!({ "error": { "errors": [{ "message": "bad key" }] } }),
        ] {
            assert!(matches!(
                parse_player_response(&raw),
                Err(Error::Api { message, .. }) if !message.is_empty()
            ));
        }
    }

    #[test]
    fn harness_summary_reads_verdict_and_successful_mint() {
        // The jsdom run: verdict present, mint ok, lengths only.
        let raw = json!({
            "schemaVersion": 1,
            "kind": "opentubex-youtubei-harness",
            "anonymous": true,
            "videoId": "jNQXAC9IVRw",
            "steps": {
                "extractor-with-player": {
                    "ok": true, "playability": "OK", "formats": 0,
                    "adaptiveFormats": 14, "formatsWithUrl": 0,
                    "formatsWithSignatureCipher": 0,
                    "serverAbrStreamingUrlLength": 512
                },
                "search": { "ok": true },
                "po-token-mint": {
                    "ok": true, "windowStub": false,
                    "tokenLength": 128, "validForSecs": 43100
                }
            },
            "verdict": {
                "videoOk": true, "playability": "OK",
                "streamingMode": "sabr-only",
                "formatsWithUrl": 0, "formatsWithSignatureCipher": 0,
                "serverAbrStreamingUrlPresent": true, "searchOk": true,
                "poToken": { "attempted": true, "ok": true, "windowStub": false }
            }
        });
        let summary = parse_harness_summary(&raw);
        assert_eq!(summary.schema_version, Some(1));
        assert_eq!(summary.streaming_mode, StreamingMode::SabrOnly);
        assert!(summary.sabr_only());
        assert_eq!(summary.po_token_minted, Some(true));
        assert!(!summary.po_token_window_stub);
        assert_eq!(summary.po_token_length, Some(128));
        assert_eq!(summary.po_token_valid_for_secs, Some(43100));

        // A verdict that measured direct URLs outranks stale counts.
        let mut raw = raw;
        raw["verdict"]["streamingMode"] = json!("direct-urls");
        let summary = parse_harness_summary(&raw);
        assert_eq!(summary.streaming_mode, StreamingMode::DirectUrls);
        assert!(!summary.sabr_only());
    }

    #[test]
    fn transport_errors_api_string_cap_and_debug_are_sanitized() {
        // A transport failure whose text embeds the request URL
        // (session `key` in its query) reaches the caller as a
        // fixed label, whatever variant carried it.
        let secret_url =
            "https://www.youtube.com/youtubei/v1/player?prettyPrint=false&key=secret-key";
        for failure in [
            crate::http::Error::Network(format!("failed to connect to {secret_url}")),
            crate::http::Error::InvalidJson {
                status: 200,
                body: "secret-body".into(),
                message: format!("bad json from {secret_url}"),
            },
            crate::http::Error::Http {
                status: 403,
                body: "secret-body".into(),
            },
            crate::http::Error::Timeout,
            crate::http::Error::TooLarge,
        ] {
            let transport = HttpTransport::new(FakeHttp {
                requests: RefCell::new(Vec::new()),
                headers: Vec::new(),
                response: Err(failure),
            })
            .api_key(Some("secret-key".into()));
            let error = transport.post_json("/player", &json!({})).unwrap_err();
            assert!(!error.to_string().contains("secret"), "{error}");
            assert!(!format!("{error:?}").contains("secret"), "{error:?}");
        }
        // A rejected endpoint is not echoed either: it can carry
        // the key in a query string of its own.
        let transport = HttpTransport::new(FakeHttp {
            requests: RefCell::new(Vec::new()),
            headers: Vec::new(),
            response: Ok(crate::http::Response {
                status: 200,
                body: "{}".into(),
            }),
        });
        let error = transport
            .post_json("/player?key=secret-key", &json!({}))
            .unwrap_err();
        assert!(!error.to_string().contains("secret"), "{error}");

        // The bare-string error shape is capped at the field
        // budget like the object shapes, on a char boundary.
        let raw = json!({ "error": "é".repeat(MAX_FIELD_BYTES) });
        let Err(Error::Api { message, .. }) = parse_player_response(&raw) else {
            panic!("bare-string error must classify as Api");
        };
        assert!(message.len() <= MAX_FIELD_BYTES, "{}", message.len());
        assert!(message.len() > MAX_FIELD_BYTES - 2, "{}", message.len());

        // Debug redacts visitor data, params/continuation, format
        // URL/cipher, manifest URLs, and the caption base URL,
        // while keeping the non-session fields readable.
        let mut raw = sabr_player_fixture(0);
        raw["responseContext"] = json!({ "visitorData": "secret-visitor" });
        raw["streamingData"]["formats"] = json!([
            { "itag": 18, "mimeType": "video/mp4",
              "url": "https://rr.example/v18?sig=secret-url" },
            { "itag": 140, "mimeType": "audio/mp4",
              "signatureCipher": "s=secret-cipher&url=https://rr.example/a" }
        ]);
        raw["streamingData"]["dashManifestUrl"] =
            json!("https://rr.example/api/manifest/dash/id/secret-dash");
        raw["streamingData"]["hlsManifestUrl"] =
            json!("https://rr.example/api/manifest/hls/id/secret-hls");
        raw["captions"]["playerCaptionsTracklistRenderer"]["captionTracks"][0]["baseUrl"] =
            json!("https://www.youtube.com/api/timedtext?sig=secret-caption");
        let info = parse_player_response(&raw).unwrap();
        let page = SearchPage {
            visitor_data: Some("secret-visitor".into()),
            items: Vec::new(),
            continuation: Some("secret-continuation".into()),
            estimated_results: Some(1),
        };
        let mut search = SearchRequest::new("cats");
        search.params = Some("secret-params".into());
        search.continuation = Some("secret-continuation".into());
        let mut session = context();
        session.visitor_data = Some("secret-visitor".into());
        for printed in [
            format!("{session:?}"),
            format!("{search:?}"),
            format!("{info:?}"),
            format!("{:?}", info.formats[0]),
            format!("{:?}", info.streaming),
            format!("{:?}", info.captions[0]),
            format!("{page:?}"),
        ] {
            assert!(!printed.contains("secret"), "{printed}");
        }
        // The values themselves are untouched, only unprinted.
        assert_eq!(info.visitor_data.as_deref(), Some("secret-visitor"));
        assert!(info.formats[0].url.is_some());
        assert!(info.captions[0].base_url.contains("secret-caption"));
        assert!(format!("{:?}", info.formats[0]).contains("18"));
        assert!(format!("{:?}", info.captions[0]).contains("en"));
    }

    #[test]
    fn client_joins_request_and_parser_without_network() {
        let client = Client::new(
            FakeTransport {
                calls: RefCell::new(Vec::new()),
                response: sabr_player_fixture(14),
            },
            context(),
        );
        let info = client
            .video_info(&PlayerRequest::new("jNQXAC9IVRw"))
            .unwrap();
        assert!(matches!(info.playback_route(), PlaybackRoute::Sabr { .. }));
        let calls = client.transport.calls.borrow();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].0, "/player");
        assert_eq!(calls[0].1["videoId"], "jNQXAC9IVRw");
    }

    #[test]
    fn malformed_or_oversized_request_fields_fail_before_transport() {
        let make_client = |context: ClientContext, response: Value| {
            Client::new(
                FakeTransport {
                    calls: RefCell::new(Vec::new()),
                    response,
                },
                context,
            )
        };
        // Context fields: malformed or oversized values are an
        // honest local error, nothing reaches the (bridge)
        // transport, and the value is never echoed.
        for mutate in [
            |c: &mut ClientContext| c.client_version = "latest".into(),
            |c: &mut ClientContext| c.client_version = "2.2026\r\nX-Injected: 1".into(),
            |c: &mut ClientContext| c.client_version = "2.".repeat(20),
            |c: &mut ClientContext| c.hl = String::new(),
            |c: &mut ClientContext| c.hl = "secret marker with spaces".into(),
            |c: &mut ClientContext| c.gl = "U".repeat(MAX_LOCALE_BYTES + 1),
        ] {
            let mut bad = context();
            mutate(&mut bad);
            let client = make_client(bad, sabr_player_fixture(0));
            let error = client
                .video_info(&PlayerRequest::new("jNQXAC9IVRw"))
                .unwrap_err();
            assert!(matches!(error, Error::InvalidRequest(_)), "{error}");
            assert!(!error.to_string().contains("secret"), "{error}");
            assert_eq!(error.retry_delay(0), None);
            assert!(!error.retryable_on_other_backend());
            assert!(client.transport.calls.borrow().is_empty());
        }
        // Request fields: the same, on both endpoints.
        let client = make_client(context(), sabr_player_fixture(0));
        for video_id in [
            String::new(),
            "a b".into(),
            "a".repeat(MAX_VIDEO_ID_BYTES + 1),
        ] {
            assert!(matches!(
                client.video_info(&PlayerRequest::new(video_id)),
                Err(Error::InvalidRequest(_))
            ));
        }
        assert!(client.transport.calls.borrow().is_empty());
        let client = make_client(context(), search_fixture());
        assert!(matches!(
            client.search(&SearchRequest::new("q".repeat(MAX_QUERY_BYTES + 1))),
            Err(Error::InvalidRequest(_))
        ));
        assert!(client.transport.calls.borrow().is_empty());

        // Boundary-valid values still go through: a padded
        // version (sent trimmed), a 256-byte ID, a 4 KiB query,
        // and a continuation beside a stale oversized query that
        // is never sent.
        let mut padded = context();
        padded.client_version = " 2.20261223.00.00 ".into();
        padded.hl = "zh-Hans".into();
        let client = make_client(padded, sabr_player_fixture(0));
        client
            .video_info(&PlayerRequest::new("a".repeat(MAX_VIDEO_ID_BYTES)))
            .unwrap();
        let calls = client.transport.calls.borrow();
        assert_eq!(
            calls[0].1["context"]["client"]["clientVersion"],
            "2.20261223.00.00"
        );
        assert_eq!(calls[0].1["context"]["client"]["hl"], "zh-Hans");
        drop(calls);
        let client = make_client(context(), search_fixture());
        client
            .search(&SearchRequest::new("q".repeat(MAX_QUERY_BYTES)))
            .unwrap();
        let mut continuation = SearchRequest::continuation("continuation-2");
        continuation.query = "q".repeat(MAX_QUERY_BYTES + 1);
        client.search(&continuation).unwrap();
        let calls = client.transport.calls.borrow();
        assert!(calls[1].1.get("query").is_none());
        assert_eq!(calls[1].1["continuation"], "continuation-2");
        drop(calls);

        // Caption client name: valid tokens ride, oversized or
        // control-bearing ones are omitted, never copied whole.
        let info = parse_player_response(&sabr_player_fixture(0)).unwrap();
        let caption = &info.captions[0];
        assert!(caption
            .url_with_po_token(None, "VISIONOS")
            .contains("c=VISIONOS"));
        for bad in [
            "c".repeat(MAX_CAPTION_CLIENT_BYTES + 1),
            "WEB\r\nX: 1".into(),
        ] {
            let url = caption.url_with_po_token(None, &bad);
            assert!(!url.contains("c="), "{url}");
            assert!(!url.contains("secret"), "{url}");
        }
    }
}

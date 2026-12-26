//! Raw attestation producer: the watch page's `window.ytAtN(...)`
//! challenge plus the `/att/get` fallback, anonymously.
//!
//! This is the missing producer in front of the PO-token mint. The
//! mint itself (BotGuard interpreter, `GenerateIT`, `WebPoMinter`)
//! stays in the thin JS bridge (`rust/bridge/player-bridge.js`
//! `mintPoToken`, ported from `src/botGuardScript.js`); what it
//! consumes is `initialAttestationData`, `context`, and `ytConfig`,
//! and until now nothing in Rust produced them: `opentubex-web`
//! only carried them when a raw answer already contained them.
//!
//! Source behavior this preserves:
//! - `getHTMLPage` / `getWatchHTMLWatchPage`
//!   (`src/renderer/helpers/api/local.js`): GET
//!   `https://www.youtube.com/watch?v=<id>&bpctr=9999999999&has_verified=1&hl=<lang>`
//!   with an `Accept-Language` header and manual redirects, where a
//!   redirect or 429 is YouTube's rate-limit / IP-block flow, then
//!   `ytcfg.set({...});` and `window.ytAtN({...})` are extracted with
//!   the source's shortest-object regexes (the same extraction
//!   `opentubex-core`'s `local_html_page` ported; this crate does
//!   not depend on core, so the two extractors live here too).
//! - The attestation object is a loose JS literal (single quotes,
//!   unquoted keys, trailing commas, `\x` escapes), parsed the way
//!   bgutils-js `parseLooseJSON` parses it (`LuanRT/BgUtils`
//!   `src/utils/helpers.ts`, checked through Context7): trailing
//!   commas dropped, single-quoted strings converted, unquoted keys
//!   quoted, then JSON, then `\xHH` decoded in every string value
//!   and string values that themselves hold JSON parsed recursively.
//!   One deliberate difference: the transforms here are string-aware,
//!   so a `,]` or `'...'` inside a string value is data, where the
//!   regex version rewrites it.
//! - `botGuardScript.js` / bridge `mintPoToken`: a `bgChallenge`
//!   without an interpreter URL is completed by POSTing
//!   `{ engagementType: "ENGAGEMENT_TYPE_UNBOUND", eacrToken: T,
//!   context }` to `/youtubei/v1/att/get?prettyPrint=false&alt=json`
//!   with `Accept: */*`, `Content-Type: application/json`,
//!   `X-Goog-Visitor-Id`, `X-Youtube-Client-Version`, and
//!   `X-Youtube-Client-Name: 1`, credentials omitted; the answer
//!   replaces `R`. A protocol-relative interpreter URL is pinned to
//!   HTTPS.
//!
//! Boundaries: anonymous means no `Cookie` and no `Authorization`
//! header is ever sent (the Electron `X-Cookie` time-zone header of
//! `getHTMLPage` is not sent either), and errors name a status or a
//! field, never a body, URL, or token. The home-page fallback
//! `getWatchHTMLWatchPage` uses when the watch page is blocked, and
//! minting/refreshing the token, stay with the caller: a blocked
//! watch page is [`Error::Blocked`] so the caller can decide.
//! Both requests are manual-redirect and body-capped at the
//! transport (`Request::manual_redirects` / `max_body_bytes`): a
//! followed watch-page redirect would hide the block flow above,
//! a followed `/att/get` 307/308 would re-send the `eacrToken`
//! body to an unchecked `Location`, and the caps bind while the
//! body is read, not after it is fully in memory. The values
//! carried onward are capped too (`ytConfig`, `context`, and the
//! whole attestation object, on the page-derived and the
//! caller-built path alike), so a hostile page or caller cannot
//! make the `/att/get` POST body, the IPC result, or the mint
//! input arbitrarily large through a sibling field no narrower
//! cap names, and a caller timeout is clamped to
//! [`MAX_TIMEOUT`] per request so one produce call (watch page
//! plus `/att/get`) cannot hold a caller's single-flight slot
//! for an unbounded budget.
//!
//! Shell entry: [`produce_raw_attestation_anonymous`] (or a kept
//! [`anonymous_transport`] with [`produce_raw_attestation`]), then
//! [`RawAttestation::to_json`] under the bridge's field names.

use std::fmt;
use std::time::Duration;

use serde_json::{json, Value};

use crate::http::{Error as HttpError, Request, Transport, UreqTransport};

/// Where a missing interpreter URL is fetched from
/// (`botGuardScript.js`, bridge `mintPoToken`).
pub const ATTESTATION_URL: &str =
    "https://www.youtube.com/youtubei/v1/att/get?prettyPrint=false&alt=json";

/// Per-request budget when the caller passes none: the
/// `REQUEST_TIMEOUT_MS` of `botGuardScript.js`.
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(10);

/// Longest per-request budget a caller may ask for. A produce
/// call makes at most two requests, so this also bounds the
/// whole call at twice this; a larger ask is clamped, not
/// honored, because the shell holds its single-flight slot for
/// the duration and a hung answer must not hold it for hours.
pub const MAX_TIMEOUT: Duration = Duration::from_secs(30);

/// The per-request budget actually used: the caller's, the
/// default when none or zero (a zero budget would fail every
/// request instantly, as the Innertube and SABR transports also
/// treat it), never past [`MAX_TIMEOUT`].
fn bounded_timeout(timeout: Option<Duration>) -> Duration {
    match timeout {
        Some(timeout) if !timeout.is_zero() => timeout.min(MAX_TIMEOUT),
        _ => DEFAULT_TIMEOUT,
    }
}

/// Longest watch page accepted. Real pages are one to two
/// megabytes; the cap stops a broken or hostile answer from being
/// scanned and copied without bound.
pub const MAX_WATCH_PAGE_BYTES: usize = 8 * 1024 * 1024;

/// Longest extracted `ytAtN` object accepted. The challenge program
/// inside is tens of kilobytes; this is headroom, not a target.
pub const MAX_ATTESTATION_BYTES: usize = 1024 * 1024;

/// Longest `/att/get` answer accepted, same reasoning as
/// [`MAX_ATTESTATION_BYTES`].
pub const MAX_ATT_GET_BYTES: usize = 1024 * 1024;

/// Longest `ytConfig` accepted, serialized. A real watch page's
/// `ytcfg` is tens of kilobytes; without this cap the page cap
/// alone would let it reach most of [`MAX_WATCH_PAGE_BYTES`]
/// and ride onward into the mint and across IPC at that size.
pub const MAX_YT_CONFIG_BYTES: usize = 1024 * 1024;

/// Longest `context` accepted, serialized. A real
/// `INNERTUBE_CONTEXT` is a few kilobytes, and this value is
/// POSTed verbatim as the `/att/get` body, so its cap is also
/// the bound on that request's amplification.
pub const MAX_CONTEXT_BYTES: usize = 256 * 1024;

/// Longest `eacrToken` (`initialAttestationData.T`) sent. Real
/// values are far smaller; the cap keeps a forged raw value from
/// being POSTed unbounded.
const MAX_EACR_TOKEN_BYTES: usize = 16 * 1024;

/// Longest interpreter URL accepted.
const MAX_INTERPRETER_URL_BYTES: usize = 8 * 1024;

/// Deepest stringified-JSON nesting `parseLooseJSON` normalization
/// follows. The source recurses without a cap; real challenges nest
/// a level or two.
const MAX_NORMALIZE_DEPTH: usize = 32;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// Non-2xx answer; `what` is `watch page` or `att/get`. The
    /// body is never carried: it can echo session material.
    Http {
        status: u16,
        what: &'static str,
    },
    /// The watch page redirected or answered 429: YouTube's
    /// rate-limit / IP-block flow (`isIpBlock` in `getHTMLPage`).
    Blocked {
        status: u16,
    },
    /// Transport failure, sanitized: the underlying message can
    /// embed the request URL, so it is not carried.
    Network,
    Timeout,
    /// Body over its cap; `what` names which body.
    TooLarge {
        what: &'static str,
    },
    /// Missing or malformed attestation data; the message names
    /// the field, never its value.
    Protocol(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Http { status, what } => {
                write!(f, "YouTube returned HTTP {status} for the {what}")
            }
            Error::Blocked { status } => {
                write!(f, "YouTube blocked the watch page request (HTTP {status})")
            }
            Error::Network => write!(f, "attestation request failed (network error)"),
            Error::Timeout => write!(f, "attestation request timed out"),
            Error::TooLarge { what } => write!(f, "{what} exceeds the size limit"),
            Error::Protocol(message) => write!(f, "attestation protocol error: {message}"),
        }
    }
}

impl std::error::Error for Error {}

fn transport_error(error: HttpError, what: &'static str) -> Error {
    match error {
        HttpError::Timeout => Error::Timeout,
        HttpError::TooLarge => Error::TooLarge { what },
        // Every other transport message can embed a URL or a body.
        _ => Error::Network,
    }
}

/// The raw inputs the bridge mint consumes, produced from the watch
/// page (and `/att/get` when the page's challenge needed it).
#[derive(Clone, PartialEq)]
pub struct RawAttestation {
    /// `{ R: { bgChallenge: {...} }, T: <eacrToken>, ... }`, with
    /// `R` replaced by the `/att/get` answer when that ran.
    pub initial_attestation_data: Value,
    /// The page's `ytcfg` object (BotGuard reads `EVENT_ID`).
    pub yt_config: Value,
    /// `ytcfg.INNERTUBE_CONTEXT`, the session context the mint and
    /// `/att/get` carry.
    pub context: Value,
    /// Whether `R` came from `/att/get` instead of the watch page.
    pub challenge_from_att_get: bool,
}

/// Redacted: attestation, config, and context are session material
/// and must not reach a log through `{:?}`.
impl fmt::Debug for RawAttestation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RawAttestation")
            .field("initial_attestation_data", &"<redacted>")
            .field("yt_config", &"<redacted>")
            .field("context", &"<redacted>")
            .field("challenge_from_att_get", &self.challenge_from_att_get)
            .finish()
    }
}

impl RawAttestation {
    /// The BotGuard interpreter URL, protocol-relative pinned to
    /// HTTPS. `None` when the challenge carries none yet (the
    /// `/att/get` case); an error when it carries a non-string or
    /// a non-HTTPS value, so a shell reading it directly never
    /// receives a URL [`resolve_attestation`] would refuse.
    pub fn interpreter_url(&self) -> Result<Option<String>, Error> {
        let url = interpreter_url(&self.initial_attestation_data)?;
        if let Some(url) = &url {
            validate_interpreter_url(url)?;
        }
        Ok(url)
    }

    /// The bridge's own field names (`mintPoToken` options, the
    /// watch document's mint fields), so a shell merges or forwards
    /// this object without re-typing the camelCase keys. The values
    /// are session material: serialize toward the mint only, never
    /// into a log.
    pub fn to_json(&self) -> Value {
        json!({
            "initialAttestationData": self.initial_attestation_data,
            "ytConfig": self.yt_config,
            "context": self.context,
            "challengeFromAttGet": self.challenge_from_att_get,
        })
    }
}

/// The production transport for attestation: the crate's anonymous
/// ureq agent, exactly as the shell builds it for Invidious and
/// SABR. It keeps no cookies and deliberately reads no proxy from
/// the environment ([`UreqTransport::new`]): the `/att/get` body
/// carries the `eacrToken`, so an environment-named proxy must
/// never route it. A shell that produces repeatedly keeps one of
/// these and passes it to [`produce_raw_attestation`].
pub fn anonymous_transport() -> UreqTransport {
    UreqTransport::new()
}

/// [`produce_raw_attestation`] over [`anonymous_transport`]: the
/// one call a shell command needs, with no transport choice left
/// to get wrong.
pub fn produce_raw_attestation_anonymous(
    video_id: &str,
    language: &str,
    timeout: Option<Duration>,
) -> Result<RawAttestation, Error> {
    produce_raw_attestation(&anonymous_transport(), video_id, language, timeout)
}

/// Produce raw attestation for one video: fetch the watch page
/// anonymously, then complete the challenge through `/att/get` if
/// the page's `bgChallenge` has no interpreter URL.
pub fn produce_raw_attestation(
    transport: &dyn Transport,
    video_id: &str,
    language: &str,
    timeout: Option<Duration>,
) -> Result<RawAttestation, Error> {
    let raw = fetch_watch_attestation(transport, video_id, language, timeout)?;
    resolve_attestation(transport, raw, timeout)
}

/// Fetch and parse the watch page only; the result may still need
/// [`resolve_attestation`] before the mint can use it.
pub fn fetch_watch_attestation(
    transport: &dyn Transport,
    video_id: &str,
    language: &str,
    timeout: Option<Duration>,
) -> Result<RawAttestation, Error> {
    // The id and language are interpolated into the URL; only the
    // shapes YouTube itself uses may pass, so neither can smuggle
    // extra query parameters into the request.
    if video_id.is_empty()
        || video_id.len() > 64
        || !video_id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
    {
        return Err(Error::Protocol("video id has an unexpected shape".into()));
    }
    // Digits pass after the first letter: `es-419` is a real `hl`.
    if language.len() < 2
        || language.len() > 16
        || !language.as_bytes()[0].is_ascii_alphabetic()
        || !language
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
    {
        return Err(Error::Protocol("language has an unexpected shape".into()));
    }
    let url = format!(
        "https://www.youtube.com/watch?v={video_id}&bpctr=9999999999&has_verified=1&hl={language}"
    );
    let request = Request::get(url)
        .header("Accept-Language", language)
        .timeout(bounded_timeout(timeout))
        .manual_redirects()
        .max_body_bytes(MAX_WATCH_PAGE_BYTES);
    let response = transport
        .send(&request)
        .map_err(|error| transport_error(error, "watch page"))?;
    if (300..400).contains(&response.status) || response.status == 429 {
        return Err(Error::Blocked {
            status: response.status,
        });
    }
    if !response.ok() {
        return Err(Error::Http {
            status: response.status,
            what: "watch page",
        });
    }
    parse_watch_page(&response.body)
}

/// Parse a watch page body into raw attestation. Pure, so fixtures
/// and a caller that already fetched the page share one path.
pub fn parse_watch_page(html: &str) -> Result<RawAttestation, Error> {
    if html.len() > MAX_WATCH_PAGE_BYTES {
        return Err(Error::TooLarge { what: "watch page" });
    }
    let yt_config_text =
        extract_ytcfg(html).ok_or_else(|| Error::Protocol("watch page has no ytcfg".into()))?;
    // Judged on the text, before parsing copies it into a Value
    // the mint and IPC would then carry at page size.
    if yt_config_text.len() > MAX_YT_CONFIG_BYTES {
        return Err(Error::TooLarge { what: "ytConfig" });
    }
    let yt_config: Value = serde_json::from_str(yt_config_text)
        .map_err(|_| Error::Protocol("watch page ytcfg is not valid JSON".into()))?;
    if !yt_config.is_object() {
        return Err(Error::Protocol("watch page ytcfg is not an object".into()));
    }
    let context = yt_config
        .get("INNERTUBE_CONTEXT")
        .filter(|context| context.is_object())
        .ok_or_else(|| {
            Error::Protocol("watch page ytcfg has no INNERTUBE_CONTEXT object".into())
        })?;
    let attestation_text = extract_attestation(html)
        .ok_or_else(|| Error::Protocol("watch page has no attestation challenge".into()))?;
    if attestation_text.len() > MAX_ATTESTATION_BYTES {
        return Err(Error::TooLarge {
            what: "attestation data",
        });
    }
    let initial_attestation_data = parse_loose_json(attestation_text)?;
    validate_attestation_shape(&initial_attestation_data)?;
    // The context cap is judged on the borrowed value, before the
    // clone below copies it out of the config: a context past its
    // budget must not be duplicated on its way to rejection.
    if !serialized_within(context, MAX_CONTEXT_BYTES) {
        return Err(Error::TooLarge { what: "context" });
    }
    let context = context.clone();
    let raw = RawAttestation {
        initial_attestation_data,
        yt_config,
        context,
        challenge_from_att_get: false,
    };
    // The loose parse can expand the attestation text (unquoted
    // keys gain quotes) and `context` is only bounded by the
    // `ytcfg` text cap above, so the carried sizes are judged
    // here too, not only on the caller-built path.
    validate_carried_sizes(&raw)?;
    Ok(raw)
}

/// Complete a raw attestation whose challenge has no interpreter
/// URL through `/att/get`; one that already has one is validated
/// and returned unchanged, with no request made.
pub fn resolve_attestation(
    transport: &dyn Transport,
    mut raw: RawAttestation,
    timeout: Option<Duration>,
) -> Result<RawAttestation, Error> {
    // A caller-built value gets the same shape promise
    // `parse_watch_page` makes, or the mint fails on it later.
    if !raw.yt_config.is_object() {
        return Err(Error::Protocol("ytConfig must be an object".into()));
    }
    if !raw.context.is_object() {
        return Err(Error::Protocol("context must be an object".into()));
    }
    validate_attestation_shape(&raw.initial_attestation_data)?;
    if let Some(url) = interpreter_url(&raw.initial_attestation_data)? {
        validate_interpreter_url(&url)?;
        // The field-specific challenge caps first, so an oversized
        // `program` is named as such; the carried sizes after.
        validate_challenge(&raw.initial_attestation_data["R"])?;
        validate_carried_sizes(&raw)?;
        return Ok(raw);
    }
    // Before any request: an oversized `context` must not become
    // the `/att/get` POST body, and oversized carried values
    // must not reach the mint through this path either.
    validate_carried_sizes(&raw)?;

    let eacr_token = raw
        .initial_attestation_data
        .get("T")
        .and_then(Value::as_str)
        .filter(|token| !token.is_empty() && token.len() <= MAX_EACR_TOKEN_BYTES)
        .ok_or_else(|| {
            Error::Protocol(
                "initialAttestationData.T is missing, so /att/get cannot be asked".into(),
            )
        })?
        .to_owned();
    let client = raw
        .context
        .get("client")
        .filter(|client| client.is_object())
        .ok_or_else(|| Error::Protocol("context.client must be an object".into()))?;
    // Both values become headers; a page-issued value with a line
    // break or other non-visible byte would otherwise surface as
    // an opaque transport failure (or, on a lax transport, a
    // smuggled header), so the shape is judged here, by field.
    let client_version = client
        .get("clientVersion")
        .and_then(Value::as_str)
        .filter(|version| version.len() <= 256 && header_safe(version))
        .ok_or_else(|| Error::Protocol("context.client.clientVersion is missing".into()))?
        .to_owned();
    // Anonymous: the visitor id the page itself issued rides along
    // when present, as in the source; no cookie or authorization
    // header is ever added. An unusable one is omitted, not fatal:
    // the header is optional in the source too.
    let visitor_data = client
        .get("visitorData")
        .and_then(Value::as_str)
        .filter(|visitor| visitor.len() <= MAX_EACR_TOKEN_BYTES && header_safe(visitor))
        .map(str::to_owned);

    let body = json!({
        "engagementType": "ENGAGEMENT_TYPE_UNBOUND",
        "eacrToken": eacr_token,
        "context": raw.context,
    });
    let mut request = Request::post(ATTESTATION_URL, body.to_string())
        .header("Accept", "*/*")
        .header("Content-Type", "application/json")
        .header("X-Youtube-Client-Version", &client_version)
        .header("X-Youtube-Client-Name", "1")
        .timeout(bounded_timeout(timeout))
        .manual_redirects()
        .max_body_bytes(MAX_ATT_GET_BYTES);
    if let Some(visitor_data) = &visitor_data {
        request = request.header("X-Goog-Visitor-Id", visitor_data);
    }
    let response = transport
        .send(&request)
        .map_err(|error| transport_error(error, "att/get answer"))?;
    if !response.ok() {
        return Err(Error::Http {
            status: response.status,
            what: "att/get",
        });
    }
    if response.body.len() > MAX_ATT_GET_BYTES {
        return Err(Error::TooLarge {
            what: "att/get answer",
        });
    }
    let challenge: Value = serde_json::from_str(&response.body)
        .map_err(|_| Error::Protocol("att/get answer is not valid JSON".into()))?;
    if !challenge.is_object() || !challenge["bgChallenge"].is_object() {
        return Err(Error::Protocol(
            "att/get answer has no bgChallenge object".into(),
        ));
    }
    // The answer replaces `R`; `T` and any sibling keys stay, as
    // the mint still reads them from the same object.
    let mut initial = raw.initial_attestation_data.clone();
    initial["R"] = challenge;
    let url = interpreter_url(&initial)?.ok_or_else(|| {
        Error::Protocol("att/get answer has no bgChallenge interpreterUrl".into())
    })?;
    validate_interpreter_url(&url)?;
    validate_challenge(&initial["R"])?;
    // The replaced `R` plus the surviving siblings can pass the
    // whole-object cap even though each half was inside its own.
    if !serialized_within(&initial, MAX_ATTESTATION_BYTES) {
        return Err(Error::TooLarge {
            what: "initialAttestationData",
        });
    }
    raw.initial_attestation_data = initial;
    raw.challenge_from_att_get = true;
    Ok(raw)
}

/// `initialAttestationData.R.bgChallenge` must be an object before
/// anything else is read from it (the mint's own first check).
fn validate_attestation_shape(initial: &Value) -> Result<(), Error> {
    if !initial.is_object() || !initial["R"].is_object() {
        return Err(Error::Protocol(
            "initialAttestationData.R must be an object".into(),
        ));
    }
    if !initial["R"]["bgChallenge"].is_object() {
        return Err(Error::Protocol(
            "attestation data has no bgChallenge object".into(),
        ));
    }
    Ok(())
}

/// The interpreter URL inside `R.bgChallenge`, if any. A missing,
/// null, or empty wrapped value is the `/att/get` case; a
/// non-string one is corruption the mint would refuse.
fn interpreter_url(initial: &Value) -> Result<Option<String>, Error> {
    let wrapped = &initial["R"]["bgChallenge"]["interpreterUrl"]
        ["privateDoNotAccessOrElseTrustedResourceUrlWrappedValue"];
    match wrapped {
        Value::Null => Ok(None),
        Value::String(url) if url.is_empty() => Ok(None),
        Value::String(url) => {
            // Judged before the clone: a caller-built value past
            // the URL cap must not be copied whole for
            // `validate_interpreter_url` to refuse after. The
            // protocol-relative form gains `https:` (6 bytes).
            let final_len = url.len() + usize::from(url.starts_with("//")) * 6;
            if final_len > MAX_INTERPRETER_URL_BYTES {
                return Err(Error::Protocol(
                    "bgChallenge interpreterUrl is not an https URL".into(),
                ));
            }
            Ok(Some(match url.strip_prefix("//") {
                Some(rest) => format!("https://{rest}"),
                None => url.clone(),
            }))
        }
        _ => Err(Error::Protocol(
            "bgChallenge interpreterUrl is not a string".into(),
        )),
    }
}

/// Whether `value` serializes within `cap` bytes, judged by
/// serializing into a counting writer that refuses past the cap
/// instead of materializing the whole string to measure it. A
/// `Value` serializes infallibly apart from the writer, so any
/// error is the cap.
fn serialized_within(value: &Value, cap: usize) -> bool {
    struct CapWriter {
        remaining: usize,
    }
    impl std::io::Write for CapWriter {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            if buf.len() > self.remaining {
                return Err(std::io::Error::from(std::io::ErrorKind::InvalidData));
            }
            self.remaining -= buf.len();
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    serde_json::to_writer(CapWriter { remaining: cap }, value).is_ok()
}

/// The carried values inside their serialized caps, on both the
/// page-derived and caller-built paths: `ytConfig` and `context`
/// ride into the mint (and `context` into the `/att/get` POST
/// body), and the attestation object as a whole, not only its
/// `program`, crosses to the mint, so a sibling field cannot
/// smuggle size past the narrower caps.
fn validate_carried_sizes(raw: &RawAttestation) -> Result<(), Error> {
    for (value, cap, what) in [
        (&raw.yt_config, MAX_YT_CONFIG_BYTES, "ytConfig"),
        (&raw.context, MAX_CONTEXT_BYTES, "context"),
        (
            &raw.initial_attestation_data,
            MAX_ATTESTATION_BYTES,
            "initialAttestationData",
        ),
    ] {
        if !serialized_within(value, cap) {
            return Err(Error::TooLarge { what });
        }
    }
    Ok(())
}

/// Visible ASCII only, no spaces: the shape every header value
/// this module sends from page data must have.
fn header_safe(value: &str) -> bool {
    !value.is_empty() && value.bytes().all(|byte| (0x21..=0x7e).contains(&byte))
}

/// The interpreter is code the mint evaluates; only an HTTPS URL
/// within the size cap may name it, with a real host and no
/// userinfo, whitespace, control byte, or backslash a URL parser
/// downstream might read differently than this check did.
/// `googleapis.com` is not an interpreter host, matching the
/// shell's pin: its storage hosts serve raw user-uploaded files,
/// which is not Google's interpreter however the URL arrived.
fn validate_interpreter_url(url: &str) -> Result<(), Error> {
    let authority = url
        .strip_prefix("https://")
        .map(|rest| rest.split(['/', '?', '#']).next().unwrap_or_default());
    let valid = url.len() <= MAX_INTERPRETER_URL_BYTES
        && authority.is_some_and(|host| {
            let host = host.to_ascii_lowercase();
            !host.contains('@')
                && !host.contains(':')
                // ".youtube.com" and "a..youtube.com" end with the
                // suffix below but name no real host; every label
                // must be a plain DNS label.
                && host.split('.').all(|label| {
                    !label.is_empty()
                        && !label.starts_with('-')
                        && !label.ends_with('-')
                        && label
                            .bytes()
                            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
                })
                && [
                    "youtube.com",
                    "youtube-nocookie.com",
                    "google.com",
                    "gstatic.com",
                ]
                .iter()
                .any(|d| host == *d || host.ends_with(&format!(".{d}")))
        })
        && url
            .bytes()
            .all(|byte| (0x21..=0x7e).contains(&byte) && byte != b'\\');
    if !valid {
        return Err(Error::Protocol(
            "bgChallenge interpreterUrl is not an https URL".into(),
        ));
    }
    Ok(())
}

/// `program` and `globalName` are what `BotGuardClient.create`
/// runs; a challenge without them cannot mint, so it fails here
/// with the field named instead of inside the bridge.
fn validate_challenge(challenge_data: &Value) -> Result<(), Error> {
    // Presence is not enough on the caller-built path, where no
    // page/answer size cap ran first: the program rides into the
    // mint as code-shaped data and the global name is a JS global
    // lookup, so both stay inside the budgets the fetched paths
    // already enforce (whole-attestation cap; a short visible
    // name, never whitespace or controls).
    let program = challenge_data["bgChallenge"]["program"]
        .as_str()
        .filter(|value| !value.is_empty())
        .ok_or_else(|| Error::Protocol("bgChallenge program is missing".into()))?;
    if program.len() > MAX_ATTESTATION_BYTES {
        return Err(Error::TooLarge {
            what: "bgChallenge program",
        });
    }
    let global_name = challenge_data["bgChallenge"]["globalName"]
        .as_str()
        .filter(|value| !value.is_empty())
        .ok_or_else(|| Error::Protocol("bgChallenge globalName is missing".into()))?;
    if global_name.len() > 256
        || !global_name
            .bytes()
            .all(|byte| (0x21..=0x7e).contains(&byte))
    {
        return Err(Error::Protocol(
            "bgChallenge globalName has an unexpected shape".into(),
        ));
    }
    Ok(())
}

/// The `ytcfg` object text: `/ytcfg\.set\(({.+?})\);/s`, the
/// shortest object after `ytcfg.set(`, across line breaks.
fn extract_ytcfg(html: &str) -> Option<&str> {
    let mut search_from = 0;
    while let Some(found) = html[search_from..].find("ytcfg.set({") {
        let object_start = search_from + found + "ytcfg.set(".len();
        // `.+?` needs at least one character before the `}`.
        if let Some(rest) = html.get(object_start + 2..) {
            // No `});` after this candidate means none after any
            // later one either; rescanning from each repeated
            // `ytcfg.set({` would be quadratic in the page size.
            let end = rest.find("});")?;
            return Some(&html[object_start..object_start + 2 + end + 1]);
        }
        search_from = object_start;
    }
    None
}

/// The attestation object text:
/// `/window\.ytAtN\(\s*({[\s\S]*?})\s*\)/`, the shortest object
/// the call wraps.
fn extract_attestation(html: &str) -> Option<&str> {
    let mut search_from = 0;
    while let Some(found) = html[search_from..].find("window.ytAtN(") {
        let after = search_from + found + "window.ytAtN(".len();
        let object_start = after + html[after..].len() - html[after..].trim_start().len();
        if html[object_start..].starts_with('{') {
            // The lazy object ends at the first `}` that only
            // whitespace and the closing paren follow.
            for (offset, _) in html[object_start..].match_indices('}') {
                let object_end = object_start + offset + 1;
                if html[object_end..].trim_start().starts_with(')') {
                    return Some(&html[object_start..object_end]);
                }
            }
            // No closing `}` for this candidate means none for a
            // later one either (its close would close this one);
            // rescanning from each repeated `window.ytAtN({`
            // would be quadratic in the page size.
            return None;
        }
        search_from = after;
    }
    None
}

/// bgutils-js `parseLooseJSON`: make the loose literal strict JSON,
/// parse it, then normalize string values (`\xHH` decoded,
/// stringified JSON parsed recursively). The error names no part
/// of the input, which carries the challenge and `eacrToken`.
pub fn parse_loose_json(text: &str) -> Result<Value, Error> {
    if text.len() > MAX_ATTESTATION_BYTES {
        return Err(Error::TooLarge {
            what: "attestation data",
        });
    }
    let strict = loose_to_json(text)
        .ok_or_else(|| Error::Protocol("attestation data does not parse".into()))?;
    let parsed: Value = serde_json::from_str(&strict)
        .map_err(|_| Error::Protocol("attestation data does not parse".into()))?;
    Ok(normalize_value(parsed, 0))
}

/// The three regex transforms of `parseLooseJSON` in one
/// string-aware pass: trailing commas dropped, single-quoted
/// strings converted (only `\'` unescapes, other escape pairs stay
/// literal for the `\x` normalization), unquoted keys quoted.
fn loose_to_json(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut index = 0;
    // Last non-whitespace byte outside a string, for key position.
    let mut previous: Option<u8> = None;
    while index < bytes.len() {
        let byte = bytes[index];
        match byte {
            b'"' => {
                // Copy a double-quoted string verbatim, escapes
                // included; strict JSON judges them next.
                let start = index;
                index += 1;
                loop {
                    match bytes.get(index) {
                        None => return None,
                        Some(b'\\') => index += 2,
                        Some(b'"') => {
                            index += 1;
                            break;
                        }
                        Some(_) => index += 1,
                    }
                }
                out.extend_from_slice(&bytes[start..index]);
                previous = Some(b'"');
            }
            b'\'' => {
                index += 1;
                let mut value: Vec<u8> = Vec::new();
                loop {
                    match bytes.get(index) {
                        None => return None,
                        Some(b'\'') => {
                            index += 1;
                            break;
                        }
                        Some(b'\\') => {
                            let next = *bytes.get(index + 1)?;
                            if next == b'\'' {
                                value.push(b'\'');
                            } else {
                                value.push(b'\\');
                                value.push(next);
                            }
                            index += 2;
                        }
                        Some(other) => {
                            value.push(*other);
                            index += 1;
                        }
                    }
                }
                let value = String::from_utf8(value).ok()?;
                out.extend_from_slice(serde_json::to_string(&value).ok()?.as_bytes());
                previous = Some(b'"');
            }
            b',' => {
                // A comma only whitespace and a closer follow is
                // the trailing comma the source drops.
                let mut lookahead = index + 1;
                while bytes.get(lookahead).is_some_and(u8::is_ascii_whitespace) {
                    lookahead += 1;
                }
                if matches!(bytes.get(lookahead), Some(b'}' | b']')) {
                    index += 1;
                } else {
                    out.push(byte);
                    previous = Some(byte);
                    index += 1;
                }
            }
            _ if byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'$') => {
                let start = index;
                while bytes
                    .get(index)
                    .is_some_and(|next| next.is_ascii_alphanumeric() || matches!(next, b'_' | b'$'))
                {
                    index += 1;
                }
                let mut lookahead = index;
                while bytes.get(lookahead).is_some_and(u8::is_ascii_whitespace) {
                    lookahead += 1;
                }
                // Key position (`{` or `,` before, `:` after) gets
                // quotes; a bare value like `true` does not.
                if matches!(previous, Some(b'{' | b',')) && bytes.get(lookahead) == Some(&b':') {
                    out.push(b'"');
                    out.extend_from_slice(&bytes[start..index]);
                    out.push(b'"');
                } else {
                    out.extend_from_slice(&bytes[start..index]);
                }
                previous = Some(bytes[index - 1]);
            }
            _ => {
                out.push(byte);
                if !byte.is_ascii_whitespace() {
                    previous = Some(byte);
                }
                index += 1;
            }
        }
    }
    String::from_utf8(out).ok()
}

/// `parseLooseJSON`'s `normalizeValue`: decode `\xHH` in string
/// values, parse a string value that holds JSON, recurse into
/// arrays and object values (keys are left as they are).
fn normalize_value(value: Value, depth: usize) -> Value {
    if depth > MAX_NORMALIZE_DEPTH {
        return value;
    }
    match value {
        Value::String(text) => {
            let decoded = decode_hex_escapes(&text);
            let trimmed = decoded.trim();
            if trimmed.starts_with('{') || trimmed.starts_with('[') {
                if let Ok(parsed) = serde_json::from_str::<Value>(&decoded) {
                    return normalize_value(parsed, depth + 1);
                }
            }
            Value::String(decoded)
        }
        Value::Array(items) => Value::Array(
            items
                .into_iter()
                .map(|item| normalize_value(item, depth + 1))
                .collect(),
        ),
        Value::Object(map) => Value::Object(
            map.into_iter()
                .map(|(key, item)| (key, normalize_value(item, depth + 1)))
                .collect(),
        ),
        other => other,
    }
}

/// `\x41` becomes `A`; anything that is not exactly `\x` plus two
/// hex digits stays literal, as the source regex leaves it.
fn decode_hex_escapes(text: &str) -> String {
    if !text.contains("\\x") {
        return text.to_owned();
    }
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut index = 0;
    while index < bytes.len() {
        let hex = (bytes[index] == b'\\' && bytes.get(index + 1) == Some(&b'x'))
            .then(|| {
                let high = char::from(*bytes.get(index + 2)?).to_digit(16)?;
                let low = char::from(*bytes.get(index + 3)?).to_digit(16)?;
                char::from_u32(high * 16 + low)
            })
            .flatten();
        match hex {
            Some(decoded) => {
                out.push(decoded);
                index += 4;
            }
            None => {
                // Copy one whole UTF-8 character.
                let rest = &text[index..];
                let width = rest.chars().next().map_or(1, char::len_utf8);
                out.push_str(&rest[..width]);
                index += width;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::{Method, Response};
    use serde_json::json;
    use std::cell::RefCell;
    use std::collections::VecDeque;

    struct QueueTransport {
        responses: RefCell<VecDeque<Result<Response, HttpError>>>,
        seen: RefCell<Vec<Request>>,
    }

    impl QueueTransport {
        fn new(responses: Vec<Result<Response, HttpError>>) -> Self {
            Self {
                responses: RefCell::new(responses.into()),
                seen: RefCell::new(Vec::new()),
            }
        }

        fn ok(bodies: Vec<&str>) -> Self {
            Self::new(
                bodies
                    .into_iter()
                    .map(|body| {
                        Ok(Response {
                            status: 200,
                            body: body.to_owned(),
                        })
                    })
                    .collect(),
            )
        }
    }

    impl Transport for QueueTransport {
        fn send(&self, request: &Request) -> Result<Response, HttpError> {
            self.seen.borrow_mut().push(request.clone());
            self.responses
                .borrow_mut()
                .pop_front()
                .expect("fake ran out of canned responses")
        }
    }

    fn header<'a>(request: &'a Request, name: &str) -> Option<&'a str> {
        request
            .headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }

    /// A watch page in the real shapes: strict-JSON `ytcfg`, loose
    /// `ytAtN` (single quotes, unquoted key, trailing comma, `\x`
    /// escape) whose challenge already names an interpreter.
    const WATCH_PAGE: &str = concat!(
        "<script>ytcfg.set({\"EVENT_ID\":\"evt\",\"INNERTUBE_CONTEXT\":",
        "{\"client\":{\"clientName\":\"WEB\",\"clientVersion\":\"2.20261223.00.00\",",
        "\"visitorData\":\"visitor-1\",\"hl\":\"en\"}}});</script>",
        "<script>window.ytAtN({R:{bgChallenge:{program:'prog\\x41',globalName:'BgVm',",
        "interpreterUrl:{privateDoNotAccessOrElseTrustedResourceUrlWrappedValue:",
        "'//www.youtube.com/s/player/botguard.js'},},},T:'eacr-secret',});</script>"
    );

    /// Same page, but the challenge has no interpreter URL yet.
    const WATCH_PAGE_NO_INTERPRETER: &str = concat!(
        "<script>ytcfg.set({\"EVENT_ID\":\"evt\",\"INNERTUBE_CONTEXT\":",
        "{\"client\":{\"clientName\":\"WEB\",\"clientVersion\":\"2.20261223.00.00\",",
        "\"visitorData\":\"visitor-1\",\"hl\":\"en\"}}});</script>",
        "<script>window.ytAtN({\"R\":{\"bgChallenge\":{\"program\":\"p\",",
        "\"globalName\":\"BgVm\"}},\"T\":\"eacr-secret\"})</script>"
    );

    #[test]
    fn parses_watch_page_loose_attestation_and_context() {
        let raw = parse_watch_page(WATCH_PAGE).unwrap();
        assert_eq!(raw.context["client"]["visitorData"], "visitor-1");
        assert_eq!(raw.yt_config["EVENT_ID"], "evt");
        // `\x41` decoded by the loose parse, as parseLooseJSON does.
        assert_eq!(
            raw.initial_attestation_data["R"]["bgChallenge"]["program"],
            "progA"
        );
        assert_eq!(
            raw.interpreter_url().unwrap().as_deref(),
            Some("https://www.youtube.com/s/player/botguard.js")
        );
        assert!(!raw.challenge_from_att_get);
        // Session material stays out of Debug.
        let debug = format!("{raw:?}");
        assert!(!debug.contains("eacr-secret"), "{debug}");
        assert!(!debug.contains("visitor-1"), "{debug}");
    }

    #[test]
    fn produce_with_interpreter_makes_only_the_watch_request() {
        let transport = QueueTransport::ok(vec![WATCH_PAGE]);
        let raw = produce_raw_attestation(&transport, "dQw4w9WgXcQ", "en", None).unwrap();
        assert!(!raw.challenge_from_att_get);
        let seen = transport.seen.borrow();
        assert_eq!(seen.len(), 1);
        assert_eq!(seen[0].method, Method::Get);
        assert_eq!(
            seen[0].url,
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ&bpctr=9999999999&has_verified=1&hl=en"
        );
        assert_eq!(header(&seen[0], "Accept-Language"), Some("en"));
        // Anonymous: no cookie, no authorization, no X-Cookie.
        assert_eq!(header(&seen[0], "Cookie"), None);
        assert_eq!(header(&seen[0], "Authorization"), None);
        assert_eq!(header(&seen[0], "X-Cookie"), None);
        assert_eq!(seen[0].timeout, Some(DEFAULT_TIMEOUT));
        // Manual redirects, or the block flow above is followed
        // away before it can be reported; capped while reading.
        assert!(!seen[0].follow_redirects);
        assert_eq!(seen[0].max_body_bytes, Some(MAX_WATCH_PAGE_BYTES));
    }

    #[test]
    fn missing_interpreter_completes_through_att_get() {
        let answer = concat!(
            "{\"bgChallenge\":{\"program\":\"prog2\",\"globalName\":\"BgVm2\",",
            "\"interpreterUrl\":{\"privateDoNotAccessOrElseTrustedResourceUrlWrappedValue\":",
            "\"https://www.youtube.com/s/player/botguard2.js\"}}}"
        );
        let transport = QueueTransport::ok(vec![WATCH_PAGE_NO_INTERPRETER, answer]);
        let raw = produce_raw_attestation(&transport, "dQw4w9WgXcQ", "en", None).unwrap();
        assert!(raw.challenge_from_att_get);
        // `R` is the att/get answer; `T` survives beside it.
        assert_eq!(
            raw.initial_attestation_data["R"]["bgChallenge"]["program"],
            "prog2"
        );
        assert_eq!(raw.initial_attestation_data["T"], "eacr-secret");
        assert_eq!(
            raw.interpreter_url().unwrap().as_deref(),
            Some("https://www.youtube.com/s/player/botguard2.js")
        );

        let seen = transport.seen.borrow();
        assert_eq!(seen.len(), 2);
        let post = &seen[1];
        assert_eq!(post.method, Method::Post);
        assert_eq!(post.url, ATTESTATION_URL);
        assert_eq!(header(post, "Accept"), Some("*/*"));
        assert_eq!(header(post, "Content-Type"), Some("application/json"));
        assert_eq!(header(post, "X-Goog-Visitor-Id"), Some("visitor-1"));
        assert_eq!(
            header(post, "X-Youtube-Client-Version"),
            Some("2.20261223.00.00")
        );
        assert_eq!(header(post, "X-Youtube-Client-Name"), Some("1"));
        assert_eq!(header(post, "Cookie"), None);
        assert_eq!(header(post, "Authorization"), None);
        let body: Value = serde_json::from_str(post.body.as_deref().unwrap()).unwrap();
        assert_eq!(body["engagementType"], "ENGAGEMENT_TYPE_UNBOUND");
        assert_eq!(body["eacrToken"], "eacr-secret");
        assert_eq!(body["context"]["client"]["clientName"], "WEB");
        // The eacrToken body must never be re-sent to a redirect
        // Location, and the answer is capped while reading.
        assert!(!post.follow_redirects);
        assert_eq!(post.max_body_bytes, Some(MAX_ATT_GET_BYTES));
    }

    #[test]
    fn blocked_and_http_watch_answers_are_honest_errors() {
        for (status, blocked) in [(302, true), (429, true), (500, false), (404, false)] {
            let transport = QueueTransport::new(vec![Ok(Response {
                status,
                body: "secret-body".into(),
            })]);
            let error = fetch_watch_attestation(&transport, "dQw4w9WgXcQ", "en", None).unwrap_err();
            assert_eq!(matches!(error, Error::Blocked { .. }), blocked, "{error}");
            assert!(error.to_string().contains(&status.to_string()), "{error}");
            assert!(!error.to_string().contains("secret"), "{error}");
            assert!(!error.to_string().contains("youtube.com"), "{error}");
        }
    }

    #[test]
    fn malformed_pages_and_answers_name_the_field_not_the_value() {
        // No ytcfg, no challenge, shapeless challenge, bad loose JSON.
        for (html, needle) in [
            ("<html>consent</html>", "ytcfg"),
            (
                "ytcfg.set({\"INNERTUBE_CONTEXT\":{}});",
                "attestation challenge",
            ),
            (
                concat!(
                    "ytcfg.set({\"INNERTUBE_CONTEXT\":{}});",
                    "window.ytAtN({\"R\":\"secret\"})"
                ),
                "R must be an object",
            ),
            (
                concat!(
                    "ytcfg.set({\"INNERTUBE_CONTEXT\":{}});",
                    "window.ytAtN({R:{bgChallenge:{program:'secret}})"
                ),
                "does not parse",
            ),
        ] {
            let error = parse_watch_page(html).unwrap_err();
            assert!(error.to_string().contains(needle), "{error}");
            assert!(!error.to_string().contains("secret"), "{error}");
        }

        // att/get refuses: status named, body and token never echoed.
        let transport = QueueTransport::new(vec![
            Ok(Response {
                status: 200,
                body: WATCH_PAGE_NO_INTERPRETER.into(),
            }),
            Ok(Response {
                status: 403,
                body: "eacr-secret echoed".into(),
            }),
        ]);
        let error = produce_raw_attestation(&transport, "dQw4w9WgXcQ", "en", None).unwrap_err();
        assert_eq!(
            error,
            Error::Http {
                status: 403,
                what: "att/get"
            }
        );
        assert!(!error.to_string().contains("secret"), "{error}");

        // att/get answers without an interpreter, or without the
        // program the mint runs: named, not passed through.
        for (answer, needle) in [
            ("{\"bgChallenge\":{}}", "interpreterUrl"),
            (
                concat!(
                    "{\"bgChallenge\":{\"globalName\":\"BgVm\",\"interpreterUrl\":",
                    "{\"privateDoNotAccessOrElseTrustedResourceUrlWrappedValue\":",
                    "\"https://www.youtube.com/x.js\"}}}"
                ),
                "program",
            ),
            ("not json secret", "not valid JSON"),
        ] {
            let transport = QueueTransport::ok(vec![WATCH_PAGE_NO_INTERPRETER, answer]);
            let error = produce_raw_attestation(&transport, "dQw4w9WgXcQ", "en", None).unwrap_err();
            assert!(error.to_string().contains(needle), "{error}");
            assert!(!error.to_string().contains("secret"), "{error}");
        }
    }

    #[test]
    fn missing_token_and_bad_shapes_never_reach_the_network() {
        // No `T`: /att/get is not asked at all.
        let page = WATCH_PAGE_NO_INTERPRETER.replace(",\"T\":\"eacr-secret\"", "");
        let transport = QueueTransport::ok(vec![&page]);
        let error = produce_raw_attestation(&transport, "dQw4w9WgXcQ", "en", None).unwrap_err();
        assert!(error.to_string().contains("T is missing"), "{error}");
        assert_eq!(transport.seen.borrow().len(), 1);

        // Query-smuggling ids and languages are refused up front.
        for (video_id, language) in [
            ("abc&hl=fr", "en"),
            ("", "en"),
            ("dQw4w9WgXcQ", "en&x=1"),
            ("dQw4w9WgXcQ", "e"),
        ] {
            let transport = QueueTransport::ok(vec![]);
            assert!(fetch_watch_attestation(&transport, video_id, language, None).is_err());
            assert!(transport.seen.borrow().is_empty());
        }

        // A non-string interpreter URL and a non-https one are
        // corruption, not an /att/get trigger.
        for wrapped in [json!(42), json!("http://www.youtube.com/x.js")] {
            let mut raw = parse_watch_page(WATCH_PAGE_NO_INTERPRETER).unwrap();
            raw.initial_attestation_data["R"]["bgChallenge"]["interpreterUrl"] =
                json!({ "privateDoNotAccessOrElseTrustedResourceUrlWrappedValue": wrapped });
            let transport = QueueTransport::ok(vec![]);
            let error = resolve_attestation(&transport, raw, None).unwrap_err();
            assert!(error.to_string().contains("interpreterUrl"), "{error}");
            assert!(transport.seen.borrow().is_empty());
        }

        // Caller-built challenges get the fetched paths' budgets:
        // an oversized program or a global name that is not a
        // short visible name never reaches the mint.
        for (field, value, needle) in [
            (
                "program",
                json!("x".repeat(MAX_ATTESTATION_BYTES + 1)),
                "program",
            ),
            ("globalName", json!("Bg Vm"), "globalName"),
            ("globalName", json!("x".repeat(257)), "globalName"),
        ] {
            let mut raw = parse_watch_page(WATCH_PAGE).unwrap();
            raw.initial_attestation_data["R"]["bgChallenge"][field] = value;
            let transport = QueueTransport::ok(vec![]);
            let error = resolve_attestation(&transport, raw, None).unwrap_err();
            assert!(error.to_string().contains(needle), "{error}");
            assert!(transport.seen.borrow().is_empty());
        }
    }

    #[test]
    fn size_caps_and_transport_errors_are_sanitized() {
        let big_page = "x".repeat(MAX_WATCH_PAGE_BYTES + 1);
        assert_eq!(
            parse_watch_page(&big_page),
            Err(Error::TooLarge { what: "watch page" })
        );

        // A context past its budget is refused before it is
        // cloned out of the config, and an interpreter URL past
        // its cap before it is cloned out of the challenge.
        let big_context_page = format!(
            "ytcfg.set({{\"INNERTUBE_CONTEXT\":{{\"pad\":\"{}\"}}}});\
             window.ytAtN({{\"R\":{{\"bgChallenge\":{{}}}}}})",
            "x".repeat(MAX_CONTEXT_BYTES)
        );
        assert_eq!(
            parse_watch_page(&big_context_page),
            Err(Error::TooLarge { what: "context" })
        );
        let mut raw = parse_watch_page(WATCH_PAGE).unwrap();
        raw.initial_attestation_data["R"]["bgChallenge"]["interpreterUrl"]
            ["privateDoNotAccessOrElseTrustedResourceUrlWrappedValue"] =
            json!(format!("//{}", "a".repeat(MAX_INTERPRETER_URL_BYTES)));
        let error = raw.interpreter_url().unwrap_err();
        assert!(error.to_string().contains("interpreterUrl"), "{error}");

        let big_answer = "x".repeat(MAX_ATT_GET_BYTES + 1);
        let transport = QueueTransport::ok(vec![WATCH_PAGE_NO_INTERPRETER, &big_answer]);
        assert_eq!(
            produce_raw_attestation(&transport, "dQw4w9WgXcQ", "en", None),
            Err(Error::TooLarge {
                what: "att/get answer"
            })
        );

        // A transport message carrying the URL is not passed on.
        let transport = QueueTransport::new(vec![Err(HttpError::Network(
            "connect https://www.youtube.com/watch?v=secret failed".into(),
        ))]);
        let error = fetch_watch_attestation(&transport, "dQw4w9WgXcQ", "en", None).unwrap_err();
        assert_eq!(error, Error::Network);
        assert!(!error.to_string().contains("secret"), "{error}");

        let transport = QueueTransport::new(vec![Err(HttpError::Timeout)]);
        assert_eq!(
            fetch_watch_attestation(&transport, "dQw4w9WgXcQ", "en", None),
            Err(Error::Timeout)
        );

        // A transport-level cap refusal keeps its identity and
        // names which body, watch page or att/get answer.
        let transport = QueueTransport::new(vec![Err(HttpError::TooLarge)]);
        assert_eq!(
            fetch_watch_attestation(&transport, "dQw4w9WgXcQ", "en", None),
            Err(Error::TooLarge { what: "watch page" })
        );
        let transport = QueueTransport::new(vec![
            Ok(Response {
                status: 200,
                body: WATCH_PAGE_NO_INTERPRETER.into(),
            }),
            Err(HttpError::TooLarge),
        ]);
        assert_eq!(
            produce_raw_attestation(&transport, "dQw4w9WgXcQ", "en", None),
            Err(Error::TooLarge {
                what: "att/get answer"
            })
        );
    }

    #[test]
    fn shell_entry_points_and_serialization_shape() {
        // `to_json` carries the bridge's field names verbatim, so
        // the shell merge cannot typo a camelCase key.
        let raw = parse_watch_page(WATCH_PAGE).unwrap();
        let json = raw.to_json();
        assert_eq!(json["initialAttestationData"], raw.initial_attestation_data);
        assert_eq!(json["ytConfig"], raw.yt_config);
        assert_eq!(json["context"], raw.context);
        assert_eq!(json["challengeFromAttGet"], false);
        assert_eq!(json.as_object().unwrap().len(), 4);

        // The anonymous one-shot validates before any request: a
        // smuggled id is refused offline, no network touched.
        let error = produce_raw_attestation_anonymous("abc&hl=fr", "en", None).unwrap_err();
        assert!(error.to_string().contains("video id"), "{error}");
        // The constructor is the crate's anonymous agent; building
        // it reads no proxy and sends nothing.
        let _transport = anonymous_transport();

        // `es-419` is a real `hl`; digits after the first letter
        // must not be refused, and the header carries it verbatim.
        let transport = QueueTransport::ok(vec![WATCH_PAGE]);
        produce_raw_attestation(&transport, "dQw4w9WgXcQ", "es-419", None).unwrap();
        let seen = transport.seen.borrow();
        assert!(seen[0].url.ends_with("&hl=es-419"), "{}", seen[0].url);
        assert_eq!(header(&seen[0], "Accept-Language"), Some("es-419"));
    }

    #[test]
    fn page_issued_headers_and_interpreter_url_are_judged_here() {
        // A clientVersion with a line break names its field and
        // never reaches the network as a smuggled header.
        let mut raw = parse_watch_page(WATCH_PAGE_NO_INTERPRETER).unwrap();
        raw.context["client"]["clientVersion"] = json!("2.0\r\nX-Evil: secret");
        let transport = QueueTransport::ok(vec![]);
        let error = resolve_attestation(&transport, raw, None).unwrap_err();
        assert!(error.to_string().contains("clientVersion"), "{error}");
        assert!(!error.to_string().contains("secret"), "{error}");
        assert!(transport.seen.borrow().is_empty());

        // An unusable visitorData is omitted; /att/get still runs.
        let answer = concat!(
            "{\"bgChallenge\":{\"program\":\"p\",\"globalName\":\"BgVm\",",
            "\"interpreterUrl\":{\"privateDoNotAccessOrElseTrustedResourceUrlWrappedValue\":",
            "\"https://www.youtube.com/x.js\"}}}"
        );
        let mut raw = parse_watch_page(WATCH_PAGE_NO_INTERPRETER).unwrap();
        raw.context["client"]["visitorData"] = json!("bad visitor\r\nsecret");
        let transport = QueueTransport::ok(vec![answer]);
        resolve_attestation(&transport, raw, None).unwrap();
        let seen = transport.seen.borrow();
        assert_eq!(header(&seen[0], "X-Goog-Visitor-Id"), None);

        // The public interpreter_url refuses what resolve refuses:
        // plain http, an empty host, userinfo naming another
        // authority than the one a reader sees, and Google
        // storage hosts serving raw user-uploaded files.
        for wrapped in [
            "http://www.youtube.com/x.js",
            "https:///x.js",
            "https://www.youtube.com@evil.example/x.js",
            "https://www.youtube.com\\@evil.example/x.js",
            "https://storage.googleapis.com/bucket/x.js",
            "https://bucket.storage.googleapis.com/x.js",
            "https://firebasestorage.googleapis.com/v0/b/bucket/o/x.js?alt=media",
        ] {
            let mut raw = parse_watch_page(WATCH_PAGE_NO_INTERPRETER).unwrap();
            raw.initial_attestation_data["R"]["bgChallenge"]["interpreterUrl"] =
                json!({ "privateDoNotAccessOrElseTrustedResourceUrlWrappedValue": wrapped });
            let error = raw.interpreter_url().unwrap_err();
            assert!(error.to_string().contains("interpreterUrl"), "{error}");
            assert!(!error.to_string().contains("evil"), "{error}");
        }

        // A caller-built raw with a shapeless context or ytConfig
        // fails in resolve, not inside the mint.
        for mutate in [
            (|raw: &mut RawAttestation| raw.context = json!("secret")) as fn(&mut RawAttestation),
            |raw: &mut RawAttestation| raw.yt_config = json!(null),
        ] {
            let mut raw = parse_watch_page(WATCH_PAGE).unwrap();
            mutate(&mut raw);
            let transport = QueueTransport::ok(vec![]);
            let error = resolve_attestation(&transport, raw, None).unwrap_err();
            assert!(!error.to_string().contains("secret"), "{error}");
            assert!(transport.seen.borrow().is_empty());
        }
    }

    #[test]
    fn carried_sizes_and_caller_timeout_are_bounded() {
        // Page-derived: a `ytcfg` past its cap is refused on the
        // text, and a `context` past its (smaller) cap is refused
        // even inside a `ytcfg` that fits, so neither rides into
        // the mint or the `/att/get` body at page size.
        let page = format!(
            "ytcfg.set({{\"pad\":\"{}\",\"INNERTUBE_CONTEXT\":{{}}}});",
            "x".repeat(MAX_YT_CONFIG_BYTES)
        );
        assert_eq!(
            parse_watch_page(&page),
            Err(Error::TooLarge { what: "ytConfig" })
        );
        let page = format!(
            concat!(
                "ytcfg.set({{\"INNERTUBE_CONTEXT\":{{\"pad\":\"{}\"}}}});",
                "window.ytAtN({{\"R\":{{\"bgChallenge\":{{}}}}}})"
            ),
            "x".repeat(MAX_CONTEXT_BYTES)
        );
        assert_eq!(
            parse_watch_page(&page),
            Err(Error::TooLarge { what: "context" })
        );

        // Caller-built: each carried value past its cap is
        // refused before any request, including a sibling field
        // of the attestation object no narrower cap names.
        for (mutate, what) in [
            (
                (|raw: &mut RawAttestation| {
                    raw.yt_config["pad"] = json!("x".repeat(MAX_YT_CONFIG_BYTES));
                }) as fn(&mut RawAttestation),
                "ytConfig",
            ),
            (
                |raw: &mut RawAttestation| {
                    raw.context["pad"] = json!("x".repeat(MAX_CONTEXT_BYTES));
                },
                "context",
            ),
            (
                |raw: &mut RawAttestation| {
                    raw.initial_attestation_data["pad"] = json!("x".repeat(MAX_ATTESTATION_BYTES));
                },
                "initialAttestationData",
            ),
        ] {
            let mut raw = parse_watch_page(WATCH_PAGE_NO_INTERPRETER).unwrap();
            mutate(&mut raw);
            let transport = QueueTransport::ok(vec![]);
            assert_eq!(
                resolve_attestation(&transport, raw, None),
                Err(Error::TooLarge { what })
            );
            assert!(transport.seen.borrow().is_empty());
        }

        // The `/att/get` answer plus surviving siblings is judged
        // as the whole object the mint receives.
        let mut raw = parse_watch_page(WATCH_PAGE_NO_INTERPRETER).unwrap();
        raw.initial_attestation_data["pad"] = json!("x".repeat(MAX_ATTESTATION_BYTES / 2));
        let answer = format!(
            concat!(
                "{{\"bgChallenge\":{{\"program\":\"{}\",\"globalName\":\"BgVm\",",
                "\"interpreterUrl\":{{\"privateDoNotAccessOrElseTrustedResourceUrlWrappedValue\":",
                "\"https://www.youtube.com/x.js\"}}}}}}"
            ),
            "p".repeat(MAX_ATTESTATION_BYTES / 2)
        );
        let transport = QueueTransport::ok(vec![&answer]);
        assert_eq!(
            resolve_attestation(&transport, raw, None),
            Err(Error::TooLarge {
                what: "initialAttestationData"
            })
        );

        // A caller timeout past the ceiling is clamped on both
        // requests; a smaller one is honored as asked.
        let answer = concat!(
            "{\"bgChallenge\":{\"program\":\"p\",\"globalName\":\"BgVm\",",
            "\"interpreterUrl\":{\"privateDoNotAccessOrElseTrustedResourceUrlWrappedValue\":",
            "\"https://www.youtube.com/x.js\"}}}"
        );
        let transport = QueueTransport::ok(vec![WATCH_PAGE_NO_INTERPRETER, answer]);
        produce_raw_attestation(
            &transport,
            "dQw4w9WgXcQ",
            "en",
            Some(Duration::from_secs(3600)),
        )
        .unwrap();
        let seen = transport.seen.borrow();
        assert_eq!(seen.len(), 2);
        assert!(seen
            .iter()
            .all(|request| request.timeout == Some(MAX_TIMEOUT)));
        drop(seen);
        let transport = QueueTransport::ok(vec![WATCH_PAGE]);
        produce_raw_attestation(
            &transport,
            "dQw4w9WgXcQ",
            "en",
            Some(Duration::from_secs(5)),
        )
        .unwrap();
        assert_eq!(
            transport.seen.borrow()[0].timeout,
            Some(Duration::from_secs(5))
        );
        // Zero is the default, not an instant failure.
        assert_eq!(bounded_timeout(Some(Duration::ZERO)), DEFAULT_TIMEOUT);
        assert_eq!(bounded_timeout(None), DEFAULT_TIMEOUT);
    }

    #[test]
    fn extractors_do_not_rescan_repeated_unclosed_candidates() {
        // Thousands of unclosed candidates and no closer anywhere:
        // each extractor answers from its first candidate instead
        // of rescanning the page tail per candidate (quadratic).
        let page = "ytcfg.set({".repeat(2_000);
        let error = parse_watch_page(&page).unwrap_err();
        assert!(error.to_string().contains("ytcfg"), "{error}");

        let page = format!(
            "ytcfg.set({{\"INNERTUBE_CONTEXT\":{{}}}});{}",
            "window.ytAtN({".repeat(2_000)
        );
        let error = parse_watch_page(&page).unwrap_err();
        assert!(
            error.to_string().contains("attestation challenge"),
            "{error}"
        );

        // A skipped candidate still yields to a later real one: a
        // non-object ytAtN call, and a ytcfg object whose second
        // byte splits a multibyte character.
        let page = format!("window.ytAtN(null);{WATCH_PAGE}");
        assert!(parse_watch_page(&page).is_ok());
        let page = format!("ytcfg.set({{é}});{WATCH_PAGE}");
        assert!(parse_watch_page(&page).is_ok());
    }

    #[test]
    fn loose_json_parity_with_parse_loose_json() {
        // Unquoted and numeric keys, single quotes with an escaped
        // quote, trailing commas in object and array.
        let parsed = parse_loose_json("{a: 'it\\'s', 1: [1, 2,], b: true,}").unwrap();
        assert_eq!(parsed, json!({ "a": "it's", "1": [1, 2], "b": true }));

        // `\x` decodes in values before a stringified-JSON value
        // parses recursively, as normalizeValue does (decode first,
        // then parse: a doubled backslash would decode to `\B` and
        // stay a string, in the source too).
        let parsed = parse_loose_json(r#"{a: '\x41', b: '{"c": "\x42"}'}"#).unwrap();
        assert_eq!(parsed, json!({ "a": "A", "b": { "c": "B" } }));

        // String-aware: `,]` and quotes inside a string are data,
        // where the regex version would rewrite them.
        let parsed = parse_loose_json(r#"{a: "keep ,] and 'quotes'"}"#).unwrap();
        assert_eq!(parsed, json!({ "a": "keep ,] and 'quotes'" }));

        // Strict JSON passes through unchanged.
        let parsed = parse_loose_json("{\"a\": [1, null]}").unwrap();
        assert_eq!(parsed, json!({ "a": [1, null] }));

        // Unterminated string and garbage are parse errors with no
        // input echoed.
        for text in ["{a: 'secret}", "{a: secret}", ""] {
            let error = parse_loose_json(text).unwrap_err();
            assert!(!error.to_string().contains("secret"), "{error}");
        }
    }
}

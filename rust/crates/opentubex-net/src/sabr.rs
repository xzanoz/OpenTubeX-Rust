//! SABR segment fetch and DASH manifest generation.
//!
//! Source behavior this preserves:
//! - `src/renderer/helpers/player/SabrSchemePlugin.js`: one segment is
//!   one POST of a protobuf `VideoPlaybackAbrRequest` to the
//!   `serverAbrStreamingUrl` (with an `rn` request-number query
//!   parameter), answered by a UMP part stream. The requested format's
//!   `MEDIA_HEADER` selects which `MEDIA` payloads belong to the
//!   segment, `MEDIA_END` completes it, and the other parts carry the
//!   session state the next request must echo (playback cookie from
//!   `NEXT_REQUEST_POLICY`, `SABR_CONTEXT_UPDATE`s, a `SABR_REDIRECT`
//!   URL). Headers are `content-type: application/x-protobuf`,
//!   `accept-encoding: identity`, `accept: application/vnd.yt-ump`.
//! - `src/renderer/helpers/player/sabrProtocol.js`: the 128 MiB
//!   response budget, the UMP varint that prefixes `MEDIA`/`MEDIA_END`
//!   payloads, and the `itag-lastModified-xtags` format-id string
//!   (`formatIds.js` `getSabrFormatId`).
//! - `src/renderer/helpers/player/SabrManifestParser.js`: a format's
//!   stream identity is that format-id string, its segment URIs are
//!   `{scheme}:{audio|video}?formatId=...` plus `&init` for the
//!   initialization segment, and mime type/codecs/bandwidth come from
//!   the adaptive format's `mimeType` and `bitrate`.
//! - Proto field numbers are the `googlevideo` package's
//!   (`LuanRT/googlevideo`, the version `package.json` pins as
//!   `^5.2.0`): `VideoPlaybackAbrRequest`, `ClientAbrState`,
//!   `StreamerContext`, `BufferedRange`, `FormatId`, `MediaHeader`,
//!   `NextRequestPolicy`, `StreamProtectionStatus`, `SabrRedirect`,
//!   `SabrError`, `SabrContextUpdate`, and the `UMPPartId` values.
//!   Encoding/decoding is hand-rolled protobuf wire format so this
//!   module adds no dependency.
//!
//! Boundaries: minting the PO token, deciphering the
//! `serverAbrStreamingUrl` and ustreamer config, and Shaka's
//! retry/backoff/live-window policy stay with the caller (the thin JS
//! bridge and the player). This module makes one request attempt,
//! parses one response, keeps the session fields a response updates,
//! and renders the manifest. `http::Transport` is text-only, so the
//! binary exchange goes through [`BytesTransport`] here; the real
//! ureq-backed implementation belongs in `http.rs` next to
//! `UreqTransport` (coordinator wiring).

use std::collections::BTreeMap;
use std::fmt;
use std::time::Duration;

use crate::innertube::Format;

/// Application safety budget from `sabrProtocol.js`, not a protocol
/// maximum: one response supplies one requested segment.
pub const MAX_SABR_RESPONSE_BYTES: usize = 128 * 1024 * 1024;

/// `UMPPartId` values this module acts on (`googlevideo/protos`).
pub mod part_id {
    pub const MEDIA_HEADER: u64 = 20;
    pub const MEDIA: u64 = 21;
    pub const MEDIA_END: u64 = 22;
    pub const LIVE_METADATA: u64 = 31;
    pub const NEXT_REQUEST_POLICY: u64 = 35;
    pub const SABR_REDIRECT: u64 = 43;
    pub const SABR_ERROR: u64 = 44;
    pub const RELOAD_PLAYER_RESPONSE: u64 = 46;
    pub const SABR_CONTEXT_UPDATE: u64 = 57;
    pub const STREAM_PROTECTION_STATUS: u64 = 58;
    pub const CUEPOINT_LIST: u64 = 69;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// Non-2xx answer; 401/403 are the critical ones in the source.
    Http {
        status: u16,
    },
    Network(String),
    Timeout,
    /// Response over [`MAX_SABR_RESPONSE_BYTES`].
    TooLarge,
    /// Malformed UMP/protobuf, or a segment whose received length
    /// disagrees with its `MediaHeader`.
    Protocol(String),
    /// Media arrived but the response ended before `MEDIA_END`.
    IncompleteSegment,
    /// `SABR_ERROR` part: the server's own type/code pair.
    Sabr {
        kind: String,
        code: i32,
    },
    /// `STREAM_PROTECTION_STATUS` 3 (attestation required): the PO
    /// token this session sent is not accepted.
    InvalidPoToken,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Http { status } => write!(f, "SABR HTTP {status}"),
            Error::Network(message) => write!(f, "SABR network error: {message}"),
            Error::Timeout => write!(f, "SABR request timed out"),
            Error::TooLarge => write!(f, "SABR response exceeds the size limit"),
            Error::Protocol(message) => write!(f, "SABR protocol error: {message}"),
            Error::IncompleteSegment => write!(f, "SABR segment missing MEDIA_END"),
            Error::Sabr { kind, code } => write!(f, "SABR error: type: {kind}, code: {code}"),
            Error::InvalidPoToken => write!(f, "invalid PO token"),
        }
    }
}

impl std::error::Error for Error {}

/// One format identity, `misc.FormatId` in the protos and the
/// `itag-lastModified-xtags` string in the manifest/segment URIs.
/// `last_modified` 0 and absent `xtags` are how the server spells
/// "unset" (live headers omit both).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FormatId {
    pub itag: i32,
    pub last_modified: u64,
    pub xtags: Option<String>,
}

impl FormatId {
    pub fn new(itag: i32) -> Self {
        Self {
            itag,
            last_modified: 0,
            xtags: None,
        }
    }

    /// `getSabrFormatId`: xtags may contain hyphens, so they go last.
    pub fn to_string_id(&self) -> String {
        format!(
            "{}-{}-{}",
            self.itag,
            self.last_modified,
            self.xtags.as_deref().unwrap_or_default()
        )
    }

    /// `parseSabrFormatId`: only the first two separators are
    /// structural. `None` on a string that is not a format id.
    pub fn parse(text: &str) -> Option<Self> {
        let (itag, rest) = text.split_once('-')?;
        let (last_modified, xtags) = rest.split_once('-')?;
        Some(Self {
            itag: itag.parse().ok()?,
            last_modified: last_modified.parse().ok()?,
            xtags: (!xtags.is_empty()).then(|| xtags.to_owned()),
        })
    }

    /// `isSameSabrFormat`: a received header that omits the zero
    /// fields still names the requested format.
    pub fn matches_received(&self, received: Option<&FormatId>) -> bool {
        received.is_some_and(|received| {
            received.itag == self.itag
                && received.last_modified == self.last_modified
                && received.xtags.as_deref().unwrap_or_default()
                    == self.xtags.as_deref().unwrap_or_default()
        })
    }

    fn encode(&self) -> Vec<u8> {
        let mut out = Vec::new();
        put_varint_field(&mut out, 1, self.itag as i64 as u64);
        if self.last_modified != 0 {
            put_varint_field(&mut out, 2, self.last_modified);
        }
        if let Some(xtags) = &self.xtags {
            put_bytes_field(&mut out, 3, xtags.as_bytes());
        }
        out
    }

    fn decode(bytes: &[u8]) -> Option<Self> {
        let mut format = FormatId::new(0);
        for field in ProtoFields::new(bytes) {
            let (number, value) = field.ok()?;
            match (number, value) {
                (1, ProtoValue::Varint(v)) => format.itag = v as i32,
                (2, ProtoValue::Varint(v)) => format.last_modified = v,
                (3, ProtoValue::Bytes(v)) => {
                    format.xtags = Some(String::from_utf8_lossy(v).into_owned())
                }
                _ => {}
            }
        }
        Some(format)
    }
}

/// `StreamerContext.ClientInfo`; every field optional in the proto.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ClientInfo {
    pub hl: Option<String>,
    pub device_make: Option<String>,
    pub device_model: Option<String>,
    pub client_name: Option<i32>,
    pub client_version: Option<String>,
    pub os_name: Option<String>,
    pub os_version: Option<String>,
}

impl ClientInfo {
    fn encode(&self) -> Vec<u8> {
        let mut out = Vec::new();
        for (number, value) in [
            (1, &self.hl),
            (12, &self.device_make),
            (13, &self.device_model),
            (17, &self.client_version),
            (18, &self.os_name),
            (19, &self.os_version),
        ] {
            if let Some(value) = value {
                put_bytes_field(&mut out, number, value.as_bytes());
            }
        }
        if let Some(client_name) = self.client_name {
            put_varint_field(&mut out, 16, client_name as i64 as u64);
        }
        out
    }
}

/// One `StreamerContext.SabrContext` the session echoes back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SabrContext {
    pub context_type: i32,
    pub value: Vec<u8>,
}

/// `BufferedRange`: what the player already holds for one format.
/// A full range is how the source tells the server to send nothing
/// for a format (the other kind's loader is the one asking).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BufferedRange {
    pub format_id: FormatId,
    pub start_time_ms: i64,
    pub duration_ms: i64,
    pub start_segment_index: i32,
    pub end_segment_index: i32,
}

impl BufferedRange {
    pub fn full(format_id: FormatId) -> Self {
        Self {
            format_id,
            start_time_ms: 0,
            duration_ms: i64::from(i32::MAX),
            start_segment_index: i32::MAX,
            end_segment_index: i32::MAX,
        }
    }

    fn encode(&self) -> Vec<u8> {
        let mut out = Vec::new();
        put_bytes_field(&mut out, 1, &self.format_id.encode());
        put_varint_field(&mut out, 2, self.start_time_ms as u64);
        put_varint_field(&mut out, 3, self.duration_ms as u64);
        put_varint_field(&mut out, 4, self.start_segment_index as i64 as u64);
        put_varint_field(&mut out, 5, self.end_segment_index as i64 as u64);
        out
    }
}

/// Everything one segment request carries. The PO token and
/// ustreamer config are raw bytes the caller obtained from the
/// bridge; an empty token is sent as-is, exactly as the source sends
/// whatever it holds.
#[derive(Debug, Clone, PartialEq)]
pub struct SegmentRequest {
    /// `serverAbrStreamingUrl`, after bridge decipher.
    pub server_abr_url: String,
    /// Sent as the `rn` query parameter, counting up per session.
    pub request_number: u64,
    pub audio_format: FormatId,
    pub video_format: Option<FormatId>,
    pub caption_format: Option<FormatId>,
    /// Formats whose initialization segment rides this request;
    /// empty when the initialization segment itself is requested.
    pub initialization_format_ids: Vec<FormatId>,
    pub buffered_ranges: Vec<BufferedRange>,
    /// Playhead the segment is wanted at; the live head is asked for
    /// with `i64::MAX`-scale time in the source
    /// (`SABR_LIVE_HEAD_TIME_MS` is `Number.MAX_SAFE_INTEGER`).
    pub player_time_ms: i64,
    pub bandwidth_estimate: i64,
    pub sticky_resolution: Option<i32>,
    pub playback_rate: Option<f32>,
    /// 1 audio-only, 7 with captions, 0 otherwise, as the source
    /// computes it.
    pub enabled_track_types_bitfield: i32,
    pub drc_enabled: bool,
    pub enable_voice_boost: bool,
    pub viewport_width: Option<i32>,
    pub viewport_height: Option<i32>,
    pub po_token: Vec<u8>,
    pub playback_cookie: Option<Vec<u8>>,
    pub client_info: Option<ClientInfo>,
    pub sabr_contexts: Vec<SabrContext>,
    pub unsent_sabr_context_types: Vec<i32>,
    pub ustreamer_config: Vec<u8>,
    pub timeout: Option<Duration>,
}

impl SegmentRequest {
    /// The URL actually POSTed: `rn` set (replacing any existing
    /// one), everything else of the session URL untouched.
    pub fn url(&self) -> String {
        with_request_number(&self.server_abr_url, self.request_number)
    }

    /// `VideoPlaybackAbrRequest` wire bytes.
    pub fn encode(&self) -> Vec<u8> {
        let mut client_abr_state = Vec::new();
        if let Some(resolution) = self.sticky_resolution {
            // The source sets both from the requested resolution.
            put_varint_field(&mut client_abr_state, 16, resolution as i64 as u64);
            put_varint_field(&mut client_abr_state, 21, resolution as i64 as u64);
        }
        if let Some(width) = self.viewport_width {
            put_varint_field(&mut client_abr_state, 18, width as i64 as u64);
        }
        if let Some(height) = self.viewport_height {
            put_varint_field(&mut client_abr_state, 19, height as i64 as u64);
        }
        put_varint_field(&mut client_abr_state, 22, 0); // viewport not flexible
        put_varint_field(
            &mut client_abr_state,
            23,
            self.bandwidth_estimate.max(0) as u64,
        );
        put_varint_field(&mut client_abr_state, 28, self.player_time_ms as u64);
        if let Some(rate) = self.playback_rate {
            put_fixed32_field(&mut client_abr_state, 35, rate.to_bits());
        }
        put_varint_field(
            &mut client_abr_state,
            40,
            self.enabled_track_types_bitfield as i64 as u64,
        );
        put_varint_field(&mut client_abr_state, 46, u64::from(self.drc_enabled));
        put_varint_field(
            &mut client_abr_state,
            76,
            u64::from(self.enable_voice_boost),
        );

        let mut streamer_context = Vec::new();
        if let Some(client_info) = &self.client_info {
            put_bytes_field(&mut streamer_context, 1, &client_info.encode());
        }
        put_bytes_field(&mut streamer_context, 2, &self.po_token);
        if let Some(cookie) = &self.playback_cookie {
            put_bytes_field(&mut streamer_context, 3, cookie);
        }
        for context in &self.sabr_contexts {
            let mut encoded = Vec::new();
            put_varint_field(&mut encoded, 1, context.context_type as i64 as u64);
            put_bytes_field(&mut encoded, 2, &context.value);
            put_bytes_field(&mut streamer_context, 5, &encoded);
        }
        for context_type in &self.unsent_sabr_context_types {
            put_varint_field(&mut streamer_context, 6, *context_type as i64 as u64);
        }

        let mut out = Vec::new();
        put_bytes_field(&mut out, 1, &client_abr_state);
        for format_id in &self.initialization_format_ids {
            put_bytes_field(&mut out, 2, &format_id.encode());
        }
        for range in &self.buffered_ranges {
            put_bytes_field(&mut out, 3, &range.encode());
        }
        put_bytes_field(&mut out, 5, &self.ustreamer_config);
        put_bytes_field(&mut out, 16, &self.audio_format.encode());
        if let Some(video) = &self.video_format {
            put_bytes_field(&mut out, 17, &video.encode());
        }
        if let Some(caption) = &self.caption_format {
            put_bytes_field(&mut out, 18, &caption.encode());
        }
        put_bytes_field(&mut out, 19, &streamer_context);
        out
    }
}

fn with_request_number(url: &str, request_number: u64) -> String {
    let (base, query) = match url.split_once('?') {
        Some((base, query)) => (base, Some(query)),
        None => (url, None),
    };
    let mut pairs: Vec<String> = query
        .map(|query| {
            query
                .split('&')
                .filter(|pair| !pair.is_empty() && !pair.starts_with("rn=") && *pair != "rn")
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();
    pairs.push(format!("rn={request_number}"));
    format!("{base}?{}", pairs.join("&"))
}

/// Which segment of the response the caller wants; other formats'
/// media in the same response is ignored, as in the source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WantedSegment {
    pub format_id: FormatId,
    pub is_initialization: bool,
    /// `None` accepts the segment the server places at the requested
    /// time (live lookup); `Some(n)` requires segment number `n`.
    pub sequence_number: Option<i32>,
}

/// The delivered segment plus what its `MediaHeader` reported.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MediaSegment {
    pub data: Vec<u8>,
    pub sequence_number: i32,
    pub start_ms: i64,
    pub duration_ms: Option<i64>,
    pub is_initialization: bool,
}

/// `NextRequestPolicy`: wait this long before the next request and
/// echo the cookie in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NextRequestPolicy {
    pub backoff_time_ms: i32,
    pub playback_cookie: Option<Vec<u8>>,
}

/// One `SABR_CONTEXT_UPDATE` part.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SabrContextUpdate {
    pub context_type: i32,
    pub value: Vec<u8>,
    pub send_by_default: bool,
    /// Write policy 2 keeps an existing value for the type.
    pub keep_existing: bool,
}

/// Everything one UMP response said. `media` is `None` for the
/// handshake answers (redirect, policy, context update) the caller
/// retries after applying them to the session.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ParsedResponse {
    pub media: Option<MediaSegment>,
    pub redirect_url: Option<String>,
    pub next_request_policy: Option<NextRequestPolicy>,
    /// 2 = attestation pending (mint a fresh token), 3 = required
    /// (this token is refused; [`fetch_segment`] maps it to
    /// [`Error::InvalidPoToken`] when no media came with it).
    pub stream_protection_status: Option<i32>,
    pub context_updates: Vec<SabrContextUpdate>,
    pub reload_player: bool,
    /// Raw `CUEPOINT_LIST` payloads; ad-break parsing is the
    /// caller's (`parseSabrCuepoints` in the source).
    pub cuepoint_lists: Vec<Vec<u8>>,
    /// Raw `LIVE_METADATA` payload (`parseSabrLiveHead` upstream).
    pub live_metadata: Option<Vec<u8>>,
    /// Part types seen that this module does not act on.
    pub other_part_types: Vec<u64>,
}

/// Session fields a response updates, mirroring `sabrStreamState`:
/// the URL after redirects, the playback cookie, and the contexts
/// (active ones are echoed, the rest reported as unsent).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SabrSession {
    pub url: String,
    pub request_number: u64,
    pub playback_cookie: Option<Vec<u8>>,
    pub contexts: BTreeMap<i32, Vec<u8>>,
    pub active_context_types: Vec<i32>,
}

impl SabrSession {
    pub fn new(server_abr_url: impl Into<String>) -> Self {
        Self {
            url: server_abr_url.into(),
            request_number: 0,
            playback_cookie: None,
            contexts: BTreeMap::new(),
            active_context_types: Vec::new(),
        }
    }

    pub fn apply(&mut self, response: &ParsedResponse) {
        if let Some(url) = &response.redirect_url {
            self.url = url.clone();
        }
        if let Some(cookie) = response
            .next_request_policy
            .as_ref()
            .and_then(|policy| policy.playback_cookie.clone())
        {
            self.playback_cookie = Some(cookie);
        }
        for update in &response.context_updates {
            if update.value.is_empty() {
                continue;
            }
            if !(update.keep_existing && self.contexts.contains_key(&update.context_type)) {
                self.contexts
                    .insert(update.context_type, update.value.clone());
            }
            if update.send_by_default && !self.active_context_types.contains(&update.context_type) {
                self.active_context_types.push(update.context_type);
            }
        }
    }

    /// `(contexts to send, types held back)` for the next request,
    /// `prepareSabrContexts` in the source.
    pub fn request_contexts(&self) -> (Vec<SabrContext>, Vec<i32>) {
        let mut send = Vec::new();
        let mut unsent = Vec::new();
        for (context_type, value) in &self.contexts {
            if self.active_context_types.contains(context_type) {
                send.push(SabrContext {
                    context_type: *context_type,
                    value: value.clone(),
                });
            } else {
                unsent.push(*context_type);
            }
        }
        (send, unsent)
    }
}

/// Binary POST transport, the `http::Transport` pattern for bodies
/// that are not text. Any HTTP status is a response, not an error.
pub trait BytesTransport {
    fn post_bytes(
        &self,
        url: &str,
        headers: &[(&str, &str)],
        body: &[u8],
        timeout: Option<Duration>,
    ) -> Result<BytesResponse, Error>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BytesResponse {
    pub status: u16,
    pub body: Vec<u8>,
}

impl BytesResponse {
    pub fn ok(&self) -> bool {
        (200..300).contains(&self.status)
    }
}

/// One segment request attempt: POST the encoded request and parse
/// the UMP answer. Retrying after a redirect/policy/context
/// handshake, waiting out a backoff, and minting a fresh token on
/// attestation-pending are the caller's loop, as in the source.
pub fn fetch_segment(
    transport: &dyn BytesTransport,
    request: &SegmentRequest,
    wanted: &WantedSegment,
) -> Result<ParsedResponse, Error> {
    let response = transport.post_bytes(
        &request.url(),
        &[
            ("content-type", "application/x-protobuf"),
            ("accept-encoding", "identity"),
            ("accept", "application/vnd.yt-ump"),
        ],
        &request.encode(),
        request.timeout,
    )?;
    if !response.ok() {
        return Err(Error::Http {
            status: response.status,
        });
    }
    let parsed = parse_ump_response(&response.body, wanted)?;
    if parsed.media.is_none() && parsed.stream_protection_status == Some(3) {
        return Err(Error::InvalidPoToken);
    }
    Ok(parsed)
}

/// Parse one UMP response body, keeping the wanted segment's media.
pub fn parse_ump_response(bytes: &[u8], wanted: &WantedSegment) -> Result<ParsedResponse, Error> {
    if bytes.len() > MAX_SABR_RESPONSE_BYTES {
        return Err(Error::TooLarge);
    }
    let mut parsed = ParsedResponse::default();
    let mut header: Option<MediaHeader> = None;
    let mut media: Vec<u8> = Vec::new();
    let mut complete = false;

    let mut rest = bytes;
    while !rest.is_empty() {
        let (part_type, used) = read_ump_varint(rest)
            .ok_or_else(|| Error::Protocol("truncated UMP part type".into()))?;
        rest = &rest[used..];
        let (size, used) = read_ump_varint(rest)
            .ok_or_else(|| Error::Protocol("truncated UMP part size".into()))?;
        rest = &rest[used..];
        let size =
            usize::try_from(size).map_err(|_| Error::Protocol("UMP part size overflow".into()))?;
        if size > MAX_SABR_RESPONSE_BYTES {
            return Err(Error::TooLarge);
        }
        if rest.len() < size {
            return Err(Error::Protocol("truncated UMP part payload".into()));
        }
        let (payload, tail) = rest.split_at(size);
        rest = tail;

        match part_type {
            part_id::MEDIA_HEADER => {
                if header.is_none() {
                    if let Some(candidate) = MediaHeader::decode(payload) {
                        if wanted
                            .format_id
                            .matches_received(candidate.format_id.as_ref())
                            && candidate.is_initialization == wanted.is_initialization
                            && wanted
                                .sequence_number
                                .is_none_or(|sequence| sequence == candidate.sequence_number)
                        {
                            header = Some(candidate);
                        }
                    }
                }
            }
            part_id::MEDIA => {
                if let Some(selected) = &header {
                    let (header_id, used) = read_ump_varint(payload)
                        .ok_or_else(|| Error::Protocol("MEDIA part without header id".into()))?;
                    if header_id == u64::from(selected.header_id) {
                        media.extend_from_slice(&payload[used..]);
                        if media.len() > MAX_SABR_RESPONSE_BYTES {
                            return Err(Error::TooLarge);
                        }
                    }
                }
            }
            part_id::MEDIA_END => {
                if let Some(selected) = &header {
                    let (header_id, _) = read_ump_varint(payload).ok_or_else(|| {
                        Error::Protocol("MEDIA_END part without header id".into())
                    })?;
                    if header_id == u64::from(selected.header_id) {
                        complete = true;
                        // Later parts in the same response are ignored,
                        // as the source aborts the response here.
                        break;
                    }
                }
            }
            part_id::NEXT_REQUEST_POLICY => {
                parsed.next_request_policy = Some(NextRequestPolicy::decode(payload));
            }
            part_id::SABR_REDIRECT => {
                parsed.redirect_url = proto_string_field(payload, 1);
            }
            part_id::SABR_ERROR => {
                return Err(Error::Sabr {
                    kind: proto_string_field(payload, 1).unwrap_or_default(),
                    code: proto_varint_field(payload, 2).unwrap_or_default() as i32,
                });
            }
            part_id::STREAM_PROTECTION_STATUS => {
                parsed.stream_protection_status =
                    proto_varint_field(payload, 1).map(|status| status as i32);
            }
            part_id::SABR_CONTEXT_UPDATE => {
                if let Some(update) = SabrContextUpdate::decode(payload) {
                    parsed.context_updates.push(update);
                }
            }
            part_id::RELOAD_PLAYER_RESPONSE => parsed.reload_player = true,
            part_id::CUEPOINT_LIST => parsed.cuepoint_lists.push(payload.to_vec()),
            part_id::LIVE_METADATA => parsed.live_metadata = Some(payload.to_vec()),
            other => parsed.other_part_types.push(other),
        }
    }

    if let Some(selected) = header {
        if !complete {
            if !media.is_empty() {
                return Err(Error::IncompleteSegment);
            }
        } else {
            if let Some(expected) = selected.segment_length_bytes {
                if expected >= 0 && media.len() as i64 != expected {
                    return Err(Error::Protocol(format!(
                        "segment length mismatch: expected {expected}, received {}",
                        media.len()
                    )));
                }
            }
            if !media.is_empty() {
                parsed.media = Some(MediaSegment {
                    data: media,
                    sequence_number: selected.sequence_number,
                    start_ms: selected.start_ms,
                    duration_ms: selected.duration_ms,
                    is_initialization: selected.is_initialization,
                });
            }
        }
    }
    Ok(parsed)
}

#[derive(Debug, Default)]
struct MediaHeader {
    header_id: u32,
    sequence_number: i32,
    start_ms: i64,
    duration_ms: Option<i64>,
    is_initialization: bool,
    segment_length_bytes: Option<i64>,
    format_id: Option<FormatId>,
}

impl MediaHeader {
    fn decode(bytes: &[u8]) -> Option<Self> {
        let mut header = MediaHeader::default();
        for field in ProtoFields::new(bytes) {
            let (number, value) = field.ok()?;
            match (number, value) {
                (1, ProtoValue::Varint(v)) => header.header_id = v as u32,
                (8, ProtoValue::Varint(v)) => header.is_initialization = v != 0,
                (9, ProtoValue::Varint(v)) => header.sequence_number = v as i32,
                (11, ProtoValue::Varint(v)) => header.start_ms = v as i64,
                (12, ProtoValue::Varint(v)) => header.duration_ms = Some(v as i64),
                (13, ProtoValue::Bytes(v)) => header.format_id = FormatId::decode(v),
                (14, ProtoValue::Varint(v)) => header.segment_length_bytes = Some(v as i64),
                _ => {}
            }
        }
        Some(header)
    }
}

impl NextRequestPolicy {
    fn decode(bytes: &[u8]) -> Self {
        Self {
            backoff_time_ms: proto_varint_field(bytes, 4).unwrap_or_default() as i32,
            playback_cookie: proto_bytes_field(bytes, 7).map(<[u8]>::to_vec),
        }
    }
}

impl SabrContextUpdate {
    fn decode(bytes: &[u8]) -> Option<Self> {
        Some(Self {
            context_type: proto_varint_field(bytes, 1)? as i32,
            value: proto_bytes_field(bytes, 3).unwrap_or_default().to_vec(),
            send_by_default: proto_varint_field(bytes, 4).unwrap_or_default() != 0,
            keep_existing: proto_varint_field(bytes, 5).unwrap_or_default() == 2,
        })
    }
}

/// One adaptive format as the manifest needs it. The Innertube
/// `Format` carries no `lastModified`/`xtags`/ranges, so those start
/// unset from [`SabrFormat::from_innertube`] and the bridge fills
/// them when it has the full player response.
#[derive(Debug, Clone, PartialEq)]
pub struct SabrFormat {
    pub format_id: FormatId,
    pub mime_type: String,
    pub bitrate: Option<u64>,
    pub width: Option<u64>,
    pub height: Option<u64>,
    pub fps: Option<u64>,
    /// Byte range of the initialization segment inside the init
    /// response, when known (`initRange` in the source manifest).
    pub init_range: Option<(u64, u64)>,
    pub index_range: Option<(u64, u64)>,
}

impl SabrFormat {
    pub fn from_innertube(format: &Format) -> Self {
        Self {
            format_id: FormatId::new(format.itag as i32),
            mime_type: format.mime_type.clone(),
            bitrate: format.bitrate,
            width: format.width,
            height: format.height,
            fps: format.fps,
            init_range: None,
            index_range: None,
        }
    }

    pub fn is_audio(&self) -> bool {
        self.mime_type.starts_with("audio/")
    }

    fn base_mime_type(&self) -> &str {
        self.mime_type.split(';').next().unwrap_or_default().trim()
    }

    fn codecs(&self) -> Option<&str> {
        let start = self.mime_type.find("codecs=")? + "codecs=".len();
        let rest = self.mime_type[start..].trim_start_matches('"');
        let end = rest.find(['"', ';']).unwrap_or(rest.len());
        Some(&rest[..end])
    }
}

/// How the generated MPD addresses segments. Segment URIs use the
/// source's scheme form, so the player must route that scheme to
/// [`fetch_segment`]; the `serverAbrStreamingUrl` itself is a
/// session address and is never written into the manifest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManifestOptions {
    pub scheme: String,
    pub duration_ms: u64,
    /// Nominal segment duration for the `SegmentTemplate`.
    pub segment_duration_ms: u64,
    pub start_number: u64,
}

impl Default for ManifestOptions {
    fn default() -> Self {
        Self {
            scheme: "sabr".to_owned(),
            duration_ms: 0,
            segment_duration_ms: 5_000,
            start_number: 0,
        }
    }
}

/// A generated manifest plus the session URL its segment requests
/// POST to, kept side by side so neither is used as the other.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DashManifest {
    pub mpd: String,
    pub server_abr_streaming_url: String,
}

/// Build a static DASH MPD from the adaptive formats of a SABR-only
/// player answer. Audio and video formats become adaptation sets
/// grouped by base mime type; formats that are neither are skipped,
/// as are duplicates of a format id. `None` when there is no usable
/// format or no session URL to fetch segments from.
pub fn dash_manifest(
    formats: &[SabrFormat],
    server_abr_streaming_url: &str,
    options: &ManifestOptions,
) -> Option<DashManifest> {
    if server_abr_streaming_url.trim().is_empty() || options.segment_duration_ms == 0 {
        return None;
    }
    let mut seen: Vec<String> = Vec::new();
    let mut groups: Vec<(&str, Vec<&SabrFormat>)> = Vec::new();
    for format in formats {
        if !format.is_audio() && !format.mime_type.starts_with("video/") {
            continue;
        }
        let id = format.format_id.to_string_id();
        if seen.contains(&id) {
            continue;
        }
        seen.push(id);
        match groups
            .iter_mut()
            .find(|(mime, _)| *mime == format.base_mime_type())
        {
            Some((_, group)) => group.push(format),
            None => groups.push((format.base_mime_type(), vec![format])),
        }
    }
    if groups.is_empty() {
        return None;
    }

    let duration = format!(
        "PT{}.{:03}S",
        options.duration_ms / 1000,
        options.duration_ms % 1000
    );
    let mut mpd = String::new();
    mpd.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    mpd.push_str(&format!(
        "<MPD xmlns=\"urn:mpeg:dash:schema:mpd:2011\" type=\"static\" \
         mediaPresentationDuration=\"{duration}\" minBufferTime=\"PT1.500S\" \
         profiles=\"urn:mpeg:dash:profile:isoff-live:2011\">\n<Period duration=\"{duration}\">\n"
    ));
    for (set_index, (mime, group)) in groups.iter().enumerate() {
        let kind = if mime.starts_with("audio/") {
            "audio"
        } else {
            "video"
        };
        mpd.push_str(&format!(
            "<AdaptationSet id=\"{set_index}\" contentType=\"{kind}\" mimeType=\"{}\" \
             segmentAlignment=\"true\">\n",
            xml_escape(mime)
        ));
        for format in group {
            let id = format.format_id.to_string_id();
            let segment_base =
                format!("{}:{kind}?formatId={}", options.scheme, percent_encode(&id));
            let mut representation = format!(
                "<Representation id=\"{}\" bandwidth=\"{}\"",
                xml_escape(&id),
                format.bitrate.unwrap_or_default()
            );
            if let Some(codecs) = format.codecs() {
                representation.push_str(&format!(" codecs=\"{}\"", xml_escape(codecs)));
            }
            if let Some(width) = format.width {
                representation.push_str(&format!(" width=\"{width}\""));
            }
            if let Some(height) = format.height {
                representation.push_str(&format!(" height=\"{height}\""));
            }
            if let Some(fps) = format.fps {
                representation.push_str(&format!(" frameRate=\"{fps}\""));
            }
            representation.push('>');
            mpd.push_str(&representation);
            // One template per representation: the format id differs.
            // Init/index byte ranges stay on SabrFormat for the
            // caller's segment-index parsing, as in the source, where
            // they slice the init response rather than the manifest.
            mpd.push_str(&format!(
                "<SegmentTemplate timescale=\"1000\" duration=\"{}\" startNumber=\"{}\" \
                 initialization=\"{segment_base}&amp;init\" \
                 media=\"{segment_base}&amp;sq=$Number$&amp;startTimeMs=$Time$\"/>",
                options.segment_duration_ms, options.start_number
            ));
            mpd.push_str("</Representation>\n");
        }
        mpd.push_str("</AdaptationSet>\n");
    }
    mpd.push_str("</Period>\n</MPD>\n");
    Some(DashManifest {
        mpd,
        server_abr_streaming_url: server_abr_streaming_url.to_owned(),
    })
}

fn xml_escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// `encodeURIComponent` for the characters a format id can carry.
fn percent_encode(text: &str) -> String {
    let mut out = String::new();
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char)
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

/// UMP varint (`readUmpVarInt`): the first byte's leading ones give
/// the length, its remaining bits are the low bits of the value,
/// and each following byte adds eight more, little-endian.
pub fn read_ump_varint(bytes: &[u8]) -> Option<(u64, usize)> {
    let first = *bytes.first()?;
    let length = if first < 0x80 {
        1
    } else if first < 0xc0 {
        2
    } else if first < 0xe0 {
        3
    } else if first < 0xf0 {
        4
    } else {
        5
    };
    if bytes.len() < length {
        return None;
    }
    let mut value = if length == 5 {
        0
    } else {
        u64::from(first & (0xff >> length))
    };
    let mut shift = if length == 5 { 0 } else { 8 - length };
    for byte in &bytes[1..length] {
        value += u64::from(*byte) << shift;
        shift += 8;
    }
    Some((value, length))
}

/// Inverse of [`read_ump_varint`], for building UMP parts.
pub fn write_ump_varint(out: &mut Vec<u8>, value: u64) {
    // (length, value bits the first byte carries)
    let (length, first_bits) = if value < 0x80 {
        (1, 7)
    } else if value < 0x4000 {
        (2, 6)
    } else if value < 0x20_0000 {
        (3, 5)
    } else if value < 0x1000_0000 {
        (4, 4)
    } else {
        (5, 0)
    };
    let prefix = match length {
        1 => 0,
        2 => 0x80,
        3 => 0xc0,
        4 => 0xe0,
        _ => 0xf0,
    };
    let mask = if first_bits == 0 {
        0
    } else {
        (1u64 << first_bits) - 1
    };
    out.push(prefix | (value & mask) as u8);
    let mut shift = if length == 5 { 0 } else { 8 - length };
    for _ in 1..length {
        out.push((value >> shift) as u8);
        shift += 8;
    }
}

// Minimal protobuf wire format: varint, length-delimited, and
// fixed32/64 skipping. Enough for the SABR messages above.

fn put_proto_varint(out: &mut Vec<u8>, mut value: u64) {
    loop {
        let byte = (value & 0x7f) as u8;
        value >>= 7;
        if value == 0 {
            out.push(byte);
            return;
        }
        out.push(byte | 0x80);
    }
}

fn put_varint_field(out: &mut Vec<u8>, number: u32, value: u64) {
    put_proto_varint(out, u64::from(number) << 3);
    put_proto_varint(out, value);
}

fn put_bytes_field(out: &mut Vec<u8>, number: u32, value: &[u8]) {
    put_proto_varint(out, (u64::from(number) << 3) | 2);
    put_proto_varint(out, value.len() as u64);
    out.extend_from_slice(value);
}

fn put_fixed32_field(out: &mut Vec<u8>, number: u32, value: u32) {
    put_proto_varint(out, (u64::from(number) << 3) | 5);
    out.extend_from_slice(&value.to_le_bytes());
}

enum ProtoValue<'a> {
    Varint(u64),
    Bytes(&'a [u8]),
    Fixed32,
    Fixed64,
}

struct ProtoFields<'a> {
    rest: &'a [u8],
}

impl<'a> ProtoFields<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self { rest: bytes }
    }

    fn take_varint(&mut self) -> Option<u64> {
        let mut value: u64 = 0;
        let mut shift = 0;
        loop {
            let byte = *self.rest.first()?;
            self.rest = &self.rest[1..];
            if shift == 63 && byte > 1 {
                return None;
            }
            value |= u64::from(byte & 0x7f) << shift;
            if byte & 0x80 == 0 {
                return Some(value);
            }
            shift += 7;
            if shift > 63 {
                return None;
            }
        }
    }
}

impl<'a> Iterator for ProtoFields<'a> {
    type Item = Result<(u32, ProtoValue<'a>), ()>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.rest.is_empty() {
            return None;
        }
        let tag = self.take_varint()?;
        let number = (tag >> 3) as u32;
        let value = match tag & 7 {
            0 => ProtoValue::Varint(self.take_varint()?),
            2 => {
                let length = usize::try_from(self.take_varint()?).ok()?;
                if self.rest.len() < length {
                    return Some(Err(()));
                }
                let (bytes, tail) = self.rest.split_at(length);
                self.rest = tail;
                ProtoValue::Bytes(bytes)
            }
            5 => {
                if self.rest.len() < 4 {
                    return Some(Err(()));
                }
                self.rest = &self.rest[4..];
                ProtoValue::Fixed32
            }
            1 => {
                if self.rest.len() < 8 {
                    return Some(Err(()));
                }
                self.rest = &self.rest[8..];
                ProtoValue::Fixed64
            }
            _ => return Some(Err(())),
        };
        Some(Ok((number, value)))
    }
}

fn proto_varint_field(bytes: &[u8], wanted: u32) -> Option<u64> {
    ProtoFields::new(bytes).find_map(|field| match field {
        Ok((number, ProtoValue::Varint(value))) if number == wanted => Some(value),
        _ => None,
    })
}

fn proto_bytes_field(bytes: &[u8], wanted: u32) -> Option<&[u8]> {
    ProtoFields::new(bytes).find_map(|field| match field {
        Ok((number, ProtoValue::Bytes(value))) if number == wanted => Some(value),
        _ => None,
    })
}

fn proto_string_field(bytes: &[u8], wanted: u32) -> Option<String> {
    proto_bytes_field(bytes, wanted).map(|value| String::from_utf8_lossy(value).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    fn part(part_type: u64, payload: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        write_ump_varint(&mut out, part_type);
        write_ump_varint(&mut out, payload.len() as u64);
        out.extend_from_slice(payload);
        out
    }

    fn media_part(part_type: u64, header_id: u64, data: &[u8]) -> Vec<u8> {
        let mut payload = Vec::new();
        write_ump_varint(&mut payload, header_id);
        payload.extend_from_slice(data);
        part(part_type, &payload)
    }

    fn media_header(
        header_id: u32,
        format_id: &FormatId,
        sequence_number: i32,
        is_initialization: bool,
        segment_length: Option<i64>,
    ) -> Vec<u8> {
        let mut payload = Vec::new();
        put_varint_field(&mut payload, 1, u64::from(header_id));
        put_varint_field(&mut payload, 8, u64::from(is_initialization));
        put_varint_field(&mut payload, 9, sequence_number as i64 as u64);
        put_varint_field(&mut payload, 11, 10_000);
        put_varint_field(&mut payload, 12, 5_000);
        put_bytes_field(&mut payload, 13, &format_id.encode());
        if let Some(length) = segment_length {
            put_varint_field(&mut payload, 14, length as u64);
        }
        part(part_id::MEDIA_HEADER, &payload)
    }

    fn wanted() -> WantedSegment {
        WantedSegment {
            format_id: FormatId {
                itag: 251,
                last_modified: 123,
                xtags: None,
            },
            is_initialization: false,
            sequence_number: Some(2),
        }
    }

    #[test]
    fn format_id_string_round_trips_with_hyphenated_xtags() {
        let format = FormatId {
            itag: 140,
            last_modified: 999,
            xtags: Some("acont-original-drc".to_owned()),
        };
        assert_eq!(format.to_string_id(), "140-999-acont-original-drc");
        assert_eq!(FormatId::parse("140-999-acont-original-drc"), Some(format));
        assert_eq!(
            FormatId::parse("251-0-"),
            Some(FormatId {
                itag: 251,
                last_modified: 0,
                xtags: None
            })
        );
        assert_eq!(FormatId::parse("nope"), None);
        // A received header omitting the zero fields still matches.
        assert!(FormatId::new(251).matches_received(Some(&FormatId::new(251))));
        assert!(!FormatId::new(251).matches_received(None));
    }

    #[test]
    fn ump_varint_round_trips_every_length() {
        for value in [
            0,
            1,
            127,
            128,
            16_383,
            16_384,
            2_097_151,
            268_435_455,
            u64::from(u32::MAX),
        ] {
            let mut encoded = Vec::new();
            write_ump_varint(&mut encoded, value);
            assert_eq!(
                read_ump_varint(&encoded),
                Some((value, encoded.len())),
                "{value}"
            );
        }
        assert_eq!(read_ump_varint(&[]), None);
        assert_eq!(read_ump_varint(&[0xc0]), None);
    }

    #[test]
    fn parses_wanted_segment_and_ignores_other_formats() {
        let other = FormatId::new(137);
        let mut body = Vec::new();
        body.extend(media_header(1, &other, 2, false, Some(3)));
        body.extend(media_part(part_id::MEDIA, 1, b"vid"));
        body.extend(media_header(2, &wanted().format_id, 2, false, Some(5)));
        body.extend(media_part(part_id::MEDIA, 2, b"aud"));
        body.extend(media_part(part_id::MEDIA, 2, b"io"));
        body.extend(media_part(part_id::MEDIA_END, 2, b""));
        // Parts after MEDIA_END are ignored, even a redirect.
        let mut redirect = Vec::new();
        put_bytes_field(&mut redirect, 1, b"https://rr.example/late");
        body.extend(part(part_id::SABR_REDIRECT, &redirect));

        let parsed = parse_ump_response(&body, &wanted()).unwrap();
        let media = parsed.media.unwrap();
        assert_eq!(media.data, b"audio");
        assert_eq!(media.sequence_number, 2);
        assert_eq!(media.start_ms, 10_000);
        assert_eq!(media.duration_ms, Some(5_000));
        assert_eq!(parsed.redirect_url, None);
    }

    #[test]
    fn handshake_parts_update_the_session() {
        let mut policy = Vec::new();
        put_varint_field(&mut policy, 4, 250);
        put_bytes_field(&mut policy, 7, b"cookie-bytes");
        let mut update = Vec::new();
        put_varint_field(&mut update, 1, 5);
        put_bytes_field(&mut update, 3, b"context-value");
        put_varint_field(&mut update, 4, 1);
        let mut redirect = Vec::new();
        put_bytes_field(&mut redirect, 1, b"https://rr.example/videoplayback?sabr=2");
        let mut protection = Vec::new();
        put_varint_field(&mut protection, 1, 2);

        let mut body = Vec::new();
        body.extend(part(part_id::STREAM_PROTECTION_STATUS, &protection));
        body.extend(part(part_id::SABR_CONTEXT_UPDATE, &update));
        body.extend(part(part_id::NEXT_REQUEST_POLICY, &policy));
        body.extend(part(part_id::SABR_REDIRECT, &redirect));
        body.extend(part(999, b"unknown"));

        let parsed = parse_ump_response(&body, &wanted()).unwrap();
        assert_eq!(parsed.media, None);
        assert_eq!(parsed.stream_protection_status, Some(2));
        assert_eq!(
            parsed.next_request_policy.as_ref().unwrap().backoff_time_ms,
            250
        );
        assert_eq!(parsed.other_part_types, vec![999]);

        let mut session = SabrSession::new("https://rr.example/videoplayback?sabr=1");
        session.apply(&parsed);
        assert_eq!(session.url, "https://rr.example/videoplayback?sabr=2");
        assert_eq!(
            session.playback_cookie.as_deref(),
            Some(&b"cookie-bytes"[..])
        );
        let (send, unsent) = session.request_contexts();
        assert_eq!(
            send,
            vec![SabrContext {
                context_type: 5,
                value: b"context-value".to_vec()
            }]
        );
        assert!(unsent.is_empty());
    }

    #[test]
    fn incomplete_and_mismatched_segments_are_errors() {
        let mut body = media_header(1, &wanted().format_id, 2, false, Some(5));
        body.extend(media_part(part_id::MEDIA, 1, b"aud"));
        assert_eq!(
            parse_ump_response(&body, &wanted()),
            Err(Error::IncompleteSegment)
        );

        body.extend(media_part(part_id::MEDIA_END, 1, b""));
        assert!(matches!(
            parse_ump_response(&body, &wanted()),
            Err(Error::Protocol(message)) if message.contains("expected 5, received 3")
        ));

        assert!(matches!(
            parse_ump_response(&[20, 10, 1], &wanted()),
            Err(Error::Protocol(_))
        ));
    }

    #[test]
    fn sabr_error_part_is_an_error() {
        let mut payload = Vec::new();
        put_bytes_field(&mut payload, 1, b"INVALID_ARGUMENT");
        put_varint_field(&mut payload, 2, 7);
        assert_eq!(
            parse_ump_response(&part(part_id::SABR_ERROR, &payload), &wanted()),
            Err(Error::Sabr {
                kind: "INVALID_ARGUMENT".to_owned(),
                code: 7
            })
        );
    }

    type SeenRequest = (String, Vec<(String, String)>, Vec<u8>);

    struct FakeTransport {
        response: BytesResponse,
        seen: RefCell<Vec<SeenRequest>>,
    }

    impl BytesTransport for FakeTransport {
        fn post_bytes(
            &self,
            url: &str,
            headers: &[(&str, &str)],
            body: &[u8],
            _timeout: Option<Duration>,
        ) -> Result<BytesResponse, Error> {
            self.seen.borrow_mut().push((
                url.to_owned(),
                headers
                    .iter()
                    .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
                    .collect(),
                body.to_vec(),
            ));
            Ok(self.response.clone())
        }
    }

    fn request() -> SegmentRequest {
        SegmentRequest {
            server_abr_url: "https://rr.example/videoplayback?sabr=1&rn=9".to_owned(),
            request_number: 3,
            audio_format: wanted().format_id,
            video_format: Some(FormatId::new(137)),
            caption_format: None,
            initialization_format_ids: vec![wanted().format_id, FormatId::new(137)],
            buffered_ranges: vec![BufferedRange::full(FormatId::new(137))],
            player_time_ms: 10_000,
            bandwidth_estimate: 5_000_000,
            sticky_resolution: Some(720),
            playback_rate: Some(1.0),
            enabled_track_types_bitfield: 0,
            drc_enabled: false,
            enable_voice_boost: false,
            viewport_width: Some(1280),
            viewport_height: Some(720),
            po_token: b"token".to_vec(),
            playback_cookie: Some(b"cookie".to_vec()),
            client_info: Some(ClientInfo {
                client_name: Some(1),
                client_version: Some("2.0".to_owned()),
                ..ClientInfo::default()
            }),
            sabr_contexts: vec![],
            unsent_sabr_context_types: vec![5],
            ustreamer_config: b"config".to_vec(),
            timeout: None,
        }
    }

    #[test]
    fn fetch_posts_protobuf_to_rn_url_and_parses_media() {
        let mut body = media_header(1, &wanted().format_id, 2, false, Some(3));
        body.extend(media_part(part_id::MEDIA, 1, b"abc"));
        body.extend(media_part(part_id::MEDIA_END, 1, b""));
        let fake = FakeTransport {
            response: BytesResponse { status: 200, body },
            seen: RefCell::new(Vec::new()),
        };
        let parsed = fetch_segment(&fake, &request(), &wanted()).unwrap();
        assert_eq!(parsed.media.unwrap().data, b"abc");

        let seen = fake.seen.borrow();
        // Existing rn replaced, other query pairs kept.
        assert_eq!(seen[0].0, "https://rr.example/videoplayback?sabr=1&rn=3");
        assert!(seen[0]
            .1
            .contains(&("accept".to_owned(), "application/vnd.yt-ump".to_owned())));
        // The encoded request carries the selected formats (16/17),
        // ustreamer config (5), and streamer context (19).
        let fields: Vec<u32> = ProtoFields::new(&seen[0].2)
            .map(|field| field.unwrap().0)
            .collect();
        for expected in [1, 2, 3, 5, 16, 17, 19] {
            assert!(fields.contains(&expected), "{fields:?}");
        }
        assert_eq!(proto_bytes_field(&seen[0].2, 5), Some(&b"config"[..]));
        let streamer_context = proto_bytes_field(&seen[0].2, 19).unwrap();
        assert_eq!(proto_bytes_field(streamer_context, 2), Some(&b"token"[..]));
        assert_eq!(proto_bytes_field(streamer_context, 3), Some(&b"cookie"[..]));
        assert_eq!(proto_varint_field(streamer_context, 6), Some(5));
    }

    #[test]
    fn fetch_maps_http_status_and_refused_token() {
        let fake = FakeTransport {
            response: BytesResponse {
                status: 403,
                body: Vec::new(),
            },
            seen: RefCell::new(Vec::new()),
        };
        assert_eq!(
            fetch_segment(&fake, &request(), &wanted()),
            Err(Error::Http { status: 403 })
        );

        let mut protection = Vec::new();
        put_varint_field(&mut protection, 1, 3);
        let fake = FakeTransport {
            response: BytesResponse {
                status: 200,
                body: part(part_id::STREAM_PROTECTION_STATUS, &protection),
            },
            seen: RefCell::new(Vec::new()),
        };
        assert_eq!(
            fetch_segment(&fake, &request(), &wanted()),
            Err(Error::InvalidPoToken)
        );
    }

    #[test]
    fn dash_manifest_groups_formats_and_keeps_session_url_out() {
        let formats = vec![
            SabrFormat {
                format_id: FormatId {
                    itag: 251,
                    last_modified: 123,
                    xtags: None,
                },
                mime_type: "audio/webm; codecs=\"opus\"".to_owned(),
                bitrate: Some(160_000),
                width: None,
                height: None,
                fps: None,
                init_range: Some((0, 100)),
                index_range: Some((101, 200)),
            },
            SabrFormat {
                format_id: FormatId::new(137),
                mime_type: "video/mp4; codecs=\"avc1.640028\"".to_owned(),
                bitrate: Some(4_500_000),
                width: Some(1920),
                height: Some(1080),
                fps: Some(30),
                init_range: None,
                index_range: None,
            },
            // Duplicate id and a non-media format are skipped.
            SabrFormat {
                format_id: FormatId::new(137),
                mime_type: "video/mp4; codecs=\"avc1.640028\"".to_owned(),
                bitrate: Some(1),
                width: None,
                height: None,
                fps: None,
                init_range: None,
                index_range: None,
            },
        ];
        let manifest = dash_manifest(
            &formats,
            "https://rr.example/videoplayback?sabr=secret",
            &ManifestOptions {
                duration_ms: 61_500,
                ..ManifestOptions::default()
            },
        )
        .unwrap();
        assert!(manifest
            .mpd
            .contains("mediaPresentationDuration=\"PT61.500S\""));
        assert!(manifest
            .mpd
            .contains("contentType=\"audio\" mimeType=\"audio/webm\""));
        assert!(manifest.mpd.contains("codecs=\"opus\""));
        assert!(manifest
            .mpd
            .contains("width=\"1920\" height=\"1080\" frameRate=\"30\""));
        assert!(manifest
            .mpd
            .contains("initialization=\"sabr:audio?formatId=251-123-&amp;init\""));
        assert!(manifest.mpd.contains(
            "media=\"sabr:video?formatId=137-0-&amp;sq=$Number$&amp;startTimeMs=$Time$\""
        ));
        assert_eq!(manifest.mpd.matches("<SegmentTemplate").count(), 2);
        assert_eq!(manifest.mpd.matches("<Representation").count(), 2);
        // The session URL travels beside the manifest, never inside it.
        assert!(!manifest.mpd.contains("rr.example"));
        assert_eq!(
            manifest.server_abr_streaming_url,
            "https://rr.example/videoplayback?sabr=secret"
        );

        assert_eq!(
            dash_manifest(&formats, "  ", &ManifestOptions::default()),
            None
        );
        assert_eq!(
            dash_manifest(&[], "https://rr.example/x", &ManifestOptions::default()),
            None
        );
    }

    #[test]
    fn sabr_format_from_innertube_keeps_identity_fields() {
        let format = Format {
            itag: 140,
            mime_type: "audio/mp4; codecs=\"mp4a.40.2\"".to_owned(),
            bitrate: Some(128_000),
            width: None,
            height: None,
            fps: None,
            quality_label: None,
            audio_quality: None,
            approx_duration_ms: None,
            content_length: None,
            url: None,
            signature_cipher: None,
        };
        let sabr = SabrFormat::from_innertube(&format);
        assert_eq!(sabr.format_id, FormatId::new(140));
        assert!(sabr.is_audio());
        assert_eq!(sabr.codecs(), Some("mp4a.40.2"));
        assert_eq!(sabr.init_range, None);
    }
}

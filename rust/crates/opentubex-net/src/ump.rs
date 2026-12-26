//! UMP host injection: the Rust side of the bridge's
//! `sabrUmpRequest` hook.
//!
//! The bridge (`rust/bridge/player-bridge.js`) cannot build a
//! `VideoPlaybackAbrRequest` itself: it forwards each Shaka segment
//! request as plain data to a host hook
//! (`OpenTubeXBridge.setSabrUmpRequest(fn)` or
//! `window.OpenTubeXHost.sabrUmpRequest`) and extracts the wanted
//! init/media segment from the raw UMP response the hook returns.
//! This module is that hook's Rust implementation: it parses the
//! plain-data request, builds the protobuf request through
//! [`crate::sabr`], POSTs it, applies the session answers a UMP
//! response carries (redirect, playback cookie, context updates,
//! backoff), retries the handshake answers that change the next
//! request (an answer with no segment and no such progress is
//! terminal, as the source's empty response is), and returns the
//! raw UMP bytes of the answer that carried the wanted segment.
//!
//! Source behavior this preserves:
//! - Bridge request shape (`createSabrSchemePlugin` hostRequest):
//!   `{ formatId, format: { itag, lastModified, xtags }, isInit,
//!   streamKind, sequenceNumber, startTimeMs, resolution,
//!   videoFormatId, url, headers, innertubeClientVersion,
//!   clientInfo, poToken, ustreamerConfig, sabrData }`, where
//!   `poToken`/`ustreamerConfig` are the base64 strings `sabrData`
//!   carries and `videoFormatId` is the fake video format an
//!   audio-only stream names to the server.
//! - `SabrSchemePlugin.js` (`createSabrTransport`): token and
//!   ustreamer config are `base64ToU8` of those strings, the request
//!   names the selected audio+video pair, a media request lists the
//!   formats whose init it already has as `initializationFormatIds`
//!   (an init request lists none), `enabledTrackTypesBitfield` is 7
//!   with captions, 1 audio-only, else 0, and the POST headers are
//!   `content-type: application/x-protobuf`,
//!   `accept-encoding: identity`, `accept: application/vnd.yt-ump`.
//! - The proven harness loop (`rust/bridge/youtubei-harness.mjs`
//!   `--sabr`, which fetched real init/media segments): at most 8
//!   attempts, `rn` counting up per attempt, handshake answers
//!   (redirect/policy/context) applied to the session and retried,
//!   backoff waited out with a 30 s cap, `STREAM_PROTECTION_STATUS`
//!   3 without media is a refused PO token, and the media request
//!   reports the other kind's format fully buffered so only the
//!   wanted segment is sent. A live answer carrying the wanted
//!   segment's neighbor (`targetDurationMs` asks) re-targets the
//!   next attempt's player time from that neighbor between the
//!   bounds neighbors seen so far set, as `retargetLiveRequest`
//!   does in the source, instead of re-POSTing the estimate.
//!
//! Boundaries: the host must be constructed with the audio/video
//! format pair the manifest selected, because a bridge segment
//! request names only the wanted format (plus the audio-only fake
//! video); without the pair this module errors instead of inventing
//! a format. Player-buffer-accurate `bufferedRanges`, PO-token
//! minting/refresh on attestation-pending (status 2), and reloading
//! the player response stay with the caller: status 2 beside a
//! segment is reported in [`UmpHostResponse`], status 2 without
//! one returns at once as [`UmpHostSignal::AttestationPending`]
//! (the raw answer for the bridge's mint cue; retrying inside the
//! host would only re-POST the pending token), and a
//! `RELOAD_PLAYER_RESPONSE` answer is
//! the structured [`UmpHostSignal::ReloadPlayer`] signal (raw bytes
//! kept for the bridge, session reset), never an error and never
//! retried. The signal latches for the retired stream URL, as
//! `reloadRequested` does in the bridge: repeat requests for that
//! URL return the same signal without another POST, until the
//! caller reloads and either presents the new stream URL or calls
//! [`UmpHost::reset_session`]. A live-head request (`isLiveHead`)
//! is answered by the `LIVE_METADATA` head alone: the head arrives
//! before the media at the live edge, so a usable head without any
//! media segment is the structured [`UmpHostSignal::LiveHead`]
//! signal (decoded head plus raw bytes for the bridge), never a
//! handshake retry waiting for edge media to ride along. Errors
//! never carry the session URL or the token.

use std::fmt;
use std::time::Duration;

use serde_json::Value;

use crate::sabr::{
    googlevideo_fallback_url, parse_ump_response_without_media_data, part_id,
    post_segment_reporting_backup, read_ump_varint, reload_payload_decodes, validate_sabr_url,
    write_ump_varint, BufferedRange, BytesTransport, ClientInfo, Error, FormatId, NeighborSegment,
    SabrLiveHead, SabrSession, SegmentRequest, WantedSegment,
};

/// Attempts per segment request, handshake retries included (the
/// harness cap; the real session answered on the third attempt).
pub const MAX_UMP_ATTEMPTS: usize = 8;

/// Longest `NEXT_REQUEST_POLICY` backoff waited out between
/// attempts; a longer one is capped, not obeyed blindly.
pub const MAX_BACKOFF: Duration = Duration::from_secs(30);

/// Longest decoded PO token / ustreamer config accepted from the
/// bridge. Real values are well under a kilobyte; the cap stops a
/// broken or hostile bridge payload from being copied into every
/// segment request of the session.
const MAX_SESSION_BYTES: usize = 64 * 1024;

/// Longest base64 text naming [`MAX_SESSION_BYTES`] decoded bytes,
/// judged before any decode allocation.
const MAX_SESSION_BASE64_BYTES: usize = MAX_SESSION_BYTES.div_ceil(3) * 4;

/// Longest bridge segment URI scanned for the `&drc` / `&vb`
/// flags. A real segment URI is a scheme, a kind, and a format id;
/// a longer one is not scanned for flags it cannot legitimately
/// carry at that size.
const MAX_BRIDGE_URI_BYTES: usize = 8 * 1024;

/// Longest bridge-supplied string kept (xtags, client-info fields).
const MAX_BRIDGE_STRING_BYTES: usize = 256;

/// Longest latched reload answer kept for repeat requests. Only
/// the `RELOAD_PLAYER_RESPONSE` part itself is retained (the
/// first return still carries the whole answer), and a part
/// framing past this is dropped rather than pinned: the latch
/// lives until the caller reloads, so retaining the full body
/// would let one answer hold the whole response cap, cloned on
/// every repeat request.
const MAX_RELOAD_LATCH_BYTES: usize = 64 * 1024;

/// `SABR_LIVE_HEAD_TIME_MS`: the live head is asked for with
/// `Number.MAX_SAFE_INTEGER` player time in the source.
const LIVE_HEAD_TIME_MS: i64 = 9_007_199_254_740_991;

/// One bridge segment request, parsed and validated. Byte fields are
/// already base64-decoded, as `base64ToU8` decodes them in the
/// source.
#[derive(Clone, PartialEq)]
pub struct UmpHostRequest {
    /// `serverAbrStreamingUrl` from `sabrData.url`.
    pub url: String,
    /// The format Shaka asked a segment of.
    pub format: FormatId,
    pub is_init: bool,
    /// The bridge's live-head ask (`isLiveHead`, or a `live` stream
    /// kind): only the `LIVE_METADATA` head is wanted, at the live
    /// edge, with no media segment needed to answer it. The named
    /// format is the audio format, as the bridge forwards it.
    pub is_live_head: bool,
    /// `audio`, `video`, `text` (live captions), or `live` (the
    /// segment URI's stream kind).
    pub stream_kind: Option<String>,
    pub sequence_number: Option<i32>,
    pub start_time_ms: Option<i64>,
    /// Live segments only (`targetDurationMs`): the duration the
    /// manifest estimates each segment at. With it, an answer
    /// carrying the wanted segment's neighbor re-targets the
    /// next attempt's player time instead of re-POSTing the
    /// estimate that produced the neighbor.
    pub target_duration_ms: Option<i64>,
    pub resolution: Option<i32>,
    /// Fake video format an audio-only stream names to the server.
    pub video_format: Option<FormatId>,
    pub drc_enabled: bool,
    pub enable_voice_boost: bool,
    pub po_token: Vec<u8>,
    pub ustreamer_config: Vec<u8>,
    pub client_info: Option<ClientInfo>,
}

/// Redacted: URL, PO token, and ustreamer config are session
/// material and must not reach a log through `{:?}`.
impl fmt::Debug for UmpHostRequest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("UmpHostRequest")
            .field("url", &"<redacted>")
            .field("format", &self.format)
            .field("is_init", &self.is_init)
            .field("is_live_head", &self.is_live_head)
            .field("stream_kind", &self.stream_kind)
            .field("sequence_number", &self.sequence_number)
            .field("po_token_bytes", &self.po_token.len())
            .field("ustreamer_config_bytes", &self.ustreamer_config.len())
            .finish_non_exhaustive()
    }
}

impl UmpHostRequest {
    /// Parse the plain-data object the bridge passes to
    /// `sabrUmpRequest`. Missing session inputs fall back to the
    /// nested `sabrData` copy the bridge also forwards. Every
    /// failure names the field, never its value.
    pub fn from_bridge_json(request: &Value) -> Result<Self, Error> {
        let sabr_data = request.get("sabrData");
        // An empty string at the top level is absent, not a
        // value: it must not shadow the nested `sabrData` copy
        // of the token/config/url the bridge also forwards.
        let usable =
            |value: &Value| !value.is_null() && value.as_str().is_none_or(|text| !text.is_empty());
        let field = |name: &str| {
            request
                .get(name)
                .filter(|value| usable(value))
                .or_else(|| sabr_data.and_then(|data| data.get(name)))
                .filter(|value| usable(value))
        };
        let url = field("url")
            .and_then(Value::as_str)
            // Length before the trim scan: an all-whitespace value
            // past the SABR URL cap must not be scanned whole to
            // learn it is empty. `validate_sabr_url` applies the
            // same cap to what passes.
            .filter(|url| url.len() <= MAX_BRIDGE_URI_BYTES && !url.trim().is_empty())
            .ok_or_else(|| Error::Protocol("UMP host request has no url".into()))?;
        // The body POSTed there carries the PO token; the bridge
        // URL must be an https googlevideo endpoint before any
        // session state is built on it. Judged on the borrowed
        // string, so an oversized URL is never cloned first.
        validate_sabr_url(url)
            .map_err(|_| Error::Protocol("UMP host request url is not a SABR endpoint".into()))?;
        let url = url.to_owned();
        let format = parse_format(request.get("format"), request.get("formatId"))
            .ok_or_else(|| Error::Protocol("UMP host request has no format".into()))?;
        let uri = request
            .get("uri")
            .and_then(Value::as_str)
            .filter(|uri| uri.len() <= MAX_BRIDGE_URI_BYTES)
            .unwrap_or_default();
        Ok(Self {
            url,
            format,
            is_init: request
                .get("isInit")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            // The bridge forwards the head ask as `isLiveHead` with
            // an audio stream kind; a raw `live` kind names the same
            // ask (the app's `live` segment URI).
            is_live_head: request
                .get("isLiveHead")
                .and_then(Value::as_bool)
                .unwrap_or(false)
                || request.get("streamKind").and_then(Value::as_str) == Some("live"),
            // Only the kinds the manifest URIs carry; any other
            // bridge string is dropped, not stored or echoed.
            stream_kind: request
                .get("streamKind")
                .and_then(Value::as_str)
                .filter(|kind| matches!(*kind, "audio" | "video" | "text" | "live"))
                .map(str::to_owned),
            // Timeline numbers outside the shapes the manifest
            // carries are dropped like an unknown stream kind: a
            // negative sequence/start or a resolution no viewport
            // has must not ride into the segment request (where
            // the encode casts would wrap them onto the wire).
            sequence_number: request
                .get("sequenceNumber")
                .and_then(Value::as_i64)
                .and_then(|value| i32::try_from(value).ok())
                .filter(|value| *value >= 0),
            start_time_ms: request
                .get("startTimeMs")
                .and_then(Value::as_i64)
                .filter(|value| (0..=LIVE_HEAD_TIME_MS).contains(value)),
            // A zero/negative duration estimates nothing (the
            // source reads it as absent); the retarget math
            // divides the timeline by it.
            target_duration_ms: request
                .get("targetDurationMs")
                .and_then(Value::as_i64)
                .filter(|value| (1..=LIVE_HEAD_TIME_MS).contains(value)),
            resolution: request
                .get("resolution")
                .and_then(Value::as_i64)
                .and_then(|value| i32::try_from(value).ok())
                .filter(|value| (0..=16_384).contains(value)),
            video_format: request
                .get("videoFormatId")
                .and_then(Value::as_str)
                .and_then(FormatId::parse),
            // The manifest URI carries `&drc` / `&vb` for those audio
            // formats; the bridge forwards the URI unchanged.
            drc_enabled: uri_flag(uri, "drc"),
            enable_voice_boost: uri_flag(uri, "vb"),
            po_token: decode_base64_field(field("poToken"), "poToken")?,
            ustreamer_config: decode_base64_field(field("ustreamerConfig"), "ustreamerConfig")?,
            client_info: parse_client_info(request, field("clientInfo")),
        })
    }

    fn is_audio(&self) -> bool {
        // A live-head ask names the audio format (the bridge
        // forwards it as an audio request naming the video format).
        self.is_live_head || self.stream_kind.as_deref() == Some("audio")
    }

    fn is_text(&self) -> bool {
        // A live-caption ask names the caption format; it is
        // neither side of the audio/video pair.
        !self.is_live_head && self.stream_kind.as_deref() == Some("text")
    }

    fn wanted(&self) -> WantedSegment {
        WantedSegment {
            format_id: self.format.clone(),
            is_initialization: self.is_init,
            // The head ask matches no sequence number: whichever
            // segment the edge places there may ride along, but the
            // head alone answers it.
            sequence_number: if self.is_init || self.is_live_head {
                None
            } else {
                // Hand-built requests get the bridge parse's
                // bound: a negative sequence matches no header
                // (the parser rejects those), so it would burn
                // every attempt on a segment that cannot arrive.
                self.sequence_number.filter(|sequence| *sequence >= 0)
            },
        }
    }
}

/// A bare flag parameter (`&drc`, `?vb=1`) in a segment URI,
/// matched as a whole key: `&drcfoo` or a value mentioning the
/// flag must not enable it.
fn uri_flag(uri: &str, flag: &str) -> bool {
    let Some((_, query)) = uri.split_once('?') else {
        return false;
    };
    query
        .split('#')
        .next()
        .unwrap_or_default()
        .split('&')
        .any(|pair| {
            pair == flag
                || pair
                    .strip_prefix(flag)
                    .is_some_and(|rest| rest.starts_with('='))
        })
}

/// `{ itag, lastModified, xtags }` (lastModified crosses JSON as a
/// string, it exceeds f64 integer precision) or the
/// `itag-lastModified-xtags` string form.
fn parse_format(format: Option<&Value>, format_id: Option<&Value>) -> Option<FormatId> {
    if let Some(format) = format.filter(|value| value.is_object()) {
        let itag = format.get("itag").and_then(Value::as_i64)?;
        let last_modified = match format.get("lastModified") {
            // A u64 names at most 20 digits; a longer run is
            // refused before the parse scans it.
            Some(Value::String(text)) if text.len() <= 20 => text.parse().ok()?,
            Some(Value::String(_)) => return None,
            // A float/negative number is not the unset 0: aliasing
            // it there could match a header that omits the field.
            Some(value) => value.as_u64()?,
            None => 0,
        };
        // An over-long or non-string xtags is refused, not
        // dropped: dropping it would alias this format to the
        // same itag/lastModified without xtags.
        let xtags = match format.get("xtags") {
            None | Some(Value::Null) => None,
            Some(Value::String(text)) if text.is_empty() => None,
            Some(Value::String(text)) if text.len() <= MAX_BRIDGE_STRING_BYTES => {
                Some(text.clone())
            }
            Some(_) => return None,
        };
        return Some(FormatId {
            itag: i32::try_from(itag).ok().filter(|itag| *itag > 0)?,
            last_modified,
            xtags,
        });
    }
    format_id.and_then(Value::as_str).and_then(FormatId::parse)
}

fn parse_client_info(request: &Value, client_info: Option<&Value>) -> Option<ClientInfo> {
    let text = |info: &Value, name: &str| {
        info.get(name)
            .and_then(Value::as_str)
            .filter(|value| !value.is_empty() && value.len() <= MAX_BRIDGE_STRING_BYTES)
            .map(str::to_owned)
    };
    let mut info = ClientInfo::default();
    if let Some(source) = client_info.filter(|value| value.is_object()) {
        info.hl = text(source, "hl");
        info.device_make = text(source, "deviceMake");
        info.device_model = text(source, "deviceModel");
        info.client_version = text(source, "clientVersion");
        info.os_name = text(source, "osName");
        info.os_version = text(source, "osVersion");
        info.client_name = match source.get("clientName") {
            Some(Value::String(name)) => client_name_id(name),
            // Client-name ids are positive; a negative or zero
            // number names no client, like an unknown string.
            Some(value) => value
                .as_i64()
                .and_then(|value| i32::try_from(value).ok())
                .filter(|value| *value > 0),
            None => None,
        };
    }
    // The bridge injects the session client version beside the
    // request; it fills clientInfo.clientVersion when the session
    // data did not carry one.
    if info.client_version.is_none() {
        info.client_version = request
            .get("innertubeClientVersion")
            .and_then(Value::as_str)
            .or_else(|| {
                request
                    .get("headers")
                    .and_then(|headers| headers.get("X-Youtube-Client-Version"))
                    .and_then(Value::as_str)
            })
            .filter(|value| !value.is_empty() && value.len() <= MAX_BRIDGE_STRING_BYTES)
            .map(str::to_owned);
    }
    (info != ClientInfo::default()).then_some(info)
}

/// Innertube client-name ids the harness maps for `ClientInfo`.
fn client_name_id(name: &str) -> Option<i32> {
    Some(match name {
        "WEB" => 1,
        "MWEB" => 2,
        "ANDROID" => 3,
        "IOS" => 5,
        "TVHTML5" => 7,
        "WEB_EMBEDDED_PLAYER" => 56,
        _ => return None,
    })
}

fn decode_base64_field(value: Option<&Value>, name: &str) -> Result<Vec<u8>, Error> {
    match value {
        None => Ok(Vec::new()),
        Some(Value::String(text)) => {
            // Reject by encoded length first so an oversized value
            // is never decoded into a session-sized allocation.
            if text.len() > MAX_SESSION_BASE64_BYTES {
                return Err(Error::Protocol(format!(
                    "UMP host request {name} is too large"
                )));
            }
            decode_base64(text)
                .filter(|bytes| bytes.len() <= MAX_SESSION_BYTES)
                .ok_or_else(|| Error::Protocol(format!("UMP host request {name} is not base64")))
        }
        Some(_) => Err(Error::Protocol(format!(
            "UMP host request {name} is not a base64 string"
        ))),
    }
}

/// `base64ToU8` parity: standard and URL-safe alphabets, padding
/// optional, anything else rejected instead of silently skipped.
/// Session-sized values only: text past the encoded cap is refused
/// before the decode buffers are reserved, so a hostile string is
/// not mirrored into two allocations on its way to rejection.
pub fn decode_base64(text: &str) -> Option<Vec<u8>> {
    if text.len() > MAX_SESSION_BASE64_BYTES {
        return None;
    }
    let mut values = Vec::with_capacity(text.len());
    for (index, byte) in text.bytes().enumerate() {
        if byte == b'=' {
            // Padding ends the value; anything after it that is
            // not more padding is corruption, not a longer token.
            if text[index..].bytes().any(|rest| rest != b'=') {
                return None;
            }
            break;
        }
        values.push(match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            _ => return None,
        });
    }
    // A lone trailing sextet cannot name a byte.
    if values.len() % 4 == 1 {
        return None;
    }
    let mut out = Vec::with_capacity(values.len() * 3 / 4);
    for chunk in values.chunks(4) {
        let mut acc = 0u32;
        for (index, value) in chunk.iter().enumerate() {
            acc |= u32::from(*value) << (18 - 6 * index);
        }
        out.push((acc >> 16) as u8);
        if chunk.len() > 2 {
            out.push((acc >> 8) as u8);
        }
        if chunk.len() > 3 {
            out.push(acc as u8);
        }
    }
    Some(out)
}

/// Append one UMP part: varint type, varint size, payload. The
/// framing every part of a UMP response uses; also how tests and
/// fixtures build response bodies.
pub fn encode_ump_part(out: &mut Vec<u8>, part_type: u64, payload: &[u8]) {
    write_ump_varint(out, part_type);
    write_ump_varint(out, payload.len() as u64);
    out.extend_from_slice(payload);
}

/// What one served bridge request asks the caller to do next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UmpHostSignal {
    /// The answer carried the wanted segment; keep playing.
    Segment,
    /// The answer carried `STREAM_PROTECTION_STATUS` 2
    /// (attestation pending) and no wanted segment: the media is
    /// withheld behind the pending token, as it is after about a
    /// minute of an unattested session in the source. The raw
    /// answer rides along so the bridge emits its
    /// attestation-pending event and mints; the host does not
    /// retry inside this call, because every internal attempt
    /// would re-POST the same pending token the request snapshot
    /// carries, while the caller's retry rebuilds the request
    /// and can carry the freshly minted token (the source swaps
    /// a token minted during a backoff wait into the next POST).
    /// Session state beside the status (redirect, cookie,
    /// contexts, cuepoints) is already applied, so that retry
    /// echoes it. Not an error.
    AttestationPending,
    /// The answer carried a usable `LIVE_METADATA` live head and
    /// no wanted segment was needed to answer the request: a
    /// live-head ask, or a segment ask the server answered with
    /// the head alone (no handshake part a retry could advance).
    /// The decoded head is in [`UmpHostResponse::live_head`] and
    /// the raw answer still rides along for the bridge, which
    /// publishes the head to the live window (when handshake
    /// retries exhaust, only the retained `LIVE_METADATA` part
    /// rides along, not a clone of the whole padded body). Not
    /// an error and not retried inside the host: whether to ask
    /// again for the segment is the caller's pacing decision.
    LiveHead,
    /// The answer carried `RELOAD_PLAYER_RESPONSE`: reload the
    /// player response once, as the source aborts the request and
    /// emits `reload`. The session is already reset, so the
    /// reloaded stream starts at `rn` 0, and the signal stays
    /// latched for the retired URL (repeat requests re-return it
    /// with `attempts` 0 and only the retained reload part as
    /// raw bytes, instead of POSTing again) until the new
    /// stream URL arrives or [`UmpHost::reset_session`] is called.
    ReloadPlayer,
}

/// The raw UMP answer that carried the wanted segment (or a
/// `RELOAD_PLAYER_RESPONSE` / `LIVE_METADATA` head), ready to hand
/// back to the bridge for extraction, plus what the session
/// reported on the way.
#[derive(Debug, Clone, PartialEq)]
pub struct UmpHostResponse {
    pub ump: Vec<u8>,
    /// POSTs made, handshake retries included. Zero when a latched
    /// [`UmpHostSignal::ReloadPlayer`] is re-returned.
    pub attempts: usize,
    /// Last `STREAM_PROTECTION_STATUS` seen (2 = attestation
    /// pending: the caller should mint a fresh token for later
    /// requests), `None` when the server sent none.
    pub stream_protection_status: Option<i32>,
    /// The usable live head the returned answer carried, decoded,
    /// whenever it carried one (segment and reload answers
    /// included, as the source publishes every head it sees); a
    /// head an earlier handshake answer carried rides along when
    /// the returned answer carries none, since its raw bytes are
    /// not returned for the bridge to extract it from.
    pub live_head: Option<SabrLiveHead>,
    pub signal: UmpHostSignal,
}

impl UmpHostResponse {
    pub fn reload_player(&self) -> bool {
        self.signal == UmpHostSignal::ReloadPlayer
    }

    pub fn live_head_only(&self) -> bool {
        self.signal == UmpHostSignal::LiveHead
    }

    pub fn attestation_pending(&self) -> bool {
        self.signal == UmpHostSignal::AttestationPending
    }
}

/// Sessionful UMP host for one SABR stream. Construct it with the
/// audio/video pair the manifest selected; one host serves every
/// segment request of that stream so redirect, cookie, context, and
/// request-number state carries across requests, as
/// `sabrStreamState` does in the source.
#[derive(Clone)]
pub struct UmpHost {
    pub audio_format: Option<FormatId>,
    pub video_format: Option<FormatId>,
    pub caption_format: Option<FormatId>,
    pub bandwidth_estimate: i64,
    pub playback_rate: Option<f32>,
    pub viewport_width: Option<i32>,
    pub viewport_height: Option<i32>,
    pub timeout: Option<Duration>,
    pub max_attempts: usize,
    /// Wait out `NEXT_REQUEST_POLICY` backoff between attempts.
    /// Tests turn this off; production keeps it on.
    pub honor_backoff: bool,
    session: Option<SabrSession>,
    session_source_url: Option<String>,
    /// Retired stream URL whose reload signal is latched, with the
    /// raw answer to re-return; see [`UmpHostSignal::ReloadPlayer`].
    reload_retired_url: Option<String>,
    reload_ump: Vec<u8>,
}

/// Redacted: stream URLs are session material and must not reach a
/// log through `{:?}`.
impl fmt::Debug for UmpHost {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("UmpHost")
            .field("audio_format", &self.audio_format)
            .field("video_format", &self.video_format)
            .field("caption_format", &self.caption_format)
            .field("max_attempts", &self.max_attempts)
            .field("session", &self.session)
            .field("reload_pending", &self.reload_pending())
            .field("reload_ump_bytes", &self.reload_ump.len())
            .finish_non_exhaustive()
    }
}

impl UmpHost {
    pub fn new(audio_format: Option<FormatId>, video_format: Option<FormatId>) -> Self {
        Self {
            audio_format,
            video_format,
            caption_format: None,
            bandwidth_estimate: 0,
            playback_rate: Some(1.0),
            viewport_width: None,
            viewport_height: None,
            // A segment fetch with no deadline hangs the player
            // on a dead googlevideo node; the shell sets the same
            // 30 s explicitly.
            timeout: Some(Duration::from_secs(30)),
            max_attempts: MAX_UMP_ATTEMPTS,
            honor_backoff: true,
            session: None,
            session_source_url: None,
            reload_retired_url: None,
            reload_ump: Vec::new(),
        }
    }

    /// The live session, once a request has started one.
    pub fn session(&self) -> Option<&SabrSession> {
        self.session.as_ref()
    }

    /// A reload signal is latched for a retired stream URL and the
    /// caller has not presented the reloaded stream yet.
    pub fn reload_pending(&self) -> bool {
        self.reload_retired_url.is_some()
    }

    /// Forget the session (new video, player reload); the next
    /// request starts from its own `url` with `rn` back at 0. Also
    /// clears a latched reload signal, for a reloaded player
    /// response that happens to carry the same stream URL.
    pub fn reset_session(&mut self) {
        self.session = None;
        self.session_source_url = None;
        self.reload_retired_url = None;
        self.reload_ump.clear();
    }

    /// The formats one request names to the server: the wanted
    /// format fills its own side (audio, video, or caption for a
    /// live-caption `text` ask), the host's selected formats (or
    /// the audio-only fake video) fill the rest.
    fn pair(
        &self,
        request: &UmpHostRequest,
    ) -> Result<(FormatId, Option<FormatId>, Option<FormatId>), Error> {
        if request.is_audio() {
            let video = request
                .video_format
                .clone()
                .or_else(|| self.video_format.clone());
            Ok((request.format.clone(), video, self.caption_format.clone()))
        } else {
            let audio = self.audio_format.clone().ok_or_else(|| {
                Error::Protocol(
                    "UMP host has no selected audio format to pair with the video request".into(),
                )
            })?;
            if request.is_text() {
                let video = request
                    .video_format
                    .clone()
                    .or_else(|| self.video_format.clone());
                Ok((audio, video, Some(request.format.clone())))
            } else {
                Ok((
                    audio,
                    Some(request.format.clone()),
                    self.caption_format.clone(),
                ))
            }
        }
    }

    /// Build the protobuf segment request for one bridge request,
    /// echoing the session state gathered so far. Advances the
    /// session request number, as each POST consumes one.
    pub fn segment_request(&mut self, request: &UmpHostRequest) -> Result<SegmentRequest, Error> {
        self.segment_request_inner(request, true)
    }

    /// `consume_rn` false builds the next attempt's request only to
    /// compare its body with the one just sent (the handshake
    /// progress check in [`UmpHost::handle`]); no POST follows, so
    /// no request number is spent, as the source increments `rn`
    /// only when it POSTs.
    fn segment_request_inner(
        &mut self,
        request: &UmpHostRequest,
        consume_rn: bool,
    ) -> Result<SegmentRequest, Error> {
        // `from_bridge_json` already validated, but the fields are
        // public: a hand-built request must not start a session on
        // an off-allowlist URL either.
        validate_sabr_url(&request.url)
            .map_err(|_| Error::Protocol("UMP host request url is not a SABR endpoint".into()))?;
        // The same caps `from_bridge_json` applies, for hand-built
        // requests: session bytes and bridge strings are cloned
        // into every attempt, so an oversized one must not ride
        // the whole session.
        if request.po_token.len() > MAX_SESSION_BYTES
            || request.ustreamer_config.len() > MAX_SESSION_BYTES
        {
            return Err(Error::Protocol(
                "UMP host request session bytes are too large".into(),
            ));
        }
        let xtags_too_long = |format: &FormatId| {
            format
                .xtags
                .as_ref()
                .is_some_and(|xtags| xtags.len() > MAX_BRIDGE_STRING_BYTES)
        };
        if xtags_too_long(&request.format)
            || request.video_format.as_ref().is_some_and(xtags_too_long)
            || self.audio_format.as_ref().is_some_and(xtags_too_long)
            || self.video_format.as_ref().is_some_and(xtags_too_long)
            || self.caption_format.as_ref().is_some_and(xtags_too_long)
        {
            return Err(Error::Protocol(
                "UMP host request xtags are too large".into(),
            ));
        }
        if let Some(info) = &request.client_info {
            let too_long = [
                &info.hl,
                &info.device_make,
                &info.device_model,
                &info.client_version,
                &info.os_name,
                &info.os_version,
            ]
            .iter()
            .any(|value| {
                value
                    .as_ref()
                    .is_some_and(|value| value.len() > MAX_BRIDGE_STRING_BYTES)
            });
            if too_long {
                return Err(Error::Protocol(
                    "UMP host request client info is too large".into(),
                ));
            }
        }
        let (audio_format, video_format, caption_format) = self.pair(request)?;
        // Every format this request names must carry a real itag:
        // itag 0 is the unset default, and a negative one names
        // nothing the server can answer (hand-built requests and
        // host formats bypass the bridge parse that checks this).
        // Judged before the session starts or `rn` is consumed.
        if audio_format.itag <= 0
            || video_format.as_ref().is_some_and(|format| format.itag <= 0)
            || caption_format
                .as_ref()
                .is_some_and(|format| format.itag <= 0)
        {
            return Err(Error::Protocol(
                "UMP host request format itag is not positive".into(),
            ));
        }
        if self.session_source_url.as_deref() != Some(request.url.as_str()) {
            // A different stream URL is a different session; redirect
            // targets keep the source URL they were reached from.
            self.session = Some(SabrSession::new(request.url.clone()));
            self.session_source_url = Some(request.url.clone());
        }
        let session = self.session.as_mut().expect("session just ensured");
        let request_number = session.request_number;
        if consume_rn {
            // Saturate, never wrap back to a reused `rn` (or panic in
            // an overflow-checked build on a hand-set session).
            session.request_number = session.request_number.saturating_add(1);
        }
        let (sabr_contexts, unsent_sabr_context_types) = session.request_contexts();

        let mut initialization_format_ids = Vec::new();
        let mut buffered_ranges = Vec::new();
        if !request.is_init {
            initialization_format_ids.push(audio_format.clone());
            if let Some(video) = &video_format {
                initialization_format_ids.push(video.clone());
            }
            if let Some(caption) = &caption_format {
                initialization_format_ids.push(caption.clone());
            }
            // Only the wanted segment is asked for: the other
            // kinds are reported fully buffered (the harness
            // shape; the player-buffer-accurate ranges are the
            // caller's). A caption ask buffers both media kinds.
            let others: Vec<FormatId> = if request.is_text() {
                let mut others = vec![audio_format.clone()];
                if let Some(video) = &video_format {
                    others.push(video.clone());
                }
                others
            } else if request.is_audio() {
                video_format.iter().cloned().collect()
            } else {
                vec![audio_format.clone()]
            };
            for other in others {
                buffered_ranges.push(BufferedRange::full(other));
            }
        }

        Ok(SegmentRequest {
            server_abr_url: session.url.clone(),
            request_number,
            audio_format,
            video_format,
            caption_format: caption_format.clone(),
            initialization_format_ids,
            buffered_ranges,
            // Hand-built requests get the same timeline bounds
            // `from_bridge_json` applies.
            player_time_ms: if request.is_live_head {
                LIVE_HEAD_TIME_MS
            } else {
                request
                    .start_time_ms
                    .unwrap_or_default()
                    .clamp(0, LIVE_HEAD_TIME_MS)
            },
            bandwidth_estimate: self.bandwidth_estimate,
            sticky_resolution: request
                .resolution
                .filter(|value| (0..=16_384).contains(value)),
            // A NaN/infinite/non-positive rate has no wire meaning;
            // drop it instead of sending its bit pattern.
            playback_rate: self
                .playback_rate
                .filter(|rate| rate.is_finite() && *rate > 0.0),
            enabled_track_types_bitfield: if caption_format.is_some() {
                7
            } else if request.is_audio() {
                1
            } else {
                0
            },
            drc_enabled: request.drc_enabled,
            enable_voice_boost: request.enable_voice_boost,
            viewport_width: self
                .viewport_width
                .filter(|value| (0..=16_384).contains(value)),
            viewport_height: self
                .viewport_height
                .filter(|value| (0..=16_384).contains(value))
                .or(request
                    .resolution
                    .filter(|value| (0..=16_384).contains(value))),
            po_token: request.po_token.clone(),
            playback_cookie: session.playback_cookie.clone(),
            client_info: request.client_info.clone(),
            sabr_contexts,
            unsent_sabr_context_types,
            // Ad breaks the session has seen ride every attempt:
            // the retry after a CUEPOINT_LIST handshake is the
            // request SABR releases the withheld segment to.
            ssap_cuepoints: session.cuepoints.clone(),
            ustreamer_config: request.ustreamer_config.clone(),
            timeout: self.timeout,
        })
    }

    /// Serve one bridge `sabrUmpRequest` call: POST the built
    /// request, apply and retry handshake answers, and return the
    /// raw UMP bytes carrying the wanted segment (or a
    /// `RELOAD_PLAYER_RESPONSE` / `LIVE_METADATA` head) for the
    /// bridge to extract.
    pub fn handle(
        &mut self,
        transport: &dyn BytesTransport,
        request_json: &Value,
    ) -> Result<UmpHostResponse, Error> {
        // Mutable: a live answer carrying the wanted segment's
        // neighbor re-targets this request's player time for the
        // next attempt (see `retarget_live_request`).
        let mut request = UmpHostRequest::from_bridge_json(request_json)?;
        match &self.reload_retired_url {
            // Reload already signaled for this retired URL: hand
            // the same signal (and the retained reload part, so
            // the bridge still sees it) back without POSTing the
            // stale session again. One reload per retired stream,
            // no retry loop.
            Some(retired) if *retired == request.url => {
                return Ok(UmpHostResponse {
                    ump: self.reload_ump.clone(),
                    attempts: 0,
                    stream_protection_status: None,
                    live_head: None,
                    signal: UmpHostSignal::ReloadPlayer,
                });
            }
            // A different stream URL is the reloaded player
            // response (or a new video): the latch has done its job.
            Some(_) => {
                self.reload_retired_url = None;
                self.reload_ump.clear();
            }
            None => {}
        }
        let wanted = request.wanted();
        let mut protection_status = None;
        // Latest usable head seen on a handshake answer, with its
        // raw body: if the retries never yield the segment, the
        // head is still forwarded instead of being lost to the
        // exhausted-attempts error.
        let mut last_head: Option<(SabrLiveHead, Vec<u8>)> = None;
        // The wanted live segment lies between these player
        // times (`liveTimeBounds` in the source, per request):
        // each neighbor answer narrows one side.
        let mut live_bounds = (f64::NEG_INFINITY, f64::INFINITY);
        let mut backoff = Duration::ZERO;
        // The harness cap is a ceiling, not just a default: a
        // larger field value must not let handshake answers loop
        // (and re-POST the token) without bound.
        let max_attempts = self.max_attempts.clamp(1, MAX_UMP_ATTEMPTS);
        for attempt in 1..=max_attempts {
            if self.honor_backoff && !backoff.is_zero() {
                std::thread::sleep(backoff);
            }
            backoff = Duration::ZERO;
            let segment = self.segment_request(&request)?;
            // The body just sent, for the handshake progress check
            // below; `rn` rides the URL, so equal bodies mean the
            // next POST would repeat this one byte for byte.
            let sent_body = segment.encode();
            // Allowlist, header allowlist, response cap, and the
            // backup-node switch live in `post_segment`, shared
            // with `fetch_segment`.
            let (response, used_backup) = post_segment_reporting_backup(transport, &segment);
            if used_backup {
                // The assigned node did not answer: pin the
                // session to the backup node the POST just used,
                // as `unreachableHosts` does in the source, so
                // the next attempt and every later segment skip
                // the dead node's timeout instead of paying it
                // per segment. Pinned before the answer is
                // applied, so a redirect the answer carries
                // still wins; `reset_session` or a new stream
                // URL gives the assigned node another chance.
                if let Some(session) = &mut self.session {
                    if let Some(backup) = googlevideo_fallback_url(&session.url) {
                        session.url = backup;
                    }
                }
            }
            let response = response?;
            if !response.ok() {
                return Err(Error::Http {
                    status: response.status,
                });
            }
            // The raw body is what the bridge extracts from, so
            // the parse must not also copy the segment out of it:
            // only its presence is checked below.
            let parsed = parse_ump_response_without_media_data(&response.body, &wanted)?;
            let neighbor = parsed.neighbor_segment;
            if let Some(session) = &mut self.session {
                session.apply(&parsed);
            }
            if parsed.stream_protection_status.is_some() {
                protection_status = parsed.stream_protection_status;
            }
            if parsed.reload_player {
                // Not an error and not retried: swallowing the
                // answer here kept the bridge from ever emitting
                // `sabr:reload-player`, so the shell path could
                // not reload at all. Return it raw (a segment in
                // the same answer still rides along), forget the
                // session the server just retired, and latch the
                // signal for that URL so a caller that has not
                // reloaded yet cannot POST the stale session into
                // a reload loop.
                self.reset_session();
                self.reload_retired_url = Some(request.url.clone());
                self.reload_ump = reload_latch_bytes(&response.body);
                return Ok(UmpHostResponse {
                    ump: response.body,
                    attempts: attempt,
                    stream_protection_status: protection_status,
                    // A head an earlier handshake answer carried
                    // is not in these raw bytes; keep it, as the
                    // source publishes every head it sees.
                    live_head: parsed
                        .live_head
                        .or_else(|| last_head.as_ref().map(|(head, _)| *head)),
                    signal: UmpHostSignal::ReloadPlayer,
                });
            }
            if let Some(head) = parsed.live_head {
                // The head is the whole answer to a live-head ask:
                // it arrives before the media at the live edge,
                // which the source does not wait for, so neither
                // does the host, even when a segment or a handshake
                // part rides along (session state is applied above
                // either way). A segment ask answered with the head
                // alone gets the same signal when no handshake part
                // gives a retry anything new to echo; re-POSTing the
                // identical request would only hammer the edge.
                // Status 3 beside a head is reported in the
                // response, not an error swallowing the head.
                let handshake = parsed.redirect_url.is_some()
                    || parsed.next_request_policy.is_some()
                    || !parsed.context_events.is_empty()
                    || !parsed.cuepoints.is_empty();
                // A neighbor beside the head is retry progress
                // like a handshake part: the re-targeted attempt
                // can land the segment, so the head alone does
                // not answer a segment ask that carried one.
                if request.is_live_head
                    || (parsed.media.is_none() && !handshake && !retargetable(&request, neighbor))
                {
                    return Ok(UmpHostResponse {
                        ump: response.body,
                        attempts: attempt,
                        stream_protection_status: protection_status,
                        live_head: Some(head),
                        signal: UmpHostSignal::LiveHead,
                    });
                }
                // Only a head without the segment can be the
                // exhausted-attempts answer. Retain only the
                // framed LIVE_METADATA part (inside the metadata
                // budget the parser charged), never a clone of
                // the whole body: an unknown part can pad that
                // body to the response cap, and the clone would
                // be replaced on every handshake attempt. The
                // bridge still sees the head part it publishes.
                if parsed.media.is_none() {
                    let mut framed = Vec::new();
                    if let Some(payload) = &parsed.live_metadata {
                        encode_ump_part(&mut framed, part_id::LIVE_METADATA, payload);
                    }
                    last_head = Some((head, framed));
                }
            }
            if parsed.media.is_some() {
                return Ok(UmpHostResponse {
                    ump: response.body,
                    attempts: attempt,
                    stream_protection_status: protection_status,
                    // Same retained-head merge as the reload
                    // return above: the segment answer's raw
                    // bytes do not carry the handshake head.
                    live_head: parsed
                        .live_head
                        .or_else(|| last_head.as_ref().map(|(head, _)| *head)),
                    signal: UmpHostSignal::Segment,
                });
            }
            // A refused token, a recorded SABR error, and an
            // unusable segment (mismatch, incomplete, unplaceable
            // header) are all terminal, not handshakes: the
            // session state beside them is applied above (the
            // redirect/policy a retry would have echoed), a
            // segment or head in the same answer already
            // delivered, and re-POSTing would only repeat them.
            // A head retained from an earlier handshake answer
            // still answers instead of being lost to any of them,
            // with status 3 reported in the response as when it
            // rides beside the head itself; without a head, the
            // refused token outranks the recorded error, which
            // outranks the segment error, as in the source.
            if protection_status == Some(3)
                || parsed.sabr_error.is_some()
                || parsed.segment_error.is_some()
            {
                if let Some((head, ump)) = last_head.take() {
                    return Ok(UmpHostResponse {
                        ump,
                        attempts: attempt,
                        stream_protection_status: protection_status,
                        live_head: Some(head),
                        signal: UmpHostSignal::LiveHead,
                    });
                }
                if protection_status == Some(3) {
                    return Err(Error::InvalidPoToken);
                }
                if let Some(error) = &parsed.sabr_error {
                    return Err(Error::Sabr {
                        kind: error.kind.clone(),
                        code: error.code,
                    });
                }
                if let Some(error) = &parsed.segment_error {
                    return Err(error.clone());
                }
            }
            // Attestation pending without the segment: hand the
            // raw answer back instead of retrying inside this
            // call. The request snapshot's token is the pending
            // one, so internal attempts (and their backoff waits,
            // under the caller's session lock) can only re-POST
            // it; the bridge's own segment-less retry emits the
            // mint cue from these bytes, waits the policy out,
            // and rebuilds the request, which is how a token
            // minted meanwhile reaches the next POST. Judged on
            // this answer's status part, so the returned bytes
            // always carry the status the caller must see. A
            // retained head still answers instead, as above.
            if parsed.stream_protection_status == Some(2) {
                if let Some((head, ump)) = last_head.take() {
                    return Ok(UmpHostResponse {
                        ump,
                        attempts: attempt,
                        stream_protection_status: protection_status,
                        live_head: Some(head),
                        signal: UmpHostSignal::LiveHead,
                    });
                }
                return Ok(UmpHostResponse {
                    ump: response.body,
                    attempts: attempt,
                    stream_protection_status: protection_status,
                    live_head: parsed.live_head,
                    signal: UmpHostSignal::AttestationPending,
                });
            }
            // Handshake answer (redirect, policy, context update, or
            // an empty segment): session state is applied above, so
            // the next attempt echoes it.
            if let Some(policy) = &parsed.next_request_policy {
                backoff = backoff_wait(policy.backoff_time_ms);
            }
            // A neighbor answer re-targets the player time the
            // next attempt asks at, handshake parts or not, as
            // the source re-targets before its retry POST.
            let neighbor_retry = retargetable(&request, neighbor);
            if neighbor_retry {
                retarget_live_request(&mut request, &mut live_bounds, neighbor.expect("checked"));
            }
            // Only a redirect or a next-request policy retries
            // unconditionally in the source (`shouldRetry`); a
            // context, cuepoint, or neighbor answer retries only
            // when echoing it changes the request body, and an
            // answer with none of those is its terminal "empty
            // response". Without this, an empty or unknown-part
            // answer (or the same context update repeated) was
            // re-POSTed byte-identical until the attempts ran out.
            let explicit_retry =
                parsed.redirect_url.is_some() || parsed.next_request_policy.is_some();
            if attempt < max_attempts && !explicit_retry {
                let progress = neighbor_retry
                    || !parsed.context_events.is_empty()
                    || !parsed.cuepoints.is_empty();
                if !progress || self.segment_request_inner(&request, false)?.encode() == sent_body {
                    if let Some((head, ump)) = last_head.take() {
                        return Ok(UmpHostResponse {
                            ump,
                            attempts: attempt,
                            stream_protection_status: protection_status,
                            live_head: Some(head),
                            signal: UmpHostSignal::LiveHead,
                        });
                    }
                    return Err(Error::Protocol(
                        if progress {
                            "SABR handshake did not change the playback request"
                        } else {
                            "SABR empty response: no segment or handshake part"
                        }
                        .into(),
                    ));
                }
            }
        }
        if let Some((head, ump)) = last_head {
            return Ok(UmpHostResponse {
                ump,
                attempts: max_attempts,
                stream_protection_status: protection_status,
                live_head: Some(head),
                signal: UmpHostSignal::LiveHead,
            });
        }
        if request.is_live_head {
            return Err(Error::Protocol(format!(
                "SABR gave no usable LIVE_METADATA live head for itag {} in {} attempts",
                request.format.itag, max_attempts
            )));
        }
        Err(Error::Protocol(format!(
            "SABR gave no complete {} segment for itag {} in {} attempts",
            if request.is_init { "init" } else { "media" },
            request.format.itag,
            max_attempts
        )))
    }
}

/// The framed `RELOAD_PLAYER_RESPONSE` part of an answer, for
/// the latch: the first part that both frames inside
/// [`MAX_RELOAD_LATCH_BYTES`] (judged before the copy and before
/// any decode scan) and decodes as the reload the parser
/// signaled on. A malformed or oversized reload part before it
/// must not be retained instead (the bridge would fail to decode
/// the re-return, or get nothing) while a usable part sits later
/// in the same answer; empty only when no part qualifies (the
/// structured signal still latches). The body already parsed, so
/// the walk only re-reads framing.
fn reload_latch_bytes(body: &[u8]) -> Vec<u8> {
    let mut rest = body;
    while !rest.is_empty() {
        let Some((part_type, used)) = read_ump_varint(rest) else {
            return Vec::new();
        };
        let Some((size, size_used)) = read_ump_varint(&rest[used..]) else {
            return Vec::new();
        };
        let framed = used
            .checked_add(size_used)
            .and_then(|header| usize::try_from(size).ok()?.checked_add(header));
        let Some(framed) = framed.filter(|framed| *framed <= rest.len()) else {
            return Vec::new();
        };
        if part_type == part_id::RELOAD_PLAYER_RESPONSE
            && framed <= MAX_RELOAD_LATCH_BYTES
            && reload_payload_decodes(&rest[used + size_used..framed])
        {
            return rest[..framed].to_vec();
        }
        rest = &rest[framed..];
    }
    Vec::new()
}

/// A neighbor answer can re-target this request: a live media
/// ask naming its sequence number and the manifest's target
/// duration, as the source records a neighbor only then. A
/// hand-built request gets the bridge parse's bounds.
fn retargetable(request: &UmpHostRequest, neighbor: Option<NeighborSegment>) -> bool {
    neighbor.is_some()
        && !request.is_init
        && !request.is_live_head
        && request
            .sequence_number
            .is_some_and(|sequence| sequence >= 0)
        && request
            .target_duration_ms
            .is_some_and(|target| (1..=LIVE_HEAD_TIME_MS).contains(&target))
}

/// `retargetLiveRequest` in the source: live segment times are
/// estimates, which a segment shorter than the target duration
/// shifts by up to a segment. SABR answers a time with the
/// segment containing it, so ask for the wanted segment at a
/// time derived from the neighbor SABR sent instead, between
/// the neighbors seen so far (`bounds` is `(after_ms,
/// before_ms)`, narrowed per answer).
fn retarget_live_request(
    request: &mut UmpHostRequest,
    bounds: &mut (f64, f64),
    neighbor: NeighborSegment,
) {
    let sequence_number = request.sequence_number.expect("retargetable checked");
    let target_duration_ms = request.target_duration_ms.expect("retargetable checked") as f64;
    if neighbor.sequence_number < sequence_number {
        bounds.0 = bounds
            .0
            .max(request.start_time_ms.unwrap_or_default() as f64);
    } else {
        bounds.1 = bounds.1.min(neighbor.start_ms as f64);
    }
    let mut time_ms = neighbor.start_ms as f64
        + (f64::from(sequence_number) - f64::from(neighbor.sequence_number) + 0.5)
            * target_duration_ms;
    if time_ms <= bounds.0 || time_ms >= bounds.1 {
        // Segments around it differ from the target duration.
        let after_ms = if bounds.0.is_finite() {
            bounds.0
        } else {
            bounds.1 - target_duration_ms
        };
        let before_ms = if bounds.1.is_finite() {
            bounds.1
        } else {
            bounds.0 + target_duration_ms
        };
        time_ms = (after_ms + before_ms) / 2.0;
    }
    // The wire player time keeps the bridge parse's range; a
    // midpoint past it names no placeable segment either way.
    request.start_time_ms = Some((time_ms.round() as i64).clamp(0, LIVE_HEAD_TIME_MS));
}

/// Backoff actually waited: the policy value, floored at zero and
/// capped at [`MAX_BACKOFF`].
fn backoff_wait(backoff_time_ms: i32) -> Duration {
    Duration::from_millis(u64::try_from(backoff_time_ms).unwrap_or_default()).min(MAX_BACKOFF)
}

#[cfg(test)]
mod tests {
    #[test]
    fn ump_host_defaults_to_a_segment_timeout() {
        assert_eq!(
            UmpHost::new(None, None).timeout,
            Some(Duration::from_secs(30))
        );
    }

    use super::*;
    use crate::sabr::{part_id, BytesResponse};
    use serde_json::json;
    use std::cell::RefCell;
    use std::collections::VecDeque;

    // Minimal protobuf writers for response fixtures, mirroring the
    // bridge test's umpSegment hand-built parts.
    fn proto_varint(out: &mut Vec<u8>, mut value: u64) {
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

    fn varint_field(out: &mut Vec<u8>, number: u32, value: u64) {
        proto_varint(out, u64::from(number) << 3);
        proto_varint(out, value);
    }

    fn bytes_field(out: &mut Vec<u8>, number: u32, value: &[u8]) {
        proto_varint(out, (u64::from(number) << 3) | 2);
        proto_varint(out, value.len() as u64);
        out.extend_from_slice(value);
    }

    fn format_bytes(itag: i32, last_modified: u64) -> Vec<u8> {
        let mut out = Vec::new();
        varint_field(&mut out, 1, itag as i64 as u64);
        if last_modified != 0 {
            varint_field(&mut out, 2, last_modified);
        }
        out
    }

    fn segment_ump(
        itag: i32,
        last_modified: u64,
        sequence: i32,
        is_init: bool,
        data: &[u8],
    ) -> Vec<u8> {
        let mut header = Vec::new();
        varint_field(&mut header, 1, 1);
        varint_field(&mut header, 8, u64::from(is_init));
        varint_field(&mut header, 9, sequence as i64 as u64);
        varint_field(&mut header, 11, 0);
        varint_field(&mut header, 12, 6_000);
        bytes_field(&mut header, 13, &format_bytes(itag, last_modified));
        varint_field(&mut header, 14, data.len() as u64);
        let mut body = Vec::new();
        encode_ump_part(&mut body, part_id::MEDIA_HEADER, &header);
        let mut media = vec![1];
        media.extend_from_slice(data);
        encode_ump_part(&mut body, part_id::MEDIA, &media);
        encode_ump_part(&mut body, part_id::MEDIA_END, &[1]);
        body
    }

    struct QueueTransport {
        responses: RefCell<VecDeque<BytesResponse>>,
        seen: RefCell<Vec<(String, Vec<u8>)>>,
    }

    impl QueueTransport {
        fn new(bodies: Vec<Vec<u8>>) -> Self {
            Self::with_statuses(bodies.into_iter().map(|body| (200, body)).collect())
        }

        fn with_statuses(responses: Vec<(u16, Vec<u8>)>) -> Self {
            Self {
                responses: RefCell::new(
                    responses
                        .into_iter()
                        .map(|(status, body)| BytesResponse { status, body })
                        .collect(),
                ),
                seen: RefCell::new(Vec::new()),
            }
        }
    }

    impl BytesTransport for QueueTransport {
        fn post_bytes(
            &self,
            url: &str,
            _headers: &[(&str, &str)],
            body: &[u8],
            _timeout: Option<Duration>,
        ) -> Result<BytesResponse, Error> {
            self.seen.borrow_mut().push((url.to_owned(), body.to_vec()));
            self.responses
                .borrow_mut()
                .pop_front()
                .ok_or_else(|| Error::Network("no queued response".into()))
        }
    }

    /// The bridge test's manifest pair and sabrData, with real
    /// base64 for the token/config strings.
    fn bridge_request() -> Value {
        json!({
            "scheme": "sabr0",
            "uri": "sabr0:video?formatId=248-1700000000000-&sq=1&startTimeMs=0&resolution=1080",
            "formatId": "248-1700000000000-",
            "format": { "itag": 248, "lastModified": "1700000000000", "xtags": "" },
            "isInit": false,
            "streamKind": "video",
            "sequenceNumber": 1,
            "startTimeMs": 0,
            "resolution": 1080,
            "videoFormatId": null,
            "url": "https://rr1---sn-abc.googlevideo.com/videoplayback?cpn=mock-cpn",
            "headers": { "X-Youtube-Client-Version": "2.20261223.00.00" },
            "innertubeClientVersion": "2.20261223.00.00",
            "clientInfo": { "hl": "en", "clientName": "WEB" },
            "poToken": "dG9rZW4=",
            "ustreamerConfig": "Y29uZmln",
            "sabrData": {
                "scheme": "sabr0",
                "url": "https://rr1---sn-abc.googlevideo.com/videoplayback?cpn=mock-cpn",
                "poToken": "dG9rZW4=",
                "ustreamerConfig": "Y29uZmln"
            }
        })
    }

    fn host() -> UmpHost {
        let mut host = UmpHost::new(
            Some(FormatId {
                itag: 140,
                last_modified: 1_700_000_000_000,
                xtags: None,
            }),
            Some(FormatId {
                itag: 248,
                last_modified: 1_700_000_000_000,
                xtags: None,
            }),
        );
        host.honor_backoff = false;
        host
    }

    fn contains(haystack: &[u8], needle: &[u8]) -> bool {
        haystack
            .windows(needle.len())
            .any(|window| window == needle)
    }

    #[test]
    fn empty_complete_segment_stops_after_one_attempt() {
        // A header and MEDIA_END around zero media bytes is a
        // terminal answer: one POST, not a handshake loop to the
        // attempt cap re-sending the token.
        let transport =
            QueueTransport::new(vec![segment_ump(248, 1_700_000_000_000, 1, false, b"")]);
        let error = host().handle(&transport, &bridge_request()).unwrap_err();
        assert!(matches!(
            error,
            Error::Protocol(message) if message.contains("empty")
        ));
        assert_eq!(transport.seen.borrow().len(), 1);

        // A hand-built negative sequence names no segment; it is
        // dropped like the bridge parse drops it, not matched
        // against nothing for every attempt.
        let mut request = UmpHostRequest::from_bridge_json(&bridge_request()).unwrap();
        request.sequence_number = Some(-1);
        assert_eq!(request.wanted().sequence_number, None);
    }

    #[test]
    fn dead_assigned_node_pins_the_session_to_the_backup() {
        // `unreachableHosts` in the source: once the assigned node
        // fails to answer and the backup serves the segment, later
        // segment requests go straight to the backup instead of
        // paying the dead node's timeout on every segment.
        let mut request = bridge_request();
        let url = "https://rr1---sn-abc.googlevideo.com/videoplayback?mn=sn-abc,sn-def&fvip=2";
        request["url"] = json!(url);
        request["sabrData"]["url"] = json!(url);
        let segment = || segment_ump(248, 1_700_000_000_000, 1, false, b"media");
        let hosts = |transport: &QueueTransport| {
            transport
                .seen
                .borrow()
                .iter()
                .map(|(seen, _)| seen.split('/').nth(2).unwrap_or_default().to_owned())
                .collect::<Vec<_>>()
        };

        let transport = QueueTransport::with_statuses(vec![
            (502, Vec::new()),
            (200, segment()),
            (200, segment()),
        ]);
        let mut ump_host = host();
        assert_eq!(
            ump_host.handle(&transport, &request).unwrap().signal,
            UmpHostSignal::Segment
        );
        assert_eq!(
            ump_host.handle(&transport, &request).unwrap().signal,
            UmpHostSignal::Segment
        );
        assert_eq!(
            hosts(&transport),
            [
                "rr1---sn-abc.googlevideo.com",
                "rr2---sn-def.googlevideo.com",
                "rr2---sn-def.googlevideo.com"
            ]
        );

        // The pin stands even when the backup attempt itself
        // fails, as the source marks the assigned node before
        // fetching the backup: the retry does not re-POST the
        // dead node first.
        let transport = QueueTransport::with_statuses(vec![
            (502, Vec::new()),
            (502, Vec::new()),
            (200, segment()),
        ]);
        let mut ump_host = host();
        assert!(matches!(
            ump_host.handle(&transport, &request),
            Err(Error::Http { status: 502 })
        ));
        assert_eq!(
            ump_host.handle(&transport, &request).unwrap().signal,
            UmpHostSignal::Segment
        );
        assert_eq!(
            hosts(&transport),
            [
                "rr1---sn-abc.googlevideo.com",
                "rr2---sn-def.googlevideo.com",
                "rr2---sn-def.googlevideo.com"
            ]
        );
    }

    #[test]
    fn answers_without_progress_stop_instead_of_reposting() {
        // The source retries only a redirect/policy, or a context,
        // cuepoint, or neighbor answer that changes the next
        // request body; anything else is its terminal empty
        // response. Re-POSTing the identical body until the
        // attempts ran out only hammered the edge with the token.
        let transport = QueueTransport::new(vec![Vec::new()]);
        let error = host().handle(&transport, &bridge_request()).unwrap_err();
        assert!(matches!(
            error,
            Error::Protocol(message) if message.contains("empty response")
        ));
        assert_eq!(transport.seen.borrow().len(), 1);

        // The first context update changes the echoed body and
        // retries; the same update again changes nothing, so the
        // second answer is terminal instead of a third POST.
        let mut update = Vec::new();
        varint_field(&mut update, 1, 7);
        bytes_field(&mut update, 3, b"ctx");
        varint_field(&mut update, 4, 1);
        let mut context_ump = Vec::new();
        encode_ump_part(&mut context_ump, part_id::SABR_CONTEXT_UPDATE, &update);
        let transport = QueueTransport::new(vec![context_ump.clone(), context_ump]);
        let error = host().handle(&transport, &bridge_request()).unwrap_err();
        assert!(matches!(
            error,
            Error::Protocol(message) if message.contains("did not change")
        ));
        let seen = transport.seen.borrow();
        assert_eq!(seen.len(), 2);
        assert_ne!(seen[0].1, seen[1].1);
        // The progress check spends no request number: the two
        // POSTs carry rn 0 and 1, nothing skipped between them.
        assert!(seen[0].0.ends_with("rn=0"));
        assert!(seen[1].0.ends_with("rn=1"));
    }

    #[test]
    fn live_neighbor_answers_retarget_the_player_time() {
        // Live times are estimates: SABR answers the requested
        // time with the segment containing it. A neighbor answer
        // must move the next attempt's player time (between the
        // bounds neighbors seen so far set), not re-POST the
        // estimate that produced the neighbor until attempts end.
        fn neighbor_ump(sequence: i32, start_ms: u64) -> Vec<u8> {
            let mut header = Vec::new();
            varint_field(&mut header, 1, 1);
            varint_field(&mut header, 8, 0);
            varint_field(&mut header, 9, sequence as i64 as u64);
            varint_field(&mut header, 11, start_ms);
            varint_field(&mut header, 12, 6_000);
            bytes_field(&mut header, 13, &format_bytes(248, 1_700_000_000_000));
            varint_field(&mut header, 14, 2);
            let mut body = Vec::new();
            encode_ump_part(&mut body, part_id::MEDIA_HEADER, &header);
            encode_ump_part(&mut body, part_id::MEDIA, &[1, 9, 9]);
            encode_ump_part(&mut body, part_id::MEDIA_END, &[1]);
            body
        }
        fn player_time_needle(time_ms: u64) -> Vec<u8> {
            // ClientAbrState field 28, the player time on the wire.
            let mut needle = Vec::new();
            proto_varint(&mut needle, 28 << 3);
            proto_varint(&mut needle, time_ms);
            needle
        }

        let mut request = bridge_request();
        request["sequenceNumber"] = json!(10);
        request["startTimeMs"] = json!(60_000);
        request["targetDurationMs"] = json!(6_000);
        assert_eq!(
            UmpHostRequest::from_bridge_json(&request)
                .unwrap()
                .target_duration_ms,
            Some(6_000)
        );
        // A zero duration estimates nothing and reads as absent.
        let mut no_target = request.clone();
        no_target["targetDurationMs"] = json!(0);
        assert_eq!(
            UmpHostRequest::from_bridge_json(&no_target)
                .unwrap()
                .target_duration_ms,
            None
        );

        let transport = QueueTransport::new(vec![
            // Segment 11 at 66 s: wanted 10 lies before it, ask
            // at 66 s - 0.5 * 6 s = 63 s.
            neighbor_ump(11, 66_000),
            // Segment 9 at 48 s contains 63 s, so 10 starts
            // after 63 s and before 66 s: ask at the midpoint.
            neighbor_ump(9, 48_000),
            segment_ump(248, 1_700_000_000_000, 10, false, &[7]),
        ]);
        let response = host().handle(&transport, &request).unwrap();
        assert_eq!(response.signal, UmpHostSignal::Segment);
        assert_eq!(response.attempts, 3);
        let seen = transport.seen.borrow();
        assert!(contains(&seen[0].1, &player_time_needle(60_000)));
        assert!(contains(&seen[1].1, &player_time_needle(63_000)));
        assert!(contains(&seen[2].1, &player_time_needle(64_500)));
    }

    #[test]
    fn cuepoint_handshake_retry_reports_the_ad_break() {
        // SABR withholds the segment that ends an ad break,
        // answering its cuepoint plus a policy; the retry must
        // carry the break as ssapPlaybackInfos or the withheld
        // segment never arrives (the JS transport test's shape).
        let mut cuepoint = Vec::new();
        varint_field(&mut cuepoint, 1, 1);
        varint_field(&mut cuepoint, 2, 3);
        proto_varint(&mut cuepoint, (3 << 3) | 1);
        cuepoint.extend_from_slice(&60.0f64.to_le_bytes());
        proto_varint(&mut cuepoint, (4 << 3) | 1);
        cuepoint.extend_from_slice(&58.0f64.to_le_bytes());
        bytes_field(&mut cuepoint, 6, b"ad-1");
        let mut time_range = Vec::new();
        varint_field(&mut time_range, 1, 7_228_000);
        varint_field(&mut time_range, 3, 1000);
        let mut entry = Vec::new();
        bytes_field(&mut entry, 1, &cuepoint);
        bytes_field(&mut entry, 4, &time_range);
        let mut list = Vec::new();
        bytes_field(&mut list, 1, &entry);
        let mut handshake = Vec::new();
        encode_ump_part(&mut handshake, part_id::CUEPOINT_LIST, &list);
        encode_ump_part(&mut handshake, part_id::NEXT_REQUEST_POLICY, &[]);

        let transport = QueueTransport::new(vec![
            handshake,
            segment_ump(248, 1_700_000_000_000, 1, false, &[1, 2]),
        ]);
        let response = host().handle(&transport, &bridge_request()).unwrap();
        assert_eq!(response.signal, UmpHostSignal::Segment);
        assert_eq!(response.attempts, 2);
        let seen = transport.seen.borrow();
        assert!(!contains(&seen[0].1, b"ad-1"));
        assert!(contains(&seen[1].1, b"ad-1"));
    }

    #[test]
    fn parses_bridge_request_and_decodes_session_bytes() {
        let request = UmpHostRequest::from_bridge_json(&bridge_request()).unwrap();
        assert_eq!(request.format.itag, 248);
        assert_eq!(request.format.last_modified, 1_700_000_000_000);
        assert_eq!(request.po_token, b"token");
        assert_eq!(request.ustreamer_config, b"config");
        let info = request.client_info.unwrap();
        assert_eq!(info.client_name, Some(1));
        assert_eq!(info.client_version.as_deref(), Some("2.20261223.00.00"));
        assert_eq!(info.hl.as_deref(), Some("en"));

        // A non-positive numeric clientName names no client,
        // like an unknown client-name string.
        let mut odd = bridge_request();
        odd["clientInfo"] = json!({ "hl": "en", "clientName": -1 });
        let request = UmpHostRequest::from_bridge_json(&odd).unwrap();
        assert_eq!(request.client_info.unwrap().client_name, None);

        // URL-safe, unpadded base64 decodes; garbage is named, not
        // echoed.
        assert_eq!(decode_base64("-_8"), Some(vec![0xfb, 0xff]));
        assert_eq!(decode_base64("dG9rZW4"), Some(b"token".to_vec()));
        assert_eq!(decode_base64("not base64!"), None);
        assert_eq!(decode_base64("dG9rZW4=garbage"), None);
        // Past the encoded session cap, refused before decoding.
        assert_eq!(
            decode_base64(&"A".repeat(MAX_SESSION_BASE64_BYTES + 4)),
            None
        );

        // A lastModified digit run past u64 width, and a segment
        // URI past its scan budget, are not read whole.
        let mut bad = bridge_request();
        bad["format"]["lastModified"] = json!(format!("{}1", "0".repeat(20)));
        assert!(UmpHostRequest::from_bridge_json(&bad).is_err());
        let mut long_uri = bridge_request();
        long_uri["uri"] = json!(format!(
            "sabr0:audio?{}&drc",
            "x".repeat(MAX_BRIDGE_URI_BYTES)
        ));
        assert!(
            !UmpHostRequest::from_bridge_json(&long_uri)
                .unwrap()
                .drc_enabled
        );

        // Off-allowlist session URLs are refused, value not echoed.
        let mut bad_url = bridge_request();
        bad_url["url"] = json!("https://evil.example/sabr?cpn=secret");
        let error = UmpHostRequest::from_bridge_json(&bad_url).unwrap_err();
        assert!(error.to_string().contains("url"), "{error}");
        assert!(!error.to_string().contains("secret"));
        let mut bad = bridge_request();
        bad["poToken"] = json!("!!secret!!");
        let error = UmpHostRequest::from_bridge_json(&bad).unwrap_err();
        assert!(error.to_string().contains("poToken"));
        assert!(!error.to_string().contains("secret"));
    }

    #[test]
    fn handshake_redirect_retries_and_returns_raw_ump() {
        let mut redirect = Vec::new();
        bytes_field(
            &mut redirect,
            1,
            b"https://rr2---sn-def.googlevideo.com/videoplayback?sabr=2",
        );
        let mut handshake = Vec::new();
        encode_ump_part(&mut handshake, part_id::SABR_REDIRECT, &redirect);
        let media = segment_ump(248, 1_700_000_000_000, 1, false, &[21]);
        let transport = QueueTransport::new(vec![handshake, media.clone()]);

        let mut host = host();
        let response = host.handle(&transport, &bridge_request()).unwrap();
        assert_eq!(response.ump, media);
        assert_eq!(response.attempts, 2);

        let seen = transport.seen.borrow();
        assert_eq!(seen.len(), 2);
        assert!(seen[0].0.ends_with("cpn=mock-cpn&rn=0"), "{}", seen[0].0);
        assert_eq!(
            seen[1].0,
            "https://rr2---sn-def.googlevideo.com/videoplayback?sabr=2&rn=1"
        );
        // Selected audio (16) and video (17), ustreamer config (5),
        // initialization ids (2) and buffered ranges (3) ride the
        // media request; the decoded token/config bytes are inside.
        for tag in [[0x82, 0x01], [0x8a, 0x01]] {
            assert!(contains(&seen[0].1, &tag), "missing field tag {tag:?}");
        }
        assert!(contains(&seen[0].1, b"config"));
        assert!(contains(&seen[0].1, b"token"));
        assert_eq!(host.session().unwrap().request_number, 2);
    }

    #[test]
    fn request_number_saturates_instead_of_wrapping() {
        let request = UmpHostRequest::from_bridge_json(&bridge_request()).unwrap();
        let mut host = host();
        let mut session = SabrSession::new(request.url.clone());
        session.request_number = u64::MAX;
        host.session_source_url = Some(request.url.clone());
        host.session = Some(session);
        let segment = host.segment_request(&request).unwrap();
        assert_eq!(segment.request_number, u64::MAX);
        assert_eq!(host.session().unwrap().request_number, u64::MAX);
    }

    #[test]
    fn empty_top_level_fields_fall_back_to_sabr_data() {
        let mut json = bridge_request();
        json["poToken"] = json!("");
        json["ustreamerConfig"] = json!("");
        json["uri"] = json!("sabr0:audio?formatId=140-1-&drcfoo&x=&vb");
        let request = UmpHostRequest::from_bridge_json(&json).unwrap();
        assert_eq!(request.po_token, b"token");
        assert_eq!(request.ustreamer_config, b"config");
        // `&drcfoo` is not the DRC flag; a bare `&vb` is.
        assert!(!request.drc_enabled);
        assert!(request.enable_voice_boost);
    }

    #[test]
    fn init_request_lists_no_initialization_formats() {
        let mut json = bridge_request();
        json["isInit"] = json!(true);
        json["sequenceNumber"] = Value::Null;
        let request = UmpHostRequest::from_bridge_json(&json).unwrap();
        let segment = host().segment_request(&request).unwrap();
        assert!(segment.initialization_format_ids.is_empty());
        assert!(segment.buffered_ranges.is_empty());
        assert_eq!(segment.enabled_track_types_bitfield, 0);

        let media = UmpHostRequest::from_bridge_json(&bridge_request()).unwrap();
        let segment = host().segment_request(&media).unwrap();
        assert_eq!(segment.initialization_format_ids.len(), 2);
        // The audio side is reported fully buffered on a video ask.
        assert_eq!(segment.buffered_ranges.len(), 1);
        assert_eq!(segment.buffered_ranges[0].format_id.itag, 140);
        assert_eq!(segment.sticky_resolution, Some(1080));
    }

    #[test]
    fn audio_request_pairs_fake_video_and_sets_track_bitfield() {
        let mut json = bridge_request();
        json["streamKind"] = json!("audio");
        json["format"] = json!({ "itag": 140, "lastModified": "1700000000000", "xtags": "" });
        json["formatId"] = json!("140-1700000000000-");
        json["videoFormatId"] = json!("137-1700000000000-");
        json["uri"] = json!("sabr0:audio?formatId=140-1700000000000-&sq=1&startTimeMs=0&drc");
        let request = UmpHostRequest::from_bridge_json(&json).unwrap();
        // No host video selected: the fake video from the URI pairs.
        let mut host = UmpHost::new(None, None);
        let segment = host.segment_request(&request).unwrap();
        assert_eq!(segment.audio_format.itag, 140);
        assert_eq!(segment.video_format.unwrap().itag, 137);
        assert_eq!(segment.enabled_track_types_bitfield, 1);
        assert!(segment.drc_enabled);
        assert_eq!(segment.buffered_ranges[0].format_id.itag, 137);
    }

    #[test]
    fn text_request_names_the_caption_format_not_the_video() {
        // Live captions ride a `text` segment URI (the bridge's
        // live-caption stream, as the plain-web transport reads
        // it): the wanted format is the selected caption, the
        // host's audio/video pair stays selected, and both media
        // kinds are reported fully buffered so only the caption
        // segment is sent.
        let mut json = bridge_request();
        json["streamKind"] = json!("text");
        json["format"] = json!({ "itag": 386, "lastModified": "1700000000000", "xtags": "" });
        json["formatId"] = json!("386-1700000000000-");
        json["uri"] = json!("sabr0:text?formatId=386-1700000000000-&sq=1&startTimeMs=0");
        let request = UmpHostRequest::from_bridge_json(&json).unwrap();
        assert_eq!(request.stream_kind.as_deref(), Some("text"));
        let segment = host().segment_request(&request).unwrap();
        assert_eq!(segment.audio_format.itag, 140);
        assert_eq!(segment.video_format.as_ref().unwrap().itag, 248);
        assert_eq!(segment.caption_format.as_ref().unwrap().itag, 386);
        assert_eq!(segment.enabled_track_types_bitfield, 7);
        let buffered: Vec<i32> = segment
            .buffered_ranges
            .iter()
            .map(|range| range.format_id.itag)
            .collect();
        assert_eq!(buffered, vec![140, 248]);
        let initialized: Vec<i32> = segment
            .initialization_format_ids
            .iter()
            .map(|format| format.itag)
            .collect();
        assert_eq!(initialized, vec![140, 248, 386]);

        // An audio-only stream names its fake video in the caption
        // URI too; it pairs in place of a selected video.
        json["videoFormatId"] = json!("137-1700000000000-");
        let request = UmpHostRequest::from_bridge_json(&json).unwrap();
        let segment = host().segment_request(&request).unwrap();
        assert_eq!(segment.video_format.unwrap().itag, 137);
        assert_eq!(segment.caption_format.unwrap().itag, 386);
    }

    #[test]
    fn reload_player_response_signals_once_and_resets_session() {
        // Parity with SabrSchemePlugin.js: a RELOAD_PLAYER_RESPONSE
        // answer aborts the request and emits `reload`; it is not
        // retried and not a transport error. The raw answer must
        // reach the bridge so it can emit `sabr:reload-player`.
        let mut reload = Vec::new();
        encode_ump_part(&mut reload, part_id::RELOAD_PLAYER_RESPONSE, &[10, 0]);
        let media = segment_ump(248, 1_700_000_000_000, 1, false, &[21]);
        // A segment in the same answer as the reload still rides
        // along raw.
        let mut both = reload.clone();
        both.extend_from_slice(&media);
        let transport = QueueTransport::new(vec![
            reload.clone(),
            media.clone(),
            both.clone(),
            media.clone(),
        ]);
        let mut host = host();
        let response = host.handle(&transport, &bridge_request()).unwrap();
        assert_eq!(response.ump, reload);
        assert_eq!(response.signal, UmpHostSignal::ReloadPlayer);
        assert!(response.reload_player());
        assert_eq!(response.attempts, 1);
        assert!(host.session().is_none());
        assert!(host.reload_pending());
        assert!(!format!("{host:?}").contains("googlevideo.com"));

        // Reload once: a repeat request for the retired URL gets
        // the same structured signal and raw answer back with no
        // second POST, so a caller that has not reloaded yet
        // cannot loop the stale session.
        let response = host.handle(&transport, &bridge_request()).unwrap();
        assert_eq!(response.ump, reload);
        assert_eq!(response.signal, UmpHostSignal::ReloadPlayer);
        assert_eq!(response.attempts, 0);
        assert_eq!(transport.seen.borrow().len(), 1);

        // The reloaded player response presents a new stream URL:
        // the latch clears and the fresh session starts at rn 0.
        let mut reloaded = bridge_request();
        reloaded["url"] =
            json!("https://rr1---sn-abc.googlevideo.com/videoplayback?cpn=reloaded-cpn");
        let response = host.handle(&transport, &reloaded).unwrap();
        assert_eq!(response.ump, media);
        assert_eq!(response.signal, UmpHostSignal::Segment);
        assert!(!response.reload_player());
        assert!(!host.reload_pending());
        assert!(
            transport.seen.borrow()[1]
                .0
                .ends_with("cpn=reloaded-cpn&rn=0"),
            "{}",
            transport.seen.borrow()[1].0
        );

        // Reload plus segment in one answer signals reload all the
        // same, and latches for that URL too.
        let response = host.handle(&transport, &reloaded).unwrap();
        assert_eq!(response.ump, both);
        assert_eq!(response.signal, UmpHostSignal::ReloadPlayer);
        assert!(host.session().is_none());
        assert!(host.reload_pending());
        let response = host.handle(&transport, &reloaded).unwrap();
        assert_eq!(response.attempts, 0);
        assert_eq!(transport.seen.borrow().len(), 3);

        // A reload that lands on the same URL clears through
        // reset_session instead, and serving resumes at rn 0.
        host.reset_session();
        assert!(!host.reload_pending());
        let response = host.handle(&transport, &reloaded).unwrap();
        assert_eq!(response.signal, UmpHostSignal::Segment);
        assert!(
            transport.seen.borrow()[3]
                .0
                .ends_with("cpn=reloaded-cpn&rn=0"),
            "{}",
            transport.seen.borrow()[3].0
        );
    }

    #[test]
    fn reload_latch_retains_only_the_capped_reload_part() {
        // The first return carries the whole answer, segment
        // included; the latch must not pin that body (up to the
        // response cap) until the caller reloads, cloned on
        // every repeat. Only the reload part is retained.
        let mut reload = Vec::new();
        encode_ump_part(&mut reload, part_id::RELOAD_PLAYER_RESPONSE, &[10, 0]);
        let mut both = reload.clone();
        both.extend(segment_ump(
            248,
            1_700_000_000_000,
            1,
            false,
            &vec![7; MAX_RELOAD_LATCH_BYTES],
        ));
        // A reload part framing past the latch cap is dropped
        // whole; the structured signal still latches.
        let mut oversized_payload = Vec::new();
        bytes_field(&mut oversized_payload, 2, &vec![0; MAX_RELOAD_LATCH_BYTES]);
        let mut oversized = Vec::new();
        encode_ump_part(
            &mut oversized,
            part_id::RELOAD_PLAYER_RESPONSE,
            &oversized_payload,
        );
        // A malformed reload part and an oversized one before a
        // usable part: the latch retains the usable part, not
        // the malformed first part the parser skipped whole nor
        // nothing for the oversized one it dropped.
        let mut mixed = Vec::new();
        encode_ump_part(&mut mixed, part_id::RELOAD_PLAYER_RESPONSE, &[8, 1]);
        mixed.extend_from_slice(&oversized);
        mixed.extend_from_slice(&reload);
        let transport = QueueTransport::new(vec![both.clone(), oversized.clone(), mixed.clone()]);
        let mut host = host();

        let response = host.handle(&transport, &bridge_request()).unwrap();
        assert_eq!(response.ump, both);
        assert_eq!(response.signal, UmpHostSignal::ReloadPlayer);
        let response = host.handle(&transport, &bridge_request()).unwrap();
        assert_eq!(response.ump, reload);
        assert_eq!(response.attempts, 0);

        host.reset_session();
        let response = host.handle(&transport, &bridge_request()).unwrap();
        assert_eq!(response.ump, oversized);
        assert_eq!(response.signal, UmpHostSignal::ReloadPlayer);
        let response = host.handle(&transport, &bridge_request()).unwrap();
        assert!(response.ump.is_empty());
        assert_eq!(response.signal, UmpHostSignal::ReloadPlayer);
        assert_eq!(response.attempts, 0);

        host.reset_session();
        let response = host.handle(&transport, &bridge_request()).unwrap();
        assert_eq!(response.ump, mixed);
        assert_eq!(response.signal, UmpHostSignal::ReloadPlayer);
        let response = host.handle(&transport, &bridge_request()).unwrap();
        assert_eq!(response.ump, reload);
        assert_eq!(response.signal, UmpHostSignal::ReloadPlayer);
        assert_eq!(response.attempts, 0);
        assert_eq!(transport.seen.borrow().len(), 3);
    }

    #[test]
    fn sabr_error_is_terminal_after_session_state_applies() {
        // Redirect plus error: the error is reported after one
        // POST, not retried as a handshake, and the redirect the
        // answer carried is the session URL the next request
        // uses, as the source mutates its stream state on part.
        let mut error = Vec::new();
        bytes_field(&mut error, 1, b"INVALID_ARGUMENT");
        varint_field(&mut error, 2, 7);
        let mut redirect = Vec::new();
        bytes_field(
            &mut redirect,
            1,
            b"https://rr2---sn-def.googlevideo.com/videoplayback?cpn=redirected",
        );
        let mut body = Vec::new();
        encode_ump_part(&mut body, part_id::SABR_REDIRECT, &redirect);
        encode_ump_part(&mut body, part_id::SABR_ERROR, &error);
        let segment = segment_ump(248, 1_700_000_000_000, 1, false, &[21]);
        let transport = QueueTransport::new(vec![body, segment]);
        let mut ump_host = host();
        assert_eq!(
            ump_host.handle(&transport, &bridge_request()),
            Err(Error::Sabr {
                kind: "INVALID_ARGUMENT".to_owned(),
                code: 7
            })
        );
        assert_eq!(transport.seen.borrow().len(), 1);
        assert_eq!(
            ump_host.session().unwrap().url,
            "https://rr2---sn-def.googlevideo.com/videoplayback?cpn=redirected"
        );
        let response = ump_host.handle(&transport, &bridge_request()).unwrap();
        assert_eq!(response.signal, UmpHostSignal::Segment);
        assert!(
            transport.seen.borrow()[1]
                .0
                .starts_with("https://rr2---sn-def.googlevideo.com/"),
            "{}",
            transport.seen.borrow()[1].0
        );

        // A segment in the same answer as the error delivers.
        let mut body = Vec::new();
        encode_ump_part(&mut body, part_id::SABR_ERROR, &error);
        body.extend(segment_ump(248, 1_700_000_000_000, 1, false, &[21]));
        let transport = QueueTransport::new(vec![body]);
        let mut fresh_host = host();
        let response = fresh_host.handle(&transport, &bridge_request()).unwrap();
        assert_eq!(response.signal, UmpHostSignal::Segment);
        assert_eq!(response.attempts, 1);
    }

    #[test]
    fn unusable_segment_is_terminal_after_session_state_applies() {
        // The wanted header declares 5 bytes; only 3 arrive.
        let segment = |complete: bool| {
            let mut header = Vec::new();
            varint_field(&mut header, 1, 1);
            varint_field(&mut header, 9, 1);
            bytes_field(&mut header, 13, &format_bytes(248, 1_700_000_000_000));
            varint_field(&mut header, 14, 5);
            let mut body = Vec::new();
            encode_ump_part(&mut body, part_id::MEDIA_HEADER, &header);
            encode_ump_part(&mut body, part_id::MEDIA, &[1, b'a', b'u', b'd']);
            if complete {
                encode_ump_part(&mut body, part_id::MEDIA_END, &[1]);
            }
            body
        };

        // Mismatch plus a policy cookie: terminal after one POST
        // (the policy is not a handshake retry past a bad
        // segment), and the cookie is applied for the next
        // request, as the source mutates its stream state on
        // part instead of discarding the whole answer.
        let mut policy = Vec::new();
        bytes_field(&mut policy, 7, b"cookie-bytes");
        let mut body = Vec::new();
        encode_ump_part(&mut body, part_id::NEXT_REQUEST_POLICY, &policy);
        body.extend(segment(true));
        let transport = QueueTransport::new(vec![body]);
        let mut ump_host = host();
        assert!(matches!(
            ump_host.handle(&transport, &bridge_request()),
            Err(Error::Protocol(message)) if message.contains("expected 5, received 3")
        ));
        assert_eq!(transport.seen.borrow().len(), 1);
        assert_eq!(
            ump_host.session().unwrap().playback_cookie.as_deref(),
            Some(&b"cookie-bytes"[..])
        );

        // Partial media beside a reload: the reload signal
        // outranks the incomplete segment and latches.
        let mut params = Vec::new();
        bytes_field(&mut params, 1, b"token");
        let mut reload = Vec::new();
        bytes_field(&mut reload, 1, &params);
        let mut body = segment(false);
        encode_ump_part(&mut body, part_id::RELOAD_PLAYER_RESPONSE, &reload);
        let transport = QueueTransport::new(vec![body]);
        let mut ump_host = host();
        let response = ump_host.handle(&transport, &bridge_request()).unwrap();
        assert_eq!(response.signal, UmpHostSignal::ReloadPlayer);
        assert_eq!(response.attempts, 1);
        assert!(ump_host.reload_pending());

        // Partial media beside a refused token: the token error
        // outranks the incomplete segment.
        let mut protection = Vec::new();
        varint_field(&mut protection, 1, 3);
        let mut body = Vec::new();
        encode_ump_part(&mut body, part_id::STREAM_PROTECTION_STATUS, &protection);
        body.extend(segment(false));
        let transport = QueueTransport::new(vec![body]);
        assert_eq!(
            host().handle(&transport, &bridge_request()),
            Err(Error::InvalidPoToken)
        );
        assert_eq!(transport.seen.borrow().len(), 1);
    }

    /// One `LIVE_METADATA` part alone, the bridge test's
    /// liveMetadata(100, 594000) fixture: no media segment.
    fn live_head_ump() -> Vec<u8> {
        let mut payload = Vec::new();
        varint_field(&mut payload, 3, 100);
        varint_field(&mut payload, 4, 594_000);
        varint_field(&mut payload, 12, 534_000);
        varint_field(&mut payload, 13, 1_000);
        varint_field(&mut payload, 14, 582_000);
        varint_field(&mut payload, 15, 1_000);
        let mut body = Vec::new();
        encode_ump_part(&mut body, part_id::LIVE_METADATA, &payload);
        body
    }

    #[test]
    fn live_head_without_media_is_a_structured_signal() {
        // The bridge's head ask: isLiveHead, audio kind naming the
        // video format, no sequence, player time at the live edge.
        let mut head_request = bridge_request();
        head_request["isLiveHead"] = json!(true);
        head_request["streamKind"] = json!("audio");
        head_request["format"] =
            json!({ "itag": 140, "lastModified": "1700000000000", "xtags": "" });
        head_request["formatId"] = json!("140-1700000000000-");
        head_request["videoFormatId"] = json!("248-1700000000000-");
        head_request["sequenceNumber"] = Value::Null;
        head_request["startTimeMs"] = json!(9_007_199_254_740_991_i64);
        let parsed_request = UmpHostRequest::from_bridge_json(&head_request).unwrap();
        assert!(parsed_request.is_live_head);
        assert_eq!(
            host()
                .segment_request(&parsed_request)
                .unwrap()
                .player_time_ms,
            LIVE_HEAD_TIME_MS
        );

        // Handshake first, then LIVE_METADATA alone: the head
        // answers the request on the second POST. No media segment
        // at the live edge has to ride along, and the host does not
        // burn the remaining attempts waiting for one.
        let mut redirect = Vec::new();
        bytes_field(
            &mut redirect,
            1,
            b"https://rr2---sn-def.googlevideo.com/videoplayback?sabr=2",
        );
        let mut handshake = Vec::new();
        encode_ump_part(&mut handshake, part_id::SABR_REDIRECT, &redirect);
        let head = live_head_ump();
        let transport = QueueTransport::new(vec![handshake, head.clone()]);
        let response = host().handle(&transport, &head_request).unwrap();
        assert_eq!(response.signal, UmpHostSignal::LiveHead);
        assert!(response.live_head_only());
        assert_eq!(response.attempts, 2);
        assert_eq!(response.ump, head);
        assert_eq!(
            response.live_head,
            Some(SabrLiveHead {
                sequence_number: 100,
                time_ms: 594_000,
                min_seekable_time_ms: 534_000.0,
                max_seekable_time_ms: 582_000.0,
            })
        );
        assert_eq!(transport.seen.borrow().len(), 2);

        // A segment ask answered with the head alone (no handshake
        // part to advance) forwards the same signal at once
        // instead of re-POSTing the identical request to the cap.
        let transport = QueueTransport::new(vec![head.clone()]);
        let response = host().handle(&transport, &bridge_request()).unwrap();
        assert_eq!(response.signal, UmpHostSignal::LiveHead);
        assert_eq!(response.attempts, 1);
        assert_eq!(response.live_head.unwrap().sequence_number, 100);

        // Head plus the wanted segment is still a segment answer,
        // with the head decoded alongside for the live window.
        let mut both = head.clone();
        both.extend(segment_ump(248, 1_700_000_000_000, 1, false, &[21]));
        let transport = QueueTransport::new(vec![both]);
        let response = host().handle(&transport, &bridge_request()).unwrap();
        assert_eq!(response.signal, UmpHostSignal::Segment);
        assert_eq!(response.live_head.unwrap().sequence_number, 100);

        // Head plus a handshake part on every attempt: the
        // retries exhaust and the head is forwarded, but only
        // its framed LIVE_METADATA part is retained, not a clone
        // of the whole (potentially padded) answer body.
        let mut handshake_head = Vec::new();
        encode_ump_part(&mut handshake_head, part_id::SABR_REDIRECT, &redirect);
        handshake_head.extend_from_slice(&head);
        let transport = QueueTransport::new(vec![handshake_head.clone(), handshake_head.clone()]);
        let mut limited = host();
        limited.max_attempts = 2;
        let response = limited.handle(&transport, &bridge_request()).unwrap();
        assert_eq!(response.signal, UmpHostSignal::LiveHead);
        assert_eq!(response.attempts, 2);
        assert_eq!(response.ump, head);
        assert_eq!(response.live_head.unwrap().sequence_number, 100);

        // A head riding a handshake answer is not lost when the
        // retry delivers the segment without one: the returned
        // raw bytes are the segment answer alone, so the decoded
        // head must ride the response, as the source publishes
        // every head it sees on the way.
        let segment = segment_ump(248, 1_700_000_000_000, 1, false, &[21]);
        let transport = QueueTransport::new(vec![handshake_head, segment.clone()]);
        let response = host().handle(&transport, &bridge_request()).unwrap();
        assert_eq!(response.signal, UmpHostSignal::Segment);
        assert_eq!(response.attempts, 2);
        assert_eq!(response.ump, segment);
        assert_eq!(response.live_head.unwrap().sequence_number, 100);
    }

    #[test]
    fn refused_token_and_exhausted_attempts_are_honest_errors() {
        let mut protection = Vec::new();
        varint_field(&mut protection, 1, 3);
        let mut body = Vec::new();
        encode_ump_part(&mut body, part_id::STREAM_PROTECTION_STATUS, &protection);
        let transport = QueueTransport::new(vec![body.clone()]);
        assert_eq!(
            host().handle(&transport, &bridge_request()),
            Err(Error::InvalidPoToken)
        );

        // A head retained from an earlier handshake answer is
        // not swallowed by a refused token on a later attempt:
        // it answers with status 3 reported, as when the status
        // rides beside the head in one answer.
        let mut redirect = Vec::new();
        bytes_field(
            &mut redirect,
            1,
            b"https://rr2---sn-def.googlevideo.com/videoplayback?sabr=2",
        );
        let mut handshake_head = Vec::new();
        encode_ump_part(&mut handshake_head, part_id::SABR_REDIRECT, &redirect);
        handshake_head.extend_from_slice(&live_head_ump());
        let transport = QueueTransport::new(vec![handshake_head, body]);
        let response = host().handle(&transport, &bridge_request()).unwrap();
        assert_eq!(response.signal, UmpHostSignal::LiveHead);
        assert_eq!(response.attempts, 2);
        assert_eq!(response.stream_protection_status, Some(3));
        assert_eq!(response.ump, live_head_ump());
        assert_eq!(response.live_head.unwrap().sequence_number, 100);

        // Endless handshake answers stop at the attempt cap.
        let mut redirect = Vec::new();
        bytes_field(
            &mut redirect,
            1,
            b"https://rr2---sn-def.googlevideo.com/videoplayback?sabr=2",
        );
        let mut handshake = Vec::new();
        encode_ump_part(&mut handshake, part_id::SABR_REDIRECT, &redirect);
        let transport = QueueTransport::new(vec![handshake; 3]);
        let mut host = host();
        host.max_attempts = 3;
        let error = host.handle(&transport, &bridge_request()).unwrap_err();
        assert!(error.to_string().contains("3 attempts"), "{error}");
        assert_eq!(transport.seen.borrow().len(), 3);
    }

    #[test]
    fn attestation_pending_without_media_returns_for_a_fresh_token() {
        // The withheld shape after about a minute unattested:
        // status 2 plus a backoff policy, no segment. The host
        // must not burn its attempts (and backoff waits)
        // re-POSTing the pending token from the request
        // snapshot; it returns the raw answer at once so the
        // bridge emits the mint cue and its retry can carry a
        // freshly minted token. The cookie beside the status is
        // applied before returning, so that retry echoes it.
        let mut protection = Vec::new();
        varint_field(&mut protection, 1, 2);
        let mut policy = Vec::new();
        varint_field(&mut policy, 4, 5_000);
        bytes_field(&mut policy, 7, b"cookie-2");
        let mut withheld = Vec::new();
        encode_ump_part(
            &mut withheld,
            part_id::STREAM_PROTECTION_STATUS,
            &protection,
        );
        encode_ump_part(&mut withheld, part_id::NEXT_REQUEST_POLICY, &policy);
        let media = segment_ump(248, 1_700_000_000_000, 1, false, &[21]);
        let transport = QueueTransport::new(vec![withheld.clone(), media.clone()]);
        let mut ump_host = host();
        let response = ump_host.handle(&transport, &bridge_request()).unwrap();
        assert_eq!(response.signal, UmpHostSignal::AttestationPending);
        assert!(response.attestation_pending());
        assert_eq!(response.attempts, 1);
        assert_eq!(response.stream_protection_status, Some(2));
        assert_eq!(response.ump, withheld);
        assert_eq!(transport.seen.borrow().len(), 1);
        assert_eq!(
            ump_host.session().unwrap().playback_cookie.as_deref(),
            Some(b"cookie-2".as_slice())
        );

        // The caller's retry, now carrying the minted token,
        // reaches the segment in one POST echoing that cookie.
        let mut fresh = bridge_request();
        fresh["poToken"] = json!("ZnJlc2g=");
        let response = ump_host.handle(&transport, &fresh).unwrap();
        assert_eq!(response.signal, UmpHostSignal::Segment);
        assert_eq!(response.attempts, 1);
        assert_eq!(response.ump, media);
        let seen = transport.seen.borrow();
        assert_eq!(seen.len(), 2);
        assert!(contains(&seen[1].1, b"cookie-2"));
        assert!(contains(&seen[1].1, b"fresh"));
        drop(seen);

        // Status 2 beside the segment still delivers the
        // segment, with the status reported for the mint cue.
        let mut both = Vec::new();
        encode_ump_part(&mut both, part_id::STREAM_PROTECTION_STATUS, &protection);
        both.extend_from_slice(&media);
        let transport = QueueTransport::new(vec![both]);
        let response = host().handle(&transport, &bridge_request()).unwrap();
        assert_eq!(response.signal, UmpHostSignal::Segment);
        assert_eq!(response.stream_protection_status, Some(2));
    }

    #[test]
    fn oversized_session_bytes_and_attempts_are_capped() {
        // A token past the session-byte cap is refused by field
        // name, without echoing any of its value.
        let mut bad = bridge_request();
        bad["poToken"] = json!("QQ".repeat(MAX_SESSION_BYTES));
        let error = UmpHostRequest::from_bridge_json(&bad).unwrap_err();
        assert!(error.to_string().contains("poToken"), "{error}");
        assert!(error.to_string().contains("too large"), "{error}");

        // An unknown stream kind is dropped, not stored.
        let mut odd = bridge_request();
        odd["streamKind"] = json!("secret-kind");
        let request = UmpHostRequest::from_bridge_json(&odd).unwrap();
        assert_eq!(request.stream_kind, None);
        assert!(!format!("{request:?}").contains("mock-cpn"));
        assert!(!format!("{request:?}").contains("googlevideo.com"));

        // Out-of-shape timeline numbers are dropped, not wrapped
        // onto the wire by the request encode casts.
        let mut odd = bridge_request();
        odd["sequenceNumber"] = json!(-1);
        odd["startTimeMs"] = json!(-5000);
        odd["resolution"] = json!(1_000_000);
        let request = UmpHostRequest::from_bridge_json(&odd).unwrap();
        assert_eq!(request.sequence_number, None);
        assert_eq!(request.start_time_ms, None);
        assert_eq!(request.resolution, None);
        let segment = host().segment_request(&request).unwrap();
        assert_eq!(segment.player_time_ms, 0);
        assert_eq!(segment.sticky_resolution, None);

        // A numeric lastModified that is not a u64 is refused, not
        // aliased to the unset 0 a live header omits.
        for last_modified in [json!(-1), json!(1.5)] {
            let mut odd = bridge_request();
            odd["format"]["lastModified"] = last_modified;
            assert!(UmpHostRequest::from_bridge_json(&odd).is_err());
        }

        // An over-long or non-string xtags is refused, not
        // dropped: dropping it aliased the format to the same
        // itag/lastModified without xtags, a different format
        // the header match would then accept. A non-positive
        // itag names no format either.
        for xtags in [json!("x".repeat(MAX_BRIDGE_STRING_BYTES + 1)), json!(42)] {
            let mut odd = bridge_request();
            odd["format"]["xtags"] = xtags;
            assert!(UmpHostRequest::from_bridge_json(&odd).is_err());
        }
        for itag in [json!(0), json!(-248)] {
            let mut odd = bridge_request();
            odd["format"]["itag"] = itag;
            assert!(UmpHostRequest::from_bridge_json(&odd).is_err());
        }

        // A hand-built request with an off-allowlist URL cannot
        // start a session through segment_request either.
        let mut forged = UmpHostRequest::from_bridge_json(&bridge_request()).unwrap();
        forged.url = "https://evil.example/videoplayback?cpn=secret".to_owned();
        let error = host().segment_request(&forged).unwrap_err();
        assert!(!error.to_string().contains("secret"), "{error}");

        // max_attempts above the harness cap is clamped to it.
        let mut redirect = Vec::new();
        bytes_field(
            &mut redirect,
            1,
            b"https://rr2---sn-def.googlevideo.com/videoplayback?sabr=2",
        );
        let mut handshake = Vec::new();
        encode_ump_part(&mut handshake, part_id::SABR_REDIRECT, &redirect);
        let transport = QueueTransport::new(vec![handshake; MAX_UMP_ATTEMPTS]);
        let mut host = host();
        host.max_attempts = 100;
        let error = host.handle(&transport, &bridge_request()).unwrap_err();
        assert!(
            error
                .to_string()
                .contains(&format!("{MAX_UMP_ATTEMPTS} attempts")),
            "{error}"
        );
        assert_eq!(transport.seen.borrow().len(), MAX_UMP_ATTEMPTS);
    }

    #[test]
    fn missing_audio_pair_and_backoff_cap() {
        let request = UmpHostRequest::from_bridge_json(&bridge_request()).unwrap();
        let mut host = UmpHost::new(None, None);
        let error = host.segment_request(&request).unwrap_err();
        assert!(error.to_string().contains("audio"), "{error}");

        assert_eq!(backoff_wait(-5), Duration::ZERO);
        assert_eq!(backoff_wait(250), Duration::from_millis(250));
        assert_eq!(backoff_wait(60_000), MAX_BACKOFF);
    }

    #[test]
    fn hand_built_request_gets_the_bridge_caps() {
        // Public fields bypass `from_bridge_json`; segment_request
        // applies the same session-byte and string caps, and drops
        // a non-finite playback rate / out-of-range viewport.
        let mut request = UmpHostRequest::from_bridge_json(&bridge_request()).unwrap();
        request.po_token = vec![0; MAX_SESSION_BYTES + 1];
        let error = host().segment_request(&request).unwrap_err();
        assert!(error.to_string().contains("too large"), "{error}");

        let mut request = UmpHostRequest::from_bridge_json(&bridge_request()).unwrap();
        request.format.xtags = Some("x".repeat(MAX_BRIDGE_STRING_BYTES + 1));
        assert!(host().segment_request(&request).is_err());

        // A hand-built format with a non-positive itag names
        // nothing, whether it is the wanted format or the
        // host's caption format.
        let mut request = UmpHostRequest::from_bridge_json(&bridge_request()).unwrap();
        request.format.itag = 0;
        assert!(host().segment_request(&request).is_err());
        let request = UmpHostRequest::from_bridge_json(&bridge_request()).unwrap();
        let mut caption_host = host();
        caption_host.caption_format = Some(FormatId::new(-1));
        assert!(caption_host.segment_request(&request).is_err());

        let request = UmpHostRequest::from_bridge_json(&bridge_request()).unwrap();
        let mut host = host();
        host.playback_rate = Some(f32::NAN);
        host.viewport_width = Some(-1);
        host.viewport_height = Some(99_999);
        let segment = host.segment_request(&request).unwrap();
        assert_eq!(segment.playback_rate, None);
        assert_eq!(segment.viewport_width, None);
        // Falls back to the request resolution, as before.
        assert_eq!(segment.viewport_height, Some(1080));
    }
}

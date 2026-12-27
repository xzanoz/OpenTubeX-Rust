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
//!   `NEXT_REQUEST_POLICY`, `SABR_CONTEXT_UPDATE`s and
//!   `SABR_CONTEXT_SENDING_POLICY` start/stop/discard lists applied
//!   in part order, a `SABR_REDIRECT` URL, and `CUEPOINT_LIST` ad
//!   breaks the session keeps (last 8 by identifier) and reports
//!   as `ssapPlaybackInfos` on every later request, without which
//!   SABR withholds the segment that ends a break). Headers are `content-type: application/x-protobuf`,
//!   `accept-encoding: identity`, `accept: application/vnd.yt-ump`.
//!   Those three are the whole header allowlist ([`SABR_HEADERS`]),
//!   the POST target must pass [`validate_sabr_url`] (https
//!   `*.googlevideo.com`), and an unanswered/502 node switches once
//!   to the backup node (`googleVideoFallback.js`
//!   `fetchGoogleVideo`/`getGoogleVideoFallbackUrl`); the UMP host
//!   then pins its session to that backup, as `unreachableHosts`
//!   does there, instead of retrying the dead node per segment.
//! - `src/renderer/helpers/player/sabrProtocol.js`: the 128 MiB
//!   response budget, the UMP varint that prefixes `MEDIA`/`MEDIA_END`
//!   payloads, and the `itag-lastModified-xtags` format-id string
//!   (`formatIds.js` `getSabrFormatId`).
//! - `src/renderer/helpers/player/SabrManifestParser.js`: a format's
//!   stream identity is that format-id string, its segment URIs are
//!   `{scheme}:{audio|video}?formatId=...` plus `&init` for the
//!   initialization segment, and mime type/codecs/bandwidth come from
//!   the adaptive format's `mimeType` and `bitrate`. Segment
//!   references are the measured `format.segments` when an index
//!   supplied them ([`InitIndex::apply_to`]), else references tiled
//!   every `segmentDurationSec` (the format's `targetDurationSec`),
//!   the two shapes the player bridge accepts; a format with
//!   neither gets no invented references.
//! - `src/renderer/helpers/player/streamByteRanges.js`
//!   (`parseMp4ByteRanges`) and `Mp4SegmentIndexParser.js`
//!   (`parseMp4SegmentIndex`, adapted from Shaka): in a raw MP4
//!   initialization response the init range is `0..=end of moov`,
//!   the index range is the following `sidx` box, and each `sidx`
//!   reference is one media segment whose byte range starts after
//!   the `sidx` box plus `first_offset` and whose presentation time
//!   accumulates `subsegment_duration / timescale` from
//!   `earliest_presentation_time`. `SabrManifestParser.js`
//!   (`createVodMediaSegmentIndex`) slices exactly those two ranges
//!   out of the init response and hands the slices plus the
//!   references to the player; [`parse_init_index`] builds that
//!   same structure ([`InitIndex`]) without the player objects.
//!   WebM formats take the other branch of that function
//!   (`parseWebmSegmentIndex`, adapted from Shaka, over
//!   `EbmlParser.js`): the init slice carries the EBML header,
//!   Segment and Info (timecode scale, duration), the index slice
//!   is the Cues element, and each CuePoint names one segment by
//!   cue time and cluster position relative to the Segment data.
//!   `streamByteRanges.js` (`parseWebmByteRanges`) discovers those
//!   two ranges by walking the Segment children to the Cues, which
//!   YouTube writes before the first Cluster.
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

use std::collections::{BTreeMap, HashSet};
use std::fmt;
use std::time::Duration;

use crate::innertube::{Format, SabrFormatRanges};

/// Application safety budget from `sabrProtocol.js`, not a protocol
/// maximum: one response supplies one requested segment.
pub const MAX_SABR_RESPONSE_BYTES: usize = 128 * 1024 * 1024;

/// Longest session/redirect URL accepted. Real `serverAbrStreamingUrl`
/// values are a few hundred bytes; the cap only stops a hostile or
/// broken bridge/server from making the client store, copy, and POST
/// to an unbounded string.
const MAX_SABR_URL_BYTES: usize = 8 * 1024;

/// Stored non-media entries per response (context events, cuepoints,
/// unknown part types). A 128 MiB body of two-byte unknown parts
/// would otherwise expand into tens of millions of stored entries;
/// real responses carry a handful of each.
const MAX_UMP_METADATA_ENTRIES: usize = 4096;

/// Copied non-media payload bytes per response (context values,
/// cuepoints, live metadata, playback cookie). Each is echoed or
/// handed to the caller, so none may ride the full media budget.
const MAX_UMP_METADATA_BYTES: usize = 1024 * 1024;

/// Longest `xtags` kept, the bridge's own cap for the string form.
/// A longer received value cannot name the wanted format, and
/// copying it out of every media header would let one header
/// allocate up to the whole response budget.
const MAX_XTAGS_BYTES: usize = 256;

/// Longest format-id string accepted: itag (10 digits), separator,
/// lastModified (20 digits), separator, and xtags at its cap. A
/// longer string is judged before its digit runs are scanned or
/// its xtags copied.
const MAX_FORMAT_ID_BYTES: usize = 10 + 1 + 20 + 1 + MAX_XTAGS_BYTES;

/// Longest mime type kept on a format. A real `mimeType` with its
/// codecs parameter is well under this; a longer one is not copied
/// into the manifest (where XML escaping would multiply it).
const MAX_MIME_TYPE_BYTES: usize = 256;

/// Most formats one manifest may carry, and the longest scheme
/// naming its segment URIs. Real adaptive sets are a few dozen
/// formats under a short scheme; the caps bound the grouping walk
/// (quadratic in distinct mime types) and the manifest strings a
/// hostile format list can expand into.
const MAX_MANIFEST_FORMATS: usize = 1024;
const MAX_MANIFEST_TIMELINE_SEGMENTS: usize = 200_000;
const MAX_MANIFEST_SCHEME_BYTES: usize = 64;

/// `Number.MAX_SAFE_INTEGER`: timeline values past it lose integer
/// precision in the bridge, so they name no usable position.
const MAX_SAFE_INTEGER: i64 = 9_007_199_254_740_991;

/// Largest encoded segment request `post_segment` will build. A real
/// request is the token/config (64 KiB each at the UMP host), the
/// playback cookie and echoed contexts (1 MiB budgets in the
/// session), and small fields; the cap stops a hand-built request
/// from being copied into an unbounded POST body.
const MAX_SABR_REQUEST_BYTES: usize = 4 * 1024 * 1024;

/// Most segment references one format may carry, measured or tiled:
/// a reference list is expanded into the manifest, so its length is
/// budgeted like the other server-supplied lists.
const MAX_SEGMENT_REFERENCES: usize = 100_000;

/// Ad breaks the session keeps reporting (`MAX_REPORTED_CUEPOINTS`
/// in the source): SABR withholds the media after a break until a
/// request carries its `SsapPlaybackInfo`, and keeps asking about
/// the last few breaks, so older ones are evicted, not forgotten
/// on delivery.
const MAX_REPORTED_CUEPOINTS: usize = 8;

/// Longest cuepoint identifier kept. Real ids are short; a longer
/// one is not copied into the session or echoed back, and skipping
/// it cannot alias a reported break the way truncating could.
const MAX_CUEPOINT_ID_BYTES: usize = 256;

/// Most contributing `MEDIA` parts one segment may arrive in, the
/// bridge parser's chunk cap (`SABR_MAX_MEDIA_CHUNKS`).
/// Contributing parts charge no metadata entry, so without this a
/// body of one-byte chunks loops tens of millions of times inside
/// the media cap; real segments arrive in a handful of chunks.
const MAX_MEDIA_CHUNKS: usize = 65_536;

/// Most boxes/elements one init-index walk may step over. The raw
/// byte cap alone does not bound the walk: minimum-size boxes and
/// EBML elements loop tens of millions of times inside it. Cue
/// references cap at [`MAX_SEGMENT_REFERENCES`] and each carries a
/// few elements, so this stays far past any real init segment.
const MAX_INIT_INDEX_ELEMENTS: usize = 1_000_000;

/// The only headers a SABR POST carries (`SabrSchemePlugin.js`
/// request init). Anonymous by construction: no `Authorization`, no
/// `Cookie`, nothing the bridge forwards in its own header map.
pub const SABR_HEADERS: [(&str, &str); 3] = [
    ("content-type", "application/x-protobuf"),
    ("accept-encoding", "identity"),
    ("accept", "application/vnd.yt-ump"),
];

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
    pub const SABR_CONTEXT_SENDING_POLICY: u64 = 59;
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
        if text.len() > MAX_FORMAT_ID_BYTES {
            return None;
        }
        let (itag, rest) = text.split_once('-')?;
        let (last_modified, xtags) = rest.split_once('-')?;
        if xtags.len() > MAX_XTAGS_BYTES {
            return None;
        }
        Some(Self {
            // Itag 0 is the unset default a header omitting the
            // field decodes to; it names no format.
            itag: itag.parse().ok().filter(|itag| *itag > 0)?,
            last_modified: last_modified.parse().ok()?,
            xtags: (!xtags.is_empty()).then(|| xtags.to_owned()),
        })
    }

    /// `isSameSabrFormat`: a received header that omits the zero
    /// fields still names the requested format.
    pub fn matches_received(&self, received: Option<&FormatId>) -> bool {
        // A wanted itag of 0 (hand-built) must not match the
        // empty FormatId message a header can carry.
        self.itag > 0
            && received.is_some_and(|received| {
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

    /// The decoded format plus which subfields were present
    /// (bit per field number), so a repeated `FormatId` message
    /// field merges subfield by subfield as a generated protobuf
    /// parser merges it, instead of the last occurrence replacing
    /// the whole identity: an `xtags` in the first occurrence
    /// must not drop out when the second names only the itag.
    fn decode(bytes: &[u8]) -> Option<(Self, u8)> {
        let mut format = FormatId::new(0);
        let mut present = 0u8;
        for field in ProtoFields::new(bytes) {
            let (number, value) = field.ok()?;
            match (number, value) {
                (1, ProtoValue::Varint(v)) => {
                    format.itag = proto_i32(v)?;
                    present |= 1;
                }
                (2, ProtoValue::Varint(v)) => {
                    format.last_modified = v;
                    present |= 2;
                }
                (3, ProtoValue::Bytes(v)) => {
                    // Reject, not truncate: a cut value could alias
                    // the wanted format's xtags. Strict UTF-8 for
                    // the same reason: lossy decoding maps any
                    // invalid byte onto U+FFFD, which a wanted
                    // xtags could literally carry.
                    if v.len() > MAX_XTAGS_BYTES {
                        return None;
                    }
                    format.xtags = Some(std::str::from_utf8(v).ok()?.to_owned());
                    present |= 4;
                }
                // A known field with a foreign wire type is a
                // malformed message, not an absent field keeping
                // the earlier value (last-one-wins is for the
                // field's own type).
                (1..=3, _) => return None,
                _ => {}
            }
        }
        Some((format, present))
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
#[derive(Clone, PartialEq)]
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
    /// Ad breaks already seen, reported as `ssapPlaybackInfos`
    /// (field 24) on every request, as `encodeAbrRequest` does:
    /// without them SABR withholds the segment that ends a break
    /// and answers backoffs instead.
    pub ssap_cuepoints: Vec<SabrCuepoint>,
    pub ustreamer_config: Vec<u8>,
    pub timeout: Option<Duration>,
}

/// Redacted: the URL query, PO token, ustreamer config, playback
/// cookie, and context values are session material and must not
/// reach a log through `{:?}`.
impl fmt::Debug for SegmentRequest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SegmentRequest")
            .field("server_abr_url", &"<redacted>")
            .field("request_number", &self.request_number)
            .field("audio_format", &self.audio_format)
            .field("video_format", &self.video_format)
            .field("caption_format", &self.caption_format)
            .field("player_time_ms", &self.player_time_ms)
            .field("po_token_bytes", &self.po_token.len())
            .field(
                "playback_cookie_bytes",
                &self.playback_cookie.as_ref().map(Vec::len),
            )
            .field("sabr_contexts", &self.sabr_contexts.len())
            .field("ssap_cuepoints", &self.ssap_cuepoints.len())
            .field("ustreamer_config_bytes", &self.ustreamer_config.len())
            .finish_non_exhaustive()
    }
}

impl SegmentRequest {
    /// The URL actually POSTed: `rn` set (replacing any existing
    /// one), everything else of the session URL untouched.
    pub fn url(&self) -> String {
        with_request_number(&self.server_abr_url, self.request_number)
    }

    /// Reject a request whose fields would encode past
    /// [`MAX_SABR_REQUEST_BYTES`], judged from the field lengths
    /// before any of them is copied. List lengths share the UMP
    /// metadata entry cap: the session never holds more contexts
    /// than that, and the format lists are a handful in the source.
    fn check_request_budget(&self) -> Result<(), Error> {
        let lists = [
            self.initialization_format_ids.len(),
            self.buffered_ranges.len(),
            self.sabr_contexts.len(),
            self.unsent_sabr_context_types.len(),
            self.ssap_cuepoints.len(),
        ];
        if lists.iter().any(|len| *len > MAX_UMP_METADATA_ENTRIES) {
            return Err(Error::TooLarge);
        }
        let xtags = |format: &FormatId| format.xtags.as_ref().map_or(0, String::len);
        let mut bytes = self
            .po_token
            .len()
            .saturating_add(self.ustreamer_config.len())
            .saturating_add(self.playback_cookie.as_ref().map_or(0, Vec::len))
            .saturating_add(xtags(&self.audio_format))
            .saturating_add(self.video_format.as_ref().map_or(0, xtags))
            .saturating_add(self.caption_format.as_ref().map_or(0, xtags));
        for format in &self.initialization_format_ids {
            bytes = bytes.saturating_add(xtags(format));
        }
        for range in &self.buffered_ranges {
            bytes = bytes.saturating_add(xtags(&range.format_id));
        }
        for context in &self.sabr_contexts {
            bytes = bytes.saturating_add(context.value.len());
        }
        for cuepoint in &self.ssap_cuepoints {
            bytes = bytes.saturating_add(cuepoint.identifier.len());
        }
        if let Some(info) = &self.client_info {
            for value in [
                &info.hl,
                &info.device_make,
                &info.device_model,
                &info.client_version,
                &info.os_name,
                &info.os_version,
            ] {
                bytes = bytes.saturating_add(value.as_ref().map_or(0, String::len));
            }
        }
        // Per-entry wire overhead (tags, lengths, fixed fields):
        // a buffered range with every varint at full width encodes
        // 77 bytes past its counted xtags, so 32 undercounted the
        // body and a request at the budget encoded past it. The
        // fixed fields (client state, format wrappers, length
        // prefixes) stay under the flat allowance.
        let entries: usize = lists
            .iter()
            .fold(0usize, |total, len| total.saturating_add(*len));
        bytes = bytes
            .saturating_add(entries.saturating_mul(96))
            .saturating_add(512);
        if bytes > MAX_SABR_REQUEST_BYTES {
            return Err(Error::TooLarge);
        }
        Ok(())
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
        for cuepoint in &self.ssap_cuepoints {
            put_bytes_field(&mut out, 24, &cuepoint.encode_ssap());
        }
        out
    }
}

fn with_request_number(url: &str, request_number: u64) -> String {
    // A fragment is never sent; `rn` belongs in the query before it.
    let url = url.split('#').next().unwrap_or_default();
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

/// A same-format media segment the server sent instead of the
/// wanted one (`neighborSegment` in the source): live segment
/// times are estimates, so SABR answers the requested time with
/// the segment containing it, which can be the wanted segment's
/// neighbor. Its sequence/start are what the next request
/// re-targets its player time from; without them the caller can
/// only re-POST the identical estimate and get the same neighbor
/// back until its attempts run out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NeighborSegment {
    pub sequence_number: i32,
    pub start_ms: i64,
}

/// `NextRequestPolicy`: wait this long before the next request and
/// echo the cookie in it.
#[derive(Clone, PartialEq, Eq)]
pub struct NextRequestPolicy {
    pub backoff_time_ms: i32,
    pub playback_cookie: Option<Vec<u8>>,
}

impl fmt::Debug for NextRequestPolicy {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("NextRequestPolicy")
            .field("backoff_time_ms", &self.backoff_time_ms)
            .field(
                "playback_cookie_bytes",
                &self.playback_cookie.as_ref().map(Vec::len),
            )
            .finish()
    }
}

/// One `SABR_ERROR` part, decoded. It rides in
/// [`ParsedResponse`] instead of failing the parse: the source
/// records the error and still delivers a segment or live head
/// the same answer completed, and the session state around it
/// (redirect, policy, contexts) is applied before the error is
/// reported. `kind` is only ever the short identifier shape the
/// server sends, or `"unknown"`; arbitrary server text is never
/// echoed into an error or a log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SabrErrorPart {
    pub kind: String,
    pub code: i32,
}

impl SabrErrorPart {
    /// `None` on malformed protobuf framing, a known field with
    /// a foreign wire type, or a code past i32: a failed
    /// `decodePart` skips the part whole in the source, so a
    /// corrupt error part neither kills a segment the rest of
    /// the response carries nor aliases a real error code.
    fn decode(bytes: &[u8]) -> Option<Self> {
        let mut kind: &[u8] = b"";
        let mut code = 0;
        for field in ProtoFields::new(bytes) {
            match field.ok()? {
                (1, ProtoValue::Bytes(value)) => kind = value,
                (2, ProtoValue::Varint(value)) => code = proto_i32(value)?,
                (1 | 2, _) => return None,
                _ => {}
            }
        }
        let kind = if !kind.is_empty()
            && kind.len() <= 64
            && kind
                .iter()
                .all(|b| b.is_ascii_alphanumeric() || *b == b'_' || *b == b'-')
        {
            String::from_utf8_lossy(kind).into_owned()
        } else {
            "unknown".to_owned()
        };
        Some(Self { kind, code })
    }
}

/// Whether a `RELOAD_PLAYER_RESPONSE` payload decodes as
/// `ReloadPlaybackContext` (field 1, the `ReloadPlaybackParams`
/// message whose field 1 is the token string). A malformed part
/// is skipped whole, as a failed `decodePart` is in the source:
/// framing garbage must not reset the session and latch a player
/// reload the server never framed. The token itself is not kept.
pub(crate) fn reload_payload_decodes(bytes: &[u8]) -> bool {
    // A repeated params message merges, as a generated protobuf
    // parser merges it: the token that stands is the last one
    // present, so an invalid token an earlier occurrence carried
    // does not veto a valid one that replaced it (nor the reverse
    // resurrect the valid one).
    let mut token: Option<&[u8]> = None;
    for field in ProtoFields::new(bytes) {
        match field {
            Ok((1, ProtoValue::Bytes(params))) => {
                for inner in ProtoFields::new(params) {
                    match inner {
                        Ok((1, ProtoValue::Bytes(value))) => token = Some(value),
                        Ok((1, _)) => return false,
                        Ok(_) => {}
                        Err(()) => return false,
                    }
                }
            }
            Ok((1, _)) => return false,
            Ok(_) => {}
            Err(()) => return false,
        }
    }
    token.is_none_or(|token| std::str::from_utf8(token).is_ok())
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

/// One `SABR_CONTEXT_SENDING_POLICY` part: context types the
/// session starts sending, stops sending, or discards outright.
/// Without it a long session echoes contexts the server retired
/// and never activates the ones it asked to start.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SabrContextSendingPolicy {
    pub start: Vec<i32>,
    pub stop: Vec<i32>,
    pub discard: Vec<i32>,
}

/// A context part in response order. Update and sending-policy
/// parts interleave, and order decides the outcome (a discard
/// after an update removes it; before, the update stands), so
/// they share one list instead of two.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SabrContextEvent {
    Update(SabrContextUpdate),
    SendingPolicy(SabrContextSendingPolicy),
}

/// The live head a `LIVE_METADATA` part reports
/// (`parseSabrLiveHead` in `sabrProtocol.js`): the newest segment
/// the server can deliver and the seekable window around it. The
/// head arrives before the media at the live edge, so a head
/// request is answered by this alone, with no media segment.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SabrLiveHead {
    /// Newest deliverable segment number (`headSequenceNumber`).
    pub sequence_number: i64,
    /// Media start time of that segment (`headTimeMs`).
    pub time_ms: i64,
    pub min_seekable_time_ms: f64,
    pub max_seekable_time_ms: f64,
}

impl SabrLiveHead {
    /// Decode one `SabrLiveMetadata` payload (fields 3/4 head
    /// sequence/time, 12/13 and 14/15 seekable ticks/timescale).
    /// `None` when it names no usable head: a missing or
    /// non-positive sequence, a sequence past the safe-integer
    /// range the source checks, or no head time at all. A seekable
    /// bound without usable ticks/timescale falls back to the head
    /// time, as in the source.
    fn decode(bytes: &[u8]) -> Option<Self> {
        let mut sequence_number = None;
        let mut time_ms = None;
        let mut min_ticks = None;
        let mut min_timescale = None;
        let mut max_ticks = None;
        let mut max_timescale = None;
        for field in ProtoFields::new(bytes) {
            let (number, value) = field.ok()?;
            match (number, value) {
                (3, ProtoValue::Varint(v)) => sequence_number = Some(v as i64),
                (4, ProtoValue::Varint(v)) => time_ms = Some(v as i64),
                (12, ProtoValue::Varint(v)) => min_ticks = Some(v as i64),
                (13, ProtoValue::Varint(v)) => min_timescale = Some(v as i64),
                (14, ProtoValue::Varint(v)) => max_ticks = Some(v as i64),
                (15, ProtoValue::Varint(v)) => max_timescale = Some(v as i64),
                // A known field with a foreign wire type malforms
                // the part; it does not keep the earlier value.
                (3 | 4 | 12..=15, _) => return None,
                _ => {}
            }
        }
        let sequence_number =
            sequence_number.filter(|seq| (1..=9_007_199_254_740_991).contains(seq))?;
        // A negative head time names no place on the timeline,
        // the same class the media header rejects.
        let time_ms = time_ms.filter(|time| (0..=MAX_SAFE_INTEGER).contains(time))?;
        let ticks_to_ms = |ticks: Option<i64>, timescale: Option<i64>| match (ticks, timescale) {
            (Some(ticks), Some(timescale)) if ticks >= 0 && timescale > 0 => {
                let ms = ticks as f64 * 1000.0 / timescale as f64;
                if ms.is_finite() && ms <= MAX_SAFE_INTEGER as f64 {
                    ms
                } else {
                    time_ms as f64
                }
            }
            _ => time_ms as f64,
        };
        let min_seekable_time_ms = ticks_to_ms(min_ticks, min_timescale);
        let max_seekable_time_ms = ticks_to_ms(max_ticks, max_timescale);
        // An inverted window would drive the seekable-segment
        // math negative; both bounds fall back to the head time.
        let (min_seekable_time_ms, max_seekable_time_ms) =
            if min_seekable_time_ms <= max_seekable_time_ms {
                (min_seekable_time_ms, max_seekable_time_ms)
            } else {
                (time_ms as f64, time_ms as f64)
            };
        Some(Self {
            sequence_number,
            time_ms,
            min_seekable_time_ms,
            max_seekable_time_ms,
        })
    }
}

/// One ad break of a `CUEPOINT_LIST` part (`parseSabrCuepoints`
/// in `sabrProtocol.js`): the break's identifier, where it starts
/// on the media timeline, and how long it runs. The session keeps
/// the last few and every later request reports them, which is
/// what lets SABR release the segment that ends the break.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SabrCuepoint {
    pub identifier: String,
    pub start_time_ms: i64,
    pub duration_ms: i64,
}

impl SabrCuepoint {
    /// `SsapPlaybackInfo` wire bytes (`createSsapPlaybackInfos`):
    /// no ad CPNs, the cuepoint id, state 11
    /// (`AdState.RATECONTROL_CLIENT`, the client throttling the ad
    /// itself), and the start/duration as int64 milliseconds.
    fn encode_ssap(&self) -> Vec<u8> {
        let mut out = Vec::new();
        put_bytes_field(&mut out, 7, self.identifier.as_bytes());
        put_varint_field(&mut out, 8, 11);
        put_varint_field(&mut out, 10, self.start_time_ms as u64);
        put_varint_field(&mut out, 11, self.duration_ms as u64);
        out
    }

    /// Decode one `CuepointList` payload: field 1 entries, each
    /// with field 1 the `Cuepoint` (3/4 total-duration and
    /// playhead seconds as doubles, 6 the identifier) and field 4
    /// the `TimeRange` (1 start ticks, 3 timescale). Entries
    /// without a cuepoint or a time range are skipped, as in the
    /// source; malformed framing or a known field with a foreign
    /// wire type fails the part whole, as a failed `decodePart`
    /// does there. A non-finite second value, a start/duration
    /// off the safe-integer timeline, or an identifier past the
    /// cap skips its entry instead of reporting a break at no
    /// placeable time under a name the server did not send.
    /// At most the metadata entry cap is stored; the payload
    /// bytes were already charged by the caller.
    fn decode_list(bytes: &[u8]) -> Option<Vec<Self>> {
        let mut cuepoints = Vec::new();
        for field in ProtoFields::new(bytes) {
            match field.ok()? {
                (1, ProtoValue::Bytes(entry)) => {
                    if let Some(cuepoint) = Self::decode_entry(entry)? {
                        if cuepoints.len() < MAX_UMP_METADATA_ENTRIES {
                            cuepoints.push(cuepoint);
                        }
                    }
                }
                (1, _) => return None,
                _ => {}
            }
        }
        Some(cuepoints)
    }

    fn decode_entry(bytes: &[u8]) -> Option<Option<Self>> {
        // Repeated cuepoint/time-range messages merge subfield by
        // subfield, as a generated protobuf parser merges them:
        // keeping only the last occurrence reported a break under
        // the second occurrence's missing identifier and times
        // instead of the merged ones the source reports.
        let mut seen_cuepoint = false;
        let mut seen_time_range = false;
        let mut identifier: &[u8] = b"";
        let mut total_duration_sec = 0.0f64;
        let mut playhead_time_sec = 0.0f64;
        let mut start_ticks = 0u64;
        let mut timescale = 0u64;
        for field in ProtoFields::new(bytes) {
            match field.ok()? {
                (1, ProtoValue::Bytes(cuepoint)) => {
                    seen_cuepoint = true;
                    for sub in ProtoFields::new(cuepoint) {
                        match sub.ok()? {
                            (3, ProtoValue::Fixed64(value)) => {
                                total_duration_sec = f64::from_le_bytes(value.try_into().ok()?);
                            }
                            (4, ProtoValue::Fixed64(value)) => {
                                playhead_time_sec = f64::from_le_bytes(value.try_into().ok()?);
                            }
                            (6, ProtoValue::Bytes(value)) => identifier = value,
                            (3 | 4 | 6, _) => return None,
                            _ => {}
                        }
                    }
                }
                (4, ProtoValue::Bytes(time_range)) => {
                    seen_time_range = true;
                    for sub in ProtoFields::new(time_range) {
                        match sub.ok()? {
                            (1, ProtoValue::Varint(value)) => start_ticks = value,
                            (3, ProtoValue::Varint(value)) => timescale = value,
                            (1 | 3, _) => return None,
                            _ => {}
                        }
                    }
                }
                (1 | 4, _) => return None,
                _ => {}
            }
        }
        if !seen_cuepoint || !seen_time_range {
            return Some(None);
        }
        if identifier.len() > MAX_CUEPOINT_ID_BYTES
            || !total_duration_sec.is_finite()
            || !playhead_time_sec.is_finite()
        {
            return Some(None);
        }
        let Ok(identifier) = std::str::from_utf8(identifier) else {
            return Some(None);
        };
        // `timeRange.timescale || 1000` in the source. Judged as
        // f64 before the casts: a negative or past-safe-integer
        // start/duration names no place on the timeline (the same
        // bound the media header and live head carry), and stored
        // it would echo back as an SSAP time at the i64 edge on
        // every later request.
        let timescale = if timescale == 0 { 1000 } else { timescale } as f64;
        let start_time_ms = ((start_ticks as f64 / timescale - playhead_time_sec) * 1000.0).floor();
        // JavaScript `Math.round`: halves toward positive infinity.
        let duration_ms = (total_duration_sec * 1000.0 + 0.5).floor();
        if !(0.0..=MAX_SAFE_INTEGER as f64).contains(&start_time_ms)
            || !(0.0..=MAX_SAFE_INTEGER as f64).contains(&duration_ms)
        {
            return Some(None);
        }
        Some(Some(Self {
            identifier: identifier.to_owned(),
            start_time_ms: start_time_ms as i64,
            duration_ms: duration_ms as i64,
        }))
    }
}

/// Everything one UMP response said. `media` is `None` for the
/// handshake answers (redirect, policy, context update) the caller
/// retries after applying them to the session, and for a live-head
/// answer, where [`live_head`](Self::live_head) is the payload.
#[derive(Clone, Default, PartialEq)]
pub struct ParsedResponse {
    pub media: Option<MediaSegment>,
    /// The first same-format media header that was not the wanted
    /// segment, when a specific sequence number was wanted: the
    /// neighbor a live request re-targets from (see
    /// [`NeighborSegment`]). Recorded whether or not the wanted
    /// segment also arrived later in the same answer, as the
    /// source keeps it beside the delivered segment.
    pub neighbor_segment: Option<NeighborSegment>,
    pub redirect_url: Option<String>,
    pub next_request_policy: Option<NextRequestPolicy>,
    /// 2 = attestation pending (mint a fresh token), 3 = required
    /// (this token is refused; [`fetch_segment`] maps it to
    /// [`Error::InvalidPoToken`] when no media came with it).
    pub stream_protection_status: Option<i32>,
    pub context_events: Vec<SabrContextEvent>,
    /// The last decodable `SABR_ERROR` part, if any. Reported
    /// as [`Error::Sabr`] by [`fetch_segment`] and the UMP host
    /// only when the answer carried no segment, live head, or
    /// reload signal to deliver instead, and a refused PO token
    /// (status 3) outranks it, as in the source.
    pub sabr_error: Option<SabrErrorPart>,
    /// Why the wanted segment in this answer is unusable (length
    /// mismatch, missing `MEDIA_END`, or a header naming no
    /// placeable segment), recorded like [`sabr_error`] instead
    /// of failing the parse: the source keeps reading, delivers
    /// a live head or reload the same answer carries, applies
    /// the session state around the bad segment, and only then
    /// reports it, below a refused PO token and a recorded
    /// `SABR_ERROR`. `media` is `None` whenever this is set.
    ///
    /// [`sabr_error`]: ParsedResponse::sabr_error
    pub segment_error: Option<Error>,
    pub reload_player: bool,
    /// Raw `CUEPOINT_LIST` payloads, kept for callers that hand
    /// the answer back to the bridge.
    pub cuepoint_lists: Vec<Vec<u8>>,
    /// The ad breaks those payloads named, decoded. Applying the
    /// response to a [`SabrSession`] records them for the
    /// `ssapPlaybackInfos` of every later request.
    pub cuepoints: Vec<SabrCuepoint>,
    /// Raw `LIVE_METADATA` payload, kept for callers that hand the
    /// answer back to the bridge. When a usable head was decoded
    /// this is the payload it came from: a later unusable part
    /// replaces neither the head nor its raw payload.
    pub live_metadata: Option<Vec<u8>>,
    /// The usable live head that payload named, decoded. A later
    /// unusable `LIVE_METADATA` part does not erase an earlier
    /// usable head (the bridge keeps the last usable one too).
    pub live_head: Option<SabrLiveHead>,
    /// Part types seen that this module does not act on.
    pub other_part_types: Vec<u64>,
}

/// Redacted: the redirect URL is session material, and the cookie
/// and context values are echoed to the server, not logged.
impl fmt::Debug for ParsedResponse {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ParsedResponse")
            .field("media_bytes", &self.media.as_ref().map(|m| m.data.len()))
            .field("neighbor_segment", &self.neighbor_segment)
            .field(
                "redirect_url",
                &self.redirect_url.as_ref().map(|_| "<redacted>"),
            )
            .field("next_request_policy", &self.next_request_policy)
            .field("stream_protection_status", &self.stream_protection_status)
            .field("context_events", &self.context_events.len())
            .field(
                "sabr_error_code",
                &self.sabr_error.as_ref().map(|error| error.code),
            )
            .field("segment_error", &self.segment_error)
            .field("reload_player", &self.reload_player)
            .field("cuepoint_lists", &self.cuepoint_lists.len())
            .field("cuepoints", &self.cuepoints.len())
            .field(
                "live_metadata_bytes",
                &self.live_metadata.as_ref().map(Vec::len),
            )
            .field("live_head", &self.live_head)
            .field("other_part_types", &self.other_part_types)
            .finish()
    }
}

/// Session fields a response updates, mirroring `sabrStreamState`:
/// the URL after redirects, the playback cookie, and the contexts
/// (active ones are echoed, the rest reported as unsent).
#[derive(Clone, PartialEq, Eq)]
pub struct SabrSession {
    pub url: String,
    pub request_number: u64,
    pub playback_cookie: Option<Vec<u8>>,
    pub contexts: BTreeMap<i32, Vec<u8>>,
    pub active_context_types: Vec<i32>,
    /// Ad breaks seen so far, oldest first, reported on every
    /// request until evicted past the cap.
    pub cuepoints: Vec<SabrCuepoint>,
}

/// Redacted for the same reason as [`SegmentRequest`].
impl fmt::Debug for SabrSession {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SabrSession")
            .field("url", &"<redacted>")
            .field("request_number", &self.request_number)
            .field(
                "playback_cookie_bytes",
                &self.playback_cookie.as_ref().map(Vec::len),
            )
            .field("contexts", &self.contexts.len())
            .field("active_context_types", &self.active_context_types)
            .field("cuepoints", &self.cuepoints.len())
            .finish()
    }
}

impl SabrSession {
    pub fn new(server_abr_url: impl Into<String>) -> Self {
        Self {
            url: server_abr_url.into(),
            request_number: 0,
            playback_cookie: None,
            contexts: BTreeMap::new(),
            active_context_types: Vec::new(),
            cuepoints: Vec::new(),
        }
    }

    pub fn apply(&mut self, response: &ParsedResponse) {
        // A redirect is server-supplied input naming the next POST
        // target for the PO token: only an allowlisted googlevideo
        // URL replaces the session URL, anything else is ignored
        // (the source likewise ignores an empty redirect).
        if let Some(url) = &response.redirect_url {
            if validate_sabr_url(url).is_ok() {
                self.url = url.clone();
            }
        }
        if let Some(cookie) = response
            .next_request_policy
            .as_ref()
            .and_then(|policy| policy.playback_cookie.as_ref())
            // An empty cookie is the proto default, not a clear:
            // it must not erase the cookie the session echoes.
            .filter(|cookie| !cookie.is_empty() && cookie.len() <= MAX_UMP_METADATA_BYTES)
        {
            self.playback_cookie = Some(cookie.clone());
        }
        // Ad breaks are recorded once by identifier and the
        // oldest evicted past the cap, the source's `Map` shape:
        // a break re-sent at its STOP event keeps its first
        // start/duration and its place in the order. Breaks
        // already stored get the same rule, replayed in order
        // under the cap: a hand-built session carrying an invalid
        // or duplicated break would otherwise echo it (or make
        // every later POST refuse the request naming it) forever,
        // since no response ever replaces the stored list, and
        // cutting to the newest breaks before filtering would
        // evict a valid break for an invalid or duplicated one
        // that is then dropped anyway. The replay keeps at most
        // the cap, so a hand-built list past it costs no clones.
        // An over-long identifier is never stored to echo, and a
        // hand-built break's times get the parser's bound too:
        // stored, a negative or past-safe-integer start/duration
        // would echo as an SSAP time at the i64 edge on every
        // later request.
        let mut stored: Vec<SabrCuepoint> = Vec::new();
        for cuepoint in std::mem::take(&mut self.cuepoints) {
            if cuepoint.identifier.len() > MAX_CUEPOINT_ID_BYTES
                || !(0..=MAX_SAFE_INTEGER).contains(&cuepoint.start_time_ms)
                || !(0..=MAX_SAFE_INTEGER).contains(&cuepoint.duration_ms)
                || stored
                    .iter()
                    .any(|seen| seen.identifier == cuepoint.identifier)
            {
                continue;
            }
            stored.push(cuepoint);
            if stored.len() > MAX_REPORTED_CUEPOINTS {
                stored.remove(0);
            }
        }
        self.cuepoints = stored;
        for cuepoint in &response.cuepoints {
            if cuepoint.identifier.len() > MAX_CUEPOINT_ID_BYTES
                || !(0..=MAX_SAFE_INTEGER).contains(&cuepoint.start_time_ms)
                || !(0..=MAX_SAFE_INTEGER).contains(&cuepoint.duration_ms)
                || self
                    .cuepoints
                    .iter()
                    .any(|seen| seen.identifier == cuepoint.identifier)
            {
                continue;
            }
            self.cuepoints.push(cuepoint.clone());
            if self.cuepoints.len() > MAX_REPORTED_CUEPOINTS {
                self.cuepoints.remove(0);
            }
        }
        // A hand-built session may carry an active list past the
        // entry cap; cut it before the membership sets below copy
        // it, not only in the rebuild at the end.
        self.active_context_types.truncate(MAX_UMP_METADATA_ENTRIES);
        // Membership and byte totals are tracked once, not rescanned
        // per event: at the entry cap, linear scans would make one
        // small response cost entries-squared comparisons.
        let mut stored_bytes: usize = self
            .contexts
            .values()
            .map(Vec::len)
            .fold(0usize, usize::saturating_add);
        let mut active: HashSet<i32> = self.active_context_types.iter().copied().collect();
        // Types already in the ordered list, so reactivating a
        // stopped type neither duplicates it nor needs a new slot.
        // The list itself is rebuilt once after the loop: retaining
        // it per sending-policy made one small response cost
        // policies-times-active comparisons.
        let mut ordered: HashSet<i32> = active.clone();
        for event in &response.context_events {
            match event {
                SabrContextEvent::Update(update) => {
                    // An empty or over-budget value stores nothing,
                    // but its activation below still applies, as
                    // KEEP_EXISTING's does.
                    if !update.value.is_empty() && update.value.len() <= MAX_UMP_METADATA_BYTES {
                        // A long session must not accumulate unbounded
                        // distinct context types across responses; the
                        // per-response cap alone does not bound that.
                        // The stored values share one byte budget too:
                        // each value may ride the per-response cap, so
                        // distinct types alone could otherwise retain
                        // entries-times-cap bytes and clone them into
                        // every later request.
                        let known = self.contexts.get(&update.context_type);
                        let replaced_bytes = known.map_or(0, Vec::len);
                        if !(update.keep_existing && known.is_some())
                            && (known.is_some() || self.contexts.len() < MAX_UMP_METADATA_ENTRIES)
                            && stored_bytes
                                .saturating_sub(replaced_bytes)
                                .saturating_add(update.value.len())
                                <= MAX_UMP_METADATA_BYTES
                        {
                            stored_bytes = stored_bytes
                                .saturating_sub(replaced_bytes)
                                .saturating_add(update.value.len());
                            self.contexts
                                .insert(update.context_type, update.value.clone());
                        }
                    }
                    // Activation applies even when KEEP_EXISTING
                    // retains the value, as in the source.
                    if update.send_by_default
                        && (ordered.contains(&update.context_type)
                            || ordered.len() < MAX_UMP_METADATA_ENTRIES)
                        && active.insert(update.context_type)
                    {
                        ordered.insert(update.context_type);
                        self.active_context_types.push(update.context_type);
                    }
                }
                SabrContextEvent::SendingPolicy(policy) => {
                    for context_type in &policy.start {
                        if (ordered.contains(context_type)
                            || ordered.len() < MAX_UMP_METADATA_ENTRIES)
                            && active.insert(*context_type)
                        {
                            ordered.insert(*context_type);
                            self.active_context_types.push(*context_type);
                        }
                    }
                    for context_type in &policy.stop {
                        active.remove(context_type);
                    }
                    for context_type in &policy.discard {
                        // The source discards only the value; the
                        // type stays active, so a later update for
                        // it is sent without send_by_default.
                        if let Some(value) = self.contexts.remove(context_type) {
                            stored_bytes = stored_bytes.saturating_sub(value.len());
                        }
                    }
                }
            }
        }
        // One rebuild: stopped types drop out, duplicates from a
        // hand-built session collapse, and the entry cap holds for
        // the stored list itself, not only for new activations.
        // Keep the last occurrence: a stopped-then-restarted type
        // sits where the restart put it, as in the source's Set.
        let mut seen = HashSet::new();
        self.active_context_types.reverse();
        self.active_context_types
            .retain(|context_type| active.contains(context_type) && seen.insert(*context_type));
        self.active_context_types.reverse();
        self.active_context_types.truncate(MAX_UMP_METADATA_ENTRIES);
    }

    /// `(contexts to send, types held back)` for the next request,
    /// `prepareSabrContexts` in the source.
    pub fn request_contexts(&self) -> (Vec<SabrContext>, Vec<i32>) {
        // The session budgets hold here too, not only in `apply`:
        // a hand-built session must not clone an unbounded context
        // map (or active list) into every request before the
        // request budget can judge it. A value that would pass the
        // shared byte budget is held back instead of copied.
        let active: HashSet<i32> = self
            .active_context_types
            .iter()
            .take(MAX_UMP_METADATA_ENTRIES)
            .copied()
            .collect();
        let mut send = Vec::new();
        let mut unsent = Vec::new();
        let mut send_bytes = 0usize;
        for (context_type, value) in &self.contexts {
            if send.len() + unsent.len() >= MAX_UMP_METADATA_ENTRIES {
                break;
            }
            if active.contains(context_type)
                && send_bytes.saturating_add(value.len()) <= MAX_UMP_METADATA_BYTES
            {
                send_bytes += value.len();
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

/// The SABR endpoint allowlist: `https` on a `*.googlevideo.com`
/// host, no userinfo, no non-443 port. The request body carries the
/// PO token and ustreamer config, and both the session URL and any
/// `SABR_REDIRECT` target come from server/bridge data, so neither
/// is POSTed to until it passes here. The error never echoes the
/// URL (its query is session material).
pub fn validate_sabr_url(url: &str) -> Result<(), Error> {
    let reject = || Error::Protocol("SABR URL is not an https googlevideo URL".into());
    if url.len() > MAX_SABR_URL_BYTES {
        return Err(reject());
    }
    if url
        .bytes()
        .any(|byte| byte <= b' ' || byte == b'\\' || byte == 0x7f)
    {
        return Err(reject());
    }
    let rest = url
        .get(..8)
        .filter(|scheme| scheme.eq_ignore_ascii_case("https://"))
        .map(|_| &url[8..])
        .ok_or_else(reject)?;
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    if authority.is_empty() || authority.contains('@') || authority.contains('[') {
        return Err(reject());
    }
    let (host, port) = match authority.rsplit_once(':') {
        Some((host, port)) => (host, Some(port)),
        None => (authority, None),
    };
    if port.is_some_and(|port| port != "443") {
        return Err(reject());
    }
    if host.len() > 253 {
        return Err(reject());
    }
    let host = host.to_ascii_lowercase();
    let node = host.strip_suffix(".googlevideo.com").ok_or_else(reject)?;
    if node.is_empty()
        || !node.split('.').all(|label| {
            !label.is_empty()
                && label.len() <= 63
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
    {
        return Err(reject());
    }
    Ok(())
}

/// `getGoogleVideoFallbackUrl` (`googleVideoFallback.js`): the same
/// URL on the backup node named by the `mn` (second entry) and
/// `fvip` stream parameters, which ride either the query or, for
/// HLS-shaped URLs, path segments. `None` when the URL names no
/// backup or already sits on it.
pub fn googlevideo_fallback_url(url: &str) -> Option<String> {
    validate_sabr_url(url).ok()?;
    let server = stream_parameter(url, "mn")?
        .split(',')
        .nth(1)
        .filter(|server| {
            server.strip_prefix("sn-").is_some_and(|rest| {
                !rest.is_empty()
                    && rest
                        .bytes()
                        .all(|b| b.is_ascii_digit() || b.is_ascii_lowercase() || b == b'-')
            })
        })?
        .to_owned();
    let fvip = stream_parameter(url, "fvip")
        .filter(|fvip| !fvip.is_empty() && fvip.bytes().all(|b| b.is_ascii_digit()))?;
    let hostname = format!("rr{fvip}---{server}.googlevideo.com");
    let rest = &url[8..];
    let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (authority, tail) = rest.split_at(authority_end);
    let (host, port) = match authority.rsplit_once(':') {
        Some((host, port)) => (host, Some(port)),
        None => (authority, None),
    };
    if host.eq_ignore_ascii_case(&hostname) {
        return None;
    }
    let candidate = match port {
        Some(port) => format!("https://{hostname}:{port}{tail}"),
        None => format!("https://{hostname}{tail}"),
    };
    // `mn`/`fvip` are server-supplied: the constructed host must
    // pass the same allowlist (label length included) as any
    // other POST target before it is handed back.
    validate_sabr_url(&candidate).ok()?;
    Some(candidate)
}

/// One stream parameter from the query, else from `/name/value`
/// path segments (`getStreamParameter` in the source).
fn stream_parameter(url: &str, name: &str) -> Option<String> {
    let without_fragment = url.split('#').next().unwrap_or_default();
    if let Some((_, query)) = without_fragment.split_once('?') {
        for pair in query.split('&') {
            if let Some((key, value)) = pair.split_once('=') {
                if key == name {
                    return Some(percent_decode(value));
                }
            }
        }
    }
    // The query is not part of the path: left in, it rides the
    // last segment's value (`fvip/2?expire=...` reads the fvip
    // as `2?expire=...`) and the backup node is never named.
    let path = without_fragment.split('?').next().unwrap_or_default();
    let path = path.split_once("://").map(|(_, rest)| rest).unwrap_or(path);
    let segments: Vec<&str> = path.split('/').collect();
    segments
        .iter()
        .position(|segment| *segment == name)
        .filter(|index| *index > 0 && *index + 1 < segments.len())
        .map(|index| percent_decode(segments[index + 1]))
}

fn percent_decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        let hex = |byte: u8| (byte as char).to_digit(16);
        let decoded = if bytes[index] == b'%' && index + 2 < bytes.len() {
            match (hex(bytes[index + 1]), hex(bytes[index + 2])) {
                (Some(high), Some(low)) => Some((high * 16 + low) as u8),
                _ => None,
            }
        } else {
            None
        };
        if let Some(byte) = decoded {
            out.push(byte);
            index += 3;
        } else {
            out.push(bytes[index]);
            index += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Binary POST transport, the `http::Transport` pattern for bodies
/// that are not text. Any HTTP status is a response, not an error.
/// Implementations must not follow HTTP redirects: the allowlist in
/// [`post_segment`] only covers the URL handed over, and a redirect
/// would move the PO-token body to an unchecked host (ureq follows
/// 10 by default, so its agent needs `max_redirects(0)`).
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

/// POST one encoded segment request: allowlist the target, send
/// exactly [`SABR_HEADERS`], cap the answer at
/// [`MAX_SABR_RESPONSE_BYTES`] even if the transport did not, and
/// switch once to the backup googlevideo node when the assigned
/// node fails to answer or answers 502 (`fetchGoogleVideo` in the
/// source; its 5 s connection budget is the transport's phase
/// timeouts here). Any other status is returned as the response.
pub fn post_segment(
    transport: &dyn BytesTransport,
    request: &SegmentRequest,
) -> Result<BytesResponse, Error> {
    post_segment_reporting_backup(transport, request).0
}

/// [`post_segment`], also reporting whether the backup node was
/// used: the assigned node failed to answer (or answered 502) and
/// the POST went to the backup instead. The session owner pins
/// itself to the backup on that report, as `unreachableHosts`
/// does in the source, so later segment requests do not pay the
/// dead node's timeout again on every segment. Reported even
/// when the backup attempt itself fails, as the source marks the
/// assigned node unreachable before fetching the backup.
pub(crate) fn post_segment_reporting_backup(
    transport: &dyn BytesTransport,
    request: &SegmentRequest,
) -> (Result<BytesResponse, Error>, bool) {
    // Validate before `url()` clones the query into pairs, and
    // budget the body before `encode()` copies it.
    if let Err(error) = validate_sabr_url(&request.server_abr_url) {
        return (Err(error), false);
    }
    // The UMP host filters these on its way in; a hand-built
    // request must not wrap them onto the wire either (a negative
    // player time encodes as a near-2^64 varint, itag 0 names no
    // format, a NaN rate sends its bit pattern).
    // An xtags past the parser's cap can never match a received
    // header either; naming one only echoes it on every attempt.
    let bad_format = |format: &FormatId| {
        format.itag <= 0
            || format
                .xtags
                .as_ref()
                .is_some_and(|xtags| xtags.len() > MAX_XTAGS_BYTES)
    };
    if bad_format(&request.audio_format)
        || request.video_format.as_ref().is_some_and(bad_format)
        || request.caption_format.as_ref().is_some_and(bad_format)
        || request.initialization_format_ids.iter().any(bad_format)
        || request
            .buffered_ranges
            .iter()
            .any(|range| bad_format(&range.format_id))
        || !(0..=MAX_SAFE_INTEGER).contains(&request.player_time_ms)
        || request
            .playback_rate
            .is_some_and(|rate| !rate.is_finite() || rate <= 0.0)
        || request
            .sticky_resolution
            .is_some_and(|value| !(0..=16_384).contains(&value))
        || request
            .viewport_width
            .is_some_and(|value| !(0..=16_384).contains(&value))
        || request
            .viewport_height
            .is_some_and(|value| !(0..=16_384).contains(&value))
        || request.enabled_track_types_bitfield < 0
        // A negative client-name id or context type encodes as a
        // sign-extended varint naming no client/context; the UMP
        // bridge parse already refuses the client-name shape.
        || request
            .client_info
            .as_ref()
            .and_then(|info| info.client_name)
            .is_some_and(|name| name <= 0)
        || request
            .sabr_contexts
            .iter()
            .any(|context| context.context_type < 0)
        || request
            .unsent_sabr_context_types
            .iter()
            .any(|context_type| *context_type < 0)
        || request.buffered_ranges.iter().any(|range| {
            // The player-time timeline bound, not just its floor:
            // a start/duration past the safe-integer range names
            // no placeable buffered span, as with a cuepoint.
            !(0..=MAX_SAFE_INTEGER).contains(&range.start_time_ms)
                || !(0..=MAX_SAFE_INTEGER).contains(&range.duration_ms)
                || range.start_segment_index < 0
                || range.end_segment_index < range.start_segment_index
        })
        // The parser bounds cuepoint times and identifier size
        // before a break is ever reported; a hand-built request
        // naming one directly must not echo it past those bounds.
        || request.ssap_cuepoints.iter().any(|cuepoint| {
            cuepoint.identifier.len() > MAX_CUEPOINT_ID_BYTES
                || !(0..=MAX_SAFE_INTEGER).contains(&cuepoint.start_time_ms)
                || !(0..=MAX_SAFE_INTEGER).contains(&cuepoint.duration_ms)
        })
    {
        return (
            Err(Error::Protocol(
                "SABR segment request fields are out of range".into(),
            )),
            false,
        );
    }
    let url = request.url();
    if let Err(error) = validate_sabr_url(&url).and_then(|()| request.check_request_budget()) {
        return (Err(error), false);
    }
    let body = request.encode();
    let attempt = |target: &str| -> Result<BytesResponse, Error> {
        validate_sabr_url(target)?;
        // No deadline (or an absurd one) must not hang the player
        // on a dead node: default like the UMP host, clamp long.
        let timeout = Some(match request.timeout {
            Some(timeout) if !timeout.is_zero() => timeout.min(std::time::Duration::from_secs(120)),
            _ => std::time::Duration::from_secs(30),
        });
        let response = transport.post_bytes(target, &SABR_HEADERS, &body, timeout)?;
        if response.body.len() > MAX_SABR_RESPONSE_BYTES {
            return Err(Error::TooLarge);
        }
        Ok(response)
    };
    match attempt(&url) {
        Ok(response) if response.status != 502 => (Ok(response), false),
        Ok(response) => match googlevideo_fallback_url(&url) {
            Some(fallback) => (attempt(&fallback), true),
            None => (Ok(response), false),
        },
        Err(error @ (Error::Network(_) | Error::Timeout)) => match googlevideo_fallback_url(&url) {
            Some(fallback) => (attempt(&fallback), true),
            None => (Err(error), false),
        },
        Err(error) => (Err(error), false),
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
    let response = post_segment(transport, request)?;
    if !response.ok() {
        return Err(Error::Http {
            status: response.status,
        });
    }
    let parsed = parse_ump_response(&response.body, wanted)?;
    // A usable live head is an answer in its own right: status 3
    // beside it is reported in the response for the caller to mint
    // a fresh token, not an error that swallows the head. The
    // source's precedence for the terminal answers: segment,
    // head, and reload deliver; then a refused PO token; then
    // the SABR error the answer recorded; then the segment
    // error (mismatch or incomplete) beside them.
    if parsed.media.is_none() && parsed.live_head.is_none() && !parsed.reload_player {
        if parsed.stream_protection_status == Some(3) {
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
    Ok(parsed)
}

/// Parse one UMP response body, keeping the wanted segment's media.
pub fn parse_ump_response(bytes: &[u8], wanted: &WantedSegment) -> Result<ParsedResponse, Error> {
    parse_ump_response_inner(bytes, wanted, true)
}

/// Parse one UMP response body without copying the wanted
/// segment's media: `media` still reports presence and the header
/// fields, with empty `data`. For the UMP host, which returns the
/// raw body for the bridge to extract from and only checks that
/// the segment is there; copying it here would hold the segment
/// twice (raw body plus copy) up to the response cap. Length,
/// chunk, and completeness validation are unchanged.
pub(crate) fn parse_ump_response_without_media_data(
    bytes: &[u8],
    wanted: &WantedSegment,
) -> Result<ParsedResponse, Error> {
    parse_ump_response_inner(bytes, wanted, false)
}

fn parse_ump_response_inner(
    bytes: &[u8],
    wanted: &WantedSegment,
    retain_media_data: bool,
) -> Result<ParsedResponse, Error> {
    if bytes.len() > MAX_SABR_RESPONSE_BYTES {
        return Err(Error::TooLarge);
    }
    let mut parsed = ParsedResponse::default();
    let mut header: Option<MediaHeader> = None;
    let mut media: Vec<u8> = Vec::new();
    // Counted separately from `media.len()` so the no-copy parse
    // validates the same lengths without retaining the bytes.
    let mut media_len = 0usize;
    let mut media_chunks = 0usize;
    let mut complete = false;
    // Header ids whose MEDIA/MEDIA_END arrived before any header
    // selected them. The bridge keys extracted segments by header
    // id, so chunks sent before their header may land on the
    // segment that header later defines there while this parser
    // dropped them; a wanted header reusing such an id names a
    // segment the two parsers would not agree on. Bounded by the
    // metadata entry charge every stray frame pays.
    let mut stray_media_ids: Vec<u64> = Vec::new();
    // Stored-entry and copied-byte budgets for non-media parts, so
    // a body inside the media cap cannot expand into unbounded
    // metadata allocations (see the constants).
    let mut metadata_entries = 0usize;
    let mut metadata_bytes = 0usize;
    let mut charge_metadata = |entries: usize, copied: usize| -> Result<(), Error> {
        metadata_entries = metadata_entries.saturating_add(entries);
        metadata_bytes = metadata_bytes.saturating_add(copied);
        if metadata_entries > MAX_UMP_METADATA_ENTRIES || metadata_bytes > MAX_UMP_METADATA_BYTES {
            return Err(Error::TooLarge);
        }
        Ok(())
    };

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
                // Non-media parts all charge the entry budget: a
                // body of two-byte headers/protection/reload parts
                // must not loop tens of millions of times inside
                // the media cap. Real responses carry a handful.
                charge_metadata(1, payload.len())?;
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
                            // The declared length is server input:
                            // reject a negative or over-budget one
                            // before any media is buffered for it.
                            // A negative start or duration is the
                            // same class: no timeline can place it.
                            // An absent header id is too: it is
                            // not id 0, because the bridge keys
                            // the extracted segment by a null id
                            // no MEDIA frame can name, so id-0
                            // chunks completing it here would
                            // report a segment extraction there
                            // never finds.
                            // Recorded, not returned, like a
                            // SABR_ERROR: failing the parse here
                            // swallowed a reload, live head, refused
                            // token, or session state the same
                            // answer carries, all of which outrank
                            // or survive the unusable segment in
                            // the source. The header still selects
                            // (first match wins, as in the source)
                            // so its media is counted, never copied
                            // or delivered.
                            if candidate.header_id.is_none()
                                || candidate.sequence_number < 0
                                || !(0..=MAX_SAFE_INTEGER).contains(&candidate.start_ms)
                                || candidate
                                    .duration_ms
                                    .is_some_and(|ms| !(0..=MAX_SAFE_INTEGER).contains(&ms))
                            {
                                parsed.segment_error = Some(Error::Protocol(
                                    "segment header id, sequence, start or duration is out of range"
                                        .into(),
                                ));
                            } else {
                                match candidate.segment_length_bytes {
                                    Some(expected) if expected < 0 => {
                                        parsed.segment_error = Some(Error::Protocol(
                                            "segment length is negative".into(),
                                        ));
                                    }
                                    Some(expected) if expected > MAX_SABR_RESPONSE_BYTES as i64 => {
                                        parsed.segment_error = Some(Error::TooLarge);
                                    }
                                    _ => {}
                                }
                            }
                            if parsed.segment_error.is_none()
                                && candidate.header_id.is_some_and(|header_id| {
                                    stray_media_ids.contains(&u64::from(header_id))
                                })
                            {
                                parsed.segment_error = Some(Error::Protocol(
                                    "media arrived before its MEDIA_HEADER".into(),
                                ));
                            }
                            header = Some(candidate);
                        } else if parsed.neighbor_segment.is_none()
                            && wanted
                                .format_id
                                .matches_received(candidate.format_id.as_ref())
                            && !wanted.is_initialization
                            && !candidate.is_initialization
                            && wanted
                                .sequence_number
                                .is_some_and(|sequence| sequence != candidate.sequence_number)
                            && candidate.sequence_number >= 0
                            && (0..=MAX_SAFE_INTEGER).contains(&candidate.start_ms)
                        {
                            // The segment containing the requested
                            // time, not the wanted one: keep its
                            // place on the timeline so the caller
                            // re-targets the next request from it
                            // (`neighborSegment` in the source, which
                            // likewise only records the first, and
                            // only before a header selects). Its
                            // media is not buffered: no header is
                            // selected for it, so its MEDIA parts
                            // charge as stray frames above.
                            parsed.neighbor_segment = Some(NeighborSegment {
                                sequence_number: candidate.sequence_number,
                                start_ms: candidate.start_ms,
                            });
                        }
                    }
                } else if !complete
                    && parsed.segment_error.is_none()
                    && MediaHeader::decode(payload).is_some_and(|candidate| {
                        candidate.header_id == header.as_ref().expect("header selected").header_id
                    })
                {
                    // A second header reusing the selected id
                    // redefines which segment the following MEDIA
                    // parts belong to: the bridge's extraction
                    // keys segments by header id, so the chunks
                    // after it land on the new header and the
                    // wanted segment comes back missing or
                    // truncated to the tail chunks while this
                    // parser, ignoring the redefinition, would
                    // report it whole. Recorded like the other
                    // unusable-segment errors, so a reload, head,
                    // or refused token in the same answer still
                    // outranks it; a header under a different id
                    // (the other kind riding along) is untouched.
                    parsed.segment_error =
                        Some(Error::Protocol("duplicate MEDIA_HEADER header id".into()));
                    media.clear();
                }
            }
            part_id::MEDIA => {
                // A MEDIA part that contributes no bytes to the
                // selected segment (empty, no header selected yet,
                // or another header's data) copies nothing the
                // media cap can bound it by; charge it like other
                // non-media parts so a body of tiny stray frames
                // cannot loop unbounded inside the media cap.
                // Contributing parts are bounded by the bytes
                // they carry.
                // Bytes after MEDIA_END never join the finished
                // segment (the bridge parser's rule): with no
                // promised length to catch them, they would ride
                // into the player as part of it.
                let contributes = !complete
                    && match &header {
                        Some(selected) => {
                            read_ump_varint(payload).is_some_and(|(header_id, used)| {
                                selected.names(header_id) && used < payload.len()
                            })
                        }
                        None => false,
                    };
                if !contributes {
                    charge_metadata(1, 0)?;
                    if let Some((header_id, _)) = read_ump_varint(payload) {
                        if header
                            .as_ref()
                            .is_none_or(|selected| !selected.names(header_id))
                        {
                            stray_media_ids.push(header_id);
                        }
                    }
                }
                if let Some(selected) = header.as_ref().filter(|_| !complete) {
                    // A part too short to name its header is
                    // skipped whole, like the other malformed
                    // parts: it was charged above, and one stray
                    // empty frame must not kill a segment the
                    // rest of the response still carries.
                    if let Some((_, used)) =
                        read_ump_varint(payload).filter(|(header_id, _)| selected.names(*header_id))
                    {
                        // Contributing chunks charge no metadata
                        // entry; cap their count like the bridge
                        // parser caps its chunk list, judged before
                        // the copy.
                        if used < payload.len() {
                            media_chunks += 1;
                            if media_chunks > MAX_MEDIA_CHUNKS {
                                return Err(Error::TooLarge);
                            }
                        }
                        // Check before copying: extending first
                        // would briefly hold up to twice the cap.
                        // The declared length caps the copy too: a
                        // header naming 3 bytes must not buffer a
                        // whole response of media before the
                        // mismatch is judged at MEDIA_END. Past
                        // the declared length the segment is
                        // already unusable: drop what was copied,
                        // count the rest for the mismatch report,
                        // and keep reading, as the source does, so
                        // a reload, head, refused token, or session
                        // part after the excess still lands instead
                        // of being swallowed by the mismatch.
                        let data = &payload[used..];
                        let overshoot = selected.segment_length_bytes.is_some_and(|expected| {
                            // A negative length already recorded
                            // its segment error at the header; only
                            // a usable length can be overshot, and
                            // its cast cannot wrap.
                            expected >= 0 && media_len + data.len() > expected as usize
                        });
                        if overshoot {
                            media.clear();
                        }
                        if data.len() > MAX_SABR_RESPONSE_BYTES - media_len {
                            return Err(Error::TooLarge);
                        }
                        if retain_media_data && !overshoot && parsed.segment_error.is_none() {
                            media.extend_from_slice(data);
                        }
                        media_len += data.len();
                    }
                }
            }
            part_id::MEDIA_END => {
                // Charged like the other small parts: an end
                // marker for no (or another) header neither
                // completes nor breaks, so a body of them would
                // otherwise loop unbounded inside the media cap.
                charge_metadata(1, 0)?;
                if let Some((header_id, _)) = read_ump_varint(payload) {
                    if header
                        .as_ref()
                        .is_none_or(|selected| !selected.names(header_id))
                    {
                        stray_media_ids.push(header_id);
                    }
                }
                if let Some(selected) = &header {
                    // As with MEDIA: a marker too short to name
                    // its header completes nothing and is skipped,
                    // leaving the segment honestly incomplete
                    // rather than failing the whole response. The
                    // payload is the header id alone; trailing
                    // bytes are a marker the sender never framed,
                    // so they complete nothing either.
                    if read_ump_varint(payload).is_some_and(|(header_id, used)| {
                        selected.names(header_id) && used == payload.len()
                    }) {
                        complete = true;
                        // The segment is closed, but the answer
                        // is not over: session parts after
                        // MEDIA_END (next-request policy cookie
                        // and backoff, context updates, cuepoints,
                        // redirect, protection status) still
                        // belong to this response, as both JS
                        // whole-body parsers read them. Dropping
                        // them left the next request echoing stale
                        // state and hid the attestation-pending
                        // cue that arrives beside a delivered
                        // segment. Only further media is shut
                        // out, by the `complete` guards above.
                    }
                }
            }
            part_id::NEXT_REQUEST_POLICY => {
                // Charge the whole payload before decode scans and
                // copies it: charging only the cookie after the
                // copy let an over-budget part allocate and scan up
                // to the response cap first. A malformed part
                // decodes to nothing and leaves an earlier policy
                // standing, as a failed decodePart does in the
                // source; overwriting it with defaults would drop
                // the cookie and the backoff a retry must honor.
                charge_metadata(1, payload.len())?;
                if let Some((mut policy, backoff_present)) = NextRequestPolicy::decode(payload) {
                    // A later part carrying only one field must
                    // not erase the other field an earlier part
                    // in the same response carried, as a malformed
                    // part leaves the earlier policy standing.
                    if let Some(previous) = parsed.next_request_policy.take() {
                        if policy.playback_cookie.is_none() {
                            policy.playback_cookie = previous.playback_cookie;
                        }
                        if !backoff_present {
                            policy.backoff_time_ms = previous.backoff_time_ms;
                        }
                    }
                    parsed.next_request_policy = Some(policy);
                }
            }
            part_id::SABR_REDIRECT => {
                // Only an allowlisted target is stored at all, so
                // no caller can follow a server-supplied URL the
                // session apply step would have ignored. A later
                // valid redirect still replaces an earlier one; an
                // invalid one leaves the stored value untouched.
                // The payload is charged before any copy, whether
                // or not the target passes: charging only stored
                // redirects let a body of invalid ones allocate a
                // fresh string per part outside the budget.
                charge_metadata(1, payload.len())?;
                let url = proto_bytes_field(payload, 1);
                // Strict UTF-8, judged before the copy: lossy
                // decoding would rewrite invalid query bytes to
                // U+FFFD and POST to a URL the server never sent.
                if let Some(url) = url
                    .filter(|url| url.len() <= MAX_SABR_URL_BYTES)
                    .and_then(|url| std::str::from_utf8(url).ok())
                    .map(str::to_owned)
                {
                    if validate_sabr_url(&url).is_ok() {
                        parsed.redirect_url = Some(url);
                    }
                }
            }
            part_id::SABR_ERROR => {
                // Charged like the other metadata parts: finding
                // the last kind/code fields scans the whole
                // payload, so the scan stays inside the budget.
                charge_metadata(1, payload.len())?;
                // Recorded, not returned: the source keeps
                // reading after an error part, delivers a segment
                // or head the same answer completes, and applies
                // the session state around it before reporting
                // the error. A later decodable error replaces an
                // earlier one; a malformed one is skipped whole
                // and leaves the earlier error standing.
                if let Some(error) = SabrErrorPart::decode(payload) {
                    parsed.sabr_error = Some(error);
                }
            }
            part_id::STREAM_PROTECTION_STATUS => {
                charge_metadata(1, payload.len())?;
                // Status 3 latches, as `invalidPoToken` does in
                // the source: a later status part (or an empty or
                // malformed one decoding to no status) must not
                // read a refused token back as accepted and send
                // the caller into handshake retries with it. An
                // empty/malformed/overflowing part erases no
                // earlier status either: status 2 is the caller's
                // signal to mint a fresh token.
                if parsed.stream_protection_status != Some(3) {
                    if let Some(status) = proto_varint_field(payload, 1).and_then(proto_i32) {
                        parsed.stream_protection_status = Some(status);
                    }
                }
            }
            part_id::SABR_CONTEXT_UPDATE => {
                // Same charge-before-decode as the playback cookie.
                charge_metadata(1, payload.len())?;
                if let Some(update) = SabrContextUpdate::decode(payload) {
                    parsed.context_events.push(SabrContextEvent::Update(update));
                }
            }
            part_id::SABR_CONTEXT_SENDING_POLICY => {
                // Charge the payload before decoding it: a packed
                // run of one-byte varints is scanned in full by the
                // decode, so charging only the stored lists after
                // it left that scan outside the budget.
                charge_metadata(1, payload.len())?;
                // A malformed part applies none of its lists, as
                // a failed decodePart does in the source; applying
                // the prefix before the corruption could discard
                // contexts the server never framed a discard for.
                if let Some(policy) = SabrContextSendingPolicy::decode(payload) {
                    charge_metadata(
                        policy.start.len() + policy.stop.len() + policy.discard.len(),
                        0,
                    )?;
                    parsed
                        .context_events
                        .push(SabrContextEvent::SendingPolicy(policy));
                }
            }
            part_id::RELOAD_PLAYER_RESPONSE => {
                // Charge the payload before the framing scan:
                // it copies nothing, but a part padded with
                // tiny fields is walked field by field (the
                // nested params a second time), so an entry-only
                // charge left that scan outside the budget the
                // other scanned metadata parts pay.
                charge_metadata(1, payload.len())?;
                // Only a payload that decodes as
                // ReloadPlaybackContext signals the reload.
                if reload_payload_decodes(payload) {
                    parsed.reload_player = true;
                }
            }
            part_id::CUEPOINT_LIST => {
                charge_metadata(1, payload.len())?;
                parsed.cuepoint_lists.push(payload.to_vec());
                // A malformed list decodes to nothing and leaves
                // earlier breaks standing, as a failed
                // `decodePart` does in the source; the raw part
                // above still rides back to the bridge either way.
                if let Some(cuepoints) = SabrCuepoint::decode_list(payload) {
                    charge_metadata(cuepoints.len(), 0)?;
                    parsed.cuepoints.extend(cuepoints);
                }
            }
            part_id::LIVE_METADATA => {
                charge_metadata(1, payload.len())?;
                if let Some(head) = SabrLiveHead::decode(payload) {
                    parsed.live_head = Some(head);
                    parsed.live_metadata = Some(payload.to_vec());
                } else if parsed.live_metadata.is_none() {
                    // No usable head yet: keep the raw part for
                    // callers that hand it back, but never let an
                    // unusable part overwrite the payload a usable
                    // head was decoded from.
                    parsed.live_metadata = Some(payload.to_vec());
                }
            }
            other => {
                charge_metadata(1, 0)?;
                parsed.other_part_types.push(other);
            }
        }
    }

    if let Some(selected) = header {
        // An unusable segment is recorded, never returned as the
        // parse error: the head arrives before the media at the
        // live edge and the source aborts the response there, so
        // trailing edge media cut short beside a usable head is
        // not the answer, the head is. The same precedence covers
        // a reload, a refused token, and a recorded SABR error
        // beside partial or mismatched media, and the session
        // state beside any of them stays intact for the caller
        // to apply before reporting the segment error last.
        if parsed.segment_error.is_none() {
            if !complete {
                if media_len > 0 {
                    parsed.segment_error = Some(Error::IncompleteSegment);
                }
            } else if media_len == 0 {
                // A MEDIA_END closing a segment that carried no
                // bytes (declared length zero, or media that
                // arrived before its header and was dropped) is
                // a terminal answer, not a handshake: without
                // this the UMP host re-POSTed the identical
                // request until its attempts ran out.
                parsed.segment_error = Some(Error::Protocol("segment is empty".into()));
            } else if let Some(expected) = selected.segment_length_bytes {
                if media_len as i64 != expected {
                    parsed.segment_error = Some(Error::Protocol(format!(
                        "segment length mismatch: expected {expected}, received {media_len}"
                    )));
                }
            }
        }
        if complete && parsed.segment_error.is_none() && media_len > 0 {
            parsed.media = Some(MediaSegment {
                data: media,
                sequence_number: selected.sequence_number,
                start_ms: selected.start_ms,
                duration_ms: selected.duration_ms,
                is_initialization: selected.is_initialization,
            });
        }
    }
    Ok(parsed)
}

#[derive(Debug, Default)]
struct MediaHeader {
    /// Present only when field 1 arrived: an absent id is not
    /// id 0 (see the selection check in the parser).
    header_id: Option<u32>,
    sequence_number: i32,
    start_ms: i64,
    duration_ms: Option<i64>,
    is_initialization: bool,
    segment_length_bytes: Option<i64>,
    format_id: Option<FormatId>,
}

impl MediaHeader {
    /// A MEDIA/MEDIA_END frame names this header only when the
    /// header carried an id and the frame carries the same one.
    fn names(&self, header_id: u64) -> bool {
        self.header_id
            .is_some_and(|own| u64::from(own) == header_id)
    }

    fn decode(bytes: &[u8]) -> Option<Self> {
        let mut header = MediaHeader::default();
        // A malformed FormatId occurrence poisons the identity:
        // a generated parser fails the message whole, so a later
        // well-formed occurrence must not resurrect a format the
        // sender never framed whole (the header itself still
        // decodes, so a duplicate header id is still seen).
        let mut format_malformed = false;
        for field in ProtoFields::new(bytes) {
            let (number, value) = field.ok()?;
            match (number, value) {
                (1, ProtoValue::Varint(v)) => header.header_id = Some(u32::try_from(v).ok()?),
                (8, ProtoValue::Varint(v)) => header.is_initialization = v != 0,
                (9, ProtoValue::Varint(v)) => header.sequence_number = proto_i32(v)?,
                (11, ProtoValue::Varint(v)) => header.start_ms = v as i64,
                (12, ProtoValue::Varint(v)) => header.duration_ms = Some(v as i64),
                (13, ProtoValue::Bytes(v)) => match FormatId::decode(v) {
                    Some((part, present)) if !format_malformed => {
                        let format = header.format_id.get_or_insert_with(|| FormatId::new(0));
                        if present & 1 != 0 {
                            format.itag = part.itag;
                        }
                        if present & 2 != 0 {
                            format.last_modified = part.last_modified;
                        }
                        if present & 4 != 0 {
                            format.xtags = part.xtags;
                        }
                    }
                    Some(_) => {}
                    None => {
                        format_malformed = true;
                        header.format_id = None;
                    }
                },
                (14, ProtoValue::Varint(v)) => header.segment_length_bytes = Some(v as i64),
                (1 | 8 | 9 | 11 | 12 | 13 | 14, _) => return None,
                _ => {}
            }
        }
        Some(header)
    }
}

impl NextRequestPolicy {
    /// `None` on malformed protobuf framing: the part is skipped
    /// whole, never read as a default policy. The bool reports
    /// whether a backoff field was present, so merging parts can
    /// tell an absent backoff from an explicit zero. An empty
    /// cookie is the proto default and reads as absent; a backoff
    /// past i32 or below zero malforms the part instead of
    /// reading as zero or a negative wait.
    fn decode(bytes: &[u8]) -> Option<(Self, bool)> {
        let mut policy = Self {
            backoff_time_ms: 0,
            playback_cookie: None,
        };
        let mut backoff_present = false;
        for field in ProtoFields::new(bytes) {
            match field.ok()? {
                (4, ProtoValue::Varint(value)) => {
                    policy.backoff_time_ms = proto_i32(value).filter(|ms| *ms >= 0)?;
                    backoff_present = true;
                }
                (7, ProtoValue::Bytes(value)) => {
                    policy.playback_cookie = (!value.is_empty()).then(|| value.to_vec());
                }
                (4 | 7, _) => return None,
                _ => {}
            }
        }
        Some((policy, backoff_present))
    }
}

impl SabrContextSendingPolicy {
    /// `None` on malformed protobuf framing, packed runs
    /// included: the part is skipped whole, never applied in
    /// part.
    fn decode(bytes: &[u8]) -> Option<Self> {
        let mut policy = Self::default();
        for field in ProtoFields::new(bytes) {
            let (number, value) = field.ok()?;
            let list = match number {
                1 => &mut policy.start,
                2 => &mut policy.stop,
                3 => &mut policy.discard,
                _ => continue,
            };
            // Store at most one past the metadata entry cap: a
            // packed run of one-byte varints must not expand into
            // an unbounded list before the caller can reject it.
            // A value past i32 malforms the part whole instead of
            // dropping out while its neighbours apply.
            let capped = |list: &mut Vec<i32>, value: u64| -> Option<()> {
                let value = proto_i32(value)?;
                if list.len() <= MAX_UMP_METADATA_ENTRIES {
                    list.push(value);
                }
                Some(())
            };
            match value {
                // proto2 repeated int32: unpacked varints, but a
                // packed length-delimited run means the same list.
                ProtoValue::Varint(v) => capped(list, v)?,
                ProtoValue::Bytes(packed) => {
                    let mut rest = ProtoFields { rest: packed };
                    while !rest.rest.is_empty() {
                        capped(list, rest.take_varint()?)?;
                    }
                }
                // A fixed-width field 1/2/3 malforms the part.
                _ => return None,
            }
        }
        Some(policy)
    }
}

impl SabrContextUpdate {
    /// One pass, singular fields last-one-wins, a known field
    /// with a foreign wire type malforms the part whole.
    fn decode(bytes: &[u8]) -> Option<Self> {
        let mut context_type = None;
        let mut value = Vec::new();
        let mut send_by_default = false;
        let mut keep_existing = false;
        for field in ProtoFields::new(bytes) {
            match field.ok()? {
                (1, ProtoValue::Varint(v)) => context_type = Some(proto_i32(v)?),
                (3, ProtoValue::Bytes(v)) => value = v.to_vec(),
                (4, ProtoValue::Varint(v)) => send_by_default = v != 0,
                (5, ProtoValue::Varint(v)) => keep_existing = v == 2,
                (1 | 3 | 4 | 5, _) => return None,
                _ => {}
            }
        }
        Some(Self {
            context_type: context_type?,
            value,
            send_by_default,
            keep_existing,
        })
    }
}

/// One adaptive format as the manifest needs it. The Innertube
/// `Format` carries no `lastModified`/`xtags`, so those start unset
/// from [`SabrFormat::from_innertube`] and the bridge fills them
/// when it has the full player response; the init/index ranges come
/// from the format's entry in the response's SABR document
/// (`VideoInfo::sabr`), passed alongside the format.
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
    /// Nominal segment duration in seconds (`segmentDurationSec`
    /// in the manifest JSON): the format's `targetDurationSec`, or
    /// the first measured segment's duration after
    /// [`InitIndex::apply_to`]. `None`/non-positive means unknown.
    pub segment_duration_sec: Option<f64>,
    /// Measured segment references (`format.segments`), exact
    /// times from the segment index; empty when unmeasured.
    pub segments: Vec<ManifestSegment>,
}

/// One measured segment reference, the manifest JSON's
/// `{ startTime, endTime, sequenceNumber, startTimeMs }` in
/// integer milliseconds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ManifestSegment {
    pub sequence_number: u32,
    pub start_ms: u64,
    pub end_ms: u64,
}

impl ManifestSegment {
    pub fn start_sec(&self) -> f64 {
        self.start_ms as f64 / 1000.0
    }

    pub fn end_sec(&self) -> f64 {
        self.end_ms as f64 / 1000.0
    }

    pub fn is_valid(&self) -> bool {
        self.end_ms > self.start_ms
    }
}

impl SabrFormat {
    /// Build from one Innertube format plus its ranges entry from
    /// `VideoInfo::sabr` (`info.sabr.formats` paired by position
    /// with `info.formats`, `adaptive_formats` likewise; pairing by
    /// position, not itag, keeps duplicate-itag formats apart).
    /// `None`, a ranges entry for a different itag, or a range the
    /// response did not carry leaves that range unset.
    pub fn from_innertube(format: &Format, ranges: Option<&SabrFormatRanges>) -> Self {
        let ranges = ranges.filter(|ranges| ranges.itag == format.itag);
        Self {
            // Saturate, never wrap: 2^32 + 251 must not alias itag 251.
            format_id: FormatId::new(i32::try_from(format.itag).unwrap_or(i32::MAX)),
            // An over-long mime type names no usable format; do
            // not copy it onward toward the manifest.
            mime_type: if format.mime_type.len() <= MAX_MIME_TYPE_BYTES {
                format.mime_type.clone()
            } else {
                String::new()
            },
            bitrate: format.bitrate,
            width: format.width,
            height: format.height,
            fps: format.fps,
            init_range: ranges
                .and_then(|ranges| ranges.init_range)
                .map(|range| (range.start, range.end)),
            index_range: ranges
                .and_then(|ranges| ranges.index_range)
                .map(|range| (range.start, range.end)),
            segment_duration_sec: format
                .target_duration_sec
                .filter(|sec| sec.is_finite() && *sec > 0.0),
            segments: Vec::new(),
        }
    }

    /// Segment references for a presentation of `duration_ms`:
    /// the measured [`segments`](Self::segments) when present
    /// (invalid, overlapping, or non-consecutively numbered
    /// entries yield `None`, never a silent fallback; the
    /// manifest's `$Number$` counts up from the first sequence
    /// number, so a gap in numbering would request the wrong
    /// `sq`), else references tiled every
    /// `segment_duration_sec` with the last one clipped to the
    /// duration, as the player bridge tiles them. `None` when
    /// neither source can pace the presentation.
    pub fn segment_references(&self, duration_ms: u64) -> Option<Vec<ManifestSegment>> {
        if !self.segments.is_empty() {
            if self.segments.len() > MAX_SEGMENT_REFERENCES {
                return None;
            }
            let valid = self
                .segments
                .iter()
                .all(|segment| segment.is_valid() && segment.end_ms <= MAX_SAFE_INTEGER as u64)
                && self.segments.windows(2).all(|pair| {
                    pair[1].start_ms >= pair[0].end_ms
                        && pair[0].sequence_number.checked_add(1) == Some(pair[1].sequence_number)
                });
            return valid.then(|| self.segments.clone());
        }
        let step_ms = (self.segment_duration_sec? * 1000.0).round();
        if !step_ms.is_finite() || step_ms < 1.0 || duration_ms == 0 {
            return None;
        }
        let step_ms = step_ms as u64;
        // A sub-millisecond or absurd duration must not allocate an
        // unbounded reference list; real SABR segments are seconds.
        // The clipped tail reference counts: ceil(duration/step),
        // not the floor a plain division gives.
        if (duration_ms - 1) / step_ms >= MAX_SEGMENT_REFERENCES as u64 {
            return None;
        }
        let mut references = Vec::new();
        let mut start_ms = 0;
        while start_ms < duration_ms {
            references.push(ManifestSegment {
                sequence_number: references.len() as u32 + 1,
                start_ms,
                end_ms: start_ms.saturating_add(step_ms).min(duration_ms),
            });
            // Saturating: a huge step beside a huge duration must
            // end the tiling, not overflow the start.
            start_ms = start_ms.saturating_add(step_ms);
        }
        Some(references)
    }

    fn nominal_segment_duration_ms(&self) -> Option<u64> {
        let ms = (self.segment_duration_sec? * 1000.0).round();
        (ms.is_finite() && (1.0..=MAX_SAFE_INTEGER as f64).contains(&ms)).then_some(ms as u64)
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

/// Inclusive byte range, the source's `{ start, end }` shape:
/// `end` is the last byte, so a slice is `start..=end`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ByteRange {
    pub start: u64,
    pub end: u64,
}

impl ByteRange {
    pub fn len(&self) -> u64 {
        if self.is_empty() {
            0
        } else {
            self.end.saturating_sub(self.start).saturating_add(1)
        }
    }

    pub fn is_empty(&self) -> bool {
        self.end < self.start
    }

    /// The bytes this range names inside `raw`, `None` when the
    /// range is empty or reaches past the buffer.
    pub fn slice<'a>(&self, raw: &'a [u8]) -> Option<&'a [u8]> {
        // Exactly one-before-start would otherwise slice as
        // `start..start`, an empty segment the caller accepts.
        if self.is_empty() {
            return None;
        }
        let start = usize::try_from(self.start).ok()?;
        let end = usize::try_from(self.end).ok()?.checked_add(1)?;
        raw.get(start..end)
    }
}

/// One media segment named by a `sidx` reference, ready for the
/// player: `sequence_number` and `start_ms` are the `sq` and
/// `startTimeMs` the source puts on the segment URI, and
/// `start_byte..=end_byte` is its range in the full stream. The
/// SAP word of each reference is skipped, as in the source.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SidxReference {
    pub sequence_number: u32,
    pub start_byte: u64,
    pub end_byte: u64,
    pub start_ms: u64,
    pub end_ms: u64,
}

/// The init segment plus segment index of one format, built from
/// the raw initialization response: the two ranges, the bytes they
/// slice out (the player's init data and index data), and the
/// parsed references (`sidx` for MP4, Cues for WebM). Hand this to
/// the player instead of making it re-walk the boxes/elements.
///
/// Field meanings per container: `timescale` is ticks per second
/// (the `sidx` timescale; for WebM, `1e9 / timecodeScale`
/// nanoseconds, rounded, so the default 1 ms scale reads 1000),
/// `earliest_presentation_time` is the first reference's start in
/// those ticks, and `first_offset` is the `sidx` first offset for
/// MP4 or, for WebM, the absolute byte offset cue cluster
/// positions are relative to (the Segment data start). A WebM
/// last reference runs to the end of the stream, which the init
/// response does not bound, so its `end_byte` is `u64::MAX`, the
/// source's `null` end byte.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InitIndex {
    pub init_range: ByteRange,
    pub index_range: ByteRange,
    pub init_data: Vec<u8>,
    pub index_data: Vec<u8>,
    pub timescale: u32,
    pub earliest_presentation_time: u64,
    pub first_offset: u64,
    pub references: Vec<SidxReference>,
}

impl InitIndex {
    /// Fill a format's init/index ranges from this structure, so a
    /// manifest or bridge payload built from the format carries the
    /// ranges the raw bytes proved.
    pub fn apply_to(&self, format: &mut SabrFormat) {
        format.init_range = Some((self.init_range.start, self.init_range.end));
        format.index_range = Some((self.index_range.start, self.index_range.end));
        // A hand-built index past the reference cap is not cloned
        // into the format for `segment_references` to refuse after
        // the copy; the parsed indexes never reach it.
        if self.references.len() > MAX_SEGMENT_REFERENCES {
            format.segments = Vec::new();
            return;
        }
        format.segments = self
            .references
            .iter()
            .map(|reference| ManifestSegment {
                sequence_number: reference.sequence_number,
                start_ms: reference.start_ms,
                end_ms: reference.end_ms,
            })
            .collect();
        if let Some(first) = format.segments.first().filter(|s| s.is_valid()) {
            format.segment_duration_sec = Some((first.end_ms - first.start_ms) as f64 / 1000.0);
        }
    }

    /// Build from ranges the caller already knows (a format's
    /// `initRange`/`indexRange` from the player response): both
    /// ranges must slice `raw`, and the index range must start at
    /// a `sidx` box (MP4) or a Cues element (WebM) that fits
    /// inside it, the two branches of `createVodMediaSegmentIndex`.
    pub fn from_ranges(
        raw: &[u8],
        init_range: ByteRange,
        index_range: ByteRange,
    ) -> Result<Self, Error> {
        if raw.len() > MAX_SABR_RESPONSE_BYTES {
            return Err(Error::TooLarge);
        }
        let init_slice = init_range
            .slice(raw)
            .ok_or_else(|| Error::Protocol("init range outside the init response".into()))?;
        let index_slice = index_range
            .slice(raw)
            .ok_or_else(|| Error::Protocol("index range outside the init response".into()))?;
        // Caller-named ranges may overlap: two ranges each spanning
        // the whole response would copy twice the response cap
        // out of one capped buffer. Judge the combined copy
        // before either `to_vec`, as the media copy is judged.
        if init_slice
            .len()
            .checked_add(index_slice.len())
            .is_none_or(|total| total > MAX_SABR_RESPONSE_BYTES)
        {
            return Err(Error::TooLarge);
        }
        let init_data = init_slice.to_vec();
        let index_data = index_slice.to_vec();
        if index_data.starts_with(&EBML_CUES_ID) {
            let webm = parse_webm_cues(&init_data, init_range.start, &index_data)?;
            return Ok(Self {
                init_range,
                index_range,
                init_data,
                index_data,
                timescale: webm.timescale,
                earliest_presentation_time: webm.earliest_presentation_time,
                first_offset: webm.first_offset,
                references: webm.references,
            });
        }
        let (box_size, kind) = mp4_box_header(&index_data, 0)?;
        if &kind != b"sidx" {
            return Err(Error::Protocol(
                "index range does not start at a sidx box".into(),
            ));
        }
        if box_size > index_data.len() as u64 {
            return Err(Error::Protocol(format!(
                "truncated sidx box: need {box_size} bytes, have {}",
                index_data.len()
            )));
        }
        let sidx = parse_sidx(&index_data[..box_size as usize], index_range.start)?;
        Ok(Self {
            init_range,
            index_range,
            init_data,
            index_data,
            timescale: sidx.timescale,
            earliest_presentation_time: sidx.earliest_presentation_time,
            first_offset: sidx.first_offset,
            references: sidx.references,
        })
    }
}

/// Discover the init/index ranges in a raw initialization response
/// and parse its index, `parseStreamByteRanges` plus the segment
/// index parser in one pass. MP4: the init range ends at the
/// `moov` box; a `sidx` before any `moov`, a missing `sidx`, or a
/// box reaching past `raw` is a protocol error (the message names
/// the byte count a truncated box needs, for a probing caller).
/// WebM (EBML magic): the init range ends where the Cues element
/// starts; a Cluster or an unknown-size element before the Cues,
/// or a Cues reaching past `raw`, is a protocol error.
pub fn parse_init_index(raw: &[u8]) -> Result<InitIndex, Error> {
    if raw.len() > MAX_SABR_RESPONSE_BYTES {
        return Err(Error::TooLarge);
    }
    if raw.starts_with(&EBML_HEADER_ID) {
        let (init_range, index_range) = webm_byte_ranges(raw)?;
        return InitIndex::from_ranges(raw, init_range, index_range);
    }
    let mut offset = 0u64;
    let mut init_end: Option<u64> = None;
    let mut boxes = 0usize;
    loop {
        charge_init_element(&mut boxes)?;
        let (size, kind) = mp4_box_header(raw, offset)?;
        let end = offset
            .checked_add(size)
            .ok_or_else(|| Error::Protocol("MP4 box size overflow".into()))?;
        if end > raw.len() as u64 {
            return Err(Error::Protocol(format!(
                "truncated {} box: need {end} bytes, have {}",
                String::from_utf8_lossy(&kind),
                raw.len()
            )));
        }
        match &kind {
            b"moov" => init_end = Some(end - 1),
            b"sidx" => {
                let Some(init_end) = init_end else {
                    return Err(Error::Protocol("sidx box before moov".into()));
                };
                return InitIndex::from_ranges(
                    raw,
                    ByteRange {
                        start: 0,
                        end: init_end,
                    },
                    ByteRange {
                        start: offset,
                        end: end - 1,
                    },
                );
            }
            _ => {}
        }
        offset = end;
        if offset >= raw.len() as u64 {
            return Err(Error::Protocol("no sidx box in the init response".into()));
        }
    }
}

/// One more box/element stepped over by an init-index walk,
/// refused past [`MAX_INIT_INDEX_ELEMENTS`].
fn charge_init_element(walked: &mut usize) -> Result<(), Error> {
    *walked += 1;
    if *walked > MAX_INIT_INDEX_ELEMENTS {
        return Err(Error::Protocol(
            "too many boxes/elements in the init response".into(),
        ));
    }
    Ok(())
}

/// `(size, type)` of the top-level box at `offset`, largesize
/// included. A size of 0 (box runs to end of file) and a size
/// smaller than its own header are invalid here, as in the source:
/// nothing the index needs can follow such a box.
fn mp4_box_header(raw: &[u8], offset: u64) -> Result<(u64, [u8; 4]), Error> {
    let start =
        usize::try_from(offset).map_err(|_| Error::Protocol("MP4 box offset overflow".into()))?;
    let header = raw
        .get(
            start
                ..start
                    .checked_add(8)
                    .ok_or_else(|| Error::Protocol("MP4 box offset overflow".into()))?,
        )
        .ok_or_else(|| Error::Protocol("truncated MP4 box header".into()))?;
    let kind: [u8; 4] = header[4..8].try_into().unwrap();
    let size = u32::from_be_bytes(header[0..4].try_into().unwrap());
    let (size, header_size) = if size == 1 {
        let large = raw
            .get(
                start + 8
                    ..start
                        .checked_add(16)
                        .ok_or_else(|| Error::Protocol("MP4 box offset overflow".into()))?,
            )
            .ok_or_else(|| Error::Protocol("truncated MP4 largesize box header".into()))?;
        (u64::from_be_bytes(large.try_into().unwrap()), 16)
    } else {
        (u64::from(size), 8)
    };
    if size < header_size {
        return Err(Error::Protocol(format!(
            "invalid {} box size {size}",
            String::from_utf8_lossy(&kind)
        )));
    }
    Ok((size, kind))
}

struct Sidx {
    timescale: u32,
    earliest_presentation_time: u64,
    first_offset: u64,
    references: Vec<SidxReference>,
}

/// Parse one whole `sidx` box located at `sidx_offset` in the
/// stream, so reference byte ranges are stream-absolute.
fn parse_sidx(box_bytes: &[u8], sidx_offset: u64) -> Result<Sidx, Error> {
    let (box_size, _) = mp4_box_header(box_bytes, 0)?;
    let header_size = if box_bytes.get(..4) == Some(&[0, 0, 0, 1][..]) {
        16
    } else {
        8
    };
    // Full-box header: version/flags, reference_ID, timescale.
    let mut cursor = header_size;
    let take = |cursor: &mut usize, count: usize| -> Result<&[u8], Error> {
        let slice = box_bytes
            .get(*cursor..*cursor + count)
            .ok_or_else(|| Error::Protocol("truncated sidx box".into()))?;
        *cursor += count;
        Ok(slice)
    };
    let version = take(&mut cursor, 4)?[0];
    let _reference_id = take(&mut cursor, 4)?;
    let timescale = u32::from_be_bytes(take(&mut cursor, 4)?.try_into().unwrap());
    if timescale == 0 {
        return Err(Error::Protocol("sidx timescale is zero".into()));
    }
    // Version 0 stores 32-bit times, any other version 64-bit, as
    // the source parser reads it.
    let width = if version == 0 { 4 } else { 8 };
    let read_time = |cursor: &mut usize| -> Result<u64, Error> {
        let bytes = take(cursor, width)?;
        Ok(bytes
            .iter()
            .fold(0u64, |value, byte| (value << 8) | u64::from(*byte)))
    };
    let earliest_presentation_time = read_time(&mut cursor)?;
    let first_offset = read_time(&mut cursor)?;
    let _reserved = take(&mut cursor, 2)?;
    let reference_count = u16::from_be_bytes(take(&mut cursor, 2)?.try_into().unwrap());
    if reference_count == 0 {
        // An index naming no segment is not a measured index;
        // returning it empty let `apply_to` erase a format's
        // segments and read as success.
        return Err(Error::Protocol("sidx box has no references".into()));
    }
    // Judged before the allocation: a tiny box declaring 65_535
    // references must not reserve the list it cannot fill. Each
    // reference is three 32-bit words.
    if box_bytes.len() - cursor < usize::from(reference_count) * 12 {
        return Err(Error::Protocol("truncated sidx box".into()));
    }

    let mut references = Vec::with_capacity(usize::from(reference_count));
    let mut unscaled_start = u128::from(earliest_presentation_time);
    let mut start_byte = sidx_offset
        .checked_add(box_size)
        .and_then(|byte| byte.checked_add(first_offset))
        .ok_or_else(|| Error::Protocol("sidx first offset overflow".into()))?;
    let to_ms = |unscaled: u128| -> u64 {
        // Math.round((unscaled / timescale) * 1000) in the source.
        let scaled = unscaled * 1000;
        let timescale = u128::from(timescale);
        u64::try_from((scaled + timescale / 2) / timescale).unwrap_or(u64::MAX)
    };
    for index in 0..reference_count {
        let chunk = u32::from_be_bytes(take(&mut cursor, 4)?.try_into().unwrap());
        let duration = u32::from_be_bytes(take(&mut cursor, 4)?.try_into().unwrap());
        let _sap = take(&mut cursor, 4)?;
        if chunk >> 31 == 1 {
            return Err(Error::Protocol(
                "hierarchical sidx references are not supported".into(),
            ));
        }
        let reference_size = u64::from(chunk & 0x7fff_ffff);
        if reference_size == 0 {
            return Err(Error::Protocol("sidx reference size is zero".into()));
        }
        let end_byte = start_byte
            .checked_add(reference_size - 1)
            .ok_or_else(|| Error::Protocol("sidx reference range overflow".into()))?;
        let unscaled_end = unscaled_start + u128::from(duration);
        let (start_ms, end_ms) = (to_ms(unscaled_start), to_ms(unscaled_end));
        // A zero or sub-millisecond duration rounds to a
        // zero-length timeline entry (`d="0"` in the manifest);
        // refuse it like the zero reference size above.
        if end_ms <= start_ms {
            return Err(Error::Protocol(
                "sidx reference duration rounds to zero milliseconds".into(),
            ));
        }
        // Past the safe-integer timeline the bridge cannot name
        // the position exactly, as with a media header start.
        if end_ms > MAX_SAFE_INTEGER as u64 {
            return Err(Error::Protocol(
                "sidx reference time exceeds the safe integer range".into(),
            ));
        }
        references.push(SidxReference {
            sequence_number: u32::from(index) + 1,
            start_byte,
            end_byte,
            start_ms,
            end_ms,
        });
        unscaled_start = unscaled_end;
        // A reference ending at u64::MAX has no next start byte;
        // wrapping (or panicking in debug) would invent one.
        start_byte = end_byte
            .checked_add(1)
            .ok_or_else(|| Error::Protocol("sidx reference range overflow".into()))?;
    }
    Ok(Sidx {
        timescale,
        earliest_presentation_time,
        first_offset,
        references,
    })
}

// EBML element IDs, length-descriptor bits included, as
// `streamByteRanges.js` and `WebmSegmentIndexParser.js` name them.
const EBML_HEADER_ID: [u8; 4] = [0x1a, 0x45, 0xdf, 0xa3];
const EBML_SEGMENT_ID: u64 = 0x1853_8067;
const EBML_INFO_ID: u64 = 0x1549_a966;
const EBML_TIMECODE_SCALE_ID: u64 = 0x002a_d7b1;
const EBML_DURATION_ID: u64 = 0x4489;
const EBML_CUES_ID: [u8; 4] = [0x1c, 0x53, 0xbb, 0x6b];
const EBML_CUES_ID_VALUE: u64 = 0x1c53_bb6b;
const EBML_CLUSTER_ID: u64 = 0x1f43_b675;
const EBML_CUE_POINT_ID: u64 = 0xbb;
const EBML_CUE_TIME_ID: u64 = 0xb3;
const EBML_CUE_TRACK_POSITIONS_ID: u64 = 0xb7;
const EBML_CUE_CLUSTER_POSITION_ID: u64 = 0xf1;

struct EbmlElement<'a> {
    id: u64,
    /// Payload; clamped to the buffer for a partial element, as
    /// `EbmlParser.parseElement` clamps it.
    data: &'a [u8],
    /// Absolute offset of `data` within the slice being parsed.
    data_offset: usize,
    /// Declared payload size, `None` for the unknown-size marker.
    declared_size: Option<u64>,
}

/// One EBML element at `offset`: `(element, next_offset)`. The ID
/// keeps its length-descriptor bits; the size strips them, and an
/// all-ones size is the unknown-size marker.
fn ebml_element(raw: &[u8], offset: usize) -> Result<(EbmlElement<'_>, usize), Error> {
    let vint_len = |at: usize| -> Result<usize, Error> {
        let first = *raw
            .get(at)
            .ok_or_else(|| Error::Protocol("truncated EBML element".into()))?;
        if first == 0 {
            return Err(Error::Protocol("invalid EBML variable-size integer".into()));
        }
        Ok(first.leading_zeros() as usize + 1)
    };
    let id_len = vint_len(offset)?;
    if id_len > 4 {
        return Err(Error::Protocol("EBML element ID wider than 4 bytes".into()));
    }
    let id_bytes = raw
        .get(
            offset
                ..offset
                    .checked_add(id_len)
                    .ok_or_else(|| Error::Protocol("EBML element offset overflow".into()))?,
        )
        .ok_or_else(|| Error::Protocol("truncated EBML element".into()))?;
    let id = id_bytes
        .iter()
        .fold(0u64, |value, byte| (value << 8) | u64::from(*byte));
    let size_at = offset + id_len;
    let size_len = vint_len(size_at)?;
    let size_bytes = raw
        .get(
            size_at
                ..size_at
                    .checked_add(size_len)
                    .ok_or_else(|| Error::Protocol("EBML element offset overflow".into()))?,
        )
        .ok_or_else(|| Error::Protocol("truncated EBML element".into()))?;
    // An 8-byte size vint (the standard unknown-size Segment
    // header is `01 ff ff ff ff ff ff ff`) carries no value bits
    // in its first byte; `0xffu8 >> 8` would overflow the shift.
    let mask = if size_len == 8 { 0 } else { 0xffu8 >> size_len };
    let mut size = u64::from(size_bytes[0] & mask);
    let mut unknown = size == u64::from(mask);
    for byte in &size_bytes[1..] {
        unknown &= *byte == 0xff;
        size = (size << 8) | u64::from(*byte);
    }
    let data_offset = size_at
        .checked_add(size_len)
        .ok_or_else(|| Error::Protocol("EBML element offset overflow".into()))?;
    let available = raw.len().saturating_sub(data_offset);
    let declared_size = if unknown { None } else { Some(size) };
    let data_len = declared_size.map_or(available, |size| {
        usize::try_from(size).unwrap_or(usize::MAX).min(available)
    });
    Ok((
        EbmlElement {
            id,
            data: &raw[data_offset..data_offset + data_len],
            data_offset,
            declared_size,
        },
        data_offset + data_len,
    ))
}

/// An element whose declared size reaches past the buffer it was
/// read from is truncated: `data` is clamped, so reading it as
/// whole would invent the missing tail (a cut CueClusterPosition
/// read as a smaller offset). Unknown size is incomplete too;
/// only the Segment element, whose children are walked in place,
/// may carry it, and its callers never ask here.
fn ebml_complete(element: &EbmlElement<'_>) -> Result<(), Error> {
    if element.declared_size == Some(element.data.len() as u64) {
        Ok(())
    } else {
        Err(Error::Protocol("truncated EBML element".into()))
    }
}

/// `EbmlElement.getUint`: big-endian, at most 8 bytes.
fn ebml_uint(element: &EbmlElement<'_>) -> Result<u64, Error> {
    ebml_complete(element)?;
    if element.data.len() > 8 {
        return Err(Error::Protocol(
            "EBML unsigned integer wider than 8 bytes".into(),
        ));
    }
    Ok(element
        .data
        .iter()
        .fold(0u64, |value, byte| (value << 8) | u64::from(*byte)))
}

/// `EbmlElement.getFloat`: 32- or 64-bit big-endian only.
fn ebml_float(element: &EbmlElement<'_>) -> Result<f64, Error> {
    ebml_complete(element)?;
    match element.data.len() {
        4 => Ok(f64::from(f32::from_be_bytes(
            element.data.try_into().unwrap(),
        ))),
        8 => Ok(f64::from_be_bytes(element.data.try_into().unwrap())),
        _ => Err(Error::Protocol("EBML float is not 4 or 8 bytes".into())),
    }
}

/// `parseWebmByteRanges`: walk the Segment children to the Cues.
/// A Cluster or an unknown-size element first means the Cues are
/// not reachable from the front, which the source reports as no
/// ranges; here that is a protocol error naming the blocker.
fn webm_byte_ranges(raw: &[u8]) -> Result<(ByteRange, ByteRange), Error> {
    let (header, next) = ebml_element(raw, 0)?;
    if header.id != 0x1a45_dfa3 {
        return Err(Error::Protocol("WebM EBML header element missing".into()));
    }
    ebml_complete(&header)?;
    let (segment, _) = ebml_element(raw, next)?;
    if segment.id != EBML_SEGMENT_ID {
        return Err(Error::Protocol("WebM Segment element missing".into()));
    }
    // The Segment usually declares unknown size; its children
    // start at its data, not after it.
    let mut offset = segment.data_offset;
    let mut walked = 0usize;
    loop {
        charge_init_element(&mut walked)?;
        let (element, next) = ebml_element(raw, offset)?;
        if element.id == EBML_CUES_ID_VALUE {
            let Some(size) = element.declared_size else {
                return Err(Error::Protocol("WebM Cues element has unknown size".into()));
            };
            let end = element
                .data_offset
                .checked_add(usize::try_from(size).unwrap_or(usize::MAX))
                .ok_or_else(|| Error::Protocol("WebM Cues size overflow".into()))?;
            if end > raw.len() {
                return Err(Error::Protocol(format!(
                    "truncated Cues element: need {end} bytes, have {}",
                    raw.len()
                )));
            }
            return Ok((
                ByteRange {
                    start: 0,
                    end: offset as u64 - 1,
                },
                ByteRange {
                    start: offset as u64,
                    end: end as u64 - 1,
                },
            ));
        }
        if element.id == EBML_CLUSTER_ID || element.declared_size.is_none() {
            return Err(Error::Protocol(
                "no Cues element before the first WebM Cluster".into(),
            ));
        }
        // A child reaching past the buffer cannot have the Cues
        // after it; its clamped end is not a real next offset.
        ebml_complete(&element)?;
        offset = next;
    }
}

/// `parseWebmContainer` plus `parseInfo`: the Segment data offset
/// within `init_data`, the timecode scale in nanoseconds per tick
/// (default 1 ms), and the duration in ticks.
fn webm_container(init_data: &[u8]) -> Result<(usize, u64, f64), Error> {
    let (header, next) = ebml_element(init_data, 0)?;
    if header.id != 0x1a45_dfa3 {
        return Err(Error::Protocol("WebM EBML header element missing".into()));
    }
    ebml_complete(&header)?;
    let (segment, _) = ebml_element(init_data, next)?;
    if segment.id != EBML_SEGMENT_ID {
        return Err(Error::Protocol("WebM Segment element missing".into()));
    }
    let segment_offset = segment.data_offset;
    let mut offset = segment.data_offset;
    let mut walked = 0usize;
    // Find the Info element among the Segment children; an
    // unknown-size child swallows the rest, as in the source.
    let info = loop {
        if offset >= init_data.len() {
            return Err(Error::Protocol("WebM Info element missing".into()));
        }
        charge_init_element(&mut walked)?;
        let (element, next) = ebml_element(init_data, offset)?;
        if element.id == EBML_INFO_ID {
            ebml_complete(&element)?;
            break element;
        }
        if element.declared_size.is_none() {
            return Err(Error::Protocol("WebM Info element missing".into()));
        }
        ebml_complete(&element)?;
        offset = next;
    };
    let mut timecode_scale_ns = 1_000_000u64;
    let mut duration_ticks: Option<f64> = None;
    let mut offset = 0;
    while offset < info.data.len() {
        charge_init_element(&mut walked)?;
        let (element, next) = ebml_element(info.data, offset)?;
        ebml_complete(&element)?;
        match element.id {
            EBML_TIMECODE_SCALE_ID => timecode_scale_ns = ebml_uint(&element)?,
            EBML_DURATION_ID => duration_ticks = Some(ebml_float(&element)?),
            _ => {}
        }
        offset = next;
    }
    if timecode_scale_ns == 0 {
        return Err(Error::Protocol("WebM timecode scale is zero".into()));
    }
    let duration_ticks = duration_ticks
        .filter(|duration| duration.is_finite() && *duration >= 0.0)
        .ok_or_else(|| Error::Protocol("WebM Duration element missing".into()))?;
    Ok((segment_offset, timecode_scale_ns, duration_ticks))
}

struct WebmCues {
    timescale: u32,
    earliest_presentation_time: u64,
    first_offset: u64,
    references: Vec<SidxReference>,
}

/// `parseWebmSegmentIndex` over the two slices: cue times scaled
/// by the Info timecode scale, cluster positions relative to the
/// Segment data start, each reference ending where the next cue
/// begins and the last at the container duration.
fn parse_webm_cues(
    init_data: &[u8],
    init_start: u64,
    index_data: &[u8],
) -> Result<WebmCues, Error> {
    let (segment_offset, timecode_scale_ns, duration_ticks) = webm_container(init_data)?;
    let segment_offset = init_start
        .checked_add(segment_offset as u64)
        .ok_or_else(|| Error::Protocol("WebM segment offset overflow".into()))?;
    let (cues, _) = ebml_element(index_data, 0)?;
    if cues.id != EBML_CUES_ID_VALUE {
        return Err(Error::Protocol("WebM Cues element missing".into()));
    }
    match cues.declared_size {
        Some(size) if size > cues.data.len() as u64 => {
            return Err(Error::Protocol(format!(
                "truncated Cues element: need {} bytes, have {}",
                (cues.data_offset as u64).saturating_add(size),
                index_data.len()
            )));
        }
        // The range-discovery walk refuses an unknown-size Cues;
        // caller-named ranges must not accept what it rejects,
        // or trailing bytes past the cues read as cue points.
        None => {
            return Err(Error::Protocol("WebM Cues element has unknown size".into()));
        }
        Some(_) => {}
    }
    // (cue time ticks, absolute cluster byte offset) per CuePoint.
    let mut points: Vec<(u64, u64)> = Vec::new();
    let mut offset = 0;
    // Shared with the positions walk below: tiny elements in
    // either loop charge the same element budget.
    let mut walked = 0usize;
    while offset < cues.data.len() {
        charge_init_element(&mut walked)?;
        let (point, next) = ebml_element(cues.data, offset)?;
        offset = next;
        ebml_complete(&point)?;
        if point.id != EBML_CUE_POINT_ID {
            continue;
        }
        let (cue_time, after_time) = ebml_element(point.data, 0)
            .map_err(|_| Error::Protocol("WebM CueTime element missing".into()))?;
        if cue_time.id != EBML_CUE_TIME_ID {
            return Err(Error::Protocol("WebM CueTime element missing".into()));
        }
        ebml_complete(&cue_time)?;
        let (positions, _) = ebml_element(point.data, after_time)
            .map_err(|_| Error::Protocol("WebM CueTrackPositions element missing".into()))?;
        if positions.id != EBML_CUE_TRACK_POSITIONS_ID {
            return Err(Error::Protocol(
                "WebM CueTrackPositions element missing".into(),
            ));
        }
        ebml_complete(&positions)?;
        let mut relative_offset = 0u64;
        let mut inner = 0;
        while inner < positions.data.len() {
            charge_init_element(&mut walked)?;
            let (element, next) = ebml_element(positions.data, inner)?;
            inner = next;
            ebml_complete(&element)?;
            if element.id == EBML_CUE_CLUSTER_POSITION_ID {
                relative_offset = ebml_uint(&element)?;
                break;
            }
        }
        let cluster_offset = segment_offset
            .checked_add(relative_offset)
            .ok_or_else(|| Error::Protocol("WebM cue cluster offset overflow".into()))?;
        if points.len() >= MAX_SEGMENT_REFERENCES {
            return Err(Error::Protocol("too many WebM cue points".into()));
        }
        points.push((ebml_uint(&cue_time)?, cluster_offset));
    }
    if points.is_empty() {
        // As with a reference-less sidx: a Cues element naming no
        // segment is not a measured index.
        return Err(Error::Protocol(
            "WebM Cues element has no cue points".into(),
        ));
    }
    let to_ms = |ticks: f64| -> u64 {
        // Math.round(ticks * timecodeScale * 1000) in the source.
        let ms = ticks * timecode_scale_ns as f64 / 1_000_000.0;
        if ms.is_finite() && ms > 0.0 {
            ms.round().min(u64::MAX as f64) as u64
        } else {
            0
        }
    };
    let mut references = Vec::with_capacity(points.len());
    for (index, &(ticks, start_byte)) in points.iter().enumerate() {
        let (end_ticks, end_byte) = match points.get(index + 1) {
            Some(&(next_ticks, next_byte)) => (
                next_ticks as f64,
                next_byte
                    .checked_sub(1)
                    .filter(|end| *end >= start_byte)
                    .ok_or_else(|| {
                        Error::Protocol("WebM cue cluster positions go backwards".into())
                    })?,
            ),
            None => (duration_ticks, u64::MAX),
        };
        let (start_ms, end_ms) = (to_ms(ticks as f64), to_ms(end_ticks));
        // Duplicate or backwards cue times, and a last cue at or
        // past the container duration, name a zero or negative
        // segment; refuse them like backwards cluster positions.
        if end_ms <= start_ms {
            return Err(Error::Protocol("WebM cue times do not increase".into()));
        }
        if end_ms > MAX_SAFE_INTEGER as u64 {
            return Err(Error::Protocol(
                "WebM cue time exceeds the safe integer range".into(),
            ));
        }
        references.push(SidxReference {
            sequence_number: index as u32 + 1,
            start_byte,
            end_byte,
            start_ms,
            end_ms,
        });
    }
    Ok(WebmCues {
        timescale: (1_000_000_000f64 / timecode_scale_ns as f64)
            .round()
            .clamp(1.0, u32::MAX as f64) as u32,
        earliest_presentation_time: points.first().map_or(0, |&(ticks, _)| ticks),
        first_offset: segment_offset,
        references,
    })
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
#[derive(Clone, PartialEq, Eq)]
pub struct DashManifest {
    pub mpd: String,
    pub server_abr_streaming_url: String,
}

/// Redacted: the session URL carries token query parameters, so
/// `Debug` reports only the manifest length beside it.
impl fmt::Debug for DashManifest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DashManifest")
            .field("mpd_bytes", &self.mpd.len())
            .field("server_abr_streaming_url", &"<redacted>")
            .finish()
    }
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
    // Lengths before the trim scan, as in the bridge request.
    // The session URL rides beside the manifest toward the POST
    // path, so it passes the same allowlist there; the scheme
    // becomes every segment URI, so it must be one URI scheme
    // token, not a path or authority in disguise.
    if server_abr_streaming_url.len() > MAX_SABR_URL_BYTES
        || options.scheme.len() > MAX_MANIFEST_SCHEME_BYTES
        || formats.len() > MAX_MANIFEST_FORMATS
        || validate_sabr_url(server_abr_streaming_url).is_err()
        || !options
            .scheme
            .bytes()
            .next()
            .is_some_and(|byte| byte.is_ascii_alphabetic())
        || !options
            .scheme
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'+' | b'-' | b'.'))
        || options.segment_duration_ms == 0
    {
        return None;
    }
    // Total SegmentTimeline entries across every representation:
    // per-format segment lists are capped, but 1024 formats at that
    // cap would still build a hundred-million-entry MPD. Formats
    // past the budget fall back to the duration template.
    let mut timeline_budget = MAX_MANIFEST_TIMELINE_SEGMENTS;
    let mut seen: HashSet<String> = HashSet::new();
    let mut groups: Vec<(&str, Vec<&SabrFormat>)> = Vec::new();
    for format in formats {
        if !format.is_audio() && !format.mime_type.starts_with("video/") {
            continue;
        }
        // Itag 0 names no format, and an over-long xtags (a
        // hand-built format; received ones cap at the bridge)
        // must not be copied into every manifest string.
        // Control bytes survive `xml_escape` and make the whole
        // MPD unparseable XML; a format carrying them in its mime
        // type or xtags is skipped like an over-long one.
        let control = |text: &str| text.bytes().any(|byte| byte < b' ' || byte == 0x7f);
        if format.format_id.itag <= 0
            || format.mime_type.len() > MAX_MIME_TYPE_BYTES
            || control(&format.mime_type)
            || format
                .format_id
                .xtags
                .as_ref()
                .is_some_and(|xtags| xtags.len() > MAX_XTAGS_BYTES || control(xtags))
        {
            continue;
        }
        let id = format.format_id.to_string_id();
        if !seen.insert(id) {
            continue;
        }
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
            let segment_base = format!(
                "{}:{kind}?formatId={}",
                xml_escape(&options.scheme),
                percent_encode(&id)
            );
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
            // Init/index byte ranges stay on SabrFormat for
            // parse_init_index and the player's segment index, as in
            // the source, where they slice the init response rather
            // than the manifest.
            // Measured segments become a SegmentTimeline (exact
            // $Time$ per segment); otherwise the format's own
            // segmentDurationSec paces the template, falling back
            // to the caller's nominal duration.
            // Only measured segments become a timeline; asking a
            // tiled format for its references would allocate the
            // whole list just to discard it here.
            // Budget checked before segment_references clones the
            // measured list, not after.
            let timeline = (!format.segments.is_empty()
                && format.segments.len() <= timeline_budget)
                .then(|| format.segment_references(options.duration_ms))
                .flatten();
            if let Some(segments) = &timeline {
                timeline_budget -= segments.len();
            }
            match timeline {
                Some(segments) => {
                    mpd.push_str(&format!(
                        "<SegmentTemplate timescale=\"1000\" startNumber=\"{}\" \
                         initialization=\"{segment_base}&amp;init\" \
                         media=\"{segment_base}&amp;sq=$Number$&amp;startTimeMs=$Time$\">\
                         <SegmentTimeline>",
                        segments[0].sequence_number
                    ));
                    let mut index = 0;
                    while index < segments.len() {
                        let segment = segments[index];
                        let duration = segment.end_ms - segment.start_ms;
                        let mut repeat = 0;
                        while index + repeat + 1 < segments.len() {
                            let next = segments[index + repeat + 1];
                            if next.start_ms != segments[index + repeat].end_ms
                                || next.end_ms - next.start_ms != duration
                            {
                                break;
                            }
                            repeat += 1;
                        }
                        mpd.push_str(&format!(
                            "<S t=\"{}\" d=\"{duration}\"{}/>",
                            segment.start_ms,
                            if repeat > 0 {
                                format!(" r=\"{repeat}\"")
                            } else {
                                String::new()
                            }
                        ));
                        index += repeat + 1;
                    }
                    mpd.push_str("</SegmentTimeline></SegmentTemplate>");
                }
                _ => {
                    mpd.push_str(&format!(
                        "<SegmentTemplate timescale=\"1000\" duration=\"{}\" startNumber=\"{}\" \
                         initialization=\"{segment_base}&amp;init\" \
                         media=\"{segment_base}&amp;sq=$Number$&amp;startTimeMs=$Time$\"/>",
                        format
                            .nominal_segment_duration_ms()
                            .unwrap_or(options.segment_duration_ms),
                        options.start_number
                    ));
                }
            }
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

/// Inverse of [`read_ump_varint`], for building UMP parts. The
/// five-byte form carries 32 bits, so a larger value saturates
/// instead of wrapping onto a small part type or size (a wrapped
/// `2^32 + 21` would frame a MEDIA part the caller never named).
pub fn write_ump_varint(out: &mut Vec<u8>, value: u64) {
    let value = value.min(u64::from(u32::MAX));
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
    /// The 8 wire bytes, for the cuepoint doubles.
    Fixed64(&'a [u8]),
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
        // A truncated or overflowing varint is corruption, not a
        // clean end: returning `None` here let a media header cut
        // mid-field decode as if it were whole.
        let Some(tag) = self.take_varint() else {
            return Some(Err(()));
        };
        // Field numbers are 29 bits; a wider tag must not truncate
        // into aliasing a real field (e.g. the redirect URL).
        let number = u32::try_from(tag >> 3)
            .ok()
            .filter(|n| (1..=536_870_911).contains(n));
        let Some(number) = number else {
            return Some(Err(()));
        };
        let value = match tag & 7 {
            0 => match self.take_varint() {
                Some(value) => ProtoValue::Varint(value),
                None => return Some(Err(())),
            },
            2 => {
                let Some(length) = self
                    .take_varint()
                    .and_then(|length| usize::try_from(length).ok())
                else {
                    return Some(Err(()));
                };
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
                let (bytes, tail) = self.rest.split_at(8);
                self.rest = tail;
                ProtoValue::Fixed64(bytes)
            }
            _ => return Some(Err(())),
        };
        Some(Ok((number, value)))
    }
}

// Both take the last occurrence of the field, as protobuf
// singular fields are last-one-wins when a merged message carries
// one twice. A malformed field anywhere discards the value: a
// failed decodePart skips the part whole in the source, and
// keeping the prefix before the corruption could surface a
// redirect, cookie, or context the sender never framed whole.
/// A proto `int32` on the wire: sign-extended to 64 bits when
/// negative, so decode through `i64` and reject anything that
/// does not fit instead of wrapping (`2^32 + 137` must not alias
/// itag 137, nor `2^32 + 3` protection status 3).
fn proto_i32(value: u64) -> Option<i32> {
    i32::try_from(value as i64).ok()
}

fn proto_varint_field(bytes: &[u8], wanted: u32) -> Option<u64> {
    let mut found = None;
    for field in ProtoFields::new(bytes) {
        match field {
            Ok((number, ProtoValue::Varint(value))) if number == wanted => found = Some(value),
            // The wanted field with a foreign wire type malforms
            // the message; it does not keep the earlier value.
            Ok((number, _)) if number == wanted => return None,
            Ok(_) => {}
            Err(()) => return None,
        }
    }
    found
}

fn proto_bytes_field(bytes: &[u8], wanted: u32) -> Option<&[u8]> {
    let mut found = None;
    for field in ProtoFields::new(bytes) {
        match field {
            Ok((number, ProtoValue::Bytes(value))) if number == wanted => found = Some(value),
            Ok((number, _)) if number == wanted => return None,
            Ok(_) => {}
            Err(()) => return None,
        }
    }
    found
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
        // Itag 0 is the unset default, not a format: the string
        // form refuses it, and a hand-built wanted 0 does not
        // match the empty FormatId message a header can carry.
        assert_eq!(FormatId::parse("0-0-"), None);
        assert!(!FormatId::new(0).matches_received(Some(&FormatId::new(0))));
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

        // Past the 32 bits the five-byte form carries, writing
        // saturates instead of wrapping onto a small part type.
        let mut encoded = Vec::new();
        write_ump_varint(&mut encoded, (1u64 << 32) + part_id::MEDIA);
        assert_eq!(
            read_ump_varint(&encoded),
            Some((u64::from(u32::MAX), encoded.len()))
        );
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
        // Session parts after MEDIA_END still belong to the
        // answer, even a redirect.
        let mut redirect = Vec::new();
        put_bytes_field(
            &mut redirect,
            1,
            b"https://rr1---sn-abc.googlevideo.com/late",
        );
        body.extend(part(part_id::SABR_REDIRECT, &redirect));

        let parsed = parse_ump_response(&body, &wanted()).unwrap();
        let media = parsed.media.unwrap();
        assert_eq!(media.data, b"audio");
        assert_eq!(media.sequence_number, 2);
        assert_eq!(media.start_ms, 10_000);
        assert_eq!(media.duration_ms, Some(5_000));
        assert_eq!(
            parsed.redirect_url.as_deref(),
            Some("https://rr1---sn-abc.googlevideo.com/late")
        );
    }

    #[test]
    fn session_parts_after_media_end_are_not_dropped() {
        // The policy cookie and the attestation-pending status
        // can ride after the segment they belong to; stopping
        // the parse at MEDIA_END dropped both, so the next
        // request echoed the stale cookie and no fresh token
        // was minted before SABR withheld media. Media after
        // the end marker still must not join the segment.
        let mut body = media_header(1, &wanted().format_id, 2, false, Some(5));
        body.extend(media_part(part_id::MEDIA, 1, b"audio"));
        body.extend(media_part(part_id::MEDIA_END, 1, b""));
        body.extend(media_part(part_id::MEDIA, 1, b"extra"));
        let mut policy = Vec::new();
        put_varint_field(&mut policy, 4, 250);
        put_bytes_field(&mut policy, 7, b"cookie-bytes");
        body.extend(part(part_id::NEXT_REQUEST_POLICY, &policy));
        let mut protection = Vec::new();
        put_varint_field(&mut protection, 1, 2);
        body.extend(part(part_id::STREAM_PROTECTION_STATUS, &protection));

        let parsed = parse_ump_response(&body, &wanted()).unwrap();
        assert_eq!(parsed.media.unwrap().data, b"audio");
        assert_eq!(parsed.segment_error, None);
        assert_eq!(parsed.stream_protection_status, Some(2));
        let policy = parsed.next_request_policy.unwrap();
        assert_eq!(policy.backoff_time_ms, 250);
        assert_eq!(
            policy.playback_cookie.as_deref(),
            Some(&b"cookie-bytes"[..])
        );
    }

    #[test]
    fn neighbor_header_is_recorded_beside_the_wanted_segment() {
        // SABR answers the requested live time with the segment
        // containing it: a same-format header for another
        // sequence is the neighbor the caller re-targets from,
        // kept even when the wanted segment follows in the same
        // answer, and its media is never delivered as the wanted
        // segment's.
        let mut body = Vec::new();
        body.extend(media_header(1, &wanted().format_id, 1, false, Some(3)));
        body.extend(media_part(part_id::MEDIA, 1, b"old"));
        body.extend(media_part(part_id::MEDIA_END, 1, b""));
        body.extend(media_header(2, &wanted().format_id, 2, false, Some(5)));
        body.extend(media_part(part_id::MEDIA, 2, b"audio"));
        body.extend(media_part(part_id::MEDIA_END, 2, b""));

        let parsed = parse_ump_response(&body, &wanted()).unwrap();
        assert_eq!(
            parsed.neighbor_segment,
            Some(NeighborSegment {
                sequence_number: 1,
                start_ms: 10_000,
            })
        );
        assert_eq!(parsed.media.unwrap().data, b"audio");

        // An init ask and a live lookup (no sequence named)
        // record no neighbor: the first selects its header, the
        // second accepts whichever segment the server places.
        let mut init_wanted = wanted();
        init_wanted.is_initialization = true;
        let parsed = parse_ump_response(&body, &init_wanted).unwrap();
        assert_eq!(parsed.neighbor_segment, None);
        let mut lookup = wanted();
        lookup.sequence_number = None;
        let parsed = parse_ump_response(&body, &lookup).unwrap();
        assert_eq!(parsed.neighbor_segment, None);
        assert_eq!(parsed.media.unwrap().sequence_number, 1);
    }

    #[test]
    fn parse_without_media_data_keeps_presence_and_validation() {
        // The UMP host returns the raw body and only checks the
        // segment is there: the no-copy parse reports presence
        // and header fields with empty data, and still judges
        // the declared length and completeness from the counted
        // bytes it did not retain.
        let mut body = Vec::new();
        body.extend(media_header(2, &wanted().format_id, 2, false, Some(5)));
        body.extend(media_part(part_id::MEDIA, 2, b"aud"));
        body.extend(media_part(part_id::MEDIA, 2, b"io"));
        body.extend(media_part(part_id::MEDIA_END, 2, b""));
        let parsed = parse_ump_response_without_media_data(&body, &wanted()).unwrap();
        let media = parsed.media.unwrap();
        assert!(media.data.is_empty());
        assert_eq!(media.sequence_number, 2);
        assert_eq!(media.start_ms, 10_000);

        // Short of the declared length at MEDIA_END, and cut
        // short without one: both still record the segment error
        // without the copy.
        let mut short = Vec::new();
        short.extend(media_header(2, &wanted().format_id, 2, false, Some(5)));
        short.extend(media_part(part_id::MEDIA, 2, b"aud"));
        let parsed = parse_ump_response_without_media_data(&short, &wanted()).unwrap();
        assert_eq!(parsed.media, None);
        assert_eq!(parsed.segment_error, Some(Error::IncompleteSegment));
        short.extend(media_part(part_id::MEDIA_END, 2, b""));
        let parsed = parse_ump_response_without_media_data(&short, &wanted()).unwrap();
        assert_eq!(parsed.media, None);
        assert!(matches!(parsed.segment_error, Some(Error::Protocol(_))));
    }

    #[test]
    fn complete_empty_segment_is_terminal_not_a_handshake() {
        // MEDIA_END with no media bytes, declared or not: the
        // segment is unusable, recorded like a mismatch, so the
        // UMP host stops instead of re-POSTing to its attempt cap.
        for declared in [Some(0), None] {
            let mut body = media_header(2, &wanted().format_id, 2, false, declared);
            body.extend(media_part(part_id::MEDIA_END, 2, b""));
            let parsed = parse_ump_response(&body, &wanted()).unwrap();
            assert_eq!(parsed.media, None);
            assert!(matches!(
                parsed.segment_error,
                Some(Error::Protocol(message)) if message.contains("empty")
            ));
        }
        // Media that arrived before its header was dropped; the
        // header and end marker after it still close empty.
        let mut body = media_part(part_id::MEDIA, 2, b"early");
        body.extend(media_header(2, &wanted().format_id, 2, false, None));
        body.extend(media_part(part_id::MEDIA_END, 2, b""));
        let parsed = parse_ump_response(&body, &wanted()).unwrap();
        assert_eq!(parsed.media, None);
        assert!(parsed.segment_error.is_some());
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
        put_bytes_field(
            &mut redirect,
            1,
            b"https://rr1---sn-abc.googlevideo.com/videoplayback?sabr=2",
        );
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

        let mut session =
            SabrSession::new("https://rr1---sn-abc.googlevideo.com/videoplayback?sabr=1");
        session.apply(&parsed);
        assert_eq!(
            session.url,
            "https://rr1---sn-abc.googlevideo.com/videoplayback?sabr=2"
        );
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
    fn context_sending_policy_starts_stops_and_discards_in_part_order() {
        fn update(context_type: i64, value: &[u8], send_by_default: bool) -> Vec<u8> {
            let mut payload = Vec::new();
            put_varint_field(&mut payload, 1, context_type as u64);
            put_bytes_field(&mut payload, 3, value);
            put_varint_field(&mut payload, 4, u64::from(send_by_default));
            part(part_id::SABR_CONTEXT_UPDATE, &payload)
        }

        let mut body = Vec::new();
        body.extend(update(5, b"five", false));
        body.extend(update(6, b"six", true));
        body.extend(update(7, b"seven-old", true));
        body.extend(update(9, b"nine", true));
        // start 5 (twice), stop 6 and an unknown type, discard 7
        // and 9. Start is packed, stop/discard unpacked: both
        // encodings of the repeated int32 lists must read alike.
        let mut policy = Vec::new();
        put_bytes_field(&mut policy, 1, &[5, 5]);
        put_varint_field(&mut policy, 2, 6);
        put_varint_field(&mut policy, 2, 42);
        put_varint_field(&mut policy, 3, 7);
        put_varint_field(&mut policy, 3, 9);
        body.extend(part(part_id::SABR_CONTEXT_SENDING_POLICY, &policy));
        // Discard kept type 7 active, so its next update is sent
        // even without send_by_default. Type 9 was discarded after
        // its update in the same response, so it is gone entirely.
        body.extend(update(7, b"seven-new", false));

        let parsed = parse_ump_response(&body, &wanted()).unwrap();
        assert!(parsed.other_part_types.is_empty());
        assert_eq!(
            parsed.context_events[4],
            SabrContextEvent::SendingPolicy(SabrContextSendingPolicy {
                start: vec![5, 5],
                stop: vec![6, 42],
                discard: vec![7, 9],
            })
        );

        let mut session =
            SabrSession::new("https://rr1---sn-abc.googlevideo.com/videoplayback?sabr=1");
        session.apply(&parsed);
        let (send, unsent) = session.request_contexts();
        assert_eq!(
            send,
            vec![
                SabrContext {
                    context_type: 5,
                    value: b"five".to_vec()
                },
                SabrContext {
                    context_type: 7,
                    value: b"seven-new".to_vec()
                },
            ]
        );
        assert_eq!(unsent, vec![6]);
    }

    #[test]
    fn live_metadata_head_decodes_without_media() {
        // The bridge test's liveMetadata fixture: head sequence
        // 100 at 594000 ms, seekable ticks at timescale 1000.
        let mut payload = Vec::new();
        put_varint_field(&mut payload, 3, 100);
        put_varint_field(&mut payload, 4, 594_000);
        put_varint_field(&mut payload, 12, 534_000);
        put_varint_field(&mut payload, 13, 1_000);
        put_varint_field(&mut payload, 14, 582_000);
        put_varint_field(&mut payload, 15, 1_000);
        let body = part(part_id::LIVE_METADATA, &payload);

        // No media segment at all: the head is the answer.
        let parsed = parse_ump_response(&body, &wanted()).unwrap();
        assert_eq!(parsed.media, None);
        assert_eq!(parsed.live_metadata.as_deref(), Some(&payload[..]));
        assert_eq!(
            parsed.live_head,
            Some(SabrLiveHead {
                sequence_number: 100,
                time_ms: 594_000,
                min_seekable_time_ms: 534_000.0,
                max_seekable_time_ms: 582_000.0,
            })
        );

        // A head naming no usable sequence is no head, and a later
        // junk part does not erase the usable one before it.
        let mut junk = Vec::new();
        put_varint_field(&mut junk, 3, 0);
        put_varint_field(&mut junk, 4, 594_000);
        let parsed = parse_ump_response(&part(part_id::LIVE_METADATA, &junk), &wanted()).unwrap();
        assert_eq!(parsed.live_head, None);
        let mut both = body.clone();
        both.extend(part(part_id::LIVE_METADATA, &junk));
        let parsed = parse_ump_response(&both, &wanted()).unwrap();
        assert_eq!(parsed.live_head.unwrap().sequence_number, 100);
        // The raw payload kept for the bridge is the usable one
        // the head was decoded from, not the later junk part.
        assert_eq!(parsed.live_metadata.as_deref(), Some(&payload[..]));

        // A negative head time is no head; negative seekable
        // ticks and an inverted seekable window fall back to the
        // head time instead of driving window math negative.
        let mut negative = Vec::new();
        put_varint_field(&mut negative, 3, 100);
        put_varint_field(&mut negative, 4, (-1i64) as u64);
        let parsed =
            parse_ump_response(&part(part_id::LIVE_METADATA, &negative), &wanted()).unwrap();
        assert_eq!(parsed.live_head, None);
        let mut inverted = Vec::new();
        put_varint_field(&mut inverted, 3, 100);
        put_varint_field(&mut inverted, 4, 594_000);
        put_varint_field(&mut inverted, 12, (-60_000i64) as u64);
        put_varint_field(&mut inverted, 13, 1_000);
        put_varint_field(&mut inverted, 14, 582_000);
        put_varint_field(&mut inverted, 15, 1_000);
        let head = parse_ump_response(&part(part_id::LIVE_METADATA, &inverted), &wanted())
            .unwrap()
            .live_head
            .unwrap();
        assert_eq!(head.min_seekable_time_ms, 594_000.0);
        assert_eq!(head.max_seekable_time_ms, 594_000.0);

        // Edge media cut short after the head is dropped, not an
        // IncompleteSegment error swallowing the head; the same
        // for edge media that ends short of its declared length.
        let mut cut = body.clone();
        cut.extend(media_header(1, &wanted().format_id, 2, false, Some(5)));
        cut.extend(media_part(part_id::MEDIA, 1, b"aud"));
        let parsed = parse_ump_response(&cut, &wanted()).unwrap();
        assert_eq!(parsed.media, None);
        assert_eq!(parsed.segment_error, Some(Error::IncompleteSegment));
        assert_eq!(parsed.live_head.unwrap().sequence_number, 100);
        cut.extend(media_part(part_id::MEDIA_END, 1, b""));
        let parsed = parse_ump_response(&cut, &wanted()).unwrap();
        assert_eq!(parsed.media, None);
        assert!(matches!(parsed.segment_error, Some(Error::Protocol(_))));
        assert_eq!(parsed.live_head.unwrap().sequence_number, 100);
    }

    #[test]
    fn incomplete_and_mismatched_segments_are_recorded_not_returned() {
        // Recorded like a SABR_ERROR, not returned as the parse
        // error: a reload, live head, refused token, or session
        // state in the same answer outranks or survives the
        // unusable segment in the source, so none may be
        // swallowed by it.
        let mut body = media_header(1, &wanted().format_id, 2, false, Some(5));
        body.extend(media_part(part_id::MEDIA, 1, b"aud"));
        let parsed = parse_ump_response(&body, &wanted()).unwrap();
        assert_eq!(parsed.media, None);
        assert_eq!(parsed.segment_error, Some(Error::IncompleteSegment));

        body.extend(media_part(part_id::MEDIA_END, 1, b""));
        let parsed = parse_ump_response(&body, &wanted()).unwrap();
        assert_eq!(parsed.media, None);
        assert!(matches!(
            parsed.segment_error,
            Some(Error::Protocol(message)) if message.contains("expected 5, received 3")
        ));

        // Media past the declared length is not copied as it
        // arrives: a header naming 3 bytes must not buffer a
        // whole response first. The excess is still counted for
        // the mismatch at MEDIA_END, and parts after it (here a
        // reload) still land.
        let mut params = Vec::new();
        put_bytes_field(&mut params, 1, b"token");
        let mut reload = Vec::new();
        put_bytes_field(&mut reload, 1, &params);
        let mut body = media_header(1, &wanted().format_id, 2, false, Some(3));
        body.extend(media_part(part_id::MEDIA, 1, b"audio"));
        body.extend(part(part_id::RELOAD_PLAYER_RESPONSE, &reload));
        body.extend(media_part(part_id::MEDIA_END, 1, b""));
        let parsed = parse_ump_response(&body, &wanted()).unwrap();
        assert_eq!(parsed.media, None);
        assert!(parsed.reload_player);
        assert!(matches!(
            parsed.segment_error,
            Some(Error::Protocol(message)) if message.contains("expected 3, received 5")
        ));

        // Partial media beside a reload or a refused token: both
        // signals survive, and fetch reports the refused token
        // over the incomplete segment, as in the source.
        let mut body = media_header(1, &wanted().format_id, 2, false, Some(5));
        body.extend(media_part(part_id::MEDIA, 1, b"aud"));
        body.extend(part(part_id::RELOAD_PLAYER_RESPONSE, &reload));
        let parsed = parse_ump_response(&body, &wanted()).unwrap();
        assert!(parsed.reload_player);
        assert_eq!(parsed.segment_error, Some(Error::IncompleteSegment));

        let mut protection = Vec::new();
        put_varint_field(&mut protection, 1, 3);
        let mut body = part(part_id::STREAM_PROTECTION_STATUS, &protection);
        body.extend(media_header(1, &wanted().format_id, 2, false, Some(5)));
        body.extend(media_part(part_id::MEDIA, 1, b"aud"));
        let fake = FakeTransport {
            response: BytesResponse { status: 200, body },
            seen: RefCell::new(Vec::new()),
        };
        assert_eq!(
            fetch_segment(&fake, &request(), &wanted()),
            Err(Error::InvalidPoToken)
        );

        // Session state beside a mismatched segment survives for
        // the caller to apply before reporting it.
        let mut policy = Vec::new();
        put_bytes_field(&mut policy, 7, b"cookie-bytes");
        let mut body = part(part_id::NEXT_REQUEST_POLICY, &policy);
        body.extend(media_header(1, &wanted().format_id, 2, false, Some(5)));
        body.extend(media_part(part_id::MEDIA, 1, b"aud"));
        body.extend(media_part(part_id::MEDIA_END, 1, b""));
        let parsed = parse_ump_response(&body, &wanted()).unwrap();
        assert!(parsed.segment_error.is_some());
        let mut session =
            SabrSession::new("https://rr1---sn-abc.googlevideo.com/videoplayback?sabr=1");
        session.apply(&parsed);
        assert_eq!(
            session.playback_cookie.as_deref(),
            Some(&b"cookie-bytes"[..])
        );

        // Framing corruption still fails the parse whole.
        assert!(matches!(
            parse_ump_response(&[20, 10, 1], &wanted()),
            Err(Error::Protocol(_))
        ));
    }

    #[test]
    fn malformed_media_frames_do_not_kill_the_segment() {
        // Empty and varint-truncated MEDIA/MEDIA_END parts name no
        // header: skipped (and charged) like the other malformed
        // parts, not fatal to a segment the rest of the response
        // still carries whole.
        let mut body = media_header(1, &wanted().format_id, 2, false, Some(3));
        body.extend(part(part_id::MEDIA, &[]));
        body.extend(part(part_id::MEDIA, &[0x80]));
        body.extend(part(part_id::MEDIA_END, &[]));
        body.extend(media_part(part_id::MEDIA, 1, b"aud"));
        body.extend(media_part(part_id::MEDIA_END, 1, b""));
        let parsed = parse_ump_response(&body, &wanted()).unwrap();
        assert_eq!(parsed.media.unwrap().data, b"aud");

        // A malformed end marker alone completes nothing: the
        // segment stays honestly incomplete.
        let mut body = media_header(1, &wanted().format_id, 2, false, Some(3));
        body.extend(media_part(part_id::MEDIA, 1, b"aud"));
        body.extend(part(part_id::MEDIA_END, &[0x80]));
        let parsed = parse_ump_response(&body, &wanted()).unwrap();
        assert_eq!(parsed.media, None);
        assert_eq!(parsed.segment_error, Some(Error::IncompleteSegment));
    }

    #[test]
    fn duplicate_selected_header_id_makes_the_segment_unusable() {
        // The bridge keys extracted segments by header id, so a
        // second MEDIA_HEADER reusing the selected id moves the
        // following chunks onto the new header: here it would
        // deliver the 2-byte tail as the whole segment. The
        // parser must record the segment unusable instead of
        // reporting it whole, and a reload in the same answer
        // still outranks that error.
        let mut body = media_header(2, &wanted().format_id, 2, false, Some(5));
        body.extend(media_part(part_id::MEDIA, 2, b"aud"));
        body.extend(media_header(2, &wanted().format_id, 2, false, Some(2)));
        body.extend(part(part_id::RELOAD_PLAYER_RESPONSE, &[]));
        body.extend(media_part(part_id::MEDIA, 2, b"io"));
        body.extend(media_part(part_id::MEDIA_END, 2, b""));
        let parsed = parse_ump_response(&body, &wanted()).unwrap();
        assert_eq!(parsed.media, None);
        assert!(matches!(
            parsed.segment_error,
            Some(Error::Protocol(message)) if message.contains("duplicate")
        ));
        assert!(parsed.reload_player);

        // Same id under another format: the wanted segment's
        // chunks land on that header in the bridge and never
        // extract, so it is unusable the same way.
        let mut body = media_header(2, &wanted().format_id, 2, false, Some(5));
        body.extend(media_header(2, &FormatId::new(137), 2, false, Some(5)));
        body.extend(media_part(part_id::MEDIA, 2, b"audio"));
        body.extend(media_part(part_id::MEDIA_END, 2, b""));
        let parsed = parse_ump_response(&body, &wanted()).unwrap();
        assert_eq!(parsed.media, None);
        assert!(parsed.segment_error.is_some());

        // A header under a different id riding along (the other
        // kind) does not disturb the selected segment.
        let mut body = media_header(2, &wanted().format_id, 2, false, Some(5));
        body.extend(media_header(3, &FormatId::new(137), 2, false, Some(3)));
        body.extend(media_part(part_id::MEDIA, 2, b"audio"));
        body.extend(media_part(part_id::MEDIA_END, 2, b""));
        let parsed = parse_ump_response(&body, &wanted()).unwrap();
        assert_eq!(parsed.media.unwrap().data, b"audio");
        assert_eq!(parsed.segment_error, None);
    }

    #[test]
    fn absent_header_id_does_not_alias_id_zero() {
        // The bridge keys the extracted segment by the header id
        // it read, null when field 1 is absent, so no MEDIA frame
        // can land on such a segment there. Reading the absent
        // id as 0 here let id-0 chunks complete a segment the
        // bridge extraction never finds, and the host returned
        // the raw answer as a delivered segment. Recorded like
        // the other unusable-segment errors, so a reload in the
        // same answer still outranks it.
        let header_without_id = |format_id: &FormatId| {
            let mut payload = Vec::new();
            put_varint_field(&mut payload, 9, 2);
            put_varint_field(&mut payload, 11, 10_000);
            put_varint_field(&mut payload, 12, 5_000);
            put_bytes_field(&mut payload, 13, &format_id.encode());
            put_varint_field(&mut payload, 14, 5);
            part(part_id::MEDIA_HEADER, &payload)
        };
        let mut body = header_without_id(&wanted().format_id);
        body.extend(part(part_id::RELOAD_PLAYER_RESPONSE, &[]));
        body.extend(media_part(part_id::MEDIA, 0, b"audio"));
        body.extend(media_part(part_id::MEDIA_END, 0, b""));
        let parsed = parse_ump_response(&body, &wanted()).unwrap();
        assert_eq!(parsed.media, None);
        assert!(matches!(
            parsed.segment_error,
            Some(Error::Protocol(message)) if message.contains("header id")
        ));
        assert!(parsed.reload_player);

        // An explicit id 0 is a real id both parsers key alike.
        let mut body = media_header(0, &wanted().format_id, 2, false, Some(5));
        body.extend(media_part(part_id::MEDIA, 0, b"audio"));
        body.extend(media_part(part_id::MEDIA_END, 0, b""));
        let parsed = parse_ump_response(&body, &wanted()).unwrap();
        assert_eq!(parsed.media.unwrap().data, b"audio");
        assert_eq!(parsed.segment_error, None);

        // A later header with no id does not reuse the selected
        // explicit 0 either: in the bridge it keys under null
        // and the selected segment's chunks still land on it.
        let mut body = media_header(0, &wanted().format_id, 2, false, Some(5));
        body.extend(header_without_id(&FormatId::new(137)));
        body.extend(media_part(part_id::MEDIA, 0, b"audio"));
        body.extend(media_part(part_id::MEDIA_END, 0, b""));
        let parsed = parse_ump_response(&body, &wanted()).unwrap();
        assert_eq!(parsed.media.unwrap().data, b"audio");
        assert_eq!(parsed.segment_error, None);
    }

    #[test]
    fn duplicate_message_fields_merge_like_a_generated_parser() {
        // A repeated singular message field merges subfield by
        // subfield in protobuf; replacing it whole dropped an
        // xtags the first FormatId occurrence carried and read
        // the header as the wanted format the merged identity
        // (xtags and all) is not.
        let header_with_formats = |formats: &[Vec<u8>]| {
            let mut header = Vec::new();
            put_varint_field(&mut header, 1, 1);
            put_varint_field(&mut header, 9, 2);
            put_varint_field(&mut header, 11, 10_000);
            for format in formats {
                put_bytes_field(&mut header, 13, format);
            }
            put_varint_field(&mut header, 14, 3);
            let mut body = part(part_id::MEDIA_HEADER, &header);
            body.extend(media_part(part_id::MEDIA, 1, b"abc"));
            body.extend(media_part(part_id::MEDIA_END, 1, b""));
            body
        };
        let mut xtags_only = Vec::new();
        put_bytes_field(&mut xtags_only, 3, b"evil");
        let mut itag_only = Vec::new();
        put_varint_field(&mut itag_only, 1, 251);
        let mut modified_only = Vec::new();
        put_varint_field(&mut modified_only, 2, 123);
        let mut identity = Vec::new();
        put_varint_field(&mut identity, 1, 251);
        put_varint_field(&mut identity, 2, 123);
        // Merged xtags keep the header from naming the wanted
        // format; split itag/lastModified occurrences merge into
        // it; a malformed occurrence poisons either order.
        let mut malformed = Vec::new();
        put_bytes_field(&mut malformed, 3, &vec![b'x'; MAX_XTAGS_BYTES + 1]);
        for (formats, delivers) in [
            (vec![xtags_only.clone(), identity.clone()], false),
            (vec![itag_only, modified_only], true),
            (vec![identity.clone(), malformed.clone()], false),
            (vec![malformed, identity], false),
        ] {
            let parsed = parse_ump_response(&header_with_formats(&formats), &wanted()).unwrap();
            assert_eq!(parsed.media.is_some(), delivers, "{formats:?}");
        }

        // Same merge for a cuepoint entry's cuepoint/time-range
        // messages: identifier and duration from the first
        // occurrence, playhead and timescale from the second.
        let mut cuepoint = Vec::new();
        put_proto_varint(&mut cuepoint, (3 << 3) | 1);
        cuepoint.extend_from_slice(&30.0f64.to_le_bytes());
        put_bytes_field(&mut cuepoint, 6, b"break-1");
        let mut cuepoint_tail = Vec::new();
        put_proto_varint(&mut cuepoint_tail, (4 << 3) | 1);
        cuepoint_tail.extend_from_slice(&5.0f64.to_le_bytes());
        let mut range = Vec::new();
        put_varint_field(&mut range, 1, 65_000);
        let mut range_tail = Vec::new();
        put_varint_field(&mut range_tail, 3, 1000);
        let mut entry = Vec::new();
        put_bytes_field(&mut entry, 1, &cuepoint);
        put_bytes_field(&mut entry, 1, &cuepoint_tail);
        put_bytes_field(&mut entry, 4, &range);
        put_bytes_field(&mut entry, 4, &range_tail);
        let mut list = Vec::new();
        put_bytes_field(&mut list, 1, &entry);
        let parsed = parse_ump_response(&part(part_id::CUEPOINT_LIST, &list), &wanted()).unwrap();
        assert_eq!(
            parsed.cuepoints,
            vec![SabrCuepoint {
                identifier: "break-1".to_owned(),
                start_time_ms: 60_000,
                duration_ms: 30_000,
            }]
        );

        // And for reload params: the last token present stands.
        let reload_with_tokens = |tokens: &[&[u8]]| {
            let mut payload = Vec::new();
            for token in tokens {
                let mut params = Vec::new();
                put_bytes_field(&mut params, 1, token);
                put_bytes_field(&mut payload, 1, &params);
            }
            parse_ump_response(&part(part_id::RELOAD_PLAYER_RESPONSE, &payload), &wanted())
                .unwrap()
                .reload_player
        };
        assert!(reload_with_tokens(&[&[0xff], b"token"]));
        assert!(!reload_with_tokens(&[b"token", &[0xff]]));
    }

    #[test]
    fn media_before_its_header_makes_the_segment_unusable() {
        // Chunks (or an end marker) for an id sent before the
        // header that selects it: this parser dropped them, the
        // bridge keys segments by header id and may not, so the
        // segment the two would extract disagrees. Recorded
        // terminal like a duplicate header id, and a reload in
        // the same answer still outranks it.
        for early in [
            media_part(part_id::MEDIA, 2, b"old"),
            media_part(part_id::MEDIA_END, 2, b""),
        ] {
            let mut body = early;
            body.extend(media_header(2, &wanted().format_id, 2, false, Some(5)));
            body.extend(part(part_id::RELOAD_PLAYER_RESPONSE, &[]));
            body.extend(media_part(part_id::MEDIA, 2, b"audio"));
            body.extend(media_part(part_id::MEDIA_END, 2, b""));
            let parsed = parse_ump_response(&body, &wanted()).unwrap();
            assert_eq!(parsed.media, None);
            assert!(matches!(
                parsed.segment_error,
                Some(Error::Protocol(message)) if message.contains("before its MEDIA_HEADER")
            ));
            assert!(parsed.reload_player);
        }

        // The same id first defining another format, its chunks,
        // then redefined as the wanted format: the early chunks
        // taint it the same way.
        let mut body = media_header(2, &FormatId::new(137), 2, false, Some(3));
        body.extend(media_part(part_id::MEDIA, 2, b"vid"));
        body.extend(media_header(2, &wanted().format_id, 2, false, Some(5)));
        body.extend(media_part(part_id::MEDIA, 2, b"audio"));
        body.extend(media_part(part_id::MEDIA_END, 2, b""));
        let parsed = parse_ump_response(&body, &wanted()).unwrap();
        assert_eq!(parsed.media, None);
        assert!(parsed.segment_error.is_some());

        // Early media under a different id (the other kind
        // riding along) does not disturb the selected segment.
        let mut body = media_part(part_id::MEDIA, 1, b"vid");
        body.extend(media_header(2, &wanted().format_id, 2, false, Some(5)));
        body.extend(media_part(part_id::MEDIA, 2, b"audio"));
        body.extend(media_part(part_id::MEDIA_END, 2, b""));
        let parsed = parse_ump_response(&body, &wanted()).unwrap();
        assert_eq!(parsed.media.unwrap().data, b"audio");
        assert_eq!(parsed.segment_error, None);
    }

    #[test]
    fn media_end_with_trailing_bytes_completes_nothing() {
        // The MEDIA_END payload is the header id alone; a marker
        // carrying extra bytes is not the marker the sender
        // framed, so the segment stays honestly incomplete
        // instead of completing on a prefix of the payload.
        let mut body = media_header(2, &wanted().format_id, 2, false, Some(5));
        body.extend(media_part(part_id::MEDIA, 2, b"audio"));
        body.extend(media_part(part_id::MEDIA_END, 2, b"junk"));
        let parsed = parse_ump_response(&body, &wanted()).unwrap();
        assert_eq!(parsed.media, None);
        assert_eq!(parsed.segment_error, Some(Error::IncompleteSegment));
    }

    #[test]
    fn sabr_error_part_is_recorded_not_returned() {
        let mut payload = Vec::new();
        put_bytes_field(&mut payload, 1, b"INVALID_ARGUMENT");
        put_varint_field(&mut payload, 2, 7);
        let parsed = parse_ump_response(&part(part_id::SABR_ERROR, &payload), &wanted()).unwrap();
        assert_eq!(
            parsed.sabr_error,
            Some(SabrErrorPart {
                kind: "INVALID_ARGUMENT".to_owned(),
                code: 7
            })
        );
        assert_eq!(parsed.media, None);
    }

    #[test]
    fn sabr_error_precedence_and_malformed_terminal_parts() {
        let error_part = |kind: &[u8], code: u64| {
            let mut payload = Vec::new();
            put_bytes_field(&mut payload, 1, kind);
            put_varint_field(&mut payload, 2, code);
            part(part_id::SABR_ERROR, &payload)
        };

        // A segment the same answer completes delivers despite
        // the error recorded beside it, as in the source.
        let mut body = error_part(b"INVALID_ARGUMENT", 7);
        body.extend(media_header(1, &wanted().format_id, 2, false, Some(3)));
        body.extend(media_part(part_id::MEDIA, 1, b"aud"));
        body.extend(media_part(part_id::MEDIA_END, 1, b""));
        let parsed = parse_ump_response(&body, &wanted()).unwrap();
        assert_eq!(parsed.media.unwrap().data, b"aud");
        assert_eq!(parsed.sabr_error.unwrap().code, 7);
        let fake = FakeTransport {
            response: BytesResponse { status: 200, body },
            seen: RefCell::new(Vec::new()),
        };
        assert!(fetch_segment(&fake, &request(), &wanted())
            .unwrap()
            .media
            .is_some());

        // Session state around the error survives for the caller
        // to apply before reporting it.
        let mut body = Vec::new();
        let mut redirect = Vec::new();
        put_bytes_field(
            &mut redirect,
            1,
            b"https://rr2---sn-def.googlevideo.com/videoplayback?sabr=2",
        );
        body.extend(part(part_id::SABR_REDIRECT, &redirect));
        body.extend(error_part(b"INVALID_ARGUMENT", 7));
        let parsed = parse_ump_response(&body, &wanted()).unwrap();
        assert!(parsed.redirect_url.is_some());
        assert!(parsed.sabr_error.is_some());

        // Partial media beside an error reports the error, not
        // the incomplete segment.
        let mut body = media_header(1, &wanted().format_id, 2, false, Some(3));
        body.extend(media_part(part_id::MEDIA, 1, b"au"));
        body.extend(error_part(b"INVALID_ARGUMENT", 7));
        let parsed = parse_ump_response(&body, &wanted()).unwrap();
        assert_eq!(parsed.media, None);
        let fake = FakeTransport {
            response: BytesResponse { status: 200, body },
            seen: RefCell::new(Vec::new()),
        };
        assert_eq!(
            fetch_segment(&fake, &request(), &wanted()),
            Err(Error::Sabr {
                kind: "INVALID_ARGUMENT".to_owned(),
                code: 7
            })
        );

        // A refused PO token outranks the recorded error.
        let mut protection = Vec::new();
        put_varint_field(&mut protection, 1, 3);
        let mut body = part(part_id::STREAM_PROTECTION_STATUS, &protection);
        body.extend(error_part(b"INVALID_ARGUMENT", 7));
        let fake = FakeTransport {
            response: BytesResponse { status: 200, body },
            seen: RefCell::new(Vec::new()),
        };
        assert_eq!(
            fetch_segment(&fake, &request(), &wanted()),
            Err(Error::InvalidPoToken)
        );

        // Malformed error parts are skipped whole: truncated
        // framing, a known field with a foreign wire type, and
        // a code past i32 that must not alias a real one.
        let mut overflow = Vec::new();
        put_bytes_field(&mut overflow, 1, b"INVALID_ARGUMENT");
        put_varint_field(&mut overflow, 2, (1u64 << 32) + 7);
        for payload in [&[0x0a, 0x05, b'a'][..], &[8, 1][..], &overflow[..]] {
            let parsed =
                parse_ump_response(&part(part_id::SABR_ERROR, payload), &wanted()).unwrap();
            assert_eq!(parsed.sabr_error, None, "{payload:?}");
        }

        // The same for reload: only a payload decoding as
        // ReloadPlaybackContext (params message, token string)
        // signals it; framing garbage resets nothing.
        let mut params = Vec::new();
        put_bytes_field(&mut params, 1, b"token");
        let mut valid = Vec::new();
        put_bytes_field(&mut valid, 1, &params);
        for (payload, reload) in [
            (&valid[..], true),
            (&[][..], true),
            (&[8, 1][..], false),
            (&[0x0a, 0x05, 0x0a][..], false),
        ] {
            let parsed =
                parse_ump_response(&part(part_id::RELOAD_PLAYER_RESPONSE, payload), &wanted())
                    .unwrap();
            assert_eq!(parsed.reload_player, reload, "{payload:?}");
        }
        let mut bad_token = Vec::new();
        put_bytes_field(&mut bad_token, 1, &[0xff]);
        let mut payload = Vec::new();
        put_bytes_field(&mut payload, 1, &bad_token);
        let parsed =
            parse_ump_response(&part(part_id::RELOAD_PLAYER_RESPONSE, &payload), &wanted())
                .unwrap();
        assert!(!parsed.reload_player);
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
            server_abr_url: "https://rr1---sn-abc.googlevideo.com/videoplayback?sabr=1&rn=9"
                .to_owned(),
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
            ssap_cuepoints: vec![],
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
        assert_eq!(
            seen[0].0,
            "https://rr1---sn-abc.googlevideo.com/videoplayback?sabr=1&rn=3"
        );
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

    struct QueueTransport {
        responses: RefCell<std::collections::VecDeque<Result<BytesResponse, Error>>>,
        seen: RefCell<Vec<SeenRequest>>,
    }

    impl BytesTransport for QueueTransport {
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
            self.responses
                .borrow_mut()
                .pop_front()
                .expect("queue ran out")
        }
    }

    #[test]
    fn post_segment_refuses_out_of_range_fields_before_sending() {
        // Hand-built requests bypass the UMP host's filters: none
        // of these may reach the transport (and the token with
        // them), let alone wrap onto the wire.
        let fake = FakeTransport {
            response: BytesResponse {
                status: 200,
                body: Vec::new(),
            },
            seen: RefCell::new(Vec::new()),
        };
        let mut bad = request();
        bad.player_time_ms = -1;
        assert!(post_segment(&fake, &bad).is_err());
        let mut bad = request();
        bad.audio_format = FormatId::new(0);
        assert!(post_segment(&fake, &bad).is_err());
        let mut bad = request();
        bad.playback_rate = Some(f32::NAN);
        assert!(post_segment(&fake, &bad).is_err());
        let mut bad = request();
        bad.buffered_ranges[0].end_segment_index = -1;
        assert!(post_segment(&fake, &bad).is_err());
        let mut bad = request();
        bad.buffered_ranges[0].start_time_ms = MAX_SAFE_INTEGER + 1;
        assert!(post_segment(&fake, &bad).is_err());
        let mut bad = request();
        bad.buffered_ranges[0].duration_ms = i64::MAX;
        assert!(post_segment(&fake, &bad).is_err());
        let mut bad = request();
        bad.buffered_ranges[0].start_segment_index = 5;
        bad.buffered_ranges[0].end_segment_index = 4;
        assert!(post_segment(&fake, &bad).is_err());
        let mut bad = request();
        bad.audio_format.xtags = Some("x".repeat(MAX_XTAGS_BYTES + 1));
        assert!(post_segment(&fake, &bad).is_err());
        let mut bad = request();
        bad.ssap_cuepoints = vec![SabrCuepoint {
            identifier: "ad-1".to_owned(),
            start_time_ms: -1,
            duration_ms: 60_000,
        }];
        assert!(post_segment(&fake, &bad).is_err());
        let mut bad = request();
        bad.client_info = Some(ClientInfo {
            client_name: Some(-1),
            ..ClientInfo::default()
        });
        assert!(post_segment(&fake, &bad).is_err());
        let mut bad = request();
        bad.viewport_width = Some(100_000);
        assert!(post_segment(&fake, &bad).is_err());
        let mut bad = request();
        bad.unsent_sabr_context_types = vec![-3];
        assert!(post_segment(&fake, &bad).is_err());
        assert!(fake.seen.borrow().is_empty());
    }

    #[test]
    fn sabr_url_allowlist_and_backup_node_parity() {
        for ok in [
            "https://rr1---sn-abc.googlevideo.com/videoplayback?x=1",
            "https://RR1---SN-ABC.GOOGLEVIDEO.COM:443/videoplayback",
        ] {
            assert!(validate_sabr_url(ok).is_ok(), "{ok}");
        }
        for bad in [
            "http://rr1---sn-abc.googlevideo.com/videoplayback",
            "https://googlevideo.com/videoplayback",
            "https://evilgooglevideo.com/videoplayback",
            "https://rr1.googlevideo.com.evil.example/videoplayback",
            "https://user@rr1---sn-abc.googlevideo.com/videoplayback",
            "https://rr1---sn-abc.googlevideo.com:8443/videoplayback",
            "https://127.0.0.1/videoplayback",
            "https://rr1---sn-abc.googlevideo.com\\@evil.example/",
        ] {
            let error = validate_sabr_url(bad).unwrap_err();
            assert!(matches!(error, Error::Protocol(_)), "{bad}");
            assert!(!error.to_string().contains("evil"), "{bad}");
        }

        // `getGoogleVideoFallbackUrl`: query and path-segment forms.
        assert_eq!(
            googlevideo_fallback_url(
                "https://rr1---sn-abc.googlevideo.com/videoplayback?mn=sn-abc,sn-def&fvip=2&x=1"
            )
            .as_deref(),
            Some("https://rr2---sn-def.googlevideo.com/videoplayback?mn=sn-abc,sn-def&fvip=2&x=1")
        );
        assert_eq!(
            googlevideo_fallback_url(
                "https://rr1---sn-abc.googlevideo.com/videoplayback/mn/sn-abc%2Csn-def/fvip/2"
            )
            .as_deref(),
            Some("https://rr2---sn-def.googlevideo.com/videoplayback/mn/sn-abc%2Csn-def/fvip/2")
        );
        // Path-segment form with a query after it: the query must
        // not ride the last segment's value and lose the backup.
        assert_eq!(
            googlevideo_fallback_url(
                "https://rr1---sn-abc.googlevideo.com/videoplayback/mn/sn-abc,sn-def/fvip/2?expire=123"
            )
            .as_deref(),
            Some(
                "https://rr2---sn-def.googlevideo.com/videoplayback/mn/sn-abc,sn-def/fvip/2?expire=123"
            )
        );
        // Already on the backup, or no usable backup named.
        assert_eq!(
            googlevideo_fallback_url(
                "https://rr2---sn-def.googlevideo.com/videoplayback?mn=sn-abc,sn-def&fvip=2"
            ),
            None
        );
        assert_eq!(
            googlevideo_fallback_url(
                "https://rr1---sn-abc.googlevideo.com/videoplayback?mn=sn-abc&fvip=2"
            ),
            None
        );
        assert_eq!(
            googlevideo_fallback_url(
                "https://rr1---sn-abc.googlevideo.com/videoplayback?mn=sn-abc,evil&fvip=2"
            ),
            None
        );
    }

    #[test]
    fn post_segment_switches_to_backup_node_and_caps_body() {
        let mut req = request();
        req.server_abr_url =
            "https://rr1---sn-abc.googlevideo.com/videoplayback?mn=sn-abc,sn-def&fvip=2#frag"
                .to_owned();
        // 502 from the assigned node retries the backup, same rn.
        let queue = QueueTransport {
            responses: RefCell::new(
                vec![
                    Ok(BytesResponse {
                        status: 502,
                        body: Vec::new(),
                    }),
                    Ok(BytesResponse {
                        status: 200,
                        body: b"ump".to_vec(),
                    }),
                ]
                .into(),
            ),
            seen: RefCell::new(Vec::new()),
        };
        let response = post_segment(&queue, &req).unwrap();
        assert_eq!(response.status, 200);
        let seen = queue.seen.borrow();
        assert_eq!(seen.len(), 2);
        assert!(seen[0].0.ends_with("&rn=3"), "{}", seen[0].0);
        assert!(!seen[0].0.contains('#'), "{}", seen[0].0);
        assert!(seen[1]
            .0
            .starts_with("https://rr2---sn-def.googlevideo.com/"));
        // Exactly the header allowlist, nothing credential-shaped.
        assert_eq!(
            seen[0].1,
            SABR_HEADERS
                .iter()
                .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
                .collect::<Vec<_>>()
        );
        drop(seen);

        // A network failure switches too; a 403 does not.
        let queue = QueueTransport {
            responses: RefCell::new(
                vec![
                    Err(Error::Network("connection refused".into())),
                    Ok(BytesResponse {
                        status: 403,
                        body: Vec::new(),
                    }),
                ]
                .into(),
            ),
            seen: RefCell::new(Vec::new()),
        };
        assert_eq!(post_segment(&queue, &req).unwrap().status, 403);
        assert_eq!(queue.seen.borrow().len(), 2);

        // Off-allowlist targets are refused before any POST, and an
        // over-cap body is refused even from a lax transport.
        req.server_abr_url = "https://evil.example/videoplayback".to_owned();
        let queue = QueueTransport {
            responses: RefCell::new(Vec::new().into()),
            seen: RefCell::new(Vec::new()),
        };
        assert!(matches!(
            post_segment(&queue, &req),
            Err(Error::Protocol(_))
        ));
        assert!(queue.seen.borrow().is_empty());

        req.server_abr_url = "https://rr1---sn-abc.googlevideo.com/videoplayback".to_owned();
        let queue = QueueTransport {
            responses: RefCell::new(
                vec![Ok(BytesResponse {
                    status: 200,
                    body: vec![0; MAX_SABR_RESPONSE_BYTES + 1],
                })]
                .into(),
            ),
            seen: RefCell::new(Vec::new()),
        };
        assert_eq!(post_segment(&queue, &req), Err(Error::TooLarge));
    }

    #[test]
    fn session_ignores_off_allowlist_redirect() {
        let mut session =
            SabrSession::new("https://rr1---sn-abc.googlevideo.com/videoplayback?sabr=1");
        let parsed = ParsedResponse {
            redirect_url: Some("https://evil.example/videoplayback".to_owned()),
            ..ParsedResponse::default()
        };
        session.apply(&parsed);
        assert_eq!(
            session.url,
            "https://rr1---sn-abc.googlevideo.com/videoplayback?sabr=1"
        );
    }

    #[test]
    fn ump_metadata_parts_cannot_expand_past_their_budget() {
        // Thousands of two-byte unknown parts: inside the media
        // cap, but the stored entry list must not grow with them.
        let mut body = Vec::new();
        for _ in 0..=MAX_UMP_METADATA_ENTRIES {
            body.extend(part(99, &[]));
        }
        assert_eq!(parse_ump_response(&body, &wanted()), Err(Error::TooLarge));

        // One copied metadata payload over its byte budget.
        let body = part(part_id::CUEPOINT_LIST, &vec![0; MAX_UMP_METADATA_BYTES + 1]);
        assert_eq!(parse_ump_response(&body, &wanted()), Err(Error::TooLarge));

        // A packed sending-policy list of one-byte varints.
        let mut payload = Vec::new();
        put_bytes_field(&mut payload, 1, &vec![1; MAX_UMP_METADATA_ENTRIES + 1]);
        let body = part(part_id::SABR_CONTEXT_SENDING_POLICY, &payload);
        assert_eq!(parse_ump_response(&body, &wanted()), Err(Error::TooLarge));

        // A playback cookie over the budget is refused, not echoed
        // into every later request.
        let mut policy = Vec::new();
        put_bytes_field(&mut policy, 7, &vec![0; MAX_UMP_METADATA_BYTES + 1]);
        let body = part(part_id::NEXT_REQUEST_POLICY, &policy);
        assert_eq!(parse_ump_response(&body, &wanted()), Err(Error::TooLarge));

        // Same for a context value, judged before it is copied.
        let mut update = Vec::new();
        put_varint_field(&mut update, 1, 5);
        put_bytes_field(&mut update, 3, &vec![0; MAX_UMP_METADATA_BYTES + 1]);
        let body = part(part_id::SABR_CONTEXT_UPDATE, &update);
        assert_eq!(parse_ump_response(&body, &wanted()), Err(Error::TooLarge));

        // Known two-byte parts charge the entry budget too, not
        // just unknown ones: protection, header, and reload floods
        // stop at the same cap.
        for part_type in [
            part_id::STREAM_PROTECTION_STATUS,
            part_id::MEDIA_HEADER,
            part_id::RELOAD_PLAYER_RESPONSE,
        ] {
            let mut body = Vec::new();
            for _ in 0..=MAX_UMP_METADATA_ENTRIES {
                body.extend(part(part_type, &[]));
            }
            assert_eq!(
                parse_ump_response(&body, &wanted()),
                Err(Error::TooLarge),
                "part {part_type}"
            );
        }

        // Invalid redirects charge the budget too: they allocate
        // a candidate string per part even though none is stored.
        let mut redirect = Vec::new();
        put_bytes_field(&mut redirect, 1, b"https://evil.example/videoplayback");
        let mut body = Vec::new();
        for _ in 0..=MAX_UMP_METADATA_ENTRIES {
            body.extend(part(part_id::SABR_REDIRECT, &redirect));
        }
        assert_eq!(parse_ump_response(&body, &wanted()), Err(Error::TooLarge));

        // Empty MEDIA frames charge the entry budget; they carry
        // no bytes the media cap could bound them by.
        let mut body = Vec::new();
        for _ in 0..=MAX_UMP_METADATA_ENTRIES {
            body.extend(media_part(part_id::MEDIA, 1, b""));
        }
        assert_eq!(parse_ump_response(&body, &wanted()), Err(Error::TooLarge));

        // Tiny MEDIA frames for no selected header contribute
        // nothing either, however many bytes each one carries,
        // and neither do MEDIA_END markers that complete
        // nothing: both charge the same budget.
        for part_type in [part_id::MEDIA, part_id::MEDIA_END] {
            let mut body = Vec::new();
            for _ in 0..=MAX_UMP_METADATA_ENTRIES {
                body.extend(media_part(part_type, 99, b"x"));
            }
            assert_eq!(
                parse_ump_response(&body, &wanted()),
                Err(Error::TooLarge),
                "part {part_type}"
            );
        }

        // An over-long xtags in a received header neither copies
        // nor aliases the wanted format; the string form refuses
        // it too.
        let long_xtags = FormatId {
            itag: wanted().format_id.itag,
            last_modified: wanted().format_id.last_modified,
            xtags: Some("x".repeat(MAX_XTAGS_BYTES + 1)),
        };
        assert_eq!(FormatId::parse(&long_xtags.to_string_id()), None);
        let mut body = media_header(1, &long_xtags, 2, false, Some(3));
        body.extend(media_part(part_id::MEDIA, 1, b"abc"));
        body.extend(media_part(part_id::MEDIA_END, 1, b""));
        assert_eq!(parse_ump_response(&body, &wanted()).unwrap().media, None);
    }

    #[test]
    fn proto_int32_fields_do_not_wrap_onto_wanted_values() {
        // Sign-extended negatives still decode; a value one
        // 2^32 turn above the wanted one must not alias it.
        assert_eq!(proto_i32((-1i64) as u64), Some(-1));
        assert_eq!(proto_i32((1u64 << 32) + 251), None);

        let header_with = |itag: u64, sequence: u64| {
            let mut format_id = Vec::new();
            put_varint_field(&mut format_id, 1, itag);
            put_varint_field(&mut format_id, 2, 123);
            let mut header = Vec::new();
            put_varint_field(&mut header, 1, 1);
            put_varint_field(&mut header, 9, sequence);
            put_varint_field(&mut header, 11, 10_000);
            put_varint_field(&mut header, 12, 5_000);
            put_bytes_field(&mut header, 13, &format_id);
            put_varint_field(&mut header, 14, 3);
            let mut body = part(part_id::MEDIA_HEADER, &header);
            body.extend(media_part(part_id::MEDIA, 1, b"abc"));
            body.extend(media_part(part_id::MEDIA_END, 1, b""));
            body
        };
        for body in [
            header_with((1u64 << 32) + 251, 2),
            header_with(251, (1u64 << 32) + 2),
        ] {
            assert_eq!(parse_ump_response(&body, &wanted()).unwrap().media, None);
        }

        // Protection status 2^32+3 is not status 3.
        let mut protection = Vec::new();
        put_varint_field(&mut protection, 1, (1u64 << 32) + 3);
        let parsed = parse_ump_response(
            &part(part_id::STREAM_PROTECTION_STATUS, &protection),
            &wanted(),
        )
        .unwrap();
        assert_eq!(parsed.stream_protection_status, None);
    }

    #[test]
    fn duplicate_singular_proto_fields_take_the_last_value() {
        // Protobuf singular fields are last-one-wins (a merged
        // message may carry a field twice). First-one-wins read a
        // refused token (status 3) as attested, and an attested
        // one as refused, depending on field order.
        for (first, last) in [(1u64, 3u64), (3, 1)] {
            let mut protection = Vec::new();
            put_varint_field(&mut protection, 1, first);
            put_varint_field(&mut protection, 1, last);
            let parsed = parse_ump_response(
                &part(part_id::STREAM_PROTECTION_STATUS, &protection),
                &wanted(),
            )
            .unwrap();
            assert_eq!(parsed.stream_protection_status, Some(last as i32));
        }

        // Same rule for a bytes field: the redirect target is the
        // last URL in the part, judged by the allowlist as usual.
        let valid = b"https://rr1---sn-abc.googlevideo.com/videoplayback?sabr=2";
        let invalid = b"https://evil.example/videoplayback";
        for (first, last, stored) in [
            (invalid.as_slice(), valid.as_slice(), Some(valid.as_slice())),
            (valid.as_slice(), invalid.as_slice(), None),
        ] {
            let mut redirect = Vec::new();
            put_bytes_field(&mut redirect, 1, first);
            put_bytes_field(&mut redirect, 1, last);
            let parsed =
                parse_ump_response(&part(part_id::SABR_REDIRECT, &redirect), &wanted()).unwrap();
            assert_eq!(
                parsed.redirect_url.as_deref(),
                stored.map(|url| std::str::from_utf8(url).unwrap())
            );
        }

        // A SABR_ERROR payload is charged like every other
        // metadata part before it is scanned for its last fields.
        let body = part(part_id::SABR_ERROR, &vec![0; MAX_UMP_METADATA_BYTES + 1]);
        assert_eq!(parse_ump_response(&body, &wanted()), Err(Error::TooLarge));
    }

    #[test]
    fn wrong_wire_type_singular_field_malforms_the_part() {
        // Last-one-wins applies to a field carrying its own wire
        // type. The same field number with a foreign wire type is
        // what a generated protobuf parser rejects whole; keeping
        // the earlier value read a part the sender never framed.
        // Redirect: a varint field 1 after the URL drops the part.
        let mut redirect = Vec::new();
        put_bytes_field(
            &mut redirect,
            1,
            b"https://rr1---sn-abc.googlevideo.com/videoplayback?sabr=2",
        );
        put_varint_field(&mut redirect, 1, 7);
        let parsed =
            parse_ump_response(&part(part_id::SABR_REDIRECT, &redirect), &wanted()).unwrap();
        assert_eq!(parsed.redirect_url, None);

        // Policy: a bytes backoff after a good policy leaves the
        // earlier policy standing, cookie and backoff included.
        let mut policy = Vec::new();
        put_varint_field(&mut policy, 4, 250);
        put_bytes_field(&mut policy, 7, b"cookie-bytes");
        let mut body = part(part_id::NEXT_REQUEST_POLICY, &policy);
        let mut bad = Vec::new();
        put_bytes_field(&mut bad, 4, b"soon");
        body.extend(part(part_id::NEXT_REQUEST_POLICY, &bad));
        let parsed = parse_ump_response(&body, &wanted()).unwrap();
        assert_eq!(parsed.next_request_policy.unwrap().backoff_time_ms, 250);

        // Context update: a bytes send-by-default after the value
        // applies nothing, activation included.
        let mut update = Vec::new();
        put_varint_field(&mut update, 1, 5);
        put_bytes_field(&mut update, 3, b"context-value");
        put_bytes_field(&mut update, 4, b"yes");
        let parsed =
            parse_ump_response(&part(part_id::SABR_CONTEXT_UPDATE, &update), &wanted()).unwrap();
        assert!(parsed.context_events.is_empty());

        // Media header: a bytes sequence number after the varint
        // one does not keep the segment the varint named.
        let mut header = Vec::new();
        put_varint_field(&mut header, 1, 1);
        put_varint_field(&mut header, 9, 2);
        put_bytes_field(&mut header, 9, b"2");
        put_bytes_field(&mut header, 13, &wanted().format_id.encode());
        put_varint_field(&mut header, 14, 3);
        let mut body = part(part_id::MEDIA_HEADER, &header);
        body.extend(media_part(part_id::MEDIA, 1, b"abc"));
        body.extend(media_part(part_id::MEDIA_END, 1, b""));
        assert_eq!(parse_ump_response(&body, &wanted()).unwrap().media, None);

        // Live metadata: a bytes head sequence after the varint
        // one names no head.
        let mut live = Vec::new();
        put_varint_field(&mut live, 3, 100);
        put_varint_field(&mut live, 4, 594_000);
        put_bytes_field(&mut live, 3, b"100");
        let parsed = parse_ump_response(&part(part_id::LIVE_METADATA, &live), &wanted()).unwrap();
        assert_eq!(parsed.live_head, None);
    }

    #[test]
    fn invalid_utf8_xtags_and_redirect_do_not_alias() {
        // Lossy decoding maps any invalid byte onto U+FFFD: a
        // received xtags of one 0xff byte would match a wanted
        // xtags literally carrying that replacement character.
        let mut lookup = wanted();
        lookup.format_id.xtags = Some("\u{fffd}".to_owned());
        let mut format_id = Vec::new();
        put_varint_field(&mut format_id, 1, 251);
        put_varint_field(&mut format_id, 2, 123);
        put_bytes_field(&mut format_id, 3, &[0xff]);
        let mut header = Vec::new();
        put_varint_field(&mut header, 1, 1);
        put_varint_field(&mut header, 9, 2);
        put_bytes_field(&mut header, 13, &format_id);
        put_varint_field(&mut header, 14, 3);
        let mut body = part(part_id::MEDIA_HEADER, &header);
        body.extend(media_part(part_id::MEDIA, 1, b"abc"));
        body.extend(media_part(part_id::MEDIA_END, 1, b""));
        assert_eq!(parse_ump_response(&body, &lookup).unwrap().media, None);

        // Same for the redirect URL: invalid query bytes are not
        // rewritten to U+FFFD and POSTed to as a different URL.
        let mut redirect = Vec::new();
        let mut url = b"https://rr1---sn-abc.googlevideo.com/videoplayback?x=".to_vec();
        url.push(0xff);
        put_bytes_field(&mut redirect, 1, &url);
        let parsed =
            parse_ump_response(&part(part_id::SABR_REDIRECT, &redirect), &wanted()).unwrap();
        assert_eq!(parsed.redirect_url, None);
    }

    #[test]
    fn contributing_media_chunks_are_capped() {
        // Contributing MEDIA parts charge no metadata entry, so a
        // body of one-byte chunks looped tens of millions of times
        // inside the media cap. The bridge caps one segment's
        // chunk list at 65_536; the net parser mirrors it.
        let build = |chunks: usize| {
            let mut body = media_header(1, &wanted().format_id, 2, false, None);
            for _ in 0..chunks {
                body.extend(media_part(part_id::MEDIA, 1, b"x"));
            }
            body.extend(media_part(part_id::MEDIA_END, 1, b""));
            body
        };
        let parsed = parse_ump_response(&build(65_536), &wanted()).unwrap();
        assert_eq!(parsed.media.unwrap().data.len(), 65_536);
        assert_eq!(
            parse_ump_response(&build(65_537), &wanted()),
            Err(Error::TooLarge)
        );
    }

    #[test]
    fn negative_sequence_number_names_no_segment() {
        // A live/init lookup accepts the segment the server
        // places, but a negative sequence number places nothing,
        // the same class as a negative start or duration.
        let mut lookup = wanted();
        lookup.sequence_number = None;
        let mut body = media_header(1, &wanted().format_id, -1, false, Some(3));
        body.extend(media_part(part_id::MEDIA, 1, b"abc"));
        body.extend(media_part(part_id::MEDIA_END, 1, b""));
        let parsed = parse_ump_response(&body, &lookup).unwrap();
        assert_eq!(parsed.media, None);
        assert!(matches!(
            parsed.segment_error,
            Some(Error::Protocol(message)) if message.contains("out of range")
        ));
    }

    #[test]
    fn refused_token_latches_and_malformed_parts_apply_nothing() {
        let protection = |status: u64| {
            let mut payload = Vec::new();
            put_varint_field(&mut payload, 1, status);
            part(part_id::STREAM_PROTECTION_STATUS, &payload)
        };
        // A later status part, and an empty one, must not read a
        // refused token back as accepted.
        for tail in [protection(1), part(part_id::STREAM_PROTECTION_STATUS, &[])] {
            let mut body = protection(3);
            body.extend(tail);
            let parsed = parse_ump_response(&body, &wanted()).unwrap();
            assert_eq!(parsed.stream_protection_status, Some(3));
        }

        // An empty or overflowing status part erases no earlier
        // status either: status 2 is the mint-a-fresh-token
        // signal and must survive junk after it.
        for tail in [
            part(part_id::STREAM_PROTECTION_STATUS, &[]),
            protection((1u64 << 32) + 2),
        ] {
            let mut body = protection(2);
            body.extend(tail);
            let parsed = parse_ump_response(&body, &wanted()).unwrap();
            assert_eq!(parsed.stream_protection_status, Some(2));
        }

        // A malformed policy part leaves the earlier cookie and
        // backoff standing instead of overwriting both with
        // defaults a retry would hammer through.
        let mut policy = Vec::new();
        put_varint_field(&mut policy, 4, 250);
        put_bytes_field(&mut policy, 7, b"cookie-bytes");
        let mut body = part(part_id::NEXT_REQUEST_POLICY, &policy);
        body.extend(part(part_id::NEXT_REQUEST_POLICY, &[0xff]));
        let parsed = parse_ump_response(&body, &wanted()).unwrap();
        let policy = parsed.next_request_policy.unwrap();
        assert_eq!(policy.backoff_time_ms, 250);
        assert_eq!(
            policy.playback_cookie.as_deref(),
            Some(&b"cookie-bytes"[..])
        );

        // A later policy part carrying only one field merges
        // with the earlier part instead of erasing the other
        // field, an empty cookie erases nothing, and a backoff
        // past i32 malforms its part instead of reading as a
        // zero wait.
        let policy_part = |backoff: Option<u64>, cookie: Option<&[u8]>| {
            let mut payload = Vec::new();
            if let Some(backoff) = backoff {
                put_varint_field(&mut payload, 4, backoff);
            }
            if let Some(cookie) = cookie {
                put_bytes_field(&mut payload, 7, cookie);
            }
            part(part_id::NEXT_REQUEST_POLICY, &payload)
        };
        let mut body = policy_part(Some(250), Some(b"cookie-bytes"));
        body.extend(policy_part(Some(500), None));
        body.extend(policy_part(None, Some(b"new-cookie")));
        body.extend(policy_part(Some(600), Some(b"")));
        body.extend(policy_part(Some((1u64 << 32) + 1), Some(b"junk")));
        let parsed = parse_ump_response(&body, &wanted()).unwrap();
        let policy = parsed.next_request_policy.unwrap();
        assert_eq!(policy.backoff_time_ms, 600);
        assert_eq!(policy.playback_cookie.as_deref(), Some(&b"new-cookie"[..]));

        // An empty cookie applied to a session keeps its cookie.
        let mut session =
            SabrSession::new("https://rr1---sn-abc.googlevideo.com/videoplayback?sabr=1");
        session.playback_cookie = Some(b"kept".to_vec());
        session.apply(&ParsedResponse {
            next_request_policy: Some(NextRequestPolicy {
                backoff_time_ms: 0,
                playback_cookie: Some(Vec::new()),
            }),
            ..ParsedResponse::default()
        });
        assert_eq!(session.playback_cookie.as_deref(), Some(&b"kept"[..]));

        // Malformed context parts apply nothing: a truncated
        // packed sending-policy run, and a context update cut
        // after its value.
        let mut packed = Vec::new();
        put_bytes_field(&mut packed, 1, &[0x80]);
        let body = part(part_id::SABR_CONTEXT_SENDING_POLICY, &packed);
        let parsed = parse_ump_response(&body, &wanted()).unwrap();
        assert!(parsed.context_events.is_empty());

        let mut update = Vec::new();
        put_varint_field(&mut update, 1, 5);
        put_bytes_field(&mut update, 3, b"context-value");
        update.push(0xff);
        let body = part(part_id::SABR_CONTEXT_UPDATE, &update);
        let parsed = parse_ump_response(&body, &wanted()).unwrap();
        assert!(parsed.context_events.is_empty());
    }

    #[test]
    fn request_budget_covers_the_encoded_wire_overhead() {
        // Buffered ranges at full varint width encode far past
        // their counted xtags; a token filling the rest of the
        // budget must not let the encoded body pass the cap the
        // budget names.
        let range = BufferedRange {
            format_id: FormatId {
                itag: -1,
                last_modified: u64::MAX,
                xtags: None,
            },
            start_time_ms: -1,
            duration_ms: -1,
            start_segment_index: -1,
            end_segment_index: -1,
        };
        let mut req = request();
        req.initialization_format_ids.clear();
        req.buffered_ranges = vec![range; MAX_UMP_METADATA_ENTRIES];
        req.playback_cookie = None;
        req.client_info = None;
        req.unsent_sabr_context_types.clear();
        req.ustreamer_config.clear();
        req.po_token = vec![0; MAX_SABR_REQUEST_BYTES - MAX_UMP_METADATA_ENTRIES * 32];
        assert!(req.encode().len() > MAX_SABR_REQUEST_BYTES);
        assert_eq!(req.check_request_budget(), Err(Error::TooLarge));

        // And a request the budget accepts encodes inside it.
        let req = request();
        assert_eq!(req.check_request_budget(), Ok(()));
        assert!(req.encode().len() <= MAX_SABR_REQUEST_BYTES);
    }

    #[test]
    fn truncated_ump_prefixes_never_panic() {
        // Every prefix of a body carrying each part kind: the
        // parser may refuse or drop the cut part, never panic on
        // a slice or a shift.
        let mut body = Vec::new();
        let mut policy = Vec::new();
        put_varint_field(&mut policy, 4, 250);
        put_bytes_field(&mut policy, 7, b"cookie-bytes");
        body.extend(part(part_id::NEXT_REQUEST_POLICY, &policy));
        let mut redirect = Vec::new();
        put_bytes_field(
            &mut redirect,
            1,
            b"https://rr1---sn-abc.googlevideo.com/videoplayback?sabr=2",
        );
        body.extend(part(part_id::SABR_REDIRECT, &redirect));
        let mut update = Vec::new();
        put_varint_field(&mut update, 1, 5);
        put_bytes_field(&mut update, 3, b"context-value");
        body.extend(part(part_id::SABR_CONTEXT_UPDATE, &update));
        let mut sending = Vec::new();
        put_bytes_field(&mut sending, 1, &[5, 6]);
        body.extend(part(part_id::SABR_CONTEXT_SENDING_POLICY, &sending));
        body.extend(part(part_id::CUEPOINT_LIST, &[1, 2, 3]));
        body.extend(part(part_id::LIVE_METADATA, &[24, 100, 32, 1]));
        body.extend(part(part_id::RELOAD_PLAYER_RESPONSE, &[10, 0]));
        body.extend(part(999, b"unknown"));
        body.extend(media_header(2, &wanted().format_id, 2, false, Some(5)));
        body.extend(media_part(part_id::MEDIA, 2, b"audio"));
        body.extend(media_part(part_id::MEDIA_END, 2, b""));
        for end in 0..=body.len() {
            let _ = parse_ump_response(&body[..end], &wanted());
        }
        assert!(parse_ump_response(&body, &wanted())
            .unwrap()
            .media
            .is_some());
    }

    #[test]
    fn truncated_protobuf_in_media_header_is_not_a_clean_end() {
        // A header cut mid-varint (tag or value) must not decode
        // as the whole header it prefixes: no segment is kept,
        // and nothing panics.
        for tail in [&[0x80][..], &[0x70, 0x80][..]] {
            let mut payload = Vec::new();
            put_varint_field(&mut payload, 1, 1);
            put_varint_field(&mut payload, 9, 2);
            put_bytes_field(&mut payload, 13, &wanted().format_id.encode());
            put_varint_field(&mut payload, 14, 5);
            payload.extend_from_slice(tail);
            let mut body = part(part_id::MEDIA_HEADER, &payload);
            body.extend(media_part(part_id::MEDIA, 1, b"audio"));
            body.extend(media_part(part_id::MEDIA_END, 1, b""));
            let parsed = parse_ump_response(&body, &wanted()).unwrap();
            assert_eq!(parsed.media, None, "tail {tail:02x?}");
        }
    }

    #[test]
    fn session_context_values_share_one_byte_budget() {
        // Each update may ride the per-response cap; distinct
        // types across responses must not multiply what the
        // session retains and echoes.
        let update = |context_type: i32, bytes: usize| ParsedResponse {
            context_events: vec![SabrContextEvent::Update(SabrContextUpdate {
                context_type,
                value: vec![1; bytes],
                send_by_default: true,
                keep_existing: false,
            })],
            ..ParsedResponse::default()
        };
        let mut session =
            SabrSession::new("https://rr1---sn-abc.googlevideo.com/videoplayback?sabr=1");
        session.apply(&update(1, MAX_UMP_METADATA_BYTES - 10));
        session.apply(&update(2, 100));
        assert_eq!(session.contexts.len(), 1);
        assert!(!session.contexts.contains_key(&2));
        // Replacing a stored value frees its bytes first.
        session.apply(&update(1, 10));
        session.apply(&update(2, 100));
        assert_eq!(session.contexts[&1].len(), 10);
        assert_eq!(session.contexts[&2].len(), 100);
        // A discard earlier in the same response frees its bytes
        // for an update later in that response.
        session.apply(&ParsedResponse {
            context_events: vec![
                SabrContextEvent::SendingPolicy(SabrContextSendingPolicy {
                    discard: vec![1],
                    ..SabrContextSendingPolicy::default()
                }),
                SabrContextEvent::Update(SabrContextUpdate {
                    context_type: 3,
                    value: vec![1; MAX_UMP_METADATA_BYTES - 100],
                    send_by_default: true,
                    keep_existing: false,
                }),
            ],
            ..ParsedResponse::default()
        });
        assert!(!session.contexts.contains_key(&1));
        assert_eq!(session.contexts[&3].len(), MAX_UMP_METADATA_BYTES - 100);
        let (send, unsent) = session.request_contexts();
        assert_eq!(
            send.iter().map(|c| c.context_type).collect::<Vec<_>>(),
            [2, 3]
        );
        assert!(unsent.is_empty());

        // An update with an empty value stores nothing, but its
        // send-by-default activation still applies to the value
        // already stored, as KEEP_EXISTING's does.
        let mut session =
            SabrSession::new("https://rr1---sn-abc.googlevideo.com/videoplayback?sabr=1");
        let apply_update = |session: &mut SabrSession, value: &[u8], send_by_default: bool| {
            session.apply(&ParsedResponse {
                context_events: vec![SabrContextEvent::Update(SabrContextUpdate {
                    context_type: 5,
                    value: value.to_vec(),
                    send_by_default,
                    keep_existing: false,
                })],
                ..ParsedResponse::default()
            });
        };
        apply_update(&mut session, b"value", false);
        apply_update(&mut session, b"", true);
        let (send, unsent) = session.request_contexts();
        assert_eq!(send.len(), 1);
        assert_eq!(send[0].value, b"value");
        assert!(unsent.is_empty());
    }

    #[test]
    fn hostile_format_and_session_inputs_are_budgeted_before_copying() {
        // A format id at the exact field widths parses; a digit
        // run past them is refused whole, not scanned and aliased.
        let max_id = format!("{}-{}-{}", i32::MAX, u64::MAX, "x".repeat(MAX_XTAGS_BYTES));
        assert_eq!(max_id.len(), MAX_FORMAT_ID_BYTES);
        assert!(FormatId::parse(&max_id).is_some());
        assert_eq!(
            FormatId::parse(&format!("{}251-0-", "0".repeat(MAX_FORMAT_ID_BYTES))),
            None
        );

        // Manifest inputs past their budgets produce no manifest:
        // too many formats, an over-long scheme or session URL, and
        // a format whose mime type would multiply through XML
        // escaping.
        let url = "https://rr1---sn-abc.googlevideo.com/videoplayback?sabr=1";
        let many = vec![timeline_format(None); MAX_MANIFEST_FORMATS + 1];
        assert_eq!(dash_manifest(&many, url, &ManifestOptions::default()), None);
        let one = [timeline_format(None)];
        assert_eq!(
            dash_manifest(
                &one,
                url,
                &ManifestOptions {
                    scheme: "s".repeat(MAX_MANIFEST_SCHEME_BYTES + 1),
                    ..ManifestOptions::default()
                }
            ),
            None
        );
        assert_eq!(
            dash_manifest(
                &one,
                &format!("{url}{}", "x".repeat(MAX_SABR_URL_BYTES)),
                &ManifestOptions::default()
            ),
            None
        );
        let mut long_mime = timeline_format(None);
        long_mime.mime_type = format!("audio/mp4; codecs=\"{}\"", "&".repeat(MAX_MIME_TYPE_BYTES));
        assert_eq!(
            dash_manifest(&[long_mime], url, &ManifestOptions::default()),
            None
        );

        // The session URL must pass the POST allowlist, the
        // scheme must be one URI scheme token, and control bytes
        // in a mime type or xtags (invalid XML past xml_escape)
        // skip the format.
        assert_eq!(
            dash_manifest(
                &one,
                "https://evil.example/videoplayback",
                &ManifestOptions::default()
            ),
            None
        );
        assert_eq!(
            dash_manifest(
                &one,
                url,
                &ManifestOptions {
                    scheme: "https://evil.example/x#".to_owned(),
                    ..ManifestOptions::default()
                }
            ),
            None
        );
        let mut control_mime = timeline_format(None);
        control_mime.mime_type = "audio/mp4\u{1}".to_owned();
        assert_eq!(
            dash_manifest(&[control_mime], url, &ManifestOptions::default()),
            None
        );
        let mut control_xtags = timeline_format(None);
        control_xtags.format_id.xtags = Some("a\u{7f}b".to_owned());
        assert_eq!(
            dash_manifest(&[control_xtags], url, &ManifestOptions::default()),
            None
        );

        // A hand-built session past the entry and byte budgets is
        // cut before its contexts are cloned for a request, and
        // its active list is cut before `apply` copies it into
        // membership sets.
        let mut session = SabrSession::new(url);
        for context_type in 1..=(MAX_UMP_METADATA_ENTRIES as i32 + 10) {
            session.contexts.insert(context_type, vec![1]);
            session.active_context_types.push(context_type);
        }
        let (send, unsent) = session.request_contexts();
        assert_eq!(send.len() + unsent.len(), MAX_UMP_METADATA_ENTRIES);
        session.apply(&ParsedResponse::default());
        assert!(session.active_context_types.len() <= MAX_UMP_METADATA_ENTRIES);

        let mut session = SabrSession::new(url);
        session.contexts.insert(1, vec![0; MAX_UMP_METADATA_BYTES]);
        session.contexts.insert(2, vec![0]);
        session.active_context_types = vec![1, 2];
        let (send, unsent) = session.request_contexts();
        assert_eq!(send.len(), 1);
        assert_eq!(unsent, vec![2]);

        // A hand-built index past the reference cap is not cloned
        // into a format.
        let index = InitIndex {
            init_range: ByteRange { start: 0, end: 0 },
            index_range: ByteRange { start: 1, end: 1 },
            init_data: Vec::new(),
            index_data: Vec::new(),
            timescale: 1000,
            earliest_presentation_time: 0,
            first_offset: 0,
            references: vec![
                SidxReference {
                    sequence_number: 1,
                    start_byte: 0,
                    end_byte: 0,
                    start_ms: 0,
                    end_ms: 1,
                };
                MAX_SEGMENT_REFERENCES + 1
            ],
        };
        let mut format = timeline_format(None);
        index.apply_to(&mut format);
        assert!(format.segments.is_empty());
    }

    #[test]
    fn redirect_is_stored_only_when_allowlisted() {
        let redirect_part = |url: &str| {
            let mut payload = Vec::new();
            put_bytes_field(&mut payload, 1, url.as_bytes());
            part(part_id::SABR_REDIRECT, &payload)
        };
        // Off-allowlist: not stored for any caller to follow.
        let parsed =
            parse_ump_response(&redirect_part("https://evil.example/x?secret=1"), &wanted())
                .unwrap();
        assert_eq!(parsed.redirect_url, None);
        // Valid then invalid: the valid target stands.
        let mut body = redirect_part("https://rr2---sn-def.googlevideo.com/videoplayback?sabr=2");
        body.extend(redirect_part("https://evil.example/x"));
        let parsed = parse_ump_response(&body, &wanted()).unwrap();
        assert_eq!(
            parsed.redirect_url.as_deref(),
            Some("https://rr2---sn-def.googlevideo.com/videoplayback?sabr=2")
        );
        // A field number wide enough to truncate into field 1 does
        // not alias the redirect URL, and a malformed field stops
        // the scan instead of reframing its payload.
        let mut payload = Vec::new();
        put_proto_varint(&mut payload, (((1u64 << 32) + 1) << 3) | 2);
        let url = b"https://rr2---sn-def.googlevideo.com/videoplayback";
        put_proto_varint(&mut payload, url.len() as u64);
        payload.extend_from_slice(url);
        let parsed =
            parse_ump_response(&part(part_id::SABR_REDIRECT, &payload), &wanted()).unwrap();
        assert_eq!(parsed.redirect_url, None);
        let mut payload = vec![0x0b]; // field 1, invalid wire type 3
        put_bytes_field(&mut payload, 1, url);
        let parsed =
            parse_ump_response(&part(part_id::SABR_REDIRECT, &payload), &wanted()).unwrap();
        assert_eq!(parsed.redirect_url, None);
    }

    #[test]
    fn sabr_error_kind_and_debug_never_echo_session_material() {
        let mut payload = Vec::new();
        put_bytes_field(&mut payload, 1, b"secret token\nforged log line");
        put_varint_field(&mut payload, 2, 7);
        let parsed = parse_ump_response(&part(part_id::SABR_ERROR, &payload), &wanted()).unwrap();
        assert_eq!(
            parsed.sabr_error,
            Some(SabrErrorPart {
                kind: "unknown".to_owned(),
                code: 7
            })
        );
        assert!(!format!("{parsed:?}").contains("secret"));

        let mut req = request();
        req.server_abr_url =
            "https://rr1---sn-abc.googlevideo.com/videoplayback?cpn=SECRETURL".to_owned();
        req.po_token = b"SECRETTOKEN".to_vec();
        req.ustreamer_config = b"SECRETCONFIG".to_vec();
        req.playback_cookie = Some(b"SECRETCOOKIE".to_vec());
        let debug = format!("{req:?}");
        for secret in ["SECRETURL", "SECRETTOKEN", "SECRETCONFIG", "SECRETCOOKIE"] {
            assert!(!debug.contains(secret), "{debug}");
        }
        let mut session = SabrSession::new(req.server_abr_url.clone());
        session.playback_cookie = Some(b"SECRETCOOKIE".to_vec());
        let debug = format!("{session:?}");
        assert!(!debug.contains("SECRET"), "{debug}");
        let parsed = ParsedResponse {
            redirect_url: Some(req.server_abr_url.clone()),
            ..ParsedResponse::default()
        };
        assert!(!format!("{parsed:?}").contains("SECRETURL"));
    }

    #[test]
    fn declared_segment_length_and_url_size_are_bounded() {
        // Negative and over-budget declared lengths are refused
        // from the header alone, before media is buffered, and
        // recorded as the segment error.
        let body = media_header(1, &wanted().format_id, 2, false, Some(-1));
        let parsed = parse_ump_response(&body, &wanted()).unwrap();
        assert_eq!(parsed.media, None);
        assert!(matches!(parsed.segment_error, Some(Error::Protocol(_))));
        let body = media_header(
            1,
            &wanted().format_id,
            2,
            false,
            Some(MAX_SABR_RESPONSE_BYTES as i64 + 1),
        );
        let parsed = parse_ump_response(&body, &wanted()).unwrap();
        assert_eq!(parsed.media, None);
        assert_eq!(parsed.segment_error, Some(Error::TooLarge));

        // URL length and host label length caps.
        let long_query = format!(
            "https://rr1---sn-abc.googlevideo.com/videoplayback?x={}",
            "a".repeat(MAX_SABR_URL_BYTES)
        );
        assert!(validate_sabr_url(&long_query).is_err());
        let long_label = format!("https://{}.googlevideo.com/videoplayback", "a".repeat(64));
        assert!(validate_sabr_url(&long_label).is_err());
        // Backup-node parameters cannot construct an over-long label.
        assert_eq!(
            googlevideo_fallback_url(&format!(
                "https://rr1---sn-abc.googlevideo.com/videoplayback?mn=sn-abc,sn-def&fvip={}",
                "9".repeat(80)
            )),
            None
        );
        assert_eq!(
            googlevideo_fallback_url(&format!(
                "https://rr1---sn-abc.googlevideo.com/videoplayback?mn=sn-abc,sn-{}&fvip=2",
                "a".repeat(80)
            )),
            None
        );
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
                segment_duration_sec: None,
                segments: Vec::new(),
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
                segment_duration_sec: None,
                segments: Vec::new(),
            },
            // Itag 0 names no format and is skipped, as are a
            // duplicate id and a non-media format.
            SabrFormat {
                format_id: FormatId::new(0),
                mime_type: "audio/mp4".to_owned(),
                bitrate: Some(1),
                width: None,
                height: None,
                fps: None,
                init_range: None,
                index_range: None,
                segment_duration_sec: None,
                segments: Vec::new(),
            },
            SabrFormat {
                format_id: FormatId::new(137),
                mime_type: "video/mp4; codecs=\"avc1.640028\"".to_owned(),
                bitrate: Some(1),
                width: None,
                height: None,
                fps: None,
                init_range: None,
                index_range: None,
                segment_duration_sec: None,
                segments: Vec::new(),
            },
        ];
        let manifest = dash_manifest(
            &formats,
            "https://rr1---sn-abc.googlevideo.com/videoplayback?sabr=secret",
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
        assert!(!manifest.mpd.contains("rr1---sn-abc.googlevideo.com"));
        assert_eq!(
            manifest.server_abr_streaming_url,
            "https://rr1---sn-abc.googlevideo.com/videoplayback?sabr=secret"
        );
        // Nor does Debug print it.
        assert!(!format!("{manifest:?}").contains("secret"));

        assert_eq!(
            dash_manifest(&formats, "  ", &ManifestOptions::default()),
            None
        );
        assert_eq!(
            dash_manifest(
                &[],
                "https://rr1---sn-abc.googlevideo.com/x",
                &ManifestOptions::default()
            ),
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
            target_duration_sec: Some(5.0),
            content_length: None,
            url: None,
            signature_cipher: None,
        };
        let sabr = SabrFormat::from_innertube(&format, None);
        assert_eq!(sabr.format_id, FormatId::new(140));
        assert!(sabr.is_audio());
        assert_eq!(sabr.codecs(), Some("mp4a.40.2"));
        assert_eq!(sabr.init_range, None);
        assert_eq!(sabr.index_range, None);
        assert_eq!(sabr.segment_duration_sec, Some(5.0));
        assert!(sabr.segments.is_empty());
        // A server itag one 2^32 turn above a real one saturates
        // instead of wrapping onto that format.
        let mut wrapped = format.clone();
        wrapped.itag = (1u64 << 32) + 251;
        assert_eq!(
            SabrFormat::from_innertube(&wrapped, None).format_id.itag,
            i32::MAX
        );
    }

    #[test]
    fn segment_references_tile_segment_duration_and_prefer_measured() {
        let mut format = SabrFormat::from_innertube(
            &Format {
                itag: 140,
                mime_type: "audio/mp4".to_owned(),
                bitrate: None,
                width: None,
                height: None,
                fps: None,
                quality_label: None,
                audio_quality: None,
                approx_duration_ms: Some(12_500),
                target_duration_sec: Some(5.0),
                content_length: None,
                url: None,
                signature_cipher: None,
            },
            None,
        );
        // Tiled every segmentDurationSec, last clipped (bridge shape).
        assert_eq!(
            format.segment_references(12_500),
            Some(vec![
                ManifestSegment {
                    sequence_number: 1,
                    start_ms: 0,
                    end_ms: 5_000
                },
                ManifestSegment {
                    sequence_number: 2,
                    start_ms: 5_000,
                    end_ms: 10_000
                },
                ManifestSegment {
                    sequence_number: 3,
                    start_ms: 10_000,
                    end_ms: 12_500
                },
            ])
        );
        assert_eq!(format.segment_references(0), None);

        // Measured segments win over the nominal duration, and an
        // invalid measured list is refused, not silently tiled over.
        format.segments = vec![
            ManifestSegment {
                sequence_number: 7,
                start_ms: 0,
                end_ms: 4_000,
            },
            ManifestSegment {
                sequence_number: 8,
                start_ms: 4_000,
                end_ms: 9_000,
            },
        ];
        assert_eq!(format.segment_references(12_500).unwrap().len(), 2);
        format.segments[1].end_ms = 4_000;
        assert_eq!(format.segment_references(12_500), None);

        // No duration and no segments: nothing invented.
        format.segments.clear();
        format.segment_duration_sec = None;
        assert_eq!(format.segment_references(12_500), None);
        format.segment_duration_sec = Some(0.0);
        assert_eq!(format.segment_references(12_500), None);
    }

    #[test]
    fn dash_manifest_uses_measured_timeline_and_format_duration() {
        let base = SabrFormat {
            format_id: FormatId::new(140),
            mime_type: "audio/mp4; codecs=\"mp4a.40.2\"".to_owned(),
            bitrate: Some(128_000),
            width: None,
            height: None,
            fps: None,
            init_range: None,
            index_range: None,
            segment_duration_sec: Some(4.0),
            segments: vec![
                ManifestSegment {
                    sequence_number: 3,
                    start_ms: 0,
                    end_ms: 4_000,
                },
                ManifestSegment {
                    sequence_number: 4,
                    start_ms: 4_000,
                    end_ms: 8_000,
                },
                ManifestSegment {
                    sequence_number: 5,
                    start_ms: 8_000,
                    end_ms: 10_500,
                },
            ],
        };
        let options = ManifestOptions {
            duration_ms: 10_500,
            ..ManifestOptions::default()
        };
        let manifest = dash_manifest(
            &[base.clone()],
            "https://rr1---sn-abc.googlevideo.com/x",
            &options,
        )
        .unwrap();
        assert!(manifest.mpd.contains("startNumber=\"3\""));
        assert!(manifest.mpd.contains("<S t=\"0\" d=\"4000\" r=\"1\"/>"));
        assert!(manifest.mpd.contains("<S t=\"8000\" d=\"2500\"/>"));
        assert!(!manifest.mpd.contains("duration=\"5000\""));

        // Without measured segments the format's own
        // segmentDurationSec paces the template, not the default.
        let unmeasured = SabrFormat {
            segments: Vec::new(),
            ..base
        };
        let manifest = dash_manifest(
            &[unmeasured],
            "https://rr1---sn-abc.googlevideo.com/x",
            &options,
        )
        .unwrap();
        assert!(manifest.mpd.contains("duration=\"4000\""));
        assert!(!manifest.mpd.contains("SegmentTimeline"));
    }

    #[test]
    fn sabr_format_from_innertube_fills_ranges_from_sabr_document() {
        // Player-response fixture: string range bounds, as
        // Innertube sends them, beside the server-ABR URL.
        let raw = serde_json::json!({
            "playabilityStatus": { "status": "OK" },
            "streamingData": {
                "serverAbrStreamingUrl": "https://rr1---sn-abc.googlevideo.com/videoplayback?sabr=1",
                "adaptiveFormats": [
                    { "itag": 140, "mimeType": "audio/mp4; codecs=\"mp4a.40.2\"",
                      "bitrate": 128000,
                      "initRange": { "start": "0", "end": "740" },
                      "indexRange": { "start": "741", "end": "1200" } },
                    { "itag": 251, "mimeType": "audio/webm; codecs=\"opus\"",
                      "bitrate": 160000 }
                ]
            }
        });
        let info = crate::innertube::parse_player_response(&raw).unwrap();
        let document = info.sabr.as_ref().expect("SABR document present");
        let formats: Vec<SabrFormat> = info
            .adaptive_formats
            .iter()
            .zip(&document.adaptive_formats)
            .map(|(format, ranges)| SabrFormat::from_innertube(format, Some(ranges)))
            .collect();
        assert_eq!(formats[0].init_range, Some((0, 740)));
        assert_eq!(formats[0].index_range, Some((741, 1200)));
        // A format the response carried no ranges for stays unset.
        assert_eq!(formats[1].init_range, None);
        assert_eq!(formats[1].index_range, None);

        // Ranges belonging to another itag are not borrowed.
        let mismatched = SabrFormat::from_innertube(
            &info.adaptive_formats[1],
            Some(&document.adaptive_formats[0]),
        );
        assert_eq!(mismatched.init_range, None);
        assert_eq!(mismatched.index_range, None);
    }

    // Synthetic MP4 boxes built by hand for the tests below; no
    // captured YouTube init segment is involved.
    fn mp4_box(kind: &[u8; 4], payload: &[u8]) -> Vec<u8> {
        let mut out = ((payload.len() + 8) as u32).to_be_bytes().to_vec();
        out.extend_from_slice(kind);
        out.extend_from_slice(payload);
        out
    }

    fn sidx_box(
        version: u8,
        timescale: u32,
        earliest: u64,
        first_offset: u64,
        references: &[(u32, u32)],
    ) -> Vec<u8> {
        let mut payload = vec![version, 0, 0, 0];
        payload.extend_from_slice(&1u32.to_be_bytes()); // reference_ID
        payload.extend_from_slice(&timescale.to_be_bytes());
        if version == 0 {
            payload.extend_from_slice(&(earliest as u32).to_be_bytes());
            payload.extend_from_slice(&(first_offset as u32).to_be_bytes());
        } else {
            payload.extend_from_slice(&earliest.to_be_bytes());
            payload.extend_from_slice(&first_offset.to_be_bytes());
        }
        payload.extend_from_slice(&0u16.to_be_bytes()); // reserved
        payload.extend_from_slice(&(references.len() as u16).to_be_bytes());
        for (size, duration) in references {
            payload.extend_from_slice(&size.to_be_bytes());
            payload.extend_from_slice(&duration.to_be_bytes());
            payload.extend_from_slice(&0x8000_0000u32.to_be_bytes()); // startsWithSap
        }
        mp4_box(b"sidx", &payload)
    }

    #[test]
    fn parse_init_index_slices_init_and_sidx_references() {
        let ftyp = mp4_box(b"ftyp", b"isom\x00\x00\x02\x00isomiso6");
        let moov = mp4_box(b"moov", &[0u8; 40]);
        let sidx = sidx_box(0, 1000, 0, 0, &[(100, 5000), (120, 5000)]);
        let mut raw = ftyp.clone();
        raw.extend_from_slice(&moov);
        raw.extend_from_slice(&sidx);
        raw.extend_from_slice(&[0u8; 220]); // media the references name

        let index = parse_init_index(&raw).unwrap();
        let init_end = (ftyp.len() + moov.len() - 1) as u64;
        let index_end = init_end + sidx.len() as u64;
        assert_eq!(
            index.init_range,
            ByteRange {
                start: 0,
                end: init_end
            }
        );
        assert_eq!(
            index.index_range,
            ByteRange {
                start: init_end + 1,
                end: index_end
            }
        );
        assert_eq!(index.init_data, raw[..=init_end as usize]);
        assert_eq!(index.index_data, sidx);
        assert_eq!(index.timescale, 1000);
        assert_eq!(
            index.references,
            vec![
                SidxReference {
                    sequence_number: 1,
                    start_byte: index_end + 1,
                    end_byte: index_end + 100,
                    start_ms: 0,
                    end_ms: 5000,
                },
                SidxReference {
                    sequence_number: 2,
                    start_byte: index_end + 101,
                    end_byte: index_end + 220,
                    start_ms: 5000,
                    end_ms: 10_000,
                },
            ]
        );

        // The ranges land on the format, and rebuilding from those
        // known ranges gives the same structure.
        let mut format = SabrFormat {
            format_id: FormatId::new(137),
            mime_type: "video/mp4".to_owned(),
            bitrate: None,
            width: None,
            height: None,
            fps: None,
            init_range: None,
            index_range: None,
            segment_duration_sec: None,
            segments: Vec::new(),
        };
        index.apply_to(&mut format);
        assert_eq!(format.init_range, Some((0, init_end)));
        assert_eq!(format.index_range, Some((init_end + 1, index_end)));
        assert_eq!(
            format.segments,
            vec![
                ManifestSegment {
                    sequence_number: 1,
                    start_ms: 0,
                    end_ms: 5_000
                },
                ManifestSegment {
                    sequence_number: 2,
                    start_ms: 5_000,
                    end_ms: 10_000
                },
            ]
        );
        assert_eq!(format.segment_duration_sec, Some(5.0));
        assert_eq!(
            InitIndex::from_ranges(&raw, index.init_range, index.index_range).unwrap(),
            index
        );
    }

    #[test]
    fn parse_init_index_reads_version1_times_and_first_offset() {
        let moov = mp4_box(b"moov", &[0u8; 8]);
        // timescale 90000, earliest 90000 (1s), first_offset 16.
        let sidx = sidx_box(1, 90_000, 90_000, 16, &[(50, 450_000)]);
        let mut raw = moov.clone();
        raw.extend_from_slice(&sidx);

        let index = parse_init_index(&raw).unwrap();
        assert_eq!(index.earliest_presentation_time, 90_000);
        assert_eq!(index.first_offset, 16);
        let reference = index.references[0];
        assert_eq!(reference.start_byte, raw.len() as u64 + 16);
        assert_eq!(reference.end_byte, raw.len() as u64 + 65);
        assert_eq!((reference.start_ms, reference.end_ms), (1000, 6000));
    }

    #[test]
    fn parse_init_index_rejects_bad_raw_init_segments() {
        let moov = mp4_box(b"moov", &[0u8; 8]);
        let sidx = sidx_box(0, 1000, 0, 0, &[(100, 5000)]);

        // sidx before moov, and no sidx at all.
        let mut raw = sidx.clone();
        raw.extend_from_slice(&moov);
        assert!(matches!(
            parse_init_index(&raw),
            Err(Error::Protocol(message)) if message.contains("before moov")
        ));
        assert!(matches!(
            parse_init_index(&moov),
            Err(Error::Protocol(message)) if message.contains("no sidx")
        ));

        // Truncated sidx: the error names the needed byte count.
        let mut raw = moov.clone();
        raw.extend_from_slice(&sidx[..sidx.len() - 4]);
        assert!(matches!(
            parse_init_index(&raw),
            Err(Error::Protocol(message)) if message.contains("truncated sidx")
        ));

        // A box declaring more references than it can hold is
        // truncated, judged before the reference list is
        // reserved. (Count field at byte 30 of a version-0 sidx.)
        let mut inflated = sidx.clone();
        inflated[30..32].copy_from_slice(&u16::MAX.to_be_bytes());
        let mut raw = moov.clone();
        raw.extend_from_slice(&inflated);
        assert!(matches!(
            parse_init_index(&raw),
            Err(Error::Protocol(message)) if message.contains("truncated sidx")
        ));

        // A sidx naming no references is not a measured index.
        let mut raw = moov.clone();
        raw.extend(sidx_box(0, 1000, 0, 0, &[]));
        assert!(matches!(
            parse_init_index(&raw),
            Err(Error::Protocol(message)) if message.contains("no references")
        ));

        // Zero timescale and a hierarchical reference are refused,
        // as the source parser refuses them.
        let mut raw = moov.clone();
        raw.extend(sidx_box(0, 0, 0, 0, &[(100, 5000)]));
        assert!(matches!(
            parse_init_index(&raw),
            Err(Error::Protocol(message)) if message.contains("timescale")
        ));
        let mut raw = moov.clone();
        raw.extend(sidx_box(0, 1000, 0, 0, &[(0x8000_0064, 5000)]));
        assert!(matches!(
            parse_init_index(&raw),
            Err(Error::Protocol(message)) if message.contains("hierarchical")
        ));

        // A reference ending at u64::MAX: the next start byte
        // must error, not wrap or panic.
        let mut raw = moov.clone();
        raw.extend(sidx_box(1, 1000, 0, u64::MAX - 69, &[(2, 5000)]));
        assert!(matches!(
            parse_init_index(&raw),
            Err(Error::Protocol(message)) if message.contains("overflow")
        ));

        // Known ranges that do not slice the buffer, or whose index
        // range is not a sidx, are refused instead of guessed.
        let mut raw = moov;
        raw.extend_from_slice(&sidx);
        assert!(InitIndex::from_ranges(
            &raw,
            ByteRange { start: 0, end: 15 },
            ByteRange {
                start: 16,
                end: raw.len() as u64
            },
        )
        .is_err());
        assert!(InitIndex::from_ranges(
            &raw,
            ByteRange { start: 0, end: 15 },
            ByteRange { start: 0, end: 15 },
        )
        .is_err());
        // An empty init range (end one before start) names no
        // init bytes: it must not slice as an empty init segment
        // beside an otherwise valid sidx.
        let empty = ByteRange { start: 16, end: 15 };
        assert!(empty.is_empty());
        assert_eq!(empty.len(), 0);
        assert_eq!(empty.slice(&raw), None);
        assert!(InitIndex::from_ranges(
            &raw,
            empty,
            ByteRange {
                start: 16,
                end: raw.len() as u64 - 1
            },
        )
        .is_err());
    }

    // Synthetic EBML built by hand; no captured WebM stream.
    fn ebml(id: &[u8], payload: &[u8]) -> Vec<u8> {
        let mut out = id.to_vec();
        if payload.len() < 127 {
            out.push(0x80 | payload.len() as u8);
        } else {
            out.push(0x40 | (payload.len() >> 8) as u8);
            out.push(payload.len() as u8);
        }
        out.extend_from_slice(payload);
        out
    }

    fn cue_point(time: u64, cluster_position: Option<u64>) -> Vec<u8> {
        let mut positions = ebml(&[0xf7], &[1]); // CueTrack
        if let Some(position) = cluster_position {
            positions.extend(ebml(&[0xf1], &position.to_be_bytes()));
        }
        let mut point = ebml(&[0xb3], &time.to_be_bytes());
        point.extend(ebml(&[0xb7], &positions));
        ebml(&[0xbb], &point)
    }

    /// EBML header, Segment (unknown size), Info, Tracks, Cues.
    fn webm_raw(info: &[u8], cues_payload: &[u8]) -> (Vec<u8>, usize, usize) {
        let header = ebml(&EBML_HEADER_ID, &[0x42, 0x86, 0x81, 0x01]);
        let mut segment_children = ebml(&[0x15, 0x49, 0xa9, 0x66], info);
        segment_children.extend(ebml(&[0x16, 0x54, 0xae, 0x6b], &[0u8; 8])); // Tracks
        let cues_at = header.len() + 4 + 1 + segment_children.len();
        segment_children.extend(ebml(&EBML_CUES_ID, cues_payload));
        let mut raw = header;
        raw.extend_from_slice(&[0x18, 0x53, 0x80, 0x67, 0xff]); // Segment, unknown size
        let segment_data_at = raw.len();
        raw.extend_from_slice(&segment_children);
        (raw, segment_data_at, cues_at)
    }

    #[test]
    fn parse_init_index_reads_webm_cues_references() {
        let mut info = ebml(&[0x2a, 0xd7, 0xb1], &1_000_000u32.to_be_bytes());
        info.extend(ebml(&[0x44, 0x89], &10_000f64.to_be_bytes()));
        let mut cues = cue_point(0, Some(100));
        cues.extend(cue_point(5_000, Some(600)));
        let (raw, segment_data_at, cues_at) = webm_raw(&info, &cues);

        let index = parse_init_index(&raw).unwrap();
        assert_eq!(
            index.init_range,
            ByteRange {
                start: 0,
                end: cues_at as u64 - 1
            }
        );
        assert_eq!(
            index.index_range,
            ByteRange {
                start: cues_at as u64,
                end: raw.len() as u64 - 1
            }
        );
        assert_eq!(index.timescale, 1000);
        assert_eq!(index.earliest_presentation_time, 0);
        assert_eq!(index.first_offset, segment_data_at as u64);
        assert_eq!(
            index.references,
            vec![
                SidxReference {
                    sequence_number: 1,
                    start_byte: segment_data_at as u64 + 100,
                    end_byte: segment_data_at as u64 + 599,
                    start_ms: 0,
                    end_ms: 5_000,
                },
                SidxReference {
                    sequence_number: 2,
                    start_byte: segment_data_at as u64 + 600,
                    // Last segment runs to the end of the stream.
                    end_byte: u64::MAX,
                    start_ms: 5_000,
                    end_ms: 10_000,
                },
            ]
        );
        // Known ranges rebuild the same structure, as the player's
        // init/index slices do.
        assert_eq!(
            InitIndex::from_ranges(&raw, index.init_range, index.index_range).unwrap(),
            index
        );
    }

    #[test]
    fn ebml_eight_byte_size_vint_reads_known_and_unknown_sizes() {
        // The standard WebM Segment header carries its unknown
        // size as an 8-byte vint; that width must not overflow
        // the mask shift or read as a huge known size.
        let unknown = [
            0xbb, 0x01, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 1, 2, 3,
        ];
        let (element, next) = ebml_element(&unknown, 0).unwrap();
        assert_eq!(element.declared_size, None);
        assert_eq!(element.data, &[1, 2, 3]);
        assert_eq!(next, unknown.len());

        let known = [0xbb, 0x01, 0, 0, 0, 0, 0, 0, 3, 1, 2, 3];
        let (element, next) = ebml_element(&known, 0).unwrap();
        assert_eq!(element.declared_size, Some(3));
        assert_eq!(element.data, &[1, 2, 3]);
        assert_eq!(next, known.len());

        // End to end: the fixture's 1-byte unknown Segment size
        // swapped for the standard 8-byte form shifts every
        // offset by seven and still parses.
        let mut info = ebml(&[0x2a, 0xd7, 0xb1], &1_000_000u32.to_be_bytes());
        info.extend(ebml(&[0x44, 0x89], &10_000f64.to_be_bytes()));
        let (raw, segment_data_at, _) = webm_raw(&info, &cue_point(0, Some(100)));
        let mut spliced = raw[..segment_data_at - 1].to_vec();
        spliced.extend_from_slice(&[0x01, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff]);
        spliced.extend_from_slice(&raw[segment_data_at..]);
        let index = parse_init_index(&spliced).unwrap();
        assert_eq!(index.first_offset, segment_data_at as u64 + 7);
        assert_eq!(
            index.references[0].start_byte,
            segment_data_at as u64 + 7 + 100
        );
    }

    #[test]
    fn parse_init_index_webm_defaults_scale_and_cluster_position() {
        // No TimecodeScale (1 ms default), f32 duration, and a cue
        // without CueClusterPosition reads offset 0, as the source.
        let info = ebml(&[0x44, 0x89], &2_500f32.to_be_bytes());
        let (raw, segment_data_at, _) = webm_raw(&info, &cue_point(0, None));

        let index = parse_init_index(&raw).unwrap();
        assert_eq!(index.timescale, 1000);
        assert_eq!(index.references.len(), 1);
        assert_eq!(index.references[0].start_byte, segment_data_at as u64);
        assert_eq!(
            (index.references[0].start_ms, index.references[0].end_ms),
            (0, 2_500)
        );
    }

    #[test]
    fn parse_init_index_rejects_bad_webm_init_segments() {
        let info = ebml(&[0x44, 0x89], &10_000f64.to_be_bytes());
        let cues = cue_point(0, Some(100));

        // Missing Duration: the source throws, so do we.
        let (raw, _, _) = webm_raw(&[], &cues);
        assert!(matches!(
            parse_init_index(&raw),
            Err(Error::Protocol(message)) if message.contains("Duration")
        ));

        // Truncated Cues: the error names the needed byte count.
        let (raw, _, _) = webm_raw(&info, &cues);
        let truncated = &raw[..raw.len() - 3];
        assert!(matches!(
            parse_init_index(truncated),
            Err(Error::Protocol(message)) if message.contains("truncated Cues")
        ));

        // Cluster before Cues: ranges are not discoverable.
        let header = ebml(&EBML_HEADER_ID, &[0x42, 0x86, 0x81, 0x01]);
        let mut children = ebml(&[0x15, 0x49, 0xa9, 0x66], &info);
        children.extend(ebml(&[0x1f, 0x43, 0xb6, 0x75], &[0u8; 4]));
        children.extend(ebml(&EBML_CUES_ID, &cues));
        let mut raw = header;
        raw.extend_from_slice(&[0x18, 0x53, 0x80, 0x67, 0xff]);
        raw.extend_from_slice(&children);
        assert!(matches!(
            parse_init_index(&raw),
            Err(Error::Protocol(message)) if message.contains("no Cues")
        ));

        // A Cues element with no cue points names no segment.
        let (raw, _, _) = webm_raw(&info, &[]);
        assert!(matches!(
            parse_init_index(&raw),
            Err(Error::Protocol(message)) if message.contains("no cue points")
        ));

        // Backwards cluster positions are refused, not wrapped.
        let mut backwards = cue_point(0, Some(600));
        backwards.extend(cue_point(5_000, Some(100)));
        let (raw, _, _) = webm_raw(&info, &backwards);
        assert!(matches!(
            parse_init_index(&raw),
            Err(Error::Protocol(message)) if message.contains("backwards")
        ));
    }

    #[test]
    fn truncated_ebml_values_and_overlapping_ranges_are_refused() {
        let info = ebml(&[0x44, 0x89], &10_000f64.to_be_bytes());

        // A CueClusterPosition declaring eight bytes with one
        // present must not read as that one byte's offset.
        let mut positions = ebml(&[0xf7], &[1]);
        positions.extend_from_slice(&[0xf1, 0x88, 0x01]);
        let mut point = ebml(&[0xb3], &0u64.to_be_bytes());
        point.extend(ebml(&[0xb7], &positions));
        let (raw, _, _) = webm_raw(&info, &ebml(&[0xbb], &point));
        assert!(matches!(
            parse_init_index(&raw),
            Err(Error::Protocol(message)) if message.contains("truncated EBML")
        ));

        // Caller-named ranges refuse the unknown-size Cues the
        // discovery walk refuses.
        let (raw, _, cues_at) = webm_raw(&info, &cue_point(0, Some(100)));
        let mut unknown = raw.clone();
        unknown[cues_at + EBML_CUES_ID.len()] = 0xff;
        assert!(matches!(
            InitIndex::from_ranges(
                &unknown,
                ByteRange {
                    start: 0,
                    end: cues_at as u64 - 1
                },
                ByteRange {
                    start: cues_at as u64,
                    end: unknown.len() as u64 - 1
                },
            ),
            Err(Error::Protocol(message)) if message.contains("unknown size")
        ));

        // Overlapping ranges each spanning most of the response
        // would copy past the response cap out of one capped
        // buffer; judged before either copy.
        let raw = vec![0u8; MAX_SABR_RESPONSE_BYTES / 2 + 1];
        let whole = ByteRange {
            start: 0,
            end: raw.len() as u64 - 1,
        };
        assert_eq!(
            InitIndex::from_ranges(&raw, whole, whole),
            Err(Error::TooLarge)
        );
    }

    #[test]
    fn init_index_element_loops_are_capped() {
        // The raw cap alone does not bound the walk: a body of
        // minimum-size boxes/elements loops tens of millions of
        // times inside it, the same expansion the UMP metadata
        // budget charges for. One million walked boxes/elements
        // is far past any real init segment (cue references
        // themselves cap at 100_000).
        let mut raw = mp4_box(b"moov", &[0u8; 8]);
        for _ in 0..=1_000_000 {
            raw.extend(mp4_box(b"free", &[]));
        }
        raw.extend(sidx_box(0, 1000, 0, 0, &[(100, 5000)]));
        assert!(matches!(
            parse_init_index(&raw),
            Err(Error::Protocol(message)) if message.contains("too many")
        ));

        // Same for tiny non-CuePoint elements padding the Cues.
        // The Cues size needs a four-byte vint at this length,
        // wider than the ebml() fixture helper writes.
        let info = ebml(&[0x44, 0x89], &10_000f64.to_be_bytes());
        let mut cues_payload = Vec::new();
        for _ in 0..=1_000_000 {
            cues_payload.extend(ebml(&[0xec], &[])); // Void
        }
        cues_payload.extend(cue_point(0, Some(100)));
        let size = cues_payload.len();
        let mut cues = EBML_CUES_ID.to_vec();
        cues.push(0x10 | ((size >> 24) as u8 & 0x0f));
        cues.extend_from_slice(&(size as u32).to_be_bytes()[1..]);
        cues.extend_from_slice(&cues_payload);
        let mut raw = ebml(&EBML_HEADER_ID, &[0x42, 0x86, 0x81, 0x01]);
        raw.extend_from_slice(&[0x18, 0x53, 0x80, 0x67, 0xff]); // Segment, unknown size
        raw.extend(ebml(&[0x15, 0x49, 0xa9, 0x66], &info));
        raw.extend_from_slice(&cues);
        assert!(matches!(
            parse_init_index(&raw),
            Err(Error::Protocol(message)) if message.contains("too many")
        ));
    }

    fn timeline_format(segment_duration_sec: Option<f64>) -> SabrFormat {
        SabrFormat {
            format_id: FormatId::new(140),
            mime_type: "audio/mp4".to_owned(),
            bitrate: None,
            width: None,
            height: None,
            fps: None,
            init_range: None,
            index_range: None,
            segment_duration_sec,
            segments: Vec::new(),
        }
    }

    fn measured(sequence_number: u32, start_ms: u64, end_ms: u64) -> ManifestSegment {
        ManifestSegment {
            sequence_number,
            start_ms,
            end_ms,
        }
    }

    #[test]
    fn segment_timeline_tiling_edge_cases() {
        // An exact multiple leaves no trailing zero-length segment,
        // and a presentation shorter than one segment is one
        // clipped reference, as the bridge tiles them.
        let format = timeline_format(Some(5.0));
        assert_eq!(
            format.segment_references(10_000),
            Some(vec![measured(1, 0, 5_000), measured(2, 5_000, 10_000)])
        );
        assert_eq!(
            format.segment_references(3_000),
            Some(vec![measured(1, 0, 3_000)])
        );

        // Non-finite, negative, and sub-millisecond durations pace
        // nothing; a half millisecond rounds up, as Math.round does.
        for sec in [f64::NAN, f64::INFINITY, -5.0, 0.0004] {
            assert_eq!(timeline_format(Some(sec)).segment_references(10_000), None);
        }
        assert_eq!(
            timeline_format(Some(0.0015)).segment_references(5),
            Some(vec![
                measured(1, 0, 2),
                measured(2, 2, 4),
                measured(3, 4, 5)
            ])
        );

        // The reference cap is exact: 100_000 one-millisecond
        // references tile, one more millisecond refuses.
        let format = timeline_format(Some(0.001));
        assert_eq!(format.segment_references(100_000).unwrap().len(), 100_000);
        assert_eq!(format.segment_references(100_001), None);
        // The cap counts the clipped tail reference too: a step
        // that divides the cap still tiles one past it when the
        // duration runs one millisecond over an exact multiple.
        let format = timeline_format(Some(0.002));
        assert_eq!(format.segment_references(200_000).unwrap().len(), 100_000);
        assert_eq!(format.segment_references(200_001), None);

        // A huge step beside a huge duration ends instead of
        // overflowing the next start.
        let references = timeline_format(Some(1e16))
            .segment_references(u64::MAX)
            .unwrap();
        assert_eq!(references.len(), 2);
        assert_eq!(references[1].end_ms, u64::MAX);
    }

    #[test]
    fn segment_timeline_measured_edge_cases() {
        // A nonzero first start and a time gap are a legal
        // timeline; the measured end may also run past the
        // nominal presentation duration.
        let mut format = timeline_format(Some(5.0));
        format.segments = vec![measured(3, 1_000, 5_000), measured(4, 6_000, 12_000)];
        assert_eq!(format.segment_references(10_000).unwrap().len(), 2);

        // Overlapping entries, a numbering gap, and a repeated
        // number all refuse: $Number$ counts up from the first
        // sequence number, so only consecutive numbering names
        // the segments the server numbered.
        format.segments = vec![measured(3, 0, 5_000), measured(4, 4_999, 9_000)];
        assert_eq!(format.segment_references(10_000), None);
        format.segments = vec![measured(3, 0, 5_000), measured(5, 5_000, 9_000)];
        assert_eq!(format.segment_references(10_000), None);
        format.segments = vec![measured(3, 0, 5_000), measured(3, 5_000, 9_000)];
        assert_eq!(format.segment_references(10_000), None);

        // Equal durations across a gap must not repeat-compress
        // (the repeat would move the second segment earlier);
        // three contiguous equal durations compress to r="2".
        let mut format = timeline_format(None);
        format.segments = vec![measured(1, 0, 4_000), measured(2, 5_000, 9_000)];
        let manifest = dash_manifest(
            &[format.clone()],
            "https://rr1---sn-abc.googlevideo.com/x",
            &ManifestOptions {
                duration_ms: 9_000,
                ..ManifestOptions::default()
            },
        )
        .unwrap();
        assert!(manifest.mpd.contains("<S t=\"0\" d=\"4000\"/>"));
        assert!(manifest.mpd.contains("<S t=\"5000\" d=\"4000\"/>"));
        assert!(!manifest.mpd.contains("d=\"4000\" r=\""));

        format.segments = vec![
            measured(1, 0, 4_000),
            measured(2, 4_000, 8_000),
            measured(3, 8_000, 12_000),
        ];
        let manifest = dash_manifest(
            &[format],
            "https://rr1---sn-abc.googlevideo.com/x",
            &ManifestOptions {
                duration_ms: 12_000,
                ..ManifestOptions::default()
            },
        )
        .unwrap();
        assert!(manifest.mpd.contains("<S t=\"0\" d=\"4000\" r=\"2\"/>"));
    }

    #[test]
    fn segment_timeline_index_and_ump_edge_cases() {
        // sidx times round from the cumulative unscaled time, as
        // the source's Math.round(nativeTime * 1000) does, so
        // 1001/30000 s references stay contiguous in milliseconds.
        let moov = mp4_box(b"moov", &[0u8; 8]);
        let mut raw = moov.clone();
        raw.extend(sidx_box(
            0,
            30_000,
            0,
            0,
            &[(10, 1001), (10, 1001), (10, 1001)],
        ));
        let index = parse_init_index(&raw).unwrap();
        let times: Vec<(u64, u64)> = index
            .references
            .iter()
            .map(|reference| (reference.start_ms, reference.end_ms))
            .collect();
        assert_eq!(times, vec![(0, 33), (33, 67), (67, 100)]);

        // A zero sidx duration, and one too short to reach a
        // millisecond, are refused instead of naming d="0".
        for (timescale, duration) in [(1000, 0), (90_000, 1)] {
            let mut raw = moov.clone();
            raw.extend(sidx_box(0, timescale, 0, 0, &[(10, duration)]));
            assert!(matches!(
                parse_init_index(&raw),
                Err(Error::Protocol(message)) if message.contains("zero milliseconds")
            ));
        }

        // Duplicate cue times and a last cue at the container
        // duration name zero-length WebM segments; refused.
        let info = ebml(&[0x44, 0x89], &10_000f64.to_be_bytes());
        let mut duplicate = cue_point(0, Some(100));
        duplicate.extend(cue_point(0, Some(600)));
        let (raw, _, _) = webm_raw(&info, &duplicate);
        assert!(matches!(
            parse_init_index(&raw),
            Err(Error::Protocol(message)) if message.contains("do not increase")
        ));
        let (raw, _, _) = webm_raw(&info, &cue_point(10_000, Some(100)));
        assert!(matches!(
            parse_init_index(&raw),
            Err(Error::Protocol(message)) if message.contains("do not increase")
        ));

        // A UMP MediaHeader with a negative start or duration
        // (int64 fields 11/12) cannot be placed on a timeline.
        for (field, value) in [(11, -1i64), (12, -5), (11, MAX_SAFE_INTEGER + 1)] {
            let mut payload = Vec::new();
            put_varint_field(&mut payload, 1, 2);
            put_varint_field(&mut payload, 9, 2);
            put_varint_field(&mut payload, 11, 10_000);
            put_varint_field(&mut payload, 12, 5_000);
            put_varint_field(&mut payload, field, value as u64);
            put_bytes_field(&mut payload, 13, &wanted().format_id.encode());
            let mut body = part(part_id::MEDIA_HEADER, &payload);
            body.extend(media_part(part_id::MEDIA, 2, b"audio"));
            body.extend(media_part(part_id::MEDIA_END, 2, b""));
            let parsed = parse_ump_response(&body, &wanted()).unwrap();
            assert_eq!(parsed.media, None);
            assert!(matches!(
                parsed.segment_error,
                Some(Error::Protocol(message)) if message.contains("out of range")
            ));
        }
    }

    #[test]
    fn metadata_payload_padding_and_request_body_are_budgeted() {
        // A policy/context part padded with a huge unknown field
        // carries no copied value, but decoding scans it: the
        // payload itself charges the metadata budget.
        for part_type in [
            part_id::NEXT_REQUEST_POLICY,
            part_id::SABR_CONTEXT_UPDATE,
            part_id::SABR_CONTEXT_SENDING_POLICY,
            part_id::STREAM_PROTECTION_STATUS,
            part_id::RELOAD_PLAYER_RESPONSE,
        ] {
            let mut payload = Vec::new();
            put_bytes_field(&mut payload, 99, &vec![0; MAX_UMP_METADATA_BYTES + 1]);
            let body = part(part_type, &payload);
            assert_eq!(
                parse_ump_response(&body, &wanted()),
                Err(Error::TooLarge),
                "part {part_type}"
            );
        }

        // A hand-built request over the body budget is refused
        // before the transport (and its encode copy) is reached.
        let mut oversized = request();
        oversized.po_token = vec![0; MAX_SABR_REQUEST_BYTES + 1];
        let fake = FakeTransport {
            response: BytesResponse {
                status: 200,
                body: Vec::new(),
            },
            seen: RefCell::new(Vec::new()),
        };
        assert_eq!(post_segment(&fake, &oversized), Err(Error::TooLarge));
        assert!(fake.seen.borrow().is_empty());

        // Stop-then-start in one response keeps Set order: the
        // restarted type moves to the end, stopped types drop out.
        let mut session = SabrSession::new("https://rr1---sn-abc.googlevideo.com/videoplayback");
        let policy = |start: Vec<i32>, stop: Vec<i32>| {
            SabrContextEvent::SendingPolicy(SabrContextSendingPolicy {
                start,
                stop,
                discard: Vec::new(),
            })
        };
        session.apply(&ParsedResponse {
            context_events: vec![
                policy((1..=10).collect(), Vec::new()),
                policy(Vec::new(), (1..=5).collect()),
                policy(vec![3], Vec::new()),
            ],
            ..ParsedResponse::default()
        });
        assert_eq!(session.active_context_types, vec![6, 7, 8, 9, 10, 3]);
    }

    #[test]
    fn negative_backoff_overflowing_context_type_and_unsafe_index_times_are_refused() {
        // A negative backoff malforms its policy part whole, like
        // a backoff past i32: the earlier policy stands, cookie
        // included, instead of the retry wait going negative.
        let mut policy = Vec::new();
        put_varint_field(&mut policy, 4, 250);
        put_bytes_field(&mut policy, 7, b"cookie-bytes");
        let mut body = part(part_id::NEXT_REQUEST_POLICY, &policy);
        let mut negative = Vec::new();
        put_varint_field(&mut negative, 4, (-1i64) as u64);
        put_bytes_field(&mut negative, 7, b"junk");
        body.extend(part(part_id::NEXT_REQUEST_POLICY, &negative));
        let parsed = parse_ump_response(&body, &wanted()).unwrap();
        let policy = parsed.next_request_policy.unwrap();
        assert_eq!(policy.backoff_time_ms, 250);
        assert_eq!(
            policy.playback_cookie.as_deref(),
            Some(&b"cookie-bytes"[..])
        );

        // A context type past i32 malforms its sending-policy
        // part whole, packed or unpacked: the valid types beside
        // it must not start or discard anything.
        let mut packed = Vec::new();
        put_proto_varint(&mut packed, 5);
        put_proto_varint(&mut packed, (1u64 << 32) + 6);
        let mut payload = Vec::new();
        put_bytes_field(&mut payload, 1, &packed);
        let mut body = part(part_id::SABR_CONTEXT_SENDING_POLICY, &payload);
        let mut payload = Vec::new();
        put_varint_field(&mut payload, 3, 7);
        put_varint_field(&mut payload, 3, (1u64 << 32) + 8);
        body.extend(part(part_id::SABR_CONTEXT_SENDING_POLICY, &payload));
        let parsed = parse_ump_response(&body, &wanted()).unwrap();
        assert!(parsed.context_events.is_empty());

        // Index references past the safe-integer timeline lose
        // integer precision in the bridge, like a media header
        // start past it: sidx and WebM cues both refuse them,
        // and measured references naming one pace nothing.
        let moov = mp4_box(b"moov", &[0u8; 8]);
        let mut raw = moov;
        raw.extend(sidx_box(1, 1000, MAX_SAFE_INTEGER as u64, 0, &[(10, 5000)]));
        assert!(matches!(
            parse_init_index(&raw),
            Err(Error::Protocol(message)) if message.contains("safe integer")
        ));
        let info = ebml(
            &[0x44, 0x89],
            &((MAX_SAFE_INTEGER + 5000) as f64).to_be_bytes(),
        );
        let (raw, _, _) = webm_raw(&info, &cue_point(0, Some(100)));
        assert!(matches!(
            parse_init_index(&raw),
            Err(Error::Protocol(message)) if message.contains("safe integer")
        ));
        let mut format = timeline_format(Some(5.0));
        format.segments = vec![measured(1, 0, MAX_SAFE_INTEGER as u64 + 1)];
        assert_eq!(format.segment_references(10_000), None);

        // A nominal segment duration past the same range falls
        // back to the caller's pacing instead of naming a
        // template duration the bridge cannot represent.
        let manifest = dash_manifest(
            &[timeline_format(Some(1e16))],
            "https://rr1---sn-abc.googlevideo.com/x",
            &ManifestOptions {
                duration_ms: 10_000,
                ..ManifestOptions::default()
            },
        )
        .unwrap();
        assert!(manifest.mpd.contains("duration=\"5000\""));
    }

    fn cuepoint_list(identifier: &[u8], total_sec: f64, playhead_sec: f64) -> Vec<u8> {
        let mut cuepoint = Vec::new();
        put_varint_field(&mut cuepoint, 1, 1);
        put_varint_field(&mut cuepoint, 2, 3);
        put_proto_varint(&mut cuepoint, (3 << 3) | 1);
        cuepoint.extend_from_slice(&total_sec.to_le_bytes());
        put_proto_varint(&mut cuepoint, (4 << 3) | 1);
        cuepoint.extend_from_slice(&playhead_sec.to_le_bytes());
        put_bytes_field(&mut cuepoint, 6, identifier);
        let mut time_range = Vec::new();
        put_varint_field(&mut time_range, 1, 7_228_000);
        put_varint_field(&mut time_range, 3, 1000);
        let mut entry = Vec::new();
        put_bytes_field(&mut entry, 1, &cuepoint);
        put_bytes_field(&mut entry, 4, &time_range);
        let mut list = Vec::new();
        put_bytes_field(&mut list, 1, &entry);
        list
    }

    #[test]
    fn cuepoints_decode_report_and_evict_like_the_source() {
        // The JS transport test's captured break: STOP 58s into a
        // 60s break at tick 7_228_000/1000, reported back as
        // start 7_170_000 ms, duration 60_000 ms, state 11.
        let body = part(part_id::CUEPOINT_LIST, &cuepoint_list(b"ad-1", 60.0, 58.0));
        let parsed = parse_ump_response(&body, &wanted()).unwrap();
        assert_eq!(
            parsed.cuepoints,
            vec![SabrCuepoint {
                identifier: "ad-1".to_owned(),
                start_time_ms: 7_170_000,
                duration_ms: 60_000,
            }]
        );
        assert_eq!(parsed.cuepoint_lists.len(), 1);

        let mut session = SabrSession::new("https://rr1---sn-abc.googlevideo.com/x");
        session.apply(&parsed);
        // Re-sent at its STOP event: recorded once, first wins.
        session.apply(&parsed);
        assert_eq!(session.cuepoints.len(), 1);

        let mut req = request();
        req.ssap_cuepoints = session.cuepoints.clone();
        let encoded = req.encode();
        let ssap: Vec<&[u8]> = ProtoFields::new(&encoded)
            .filter_map(|field| match field {
                Ok((24, ProtoValue::Bytes(value))) => Some(value),
                _ => None,
            })
            .collect();
        assert_eq!(ssap.len(), 1);
        assert_eq!(proto_bytes_field(ssap[0], 7), Some(&b"ad-1"[..]));
        assert_eq!(proto_varint_field(ssap[0], 8), Some(11));
        assert_eq!(proto_varint_field(ssap[0], 10), Some(7_170_000));
        assert_eq!(proto_varint_field(ssap[0], 11), Some(60_000));

        // Past the cap the oldest break is evicted, as the
        // source's Map drops its first key.
        for index in 0..MAX_REPORTED_CUEPOINTS {
            let body = part(
                part_id::CUEPOINT_LIST,
                &cuepoint_list(format!("ad-x{index}").as_bytes(), 1.0, 0.0),
            );
            session.apply(&parse_ump_response(&body, &wanted()).unwrap());
        }
        assert_eq!(session.cuepoints.len(), MAX_REPORTED_CUEPOINTS);
        assert_eq!(session.cuepoints[0].identifier, "ad-x0");
        assert_eq!(
            session.cuepoints[MAX_REPORTED_CUEPOINTS - 1].identifier,
            format!("ad-x{}", MAX_REPORTED_CUEPOINTS - 1)
        );

        // Non-finite seconds, an over-long identifier, and
        // malformed framing report nothing and keep the session.
        // So do a negative or past-safe-integer start/duration:
        // stored, they would echo back as SSAP times at the i64
        // edge (or wrapped past it) on every later request.
        for payload in [
            cuepoint_list(b"nan", f64::NAN, 0.0),
            cuepoint_list(&vec![b'x'; MAX_CUEPOINT_ID_BYTES + 1], 1.0, 0.0),
            cuepoint_list(b"neg-duration", -60.0, 0.0),
            cuepoint_list(b"neg-start", 60.0, 1e9),
            cuepoint_list(b"huge-duration", 1e308, 0.0),
            vec![0x0a, 0x05, 0x01],
        ] {
            let parsed =
                parse_ump_response(&part(part_id::CUEPOINT_LIST, &payload), &wanted()).unwrap();
            assert!(parsed.cuepoints.is_empty(), "{payload:?}");
        }

        // A hand-built break past the parser's time bound is not
        // stored to echo either, as an over-long identifier is not.
        let mut session = SabrSession::new("https://rr1---sn-abc.googlevideo.com/x");
        session.apply(&ParsedResponse {
            cuepoints: vec![
                SabrCuepoint {
                    identifier: "neg".to_owned(),
                    start_time_ms: -1,
                    duration_ms: 60_000,
                },
                SabrCuepoint {
                    identifier: "huge".to_owned(),
                    start_time_ms: 0,
                    duration_ms: MAX_SAFE_INTEGER + 1,
                },
            ],
            ..ParsedResponse::default()
        });
        assert!(session.cuepoints.is_empty());

        // Breaks already stored get the same bound and
        // once-by-identifier rule: an invalid or duplicated
        // stored break is dropped on the next apply instead of
        // echoing (or refusing every later POST) forever.
        let mut session = SabrSession::new("https://rr1---sn-abc.googlevideo.com/x");
        session.cuepoints = vec![
            SabrCuepoint {
                identifier: "neg".to_owned(),
                start_time_ms: -1,
                duration_ms: 60_000,
            },
            SabrCuepoint {
                identifier: "ad-1".to_owned(),
                start_time_ms: 0,
                duration_ms: 60_000,
            },
            SabrCuepoint {
                identifier: "ad-1".to_owned(),
                start_time_ms: 5_000,
                duration_ms: 60_000,
            },
        ];
        session.apply(&ParsedResponse::default());
        assert_eq!(session.cuepoints.len(), 1);
        assert_eq!(session.cuepoints[0].start_time_ms, 0);

        // Filtering runs under the cap, not after cutting to the
        // newest breaks: a full stored list whose extra break is
        // invalid, or a duplicate of the oldest, keeps every
        // valid break and the first occurrence's start.
        for extra in [
            SabrCuepoint {
                identifier: "neg".to_owned(),
                start_time_ms: -1,
                duration_ms: 60_000,
            },
            SabrCuepoint {
                identifier: "ad-0".to_owned(),
                start_time_ms: 5_000,
                duration_ms: 60_000,
            },
        ] {
            let mut session = SabrSession::new("https://rr1---sn-abc.googlevideo.com/x");
            session.cuepoints = (0..MAX_REPORTED_CUEPOINTS)
                .map(|index| SabrCuepoint {
                    identifier: format!("ad-{index}"),
                    start_time_ms: 0,
                    duration_ms: 60_000,
                })
                .collect();
            session.cuepoints.push(extra);
            session.apply(&ParsedResponse::default());
            assert_eq!(session.cuepoints.len(), MAX_REPORTED_CUEPOINTS);
            assert_eq!(session.cuepoints[0].identifier, "ad-0");
            assert_eq!(session.cuepoints[0].start_time_ms, 0);
        }
    }
}

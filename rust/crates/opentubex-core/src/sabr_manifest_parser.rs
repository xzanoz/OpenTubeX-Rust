//! Pure decisions of `src/renderer/helpers/player/SabrManifestParser.js`.
//!
//! Caller boundary: Shaka registration, JSON decoding, networking, segment
//! index objects, timers and live-head listeners stay with the caller. It
//! hands in format fields, times and already-decoded values; URL encoding of
//! format ids also stays with the caller.

pub const MANIFEST_TYPE_SABR: &str = "application/sabr+json";
pub const MANIFEST_TYPE: &str = "SABR";
pub const VIDEO_CODEC_PRIORITIES: [&str; 4] = ["av01", "vp09", "vp9", "avc1"];
pub const LIVE_UPDATE_INTERVAL_MS: u64 = 1000;
pub const MAX_PREDICTED_LIVE_SEGMENTS: i64 = 3;
/// Audio format rejected to avoid a reload (googlevideo issue 42 workaround).
pub const REJECTED_AUDIO_XTAGS: &str = "CgcKAnZiEgEx";
pub const DEFAULT_VIDEO_RESOLUTION: u32 = 360;
pub const CAPTION_KIND: &str = "captions";
pub const UNKNOWN_LANGUAGE: &str = "und";

/// Length of the `data:<mime>,` prefix before the encoded manifest JSON.
pub fn data_uri_prefix_len() -> usize {
    5 + MANIFEST_TYPE_SABR.len() + 1
}

/// Sort key of a video codec, exactly the JS `findIndex` result: an
/// unknown codec is -1 and therefore sorts before every known codec in
/// the stable video sort. That is a source quirk, kept for parity.
pub fn codec_priority(codecs: &str) -> i32 {
    VIDEO_CODEC_PRIORITIES
        .iter()
        .position(|codec| codecs.starts_with(codec))
        .map_or(-1, |index| index as i32)
}

/// Index of the lowest-bitrate format that has a width (the worst video),
/// used for live heads and as the fake video in audio-only playback.
pub fn worst_video_index(formats: &[(Option<u32>, u64)]) -> Option<usize> {
    let mut worst: Option<usize> = None;
    for (index, (width, bitrate)) in formats.iter().enumerate() {
        if width.is_none() {
            continue;
        }
        if worst.is_none_or(|current| *bitrate < formats[current].1) {
            worst = Some(index);
        }
    }
    worst
}

pub fn is_audio_format(mime_type: &str) -> bool {
    mime_type.starts_with("audio/")
}
pub fn is_rejected_audio(xtags: Option<&str>) -> bool {
    xtags == Some(REJECTED_AUDIO_XTAGS)
}

/// Mime type without parameters: `audio/webm; codecs="opus"` -> `audio/webm`.
pub fn base_mime_type(mime_type: &str) -> &str {
    mime_type.split(';').next().unwrap_or(mime_type)
}

/// The `codecs=` parameter value, quoted or not.
pub fn codecs_parameter(mime_type: &str) -> Option<&str> {
    // CODECS_REGEX = /codecs="?([^"]+)"?/ needs at least one non-quote
    // character; without a match the JS indexing throws.
    let rest = mime_type.split("codecs=").nth(1)?;
    let rest = rest.strip_prefix('"').unwrap_or(rest);
    let value = rest.split('"').next().unwrap_or(rest);
    (!value.is_empty()).then_some(value)
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AudioFlags {
    pub is_drc: bool,
    pub is_voice_boost: bool,
    pub is_dubbed: bool,
    pub is_auto_dubbed: bool,
    pub is_descriptive: bool,
    pub is_secondary: bool,
    pub is_original: bool,
}

/// The single role an audio format gets, in source priority order.
pub fn audio_role(flags: AudioFlags) -> Option<&'static str> {
    if flags.is_drc {
        Some("drc")
    } else if flags.is_voice_boost {
        Some("voice-boost")
    } else if flags.is_dubbed {
        Some("dubbed")
    } else if flags.is_auto_dubbed {
        Some("dubbed-auto")
    } else if flags.is_descriptive {
        Some("descriptive")
    } else if flags.is_secondary {
        Some("secondary")
    } else if flags.is_original {
        Some("main")
    } else {
        None
    }
}
pub fn audio_is_primary(flags: AudioFlags) -> bool {
    audio_role(flags) == Some("main")
}

/// Label shown for an audio stream; `has_special` is whether any format in
/// the manifest is DRC or voice-boost.
pub fn audio_label(label: Option<&str>, flags: AudioFlags, has_special: bool) -> Option<String> {
    // An empty label is falsy in JS and falls through to the special case.
    if let Some(label) = label.filter(|label| !label.is_empty()) {
        if flags.is_drc {
            Some(format!("{label} (Stable Volume)"))
        } else if flags.is_voice_boost {
            Some(format!("{label} (Voice Boost)"))
        } else {
            Some(label.to_string())
        }
    } else if has_special {
        if flags.is_drc {
            Some("Stable Volume".to_string())
        } else if flags.is_voice_boost {
            Some("Voice Boost".to_string())
        } else {
            Some("Original".to_string())
        }
    } else {
        None
    }
}

pub fn color_gamut(color_primaries: Option<&str>) -> &'static str {
    if color_primaries == Some("BT2020") {
        "rec2020"
    } else {
        "srgb"
    }
}

/// Segment URL after the scheme; ids must already be URL-encoded by caller.
pub fn segment_url(
    scheme: &str,
    stream_type: &str,
    format_id: &str,
    fake_video_format_id: Option<&str>,
    flags: AudioFlags,
    height: Option<u32>,
) -> String {
    let mut url = format!("{scheme}:{stream_type}?formatId={format_id}");
    if let Some(fake) = fake_video_format_id.filter(|fake| !fake.is_empty()) {
        url += &format!("&videoFormatId={fake}");
    }
    if flags.is_drc {
        url += "&drc";
    } else if flags.is_voice_boost {
        url += "&vb";
    }
    if stream_type == "video" {
        let resolution = height
            .filter(|h| *h > 0)
            .unwrap_or(DEFAULT_VIDEO_RESOLUTION);
        url += &format!("&resolution={resolution}");
    }
    url
}

/// Storyboard sheet geometry: (tiles layout, sheet width, sheet height).
pub fn storyboard_sheet(
    columns: u32,
    rows: u32,
    thumbnail_width: u32,
    thumbnail_height: u32,
) -> (String, u32, u32) {
    (
        format!("{columns}x{rows}"),
        // Server-supplied geometry must not overflow-panic in
        // debug or wrap to a tiny sheet in release.
        thumbnail_width.saturating_mul(columns),
        thumbnail_height.saturating_mul(rows),
    )
}

/// Duration one storyboard sheet covers.
pub fn storyboard_segment_duration(
    interval_ms: f64,
    duration: f64,
    thumbnail_count: u32,
    columns: u32,
    rows: u32,
) -> f64 {
    let interval = if interval_ms > 0.0 {
        interval_ms
    } else {
        duration / f64::from(thumbnail_count)
    };
    interval * f64::from(columns) * f64::from(rows)
}

/// First sequence number of a live window from the reported head.
pub fn live_window_first_sequence(
    head_sequence: i64,
    head_time_ms: f64,
    min_seekable_time_ms: f64,
    target_duration: f64,
) -> i64 {
    let seekable = ((head_time_ms - min_seekable_time_ms) / 1000.0 / target_duration).floor();
    (head_sequence - seekable as i64).max(1)
}

/// How far behind the live edge playback starts.
pub fn live_start_delay(end_time: f64, max_seekable_time_ms: f64, target_duration: f64) -> f64 {
    (end_time - max_seekable_time_ms / 1000.0).max(4.0 * target_duration)
}

/// Last sequence number expected `elapsed_ms` after the head was received,
/// and whether a fresh head should be requested instead of predicting more.
pub fn predicted_live_last(
    head_sequence: i64,
    elapsed_ms: f64,
    target_duration: f64,
) -> (i64, bool) {
    let elapsed_segments = (elapsed_ms / (target_duration * 1000.0)).floor().max(0.0) as i64;
    (
        head_sequence + elapsed_segments.min(MAX_PREDICTED_LIVE_SEGMENTS),
        elapsed_segments > MAX_PREDICTED_LIVE_SEGMENTS,
    )
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LiveSegment {
    pub sequence_number: i64,
    pub start_time: f64,
    pub end_time: f64,
    pub request_time_ms: i64,
}

/// One appended live segment, following the head estimate without overlap.
pub fn appended_live_segment(
    sequence_number: i64,
    head_sequence: i64,
    head_time_ms: f64,
    target_duration: f64,
    previous_end: Option<f64>,
) -> LiveSegment {
    let estimated_start =
        head_time_ms / 1000.0 + (sequence_number - head_sequence) as f64 * target_duration;
    let start_time = previous_end.map_or(estimated_start, |end| end.max(estimated_start));
    let estimated_end = estimated_start + target_duration;
    let end_time = if estimated_end > start_time {
        estimated_end
    } else {
        start_time + target_duration
    };
    LiveSegment {
        sequence_number,
        start_time,
        end_time,
        request_time_ms: ((estimated_start + target_duration / 2.0) * 1000.0).round() as i64,
    }
}

pub fn live_availability_duration(
    end_time: f64,
    min_seekable_time_ms: f64,
    target_duration: f64,
) -> f64 {
    (end_time - min_seekable_time_ms / 1000.0).max(target_duration)
}

/// Segment duration used when re-timing from a delivered segment; estimates
/// outside half to double the target fall back to the target itself.
pub fn retime_duration(
    head_time_ms: f64,
    delivered_start: f64,
    head_sequence: i64,
    delivered_sequence: i64,
    target_duration: f64,
) -> f64 {
    let duration =
        (head_time_ms / 1000.0 - delivered_start) / (head_sequence - delivered_sequence) as f64;
    if duration > target_duration / 2.0 && duration < target_duration * 2.0 {
        duration
    } else {
        target_duration
    }
}

/// Whether a delivered segment already sits where the window places it.
pub fn retime_already_placed(
    window_start_time: Option<f64>,
    delivered_start: f64,
    target_duration: f64,
) -> bool {
    window_start_time.is_some_and(|start| (start - delivered_start).abs() < target_duration / 2.0)
}

/// Live segment reference URI suffix parameters, in source order.
pub fn live_reference_params(
    generation: u64,
    target_duration: f64,
    segment: &LiveSegment,
) -> String {
    format!(
        "&windowGeneration={generation}&targetDurationMs={}&startTimeMs={}&sq={}",
        (target_duration * 1000.0).round() as i64,
        segment.request_time_ms,
        segment.sequence_number
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifest_and_codecs() {
        assert_eq!(data_uri_prefix_len(), 5 + 21 + 1);
        assert_eq!(codec_priority("av01.0.08M.08"), 0);
        assert_eq!(codec_priority("vp9"), 2);
        // JS findIndex: unknown codecs sort first, not last.
        assert_eq!(codec_priority("hvc1"), -1);
        assert!(codec_priority("hvc1") < codec_priority("avc1.640028"));
        assert_eq!(base_mime_type("audio/webm; codecs=\"opus\""), "audio/webm");
        assert_eq!(
            codecs_parameter("audio/webm; codecs=\"opus\""),
            Some("opus")
        );
        assert_eq!(
            codecs_parameter("video/mp4; codecs=avc1.640028"),
            Some("avc1.640028")
        );
        assert_eq!(codecs_parameter("video/mp4"), None);
        assert_eq!(codecs_parameter("video/mp4; codecs=\"\""), None);
        assert_eq!(codecs_parameter("video/mp4; codecs="), None);
    }

    #[test]
    fn worst_video_and_audio_rules() {
        let formats = [
            (None, 10),
            (Some(1280), 500),
            (Some(640), 200),
            (Some(426), 200),
        ];
        assert_eq!(worst_video_index(&formats), Some(2));
        assert_eq!(worst_video_index(&[(None, 1)]), None);
        assert!(is_audio_format("audio/mp4"));
        assert!(is_rejected_audio(Some(REJECTED_AUDIO_XTAGS)));
        assert!(!is_rejected_audio(None));
        let drc = AudioFlags {
            is_drc: true,
            is_original: true,
            ..Default::default()
        };
        assert_eq!(audio_role(drc), Some("drc"));
        assert!(!audio_is_primary(drc));
        assert_eq!(
            audio_label(Some("English"), drc, true).as_deref(),
            Some("English (Stable Volume)")
        );
        assert_eq!(
            audio_label(None, AudioFlags::default(), true).as_deref(),
            Some("Original")
        );
        assert_eq!(audio_label(None, AudioFlags::default(), false), None);
        assert_eq!(
            audio_label(Some(""), AudioFlags::default(), true).as_deref(),
            Some("Original")
        );
        assert_eq!(color_gamut(Some("BT2020")), "rec2020");
        assert_eq!(color_gamut(None), "srgb");
    }

    #[test]
    fn urls_and_storyboards() {
        let vb = AudioFlags {
            is_voice_boost: true,
            ..Default::default()
        };
        assert_eq!(
            segment_url("sabr", "audio", "140", Some("137"), vb, None),
            "sabr:audio?formatId=140&videoFormatId=137&vb"
        );
        assert_eq!(
            segment_url("sabr", "video", "137", None, AudioFlags::default(), None),
            "sabr:video?formatId=137&resolution=360"
        );
        assert_eq!(
            storyboard_sheet(5, 5, 160, 90),
            ("5x5".to_string(), 800, 450)
        );
        assert_eq!(storyboard_segment_duration(0.0, 100.0, 100, 5, 5), 25.0);
        assert_eq!(storyboard_segment_duration(2.0, 100.0, 100, 5, 5), 50.0);
    }

    #[test]
    fn live_window_math() {
        assert_eq!(
            live_window_first_sequence(100, 500_000.0, 200_000.0, 5.0),
            40
        );
        assert_eq!(live_window_first_sequence(10, 500_000.0, 0.0, 5.0), 1);
        assert_eq!(live_start_delay(100.0, 90_000.0, 5.0), 20.0);
        assert_eq!(predicted_live_last(100, 12_000.0, 5.0), (102, false));
        assert_eq!(predicted_live_last(100, 25_000.0, 5.0), (103, true));
        let segment = appended_live_segment(101, 100, 500_000.0, 5.0, Some(506.0));
        assert_eq!(segment.start_time, 506.0);
        assert_eq!(segment.end_time, 510.0);
        assert_eq!(segment.request_time_ms, 507_500);
        assert_eq!(live_availability_duration(510.0, 200_000.0, 5.0), 310.0);
        assert_eq!(retime_duration(530_000.0, 505.0, 105, 100, 5.0), 5.0);
        assert_eq!(retime_duration(600_000.0, 505.0, 105, 100, 5.0), 5.0);
        assert!(retime_already_placed(Some(505.0), 506.0, 5.0));
        assert!(!retime_already_placed(None, 506.0, 5.0));
        assert!(live_reference_params(2, 5.0, &segment).contains("sq=101"));
    }
}

// ---------------------------------------------------------------------------
// Host-ready manifest plan. The caller decodes the manifest JSON into
// `SabrManifestInput` (no JSON dependency in core) and builds its player
// streams from `ManifestPlan`; every selection, ordering, id assignment
// and URL below follows `SabrManifestParser.start` and its stream
// factories. `plan_manifest` returns `None` exactly where the JS throws:
// a created stream without a codecs parameter, audio-only playback or a
// live manifest without a worst video format, a live manifest without
// any audio format for the head request.
// ---------------------------------------------------------------------------

use crate::format_ids::sabr_format_id;
use crate::sabr_live_caption_parser::SABR_LIVE_CAPTION_MIME_TYPE;
use crate::sabr_protocol::SabrLiveHead;

/// `encodeURIComponent`: everything except `A-Za-z0-9-_.!~*'()` is
/// percent-encoded as UTF-8 bytes.
pub fn percent_encode_component(value: &str) -> String {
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

/// `decodeURIComponent` (plus stays a plus), or form decoding when
/// `plus_as_space` is set (query strings). `None` on a malformed escape
/// or invalid UTF-8, where `decodeURIComponent` throws.
pub fn percent_decode(value: &str, plus_as_space: bool) -> Option<String> {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'%' => {
                let hex = value.get(index + 1..index + 3)?;
                out.push(u8::from_str_radix(hex, 16).ok()?);
                index += 3;
            }
            b'+' if plus_as_space => {
                out.push(b' ');
                index += 1;
            }
            byte => {
                out.push(byte);
                index += 1;
            }
        }
    }
    String::from_utf8(out).ok()
}

/// The manifest JSON text inside a `data:application/sabr+json,...`
/// URI. Stricter than the JS, which slices the prefix length off any
/// URI; the caller only ever hands it URIs it built itself.
pub fn manifest_json_from_data_uri(uri: &str) -> Option<String> {
    let encoded = uri
        .strip_prefix("data:")?
        .strip_prefix(MANIFEST_TYPE_SABR)?;
    percent_decode(encoded.strip_prefix(',')?, false)
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct SabrFormatInput {
    pub itag: i64,
    pub last_modified: Option<String>,
    pub mime_type: String,
    pub xtags: Option<String>,
    pub bitrate: u64,
    pub init_range: (u64, u64),
    pub index_range: (u64, u64),
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub frame_rate: Option<f64>,
    pub language: Option<String>,
    pub audio_sample_rate: Option<u32>,
    pub audio_channels: Option<u32>,
    pub flags: AudioFlags,
    pub spatial_audio: bool,
    pub label: Option<String>,
    pub color_primaries: Option<String>,
    pub color_transfer_characteristics: Option<String>,
}

impl SabrFormatInput {
    pub fn format_id(&self) -> String {
        sabr_format_id(
            self.itag,
            self.last_modified.as_deref(),
            self.xtags.as_deref(),
        )
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SabrCaptionInput {
    pub id: String,
    pub label: String,
    pub mime_type: String,
    pub language: String,
    pub url: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SabrLiveCaptionInput {
    pub itag: i64,
    pub last_modified: Option<String>,
    pub xtags: Option<String>,
    pub label: String,
    pub language: String,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct SabrStoryboardInput {
    pub template_url: String,
    pub mime_type: String,
    pub columns: u32,
    pub rows: u32,
    pub thumbnail_count: u32,
    pub thumbnail_width: u32,
    pub thumbnail_height: u32,
    pub storyboard_count: u32,
    pub interval: f64,
}

/// The decoded manifest. Chapters are absent: the parser ignores them
/// (`chapterStreams: []`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SabrManifestInput {
    pub scheme: String,
    pub duration: f64,
    /// `live.targetDurationSec`; `Some` makes the manifest live.
    pub live_target_duration: Option<f64>,
    pub formats: Vec<SabrFormatInput>,
    pub live_captions: Vec<SabrLiveCaptionInput>,
    pub captions: Vec<SabrCaptionInput>,
    pub storyboards: Vec<SabrStoryboardInput>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct StreamPlan {
    pub id: usize,
    /// "audio" or "video".
    pub kind: &'static str,
    pub original_id: String,
    pub mime_type: String,
    pub codecs: String,
    pub full_mime_type: String,
    pub bandwidth: u64,
    pub label: Option<String>,
    pub language: String,
    pub original_language: Option<String>,
    pub roles: Vec<&'static str>,
    pub primary: bool,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub frame_rate: Option<f64>,
    pub audio_sample_rate: Option<u32>,
    pub channels_count: Option<u32>,
    pub spatial_audio: bool,
    pub color_gamut: &'static str,
    /// "SDR", "PQ" or "HLG" (video only; audio keeps "SDR").
    pub hdr: &'static str,
    /// Base segment URL; live references append `live_reference_params`.
    pub segment_url: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VariantPlan {
    pub id: usize,
    pub audio_stream_id: usize,
    pub video_stream_id: Option<usize>,
    pub bandwidth: u64,
    pub language: String,
    pub primary: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextStreamPlan {
    pub id: usize,
    pub original_id: String,
    pub mime_type: String,
    pub label: String,
    pub language: String,
    pub kind: &'static str,
    /// Caption file URL for VOD captions; live captions use the
    /// segment URL instead, like media.
    pub url: Option<String>,
    pub segment_url: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ImageReferencePlan {
    pub start_time: f64,
    pub end_time: f64,
    pub url: String,
    pub interval: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ImageStreamPlan {
    pub id: usize,
    pub mime_type: String,
    pub tiles_layout: String,
    pub width: u32,
    pub height: u32,
    pub references: Vec<ImageReferencePlan>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ManifestPlan {
    pub manifest_type: &'static str,
    /// `None` for live (start at the live edge), `Some(0)` for VOD.
    pub start_time: Option<f64>,
    pub is_live: bool,
    pub fake_video_format_id: Option<String>,
    /// Head request URI for live manifests.
    pub live_head_url: Option<String>,
    pub audio_streams: Vec<StreamPlan>,
    pub video_streams: Vec<StreamPlan>,
    pub variants: Vec<VariantPlan>,
    pub text_streams: Vec<TextStreamPlan>,
    pub image_streams: Vec<ImageStreamPlan>,
}

/// HDR level from `colorTransferCharacteristics`.
pub fn hdr_level(color_transfer_characteristics: Option<&str>) -> &'static str {
    match color_transfer_characteristics {
        Some("SMPTEST2084") => "PQ",
        Some("ARIB_STD_B67") => "HLG",
        _ => "SDR",
    }
}

fn stream_plan(
    format: &SabrFormatInput,
    id: usize,
    kind: &'static str,
    scheme: &str,
    fake_video_format_id: Option<&str>,
    has_special_audio: bool,
) -> Option<StreamPlan> {
    let original_id = format.format_id();
    let is_audio = kind == "audio";
    Some(StreamPlan {
        id,
        kind,
        segment_url: segment_url(
            scheme,
            kind,
            &percent_encode_component(&original_id),
            fake_video_format_id
                .map(percent_encode_component)
                .as_deref(),
            format.flags,
            format.height,
        ),
        original_id,
        mime_type: base_mime_type(&format.mime_type).to_string(),
        codecs: codecs_parameter(&format.mime_type)?.to_string(),
        full_mime_type: format.mime_type.clone(),
        bandwidth: format.bitrate,
        label: if is_audio {
            audio_label(format.label.as_deref(), format.flags, has_special_audio)
        } else {
            None
        },
        language: if is_audio {
            format
                .language
                .clone()
                .unwrap_or_else(|| UNKNOWN_LANGUAGE.to_string())
        } else {
            UNKNOWN_LANGUAGE.to_string()
        },
        original_language: if is_audio {
            format.language.clone()
        } else {
            None
        },
        roles: if is_audio {
            audio_role(format.flags).into_iter().collect()
        } else {
            Vec::new()
        },
        primary: is_audio && audio_is_primary(format.flags),
        width: if is_audio { None } else { format.width },
        height: if is_audio { None } else { format.height },
        frame_rate: if is_audio { None } else { format.frame_rate },
        audio_sample_rate: if is_audio {
            format.audio_sample_rate
        } else {
            None
        },
        channels_count: if is_audio {
            format.audio_channels
        } else {
            None
        },
        spatial_audio: is_audio && format.spatial_audio,
        color_gamut: color_gamut(format.color_primaries.as_deref()),
        hdr: hdr_level(format.color_transfer_characteristics.as_deref()),
    })
}

/// Build the full stream/variant plan, mirroring `start`: ids are
/// assigned in format order (rejected audio and, when video is
/// disabled, video formats get none), audio sorts by bandwidth
/// descending, video by codec priority, variants are the audio-major
/// cross product (audio only when video is disabled), then text,
/// live-caption and image streams take the following ids.
/// Input budgets for one manifest plan. Real manifests carry
/// tens of formats and a handful of caption/storyboard streams;
/// without caps the audio-by-video variant cross product and
/// the storyboard reference lists allocate quadratically /
/// unboundedly from server-shaped counts.
const MAX_PLAN_FORMATS: usize = 1024;
const MAX_PLAN_TEXT_STREAMS: usize = 1024;
const MAX_PLAN_STORYBOARDS: usize = 64;
const MAX_PLAN_STORYBOARD_REFERENCES: usize = 100_000;
const MAX_PLAN_VARIANTS: usize = 100_000;

pub fn plan_manifest(input: &SabrManifestInput, disable_video: bool) -> Option<ManifestPlan> {
    if input.formats.len() > MAX_PLAN_FORMATS
        || input.captions.len() > MAX_PLAN_TEXT_STREAMS
        || input.live_captions.len() > MAX_PLAN_TEXT_STREAMS
        || input.storyboards.len() > MAX_PLAN_STORYBOARDS
        || input
            .storyboards
            .iter()
            .map(|storyboard| storyboard.storyboard_count as usize)
            .sum::<usize>()
            > MAX_PLAN_STORYBOARD_REFERENCES
    {
        return None;
    }
    let worst = worst_video_index(
        &input
            .formats
            .iter()
            .map(|format| (format.width, format.bitrate))
            .collect::<Vec<_>>(),
    );
    let is_live = input.live_target_duration.is_some();

    let fake_video_format_id = if disable_video {
        Some(input.formats[worst?].format_id())
    } else {
        None
    };

    let live_head_url = if is_live {
        let audio = input
            .formats
            .iter()
            .find(|format| is_audio_format(&format.mime_type))?;
        let video = &input.formats[worst?];
        Some(format!(
            "{}:live?formatId={}&videoFormatId={}",
            input.scheme,
            percent_encode_component(&audio.format_id()),
            percent_encode_component(&video.format_id())
        ))
    } else {
        None
    };

    let has_special_audio = input
        .formats
        .iter()
        .any(|format| format.flags.is_drc || format.flags.is_voice_boost);

    let mut current_id = 0usize;
    let mut audio_streams = Vec::new();
    let mut video_streams = Vec::new();
    for format in &input.formats {
        if is_audio_format(&format.mime_type) {
            if is_rejected_audio(format.xtags.as_deref()) {
                continue;
            }
            audio_streams.push(stream_plan(
                format,
                current_id,
                "audio",
                &input.scheme,
                fake_video_format_id.as_deref(),
                has_special_audio,
            )?);
            current_id += 1;
        } else if !disable_video {
            video_streams.push(stream_plan(
                format,
                current_id,
                "video",
                &input.scheme,
                None,
                has_special_audio,
            )?);
            current_id += 1;
        }
    }

    // Both JS sorts are stable.
    audio_streams.sort_by(|a, b| b.bandwidth.cmp(&a.bandwidth));
    if !disable_video {
        video_streams.sort_by_key(|stream| codec_priority(&stream.codecs));
    }

    // The cross product is judged before it is built.
    let variant_count = if disable_video {
        audio_streams.len()
    } else {
        audio_streams.len().saturating_mul(video_streams.len())
    };
    if variant_count > MAX_PLAN_VARIANTS {
        return None;
    }
    let mut variants = Vec::new();
    for audio in &audio_streams {
        if disable_video {
            variants.push(VariantPlan {
                id: variants.len(),
                audio_stream_id: audio.id,
                video_stream_id: None,
                bandwidth: audio.bandwidth,
                language: audio.language.clone(),
                primary: audio.primary,
            });
        } else {
            for video in &video_streams {
                variants.push(VariantPlan {
                    id: variants.len(),
                    audio_stream_id: audio.id,
                    video_stream_id: Some(video.id),
                    bandwidth: audio.bandwidth.saturating_add(video.bandwidth),
                    language: audio.language.clone(),
                    primary: audio.primary,
                });
            }
        }
    }

    let mut text_streams = Vec::new();
    for caption in &input.captions {
        text_streams.push(TextStreamPlan {
            id: current_id,
            original_id: caption.id.clone(),
            mime_type: caption.mime_type.clone(),
            label: caption.label.clone(),
            language: caption.language.clone(),
            kind: CAPTION_KIND,
            url: Some(caption.url.clone()),
            segment_url: None,
        });
        current_id += 1;
    }
    if is_live {
        for format in &input.live_captions {
            let original_id = sabr_format_id(
                format.itag,
                format.last_modified.as_deref(),
                format.xtags.as_deref(),
            );
            text_streams.push(TextStreamPlan {
                id: current_id,
                segment_url: Some(segment_url(
                    &input.scheme,
                    "text",
                    &percent_encode_component(&original_id),
                    fake_video_format_id
                        .as_deref()
                        .map(percent_encode_component)
                        .as_deref(),
                    AudioFlags::default(),
                    None,
                )),
                original_id,
                mime_type: SABR_LIVE_CAPTION_MIME_TYPE.to_string(),
                label: format.label.clone(),
                language: format.language.clone(),
                kind: CAPTION_KIND,
                url: None,
            });
            current_id += 1;
        }
    }

    let mut image_streams = Vec::new();
    for storyboard in &input.storyboards {
        let (tiles_layout, width, height) = storyboard_sheet(
            storyboard.columns,
            storyboard.rows,
            storyboard.thumbnail_width,
            storyboard.thumbnail_height,
        );
        let interval = if storyboard.interval > 0.0 {
            storyboard.interval
        } else {
            input.duration / f64::from(storyboard.thumbnail_count)
        };
        let segment_duration = storyboard_segment_duration(
            storyboard.interval,
            input.duration,
            storyboard.thumbnail_count,
            storyboard.columns,
            storyboard.rows,
        );
        let references = (0..storyboard.storyboard_count)
            .map(|index| {
                let start_time = f64::from(index) * segment_duration;
                ImageReferencePlan {
                    start_time,
                    end_time: (start_time + segment_duration).min(input.duration),
                    // JS string replace only replaces the first `$M`.
                    url: storyboard
                        .template_url
                        .replacen("$M", &index.to_string(), 1),
                    interval,
                }
            })
            .collect();
        image_streams.push(ImageStreamPlan {
            id: current_id,
            mime_type: storyboard.mime_type.clone(),
            tiles_layout,
            width,
            height,
            references,
        });
        current_id += 1;
    }

    Some(ManifestPlan {
        manifest_type: MANIFEST_TYPE,
        start_time: if is_live { None } else { Some(0.0) },
        is_live,
        fake_video_format_id,
        live_head_url,
        audio_streams,
        video_streams,
        variants,
        text_streams,
        image_streams,
    })
}

/// Which segment-index parser a VOD stream uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VodIndexParser {
    Webm,
    Mp4,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VodSegmentIndexPlan {
    /// Byte range of the init data inside the init response buffer.
    pub init_slice: (usize, usize),
    pub index_slice: (usize, usize),
    pub parser: VodIndexParser,
}

/// Slicing plan of `createVodMediaSegmentIndex`: ranges are inclusive
/// in the manifest, `ArrayBuffer.slice` clamps them to the buffer.
pub fn vod_segment_index_plan(
    mime_type: &str,
    init_range: (u64, u64),
    index_range: (u64, u64),
    buffer_len: usize,
) -> VodSegmentIndexPlan {
    let slice = |(start, end): (u64, u64)| {
        let start = (start as usize).min(buffer_len);
        let end = ((end as usize).saturating_add(1)).min(buffer_len);
        (start, end.max(start))
    };
    VodSegmentIndexPlan {
        init_slice: slice(init_range),
        index_slice: slice(index_range),
        parser: if mime_type.ends_with("/webm") {
            VodIndexParser::Webm
        } else {
            VodIndexParser::Mp4
        },
    }
}

/// Outcome of one live-window update tick.
#[derive(Debug, Clone, PartialEq)]
pub struct LiveWindowUpdate {
    pub added: Vec<LiveSegment>,
    /// Predictions ran out and the refresh throttle allows asking for
    /// a fresh head (the caller performs the request).
    pub refresh_head: bool,
}

/// The `SabrLiveWindow` state machine without timers, listeners or
/// player objects: the caller feeds heads and delivered segments and
/// applies `added` to its segment indexes.
#[derive(Debug, Clone, PartialEq)]
pub struct LiveWindow {
    target_duration: f64,
    head: SabrLiveHead,
    segments: Vec<LiveSegment>,
    generation: u64,
    head_refreshed_at_ms: f64,
    /// How far behind the live edge playback starts.
    pub start_delay: f64,
}

impl LiveWindow {
    pub fn new(head: SabrLiveHead, target_duration: f64) -> Self {
        let head_sequence = head.sequence_number as i64;
        let first = live_window_first_sequence(
            head_sequence,
            head.time_ms,
            head.min_seekable_time_ms,
            target_duration,
        );
        let mut window = Self {
            target_duration,
            head,
            segments: Vec::new(),
            generation: 0,
            head_refreshed_at_ms: 0.0,
            start_delay: 0.0,
        };
        window.append(first, head_sequence);
        let end = window
            .segments
            .last()
            .map_or(0.0, |segment| segment.end_time);
        window.start_delay =
            live_start_delay(end, window.head.max_seekable_time_ms, target_duration);
        window
    }

    pub fn segments(&self) -> &[LiveSegment] {
        &self.segments
    }

    pub fn generation(&self) -> u64 {
        self.generation
    }

    pub fn availability_duration(&self) -> f64 {
        let end = self.segments.last().map_or(0.0, |segment| segment.end_time);
        live_availability_duration(end, self.head.min_seekable_time_ms, self.target_duration)
    }

    fn append(&mut self, first: i64, last: i64) -> Vec<LiveSegment> {
        // A head far ahead of the window (or a seekable window
        // reaching far back) must not allocate one segment per
        // sequence number between them: keep only the newest
        // window's worth, as the eviction below would anyway.
        const MAX_LIVE_WINDOW_SEGMENTS: i64 = 100_000;
        let first = first.max(last.saturating_sub(MAX_LIVE_WINDOW_SEGMENTS - 1));
        let mut added = Vec::new();
        for sequence_number in first..=last {
            let previous_end = self.segments.last().map(|segment| segment.end_time);
            let segment = appended_live_segment(
                sequence_number,
                self.head.sequence_number as i64,
                self.head.time_ms,
                self.target_duration,
                previous_end,
            );
            self.segments.push(segment);
            added.push(segment);
        }
        // Cumulative cap too: ticks that evict nothing (a NaN
        // window start, a stalled player) must not grow the
        // window without bound.
        let excess = self
            .segments
            .len()
            .saturating_sub(MAX_LIVE_WINDOW_SEGMENTS as usize);
        if excess > 0 {
            self.segments.drain(..excess);
        }
        added
    }

    /// One `_update` tick at `now_ms`; `window_start` is the player's
    /// segment-availability start used to evict old segments.
    pub fn update(&mut self, now_ms: f64, window_start: f64) -> LiveWindowUpdate {
        let (last_sequence, refresh_head) = {
            let elapsed_ms = now_ms - self.head.received_at_ms;
            let (last, predictions_out) = predicted_live_last(
                self.head.sequence_number as i64,
                elapsed_ms,
                self.target_duration,
            );
            let refresh = predictions_out
                && now_ms - self.head_refreshed_at_ms >= self.target_duration * 1000.0;
            if refresh {
                self.head_refreshed_at_ms = now_ms;
            }
            (last, refresh)
        };
        let previous_last = self
            .segments
            .last()
            .map_or(last_sequence, |segment| segment.sequence_number);
        let added = self.append(previous_last.saturating_add(1), last_sequence);
        // A newer head can also move the start of the window. When no
        // segment ends after it, the JS findIndex is -1 and nothing is
        // evicted.
        if let Some(first_available) = self
            .segments
            .iter()
            .position(|segment| segment.end_time > window_start)
        {
            if first_available > 0 {
                self.segments.drain(..first_available);
            }
        }
        LiveWindowUpdate {
            added,
            refresh_head,
        }
    }

    /// A head report; out-of-order heads (audio and video race) are
    /// ignored, as in the JS listener.
    pub fn on_head(
        &mut self,
        head: SabrLiveHead,
        now_ms: f64,
        window_start: f64,
    ) -> Option<LiveWindowUpdate> {
        if head.sequence_number < self.head.sequence_number {
            return None;
        }
        self.head = head;
        Some(self.update(now_ms, window_start))
    }

    /// Renumber and re-time from a delivered segment (`_retime`).
    /// Returns whether the window changed; the caller then rewrites
    /// its references from `segments()` and the new generation.
    pub fn retime(
        &mut self,
        window_sequence_number: i64,
        window_generation: u64,
        sequence_number: i64,
        start_ms: f64,
        now_ms: f64,
        window_start: f64,
    ) -> bool {
        if window_generation != self.generation || self.segments.is_empty() {
            return false;
        }
        let first = self.segments[0].sequence_number;
        let last = self.segments.last().unwrap().sequence_number;
        let start = start_ms / 1000.0;
        let delivered_start = sequence_number
            .checked_sub(first)
            .and_then(|index| usize::try_from(index).ok())
            .and_then(|index| self.segments.get(index))
            .map(|segment| segment.start_time);
        if !start.is_finite()
            || retime_already_placed(delivered_start, start, self.target_duration)
            || !(first..=last).contains(&window_sequence_number)
            || sequence_number > last
        {
            return false;
        }

        let head_sequence = self.head.sequence_number as i64;
        let duration = retime_duration(
            self.head.time_ms,
            start,
            head_sequence,
            sequence_number,
            self.target_duration,
        );
        let offset = sequence_number.saturating_sub(window_sequence_number);
        for segment in &mut self.segments {
            segment.sequence_number = segment.sequence_number.saturating_add(offset);
            segment.start_time =
                start + segment.sequence_number.saturating_sub(sequence_number) as f64 * duration;
            segment.end_time = segment.start_time + duration;
            segment.request_time_ms =
                ((segment.start_time + duration / 2.0) * 1000.0).round() as i64;
        }
        self.generation += 1;
        // Longer segments leave fewer of them up to the head.
        if let Some(kept) = self
            .segments
            .iter()
            .position(|segment| segment.sequence_number > last)
        {
            self.segments.truncate(kept);
        }
        // Shorter segments leave more of them up to the head.
        if !self.segments.is_empty() {
            self.update(now_ms, window_start);
        }
        true
    }

    /// Full live reference URI for one segment of a stream.
    pub fn reference_url(&self, segment_url: &str, segment: &LiveSegment) -> String {
        format!(
            "{segment_url}{}",
            live_reference_params(self.generation, self.target_duration, segment)
        )
    }
}

#[cfg(test)]
mod host_tests {
    use super::*;

    fn format(itag: i64, mime_type: &str, bitrate: u64) -> SabrFormatInput {
        SabrFormatInput {
            itag,
            last_modified: Some("1".to_string()),
            mime_type: mime_type.to_string(),
            bitrate,
            ..Default::default()
        }
    }

    fn manifest() -> SabrManifestInput {
        let mut audio = format(140, "audio/mp4; codecs=\"mp4a.40.2\"", 128_000);
        audio.language = Some("en".to_string());
        audio.flags.is_original = true;
        let mut rejected = format(251, "audio/webm; codecs=\"opus\"", 160_000);
        rejected.xtags = Some(REJECTED_AUDIO_XTAGS.to_string());
        let mut avc = format(137, "video/mp4; codecs=\"avc1.640028\"", 2_000_000);
        avc.width = Some(1920);
        avc.height = Some(1080);
        let mut unknown = format(999, "video/mp4; codecs=\"hvc1.1\"", 500_000);
        unknown.width = Some(640);
        unknown.height = Some(360);
        let mut av1 = format(399, "video/webm; codecs=\"av01.0.08M.08\"", 1_000_000);
        av1.width = Some(1280);
        av1.height = Some(720);
        SabrManifestInput {
            scheme: "sabr".to_string(),
            duration: 100.0,
            formats: vec![avc, audio, rejected, unknown, av1],
            captions: vec![SabrCaptionInput {
                id: "en".to_string(),
                label: "English".to_string(),
                mime_type: "text/vtt".to_string(),
                language: "en".to_string(),
                url: "https://example.invalid/en.vtt".to_string(),
            }],
            storyboards: vec![SabrStoryboardInput {
                template_url: "https://example.invalid/sb/$M/$M.jpg".to_string(),
                mime_type: "image/jpeg".to_string(),
                columns: 5,
                rows: 5,
                thumbnail_count: 100,
                thumbnail_width: 160,
                thumbnail_height: 90,
                storyboard_count: 4,
                interval: 0.0,
            }],
            ..Default::default()
        }
    }

    #[test]
    fn data_uri_round_trip() {
        let json = "{\"scheme\":\"sabr\",\"title\":\"a+b c\"}";
        let uri = format!(
            "data:{MANIFEST_TYPE_SABR},{}",
            percent_encode_component(json)
        );
        assert_eq!(manifest_json_from_data_uri(&uri).as_deref(), Some(json));
        assert_eq!(manifest_json_from_data_uri("data:text/plain,{}"), None);
        assert_eq!(
            manifest_json_from_data_uri("data:application/sabr+json,%zz"),
            None
        );
        assert_eq!(percent_decode("a+b", false).as_deref(), Some("a+b"));
        assert_eq!(percent_decode("a+b", true).as_deref(), Some("a b"));
    }

    #[test]
    fn plan_ids_sorting_and_variants() {
        let plan = plan_manifest(&manifest(), false).unwrap();
        assert_eq!(plan.start_time, Some(0.0));
        assert_eq!(plan.audio_streams.len(), 1);
        assert_eq!(plan.audio_streams[0].id, 1);
        assert!(plan.audio_streams[0].primary);
        // Unknown codec first (findIndex -1), then av01, then avc1.
        let video_ids: Vec<usize> = plan.video_streams.iter().map(|s| s.id).collect();
        assert_eq!(video_ids, [2, 3, 0]);
        assert_eq!(plan.variants.len(), 3);
        assert_eq!(plan.variants[0].video_stream_id, Some(2));
        assert_eq!(plan.variants[0].bandwidth, 628_000);
        assert_eq!(plan.text_streams[0].id, 4);
        assert_eq!(plan.image_streams[0].id, 5);
        let image = &plan.image_streams[0];
        assert_eq!(image.references.len(), 4);
        assert_eq!(
            image.references[1].url,
            "https://example.invalid/sb/1/$M.jpg"
        );
        assert_eq!(image.references[3].end_time, 100.0);
    }

    #[test]
    fn plan_audio_only_and_live() {
        let plan = plan_manifest(&manifest(), true).unwrap();
        assert!(plan.video_streams.is_empty());
        // Worst video is the 500k unknown-codec format.
        assert_eq!(plan.fake_video_format_id.as_deref(), Some("999-1-"));
        assert_eq!(
            plan.audio_streams[0].segment_url,
            "sabr:audio?formatId=140-1-&videoFormatId=999-1-"
        );
        assert_eq!(plan.variants.len(), 1);
        assert_eq!(plan.variants[0].video_stream_id, None);

        let mut live = manifest();
        live.live_target_duration = Some(5.0);
        live.live_captions = vec![SabrLiveCaptionInput {
            itag: 386,
            label: "English".to_string(),
            language: "en".to_string(),
            ..Default::default()
        }];
        let plan = plan_manifest(&live, false).unwrap();
        assert_eq!(plan.start_time, None);
        assert_eq!(
            plan.live_head_url.as_deref(),
            Some("sabr:live?formatId=140-1-&videoFormatId=999-1-")
        );
        let live_text = plan.text_streams.last().unwrap();
        assert_eq!(live_text.mime_type, "text/mp4");
        assert_eq!(
            live_text.segment_url.as_deref(),
            Some("sabr:text?formatId=386-0-")
        );
    }

    #[test]
    fn plan_none_where_js_throws() {
        let mut no_codecs = manifest();
        no_codecs.formats[1].mime_type = "audio/mp4".to_string();
        assert!(plan_manifest(&no_codecs, false).is_none());
        // A rejected audio format is skipped before its codecs are read.
        let mut rejected_no_codecs = manifest();
        rejected_no_codecs.formats[2].mime_type = "audio/webm".to_string();
        assert!(plan_manifest(&rejected_no_codecs, false).is_some());
        // Audio-only without any video format cannot name a fake one.
        let mut audio_only = manifest();
        audio_only.formats.retain(|f| is_audio_format(&f.mime_type));
        assert!(plan_manifest(&audio_only, true).is_none());
        assert!(plan_manifest(&audio_only, false).is_some());
        // Live without audio cannot request the head.
        let mut live_no_audio = manifest();
        live_no_audio.live_target_duration = Some(5.0);
        live_no_audio
            .formats
            .retain(|f| !is_audio_format(&f.mime_type));
        assert!(plan_manifest(&live_no_audio, false).is_none());
    }

    #[test]
    fn vod_index_plan_clamps() {
        let plan = vod_segment_index_plan("video/webm", (0, 99), (100, 199), 150);
        assert_eq!(plan.init_slice, (0, 100));
        assert_eq!(plan.index_slice, (100, 150));
        assert_eq!(plan.parser, VodIndexParser::Webm);
        assert_eq!(
            vod_segment_index_plan("video/mp4", (200, 300), (0, 9), 150).init_slice,
            (150, 150)
        );
        assert_eq!(hdr_level(Some("SMPTEST2084")), "PQ");
        assert_eq!(hdr_level(Some("ARIB_STD_B67")), "HLG");
        assert_eq!(hdr_level(Some("BT709")), "SDR");
    }

    fn head(sequence: f64, received_at_ms: f64) -> SabrLiveHead {
        SabrLiveHead {
            sequence_number: sequence,
            time_ms: sequence * 5_000.0,
            min_seekable_time_ms: 0.0,
            max_seekable_time_ms: sequence * 5_000.0,
            received_at_ms,
        }
    }

    #[test]
    fn live_window_lifecycle() {
        let mut window = LiveWindow::new(head(100.0, 0.0), 5.0);
        assert_eq!(window.segments().first().unwrap().sequence_number, 1);
        assert_eq!(window.segments().last().unwrap().sequence_number, 100);
        assert_eq!(window.start_delay, 20.0);

        // Two segments predicted, no refresh yet.
        let update = window.update(12_000.0, 0.0);
        assert_eq!(update.added.len(), 2);
        assert!(!update.refresh_head);
        // Predictions out: refresh once per target duration.
        let update = window.update(25_000.0, 0.0);
        assert_eq!(update.added.len(), 1);
        assert!(update.refresh_head);
        assert!(!window.update(26_000.0, 0.0).refresh_head);
        assert!(window.update(30_000.0, 0.0).refresh_head);

        // Out-of-order head ignored; newer head extends and evicts.
        assert!(window
            .on_head(head(99.0, 30_000.0), 30_000.0, 0.0)
            .is_none());
        let update = window
            .on_head(head(110.0, 30_000.0), 30_000.0, 520.0)
            .unwrap();
        assert_eq!(update.added.last().unwrap().sequence_number, 110);
        assert!(window.segments().first().unwrap().end_time > 520.0);
    }

    #[test]
    fn plan_and_live_window_stay_bounded() {
        // Storyboard references past the budget refuse the plan
        // instead of allocating them.
        let mut flooded = manifest();
        flooded.storyboards[0].storyboard_count = u32::MAX;
        assert!(plan_manifest(&flooded, false).is_none());
        assert_eq!(storyboard_sheet(u32::MAX, 2, u32::MAX, 2).1, u32::MAX);
        // A head a billion segments out keeps only the newest
        // window instead of allocating every sequence between.
        let window = LiveWindow::new(head(1_000_000_000.0, 0.0), 5.0);
        assert_eq!(window.segments().len(), 100_000);
        assert_eq!(
            window.segments().last().unwrap().sequence_number,
            1_000_000_000
        );
    }

    #[test]
    fn live_window_retime() {
        let mut window = LiveWindow::new(head(100.0, 0.0), 5.0);
        // Delivered segment is two numbers ahead of the window estimate.
        assert!(window.retime(98, 0, 100, 490_000.0, 0.0, 0.0));
        assert_eq!(window.generation(), 1);
        assert!(window.segments().iter().all(|s| s.sequence_number <= 100));
        let delivered = *window
            .segments()
            .iter()
            .find(|s| s.sequence_number == 100)
            .unwrap();
        assert_eq!(delivered.start_time, 490.0);
        // Stale generation and already-placed segments do not re-time.
        assert!(!window.retime(98, 0, 100, 480_000.0, 0.0, 0.0));
        assert!(!window.retime(100, 1, 100, 490_500.0, 0.0, 0.0));
        assert!(window
            .reference_url("sabr:video?formatId=1", &delivered)
            .contains("windowGeneration=1"));
    }
}

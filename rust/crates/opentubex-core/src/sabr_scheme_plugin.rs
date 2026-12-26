//! Pure decisions of `src/renderer/helpers/player/SabrSchemePlugin.js`.
//!
//! Caller boundary: Shaka scheme registration, SABR requests, protobuf
//! encoding, PO-token minting, timers, abort signals and player access stay
//! with the caller. It hands in buffered ranges, flags and timestamps.

pub const DEBUG_STORAGE_KEY: &str = "sabrDebugMessageTypes";
pub const DEBUG_MESSAGE_TYPES: [&str; 6] = [
    "SABR_ERROR",
    "SABR_REDIRECT",
    "RELOAD_PLAYER_RESPONSE",
    "STREAM_PROTECTION_STATUS",
    "RELOAD_DUE_TO_BACKOFF",
    "BACKOFF_DETECTED",
];
pub const MAX_PENDING_ATTESTATION_MINTS: u32 = 10;
pub const BACKOFF_WITHOUT_MEDIA_BUDGET_MS: u64 = 20_000;
pub const BACKOFF_ROUNDS_WITHOUT_MEDIA: u32 = 6;
pub const WITHHELD_MEDIA_RELOAD_BUFFER_SECONDS: f64 = 10.0;
pub const WITHHELD_MEDIA_POLL_MS: u64 = 1000;
pub const BACKOFF_STALL_BUFFER_MS: f64 = 500.0;
pub const BACKOFF_BUFFER_POLL_MS: u64 = 250;
pub const LIVE_SEGMENT_POLL_MS: u64 = 500;
pub const MAX_REPORTED_CUEPOINTS: usize = 8;
pub const MAX_DELIVERED_LIVE_SEGMENTS: usize = 512;
pub const LIVE_START_TOLERANCE_SECONDS: f64 = 0.1;
/// Audio, video and captions; SABR sends no captions without both others.
pub const ENABLED_TRACK_TYPES_WITH_CAPTIONS: u32 = 7;
pub const MAX_CUMULATIVE_RETRIES: u32 = 100;

/// Whether a debug message type is enabled by the stored setting value:
/// `ALL`, or a comma-separated list containing the type.
pub fn debug_message_enabled(setting: Option<&str>, message_type: &str) -> bool {
    match setting {
        None => false,
        Some("ALL") => true,
        Some(list) => list.split(',').any(|entry| entry == message_type),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DebugLogLevel {
    Warn,
    Info,
    Error,
}
pub fn debug_log_level(message_type: &str) -> DebugLogLevel {
    match message_type {
        "BACKOFF_DETECTED" => DebugLogLevel::Info,
        "SABR_ERROR"
        | "SABR_REDIRECT"
        | "RELOAD_PLAYER_RESPONSE"
        | "STREAM_PROTECTION_STATUS"
        | "RELOAD_DUE_TO_BACKOFF" => DebugLogLevel::Warn,
        _ => DebugLogLevel::Error,
    }
}

/// JavaScript `parseInt` without a radix: leading space, an optional
/// sign, a `0x` hex prefix, then digits up to the first non-digit.
/// `None` where it yields `NaN`.
pub fn js_parse_int(value: &str) -> Option<i64> {
    let value = value.trim_start();
    let (sign, digits) = match value.strip_prefix('-') {
        Some(rest) => (-1i64, rest),
        None => (1, value.strip_prefix('+').unwrap_or(value)),
    };
    if let Some(hex) = digits
        .strip_prefix("0x")
        .or_else(|| digits.strip_prefix("0X"))
    {
        let digits: String = hex.chars().take_while(|c| c.is_ascii_hexdigit()).collect();
        return i64::from_str_radix(&digits, 16).ok().map(|n| sign * n);
    }
    let digits: String = digits.chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse::<i64>().ok().map(|n| sign * n)
}

/// Sequence number from a segment URI's `sq` parameter (`parseInt`).
pub fn sequence_number_from_uri(uri: &str) -> Option<i64> {
    let query = uri.split('?').nth(1)?;
    query
        .split('&')
        .find_map(|pair| pair.strip_prefix("sq="))
        .and_then(js_parse_int)
}

/// First and last delivered live sequence numbers inside a buffered range,
/// counting a segment by its reported start plus the start tolerance.
/// `None` when less than half a segment is buffered.
pub fn buffered_live_segments(
    buffered_start: f64,
    buffered_end: f64,
    delivered_starts_ms: &[(i64, f64)],
) -> Option<(i64, i64)> {
    let mut range: Option<(i64, i64)> = None;
    for (sequence, start_ms) in delivered_starts_ms {
        let start = start_ms / 1000.0 + LIVE_START_TOLERANCE_SECONDS;
        if start >= buffered_start && start < buffered_end {
            range = Some(match range {
                None => (*sequence, *sequence),
                Some((first, last)) => (first.min(*sequence), last.max(*sequence)),
            });
        }
    }
    range.filter(|(first, last)| first <= last)
}

/// Whether a segment reference counts as buffered by its middle.
pub fn reference_middle_buffered(
    start: f64,
    end: f64,
    buffered_start: f64,
    buffered_end: f64,
) -> bool {
    let middle = (start + end) / 2.0;
    middle >= buffered_start && middle <= buffered_end
}

/// Buffered-range times as SABR wants them: rounded start and duration ms.
pub fn buffered_range_times(buffered_start: f64, buffered_end: f64) -> (i64, i64) {
    (
        (buffered_start * 1000.0).round() as i64,
        ((buffered_end - buffered_start) * 1000.0).round() as i64,
    )
}

/// End segment index of a VOD buffered range; the last end time finds no
/// reference, so it falls back to the final reference.
pub fn vod_end_segment_index(found: Option<i64>, num_references: i64) -> i64 {
    found.unwrap_or(num_references - 1)
}

/// Seconds buffered ahead of the playhead, 0 outside every range.
pub fn buffered_ahead_seconds(current_time: f64, ranges: &[(f64, f64)]) -> f64 {
    ranges
        .iter()
        .find(|(start, end)| *start <= current_time && current_time < *end)
        .map_or(0.0, |(_, end)| end - current_time)
}

/// Enabled track types bitfield for a request.
pub fn enabled_track_types(has_captions: bool, stream_is_audio: bool) -> u32 {
    if has_captions {
        ENABLED_TRACK_TYPES_WITH_CAPTIONS
    } else if stream_is_audio {
        1
    } else {
        0
    }
}

/// Request time for a live segment derived from a delivered neighbor,
/// clamped between the known bounds when the estimate falls outside them.
/// Bounds are (after_ms, before_ms); non-finite sides derive from the other.
pub fn retargeted_live_time_ms(
    sequence_number: i64,
    target_duration_ms: f64,
    neighbor_sequence: i64,
    neighbor_start_ms: f64,
    bounds: (f64, f64),
) -> i64 {
    let (after_bound, before_bound) = bounds;
    let mut time_ms = neighbor_start_ms
        + (sequence_number - neighbor_sequence) as f64 * target_duration_ms
        + 0.5 * target_duration_ms;
    if time_ms <= after_bound || time_ms >= before_bound {
        let after = if after_bound.is_finite() {
            after_bound
        } else {
            before_bound - target_duration_ms
        };
        let before = if before_bound.is_finite() {
            before_bound
        } else {
            after_bound + target_duration_ms
        };
        time_ms = (after + before) / 2.0;
    }
    time_ms.round() as i64
}

/// Updated live time bounds after a neighbor report.
pub fn updated_live_bounds(
    bounds: (f64, f64),
    sequence_number: i64,
    neighbor_sequence: i64,
    neighbor_start_ms: f64,
    player_time_ms: f64,
) -> (f64, f64) {
    if neighbor_sequence < sequence_number {
        (bounds.0.max(player_time_ms), bounds.1)
    } else {
        (bounds.0, bounds.1.min(neighbor_start_ms))
    }
}

/// Partition context updates into sent (active type) and unsent type ids.
pub fn partition_contexts<T: Copy>(
    updates: &[(i64, T)],
    active_types: &[i64],
) -> (Vec<T>, Vec<i64>) {
    let mut sent = Vec::new();
    let mut unsent = Vec::new();
    for (type_id, update) in updates {
        if active_types.contains(type_id) {
            sent.push(*update);
        } else {
            unsent.push(*type_id);
        }
    }
    (sent, unsent)
}

/// How long playback can outlast a backoff; 0 once less than the stall
/// buffer remains, and always 0 before any media was delivered.
pub fn backoff_playable_ms(
    buffered_ahead_seconds: f64,
    playback_rate: f64,
    has_delivered_media: bool,
) -> f64 {
    if !has_delivered_media {
        return 0.0;
    }
    // JS `getPlaybackRate() || 1`: 0 and NaN both fall back to 1.
    let rate = if playback_rate == 0.0 || playback_rate.is_nan() {
        1.0
    } else {
        playback_rate
    };
    buffered_ahead_seconds * 1000.0 / rate - BACKOFF_STALL_BUFFER_MS
}

/// Whether withheld media needs a reload before playback runs out.
pub fn withheld_media_needs_reload(buffered_ahead_seconds: f64) -> bool {
    buffered_ahead_seconds < WITHHELD_MEDIA_RELOAD_BUFFER_SECONDS
}

/// Whether another attestation mint may start.
pub fn can_mint_attestation(
    pending_mints: u32,
    already_minting: bool,
    cleaned_up: bool,
    failed: bool,
) -> bool {
    !already_minting && !cleaned_up && !failed && pending_mints < MAX_PENDING_ATTESTATION_MINTS
}

/// Trim a newest-last list to its cap, dropping the oldest entries.
pub fn trim_to_cap<T>(items: &mut Vec<T>, cap: usize) {
    if items.len() > cap {
        items.drain(..items.len() - cap);
    }
}

/// Stream kind from a SABR URI path segment.
pub fn stream_kind(pathname: &str) -> Option<&'static str> {
    match pathname {
        "audio" => Some("audio"),
        "video" => Some("video"),
        "text" => Some("text"),
        "live" => Some("live"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debug_setting() {
        assert!(debug_message_enabled(Some("ALL"), "SABR_ERROR"));
        assert!(debug_message_enabled(
            Some("BACKOFF_DETECTED,SABR_ERROR"),
            "SABR_ERROR"
        ));
        assert!(!debug_message_enabled(
            Some("BACKOFF_DETECTED"),
            "SABR_ERROR"
        ));
        assert!(!debug_message_enabled(None, "SABR_ERROR"));
        assert_eq!(debug_log_level("BACKOFF_DETECTED"), DebugLogLevel::Info);
        assert_eq!(debug_log_level("SABR_REDIRECT"), DebugLogLevel::Warn);
        assert_eq!(debug_log_level("OTHER"), DebugLogLevel::Error);
    }

    #[test]
    fn buffered_ranges() {
        assert_eq!(
            sequence_number_from_uri("sabr:video?formatId=1&sq=42"),
            Some(42)
        );
        assert_eq!(sequence_number_from_uri("sabr:video?formatId=1"), None);
        let delivered = [(10, 50_000.0), (11, 55_000.0), (12, 60_000.0)];
        assert_eq!(
            buffered_live_segments(50.0, 58.0, &delivered),
            Some((10, 11))
        );
        assert_eq!(buffered_live_segments(0.0, 10.0, &delivered), None);
        assert!(reference_middle_buffered(50.0, 55.0, 52.0, 60.0));
        assert!(!reference_middle_buffered(50.0, 55.0, 53.0, 60.0));
        assert_eq!(buffered_range_times(1.2344, 6.2346), (1234, 5000));
        assert_eq!(vod_end_segment_index(None, 20), 19);
        assert_eq!(
            buffered_ahead_seconds(12.0, &[(0.0, 10.0), (10.0, 20.0)]),
            8.0
        );
        assert_eq!(buffered_ahead_seconds(25.0, &[(10.0, 20.0)]), 0.0);
    }

    #[test]
    fn request_decisions() {
        assert_eq!(enabled_track_types(true, false), 7);
        assert_eq!(enabled_track_types(false, true), 1);
        assert_eq!(enabled_track_types(false, false), 0);
        assert_eq!(
            retargeted_live_time_ms(12, 5000.0, 10, 50_000.0, (f64::NEG_INFINITY, f64::INFINITY)),
            62_500
        );
        assert_eq!(
            retargeted_live_time_ms(12, 5000.0, 10, 50_000.0, (60_000.0, 61_000.0)),
            60_500
        );
        assert_eq!(
            updated_live_bounds((0.0, 100.0), 12, 10, 50.0, 40.0),
            (40.0, 100.0)
        );
        assert_eq!(
            updated_live_bounds((0.0, 100.0), 12, 13, 60.0, 40.0),
            (0.0, 60.0)
        );
        let (sent, unsent) = partition_contexts(&[(1, "a"), (2, "b")], &[2]);
        assert_eq!(sent, ["b"]);
        assert_eq!(unsent, [1]);
    }

    #[test]
    fn backoff_and_caps() {
        assert_eq!(backoff_playable_ms(10.0, 2.0, true), 4500.0);
        assert_eq!(backoff_playable_ms(10.0, 1.0, false), 0.0);
        assert!(withheld_media_needs_reload(5.0));
        assert!(!withheld_media_needs_reload(15.0));
        assert!(can_mint_attestation(9, false, false, false));
        assert!(!can_mint_attestation(10, false, false, false));
        let mut cuepoints: Vec<i32> = (0..12).collect();
        trim_to_cap(&mut cuepoints, MAX_REPORTED_CUEPOINTS);
        assert_eq!(cuepoints.first(), Some(&4));
        assert_eq!(stream_kind("text"), Some("text"));
        assert_eq!(stream_kind("other"), None);
    }
}

// ---------------------------------------------------------------------------
// Host-ready request/response mapping. The caller owns fetching, the
// protobuf codecs and player access; it hands decoded fields in and
// applies the decisions below, which mirror `createSabrTransport`,
// `setupSabrScheme` and the `doRequest` outcome precedence.
// ---------------------------------------------------------------------------

use std::collections::BTreeSet;

use crate::sabr_manifest_parser::percent_decode;
use crate::sabr_protocol::SABR_LIVE_HEAD_TIME_MS;

/// googlevideo `MAX_INT32_VALUE`, the full-buffer marker.
pub const MAX_INT32_VALUE: &str = "2147483647";

fn decode_query_component(value: &str) -> String {
    // URLSearchParams keeps malformed escapes as-is instead of throwing.
    percent_decode(value, true).unwrap_or_else(|| value.replace('+', " "))
}

/// Query parameters of a segment URI, decoded like `URLSearchParams`
/// (first value wins for `get`, as in JS).
pub fn parse_query(query: &str) -> Vec<(String, String)> {
    query
        .split('&')
        .filter(|pair| !pair.is_empty())
        .map(|pair| {
            let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
            (decode_query_component(key), decode_query_component(value))
        })
        .collect()
}

fn query_get<'a>(params: &'a [(String, String)], key: &str) -> Option<&'a str> {
    params
        .iter()
        .find(|(name, _)| name == key)
        .map(|(_, value)| value.as_str())
}

/// The last live segment delivered for one stream kind.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DeliveredLiveSegment {
    pub live_window_sequence_number: i64,
    pub live_window_generation: f64,
    pub sequence_number: i64,
    pub start_ms: f64,
}

/// A parsed segment URI plus the live continuation decision: the
/// transport continues after the previous delivered segment when the
/// window asks for the next estimate, and otherwise asks SABR for the
/// segment containing the requested time (`is_live_lookup`).
#[derive(Debug, Clone, PartialEq)]
pub struct SegmentRequestPlan {
    /// URI pathname: "audio", "video", "text" or "live".
    pub stream_kind: String,
    pub format_id: Option<String>,
    pub video_format_id: Option<String>,
    pub is_init: bool,
    pub is_live_head: bool,
    pub drc: bool,
    pub voice_boost: bool,
    /// Video only; `None` where JS `parseInt` yields NaN.
    pub resolution: Option<i64>,
    pub live_window_sequence_number: Option<i64>,
    pub live_window_generation: f64,
    pub target_duration_ms: Option<f64>,
    pub is_live_lookup: bool,
    /// Sequence number the transport expects SABR to deliver.
    pub sequence_number: Option<i64>,
    pub player_time_ms: String,
}

pub fn parse_segment_request(
    uri: &str,
    previous: Option<&DeliveredLiveSegment>,
) -> SegmentRequestPlan {
    let (path, query) = uri.split_once('?').unwrap_or((uri, ""));
    let stream_kind = path
        .split_once(':')
        .map_or(path, |(_, rest)| rest)
        .trim_start_matches('/')
        .to_string();
    let params = parse_query(query);
    let is_live_head = stream_kind == "live";
    let live_window_sequence_number = query_get(&params, "sq").and_then(js_parse_int);
    // Number(param ?? 0): a malformed value is NaN and never matches a
    // previous generation.
    let live_window_generation = query_get(&params, "windowGeneration")
        .map_or(0.0, |value| value.parse::<f64>().unwrap_or(f64::NAN));
    // Number(param) || undefined: missing, NaN and 0 all mean no target.
    // A negative or non-finite target paces nothing: it would
    // retarget the player time backwards or to NaN-as-zero.
    let target_duration_ms = query_get(&params, "targetDurationMs")
        .and_then(|value| value.parse::<f64>().ok())
        .filter(|value| value.is_finite() && *value > 0.0);

    let mut player_time_ms = if is_live_head {
        SABR_LIVE_HEAD_TIME_MS.to_string()
    } else {
        query_get(&params, "startTimeMs").unwrap_or("0").to_string()
    };
    let mut sequence_number = live_window_sequence_number;
    let mut is_live_lookup = false;
    if let Some(target) = target_duration_ms {
        let continuation = previous.filter(|previous| {
            previous.live_window_generation == live_window_generation
                && previous
                    .live_window_sequence_number
                    .checked_add(1)
                    .is_some_and(|next| Some(next) == live_window_sequence_number)
        });
        match continuation {
            Some(previous) => {
                sequence_number = previous.sequence_number.checked_add(1);
                if previous.start_ms.is_finite() {
                    player_time_ms =
                        format!("{}", (previous.start_ms + 1.5 * target).round() as i64);
                }
            }
            None => is_live_lookup = true,
        }
    }

    SegmentRequestPlan {
        resolution: (stream_kind == "video")
            .then(|| query_get(&params, "resolution").and_then(js_parse_int))
            .flatten(),
        format_id: query_get(&params, "formatId").map(str::to_string),
        video_format_id: query_get(&params, "videoFormatId").map(str::to_string),
        is_init: query_get(&params, "init").is_some(),
        drc: query_get(&params, "drc").is_some(),
        voice_boost: query_get(&params, "vb").is_some(),
        stream_kind,
        is_live_head,
        live_window_sequence_number,
        live_window_generation,
        target_duration_ms,
        is_live_lookup,
        sequence_number,
        player_time_ms,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BufferedRangePlan {
    pub format_id: String,
    pub start_time_ms: String,
    pub duration_ms: String,
    pub start_segment_index: i64,
    pub end_segment_index: i64,
    /// Only the bogus full-buffer range carries a time range.
    pub time_range: Option<(String, String, u32)>,
}

/// The bogus range that tells the server to send nothing for a format.
pub fn full_buffer_range(format_id: &str) -> BufferedRangePlan {
    BufferedRangePlan {
        format_id: format_id.to_string(),
        start_time_ms: "0".to_string(),
        duration_ms: MAX_INT32_VALUE.to_string(),
        start_segment_index: MAX_INT32_VALUE.parse().unwrap(),
        end_segment_index: MAX_INT32_VALUE.parse().unwrap(),
        time_range: Some(("0".to_string(), MAX_INT32_VALUE.to_string(), 1000)),
    }
}

/// One segment reference as the buffered-range mapping sees it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ReferenceSpan {
    pub start_time: f64,
    pub end_time: f64,
    /// Live sequence number from the reference URI; unused for VOD.
    pub sequence_number: i64,
}

fn find_reference(references: &[ReferenceSpan], time: f64) -> Option<usize> {
    references
        .iter()
        .position(|reference| reference.start_time <= time && time < reference.end_time)
}

/// Live buffered bounds from reference middles, the fallback when no
/// delivered segment starts are known. `num_evicted` shifts positions
/// the way Shaka's segment index counts them.
pub fn buffered_live_segments_from_references(
    buffered_start: f64,
    buffered_end: f64,
    references: &[ReferenceSpan],
    num_evicted: i64,
) -> (i64, i64) {
    let get = |position: i64| {
        usize::try_from(position - num_evicted)
            .ok()
            .and_then(|index| references.get(index))
    };
    let middle = |reference: &ReferenceSpan| (reference.start_time + reference.end_time) / 2.0;

    let first_position = find_reference(references, buffered_start)
        .map_or(num_evicted, |index| index as i64 + num_evicted);
    let mut first = get(first_position);
    if first.is_some_and(|reference| middle(reference) < buffered_start) {
        first = get(first_position + 1).or(first);
    }

    let last_position = find_reference(references, buffered_end)
        .map_or(num_evicted + references.len() as i64 - 1, |index| {
            index as i64 + num_evicted
        });
    let mut last = get(last_position);
    if last.is_some_and(|reference| middle(reference) > buffered_end) {
        last = get(last_position - 1).or(last);
    }

    (
        first.map_or(0, |reference| reference.sequence_number),
        last.map_or(0, |reference| reference.sequence_number),
    )
}

/// `createBufferedRange`: `None` when a live range holds less than
/// half a segment. Delivered starts win over reference estimates.
pub fn create_buffered_range(
    format_id: &str,
    buffered: (f64, f64),
    is_live: bool,
    delivered_starts_ms: &[(i64, f64)],
    references: &[ReferenceSpan],
    num_evicted: i64,
) -> Option<BufferedRangePlan> {
    // No references and no delivered starts name no segment:
    // the index math below would otherwise invent index 0/-1.
    if references.is_empty() && delivered_starts_ms.is_empty() {
        return None;
    }
    let (start_segment_index, end_segment_index) = if is_live {
        let bounds = if delivered_starts_ms.is_empty() {
            buffered_live_segments_from_references(buffered.0, buffered.1, references, num_evicted)
        } else {
            buffered_live_segments(buffered.0, buffered.1, delivered_starts_ms)?
        };
        if bounds.0 > bounds.1 {
            return None;
        }
        bounds
    } else {
        let start = find_reference(references, buffered.0).map_or(0, |index| index as i64);
        // The last end time finds no reference; fall back to the final one.
        let end = vod_end_segment_index(
            find_reference(references, buffered.1).map(|index| index as i64),
            references.len() as i64,
        );
        if end < start {
            return None;
        }
        (start, end)
    };
    let (start_time_ms, duration_ms) = buffered_range_times(buffered.0, buffered.1);
    Some(BufferedRangePlan {
        format_id: format_id.to_string(),
        start_time_ms: start_time_ms.to_string(),
        duration_ms: duration_ms.to_string(),
        start_segment_index,
        end_segment_index,
        time_range: None,
    })
}

/// Where one side's buffered ranges come from in `setupSabrScheme`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RangeSource {
    None,
    /// Bogus full-buffer range: send nothing for this format.
    Full,
    /// The player's real buffered ranges.
    Buffered,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BufferedRangesPlan {
    pub audio: RangeSource,
    pub video: RangeSource,
}

/// Captions report audio and video as fully buffered (SABR sends no
/// captions without both); init requests and requests before a variant
/// is active report nothing; a video request fakes the audio range
/// and an audio request fakes the video range when video is buffered.
pub fn buffered_ranges_plan(
    stream_kind: &str,
    is_init: bool,
    has_active_variant: bool,
    has_audio_buffered: bool,
    has_video_buffered: bool,
) -> BufferedRangesPlan {
    if stream_kind == "text" {
        return BufferedRangesPlan {
            audio: RangeSource::Full,
            video: RangeSource::Full,
        };
    }
    if is_init || !has_active_variant || (!has_audio_buffered && !has_video_buffered) {
        return BufferedRangesPlan {
            audio: RangeSource::None,
            video: RangeSource::None,
        };
    }
    BufferedRangesPlan {
        audio: if stream_kind == "video" {
            RangeSource::Full
        } else {
            RangeSource::Buffered
        },
        video: if stream_kind == "audio" && has_video_buffered {
            RangeSource::Full
        } else {
            RangeSource::Buffered
        },
    }
}

/// The audio track a video request assumes before a variant is active:
/// the highest-bandwidth main-role track, last one winning ties, or
/// any track when none is main (some trailers only have dubbed).
/// Candidates are (is_main, audio_bandwidth).
pub fn probable_audio_index(candidates: &[(bool, f64)]) -> Option<usize> {
    let main: Vec<usize> = candidates
        .iter()
        .enumerate()
        .filter(|(_, (is_main, _))| *is_main)
        .map(|(index, _)| index)
        .collect();
    let pool: Vec<usize> = if main.is_empty() {
        (0..candidates.len()).collect()
    } else {
        main
    };
    pool.into_iter().reduce(|previous, current| {
        if candidates[current].1 >= candidates[previous].1 {
            current
        } else {
            previous
        }
    })
}

/// DRC / voice-boost enablement: URI flag or the active variant's role.
pub fn audio_flag_enabled(param_present: bool, active_roles: &[&str], role: &str) -> bool {
    param_present || active_roles.contains(&role)
}

/// Fields of one `VideoPlaybackAbrRequest` the transport derives; the
/// caller adds tokens, client info, contexts and cuepoints and encodes.
#[derive(Debug, Clone, PartialEq)]
pub struct AbrRequestPlan {
    pub bandwidth_estimate: String,
    /// Video requests only.
    pub time_since_last_manual_format_selection_ms: Option<&'static str>,
    pub sticky_resolution: Option<i64>,
    pub last_manual_selected_resolution: Option<i64>,
    pub playback_rate: f64,
    pub enabled_track_types_bitfield: u32,
    pub drc_enabled: bool,
    pub enable_voice_boost: bool,
    pub player_time_ms: String,
    pub client_viewport_width: u32,
    pub client_viewport_height: u32,
    pub selected_audio_format_ids: Vec<String>,
    pub selected_video_format_ids: Vec<String>,
    pub selected_caption_format_ids: Vec<String>,
    /// Empty for init requests; otherwise audio, video, caption.
    pub initialization_format_ids: Vec<String>,
    pub buffered_ranges: Vec<BufferedRangePlan>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AbrRequestInput {
    pub stream_kind: String,
    pub is_init: bool,
    pub audio_format_id: String,
    pub video_format_id: String,
    pub caption_format_id: Option<String>,
    pub buffered_ranges: Vec<BufferedRangePlan>,
    pub drc_enabled: bool,
    pub enable_voice_boost: bool,
    pub bandwidth_estimate: f64,
    pub playback_rate: f64,
    pub width: u32,
    pub height: u32,
    pub resolution: Option<i64>,
    pub player_time_ms: String,
}

pub fn plan_abr_request(input: AbrRequestInput) -> AbrRequestPlan {
    let is_video = input.stream_kind == "video";
    let initialization_format_ids = if input.is_init {
        Vec::new()
    } else {
        let mut ids = vec![input.audio_format_id.clone(), input.video_format_id.clone()];
        if let Some(caption) = &input.caption_format_id {
            ids.push(caption.clone());
        }
        ids
    };
    AbrRequestPlan {
        bandwidth_estimate: format!("{}", input.bandwidth_estimate.round() as i64),
        time_since_last_manual_format_selection_ms: is_video.then_some("0"),
        sticky_resolution: if is_video { input.resolution } else { None },
        last_manual_selected_resolution: if is_video { input.resolution } else { None },
        playback_rate: input.playback_rate,
        enabled_track_types_bitfield: enabled_track_types(
            input.caption_format_id.is_some(),
            input.stream_kind == "audio",
        ),
        drc_enabled: input.drc_enabled,
        enable_voice_boost: input.enable_voice_boost,
        player_time_ms: input.player_time_ms,
        client_viewport_width: input.width,
        client_viewport_height: input.height,
        selected_audio_format_ids: vec![input.audio_format_id],
        selected_video_format_ids: vec![input.video_format_id],
        selected_caption_format_ids: input.caption_format_id.into_iter().collect(),
        initialization_format_ids,
        buffered_ranges: input.buffered_ranges,
    }
}

/// `rn` request-number parameter, replacing any existing one like
/// `URLSearchParams.set`.
pub fn with_request_number(url: &str, request_number: u64) -> String {
    // A fragment is never sent; `rn` appended after it would
    // ride the fragment instead of the query.
    let url = url.split('#').next().unwrap_or_default();
    let (base, query) = url.split_once('?').unwrap_or((url, ""));
    let mut params: Vec<String> = query
        .split('&')
        .filter(|pair| !pair.is_empty() && !pair.starts_with("rn=") && *pair != "rn")
        .map(str::to_string)
        .collect();
    params.push(format!("rn={request_number}"));
    format!("{base}?{}", params.join("&"))
}

/// How long to wait out a backoff and whether to emit the countdown
/// event: only while playback actually waits (not text, and either no
/// media yet or the buffer runs out inside the backoff).
pub fn backoff_wait(
    remaining_ms: f64,
    stream_kind: &str,
    buffered_ahead_seconds: f64,
    playback_rate: f64,
    has_delivered_media: bool,
) -> (f64, bool) {
    if stream_kind == "text" {
        return (remaining_ms, false);
    }
    let playable_ms =
        backoff_playable_ms(buffered_ahead_seconds, playback_rate, has_delivered_media);
    if playable_ms > 0.0 {
        (
            remaining_ms.min(playable_ms.max(BACKOFF_BUFFER_POLL_MS as f64)),
            false,
        )
    } else {
        (remaining_ms, true)
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct BackoffCounters {
    pub requested: u32,
    pub time_ms: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackoffOutcome {
    Proceed,
    /// Reload the player: backoffs without media exhausted the budget.
    Reload,
    /// Attestation-pending session: media is being withheld.
    MarkWithheld,
}

/// Counter and outcome update after waiting out a backoff. A token
/// minted during the wait resets the counters instead of counting the
/// round, because the backoffs answered the older token.
pub fn after_backoff_wait(
    counters: &mut BackoffCounters,
    token_changed: bool,
    has_delivered_media: bool,
    attestation_pending: bool,
) -> BackoffOutcome {
    if token_changed {
        *counters = BackoffCounters::default();
    } else {
        counters.requested += 1;
    }
    let exhausted = counters.requested >= BACKOFF_ROUNDS_WITHOUT_MEDIA
        || (counters.requested > 1 && counters.time_ms >= BACKOFF_WITHOUT_MEDIA_BUDGET_MS);
    if !exhausted {
        BackoffOutcome::Proceed
    } else if !has_delivered_media {
        BackoffOutcome::Reload
    } else if attestation_pending {
        BackoffOutcome::MarkWithheld
    } else {
        BackoffOutcome::Proceed
    }
}

/// Whether the reload/retry limit skips a caption segment instead of
/// reloading: stuck captions must not stop audio and video.
pub fn caption_segment_skipped(
    should_reload: bool,
    cumulative_retries: u32,
    stream_kind: &str,
) -> bool {
    (should_reload || cumulative_retries >= MAX_CUMULATIVE_RETRIES) && stream_kind == "text"
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MintDecision {
    Mint,
    Skip,
    /// Cap reached: mark attestation failed and notify once.
    FailAttestation,
}

pub fn mint_decision(
    has_minter: bool,
    already_minting: bool,
    cleaned_up: bool,
    attestation_failed: bool,
    pending_mints: u32,
) -> MintDecision {
    if !has_minter || already_minting || cleaned_up || attestation_failed {
        MintDecision::Skip
    } else if pending_mints >= MAX_PENDING_ATTESTATION_MINTS {
        MintDecision::FailAttestation
    } else {
        MintDecision::Mint
    }
}

/// What a MEDIA_HEADER means for the request. Only the first header of
/// a response is considered; the caller tracks that.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaHeaderDecision {
    /// The requested segment: collect its MEDIA parts.
    Accept,
    /// Another live segment of the requested format: retarget from it.
    Neighbor,
    Ignore,
}

pub fn media_header_decision(
    same_format: bool,
    header_is_init: bool,
    request_is_init: bool,
    is_live_lookup: bool,
    header_segment_number: i64,
    requested_sequence_number: Option<i64>,
    has_target_duration: bool,
) -> MediaHeaderDecision {
    if !same_format {
        return MediaHeaderDecision::Ignore;
    }
    let matches = if request_is_init {
        header_is_init
    } else {
        !header_is_init
            && (is_live_lookup || Some(header_segment_number) == requested_sequence_number)
    };
    if matches {
        MediaHeaderDecision::Accept
    } else if has_target_duration && !header_is_init {
        MediaHeaderDecision::Neighbor
    } else {
        MediaHeaderDecision::Ignore
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StreamProtectionDecision {
    pub attestation_pending: bool,
    /// Status 2 with the current token: mint a fresher one.
    pub mint_po_token: bool,
    /// Status 3: the token is invalid.
    pub invalid_po_token: bool,
}

pub fn stream_protection_decision(
    status: i64,
    request_token_is_current: bool,
) -> StreamProtectionDecision {
    StreamProtectionDecision {
        attestation_pending: status == 2,
        mint_po_token: status == 2 && request_token_is_current,
        invalid_po_token: status == 3,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ContextUpdateDecision {
    pub write_value: bool,
    pub activate: bool,
}

/// `None` for an update without type or value (it also needs no
/// retry); KEEP_EXISTING retains a stored value but activation from
/// `sendByDefault` still applies.
pub fn context_update_decision(
    has_type: bool,
    value_len: usize,
    is_keep_existing: bool,
    already_stored: bool,
    send_by_default: bool,
) -> Option<ContextUpdateDecision> {
    if !has_type || value_len == 0 {
        return None;
    }
    Some(ContextUpdateDecision {
        write_value: !is_keep_existing || !already_stored,
        activate: send_by_default,
    })
}

/// Apply a SABR_CONTEXT_SENDING_POLICY to the active/stored type sets.
pub fn apply_context_sending_policy(
    active_types: &mut BTreeSet<i64>,
    stored_types: &mut BTreeSet<i64>,
    start_policy: &[i64],
    stop_policy: &[i64],
    discard_policy: &[i64],
) {
    active_types.extend(start_policy.iter().copied());
    for type_id in stop_policy {
        active_types.remove(type_id);
    }
    for type_id in discard_policy {
        stored_types.remove(type_id);
    }
}

/// Record a cuepoint id once, evicting the oldest past the cap.
/// Returns whether it was new.
pub fn record_cuepoint_id(ids: &mut Vec<String>, identifier: &str) -> bool {
    if ids.iter().any(|id| id == identifier) {
        return false;
    }
    ids.push(identifier.to_string());
    trim_to_cap(ids, MAX_REPORTED_CUEPOINTS);
    true
}

/// Record a delivered live segment start, refreshing its eviction
/// order and capping the map at the newest entries.
pub fn record_delivered_live_start(
    delivered: &mut Vec<(i64, f64)>,
    sequence_number: i64,
    start_ms: f64,
) {
    delivered.retain(|(sequence, _)| *sequence != sequence_number);
    delivered.push((sequence_number, start_ms));
    trim_to_cap(delivered, MAX_DELIVERED_LIVE_SEGMENTS);
}

/// A context-only handshake whose re-encoded body is unchanged cannot
/// make progress and fails instead of looping. Explicit retry
/// policies and redirects apply to unchanged bodies too.
pub fn retry_body_unchanged(should_retry: bool, previous: &[u8], next: &[u8]) -> bool {
    !should_retry && previous == next
}

/// A live segment that is not out yet is retried at poll pace, not in
/// a tight loop: policy retry with no backoff, no neighbor to
/// retarget from and no context change.
pub fn live_poll_wait_needed(
    should_retry_due_to_policy: bool,
    backoff_time_ms: u64,
    has_target_duration: bool,
    has_neighbor: bool,
    context_update_needs_retry: bool,
) -> bool {
    should_retry_due_to_policy
        && backoff_time_ms == 0
        && has_target_duration
        && !has_neighbor
        && !context_update_needs_retry
}

/// Final classification of one SABR response, in `doRequest` order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResponseOutcome {
    LiveHead,
    Segment,
    InvalidPoToken,
    SabrError,
    IncompleteSegment,
    Retry,
    EmptyResponse,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ResponseFacts {
    pub has_live_head: bool,
    pub received_media: bool,
    pub segment_complete: bool,
    pub invalid_po_token: bool,
    pub has_sabr_error: bool,
    pub should_retry: bool,
    pub context_update_needs_retry: bool,
    pub has_neighbor: bool,
}

pub fn classify_response(facts: ResponseFacts) -> ResponseOutcome {
    if facts.has_live_head {
        ResponseOutcome::LiveHead
    } else if facts.received_media && facts.segment_complete {
        ResponseOutcome::Segment
    } else if facts.invalid_po_token {
        ResponseOutcome::InvalidPoToken
    } else if facts.has_sabr_error {
        ResponseOutcome::SabrError
    } else if facts.received_media {
        ResponseOutcome::IncompleteSegment
    } else if facts.should_retry || facts.context_update_needs_retry || facts.has_neighbor {
        ResponseOutcome::Retry
    } else {
        ResponseOutcome::EmptyResponse
    }
}

/// 401/403 are critical, other bad statuses recoverable.
pub fn http_status_is_critical(status: u16) -> bool {
    status == 401 || status == 403
}

/// The per-attempt failure warning, or `None` when a requested reload
/// aborted the request itself (not a failure).
pub fn failure_warning(
    player_reload_requested: bool,
    uri: &str,
    reason: &str,
    status: Option<u16>,
    received_bytes: Option<u64>,
    expected_bytes: Option<u64>,
    elapsed_ms: u64,
) -> Option<String> {
    if player_reload_requested {
        return None;
    }
    let mut facts = Vec::new();
    if let Some(status) = status {
        facts.push(format!("HTTP {status}"));
    }
    if let Some(received) = received_bytes {
        facts.push(match expected_bytes {
            Some(expected) => format!("received {received} of {expected} media bytes"),
            None => format!("received {received} media bytes"),
        });
    }
    facts.push(format!("after {elapsed_ms} ms"));
    Some(format!(
        "SABR request {uri} failed: {reason} ({})",
        facts.join(", ")
    ))
}

/// Reset-once timeout state: long backoffs reset the request timeout
/// only the first time.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TimeoutResetOnce {
    reset_count: u32,
}

impl TimeoutResetOnce {
    /// Returns whether this call performs the reset.
    pub fn reset_once(&mut self) -> bool {
        if self.reset_count > 0 {
            return false;
        }
        self.reset_count += 1;
        true
    }
}

#[cfg(test)]
mod host_tests {
    use super::*;

    #[test]
    fn parse_segment_requests() {
        let plan = parse_segment_request(
            "sabr:video?formatId=137-1-&resolution=720&windowGeneration=2&targetDurationMs=5000&startTimeMs=507500&sq=102",
            None,
        );
        assert_eq!(plan.stream_kind, "video");
        assert_eq!(plan.resolution, Some(720));
        assert!(plan.is_live_lookup);
        assert_eq!(plan.sequence_number, Some(102));
        assert_eq!(plan.player_time_ms, "507500");

        // Continuation after the previous delivered segment.
        let previous = DeliveredLiveSegment {
            live_window_sequence_number: 101,
            live_window_generation: 2.0,
            sequence_number: 105,
            start_ms: 500_000.0,
        };
        let plan = parse_segment_request(
            "sabr:video?formatId=137-1-&windowGeneration=2&targetDurationMs=5000&startTimeMs=507500&sq=102",
            Some(&previous),
        );
        assert!(!plan.is_live_lookup);
        assert_eq!(plan.sequence_number, Some(106));
        assert_eq!(plan.player_time_ms, "507500");

        // A re-timing generation change breaks the continuation.
        let plan = parse_segment_request(
            "sabr:audio?formatId=140-1-&drc&windowGeneration=3&targetDurationMs=5000&sq=102",
            Some(&previous),
        );
        assert!(plan.is_live_lookup);
        assert!(plan.drc);

        let head = parse_segment_request("sabr:live?formatId=140-1-&videoFormatId=137-1-", None);
        assert!(head.is_live_head);
        assert_eq!(head.player_time_ms, SABR_LIVE_HEAD_TIME_MS);
        assert_eq!(head.video_format_id.as_deref(), Some("137-1-"));

        let init = parse_segment_request("sabr:audio?formatId=140-1-&init", None);
        assert!(init.is_init);
        assert_eq!(init.player_time_ms, "0");
        assert_eq!(init.target_duration_ms, None);
        // Encoded format ids and plus-as-space query decoding.
        let encoded = parse_segment_request("sabr:audio?formatId=140-1-a%2Bb+c", None);
        assert_eq!(encoded.format_id.as_deref(), Some("140-1-a+b c"));
        assert_eq!(sequence_number_from_uri("sabr:video?sq=42abc"), Some(42));
        assert_eq!(sequence_number_from_uri("sabr:video?sq=0x10"), Some(16));
        assert_eq!(sequence_number_from_uri("sabr:video?sq="), None);
    }

    #[test]
    fn buffered_range_mapping() {
        let references: Vec<ReferenceSpan> = (0..4)
            .map(|index| ReferenceSpan {
                start_time: index as f64 * 5.0,
                end_time: index as f64 * 5.0 + 5.0,
                sequence_number: 100 + index,
            })
            .collect();
        // VOD: end at the last end time falls back to the final reference.
        let range = create_buffered_range("137", (0.0, 20.0), false, &[], &references, 0).unwrap();
        assert_eq!((range.start_segment_index, range.end_segment_index), (0, 3));
        assert_eq!(range.duration_ms, "20000");
        // Live from reference middles: 6s..14s covers segments 101..102.
        let range = create_buffered_range("137", (6.0, 14.0), true, &[], &references, 0).unwrap();
        assert_eq!(
            (range.start_segment_index, range.end_segment_index),
            (101, 102)
        );
        // Delivered starts win; less than half a segment is no range.
        let delivered = [(101, 5_000.0), (102, 10_000.0)];
        assert!(
            create_buffered_range("137", (0.0, 4.0), true, &delivered, &references, 0).is_none()
        );
        let range =
            create_buffered_range("137", (5.0, 12.0), true, &delivered, &references, 0).unwrap();
        assert_eq!(
            (range.start_segment_index, range.end_segment_index),
            (101, 102)
        );
        // No references and no delivered starts: no range,
        // not an invented index 0/-1 pair.
        assert!(create_buffered_range("137", (0.0, 20.0), false, &[], &[], 0).is_none());
        assert!(create_buffered_range("137", (0.0, 20.0), true, &[], &[], 0).is_none());
        let full = full_buffer_range("140");
        assert_eq!(full.duration_ms, MAX_INT32_VALUE);
        assert_eq!(full.time_range.unwrap().2, 1000);
    }

    #[test]
    fn ranges_plan_and_probable_audio() {
        assert_eq!(
            buffered_ranges_plan("text", false, true, true, true),
            BufferedRangesPlan {
                audio: RangeSource::Full,
                video: RangeSource::Full
            }
        );
        assert_eq!(
            buffered_ranges_plan("video", true, true, true, true).audio,
            RangeSource::None
        );
        assert_eq!(
            buffered_ranges_plan("video", false, true, true, true),
            BufferedRangesPlan {
                audio: RangeSource::Full,
                video: RangeSource::Buffered
            }
        );
        assert_eq!(
            buffered_ranges_plan("audio", false, true, true, true).video,
            RangeSource::Full
        );
        assert_eq!(
            buffered_ranges_plan("audio", false, true, true, false).video,
            RangeSource::Buffered
        );
        // Main-role pool, last tie wins; no main falls back to all.
        assert_eq!(
            probable_audio_index(&[(true, 100.0), (false, 500.0), (true, 100.0)]),
            Some(2)
        );
        assert_eq!(
            probable_audio_index(&[(false, 100.0), (false, 50.0)]),
            Some(0)
        );
        assert_eq!(probable_audio_index(&[]), None);
        assert!(audio_flag_enabled(false, &["drc"], "drc"));
        assert!(!audio_flag_enabled(false, &["main"], "drc"));
    }

    #[test]
    fn abr_request_mapping() {
        let plan = plan_abr_request(AbrRequestInput {
            stream_kind: "text".to_string(),
            is_init: false,
            audio_format_id: "140".to_string(),
            video_format_id: "137".to_string(),
            caption_format_id: Some("386".to_string()),
            buffered_ranges: vec![full_buffer_range("140")],
            drc_enabled: true,
            enable_voice_boost: false,
            bandwidth_estimate: 1_234_567.6,
            playback_rate: 1.5,
            width: 1280,
            height: 720,
            resolution: Some(720),
            player_time_ms: "5000".to_string(),
        });
        assert_eq!(plan.bandwidth_estimate, "1234568");
        assert_eq!(plan.enabled_track_types_bitfield, 7);
        assert_eq!(plan.initialization_format_ids, ["140", "137", "386"]);
        assert_eq!(plan.sticky_resolution, None);
        assert_eq!(plan.time_since_last_manual_format_selection_ms, None);

        let init = plan_abr_request(AbrRequestInput {
            stream_kind: "video".to_string(),
            is_init: true,
            audio_format_id: "140".to_string(),
            video_format_id: "137".to_string(),
            caption_format_id: None,
            buffered_ranges: Vec::new(),
            drc_enabled: false,
            enable_voice_boost: false,
            bandwidth_estimate: 0.0,
            playback_rate: 1.0,
            width: 0,
            height: 0,
            resolution: Some(360),
            player_time_ms: "0".to_string(),
        });
        assert!(init.initialization_format_ids.is_empty());
        assert_eq!(init.sticky_resolution, Some(360));
        assert_eq!(init.time_since_last_manual_format_selection_ms, Some("0"));
        assert_eq!(
            with_request_number("https://example.invalid/v?x=1&rn=3", 4),
            "https://example.invalid/v?x=1&rn=4"
        );
        assert_eq!(
            with_request_number("https://example.invalid/v", 0),
            "https://example.invalid/v?rn=0"
        );
        // `rn` belongs in the query, never after a fragment.
        assert_eq!(
            with_request_number("https://example.invalid/v?x=1#frag", 4),
            "https://example.invalid/v?x=1&rn=4"
        );
        // A non-finite target duration paces nothing.
        let plan = parse_segment_request(
            "sabr:video?formatId=137-1-&targetDurationMs=NaN&sq=102",
            None,
        );
        assert_eq!(plan.target_duration_ms, None);
        assert!(!plan.is_live_lookup);
    }

    #[test]
    fn backoff_decisions() {
        // Buffer outlasts part of the backoff: poll, no countdown.
        assert_eq!(
            backoff_wait(10_000.0, "video", 5.0, 1.0, true),
            (4_500.0, false)
        );
        // Nothing delivered: full wait with countdown.
        assert_eq!(
            backoff_wait(10_000.0, "video", 5.0, 1.0, false),
            (10_000.0, true)
        );
        assert_eq!(
            backoff_wait(10_000.0, "text", 0.0, 1.0, false),
            (10_000.0, false)
        );
        assert_eq!(backoff_playable_ms(10.0, f64::NAN, true), 9_500.0);

        let mut counters = BackoffCounters {
            requested: 5,
            time_ms: 0,
        };
        assert_eq!(
            after_backoff_wait(&mut counters, false, false, false),
            BackoffOutcome::Reload
        );
        let mut counters = BackoffCounters {
            requested: 1,
            time_ms: 25_000,
        };
        assert_eq!(
            after_backoff_wait(&mut counters, false, true, true),
            BackoffOutcome::MarkWithheld
        );
        // A fresher token resets instead of counting.
        let mut counters = BackoffCounters {
            requested: 9,
            time_ms: 99_000,
        };
        assert_eq!(
            after_backoff_wait(&mut counters, true, false, false),
            BackoffOutcome::Proceed
        );
        assert_eq!(counters, BackoffCounters::default());
        assert!(caption_segment_skipped(true, 0, "text"));
        assert!(!caption_segment_skipped(true, 0, "audio"));
        assert_eq!(
            mint_decision(true, false, false, false, 10),
            MintDecision::FailAttestation
        );
        assert_eq!(
            mint_decision(false, false, false, false, 10),
            MintDecision::Skip
        );
        assert_eq!(
            mint_decision(true, false, false, false, 9),
            MintDecision::Mint
        );
    }

    #[test]
    fn response_mapping() {
        assert_eq!(
            media_header_decision(true, false, false, false, 102, Some(102), true),
            MediaHeaderDecision::Accept
        );
        assert_eq!(
            media_header_decision(true, false, false, false, 101, Some(102), true),
            MediaHeaderDecision::Neighbor
        );
        assert_eq!(
            media_header_decision(true, true, false, false, 0, Some(102), true),
            MediaHeaderDecision::Ignore
        );
        assert_eq!(
            media_header_decision(false, false, false, true, 1, Some(2), true),
            MediaHeaderDecision::Ignore
        );
        assert!(stream_protection_decision(2, true).mint_po_token);
        assert!(!stream_protection_decision(2, false).mint_po_token);
        assert!(stream_protection_decision(3, true).invalid_po_token);
        assert!(!stream_protection_decision(1, true).attestation_pending);

        assert_eq!(context_update_decision(true, 0, false, false, true), None);
        assert_eq!(
            context_update_decision(true, 3, true, true, true),
            Some(ContextUpdateDecision {
                write_value: false,
                activate: true
            })
        );
        let mut active = BTreeSet::from([1, 2]);
        let mut stored = BTreeSet::from([2, 3]);
        apply_context_sending_policy(&mut active, &mut stored, &[4], &[1], &[3]);
        assert_eq!(active, BTreeSet::from([2, 4]));
        assert_eq!(stored, BTreeSet::from([2]));

        let mut cuepoints = Vec::new();
        for index in 0..10 {
            record_cuepoint_id(&mut cuepoints, &format!("c{index}"));
        }
        assert!(!record_cuepoint_id(&mut cuepoints, "c9"));
        assert_eq!(cuepoints.first().map(String::as_str), Some("c2"));

        let mut delivered = vec![(1, 0.0), (2, 5_000.0)];
        record_delivered_live_start(&mut delivered, 1, 100.0);
        assert_eq!(delivered, [(2, 5_000.0), (1, 100.0)]);

        assert!(retry_body_unchanged(false, b"ab", b"ab"));
        assert!(!retry_body_unchanged(true, b"ab", b"ab"));
        assert!(live_poll_wait_needed(true, 0, true, false, false));
        assert!(!live_poll_wait_needed(true, 0, true, true, false));

        let segment = ResponseFacts {
            received_media: true,
            segment_complete: true,
            has_sabr_error: true,
            ..Default::default()
        };
        assert_eq!(classify_response(segment), ResponseOutcome::Segment);
        assert_eq!(
            classify_response(ResponseFacts {
                received_media: true,
                ..Default::default()
            }),
            ResponseOutcome::IncompleteSegment
        );
        assert_eq!(
            classify_response(ResponseFacts {
                has_neighbor: true,
                ..Default::default()
            }),
            ResponseOutcome::Retry
        );
        assert_eq!(
            classify_response(ResponseFacts::default()),
            ResponseOutcome::EmptyResponse
        );
        assert!(http_status_is_critical(403));
        assert!(!http_status_is_critical(500));
        assert_eq!(
            failure_warning(false, "sabr:video", "bad HTTP status", Some(403), Some(10), None, 5)
                .as_deref(),
            Some("SABR request sabr:video failed: bad HTTP status (HTTP 403, received 10 media bytes, after 5 ms)")
        );
        assert!(failure_warning(true, "sabr:video", "x", None, None, None, 0).is_none());
        let mut timeout = TimeoutResetOnce::default();
        assert!(timeout.reset_once());
        assert!(!timeout.reset_once());
    }
}

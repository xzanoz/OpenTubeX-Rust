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

/// Sequence number from a segment URI's `sq` parameter.
pub fn sequence_number_from_uri(uri: &str) -> Option<i64> {
    let query = uri.split('?').nth(1)?;
    query
        .split('&')
        .find_map(|pair| pair.strip_prefix("sq="))
        .and_then(|value| value.parse().ok())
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
    let rate = if playback_rate == 0.0 {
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

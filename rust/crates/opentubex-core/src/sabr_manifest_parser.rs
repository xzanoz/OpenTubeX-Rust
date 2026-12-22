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

/// Sort key of a video codec; unknown codecs sort after every known one,
/// matching `findIndex` returning -1 only when both sides are unknown in JS
/// ordering terms the caller reproduces with a stable sort.
pub fn codec_priority(codecs: &str) -> usize {
    VIDEO_CODEC_PRIORITIES
        .iter()
        .position(|codec| codecs.starts_with(codec))
        .unwrap_or(VIDEO_CODEC_PRIORITIES.len())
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
    let rest = mime_type.split("codecs=").nth(1)?;
    let rest = rest.strip_prefix('"').unwrap_or(rest);
    Some(rest.split('"').next().unwrap_or(rest))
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
    if let Some(label) = label {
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
    if let Some(fake) = fake_video_format_id {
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
        thumbnail_width * columns,
        thumbnail_height * rows,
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
pub fn storyboard_segment_count(duration: f64, segment_duration: f64) -> usize {
    if segment_duration <= 0.0 {
        return 0;
    }
    (duration / segment_duration).ceil() as usize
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
        assert!(codec_priority("hvc1") > codec_priority("avc1.640028"));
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
        assert_eq!(storyboard_segment_count(100.0, 25.0), 4);
        assert_eq!(storyboard_segment_count(101.0, 25.0), 5);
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

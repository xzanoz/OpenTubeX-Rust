//! Port of `src/renderer/helpers/player/ytDlpPlayback.js`.
//!
//! Caller boundary: caches, IPC extraction, URL probing, manifest
//! building, and `youtubei.js` format objects stay with the
//! caller. This module holds the pure format rules: cache keys,
//! codec classification, MIME types, quality labels, format-id
//! hashing, color info, and approximate durations.

pub const URL_PROBE_TIMEOUT_MS: u64 = 10_000;
/// Playback URL probe statuses that reject the URL.
pub const REJECTED_PLAYBACK_URL_STATUSES: [u16; 4] = [401, 403, 404, 410];
/// Hashed format ids start above any real itag.
pub const HASHED_ITAG_BASE: u64 = 1_000_000;

pub fn is_rejected_playback_url_status(status: u16) -> bool {
    REJECTED_PLAYBACK_URL_STATUSES.contains(&status)
}

/// Cache key for a playback source: the JSON array of key,
/// authentication flag, and a VR marker when preferred. VR HLS
/// wins over VR180, as in the source's nested conditional.
pub fn effective_playback_source_cache_key(
    cache_key: &str,
    use_authentication: bool,
    prefer_vr_hls: bool,
    vr180: bool,
) -> String {
    let marker = if prefer_vr_hls {
        ",\"vr-hls\""
    } else if vr180 {
        ",\"vr180\""
    } else {
        ""
    };
    format!("[{},{use_authentication}{marker}]", json_string(cache_key))
}

/// `JSON.stringify` of a string, for cache keys.
fn json_string(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for ch in value.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// A yt-dlp format as the classification rules see it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Format<'a> {
    pub ext: &'a str,
    pub vcodec: Option<&'a str>,
    pub acodec: Option<&'a str>,
    pub format_note: Option<&'a str>,
    pub height: Option<f64>,
    pub fps: Option<f64>,
}

pub fn is_video_format(format: Format<'_>) -> bool {
    format.vcodec.is_some_and(|codec| codec != "none")
}

pub fn is_audio_format(format: Format<'_>) -> bool {
    format.acodec.is_some_and(|codec| codec != "none")
}

/// Mesh (VR) formats say so as a whole word in the format note.
pub fn is_mesh_format(format: Format<'_>) -> bool {
    is_video_format(format)
        && format
            .format_note
            .is_some_and(|note| contains_word_ignore_case(note, "mesh"))
}

fn contains_word_ignore_case(text: &str, word: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    lower.match_indices(word).any(|(start, _)| {
        let before = lower[..start].chars().next_back();
        let after = lower[start + word.len()..].chars().next();
        before.is_none_or(|c| !is_word_char(c)) && after.is_none_or(|c| !is_word_char(c))
    })
}

fn is_word_char(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || ch == '_'
}

/// Some extractors leave the video codec of audio files unset.
pub fn has_no_video(format: Format<'_>) -> bool {
    format.vcodec == Some("none")
        || (format.vcodec.is_none() && ["m4a", "mp3", "aac", "opus"].contains(&format.ext))
}

/// Direct audio files have no codec names.
pub fn is_external_progressive_audio_format(format: Format<'_>) -> bool {
    has_no_video(format)
        && format.acodec.is_none()
        && ["m4a", "mp3", "aac", "ogg", "opus"].contains(&format.ext)
}

/// Some extractors omit codec names for progressive video.
pub fn is_external_progressive_video_format(format: Format<'_>) -> bool {
    format.vcodec.is_none()
        && format.acodec.is_none_or(|codec| codec == "none")
        && ["mp4", "webm"].contains(&format.ext)
}

pub fn build_mime_type(format: Format<'_>) -> String {
    match format.ext {
        "mp3" => return "audio/mpeg".into(),
        "aac" => return "audio/aac".into(),
        "ogg" | "opus" => return "audio/ogg".into(),
        _ => {}
    }
    let container = if format.ext == "webm" { "webm" } else { "mp4" };
    if is_external_progressive_video_format(format) {
        return format!("video/{container}");
    }
    if is_external_progressive_audio_format(format) {
        return format!("audio/{container}");
    }
    if is_video_format(format) {
        let vcodec = format.vcodec.unwrap_or_default();
        return if is_audio_format(format) {
            format!(
                "video/{container}; codecs=\"{vcodec}, {}\"",
                format.acodec.unwrap_or_default()
            )
        } else {
            format!("video/{container}; codecs=\"{vcodec}\"")
        };
    }
    // The source interpolates a missing acodec as "null".
    format!(
        "audio/{container}; codecs=\"{}\"",
        format.acodec.unwrap_or("null")
    )
}

pub fn build_quality_label(format: Format<'_>) -> String {
    let Some(height) = format.height else {
        return format.format_note.unwrap_or("unknown").into();
    };
    // The source prints the raw height number; whole heights are
    // the norm and print without a fraction.
    let height = if height.fract() == 0.0 {
        format!("{}", height as i64)
    } else {
        format!("{height}")
    };
    match format.fps {
        Some(fps) if fps > 30.0 => format!("{height}p{}", fps.round() as i64),
        _ => format!("{height}p"),
    }
}

/// Numeric itag from a format id's leading digits (yt-dlp appends
/// track or `-drc` suffixes), else an FNV-1a hash of the id above
/// [`HASHED_ITAG_BASE`]. The source hashes UTF-16 code units.
pub fn format_itag(format_id: &str) -> u64 {
    let digits: usize = format_id.chars().take_while(char::is_ascii_digit).count();
    if digits > 0 {
        if let Ok(itag) = format_id[..digits].parse::<u64>() {
            return itag;
        }
    }
    let mut hash: u32 = 2_166_136_261;
    for unit in format_id.encode_utf16() {
        hash = (hash ^ u32::from(unit)).wrapping_mul(16_777_619);
    }
    HASHED_ITAG_BASE + u64::from(hash)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ColorInfo {
    pub primaries: &'static str,
    pub transfer_characteristics: &'static str,
    pub matrix_coefficients: &'static str,
}

/// Color info by dynamic range. SDR (and unstated) is stated too,
/// so players can tell identical resolutions apart; unrecognized
/// ranges (e.g. Dolby Vision) claim nothing.
pub fn build_color_info(dynamic_range: Option<&str>) -> Option<ColorInfo> {
    let bt2020 = |transfer| ColorInfo {
        primaries: "COLOR_PRIMARIES_BT2020",
        transfer_characteristics: transfer,
        matrix_coefficients: "COLOR_MATRIX_COEFFICIENTS_BT2020_NCL",
    };
    match dynamic_range {
        Some("HDR10") => Some(bt2020("COLOR_TRANSFER_CHARACTERISTICS_SMPTEST2084")),
        Some("HLG") => Some(bt2020("COLOR_TRANSFER_CHARACTERISTICS_ARIB_STD_B67")),
        Some("SDR") | None => Some(ColorInfo {
            primaries: "COLOR_PRIMARIES_BT709",
            transfer_characteristics: "COLOR_TRANSFER_CHARACTERISTICS_BT709",
            matrix_coefficients: "COLOR_MATRIX_COEFFICIENTS_BT709",
        }),
        Some(_) => None,
    }
}

/// Stream duration in milliseconds from a `dur` query value, as
/// `parseFloat` reads it: a leading number, else `None`.
pub fn approx_duration_ms(dur: Option<&str>) -> Option<i64> {
    let value = parse_float_prefix(dur?)?;
    if value.is_finite() {
        Some((value * 1000.0).round() as i64)
    } else {
        None
    }
}

fn parse_float_prefix(text: &str) -> Option<f64> {
    let text = text.trim_start();
    let mut end = 0;
    let bytes = text.as_bytes();
    if end < bytes.len() && (bytes[end] == b'+' || bytes[end] == b'-') {
        end += 1;
    }
    let mut seen_digit = false;
    let mut seen_dot = false;
    while end < bytes.len() {
        match bytes[end] {
            b'0'..=b'9' => seen_digit = true,
            b'.' if !seen_dot => seen_dot = true,
            _ => break,
        }
        end += 1;
    }
    if !seen_digit {
        // parseFloat also reads "Infinity".
        let rest = &text[end.min(text.len())..];
        return if rest.starts_with("Infinity") {
            Some(if text.starts_with('-') {
                f64::NEG_INFINITY
            } else {
                f64::INFINITY
            })
        } else {
            None
        };
    }
    // Exponent, only when well-formed.
    if end < bytes.len() && (bytes[end] == b'e' || bytes[end] == b'E') {
        let mut exp = end + 1;
        if exp < bytes.len() && (bytes[exp] == b'+' || bytes[exp] == b'-') {
            exp += 1;
        }
        let digits_start = exp;
        while exp < bytes.len() && bytes[exp].is_ascii_digit() {
            exp += 1;
        }
        if exp > digits_start {
            end = exp;
        }
    }
    text[..end].parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn format<'a>(ext: &'a str, vcodec: Option<&'a str>, acodec: Option<&'a str>) -> Format<'a> {
        Format {
            ext,
            vcodec,
            acodec,
            ..Default::default()
        }
    }

    #[test]
    fn cache_keys() {
        assert_eq!(
            effective_playback_source_cache_key("vid", true, false, false),
            "[\"vid\",true]"
        );
        assert_eq!(
            effective_playback_source_cache_key("vid", false, true, true),
            "[\"vid\",false,\"vr-hls\"]"
        );
        assert_eq!(
            effective_playback_source_cache_key("a\"b", false, false, true),
            "[\"a\\\"b\",false,\"vr180\"]"
        );
        assert!(is_rejected_playback_url_status(403));
        assert!(!is_rejected_playback_url_status(200));
    }

    #[test]
    fn classification() {
        assert!(is_video_format(format("mp4", Some("avc1"), None)));
        assert!(!is_video_format(format("mp4", Some("none"), None)));
        assert!(is_audio_format(format("m4a", Some("none"), Some("mp4a"))));
        let mesh = Format {
            format_note: Some("VR Mesh 180"),
            ..format("mp4", Some("avc1"), None)
        };
        assert!(is_mesh_format(mesh));
        let meshed = Format {
            format_note: Some("meshed"),
            ..format("mp4", Some("avc1"), None)
        };
        assert!(!is_mesh_format(meshed));
        assert!(has_no_video(format("m4a", None, None)));
        assert!(!has_no_video(format("mp4", None, None)));
        assert!(is_external_progressive_audio_format(format(
            "ogg",
            Some("none"),
            None
        )));
        // Quirk: `has_no_video` omits ogg, so an unset vcodec fails.
        assert!(!is_external_progressive_audio_format(format(
            "ogg", None, None
        )));
        assert!(is_external_progressive_video_format(format(
            "webm",
            None,
            Some("none")
        )));
    }

    #[test]
    fn mime_types_and_labels() {
        assert_eq!(build_mime_type(format("mp3", None, None)), "audio/mpeg");
        assert_eq!(build_mime_type(format("opus", None, None)), "audio/ogg");
        assert_eq!(build_mime_type(format("mp4", None, None)), "video/mp4");
        assert_eq!(build_mime_type(format("m4a", None, None)), "audio/mp4");
        assert_eq!(
            build_mime_type(format("webm", Some("vp9"), Some("opus"))),
            "video/webm; codecs=\"vp9, opus\""
        );
        assert_eq!(
            build_mime_type(format("mp4", Some("avc1"), Some("none"))),
            "video/mp4; codecs=\"avc1\""
        );
        let hd = Format {
            height: Some(720.0),
            fps: Some(59.94),
            ..format("mp4", None, None)
        };
        assert_eq!(build_quality_label(hd), "720p60");
        let sd = Format {
            height: Some(360.0),
            fps: Some(30.0),
            ..format("mp4", None, None)
        };
        assert_eq!(build_quality_label(sd), "360p");
        let note = Format {
            format_note: Some("storyboard"),
            ..format("mp4", None, None)
        };
        assert_eq!(build_quality_label(note), "storyboard");
        assert_eq!(build_quality_label(format("mp4", None, None)), "unknown");
    }

    #[test]
    fn itags() {
        assert_eq!(format_itag("137"), 137);
        assert_eq!(format_itag("251-drc"), 251);
        let hashed = format_itag("hls-720p");
        assert!(hashed >= HASHED_ITAG_BASE);
        assert_eq!(hashed, format_itag("hls-720p"));
        assert_ne!(hashed, format_itag("hls-480p"));
    }

    #[test]
    fn color_and_duration() {
        assert_eq!(
            build_color_info(Some("HDR10"))
                .unwrap()
                .transfer_characteristics,
            "COLOR_TRANSFER_CHARACTERISTICS_SMPTEST2084"
        );
        assert_eq!(
            build_color_info(None).unwrap().primaries,
            "COLOR_PRIMARIES_BT709"
        );
        assert_eq!(build_color_info(Some("DV")), None);
        assert_eq!(approx_duration_ms(Some("12.5")), Some(12_500));
        assert_eq!(approx_duration_ms(Some(" 3abc")), Some(3000));
        assert_eq!(approx_duration_ms(Some("abc")), None);
        assert_eq!(approx_duration_ms(None), None);
        assert_eq!(approx_duration_ms(Some("Infinity")), None);
    }
}

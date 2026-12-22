//! Yattee playback formats, ported from `normalizeMimeType` and
//! `convertYatteeToLocalFormat` in
//! `src/renderer/helpers/player/yatteePlayback.js` (with
//! `getYatteeUpstreamUrl` from `src/renderer/helpers/api/yattee.js`).
//! Tests mirror `tests/unit/yattee-playback.test.mjs`.
//!
//! Caller boundary: probing byte ranges, filtering by `MediaSource`
//! support, audio-track labeling, and DASH manifest generation stay with
//! the caller. `has_audio` follows the MIME type and its codecs, as
//! youtubei.js derives it.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ByteRange {
    pub start: i64,
    pub end: i64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct YatteeFormat {
    pub itag: String,
    pub mime_type: String,
    pub bitrate: String,
    pub width: Option<i64>,
    pub height: Option<i64>,
    pub fps: Option<i64>,
    pub url: String,
    pub audio_track_id: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LocalFormat {
    pub itag: i64,
    pub mime_type: String,
    pub bitrate: i64,
    pub width: Option<i64>,
    pub height: Option<i64>,
    pub init_range: ByteRange,
    pub index_range: ByteRange,
    pub url: String,
    pub approx_duration_ms: f64,
    pub audio_quality: Option<&'static str>,
    pub fps: Option<i64>,
    pub quality_label: Option<String>,
    pub language: Option<String>,
    pub is_drc: bool,
    pub is_dubbed: bool,
    pub is_descriptive: bool,
    pub is_secondary: bool,
    pub is_auto_dubbed: bool,
    pub is_original: bool,
}

/// The server reports the container as the MIME subtype, which isn't valid
/// for m4a.
pub fn normalize_mime_type(mime_type: &str) -> String {
    match mime_type.strip_prefix("audio/m4a") {
        Some(rest)
            if rest.is_empty()
                || !rest
                    .chars()
                    .next()
                    .is_some_and(|c| c.is_alphanumeric() || c == '_') =>
        {
            format!("audio/mp4{rest}")
        }
        _ => mime_type.to_string(),
    }
}

fn percent_decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => out.push(b' '),
            b'%' if i + 2 < bytes.len() => {
                let hex = |b: u8| (b as char).to_digit(16);
                match (hex(bytes[i + 1]), hex(bytes[i + 2])) {
                    (Some(hi), Some(lo)) => {
                        out.push((hi * 16 + lo) as u8);
                        i += 2;
                    }
                    _ => out.push(bytes[i]),
                }
            }
            byte => out.push(byte),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn query_param(url: &str, name: &str) -> Option<String> {
    let query = url.split_once('?')?.1.split('#').next()?;
    query.split('&').find_map(|pair| {
        let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
        (percent_decode(key) == name).then(|| percent_decode(value))
    })
}

/// A relay URL hides the stream details that googlevideo puts into its URL.
pub fn get_yattee_upstream_url(url: &str) -> String {
    let path = url.split(['?', '#']).next().unwrap_or(url);
    if path.ends_with("/proxy/relay") {
        if let Some(upstream) = query_param(url, "url") {
            return upstream;
        }
    }
    url.to_string()
}

fn parse_int(value: &str) -> Option<i64> {
    let value = value.trim_start();
    let (sign, digits) = match value.strip_prefix('-') {
        Some(rest) => (-1, rest),
        None => (1, value.strip_prefix('+').unwrap_or(value)),
    };
    let digits: String = digits.chars().take_while(char::is_ascii_digit).collect();
    digits.parse::<i64>().ok().map(|n| sign * n)
}

fn has_audio(mime_type: &str) -> bool {
    mime_type.starts_with("audio/")
        || ["mp4a", "opus", "vorbis", "ac-3", "ec-3"]
            .iter()
            .any(|codec| mime_type.contains(codec))
}

pub fn convert_yattee_to_local_format(
    format: &YatteeFormat,
    init_range: ByteRange,
    index_range: ByteRange,
    length_seconds: f64,
) -> LocalFormat {
    let upstream_url = get_yattee_upstream_url(&format.url);
    let duration = query_param(&upstream_url, "dur").and_then(|dur| dur.parse::<f64>().ok());
    let is_audio = format.mime_type.starts_with("audio/");
    let mime_type = normalize_mime_type(&format.mime_type);
    let (width, height) = match (format.width, format.height) {
        (Some(width), Some(height)) if width != 0 && height != 0 => (Some(width), Some(height)),
        _ => (None, None),
    };

    let mut local = LocalFormat {
        itag: parse_int(&format.itag).unwrap_or(0),
        mime_type: mime_type.clone(),
        bitrate: parse_int(&format.bitrate).filter(|n| *n != 0).unwrap_or(0),
        width,
        height,
        init_range,
        index_range,
        url: format.url.clone(),
        approx_duration_ms: duration
            .filter(|dur| dur.is_finite())
            .map_or(length_seconds * 1000.0, |dur| (dur * 1000.0).round()),
        audio_quality: is_audio.then_some("AUDIO_QUALITY_MEDIUM"),
        fps: if is_audio { None } else { format.fps },
        quality_label: (!is_audio).then(|| match format.fps {
            Some(fps) if fps > 30 => format!("{}p{fps}", format.height.unwrap_or(0)),
            _ => format!("{}p", format.height.unwrap_or(0)),
        }),
        language: None,
        is_drc: false,
        is_dubbed: false,
        is_descriptive: false,
        is_secondary: false,
        is_auto_dubbed: false,
        is_original: false,
    };

    if has_audio(&mime_type) {
        let xtags = query_param(&upstream_url, "xtags").unwrap_or_default();
        let tags: Vec<&str> = xtags.split(':').collect();
        let tag_value = |name: &str| {
            tags.iter()
                .find(|tag| tag.starts_with(name))
                .and_then(|tag| tag.split('=').nth(1))
                .filter(|value| !value.is_empty())
        };
        // Track IDs such as "en.4" combine the language with YouTube's track type
        local.language = tag_value("lang=").map(str::to_string).or_else(|| {
            format
                .audio_track_id
                .as_deref()
                .and_then(|id| id.split('.').next())
                .filter(|lang| !lang.is_empty())
                .map(str::to_string)
        });
        local.is_drc = tags.contains(&"drc=1") || format.itag.ends_with("-drc");
        let audio_content = tag_value("acont=");
        local.is_dubbed = audio_content == Some("dubbed");
        local.is_descriptive = audio_content == Some("descriptive");
        local.is_secondary = audio_content == Some("secondary");
        local.is_auto_dubbed = audio_content == Some("dubbed-auto");
        local.is_original = audio_content == Some("original")
            || (!local.is_dubbed
                && !local.is_descriptive
                && !local.is_secondary
                && !local.is_auto_dubbed
                && !local.is_drc);
    }
    local
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn audio_track_ids_become_language_tags_when_the_url_has_no_language() {
        let format = convert_yattee_to_local_format(
            &YatteeFormat {
                itag: "140".into(),
                mime_type: "audio/mp4; codecs=\"mp4a.40.2\"".into(),
                bitrate: "128000".into(),
                url: "https://rr1---sn-abc.googlevideo.com/videoplayback?itag=140&dur=6.000".into(),
                audio_track_id: Some("en.4".into()),
                ..Default::default()
            },
            ByteRange { start: 0, end: 600 },
            ByteRange {
                start: 601,
                end: 700,
            },
            6.0,
        );
        assert_eq!(format.language.as_deref(), Some("en"));
        assert_eq!(format.approx_duration_ms, 6000.0);
        assert!(format.is_original);
    }

    #[test]
    fn mime_type_and_video_fields() {
        assert_eq!(
            normalize_mime_type("audio/m4a; codecs=\"mp4a.40.2\""),
            "audio/mp4; codecs=\"mp4a.40.2\""
        );
        assert_eq!(normalize_mime_type("audio/m4a-latm"), "audio/mp4-latm");
        assert_eq!(normalize_mime_type("audio/m4ax"), "audio/m4ax");
        let format = convert_yattee_to_local_format(
            &YatteeFormat {
                itag: "248".into(),
                mime_type: "video/webm; codecs=\"vp9\"".into(),
                bitrate: "2500000".into(),
                width: Some(1920),
                height: Some(1080),
                fps: Some(60),
                url: "https://example.com/videoplayback".into(),
                ..Default::default()
            },
            ByteRange { start: 0, end: 1 },
            ByteRange { start: 2, end: 3 },
            12.0,
        );
        assert_eq!(format.quality_label.as_deref(), Some("1080p60"));
        assert_eq!(format.approx_duration_ms, 12000.0);
        assert_eq!(format.language, None);
    }

    #[test]
    fn relay_url_xtags_win_over_the_track_id() {
        let upstream = "https://rr.example/videoplayback?dur=6.5&xtags=lang%3Dde%3Aacont%3Ddubbed";
        let relay = format!(
            "https://yattee.example/proxy/relay?url={}",
            upstream
                .replace(':', "%3A")
                .replace('/', "%2F")
                .replace('?', "%3F")
                .replace('&', "%26")
                .replace('=', "%3D")
        );
        let format = convert_yattee_to_local_format(
            &YatteeFormat {
                itag: "251-drc".into(),
                mime_type: "audio/webm; codecs=\"opus\"".into(),
                bitrate: "160000".into(),
                url: relay,
                audio_track_id: Some("en.4".into()),
                ..Default::default()
            },
            ByteRange { start: 0, end: 1 },
            ByteRange { start: 2, end: 3 },
            6.0,
        );
        assert_eq!(format.language.as_deref(), Some("de"));
        assert!(format.is_dubbed);
        assert!(format.is_drc);
        assert!(!format.is_original);
        assert_eq!(format.approx_duration_ms, 6500.0);
    }
}

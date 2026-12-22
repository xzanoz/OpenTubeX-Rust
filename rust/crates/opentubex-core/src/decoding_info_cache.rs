//! Port of `src/renderer/helpers/player/decodingInfoCache.js`: the pure
//! decisions of the per-track MediaCapabilities cache.
//!
//! Caller boundary: `navigator.mediaCapabilities.decodingInfo` itself, the
//! promises, timers, `localStorage`, JSON parsing of the saved cache, and
//! the XML parsing that produces [`XmlNode`] stay with the caller. It hands
//! this module configurations and answers, and performs the queries this
//! module plans. `None` mirrors a JS `undefined`/`null` field.

pub const MAX_CACHED_TRACKS: usize = 1000;
pub const MAX_PERSISTED_TRACKS: usize = 500;
pub const STORAGE_KEY: &str = "opentubex:decodingInfoCache:v1";
pub const PERSISTED_MAX_AGE_MS: f64 = 3.0 * 24.0 * 60.0 * 60.0 * 1000.0;
pub const PENDING_QUERY_TIMEOUT_MS: f64 = 5000.0;
pub const PERSIST_DELAY_MS: f64 = 1000.0;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct VideoConfiguration {
    pub content_type: String,
    pub width: f64,
    pub height: f64,
    pub bitrate: f64,
    pub framerate: f64,
    pub transfer_function: Option<String>,
    pub color_gamut: Option<String>,
    pub hdr_metadata_type: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct AudioConfiguration {
    pub content_type: String,
    /// `Number(audio.channels ?? 0)`; the caller converts a string channel
    /// count such as `"2"` first.
    pub channels: Option<f64>,
    pub bitrate: f64,
    pub samplerate: Option<f64>,
    pub spatial_rendering: Option<bool>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct DecodingConfiguration {
    pub type_: String,
    pub video: Option<VideoConfiguration>,
    pub audio: Option<AudioConfiguration>,
    pub has_key_system_configuration: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DecodingInfo {
    pub supported: bool,
    pub smooth: bool,
    pub power_efficient: bool,
}

/// What the saved answers depend on: the browser engine, which the user
/// agent names, and whether the GPU decodes video, which it doesn't.
/// An empty user agent is falsy in the original, so it yields `None` too.
pub fn decoding_environment(
    user_agent: Option<&str>,
    hardware_acceleration_disabled: bool,
) -> Option<String> {
    let user_agent = user_agent.filter(|ua| !ua.is_empty())?;
    Some(if hardware_acceleration_disabled {
        format!("{user_agent} (no GPU)")
    } else {
        user_agent.to_string()
    })
}

/// Whether installing does anything, and whether persistence turns on:
/// only for the navigator's own MediaCapabilities.
pub fn install_decision(
    has_media_capabilities: bool,
    already_installed: bool,
    is_navigator_media_capabilities: bool,
) -> Option<bool> {
    if !has_media_capabilities || already_installed {
        None
    } else {
        Some(is_navigator_media_capabilities)
    }
}

/// Whether a persist should be scheduled now.
pub fn should_schedule_persist(persistence_enabled: bool, timer_pending: bool) -> bool {
    persistence_enabled && !timer_pending
}

/// One saved entry: key, the three flags, and when the browser answered.
pub type PersistedEntry = (String, [bool; 3], f64);

/// The entries `schedulePersist` writes: the newest
/// [`MAX_PERSISTED_TRACKS`] resolved tracks, in insertion order, with the
/// answer time or `now_ms` when none was recorded.
pub fn persisted_entries(
    resolved: &[(String, DecodingInfo, Option<f64>)],
    now_ms: f64,
) -> Vec<PersistedEntry> {
    let start = resolved.len().saturating_sub(MAX_PERSISTED_TRACKS);
    resolved[start..]
        .iter()
        .map(|(key, info, answered_at)| {
            (
                key.clone(),
                [info.supported, info.smooth, info.power_efficient],
                answered_at.unwrap_or(now_ms),
            )
        })
        .collect()
}

/// A saved entry as it may arrive from storage: malformed shapes stay
/// representable so they can be skipped like the original skips them.
/// `flags` holds the truthiness of each saved flag.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RawPersistedEntry {
    pub key: Option<String>,
    pub flags: Option<Vec<bool>>,
    /// `Number(savedAt)`.
    pub saved_at: f64,
}

/// The entries hydration keeps, or none when the saved user agent differs.
/// An entry from the future is younger than the limit, so it stays; a
/// `NaN` age fails the original's `<` check and is dropped.
pub fn hydrated_entries(
    saved_user_agent: Option<&str>,
    environment: Option<&str>,
    entries: Option<&[RawPersistedEntry]>,
    now_ms: f64,
) -> Vec<(String, DecodingInfo, f64)> {
    if saved_user_agent.is_none() || saved_user_agent != environment {
        return Vec::new();
    }
    let Some(entries) = entries else {
        return Vec::new();
    };
    entries
        .iter()
        .filter_map(|entry| {
            let key = entry.key.as_ref()?;
            let flags = entry.flags.as_ref().filter(|flags| flags.len() >= 3)?;
            if !matches!(
                (now_ms - entry.saved_at).partial_cmp(&PERSISTED_MAX_AGE_MS),
                Some(std::cmp::Ordering::Less)
            ) {
                return None;
            }
            Some((
                key.clone(),
                DecodingInfo {
                    supported: flags[0],
                    smooth: flags[1],
                    power_efficient: flags[2],
                },
                entry.saved_at,
            ))
        })
        .collect()
}

/// Corrects codec strings like Shaka does before asking MediaCapabilities,
/// which rejects the short forms.
pub fn normalize_content_type(content_type: &str) -> String {
    let (mime_type, parameters) = match content_type.split_once(';') {
        Some((mime, rest)) => (mime, rest),
        None => (content_type, ""),
    };
    let Some(codecs) = codecs_parameter(parameters) else {
        return mime_type.trim().to_lowercase();
    };
    let corrected: Vec<String> = codecs
        .split(',')
        .map(|codec| {
            let trimmed = codec.trim();
            if trimmed.eq_ignore_ascii_case("vp9") {
                return "vp09.00.41.08".to_string();
            }
            if let Some(avc) = correct_avc(trimmed) {
                return avc;
            }
            if trimmed.eq_ignore_ascii_case("opus") {
                "opus".to_string()
            } else {
                trimmed.to_string()
            }
        })
        .collect();
    format!(
        "{}; codecs=\"{}\"",
        mime_type.trim().to_lowercase(),
        corrected.join(",")
    )
}

/// The `codecs` parameter value, as `/codecs\s*=\s*"?([^"]*)"?/i` finds it:
/// the first `codecs` (any case) followed by optional space and `=`.
fn codecs_parameter(parameters: &str) -> Option<&str> {
    let lower = parameters.to_lowercase();
    let mut search_from = 0;
    loop {
        let at = lower[search_from..].find("codecs")? + search_from;
        let rest = &parameters[at + "codecs".len()..];
        let rest = rest.trim_start_matches(|c: char| c.is_whitespace());
        if let Some(value) = rest.strip_prefix('=') {
            let value = value.trim_start_matches(|c: char| c.is_whitespace());
            let value = value.strip_prefix('"').unwrap_or(value);
            let end = value.find('"').unwrap_or(value.len());
            return Some(&value[..end]);
        }
        search_from = at + "codecs".len();
    }
}

/// `avc1.<profile>.<level>` in decimal becomes the hex form, the level
/// zero-padded to four hex digits from the right of `000<hex>`.
fn correct_avc(codec: &str) -> Option<String> {
    let mut parts = codec.split('.');
    if parts.next()? != "avc1" {
        return None;
    }
    let profile = parts.next()?;
    let level = parts.next()?;
    if parts.next().is_some()
        || profile.is_empty()
        || level.is_empty()
        || !profile.bytes().all(|b| b.is_ascii_digit())
        || !level.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    let profile: u64 = profile.parse().ok()?;
    let level: u64 = level.parse().ok()?;
    let level_hex = format!("000{level:x}");
    Some(format!(
        "avc1.{profile:x}{}",
        &level_hex[level_hex.len() - 4..]
    ))
}

fn json_string(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for c in value.chars() {
        match c {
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

/// A number as `JSON.stringify` writes it: integers without a fraction,
/// `NaN` and infinities as `null`.
fn json_number(value: f64) -> String {
    if !value.is_finite() {
        return "null".to_string();
    }
    if value == value.trunc() && value.abs() < 1e21 {
        format!("{}", value as i64)
    } else {
        format!("{value}")
    }
}

fn json_optional_string(value: &Option<String>) -> String {
    value
        .as_deref()
        .map_or_else(|| "null".to_string(), json_string)
}

/// The cache key of a video track: what its answer depends on, not the
/// bitrate or the track it is paired with.
pub fn video_key(type_: &str, video: &VideoConfiguration) -> String {
    format!(
        "[\"video\",{},{},{},{},{},{},{},{}]",
        json_string(type_),
        json_string(&normalize_content_type(&video.content_type)),
        json_number(video.width),
        json_number(video.height),
        json_number((video.framerate * 1000.0).round() / 1000.0),
        json_optional_string(&video.transfer_function),
        json_optional_string(&video.color_gamut),
        json_optional_string(&video.hdr_metadata_type),
    )
}

/// The cache key of an audio track.
pub fn audio_key(type_: &str, audio: &AudioConfiguration) -> String {
    format!(
        "[\"audio\",{},{},{},{},{}]",
        json_string(type_),
        json_string(&normalize_content_type(&audio.content_type)),
        json_number(audio.channels.unwrap_or(0.0)),
        json_number(audio.samplerate.unwrap_or(0.0)),
        audio.spatial_rendering.unwrap_or(false),
    )
}

/// The single-track configuration to ask about, with its content type
/// corrected, keyed by [`video_key`] or [`audio_key`].
#[derive(Clone, Debug, PartialEq)]
pub struct TrackQuery {
    pub key: String,
    pub configuration: DecodingConfiguration,
}

/// How a configuration is answered.
#[derive(Clone, Debug, PartialEq)]
pub enum QueryPlan {
    /// Key systems and odd configurations keep their own query.
    Direct,
    /// One query per track, video first when both are present.
    Tracks(Vec<TrackQuery>),
}

fn video_is_askable(video: &VideoConfiguration) -> bool {
    video.width > 0.0 && video.height > 0.0 && video.framerate > 0.0
}

pub fn plan_query(config: &DecodingConfiguration) -> QueryPlan {
    if config.has_key_system_configuration
        || (config.video.is_none() && config.audio.is_none())
        || config.video.as_ref().is_some_and(|v| !video_is_askable(v))
    {
        return QueryPlan::Direct;
    }
    let mut tracks = Vec::new();
    if let Some(video) = &config.video {
        let mut video = video.clone();
        video.content_type = normalize_content_type(&video.content_type);
        tracks.push(TrackQuery {
            key: video_key(&config.type_, &video),
            configuration: DecodingConfiguration {
                type_: config.type_.clone(),
                video: Some(video),
                ..Default::default()
            },
        });
    }
    if let Some(audio) = &config.audio {
        let mut audio = audio.clone();
        audio.content_type = normalize_content_type(&audio.content_type);
        tracks.push(TrackQuery {
            key: audio_key(&config.type_, &audio),
            configuration: DecodingConfiguration {
                type_: config.type_.clone(),
                audio: Some(audio),
                ..Default::default()
            },
        });
    }
    QueryPlan::Tracks(tracks)
}

/// Which single track a synchronous lookup may answer from, if any: a
/// configuration with both tracks, a key system, or an unaskable video
/// has no synchronous answer.
pub fn sync_lookup_key(config: &DecodingConfiguration) -> Option<String> {
    if config.has_key_system_configuration {
        return None;
    }
    match (&config.video, &config.audio) {
        (Some(video), None) if video_is_askable(video) => Some(video_key(&config.type_, video)),
        (None, Some(audio)) => Some(audio_key(&config.type_, audio)),
        _ => None,
    }
}

/// Like a query for both tracks, the first (video) track decides whether
/// playback is smooth and power efficient; every track must be supported.
/// `None` for no answers, which the original never combines.
pub fn combine_infos(infos: &[DecodingInfo]) -> Option<DecodingInfo> {
    let first = infos.first()?;
    Some(DecodingInfo {
        supported: infos.iter().all(|info| info.supported),
        ..*first
    })
}

/// The oldest key to evict after inserting into a cache of `size` tracks,
/// when it grew past [`MAX_CACHED_TRACKS`].
pub fn eviction_key<'a>(keys_oldest_first: &[&'a str]) -> Option<&'a str> {
    if keys_oldest_first.len() > MAX_CACHED_TRACKS {
        keys_oldest_first.first().copied()
    } else {
        None
    }
}

/// Whether a still-pending query has waited long enough to be forgotten,
/// so a later query asks again instead of waiting for it too.
pub fn pending_query_expired(started_at_ms: f64, now_ms: f64) -> bool {
    now_ms - started_at_ms >= PENDING_QUERY_TIMEOUT_MS
}

/// A color value as a raw format carries it: a name or its numeric code.
#[derive(Clone, Debug, PartialEq)]
pub enum ColorValue {
    Name(String),
    Code(f64),
}

/// One raw YouTube adaptive format, from `/player` JSON or a SABR
/// manifest. The caller picks the first present of each `camelCase` /
/// `snake_case` pair, as `format.mimeType ?? format.mime_type` does, and
/// converts values with `Number(...)` (`NaN` when that fails).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AdaptiveFormat {
    pub mime_type: Option<String>,
    pub width: f64,
    pub height: f64,
    /// `Number(format.fps ?? format.frameRate)`.
    pub fps: f64,
    pub bitrate: f64,
    pub transfer_characteristics: Option<ColorValue>,
    pub primaries: Option<ColorValue>,
    /// `Number(format.audioChannels ?? format.audio_channels)`.
    pub audio_channels: f64,
    /// `Number(format.audioSampleRate ?? format.audio_sample_rate)`.
    pub audio_sample_rate: f64,
}

/// `Number(value) || fallback`: zero and `NaN` fall back.
fn number_or(value: f64, fallback: f64) -> f64 {
    if value == 0.0 || value.is_nan() {
        fallback
    } else {
        value
    }
}

fn color_matches(value: &Option<ColorValue>, name: &str, code: f64) -> bool {
    matches!(value, Some(ColorValue::Name(n)) if n == name)
        || matches!(value, Some(ColorValue::Code(c)) if *c == code)
}

/// The single-track configuration for one raw adaptive format, matching
/// the keys Shaka queries via `getDashDecodingConfigs`.
pub fn adaptive_format_decoding_config(format: &AdaptiveFormat) -> Option<DecodingConfiguration> {
    let raw_mime = format.mime_type.as_ref().filter(|mime| !mime.is_empty())?;
    let content_type = normalize_content_type(raw_mime);
    if content_type.starts_with("video/") {
        let mut video = VideoConfiguration {
            content_type,
            width: number_or(format.width, 64.0),
            height: number_or(format.height, 64.0),
            bitrate: number_or(format.bitrate, 1.0),
            framerate: if format.fps > 0.0 { format.fps } else { 30.0 },
            ..Default::default()
        };
        if color_matches(
            &format.transfer_characteristics,
            "COLOR_TRANSFER_CHARACTERISTICS_SMPTEST2084",
            16.0,
        ) {
            video.transfer_function = Some("pq".to_string());
        }
        if color_matches(
            &format.transfer_characteristics,
            "COLOR_TRANSFER_CHARACTERISTICS_ARIB_STD_B67",
            18.0,
        ) {
            video.transfer_function = Some("hlg".to_string());
        }
        if color_matches(&format.primaries, "COLOR_PRIMARIES_BT709", 1.0) {
            video.color_gamut = Some("srgb".to_string());
        }
        if color_matches(&format.primaries, "COLOR_PRIMARIES_BT2020", 9.0) {
            video.color_gamut = Some("rec2020".to_string());
        }
        Some(DecodingConfiguration {
            type_: "media-source".to_string(),
            video: Some(video),
            ..Default::default()
        })
    } else if content_type.starts_with("audio/") {
        Some(DecodingConfiguration {
            type_: "media-source".to_string(),
            audio: Some(AudioConfiguration {
                content_type,
                channels: Some(number_or(format.audio_channels, 2.0)),
                bitrate: number_or(format.bitrate, 1.0),
                samplerate: Some(number_or(format.audio_sample_rate, 1.0)),
                spatial_rendering: Some(false),
            }),
            ..Default::default()
        })
    } else {
        None
    }
}

/// Single-track configurations for a list of raw adaptive formats; the
/// ones without a usable mime type are dropped.
pub fn adaptive_formats_decoding_configs(formats: &[AdaptiveFormat]) -> Vec<DecodingConfiguration> {
    formats
        .iter()
        .filter_map(adaptive_format_decoding_config)
        .collect()
}

/// A parsed XML element, like `shaka.extern.xml.Node`.
#[derive(Clone, Debug, PartialEq)]
pub enum XmlChild {
    Element(XmlNode),
    Text(String),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct XmlNode {
    pub tag_name: String,
    pub attributes: Vec<(String, String)>,
    pub children: Vec<XmlChild>,
}

impl XmlNode {
    fn attribute(&self, name: &str) -> Option<&str> {
        self.attributes
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }

    fn element_children(&self) -> impl Iterator<Item = &XmlNode> {
        self.children.iter().filter_map(|child| match child {
            XmlChild::Element(node) => Some(node),
            XmlChild::Text(_) => None,
        })
    }
}

fn parse_frame_rate(frame_rate: Option<&str>) -> f64 {
    let Some(frame_rate) = frame_rate.filter(|rate| !rate.is_empty()) else {
        return 30.0;
    };
    let mut parts = frame_rate.split('/');
    let numerator: f64 = parts.next().unwrap_or("").parse().unwrap_or(f64::NAN);
    let denominator: f64 = parts.next().unwrap_or("1").parse().unwrap_or(f64::NAN);
    let value = numerator / denominator;
    if value > 0.0 {
        value
    } else {
        30.0
    }
}

/// `Number(attribute) || fallback` for a manifest attribute.
fn attribute_number(value: Option<&str>, fallback: f64) -> f64 {
    let number = value.map_or(f64::NAN, |v| v.trim().parse().unwrap_or(f64::NAN));
    number_or(number, fallback)
}

fn cicp_property<'a>(children: &[&'a XmlNode], name: &str) -> Option<&'a str> {
    children
        .iter()
        .find(|child| {
            child.tag_name.ends_with("Property")
                && child.attribute("schemeIdUri")
                    == Some(&format!("urn:mpeg:mpegB:cicp:{name}")[..])
        })
        .and_then(|child| child.attribute("value"))
}

/// The single-track configurations Shaka asks MediaCapabilities about for
/// a DASH manifest.
pub fn dash_decoding_configs(mpd: &XmlNode) -> Vec<DecodingConfiguration> {
    let mut configs = Vec::new();
    for period in mpd
        .element_children()
        .filter(|node| node.tag_name == "Period")
    {
        for adaptation_set in period
            .element_children()
            .filter(|node| node.tag_name == "AdaptationSet")
        {
            let set_children: Vec<&XmlNode> = adaptation_set.element_children().collect();
            for representation in set_children
                .iter()
                .filter(|node| node.tag_name == "Representation")
            {
                let children: Vec<&XmlNode> = representation.element_children().collect();
                // Representation attributes override the set's.
                let attribute = |name: &str| {
                    representation
                        .attribute(name)
                        .or_else(|| adaptation_set.attribute(name))
                };
                let mime_type = attribute("mimeType").unwrap_or("");
                let content_type = match attribute("codecs") {
                    Some(codecs) => format!("{mime_type}; codecs=\"{codecs}\""),
                    None => mime_type.to_string(),
                };
                if mime_type.starts_with("video/") {
                    let transfer = attribute_number(
                        cicp_property(&children, "TransferCharacteristics")
                            .or_else(|| cicp_property(&set_children, "TransferCharacteristics")),
                        f64::NAN,
                    );
                    let primaries = attribute_number(
                        cicp_property(&children, "ColourPrimaries")
                            .or_else(|| cicp_property(&set_children, "ColourPrimaries")),
                        f64::NAN,
                    );
                    let mut video = VideoConfiguration {
                        content_type,
                        width: attribute_number(attribute("width"), 64.0),
                        height: attribute_number(attribute("height"), 64.0),
                        bitrate: attribute_number(attribute("bandwidth"), 1.0),
                        framerate: parse_frame_rate(attribute("frameRate")),
                        ..Default::default()
                    };
                    if transfer == 16.0 {
                        video.transfer_function = Some("pq".to_string());
                    }
                    if transfer == 18.0 {
                        video.transfer_function = Some("hlg".to_string());
                    }
                    if [1.0, 5.0, 6.0, 7.0].contains(&primaries) {
                        video.color_gamut = Some("srgb".to_string());
                    }
                    if primaries == 9.0 {
                        video.color_gamut = Some("rec2020".to_string());
                    }
                    if primaries == 11.0 || primaries == 12.0 {
                        video.color_gamut = Some("p3".to_string());
                    }
                    configs.push(DecodingConfiguration {
                        type_: "media-source".to_string(),
                        video: Some(video),
                        ..Default::default()
                    });
                } else if mime_type.starts_with("audio/") {
                    let channels = children
                        .iter()
                        .chain(set_children.iter())
                        .find(|child| child.tag_name == "AudioChannelConfiguration")
                        .and_then(|child| child.attribute("value"));
                    configs.push(DecodingConfiguration {
                        type_: "media-source".to_string(),
                        audio: Some(AudioConfiguration {
                            content_type,
                            channels: Some(attribute_number(channels, 2.0)),
                            bitrate: attribute_number(attribute("bandwidth"), 1.0),
                            samplerate: Some(attribute_number(attribute("audioSamplingRate"), 1.0)),
                            spatial_rendering: Some(false),
                        }),
                        ..Default::default()
                    });
                }
            }
        }
    }
    configs
}

/// The standard YouTube codec/resolution matrix pre-warmed during startup
/// idle: three audio tracks and each video profile untagged and BT.709.
pub fn common_decoding_configs() -> Vec<DecodingConfiguration> {
    let audio = |content_type: &str, bitrate: f64, samplerate: f64| DecodingConfiguration {
        type_: "media-source".to_string(),
        audio: Some(AudioConfiguration {
            content_type: content_type.to_string(),
            channels: Some(2.0),
            bitrate,
            samplerate: Some(samplerate),
            spatial_rendering: Some(false),
        }),
        ..Default::default()
    };
    let mut configs = vec![
        audio("audio/webm; codecs=\"opus\"", 128_000.0, 48_000.0),
        audio("audio/mp4; codecs=\"mp4a.40.2\"", 128_000.0, 44_100.0),
        audio("audio/mp4; codecs=\"mp4a.40.5\"", 48_000.0, 44_100.0),
    ];
    let video_profiles: [(&str, f64, f64, f64); 21] = [
        ("video/mp4; codecs=\"av01.0.08M.08\"", 1920.0, 1080.0, 24.0),
        ("video/mp4; codecs=\"av01.0.08M.08\"", 1920.0, 1080.0, 25.0),
        ("video/mp4; codecs=\"av01.0.08M.08\"", 1920.0, 1080.0, 30.0),
        ("video/mp4; codecs=\"av01.0.09M.08\"", 1920.0, 1080.0, 60.0),
        ("video/mp4; codecs=\"av01.0.05M.08\"", 1280.0, 720.0, 30.0),
        ("video/mp4; codecs=\"av01.0.08M.08\"", 1280.0, 720.0, 60.0),
        ("video/mp4; codecs=\"av01.0.12M.08\"", 2560.0, 1440.0, 30.0),
        ("video/mp4; codecs=\"av01.0.13M.08\"", 3840.0, 2160.0, 60.0),
        ("video/webm; codecs=\"vp09.00.40.08\"", 1920.0, 1080.0, 24.0),
        ("video/webm; codecs=\"vp09.00.40.08\"", 1920.0, 1080.0, 25.0),
        ("video/webm; codecs=\"vp09.00.40.08\"", 1920.0, 1080.0, 30.0),
        ("video/webm; codecs=\"vp09.00.41.08\"", 1920.0, 1080.0, 30.0),
        ("video/webm; codecs=\"vp09.00.41.08\"", 1920.0, 1080.0, 60.0),
        ("video/webm; codecs=\"vp09.00.41.08\"", 1280.0, 720.0, 30.0),
        ("video/webm; codecs=\"vp09.00.41.08\"", 1280.0, 720.0, 60.0),
        ("video/mp4; codecs=\"avc1.640028\"", 1920.0, 1080.0, 24.0),
        ("video/mp4; codecs=\"avc1.640028\"", 1920.0, 1080.0, 25.0),
        ("video/mp4; codecs=\"avc1.640028\"", 1920.0, 1080.0, 30.0),
        ("video/mp4; codecs=\"avc1.64002a\"", 1920.0, 1080.0, 60.0),
        ("video/mp4; codecs=\"avc1.4d401f\"", 1280.0, 720.0, 30.0),
        ("video/mp4; codecs=\"avc1.640020\"", 1280.0, 720.0, 60.0),
    ];
    for (content_type, width, height, framerate) in video_profiles {
        for color_gamut in [None, Some("srgb".to_string())] {
            configs.push(DecodingConfiguration {
                type_: "media-source".to_string(),
                video: Some(VideoConfiguration {
                    content_type: content_type.to_string(),
                    width,
                    height,
                    bitrate: 1_000_000.0,
                    framerate,
                    color_gamut,
                    ..Default::default()
                }),
                ..Default::default()
            });
        }
    }
    configs
}

#[cfg(test)]
mod tests {
    use super::*;

    fn video(codecs: &str, height: f64, bitrate: f64) -> VideoConfiguration {
        VideoConfiguration {
            content_type: format!("video/webm; codecs=\"{codecs}\""),
            width: height * 16.0 / 9.0,
            height,
            bitrate,
            framerate: 30.0,
            color_gamut: Some("srgb".to_string()),
            ..Default::default()
        }
    }

    fn audio(codecs: &str, bitrate: f64) -> AudioConfiguration {
        AudioConfiguration {
            content_type: format!("audio/webm; codecs=\"{codecs}\""),
            channels: Some(2.0),
            bitrate,
            samplerate: Some(48000.0),
            spatial_rendering: Some(false),
        }
    }

    #[test]
    fn codec_strings_are_corrected_like_shaka_corrects_them() {
        assert_eq!(
            normalize_content_type("video/mp4; codecs=\"avc1.66.30\""),
            "video/mp4; codecs=\"avc1.42001e\""
        );
        assert_eq!(
            normalize_content_type("video/webm;codecs=vp9"),
            "video/webm; codecs=\"vp09.00.41.08\""
        );
        assert_eq!(
            normalize_content_type("video/mp4; codecs=\"av01.0.08M.08\""),
            "video/mp4; codecs=\"av01.0.08M.08\""
        );
        assert_eq!(normalize_content_type("audio/mp4"), "audio/mp4");
        assert_eq!(
            normalize_content_type(" AUDIO/WEBM ; CODECS = \"OPUS\" "),
            "audio/webm; codecs=\"opus\""
        );
        assert_eq!(
            normalize_content_type("video/webm; codecs=\"vp9, opus\""),
            "video/webm; codecs=\"vp09.00.41.08,opus\""
        );
        // Other parameters are dropped, as only the codecs are kept.
        assert_eq!(
            normalize_content_type("video/mp4; foo=bar; codecs=\"avc1.640028\""),
            "video/mp4; codecs=\"avc1.640028\""
        );
        assert_eq!(normalize_content_type(" Video/MP4 "), "video/mp4");
    }

    #[test]
    fn each_track_is_asked_about_once_for_all_of_its_pairings() {
        let videos = [
            video("vp09.00.41.08", 2160.0, 18e6),
            video("vp09.00.41.08", 1440.0, 9e6),
            video("vp09.00.41.08", 720.0, 9e5),
        ];
        let audios = [
            audio("opus", 50e3),
            audio("opus", 70e3),
            audio("opus", 160e3),
        ];
        let mut keys = Vec::new();
        for v in &videos {
            for a in &audios {
                let config = DecodingConfiguration {
                    type_: "media-source".to_string(),
                    video: Some(v.clone()),
                    audio: Some(a.clone()),
                    ..Default::default()
                };
                let QueryPlan::Tracks(tracks) = plan_query(&config) else {
                    panic!("expected track queries");
                };
                for track in tracks {
                    if !keys.contains(&track.key) {
                        keys.push(track.key);
                    }
                }
            }
        }
        // Three videos and one audio track, as the bitrate doesn't count.
        assert_eq!(keys.len(), 4);
    }

    #[test]
    fn the_video_track_decides_the_flags() {
        let combined = combine_infos(&[
            DecodingInfo {
                supported: true,
                smooth: false,
                power_efficient: true,
            },
            DecodingInfo {
                supported: false,
                smooth: true,
                power_efficient: false,
            },
        ])
        .unwrap();
        assert_eq!(
            combined,
            DecodingInfo {
                supported: false,
                smooth: false,
                power_efficient: true,
            }
        );
        assert_eq!(combine_infos(&[]), None);
    }

    #[test]
    fn encrypted_and_odd_configurations_keep_their_own_query() {
        let base = DecodingConfiguration {
            type_: "media-source".to_string(),
            video: Some(video("vp09.00.41.08", 720.0, 9e5)),
            ..Default::default()
        };
        let encrypted = DecodingConfiguration {
            has_key_system_configuration: true,
            ..base.clone()
        };
        assert_eq!(plan_query(&encrypted), QueryPlan::Direct);
        assert_eq!(
            plan_query(&DecodingConfiguration::default()),
            QueryPlan::Direct
        );
        let mut flat = base.clone();
        flat.video.as_mut().unwrap().height = 0.0;
        assert_eq!(plan_query(&flat), QueryPlan::Direct);
        let mut nan = base;
        nan.video.as_mut().unwrap().framerate = f64::NAN;
        assert_eq!(plan_query(&nan), QueryPlan::Direct);
    }

    #[test]
    fn sync_lookup_only_answers_single_tracks() {
        let video_only = DecodingConfiguration {
            type_: "media-source".to_string(),
            video: Some(video("vp9", 720.0, 9e5)),
            ..Default::default()
        };
        // The short codec string keys the same as the corrected one.
        assert_eq!(
            sync_lookup_key(&video_only),
            Some(video_key(
                "media-source",
                &video("vp09.00.41.08", 720.0, 1.0)
            ))
        );
        let both = DecodingConfiguration {
            audio: Some(audio("opus", 70e3)),
            ..video_only.clone()
        };
        assert_eq!(sync_lookup_key(&both), None);
        let audio_only = DecodingConfiguration {
            type_: "media-source".to_string(),
            audio: Some(audio("opus", 70e3)),
            ..Default::default()
        };
        assert!(sync_lookup_key(&audio_only).is_some());
        assert_eq!(sync_lookup_key(&DecodingConfiguration::default()), None);
    }

    #[test]
    fn environment_names_the_engine_and_gpu() {
        assert_eq!(decoding_environment(None, false), None);
        assert_eq!(decoding_environment(Some(""), true), None);
        assert_eq!(
            decoding_environment(Some("Agent"), false).as_deref(),
            Some("Agent")
        );
        assert_eq!(
            decoding_environment(Some("Agent"), true).as_deref(),
            Some("Agent (no GPU)")
        );
    }

    #[test]
    fn persisted_entries_keep_the_newest_and_hydration_drops_stale() {
        let resolved: Vec<_> = (0..MAX_PERSISTED_TRACKS + 2)
            .map(|i| {
                (
                    format!("k{i}"),
                    DecodingInfo {
                        supported: true,
                        ..Default::default()
                    },
                    None,
                )
            })
            .collect();
        let entries = persisted_entries(&resolved, 123.0);
        assert_eq!(entries.len(), MAX_PERSISTED_TRACKS);
        assert_eq!(entries[0].0, "k2");
        assert_eq!(entries[0].2, 123.0);

        let raw = vec![
            RawPersistedEntry {
                key: Some("fresh".to_string()),
                flags: Some(vec![true, false, true, true]),
                saved_at: 1000.0,
            },
            RawPersistedEntry {
                key: Some("stale".to_string()),
                flags: Some(vec![true, true, true]),
                saved_at: 1000.0 - PERSISTED_MAX_AGE_MS,
            },
            RawPersistedEntry {
                key: None,
                flags: Some(vec![true, true, true]),
                saved_at: 1000.0,
            },
            RawPersistedEntry {
                key: Some("short".to_string()),
                flags: Some(vec![true, true]),
                saved_at: 1000.0,
            },
            RawPersistedEntry {
                key: Some("nan".to_string()),
                flags: Some(vec![true, true, true]),
                saved_at: f64::NAN,
            },
        ];
        let hydrated = hydrated_entries(Some("Agent"), Some("Agent"), Some(&raw), 1000.0);
        assert_eq!(hydrated.len(), 1);
        assert_eq!(hydrated[0].0, "fresh");
        assert!(hydrated[0].1.supported && hydrated[0].1.power_efficient);
        assert!(hydrated_entries(Some("Other"), Some("Agent"), Some(&raw), 1000.0).is_empty());
        assert!(hydrated_entries(Some("Agent"), Some("Agent"), None, 1000.0).is_empty());
    }

    #[test]
    fn adaptive_formats_become_single_track_configurations() {
        let hdr = AdaptiveFormat {
            mime_type: Some("video/webm; codecs=\"vp9\"".to_string()),
            width: 3840.0,
            height: 2160.0,
            fps: 60.0,
            bitrate: 20e6,
            transfer_characteristics: Some(ColorValue::Code(16.0)),
            primaries: Some(ColorValue::Name("COLOR_PRIMARIES_BT2020".to_string())),
            ..Default::default()
        };
        let config = adaptive_format_decoding_config(&hdr).unwrap();
        let video = config.video.unwrap();
        assert_eq!(video.content_type, "video/webm; codecs=\"vp09.00.41.08\"");
        assert_eq!(video.transfer_function.as_deref(), Some("pq"));
        assert_eq!(video.color_gamut.as_deref(), Some("rec2020"));

        // Missing numbers fall back like `Number(...) || fallback`.
        let sparse = AdaptiveFormat {
            mime_type: Some("audio/mp4; codecs=\"mp4a.40.2\"".to_string()),
            width: f64::NAN,
            ..Default::default()
        };
        let audio = adaptive_format_decoding_config(&sparse)
            .unwrap()
            .audio
            .unwrap();
        assert_eq!(audio.channels, Some(2.0));
        assert_eq!(audio.samplerate, Some(1.0));
        assert_eq!(audio.bitrate, 1.0);

        assert!(adaptive_format_decoding_config(&AdaptiveFormat::default()).is_none());
        let text = AdaptiveFormat {
            mime_type: Some("text/vtt".to_string()),
            ..Default::default()
        };
        assert!(adaptive_format_decoding_config(&text).is_none());
        assert_eq!(adaptive_formats_decoding_configs(&[hdr, text]).len(), 1);
    }

    fn element(tag: &str, attributes: &[(&str, &str)], children: Vec<XmlChild>) -> XmlChild {
        XmlChild::Element(XmlNode {
            tag_name: tag.to_string(),
            attributes: attributes
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
            children,
        })
    }

    #[test]
    fn dash_manifest_tracks_match_shakas_queries() {
        let cicp = |name: &str, value: &str| {
            element(
                "SupplementalProperty",
                &[
                    ("schemeIdUri", &format!("urn:mpeg:mpegB:cicp:{name}")),
                    ("value", value),
                ],
                vec![],
            )
        };
        let mpd = XmlNode {
            tag_name: "MPD".to_string(),
            attributes: vec![],
            children: vec![element(
                "Period",
                &[],
                vec![
                    element(
                        "AdaptationSet",
                        &[
                            ("mimeType", "audio/webm"),
                            ("codecs", "opus"),
                            ("audioSamplingRate", "48000"),
                        ],
                        vec![
                            element("AudioChannelConfiguration", &[("value", "2")], vec![]),
                            element(
                                "Representation",
                                &[("id", "250"), ("bandwidth", "70000")],
                                vec![],
                            ),
                            element(
                                "Representation",
                                &[("id", "251"), ("bandwidth", "160000")],
                                vec![],
                            ),
                        ],
                    ),
                    element(
                        "AdaptationSet",
                        &[
                            ("mimeType", "video/webm"),
                            ("codecs", "vp9"),
                            ("frameRate", "30"),
                        ],
                        vec![
                            cicp("ColourPrimaries", "1"),
                            cicp("TransferCharacteristics", "1"),
                            element(
                                "Representation",
                                &[
                                    ("id", "247"),
                                    ("bandwidth", "900000"),
                                    ("width", "1280"),
                                    ("height", "720"),
                                ],
                                vec![],
                            ),
                        ],
                    ),
                    element(
                        "AdaptationSet",
                        &[("mimeType", "text/vtt")],
                        vec![element("Representation", &[("id", "en")], vec![])],
                    ),
                ],
            )],
        };
        let configs = dash_decoding_configs(&mpd);
        assert_eq!(configs.len(), 3);
        // Both audio representations key to one track.
        let audio_keys: Vec<_> = configs
            .iter()
            .filter(|c| c.audio.is_some())
            .map(|c| audio_key(&c.type_, c.audio.as_ref().unwrap()))
            .collect();
        assert_eq!(audio_keys[0], audio_keys[1]);
        let video = configs.iter().find_map(|c| c.video.as_ref()).unwrap();
        // Shaka corrects the short VP9 codec string before asking, which
        // the key does; the configuration keeps the manifest's string.
        assert_eq!(
            video_key("media-source", video),
            video_key("media-source", &video_config_corrected())
        );
        assert_eq!(video.color_gamut.as_deref(), Some("srgb"));
        assert_eq!(video.transfer_function, None);
    }

    fn video_config_corrected() -> VideoConfiguration {
        VideoConfiguration {
            content_type: "video/webm; codecs=\"vp09.00.41.08\"".to_string(),
            width: 1280.0,
            height: 720.0,
            bitrate: 900_000.0,
            framerate: 30.0,
            color_gamut: Some("srgb".to_string()),
            ..Default::default()
        }
    }

    #[test]
    fn dash_frame_rates_and_color_codes() {
        assert_eq!(parse_frame_rate(Some("30000/1001")), 30000.0 / 1001.0);
        assert_eq!(parse_frame_rate(Some("60")), 60.0);
        assert_eq!(parse_frame_rate(Some("")), 30.0);
        assert_eq!(parse_frame_rate(None), 30.0);
        assert_eq!(parse_frame_rate(Some("0/0")), 30.0);
        assert_eq!(parse_frame_rate(Some("abc")), 30.0);
    }

    #[test]
    fn common_matrix_and_cache_limits() {
        let configs = common_decoding_configs();
        assert_eq!(configs.len(), 3 + 21 * 2);
        assert_eq!(configs.iter().filter(|c| c.audio.is_some()).count(), 3);
        assert_eq!(install_decision(true, false, true), Some(true));
        assert_eq!(install_decision(true, false, false), Some(false));
        assert_eq!(install_decision(true, true, true), None);
        assert_eq!(install_decision(false, false, true), None);
        assert!(should_schedule_persist(true, false));
        assert!(!should_schedule_persist(true, true));
        assert!(!should_schedule_persist(false, false));
        let keys: Vec<String> = (0..=MAX_CACHED_TRACKS).map(|i| i.to_string()).collect();
        let refs: Vec<&str> = keys.iter().map(String::as_str).collect();
        assert_eq!(eviction_key(&refs), Some("0"));
        assert_eq!(eviction_key(&refs[1..]), None);
        assert!(!pending_query_expired(0.0, 4999.0));
        assert!(pending_query_expired(0.0, 5000.0));
    }
}

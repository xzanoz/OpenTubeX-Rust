//! Prefetch format selection and prefix sizing, ported from the pure
//! helpers of `src/renderer/helpers/player/mediaPrefixCache.js`
//! (`extractCodecs`, `isDrcAudioFormat`, `preparePrefetchCandidates`,
//! `pickVideoFromScored`, `selectPrefetchFormatsSync`, and
//! `computePrefixEnd`), with `getCodecPrefixes`/`getCodecFamily` inlined
//! from `videoCodecPreference.js`, `getMeteredAutoQualityMaxPixels` from
//! `meteredNetworkQuality.js`, and `chooseStartVariant` from
//! `startQuality.js` (also ported in `start_quality`).
//!
//! Caller boundary: fetching, the cache, MediaCapabilities queries, the
//! saved bandwidth estimate, whether the network is metered, and Shaka
//! stay with the caller (the player bridge). Each format carries the
//! decoding-info lookup the caller already resolved: no config, a cache
//! miss (the synchronous path gives up, as in the source), or the cached
//! info. The async `selectPrefetchFormats` loop, which queries
//! MediaCapabilities for cache misses, stays with the caller. Formats are
//! identified by their index in the caller's list. A numeric field that
//! is missing or not a number in JavaScript is `f64::NAN` here, which
//! `Number(...) || 0` reads as 0 the same way.
//!
//! The `selectPrefetchFormats` case in
//! `tests/unit/media-prefix-cache.test.mjs` is mirrored below; the other
//! helpers have no direct JavaScript test, so their tests follow the
//! branches of the source.

/// One adaptive format reduced to the fields selection reads.
#[derive(Clone, Debug, PartialEq)]
pub struct PrefetchFormat {
    pub url: Option<String>,
    pub mime_type: Option<String>,
    pub bitrate: f64,
    pub width: f64,
    pub height: f64,
    pub fps: f64,
    pub is_drc: bool,
    pub xtags: Option<String>,
    pub audio_is_default: bool,
    pub index_range_end: f64,
    pub content_length: f64,
    pub decoding: DecodingLookup,
}

impl Default for PrefetchFormat {
    fn default() -> Self {
        PrefetchFormat {
            url: None,
            mime_type: None,
            bitrate: f64::NAN,
            width: f64::NAN,
            height: f64::NAN,
            fps: f64::NAN,
            is_drc: false,
            xtags: None,
            audio_is_default: false,
            index_range_end: f64::NAN,
            content_length: f64::NAN,
            decoding: DecodingLookup::NoConfig,
        }
    }
}

/// What the caller's decoding-info cache says about a format.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DecodingLookup {
    /// No decoding config could be built; the source treats it as no info.
    NoConfig,
    /// A config exists but no cached answer; the sync path returns `None`.
    CacheMiss,
    Cached(DecodingInfo),
}

/// The `MediaCapabilitiesDecodingInfo` fields selection reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DecodingInfo {
    pub supported: bool,
    pub power_efficient: bool,
    pub smooth: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PrefetchPrefs<'a> {
    pub default_quality: &'a str,
    pub default_video_format: &'a str,
    pub preferred_video_codec: &'a str,
    pub metered_network_quality_limit: &'a str,
    pub network_metered: bool,
}

fn num(value: f64) -> f64 {
    if value.is_nan() || value == 0.0 {
        0.0
    } else {
        value
    }
}

/// JavaScript `Number(text)` for the quality strings the settings hold:
/// empty is 0, a plain decimal parses, anything else is `NaN`.
fn js_number(text: &str) -> f64 {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return 0.0;
    }
    trimmed.parse::<f64>().unwrap_or(f64::NAN)
}

/// The codec parameter of a MIME string, `''` when there is none.
pub fn extract_codecs(mime_type: Option<&str>) -> String {
    let Some(mime_type) = mime_type.filter(|mime| !mime.is_empty()) else {
        return String::new();
    };
    let lower = mime_type.to_lowercase();
    let Some(start) = lower.find("codecs") else {
        return String::new();
    };
    let rest = &mime_type[start + "codecs".len()..];
    let rest = rest.trim_start();
    let Some(rest) = rest.strip_prefix('=') else {
        return String::new();
    };
    let rest = rest.trim_start();
    let rest = rest.strip_prefix('"').unwrap_or(rest);
    let end = rest.find(['"', ';']).unwrap_or(rest.len());
    rest[..end].trim().to_string()
}

fn percent_decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(byte) =
                u8::from_str_radix(std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or(""), 16)
            {
                out.push(byte);
                i += 3;
                continue;
            }
        }
        out.push(if bytes[i] == b'+' { b' ' } else { bytes[i] });
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Whether a raw adaptive audio format is DRC, from its flags, its parsed
/// `xtags`, or the `xtags` query parameter of its URL.
pub fn is_drc_audio_format(format: &PrefetchFormat) -> bool {
    if format.is_drc {
        return true;
    }
    if format
        .xtags
        .as_deref()
        .is_some_and(|xtags| xtags.contains("drc=1"))
    {
        return true;
    }
    if let Some(url) = format.url.as_deref().filter(|url| url.contains("drc")) {
        if let Some((_, query)) = url.split_once('?') {
            for pair in query.split('&') {
                if let Some(value) = pair.strip_prefix("xtags=") {
                    let value = value.split('#').next().unwrap_or(value);
                    if percent_decode(value).contains("drc=1") {
                        return true;
                    }
                }
            }
        }
    }
    false
}

fn codec_prefixes(preference: &str) -> &'static [&'static str] {
    match preference {
        "av1" => &["av01"],
        "vp9" => &["vp09", "vp9"],
        "h264" => &["avc1"],
        _ => &[],
    }
}

fn codec_family(codecs: &str) -> String {
    let prefix = codecs.split('.').next().unwrap_or("").to_lowercase();
    match prefix.as_str() {
        "avc3" => "avc1".to_string(),
        "hev1" => "hvc1".to_string(),
        "vp9" => "vp09".to_string(),
        _ => prefix,
    }
}

/// The most pixels auto quality may pick on a metered network.
pub fn metered_auto_quality_max_pixels(limit: &str, network_metered: bool) -> f64 {
    if !network_metered || limit == "none" {
        return f64::INFINITY;
    }
    let height = js_number(limit).trunc();
    (height * 8.0 / 9.0).ceil() * 2.0 * height
}

#[derive(Clone, Debug, PartialEq)]
pub struct PrefetchCandidates {
    /// Format indices, best audio first.
    pub ordered_audio: Vec<usize>,
    pub video_pool: Vec<usize>,
    pub numeric_quality: f64,
    pub is_fixed_quality: bool,
}

/// Narrows audio and video candidates to the small set matching the
/// user's codec and quality preferences.
pub fn prepare_prefetch_candidates(
    formats: &[PrefetchFormat],
    prefs: &PrefetchPrefs,
) -> PrefetchCandidates {
    let usable = |format: &PrefetchFormat, kind: &str| {
        format.url.is_some()
            && format
                .mime_type
                .as_deref()
                .is_some_and(|mime| mime.starts_with(kind))
    };
    let audio_formats: Vec<usize> = (0..formats.len())
        .filter(|&i| usable(&formats[i], "audio/"))
        .collect();
    let video_formats: Vec<usize> = if prefs.default_video_format == "audio" {
        Vec::new()
    } else {
        (0..formats.len())
            .filter(|&i| usable(&formats[i], "video/"))
            .collect()
    };

    let non_drc: Vec<usize> = audio_formats
        .iter()
        .copied()
        .filter(|&i| !is_drc_audio_format(&formats[i]))
        .collect();
    let audio_pool = if non_drc.is_empty() {
        audio_formats
    } else {
        non_drc
    };
    let default_track: Vec<usize> = audio_pool
        .iter()
        .copied()
        .filter(|&i| formats[i].audio_is_default)
        .collect();
    let main_audio = if default_track.is_empty() {
        audio_pool
    } else {
        default_track
    };

    let is_opus =
        |i: usize| extract_codecs(formats[i].mime_type.as_deref()).to_lowercase() == "opus";
    let by_bitrate_desc = |pool: &mut Vec<usize>| {
        pool.sort_by(|&a, &b| {
            num(formats[b].bitrate)
                .partial_cmp(&num(formats[a].bitrate))
                .unwrap_or(std::cmp::Ordering::Equal)
        });
    };
    let mut opus: Vec<usize> = main_audio.iter().copied().filter(|&i| is_opus(i)).collect();
    let ordered_audio = if opus.is_empty() {
        let mut all = main_audio;
        by_bitrate_desc(&mut all);
        all
    } else {
        let mut rest: Vec<usize> = main_audio
            .iter()
            .copied()
            .filter(|&i| !is_opus(i))
            .collect();
        by_bitrate_desc(&mut opus);
        by_bitrate_desc(&mut rest);
        opus.extend(rest);
        opus
    };

    let mut video_pool = video_formats;
    for prefix in codec_prefixes(prefs.preferred_video_codec) {
        let matching: Vec<usize> = video_pool
            .iter()
            .copied()
            .filter(|&i| extract_codecs(formats[i].mime_type.as_deref()).starts_with(prefix))
            .collect();
        if !matching.is_empty() {
            video_pool = matching;
            break;
        }
    }

    let numeric_quality = js_number(prefs.default_quality);
    let is_fixed_quality = numeric_quality.is_finite() && numeric_quality > 0.0;

    if !video_pool.is_empty() {
        if is_fixed_quality {
            let first = &formats[video_pool[0]];
            let is_portrait = num(first.height) > num(first.width);
            let size_of = |i: usize| {
                if is_portrait {
                    num(formats[i].width)
                } else {
                    num(formats[i].height)
                }
            };
            let exact_or_lower: Vec<usize> = video_pool
                .iter()
                .copied()
                .filter(|&i| size_of(i) > 0.0 && size_of(i) <= numeric_quality)
                .collect();
            let target_pool = if exact_or_lower.is_empty() {
                video_pool.clone()
            } else {
                exact_or_lower.clone()
            };
            let target_size = if !exact_or_lower.is_empty() {
                target_pool
                    .iter()
                    .map(|&i| size_of(i))
                    .fold(f64::NEG_INFINITY, f64::max)
            } else {
                target_pool
                    .iter()
                    .map(|&i| size_of(i))
                    .filter(|size| *size > 0.0)
                    .fold(f64::INFINITY, f64::min)
            };
            let narrowed: Vec<usize> = target_pool
                .into_iter()
                .filter(|&i| size_of(i) == target_size)
                .collect();
            if !narrowed.is_empty() {
                video_pool = narrowed;
            }
        } else {
            let max_pixels = metered_auto_quality_max_pixels(
                prefs.metered_network_quality_limit,
                prefs.network_metered,
            );
            if max_pixels.is_finite() {
                let capped: Vec<usize> = video_pool
                    .iter()
                    .copied()
                    .filter(|&i| num(formats[i].width) * num(formats[i].height) <= max_pixels)
                    .collect();
                if !capped.is_empty() {
                    video_pool = capped;
                }
            }
        }
    }

    PrefetchCandidates {
        ordered_audio,
        video_pool,
        numeric_quality,
        is_fixed_quality,
    }
}

/// `chooseStartVariant` over pseudo-variants, returning the chosen index
/// into `variants` (format index, width, height, audio bandwidth).
fn choose_start_variant(variants: &[(usize, f64, f64, f64)], quality: f64) -> Option<usize> {
    let with_video: Vec<usize> = (0..variants.len())
        .filter(|&i| variants[i].1 != 0.0 && variants[i].2 != 0.0)
        .collect();
    if with_video.is_empty() {
        return None;
    }
    let is_portrait = variants[with_video[0]].2 > variants[with_video[0]].1;
    let size = |i: usize| {
        if is_portrait {
            variants[i].1
        } else {
            variants[i].2
        }
    };
    let dash_quality = |i: usize| {
        let (width, height) = (variants[i].1, variants[i].2);
        let (primary, secondary) = if height > width {
            (width, height)
        } else {
            (height, width)
        };
        if secondary / primary > 16.0 / 9.0 {
            (secondary * 9.0 / 16.0).round()
        } else {
            primary
        }
    };
    let mut matches: Vec<usize> = with_video
        .iter()
        .copied()
        .filter(|&i| dash_quality(i) == quality)
        .collect();
    if matches.is_empty() {
        matches = with_video
            .iter()
            .copied()
            .filter(|&i| quality > size(i))
            .collect();
    }
    if matches.is_empty() {
        let lowest = with_video
            .iter()
            .map(|&i| size(i))
            .fold(f64::INFINITY, f64::min);
        matches = with_video
            .iter()
            .copied()
            .filter(|&i| size(i) == lowest)
            .collect();
    }
    let largest = matches
        .iter()
        .map(|&i| size(i))
        .fold(f64::NEG_INFINITY, f64::max);
    matches
        .into_iter()
        .filter(|&i| size(i) == largest)
        .reduce(|best, i| {
            if variants[i].3 > variants[best].3 {
                i
            } else {
                best
            }
        })
        .map(|i| variants[i].0)
}

/// Selects the final video format once decoding-info results are known.
/// `video_pool` pairs format indices with their info (`None` for no
/// config); `bandwidth_estimate` is the caller's saved estimate.
pub fn pick_video_from_scored(
    formats: &[PrefetchFormat],
    video_pool: &[(usize, Option<DecodingInfo>)],
    selected_audio: Option<usize>,
    numeric_quality: f64,
    is_fixed_quality: bool,
    bandwidth_estimate: Option<f64>,
) -> Option<usize> {
    let mut supported: Vec<(usize, Option<DecodingInfo>)> = video_pool
        .iter()
        .copied()
        .filter(|(_, info)| info.map_or(true, |info| info.supported))
        .collect();
    if supported.is_empty() {
        supported = video_pool.to_vec();
    }

    // powerEfficient counts twice, smooth once, as in the source.
    let score_of = |info: Option<DecodingInfo>| match info {
        Some(info) => {
            (if info.power_efficient { 2 } else { 0 }) + (if info.smooth { 1 } else { 0 })
        }
        None => 0,
    };
    let mut best_score_by_width: Vec<(f64, i64)> = Vec::new();
    for (index, info) in &supported {
        let width = num(formats[*index].width);
        let score = score_of(*info);
        match best_score_by_width.iter_mut().find(|(w, _)| *w == width) {
            Some(entry) => entry.1 = entry.1.max(score),
            None => best_score_by_width.push((width, score)),
        }
    }
    let scored: Vec<usize> = supported
        .iter()
        .filter(|(index, info)| {
            let width = num(formats[*index].width);
            best_score_by_width
                .iter()
                .find(|(w, _)| *w == width)
                .is_some_and(|(_, best)| score_of(*info) == *best)
        })
        .map(|(index, _)| *index)
        .collect();

    let efficiency =
        |i: usize| match codec_family(&extract_codecs(formats[i].mime_type.as_deref())).as_str() {
            "vp09" => 0.9,
            "hvc1" => 0.85,
            "av01" => 0.7,
            _ => 1.0,
        };
    let mut sorted = scored;
    sorted.sort_by(|&a, &b| {
        let (ba, bb) = (num(formats[a].bitrate), num(formats[b].bitrate));
        if ba != 0.0 && bb != 0.0 && ba != bb {
            return ba.partial_cmp(&bb).unwrap_or(std::cmp::Ordering::Equal);
        }
        if num(formats[a].width) != num(formats[b].width) {
            return num(formats[a].width)
                .partial_cmp(&num(formats[b].width))
                .unwrap_or(std::cmp::Ordering::Equal);
        }
        efficiency(a)
            .partial_cmp(&efficiency(b))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let mut group_codec: Vec<(String, String)> = Vec::new();
    let mut auto_videos: Vec<usize> = Vec::new();
    for i in sorted {
        let format = &formats[i];
        let group = format!(
            "{};{};{}",
            js_display(format.width),
            js_display(format.height),
            num(format.fps).round() as i64
        );
        let family = codec_family(&extract_codecs(format.mime_type.as_deref()));
        match group_codec.iter().find(|(g, _)| *g == group) {
            Some((_, chosen)) => {
                if *chosen == family {
                    auto_videos.push(i);
                }
            }
            None => {
                group_codec.push((group, family));
                auto_videos.push(i);
            }
        }
    }

    let audio_bandwidth = selected_audio.map_or(0.0, |i| num(formats[i].bitrate));
    let pseudo: Vec<(usize, f64, f64, f64)> = auto_videos
        .iter()
        .map(|&i| {
            (
                i,
                num(formats[i].width),
                num(formats[i].height),
                audio_bandwidth,
            )
        })
        .collect();
    if is_fixed_quality {
        return choose_start_variant(&pseudo, numeric_quality);
    }
    let budget = bandwidth_estimate.unwrap_or(1_000_000.0) * 0.85;
    let bandwidth = |i: usize| num(formats[i].bitrate) + audio_bandwidth;
    let mut fitting: Vec<usize> = auto_videos
        .iter()
        .copied()
        .filter(|&i| bandwidth(i) <= budget)
        .collect();
    fitting.sort_by(|&a, &b| {
        bandwidth(b)
            .partial_cmp(&bandwidth(a))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    if let Some(first) = fitting.first() {
        return Some(*first);
    }
    let mut by_bandwidth = auto_videos;
    by_bandwidth.sort_by(|&a, &b| {
        bandwidth(a)
            .partial_cmp(&bandwidth(b))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    by_bandwidth.first().copied()
}

/// How a JavaScript template string prints a format dimension: integers
/// without a fraction, `NaN` as `NaN`.
fn js_display(value: f64) -> String {
    if value.is_nan() {
        "NaN".to_string()
    } else if value.fract() == 0.0 && value.abs() < 1e15 {
        format!("{}", value as i64)
    } else {
        format!("{value}")
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PrefetchSelection {
    pub video: Option<usize>,
    pub audio: Option<usize>,
}

/// The synchronous fast path: `None` when any candidate still needs an
/// async MediaCapabilities query.
pub fn select_prefetch_formats_sync(
    formats: &[PrefetchFormat],
    prefs: &PrefetchPrefs,
    bandwidth_estimate: Option<f64>,
) -> Option<PrefetchSelection> {
    if formats.is_empty() {
        return Some(PrefetchSelection {
            video: None,
            audio: None,
        });
    }
    let candidates = prepare_prefetch_candidates(formats, prefs);

    let mut selected_audio = None;
    for &candidate in &candidates.ordered_audio {
        match formats[candidate].decoding {
            DecodingLookup::NoConfig => {
                selected_audio = Some(candidate);
                break;
            }
            DecodingLookup::CacheMiss => return None,
            DecodingLookup::Cached(info) => {
                if info.supported {
                    selected_audio = Some(candidate);
                    break;
                }
            }
        }
    }

    if candidates.video_pool.is_empty() {
        return Some(PrefetchSelection {
            video: None,
            audio: selected_audio,
        });
    }

    let mut video_with_info = Vec::new();
    for &index in &candidates.video_pool {
        match formats[index].decoding {
            DecodingLookup::NoConfig => video_with_info.push((index, None)),
            DecodingLookup::CacheMiss => return None,
            DecodingLookup::Cached(info) => video_with_info.push((index, Some(info))),
        }
    }

    Some(PrefetchSelection {
        video: pick_video_from_scored(
            formats,
            &video_with_info,
            selected_audio,
            candidates.numeric_quality,
            candidates.is_fixed_quality,
            bandwidth_estimate,
        ),
        audio: selected_audio,
    })
}

pub const MIN_VIDEO_MEDIA_PREFIX_BYTES: f64 = 262_144.0;
pub const MAX_VIDEO_MEDIA_PREFIX_BYTES: f64 = 1_600_000.0;
pub const MIN_AUDIO_MEDIA_PREFIX_BYTES: f64 = 196_608.0;
pub const MAX_AUDIO_MEDIA_PREFIX_BYTES: f64 = 262_144.0;
pub const VIDEO_PREFIX_SECONDS: f64 = 6.8;
pub const AUDIO_PREFIX_SECONDS: f64 = 11.0;

/// The inclusive byte end for a prefix fetch, or `None` without a usable
/// index range.
pub fn compute_prefix_end(
    format: &PrefetchFormat,
    is_audio: bool,
    index_only: bool,
) -> Option<f64> {
    let index_end = format.index_range_end;
    if !index_end.is_finite() || index_end <= 0.0 {
        return None;
    }
    let max_end = if format.content_length.is_finite() && format.content_length > 1.0 {
        format.content_length - 1.0
    } else {
        f64::INFINITY
    };
    if index_only {
        return Some(max_end.min(index_end));
    }
    let bitrate = if num(format.bitrate) != 0.0 {
        format.bitrate
    } else if is_audio {
        128_000.0
    } else {
        1_500_000.0
    };
    let media_bytes = if is_audio {
        MAX_AUDIO_MEDIA_PREFIX_BYTES
            .min(MIN_AUDIO_MEDIA_PREFIX_BYTES.max((bitrate * AUDIO_PREFIX_SECONDS / 8.0).ceil()))
    } else {
        MAX_VIDEO_MEDIA_PREFIX_BYTES
            .min(MIN_VIDEO_MEDIA_PREFIX_BYTES.max((bitrate * VIDEO_PREFIX_SECONDS / 8.0).ceil()))
    };
    Some(max_end.min(index_end + media_bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn format(url: &str, mime: &str, bitrate: f64) -> PrefetchFormat {
        PrefetchFormat {
            url: Some(url.to_string()),
            mime_type: Some(mime.to_string()),
            bitrate,
            ..Default::default()
        }
    }

    fn prefs(quality: &'static str) -> PrefetchPrefs<'static> {
        PrefetchPrefs {
            default_quality: quality,
            default_video_format: "dash",
            preferred_video_codec: "auto",
            metered_network_quality_limit: "unlimited",
            network_metered: false,
        }
    }

    #[test]
    fn extract_codecs_shapes() {
        assert_eq!(
            extract_codecs(Some("video/mp4; codecs=\"av01.0.08M.08\"")),
            "av01.0.08M.08"
        );
        assert_eq!(extract_codecs(Some("audio/webm; codecs=opus")), "opus");
        assert_eq!(extract_codecs(Some("video/webm")), "");
        assert_eq!(extract_codecs(Some("")), "");
        assert_eq!(extract_codecs(None), "");
    }

    #[test]
    fn drc_detection() {
        let mut f = format("https://x/videoplayback?xtags=drc%3D1", "audio/webm", 1.0);
        assert!(is_drc_audio_format(&f));
        f.url = Some("https://x/videoplayback?itag=251".to_string());
        assert!(!is_drc_audio_format(&f));
        f.xtags = Some("acont=dubbed:drc=1".to_string());
        assert!(is_drc_audio_format(&f));
        f.xtags = None;
        f.is_drc = true;
        assert!(is_drc_audio_format(&f));
    }

    #[test]
    fn mirrored_select_prefetch_formats_case() {
        // tests/unit/media-prefix-cache.test.mjs: DRC Opus in URL xtags is
        // skipped, plain Opus wins over mp4a, 1080p vp9 is picked.
        let mut formats = vec![
            format(
                "https://rr1---sn-a.googlevideo.com/videoplayback?id=v1&itag=251&lmt=2&xtags=drc%3D1",
                "audio/webm; codecs=\"opus\"",
                150_000.0,
            ),
            format(
                "https://rr1---sn-a.googlevideo.com/videoplayback?id=v1&itag=251&lmt=1",
                "audio/webm; codecs=\"opus\"",
                128_000.0,
            ),
            format(
                "https://rr1---sn-a.googlevideo.com/videoplayback?id=v1&itag=140&lmt=1",
                "audio/mp4; codecs=\"mp4a.40.2\"",
                130_000.0,
            ),
            format(
                "https://rr1---sn-a.googlevideo.com/videoplayback?id=v1&itag=248&lmt=1",
                "video/webm; codecs=\"vp9\"",
                1_200_000.0,
            ),
            format(
                "https://rr1---sn-a.googlevideo.com/videoplayback?id=v1&itag=247&lmt=1",
                "video/webm; codecs=\"vp9\"",
                600_000.0,
            ),
        ];
        formats[3].width = 1920.0;
        formats[3].height = 1080.0;
        formats[3].fps = 30.0;
        formats[4].width = 1280.0;
        formats[4].height = 720.0;
        formats[4].fps = 30.0;
        let picked = select_prefetch_formats_sync(&formats, &prefs("1080"), None).unwrap();
        assert_eq!(picked.audio, Some(1));
        assert_eq!(picked.video, Some(3));
    }

    #[test]
    fn prepare_audio_order_and_default_track() {
        let mut formats = vec![
            format("https://x/a", "audio/mp4; codecs=\"mp4a.40.2\"", 200_000.0),
            format("https://x/b", "audio/webm; codecs=\"opus\"", 100_000.0),
            format("https://x/c", "audio/webm; codecs=\"opus\"", 160_000.0),
        ];
        let candidates = prepare_prefetch_candidates(&formats, &prefs("auto"));
        assert_eq!(candidates.ordered_audio, [2, 1, 0]);
        formats[0].audio_is_default = true;
        let candidates = prepare_prefetch_candidates(&formats, &prefs("auto"));
        assert_eq!(candidates.ordered_audio, [0]);
        // All DRC: the pool falls back to every audio format.
        for f in &mut formats {
            f.is_drc = true;
            f.audio_is_default = false;
        }
        let candidates = prepare_prefetch_candidates(&formats, &prefs("auto"));
        assert_eq!(candidates.ordered_audio, [2, 1, 0]);
    }

    #[test]
    fn prepare_video_codec_and_quality_narrowing() {
        let mut formats = vec![
            format(
                "https://x/a",
                "video/mp4; codecs=\"avc1.640028\"",
                2_000_000.0,
            ),
            format(
                "https://x/b",
                "video/webm; codecs=\"vp09.00.40.08\"",
                1_500_000.0,
            ),
            format(
                "https://x/c",
                "video/webm; codecs=\"vp09.00.31.08\"",
                800_000.0,
            ),
        ];
        formats[0].width = 1920.0;
        formats[0].height = 1080.0;
        formats[1].width = 1920.0;
        formats[1].height = 1080.0;
        formats[2].width = 1280.0;
        formats[2].height = 720.0;
        let mut p = prefs("720");
        p.preferred_video_codec = "vp9";
        let candidates = prepare_prefetch_candidates(&formats, &p);
        assert_eq!(candidates.video_pool, [2]);
        assert!(candidates.is_fixed_quality);
        // Fixed quality above everything keeps the largest.
        let candidates = prepare_prefetch_candidates(&formats, &prefs("2160"));
        assert_eq!(candidates.video_pool, [0, 1]);
        // Audio-only drops video entirely.
        p.default_video_format = "audio";
        let candidates = prepare_prefetch_candidates(&formats, &p);
        assert!(candidates.video_pool.is_empty());
    }

    #[test]
    fn prepare_portrait_and_metered_cap() {
        let mut formats = vec![
            format("https://x/a", "video/mp4; codecs=\"avc1\"", 1_000_000.0),
            format("https://x/b", "video/mp4; codecs=\"avc1\"", 500_000.0),
        ];
        formats[0].width = 1080.0;
        formats[0].height = 1920.0;
        formats[1].width = 720.0;
        formats[1].height = 1280.0;
        // Portrait: quality compares width.
        let candidates = prepare_prefetch_candidates(&formats, &prefs("720"));
        assert_eq!(candidates.video_pool, [1]);
        let mut p = prefs("auto");
        p.network_metered = true;
        p.metered_network_quality_limit = "480";
        let candidates = prepare_prefetch_candidates(&formats, &p);
        assert!(candidates.video_pool.is_empty() || candidates.video_pool.len() == 2);
        assert_eq!(metered_auto_quality_max_pixels("480", true), 854.0 * 480.0);
        assert_eq!(metered_auto_quality_max_pixels("480", false), f64::INFINITY);
        assert_eq!(metered_auto_quality_max_pixels("none", true), f64::INFINITY);
    }

    #[test]
    fn sync_path_cache_miss_and_unsupported_audio() {
        let mut formats = vec![
            format("https://x/a", "audio/webm; codecs=\"opus\"", 128_000.0),
            format("https://x/b", "audio/mp4; codecs=\"mp4a.40.2\"", 130_000.0),
        ];
        formats[0].decoding = DecodingLookup::CacheMiss;
        assert_eq!(
            select_prefetch_formats_sync(&formats, &prefs("auto"), None),
            None
        );
        formats[0].decoding = DecodingLookup::Cached(DecodingInfo {
            supported: false,
            power_efficient: false,
            smooth: false,
        });
        let picked = select_prefetch_formats_sync(&formats, &prefs("auto"), None).unwrap();
        assert_eq!(picked.audio, Some(1));
        assert_eq!(picked.video, None);
        assert_eq!(
            select_prefetch_formats_sync(&[], &prefs("auto"), None),
            Some(PrefetchSelection {
                video: None,
                audio: None
            })
        );
    }

    #[test]
    fn pick_video_scoring_and_auto_budget() {
        let mut formats = vec![
            format("https://x/a", "video/webm; codecs=\"vp09\"", 4_000_000.0),
            format("https://x/b", "video/mp4; codecs=\"avc1\"", 2_000_000.0),
            format("https://x/c", "video/webm; codecs=\"vp09\"", 1_000_000.0),
        ];
        for (i, (w, h)) in [(1920.0, 1080.0), (1280.0, 720.0), (640.0, 360.0)]
            .iter()
            .enumerate()
        {
            formats[i].width = *w;
            formats[i].height = *h;
            formats[i].fps = 30.0;
        }
        let pool: Vec<(usize, Option<DecodingInfo>)> = vec![(0, None), (1, None), (2, None)];
        // No estimate: 850k budget fits nothing, lowest bandwidth wins.
        assert_eq!(
            pick_video_from_scored(&formats, &pool, None, f64::NAN, false, None),
            Some(2)
        );
        // A 3M estimate fits the 720p under 85%.
        assert_eq!(
            pick_video_from_scored(&formats, &pool, None, f64::NAN, false, Some(3_000_000.0)),
            Some(1)
        );
        // Unsupported everything falls back to the whole pool.
        let unsupported = DecodingInfo {
            supported: false,
            power_efficient: true,
            smooth: true,
        };
        let pool = vec![(0, Some(unsupported)), (1, Some(unsupported))];
        assert_eq!(
            pick_video_from_scored(&formats, &pool, None, 720.0, true, None),
            Some(1)
        );
    }

    #[test]
    fn compute_prefix_end_branches() {
        let mut f = format("https://x/a", "video/mp4", 1_500_000.0);
        assert_eq!(compute_prefix_end(&f, false, false), None);
        f.index_range_end = 1000.0;
        assert_eq!(compute_prefix_end(&f, false, true), Some(1000.0));
        // 1.5 Mbps * 6.8s / 8 = 1_275_000 bytes of media.
        assert_eq!(compute_prefix_end(&f, false, false), Some(1_276_000.0));
        f.content_length = 500_000.0;
        assert_eq!(compute_prefix_end(&f, false, false), Some(499_999.0));
        // Audio clamps to its byte budget; missing bitrate uses defaults.
        f.content_length = f64::NAN;
        f.bitrate = f64::NAN;
        assert_eq!(
            compute_prefix_end(&f, true, false),
            Some(1000.0 + MIN_AUDIO_MEDIA_PREFIX_BYTES)
        );
        f.bitrate = 10_000_000.0;
        assert_eq!(
            compute_prefix_end(&f, true, false),
            Some(1000.0 + MAX_AUDIO_MEDIA_PREFIX_BYTES)
        );
        assert_eq!(
            compute_prefix_end(&f, false, false),
            Some(1000.0 + MAX_VIDEO_MEDIA_PREFIX_BYTES)
        );
    }
}

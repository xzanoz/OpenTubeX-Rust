//! Download stream selection and size estimates, ported from
//! `src/renderer/helpers/downloadSize.js`.
//!
//! Caller boundary: yt-dlp itself stays with the caller, which maps its
//! format list into `DownloadFormat`s (bitrates already in bit/s, as
//! `mapPlaybackFormat` reports them) and runs the download. The language
//! tag check and expected-duration calculation are inlined from
//! `src/ytDlpArguments.js` so this file stands alone. The tests below
//! mirror the download-size cases of `tests/unit/yt-dlp-arguments.test.mjs`.

/// One yt-dlp format, with the fields this module reads. `None` is a field
/// yt-dlp did not report.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DownloadFormat {
    pub vcodec: Option<String>,
    pub acodec: Option<String>,
    pub width: Option<f64>,
    pub height: Option<f64>,
    pub fps: Option<f64>,
    pub file_size: Option<f64>,
    pub bitrate: Option<f64>,
    pub audio_bitrate: Option<f64>,
    pub audio_sample_rate: Option<f64>,
    pub audio_channels: Option<f64>,
    pub language: Option<String>,
    pub format_note: Option<String>,
    pub dynamic_range: Option<String>,
}

/// What is known about a downloadable video.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DownloadInfo {
    pub formats: Vec<DownloadFormat>,
    pub duration: Option<f64>,
    pub is_live: bool,
    pub live_status: Option<String>,
    /// Why the format lookup failed, when yt-dlp reported one.
    pub error: Option<String>,
    /// Why yt-dlp found no formats, from its warnings.
    pub no_formats_reason: Option<String>,
}

/// What custom yt-dlp arguments change that the download dialog would
/// otherwise predict. This classification only decides which estimates
/// stay visible; it is not an allowlist and never decides whether an
/// argument may run.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CustomArgumentEffects {
    /// Other streams than the estimates expect, or cut/converted ones:
    /// size estimates hide.
    pub streams: bool,
    /// Only the container changes: the container label hides, sizes stay.
    pub container: bool,
}

const CONTAINER_ARGS: &[&str] = &["--merge-output-format", "--remux-video"];
// Options that pick other streams than the ones the estimates expect,
// or that cut or convert them. `--S-force` is yt-dlp's own spelling.
const STREAM_ARGS: &[&str] = &[
    "--all-formats",
    "--audio-format",
    "--audio-multistreams",
    "--audio-quality",
    "--download-sections",
    "--extract-audio",
    "--extractor-args",
    "--format",
    "--format-sort",
    "--format-sort-force",
    "--format-sort-reset",
    "--no-audio-multistreams",
    "--no-download",
    "--prefer-free-formats",
    "--preset-alias",
    "--recode-video",
    "--remove-chapters",
    "--S-force",
    "--skip-download",
    "--sponsorblock-remove",
    "--video-multistreams",
];
// -f/--format, -S/--format-sort, -t/--preset-alias and -x/--extract-audio
const SHORT_STREAM_ARGS: &str = "fStx";
// Short options that take a value consume the rest of a combined
// argument such as `-fbest` (from `src/ytDlpArguments.js`).
const SHORT_ARGS_WITH_VALUES: &str = "2INOPRSafoprtu";

/// Port of `matchesOption` in `src/ytDlpArguments.js`: yt-dlp accepts
/// unambiguous prefixes of long options, so `--form` runs `--format`,
/// and combined short options, so `-kx` is `-k -x`.
fn matches_option(argument: &str, long_options: &[&str], short_options: &str) -> bool {
    if argument.starts_with('-') && !argument[1..].starts_with('-') && argument.len() > 1 {
        for option in argument[1..].chars() {
            if short_options.contains(option) {
                return true;
            }
            if SHORT_ARGS_WITH_VALUES.contains(option) {
                return false;
            }
        }
        return false;
    }
    let option = argument.split('=').next().unwrap_or("");
    option.starts_with("--")
        && option.len() > 2
        && long_options.iter().any(|long| long.starts_with(option))
}

/// Splits an argument string the way `string-argv` does for the option
/// check: whitespace separates, quotes group and are removed, a
/// backslash escapes the next character outside single quotes.
fn split_arguments(args: &str) -> Vec<String> {
    let mut arguments = Vec::new();
    let mut current = String::new();
    let mut quote: Option<char> = None;
    let mut chars = args.chars();
    let mut started = false;
    while let Some(character) = chars.next() {
        match quote {
            Some('\'') => {
                if character == '\'' {
                    quote = None;
                } else {
                    current.push(character);
                }
            }
            Some(_) => match character {
                '"' => quote = None,
                '\\' => {
                    if let Some(next) = chars.next() {
                        current.push(next);
                    }
                }
                _ => current.push(character),
            },
            None => match character {
                '\'' | '"' => {
                    quote = Some(character);
                    started = true;
                }
                '\\' => {
                    started = true;
                    if let Some(next) = chars.next() {
                        current.push(next);
                    }
                }
                character if character.is_whitespace() => {
                    if started {
                        arguments.push(std::mem::take(&mut current));
                        started = false;
                    }
                }
                _ => {
                    started = true;
                    current.push(character);
                }
            },
        }
    }
    if started {
        arguments.push(current);
    }
    arguments
}

/// What the global and per-download custom arguments change. On iOS the
/// container arguments also count as stream arguments, because iOS only
/// narrows its choice while yt-dlp picks the container.
pub fn custom_argument_effects(
    custom_arguments: &[Option<&str>],
    is_ios: bool,
) -> CustomArgumentEffects {
    let args: Vec<String> = custom_arguments
        .iter()
        .flat_map(|value| split_arguments(value.unwrap_or("")))
        .collect();
    CustomArgumentEffects {
        streams: args.iter().any(|argument| {
            matches_option(argument, STREAM_ARGS, SHORT_STREAM_ARGS)
                || (is_ios && matches_option(argument, CONTAINER_ARGS, ""))
        }),
        container: args.iter().any(|argument| {
            matches_option(
                argument,
                &[
                    "--merge-output-format",
                    "--remux-video",
                    "--embed-thumbnail",
                    "--no-embed-thumbnail",
                ],
                "",
            )
        }),
    }
}

/// The download choices that affect which streams yt-dlp picks.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DownloadOptions {
    pub mode: String,
    pub video_codec: Option<String>,
    pub audio_languages: Option<Vec<String>>,
    pub start_time: Option<String>,
    pub end_time: Option<String>,
}

// yt-dlp's FormatSorter expands codec:<limit> to vcodec:<limit>,acodec.
// Each entry is the prefixes one of the original's codec regexes matches.
const VIDEO_CODEC_ORDER: &[&[&str]] = &[
    &["av1", "av01"],
    &["vp9.2", "vp9.02", "vp09.2", "vp09.02"],
    &["vp9", "vp09"],
    &["h265", "x265", "hv", "hvc", "hev", "hevc"],
    &["h264", "x264", "avc"],
    &["vp8", "vp08"],
    &["mp4v", "h263"],
    &["theora"],
];
const AUDIO_CODEC_ORDER: &[&[&str]] = &[
    &["flac", "alac"],
    &["wav", "aiff"],
    &["opus"],
    &["vorbis", "ogg"],
    &["aac"],
    &["m4", "mp4", "m4a", "mp4a"],
    &["mp3"],
    &["ac4", "ac-4"],
    &["ec3", "ec-3", "eac3", "eac-3", "e-c3", "e-ac3", "e-ac-3"],
    &["ac3", "ac-3"],
    &["dts"],
];

fn codec_rank(codec: Option<&str>, order: &[&[&str]]) -> f64 {
    let Some(codec) = codec.filter(|codec| !codec.is_empty()) else {
        return -1.0;
    };
    if codec == "none" {
        return -2.0;
    }
    let lower = codec.to_lowercase();
    match order
        .iter()
        .position(|prefixes| prefixes.iter().any(|prefix| lower.starts_with(prefix)))
    {
        Some(index) => (order.len() - index) as f64,
        None => 0.0,
    }
}

// For each -S field, yt-dlp prefers the highest value up to the limit,
// then the lowest one above it. Unspecified fields keep the original order.
fn capped_rank(value: f64, limit: f64) -> f64 {
    if limit == 0.0 || limit.is_nan() {
        return 0.0;
    }
    if value <= limit {
        value
    } else {
        -value
    }
}

fn has_audio(format: &DownloadFormat) -> bool {
    matches!(&format.acodec, Some(acodec) if !acodec.is_empty() && acodec != "none")
}

/// JavaScript truthiness for a possibly missing number.
fn truthy(value: Option<f64>) -> bool {
    matches!(value, Some(value) if value != 0.0 && !value.is_nan())
}

/// JavaScript `Number(text)` for the quality strings downloads pass.
fn js_number(text: &str) -> f64 {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return 0.0;
    }
    trimmed.parse().unwrap_or(f64::NAN)
}

fn select_video_streams(
    formats: &[DownloadFormat],
    quality: &str,
    video_codec: Option<&str>,
    video_only: bool,
) -> (Option<usize>, Option<usize>) {
    let resolution_limit = js_number(quality);
    let codec_limit = match video_codec.filter(|codec| !codec.is_empty()) {
        Some(codec) => codec_rank(Some(codec), VIDEO_CODEC_ORDER),
        None => 0.0,
    };
    let mut video = None;
    let mut audio = None;
    let mut best_resolution = f64::NEG_INFINITY;
    let mut best_video_codec = f64::NEG_INFINITY;
    let mut best_combined_audio = f64::NEG_INFINITY;
    let mut best_separate_audio = f64::NEG_INFINITY;
    for (index, format) in formats.iter().enumerate() {
        let Some(vcodec) = format.vcodec.as_deref().filter(|codec| !codec.is_empty()) else {
            continue;
        };
        let audio_rank = if codec_limit != 0.0 {
            codec_rank(format.acodec.as_deref(), AUDIO_CODEC_ORDER)
        } else {
            0.0
        };
        if vcodec == "none" {
            if has_audio(format) && audio_rank >= best_separate_audio {
                audio = Some(index);
                best_separate_audio = audio_rank;
            }
            continue;
        }
        // Like yt-dlp's `bv`, which takes a format with an unknown audio
        // codec for a combined one.
        if video_only && format.acodec.as_deref() != Some("none") {
            continue;
        }
        let dimension = |value: Option<f64>| {
            if truthy(value) {
                value.expect("truthy")
            } else {
                f64::INFINITY
            }
        };
        let resolution = dimension(format.width).min(dimension(format.height));
        if !resolution.is_finite() || resolution <= 0.0 {
            continue;
        }
        let resolution_rank = capped_rank(resolution, resolution_limit);
        let video_rank = if codec_limit != 0.0 {
            capped_rank(codec_rank(Some(vcodec), VIDEO_CODEC_ORDER), codec_limit)
        } else {
            0.0
        };
        // Formats arrive worst to best, so take the last match on a tie.
        // The original chains the differences with `||`, where 0 and NaN
        // fall through to the next difference.
        let mut preference = resolution_rank - best_resolution;
        if preference == 0.0 || preference.is_nan() {
            preference = video_rank - best_video_codec;
        }
        if preference == 0.0 || preference.is_nan() {
            preference = audio_rank - best_combined_audio;
        }
        if preference >= 0.0 {
            video = Some(index);
            best_resolution = resolution_rank;
            best_video_codec = video_rank;
            best_combined_audio = audio_rank;
        }
    }
    (video, audio)
}

fn stream_bytes(
    format: Option<&DownloadFormat>,
    duration: Option<f64>,
    seconds: Option<f64>,
) -> Option<f64> {
    let format = format?;
    if matches!(format.file_size, Some(size) if size > 0.0) {
        let size = format.file_size.expect("checked");
        return Some(if truthy(duration) {
            size * (seconds.unwrap_or(f64::NAN) / duration.expect("truthy"))
        } else {
            size
        });
    }
    let bitrate = format.bitrate.or_else(|| {
        if format.vcodec.as_deref() == Some("none") {
            format.audio_bitrate
        } else {
            None
        }
    });
    if matches!(bitrate, Some(bitrate) if bitrate > 0.0) && truthy(seconds) {
        Some(bitrate.expect("checked") * seconds.expect("truthy") / 8.0)
    } else {
        None
    }
}

fn audio_bytes(
    audio: Option<&DownloadFormat>,
    audio_format: Option<&str>,
    duration: Option<f64>,
    seconds: Option<f64>,
) -> Option<f64> {
    let audio = audio?;
    // The original's /^(aac|mp4a)/ has no case-insensitive flag.
    let codec = match audio.acodec.as_deref() {
        Some(acodec) if acodec.starts_with("aac") || acodec.starts_with("mp4a") => Some("m4a"),
        other => other,
    };
    if audio_format.is_none_or(|format| format.is_empty()) || audio_format == codec {
        if audio.vcodec.as_deref() == Some("none") {
            return stream_bytes(Some(audio), duration, seconds);
        }
        // Extracting audio from a combined format must exclude the video bytes.
        return if matches!(audio.audio_bitrate, Some(bitrate) if bitrate > 0.0) && truthy(seconds) {
            Some(audio.audio_bitrate.expect("checked") * seconds.expect("truthy") / 8.0)
        } else {
            None
        };
    }
    if !truthy(seconds) {
        return None;
    }

    // Transcodes don't retain the source bitrate. Approximate yt-dlp's
    // default quality for stereo audio, and FLAC at about 60% of 16-bit PCM.
    let channels = if truthy(audio.audio_channels) {
        audio.audio_channels.expect("truthy")
    } else {
        2.0
    };
    let bitrate = if audio_format == Some("flac") {
        let sample_rate = if truthy(audio.audio_sample_rate) {
            audio.audio_sample_rate.expect("truthy")
        } else {
            48000.0
        };
        sample_rate * channels * 16.0 * 0.6
    } else {
        // An unknown format has no entry in the original's table, which
        // makes the estimate NaN rather than unknown.
        let base = match audio_format {
            Some("mp3") => 130000.0,
            Some("m4a") => 192000.0,
            Some("opus") => 96000.0,
            _ => f64::NAN,
        };
        base * channels / 2.0
    };
    Some(bitrate * seconds.expect("truthy") / 8.0)
}

fn can_predict(info: Option<&DownloadInfo>) -> bool {
    matches!(info, Some(info) if !info.formats.is_empty() && !info.is_live && info.live_status.as_deref() != Some("is_upcoming"))
}

// The audio format yt-dlp picks for each language, or null unless every
// language has one. Like the separate audio in select_video_streams, a
// video codec preference also ranks audio codecs.
fn language_audio(
    formats: &[DownloadFormat],
    languages: Option<&[String]>,
    video_codec: Option<&str>,
) -> Option<Vec<usize>> {
    let languages = languages.filter(|languages| !languages.is_empty())?;
    let mut picked_all = Vec::new();
    for language in languages {
        let mut picked = None;
        let mut best_rank = f64::NEG_INFINITY;
        for (index, format) in formats.iter().enumerate() {
            if format.vcodec.as_deref() != Some("none")
                || !has_audio(format)
                || format.language.as_deref() != Some(language.as_str())
            {
                continue;
            }
            let rank = if video_codec.is_some_and(|codec| !codec.is_empty()) {
                codec_rank(format.acodec.as_deref(), AUDIO_CODEC_ORDER)
            } else {
                0.0
            };
            if rank >= best_rank {
                picked = Some(index);
                best_rank = rank;
            }
        }
        picked_all.push(picked?);
    }
    Some(picked_all)
}

// Picked audio tracks join a video-only stream (`bv`), unless the video
// lacks one of them or a video-only stream. Otherwise yt-dlp falls back
// to `bv*+ba/b`.
fn download_streams(
    formats: &[DownloadFormat],
    options: &DownloadOptions,
    quality: &str,
) -> (Option<usize>, Vec<Option<usize>>) {
    let tracks = language_audio(
        formats,
        options.audio_languages.as_deref(),
        options.video_codec.as_deref(),
    );
    if let Some(tracks) = tracks {
        let (video, _) =
            select_video_streams(formats, quality, options.video_codec.as_deref(), true);
        if video.is_some() {
            return (video, tracks.into_iter().map(Some).collect());
        }
    }
    let (video, audio) =
        select_video_streams(formats, quality, options.video_codec.as_deref(), false);
    let audio = match video {
        Some(index) if formats[index].acodec.as_deref() != Some("none") => Vec::new(),
        _ => vec![audio],
    };
    (video, audio)
}

/// The video stream yt-dlp picks for a maximum resolution, or `None` when
/// the formats don't tell.
pub fn select_download_video<'a>(
    info: Option<&'a DownloadInfo>,
    options: &DownloadOptions,
    quality: &str,
) -> Option<&'a DownloadFormat> {
    if !can_predict(info) || options.mode != "video" {
        return None;
    }
    let info = info.expect("can predict");
    let (video, _) = download_streams(&info.formats, options, quality);
    video.map(|index| &info.formats[index])
}

/// A video stream described like YouTube's quality labels.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VideoFormatDescription {
    pub quality: String,
    pub codec: String,
}

/// Describes a video stream like YouTube's quality labels, e.g. 1080p60 HDR · VP9.
pub fn describe_video_format(format: &DownloadFormat) -> VideoFormatDescription {
    // YouTube names the quality by the 16:9 frame the video fits in, so
    // 3840x1600 is 2160p. A format note like "1080p" names it directly.
    let noted = format.format_note.as_deref().and_then(|note| {
        let digits: String = note.chars().take_while(|ch| ch.is_ascii_digit()).collect();
        if (3..=4).contains(&digits.len()) && note[digits.len()..].starts_with('p') {
            digits.parse::<f64>().ok()
        } else {
            None
        }
    });
    let lines = match noted.filter(|lines| *lines != 0.0) {
        Some(lines) => Some(lines),
        None => {
            if truthy(format.width) && truthy(format.height) {
                let width = format.width.expect("truthy");
                let height = format.height.expect("truthy");
                // JavaScript Math.round rounds halves toward positive infinity.
                let fitted = (width.max(height) * 9.0 / 16.0 + 0.5).floor();
                Some(width.min(height).max(fitted))
            } else {
                None
            }
        }
    };
    let quality = match lines.filter(|lines| *lines != 0.0 && !lines.is_nan()) {
        Some(lines) => {
            let fps = if matches!(format.fps, Some(fps) if fps > 30.0) {
                format!("{}", (format.fps.expect("checked") + 0.5).floor() as i64)
            } else {
                String::new()
            };
            let hdr = if matches!(&format.dynamic_range, Some(range) if !range.is_empty() && range != "SDR")
            {
                "HDR"
            } else {
                ""
            };
            [format!("{}p{fps}", lines as i64), hdr.to_string()]
                .into_iter()
                .filter(|part| !part.is_empty())
                .collect::<Vec<_>>()
                .join(" ")
        }
        None => String::new(),
    };
    let codec = match format.vcodec.as_deref() {
        Some(vcodec) => {
            let lower = vcodec.to_lowercase();
            let names: &[(&[&str], &str)] = &[
                (&["av1", "av01"], "AV1"),
                (&["vp9", "vp09"], "VP9"),
                (&["h265", "x265", "hv", "hvc", "hev", "hevc"], "H.265"),
                (&["h264", "x264", "avc"], "H.264"),
                (&["vp8", "vp08"], "VP8"),
            ];
            names
                .iter()
                .find(|(prefixes, _)| prefixes.iter().any(|prefix| lower.starts_with(prefix)))
                .map(|(_, name)| *name)
                .unwrap_or("")
        }
        None => "",
    };
    VideoFormatDescription {
        quality,
        codec: codec.to_string(),
    }
}

/// One of a video's audio tracks by language.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DownloadAudioTrack {
    pub language: String,
    /// "original", "dubbed", "descriptive", or "".
    pub kind: String,
}

/// A language tag as yt-dlp reports it for an audio track, e.g. `de`,
/// `en-US` or `en-US-desc`: `AUDIO_LANGUAGE_REGEX` from `ytDlpArguments.js`.
fn is_audio_language(language: &str) -> bool {
    let mut parts = language.split('-');
    let Some(first) = parts.next() else {
        return false;
    };
    if !(2..=3).contains(&first.len()) || !first.chars().all(|ch| ch.is_ascii_alphabetic()) {
        return false;
    }
    let rest: Vec<&str> = parts.collect();
    rest.len() <= 3
        && rest.iter().all(|part| {
            (1..=8).contains(&part.len()) && part.chars().all(|ch| ch.is_ascii_alphanumeric())
        })
}

/// Whether `word` appears in `text` between word boundaries, any case:
/// the original's `/\bword\b/i`.
fn contains_word(text: &str, word: &str) -> bool {
    let lower = text.to_lowercase();
    let bytes = lower.as_bytes();
    let is_word = |byte: u8| byte.is_ascii_alphanumeric() || byte == b'_';
    lower.match_indices(word).any(|(index, _)| {
        let before_ok = index == 0 || !is_word(bytes[index - 1]);
        let after = index + word.len();
        let after_ok = after >= bytes.len() || !is_word(bytes[after]);
        before_ok && after_ok
    })
}

/// A video's audio tracks by language, with the one yt-dlp picks by default
/// first. YouTube names each track in the format note, e.g.
/// `German (Germany) original (default), medium`.
pub fn list_download_audio_tracks(info: Option<&DownloadInfo>) -> Vec<DownloadAudioTrack> {
    if !can_predict(info) {
        return Vec::new();
    }
    let info = info.expect("can predict");
    // Formats arrive worst to best, so the last one of each language is
    // the one yt-dlp picks. Setting an existing language keeps its place,
    // as in a JavaScript Map.
    let mut formats: Vec<(String, usize)> = Vec::new();
    let mut default_format = None;
    for (index, format) in info.formats.iter().enumerate() {
        // Downloads only select tracks by the languages they accept.
        if format.vcodec.as_deref() != Some("none") || !has_audio(format) {
            continue;
        }
        let Some(language) = format
            .language
            .as_deref()
            .filter(|language| is_audio_language(language))
        else {
            continue;
        };
        match formats.iter_mut().find(|(name, _)| name == language) {
            Some(entry) => entry.1 = index,
            None => formats.push((language.to_string(), index)),
        }
        default_format = Some(index);
    }
    // Stable, like JavaScript's sort: the default track first, the rest in
    // first-seen order.
    formats.sort_by_key(|(_, index)| usize::from(Some(*index) != default_format));
    formats
        .into_iter()
        .map(|(language, index)| {
            let note = info.formats[index].format_note.as_deref().unwrap_or("");
            let kind = if contains_word(note, "original") {
                "original"
            } else if language.to_lowercase().ends_with("-desc")
                || contains_word(note, "descriptive")
            {
                "descriptive"
            } else if contains_word(note, "dubbed") {
                "dubbed"
            } else {
                ""
            };
            DownloadAudioTrack {
                language,
                kind: kind.to_string(),
            }
        })
        .collect()
}

/// `parseDownloadTimestamp` from `src/ytDlpArguments.js`.
fn parse_download_timestamp(value: Option<&str>) -> Option<f64> {
    let value = value?;
    // TIME_REGEX: /^(?:\d+:)?[0-5]?\d:[0-5]\d(?:\.\d+)?$/
    let segments: Vec<&str> = value.split(':').collect();
    if !(2..=3).contains(&segments.len()) {
        return None;
    }
    let (hours, minutes, seconds) = match segments.as_slice() {
        [minutes, seconds] => (None, *minutes, *seconds),
        [hours, minutes, seconds] => (Some(*hours), *minutes, *seconds),
        _ => return None,
    };
    if hours.is_some_and(|hours| hours.is_empty() || !hours.chars().all(|ch| ch.is_ascii_digit())) {
        return None;
    }
    let two_digit = |text: &str, first_max: char| {
        (1..=2).contains(&text.len())
            && text.chars().all(|ch| ch.is_ascii_digit())
            && text
                .chars()
                .next()
                .is_some_and(|ch| ch <= first_max || text.len() == 1)
    };
    // [0-5]?\d minutes, [0-5]\d seconds with an optional fraction.
    if !two_digit(minutes, '5') {
        return None;
    }
    let (whole_seconds, fraction) = match seconds.split_once('.') {
        Some((whole, fraction)) => (whole, Some(fraction)),
        None => (seconds, None),
    };
    if whole_seconds.len() != 2 || !two_digit(whole_seconds, '5') {
        return None;
    }
    if fraction.is_some_and(|fraction| {
        fraction.is_empty() || !fraction.chars().all(|ch| ch.is_ascii_digit())
    }) {
        return None;
    }
    Some(segments.iter().fold(0.0, |total, segment| {
        total * 60.0 + segment.parse::<f64>().unwrap_or(0.0)
    }))
}

/// `expectedDownloadDuration` from `src/ytDlpArguments.js`: the downloaded
/// media's duration in seconds, accounting for a `--download-sections`
/// time range.
fn expected_download_duration(
    options: &DownloadOptions,
    video_duration: Option<f64>,
) -> Option<f64> {
    let duration = video_duration.filter(|duration| duration.is_finite() && *duration > 0.0);
    if options.mode == "subtitles" {
        return duration;
    }
    let start = parse_download_timestamp(options.start_time.as_deref());
    let end = parse_download_timestamp(options.end_time.as_deref());
    if start.is_none() && end.is_none() {
        return duration;
    }
    let effective_start = start.unwrap_or(0.0);
    let effective_end = match (end, duration) {
        (None, duration) => duration,
        (Some(end), None) => Some(end),
        (Some(end), Some(duration)) => Some(end.min(duration)),
    };
    match effective_end {
        Some(end) if end > effective_start => Some(end - effective_start),
        _ => None,
    }
}

/// Estimate the final media size, never the temporary space needed for
/// processing. `choice` is the quality for video downloads and the audio
/// format for audio downloads.
pub fn estimate_download_size(
    info: Option<&DownloadInfo>,
    options: &DownloadOptions,
    choice: &str,
) -> Option<f64> {
    if !can_predict(info) || options.mode == "subtitles" {
        return None;
    }
    let info = info.expect("can predict");

    let seconds = expected_download_duration(options, info.duration);
    let has_range = options
        .start_time
        .as_deref()
        .is_some_and(|time| !time.is_empty())
        || options
            .end_time
            .as_deref()
            .is_some_and(|time| !time.is_empty());
    if has_range && (!truthy(info.duration) || !truthy(seconds)) {
        return None;
    }
    if options.mode == "audio" {
        let first_language: Option<Vec<String>> = options
            .audio_languages
            .as_ref()
            .map(|languages| languages.iter().take(1).cloned().collect());
        let picked = language_audio(&info.formats, first_language.as_deref(), None)
            .and_then(|tracks| tracks.first().copied());
        let audio = picked
            .map(|index| &info.formats[index])
            .or_else(|| {
                info.formats
                    .iter()
                    .rev()
                    .find(|format| format.vcodec.as_deref() == Some("none") && has_audio(format))
            })
            .or_else(|| info.formats.iter().rev().find(|format| has_audio(format)));
        return audio_bytes(audio, Some(choice), info.duration, seconds);
    }

    let (video, audio) = download_streams(&info.formats, options, choice);
    let video_size = stream_bytes(
        video.map(|index| &info.formats[index]),
        info.duration,
        seconds,
    )?;
    let mut total = video_size;
    for index in audio {
        total += stream_bytes(
            index.map(|index| &info.formats[index]),
            info.duration,
            seconds,
        )?;
    }
    Some(total)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn format(vcodec: &str, acodec: &str) -> DownloadFormat {
        DownloadFormat {
            vcodec: Some(vcodec.to_string()),
            acodec: Some(acodec.to_string()),
            ..Default::default()
        }
    }

    fn options(mode: &str) -> DownloadOptions {
        DownloadOptions {
            mode: mode.to_string(),
            ..Default::default()
        }
    }

    // Parity: "download estimates combine separate streams and respect the
    // resolution cap and time range" in yt-dlp-arguments.test.mjs. Bitrates
    // are tbr * 1000 and file sizes filesize ?? filesize_approx, as
    // mapPlaybackFormat reports them.
    #[test]
    fn estimates_combine_separate_streams_and_respect_cap_and_range() {
        let formats = vec![
            DownloadFormat {
                bitrate: Some(128_000.0),
                ..format("none", "opus")
            },
            DownloadFormat {
                width: Some(360.0),
                height: Some(640.0),
                file_size: Some(4_000_000.0),
                ..format("avc1.4d401e", "mp4a.40.2")
            },
            DownloadFormat {
                width: Some(720.0),
                height: Some(1280.0),
                file_size: Some(12_000_000.0),
                ..format("avc1.64001f", "none")
            },
            DownloadFormat {
                width: Some(720.0),
                height: Some(1280.0),
                file_size: Some(9_000_000.0),
                bitrate: Some(1_000_000.0),
                ..format("vp9", "none")
            },
        ];
        let info = DownloadInfo {
            formats,
            duration: Some(100.0),
            ..Default::default()
        };
        let video = options("video");
        assert_eq!(
            estimate_download_size(Some(&info), &video, "480"),
            Some(4_000_000.0)
        );
        assert_eq!(
            estimate_download_size(Some(&info), &video, "1080"),
            Some(10_600_000.0)
        );
        let ranged = DownloadOptions {
            video_codec: Some("h264".to_string()),
            start_time: Some("00:50".to_string()),
            ..options("video")
        };
        assert_eq!(
            estimate_download_size(Some(&info), &ranged, "720"),
            Some(6_800_000.0)
        );
        // With no H.265 stream, yt-dlp picks H.264 before VP9.
        let h265 = DownloadOptions {
            video_codec: Some("h265".to_string()),
            ..options("video")
        };
        assert_eq!(
            estimate_download_size(Some(&info), &h265, "720"),
            Some(13_600_000.0)
        );
        assert_eq!(
            estimate_download_size(Some(&info), &options("audio"), "opus"),
            Some(1_600_000.0)
        );
        let live = DownloadInfo {
            is_live: true,
            ..info.clone()
        };
        assert_eq!(estimate_download_size(Some(&live), &video, ""), None);
    }

    // Parity: "download audio tracks list each language once with the
    // default track first" in yt-dlp-arguments.test.mjs.
    #[test]
    fn audio_tracks_list_each_language_once_default_first() {
        let track = |language: &str, note: &str, size: f64| DownloadFormat {
            language: Some(language.to_string()),
            format_note: Some(note.to_string()),
            file_size: Some(size),
            ..format("none", "opus")
        };
        let info = DownloadInfo {
            formats: vec![
                track("de-DE", "German (Germany), low", 1_000_000.0),
                track(
                    "en-US-desc",
                    "English (United States) descriptive, medium",
                    3_000_000.0,
                ),
                track("de-DE", "German (Germany), medium", 2_000_000.0),
                track(
                    "en-US",
                    "English (United States) original (default), medium",
                    4_000_000.0,
                ),
                // Downloads can't select a language that isn't a language tag.
                track("English [CC]", "", 3_000_000.0),
                DownloadFormat {
                    width: Some(1280.0),
                    height: Some(720.0),
                    file_size: Some(10_000_000.0),
                    ..format("vp9", "none")
                },
                DownloadFormat {
                    width: Some(1920.0),
                    height: Some(1080.0),
                    file_size: Some(50_000_000.0),
                    ..format("avc1.640028", "mp4a.40.2")
                },
            ],
            ..Default::default()
        };
        assert_eq!(
            list_download_audio_tracks(Some(&info)),
            vec![
                DownloadAudioTrack {
                    language: "en-US".to_string(),
                    kind: "original".to_string()
                },
                DownloadAudioTrack {
                    language: "de-DE".to_string(),
                    kind: String::new()
                },
                DownloadAudioTrack {
                    language: "en-US-desc".to_string(),
                    kind: "descriptive".to_string()
                },
            ]
        );
        // yt-dlp keeps the audio of the combined format, so picked tracks
        // join the video-only one.
        assert_eq!(
            estimate_download_size(Some(&info), &options("video"), ""),
            Some(50_000_000.0)
        );
        let picked = DownloadOptions {
            audio_languages: Some(vec!["de-DE".to_string(), "en-US".to_string()]),
            ..options("video")
        };
        assert_eq!(
            select_download_video(Some(&info), &picked, "").and_then(|video| video.height),
            Some(720.0)
        );
        assert_eq!(
            estimate_download_size(Some(&info), &picked, ""),
            Some(16_000_000.0)
        );
        // A missing track falls back to yt-dlp's default selection.
        let missing = DownloadOptions {
            audio_languages: Some(vec!["fr".to_string()]),
            ..options("video")
        };
        assert_eq!(
            estimate_download_size(Some(&info), &missing, ""),
            Some(50_000_000.0)
        );
        // A codec preference ranks each language's audio codecs, like
        // yt-dlp's `-S codec:…`.
        let dubbed = DownloadInfo {
            formats: vec![
                DownloadFormat {
                    language: Some("de-DE".to_string()),
                    file_size: Some(1_000_000.0),
                    ..format("none", "opus")
                },
                DownloadFormat {
                    language: Some("de-DE".to_string()),
                    audio_channels: Some(6.0),
                    file_size: Some(2_000_000.0),
                    ..format("none", "mp4a.40.2")
                },
                DownloadFormat {
                    width: Some(1280.0),
                    height: Some(720.0),
                    file_size: Some(10_000_000.0),
                    ..format("avc1.640028", "none")
                },
            ],
            ..Default::default()
        };
        let german = DownloadOptions {
            audio_languages: Some(vec!["de-DE".to_string()]),
            ..options("video")
        };
        assert_eq!(
            estimate_download_size(Some(&dubbed), &german, ""),
            Some(12_000_000.0)
        );
        let german_h264 = DownloadOptions {
            video_codec: Some("h264".to_string()),
            ..german.clone()
        };
        assert_eq!(
            estimate_download_size(Some(&dubbed), &german_h264, ""),
            Some(11_000_000.0)
        );
        let german_audio = DownloadOptions {
            mode: "audio".to_string(),
            ..german
        };
        assert_eq!(
            estimate_download_size(Some(&info), &german_audio, ""),
            Some(2_000_000.0)
        );
    }

    // Parity: "download resolution choices name the stream yt-dlp picks
    // like YouTube does" in yt-dlp-arguments.test.mjs.
    #[test]
    fn resolution_choices_name_the_picked_stream_like_youtube() {
        let info = DownloadInfo {
            formats: vec![
                DownloadFormat {
                    width: Some(1920.0),
                    height: Some(800.0),
                    fps: Some(30.0),
                    ..format("avc1.640028", "none")
                },
                DownloadFormat {
                    width: Some(3840.0),
                    height: Some(1600.0),
                    fps: Some(59.94),
                    dynamic_range: Some("HDR10".to_string()),
                    ..format("vp09.02.51.10", "none")
                },
            ],
            ..Default::default()
        };
        let portrait = DownloadFormat {
            width: Some(1080.0),
            height: Some(1920.0),
            fps: Some(30.0),
            ..format("av01.0.08M.08", "none")
        };
        assert_eq!(
            describe_video_format(
                select_download_video(Some(&info), &options("video"), "1080").unwrap()
            ),
            VideoFormatDescription {
                quality: "1080p".to_string(),
                codec: "H.264".to_string()
            }
        );
        assert_eq!(
            describe_video_format(
                select_download_video(Some(&info), &options("video"), "").unwrap()
            ),
            VideoFormatDescription {
                quality: "2160p60 HDR".to_string(),
                codec: "VP9".to_string()
            }
        );
        assert_eq!(
            describe_video_format(&portrait),
            VideoFormatDescription {
                quality: "1080p".to_string(),
                codec: "AV1".to_string()
            }
        );
        assert_eq!(
            select_download_video(Some(&info), &options("audio"), "1080"),
            None
        );
    }

    // Parity: "a video codec preference also prioritizes audio codec over
    // frame rate and channel count" in yt-dlp-arguments.test.mjs.
    #[test]
    fn codec_preference_prioritizes_audio_codec() {
        let stream = |acodec: &str, fps: f64, size: f64| DownloadFormat {
            width: Some(1280.0),
            height: Some(720.0),
            fps: Some(fps),
            file_size: Some(size),
            ..format("avc1.64001f", acodec)
        };
        let combined = DownloadInfo {
            formats: vec![
                stream("opus", 30.0, 10_000_000.0),
                stream("mp4a.40.2", 60.0, 20_000_000.0),
            ],
            ..Default::default()
        };
        let h264 = DownloadOptions {
            video_codec: Some("h264".to_string()),
            ..options("video")
        };
        assert_eq!(
            estimate_download_size(Some(&combined), &options("video"), "720"),
            Some(20_000_000.0)
        );
        assert_eq!(
            estimate_download_size(Some(&combined), &h264, "720"),
            Some(10_000_000.0)
        );

        let separate = DownloadInfo {
            formats: vec![
                DownloadFormat {
                    audio_channels: Some(2.0),
                    file_size: Some(1_000_000.0),
                    ..format("none", "opus")
                },
                DownloadFormat {
                    audio_channels: Some(6.0),
                    file_size: Some(2_000_000.0),
                    ..format("none", "mp4a.40.2")
                },
                DownloadFormat {
                    file_size: Some(12_000_000.0),
                    ..stream("none", 30.0, 12_000_000.0)
                },
            ],
            ..Default::default()
        };
        assert_eq!(
            estimate_download_size(Some(&separate), &options("video"), "720"),
            Some(14_000_000.0)
        );
        assert_eq!(
            estimate_download_size(Some(&separate), &h264, "720"),
            Some(13_000_000.0)
        );
    }

    // Parity: "audio extraction from a combined format excludes the video
    // bitrate" in yt-dlp-arguments.test.mjs.
    #[test]
    fn audio_extraction_from_combined_format_excludes_video_bitrate() {
        let mut combined = DownloadFormat {
            bitrate: Some(2_000_000.0),
            audio_bitrate: Some(96_000.0),
            file_size: Some(25_000_000.0),
            ..format("vp9", "opus")
        };
        let info = DownloadInfo {
            formats: vec![combined.clone()],
            duration: Some(100.0),
            ..Default::default()
        };
        assert_eq!(
            estimate_download_size(Some(&info), &options("audio"), ""),
            Some(1_200_000.0)
        );
        combined.audio_bitrate = None;
        let info = DownloadInfo {
            formats: vec![combined],
            duration: Some(100.0),
            ..Default::default()
        };
        assert_eq!(
            estimate_download_size(Some(&info), &options("audio"), ""),
            None
        );
    }

    #[test]
    fn custom_arguments_hide_only_what_they_change() {
        let effects = |args: &[Option<&str>]| custom_argument_effects(args, false);
        // Arguments that keep the streams keep their sizes
        assert_eq!(
            effects(&[Some("--write-description --sub-langs \"en.*,-live_chat\"")]),
            CustomArgumentEffects::default()
        );
        assert_eq!(effects(&[None, Some("")]), CustomArgumentEffects::default());
        // Container only: sizes stay, the container label hides
        for args in [
            "--remux-video mkv",
            "--merge-output-format=mp4",
            "--embed-thumbnail",
            "--no-embed-thumbnail",
            "--remux mkv",
        ] {
            assert_eq!(
                effects(&[Some(args)]),
                CustomArgumentEffects {
                    streams: false,
                    container: true
                },
                "{args}"
            );
        }
        // Stream arguments, long, abbreviated, quoted and short
        for args in [
            "-f best",
            "-Sres:480",
            "--download-sections=*0-10",
            "-kx",
            "--form best",
            "--format-sort res:480",
            "--sponsorblock-remove all",
            "--no-download",
            "--extract-audio",
            "--preset-alias mp3",
            "-t mp3",
            "--S-force",
            "'--format' best",
            "--audio-quality 0",
            "--recode-video mp4",
        ] {
            assert!(effects(&[Some(args)]).streams, "{args}");
        }
        // Global and per-download arguments combine
        assert!(effects(&[Some("--write-description"), Some("-x")]).streams);
        // A value-taking short option swallows the rest: -r is not -x
        assert!(!effects(&[Some("-rx")]).streams);
        // A quoted value that looks like an option still counts, as
        // upstream: splitArguments cannot tell it from the option
        assert!(effects(&[Some("--sub-langs \"--format\"")]).streams);
        // iOS: container arguments also hide the estimates
        assert!(custom_argument_effects(&[Some("--remux-video mkv")], true).streams);
    }
}

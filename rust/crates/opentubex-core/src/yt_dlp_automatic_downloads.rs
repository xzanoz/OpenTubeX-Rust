//! Port of the pure decisions in `src/main/ytDlpAutomaticDownloads.js`:
//! authorizing an automatic download in the main process so a renderer
//! flag alone never waives the activation boundary or picks arguments.
//!
//! Caller boundary: Electron notifications and windows, settings reads,
//! the RSS fetch and its cache storage, yt-dlp execution for metadata,
//! proxy arguments, `automaticNumber` limits, and structured cloning of
//! template options stay with the caller. This module carries the ID
//! checks, built-in templates, notification validation, feed entry
//! extraction, title terms, and the authorization gates. There is no
//! JavaScript unit test for this file; tests follow the source.

/// How long a channel's discovered videos stay cached.
pub const DISCOVERY_CACHE_TTL_MS: u64 = 60_000;
/// RSS discovery fetch timeout.
pub const DISCOVERY_TIMEOUT_MS: u64 = 15_000;
/// yt-dlp metadata verification timeout.
pub const METADATA_TIMEOUT_MS: u64 = 30_000;
/// yt-dlp metadata output cap.
pub const METADATA_MAX_BUFFER: usize = 1024 * 1024;
/// E2E fixture file read instead of the feed.
pub const DISCOVERY_E2E_FIXTURE: &str = "automatic-download-discovery.xml";
/// Title include/exclude terms kept per rule.
pub const TITLE_TERM_LIMIT: usize = 20;
/// Each title term is truncated to this many UTF-16 code units.
pub const TITLE_TERM_LENGTH_LIMIT: usize = 100;
/// Notification title length cap (UTF-16 code units, as JS `.length`).
pub const NOTIFICATION_TITLE_MAX: usize = 200;
/// Notification body length cap.
pub const NOTIFICATION_BODY_MAX: usize = 500;

/// `CHANNEL_ID_REGEX`: `UC` plus 22 word or dash characters.
pub fn is_channel_id(value: &str) -> bool {
    value.len() == 24
        && value.starts_with("UC")
        && value[2..]
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
}

/// `isVideoId` from `sharedUtils`: 11 word or dash characters.
pub fn is_video_id(value: &str) -> bool {
    value.len() == 11
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
}

/// Options of a built-in automatic template. Fields the template does
/// not set stay `None`/`false`, as in the source `Map`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BuiltInTemplate {
    pub mode: &'static str,
    pub quality: Option<&'static str>,
    pub video_format: Option<&'static str>,
    pub audio_format: Option<&'static str>,
    pub subtitle_format: Option<&'static str>,
    pub embed_thumbnail: bool,
    pub embed_metadata: bool,
}

/// `BUILT_IN_AUTOMATIC_TEMPLATE_OPTIONS`, in source order.
pub const BUILT_IN_TEMPLATES: &[(&str, BuiltInTemplate)] = &[
    (
        "video:best",
        BuiltInTemplate {
            mode: "video",
            ..EMPTY
        },
    ),
    (
        "video:best:mp4",
        BuiltInTemplate {
            mode: "video",
            video_format: Some("mp4"),
            ..EMPTY
        },
    ),
    (
        "video:1080",
        BuiltInTemplate {
            mode: "video",
            quality: Some("1080"),
            ..EMPTY
        },
    ),
    (
        "video:1080:mp4",
        BuiltInTemplate {
            mode: "video",
            quality: Some("1080"),
            video_format: Some("mp4"),
            ..EMPTY
        },
    ),
    (
        "video:720",
        BuiltInTemplate {
            mode: "video",
            quality: Some("720"),
            ..EMPTY
        },
    ),
    (
        "video:720:mp4",
        BuiltInTemplate {
            mode: "video",
            quality: Some("720"),
            video_format: Some("mp4"),
            ..EMPTY
        },
    ),
    (
        "video:480",
        BuiltInTemplate {
            mode: "video",
            quality: Some("480"),
            ..EMPTY
        },
    ),
    (
        "video:480:mp4",
        BuiltInTemplate {
            mode: "video",
            quality: Some("480"),
            video_format: Some("mp4"),
            ..EMPTY
        },
    ),
    (
        "audio:best",
        BuiltInTemplate {
            mode: "audio",
            embed_thumbnail: true,
            embed_metadata: true,
            ..EMPTY
        },
    ),
    (
        "audio:mp3",
        BuiltInTemplate {
            mode: "audio",
            audio_format: Some("mp3"),
            embed_thumbnail: true,
            embed_metadata: true,
            ..EMPTY
        },
    ),
    (
        "subtitles:srt",
        BuiltInTemplate {
            mode: "subtitles",
            subtitle_format: Some("srt"),
            ..EMPTY
        },
    ),
    (
        "subtitles:vtt",
        BuiltInTemplate {
            mode: "subtitles",
            subtitle_format: Some("vtt"),
            ..EMPTY
        },
    ),
];

const EMPTY: BuiltInTemplate = BuiltInTemplate {
    mode: "",
    quality: None,
    video_format: None,
    audio_format: None,
    subtitle_format: None,
    embed_thumbnail: false,
    embed_metadata: false,
};

/// Looks up a built-in template by name.
pub fn built_in_template(name: &str) -> Option<BuiltInTemplate> {
    BUILT_IN_TEMPLATES
        .iter()
        .find(|(key, _)| *key == name)
        .map(|(_, options)| *options)
}

/// How a non-built-in template resolves in `getAutomaticTemplateOptions`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TemplateSource {
    BuiltIn,
    /// `template:<name>` matching a stored template with an options
    /// object; mode is forced to `video` under the options.
    CustomOptions,
    /// `template:<name>` matching a stored template with an args string.
    CustomArgs,
    /// Anything else authorizes nothing.
    Rejected,
}

/// Classifies a template name given what the stored templates hold:
/// whether the named one exists with an options object, or with an
/// args string. Options win over args, as in the source.
pub fn template_source(
    template: &str,
    custom_has_options: bool,
    custom_has_args: bool,
) -> TemplateSource {
    if built_in_template(template).is_some() {
        return TemplateSource::BuiltIn;
    }
    if !template.starts_with("template:") {
        return TemplateSource::Rejected;
    }
    if custom_has_options {
        TemplateSource::CustomOptions
    } else if custom_has_args {
        TemplateSource::CustomArgs
    } else {
        TemplateSource::Rejected
    }
}

/// The stored-template name a `template:<name>` value refers to.
pub fn custom_template_name(template: &str) -> Option<&str> {
    template.strip_prefix("template:")
}

/// `automaticTitleTerms`: comma-split, trimmed, truncated, empties
/// dropped, capped. Truncation counts UTF-16 code units like JS
/// `slice`, so it can split a surrogate pair in JS; here a character
/// that would straddle the limit is dropped whole.
pub fn automatic_title_terms(value: Option<&str>) -> Vec<String> {
    let Some(value) = value else {
        return Vec::new();
    };
    value
        .split(',')
        .map(|term| truncate_utf16(term.trim(), TITLE_TERM_LENGTH_LIMIT))
        .filter(|term| !term.is_empty())
        .take(TITLE_TERM_LIMIT)
        .collect()
}

fn truncate_utf16(text: &str, limit: usize) -> String {
    let mut units = 0;
    text.chars()
        .take_while(|ch| {
            units += ch.len_utf16();
            units <= limit
        })
        .collect()
}

/// Whether `showAutomaticDownloadNotification` shows anything: the
/// payload must be automatic and carry a non-empty, in-cap title and
/// body for the phase. Lengths are JS string lengths (UTF-16 units).
pub fn notification_is_showable(automatic: bool, title: Option<&str>, body: Option<&str>) -> bool {
    let in_cap = |text: Option<&str>, max: usize| {
        text.is_some_and(|text| {
            let length = text.encode_utf16().count();
            length > 0 && length <= max
        })
    };
    automatic && in_cap(title, NOTIFICATION_TITLE_MAX) && in_cap(body, NOTIFICATION_BODY_MAX)
}

/// What clicking a system notification does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotificationClick {
    /// `started`: open the downloads settings view.
    ShowDownloads,
    /// `completed` with a tab manager, a valid video ID, and an
    /// integer download ID: open the watch tab.
    OpenWatch,
    Nothing,
}

/// The click decision in `showSystemNotificationForDownload`.
pub fn notification_click(
    phase: &str,
    has_tab_manager: bool,
    video_id: &str,
    download_id_is_integer: bool,
) -> NotificationClick {
    match phase {
        "started" => NotificationClick::ShowDownloads,
        "completed" if has_tab_manager && is_video_id(video_id) && download_id_is_integer => {
            NotificationClick::OpenWatch
        }
        _ => NotificationClick::Nothing,
    }
}

/// One RSS `<entry>` reduced to the fields discovery reads. The caller
/// parses `published` with `Date.parse`; entries whose date does not
/// parse are dropped there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FeedEntry {
    pub channel_id: String,
    pub video_id: String,
    pub published: String,
}

/// Extracts entries from a YouTube RSS feed the way the source regexes
/// do: non-greedy `<entry>...</entry>` blocks, first match of each
/// tag inside, kept only for the requested channel with a valid video
/// ID. A missing tag drops the entry.
pub fn parse_discovery_feed(feed: &str, channel_id: &str) -> Vec<FeedEntry> {
    let mut entries = Vec::new();
    let mut rest = feed;
    while let Some(start) = rest.find("<entry") {
        let after_open = &rest[start..];
        // `<entry\b`: the next character must not be a word character.
        let boundary_ok = after_open[6..]
            .chars()
            .next()
            .is_none_or(|ch| !(ch.is_ascii_alphanumeric() || ch == '_'));
        let Some(end) = after_open.find("</entry>") else {
            break;
        };
        let block = &after_open[..end + "</entry>".len()];
        if boundary_ok {
            let entry_channel = tag_text(block, "yt:channelId");
            let video_id = tag_text(block, "yt:videoId");
            let published = tag_text(block, "published");
            if let (Some(entry_channel), Some(video_id), Some(published)) =
                (entry_channel, video_id, published)
            {
                if entry_channel == channel_id && is_video_id(video_id) {
                    entries.push(FeedEntry {
                        channel_id: entry_channel.to_string(),
                        video_id: video_id.to_string(),
                        published: published.to_string(),
                    });
                }
            }
        }
        rest = &after_open[end + "</entry>".len()..];
    }
    entries
}

fn tag_text<'a>(block: &'a str, tag: &str) -> Option<&'a str> {
    let open = format!("<{tag}>");
    let start = block.find(&open)? + open.len();
    let tail = &block[start..];
    let end = tail.find('<')?;
    Some(&tail[..end])
}

/// The yt-dlp arguments for verifying a candidate video directly,
/// before the caller's proxy argument and the watch URL.
pub const METADATA_ARGS: &[&str] = &[
    "--ignore-config",
    "--flat-playlist",
    "--dump-single-json",
    "--no-playlist",
    "--no-warnings",
    "--no-progress",
    "--socket-timeout",
    "15",
];

/// The watch URL the metadata check (and discovery) targets.
pub fn watch_url(video_id: &str) -> String {
    format!("https://www.youtube.com/watch?v={video_id}")
}

/// The RSS feed URL for a channel.
pub fn feed_url(channel_id: &str) -> String {
    format!("https://www.youtube.com/feeds/videos.xml?channel_id={channel_id}")
}

/// `getAutomaticVideoPublishedAt`'s verdict on parsed yt-dlp JSON:
/// the ID and channel must match and the timestamp be finite; the
/// result is milliseconds. `info_is_object` is false for null,
/// non-objects, and arrays.
pub fn verified_published_at_ms(
    info_is_object: bool,
    info_id: Option<&str>,
    info_channel_id: Option<&str>,
    timestamp_seconds: Option<f64>,
    video_id: &str,
    channel_id: &str,
) -> Option<f64> {
    if !info_is_object || info_id != Some(video_id) || info_channel_id != Some(channel_id) {
        return None;
    }
    timestamp_seconds
        .filter(|seconds| seconds.is_finite())
        .map(|seconds| seconds * 1000.0)
}

/// The rule's template: its non-empty string, else `video:best`.
pub fn rule_template(template: Option<&str>) -> &str {
    template
        .filter(|template| !template.is_empty())
        .unwrap_or("video:best")
}

/// Whether the rule allows the payload's media type: shorts and
/// livestreams are opt-in, videos are on unless switched off, and
/// anything else is refused.
pub fn media_type_allowed(
    media_type: Option<&str>,
    include_videos: Option<bool>,
    include_shorts: Option<bool>,
    include_livestreams: Option<bool>,
) -> bool {
    match media_type {
        Some("short") => include_shorts == Some(true),
        Some("livestream") => include_livestreams == Some(true),
        Some("video") => include_videos != Some(false),
        _ => false,
    }
}

/// The activation boundary: the video must have been published in the
/// same second the rule was enabled or later (both floored to
/// seconds). Missing values refuse.
pub fn published_after_enabled(published_at_ms: Option<f64>, enabled_at_ms: Option<f64>) -> bool {
    match (published_at_ms, enabled_at_ms) {
        (Some(published), Some(enabled)) => {
            (published / 1000.0).floor() >= (enabled / 1000.0).floor()
        }
        _ => false,
    }
}

/// The first authorization gate in `authorizeAutomaticDownload`: a
/// valid channel ID, a valid video ID, a rule object for the channel,
/// and the payload template matching the rule's template.
pub fn authorization_gate(
    channel_id: &str,
    video_id: &str,
    rule_is_object: bool,
    payload_template: Option<&str>,
    rule_template_value: Option<&str>,
) -> bool {
    is_channel_id(channel_id)
        && is_video_id(video_id)
        && rule_is_object
        && payload_template == Some(rule_template(rule_template_value))
}

/// Whether a cached discovery result is still fresh.
pub fn discovery_cache_fresh(expires_at_ms: f64, now_ms: f64) -> bool {
    expires_at_ms > now_ms
}

#[cfg(test)]
mod tests {
    use super::*;

    const CHANNEL: &str = "UC1234567890abcdefghijkl";

    #[test]
    fn id_checks() {
        assert!(is_channel_id(CHANNEL));
        assert!(!is_channel_id("UC123"));
        assert!(!is_channel_id("XX1234567890abcdefghijkl"));
        assert!(!is_channel_id("UC1234567890abcdefghijk!"));
        assert!(is_video_id("dQw4w9WgXcQ"));
        assert!(!is_video_id("dQw4w9WgXc"));
        assert!(!is_video_id("dQw4w9WgXc!"));
    }

    #[test]
    fn built_in_templates_and_sources() {
        assert_eq!(built_in_template("video:best").unwrap().mode, "video");
        assert_eq!(
            built_in_template("video:720:mp4").unwrap().quality,
            Some("720")
        );
        let audio = built_in_template("audio:mp3").unwrap();
        assert!(audio.embed_thumbnail && audio.embed_metadata);
        assert_eq!(
            built_in_template("subtitles:vtt").unwrap().subtitle_format,
            Some("vtt")
        );
        assert!(built_in_template("video:4k").is_none());
        assert_eq!(
            template_source("video:best", false, false),
            TemplateSource::BuiltIn
        );
        assert_eq!(
            template_source("template:mine", true, true),
            TemplateSource::CustomOptions
        );
        assert_eq!(
            template_source("template:mine", false, true),
            TemplateSource::CustomArgs
        );
        assert_eq!(
            template_source("template:mine", false, false),
            TemplateSource::Rejected
        );
        assert_eq!(
            template_source("mine", true, true),
            TemplateSource::Rejected
        );
        assert_eq!(custom_template_name("template:mine"), Some("mine"));
    }

    #[test]
    fn title_terms_trim_truncate_and_cap() {
        assert_eq!(automatic_title_terms(None), Vec::<String>::new());
        assert_eq!(
            automatic_title_terms(Some(" lofi , ,beats ")),
            ["lofi", "beats"]
        );
        let long = "x".repeat(150);
        assert_eq!(automatic_title_terms(Some(&long))[0].len(), 100);
        let many = (0..30).map(|n| n.to_string()).collect::<Vec<_>>().join(",");
        assert_eq!(automatic_title_terms(Some(&many)).len(), 20);
    }

    #[test]
    fn notification_validation_and_clicks() {
        assert!(notification_is_showable(true, Some("Done"), Some("Video")));
        assert!(!notification_is_showable(
            false,
            Some("Done"),
            Some("Video")
        ));
        assert!(!notification_is_showable(true, Some(""), Some("Video")));
        assert!(!notification_is_showable(
            true,
            Some(&"x".repeat(201)),
            Some("Video")
        ));
        assert!(!notification_is_showable(true, Some("Done"), None));
        assert_eq!(
            notification_click("started", false, "", false),
            NotificationClick::ShowDownloads
        );
        assert_eq!(
            notification_click("completed", true, "dQw4w9WgXcQ", true),
            NotificationClick::OpenWatch
        );
        assert_eq!(
            notification_click("completed", true, "bad", true),
            NotificationClick::Nothing
        );
        assert_eq!(
            notification_click("failed", true, "dQw4w9WgXcQ", true),
            NotificationClick::Nothing
        );
    }

    #[test]
    fn feed_entries_filter_to_the_channel() {
        let feed = format!(
            "<feed><entry><yt:videoId>dQw4w9WgXcQ</yt:videoId><yt:channelId>{CHANNEL}</yt:channelId><published>2026-12-22T00:00:00Z</published></entry>\
             <entry><yt:videoId>aaaaaaaaaaa</yt:videoId><yt:channelId>UCotherotherotherother12</yt:channelId><published>2026-12-22T00:00:00Z</published></entry>\
             <entry><yt:videoId>short</yt:videoId><yt:channelId>{CHANNEL}</yt:channelId><published>2026-12-22T00:00:00Z</published></entry></feed>"
        );
        let entries = parse_discovery_feed(&feed, CHANNEL);
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].video_id, "dQw4w9WgXcQ");
        assert_eq!(
            feed_url(CHANNEL),
            format!("https://www.youtube.com/feeds/videos.xml?channel_id={CHANNEL}")
        );
        assert_eq!(
            watch_url("dQw4w9WgXcQ"),
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ"
        );
    }

    #[test]
    fn authorization_gates() {
        assert_eq!(rule_template(None), "video:best");
        assert_eq!(rule_template(Some("")), "video:best");
        assert_eq!(rule_template(Some("audio:mp3")), "audio:mp3");
        assert!(media_type_allowed(Some("video"), None, None, None));
        assert!(!media_type_allowed(Some("video"), Some(false), None, None));
        assert!(!media_type_allowed(Some("short"), None, None, None));
        assert!(media_type_allowed(Some("short"), None, Some(true), None));
        assert!(media_type_allowed(
            Some("livestream"),
            None,
            None,
            Some(true)
        ));
        assert!(!media_type_allowed(
            Some("premiere"),
            None,
            Some(true),
            Some(true)
        ));
        assert!(published_after_enabled(Some(1_500.0), Some(1_999.0)));
        assert!(!published_after_enabled(Some(999.0), Some(1_000.0)));
        assert!(!published_after_enabled(None, Some(1_000.0)));
        assert!(authorization_gate(
            CHANNEL,
            "dQw4w9WgXcQ",
            true,
            Some("video:best"),
            None
        ));
        assert!(!authorization_gate(
            CHANNEL,
            "dQw4w9WgXcQ",
            true,
            Some("audio:mp3"),
            None
        ));
        assert!(!authorization_gate(
            CHANNEL,
            "dQw4w9WgXcQ",
            false,
            Some("video:best"),
            None
        ));
        assert_eq!(
            verified_published_at_ms(
                true,
                Some("dQw4w9WgXcQ"),
                Some(CHANNEL),
                Some(1_700_000_000.0),
                "dQw4w9WgXcQ",
                CHANNEL
            ),
            Some(1_700_000_000_000.0)
        );
        assert_eq!(
            verified_published_at_ms(
                true,
                Some("aaaaaaaaaaa"),
                Some(CHANNEL),
                Some(1.0),
                "dQw4w9WgXcQ",
                CHANNEL
            ),
            None
        );
        assert!(discovery_cache_fresh(2_000.0, 1_999.0));
        assert!(!discovery_cache_fresh(2_000.0, 2_000.0));
    }
}

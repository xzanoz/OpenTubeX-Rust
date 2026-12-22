//! Port of the pure decisions in `src/renderer/helpers/ytDlp.js`, the
//! Capacitor yt-dlp bridge the renderer talks to on mobile.
//!
//! Caller boundary: the native plugin, the store, notifications,
//! argument building (`ytDlpArguments`), metadata mapping
//! (`ytDlpMetadata`), search normalization, creator-avatar lookup, and
//! watched-download holds stay with the caller. This module carries
//! the configuration gates, download/search/playback request shaping,
//! iOS media registration choices, and recommendation mapping. There
//! is no JavaScript unit test for this file; tests follow the source.

/// The queue allows at most this many concurrent download parts.
pub const MAX_DOWNLOAD_PARTS: u32 = 10;
/// Search playlist-metadata deadline after the first response.
pub const SEARCH_METADATA_DEADLINE_MS: u64 = 10_000;
/// Placeholder video ID used to build automatic-rule arguments.
pub const AUTOMATIC_PLACEHOLDER_VIDEO_ID: &str = "___________";
/// External playback URLs longer than this are refused.
pub const MAX_EXTERNAL_URL_LENGTH: usize = 8192;
/// Error returned when downloads are disabled.
pub const DOWNLOADS_DISABLED_ERROR: &str = "downloads-disabled";
/// Error returned when authenticated search fails.
pub const SEARCH_ERROR: &str = "Unable to search with configured cookies";
/// Error thrown when playback authentication has no cookie file.
pub const AUTH_NOT_CONFIGURED_ERROR: &str = "yt-dlp playback authentication is not configured";

/// `isVideoId` from `sharedUtils`: 11 word or dash characters.
pub fn is_video_id(value: &str) -> bool {
    value.len() == 11
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
}

/// `configuration()` cookie decision: cookies go to the native side
/// only when downloads use them and auth mode is a cookie file.
pub fn configuration_cookies(
    uses_cookies_for_downloads: bool,
    auth_mode_is_file: bool,
    cookies_path: &str,
) -> (bool, &str) {
    (
        uses_cookies_for_downloads && auth_mode_is_file,
        if auth_mode_is_file { cookies_path } else { "" },
    )
}

/// Automatic-download conditions from the settings list.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AutomaticConditions {
    pub require_unmetered: bool,
    pub require_charging: bool,
}

pub fn automatic_conditions(conditions: Option<&[&str]>) -> AutomaticConditions {
    let conditions = conditions.unwrap_or_default();
    AutomaticConditions {
        require_unmetered: conditions.contains(&"unmetered"),
        require_charging: conditions.contains(&"charging"),
    }
}

/// A channel ID that may carry an automatic rule (`/^UC[\w-]{22}$/`).
pub fn is_automatic_channel_id(value: &str) -> bool {
    value.len() == 24
        && value.starts_with("UC")
        && value[2..]
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
}

/// Title terms in `configuration()`: comma-split, trimmed, empties
/// dropped (no caps here, unlike the main-process authorization).
pub fn configuration_title_terms(value: &str) -> Vec<String> {
    value
        .split(',')
        .map(|term| term.trim().to_string())
        .filter(|term| !term.is_empty())
        .collect()
}

/// `extract`'s cookie choice: the path only when authentication is
/// requested and a cookie file is configured; requesting auth without
/// one is an error.
pub fn extract_cookies(
    use_authentication: bool,
    auth_mode_is_file: bool,
    cookies_path: &str,
) -> Result<&str, &'static str> {
    let cookies = if use_authentication && auth_mode_is_file {
        cookies_path
    } else {
        ""
    };
    if use_authentication && cookies.is_empty() {
        Err(AUTH_NOT_CONFIGURED_ERROR)
    } else {
        Ok(cookies)
    }
}

/// Whether a download asks for notification permission first: manual
/// downloads, not on iOS, when the caller allows asking, and the
/// current permission is a prompt state.
pub fn should_request_notification_permission(
    automatic: bool,
    is_ios: bool,
    ask_notification_permission: bool,
    permission_display: &str,
) -> bool {
    !automatic
        && !is_ios
        && ask_notification_permission
        && matches!(permission_display, "prompt" | "prompt-with-rationale")
}

/// The download part limit: the playlist limit capped at
/// [`MAX_DOWNLOAD_PARTS`].
pub fn download_part_limit(playlist_part_limit: u32) -> u32 {
    playlist_part_limit.min(MAX_DOWNLOAD_PARTS)
}

/// One stored download, reduced to what resume rebuilding reads.
#[derive(Clone, Copy, Debug)]
pub struct StoredDownload<'a> {
    pub has_args: bool,
    pub has_retry_payload: bool,
    pub status: &'a str,
}

/// iOS `ytDlpListDownloads`: downloads from the previous implementation
/// (no args, a retry payload, not completed) get their arguments
/// rebuilt on resume.
pub fn needs_resume_arguments(download: StoredDownload<'_>) -> bool {
    !download.has_args && download.has_retry_payload && download.status != "completed"
}

/// A failed rebuild is only reported for queued or paused downloads.
pub fn resume_failure_reported(status: &str) -> bool {
    matches!(status, "queued" | "paused")
}

/// Search arguments for the native runtime: `--ignore-config` and the
/// `--` separator are dropped, since the native allowlist accepts the
/// fixed HTTPS target without them.
pub fn native_search_arguments(args: &[String]) -> Vec<String> {
    args.iter()
        .filter(|arg| arg.as_str() != "--ignore-config" && arg.as_str() != "--")
        .cloned()
        .collect()
}

/// The one-item playlist lookup derived from search arguments: same
/// arguments minus the target, playlist window pinned to the first
/// item, then the playlist URL. Returns `None` when the window flags
/// are absent (the source would write past the array).
pub fn playlist_lookup_arguments(args: &[String], playlist_id: &str) -> Option<Vec<String>> {
    let mut lookup: Vec<String> = args[..args.len().checked_sub(1)?].to_vec();
    for flag in ["--playlist-start", "--playlist-end"] {
        let index = lookup.iter().position(|arg| arg == flag)?;
        *lookup.get_mut(index + 1)? = "1".to_string();
    }
    lookup.push(format!(
        "https://www.youtube.com/playlist?list={playlist_id}"
    ));
    Some(lookup)
}

/// Remaining metadata time for a playlist lookup, at least 1 ms.
pub fn metadata_timeout_ms(deadline_ms: u64, now_ms: u64) -> u64 {
    deadline_ms.saturating_sub(now_ms).max(1)
}

/// `ytDlpGetSubtitle` gate: a YouTube subtitle URL, cookie-file auth,
/// and a configured cookie path.
pub fn subtitle_request_allowed(
    is_youtube_subtitle_url: bool,
    auth_mode_is_file: bool,
    cookies_path: &str,
) -> bool {
    is_youtube_subtitle_url && auth_mode_is_file && !cookies_path.is_empty()
}

/// What a playback-info request targets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlaybackTarget {
    YouTubeVideo,
    ExternalUrl,
    Rejected,
}

/// The `ytDlpGetPlaybackInfo` input gate. A video ID is YouTube;
/// anything else must parse (caller-side) as an http(s) URL without
/// credentials and within the length cap.
pub fn playback_target(
    input: &str,
    parsed_protocol: Option<&str>,
    has_username: bool,
    has_password: bool,
) -> PlaybackTarget {
    if is_video_id(input) {
        return PlaybackTarget::YouTubeVideo;
    }
    match parsed_protocol {
        Some("http:" | "https:")
            if !has_username && !has_password && input.len() <= MAX_EXTERNAL_URL_LENGTH =>
        {
            PlaybackTarget::ExternalUrl
        }
        _ => PlaybackTarget::Rejected,
    }
}

/// The base extraction arguments in `extractWithClients`, before
/// subtitle and client arguments and the target. `external_selector`
/// is `EXTERNAL_PLAYBACK_FORMAT_SELECTOR` from `ytDlpMetadata`; the
/// print templates likewise come from the caller.
pub fn playback_base_arguments(
    is_youtube_video: bool,
    external_selector: &str,
    youtube_template: &str,
    external_template: &str,
) -> Vec<String> {
    [
        "--no-playlist",
        "--no-progress",
        "--socket-timeout",
        "15",
        "--ignore-no-formats-error",
        "--format",
        if is_youtube_video {
            "sb0/sb1/sb2/sb3"
        } else {
            external_selector
        },
        "--print",
        if is_youtube_video {
            youtube_template
        } else {
            external_template
        },
    ]
    .iter()
    .map(ToString::to_string)
    .collect()
}

/// Whether an extraction result counts as rate-limited: YouTube only,
/// judged on stderr when present, else on the error message. The
/// caller supplies `isRateLimitedExtraction`'s verdict on that text.
pub fn rate_limit_applies(is_youtube_video: bool) -> bool {
    is_youtube_video
}

/// iOS format registration: external media keeps only HTTPS formats
/// with a URL (WebKit cannot fetch the rest through CORS); YouTube
/// formats all stay, but only HTTPS ones register.
pub fn ios_keeps_format(is_youtube_video: bool, protocol: &str, has_url: bool) -> bool {
    is_youtube_video || (protocol == "https" && has_url)
}

pub fn ios_registers_format(protocol: &str, has_url: bool) -> bool {
    protocol == "https" && has_url
}

/// Headers registered with iOS media: everything except `cookie`
/// (case-insensitive), which the native side ignores and the disk
/// cache must not store.
pub fn registered_headers<'a>(
    headers: impl IntoIterator<Item = (&'a str, &'a str)>,
) -> Vec<(&'a str, &'a str)> {
    headers
        .into_iter()
        .filter(|(name, _)| !name.eq_ignore_ascii_case("cookie"))
        .collect()
}

/// On iOS, external media loses its manifest and storyboard: the
/// native proxy only covers registered progressive formats.
pub fn ios_clears_manifest_and_storyboard(is_ios: bool, is_youtube_video: bool) -> bool {
    is_ios && !is_youtube_video
}

/// Whether reusable stream requests are returned: only for external
/// media off iOS whose streams did not come with cookies.
pub fn returns_stream_requests(is_youtube_video: bool, is_ios: bool, stream_cookies: bool) -> bool {
    !is_youtube_video && !is_ios && !stream_cookies
}

/// Creator lookup is skipped for YouTube, whose metadata links its
/// channels already.
pub fn needs_creator_lookup(is_youtube_video: bool) -> bool {
    !is_youtube_video
}

/// Formats handed back drop `mhtml` entries.
pub fn keeps_playback_format(protocol: &str) -> bool {
    protocol != "mhtml"
}

/// The HLS manifest fallback: the info's own manifest, else the first
/// `m3u8_native` format's manifest.
pub fn hls_manifest_url<'a>(
    info_manifest: Option<&'a str>,
    formats: &[(&str, Option<&'a str>)],
) -> Option<&'a str> {
    info_manifest.filter(|url| !url.is_empty()).or_else(|| {
        formats
            .iter()
            .find(|(protocol, _)| *protocol == "m3u8_native")
            .and_then(|(_, manifest)| *manifest)
    })
}

/// One recommendation entry as `ytDlpGetRecommendations` maps it.
#[derive(Clone, Debug, PartialEq)]
pub struct Recommendation {
    pub video_id: String,
    pub title: String,
    pub author: String,
    pub author_id: Option<String>,
    pub view_count: Option<f64>,
    /// Empty string when the entry has no duration, as in the source.
    pub length_seconds: Option<f64>,
    pub live_now: bool,
    pub is_upcoming: bool,
}

/// A raw flat-playlist entry.
#[derive(Clone, Copy, Debug, Default)]
pub struct RecommendationEntry<'a> {
    pub id: Option<&'a str>,
    pub title: Option<&'a str>,
    pub channel: Option<&'a str>,
    pub uploader: Option<&'a str>,
    pub channel_id: Option<&'a str>,
    pub view_count: Option<f64>,
    pub duration: Option<f64>,
    pub live_status: Option<&'a str>,
}

/// Maps recommendation entries, dropping non-video IDs and the current
/// video. Title falls back to the ID; author to uploader, then empty.
pub fn map_recommendations(
    entries: &[RecommendationEntry<'_>],
    current_video_id: &str,
) -> Vec<Recommendation> {
    entries
        .iter()
        .filter_map(|entry| {
            let id = entry
                .id
                .filter(|id| is_video_id(id) && *id != current_video_id)?;
            Some(Recommendation {
                video_id: id.to_string(),
                title: entry
                    .title
                    .filter(|title| !title.is_empty())
                    .unwrap_or(id)
                    .to_string(),
                author: entry
                    .channel
                    .filter(|channel| !channel.is_empty())
                    .or_else(|| entry.uploader.filter(|uploader| !uploader.is_empty()))
                    .unwrap_or_default()
                    .to_string(),
                author_id: entry.channel_id.map(ToString::to_string),
                view_count: entry.view_count,
                length_seconds: entry.duration,
                live_now: entry.live_status == Some("is_live"),
                is_upcoming: entry.live_status == Some("is_upcoming"),
            })
        })
        .collect()
}

/// Playback-cache entry cap in bytes from the MiB setting.
pub fn cache_max_entry_bytes(normalized_max_entry_mib: u64) -> u64 {
    normalized_max_entry_mib * 1024 * 1024
}

/// `initializeCapacitorYtDlp` runs only with the native plugin present
/// and not in a lite build.
pub fn should_initialize(has_native: bool, is_lite_build: bool) -> bool {
    has_native && !is_lite_build
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn configuration_decisions() {
        assert_eq!(
            configuration_cookies(true, true, "/c.txt"),
            (true, "/c.txt")
        );
        assert_eq!(configuration_cookies(true, false, "/c.txt"), (false, ""));
        assert_eq!(
            configuration_cookies(false, true, "/c.txt"),
            (false, "/c.txt")
        );
        assert_eq!(
            automatic_conditions(Some(&["unmetered"])),
            AutomaticConditions {
                require_unmetered: true,
                require_charging: false
            }
        );
        assert_eq!(automatic_conditions(None), AutomaticConditions::default());
        assert!(is_automatic_channel_id("UC1234567890abcdefghijkl"));
        assert!(!is_automatic_channel_id("UC123"));
        assert_eq!(
            configuration_title_terms(" lofi,, beats "),
            ["lofi", "beats"]
        );
    }

    #[test]
    fn download_gates() {
        assert_eq!(extract_cookies(true, true, "/c.txt"), Ok("/c.txt"));
        assert_eq!(extract_cookies(false, true, "/c.txt"), Ok(""));
        assert_eq!(
            extract_cookies(true, false, "/c.txt"),
            Err(AUTH_NOT_CONFIGURED_ERROR)
        );
        assert!(should_request_notification_permission(
            false, false, true, "prompt"
        ));
        assert!(!should_request_notification_permission(
            true, false, true, "prompt"
        ));
        assert!(!should_request_notification_permission(
            false, true, true, "prompt"
        ));
        assert!(!should_request_notification_permission(
            false, false, true, "granted"
        ));
        assert_eq!(download_part_limit(25), 10);
        assert_eq!(download_part_limit(3), 3);
        assert!(needs_resume_arguments(StoredDownload {
            has_args: false,
            has_retry_payload: true,
            status: "paused"
        }));
        assert!(!needs_resume_arguments(StoredDownload {
            has_args: false,
            has_retry_payload: true,
            status: "completed"
        }));
        assert!(resume_failure_reported("queued"));
        assert!(!resume_failure_reported("downloading"));
    }

    #[test]
    fn search_argument_shaping() {
        let args: Vec<String> = [
            "--ignore-config",
            "--playlist-start",
            "11",
            "--playlist-end",
            "20",
            "--",
            "https://www.youtube.com/results",
        ]
        .iter()
        .map(ToString::to_string)
        .collect();
        let native = native_search_arguments(&args);
        assert_eq!(native.len(), 5);
        let lookup = playlist_lookup_arguments(&native, "PL123").unwrap();
        assert_eq!(
            lookup,
            [
                "--playlist-start",
                "1",
                "--playlist-end",
                "1",
                "https://www.youtube.com/playlist?list=PL123"
            ]
        );
        assert_eq!(playlist_lookup_arguments(&["x".to_string()], "PL"), None);
        assert_eq!(metadata_timeout_ms(10_000, 4_000), 6_000);
        assert_eq!(metadata_timeout_ms(10_000, 12_000), 1);
        assert!(subtitle_request_allowed(true, true, "/c.txt"));
        assert!(!subtitle_request_allowed(true, true, ""));
    }

    #[test]
    fn playback_target_and_arguments() {
        assert_eq!(
            playback_target("dQw4w9WgXcQ", None, false, false),
            PlaybackTarget::YouTubeVideo
        );
        assert_eq!(
            playback_target("https://example.com/v", Some("https:"), false, false),
            PlaybackTarget::ExternalUrl
        );
        assert_eq!(
            playback_target("https://user@example.com/v", Some("https:"), true, false),
            PlaybackTarget::Rejected
        );
        assert_eq!(
            playback_target("ftp://example.com/v", Some("ftp:"), false, false),
            PlaybackTarget::Rejected
        );
        assert_eq!(
            playback_target("not a url", None, false, false),
            PlaybackTarget::Rejected
        );
        let youtube = playback_base_arguments(true, "best", "YT", "EXT");
        assert!(youtube.contains(&"sb0/sb1/sb2/sb3".to_string()));
        assert_eq!(youtube.last().map(String::as_str), Some("YT"));
        let external = playback_base_arguments(false, "best", "YT", "EXT");
        assert!(external.contains(&"best".to_string()));
        assert_eq!(external.last().map(String::as_str), Some("EXT"));
    }

    #[test]
    fn ios_and_stream_decisions() {
        assert!(ios_keeps_format(true, "http", true));
        assert!(!ios_keeps_format(false, "http", true));
        assert!(ios_keeps_format(false, "https", true));
        assert!(!ios_registers_format("https", false));
        assert_eq!(
            registered_headers([
                ("Cookie", "a=b"),
                ("Referer", "https://x"),
                ("cookie", "c=d")
            ]),
            [("Referer", "https://x")]
        );
        assert!(ios_clears_manifest_and_storyboard(true, false));
        assert!(!ios_clears_manifest_and_storyboard(true, true));
        assert!(returns_stream_requests(false, false, false));
        assert!(!returns_stream_requests(false, false, true));
        assert!(!returns_stream_requests(true, false, false));
        assert!(needs_creator_lookup(false));
        assert!(!keeps_playback_format("mhtml"));
        assert_eq!(
            hls_manifest_url(None, &[("https", Some("a")), ("m3u8_native", Some("b"))]),
            Some("b")
        );
        assert_eq!(hls_manifest_url(Some("own"), &[]), Some("own"));
    }

    #[test]
    fn recommendations_map_and_filter() {
        let entries = [
            RecommendationEntry {
                id: Some("dQw4w9WgXcQ"),
                title: Some("Song"),
                channel: Some("Chan"),
                live_status: Some("is_live"),
                ..Default::default()
            },
            RecommendationEntry {
                id: Some("aaaaaaaaaaa"),
                uploader: Some("Up"),
                ..Default::default()
            },
            RecommendationEntry {
                id: Some("current1234"),
                ..Default::default()
            },
            RecommendationEntry {
                id: Some("bad"),
                ..Default::default()
            },
        ];
        let mapped = map_recommendations(&entries, "current1234");
        assert_eq!(mapped.len(), 2);
        assert_eq!(mapped[0].title, "Song");
        assert!(mapped[0].live_now);
        assert_eq!(mapped[1].title, "aaaaaaaaaaa");
        assert_eq!(mapped[1].author, "Up");
        assert_eq!(cache_max_entry_bytes(50), 50 * 1024 * 1024);
        assert!(should_initialize(true, false));
        assert!(!should_initialize(true, true));
    }
}

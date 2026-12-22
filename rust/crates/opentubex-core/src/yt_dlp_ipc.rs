//! The pure request and registration rules of `ytDlpIpc.js`
//! (`src/main/ytDlpIpc.js`): serving completed downloads through
//! `downloadmedia://` with byte ranges, and which yt-dlp IPC
//! handlers register with which trust settings.
//!
//! Caller boundary: Electron IPC and dialogs, the filesystem, the
//! download handlers themselves, and building the `Response` stay
//! with the caller. There is no JavaScript unit test for this
//! file, so the tests below follow its rules. Preserved quirks: a
//! suffix range longer than the file serves the whole file, an
//! empty file answers before any range is read, and only a focused
//! window may call the handlers that change downloads.

/// Methods `downloadmedia://` answers; anything else is a 405
/// with `Allow: GET, HEAD`.
pub fn method_allowed(method: &str) -> bool {
    method == "GET" || method == "HEAD"
}

/// The download ID and video ID of a `downloadmedia://file/<id>/
/// <videoId>` path, or `None` for another host or a non-numeric
/// ID, which answers 400.
pub fn parse_download_media_path<'a>(host: &str, pathname: &'a str) -> Option<(u64, &'a str)> {
    if host != "file" {
        return None;
    }
    let mut parts = pathname.split('/');
    let _empty = parts.next()?;
    let raw_id = parts.next()?;
    if raw_id.is_empty() || !raw_id.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let video_id = parts.next().unwrap_or("");
    Some((raw_id.parse().ok()?, video_id))
}

/// The content type of a downloaded file by mode and extension:
/// audio downloads in video containers keep an audio type, unknown
/// extensions are octet streams.
pub fn downloaded_media_mime_type(mode: &str, extension: &str) -> &'static str {
    let extension = extension.strip_prefix('.').unwrap_or(extension);
    let extension = extension.to_ascii_lowercase();
    if mode == "audio" && extension == "webm" {
        return "audio/webm";
    }
    if mode == "audio" && extension == "mp4" {
        return "audio/mp4";
    }
    match extension.as_str() {
        "aac" => "audio/aac",
        "flac" => "audio/flac",
        "m4a" => "audio/mp4",
        "mp3" => "audio/mpeg",
        "ogg" | "opus" => "audio/ogg",
        "wav" => "audio/wav",
        "m4v" | "mp4" => "video/mp4",
        "mkv" => "video/x-matroska",
        "mov" => "video/quicktime",
        "webm" => "video/webm",
        _ => "application/octet-stream",
    }
}

/// How a `Range` header resolves against a file size.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RangeResolution {
    /// No usable range header: the whole file, status 200.
    Full,
    /// A satisfiable range: status 206 with `Content-Range`.
    Partial { start: u64, end: u64 },
    /// An unsatisfiable range: status 416 with
    /// `Content-Range: bytes */<size>`.
    Unsatisfiable,
}

/// Resolves `bytes=<start>-<end>` or a suffix `bytes=-<length>`
/// against `file_size`, clamping the end to the file. A header of
/// any other shape is ignored, as is one on an empty file, which
/// the caller answers before ranges.
pub fn resolve_range(range_header: Option<&str>, file_size: u64) -> RangeResolution {
    let Some(header) = range_header else {
        return RangeResolution::Full;
    };
    let Some(spec) = header.strip_prefix("bytes=") else {
        return RangeResolution::Full;
    };
    let Some((raw_start, raw_end)) = spec.split_once('-') else {
        return RangeResolution::Full;
    };
    let digits = |text: &str| text.bytes().all(|byte| byte.is_ascii_digit());
    if !digits(raw_start) || !digits(raw_end) || raw_end.contains('-') {
        return RangeResolution::Full;
    }
    if file_size == 0 {
        return RangeResolution::Full;
    }
    let (start, end) = if raw_start.is_empty() {
        let suffix_length: u64 = raw_end.parse().unwrap_or(0);
        (file_size.saturating_sub(suffix_length), file_size - 1)
    } else {
        let start: u64 = match raw_start.parse() {
            Ok(start) => start,
            Err(_) => return RangeResolution::Unsatisfiable,
        };
        let end = if raw_end.is_empty() {
            file_size - 1
        } else {
            match raw_end.parse::<u64>() {
                Ok(end) => end.min(file_size - 1),
                Err(_) => file_size - 1,
            }
        };
        (start, end)
    };
    if start > end || start >= file_size {
        RangeResolution::Unsatisfiable
    } else {
        RangeResolution::Partial { start, end }
    }
}

/// What an untrusted sender receives from a handler.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UntrustedResult {
    False,
    EmptyList,
    Null,
    Undefined,
}

/// One registered handler: its channel, what other senders
/// receive, and whether only a focused window may call it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HandlerRegistration {
    pub channel: &'static str,
    pub untrusted_result: UntrustedResult,
    pub require_focus: bool,
}

const fn handler(
    channel: &'static str,
    untrusted_result: UntrustedResult,
    require_focus: bool,
) -> HandlerRegistration {
    HandlerRegistration {
        channel,
        untrusted_result,
        require_focus,
    }
}

/// The handlers registered in the table, in order. The download
/// and cancel handlers register separately: cancel is a plain
/// trusted listener, and download checks the subscription
/// auto-refresh owner before authorizing an automatic download.
pub const HANDLERS: [HandlerRegistration; 22] = [
    handler("yt-dlp-control-download", UntrustedResult::False, true),
    handler("yt-dlp-queue-action", UntrustedResult::False, true),
    handler("yt-dlp-list-downloads", UntrustedResult::EmptyList, false),
    handler("yt-dlp-clear-downloads", UntrustedResult::False, true),
    handler("yt-dlp-get-download-log", UntrustedResult::Null, false),
    handler("yt-dlp-open-download", UntrustedResult::False, true),
    handler("yt-dlp-remove-download", UntrustedResult::False, true),
    handler("yt-dlp-get-info", UntrustedResult::Null, false),
    handler("yt-dlp-get-subtitle", UntrustedResult::Null, false),
    handler(
        "yt-dlp-cancel-history-repair",
        UntrustedResult::Undefined,
        false,
    ),
    handler("yt-dlp-get-history-metadata", UntrustedResult::Null, false),
    handler("yt-dlp-get-playback-info", UntrustedResult::Null, false),
    handler(
        "yt-dlp-register-stream-requests",
        UntrustedResult::False,
        false,
    ),
    handler("yt-dlp-get-recommendations", UntrustedResult::Null, false),
    handler("yt-dlp-search", UntrustedResult::Null, false),
    handler("yt-dlp-playback-cache-get", UntrustedResult::Null, false),
    handler("yt-dlp-playback-cache-set", UntrustedResult::False, false),
    handler(
        "yt-dlp-playback-cache-usable-until",
        UntrustedResult::Null,
        false,
    ),
    handler(
        "yt-dlp-playback-cache-delete",
        UntrustedResult::False,
        false,
    ),
    handler("yt-dlp-playback-cache-clear", UntrustedResult::False, false),
    handler("yt-dlp-check-binary-update", UntrustedResult::Null, false),
    handler("yt-dlp-download-binary", UntrustedResult::Null, false),
];

/// An automatic download is authorized only from the subscription
/// auto-refresh owner's window and tab.
pub fn automatic_download_authorized(
    owner_web_contents_id: Option<u64>,
    sender_id: u64,
    payload_refresh_owner_tab_id: Option<&str>,
    owner_tab_id: Option<&str>,
) -> bool {
    owner_web_contents_id == Some(sender_id)
        && payload_refresh_owner_tab_id.is_some()
        && payload_refresh_owner_tab_id == owner_tab_id
}

/// The file filters of the executable picker: Windows offers
/// executables first, everywhere offers all files. Picked paths
/// are saved in the main process; the renderer may only reset
/// them.
pub fn executable_filter_extensions(is_windows: bool) -> Vec<Vec<&'static str>> {
    if is_windows {
        vec![vec!["exe"], vec!["*"]]
    } else {
        vec![vec!["*"]]
    }
}

/// One settings file picker: its channel, the setting it saves,
/// which app path it starts in, and whether it picks a directory.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SettingsPicker {
    pub channel: &'static str,
    pub setting_id: &'static str,
    /// `home` or `downloads`, resolved by the caller.
    pub start_path: &'static str,
    pub directory: bool,
    /// The file filter extensions, when it picks a file.
    pub filter_extensions: &'static [&'static str],
}

/// The pickers beside the executable picker. The cookies file is a
/// write path, since yt-dlp saves the cookie jar back to it.
pub const SETTINGS_PICKERS: [SettingsPicker; 3] = [
    SettingsPicker {
        channel: "yt-dlp-choose-cookies",
        setting_id: "ytDlpPlaybackCookiesPath",
        start_path: "home",
        directory: false,
        filter_extensions: &["txt"],
    },
    SettingsPicker {
        channel: "yt-dlp-choose-browser-profile",
        setting_id: "ytDlpPlaybackCookiesBrowserProfile",
        start_path: "home",
        directory: true,
        filter_extensions: &[],
    },
    SettingsPicker {
        channel: "yt-dlp-choose-download-folder",
        setting_id: "ytDlpDownloadFolderPath",
        start_path: "downloads",
        directory: true,
        filter_extensions: &[],
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn download_media_paths_need_the_file_host_and_a_numeric_id() {
        assert_eq!(
            parse_download_media_path("file", "/42/videoId"),
            Some((42, "videoId"))
        );
        assert_eq!(parse_download_media_path("file", "/42"), Some((42, "")));
        assert_eq!(parse_download_media_path("other", "/42/videoId"), None);
        assert_eq!(parse_download_media_path("file", "/x/videoId"), None);
        assert!(method_allowed("GET"));
        assert!(method_allowed("HEAD"));
        assert!(!method_allowed("POST"));
    }

    #[test]
    fn mime_types_follow_mode_and_extension() {
        assert_eq!(downloaded_media_mime_type("audio", ".webm"), "audio/webm");
        assert_eq!(downloaded_media_mime_type("audio", ".mp4"), "audio/mp4");
        assert_eq!(downloaded_media_mime_type("video", ".mp4"), "video/mp4");
        assert_eq!(
            downloaded_media_mime_type("video", ".MKV"),
            "video/x-matroska"
        );
        assert_eq!(
            downloaded_media_mime_type("video", ".bin"),
            "application/octet-stream"
        );
    }

    #[test]
    fn ranges_clamp_and_suffixes_cover_the_tail() {
        assert_eq!(resolve_range(None, 100), RangeResolution::Full);
        assert_eq!(resolve_range(Some("items=0-9"), 100), RangeResolution::Full);
        assert_eq!(
            resolve_range(Some("bytes=10-19"), 100),
            RangeResolution::Partial { start: 10, end: 19 }
        );
        assert_eq!(
            resolve_range(Some("bytes=90-999"), 100),
            RangeResolution::Partial { start: 90, end: 99 }
        );
        assert_eq!(
            resolve_range(Some("bytes=-10"), 100),
            RangeResolution::Partial { start: 90, end: 99 }
        );
        assert_eq!(
            resolve_range(Some("bytes=-999"), 100),
            RangeResolution::Partial { start: 0, end: 99 }
        );
        assert_eq!(
            resolve_range(Some("bytes=100-"), 100),
            RangeResolution::Unsatisfiable
        );
        assert_eq!(
            resolve_range(Some("bytes=50-40"), 100),
            RangeResolution::Unsatisfiable
        );
        assert_eq!(resolve_range(Some("bytes=0-"), 0), RangeResolution::Full);
    }

    #[test]
    fn handler_table_trust_rules() {
        let focused: Vec<&str> = HANDLERS
            .iter()
            .filter(|entry| entry.require_focus)
            .map(|entry| entry.channel)
            .collect();
        assert_eq!(
            focused,
            [
                "yt-dlp-control-download",
                "yt-dlp-queue-action",
                "yt-dlp-clear-downloads",
                "yt-dlp-open-download",
                "yt-dlp-remove-download"
            ]
        );
        assert_eq!(HANDLERS.len(), 22);
        assert!(automatic_download_authorized(
            Some(7),
            7,
            Some("tab"),
            Some("tab")
        ));
        assert!(!automatic_download_authorized(
            Some(7),
            8,
            Some("tab"),
            Some("tab")
        ));
        assert!(!automatic_download_authorized(None, 7, None, None));
    }

    #[test]
    fn pickers_and_filters() {
        assert_eq!(executable_filter_extensions(true), [vec!["exe"], vec!["*"]]);
        assert_eq!(executable_filter_extensions(false), [vec!["*"]]);
        assert_eq!(SETTINGS_PICKERS[0].setting_id, "ytDlpPlaybackCookiesPath");
        assert!(SETTINGS_PICKERS[1].directory);
        assert_eq!(SETTINGS_PICKERS[2].start_path, "downloads");
    }
}

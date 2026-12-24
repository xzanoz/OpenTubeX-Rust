//! Port of `src/main/ytDlpDownloads.js`.
//!
//! Caller boundary: Electron IPC, spawning yt-dlp/FFmpeg, the
//! filesystem, settings, timers, and broadcasting stay with the
//! caller, which passes output lines and already-resolved paths
//! in. This module holds the pure rules: output-line parsing,
//! temporary-folder naming, path containment on resolved paths,
//! log caps, and download status sets.

pub const LIVE_PREFIX: &str = "__OPENTUBEX_LIVE__:";
pub const MAX_OUTPUT_LINE_LENGTH: usize = 300;
pub const MAX_LOG_LINE_LENGTH: usize = 2000;
pub const MAX_LOG_LINES: usize = 1000;
/// Logs stay in memory until the app quits, so only the latest
/// downloads keep theirs.
pub const MAX_LOGGED_DOWNLOADS: usize = 50;
pub const STOP_UNANSWERED_MS: u64 = 10_000;
/// How long quitting waits for a stopped live recording to finish.
pub const SHUTDOWN_RECORDING_STOP_MS: u64 = 60_000;
pub const DOWNLOAD_STOPPED_ERROR: &str = "DOWNLOAD_STOPPED_UNEXPECTEDLY";
pub const TEMPORARY_FOLDER_PREFIX: &str = "opentubex-download-";
/// Names the process whose download uses a temporary folder.
pub const TEMPORARY_FOLDER_OWNER_FILE: &str = ".opentubex-owner";
pub const TEMPORARY_FOLDER_LEGACY_MAX_AGE_MS: f64 = 24.0 * 60.0 * 60.0 * 1000.0;
pub const MAX_SAVED_FILELESS_DOWNLOAD_RECORDS: usize = 200;
pub const FILELESS_DOWNLOAD_STATUSES: [&str; 3] = ["failed", "cancelled", "skipped"];
/// Statuses that end a download for the ended listener.
pub const ENDED_DOWNLOAD_STATUSES: [&str; 4] = ["completed", "failed", "cancelled", "skipped"];

/// A parsed `[download] 42.5% at 1.2MiB/s ETA 00:07` line.
#[derive(Clone, Debug, PartialEq)]
pub struct DownloadProgress<'a> {
    pub percent: f64,
    pub speed: Option<&'a str>,
    pub eta: Option<&'a str>,
}

/// Parse a yt-dlp progress line. Speed and ETA are the first
/// whitespace-free tokens after `at` / `ETA` word boundaries, as
/// in the source regex; either may be absent.
pub fn parse_download_progress(line: &str) -> Option<DownloadProgress<'_>> {
    let rest = line.strip_prefix("[download]")?;
    let rest = rest.trim_start_matches(|c: char| c.is_whitespace());
    if rest.len() == line.len() - "[download]".len() {
        return None; // the regex requires whitespace after the tag
    }
    let digits: usize = rest
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '.')
        .map(char::len_utf8)
        .sum();
    let (number, after) = rest.split_at(digits);
    let percent: f64 = number.parse().ok()?;
    // The regex number is \d+(\.\d+)?; reject a bare or trailing dot.
    if number.starts_with('.') || number.ends_with('.') || number.matches('.').count() > 1 {
        return None;
    }
    let after = after.strip_prefix('%')?;
    Some(DownloadProgress {
        percent,
        speed: token_after_word(after, "at"),
        eta: token_after_word(after, "ETA"),
    })
}

fn token_after_word<'a>(text: &'a str, word: &str) -> Option<&'a str> {
    let bytes = text.as_bytes();
    let mut from = 0;
    while let Some(found) = text[from..].find(word) {
        let start = from + found;
        let end = start + word.len();
        let before_ok = start == 0 || !is_word_byte(bytes[start - 1]);
        if before_ok && end < bytes.len() && bytes[end].is_ascii_whitespace() {
            let token = text[end..].trim_start_matches(|c: char| c.is_whitespace());
            let len = token.find(char::is_whitespace).unwrap_or(token.len());
            if len > 0 {
                return Some(&token[..len]);
            }
        }
        from = start + 1;
    }
    None
}

fn is_word_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

/// FFmpeg converts or merges after these lines.
pub fn is_postprocessing_start(line: &str) -> bool {
    line.starts_with("[ExtractAudio] Destination ")
        || line.starts_with("[Merger] Merging formats into ")
}

/// The subtitle file yt-dlp writes, which its `after_move` output
/// does not include.
pub fn subtitle_destination(line: &str) -> Option<&str> {
    line.strip_prefix("[info] Writing video subtitles to: ")
        .filter(|path| !path.is_empty())
}

/// The FFmpeg `-progress` keys the download handling reads.
pub fn ffmpeg_progress_entry(line: &str) -> Option<(&str, &str)> {
    let (key, value) = line.split_once('=')?;
    if !matches!(key, "out_time_us" | "total_size" | "speed" | "progress") {
        return None;
    }
    let value = value.trim_start_matches(|c: char| c.is_whitespace());
    if value.is_empty() || value.contains(char::is_whitespace) {
        return None;
    }
    Some((key, value))
}

/// Any FFmpeg `-progress` line: a lowercase key, then `=`.
pub fn is_ffmpeg_progress_line(line: &str) -> bool {
    match line.split_once('=') {
        Some((key, _)) => {
            !key.is_empty()
                && key
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
        }
        None => false,
    }
}

/// yt-dlp starts each video's extraction with this line.
pub fn is_extraction_start(line: &str) -> bool {
    let Some(rest) = line.strip_prefix('[') else {
        return false;
    };
    match rest.find(']') {
        Some(close) => close > 0 && rest[close..].starts_with("] Extracting URL: "),
        None => false,
    }
}

pub fn is_postprocessor_name(name: &str) -> bool {
    (1..=40).contains(&name.len()) && name.bytes().all(|b| b.is_ascii_alphanumeric())
}

/// Whether a resolved path names a temporary folder the app made:
/// hidden-prefixed in the download folder, plain in the temp
/// folder. The caller resolves paths and rejects non-absolute or
/// non-normalized ones first, as the source does.
pub fn is_temporary_download_folder_name(
    parent: &str,
    name: &str,
    download_folder: &str,
    temp_folder: &str,
) -> bool {
    // The source checks a `basename`, which never holds a separator;
    // a name with one could point the reuse/removal at another folder.
    // An empty parent (a relative name, or an unset folder setting
    // the caller failed to resolve) must match nothing either: it
    // would equal an equally empty download/temp folder and aim the
    // reuse/removal at the working directory.
    if parent.is_empty() || name.contains(['/', '\\']) {
        return false;
    }
    (parent == download_folder && name.starts_with(&format!(".{TEMPORARY_FOLDER_PREFIX}")))
        || (parent == temp_folder && name.starts_with(TEMPORARY_FOLDER_PREFIX))
}

/// A legacy temporary folder (no owner file) is left over only
/// once unchanged for a day.
pub fn legacy_temporary_folder_in_use(now_ms: f64, modified_ms: f64) -> bool {
    now_ms - modified_ms < TEMPORARY_FOLDER_LEGACY_MAX_AGE_MS
}

/// Whether a resolved path lies strictly inside one of the
/// resolved folders. Paths use `/` separators; the caller resolves
/// them (and converts separators on Windows) first. Only paths
/// inside the download's folders are recorded as its files, so
/// custom arguments cannot fake yt-dlp output paths.
pub fn is_path_inside_folders(path: &str, folders: &[&str]) -> bool {
    folders.iter().any(|folder| {
        // An empty folder (an unset setting the caller failed to
        // resolve) must match nothing: as a prefix it would match
        // every absolute path and defeat the gate. The root folder
        // trims to empty too, so it is spelled out here.
        let folder = match folder.trim_end_matches('/') {
            "" if folder.starts_with('/') => "/",
            trimmed => trimmed,
        };
        if folder.is_empty() || !path.starts_with(folder) {
            return false;
        }
        let rest = &path[folder.len()..];
        let rest = if folder == "/" {
            rest
        } else {
            match rest.strip_prefix('/') {
                Some(rest) => rest,
                None => return false,
            }
        };
        // Strictly inside: at least one real segment, and no `..`
        // segment under either separator, so the folder itself
        // (`/dl/`, `/dl/.`) and escapes (`/dl/..\x`) stay out.
        let mut inside = false;
        for part in rest.split(['/', '\\']) {
            match part {
                "" | "." => {}
                ".." => return false,
                _ => inside = true,
            }
        }
        inside
    })
}

/// Append a cleaned line to a download log, dropping the oldest
/// lines past the cap. Cleaning itself is the caller's, but the
/// length cap is enforced here as in the source: yt-dlp output is
/// influenced by the remote site, and a count cap alone leaves
/// the in-memory log bounded only by the longest line it was fed.
pub fn append_download_log(log: &mut Vec<String>, mut cleaned_line: String) {
    if cleaned_line.chars().count() > MAX_LOG_LINE_LENGTH {
        let cut = cleaned_line
            .char_indices()
            .nth(MAX_LOG_LINE_LENGTH - 1)
            .map(|(index, _)| index)
            .unwrap_or(cleaned_line.len());
        cleaned_line.truncate(cut);
        cleaned_line.push('…');
    }
    log.push(cleaned_line);
    if log.len() > MAX_LOG_LINES {
        log.drain(..log.len() - MAX_LOG_LINES);
    }
}

/// Which logged downloads to evict when a new log starts: the
/// oldest ids while more than the cap remain. `ids_oldest_first`
/// includes the new download's id at the end.
pub fn log_evictions(ids_oldest_first: &[i64]) -> Vec<i64> {
    let excess = ids_oldest_first.len().saturating_sub(MAX_LOGGED_DOWNLOADS);
    ids_oldest_first[..excess].to_vec()
}

pub fn is_fileless_status(status: &str) -> bool {
    FILELESS_DOWNLOAD_STATUSES.contains(&status)
}

pub fn is_ended_status(status: &str) -> bool {
    ENDED_DOWNLOAD_STATUSES.contains(&status)
}

/// A record has activity fields to strip before saving.
pub fn has_activity(step: bool, output: bool, step_started_at: bool) -> bool {
    step || output || step_started_at
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn progress_lines_parse() {
        let parsed =
            parse_download_progress("[download]  42.5% of 10MiB at 1.2MiB/s ETA 00:07").unwrap();
        assert_eq!(parsed.percent, 42.5);
        assert_eq!(parsed.speed, Some("1.2MiB/s"));
        assert_eq!(parsed.eta, Some("00:07"));
        let bare = parse_download_progress("[download] 100%").unwrap();
        assert_eq!(bare.speed, None);
        assert_eq!(bare.eta, None);
        assert!(parse_download_progress("[download]42%").is_none());
        assert!(parse_download_progress("[info] 42%").is_none());
        assert!(parse_download_progress("[download] .5%").is_none());
    }

    #[test]
    fn marker_lines() {
        assert!(is_postprocessing_start(
            "[Merger] Merging formats into \"x.mp4\""
        ));
        assert!(is_postprocessing_start("[ExtractAudio] Destination x.mp3"));
        assert!(!is_postprocessing_start("[download] Destination x"));
        assert_eq!(
            subtitle_destination("[info] Writing video subtitles to: /tmp/a.vtt"),
            Some("/tmp/a.vtt")
        );
        assert_eq!(
            subtitle_destination("[info] Writing video subtitles to: "),
            None
        );
        assert_eq!(
            ffmpeg_progress_entry("speed= 1.5x"),
            Some(("speed", "1.5x"))
        );
        assert_eq!(ffmpeg_progress_entry("frame= 10"), None);
        assert!(is_ffmpeg_progress_line("out_time_us=123"));
        assert!(!is_ffmpeg_progress_line("Speed=1"));
        assert!(is_extraction_start(
            "[youtube] Extracting URL: https://example.com"
        ));
        assert!(!is_extraction_start("[] Extracting URL: x"));
        assert!(is_postprocessor_name("FFmpegMerger"));
        assert!(!is_postprocessor_name("FFmpeg-Merger"));
        assert!(!is_postprocessor_name(""));
    }

    #[test]
    fn temporary_folder_rules() {
        assert!(is_temporary_download_folder_name(
            "/dl",
            ".opentubex-download-1",
            "/dl",
            "/tmp"
        ));
        assert!(is_temporary_download_folder_name(
            "/tmp",
            "opentubex-download-1",
            "/dl",
            "/tmp"
        ));
        assert!(!is_temporary_download_folder_name(
            "/dl",
            "opentubex-download-1",
            "/dl",
            "/tmp"
        ));
        assert!(!is_temporary_download_folder_name(
            "/else",
            ".opentubex-download-1",
            "/dl",
            "/tmp"
        ));
        // A separator in the name could aim reuse/removal elsewhere.
        assert!(!is_temporary_download_folder_name(
            "/dl",
            ".opentubex-download-1/../../else",
            "/dl",
            "/tmp"
        ));
        assert!(!is_temporary_download_folder_name(
            "/tmp",
            "opentubex-download-1\\..\\else",
            "/dl",
            "/tmp"
        ));
        // An empty parent matches no empty folder setting.
        assert!(!is_temporary_download_folder_name(
            "",
            ".opentubex-download-1",
            "",
            "/tmp"
        ));
        assert!(!is_temporary_download_folder_name(
            "",
            "opentubex-download-1",
            "/dl",
            ""
        ));
        assert!(legacy_temporary_folder_in_use(1000.0, 999.0));
        assert!(!legacy_temporary_folder_in_use(
            TEMPORARY_FOLDER_LEGACY_MAX_AGE_MS,
            0.0
        ));
    }

    #[test]
    fn path_containment() {
        assert!(is_path_inside_folders("/dl/sub/file.mp4", &["/dl"]));
        assert!(!is_path_inside_folders("/dl", &["/dl"]));
        assert!(!is_path_inside_folders("/dl2/file.mp4", &["/dl"]));
        assert!(!is_path_inside_folders("/dl/../etc/passwd", &["/dl"]));
        assert!(is_path_inside_folders("/tmp/x", &["/dl", "/tmp/"]));
        // An empty folder matches nothing, not every absolute path.
        assert!(!is_path_inside_folders("/etc/passwd", &[""]));
        assert!(!is_path_inside_folders("/dl/file.mp4", &["", "/else"]));
        // The folder itself is not strictly inside itself.
        assert!(!is_path_inside_folders("/dl/", &["/dl"]));
        assert!(!is_path_inside_folders("/dl/.", &["/dl"]));
        assert!(!is_path_inside_folders("/", &["/"]));
        // The root folder still holds every absolute path under it.
        assert!(is_path_inside_folders("/etc/passwd", &["/"]));
        // Backslash escapes stay out even before separator conversion.
        assert!(!is_path_inside_folders("/dl/..\\etc\\passwd", &["/dl"]));
        assert!(is_path_inside_folders("/dl/./file.mp4", &["/dl"]));
    }

    #[test]
    fn logs_and_statuses() {
        let mut log: Vec<String> = (0..MAX_LOG_LINES).map(|i| i.to_string()).collect();
        append_download_log(&mut log, "new".into());
        assert_eq!(log.len(), MAX_LOG_LINES);
        assert_eq!(log[0], "1");
        assert_eq!(log[MAX_LOG_LINES - 1], "new");
        // A line past the length cap is cut to it, ellipsis
        // included, without splitting a multi-byte character.
        let mut log = Vec::new();
        append_download_log(&mut log, "é".repeat(MAX_LOG_LINE_LENGTH + 500));
        assert_eq!(log[0].chars().count(), MAX_LOG_LINE_LENGTH);
        assert!(log[0].ends_with('…'));
        append_download_log(&mut log, "x".repeat(MAX_LOG_LINE_LENGTH));
        assert_eq!(log[1].len(), MAX_LOG_LINE_LENGTH);
        let ids: Vec<i64> = (0..52).collect();
        assert_eq!(log_evictions(&ids), vec![0, 1]);
        assert!(log_evictions(&ids[..50]).is_empty());
        assert!(is_fileless_status("failed"));
        assert!(!is_fileless_status("completed"));
        assert!(is_ended_status("completed"));
        assert!(has_activity(false, true, false));
        assert!(!has_activity(false, false, false));
    }
}

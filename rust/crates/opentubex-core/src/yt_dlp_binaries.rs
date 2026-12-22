//! Pure rules from `src/main/ytDlpBinaries.js`: managed binary naming,
//! source resolution, version and browser parsing, and release URLs.
//!
//! Caller boundary: Electron paths, settings reads, process execution,
//! filesystem access, downloads, ZIP extraction, code signing, and
//! serial queues stay with the caller; this module only decides names,
//! parses text the caller fetched, and builds argument fragments.

pub const MANAGED_BINARY_UPDATE_CHECK_TIMEOUT_MS: u64 = 15_000;
pub const EXECUTABLE_PROBE_TIMEOUT_MS: u64 = 60_000;
pub const HELP_MAX_BUFFER_BYTES: usize = 2 * 1024 * 1024;
pub const MAX_EXTRACTED_BINARY_BYTES: usize = 1024 * 1024 * 1024;
pub const MANAGED_BINARIES_DIRECTORY: &str = "yt-dlp";
/// The Developer ID of Martin Riedl, who signs the macOS FFmpeg builds.
pub const MACOS_FFMPEG_CODE_REQUIREMENT: &str =
    "anchor apple generic and certificate leaf[subject.OU] = \"KU3N25YGLU\"";
pub const ELECTRON_RUN_AS_NODE: (&str, &str) = ("ELECTRON_RUN_AS_NODE", "1");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReleaseChannel {
    Stable,
    Nightly,
    Master,
}

pub fn release_repository(channel: ReleaseChannel) -> &'static str {
    match channel {
        ReleaseChannel::Stable => "yt-dlp/yt-dlp",
        ReleaseChannel::Nightly => "yt-dlp/yt-dlp-nightly-builds",
        ReleaseChannel::Master => "yt-dlp/yt-dlp-master-builds",
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinarySource {
    System,
    Managed,
}

/// An explicit override wins; otherwise only the exact setting value
/// `managed` selects the managed copy, everything else is system.
pub fn resolve_source(
    override_source: Option<BinarySource>,
    setting: Option<&str>,
) -> BinarySource {
    override_source.unwrap_or(if setting == Some("managed") {
        BinarySource::Managed
    } else {
        BinarySource::System
    })
}

/// Managed binaries gain `.exe` only on Windows.
pub fn managed_binary_file_name(binary_name: &str, windows: bool) -> String {
    if windows {
        format!("{binary_name}.exe")
    } else {
        binary_name.to_string()
    }
}

/// System executables use the custom path when set, else the bare name.
pub fn system_executable<'a>(custom_path: &'a str, binary_name: &'a str) -> &'a str {
    if custom_path.is_empty() {
        binary_name
    } else {
        custom_path
    }
}

/// FFprobe shares FFmpeg's source: a bare `ffmpeg` means a bare
/// `ffprobe`, otherwise it sits in the same directory. The caller
/// supplies the directory part (`None` for a bare name, as Node's
/// `dirname` yields `.` there).
pub fn ffprobe_sibling(ffmpeg_directory: Option<&str>, windows: bool) -> String {
    let name = managed_binary_file_name("ffprobe", windows);
    match ffmpeg_directory {
        None => "ffprobe".to_string(),
        Some(directory) => {
            let separator = if windows { '\\' } else { '/' };
            format!("{directory}{separator}{name}")
        }
    }
}

/// A bare name (no path separator) is looked up through PATH; on
/// Windows execFile without a shell also tries `.com` and `.exe`,
/// never PATHEXT.
pub fn is_bare_name(executable: &str) -> bool {
    !executable.contains('/') && !executable.contains('\\')
}

pub fn candidate_extensions(windows: bool) -> &'static [&'static str] {
    if windows {
        &["", ".com", ".exe"]
    } else {
        &[""]
    }
}

/// The version cache key: path, modification time, and size.
pub fn executable_file_key(path: &str, mtime_ms: f64, size: u64) -> String {
    format!("{path}:{mtime_ms}:{size}")
}

/// `--proxy` is appended only when a proxy URL exists.
pub fn proxy_arguments(proxy_url: Option<&str>) -> Vec<String> {
    match proxy_url {
        Some(url) => vec!["--proxy".to_string(), url.to_string()],
        None => Vec::new(),
    }
}

/// Parses the browser list out of yt-dlp `--help` output: the text
/// between the supported-browsers line and the KEYRING sentence,
/// split on commas, keeping only plain browser names, deduplicated
/// in first-seen order.
pub fn parse_supported_browsers(help_output: &str) -> Vec<String> {
    let lower = help_output.to_lowercase();
    let Some(start_marker) = lower.find("currently supported browsers are:") else {
        return Vec::new();
    };
    let rest = &help_output[start_marker + "currently supported browsers are:".len()..];
    let rest_lower = rest.to_lowercase();
    let Some(end) = rest_lower.find("optionally,") else {
        return Vec::new();
    };
    // The source requires whitespace before `Optionally,` and the
    // KEYRING wording after it.
    if !rest_lower[end..].contains("the keyring") {
        return Vec::new();
    }
    let mut browsers: Vec<String> = Vec::new();
    for part in rest[..end].split(',') {
        let name = part.split_whitespace().collect::<Vec<_>>().join(" ");
        let name = name.trim();
        if !name.is_empty()
            && name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
            && !browsers.iter().any(|seen| seen == name)
        {
            browsers.push(name.to_string());
        }
    }
    browsers
}

/// `ffmpeg version X` / `ffprobe version X` at the very start of the
/// output; a trailing `-https://...` website suffix is stripped.
pub fn parse_tool_version(tool: &str, stdout: &str) -> Option<String> {
    let prefix = format!("{tool} version ");
    let rest = stdout.strip_prefix(&prefix)?;
    let version = rest.split_whitespace().next()?;
    let version = match version.find("-http") {
        Some(index)
            if version[index..].starts_with("-http://")
                || version[index..].starts_with("-https://") =>
        {
            &version[..index]
        }
        _ => version,
    };
    Some(version.to_string())
}

/// Download progress: rounded percent capped at 100, or `None` when
/// the total size is unknown.
pub fn download_percent(received_bytes: u64, content_length: u64) -> Option<u64> {
    if content_length == 0 {
        return None;
    }
    let percent = (received_bytes as f64 / content_length as f64 * 100.0).round() as u64;
    Some(percent.min(100))
}

/// The tag is read from the `releases/latest` redirect target; only
/// word characters, dots, and dashes make a valid tag.
pub fn release_download_base(repository: &str, redirect_url: &str) -> Option<String> {
    let prefix = format!("https://github.com/{repository}/releases/tag/");
    let tag = redirect_url.strip_prefix(&prefix)?;
    if tag.is_empty()
        || !tag
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.' || c == '-')
    {
        return None;
    }
    Some(format!(
        "https://github.com/{repository}/releases/download/{tag}"
    ))
}

/// An update check needs at least one validator; without one there is
/// no trustworthy installed-release baseline.
pub fn update_check_worthwhile(etag: Option<&str>, last_modified: Option<&str>) -> bool {
    etag.is_some_and(|value| !value.is_empty())
        || last_modified.is_some_and(|value| !value.is_empty())
}

/// Temporary and backup names inside an atomic install transaction.
pub fn install_temp_name(path: &str, transaction_id: &str) -> String {
    format!("{path}.part-{transaction_id}")
}

pub fn install_backup_name(path: &str, transaction_id: &str) -> String {
    format!("{path}.backup-{transaction_id}")
}

pub fn validators_file_name(binary_path: &str) -> String {
    format!("{binary_path}.download.json")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn source_resolution_prefers_override_then_exact_managed() {
        assert_eq!(
            resolve_source(Some(BinarySource::System), Some("managed")),
            BinarySource::System
        );
        assert_eq!(resolve_source(None, Some("managed")), BinarySource::Managed);
        assert_eq!(resolve_source(None, Some("Managed")), BinarySource::System);
        assert_eq!(resolve_source(None, None), BinarySource::System);
    }

    #[test]
    fn naming_rules_follow_platform() {
        assert_eq!(managed_binary_file_name("yt-dlp", true), "yt-dlp.exe");
        assert_eq!(managed_binary_file_name("ffmpeg", false), "ffmpeg");
        assert_eq!(system_executable("", "ffmpeg"), "ffmpeg");
        assert_eq!(system_executable("/opt/ff", "ffmpeg"), "/opt/ff");
        assert_eq!(ffprobe_sibling(None, true), "ffprobe");
        assert_eq!(ffprobe_sibling(Some("/usr/bin"), false), "/usr/bin/ffprobe");
        assert_eq!(
            ffprobe_sibling(Some("C:\\tools"), true),
            "C:\\tools\\ffprobe.exe"
        );
    }

    #[test]
    fn bare_names_and_extensions() {
        assert!(is_bare_name("yt-dlp"));
        assert!(!is_bare_name("/usr/bin/yt-dlp"));
        assert!(!is_bare_name("tools\\yt-dlp.exe"));
        assert_eq!(candidate_extensions(true), ["", ".com", ".exe"]);
        assert_eq!(candidate_extensions(false), [""]);
        assert_eq!(
            executable_file_key("/bin/yt-dlp", 12.5, 99),
            "/bin/yt-dlp:12.5:99"
        );
    }

    #[test]
    fn proxy_argument_only_with_url() {
        assert_eq!(
            proxy_arguments(Some("socks5://h:1")),
            ["--proxy", "socks5://h:1"]
        );
        assert!(proxy_arguments(None).is_empty());
    }

    #[test]
    fn supported_browsers_parsed_and_deduplicated() {
        let help = "  --cookies-from-browser BROWSER\n    Currently supported browsers are: brave, chrome,\n    chromium, edge, firefox, brave. Optionally, the KEYRING\n    name may follow.";
        // The trailing period makes the last entry invalid, as in the source regex filter.
        assert_eq!(
            parse_supported_browsers(help),
            ["brave", "chrome", "chromium", "edge", "firefox"]
        );
        assert!(parse_supported_browsers("no list here").is_empty());
        assert!(
            parse_supported_browsers("Currently supported browsers are: brave, chrome").is_empty()
        );
    }

    #[test]
    fn tool_versions_strip_website_suffix() {
        assert_eq!(
            parse_tool_version("ffmpeg", "ffmpeg version 7.1-https://example.com build"),
            Some("7.1".to_string())
        );
        assert_eq!(
            parse_tool_version("ffprobe", "ffprobe version 6.0\nbuilt"),
            Some("6.0".to_string())
        );
        assert_eq!(parse_tool_version("ffmpeg", "other output"), None);
    }

    #[test]
    fn download_and_release_rules() {
        assert_eq!(download_percent(50, 200), Some(25));
        assert_eq!(download_percent(300, 200), Some(100));
        assert_eq!(download_percent(10, 0), None);
        assert_eq!(
            release_download_base(
                release_repository(ReleaseChannel::Nightly),
                "https://github.com/yt-dlp/yt-dlp-nightly-builds/releases/tag/2026.01.01"
            ),
            Some(
                "https://github.com/yt-dlp/yt-dlp-nightly-builds/releases/download/2026.01.01"
                    .to_string()
            )
        );
        assert_eq!(
            release_download_base("yt-dlp/yt-dlp", "https://example.com/tag/x"),
            None
        );
        assert!(update_check_worthwhile(Some("etag"), None));
        assert!(!update_check_worthwhile(None, Some("")));
        assert_eq!(
            install_temp_name("/bin/ffmpeg", "42-1"),
            "/bin/ffmpeg.part-42-1"
        );
        assert_eq!(
            install_backup_name("/bin/ffmpeg", "42-1"),
            "/bin/ffmpeg.backup-42-1"
        );
        assert_eq!(
            validators_file_name("/bin/ffmpeg"),
            "/bin/ffmpeg.download.json"
        );
    }
}

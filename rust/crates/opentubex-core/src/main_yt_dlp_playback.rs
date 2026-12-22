//! Pure rules from `src/main/ytDlpPlayback.js`.
//! Caller owns Electron IPC, settings, process execution, filesystem, and
//! network access; this module only builds arguments and classifies results.

pub const PLAYBACK_INFO_MAX_BUFFER: usize = 32 * 1024 * 1024;
pub const PLAYBACK_INFO_TIMEOUT_MS: u64 = 60_000;
pub const MAX_STREAM_REQUESTS: usize = 1000;
pub const AUTH_NOT_CONFIGURED: &str = "yt-dlp playback authentication is not configured";
pub const AUTH_INVALID: &str = "yt-dlp playback authentication is invalid";
pub const TOO_MUCH_METADATA: &str = "yt-dlp returned too much playback metadata";
pub const INVALID_JSON: &str = "yt-dlp returned invalid JSON";

fn is_browser_name(value: &str) -> bool {
    !value.is_empty()
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

/// Authentication arguments for an explicitly opted-in caller. `value` is
/// the cookie file path in `file` mode or the browser name in `browser`
/// mode; `profile` only applies to browser mode and is trimmed.
pub fn authentication_arguments(
    mode: &str,
    value: Option<&str>,
    profile: Option<&str>,
) -> Result<Vec<String>, &'static str> {
    let value = match value {
        Some(v) if !v.trim().is_empty() => v,
        _ => return Err(AUTH_NOT_CONFIGURED),
    };
    match mode {
        "file" => Ok(vec!["--cookies".into(), value.into()]),
        "browser" if is_browser_name(value) => {
            let profile = profile.unwrap_or("").trim();
            let target = if profile.is_empty() {
                value.to_string()
            } else {
                format!("{value}:{profile}")
            };
            Ok(vec!["--cookies-from-browser".into(), target])
        }
        _ => Err(AUTH_INVALID),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldKind {
    Missing,
    Null,
    String,
    Object,
    Array,
    Other,
}

pub fn is_optional_string(kind: FieldKind) -> bool {
    matches!(
        kind,
        FieldKind::Missing | FieldKind::Null | FieldKind::String
    )
}

/// Shape check for one re-registered stream request; caller supplies the
/// kinds of `url`, `manifest_url`, `protocol`, `http_headers`, `fragments`
/// and whether every fragment is an object.
pub fn stream_request_shape_valid(
    url: FieldKind,
    manifest_url: FieldKind,
    protocol: FieldKind,
    http_headers: FieldKind,
    fragments: FieldKind,
    fragments_all_objects: bool,
) -> bool {
    is_optional_string(url)
        && is_optional_string(manifest_url)
        && is_optional_string(protocol)
        && matches!(http_headers, FieldKind::Missing | FieldKind::Object)
        && match fragments {
            FieldKind::Missing => true,
            FieldKind::Array => fragments_all_objects,
            _ => false,
        }
}

pub fn stream_request_count_valid(count: usize) -> bool {
    count <= MAX_STREAM_REQUESTS
}

/// Error message for a failed yt-dlp run: known codes map to fixed text,
/// otherwise the last stderr line, falling back to the process message.
pub fn playback_error_message(code: Option<&str>, stderr: Option<&str>, message: &str) -> String {
    match code {
        Some("ENOENT") => "ENOENT".into(),
        Some("ERR_CHILD_PROCESS_STDIO_MAXBUFFER") => TOO_MUCH_METADATA.into(),
        _ => {
            let stderr = stderr.unwrap_or("").trim();
            match stderr.lines().last() {
                Some(line) if !line.is_empty() => line.into(),
                _ => message.into(),
            }
        }
    }
}

/// Whether stderr may indicate rate limiting worth a fallback extraction.
pub fn may_be_rate_limited(
    is_youtube_video: bool,
    killed: bool,
    aborted: bool,
    stderr: Option<&str>,
) -> bool {
    is_youtube_video && !killed && !aborted && stderr.is_some_and(|s| s.contains("HTTP Error 429"))
}

/// HLS manifest: explicit manifest first, then the first `m3u8_native`
/// format that carries one. Formats are `(protocol, manifest_url)` pairs.
pub fn hls_manifest_url<'a>(
    manifest_url: Option<&'a str>,
    formats: &[(&str, Option<&'a str>)],
) -> Option<&'a str> {
    manifest_url.filter(|u| !u.is_empty()).or_else(|| {
        formats
            .iter()
            .find(|(protocol, url)| *protocol == "m3u8_native" && url.is_some())
            .and_then(|(_, url)| *url)
    })
}

pub fn format_kept(protocol: &str) -> bool {
    protocol != "mhtml"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_authentication() {
        assert_eq!(
            authentication_arguments("file", Some("/tmp/cookies.txt"), None),
            Ok(vec![
                "--cookies".to_string(),
                "/tmp/cookies.txt".to_string()
            ])
        );
    }

    #[test]
    fn browser_authentication_with_and_without_profile() {
        assert_eq!(
            authentication_arguments("browser", Some("firefox"), Some("  work ")),
            Ok(vec![
                "--cookies-from-browser".to_string(),
                "firefox:work".to_string()
            ])
        );
        assert_eq!(
            authentication_arguments("browser", Some("chrome"), Some(" ")),
            Ok(vec![
                "--cookies-from-browser".to_string(),
                "chrome".to_string()
            ])
        );
    }

    #[test]
    fn authentication_errors() {
        assert_eq!(
            authentication_arguments("file", Some("  "), None),
            Err(AUTH_NOT_CONFIGURED)
        );
        assert_eq!(
            authentication_arguments("browser", None, None),
            Err(AUTH_NOT_CONFIGURED)
        );
        assert_eq!(
            authentication_arguments("browser", Some("bad name!"), None),
            Err(AUTH_INVALID)
        );
        assert_eq!(
            authentication_arguments("other", Some("x"), None),
            Err(AUTH_INVALID)
        );
    }

    #[test]
    fn stream_request_validation() {
        use FieldKind::*;
        assert!(stream_request_shape_valid(
            String, Missing, Null, Object, Array, true
        ));
        assert!(stream_request_shape_valid(
            Missing, Missing, Missing, Missing, Missing, false
        ));
        assert!(!stream_request_shape_valid(
            Other, Missing, Missing, Missing, Missing, false
        ));
        assert!(!stream_request_shape_valid(
            Missing, Missing, Missing, Null, Missing, false
        ));
        assert!(!stream_request_shape_valid(
            Missing, Missing, Missing, Missing, Array, false
        ));
        assert!(stream_request_count_valid(MAX_STREAM_REQUESTS));
        assert!(!stream_request_count_valid(MAX_STREAM_REQUESTS + 1));
    }

    #[test]
    fn error_messages() {
        assert_eq!(
            playback_error_message(Some("ENOENT"), Some("x"), "m"),
            "ENOENT"
        );
        assert_eq!(
            playback_error_message(Some("ERR_CHILD_PROCESS_STDIO_MAXBUFFER"), None, "m"),
            TOO_MUCH_METADATA
        );
        assert_eq!(
            playback_error_message(None, Some("first\nlast reason\n"), "m"),
            "last reason"
        );
        assert_eq!(
            playback_error_message(None, Some("  "), "fallback"),
            "fallback"
        );
        assert_eq!(playback_error_message(None, None, "fallback"), "fallback");
    }

    #[test]
    fn rate_limit_and_hls_rules() {
        assert!(may_be_rate_limited(
            true,
            false,
            false,
            Some("HTTP Error 429")
        ));
        assert!(!may_be_rate_limited(
            true,
            true,
            false,
            Some("HTTP Error 429")
        ));
        assert!(!may_be_rate_limited(
            false,
            false,
            false,
            Some("HTTP Error 429")
        ));
        let formats = [
            ("https", Some("a")),
            ("m3u8_native", None),
            ("m3u8_native", Some("b")),
        ];
        assert_eq!(hls_manifest_url(Some("top"), &formats), Some("top"));
        assert_eq!(hls_manifest_url(None, &formats), Some("b"));
        assert_eq!(hls_manifest_url(Some(""), &[]), None);
        assert!(format_kept("https"));
        assert!(!format_kept("mhtml"));
    }
}

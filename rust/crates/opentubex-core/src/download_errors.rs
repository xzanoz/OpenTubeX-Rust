//! Port of `src/renderer/helpers/downloadErrors.js`.
//!
//! Caller boundary: translation stays with the caller, which passes a
//! `translate` closure. So does finding a rejected custom yt-dlp
//! option: `splitArguments` and `isDeniedCustomArgument` live in
//! `src/ytDlpArguments.js`, so the caller passes the first denied
//! option from the global then custom arguments, if any, to
//! [`download_start_failed_message`].

/// Whether Android refused to load yt-dlp's native libraries, which no
/// yt-dlp update can fix. GrapheneOS can block the native libraries
/// that youtubedl-android unpacks into app data; the original matches
/// `couldn't map "[^"]*/youtubedl-android/[^"]*" segment \d+: Permission denied`.
pub fn is_blocked_native_code_error(error: &str) -> bool {
    let mut rest = error;
    while let Some(start) = rest.find("couldn't map \"") {
        let path_and_after = &rest[start + "couldn't map \"".len()..];
        let Some(quote) = path_and_after.find('"') else {
            return false;
        };
        let (path, after) = path_and_after.split_at(quote);
        if path.contains("/youtubedl-android/") {
            if let Some(segment) = after[1..].strip_prefix(" segment ") {
                let digits = segment.bytes().take_while(u8::is_ascii_digit).count();
                if digits > 0 && segment[digits..].starts_with(": Permission denied") {
                    return true;
                }
            }
        }
        rest = &path_and_after[quote + 1..];
    }
    false
}

/// Whether updating or switching yt-dlp could help with a failed
/// download. It can't when Android blocked its native code or the
/// process was killed.
pub fn suggests_yt_dlp_update(error: &str) -> bool {
    error != "DOWNLOAD_STOPPED_UNEXPECTEDLY" && !is_blocked_native_code_error(error)
}

/// Translate application errors while preserving yt-dlp's diagnostic
/// output, which passes through unchanged.
pub fn download_error_message(error: &str, translate: impl Fn(&str) -> String) -> String {
    match error {
        "DOWNLOAD_EXPORT_FAILED" => translate("Downloads.Export Failed"),
        "IOS_DOWNLOAD_FAILED" => translate("Downloads.Download Failed"),
        "DOWNLOAD_STOPPED_UNEXPECTEDLY" => translate("Downloads.Download Stopped Unexpectedly"),
        "INVALID_MEDIA_URL" => translate("Video.Invalid Media URL"),
        _ if is_blocked_native_code_error(error) => translate("Downloads.Native Code Blocked"),
        _ => error.to_owned(),
    }
}

/// The toast for a download that could not start. Names the rejected
/// option when the custom arguments contain one: `result_error` is the
/// result's `error` field and `denied_option` the first denied option
/// the caller found in the global then custom arguments. The
/// `translate` closure receives the option as its value when there is
/// one to name.
pub fn download_start_failed_message(
    result_error: Option<&str>,
    denied_option: Option<&str>,
    translate: impl Fn(&str, Option<&str>) -> String,
) -> String {
    if result_error == Some("unsupported-custom-argument") {
        if let Some(option) = denied_option {
            // Non-breaking hyphens keep a line break out of the
            // option's leading dashes.
            let option = option.replace('-', "\u{2011}");
            return translate("Downloads.Unsupported yt-dlp Option", Some(&option));
        }
    }
    translate("Downloads.Download Failed", None)
}

/// Why the lookup before a download found no formats, or `None` when it
/// found some or there are none yet (an upcoming premiere). An empty
/// string shows the banner without a reason, when yt-dlp gave none.
/// `error` wins over `no_formats_reason`: a bot check, for example, is
/// no error to yt-dlp, which then only finds no formats.
pub fn download_lookup_error(
    has_formats: bool,
    live_status: Option<&str>,
    error: Option<&str>,
    no_formats_reason: Option<&str>,
    translate: impl Fn(&str) -> String,
) -> Option<String> {
    if has_formats || live_status == Some("is_upcoming") {
        return None;
    }
    let error = error
        .filter(|error| !error.is_empty())
        .or(no_formats_reason);
    let Some(error) = error.filter(|error| !error.is_empty()) else {
        return Some(String::new());
    };
    if error == "ENOENT" {
        return Some(translate("Downloads.yt-dlp Not Found"));
    }
    // Android and iOS pass on all of yt-dlp's output, which ends with
    // the error. Only its reason fits above the options, without the
    // extractor, the ID, the exception and advice for the command line.
    let message = download_error_message(error.trim(), translate);
    let last_line = message.lines().last().unwrap_or("");
    Some(clean_lookup_reason(last_line))
}

/// Strips `ERROR: [extractor] id:` and cuts the trailing
/// `(caused by ...)`, report-this-issue and cookie advice.
fn clean_lookup_reason(line: &str) -> String {
    let mut rest = line.strip_prefix("ERROR: ").unwrap_or(line);
    if let Some(after_bracket) = rest
        .strip_prefix('[')
        .and_then(|inner| inner.split_once("] "))
        .map(|(_, after)| after)
    {
        rest = after_bracket;
        // An optional `id:` token: non-space characters ending in a colon
        if let Some((token, after)) = rest.split_once(' ') {
            if token.ends_with(':') && token.len() > 1 {
                rest = after;
            }
        }
    }
    for cut in [
        " (caused by ",
        "; please report this issue on ",
        " Use --cookies",
    ] {
        if let Some(index) = rest.find(cut) {
            rest = &rest[..index];
        }
    }
    rest.to_owned()
}

/// Why yt-dlp found no formats, from its stderr warnings (port of
/// `getNoFormatsReason` in `src/ytDlpMetadata.js`, whose parser is not
/// in core yet). The last extractor warning before the closing
/// "No video formats found!" or "Only images are available" line, the
/// DRM line itself, or `None`.
pub fn no_formats_reason(stderr: &str) -> Option<String> {
    let lines: Vec<&str> = stderr.lines().map(str::trim).collect();
    let end = lines.iter().position(|line| {
        *line == "WARNING: No video formats found!"
            || *line == "WARNING: This video is DRM protected"
            || line.starts_with("WARNING: Only images are available for download.")
    })?;
    if lines[end].ends_with("DRM protected") {
        return Some(lines[end]["WARNING: ".len()..].to_owned());
    }
    lines[..end]
        .iter()
        .rev()
        .find(|line| {
            line.strip_prefix("WARNING: [")
                .is_some_and(|rest| rest.contains("] "))
        })
        .map(|line| line["WARNING: ".len()..].to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    const BLOCKED: &str = "couldn't map \"/data/user/0/app/files/youtubedl-android/libpython.so\" segment 2: Permission denied";

    #[test]
    fn a_stopped_download_names_itself() {
        // Mirrors tests/unit/download-progress.test.mjs, which asserts
        // this message for a stopped download's error.
        assert_eq!(
            download_error_message("DOWNLOAD_STOPPED_UNEXPECTEDLY", |key| key.to_owned()),
            "Downloads.Download Stopped Unexpectedly"
        );
        assert!(!suggests_yt_dlp_update("DOWNLOAD_STOPPED_UNEXPECTEDLY"));
    }

    // The remaining branches have no JavaScript unit test; they mirror
    // the source directly.
    #[test]
    fn known_errors_translate_and_diagnostics_pass_through() {
        let key = |key: &str| key.to_owned();
        assert_eq!(
            download_error_message("DOWNLOAD_EXPORT_FAILED", key),
            "Downloads.Export Failed"
        );
        assert_eq!(
            download_error_message("IOS_DOWNLOAD_FAILED", key),
            "Downloads.Download Failed"
        );
        assert_eq!(
            download_error_message("INVALID_MEDIA_URL", key),
            "Video.Invalid Media URL"
        );
        assert_eq!(
            download_error_message("ERROR: Video unavailable", key),
            "ERROR: Video unavailable"
        );
        assert!(suggests_yt_dlp_update("ERROR: Video unavailable"));
    }

    #[test]
    fn blocked_native_code_is_recognized_anywhere_in_the_error() {
        assert!(is_blocked_native_code_error(BLOCKED));
        assert!(is_blocked_native_code_error(&format!(
            "dlopen failed: {BLOCKED} (see log)"
        )));
        assert_eq!(
            download_error_message(BLOCKED, |key| key.to_owned()),
            "Downloads.Native Code Blocked"
        );
        assert!(!suggests_yt_dlp_update(BLOCKED));
        // Near misses the original regex also rejects
        assert!(!is_blocked_native_code_error(
            "couldn't map \"/data/youtubedl-android/lib.so\" segment x: Permission denied"
        ));
        assert!(!is_blocked_native_code_error(
            "couldn't map \"/data/other/lib.so\" segment 2: Permission denied"
        ));
        assert!(!is_blocked_native_code_error(
            "couldn't map \"/data/youtubedl-android/lib.so\": Permission denied"
        ));
    }

    #[test]
    fn a_rejected_option_is_named_with_non_breaking_hyphens() {
        let message = download_start_failed_message(
            Some("unsupported-custom-argument"),
            Some("--exec"),
            |key, option| format!("{key}: {}", option.unwrap_or_default()),
        );
        assert_eq!(
            message,
            "Downloads.Unsupported yt-dlp Option: \u{2011}\u{2011}exec"
        );
        // Without a rejected option, or for any other failure, the
        // plain failure toast shows
        for (error, option) in [
            (Some("unsupported-custom-argument"), None),
            (Some("something-else"), Some("--exec")),
            (None, Some("--exec")),
        ] {
            assert_eq!(
                download_start_failed_message(error, option, |key, _| key.to_owned()),
                "Downloads.Download Failed"
            );
        }
    }

    #[test]
    fn lookup_error_tells_why_sizes_are_missing() {
        let key = |key: &str| key.to_owned();
        // Formats found, or none yet for a premiere: no banner
        assert_eq!(
            download_lookup_error(true, None, Some("x"), None, key),
            None
        );
        assert_eq!(
            download_lookup_error(false, Some("is_upcoming"), None, None, key),
            None
        );
        // No reason from yt-dlp: banner with an empty description
        assert_eq!(
            download_lookup_error(false, None, None, None, key),
            Some(String::new())
        );
        assert_eq!(
            download_lookup_error(false, None, Some(""), Some(""), key),
            Some(String::new())
        );
        // yt-dlp itself missing
        assert_eq!(
            download_lookup_error(false, None, Some("ENOENT"), None, key),
            Some("Downloads.yt-dlp Not Found".to_owned())
        );
        // Only the last line's reason, without extractor, ID or advice
        assert_eq!(
            download_lookup_error(
                false,
                None,
                Some("WARNING: Retrying\nERROR: [generic] video-1: Unable to download webpage: HTTP Error 429: Too Many Requests (caused by <HTTPError 429: Too Many Requests>)\n"),
                None,
                key
            ),
            Some("Unable to download webpage: HTTP Error 429: Too Many Requests".to_owned())
        );
        // A bot check is no error to yt-dlp; the warning reason shows
        assert_eq!(
            download_lookup_error(
                false,
                None,
                None,
                Some("[youtube] Sign in to confirm you\u{2019}re not a bot. Use --cookies-from-browser or --cookies for the authentication."),
                key
            ),
            Some("Sign in to confirm you\u{2019}re not a bot.".to_owned())
        );
        // The error wins over the no-formats reason
        assert_eq!(
            download_lookup_error(false, None, Some("ERROR: [youtube] abc: Private video; please report this issue on https://example.invalid"), Some("[youtube] other"), key),
            Some("Private video".to_owned())
        );
    }

    #[test]
    fn no_formats_reason_reads_the_warnings() {
        // Mirrors tests/unit/yt-dlp-storyboard.test.mjs
        assert_eq!(
            no_formats_reason("WARNING: [Instagram] There is no video in this post\nWARNING: No video formats found!"),
            Some("[Instagram] There is no video in this post".to_owned())
        );
        assert_eq!(
            no_formats_reason("WARNING: This video is DRM protected"),
            Some("This video is DRM protected".to_owned())
        );
        assert_eq!(no_formats_reason("WARNING: No video formats found!"), None);
        // YouTube's bot check can leave the storyboards
        assert_eq!(
            no_formats_reason("WARNING: [youtube] Sign in to confirm you\u{2019}re not a bot.\nWARNING: Only images are available for download. use --list-formats to see them"),
            Some("[youtube] Sign in to confirm you\u{2019}re not a bot.".to_owned())
        );
        assert_eq!(no_formats_reason(""), None);
        assert_eq!(no_formats_reason("WARNING: [youtube] something else"), None);
    }
}

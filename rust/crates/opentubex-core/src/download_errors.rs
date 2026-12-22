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
}

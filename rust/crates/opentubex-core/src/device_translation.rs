//! Port of `src/renderer/helpers/translation/deviceTranslation.js`.
//!
//! Caller boundary: the worker, native downloads, model storage, the store,
//! timers, and localized names stay with the caller; this module keeps the
//! timeouts and the decisions made from plain counts, modes, and versions.

/// Android's native downloads give up after this long without data.
pub const NATIVE_TIMEOUT_MS: u64 = 30_000;
/// Loaded models take more than 100 MB, which the worker frees when it stops.
pub const IDLE_TIMEOUT_MS: u64 = 60_000;
/// The keep-loaded message a fresh worker receives uses this request id.
pub const KEEP_LOADED_REQUEST_ID: u64 = 0;
pub const ENGINE_DOWNLOAD_KEY: &str = "engine";
pub const DOWNLOAD_MODES: [&str; 3] = ["always", "manual", "ask"];
pub const BROWSER_NOT_ALLOWED_MESSAGE_KEY: &str =
    "Text Translation.Browser Not Allowed To Download";

pub fn is_idle(
    active_translations: usize,
    pending_requests: usize,
    running_downloads: usize,
) -> bool {
    active_translations == 0 && pending_requests == 0 && running_downloads == 0
}

/// `scheduleIdleStop` arms the timer only with nothing pending, no timer
/// already armed, and no kept models holding the worker open.
pub fn should_schedule_idle_stop(
    pending_requests: usize,
    timer_armed: bool,
    kept_models: usize,
) -> bool {
    pending_requests == 0 && !timer_armed && kept_models == 0
}

/// When the idle timer fires it rechecks before stopping the worker.
pub fn should_stop_when_idle_timer_fires(pending_requests: usize, kept_models: usize) -> bool {
    pending_requests == 0 && kept_models == 0
}

/// Request ids count up from the keep-loaded id.
pub fn next_request_id(current: u64) -> u64 {
    current + 1
}

/// Mozilla's server refuses Chromium-based browsers with HTTP 406; only that
/// exact error message is replaced with the localized explanation.
pub fn download_error_message_key(error_message: &str) -> Option<&'static str> {
    if error_message == "HTTP 406" {
        Some(BROWSER_NOT_ALLOWED_MESSAGE_KEY)
    } else {
        None
    }
}

/// `getLanguageName` falls back to the language code itself.
pub fn language_name_or_code<'a>(display_name: Option<&'a str>, language: &'a str) -> &'a str {
    display_name.unwrap_or(language)
}

/// `hasMajorVersion`: `Number.parseInt(version, 10) === major`, so a leading
/// integer prefix counts and a missing version never matches.
pub fn has_major_version(version: Option<&str>, major: i64) -> bool {
    version.is_some_and(|version| parse_int_prefix(version) == Some(major))
}

fn parse_int_prefix(text: &str) -> Option<i64> {
    let text = text.trim_start();
    let (sign, digits) = match text.strip_prefix('-') {
        Some(rest) => (-1i64, rest),
        None => (1i64, text.strip_prefix('+').unwrap_or(text)),
    };
    let digit_count = digits.chars().take_while(|c| c.is_ascii_digit()).count();
    if digit_count == 0 {
        return None;
    }
    digits[..digit_count]
        .parse::<i64>()
        .ok()
        .map(|value| sign * value)
}

pub fn is_download_mode(mode: &str) -> bool {
    DOWNLOAD_MODES.contains(&mode)
}

/// Stored models update unless every download asks first.
pub fn updates_models(download_mode: &str) -> bool {
    download_mode != "ask"
}

/// `getModelSize` sums the model's file sizes.
pub fn model_size(file_sizes: &[u64]) -> u64 {
    file_sizes.iter().sum()
}

/// A pinned model that finished downloading stays loaded when it was not
/// already kept.
pub fn should_keep_downloaded_model_loaded(
    key: &str,
    pinned_models: &[&str],
    kept_models: &[&str],
) -> bool {
    pinned_models.contains(&key) && !kept_models.contains(&key)
}

/// The cache file Android downloads each model file to before the worker
/// checks it.
pub fn native_download_temp_path(download_id: &str, file_type: &str) -> String {
    format!("translation-download-{download_id}-{file_type}.zst")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn idle_rules() {
        assert!(is_idle(0, 0, 0));
        assert!(!is_idle(1, 0, 0));
        assert!(!is_idle(0, 1, 0));
        assert!(!is_idle(0, 0, 1));
        assert!(should_schedule_idle_stop(0, false, 0));
        assert!(!should_schedule_idle_stop(1, false, 0));
        assert!(!should_schedule_idle_stop(0, true, 0));
        assert!(!should_schedule_idle_stop(0, false, 2));
        assert!(should_stop_when_idle_timer_fires(0, 0));
        assert!(!should_stop_when_idle_timer_fires(0, 1));
        assert_eq!(next_request_id(KEEP_LOADED_REQUEST_ID), 1);
    }

    #[test]
    fn error_and_language_fallbacks() {
        assert_eq!(
            download_error_message_key("HTTP 406"),
            Some(BROWSER_NOT_ALLOWED_MESSAGE_KEY)
        );
        assert_eq!(download_error_message_key("HTTP 404"), None);
        assert_eq!(download_error_message_key("http 406"), None);
        assert_eq!(language_name_or_code(Some("German"), "de"), "German");
        assert_eq!(language_name_or_code(None, "de"), "de");
    }

    #[test]
    fn major_version_parsing() {
        assert!(has_major_version(Some("3.1.0"), 3));
        assert!(has_major_version(Some(" 3"), 3));
        assert!(has_major_version(Some("+3beta"), 3));
        assert!(!has_major_version(Some("4.0"), 3));
        assert!(!has_major_version(Some(""), 3));
        assert!(!has_major_version(None, 3));
        assert!(has_major_version(Some("-1"), -1));
    }

    #[test]
    fn download_modes_and_sizes() {
        assert!(is_download_mode("always"));
        assert!(is_download_mode("manual"));
        assert!(is_download_mode("ask"));
        assert!(!is_download_mode("never"));
        assert!(updates_models("always"));
        assert!(updates_models("manual"));
        assert!(!updates_models("ask"));
        assert_eq!(model_size(&[10, 32, 0]), 42);
        assert_eq!(model_size(&[]), 0);
    }

    #[test]
    fn kept_models_and_temp_paths() {
        assert!(should_keep_downloaded_model_loaded(
            "en-de",
            &["en-de"],
            &[]
        ));
        assert!(!should_keep_downloaded_model_loaded(
            "en-de",
            &["en-de"],
            &["en-de"]
        ));
        assert!(!should_keep_downloaded_model_loaded("en-de", &[], &[]));
        assert_eq!(
            native_download_temp_path("abc", "model"),
            "translation-download-abc-model.zst"
        );
    }
}

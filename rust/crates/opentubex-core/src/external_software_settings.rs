//! Port of `src/renderer/components/Settings/Advanced/ExternalSoftwareSettings.vue`.
//!
//! Caller boundary: the store, binary probing and downloads, translations,
//! and session creation stay with the caller; this module keeps the option
//! values and the effective-source and browser-list decisions.

pub const YT_DLP_NAME: &str = "yt-dlp";
pub const FFMPEG_TOOL_NAME: &str = "FFmpeg / FFprobe";
pub const SOURCE_VALUES: [&str; 2] = ["system", "managed"];
pub const CHANNEL_NAMES: [&str; 3] = ["Stable", "Nightly", "Master"];
pub const CHANNEL_VALUES: [&str; 3] = ["stable", "nightly", "master"];
pub const UPDATE_MODE_VALUES: [&str; 3] = ["automatic", "ask", "manual"];
pub const COOKIE_USE_LABEL_KEYS: [&str; 3] = [
    "Settings.External Software Settings.Cookie Uses.Playback",
    "Settings.External Software Settings.Cookie Uses.Downloads",
    "Settings.External Software Settings.Cookie Uses.Subtitles",
];

/// Browser cookies are not offered on Capacitor.
pub fn authentication_mode_values(is_capacitor: bool) -> &'static [&'static str] {
    if is_capacitor {
        &["none", "file"]
    } else {
        &["none", "file", "browser"]
    }
}

/// Capacitor always uses the managed binaries, whatever is stored.
pub fn effective_source(is_capacitor: bool, stored_source: &str) -> &str {
    if is_capacitor {
        "managed"
    } else {
        stored_source
    }
}

/// A stored browser-cookie mode reads as none on Capacitor.
pub fn effective_playback_auth_mode(is_capacitor: bool, stored_mode: &str) -> &str {
    if is_capacitor && stored_mode == "browser" {
        "none"
    } else {
        stored_mode
    }
}

pub fn is_source_value(value: &str) -> bool {
    SOURCE_VALUES.contains(&value)
}

pub fn is_update_mode_value(value: &str) -> bool {
    UPDATE_MODE_VALUES.contains(&value)
}

pub fn channel_name_for_value(value: &str) -> Option<&'static str> {
    CHANNEL_VALUES
        .iter()
        .position(|channel| *channel == value)
        .map(|index| CHANNEL_NAMES[index])
}

pub fn channel_value_for_name(name: &str) -> Option<&'static str> {
    CHANNEL_NAMES
        .iter()
        .position(|channel| *channel == name)
        .map(|index| CHANNEL_VALUES[index])
}

/// The browser choices start with the empty "select" entry and keep a
/// stored browser that the binary no longer lists.
pub fn browser_values(supported_browsers: &[&str], selected_browser: &str) -> Vec<String> {
    let mut values = vec![String::new()];
    values.extend(supported_browsers.iter().map(|browser| browser.to_string()));
    if !selected_browser.is_empty() && !values.iter().any(|value| value == selected_browser) {
        values.push(selected_browser.to_string());
    }
    values
}

/// Browser names display capitalized; the empty entry shows the select
/// label the caller translated.
pub fn browser_display_name<'a>(browser: &'a str, select_label: &'a str) -> String {
    if browser.is_empty() {
        return select_label.to_string();
    }
    let mut chars = browser.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

/// System binary info only counts while it was probed at the stored path.
pub fn system_info_matches_path(probed_path: Option<&str>, stored_path: &str) -> bool {
    probed_path == Some(stored_path)
}

pub fn ffmpeg_tools_available(
    ffmpeg_available: Option<bool>,
    ffprobe_available: Option<bool>,
) -> bool {
    ffmpeg_available == Some(true) && ffprobe_available == Some(true)
}

pub fn ffmpeg_versions_match(
    tools_available: bool,
    ffmpeg_version: Option<&str>,
    ffprobe_version: Option<&str>,
) -> bool {
    tools_available && ffmpeg_version.is_some() && ffmpeg_version == ffprobe_version
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capacitor_forces_managed_and_no_browser_cookies() {
        assert_eq!(authentication_mode_values(true), ["none", "file"]);
        assert_eq!(
            authentication_mode_values(false),
            ["none", "file", "browser"]
        );
        assert_eq!(effective_source(true, "system"), "managed");
        assert_eq!(effective_source(false, "system"), "system");
        assert_eq!(effective_playback_auth_mode(true, "browser"), "none");
        assert_eq!(effective_playback_auth_mode(true, "file"), "file");
        assert_eq!(effective_playback_auth_mode(false, "browser"), "browser");
    }

    #[test]
    fn option_values_and_channels() {
        assert!(is_source_value("managed"));
        assert!(!is_source_value("bundled"));
        assert!(is_update_mode_value("ask"));
        assert!(!is_update_mode_value("never"));
        assert_eq!(channel_name_for_value("nightly"), Some("Nightly"));
        assert_eq!(channel_name_for_value("beta"), None);
        assert_eq!(channel_value_for_name("Master"), Some("master"));
        assert_eq!(channel_value_for_name("master"), None);
    }

    #[test]
    fn browser_list_rules() {
        assert_eq!(
            browser_values(&["chrome", "firefox"], "firefox"),
            vec!["", "chrome", "firefox"]
        );
        assert_eq!(
            browser_values(&["chrome"], "safari"),
            vec!["", "chrome", "safari"]
        );
        assert_eq!(browser_values(&[], ""), vec![""]);
        assert_eq!(browser_display_name("", "Select Browser"), "Select Browser");
        assert_eq!(browser_display_name("firefox", "Select"), "Firefox");
    }

    #[test]
    fn ffmpeg_pair_rules() {
        assert!(system_info_matches_path(
            Some("/usr/bin/yt-dlp"),
            "/usr/bin/yt-dlp"
        ));
        assert!(!system_info_matches_path(
            Some("/old/yt-dlp"),
            "/usr/bin/yt-dlp"
        ));
        assert!(!system_info_matches_path(None, "/usr/bin/yt-dlp"));
        assert!(ffmpeg_tools_available(Some(true), Some(true)));
        assert!(!ffmpeg_tools_available(Some(true), Some(false)));
        assert!(!ffmpeg_tools_available(None, Some(true)));
        assert!(ffmpeg_versions_match(true, Some("7.1"), Some("7.1")));
        assert!(!ffmpeg_versions_match(true, Some("7.1"), Some("7.0")));
        assert!(!ffmpeg_versions_match(false, Some("7.1"), Some("7.1")));
        assert!(!ffmpeg_versions_match(true, None, None));
    }
}

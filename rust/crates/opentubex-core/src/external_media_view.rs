//! Port of `src/renderer/views/ExternalMedia/ExternalMedia.vue`.
//!
//! Caller boundary: extracting media with yt-dlp, the player, the
//! store, history writes, chat, and rendering stay with the
//! caller, which passes extracted facts in. This module holds the
//! page-state, panel, creator, and date rules.

/// How long the page waits for download records before loading.
pub const DOWNLOAD_RECORDS_WAIT_MS: u64 = 5000;
/// The order in which toolbar actions move to the More menu.
pub const TOOLBAR_OVERFLOW_ORDER: &[&str] =
    &["externalPlayer", "transcript", "liveChat", "quickBookmark"];
/// Caption format the transcript cannot read; it reads WebVTT and
/// SRT, while other sites may only offer TTML.
pub const TRANSCRIPT_EXCLUDED_MIME: &str = "application/ttml+xml";

/// History saves only with remembering on, outside incognito tabs
/// and section playback.
pub fn saves_history(remember_history: bool, incognito_tab: bool, plays_section: bool) -> bool {
    remember_history && !incognito_tab && !plays_section
}

/// The page shows that media loads or failed to load in place of
/// its player and details.
pub fn shows_media_state(loading: bool, error_message: &str) -> bool {
    loading || !error_message.is_empty()
}

pub fn ambient_mode_active(ambient_mode: bool, has_source: bool, audio_only: bool) -> bool {
    ambient_mode && has_source && !audio_only
}

/// Android and iOS start players inline, except that Android
/// supports the fullscreen modes.
pub fn default_viewing_mode(mode: &str, is_capacitor: bool, is_ios: bool) -> &str {
    if is_capacitor && (is_ios || !mode.starts_with("fullscreen")) {
        "default"
    } else {
        mode
    }
}

/// A cookie retry needs an error that is not DRM, an external
/// media URL, no earlier cookie attempt, and configured
/// authentication.
pub fn can_retry_with_cookies(
    error_message: &str,
    drm_error: bool,
    is_external_media_url: bool,
    attempt_used_cookies: bool,
    authentication_configured: bool,
) -> bool {
    !error_message.is_empty()
        && !drm_error
        && is_external_media_url
        && !attempt_used_cookies
        && authentication_configured
}

pub fn is_coub_hostname(hostname: &str) -> bool {
    hostname == "coub.com" || hostname.ends_with(".coub.com")
}

/// Chat shows unless its kind is hidden: replays and live chat
/// hide separately.
pub fn chat_available(
    has_target: bool,
    is_replay: bool,
    hide_replay: bool,
    hide_live: bool,
) -> bool {
    has_target && !(if is_replay { hide_replay } else { hide_live })
}

pub fn chapters_panel_open(has_source: bool, chapters: usize, show_chapters: bool) -> bool {
    has_source && chapters > 0 && show_chapters
}

/// A hidden page keeps its sidebar chapters open, so its sheet
/// must not show over the presented page when the window narrows.
pub fn chapters_sheet_open(panel_open: bool, tab_presented: Option<bool>) -> bool {
    panel_open && tab_presented != Some(false)
}

pub fn transcript_caption_kept(mime_type: &str) -> bool {
    mime_type != TRANSCRIPT_EXCLUDED_MIME
}

pub fn transcript_available(captions: usize, is_live: bool) -> bool {
    captions > 0 && !is_live
}

/// Phone panels replace the sidebar only while no fullscreen dock
/// is open.
pub fn phone_panels_enabled(phone_layout: bool, any_dock_open: bool) -> bool {
    phone_layout && !any_dock_open
}

pub fn has_description(
    mode: &str,
    description: Option<&str>,
    tags: usize,
    license: Option<&str>,
) -> bool {
    mode != "hide"
        && (description.is_some_and(|text| !text.is_empty())
            || tags > 0
            || license.is_some_and(|text| !text.is_empty()))
}

/// Only web URLs are linked or shown as thumbnails.
pub fn safe_web_url(value: Option<&str>) -> &str {
    match value {
        Some(url) if url.starts_with("https://") || url.starts_with("http://") => url,
        _ => "",
    }
}

/// Whether parental control hides the media, which its site says
/// is for adults.
pub fn age_restricted(show_family_friendly_only: bool, age_limit: i64) -> bool {
    show_family_friendly_only && age_limit > 0
}

pub fn download_available(
    enable_downloads: bool,
    has_source: bool,
    twitch_sub_only_vod: bool,
    local_file: bool,
) -> bool {
    enable_downloads && has_source && !twitch_sub_only_vod && !local_file
}

/// The creator's name: channel first, then uploader.
pub fn creator_name<'a>(channel: Option<&'a str>, uploader: Option<&'a str>) -> &'a str {
    channel
        .filter(|name| !name.is_empty())
        .or_else(|| uploader.filter(|name| !name.is_empty()))
        .unwrap_or("")
}

/// The music player's artist: the joined artists, else the
/// creator.
pub fn music_player_artist<'a>(artists_joined: Option<&'a str>, creator: &'a str) -> &'a str {
    artists_joined
        .filter(|name| !name.is_empty())
        .unwrap_or(creator)
}

/// A yt-dlp upload date (`YYYYMMDD`) as an ISO date; anything else
/// reads as no date. Month and day ranges are checked, as the
/// source's date parsing rejects impossible dates.
pub fn parse_yt_dlp_date(value: Option<&str>) -> String {
    let Some(value) =
        value.filter(|value| value.len() == 8 && value.bytes().all(|byte| byte.is_ascii_digit()))
    else {
        return String::new();
    };
    let year: u32 = value[..4].parse().unwrap_or(0);
    let month: u32 = value[4..6].parse().unwrap_or(0);
    let day: u32 = value[6..].parse().unwrap_or(0);
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let days_in_month = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return String::new(),
    };
    if day == 0 || day > days_in_month {
        return String::new();
    }
    format!("{year:04}-{month:02}-{day:02}")
}

/// The current chapter is the last one that has started.
pub fn current_chapter_index(starts: &[f64], current_time: f64) -> Option<usize> {
    starts.iter().rposition(|start| current_time >= *start)
}

/// Live streams play from their channel's address, so playlists
/// don't take them; a playlist entry also needs info and a
/// history id.
pub fn media_playlist_entry_possible(
    has_info: bool,
    has_source: bool,
    is_live: bool,
    has_history_id: bool,
) -> bool {
    has_info && has_source && !is_live && has_history_id
}

/// A path with its timestamp query removed, keeping other query
/// parameters in order.
pub fn without_timestamp(full_path: &str) -> String {
    let (path, query) = match full_path.split_once('?') {
        Some((path, query)) => (path, query),
        None => return full_path.to_string(),
    };
    let kept: Vec<&str> = query
        .split('&')
        .filter(|pair| !pair.is_empty() && pair.split('=').next() != Some("timestamp"))
        .collect();
    if kept.is_empty() {
        path.to_string()
    } else {
        format!("{path}?{}", kept.join("&"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_state_rules() {
        assert!(saves_history(true, false, false));
        assert!(!saves_history(true, true, false));
        assert!(!saves_history(true, false, true));
        assert!(shows_media_state(true, ""));
        assert!(shows_media_state(false, "failed"));
        assert!(!shows_media_state(false, ""));
        assert!(ambient_mode_active(true, true, false));
        assert!(!ambient_mode_active(true, true, true));
        assert_eq!(default_viewing_mode("fullscreen", true, true), "default");
        assert_eq!(
            default_viewing_mode("fullscreen", true, false),
            "fullscreen"
        );
        assert_eq!(default_viewing_mode("theatre", true, false), "default");
        assert_eq!(default_viewing_mode("theatre", false, false), "theatre");
    }

    #[test]
    fn retry_chat_and_panels() {
        assert!(can_retry_with_cookies("err", false, true, false, true));
        assert!(!can_retry_with_cookies("err", true, true, false, true));
        assert!(!can_retry_with_cookies("", false, true, false, true));
        assert!(is_coub_hostname("coub.com"));
        assert!(is_coub_hostname("www.coub.com"));
        assert!(!is_coub_hostname("notcoub.com"));
        assert!(chat_available(true, true, false, true));
        assert!(!chat_available(true, false, false, true));
        assert!(chapters_panel_open(true, 3, true));
        assert!(!chapters_sheet_open(true, Some(false)));
        assert!(chapters_sheet_open(true, None));
        assert!(transcript_caption_kept("text/vtt"));
        assert!(!transcript_caption_kept(TRANSCRIPT_EXCLUDED_MIME));
        assert!(transcript_available(1, false));
        assert!(!transcript_available(1, true));
        assert!(phone_panels_enabled(true, false));
        assert!(!phone_panels_enabled(true, true));
    }

    #[test]
    fn creator_description_and_download() {
        assert!(has_description("below", Some("text"), 0, None));
        assert!(!has_description("hide", Some("text"), 2, None));
        assert!(has_description("below", None, 1, None));
        assert_eq!(
            safe_web_url(Some("https://example.test/x")),
            "https://example.test/x"
        );
        assert_eq!(safe_web_url(Some("javascript:alert(1)")), "");
        assert_eq!(safe_web_url(None), "");
        assert!(age_restricted(true, 18));
        assert!(!age_restricted(true, 0));
        assert!(download_available(true, true, false, false));
        assert!(!download_available(true, true, false, true));
        assert_eq!(creator_name(Some("Chan"), Some("Up")), "Chan");
        assert_eq!(creator_name(Some(""), Some("Up")), "Up");
        assert_eq!(creator_name(None, None), "");
        assert_eq!(music_player_artist(Some("A, B"), "Chan"), "A, B");
        assert_eq!(music_player_artist(None, "Chan"), "Chan");
    }

    #[test]
    fn dates_chapters_and_paths() {
        assert_eq!(parse_yt_dlp_date(Some("20260228")), "2026-02-28");
        assert_eq!(parse_yt_dlp_date(Some("20240229")), "2024-02-29");
        assert_eq!(parse_yt_dlp_date(Some("20260229")), "");
        assert_eq!(parse_yt_dlp_date(Some("20261301")), "");
        assert_eq!(parse_yt_dlp_date(Some("2026-02-28")), "");
        assert_eq!(parse_yt_dlp_date(None), "");
        assert_eq!(current_chapter_index(&[0.0, 30.0, 90.0], 45.0), Some(1));
        assert_eq!(current_chapter_index(&[10.0], 5.0), None);
        assert!(media_playlist_entry_possible(true, true, false, true));
        assert!(!media_playlist_entry_possible(true, true, true, true));
        assert_eq!(
            without_timestamp("/media?timestamp=42&list=abc"),
            "/media?list=abc"
        );
        assert_eq!(without_timestamp("/media?timestamp=42"), "/media");
        assert_eq!(without_timestamp("/media"), "/media");
    }
}

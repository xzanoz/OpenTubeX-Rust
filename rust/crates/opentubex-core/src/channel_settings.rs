//! Port of `src/renderer/components/Settings/Subscriptions/ChannelSettings.vue`.
//!
//! Caller boundary: the store, fetching missing channels, file
//! picking for playback-speed imports, sorting by locale, and
//! rendering stay with the caller, which passes counts and values
//! in. This module holds the preference, quality, search, and
//! paging rules.

/// Only offer the search field once scanning the list by eye gets
/// tedious.
pub const SEARCH_THRESHOLD: usize = 5;
/// Editors mount in batches so large saved channel lists open
/// quickly.
pub const CHANNELS_PER_PAGE: usize = 24;
/// The add-channel picker mounts subscriptions in larger batches.
pub const ADD_CHANNEL_PAGE_SIZE: usize = 50;

pub const RESOLUTION_VALUES: &[&str] = &["2160", "1440", "1080", "720", "480", "360", "240", "144"];

/// Resolution values with auto last, where auto is offered.
pub fn quality_values(auto_available: bool) -> Vec<&'static str> {
    let mut values = RESOLUTION_VALUES.to_vec();
    if auto_available {
        values.push("auto");
    }
    values
}

/// Per-channel preference types and their icons. Volume drops out
/// on Capacitor.
pub const PREFERENCE_TYPES: &[(&str, &str)] = &[
    ("playbackSpeed", "gauge"),
    ("videoQuality", "photo-film"),
    ("subtitlesState", "closed-captioning"),
    ("volume", "volume-high"),
];

pub fn preference_types(is_capacitor: bool) -> Vec<&'static str> {
    PREFERENCE_TYPES
        .iter()
        .map(|(kind, _)| *kind)
        .filter(|kind| !is_capacitor || *kind != "volume")
        .collect()
}

pub fn preference_icon(kind: &str) -> Option<&'static str> {
    PREFERENCE_TYPES
        .iter()
        .find(|(name, _)| *name == kind)
        .map(|(_, icon)| *icon)
}

/// Auto quality is broken with SABR, so YouTube channels only offer
/// it unless every video's streams use it. Other platforms play
/// through yt-dlp, without SABR.
pub fn is_auto_quality_available(
    is_platform_channel: bool,
    engine_supports_auto_quality: bool,
) -> bool {
    is_platform_channel || engine_supports_auto_quality
}

/// The default quality for a channel: a global auto falls back
/// where auto is unavailable.
pub fn default_quality<'a>(
    global_default: &'a str,
    auto_available: bool,
    auto_fallback: &'a str,
) -> &'a str {
    if global_default == "auto" && !auto_available {
        auto_fallback
    } else {
        global_default
    }
}

/// A stored auto value reads as the fallback while auto is
/// unavailable, the same quality playback uses for it.
pub fn stored_quality<'a>(value: &'a str, auto_available: bool, auto_fallback: &'a str) -> &'a str {
    default_quality(value, auto_available, auto_fallback)
}

/// Which global default seeds a newly added preference. Quality
/// goes through the channel-aware default; unknown types seed
/// nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PreferenceDefault {
    PlaybackSpeed,
    VideoQuality,
    SubtitlesState,
    Volume,
}

pub fn preference_default(kind: &str) -> Option<PreferenceDefault> {
    match kind {
        "playbackSpeed" => Some(PreferenceDefault::PlaybackSpeed),
        "videoQuality" => Some(PreferenceDefault::VideoQuality),
        "subtitlesState" => Some(PreferenceDefault::SubtitlesState),
        "volume" => Some(PreferenceDefault::Volume),
        _ => None,
    }
}

/// The search field shows past the threshold, or while a query
/// stands.
pub fn show_channel_search(entries: usize, query: &str) -> bool {
    entries > SEARCH_THRESHOLD || !query.is_empty()
}

/// The manager toolbar shows with the search field or anything to
/// add.
pub fn show_manager_toolbar(show_search: bool, available: usize) -> bool {
    show_search || available > 0
}

/// The empty state names its cause: nothing saved, or no match.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChannelListEmpty {
    NoSavedChannels,
    NoMatchingChannels,
}

pub fn channel_list_empty(total: usize, visible: usize) -> Option<ChannelListEmpty> {
    if visible > 0 {
        None
    } else if total == 0 {
        Some(ChannelListEmpty::NoSavedChannels)
    } else {
        Some(ChannelListEmpty::NoMatchingChannels)
    }
}

/// The page a revealed channel sits on.
pub fn channel_page_for_index(index: usize) -> usize {
    index / CHANNELS_PER_PAGE
}

/// A channel's display name: its known name, else the platform id,
/// else the raw id.
pub fn channel_display_name<'a>(
    known_name: Option<&'a str>,
    platform_id: Option<&'a str>,
    channel_id: &'a str,
) -> &'a str {
    known_name
        .filter(|name| !name.is_empty())
        .or(platform_id)
        .unwrap_or(channel_id)
}

/// A platform label falls back to the platform key and a globe.
pub fn platform_label<'a>(known_name: Option<&'a str>, platform: &'a str) -> &'a str {
    known_name.unwrap_or(platform)
}

pub const PLATFORM_FALLBACK_ICON: &str = "globe";

/// The store action an auto-update toggle dispatches: `update`
/// plus the setting key capitalized.
pub fn update_setting_action(setting_key: &str) -> String {
    let mut chars = setting_key.chars();
    match chars.next() {
        Some(first) => format!(
            "update{}{}",
            first.to_uppercase().collect::<String>(),
            chars.as_str()
        ),
        None => "update".to_string(),
    }
}

/// Volume is edited as a whole percent and stored as a fraction.
pub fn volume_percent(value: f64) -> i64 {
    (value * 100.0).round() as i64
}

pub fn volume_from_percent(percent: f64) -> f64 {
    percent / 100.0
}

pub const VOLUME_MIN_PERCENT: i64 = 0;
pub const VOLUME_MAX_PERCENT: i64 = 100;
pub const VOLUME_STEP_PERCENT: i64 = 1;

pub const SPEED_BY_CHANNEL_NAME: &str = "Youtube Speed By Channel";
pub const SPEED_BY_CHANNEL_URL: &str =
    "https://greasyfork.org/scripts/397614-youtube-speed-by-channel";
/// Playback-speed imports share their last folder with the imports
/// in Data & Storage.
pub const SPEED_IMPORT_DIRECTORY_ID: &str = "data-settings-import";
pub const SPEED_IMPORT_START_DIRECTORY: &str = "downloads";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quality_and_preferences() {
        assert_eq!(quality_values(false), RESOLUTION_VALUES);
        assert_eq!(quality_values(true).last(), Some(&"auto"));
        assert!(preference_types(false).contains(&"volume"));
        assert!(!preference_types(true).contains(&"volume"));
        assert_eq!(preference_icon("videoQuality"), Some("photo-film"));
        assert_eq!(preference_icon("nope"), None);
        assert!(is_auto_quality_available(true, false));
        assert!(is_auto_quality_available(false, true));
        assert!(!is_auto_quality_available(false, false));
        assert_eq!(default_quality("auto", false, "1080"), "1080");
        assert_eq!(default_quality("auto", true, "1080"), "auto");
        assert_eq!(stored_quality("720", false, "1080"), "720");
        assert_eq!(
            preference_default("subtitlesState"),
            Some(PreferenceDefault::SubtitlesState)
        );
        assert_eq!(preference_default("nope"), None);
    }

    #[test]
    fn search_empty_and_paging() {
        assert!(!show_channel_search(SEARCH_THRESHOLD, ""));
        assert!(show_channel_search(SEARCH_THRESHOLD + 1, ""));
        assert!(show_channel_search(0, "query"));
        assert!(show_manager_toolbar(false, 1));
        assert!(!show_manager_toolbar(false, 0));
        assert_eq!(
            channel_list_empty(0, 0),
            Some(ChannelListEmpty::NoSavedChannels)
        );
        assert_eq!(
            channel_list_empty(3, 0),
            Some(ChannelListEmpty::NoMatchingChannels)
        );
        assert_eq!(channel_list_empty(3, 1), None);
        assert_eq!(channel_page_for_index(0), 0);
        assert_eq!(channel_page_for_index(CHANNELS_PER_PAGE), 1);
    }

    #[test]
    fn names_actions_and_volume() {
        assert_eq!(
            channel_display_name(Some("Name"), Some("id"), "raw"),
            "Name"
        );
        assert_eq!(channel_display_name(Some(""), Some("id"), "raw"), "id");
        assert_eq!(channel_display_name(None, None, "raw"), "raw");
        assert_eq!(platform_label(None, "twitch"), "twitch");
        assert_eq!(platform_label(Some("Twitch"), "twitch"), "Twitch");
        assert_eq!(
            update_setting_action("defaultQuality"),
            "updateDefaultQuality"
        );
        assert_eq!(volume_percent(0.755), 76);
        assert_eq!(volume_from_percent(25.0), 0.25);
    }
}

//! Port of `src/renderer/components/Settings/Focus/DistractionSettings.vue`.
//!
//! Caller boundary: the store, translations, settings search, and channel
//! lookups stay with the caller; this module keeps the option values, the
//! setting-key naming, and which chips and rows a state shows.

pub const VISIBILITY_MODES: [&str; 3] = ["hide", "collapsed", "expanded"];
pub const VIDEO_CARD_AI_SUMMARY_PLACES: [&str; 2] = ["menu", "hover"];
pub const BLOCKED_ITEMS_MODES: [&str; 3] = ["hide", "blur", "show"];
pub const FOCUS_LEVELS: [&str; 4] = ["off", "light", "strict", "custom"];

/// `upperFirst`, used to build store getter and action names from a key.
pub fn upper_first(setting_key: &str) -> String {
    let mut chars = setting_key.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

pub fn getter_name(setting_key: &str) -> String {
    format!("get{}", upper_first(setting_key))
}

pub fn update_action_name(setting_key: &str) -> String {
    format!("update{}", upper_first(setting_key))
}

/// A chip reads its value from the store unless an override replaces it.
pub fn chip_value(store_value: bool, override_value: Option<bool>) -> bool {
    override_value.unwrap_or(store_value)
}

pub fn is_visibility_mode(mode: &str) -> bool {
    VISIBILITY_MODES.contains(&mode)
}

pub fn is_video_card_ai_summary_place(place: &str) -> bool {
    VIDEO_CARD_AI_SUMMARY_PLACES.contains(&place)
}

pub fn is_blocked_items_mode(mode: &str) -> bool {
    BLOCKED_ITEMS_MODES.contains(&mode)
}

pub fn is_focus_level(level: &str) -> bool {
    FOCUS_LEVELS.contains(&level)
}

/// The startup splash chip only shows on native builds.
pub fn shows_startup_splash_chip(is_native: bool) -> bool {
    is_native
}

/// Hiding live streams app-wide forces the subscriptions chip on and
/// disabled; otherwise it follows its own setting.
pub fn subscriptions_live_chip(hide_live_streams: bool, own_value: bool) -> (bool, bool) {
    if hide_live_streams {
        (true, true)
    } else {
        (own_value, false)
    }
}

/// Hidden comments also hide their likes and profile pictures, so those
/// chips leave the watch page row.
pub fn shows_comment_detail_chips(hide_comments: bool) -> bool {
    !hide_comments
}

/// Hiding Up Next also hides the end-screen recommendations and their chip.
pub fn shows_end_screen_chips(hide_recommended_videos: bool) -> bool {
    !hide_recommended_videos
}

/// Hiding all recommendations also stops playing them next.
pub fn update_chip_disables_play_next(setting_key: &str, value: bool) -> bool {
    setting_key == "hideRecommendedVideos" && value
}

/// A search minimum of zero reads as off.
pub fn search_minimum_views_is_off(value: u64) -> bool {
    value == 0
}

/// The options handed to channel lookups: the backend preference and
/// whether it may fall back.
pub fn backend_options(preference: &str, fallback: bool) -> (&str, bool) {
    (preference, fallback)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn setting_key_naming() {
        assert_eq!(upper_first("hideComments"), "HideComments");
        assert_eq!(upper_first(""), "");
        assert_eq!(getter_name("hideLiveStreams"), "getHideLiveStreams");
        assert_eq!(
            update_action_name("hideLiveStreams"),
            "updateHideLiveStreams"
        );
        assert!(chip_value(true, None));
        assert!(!chip_value(true, Some(false)));
        assert!(chip_value(false, Some(true)));
    }

    #[test]
    fn option_values() {
        assert!(is_visibility_mode("collapsed"));
        assert!(!is_visibility_mode("blur"));
        assert!(is_video_card_ai_summary_place("hover"));
        assert!(!is_video_card_ai_summary_place("menu-bar"));
        assert!(is_blocked_items_mode("blur"));
        assert!(!is_blocked_items_mode("expanded"));
        assert!(is_focus_level("strict"));
        assert!(!is_focus_level("medium"));
    }

    #[test]
    fn chip_visibility_rules() {
        assert!(shows_startup_splash_chip(true));
        assert!(!shows_startup_splash_chip(false));
        assert_eq!(subscriptions_live_chip(true, false), (true, true));
        assert_eq!(subscriptions_live_chip(false, true), (true, false));
        assert_eq!(subscriptions_live_chip(false, false), (false, false));
        assert!(!shows_comment_detail_chips(true));
        assert!(shows_comment_detail_chips(false));
        assert!(!shows_end_screen_chips(true));
        assert!(shows_end_screen_chips(false));
    }

    #[test]
    fn side_effects_and_options() {
        assert!(update_chip_disables_play_next(
            "hideRecommendedVideos",
            true
        ));
        assert!(!update_chip_disables_play_next(
            "hideRecommendedVideos",
            false
        ));
        assert!(!update_chip_disables_play_next("hideComments", true));
        assert!(search_minimum_views_is_off(0));
        assert!(!search_minimum_views_is_off(1000));
        assert_eq!(backend_options("local", true), ("local", true));
    }
}

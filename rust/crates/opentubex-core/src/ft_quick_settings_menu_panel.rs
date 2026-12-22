//! Pure decisions of `src/renderer/components/FtQuickSettingsMenu/FtQuickSettingsMenuPanel.vue`.
//!
//! Caller boundary: Vue props/reactivity, the store, routing, i18n, focus
//! and pointer handling, scroll clamping, profile switching, proxy and
//! settings-window calls stay with the caller. It hands in plain flags,
//! setting ids and values.

pub const EMITS: [&str; 4] = [
    "close",
    "close-for-action",
    "closed",
    "update:profile-panel-open",
];
pub const SHORT_VIEWPORT_QUERY: &str = "(max-height: 600px)";
pub const SYSTEM_LOCALE_VALUE: &str = "system";
pub const RESOLUTION_VALUES: [&str; 8] =
    ["2160", "1440", "1080", "720", "480", "360", "240", "144"];
pub const AUTO_QUALITY_VALUE: &str = "auto";
pub const QUALITY_LABEL_KEYS: [&str; 8] = [
    "Settings.Player Settings.Default Quality.4k",
    "Settings.Player Settings.Default Quality.1440p",
    "Settings.Player Settings.Default Quality.1080p",
    "Settings.Player Settings.Default Quality.720p",
    "Settings.Player Settings.Default Quality.480p",
    "Settings.Player Settings.Default Quality.360p",
    "Settings.Player Settings.Default Quality.240p",
    "Settings.Player Settings.Default Quality.144p",
];
pub const AUTO_QUALITY_LABEL_KEY: &str = "Settings.Player Settings.Default Quality.Auto";
pub const PROFILE_TITLE_KEY: &str = "Profile.Profile Select";
pub const QUICK_SETTINGS_TITLE_KEY: &str = "Settings.Quick Settings.Quick Settings";
pub const SYSTEM_DEFAULT_LABEL_KEY: &str = "Settings.General Settings.System Default";
pub const PROXY_SECTION_LABEL_KEY: &str = "Settings.Proxy Settings.Proxy Settings";

pub fn menu_title_key(profile_panel_open: bool) -> &'static str {
    if profile_panel_open {
        PROFILE_TITLE_KEY
    } else {
        QUICK_SETTINGS_TITLE_KEY
    }
}

/// A preview never takes the phone sheet layout.
pub fn phone_layout(preview: bool, compact_header: bool, short_viewport: bool) -> bool {
    !preview && (compact_header || short_viewport)
}

/// The scroll viewport the opened menu restores to the top.
pub fn opened_scroll_target(profile_panel_open: bool) -> &'static str {
    if profile_panel_open {
        "profile"
    } else {
        "main"
    }
}

/// Leaving the phone layout while closed finishes the close.
pub fn sheet_close_on_layout_change(open: bool) -> bool {
    !open
}

/// After-leave only reports closed outside the phone layout; the sheet
/// reports it itself there.
pub fn closed_emitted_after_leave(open: bool, phone_layout: bool) -> bool {
    !open && !phone_layout
}

/// System theme options split by classification; unclassified themes drop.
pub fn system_theme_setting(classification: Option<&str>) -> Option<&'static str> {
    match classification {
        Some("light") => Some("systemLightTheme"),
        Some("dark") => Some("systemDarkTheme"),
        _ => None,
    }
}

/// Page view types lead with the empty "follow the global setting" value.
pub fn page_view_type_values(view_type_values: &[&str]) -> Vec<String> {
    let mut values = vec![String::new()];
    values.extend(view_type_values.iter().map(|value| value.to_string()));
    values
}

pub fn locale_values(all_locales: &[&str]) -> Vec<String> {
    let mut values = vec![SYSTEM_LOCALE_VALUE.to_string()];
    values.extend(all_locales.iter().map(|value| value.to_string()));
    values
}

/// The theme whose palette decides fixed colors: the system pair member
/// matching the OS scheme, else the base theme itself.
pub fn effective_base_theme<'a>(
    base_theme: &'a str,
    system_uses_dark: bool,
    system_dark_theme: &'a str,
    system_light_theme: &'a str,
) -> &'a str {
    if base_theme == "system" {
        if system_uses_dark {
            system_dark_theme
        } else {
            system_light_theme
        }
    } else {
        base_theme
    }
}

pub fn main_color_available(custom_theme_editor_open: bool, fixed_palette: bool) -> bool {
    !custom_theme_editor_open && !fixed_palette
}

/// While the shown page has its own view type, the quick setting changes
/// that one; an empty stored value follows the global setting instead.
pub fn page_list_type_setting<'a>(
    setting_id: Option<&'a str>,
    stored_value: &str,
) -> Option<&'a str> {
    setting_id.filter(|_| !stored_value.is_empty())
}

pub fn proxy_url(protocol: &str, hostname: &str, port: &str) -> String {
    format!("{protocol}://{hostname}:{port}")
}

pub fn downloads_shortcut_shown(
    supports_yt_dlp: bool,
    downloads_enabled: bool,
    moved_to_header: bool,
    header_actions_overflow: bool,
) -> bool {
    supports_yt_dlp && downloads_enabled && (!moved_to_header || header_actions_overflow)
}

pub fn settings_shortcut_shown(
    is_electron: bool,
    is_capacitor: bool,
    moved_to_header: bool,
    header_actions_overflow: bool,
) -> bool {
    !(is_electron || is_capacitor) || !moved_to_header || header_actions_overflow
}

/// One catalog setting's visibility in the ordered sections. Parental
/// controls must not bypass the password that locks Settings.
pub fn quick_setting_visible(
    setting_id: &str,
    main_color_available: bool,
    base_theme_is_system: bool,
    region_value_count: usize,
    password_protected: bool,
    settings_password_empty: bool,
) -> bool {
    (!matches!(setting_id, "mainColor" | "secColor") || main_color_available)
        && (!matches!(setting_id, "systemLightTheme" | "systemDarkTheme") || base_theme_is_system)
        && (setting_id != "region" || region_value_count > 0)
        && (!password_protected || settings_password_empty)
}

/// The proxy setting titles its section itself.
pub fn section_label_key<'a>(setting_id: &str, section_label_key: &'a str) -> &'a str {
    if setting_id == "useProxy" {
        PROXY_SECTION_LABEL_KEY
    } else {
        section_label_key
    }
}

/// The page's own view type takes the whole row, which its caption needs.
pub fn laid_out_control<'a>(
    setting_id: &'a str,
    control: &'a str,
    has_page_list_type: bool,
) -> &'a str {
    if has_page_list_type && setting_id == "listType" {
        "pageListType"
    } else {
        control
    }
}

pub fn quality_values(auto_available: bool) -> Vec<&'static str> {
    let mut values: Vec<&str> = RESOLUTION_VALUES.to_vec();
    if auto_available {
        values.push(AUTO_QUALITY_VALUE);
    }
    values
}

pub fn quality_label_keys(auto_available: bool) -> Vec<&'static str> {
    let mut keys: Vec<&str> = QUALITY_LABEL_KEYS.to_vec();
    if auto_available {
        keys.push(AUTO_QUALITY_LABEL_KEY);
    }
    keys
}

/// A stored auto quality falls back where the engine cannot do auto.
pub fn default_quality<'a>(stored: &'a str, auto_available: bool, fallback: &'a str) -> &'a str {
    if stored == AUTO_QUALITY_VALUE && !auto_available {
        fallback
    } else {
        stored
    }
}

/// Thumbnail size preview commits and updates dispatch per setting key.
pub fn thumbnail_size_commit(setting_key: &str) -> &'static str {
    if setting_key == "playlistThumbnailSize" {
        "setPlaylistThumbnailSize"
    } else {
        "setThumbnailSize"
    }
}

pub fn thumbnail_size_dispatch(setting_key: &str) -> &'static str {
    if setting_key == "playlistThumbnailSize" {
        "updatePlaylistThumbnailSize"
    } else {
        "updateThumbnailSize"
    }
}

/// Hiding recommended videos also turns play-next off first.
pub fn hide_recommended_disables_play_next(hide: bool) -> bool {
    hide
}

/// The proxy toggle only drives the Electron proxy on Electron.
pub fn proxy_toggle_drives_electron(is_electron: bool) -> bool {
    is_electron
}

pub fn proxy_electron_action(enable: bool) -> &'static str {
    if enable {
        "enableProxy"
    } else {
        "disableProxy"
    }
}

/// Settings-window sections the shortcuts open.
pub fn shortcut_section(action: &str) -> Option<&'static str> {
    match action {
        "downloads" => Some("downloads"),
        "about" => Some("about"),
        _ => None,
    }
}

/// Opening Settings from the phone sheet keeps the sheet behind it.
pub fn phone_action_keeps_sheet_behind(action: &str) -> bool {
    matches!(
        action,
        "settings" | "downloads" | "keyboardShortcuts" | "about"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_and_titles() {
        assert_eq!(menu_title_key(true), PROFILE_TITLE_KEY);
        assert!(phone_layout(false, false, true));
        assert!(!phone_layout(true, true, true));
        assert!(closed_emitted_after_leave(false, false));
        assert!(!closed_emitted_after_leave(false, true));
        assert_eq!(opened_scroll_target(true), "profile");
    }

    #[test]
    fn value_lists() {
        assert_eq!(
            page_view_type_values(&["grid", "list"]),
            ["", "grid", "list"]
        );
        assert_eq!(locale_values(&["en-US"]), ["system", "en-US"]);
        assert_eq!(quality_values(false).len(), RESOLUTION_VALUES.len());
        assert_eq!(quality_values(true).last(), Some(&"auto"));
        assert_eq!(default_quality("auto", false, "1080"), "1080");
        assert_eq!(default_quality("720", false, "1080"), "720");
    }

    #[test]
    fn theme_and_color_rules() {
        assert_eq!(system_theme_setting(Some("dark")), Some("systemDarkTheme"));
        assert_eq!(system_theme_setting(None), None);
        assert_eq!(
            effective_base_theme("system", true, "darkT", "lightT"),
            "darkT"
        );
        assert_eq!(
            effective_base_theme("custom", true, "darkT", "lightT"),
            "custom"
        );
        assert!(!main_color_available(true, false));
        assert!(main_color_available(false, false));
    }

    #[test]
    fn shortcut_and_setting_visibility() {
        assert!(downloads_shortcut_shown(true, true, true, true));
        assert!(!downloads_shortcut_shown(true, true, true, false));
        assert!(settings_shortcut_shown(false, false, true, false));
        assert!(!settings_shortcut_shown(true, false, true, false));
        assert!(!quick_setting_visible(
            "mainColor",
            false,
            true,
            1,
            false,
            true
        ));
        assert!(!quick_setting_visible(
            "systemDarkTheme",
            true,
            false,
            1,
            false,
            true
        ));
        assert!(!quick_setting_visible("region", true, true, 0, false, true));
        assert!(!quick_setting_visible(
            "parental", true, true, 1, true, false
        ));
        assert!(quick_setting_visible("parental", true, true, 1, true, true));
        assert_eq!(section_label_key("useProxy", "x"), PROXY_SECTION_LABEL_KEY);
        assert_eq!(laid_out_control("listType", "select", true), "pageListType");
    }

    #[test]
    fn page_list_type_and_proxy() {
        assert_eq!(
            page_list_type_setting(Some("homeListType"), "grid"),
            Some("homeListType")
        );
        assert_eq!(page_list_type_setting(Some("homeListType"), ""), None);
        assert_eq!(
            proxy_url("socks5", "127.0.0.1", "9050"),
            "socks5://127.0.0.1:9050"
        );
        assert_eq!(
            thumbnail_size_dispatch("playlistThumbnailSize"),
            "updatePlaylistThumbnailSize"
        );
        assert!(hide_recommended_disables_play_next(true));
    }
}

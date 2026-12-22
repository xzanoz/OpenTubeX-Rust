//! Port of the pure decisions in
//! `src/renderer/components/Settings/General/GeneralSettings.vue`.
//!
//! Caller boundary: Vue rendering, the store, i18n (`t` and `Intl`), and
//! the build-time environment flags stay with the caller, which passes
//! their verdicts in ([`Env`], setting lookups, label keys, and a
//! collator for the sorts `localeCompare` and `Intl.Collator` do in the
//! source). Dispatching setting updates also stays with the caller; this
//! module returns the changes to dispatch. There is no JS unit test for
//! this component; the tests below follow the source branches.

use std::cmp::Ordering;

/// The build-time flags the component reads once at setup.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Env {
    /// `!!process.env.IS_ELECTRON`
    pub electron: bool,
    /// `!!process.env.IS_SELF_HOSTED`
    pub self_hosted: bool,
    /// `!!process.env.IS_IOS`
    pub ios: bool,
    /// `!!process.env.IS_CAPACITOR`
    pub capacitor: bool,
    /// `process.platform === 'win32'`
    pub windows: bool,
    /// `!!process.env.SUPPORTS_LOCAL_API`
    pub supports_local_api: bool,
}

/// `process.platform === 'win32'`.
pub fn is_windows(platform: &str) -> bool {
    platform == "win32"
}

/// The `tab` prop default.
pub const DEFAULT_TAB: &str = "behavior";

/// The tabs the `tab` prop validator accepts.
pub const VALID_TABS: [&str; 2] = ["behavior", "language"];

/// The `tab` prop validator.
pub fn is_valid_tab(value: &str) -> bool {
    VALID_TABS.contains(&value)
}

/// When a confirmation option is offered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConfirmationVisibility {
    /// `USING_ELECTRON || IS_CAPACITOR`
    ElectronOrCapacitor,
    /// `USING_ELECTRON`
    ElectronOnly,
    /// Always offered.
    Always,
}

impl ConfirmationVisibility {
    pub fn is_visible(self, env: Env) -> bool {
        match self {
            Self::ElectronOrCapacitor => env.electron || env.capacitor,
            Self::ElectronOnly => env.electron,
            Self::Always => true,
        }
    }
}

/// One entry of `CONFIRMATION_OPTIONS`; `label_key` is what the source
/// passes to `t`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ConfirmationOption {
    pub value: &'static str,
    pub setting_key: &'static str,
    pub label_key: &'static str,
    pub visibility: ConfirmationVisibility,
}

/// `CONFIRMATION_OPTIONS`, in source order.
pub const CONFIRMATION_OPTIONS: [ConfirmationOption; 7] = [
    ConfirmationOption {
        value: "closeApp",
        setting_key: "confirmCloseApp",
        label_key: "Settings.General Settings.Confirmation Options.Closing App",
        visibility: ConfirmationVisibility::ElectronOrCapacitor,
    },
    ConfirmationOption {
        value: "quitWithRunningDownloads",
        setting_key: "confirmQuitWithRunningDownloads",
        label_key: "Settings.General Settings.Confirmation Options.Quitting With Running Downloads",
        visibility: ConfirmationVisibility::ElectronOnly,
    },
    ConfirmationOption {
        value: "closeWindow",
        setting_key: "confirmCloseWindowWithMultipleTabs",
        label_key: "Settings.General Settings.Confirmation Options.Closing Window",
        visibility: ConfirmationVisibility::ElectronOnly,
    },
    ConfirmationOption {
        value: "closeTabs",
        setting_key: "confirmCloseMultipleTabs",
        label_key: "Settings.General Settings.Confirmation Options.Closing Tabs",
        visibility: ConfirmationVisibility::ElectronOrCapacitor,
    },
    ConfirmationOption {
        value: "loadTabs",
        setting_key: "confirmLoadMultipleTabs",
        label_key: "Settings.General Settings.Confirmation Options.Loading Tabs",
        visibility: ConfirmationVisibility::ElectronOrCapacitor,
    },
    ConfirmationOption {
        value: "unloadTabs",
        setting_key: "confirmUnloadMultipleTabs",
        label_key: "Settings.General Settings.Confirmation Options.Unloading Tabs",
        visibility: ConfirmationVisibility::ElectronOrCapacitor,
    },
    ConfirmationOption {
        value: "refreshAllFeeds",
        setting_key: "confirmRefreshAllFeeds",
        label_key: "Settings.General Settings.Confirmation Options.Refreshing All Feeds",
        visibility: ConfirmationVisibility::Always,
    },
];

/// `VISIBLE_CONFIRMATION_OPTIONS` for this build.
pub fn visible_confirmation_options(env: Env) -> Vec<ConfirmationOption> {
    CONFIRMATION_OPTIONS
        .into_iter()
        .filter(|option| option.visibility.is_visible(env))
        .collect()
}

/// The values of the visible options whose setting is on
/// (`enabledConfirmations` getter).
pub fn enabled_confirmations(env: Env, setting: impl Fn(&str) -> bool) -> Vec<&'static str> {
    visible_confirmation_options(env)
        .into_iter()
        .filter(|option| setting(option.setting_key))
        .map(|option| option.value)
        .collect()
}

/// The setting writes the `enabledConfirmations` setter dispatches for a
/// new selection: one per visible option whose value changes, in option
/// order. Unknown and duplicate values in `values` match nothing extra,
/// as with the source's `Set`.
pub fn confirmation_updates(
    env: Env,
    values: &[&str],
    setting: impl Fn(&str) -> bool,
) -> Vec<(&'static str, bool)> {
    visible_confirmation_options(env)
        .into_iter()
        .filter_map(|option| {
            let next = values.contains(&option.value);
            (setting(option.setting_key) != next).then_some((option.setting_key, next))
        })
        .collect()
}

/// Whether any visible confirmation setting differs from its default
/// (`confirmationsChanged`).
pub fn confirmations_changed(
    env: Env,
    setting: impl Fn(&str) -> bool,
    default: impl Fn(&str) -> bool,
) -> bool {
    visible_confirmation_options(env)
        .into_iter()
        .any(|option| setting(option.setting_key) != default(option.setting_key))
}

/// The keys `resetConfirmations` resets: visible options off their
/// default, in option order.
pub fn confirmation_reset_keys(
    env: Env,
    setting: impl Fn(&str) -> bool,
    default: impl Fn(&str) -> bool,
) -> Vec<&'static str> {
    visible_confirmation_options(env)
        .into_iter()
        .filter(|option| setting(option.setting_key) != default(option.setting_key))
        .map(|option| option.setting_key)
        .collect()
}

/// A playlist as the share-menu list reads it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SharePlaylist<'a> {
    pub id: &'a str,
    pub name: &'a str,
}

/// `sharePlaylists`: every playlist except Favorites (which has its own
/// share-menu entry), sorted by name. `compare` is the caller's
/// `localeCompare` in the app locale; the sort is stable, like
/// `toSorted`.
pub fn share_playlists<'a>(
    playlists: &[SharePlaylist<'a>],
    compare: impl Fn(&str, &str) -> Ordering,
) -> Vec<SharePlaylist<'a>> {
    let mut kept: Vec<SharePlaylist<'a>> = playlists
        .iter()
        .copied()
        .filter(|playlist| playlist.id != "favorites")
        .collect();
    kept.sort_by(|a, b| compare(a.name, b.name));
    kept
}

/// `getSharePlaylistId() ?? ''`.
pub fn share_playlist_id(stored: Option<&str>) -> &str {
    stored.unwrap_or_default()
}

/// `trayEnabled`: the tray icon is on, or background refresh needs it.
pub fn tray_enabled(use_tray_icon: bool, closed_app_refresh: bool) -> bool {
    use_tray_icon || closed_app_refresh
}

/// The system tray checkbox values (`systemTrayOptions`): `minimize` is
/// only offered where minimize-to-tray is supported.
pub fn system_tray_option_values(supports_minimize: bool) -> Vec<&'static str> {
    let mut values = vec!["icon", "close"];
    if supports_minimize {
        values.push("minimize");
    }
    values
}

/// The checked tray values (`systemTray`): nothing while the tray is
/// off, `icon` plus whichever hiding modes are on otherwise. A stored
/// `hideToTrayOnMinimize` only shows where the option is offered.
pub fn system_tray_values(
    tray_enabled: bool,
    hide_to_tray_on_close: bool,
    hide_to_tray_on_minimize: bool,
    supports_minimize: bool,
) -> Vec<&'static str> {
    if !tray_enabled {
        return Vec::new();
    }
    let mut values = vec!["icon"];
    if hide_to_tray_on_close {
        values.push("close");
    }
    if hide_to_tray_on_minimize && supports_minimize {
        values.push("minimize");
    }
    values
}

/// The tray values that cannot be unchecked: background refresh keeps
/// the icon on.
pub fn system_tray_disabled_values(closed_app_refresh: bool) -> Vec<&'static str> {
    if closed_app_refresh {
        vec!["icon"]
    } else {
        Vec::new()
    }
}

/// The setting writes `updateSystemTray` computes for a new selection,
/// in the source's object order. Removing the icon turns every hiding
/// mode off; selecting a hiding mode turns the icon on. Where
/// minimize-to-tray is not offered, its stored value is left alone (no
/// entry), as in the source's conditional spread.
pub fn system_tray_updates(
    values: &[&str],
    tray_enabled: bool,
    supports_minimize: bool,
) -> Vec<(&'static str, bool)> {
    let icon_removed = tray_enabled && !values.contains(&"icon");
    let mut updates = vec![
        ("useTrayIcon", !icon_removed && !values.is_empty()),
        (
            "hideToTrayOnClose",
            !icon_removed && values.contains(&"close"),
        ),
    ];
    if supports_minimize {
        updates.push((
            "hideToTrayOnMinimize",
            !icon_removed && values.contains(&"minimize"),
        ));
    }
    updates
}

/// The settings the tray row syncs and resets.
pub const TRAY_SETTING_KEYS: [&str; 3] =
    ["useTrayIcon", "hideToTrayOnClose", "hideToTrayOnMinimize"];

/// Whether any tray setting differs from its default
/// (`systemTrayChanged`).
pub fn system_tray_changed(setting: impl Fn(&str) -> bool, default: impl Fn(&str) -> bool) -> bool {
    TRAY_SETTING_KEYS
        .into_iter()
        .any(|key| setting(key) != default(key))
}

/// The keys `resetSystemTray` resets, in key order.
pub fn system_tray_reset_keys(
    setting: impl Fn(&str) -> bool,
    default: impl Fn(&str) -> bool,
) -> Vec<&'static str> {
    TRAY_SETTING_KEYS
        .into_iter()
        .filter(|key| setting(key) != default(key))
        .collect()
}

/// `STARTUP_BEHAVIOR_VALUES`.
pub const STARTUP_BEHAVIOR_VALUES: [&str; 5] = [
    "loadAllTabs",
    "restoreTabLoadState",
    "loadLastActiveTab",
    "loadLandingPage",
    "emptySession",
];

/// The label keys matching [`STARTUP_BEHAVIOR_VALUES`], in order.
pub const STARTUP_BEHAVIOR_LABEL_KEYS: [&str; 5] = [
    "Settings.General Settings.Startup Behavior.Load all tabs",
    "Settings.General Settings.Startup Behavior.Load previously loaded tabs",
    "Settings.General Settings.Startup Behavior.Load last active tab",
    "Settings.General Settings.Startup Behavior.Load landing page, keep other tabs unloaded",
    "Settings.General Settings.Startup Behavior.Start with an empty session",
];

/// `LOCALE_VALUES`: `system` ahead of every active locale.
pub fn locale_values<'a>(all_locales: &[&'a str]) -> Vec<&'a str> {
    let mut values = vec!["system"];
    values.extend_from_slice(all_locales);
    values
}

/// A JS number in a template string: integers without a decimal point,
/// `NaN` and the infinities spelled as JS spells them.
fn js_number(value: f64) -> String {
    if value.is_nan() {
        "NaN".to_string()
    } else if value.is_infinite() {
        if value > 0.0 {
            "Infinity".to_string()
        } else {
            "-Infinity".to_string()
        }
    } else if value.fract() == 0.0 && value.abs() < 1e21 {
        format!("{}", value as i64)
    } else {
        format!("{value}")
    }
}

/// `localeNames`: the system-default label, then each locale name with
/// its translation percentage, as in `Deutsch (87%)`. A missing
/// percentage prints `undefined`, as the source's template does.
pub fn locale_names(system_label: &str, names: &[&str], percentages: &[f64]) -> Vec<String> {
    let mut labels = vec![system_label.to_string()];
    for (index, name) in names.iter().enumerate() {
        let percent = percentages
            .get(index)
            .map(|value| js_number(*value))
            .unwrap_or_else(|| "undefined".to_string());
        labels.push(format!("{name} ({percent}%)"));
    }
    labels
}

/// Whether AI translation completions are disabled because the selected
/// locale is fully translated (`aiTranslationCompletionsDisabled`). A
/// locale outside `all_locales` indexes past the percentages in the
/// source (`undefined === 100` is false), so it stays enabled.
pub fn ai_translation_completions_disabled(
    current_locale: &str,
    app_locale: &str,
    all_locales: &[&str],
    percentages: &[f64],
) -> bool {
    let selected = if current_locale == "system" {
        app_locale
    } else {
        current_locale
    };
    let Some(index) = all_locales.iter().position(|locale| *locale == selected) else {
        return false;
    };
    percentages.get(index) == Some(&100.0)
}

/// One content-language option; the caller resolves display names with
/// `Intl.DisplayNames`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContentLanguageOption {
    pub value: String,
    pub name: String,
}

/// `contentLanguageOptions`: the app-language entry first (its name
/// already composed by the caller), then every YouTube language sorted
/// by display name. `compare` is the caller's `Intl.Collator`; the sort
/// is stable, like the source's.
pub fn content_language_options(
    app_language_name: String,
    languages: Vec<ContentLanguageOption>,
    compare: impl Fn(&str, &str) -> Ordering,
) -> Vec<ContentLanguageOption> {
    let mut sorted = languages;
    sorted.sort_by(|a, b| compare(&a.name, &b.name));
    let mut options = vec![ContentLanguageOption {
        value: "app".to_string(),
        name: app_language_name,
    }];
    options.extend(sorted);
    options
}

/// `AVOID_TRANSLATION_VALUES`.
pub const AVOID_TRANSLATION_VALUES: [&str; 3] = ["disabled", "watch_only", "entire_app"];

/// The label keys matching [`AVOID_TRANSLATION_VALUES`], in order.
pub const AVOID_TRANSLATION_LABEL_KEYS: [&str; 3] = [
    "Settings.General Settings.Avoid translation.Disabled",
    "Settings.General Settings.Avoid translation.Watch Only",
    "Settings.General Settings.Avoid translation.Entire App",
];

/// `AVOID_TRANSLATION_LANGUAGE_VALUES`.
pub const AVOID_TRANSLATION_LANGUAGE_VALUES: [&str; 2] = ["all", "readable"];

/// The label keys matching [`AVOID_TRANSLATION_LANGUAGE_VALUES`].
pub const AVOID_TRANSLATION_LANGUAGE_LABEL_KEYS: [&str; 2] = [
    "Settings.General Settings.Avoid translation.All Languages",
    "Settings.General Settings.Avoid translation.Readable Languages",
];

/// Whether region data has loaded (`regionDataLoaded`).
pub fn region_data_loaded(region_value_count: usize) -> bool {
    region_value_count > 0
}

/// `dateFormatNames`: the language-default label with today's formatted
/// date, then every date format option after the first (`slice(1)`).
pub fn date_format_names(
    default_label: &str,
    formatted_today: &str,
    options: &[&str],
) -> Vec<String> {
    let mut names = vec![format!("{default_label} ({formatted_today})")];
    names.extend(options.iter().skip(1).map(|option| option.to_string()));
    names
}

/// `timeFormatNames`: the language-default label with the formatted
/// example time, then the 12-hour and 24-hour examples. The caller
/// formats the three examples.
pub fn time_format_names(
    default_label: &str,
    locale_example: &str,
    hour12_example: &str,
    hour24_example: &str,
) -> [String; 3] {
    [
        format!("{default_label} ({locale_example})"),
        format!("12h ({hour12_example})"),
        format!("24h ({hour24_example})"),
    ]
}

/// The Startup and Browsing sections show on the behavior tab.
pub fn shows_behavior_sections(tab: &str) -> bool {
    tab == "behavior"
}

/// The Startup Behavior row: Electron and Capacitor only.
pub fn shows_startup_behavior_row(env: Env) -> bool {
    env.electron || env.capacitor
}

/// The Platforms You Use row, where yt-dlp-backed platforms exist.
pub fn shows_platforms_row(supports_yt_dlp: bool) -> bool {
    supports_yt_dlp
}

/// The System section: on the behavior tab, and hidden only for a
/// self-hosted web build.
pub fn shows_system_section(tab: &str, env: Env) -> bool {
    tab == "behavior" && (env.electron || env.capacitor || !env.self_hosted)
}

/// The System Tray row: Electron only.
pub fn shows_system_tray_row(env: Env) -> bool {
    env.electron
}

/// The Taskbar Media Buttons row: Electron on Windows.
pub fn shows_taskbar_media_buttons_row(env: Env) -> bool {
    env.electron && env.windows
}

/// The Check for Updates row: self-hosted servers are updated by their
/// admin.
pub fn shows_check_for_updates_row(env: Env) -> bool {
    !env.self_hosted
}

/// The Ignore System Haptics Setting row: Capacitor, not iOS, and only
/// while haptic feedback is on.
pub fn shows_ignore_system_haptics_row(env: Env, haptic_feedback: bool) -> bool {
    env.capacitor && !env.ios && haptic_feedback
}

/// The Swipe to refresh row: Capacitor, not iOS.
pub fn shows_pull_to_refresh_row(env: Env) -> bool {
    env.capacitor && !env.ios
}

/// The Language and Region section shows on the language tab.
pub fn shows_language_section(tab: &str) -> bool {
    tab == "language"
}

/// The content-language rows: only where the local API can serve them
/// and the backend preference (or its fallback) uses it.
pub fn shows_content_language_rows(
    env: Env,
    backend_preference: &str,
    backend_fallback: bool,
) -> bool {
    env.supports_local_api && (backend_preference == "local" || backend_fallback)
}

/// The Untranslated Languages row: the content-language rows, plus
/// avoidance turned on.
pub fn shows_avoid_translation_languages_row(
    env: Env,
    backend_preference: &str,
    backend_fallback: bool,
    avoid_translation: &str,
) -> bool {
    shows_content_language_rows(env, backend_preference, backend_fallback)
        && avoid_translation != "disabled"
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env(electron: bool, capacitor: bool) -> Env {
        Env {
            electron,
            capacitor,
            ..Env::default()
        }
    }

    #[test]
    fn tab_validator_accepts_only_behavior_and_language() {
        assert!(is_valid_tab(DEFAULT_TAB));
        assert!(is_valid_tab("language"));
        assert!(!is_valid_tab("Behavior"));
        assert!(!is_valid_tab(""));
        assert!(!is_valid_tab("notifications"));
    }

    #[test]
    fn windows_is_the_win32_platform() {
        assert!(is_windows("win32"));
        assert!(!is_windows("linux"));
        assert!(!is_windows("Win32"));
    }

    #[test]
    fn confirmation_options_follow_the_build() {
        let values = |env: Env| {
            visible_confirmation_options(env)
                .into_iter()
                .map(|option| option.value)
                .collect::<Vec<_>>()
        };
        // A plain web build only confirms refreshing all feeds.
        assert_eq!(values(env(false, false)), vec!["refreshAllFeeds"]);
        assert_eq!(
            values(env(false, true)),
            vec![
                "closeApp",
                "closeTabs",
                "loadTabs",
                "unloadTabs",
                "refreshAllFeeds"
            ]
        );
        assert_eq!(values(env(true, false)).len(), 7);
        assert_eq!(values(env(true, true)).len(), 7);
    }

    #[test]
    fn enabled_confirmations_read_the_visible_settings() {
        let on = |key: &str| matches!(key, "confirmCloseApp" | "confirmRefreshAllFeeds");
        assert_eq!(
            enabled_confirmations(env(true, false), on),
            vec!["closeApp", "refreshAllFeeds"]
        );
        // Hidden options never report, even when their setting is on.
        assert_eq!(
            enabled_confirmations(env(false, false), on),
            vec!["refreshAllFeeds"]
        );
    }

    #[test]
    fn confirmation_updates_write_only_changes() {
        let on = |key: &str| key == "confirmCloseApp";
        assert_eq!(
            confirmation_updates(env(true, false), &["closeTabs", "closeTabs", "bogus"], on),
            vec![
                ("confirmCloseApp", false),
                ("confirmCloseMultipleTabs", true),
            ]
        );
        assert!(confirmation_updates(env(true, false), &["closeApp"], on).is_empty());
        // A selection naming a hidden option writes nothing for it.
        assert!(confirmation_updates(env(false, false), &["closeApp"], on).is_empty());
    }

    #[test]
    fn confirmation_change_and_reset_skip_hidden_options() {
        let setting = |key: &str| key == "confirmCloseApp";
        let default = |_: &str| false;
        assert!(confirmations_changed(env(true, false), setting, default));
        assert!(!confirmations_changed(env(false, false), setting, default));
        assert_eq!(
            confirmation_reset_keys(env(true, false), setting, default),
            vec!["confirmCloseApp"]
        );
        assert!(confirmation_reset_keys(env(false, false), setting, default).is_empty());
    }

    #[test]
    fn share_playlists_drop_favorites_and_sort_by_name() {
        let playlists = [
            SharePlaylist {
                id: "favorites",
                name: "Favorites",
            },
            SharePlaylist {
                id: "b",
                name: "beta",
            },
            SharePlaylist {
                id: "a",
                name: "Alpha",
            },
            SharePlaylist {
                id: "c",
                name: "beta",
            },
        ];
        let sorted = share_playlists(&playlists, |a, b| a.cmp(b));
        assert_eq!(
            sorted.iter().map(|p| p.id).collect::<Vec<_>>(),
            vec!["a", "b", "c"]
        );
        assert!(share_playlists(&[], |a, b| a.cmp(b)).is_empty());
        assert_eq!(share_playlist_id(Some("a")), "a");
        assert_eq!(share_playlist_id(None), "");
        // An empty stored id is kept, as `??` only replaces nullish.
        assert_eq!(share_playlist_id(Some("")), "");
    }

    #[test]
    fn tray_values_follow_the_icon_and_minimize_support() {
        assert!(tray_enabled(true, false));
        assert!(tray_enabled(false, true));
        assert!(!tray_enabled(false, false));
        assert_eq!(system_tray_option_values(false), vec!["icon", "close"]);
        assert_eq!(
            system_tray_option_values(true),
            vec!["icon", "close", "minimize"]
        );
        assert_eq!(
            system_tray_values(true, true, true, true),
            vec!["icon", "close", "minimize"]
        );
        // Stored minimize stays hidden where it is not offered.
        assert_eq!(system_tray_values(true, false, true, false), vec!["icon"]);
        assert!(system_tray_values(false, true, true, true).is_empty());
        assert_eq!(system_tray_disabled_values(true), vec!["icon"]);
        assert!(system_tray_disabled_values(false).is_empty());
    }

    #[test]
    fn tray_updates_remove_the_icon_and_everything_with_it() {
        assert_eq!(
            system_tray_updates(&["close"], true, true),
            vec![
                ("useTrayIcon", false),
                ("hideToTrayOnClose", false),
                ("hideToTrayOnMinimize", false),
            ]
        );
        // With the tray off there is no icon to remove, so a hiding mode
        // alone turns the icon on.
        assert_eq!(
            system_tray_updates(&["close"], false, true),
            vec![
                ("useTrayIcon", true),
                ("hideToTrayOnClose", true),
                ("hideToTrayOnMinimize", false),
            ]
        );
        assert_eq!(
            system_tray_updates(&["icon", "minimize"], true, true),
            vec![
                ("useTrayIcon", true),
                ("hideToTrayOnClose", false),
                ("hideToTrayOnMinimize", true),
            ]
        );
        // No minimize support: the stored value is not written at all.
        assert_eq!(
            system_tray_updates(&[], true, false),
            vec![("useTrayIcon", false), ("hideToTrayOnClose", false)]
        );
    }

    #[test]
    fn tray_change_and_reset_cover_all_three_keys() {
        let setting = |key: &str| key == "hideToTrayOnMinimize";
        let default = |_: &str| false;
        assert!(system_tray_changed(setting, default));
        assert!(!system_tray_changed(default, default));
        assert_eq!(
            system_tray_reset_keys(setting, default),
            vec!["hideToTrayOnMinimize"]
        );
    }

    #[test]
    fn locale_values_and_names_put_system_first() {
        assert_eq!(locale_values(&["de", "fr"]), vec!["system", "de", "fr"]);
        assert_eq!(locale_values(&[]), vec!["system"]);
        assert_eq!(
            locale_names("System Default", &["Deutsch", "Français"], &[87.0, 100.0]),
            vec!["System Default", "Deutsch (87%)", "Français (100%)"]
        );
        assert_eq!(
            locale_names("System", &["Deutsch"], &[87.5]),
            vec!["System", "Deutsch (87.5%)"]
        );
        assert_eq!(
            locale_names("System", &["Deutsch"], &[]),
            vec!["System", "Deutsch (undefined%)"]
        );
    }

    #[test]
    fn ai_completions_disable_only_at_full_translation() {
        let locales = ["de", "fr"];
        let percentages = [87.0, 100.0];
        assert!(ai_translation_completions_disabled(
            "fr",
            "en",
            &locales,
            &percentages
        ));
        assert!(!ai_translation_completions_disabled(
            "de",
            "en",
            &locales,
            &percentages
        ));
        // `system` resolves to the app locale.
        assert!(ai_translation_completions_disabled(
            "system",
            "fr",
            &locales,
            &percentages
        ));
        // An unknown locale, or a short percentage list, stays enabled.
        assert!(!ai_translation_completions_disabled(
            "xx",
            "en",
            &locales,
            &percentages
        ));
        assert!(!ai_translation_completions_disabled(
            "fr",
            "en",
            &locales,
            &[87.0]
        ));
    }

    #[test]
    fn content_language_options_lead_with_the_app_language() {
        let languages = vec![
            ContentLanguageOption {
                value: "fr".to_string(),
                name: "French".to_string(),
            },
            ContentLanguageOption {
                value: "de".to_string(),
                name: "German".to_string(),
            },
        ];
        let options =
            content_language_options("App Language (English)".to_string(), languages, |a, b| {
                a.cmp(b)
            });
        assert_eq!(
            options.iter().map(|o| o.value.as_str()).collect::<Vec<_>>(),
            vec!["app", "fr", "de"]
        );
        assert_eq!(options[0].name, "App Language (English)");
    }

    #[test]
    fn format_names_compose_the_default_and_examples() {
        assert_eq!(
            date_format_names("Language Default", "22 Dec 2026", &["locale", "YYYY-MM-DD"]),
            vec!["Language Default (22 Dec 2026)", "YYYY-MM-DD"]
        );
        // `slice(1)` of an empty option list is empty.
        assert_eq!(
            date_format_names("Language Default", "22 Dec 2026", &[]),
            vec!["Language Default (22 Dec 2026)"]
        );
        assert_eq!(
            time_format_names("Language Default", "6:13 PM", "6:13 PM", "18:13"),
            ["Language Default (6:13 PM)", "12h (6:13 PM)", "24h (18:13)"]
        );
        assert!(!region_data_loaded(0));
        assert!(region_data_loaded(1));
    }

    #[test]
    fn section_and_row_visibility_follow_the_template() {
        let web = Env::default();
        let self_hosted = Env {
            self_hosted: true,
            ..web
        };
        let electron_windows = Env {
            electron: true,
            windows: true,
            ..web
        };
        let android = Env {
            capacitor: true,
            ..web
        };
        let ios = Env {
            capacitor: true,
            ios: true,
            ..web
        };

        assert!(shows_behavior_sections("behavior"));
        assert!(!shows_behavior_sections("language"));
        assert!(shows_language_section("language"));
        assert!(shows_startup_behavior_row(electron_windows));
        assert!(shows_startup_behavior_row(android));
        assert!(!shows_startup_behavior_row(web));
        assert!(shows_platforms_row(true));
        assert!(!shows_platforms_row(false));

        assert!(shows_system_section("behavior", web));
        assert!(!shows_system_section("behavior", self_hosted));
        assert!(shows_system_section(
            "behavior",
            Env {
                self_hosted: true,
                electron: true,
                ..web
            }
        ));
        assert!(!shows_system_section("language", electron_windows));

        assert!(shows_system_tray_row(electron_windows));
        assert!(!shows_system_tray_row(android));
        assert!(shows_taskbar_media_buttons_row(electron_windows));
        assert!(!shows_taskbar_media_buttons_row(Env {
            electron: true,
            ..web
        }));
        assert!(shows_check_for_updates_row(web));
        assert!(!shows_check_for_updates_row(self_hosted));

        assert!(shows_ignore_system_haptics_row(android, true));
        assert!(!shows_ignore_system_haptics_row(android, false));
        assert!(!shows_ignore_system_haptics_row(ios, true));
        assert!(shows_pull_to_refresh_row(android));
        assert!(!shows_pull_to_refresh_row(ios));
        assert!(!shows_pull_to_refresh_row(web));
    }

    #[test]
    fn content_language_rows_need_the_local_api_backend() {
        let local = Env {
            supports_local_api: true,
            ..Env::default()
        };
        assert!(shows_content_language_rows(local, "local", false));
        assert!(shows_content_language_rows(local, "invidious", true));
        assert!(!shows_content_language_rows(local, "invidious", false));
        assert!(!shows_content_language_rows(Env::default(), "local", true));
        assert!(shows_avoid_translation_languages_row(
            local,
            "local",
            false,
            "watch_only"
        ));
        assert!(!shows_avoid_translation_languages_row(
            local, "local", false, "disabled"
        ));
    }

    #[test]
    fn option_value_tables_match_the_source() {
        assert_eq!(
            STARTUP_BEHAVIOR_VALUES.len(),
            STARTUP_BEHAVIOR_LABEL_KEYS.len()
        );
        assert_eq!(STARTUP_BEHAVIOR_VALUES[0], "loadAllTabs");
        assert_eq!(
            AVOID_TRANSLATION_VALUES,
            ["disabled", "watch_only", "entire_app"]
        );
        assert_eq!(AVOID_TRANSLATION_LANGUAGE_VALUES, ["all", "readable"]);
        assert_eq!(
            TRAY_SETTING_KEYS,
            ["useTrayIcon", "hideToTrayOnClose", "hideToTrayOnMinimize"]
        );
    }
}

//! Port of `src/appearanceSettings.js`: resolving the base theme and the
//! light/dark themes the System Default mode uses.
//!
//! The theme table mirrors `BUILTIN_BASE_THEMES` in `src/constants.js`
//! (not ported yet), reduced to the fields this module reads:
//! `classification`, and `fixedColors || fixedPalette` for
//! `FIXED_COLOR_BASE_THEMES`. Keep the two in sync. A theme value read
//! from settings can be anything, so values arrive as `Option<&str>`:
//! `None` is a non-string, which never matches a theme.

/// Whether a theme is a light or a dark one, the `'light'` / `'dark'`
/// strings of the JavaScript original.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemeClassification {
    Light,
    Dark,
}

/// A custom theme, as far as this module reads one: its `id`, which the
/// theme value names as `custom:<id>`, and its `isDark`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CustomTheme {
    pub id: String,
    pub is_dark: bool,
}

/// The `systemLightTheme` and `systemDarkTheme` settings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SystemThemeSettings {
    pub system_light_theme: Option<String>,
    pub system_dark_theme: Option<String>,
}

/// Every built-in base theme: value, classification, and whether its
/// colors are fixed. `BUILTIN_BASE_THEME_VALUES`, `LIGHT_BASE_THEMES`,
/// `DARK_BASE_THEMES` and `FIXED_COLOR_BASE_THEMES` in
/// `src/constants.js` all derive from this table.
static BUILTIN_BASE_THEMES: &[(&str, Option<ThemeClassification>, bool)] = &[
    ("system", None, false),
    ("light", Some(ThemeClassification::Light), false),
    ("dark", Some(ThemeClassification::Dark), false),
    ("black", Some(ThemeClassification::Dark), false),
    ("openTubeXLight", Some(ThemeClassification::Light), true),
    ("openTubeXDark", Some(ThemeClassification::Dark), true),
    ("dynamic", None, true),
    ("materialLight", Some(ThemeClassification::Light), true),
    ("materialDark", Some(ThemeClassification::Dark), true),
    ("materialBlack", Some(ThemeClassification::Dark), true),
    ("nordic", Some(ThemeClassification::Dark), false),
    ("pastelPink", Some(ThemeClassification::Light), false),
    ("catppuccinFrappe", Some(ThemeClassification::Dark), false),
    ("catppuccinLatte", Some(ThemeClassification::Light), false),
    (
        "catppuccinMacchiato",
        Some(ThemeClassification::Dark),
        false,
    ),
    ("catppuccinMocha", Some(ThemeClassification::Dark), false),
    ("dracula", Some(ThemeClassification::Dark), false),
    ("everforestDarkHard", Some(ThemeClassification::Dark), false),
    (
        "everforestDarkMedium",
        Some(ThemeClassification::Dark),
        false,
    ),
    ("everforestDarkLow", Some(ThemeClassification::Dark), false),
    (
        "everforestLightHard",
        Some(ThemeClassification::Light),
        false,
    ),
    (
        "everforestLightMedium",
        Some(ThemeClassification::Light),
        false,
    ),
    (
        "everforestLightLow",
        Some(ThemeClassification::Light),
        false,
    ),
    ("gruvboxDark", Some(ThemeClassification::Dark), false),
    ("gruvboxLight", Some(ThemeClassification::Light), false),
    ("solarizedDark", Some(ThemeClassification::Dark), false),
    ("solarizedLight", Some(ThemeClassification::Light), false),
    ("tokyoNightNight", Some(ThemeClassification::Dark), true),
    ("tokyoNightStorm", Some(ThemeClassification::Dark), true),
    ("tokyoNightMoon", Some(ThemeClassification::Dark), true),
    ("tokyoNightDay", Some(ThemeClassification::Light), true),
    ("rosePine", Some(ThemeClassification::Dark), true),
    ("rosePineMoon", Some(ThemeClassification::Dark), true),
    ("rosePineDawn", Some(ThemeClassification::Light), true),
    ("kanagawaWave", Some(ThemeClassification::Dark), true),
    ("kanagawaDragon", Some(ThemeClassification::Dark), true),
    ("kanagawaLotus", Some(ThemeClassification::Light), true),
    ("ayuDark", Some(ThemeClassification::Dark), true),
    ("ayuMirage", Some(ThemeClassification::Dark), true),
    ("ayuLight", Some(ThemeClassification::Light), true),
    ("oneDark", Some(ThemeClassification::Dark), true),
    ("carbonfox", Some(ThemeClassification::Dark), true),
];

/// The themes the System Default mode uses until the user picks others:
/// `DEFAULT_SYSTEM_THEMES` in `src/constants.js`.
fn default_system_theme(classification: ThemeClassification) -> &'static str {
    match classification {
        ThemeClassification::Light => "openTubeXLight",
        ThemeClassification::Dark => "openTubeXDark",
    }
}

fn builtin_theme(
    value: &str,
) -> Option<&'static (&'static str, Option<ThemeClassification>, bool)> {
    BUILTIN_BASE_THEMES
        .iter()
        .find(|(theme, _, _)| *theme == value)
}

fn custom_theme<'a>(value: &str, custom_themes: &'a [CustomTheme]) -> Option<&'a CustomTheme> {
    custom_themes
        .iter()
        .find(|theme| value.strip_prefix("custom:") == Some(theme.id.as_str()))
}

/// Port of `isCustomThemeValue` in `src/customTheme.js`.
fn is_custom_theme_value(value: Option<&str>) -> bool {
    value == Some("custom") || value.is_some_and(|value| value.starts_with("custom:"))
}

/// Whether the theme keeps its own colors instead of following the
/// selected main and secondary colors.
pub fn has_fixed_theme_colors(theme: Option<&str>) -> bool {
    theme.is_some_and(|theme| builtin_theme(theme).is_some_and(|(_, _, fixed)| *fixed))
        || is_custom_theme_value(theme)
}

/// Whether the theme is a light or a dark one, or `None` when it is
/// neither (System Default, Dynamic colors, an unknown value).
pub fn get_theme_classification(
    value: Option<&str>,
    custom_themes: &[CustomTheme],
) -> Option<ThemeClassification> {
    let value = value?;
    if let Some((_, classification, _)) = builtin_theme(value) {
        if classification.is_some() {
            return *classification;
        }
    }
    custom_theme(value, custom_themes).map(|theme| {
        if theme.is_dark {
            ThemeClassification::Dark
        } else {
            ThemeClassification::Light
        }
    })
}

/// The base theme to use: `value` when it names a built-in or an
/// available custom theme, `fallback` otherwise. With
/// `allow_system` false, System Default also falls back.
pub fn resolve_base_theme<'a>(
    value: Option<&'a str>,
    fallback: &'a str,
    custom_themes: &[CustomTheme],
    allow_system: bool,
) -> &'a str {
    let Some(value) = value else {
        return fallback;
    };
    if !allow_system && value == "system" {
        return fallback;
    }
    if builtin_theme(value).is_some() || custom_theme(value, custom_themes).is_some() {
        value
    } else {
        fallback
    }
}

/// The `basedOn` a custom theme editor starts from: `based_on`
/// when it still names a built-in theme, `dark`/`light` by the
/// theme's own `isDark` otherwise, so a theme based on a removed
/// built-in (Hot Pink) edits from dark and keeps its colors.
/// Port of the `basedOn` half of `toEditableCustomTheme`.
pub fn to_editable_based_on(based_on: Option<&str>, is_dark: bool) -> &str {
    resolve_base_theme(based_on, if is_dark { "dark" } else { "light" }, &[], true)
}

/// The theme the System Default mode uses for `classification`:
/// `value` when it is a theme of that classification, the default
/// theme for it otherwise.
pub fn resolve_system_theme<'a>(
    value: Option<&'a str>,
    classification: ThemeClassification,
    custom_themes: &[CustomTheme],
) -> &'a str {
    match value {
        Some(value)
            if get_theme_classification(Some(value), custom_themes) == Some(classification) =>
        {
            value
        }
        _ => default_system_theme(classification),
    }
}

/// Both System Default themes, repaired the same way.
pub fn resolve_system_theme_settings(
    settings: &SystemThemeSettings,
    custom_themes: &[CustomTheme],
) -> SystemThemeSettings {
    SystemThemeSettings {
        system_light_theme: Some(
            resolve_system_theme(
                settings.system_light_theme.as_deref(),
                ThemeClassification::Light,
                custom_themes,
            )
            .to_string(),
        ),
        system_dark_theme: Some(
            resolve_system_theme(
                settings.system_dark_theme.as_deref(),
                ThemeClassification::Dark,
                custom_themes,
            )
            .to_string(),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::ThemeClassification::*;
    use super::*;

    // Mirrors tests/unit/appearance-settings.test.mjs.
    #[test]
    fn palette_themes_survive_setting_repair_and_work_as_system_theme_choices() {
        for (theme, classification) in [("tokyoNightDay", Light), ("catppuccinMacchiato", Dark)] {
            assert_eq!(resolve_base_theme(Some(theme), "system", &[], true), theme);
            assert_eq!(
                get_theme_classification(Some(theme), &[]),
                Some(classification)
            );
            assert_eq!(
                resolve_system_theme(Some(theme), classification, &[]),
                theme
            );
            assert_eq!(
                has_fixed_theme_colors(Some(theme)),
                theme != "catppuccinMacchiato"
            );
        }
    }

    #[test]
    fn invalid_appearance_choices_fall_back_to_their_defaults() {
        assert_eq!(
            resolve_base_theme(Some("missing"), "system", &[], true),
            "system"
        );
        assert_eq!(
            resolve_base_theme(Some("system"), "light", &[], false),
            "light"
        );
        assert_eq!(
            resolve_base_theme(Some("missing"), "dark", &[], false),
            "dark"
        );
        assert_eq!(
            resolve_system_theme(Some("solarizedDark"), Light, &[]),
            "openTubeXLight"
        );
        assert_eq!(
            resolve_system_theme(Some("missing"), Dark, &[]),
            "openTubeXDark"
        );
    }

    #[test]
    fn built_in_and_available_custom_appearance_choices_are_retained() {
        assert_eq!(
            resolve_base_theme(Some("solarizedDark"), "system", &[], true),
            "solarizedDark"
        );
        let custom = [CustomTheme {
            id: "paper".to_string(),
            is_dark: false,
        }];
        assert_eq!(
            resolve_base_theme(Some("custom:paper"), "system", &custom, true),
            "custom:paper"
        );
    }

    #[test]
    fn custom_themes_classify_by_is_dark_and_have_fixed_colors() {
        let custom = [
            CustomTheme {
                id: "paper".to_string(),
                is_dark: false,
            },
            CustomTheme {
                id: "ink".to_string(),
                is_dark: true,
            },
        ];
        assert_eq!(
            get_theme_classification(Some("custom:paper"), &custom),
            Some(Light)
        );
        assert_eq!(
            get_theme_classification(Some("custom:ink"), &custom),
            Some(Dark)
        );
        assert_eq!(get_theme_classification(Some("custom:gone"), &custom), None);
        assert_eq!(get_theme_classification(Some("system"), &custom), None);
        assert_eq!(get_theme_classification(Some("dynamic"), &custom), None);
        assert_eq!(get_theme_classification(None, &custom), None);
        assert!(has_fixed_theme_colors(Some("custom")));
        assert!(has_fixed_theme_colors(Some("custom:gone")));
        assert!(has_fixed_theme_colors(Some("openTubeXDark")));
        assert!(!has_fixed_theme_colors(Some("nordic")));
        assert!(!has_fixed_theme_colors(None));
        assert_eq!(
            resolve_base_theme(Some("custom:gone"), "system", &custom, true),
            "system"
        );
        assert_eq!(resolve_base_theme(None, "system", &custom, true), "system");
    }

    #[test]
    fn removed_hot_pink_falls_back_and_edits_from_dark() {
        // Saved Hot Pink selections are no longer a built-in, so
        // repair resolves them to the caller's fallback.
        assert_eq!(
            resolve_base_theme(Some("hotPink"), "dark", &[], true),
            "dark"
        );
        assert_eq!(get_theme_classification(Some("hotPink"), &[]), None);
        assert!(!has_fixed_theme_colors(Some("hotPink")));
        // A custom theme based on Hot Pink edits from dark.
        assert_eq!(to_editable_based_on(Some("hotPink"), true), "dark");
        assert_eq!(to_editable_based_on(Some("hotPink"), false), "light");
        assert_eq!(to_editable_based_on(Some("nordic"), true), "nordic");
        assert_eq!(to_editable_based_on(None, true), "dark");
    }

    #[test]
    fn system_theme_settings_repair_both_sides() {
        let settings = SystemThemeSettings {
            system_light_theme: Some("solarizedLight".to_string()),
            system_dark_theme: Some("solarizedLight".to_string()),
        };
        assert_eq!(
            resolve_system_theme_settings(&settings, &[]),
            SystemThemeSettings {
                system_light_theme: Some("solarizedLight".to_string()),
                system_dark_theme: Some("openTubeXDark".to_string()),
            }
        );
    }
}

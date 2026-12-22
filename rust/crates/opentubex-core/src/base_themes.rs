//! Port of `src/renderer/composables/baseThemes.js`.
//!
//! Caller boundary: Vue reactivity, the store, and i18n stay with the
//! caller, which passes the translated names (or the raw translation
//! table), the custom themes' `id`/`name` pairs, the current settings, and
//! the `getThemeClassification` result (`appearance_settings` port) in,
//! and performs the dispatches the returned actions name. The built-in
//! table mirrors `BUILTIN_BASE_THEMES` in `src/constants.js`, reduced to
//! value and translation key; keep the two in sync.

/// `BUILTIN_BASE_THEME_VALUES` with `BUILTIN_BASE_THEME_TRANSLATION_KEYS`.
pub const BUILTIN_BASE_THEMES: &[(&str, &str)] = &[
    ("system", "System Default"),
    ("light", "Light"),
    ("dark", "Dark"),
    ("black", "Black"),
    ("openTubeXLight", "Tally Light"),
    ("openTubeXDark", "Tally Dark"),
    ("dynamic", "Dynamic colors"),
    ("materialLight", "Material Light"),
    ("materialDark", "Material Dark"),
    ("materialBlack", "Material Black"),
    ("nordic", "Nordic"),
    ("hotPink", "Hot Pink"),
    ("pastelPink", "Pastel Pink"),
    ("catppuccinFrappe", "Catppuccin Frappe"),
    ("catppuccinLatte", "Catppuccin Latte"),
    ("catppuccinMacchiato", "Catppuccin Macchiato"),
    ("catppuccinMocha", "Catppuccin Mocha"),
    ("dracula", "Dracula"),
    ("everforestDarkHard", "Everforest Dark Hard"),
    ("everforestDarkMedium", "Everforest Dark Medium"),
    ("everforestDarkLow", "Everforest Dark Low"),
    ("everforestLightHard", "Everforest Light Hard"),
    ("everforestLightMedium", "Everforest Light Medium"),
    ("everforestLightLow", "Everforest Light Low"),
    ("gruvboxDark", "Gruvbox Dark"),
    ("gruvboxLight", "Gruvbox Light"),
    ("solarizedDark", "Solarized Dark"),
    ("solarizedLight", "Solarized Light"),
    ("tokyoNightNight", "Tokyo Night Night"),
    ("tokyoNightStorm", "Tokyo Night Storm"),
    ("tokyoNightMoon", "Tokyo Night Moon"),
    ("tokyoNightDay", "Tokyo Night Day"),
    ("rosePine", "Rosé Pine"),
    ("rosePineMoon", "Rosé Pine Moon"),
    ("rosePineDawn", "Rosé Pine Dawn"),
    ("kanagawaWave", "Kanagawa Wave"),
    ("kanagawaDragon", "Kanagawa Dragon"),
    ("kanagawaLotus", "Kanagawa Lotus"),
    ("ayuDark", "Ayu Dark"),
    ("ayuMirage", "Ayu Mirage"),
    ("ayuLight", "Ayu Light"),
    ("oneDark", "One Dark"),
    ("carbonfox", "Carbonfox"),
];

/// `customThemeValue` from `src/customTheme.js`.
pub fn custom_theme_value(id: &str) -> String {
    format!("custom:{id}")
}

/// `isCustomThemeValue` from `src/customTheme.js`; `None` is a non-string.
pub fn is_custom_theme_value(value: Option<&str>) -> bool {
    value.is_some_and(|value| value == "custom" || value.starts_with("custom:"))
}

/// `useBaseThemeNames`: translated built-in names, falling back to the
/// translation key itself. `translations` is the caller's
/// `tm('Settings.Theme Settings.Base Theme')` table.
pub fn base_theme_names(include_system: bool, translations: &[(&str, &str)]) -> Vec<String> {
    let themes = if include_system {
        BUILTIN_BASE_THEMES
    } else {
        &BUILTIN_BASE_THEMES[1..]
    };
    themes
        .iter()
        .map(|(_, key)| {
            translations
                .iter()
                .find(|(name, _)| name == key)
                .map_or_else(
                    || (*key).to_string(),
                    |(_, translated)| (*translated).to_string(),
                )
        })
        .collect()
}

/// Group a theme select option; "Follow system" stays above the labeled groups.
pub fn base_theme_group(value: Option<&str>) -> &'static str {
    if value == Some("system") {
        "system"
    } else if is_custom_theme_value(value) {
        "custom"
    } else {
        "builtIn"
    }
}

/// One theme select option: its value and display name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BaseThemeOption {
    pub value: String,
    pub name: String,
}

/// `useBaseThemeOptions`' option list: built-ins in table order, then the
/// custom themes as `custom:<id>`. Keeps the Appearance and quick-settings
/// theme selectors in the same order.
pub fn base_theme_options(
    translations: &[(&str, &str)],
    custom_themes: &[(&str, &str)],
) -> Vec<BaseThemeOption> {
    let names = base_theme_names(true, translations);
    BUILTIN_BASE_THEMES
        .iter()
        .zip(names)
        .map(|((value, _), name)| BaseThemeOption {
            value: (*value).to_string(),
            name,
        })
        .chain(custom_themes.iter().map(|(id, name)| BaseThemeOption {
            value: custom_theme_value(id),
            name: (*name).to_string(),
        }))
        .collect()
}

/// Headings only help once custom themes exist: the group labels, or none.
pub fn base_theme_group_labels<'a>(
    has_custom_themes: bool,
    built_in_label: &'a str,
    custom_label: &'a str,
) -> Vec<(&'static str, &'a str)> {
    if has_custom_themes {
        vec![("builtIn", built_in_label), ("custom", custom_label)]
    } else {
        Vec::new()
    }
}

/// The display name of a theme value, or empty when it is not an option.
pub fn theme_name(options: &[BaseThemeOption], value: &str) -> String {
    options
        .iter()
        .find(|option| option.value == value)
        .map_or_else(String::new, |option| option.name.clone())
}

/// System default and Dynamic colors follow the system; every other theme
/// is either light or dark. `classification` is the caller's
/// `getThemeClassification` result, `None` for its `null`.
pub fn theme_mode(base_theme: &str, classification: Option<&str>) -> String {
    if base_theme == "system" || base_theme == "dynamic" {
        "system".to_string()
    } else {
        classification.unwrap_or("system").to_string()
    }
}

/// The light choice: the active theme in Light mode, else the remembered one.
pub fn light_theme<'a>(mode: &str, base_theme: &'a str, system_light_theme: &'a str) -> &'a str {
    if mode == "light" {
        base_theme
    } else {
        system_light_theme
    }
}

/// The dark choice: the active theme in Dark mode, else the remembered one.
pub fn dark_theme<'a>(mode: &str, base_theme: &'a str, system_dark_theme: &'a str) -> &'a str {
    if mode == "dark" {
        base_theme
    } else {
        system_dark_theme
    }
}

/// A mode tile's preview: `theme`, plus `dark_theme` for the system tile
/// and `dark` for the dark tile, as the original's preview objects.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ThemePreview {
    pub theme: String,
    pub dark_theme: Option<String>,
    pub dark: bool,
}

pub fn system_preview(base_theme: &str, light_theme: &str, dark_theme: &str) -> ThemePreview {
    if base_theme == "dynamic" {
        ThemePreview {
            theme: "dynamic".to_string(),
            dark_theme: Some("dynamic".to_string()),
            dark: false,
        }
    } else {
        ThemePreview {
            theme: light_theme.to_string(),
            dark_theme: Some(dark_theme.to_string()),
            dark: false,
        }
    }
}

/// One System/Light/Dark tile of the theme gallery.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModeTile {
    pub mode: &'static str,
    pub name: String,
    pub preview: ThemePreview,
}

pub fn mode_tiles(
    options: &[BaseThemeOption],
    base_theme: &str,
    light_theme: &str,
    dark_theme: &str,
) -> Vec<ModeTile> {
    vec![
        ModeTile {
            mode: "system",
            name: theme_name(options, "system"),
            preview: system_preview(base_theme, light_theme, dark_theme),
        },
        ModeTile {
            mode: "light",
            name: theme_name(options, "light"),
            preview: ThemePreview {
                theme: light_theme.to_string(),
                dark_theme: None,
                dark: false,
            },
        },
        ModeTile {
            mode: "dark",
            name: theme_name(options, "dark"),
            preview: ThemePreview {
                theme: dark_theme.to_string(),
                dark_theme: None,
                dark: true,
            },
        },
    ]
}

/// `rememberSingleTheme`: the dispatch that remembers a single light or
/// dark theme as the system choice, when it is not remembered already.
pub fn remember_single_theme_action<'a>(
    mode: &str,
    base_theme: &'a str,
    system_light_theme: &str,
    system_dark_theme: &str,
) -> Option<(&'static str, &'a str)> {
    if mode == "light" && system_light_theme != base_theme {
        Some(("updateSystemLightTheme", base_theme))
    } else if mode == "dark" && system_dark_theme != base_theme {
        Some(("updateSystemDarkTheme", base_theme))
    } else {
        None
    }
}

/// `selectMode`: the theme to dispatch as `updateBaseTheme` after
/// remembering the single theme, or `None` when already in that mode. Any
/// mode other than system/light selects the dark theme, as in the original.
pub fn select_mode_theme<'a>(
    next: &str,
    mode: &str,
    light_theme: &'a str,
    dark_theme: &'a str,
) -> Option<&'a str> {
    if next == mode {
        None
    } else if next == "system" {
        Some("system")
    } else if next == "light" {
        Some(light_theme)
    } else {
        Some(dark_theme)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_fall_back_to_the_translation_key() {
        let names = base_theme_names(true, &[("Light", "Hell")]);
        assert_eq!(names.len(), BUILTIN_BASE_THEMES.len());
        assert_eq!(names[0], "System Default");
        assert_eq!(names[1], "Hell");
        let without_system = base_theme_names(false, &[]);
        assert_eq!(without_system.len(), BUILTIN_BASE_THEMES.len() - 1);
        assert_eq!(without_system[0], "Light");
    }

    #[test]
    fn groups_system_custom_and_built_in() {
        assert_eq!(base_theme_group(Some("system")), "system");
        assert_eq!(base_theme_group(Some("custom")), "custom");
        assert_eq!(base_theme_group(Some("custom:abc")), "custom");
        assert_eq!(base_theme_group(Some("dark")), "builtIn");
        assert_eq!(base_theme_group(None), "builtIn");
    }

    #[test]
    fn options_put_custom_themes_last_and_labels_need_custom_themes() {
        let options = base_theme_options(&[], &[("abc", "Mine")]);
        assert_eq!(options.len(), BUILTIN_BASE_THEMES.len() + 1);
        assert_eq!(options[0].value, "system");
        assert_eq!(options.last().unwrap().value, "custom:abc");
        assert_eq!(theme_name(&options, "custom:abc"), "Mine");
        assert_eq!(theme_name(&options, "nope"), "");
        assert!(base_theme_group_labels(false, "Built-in", "Custom").is_empty());
        assert_eq!(
            base_theme_group_labels(true, "Built-in", "Custom"),
            vec![("builtIn", "Built-in"), ("custom", "Custom")]
        );
    }

    #[test]
    fn mode_follows_system_and_dynamic_else_classification() {
        assert_eq!(theme_mode("system", Some("dark")), "system");
        assert_eq!(theme_mode("dynamic", None), "system");
        assert_eq!(theme_mode("dark", Some("dark")), "dark");
        assert_eq!(theme_mode("custom:abc", Some("light")), "light");
        assert_eq!(theme_mode("unknown", None), "system");
        assert_eq!(light_theme("light", "pastelPink", "light"), "pastelPink");
        assert_eq!(light_theme("dark", "dark", "light"), "light");
        assert_eq!(dark_theme("dark", "black", "dark"), "black");
        assert_eq!(dark_theme("system", "system", "dark"), "dark");
    }

    #[test]
    fn tiles_and_mode_selection() {
        let options = base_theme_options(&[("System Default", "System")], &[]);
        let tiles = mode_tiles(&options, "dynamic", "light", "dark");
        assert_eq!(tiles[0].name, "System");
        assert_eq!(tiles[0].preview.theme, "dynamic");
        assert_eq!(tiles[0].preview.dark_theme.as_deref(), Some("dynamic"));
        assert_eq!(tiles[1].preview.theme, "light");
        assert!(tiles[2].preview.dark);
        let tiles = mode_tiles(&options, "dark", "light", "black");
        assert_eq!(tiles[0].preview.theme, "light");
        assert_eq!(tiles[0].preview.dark_theme.as_deref(), Some("black"));

        assert_eq!(
            remember_single_theme_action("light", "pastelPink", "light", "dark"),
            Some(("updateSystemLightTheme", "pastelPink"))
        );
        assert_eq!(
            remember_single_theme_action("light", "light", "light", "dark"),
            None
        );
        assert_eq!(
            remember_single_theme_action("dark", "black", "light", "dark"),
            Some(("updateSystemDarkTheme", "black"))
        );
        assert_eq!(
            remember_single_theme_action("system", "system", "light", "dark"),
            None
        );

        assert_eq!(select_mode_theme("dark", "dark", "light", "black"), None);
        assert_eq!(
            select_mode_theme("system", "dark", "light", "black"),
            Some("system")
        );
        assert_eq!(
            select_mode_theme("light", "dark", "light", "black"),
            Some("light")
        );
        assert_eq!(
            select_mode_theme("dark", "light", "light", "black"),
            Some("black")
        );
    }
}

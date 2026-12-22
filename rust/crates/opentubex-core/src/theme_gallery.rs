//! Port of `src/renderer/components/Settings/Appearance/ThemeGallery.vue`.
//!
//! Caller boundary: Vue state, the store, translations, theme
//! classification/grouping, custom-theme editing, accent presets, and
//! scroll handling stay with the caller, which passes their values in.
//! This module holds the gallery's mode, tab, section, color-control,
//! summary, and reset rules.

pub const THEME_SETTING_KEYS: &[&str] = &[
    "baseTheme",
    "systemLightTheme",
    "systemDarkTheme",
    "mainColor",
    "secColor",
    "materialSeedColor",
    "signalAccentColor",
];

pub const LIGHT_THEME_LABEL_KEY: &str = "Settings.Theme Settings.Light Theme";
pub const DARK_THEME_LABEL_KEY: &str = "Settings.Theme Settings.Dark Theme";
pub const MAIN_COLOR_LABEL_KEY: &str = "Settings.Theme Settings.Main Color Theme.Main Color Theme";
pub const SECONDARY_COLOR_LABEL_KEY: &str = "Settings.Theme Settings.Secondary Color Theme";
pub const MATERIAL_ACCENT_LABEL_KEY: &str = "Settings.Theme Settings.Material Accent Color";
pub const SIGNAL_ACCENT_LABEL_KEY: &str = "Settings.Theme Settings.Tally Accent Color";
pub const MATERIAL_WALLPAPER_LABEL_KEY: &str = "Settings.Theme Settings.Material Wallpaper Colors";
pub const MATERIAL_SYSTEM_LABEL_KEY: &str = "Settings.Theme Settings.Material System Accent Color";

/// The theme list shown in system mode starts on the system's side;
/// single-theme modes always show their own.
pub fn initial_editing(system_dark: bool) -> &'static str {
    if system_dark {
        "dark"
    } else {
        "light"
    }
}

/// Watching the mode: leaving system mode edits that side.
pub fn editing_after_mode_change<'a>(mode: &'a str, editing: &'a str) -> &'a str {
    if mode != "system" {
        mode
    } else {
        editing
    }
}

/// The selected theme of a side; dynamic colors select themselves.
pub fn selected_theme<'a>(
    base_theme: &str,
    id: &str,
    light_theme: &'a str,
    dark_theme: &'a str,
) -> &'a str {
    if base_theme == "dynamic" {
        "dynamic"
    } else if id == "light" {
        light_theme
    } else {
        dark_theme
    }
}

pub fn section_label_key(id: &str) -> &'static str {
    if id == "light" {
        LIGHT_THEME_LABEL_KEY
    } else {
        DARK_THEME_LABEL_KEY
    }
}

pub fn tab_icon(id: &str) -> &'static str {
    if id == "light" {
        "sun"
    } else {
        "moon"
    }
}

/// System mode offers both sides; a single mode only itself.
pub fn gallery_tabs(mode: &str) -> Vec<&'static str> {
    if mode == "system" {
        vec!["light", "dark"]
    } else if mode == "light" {
        vec!["light"]
    } else {
        vec!["dark"]
    }
}

/// The section being edited and the setting it writes.
pub fn section_id<'a>(mode: &'a str, editing: &'a str) -> &'a str {
    if mode == "system" {
        editing
    } else {
        mode
    }
}

pub fn section_setting_key(id: &str) -> &'static str {
    if id == "light" {
        "systemLightTheme"
    } else {
        "systemDarkTheme"
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ThemeGroup {
    pub id: String,
    pub label: String,
    pub options: Vec<(String, String)>,
}

/// Group the themes of one side in order. Dynamic colors have a light
/// and a dark variant, so both lists offer them; other themes belong
/// to the side the caller classified them as. Each entry is
/// `(value, name, classification, group id, group label)`.
pub fn section_groups(id: &str, themes: &[(&str, &str, &str, &str, &str)]) -> Vec<ThemeGroup> {
    let mut groups: Vec<ThemeGroup> = Vec::new();
    for (value, name, classification, group_id, group_label) in themes {
        if *value != "dynamic" && *classification != id {
            continue;
        }
        if groups.last().is_none_or(|group| group.id != *group_id) {
            groups.push(ThemeGroup {
                id: group_id.to_string(),
                label: group_label.to_string(),
                options: Vec::new(),
            });
        }
        groups
            .last_mut()
            .expect("group just pushed")
            .options
            .push((value.to_string(), name.to_string()));
    }
    groups
}

/// Switching tabs flips the edited side, only in system mode.
pub fn switched_editing(mode: &str, editing: &str) -> Option<&'static str> {
    if mode != "system" {
        return None;
    }
    Some(if editing == "light" { "dark" } else { "light" })
}

pub fn tab_focus_id(editing: &str) -> String {
    format!("theme-tab-{editing}")
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ThemeSelection {
    /// The side setting to write first, if any.
    pub side_setting: Option<&'static str>,
    /// The base theme to write after it.
    pub base_theme: String,
}

/// Selecting dynamic writes only the base theme; selecting a side's
/// theme writes that side, then `system` or the theme itself.
pub fn theme_selection(mode: &str, section: &str, value: &str) -> ThemeSelection {
    if value == "dynamic" {
        return ThemeSelection {
            side_setting: None,
            base_theme: value.to_string(),
        };
    }
    ThemeSelection {
        side_setting: Some(section_setting_key(section)),
        base_theme: if mode == "system" {
            "system".to_string()
        } else {
            value.to_string()
        },
    }
}

/// The themes whose colors apply: both sides in system mode.
pub fn active_themes<'a>(
    base_theme: &'a str,
    system_light: &'a str,
    system_dark: &'a str,
) -> Vec<&'a str> {
    if base_theme == "system" {
        vec![system_light, system_dark]
    } else {
        vec![base_theme]
    }
}

/// Material seed colors apply to material themes, except dynamic
/// colors where the platform already supplies them.
pub fn uses_material_seed_color(
    theme: &str,
    material_themes: &[&str],
    using_electron: bool,
    android_dynamic_supported: bool,
) -> bool {
    material_themes.contains(&theme)
        && !(theme == "dynamic" && (using_electron || android_dynamic_supported))
}

/// The color settings of the theme being edited.
pub fn color_control(
    uses_material: bool,
    is_signal: bool,
    has_fixed_colors: bool,
) -> Option<&'static str> {
    if uses_material {
        Some("material")
    } else if is_signal {
        Some("signal")
    } else if has_fixed_colors {
        None
    } else {
        Some("colors")
    }
}

/// The summary on the Appearance page: both sides in system mode
/// (unless dynamic), else the base theme alone. Each entry is
/// `(icon, theme value)`; the caller names the themes.
pub fn theme_summary<'a>(
    mode: &str,
    base_theme: &'a str,
    light_theme: &'a str,
    dark_theme: &'a str,
) -> Vec<(Option<&'static str>, &'a str)> {
    if mode == "system" && base_theme != "dynamic" {
        vec![(Some("sun"), light_theme), (Some("moon"), dark_theme)]
    } else {
        vec![(None, base_theme)]
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AccentSummary {
    pub color: String,
    /// A translation key for the system seed, else the preset or value.
    pub name: String,
    pub name_is_key: bool,
}

/// An accent summary row: the system seed names its source, a preset
/// color names the preset, anything else names itself. `presets` are
/// `(color, name)`; `preset_names` maps preset names to translations.
pub fn accent_summary(
    value: &str,
    material_system_seed: &str,
    system_accent: Option<&str>,
    fallback: &str,
    android_dynamic_supported: bool,
    presets: &[(&str, &str)],
    preset_names: &[(&str, &str)],
) -> AccentSummary {
    if value == material_system_seed {
        return AccentSummary {
            color: system_accent.unwrap_or(fallback).to_string(),
            name: if android_dynamic_supported {
                MATERIAL_WALLPAPER_LABEL_KEY.to_string()
            } else {
                MATERIAL_SYSTEM_LABEL_KEY.to_string()
            },
            name_is_key: true,
        };
    }
    let preset = presets
        .iter()
        .find(|(color, _)| *color == value.to_lowercase());
    let name = match preset {
        Some((_, preset_name)) => preset_names
            .iter()
            .find(|(name, _)| name == preset_name)
            .map(|(_, translated)| translated.to_string())
            .unwrap_or_else(|| preset_name.to_string()),
        None => value.to_string(),
    };
    AccentSummary {
        color: value.to_string(),
        name,
        name_is_key: false,
    }
}

/// A main/secondary color row: its swatch and translated name by
/// index, falling back to the value itself.
pub fn color_row<'a>(
    value: &'a str,
    color_values: &[&str],
    swatches: &[&'a str],
    names: &[Option<&'a str>],
) -> (Option<&'a str>, &'a str) {
    match color_values.iter().position(|color| *color == value) {
        Some(index) => (
            swatches.get(index).copied(),
            names.get(index).copied().flatten().unwrap_or(value),
        ),
        None => (None, value),
    }
}

/// Theme settings that differ from their defaults, in key order.
/// `current` and `defaults` are values in `THEME_SETTING_KEYS` order.
pub fn changed_theme_settings<'a>(current: &[&str], defaults: &[&str]) -> Vec<&'a str> {
    THEME_SETTING_KEYS
        .iter()
        .zip(current.iter().zip(defaults.iter()))
        .filter(|(_, (current, default))| current != default)
        .map(|(key, _)| *key)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn editing_follows_mode_and_system() {
        assert_eq!(initial_editing(true), "dark");
        assert_eq!(initial_editing(false), "light");
        assert_eq!(editing_after_mode_change("light", "dark"), "light");
        assert_eq!(editing_after_mode_change("system", "dark"), "dark");
        assert_eq!(gallery_tabs("system"), ["light", "dark"]);
        assert_eq!(gallery_tabs("dark"), ["dark"]);
        assert_eq!(switched_editing("system", "light"), Some("dark"));
        assert_eq!(switched_editing("light", "light"), None);
        assert_eq!(tab_focus_id("dark"), "theme-tab-dark");
        assert_eq!(tab_icon("light"), "sun");
        assert_eq!(section_label_key("dark"), DARK_THEME_LABEL_KEY);
    }

    #[test]
    fn sections_group_their_side_plus_dynamic() {
        let themes = [
            ("light", "Light", "light", "builtin", "Built-in"),
            ("dynamic", "Dynamic", "dark", "builtin", "Built-in"),
            ("dark", "Dark", "dark", "builtin", "Built-in"),
            ("custom1", "Mine", "light", "custom", "Custom"),
        ];
        let groups = section_groups("light", &themes);
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0].options.len(), 2);
        assert_eq!(groups[1].options[0].0, "custom1");
        assert_eq!(section_id("system", "dark"), "dark");
        assert_eq!(section_setting_key("light"), "systemLightTheme");
        assert_eq!(selected_theme("dynamic", "light", "a", "b"), "dynamic");
        assert_eq!(selected_theme("system", "dark", "a", "b"), "b");
    }

    #[test]
    fn selection_writes_side_then_base() {
        assert_eq!(
            theme_selection("system", "light", "nordic"),
            ThemeSelection {
                side_setting: Some("systemLightTheme"),
                base_theme: "system".to_string()
            }
        );
        assert_eq!(
            theme_selection("dark", "dark", "nordic").base_theme,
            "nordic"
        );
        assert_eq!(
            theme_selection("system", "light", "dynamic").side_setting,
            None
        );
        assert_eq!(active_themes("system", "a", "b"), ["a", "b"]);
        assert_eq!(active_themes("nordic", "a", "b"), ["nordic"]);
    }

    #[test]
    fn color_controls_and_summaries() {
        assert!(uses_material_seed_color(
            "materialDark",
            &["materialDark"],
            false,
            false
        ));
        assert!(!uses_material_seed_color(
            "dynamic",
            &["dynamic"],
            true,
            false
        ));
        assert_eq!(color_control(true, true, true), Some("material"));
        assert_eq!(color_control(false, true, true), Some("signal"));
        assert_eq!(color_control(false, false, true), None);
        assert_eq!(color_control(false, false, false), Some("colors"));
        assert_eq!(theme_summary("system", "system", "a", "b").len(), 2);
        assert_eq!(
            theme_summary("system", "dynamic", "a", "b"),
            [(None, "dynamic")]
        );
        let system = accent_summary("system", "system", None, "#000", false, &[], &[]);
        assert_eq!(system.color, "#000");
        assert!(system.name_is_key);
        let preset = accent_summary(
            "#FF0000",
            "system",
            None,
            "#000",
            false,
            &[("#ff0000", "red")],
            &[("red", "Red")],
        );
        assert_eq!(preset.name, "Red");
        assert_eq!(
            color_row("red", &["red"], &["#f00"], &[None]),
            (Some("#f00"), "red")
        );
        assert_eq!(
            changed_theme_settings(
                &["nordic", "a", "b", "c", "d", "e", "f"],
                &["system", "a", "b", "c", "d", "e", "f"]
            ),
            ["baseTheme"]
        );
    }
}

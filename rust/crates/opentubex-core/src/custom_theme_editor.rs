//! Port of `src/renderer/components/CustomThemeEditor/CustomThemeEditor.vue`.
//!
//! Caller boundary: Vue reactivity, the store, DOM previewing, file and
//! clipboard access, and the imported custom-theme color/blur tables stay
//! with the caller, which passes their keys and values in as plain data.

pub const CUSTOM_THEME_DISCUSSION_URL: &str =
    "https://github.com/OpenTubeX/OpenTubeX/discussions/new";
pub const MAIN_COLOR_KEYS: [&str; 6] = [
    "primary",
    "primaryHover",
    "primaryActive",
    "textWithPrimary",
    "selectionBackground",
    "selectionText",
];
pub const SECONDARY_COLOR_KEYS: [&str; 6] = [
    "accent",
    "accentHover",
    "accentActive",
    "accentLight",
    "textWithAccent",
    "link",
];
/// Drag-time color previews flush after this delay.
pub const COLOR_PREVIEW_DELAY_MS: u64 = 32;
pub const FALLBACK_BASE_THEME: &str = "dark";
pub const FALLBACK_READ_COLOR: &str = "#000000";

pub fn is_main_color_key(key: &str) -> bool {
    MAIN_COLOR_KEYS.contains(&key)
}

pub fn is_secondary_color_key(key: &str) -> bool {
    SECONDARY_COLOR_KEYS.contains(&key)
}

/// `hasChanges`: a theme that was never saved always counts as changed.
pub fn has_changes(saved_theme_exists: bool, themes_match: bool) -> bool {
    !saved_theme_exists || !themes_match
}

pub fn is_saved_theme<'a>(saved_ids: impl IntoIterator<Item = &'a str>, draft_id: &str) -> bool {
    saved_ids.into_iter().any(|id| id == draft_id)
}

pub fn is_using_theme_source_colors(
    has_source_colors: bool,
    editable_colors_match_source: bool,
    blurs_all_zero: bool,
) -> bool {
    has_source_colors && editable_colors_match_source && blurs_all_zero
}

pub fn blurs_all_zero(values: &[f64]) -> bool {
    values.iter().all(|value| *value == 0.0)
}

/// `blursMatch` / `colorsMatch`: every listed key must hold the same value
/// on both sides; a key missing on both sides also matches, as in JS where
/// both lookups are `undefined`.
pub fn entries_match<'a>(
    keys: &[&str],
    first: &[(&str, &'a str)],
    second: &[(&str, &'a str)],
) -> bool {
    let lookup = |entries: &[(&str, &'a str)], key: &str| -> Option<&'a str> {
        entries
            .iter()
            .find(|(entry_key, _)| *entry_key == key)
            .map(|(_, value)| *value)
    };
    keys.iter()
        .all(|key| lookup(first, key) == lookup(second, key))
}

/// `getBlurValue`: `None` for a key with no blur property.
pub fn get_blur_value(key: &str, blur_keys: &[&str], values: &[(&str, f64)]) -> Option<f64> {
    if !blur_keys.contains(&key) {
        return None;
    }
    values
        .iter()
        .find(|(entry_key, _)| *entry_key == key)
        .map(|(_, value)| *value)
}

/// `getOtherColors` keeps every editable key except the current one.
pub fn other_color_keys<'a>(editable_keys: &[&'a str], current_key: &str) -> Vec<&'a str> {
    editable_keys
        .iter()
        .copied()
        .filter(|key| *key != current_key)
        .collect()
}

/// `resolveSelectedTheme`: only `system` follows the color scheme.
pub fn resolve_selected_theme<'a>(
    theme: &'a str,
    prefers_dark: bool,
    system_dark_theme: &'a str,
    system_light_theme: &'a str,
) -> &'a str {
    if theme != "system" {
        theme
    } else if prefers_dark {
        system_dark_theme
    } else {
        system_light_theme
    }
}

/// A new theme copies the selected base theme when it is a builtin one and
/// falls back to dark otherwise.
pub fn base_theme_to_copy<'a>(selected_theme: &'a str, base_theme_values: &[&str]) -> &'a str {
    if base_theme_values.contains(&selected_theme) {
        selected_theme
    } else {
        FALLBACK_BASE_THEME
    }
}

/// `updateDarkTheme` writes this dataset value while previewing.
pub fn custom_theme_dataset_value(is_dark: bool) -> &'static str {
    if is_dark {
        "dark"
    } else {
        "light"
    }
}

/// Copying theme sources marks the draft dark unless the base is classified
/// light; a dynamic base follows the color scheme instead.
pub fn copied_theme_is_dark(based_on: &str, prefers_dark: bool, classification: &str) -> bool {
    if based_on == "dynamic" {
        prefers_dark
    } else {
        classification != "light"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn color_key_groups_are_disjoint() {
        assert!(is_main_color_key("primary"));
        assert!(!is_main_color_key("accent"));
        assert!(is_secondary_color_key("link"));
        assert!(!is_secondary_color_key("selectionText"));
        assert_eq!(
            other_color_keys(&["primary", "accent", "link"], "accent"),
            vec!["primary", "link"]
        );
    }

    #[test]
    fn change_detection() {
        assert!(has_changes(false, true));
        assert!(has_changes(true, false));
        assert!(!has_changes(true, true));
        assert!(is_saved_theme(["a", "b"], "b"));
        assert!(!is_saved_theme(["a"], "b"));
    }

    #[test]
    fn source_colors_need_match_and_zero_blurs() {
        assert!(is_using_theme_source_colors(true, true, true));
        assert!(!is_using_theme_source_colors(false, true, true));
        assert!(!is_using_theme_source_colors(true, false, true));
        assert!(!is_using_theme_source_colors(true, true, false));
        assert!(blurs_all_zero(&[0.0, 0.0]));
        assert!(!blurs_all_zero(&[0.0, 4.0]));
        assert!(blurs_all_zero(&[]));
    }

    #[test]
    fn entries_match_by_key() {
        let first = [("primary", "#111"), ("accent", "#222")];
        let second = [("accent", "#222"), ("primary", "#111")];
        assert!(entries_match(&["primary", "accent"], &first, &second));
        assert!(!entries_match(&["primary"], &first, &[("primary", "#999")]));
        // Missing on both sides matches; missing on one side does not.
        assert!(entries_match(&["link"], &first, &second));
        assert!(!entries_match(&["link"], &[("link", "#333")], &second));
        assert_eq!(
            get_blur_value("primary", &["primary"], &[("primary", 8.0)]),
            Some(8.0)
        );
        assert_eq!(get_blur_value("accent", &["primary"], &[]), None);
    }

    #[test]
    fn theme_resolution() {
        assert_eq!(
            resolve_selected_theme("dark", false, "sysDark", "sysLight"),
            "dark"
        );
        assert_eq!(
            resolve_selected_theme("system", true, "sysDark", "sysLight"),
            "sysDark"
        );
        assert_eq!(
            resolve_selected_theme("system", false, "sysDark", "sysLight"),
            "sysLight"
        );
        assert_eq!(base_theme_to_copy("light", &["dark", "light"]), "light");
        assert_eq!(base_theme_to_copy("custom:x", &["dark", "light"]), "dark");
        assert_eq!(custom_theme_dataset_value(true), "dark");
        assert_eq!(custom_theme_dataset_value(false), "light");
        assert!(copied_theme_is_dark("dynamic", true, "light"));
        assert!(!copied_theme_is_dark("dynamic", false, "dark"));
        assert!(copied_theme_is_dark("dark", false, "dark"));
        assert!(!copied_theme_is_dark("light", true, "light"));
    }
}

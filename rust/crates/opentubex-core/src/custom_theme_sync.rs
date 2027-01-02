//! Port of `src/renderer/helpers/customThemeSync.js`.
//!
//! Caller boundary: the store stays with the caller, which saves the edit
//! (`saveSyncSettingEdit`), resolves the system theme settings
//! (`appearance_settings` port), looks the deleted theme up in the current
//! custom themes, and dispatches the repairs named here in order. A repair
//! marked `requires_still_shown` is dispatched only if the deleted theme
//! is still the shown base theme when its turn comes, because another
//! profile can show while a repair saves.

/// `CUSTOM_THEMES_SYNC_KEY` from `src/customTheme.js`.
pub const CUSTOM_THEMES_SYNC_KEY: &str = "customThemes";

/// `customThemeValue` / `isCustomThemeValue` from `src/customTheme.js`.
pub fn custom_theme_value(id: &str) -> String {
    format!("custom:{id}")
}

pub fn is_custom_theme_value(value: &str) -> bool {
    value == "custom" || value.starts_with("custom:")
}

/// The `repairShownSetting` dispatches of `repairSystemThemeSettings`:
/// each system theme setting whose resolved value differs from the
/// current one, light first, as `Object.entries` orders them.
pub fn system_theme_repairs<'a>(
    current_light: &str,
    current_dark: &str,
    resolved_light: &'a str,
    resolved_dark: &'a str,
) -> Vec<(&'static str, &'a str)> {
    let mut repairs = Vec::new();
    if resolved_light != current_light {
        repairs.push(("systemLightTheme", resolved_light));
    }
    if resolved_dark != current_dark {
        repairs.push(("systemDarkTheme", resolved_dark));
    }
    repairs
}

/// The deleted theme, as far as the repair reads it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DeletedTheme<'a> {
    pub main_color: &'a str,
    pub secondary_color: &'a str,
    /// `basedOn`, `None` for its `null`/`undefined`.
    pub based_on: Option<&'a str>,
}

/// One `repairShownSetting` dispatch after a custom-theme edit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ThemeRepair<'a> {
    pub setting_id: &'static str,
    pub value: &'a str,
    /// Dispatch only while the deleted theme is still shown.
    pub requires_still_shown: bool,
}

/// The repairs `commitCustomThemesEdit` makes when the shown base theme
/// was deleted by the edit: none when it is not a custom theme or still
/// exists among the saved themes. The main color repair is unguarded,
/// the rest wait on the theme still being shown, as in the original.
pub fn deleted_theme_repairs<'a>(
    base_theme: &str,
    saved_theme_ids: &[&str],
    deleted_theme: Option<DeletedTheme<'a>>,
) -> Vec<ThemeRepair<'a>> {
    if !is_custom_theme_value(base_theme)
        || saved_theme_ids
            .iter()
            .any(|id| custom_theme_value(id) == base_theme)
    {
        return Vec::new();
    }
    let mut repairs = Vec::new();
    if let Some(deleted) = deleted_theme {
        repairs.push(ThemeRepair {
            setting_id: "mainColor",
            value: deleted.main_color,
            requires_still_shown: false,
        });
        repairs.push(ThemeRepair {
            setting_id: "secColor",
            value: deleted.secondary_color,
            requires_still_shown: true,
        });
    }
    repairs.push(ThemeRepair {
        setting_id: "baseTheme",
        // A removed built-in base (Hot Pink) repairs to System
        // Default, like `resolveBaseTheme(basedOn, 'system')`.
        value: match deleted_theme.and_then(|deleted| deleted.based_on) {
            Some("hotPink") | None => "system",
            Some(based_on) => based_on,
        },
        requires_still_shown: true,
    });
    repairs
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn system_theme_repairs_only_changed_settings() {
        assert_eq!(
            system_theme_repairs("light", "dark", "openTubeXLight", "dark"),
            vec![("systemLightTheme", "openTubeXLight")]
        );
        assert_eq!(
            system_theme_repairs("light", "dark", "light", "black"),
            vec![("systemDarkTheme", "black")]
        );
        assert!(system_theme_repairs("light", "dark", "light", "dark").is_empty());
    }

    #[test]
    fn no_repairs_when_the_shown_theme_survives_or_is_built_in() {
        let deleted = Some(DeletedTheme {
            main_color: "#111111",
            secondary_color: "#222222",
            based_on: Some("dark"),
        });
        assert!(deleted_theme_repairs("custom:abc", &["abc"], deleted).is_empty());
        assert!(deleted_theme_repairs("dark", &[], deleted).is_empty());
        assert!(deleted_theme_repairs("system", &[], None).is_empty());
    }

    #[test]
    fn deleted_shown_theme_repairs_colors_then_base_theme() {
        let repairs = deleted_theme_repairs(
            "custom:abc",
            &["other"],
            Some(DeletedTheme {
                main_color: "#111111",
                secondary_color: "#222222",
                based_on: Some("dark"),
            }),
        );
        assert_eq!(
            repairs,
            vec![
                ThemeRepair {
                    setting_id: "mainColor",
                    value: "#111111",
                    requires_still_shown: false,
                },
                ThemeRepair {
                    setting_id: "secColor",
                    value: "#222222",
                    requires_still_shown: true,
                },
                ThemeRepair {
                    setting_id: "baseTheme",
                    value: "dark",
                    requires_still_shown: true,
                },
            ]
        );
    }

    #[test]
    fn unknown_deleted_theme_falls_back_to_system() {
        let repairs = deleted_theme_repairs("custom:abc", &[], None);
        assert_eq!(
            repairs,
            vec![ThemeRepair {
                setting_id: "baseTheme",
                value: "system",
                requires_still_shown: true,
            }]
        );
        let repairs = deleted_theme_repairs(
            "custom",
            &[],
            Some(DeletedTheme {
                main_color: "#111111",
                secondary_color: "#222222",
                based_on: None,
            }),
        );
        assert_eq!(repairs.last().unwrap().value, "system");
    }
}

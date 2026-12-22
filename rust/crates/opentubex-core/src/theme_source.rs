//! Port of `src/main/themeSource.js`.
//!
//! Caller boundary: Electron's `nativeTheme`, reading settings, loading
//! custom themes, the system accent color, and computing a material color
//! scheme stay with the caller. This module keeps the pure slice: which
//! native theme source a base theme maps to, how the windows' shown themes
//! combine, the stale-request guard, and the new-window background choice
//! given the caller's resolved inputs.
//!
//! No JS test covers this module, so the tests below follow the source
//! branches directly.

/// `MATERIAL_SYSTEM_SEED` from `src/materialThemeConstants.js`.
pub const MATERIAL_SYSTEM_SEED: &str = "system";

/// Electron's `nativeTheme.themeSource` values.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThemeSource {
    Light,
    Dark,
    System,
}

impl ThemeSource {
    pub fn as_str(self) -> &'static str {
        match self {
            ThemeSource::Light => "light",
            ThemeSource::Dark => "dark",
            ThemeSource::System => "system",
        }
    }
}

/// A `baseTheme` setting value: the original only trusts strings.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BaseThemeValue {
    Text(String),
    NonString,
}

impl BaseThemeValue {
    pub fn text(value: &str) -> Self {
        BaseThemeValue::Text(value.to_string())
    }
}

/// The native theme source one base theme follows. A custom theme follows
/// its own darkness (a missing custom theme counts as light); known light
/// and dark base themes map directly; anything else follows the system.
pub fn theme_source_of(
    base_theme: &BaseThemeValue,
    is_custom_theme: bool,
    custom_is_dark: Option<bool>,
    light_base_themes: &[&str],
    dark_base_themes: &[&str],
) -> ThemeSource {
    let BaseThemeValue::Text(base_theme) = base_theme else {
        return ThemeSource::System;
    };
    if is_custom_theme {
        return if custom_is_dark == Some(true) {
            ThemeSource::Dark
        } else {
            ThemeSource::Light
        };
    }
    if light_base_themes.contains(&base_theme.as_str()) {
        ThemeSource::Light
    } else if dark_base_themes.contains(&base_theme.as_str()) {
        ThemeSource::Dark
    } else {
        ThemeSource::System
    }
}

/// The base theme each window shows: its active profile's own one when the
/// profile sets it, else the saved one. Destroyed windows are skipped.
/// `profile_base_theme` is `Some` only when the profile settings object
/// actually has the `baseTheme` key.
pub fn shown_base_themes(
    windows: &[(bool, Option<BaseThemeValue>)],
    saved_base_theme: &BaseThemeValue,
) -> Vec<BaseThemeValue> {
    windows
        .iter()
        .filter(|(destroyed, _)| !destroyed)
        .map(|(_, profile)| profile.clone().unwrap_or_else(|| saved_base_theme.clone()))
        .collect()
}

/// Windows that show different sources keep following the system, so the
/// System theme still detects it. With no window shown, the saved theme's
/// source decides.
pub fn combined_theme_source(
    shown_sources: &[ThemeSource],
    saved_source: ThemeSource,
) -> ThemeSource {
    let sources = if shown_sources.is_empty() {
        &[saved_source][..]
    } else {
        shown_sources
    };
    if sources.iter().all(|source| *source == sources[0]) {
        sources[0]
    } else {
        ThemeSource::System
    }
}

/// A newer theme can have been applied while a custom one loaded; only the
/// latest request may set the native theme source.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ThemeSourceRequests {
    current: u64,
}

impl ThemeSourceRequests {
    pub fn begin(&mut self) -> u64 {
        self.current += 1;
        self.current
    }

    pub fn is_current(&self, request: u64) -> bool {
        request == self.current
    }
}

/// `applyBaseTheme` ignores a saved value that is not a string.
pub fn should_apply_saved_base_theme(saved_base_theme: &BaseThemeValue) -> bool {
    matches!(saved_base_theme, BaseThemeValue::Text(_))
}

/// The system classification a `system` base theme resolves through, and
/// the setting holding the user's pick for it.
pub fn system_classification(system_dark: bool) -> &'static str {
    if system_dark {
        "dark"
    } else {
        "light"
    }
}

pub fn system_theme_setting_key(system_dark: bool) -> &'static str {
    if system_dark {
        "systemDarkTheme"
    } else {
        "systemLightTheme"
    }
}

/// The background a new window shows until the renderer paints when nothing
/// better is found: the default system theme's background for the current
/// system classification. The caller supplies both defaults.
pub fn default_background<'a>(
    system_dark: bool,
    dark_default: &'a str,
    light_default: &'a str,
) -> &'a str {
    if system_dark {
        dark_default
    } else {
        light_default
    }
}

/// The seed color a material theme builds from: the dynamic theme and the
/// `system` seed follow the system accent color when there is one.
pub fn material_seed_color<'a>(
    theme: &str,
    seed: &'a str,
    system_accent: Option<&'a str>,
) -> &'a str {
    if theme == "dynamic" || seed == MATERIAL_SYSTEM_SEED {
        system_accent.unwrap_or(seed)
    } else {
        seed
    }
}

/// Resolved inputs for the new-window background choice. The caller resolves
/// a `system` theme first (see [`system_theme_setting_key`]), loads the
/// selected custom theme, and computes the material surface color.
#[derive(Clone, Copy, Debug, Default)]
pub struct WindowBackground<'a> {
    pub is_custom_theme: bool,
    pub custom_background: Option<&'a str>,
    pub is_material_theme: bool,
    /// `materialThemeMode` result: `black`, `dark`, or `light`.
    pub material_mode: Option<&'a str>,
    pub material_surface: Option<&'a str>,
    /// `BASE_THEME_BACKGROUND_COLORS[theme]`.
    pub base_background: Option<&'a str>,
    pub default_background: &'a str,
}

pub fn window_background(input: WindowBackground<'_>) -> String {
    if input.is_custom_theme {
        return input
            .custom_background
            .unwrap_or(input.default_background)
            .to_string();
    }
    if input.is_material_theme {
        if input.material_mode == Some("black") {
            return "#000000".to_string();
        }
        if let Some(surface) = input.material_surface {
            return surface.to_string();
        }
    }
    input
        .base_background
        .unwrap_or(input.default_background)
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIGHT: &[&str] = &["openTubeXLight"];
    const DARK: &[&str] = &["openTubeXDark"];

    #[test]
    fn theme_source_maps_each_kind() {
        assert_eq!(
            theme_source_of(&BaseThemeValue::NonString, false, None, LIGHT, DARK),
            ThemeSource::System
        );
        assert_eq!(
            theme_source_of(
                &BaseThemeValue::text("custom:abc"),
                true,
                Some(true),
                LIGHT,
                DARK
            ),
            ThemeSource::Dark
        );
        // A custom theme that no longer exists counts as light.
        assert_eq!(
            theme_source_of(&BaseThemeValue::text("custom:abc"), true, None, LIGHT, DARK),
            ThemeSource::Light
        );
        assert_eq!(
            theme_source_of(
                &BaseThemeValue::text("openTubeXLight"),
                false,
                None,
                LIGHT,
                DARK
            ),
            ThemeSource::Light
        );
        assert_eq!(
            theme_source_of(
                &BaseThemeValue::text("openTubeXDark"),
                false,
                None,
                LIGHT,
                DARK
            ),
            ThemeSource::Dark
        );
        assert_eq!(
            theme_source_of(&BaseThemeValue::text("system"), false, None, LIGHT, DARK),
            ThemeSource::System
        );
    }

    #[test]
    fn shown_themes_skip_destroyed_and_fall_back_to_saved() {
        let saved = BaseThemeValue::text("saved");
        let windows = [
            (false, Some(BaseThemeValue::text("profile"))),
            (true, Some(BaseThemeValue::text("gone"))),
            (false, None),
            (false, Some(BaseThemeValue::NonString)),
        ];
        assert_eq!(
            shown_base_themes(&windows, &saved),
            [
                BaseThemeValue::text("profile"),
                BaseThemeValue::text("saved"),
                BaseThemeValue::NonString,
            ]
        );
        assert!(should_apply_saved_base_theme(&saved));
        assert!(!should_apply_saved_base_theme(&BaseThemeValue::NonString));
    }

    #[test]
    fn mixed_windows_follow_the_system() {
        assert_eq!(
            combined_theme_source(&[ThemeSource::Dark, ThemeSource::Dark], ThemeSource::Light),
            ThemeSource::Dark
        );
        assert_eq!(
            combined_theme_source(&[ThemeSource::Dark, ThemeSource::Light], ThemeSource::Dark),
            ThemeSource::System
        );
        assert_eq!(
            combined_theme_source(&[], ThemeSource::Light),
            ThemeSource::Light
        );
    }

    #[test]
    fn only_the_latest_request_applies() {
        let mut requests = ThemeSourceRequests::default();
        let first = requests.begin();
        let second = requests.begin();
        assert!(!requests.is_current(first));
        assert!(requests.is_current(second));
    }

    #[test]
    fn system_theme_resolution_keys() {
        assert_eq!(system_classification(true), "dark");
        assert_eq!(system_theme_setting_key(true), "systemDarkTheme");
        assert_eq!(system_classification(false), "light");
        assert_eq!(system_theme_setting_key(false), "systemLightTheme");
        assert_eq!(default_background(true, "#111", "#eee"), "#111");
        assert_eq!(default_background(false, "#111", "#eee"), "#eee");
    }

    #[test]
    fn material_seed_follows_system_accent() {
        assert_eq!(material_seed_color("dynamic", "#123", Some("#abc")), "#abc");
        assert_eq!(material_seed_color("dynamic", "#123", None), "#123");
        assert_eq!(
            material_seed_color("materialDark", "system", Some("#abc")),
            "#abc"
        );
        assert_eq!(
            material_seed_color("materialDark", "#123", Some("#abc")),
            "#123"
        );
    }

    #[test]
    fn window_background_prefers_custom_then_material_then_base() {
        let base = WindowBackground {
            default_background: "#default",
            ..Default::default()
        };
        assert_eq!(
            window_background(WindowBackground {
                is_custom_theme: true,
                custom_background: Some("#custom"),
                base_background: Some("#base"),
                ..base
            }),
            "#custom"
        );
        assert_eq!(
            window_background(WindowBackground {
                is_custom_theme: true,
                ..base
            }),
            "#default"
        );
        assert_eq!(
            window_background(WindowBackground {
                is_material_theme: true,
                material_mode: Some("black"),
                material_surface: Some("#surface"),
                ..base
            }),
            "#000000"
        );
        assert_eq!(
            window_background(WindowBackground {
                is_material_theme: true,
                material_mode: Some("dark"),
                material_surface: Some("#surface"),
                base_background: Some("#base"),
                ..base
            }),
            "#surface"
        );
        assert_eq!(
            window_background(WindowBackground {
                base_background: Some("#base"),
                ..base
            }),
            "#base"
        );
        assert_eq!(window_background(base), "#default");
    }
}

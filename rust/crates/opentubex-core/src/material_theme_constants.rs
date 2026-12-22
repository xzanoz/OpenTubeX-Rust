//! Material theme constants and color helpers, ported from
//! `src/materialThemeConstants.js`.
//! The `normalizeSystemAccentColor` cases mirror
//! `tests/unit/dynamic-colors.test.mjs`, which imports them through
//! `src/materialTheme.js`; the other helpers have no direct unit test, so
//! their tests cover each branch of the source instead.
//!
//! Caller boundary: `None` stands for a stored value that is not a string.
//! [`material_state_color`] expects valid `#rrggbb` colors and an opacity
//! between 0 and 1, as its callers pass; other inputs are clamped instead
//! of reproducing the JavaScript bitwise overflow.

pub const DEFAULT_MATERIAL_SEED_COLOR: &str = "#6750a4";
pub const MATERIAL_THEME_VALUES: [&str; 4] =
    ["dynamic", "materialLight", "materialDark", "materialBlack"];
/// Seed value that makes the fixed Material variants follow the system palette.
pub const MATERIAL_SYSTEM_SEED: &str = "system";

fn is_hex(text: &str) -> bool {
    text.bytes().all(|byte| byte.is_ascii_hexdigit())
}

pub fn normalize_system_accent_color(value: Option<&str>) -> Option<String> {
    let value = value?;
    let hex = value.strip_prefix('#').unwrap_or(value);
    if !(hex.len() == 6 || hex.len() == 8) || !is_hex(hex) {
        return None;
    }
    if hex[6..].eq_ignore_ascii_case("00") && hex.len() == 8 {
        return None;
    }
    Some(format!("#{}", hex[..6].to_lowercase()))
}

pub fn normalize_material_seed_hex(value: Option<&str>) -> String {
    match value {
        Some(value) if value.len() == 7 && value.starts_with('#') && is_hex(&value[1..]) => {
            value.to_lowercase()
        }
        _ => DEFAULT_MATERIAL_SEED_COLOR.to_string(),
    }
}

pub fn normalize_material_seed_color(value: Option<&str>) -> String {
    match value {
        Some(MATERIAL_SYSTEM_SEED) => MATERIAL_SYSTEM_SEED.to_string(),
        value => normalize_material_seed_hex(value),
    }
}

pub fn material_theme_mode(theme: &str, system_dark: bool) -> &'static str {
    if theme == "materialBlack" {
        "black"
    } else if theme == "materialLight" {
        "light"
    } else if theme == "materialDark" || system_dark {
        "dark"
    } else {
        "light"
    }
}

pub const MATERIAL_COLOR_ROLES: [&str; 26] = [
    "primary",
    "onPrimary",
    "primaryContainer",
    "onPrimaryContainer",
    "secondary",
    "onSecondary",
    "secondaryContainer",
    "onSecondaryContainer",
    "tertiary",
    "onTertiary",
    "tertiaryContainer",
    "onTertiaryContainer",
    "surface",
    "surfaceContainerLowest",
    "surfaceContainerLow",
    "surfaceContainer",
    "surfaceContainerHigh",
    "surfaceContainerHighest",
    "onSurface",
    "onSurfaceVariant",
    "outline",
    "outlineVariant",
    "error",
    "onError",
    "errorContainer",
    "onErrorContainer",
];

pub fn material_color_property(role: &str) -> String {
    let mut property = "--md-sys-color-".to_string();
    for character in role.chars() {
        if character.is_ascii_uppercase() {
            property.push('-');
            property.push(character.to_ascii_lowercase());
        } else {
            property.push(character);
        }
    }
    property
}

fn parse_hex_color(hex: &str) -> u32 {
    u32::from_str_radix(hex.strip_prefix('#').unwrap_or(hex), 16).unwrap_or(0)
}

/// Material state layers use the matching on-color at 8% / 12% opacity.
pub fn material_state_color(base: &str, on_color: &str, opacity: f64) -> String {
    let first = parse_hex_color(base);
    let second = parse_hex_color(on_color);
    let blend = |shift: u32| {
        let blended = ((first >> shift) & 255) as f64 * (1.0 - opacity)
            + ((second >> shift) & 255) as f64 * opacity;
        // JavaScript `Math.round` rounds halves toward positive infinity.
        (blended + 0.5).floor().clamp(0.0, 255.0) as u32
    };
    format!("#{:02x}{:02x}{:02x}", blend(16), blend(8), blend(0))
}

/// A named seed color preset.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MaterialSeedPreset {
    pub name: &'static str,
    pub color: &'static str,
}

pub const MATERIAL_SEED_PRESETS: [MaterialSeedPreset; 8] = [
    MaterialSeedPreset {
        name: "Purple",
        color: DEFAULT_MATERIAL_SEED_COLOR,
    },
    MaterialSeedPreset {
        name: "Blue",
        color: "#4285f4",
    },
    MaterialSeedPreset {
        name: "Teal",
        color: "#006a6a",
    },
    MaterialSeedPreset {
        name: "Green",
        color: "#386a20",
    },
    MaterialSeedPreset {
        name: "Amber",
        color: "#ecaa2e",
    },
    MaterialSeedPreset {
        name: "Pink",
        color: "#ba416d",
    },
    MaterialSeedPreset {
        name: "Red",
        color: "#b3261e",
    },
    MaterialSeedPreset {
        name: "Indigo",
        color: "#3f51b5",
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_accent_colors_accept_windows_macos_and_linux_hex_formats() {
        for value in ["895AA2FF", "#895AA2FF", "895AA2", "#895AA2"] {
            assert_eq!(
                normalize_system_accent_color(Some(value)).as_deref(),
                Some("#895aa2")
            );
        }
        assert_eq!(
            normalize_system_accent_color(Some("000000ff")).as_deref(),
            Some("#000000")
        );
        for value in [
            None,
            Some(""),
            Some("red"),
            Some("#123"),
            Some("#12345gff"),
            Some("#1234560000"),
            Some("00000000"),
        ] {
            assert_eq!(normalize_system_accent_color(value), None);
        }
    }

    #[test]
    fn seed_colors_fall_back_to_the_default_except_the_system_seed() {
        assert_eq!(normalize_material_seed_hex(Some("#ABCDEF")), "#abcdef");
        assert_eq!(
            normalize_material_seed_hex(Some("abcdef")),
            DEFAULT_MATERIAL_SEED_COLOR
        );
        assert_eq!(
            normalize_material_seed_hex(None),
            DEFAULT_MATERIAL_SEED_COLOR
        );
        assert_eq!(
            normalize_material_seed_color(Some(MATERIAL_SYSTEM_SEED)),
            MATERIAL_SYSTEM_SEED
        );
        assert_eq!(
            normalize_material_seed_color(Some("#12345g")),
            DEFAULT_MATERIAL_SEED_COLOR
        );
    }

    #[test]
    fn theme_modes_follow_the_variant_then_the_system() {
        assert_eq!(material_theme_mode("materialBlack", false), "black");
        assert_eq!(material_theme_mode("materialLight", true), "light");
        assert_eq!(material_theme_mode("materialDark", false), "dark");
        assert_eq!(material_theme_mode("dynamic", true), "dark");
        assert_eq!(material_theme_mode("dynamic", false), "light");
    }

    #[test]
    fn color_properties_are_kebab_case_custom_properties() {
        assert_eq!(material_color_property("primary"), "--md-sys-color-primary");
        assert_eq!(
            material_color_property("surfaceContainerLowest"),
            "--md-sys-color-surface-container-lowest"
        );
        assert_eq!(
            material_color_property("onSurfaceVariant"),
            "--md-sys-color-on-surface-variant"
        );
    }

    #[test]
    fn state_colors_blend_toward_the_on_color() {
        assert_eq!(material_state_color("#000000", "#ffffff", 0.0), "#000000");
        assert_eq!(material_state_color("#000000", "#ffffff", 0.08), "#141414");
        assert_eq!(material_state_color("#000000", "#ffffff", 0.12), "#1f1f1f");
        assert_eq!(material_state_color("#6750a4", "#ffffff", 1.0), "#ffffff");
    }
}

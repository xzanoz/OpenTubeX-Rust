//! Signal theme values and accent color, ported from
//! `src/signalTheme.js`.
//!
//! Caller boundary: `None` stands for a stored value that is not a
//! string. The `system` seed imported from `materialThemeConstants.js`
//! is reproduced here so this file stands alone; it matches
//! `material_theme_constants::MATERIAL_SYSTEM_SEED`. Applying the theme
//! and persisting the accent stay with the caller. No JavaScript unit
//! test covers this module, so the tests below are derived from the
//! branches of the source.

/// Persisted IDs of the Tally themes, which use the website's Signal
/// design palette.
pub const SIGNAL_THEME_VALUES: [&str; 2] = ["openTubeXLight", "openTubeXDark"];

pub const DEFAULT_SIGNAL_ACCENT_COLOR: &str = "#f34132";

/// Seed value that makes the fixed Material variants follow the system
/// palette, from `materialThemeConstants.js`.
const MATERIAL_SYSTEM_SEED: &str = "system";

/// One accent color preset.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SignalAccentPreset {
    pub name: &'static str,
    pub color: &'static str,
}

pub const SIGNAL_ACCENT_PRESETS: [SignalAccentPreset; 8] = [
    SignalAccentPreset {
        name: "Red",
        color: DEFAULT_SIGNAL_ACCENT_COLOR,
    },
    SignalAccentPreset {
        name: "Orange",
        color: "#f97316",
    },
    SignalAccentPreset {
        name: "Amber",
        color: "#f59e0b",
    },
    SignalAccentPreset {
        name: "Green",
        color: "#22c55e",
    },
    SignalAccentPreset {
        name: "Teal",
        color: "#2ec4b6",
    },
    SignalAccentPreset {
        name: "Blue",
        color: "#3b82f6",
    },
    SignalAccentPreset {
        name: "Purple",
        color: "#8b5cf6",
    },
    SignalAccentPreset {
        name: "Pink",
        color: "#ec4899",
    },
];

/// The stored accent as a lowercase `#rrggbb` color, the `system` seed
/// unchanged, or the default red for anything else.
pub fn normalize_signal_accent_color(value: Option<&str>) -> String {
    match value {
        Some(MATERIAL_SYSTEM_SEED) => MATERIAL_SYSTEM_SEED.to_string(),
        Some(value)
            if value.len() == 7
                && value.starts_with('#')
                && value[1..].bytes().all(|byte| byte.is_ascii_hexdigit()) =>
        {
            value.to_lowercase()
        }
        _ => DEFAULT_SIGNAL_ACCENT_COLOR.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn system_seed_passes_through() {
        assert_eq!(normalize_signal_accent_color(Some("system")), "system");
    }

    #[test]
    fn hex_colors_are_lowercased() {
        assert_eq!(normalize_signal_accent_color(Some("#F97316")), "#f97316");
        assert_eq!(normalize_signal_accent_color(Some("#f34132")), "#f34132");
        assert_eq!(normalize_signal_accent_color(Some("#ABCDEF")), "#abcdef");
    }

    #[test]
    fn anything_else_falls_back_to_the_default() {
        for value in [
            None,
            Some(""),
            Some("red"),
            Some("f34132"),
            Some("#f3413"),
            Some("#f341320"),
            Some("#f3413g"),
            Some("# f34132"),
            Some("System"),
        ] {
            assert_eq!(
                normalize_signal_accent_color(value),
                DEFAULT_SIGNAL_ACCENT_COLOR,
                "{value:?}"
            );
        }
    }

    #[test]
    fn presets_start_with_the_default_red() {
        assert_eq!(SIGNAL_ACCENT_PRESETS.len(), 8);
        assert_eq!(SIGNAL_ACCENT_PRESETS[0].name, "Red");
        assert_eq!(SIGNAL_ACCENT_PRESETS[0].color, DEFAULT_SIGNAL_ACCENT_COLOR);
        for preset in SIGNAL_ACCENT_PRESETS {
            assert_eq!(
                normalize_signal_accent_color(Some(preset.color)),
                preset.color
            );
        }
    }
}

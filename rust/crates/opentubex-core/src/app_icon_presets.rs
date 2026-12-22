//! App icon presets, ported from `src/appIconPresets.js`.
//!
//! JavaScript builds the list from its foreground palette plus the
//! background colors and translation keys of the builtin base themes in
//! `src/constants.js`; here the resolved list is a table, in the same
//! order. Closely related contrast variants share a preset, so not every
//! base theme has one. Rendering the icons and switching the launcher
//! alias stay with the caller. The unit tests mirror the preset-shape
//! assertions of `tests/unit/app-icon-presets.test.mjs` (unique IDs, a
//! translation key and both colors on every preset but the default); the
//! generated-artwork assertions there belong to
//! `generate_app_icon_presets`.

/// One app icon preset. The default has no colors and no translation key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AppIconPreset {
    pub id: &'static str,
    pub foreground: Option<&'static str>,
    pub background: Option<&'static str>,
    pub translation_key: Option<&'static str>,
}

const fn preset(
    id: &'static str,
    foreground: &'static str,
    background: &'static str,
    translation_key: &'static str,
) -> AppIconPreset {
    AppIconPreset {
        id,
        foreground: Some(foreground),
        background: Some(background),
        translation_key: Some(translation_key),
    }
}

/// Every preset, the default first.
pub const APP_ICON_PRESETS: [AppIconPreset; 31] = [
    AppIconPreset {
        id: "default",
        foreground: None,
        background: None,
        translation_key: None,
    },
    preset("light", "#212121", "#f1f1f1", "Light"),
    preset("dark", "#ffffff", "#0f0f0f", "Dark"),
    preset("black", "#ffffff", "#000000", "Black"),
    preset("openTubeXLight", "#c4281c", "#f6f5f4", "Tally Light"),
    preset("openTubeXDark", "#ff5846", "#111111", "Tally Dark"),
    preset("nordic", "#88c0d0", "#2b2f3a", "Nordic"),
    preset("hotPink", "#000000", "#ff008a", "Hot Pink"),
    preset("pastelPink", "#9c4066", "#ffeadd", "Pastel Pink"),
    preset(
        "catppuccinFrappe",
        "#ca9ee6",
        "#303446",
        "Catppuccin Frappe",
    ),
    preset("catppuccinLatte", "#8839ef", "#eff1f5", "Catppuccin Latte"),
    preset(
        "catppuccinMacchiato",
        "#c6a0f6",
        "#24273a",
        "Catppuccin Macchiato",
    ),
    preset("catppuccinMocha", "#cba6f7", "#1e1e2e", "Catppuccin Mocha"),
    preset("dracula", "#bd93f9", "#282a36", "Dracula"),
    preset(
        "everforestDarkMedium",
        "#a7c080",
        "#2d353b",
        "Everforest Dark Medium",
    ),
    preset(
        "everforestLightMedium",
        "#5c6a45",
        "#fdf6e3",
        "Everforest Light Medium",
    ),
    preset("gruvboxDark", "#fabd2f", "#282828", "Gruvbox Dark"),
    preset("gruvboxLight", "#af3a03", "#fbf1c7", "Gruvbox Light"),
    preset("solarizedDark", "#2aa198", "#002B36", "Solarized Dark"),
    preset("solarizedLight", "#268bd2", "#fdf6e3", "Solarized Light"),
    preset("tokyoNightNight", "#7aa2f7", "#1a1b26", "Tokyo Night Night"),
    preset("tokyoNightDay", "#34548a", "#e1e2e7", "Tokyo Night Day"),
    preset("rosePine", "#ebbcba", "#191724", "Rosé Pine"),
    preset("rosePineDawn", "#907aa9", "#faf4ed", "Rosé Pine Dawn"),
    preset("kanagawaWave", "#dca561", "#1f1f28", "Kanagawa Wave"),
    preset("kanagawaLotus", "#624c83", "#f2ecbc", "Kanagawa Lotus"),
    preset("ayuDark", "#ffb454", "#0d1017", "Ayu Dark"),
    preset("ayuMirage", "#ffcc66", "#1f2430", "Ayu Mirage"),
    preset("ayuLight", "#a66a00", "#f8f9fa", "Ayu Light"),
    preset("oneDark", "#61afef", "#282c34", "One Dark"),
    preset("carbonfox", "#78a9ff", "#161616", "Carbonfox"),
];

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn every_preset_has_a_unique_id() {
        let ids: HashSet<_> = APP_ICON_PRESETS.iter().map(|preset| preset.id).collect();
        assert_eq!(ids.len(), APP_ICON_PRESETS.len());
    }

    #[test]
    fn only_the_default_lacks_colors_and_a_translation_key() {
        let (default, themes) = APP_ICON_PRESETS.split_first().unwrap();
        assert_eq!(default.id, "default");
        assert_eq!(default.foreground, None);
        assert_eq!(default.background, None);
        assert_eq!(default.translation_key, None);
        for preset in themes {
            assert!(preset.foreground.is_some(), "{}", preset.id);
            assert!(preset.background.is_some(), "{}", preset.id);
            assert!(preset.translation_key.is_some(), "{}", preset.id);
        }
    }
}

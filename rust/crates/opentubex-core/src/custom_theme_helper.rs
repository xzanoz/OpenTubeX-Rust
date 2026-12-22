//! Port of the pure logic of `src/renderer/helpers/customTheme.js`:
//! resolving a theme's classes/inline style, where its background comes
//! from, the document-apply plan, and the local-storage theme list
//! operations.
//!
//! Caller boundary: the DOM probe elements, `getComputedStyle`,
//! `matchMedia`, local storage, Electron IPC, normalizing themes
//! (`src/customTheme.js`), and computing dynamic Material styles and
//! backdrop blurs stay with the caller; their results arrive as
//! arguments in the original's order.

/// localStorage key for the web build's custom themes.
pub const STORAGE_KEY: &str = "opentubex-custom-theme";
pub const DEFAULT_SIGNAL_ACCENT_COLOR: &str = "#f34132";

const MATERIAL_THEME_VALUES: [&str; 4] =
    ["dynamic", "materialLight", "materialDark", "materialBlack"];
const SIGNAL_THEME_VALUES: [&str; 2] = ["openTubeXLight", "openTubeXDark"];
/// Fixed-palette themes (`PALETTE_BASE_THEMES` in `src/constants.js`):
/// they must not inherit selectable accent colors.
const PALETTE_BASE_THEMES: [&str; 15] = [
    "tokyoNightNight",
    "tokyoNightStorm",
    "tokyoNightMoon",
    "tokyoNightDay",
    "rosePine",
    "rosePineMoon",
    "rosePineDawn",
    "kanagawaWave",
    "kanagawaDragon",
    "kanagawaLotus",
    "ayuDark",
    "ayuMirage",
    "ayuLight",
    "oneDark",
    "carbonfox",
];

fn is_palette_base_theme(value: &str) -> bool {
    PALETTE_BASE_THEMES.contains(&value)
}

/// `isCustomThemeValue`: the bare `custom` or a `custom:<id>` value.
pub fn is_custom_theme_value(value: &str) -> bool {
    value == "custom" || value.starts_with("custom:")
}

/// `materialThemeMode` from `src/materialThemeConstants.js`.
pub fn material_theme_mode(theme: &str, system_dark: bool) -> &'static str {
    match theme {
        "materialBlack" => "black",
        "materialLight" => "light",
        "materialDark" => "dark",
        _ if system_dark => "dark",
        _ => "light",
    }
}

/// Resolve the Tally accent setting, following the system accent when
/// requested (`value === 'system'`) and available.
pub fn resolve_signal_accent_color<'a>(value: &'a str, system_accent: Option<&'a str>) -> &'a str {
    if value == "system" {
        system_accent.unwrap_or(DEFAULT_SIGNAL_ACCENT_COLOR)
    } else {
        value
    }
}

/// A normalized custom theme as far as appearance resolution reads it.
/// `colors` and `blurs` are `(property, value)` pairs in
/// `CUSTOM_THEME_COLORS` / `CUSTOM_THEME_BLURS` order, with blur values
/// already run through `customThemeBackdropBlur`; `accent_rgb` is
/// `hexColorToRgbComponents(colors.accent)`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CustomThemeAppearance {
    pub is_dark: bool,
    pub colors: Vec<(String, String)>,
    pub blurs: Vec<(String, String)>,
    pub accent_rgb: String,
}

/// The classes, custom theme mode, and inline properties that render a
/// theme, so the document and theme previews resolve it the same way.
/// Style pairs keep insertion order; a later pair wins in the DOM, as
/// assigning the same key twice does in JS.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ThemeAppearance {
    pub classes: Vec<String>,
    pub custom_theme_mode: Option<&'static str>,
    pub style: Vec<(String, String)>,
}

/// Inputs to [`theme_appearance`], mirroring `getThemeAppearance`'s
/// parameters plus the caller's resolved system accent and dynamic
/// style. `main_color`/`sec_color` are the raw settings (`''` is falsy
/// and falls back), `signal_accent` the raw setting, `dynamic_style`
/// the caller's `dynamicColorStyles(...)` pairs (read only for Material
/// themes), and `dark` the system preference.
#[derive(Clone, Copy, Debug)]
pub struct ThemeAppearanceInput<'a> {
    pub base_theme: &'a str,
    pub main_color: &'a str,
    pub sec_color: &'a str,
    pub custom_theme: Option<&'a CustomThemeAppearance>,
    pub signal_accent: &'a str,
    pub system_accent: Option<&'a str>,
    pub dynamic_style: &'a [(String, String)],
    pub dark: bool,
}

/// `getThemeAppearance`.
pub fn theme_appearance(input: &ThemeAppearanceInput<'_>) -> ThemeAppearance {
    let ThemeAppearanceInput {
        base_theme,
        main_color,
        sec_color,
        custom_theme,
        signal_accent,
        system_accent,
        dynamic_style,
        dark,
    } = *input;
    let dynamic = MATERIAL_THEME_VALUES.contains(&base_theme);
    let mode = material_theme_mode(base_theme, dark);
    let custom = is_custom_theme_value(base_theme);
    let theme_class: &str = if dynamic {
        if mode == "black" {
            "black"
        } else {
            mode
        }
    } else if custom {
        "custom"
    } else if base_theme.is_empty() {
        "system"
    } else {
        base_theme
    };
    let mut classes = vec![theme_class.to_owned()];
    if dynamic {
        classes.push("dynamicColors".to_owned());
    } else if !is_palette_base_theme(theme_class) {
        // Fixed palettes must not inherit selectable accent colors.
        let main = if main_color.is_empty() {
            "Red"
        } else {
            main_color
        };
        let sec = if sec_color.is_empty() {
            "Blue"
        } else {
            sec_color
        };
        classes.push(format!("main{main}"));
        classes.push(format!("sec{sec}"));
    }

    let mut style: Vec<(String, String)> = Vec::new();
    if custom {
        if let Some(theme) = custom_theme {
            style.extend(theme.colors.iter().cloned());
            style.extend(theme.blurs.iter().cloned());
            style.push(("--accent-color-rgb".to_owned(), theme.accent_rgb.clone()));
        }
    }
    // Tally themes derive every accent shade from this color in themes.css.
    if SIGNAL_THEME_VALUES.contains(&base_theme) {
        style.push((
            "--signal-accent".to_owned(),
            resolve_signal_accent_color(signal_accent, system_accent).to_owned(),
        ));
    }
    if dynamic {
        // Dynamic styles replace the whole object, discarding the above.
        style = dynamic_style.to_vec();
    }

    ThemeAppearance {
        classes,
        custom_theme_mode: match (custom, custom_theme) {
            (true, Some(theme)) => Some(if theme.is_dark { "dark" } else { "light" }),
            _ => None,
        },
        style,
    }
}

/// Every property `applyThemeToDocument` clears before setting the new
/// theme's, given the caller's color/blur/material property lists.
pub fn theme_style_properties(
    color_properties: &[String],
    blur_properties: &[String],
    material_properties: &[String],
) -> Vec<String> {
    let mut properties: Vec<String> = Vec::new();
    properties.extend(color_properties.iter().cloned());
    properties.extend(blur_properties.iter().cloned());
    properties.extend(material_properties.iter().cloned());
    properties.push("--accent-color-rgb".to_owned());
    properties.push("--signal-accent".to_owned());
    properties
}

/// What applying a theme to the document does, in order. The custom
/// theme editor previews colors on the body directly, so every theme
/// property is cleared before the new ones are set.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ApplyThemePlan {
    pub remove_classes: Vec<String>,
    pub add_classes: Vec<String>,
    pub system_theme: &'static str,
    /// `None` deletes `dataset.customTheme`.
    pub custom_theme_dataset: Option<&'static str>,
    pub clear_properties: Vec<String>,
    pub set_properties: Vec<(String, String)>,
}

pub fn apply_theme_plan(
    appearance: &ThemeAppearance,
    previously_applied_classes: &[String],
    clear_properties: Vec<String>,
    dark: bool,
) -> ApplyThemePlan {
    ApplyThemePlan {
        remove_classes: previously_applied_classes.to_vec(),
        add_classes: appearance.classes.clone(),
        system_theme: if dark { "dark" } else { "light" },
        custom_theme_dataset: appearance.custom_theme_mode,
        clear_properties,
        set_properties: appearance.style.clone(),
    }
}

/// Where `getThemeBackground` reads a theme's background from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ThemeBackgroundSource {
    /// A stored custom theme's `colors.background`, found by exact
    /// `custom:<id>` match.
    Custom(String),
    /// `dynamicThemeColors(palette, dark, black).background`.
    Dynamic { dark: bool, black: bool },
    /// A hidden probe span carrying this class; the caller reads its
    /// computed `--bg-color` and trims it.
    Probe { class: String },
}

/// `custom_themes` is `(id, background)` pairs in stored order; the
/// first exact match wins, as with `Array.prototype.find`.
pub fn theme_background_source(
    base_theme: &str,
    custom_themes: &[(String, String)],
    dark: bool,
) -> ThemeBackgroundSource {
    if let Some((_, background)) = custom_themes
        .iter()
        .find(|(id, _)| format!("custom:{id}") == base_theme)
    {
        return ThemeBackgroundSource::Custom(background.clone());
    }
    if MATERIAL_THEME_VALUES.contains(&base_theme) {
        let mode = material_theme_mode(base_theme, dark);
        return ThemeBackgroundSource::Dynamic {
            dark: mode != "light",
            black: mode == "black",
        };
    }
    ThemeBackgroundSource::Probe {
        class: base_theme.to_owned(),
    }
}

/// The probe `getThemePrimaryColor` builds: a hidden `themeScope` span
/// with the appearance classes, dataset, and inline style, whose
/// computed `color` (set to `var(--primary-color)`) the caller reads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PrimaryColorProbe {
    pub classes: Vec<String>,
    pub system_theme: &'static str,
    pub custom_theme_dataset: Option<&'static str>,
    pub style: Vec<(String, String)>,
    pub color: &'static str,
}

pub fn primary_color_probe(appearance: &ThemeAppearance, dark: bool) -> PrimaryColorProbe {
    let mut classes = vec!["themeScope".to_owned()];
    classes.extend(appearance.classes.iter().cloned());
    PrimaryColorProbe {
        classes,
        system_theme: if dark { "dark" } else { "light" },
        custom_theme_dataset: appearance.custom_theme_mode,
        style: appearance.style.clone(),
        color: "var(--primary-color)",
    }
}

/// Which backend a theme-list operation uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThemeStoreBackend {
    Electron,
    LocalStorage,
}

pub fn theme_store_backend(is_electron: bool) -> ThemeStoreBackend {
    if is_electron {
        ThemeStoreBackend::Electron
    } else {
        ThemeStoreBackend::LocalStorage
    }
}

/// `loadCustomThemes` on the web: nothing saved means an empty list;
/// otherwise the caller parses and normalizes the saved JSON.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoadThemesPlan<'a> {
    Empty,
    ParseSaved(&'a str),
}

pub fn load_themes_plan(saved: Option<&str>) -> LoadThemesPlan<'_> {
    match saved {
        None => LoadThemesPlan::Empty,
        Some(saved) => LoadThemesPlan::ParseSaved(saved),
    }
}

/// `saveCustomTheme` on the web: replace the theme with the same ID in
/// place, or append it. Themes are identified by the caller's ID
/// extraction; the list itself is opaque here.
pub fn upsert_theme<T: Clone>(themes: &[T], theme: T, id_of: impl Fn(&T) -> &str) -> Vec<T> {
    let mut next = themes.to_vec();
    match next
        .iter()
        .position(|existing| id_of(existing) == id_of(&theme))
    {
        Some(index) => next[index] = theme,
        None => next.push(theme),
    }
    next
}

/// `deleteCustomTheme` on the web: drop every theme with that ID.
pub fn delete_theme<T: Clone>(themes: &[T], id: &str, id_of: impl Fn(&T) -> &str) -> Vec<T> {
    themes
        .iter()
        .filter(|theme| id_of(theme) != id)
        .cloned()
        .collect()
}

/// Serializing the web list: `JSON.stringify(themes, null, 2)` is the
/// caller's job, but the storage key and indent are fixed here.
pub const STORAGE_JSON_INDENT: u32 = 2;

#[cfg(test)]
mod tests {
    use super::*;

    fn appearance(base: &str, dark: bool) -> ThemeAppearance {
        theme_appearance(&ThemeAppearanceInput {
            base_theme: base,
            main_color: "",
            sec_color: "",
            custom_theme: None,
            signal_accent: "#f34132",
            system_accent: None,
            dynamic_style: &[],
            dark,
        })
    }

    #[test]
    fn custom_theme_value_shapes() {
        assert!(is_custom_theme_value("custom"));
        assert!(is_custom_theme_value("custom:abc"));
        assert!(is_custom_theme_value("custom:"));
        assert!(!is_custom_theme_value("customx"));
        assert!(!is_custom_theme_value("dark"));
    }

    #[test]
    fn material_mode_matrix() {
        assert_eq!(material_theme_mode("materialBlack", false), "black");
        assert_eq!(material_theme_mode("materialLight", true), "light");
        assert_eq!(material_theme_mode("materialDark", false), "dark");
        assert_eq!(material_theme_mode("dynamic", true), "dark");
        assert_eq!(material_theme_mode("dynamic", false), "light");
    }

    #[test]
    fn signal_accent_resolution() {
        assert_eq!(
            resolve_signal_accent_color("system", Some("#123456")),
            "#123456"
        );
        assert_eq!(resolve_signal_accent_color("system", None), "#f34132");
        assert_eq!(
            resolve_signal_accent_color("#abcdef", Some("#123456")),
            "#abcdef"
        );
    }

    #[test]
    fn plain_theme_classes_with_accent_fallbacks() {
        assert_eq!(
            appearance("dark", false).classes,
            ["dark", "mainRed", "secBlue"]
        );
        // Empty base theme falls back to the system class.
        assert_eq!(
            appearance("", false).classes,
            ["system", "mainRed", "secBlue"]
        );
        let picked = theme_appearance(&ThemeAppearanceInput {
            base_theme: "light",
            main_color: "Green",
            sec_color: "Pink",
            custom_theme: None,
            signal_accent: "",
            system_accent: None,
            dynamic_style: &[],
            dark: false,
        });
        assert_eq!(picked.classes, ["light", "mainGreen", "secPink"]);
    }

    #[test]
    fn palette_themes_skip_accent_classes() {
        assert_eq!(
            appearance("dracula", true).classes,
            ["dracula", "mainRed", "secBlue"]
        );
        assert_eq!(appearance("ayuDark", true).classes, ["ayuDark"]);
        assert_eq!(appearance("carbonfox", true).classes, ["carbonfox"]);
    }

    #[test]
    fn dynamic_theme_classes_and_style_replacement() {
        let dynamic_style = vec![("--md-sys-color-primary".to_owned(), "#111111".to_owned())];
        let black = theme_appearance(&ThemeAppearanceInput {
            base_theme: "materialBlack",
            main_color: "Green",
            sec_color: "Pink",
            custom_theme: None,
            signal_accent: "system",
            system_accent: None,
            dynamic_style: &dynamic_style,
            dark: false,
        });
        assert_eq!(black.classes, ["black", "dynamicColors"]);
        assert_eq!(black.style, dynamic_style);
        assert_eq!(
            appearance("dynamic", true).classes,
            ["dark", "dynamicColors"]
        );
        assert_eq!(
            appearance("dynamic", false).classes,
            ["light", "dynamicColors"]
        );
        assert_eq!(
            appearance("materialLight", true).classes,
            ["light", "dynamicColors"]
        );
    }

    #[test]
    fn signal_theme_gets_accent_property() {
        let tally = theme_appearance(&ThemeAppearanceInput {
            base_theme: "openTubeXDark",
            main_color: "",
            sec_color: "",
            custom_theme: None,
            signal_accent: "system",
            system_accent: Some("#123456"),
            dynamic_style: &[],
            dark: true,
        });
        assert_eq!(
            tally.style,
            vec![("--signal-accent".to_owned(), "#123456".to_owned())]
        );
        assert_eq!(tally.classes, ["openTubeXDark", "mainRed", "secBlue"]);
    }

    #[test]
    fn custom_theme_style_and_mode() {
        let theme = CustomThemeAppearance {
            is_dark: false,
            colors: vec![("--bg-color".to_owned(), "#101010".to_owned())],
            blurs: vec![("--card-bg-blur".to_owned(), "none".to_owned())],
            accent_rgb: "16 32 48".to_owned(),
        };
        let resolved = theme_appearance(&ThemeAppearanceInput {
            base_theme: "custom:abc",
            main_color: "",
            sec_color: "",
            custom_theme: Some(&theme),
            signal_accent: "",
            system_accent: None,
            dynamic_style: &[],
            dark: true,
        });
        assert_eq!(resolved.classes, ["custom", "mainRed", "secBlue"]);
        assert_eq!(resolved.custom_theme_mode, Some("light"));
        assert_eq!(
            resolved.style,
            vec![
                ("--bg-color".to_owned(), "#101010".to_owned()),
                ("--card-bg-blur".to_owned(), "none".to_owned()),
                ("--accent-color-rgb".to_owned(), "16 32 48".to_owned()),
            ]
        );
        // A custom value without its theme renders no custom style/mode.
        let missing = appearance("custom:gone", true);
        assert_eq!(missing.custom_theme_mode, None);
        assert!(missing.style.is_empty());
    }

    #[test]
    fn style_properties_clear_list_order() {
        let properties = theme_style_properties(
            &["--bg-color".to_owned()],
            &["--card-bg-blur".to_owned()],
            &["--md-sys-color-primary".to_owned()],
        );
        assert_eq!(
            properties,
            [
                "--bg-color",
                "--card-bg-blur",
                "--md-sys-color-primary",
                "--accent-color-rgb",
                "--signal-accent"
            ]
        );
    }

    #[test]
    fn apply_plan_swaps_classes_and_dataset() {
        let resolved = appearance("dark", true);
        let plan = apply_theme_plan(
            &resolved,
            &["light".to_owned(), "mainRed".to_owned()],
            vec!["--bg-color".to_owned()],
            true,
        );
        assert_eq!(plan.remove_classes, ["light", "mainRed"]);
        assert_eq!(plan.add_classes, resolved.classes);
        assert_eq!(plan.system_theme, "dark");
        assert_eq!(plan.custom_theme_dataset, None);
        assert_eq!(plan.clear_properties, ["--bg-color"]);
    }

    #[test]
    fn background_source_priority() {
        let stored = vec![
            ("abc".to_owned(), "#101010".to_owned()),
            ("abc".to_owned(), "#202020".to_owned()),
        ];
        assert_eq!(
            theme_background_source("custom:abc", &stored, false),
            ThemeBackgroundSource::Custom("#101010".to_owned())
        );
        // The bare `custom` value matches no stored ID.
        assert_eq!(
            theme_background_source("custom", &stored, false),
            ThemeBackgroundSource::Probe {
                class: "custom".to_owned()
            }
        );
        assert_eq!(
            theme_background_source("materialBlack", &stored, false),
            ThemeBackgroundSource::Dynamic {
                dark: true,
                black: true
            }
        );
        assert_eq!(
            theme_background_source("dynamic", &stored, false),
            ThemeBackgroundSource::Dynamic {
                dark: false,
                black: false
            }
        );
        assert_eq!(
            theme_background_source("", &stored, false),
            ThemeBackgroundSource::Probe {
                class: String::new()
            }
        );
    }

    #[test]
    fn primary_color_probe_shape() {
        let resolved = appearance("dark", false);
        let probe = primary_color_probe(&resolved, false);
        assert_eq!(probe.classes[0], "themeScope");
        assert_eq!(probe.classes[1], "dark");
        assert_eq!(probe.system_theme, "light");
        assert_eq!(probe.color, "var(--primary-color)");
    }

    #[test]
    fn local_list_operations() {
        assert_eq!(theme_store_backend(true), ThemeStoreBackend::Electron);
        assert_eq!(load_themes_plan(None), LoadThemesPlan::Empty);
        assert_eq!(
            load_themes_plan(Some("[]")),
            LoadThemesPlan::ParseSaved("[]")
        );

        let themes = vec![("a", 1), ("b", 2)];
        let replaced = upsert_theme(&themes, ("b", 3), |theme| theme.0);
        assert_eq!(replaced, [("a", 1), ("b", 3)]);
        let appended = upsert_theme(&themes, ("c", 4), |theme| theme.0);
        assert_eq!(appended, [("a", 1), ("b", 2), ("c", 4)]);
        assert_eq!(delete_theme(&themes, "a", |theme| theme.0), [("b", 2)]);
        assert_eq!(delete_theme(&themes, "missing", |theme| theme.0), themes);
    }
}

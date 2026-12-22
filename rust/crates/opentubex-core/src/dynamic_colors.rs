//! Port of the pure logic in `src/renderer/helpers/dynamicColors.js`:
//! which palette a theme uses, and how a Material palette maps onto the
//! app's theme colors and inline custom properties.
//!
//! Caller boundary: Vue refs, the dynamic import of the Material theme
//! module, the Android `AndroidDynamicColors` Capacitor plugin, the
//! desktop startup accent color, and the 1500 ms startup timeout
//! (`withTimeoutFallback`) all stay with the caller. It reports the loaded
//! module and the Android palette in, computes the Material roles with the
//! loaded module (`materialColorScheme`), and applies the styles. The
//! state-color blend and the custom-theme property table are copied from
//! `materialThemeConstants.js` / `customTheme.js` so this module stands
//! alone; hex colors are the `#rrggbb` values the scheme produces.
//!
//! The unit tests mirror the decision-level cases of
//! `tests/unit/dynamic-colors.test.mjs`: only Dynamic colors (or the
//! system seed) uses system colors with a saved-seed fallback, and a
//! pure-black neutral surface stays black. The contrast sweeps in that
//! file exercise the Material scheme itself, which is the caller's module.

/// Seed value that makes the fixed Material variants follow the system
/// palette (`MATERIAL_SYSTEM_SEED`).
pub const MATERIAL_SYSTEM_SEED: &str = "system";

/// How long startup waits for the native palette before falling back.
pub const STARTUP_TIMEOUT_MS: u64 = 1500;

/// The Material roles, in `MATERIAL_COLOR_ROLES` order.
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

/// The custom-theme color keys this module can produce, with their CSS
/// properties, in `CUSTOM_THEME_COLORS` order.
pub const CUSTOM_THEME_COLOR_PROPERTIES: [(&str, &str); 49] = [
    ("primaryText", "--primary-text-color"),
    ("secondaryText", "--secondary-text-color"),
    ("tertiaryText", "--tertiary-text-color"),
    ("border", "--border-color"),
    ("subtleSurface", "--subtle-surface-color"),
    ("title", "--title-color"),
    ("selectionBackground", "--selection-background-color"),
    ("selectionText", "--selection-text-color"),
    ("logoPrimary", "--logo-primary-color"),
    ("logoSecondary", "--logo-secondary-color"),
    ("logoTertiary", "--logo-tertiary-color"),
    ("logoPressed", "--logo-pressed-color"),
    ("background", "--bg-color"),
    ("cardBackground", "--card-bg-color"),
    ("secondaryCardBackground", "--secondary-card-bg-color"),
    ("favoriteIcon", "--favorite-icon-color"),
    ("error", "--red-500"),
    ("scrollbar", "--scrollbar-color"),
    ("scrollbarHover", "--scrollbar-color-hover"),
    ("scrollbarActive", "--scrollbar-color-active"),
    ("scrollbarTextHover", "--scrollbar-text-color-hover"),
    ("dropdownHover", "--dropdown-item-hover-color"),
    ("dropdownHoverText", "--dropdown-item-hover-text-color"),
    ("sideNav", "--side-nav-color"),
    ("sideNavHover", "--side-nav-hover-color"),
    ("sideNavHoverText", "--side-nav-hover-text-color"),
    ("sideNavActive", "--side-nav-active-color"),
    ("sideNavActiveText", "--side-nav-active-text-color"),
    ("headerHover", "--header-button-hover-color"),
    ("headerHoverText", "--header-button-hover-text-color"),
    ("headerPressed", "--header-button-pressed-color"),
    ("headerPressedText", "--header-button-pressed-text-color"),
    ("searchBar", "--search-bar-color"),
    ("settingsSearchBar", "--settings-search-bar-color"),
    ("instanceMenu", "--instance-menu-color"),
    ("primary", "--primary-color"),
    ("primaryHover", "--primary-color-hover"),
    ("primaryActive", "--primary-color-active"),
    ("textWithPrimary", "--text-with-main-color"),
    ("accent", "--accent-color"),
    ("accentHover", "--accent-color-hover"),
    ("accentActive", "--accent-color-active"),
    ("accentLight", "--accent-color-light"),
    ("textWithAccent", "--text-with-accent-color"),
    ("link", "--link-color"),
    ("destructive", "--destructive-color"),
    ("destructiveHover", "--destructive-hover-color"),
    ("destructiveActive", "--destructive-active-color"),
    ("destructiveText", "--destructive-text-color"),
];

/// `--md-sys-color-` plus the role in kebab case.
pub fn material_color_property(role: &str) -> String {
    let mut property = String::from("--md-sys-color-");
    for letter in role.chars() {
        if letter.is_ascii_uppercase() {
            property.push('-');
            property.push(letter.to_ascii_lowercase());
        } else {
            property.push(letter);
        }
    }
    property
}

/// Material state layers use the matching on-color at 8% / 12% opacity:
/// each channel blends toward the on-color, rounded as `Math.round` does.
pub fn material_state_color(base: &str, on_color: &str, opacity: f64) -> String {
    let parse = |hex: &str| i64::from_str_radix(hex.trim_start_matches('#'), 16).unwrap_or(0);
    let (first, second) = (parse(base), parse(on_color));
    let blend = |shift: u32| {
        (((first >> shift) & 255) as f64 * (1.0 - opacity)
            + ((second >> shift) & 255) as f64 * opacity)
            .round() as i64
    };
    format!("#{:02x}{:02x}{:02x}", blend(16), blend(8), blend(0))
}

/// `hexColorToRgbComponents`: the first three hex byte pairs, decimal,
/// space-joined.
pub fn hex_color_to_rgb_components(color: &str) -> String {
    // The source matches non-overlapping hex byte pairs left to right.
    let mut components = Vec::new();
    let chars: Vec<char> = color.chars().collect();
    let mut index = 0;
    while index + 1 < chars.len() && components.len() < 3 {
        if chars[index].is_ascii_hexdigit() && chars[index + 1].is_ascii_hexdigit() {
            let pair: String = chars[index..index + 2].iter().collect();
            components.push(i64::from_str_radix(&pair, 16).unwrap_or(0).to_string());
            index += 2;
        } else {
            index += 1;
        }
    }
    components.join(" ")
}

/// What ensuring the Material module asks the caller to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoadAction {
    /// Already loaded; previews computed before it loaded have updated.
    AlreadyLoaded,
    /// Start the dynamic import.
    StartLoad,
    /// A load is already in flight; share its promise.
    JoinLoad,
}

/// The on-demand Material module and the system colors, as the source's
/// module-level refs hold them.
#[derive(Clone, Debug, Default)]
pub struct DynamicColors {
    module_loaded: bool,
    load_in_flight: bool,
    /// Android's wallpaper palette accent (`palette.accent1[500]`), when
    /// the native plugin reports support.
    android_accent: Option<String>,
    desktop_accent: Option<String>,
}

impl DynamicColors {
    pub fn new(desktop_accent: Option<String>) -> Self {
        Self {
            desktop_accent,
            ..Self::default()
        }
    }

    /// Loads `@material/material-color-utilities` on demand so
    /// non-Material themes do not parse and evaluate it during startup.
    pub fn ensure_material_theme_loaded(&mut self) -> LoadAction {
        if self.module_loaded {
            LoadAction::AlreadyLoaded
        } else if self.load_in_flight {
            LoadAction::JoinLoad
        } else {
            self.load_in_flight = true;
            LoadAction::StartLoad
        }
    }

    pub fn load_succeeded(&mut self) {
        self.load_in_flight = false;
        self.module_loaded = true;
    }

    /// A later call loads it again, for example once the connection is
    /// back.
    pub fn load_failed(&mut self) {
        self.load_in_flight = false;
    }

    pub fn register_material_theme(&mut self) {
        self.module_loaded = true;
    }

    pub fn is_material_theme_loaded(&self) -> bool {
        self.module_loaded
    }

    /// The native palette request settled within the startup timeout.
    /// `accent` is `palette.accent1[500]` when supported.
    pub fn android_colors_ready(&mut self, accent: Option<String>) {
        self.android_accent = accent;
    }

    pub fn set_desktop_accent(&mut self, accent: Option<String>) {
        self.desktop_accent = accent;
    }

    /// The wallpaper's primary accent on Android, otherwise the desktop
    /// accent color, if any.
    pub fn system_accent_color(&self) -> Option<&str> {
        self.android_accent
            .as_deref()
            .or(self.desktop_accent.as_deref())
    }

    /// Dynamic colors, or a fixed Material variant seeded with the system
    /// palette, follows the system; every other theme uses its saved
    /// seed. Without the module loaded, a seed palette cannot be built
    /// yet and the choice is `None` — except Android's own palette, which
    /// needs no module.
    pub fn material_palette(&self, seed: &str, theme: &str) -> PaletteChoice {
        if theme != "dynamic" && seed != MATERIAL_SYSTEM_SEED {
            return if self.module_loaded {
                PaletteChoice::SeedPalette(seed.to_string())
            } else {
                PaletteChoice::None
            };
        }
        if self.android_accent.is_some() {
            PaletteChoice::AndroidPalette
        } else if self.module_loaded {
            PaletteChoice::SeedPalette(
                self.desktop_accent
                    .clone()
                    .unwrap_or_else(|| seed.to_string()),
            )
        } else {
            PaletteChoice::None
        }
    }
}

/// Which palette a theme renders with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PaletteChoice {
    None,
    AndroidPalette,
    /// Build a seed palette from this seed (the desktop accent, the saved
    /// seed, or `system`, which the scheme resolves to its default).
    SeedPalette(String),
}

/// The Material roles `dynamicThemeColors` maps from, as computed by the
/// caller's `materialColorScheme(palette, dark, black)`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Roles {
    pub primary: String,
    pub on_primary: String,
    pub secondary: String,
    pub on_secondary: String,
    pub secondary_container: String,
    pub on_secondary_container: String,
    pub tertiary: String,
    pub surface: String,
    pub surface_container_low: String,
    pub surface_container: String,
    pub surface_container_high: String,
    pub surface_container_highest: String,
    pub on_surface: String,
    pub on_surface_variant: String,
    pub outline: String,
    pub error: String,
    pub on_error: String,
}

/// Map Android's tonal palette to the existing theme roles, in the
/// source's key order. `neutral1_900` is the palette's darkest neutral
/// shade: distributions that offer pure-black system surfaces keep them.
/// Returns nothing when there is no palette or the module is not loaded.
pub fn dynamic_theme_colors(
    module_loaded: bool,
    neutral1_900: Option<&str>,
    roles: &Roles,
    dark: bool,
) -> Vec<(String, String)> {
    if !module_loaded || neutral1_900.is_none() {
        return Vec::new();
    }
    let hover = |base: &str, on: &str| material_state_color(base, on, 0.08);
    let pressed = |base: &str, on: &str| material_state_color(base, on, 0.12);
    let surface = if dark && neutral1_900 == Some("#000000") {
        "#000000".to_string()
    } else {
        roles.surface.clone()
    };
    let neutral_hover = hover(&roles.surface_container_low, &roles.on_surface);
    let pairs: Vec<(&str, String)> = vec![
        ("primaryText", roles.on_surface.clone()),
        ("secondaryText", roles.on_surface_variant.clone()),
        ("tertiaryText", roles.on_surface_variant.clone()),
        ("title", roles.on_surface.clone()),
        ("background", surface.clone()),
        ("cardBackground", roles.surface_container_low.clone()),
        ("secondaryCardBackground", roles.surface_container.clone()),
        ("sideNav", surface),
        ("searchBar", roles.surface_container_highest.clone()),
        ("settingsSearchBar", roles.surface_container_highest.clone()),
        ("instanceMenu", roles.surface_container_high.clone()),
        ("border", roles.outline.clone()),
        ("subtleSurface", roles.surface_container_highest.clone()),
        ("primary", roles.primary.clone()),
        ("primaryHover", hover(&roles.primary, &roles.on_primary)),
        ("primaryActive", pressed(&roles.primary, &roles.on_primary)),
        ("textWithPrimary", roles.on_primary.clone()),
        ("accent", roles.secondary.clone()),
        ("accentHover", hover(&roles.secondary, &roles.on_secondary)),
        (
            "accentActive",
            pressed(&roles.secondary, &roles.on_secondary),
        ),
        ("accentLight", hover(&roles.secondary, &roles.on_secondary)),
        ("textWithAccent", roles.on_secondary.clone()),
        ("favoriteIcon", roles.tertiary.clone()),
        ("error", roles.error.clone()),
        ("destructive", roles.error.clone()),
        ("destructiveHover", hover(&roles.error, &roles.on_error)),
        ("destructiveActive", pressed(&roles.error, &roles.on_error)),
        ("destructiveText", roles.on_error.clone()),
        ("link", roles.primary.clone()),
        ("selectionBackground", roles.primary.clone()),
        ("selectionText", roles.on_primary.clone()),
        ("logoPrimary", roles.primary.clone()),
        ("logoSecondary", roles.on_surface.clone()),
        ("logoTertiary", roles.primary.clone()),
        ("logoPressed", roles.primary.clone()),
        ("scrollbar", roles.outline.clone()),
        ("scrollbarHover", roles.primary.clone()),
        ("scrollbarActive", roles.primary.clone()),
        ("scrollbarTextHover", roles.on_primary.clone()),
        ("dropdownHover", roles.secondary_container.clone()),
        ("dropdownHoverText", roles.on_surface.clone()),
        ("sideNavHover", neutral_hover.clone()),
        ("sideNavHoverText", roles.on_surface.clone()),
        ("sideNavActive", roles.secondary_container.clone()),
        ("sideNavActiveText", roles.on_secondary_container.clone()),
        ("headerHover", neutral_hover),
        ("headerHoverText", roles.on_surface.clone()),
        (
            "headerPressed",
            pressed(&roles.secondary_container, &roles.on_secondary_container),
        ),
        ("headerPressedText", roles.on_secondary_container.clone()),
    ];
    pairs
        .into_iter()
        .map(|(key, value)| (key.to_string(), value))
        .collect()
}

/// Inline custom properties that render a dynamic Material theme: every
/// Material role property, then the custom-theme properties the colors
/// provide, then the accent's RGB components. `role_values` is the full
/// scheme as (role, value) pairs; `colors` is [`dynamic_theme_colors`]
/// output. Empty when there is no palette or the module is not loaded,
/// which the caller signals by passing empty colors.
pub fn dynamic_color_styles(
    role_values: &[(String, String)],
    colors: &[(String, String)],
) -> Vec<(String, String)> {
    if colors.is_empty() {
        return Vec::new();
    }
    let mut style: Vec<(String, String)> = Vec::new();
    for role in MATERIAL_COLOR_ROLES {
        if let Some((_, value)) = role_values.iter().find(|(name, _)| name == role) {
            style.push((material_color_property(role), value.clone()));
        }
    }
    let lookup = |key: &str| {
        colors
            .iter()
            .find(|(name, value)| name == key && !value.is_empty())
            .map(|(_, value)| value.clone())
    };
    for (key, property) in CUSTOM_THEME_COLOR_PROPERTIES.iter() {
        if let Some(value) = lookup(key) {
            style.push((property.to_string(), value));
        }
    }
    if let Some(accent) = lookup("accent") {
        style.push((
            "--accent-color-rgb".to_string(),
            hex_color_to_rgb_components(&accent),
        ));
    }
    style
}

#[cfg(test)]
mod tests {
    use super::*;

    fn roles() -> Roles {
        Roles {
            primary: "#6750a4".into(),
            on_primary: "#ffffff".into(),
            secondary: "#625b71".into(),
            on_secondary: "#ffffff".into(),
            secondary_container: "#e8def8".into(),
            on_secondary_container: "#1d192b".into(),
            tertiary: "#7d5260".into(),
            surface: "#fef7ff".into(),
            surface_container_low: "#f7f2fa".into(),
            surface_container: "#f3edf7".into(),
            surface_container_high: "#ece6f0".into(),
            surface_container_highest: "#e6e0e9".into(),
            on_surface: "#1d1b20".into(),
            on_surface_variant: "#49454f".into(),
            outline: "#79747e".into(),
            error: "#b3261e".into(),
            on_error: "#ffffff".into(),
        }
    }

    fn get<'a>(colors: &'a [(String, String)], key: &str) -> Option<&'a str> {
        colors
            .iter()
            .find(|(name, _)| name == key)
            .map(|(_, value)| value.as_str())
    }

    #[test]
    fn only_dynamic_or_system_seed_uses_system_colors() {
        let mut dynamic = DynamicColors::new(Some("#895aa2".into()));
        dynamic.register_material_theme();
        let manual = "#ffff00";
        assert_eq!(
            dynamic.material_palette(manual, "dynamic"),
            PaletteChoice::SeedPalette("#895aa2".into()),
            "the desktop accent seeds Dynamic colors"
        );
        for theme in ["materialLight", "materialDark", "materialBlack"] {
            assert_eq!(
                dynamic.material_palette(manual, theme),
                PaletteChoice::SeedPalette(manual.into())
            );
        }
        dynamic.set_desktop_accent(None);
        assert_eq!(
            dynamic.material_palette(manual, "dynamic"),
            PaletteChoice::SeedPalette(manual.into()),
            "saved-seed fallback"
        );
        // Android's palette wins over the desktop accent, and the system
        // seed follows it under the fixed variants too.
        dynamic.set_desktop_accent(Some("#006a6a".into()));
        dynamic.android_colors_ready(Some("#386a20".into()));
        assert_eq!(
            dynamic.material_palette(manual, "dynamic"),
            PaletteChoice::AndroidPalette
        );
        for theme in ["materialLight", "materialDark", "materialBlack"] {
            assert_eq!(
                dynamic.material_palette(manual, theme),
                PaletteChoice::SeedPalette(manual.into())
            );
            assert_eq!(
                dynamic.material_palette(MATERIAL_SYSTEM_SEED, theme),
                PaletteChoice::AndroidPalette
            );
        }
        assert_eq!(dynamic.system_accent_color(), Some("#386a20"));
        // No system color at all: the system seed reaches the scheme,
        // which resolves it to the default seed.
        dynamic.android_colors_ready(None);
        dynamic.set_desktop_accent(None);
        assert_eq!(
            dynamic.material_palette(MATERIAL_SYSTEM_SEED, "materialDark"),
            PaletteChoice::SeedPalette(MATERIAL_SYSTEM_SEED.into())
        );
    }

    #[test]
    fn palette_needs_the_module_except_on_android() {
        let mut dynamic = DynamicColors::new(None);
        assert_eq!(
            dynamic.material_palette("#ffff00", "dynamic"),
            PaletteChoice::None
        );
        dynamic.android_colors_ready(Some("#386a20".into()));
        assert_eq!(
            dynamic.material_palette("#ffff00", "dynamic"),
            PaletteChoice::AndroidPalette
        );
        assert_eq!(
            dynamic.ensure_material_theme_loaded(),
            LoadAction::StartLoad
        );
        assert_eq!(dynamic.ensure_material_theme_loaded(), LoadAction::JoinLoad);
        dynamic.load_failed();
        assert_eq!(
            dynamic.ensure_material_theme_loaded(),
            LoadAction::StartLoad,
            "retry after failure"
        );
        dynamic.load_succeeded();
        assert!(dynamic.is_material_theme_loaded());
        assert_eq!(
            dynamic.ensure_material_theme_loaded(),
            LoadAction::AlreadyLoaded
        );
    }

    #[test]
    fn pure_black_neutral_keeps_dark_surfaces_black() {
        let mut dark_roles = roles();
        dark_roles.surface = "#141218".into();
        dark_roles.surface_container_low = "#1d1b20".into();
        let colors = dynamic_theme_colors(true, Some("#000000"), &dark_roles, true);
        assert_eq!(get(&colors, "background"), Some("#000000"));
        assert_eq!(get(&colors, "sideNav"), Some("#000000"));
        assert_eq!(
            get(&colors, "cardBackground"),
            Some("#1d1b20"),
            "cards stay distinguishable"
        );
        // Light mode and non-black neutrals use the scheme surface.
        let colors = dynamic_theme_colors(true, Some("#000000"), &dark_roles, false);
        assert_eq!(get(&colors, "background"), Some("#141218"));
        let colors = dynamic_theme_colors(true, Some("#101010"), &dark_roles, true);
        assert_eq!(get(&colors, "background"), Some("#141218"));
        // No palette or no module: no colors.
        assert!(dynamic_theme_colors(true, None, &dark_roles, true).is_empty());
        assert!(dynamic_theme_colors(false, Some("#000000"), &dark_roles, true).is_empty());
    }

    #[test]
    fn state_colors_blend_toward_the_on_color() {
        assert_eq!(material_state_color("#000000", "#ffffff", 0.08), "#141414");
        assert_eq!(material_state_color("#000000", "#ffffff", 0.12), "#1f1f1f");
        assert_eq!(material_state_color("#6750a4", "#ffffff", 0.0), "#6750a4");
        let colors = dynamic_theme_colors(true, Some("#101010"), &roles(), false);
        assert_eq!(
            get(&colors, "primaryHover"),
            Some(material_state_color("#6750a4", "#ffffff", 0.08).as_str())
        );
        assert_eq!(get(&colors, "accentLight"), get(&colors, "accentHover"));
        assert_eq!(get(&colors, "destructive"), get(&colors, "error"));
        assert_eq!(get(&colors, "sideNavHover"), get(&colors, "headerHover"));
    }

    #[test]
    fn styles_carry_role_properties_then_theme_properties() {
        let colors = dynamic_theme_colors(true, Some("#101010"), &roles(), false);
        let role_values: Vec<(String, String)> = MATERIAL_COLOR_ROLES
            .iter()
            .map(|role| (role.to_string(), "#123456".to_string()))
            .collect();
        let style = dynamic_color_styles(&role_values, &colors);
        assert_eq!(
            style[0],
            ("--md-sys-color-primary".into(), "#123456".into())
        );
        assert_eq!(
            get(&style, "--md-sys-color-surface-container-low"),
            Some("#123456")
        );
        assert_eq!(get(&style, "--bg-color"), Some("#fef7ff"));
        assert_eq!(get(&style, "--primary-color"), Some("#6750a4"));
        assert_eq!(get(&style, "--accent-color"), Some("#625b71"));
        assert_eq!(get(&style, "--accent-color-rgb"), Some("98 91 113"));
        assert_eq!(style.last().unwrap().0, "--accent-color-rgb");
        assert!(dynamic_color_styles(&role_values, &[]).is_empty());
        assert_eq!(hex_color_to_rgb_components("#895aa2"), "137 90 162");
        assert_eq!(
            material_color_property("onPrimaryContainer"),
            "--md-sys-color-on-primary-container"
        );
    }
}

//! Theme colors, ported from `src/renderer/helpers/colors.js`.
//!
//! Caller boundary: the DOM stays with the caller, which reads computed
//! styles and probes relative colors through an element, and supplies the
//! `Math.random()` fraction for a random color. The Macchiato colors and
//! theme color tokens are inlined from `src/constants.js`, and
//! `cssColorToHex` from `src/customTheme.js`, so this file stands alone.
//! No JavaScript unit test covers this file, so the tests below follow the
//! branches of the source.

/// One named theme color.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Color {
    pub name: &'static str,
    pub value: &'static str,
}

/// `THEME_BG_COLOR` from `src/constants.js`.
pub const THEME_BG_COLOR: &str = "var(--primary-color)";
/// `THEME_TEXT_COLOR` from `src/constants.js`.
pub const THEME_TEXT_COLOR: &str = "var(--text-with-main-color)";

pub const COLORS: &[Color] = &[
    Color {
        name: "Red",
        value: "#d50000",
    },
    Color {
        name: "Pink",
        value: "#C51162",
    },
    Color {
        name: "Purple",
        value: "#AA00FF",
    },
    Color {
        name: "DeepPurple",
        value: "#6200EA",
    },
    Color {
        name: "Indigo",
        value: "#304FFE",
    },
    Color {
        name: "Blue",
        value: "#2962FF",
    },
    Color {
        name: "LightBlue",
        value: "#0091EA",
    },
    Color {
        name: "Cyan",
        value: "#00B8D4",
    },
    Color {
        name: "Teal",
        value: "#00BFA5",
    },
    Color {
        name: "Green",
        value: "#00C853",
    },
    Color {
        name: "LightGreen",
        value: "#64DD17",
    },
    Color {
        name: "Lime",
        value: "#AEEA00",
    },
    Color {
        name: "Yellow",
        value: "#FFD600",
    },
    Color {
        name: "Amber",
        value: "#FFAB00",
    },
    Color {
        name: "Orange",
        value: "#FF6D00",
    },
    Color {
        name: "DeepOrange",
        value: "#DD2C00",
    },
    Color {
        name: "CatppuccinFrappeRosewater",
        value: "#f2d5cf",
    },
    Color {
        name: "CatppuccinFrappeFlamingo",
        value: "#eebebe",
    },
    Color {
        name: "CatppuccinFrappePink",
        value: "#f4b8e4",
    },
    Color {
        name: "CatppuccinFrappeMauve",
        value: "#ca9ee6",
    },
    Color {
        name: "CatppuccinFrappeRed",
        value: "#e78284",
    },
    Color {
        name: "CatppuccinFrappeMaroon",
        value: "#ea999c",
    },
    Color {
        name: "CatppuccinFrappePeach",
        value: "#ef9f76",
    },
    Color {
        name: "CatppuccinFrappeYellow",
        value: "#e5c890",
    },
    Color {
        name: "CatppuccinFrappeGreen",
        value: "#a6d189",
    },
    Color {
        name: "CatppuccinFrappeTeal",
        value: "#81c8be",
    },
    Color {
        name: "CatppuccinFrappeSky",
        value: "#99d1db",
    },
    Color {
        name: "CatppuccinFrappeSapphire",
        value: "#85c1dc",
    },
    Color {
        name: "CatppuccinFrappeBlue",
        value: "#8caaee",
    },
    Color {
        name: "CatppuccinFrappeLavender",
        value: "#babbf1",
    },
    Color {
        name: "CatppuccinLatteMauve",
        value: "#8839ef",
    },
    Color {
        name: "CatppuccinLatteRed",
        value: "#d20f39",
    },
    Color {
        name: "CatppuccinMacchiatoRosewater",
        value: "#f4dbd6",
    },
    Color {
        name: "CatppuccinMacchiatoFlamingo",
        value: "#f0c6c6",
    },
    Color {
        name: "CatppuccinMacchiatoPink",
        value: "#f5bde6",
    },
    Color {
        name: "CatppuccinMacchiatoMauve",
        value: "#c6a0f6",
    },
    Color {
        name: "CatppuccinMacchiatoRed",
        value: "#ed8796",
    },
    Color {
        name: "CatppuccinMacchiatoMaroon",
        value: "#ee99a0",
    },
    Color {
        name: "CatppuccinMacchiatoPeach",
        value: "#f5a97f",
    },
    Color {
        name: "CatppuccinMacchiatoYellow",
        value: "#eed49f",
    },
    Color {
        name: "CatppuccinMacchiatoGreen",
        value: "#a6da95",
    },
    Color {
        name: "CatppuccinMacchiatoTeal",
        value: "#8bd5ca",
    },
    Color {
        name: "CatppuccinMacchiatoSky",
        value: "#91d7e3",
    },
    Color {
        name: "CatppuccinMacchiatoSapphire",
        value: "#7dc4e4",
    },
    Color {
        name: "CatppuccinMacchiatoBlue",
        value: "#8aadf4",
    },
    Color {
        name: "CatppuccinMacchiatoLavender",
        value: "#b7bdf8",
    },
    Color {
        name: "CatppuccinMochaRosewater",
        value: "#F5E0DC",
    },
    Color {
        name: "CatppuccinMochaFlamingo",
        value: "#F2CDCD",
    },
    Color {
        name: "CatppuccinMochaPink",
        value: "#F5C2E7",
    },
    Color {
        name: "CatppuccinMochaMauve",
        value: "#CBA6F7",
    },
    Color {
        name: "CatppuccinMochaRed",
        value: "#F38BA8",
    },
    Color {
        name: "CatppuccinMochaMaroon",
        value: "#EBA0AC",
    },
    Color {
        name: "CatppuccinMochaPeach",
        value: "#FAB387",
    },
    Color {
        name: "CatppuccinMochaYellow",
        value: "#F9E2AF",
    },
    Color {
        name: "CatppuccinMochaGreen",
        value: "#A6E3A1",
    },
    Color {
        name: "CatppuccinMochaTeal",
        value: "#94E2D5",
    },
    Color {
        name: "CatppuccinMochaSky",
        value: "#89DCEB",
    },
    Color {
        name: "CatppuccinMochaSapphire",
        value: "#74C7EC",
    },
    Color {
        name: "CatppuccinMochaBlue",
        value: "#89B4FA",
    },
    Color {
        name: "CatppuccinMochaLavender",
        value: "#B4BEFE",
    },
    Color {
        name: "DraculaCyan",
        value: "#8BE9FD",
    },
    Color {
        name: "DraculaGreen",
        value: "#50FA7B",
    },
    Color {
        name: "DraculaOrange",
        value: "#FFB86C",
    },
    Color {
        name: "DraculaPink",
        value: "#FF79C6",
    },
    Color {
        name: "DraculaPurple",
        value: "#BD93F9",
    },
    Color {
        name: "DraculaRed",
        value: "#FF5555",
    },
    Color {
        name: "DraculaYellow",
        value: "#F1FA8C",
    },
    Color {
        name: "EverforestDarkRed",
        value: "#E67E80",
    },
    Color {
        name: "EverforestDarkOrange",
        value: "#E69875",
    },
    Color {
        name: "EverforestDarkYellow",
        value: "#DBBC7F",
    },
    Color {
        name: "EverforestDarkGreen",
        value: "#A7C080",
    },
    Color {
        name: "EverforestDarkAqua",
        value: "#83C092",
    },
    Color {
        name: "EverforestDarkBlue",
        value: "#7FBBB3",
    },
    Color {
        name: "EverforestDarkPurple",
        value: "#D699B6",
    },
    Color {
        name: "EverforestLightRed",
        value: "#D83532",
    },
    Color {
        name: "EverforestLightOrange",
        value: "#D55D0F",
    },
    Color {
        name: "EverforestLightYellow",
        value: "#A96E00",
    },
    Color {
        name: "EverforestLightGreen",
        value: "#6D8100",
    },
    Color {
        name: "EverforestLightAqua",
        value: "#25976C",
    },
    Color {
        name: "EverforestLightBlue",
        value: "#2a84b5",
    },
    Color {
        name: "EverforestLightPurple",
        value: "#CF59aa",
    },
    Color {
        name: "GruvboxDarkGreen",
        value: "#b8bb26",
    },
    Color {
        name: "GruvboxDarkYellow",
        value: "#fabd2f",
    },
    Color {
        name: "GruvboxDarkBlue",
        value: "#83a593",
    },
    Color {
        name: "GruvboxDarkPurple",
        value: "#d3869b",
    },
    Color {
        name: "GruvboxDarkAqua",
        value: "#8ec07c",
    },
    Color {
        name: "GruvboxDarkOrange",
        value: "#fe8019",
    },
    Color {
        name: "GruvboxLightRed",
        value: "#9d0006",
    },
    Color {
        name: "GruvboxLightBlue",
        value: "#076678",
    },
    Color {
        name: "GruvboxLightPurple",
        value: "#8f3f71",
    },
    Color {
        name: "GruvboxLightOrange",
        value: "#af3a03",
    },
    Color {
        name: "SolarizedYellow",
        value: "#b58900",
    },
    Color {
        name: "SolarizedOrange",
        value: "#cb4b16",
    },
    Color {
        name: "SolarizedRed",
        value: "#dc322f",
    },
    Color {
        name: "SolarizedMagenta",
        value: "#d33682",
    },
    Color {
        name: "SolarizedViolet",
        value: "#6c71c4",
    },
    Color {
        name: "SolarizedBlue",
        value: "#268bd2",
    },
    Color {
        name: "SolarizedCyan",
        value: "#2aa198",
    },
    Color {
        name: "SolarizedGreen",
        value: "#859900",
    },
];

/// The palettes whose names prefix their colors' names. The rest are the
/// standard colors.
const COLOR_PALETTE_PREFIXES: [&str; 10] = [
    "CatppuccinFrappe",
    "CatppuccinLatte",
    "CatppuccinMacchiato",
    "CatppuccinMocha",
    "Dracula",
    "EverforestDark",
    "EverforestLight",
    "GruvboxDark",
    "GruvboxLight",
    "Solarized",
];

pub const STANDARD_COLOR_PALETTE: &str = "Standard";

pub fn get_color_palette(color_name: &str) -> &'static str {
    COLOR_PALETTE_PREFIXES
        .iter()
        .find(|prefix| color_name.starts_with(**prefix))
        .copied()
        .unwrap_or(STANDARD_COLOR_PALETTE)
}

/// One color in a palette, keeping its index in `COLORS`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PaletteColor {
    pub name: &'static str,
    pub value: &'static str,
    pub index: usize,
}

/// The colors grouped by palette, standard colors first.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ColorPalette {
    pub name: &'static str,
    pub colors: Vec<PaletteColor>,
}

pub fn color_palettes() -> Vec<ColorPalette> {
    let mut palettes: Vec<ColorPalette> = Vec::new();
    for (index, color) in COLORS.iter().enumerate() {
        let name = get_color_palette(color.name);
        let palette = match palettes.iter_mut().find(|palette| palette.name == name) {
            Some(palette) => palette,
            None => {
                palettes.push(ColorPalette {
                    name,
                    colors: Vec::new(),
                });
                palettes.last_mut().expect("just pushed")
            }
        };
        palette.colors.push(PaletteColor {
            name: color.name,
            value: color.value,
            index,
        });
    }
    palettes
}

fn is_hex_digits(text: &str) -> bool {
    !text.is_empty() && text.chars().all(|ch| ch.is_ascii_hexdigit())
}

/// Whether the value is an opaque `#rrggbb` hex color.
pub fn is_hex_color(value: Option<&str>) -> bool {
    match value {
        Some(value) => value.len() == 7 && value.starts_with('#') && is_hex_digits(&value[1..]),
        None => false,
    }
}

/// A hex color as written, a named color's value, or the fallback.
pub fn resolve_color_value(value: Option<&str>, fallback: Option<&str>) -> Option<String> {
    if is_hex_color(value) {
        return value.map(str::to_string);
    }
    COLORS
        .iter()
        .find(|color| Some(color.name) == value)
        .map(|color| color.value.to_string())
        .or_else(|| fallback.map(str::to_string))
}

/// A known color name, or the fallback.
pub fn resolve_color(value: Option<&str>, fallback: Option<&str>) -> Option<String> {
    if COLORS.iter().any(|color| Some(color.name) == value) {
        value.map(str::to_string)
    } else {
        fallback.map(str::to_string)
    }
}

/// The currently selected theme color as a concrete value, for the places
/// that can't use `THEME_BG_COLOR` directly. The caller resolves the
/// `--primary-color` property on the document body.
pub fn resolve_theme_color(primary_color: Option<String>) -> String {
    primary_color.unwrap_or_else(|| "#000000".to_string())
}

/// `cssColorToHex` from `src/customTheme.js`: an `rgb()`/`rgba()` or
/// `color(srgb ...)` computed color as hex, or `None` for anything else.
fn css_color_to_hex(color: &str) -> Option<String> {
    if !(color.starts_with("rgb(")
        || color.starts_with("rgba(")
        || color.starts_with("color(srgb "))
    {
        return None;
    }
    // The numbers the original's /-?[\d.]+(?:e[-+]?\d+)?/gi matches.
    let bytes = color.as_bytes();
    let mut values: Vec<f64> = Vec::new();
    let mut index = 0;
    while index < bytes.len() {
        let start = index;
        if bytes[index] == b'-' {
            index += 1;
        }
        let digits_start = index;
        while index < bytes.len() && (bytes[index].is_ascii_digit() || bytes[index] == b'.') {
            index += 1;
        }
        if index == digits_start {
            index = start + 1;
            continue;
        }
        if index < bytes.len() && (bytes[index] == b'e' || bytes[index] == b'E') {
            let mut exponent = index + 1;
            if exponent < bytes.len() && (bytes[exponent] == b'+' || bytes[exponent] == b'-') {
                exponent += 1;
            }
            let exponent_digits = exponent;
            while exponent < bytes.len() && bytes[exponent].is_ascii_digit() {
                exponent += 1;
            }
            if exponent > exponent_digits {
                index = exponent;
            }
        }
        values.push(color[start..index].parse().unwrap_or(f64::NAN));
    }
    if values.len() < 3 || values.iter().any(|value| value.is_nan()) {
        return None;
    }
    let scale = if color.starts_with("color(srgb ") {
        255.0
    } else {
        1.0
    };
    // JavaScript Math.round rounds halves toward positive infinity.
    let js_round = |value: f64| (value + 0.5).floor();
    let mut channels: Vec<i64> = values[..3]
        .iter()
        .map(|value| js_round(value * scale).clamp(0.0, 255.0) as i64)
        .collect();
    let alpha = js_round(values.get(3).copied().unwrap_or(1.0) * 255.0) as i64;
    if alpha < 255 {
        channels.push(alpha);
    }
    let mut hex = String::from("#");
    for channel in channels {
        if channel < 0 {
            hex.push_str(&format!("-{:02x}", -channel));
        } else {
            hex.push_str(&format!("{channel:02x}"));
        }
    }
    Some(hex)
}

/// Resolve a color custom property to hex. Custom properties keep their
/// declared text, so relative colors, such as the Tally themes' accents,
/// resolve through `color`. Hex declarations are returned as written. The
/// caller reads the declared value and, only when needed, the computed
/// `color` of a probe element styled with the property.
pub fn resolve_color_property(
    declared_value: &str,
    computed_color: impl FnOnce() -> String,
) -> Option<String> {
    let value = declared_value.trim();
    if value.starts_with('#') && (3..=8).contains(&(value.len() - 1)) && is_hex_digits(&value[1..])
    {
        return Some(value.to_string());
    }
    css_color_to_hex(&computed_color())
}

/// A random color, from the caller's `Math.random()` fraction in `[0, 1)`.
/// A fraction of 1 or more picks past the end, as in JavaScript, and
/// returns `None` where the original returns `undefined`.
pub fn get_random_color(random_fraction: f64) -> Option<Color> {
    let index = (random_fraction * COLORS.len() as f64).floor();
    if index < 0.0 || index >= COLORS.len() as f64 {
        return None;
    }
    Some(COLORS[index as usize])
}

pub fn get_random_color_class(random_fraction: f64) -> Option<String> {
    get_random_color(random_fraction).map(|color| format!("main{}", color.name))
}

/// JavaScript `parseInt(text, 16)`: the longest hex prefix, or NaN.
fn parse_int_hex(text: &str) -> f64 {
    let digits: String = text
        .chars()
        .take_while(|ch| ch.is_ascii_hexdigit())
        .collect();
    if digits.is_empty() {
        f64::NAN
    } else {
        i64::from_str_radix(&digits, 16).unwrap_or(i64::MAX) as f64
    }
}

/// Black or white text for a background color, by its luminance. Colors the
/// original cannot parse get white.
pub fn calculate_color_luminance(color_value: &str) -> &'static str {
    let values: Option<Vec<f64>> = if let Some(hex) = color_value.strip_prefix('#') {
        let cut_hex: String = if color_value.len() == 4 {
            hex.chars().flat_map(|ch| [ch, ch]).collect()
        } else {
            hex.chars().take(6).collect()
        };
        let part = |range: std::ops::Range<usize>| {
            cut_hex.get(range).map(parse_int_hex).unwrap_or(f64::NAN)
        };
        Some(vec![part(0..2), part(2..4), part(4..6)])
    } else {
        // The original's /\d+(\.\d+)?/g matches, first three.
        let bytes = color_value.as_bytes();
        let mut numbers: Vec<f64> = Vec::new();
        let mut index = 0;
        while index < bytes.len() && numbers.len() < 3 {
            if !bytes[index].is_ascii_digit() {
                index += 1;
                continue;
            }
            let start = index;
            while index < bytes.len() && bytes[index].is_ascii_digit() {
                index += 1;
            }
            if index + 1 < bytes.len() && bytes[index] == b'.' && bytes[index + 1].is_ascii_digit()
            {
                index += 1;
                while index < bytes.len() && bytes[index].is_ascii_digit() {
                    index += 1;
                }
            }
            numbers.push(color_value[start..index].parse().unwrap_or(f64::NAN));
        }
        if numbers.is_empty() {
            None
        } else {
            Some(numbers)
        }
    };

    let Some(values) = values else {
        return "#FFFFFF";
    };
    if values.iter().any(|value| value.is_nan()) || values.len() < 3 {
        return "#FFFFFF";
    }
    let luminance = (0.299 * values[0] + 0.587 * values[1] + 0.114 * values[2]) / 255.0;
    if luminance > 0.5 {
        "#000000"
    } else {
        "#FFFFFF"
    }
}

/// The text color for a profile's icon. Profile text colors are derived
/// from opaque backgrounds, so derive them again instead of trusting
/// stored, imported, or synced values that can leave the icon unreadable.
pub fn get_profile_text_color(bg_color: Option<&str>, text_color: Option<&str>) -> Option<String> {
    if bg_color == Some(THEME_BG_COLOR) {
        return Some(THEME_TEXT_COLOR.to_string());
    }
    // Derive opaque hex, which the color picker, random colors, and
    // importers write. Keep the stored text color for anything else, such
    // as translucency.
    let opaque_hex = bg_color.is_some_and(|bg| {
        let Some(hex) = bg.strip_prefix('#') else {
            return false;
        };
        // #rgb, #rgbf, #rrggbb, or #rrggbbff, any case.
        let (digits, alpha) = match hex.len() {
            3 | 6 => (hex, None),
            4 => (&hex[..3], Some(&hex[3..])),
            8 => (&hex[..6], Some(&hex[6..])),
            _ => return false,
        };
        is_hex_digits(digits)
            && alpha.is_none_or(|alpha| {
                alpha.eq_ignore_ascii_case("f") || alpha.eq_ignore_ascii_case("ff")
            })
    });
    if opaque_hex {
        let bg = bg_color.expect("opaque hex implies a background");
        let end = if bg.len() > 5 { 7 } else { 4 };
        Some(calculate_color_luminance(&bg[..end]).to_string())
    } else {
        text_color.map(str::to_string)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn palettes_group_by_prefix_standard_first() {
        assert_eq!(get_color_palette("Red"), "Standard");
        assert_eq!(get_color_palette("CatppuccinMochaBlue"), "CatppuccinMocha");
        assert_eq!(get_color_palette("SolarizedBlue"), "Solarized");
        let palettes = color_palettes();
        assert_eq!(palettes[0].name, "Standard");
        assert_eq!(palettes[0].colors[0].name, "Red");
        assert_eq!(palettes[0].colors[0].index, 0);
        // Every color lands in exactly one palette, indices intact.
        let total: usize = palettes.iter().map(|palette| palette.colors.len()).sum();
        assert_eq!(total, COLORS.len());
        for palette in &palettes {
            for color in &palette.colors {
                assert_eq!(COLORS[color.index].name, color.name);
            }
        }
        // The inlined Macchiato colors sit between Latte and Mocha.
        let macchiato = palettes
            .iter()
            .find(|palette| palette.name == "CatppuccinMacchiato")
            .unwrap();
        assert_eq!(macchiato.colors.len(), 14);
        assert_eq!(macchiato.colors[0].name, "CatppuccinMacchiatoRosewater");
    }

    #[test]
    fn hex_and_named_colors_resolve() {
        assert!(is_hex_color(Some("#d50000")));
        assert!(is_hex_color(Some("#D50000")));
        assert!(!is_hex_color(Some("#d5000")));
        assert!(!is_hex_color(Some("#d5000000")));
        assert!(!is_hex_color(Some("Red")));
        assert!(!is_hex_color(None));

        assert_eq!(
            resolve_color_value(Some("#123abc"), Some("#000000")).as_deref(),
            Some("#123abc")
        );
        assert_eq!(
            resolve_color_value(Some("Red"), Some("#000000")).as_deref(),
            Some("#d50000")
        );
        assert_eq!(
            resolve_color_value(Some("Nope"), Some("#000000")).as_deref(),
            Some("#000000")
        );
        assert_eq!(resolve_color_value(None, None), None);

        assert_eq!(
            resolve_color(Some("Red"), Some("Blue")).as_deref(),
            Some("Red")
        );
        assert_eq!(
            resolve_color(Some("#d50000"), Some("Blue")).as_deref(),
            Some("Blue")
        );
    }

    #[test]
    fn theme_and_property_colors_resolve() {
        assert_eq!(resolve_theme_color(Some("#123abc".to_string())), "#123abc");
        assert_eq!(resolve_theme_color(None), "#000000");

        // Hex declarations come back as written, without probing.
        assert_eq!(
            resolve_color_property(" #abc ", || panic!("no probe needed")).as_deref(),
            Some("#abc")
        );
        assert_eq!(
            resolve_color_property("#123abcff", || panic!("no probe needed")).as_deref(),
            Some("#123abcff")
        );
        // Relative colors resolve through the probe's computed color.
        assert_eq!(
            resolve_color_property("oklch(0.7 0.1 20)", || "rgb(213, 0, 0)".to_string()).as_deref(),
            Some("#d50000")
        );
        assert_eq!(
            resolve_color_property("var(--x)", || "rgba(213, 0, 0, 0.5)".to_string()).as_deref(),
            Some("#d5000080")
        );
        assert_eq!(
            resolve_color_property("var(--x)", || "color(srgb 1 0 0)".to_string()).as_deref(),
            Some("#ff0000")
        );
        assert_eq!(
            resolve_color_property("var(--x)", || "transparent".to_string()),
            None
        );
    }

    #[test]
    fn random_colors_pick_by_fraction() {
        assert_eq!(get_random_color(0.0).unwrap().name, "Red");
        assert_eq!(
            get_random_color(0.999).unwrap().name,
            COLORS[COLORS.len() - 1].name
        );
        assert_eq!(get_random_color(1.0), None);
        assert_eq!(get_random_color_class(0.0).as_deref(), Some("mainRed"));
    }

    #[test]
    fn luminance_picks_black_or_white_text() {
        assert_eq!(calculate_color_luminance("#ffffff"), "#000000");
        assert_eq!(calculate_color_luminance("#000000"), "#FFFFFF");
        assert_eq!(calculate_color_luminance("#fff"), "#000000");
        assert_eq!(calculate_color_luminance("rgb(255, 255, 255)"), "#000000");
        assert_eq!(calculate_color_luminance("rgb(0, 0, 0)"), "#FFFFFF");
        // Unparseable colors get white.
        assert_eq!(calculate_color_luminance("#zzzzzz"), "#FFFFFF");
        assert_eq!(calculate_color_luminance("red"), "#FFFFFF");
    }

    #[test]
    fn profile_text_color_derives_from_opaque_backgrounds() {
        assert_eq!(
            get_profile_text_color(Some(THEME_BG_COLOR), Some("#123456")).as_deref(),
            Some(THEME_TEXT_COLOR)
        );
        assert_eq!(
            get_profile_text_color(Some("#ffffff"), Some("#ffffff")).as_deref(),
            Some("#000000")
        );
        assert_eq!(
            get_profile_text_color(Some("#000"), None).as_deref(),
            Some("#FFFFFF")
        );
        assert_eq!(
            get_profile_text_color(Some("#000000ff"), None).as_deref(),
            Some("#FFFFFF")
        );
        // Translucent backgrounds keep the stored text color.
        assert_eq!(
            get_profile_text_color(Some("#00000080"), Some("#123456")).as_deref(),
            Some("#123456")
        );
        assert_eq!(
            get_profile_text_color(None, Some("#123456")).as_deref(),
            Some("#123456")
        );
        assert_eq!(get_profile_text_color(None, None), None);
    }
}

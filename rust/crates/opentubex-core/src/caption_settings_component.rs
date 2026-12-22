//! Pure decision parts of
//! `src/renderer/components/Settings/Playback/CaptionSettings.vue`.
//!
//! Caller boundary: Vue reactivity, the store, i18n names, the caption
//! style computation from `helpers/player/caption-settings.js`, and
//! `Intl.DisplayNames`/`Collator` stay with the caller. It passes the
//! palettes, option lists, and localized names in.

/// One row of the style controls, in display order. Sliders have no
/// options to name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StyleControl {
    pub setting: &'static str,
    pub icon: &'static str,
    pub slider: bool,
}

pub const STYLE_CONTROLS: [StyleControl; 8] = [
    StyleControl {
        setting: "fontFamily",
        icon: "font",
        slider: false,
    },
    StyleControl {
        setting: "fontColor",
        icon: "text-color",
        slider: false,
    },
    StyleControl {
        setting: "fontOpacity",
        icon: "opacity",
        slider: false,
    },
    StyleControl {
        setting: "fontScaleFactor",
        icon: "expand",
        slider: true,
    },
    StyleControl {
        setting: "backgroundColor",
        icon: "fill-color",
        slider: false,
    },
    StyleControl {
        setting: "backgroundOpacity",
        icon: "circle-half-stroke",
        slider: true,
    },
    StyleControl {
        setting: "characterEdgeStyle",
        icon: "palette",
        slider: false,
    },
    StyleControl {
        setting: "positionArea",
        icon: "border-all",
        slider: false,
    },
];

pub const SECTION_ICON: &str = "closed-captioning";
pub const PREFERRED_LANGUAGE_ICON: &str = "language";
pub const RESET_ICON: &str = "arrow-rotate-left";

/// Preview anchor classes from `positionArea`: `DEFAULT` is bottom
/// center, otherwise `ROW_COLUMN` with a missing column as center.
pub fn preview_position_classes(position_area: &str) -> (String, String) {
    let (row, column) = if position_area == "DEFAULT" {
        ("BOTTOM", "CENTER")
    } else {
        match position_area.split_once('_') {
            Some((row, column)) => (row, column.split('_').next().unwrap_or("CENTER")),
            None => (position_area, "CENTER"),
        }
    };
    (
        format!("captionRow-{}", row.to_ascii_lowercase()),
        format!("captionColumn-{}", column.to_ascii_lowercase()),
    )
}

/// Opacity option label; `None` is the localized "Default" the caller
/// supplies.
pub fn opacity_name(opacity: Option<f64>) -> Option<String> {
    opacity.map(|value| format!("{}%", (value * 100.0).round() as i64))
}

/// Opacities that aren't offered, which the settings allowed before, stay
/// selectable: a missing current value is appended.
pub fn opacity_option_values(offered: &[Option<f64>], current: Option<f64>) -> Vec<Option<f64>> {
    let mut values = offered.to_vec();
    if !values.contains(&current) {
        values.push(current);
    }
    values
}

/// Colors that aren't in the palette stay selectable, appended the same
/// way. The default color (empty string) has no swatch of its own, so it
/// gets an empty one.
pub fn color_option_values(palette: &[&str], current: &str) -> Vec<String> {
    let mut colors: Vec<String> = palette.iter().map(|color| color.to_string()).collect();
    if !colors.iter().any(|color| color == current) {
        colors.push(current.to_string());
    }
    colors
}

pub fn color_swatch(color: &str) -> Option<&str> {
    if color.is_empty() {
        None
    } else {
        Some(color)
    }
}

/// Select values are the string form of each option value, with `null`
/// as the empty string.
pub fn option_select_value(value: Option<&str>) -> &str {
    value.unwrap_or("")
}

pub fn numeric_option_select_value(value: Option<f64>) -> String {
    match value {
        None => String::new(),
        Some(value) => format_js_number(value),
    }
}

/// JS `String(number)` for the short decimals these settings hold.
fn format_js_number(value: f64) -> String {
    if value == value.trunc() && value.abs() < 1e15 {
        format!("{}", value as i64)
    } else {
        let text = format!("{value}");
        text
    }
}

/// Resolves a chosen select value back to its option, by position.
pub fn find_option_index(select_values: &[String], chosen: &str) -> Option<usize> {
    select_values.iter().position(|value| value == chosen)
}

/// Slider props are percents: the shown value rounds, bounds and step
/// scale by 100, input divides back.
pub fn slider_percent_value(value: f64) -> i64 {
    (value * 100.0).round() as i64
}

pub fn slider_percent_bound(bound: f64) -> f64 {
    bound * 100.0
}

pub fn slider_input_value(percent: f64) -> f64 {
    percent / 100.0
}

/// The background-opacity slider shows the default background's opacity
/// until it gets one of its own.
pub fn background_opacity_slider_value(current: Option<f64>, default_opacity: f64) -> f64 {
    current.unwrap_or(default_opacity)
}

/// A slider dragged back to its saved value stops previewing.
pub fn preview_slider_value(value: f64, saved_value: f64) -> Option<f64> {
    if value == saved_value {
        None
    } else {
        Some(value)
    }
}

/// Whether a setting differs from its default (`Object.is` in the
/// source; identical bit patterns count as unchanged here).
pub fn is_setting_changed<T: PartialEq>(current: &T, default: &T) -> bool {
    current != default
}

/// Caption language display name: the localized name unless it is just
/// the code again, then the fallback name, then the code.
pub fn caption_locale_name<'a>(
    code: &'a str,
    localized_name: Option<&'a str>,
    fallback_name: Option<&'a str>,
) -> &'a str {
    match localized_name {
        Some(name) if !name.is_empty() && name != code => name,
        _ => fallback_name.unwrap_or(code),
    }
}

/// The preferred-language select value: the canonical code when it is
/// among the offered values, otherwise the empty "application language"
/// entry.
pub fn preferred_caption_select_value<'a>(canonical: &'a str, offered_values: &[&str]) -> &'a str {
    if offered_values.contains(&canonical) {
        canonical
    } else {
        ""
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preview_position() {
        assert_eq!(
            preview_position_classes("DEFAULT"),
            (
                "captionRow-bottom".to_string(),
                "captionColumn-center".to_string()
            )
        );
        assert_eq!(
            preview_position_classes("TOP_LEFT"),
            (
                "captionRow-top".to_string(),
                "captionColumn-left".to_string()
            )
        );
        assert_eq!(
            preview_position_classes("MIDDLE"),
            (
                "captionRow-middle".to_string(),
                "captionColumn-center".to_string()
            )
        );
    }

    #[test]
    fn opacity_options_keep_legacy_values() {
        assert_eq!(opacity_name(None), None);
        assert_eq!(opacity_name(Some(0.75)).as_deref(), Some("75%"));
        assert_eq!(opacity_name(Some(0.005)).as_deref(), Some("1%"));
        let offered = [None, Some(0.5), Some(1.0)];
        assert_eq!(
            opacity_option_values(&offered, Some(0.5)),
            vec![None, Some(0.5), Some(1.0)]
        );
        assert_eq!(
            opacity_option_values(&offered, Some(0.25)),
            vec![None, Some(0.5), Some(1.0), Some(0.25)]
        );
        assert_eq!(
            opacity_option_values(&[Some(0.5)], None),
            vec![Some(0.5), None]
        );
    }

    #[test]
    fn color_options_and_swatches() {
        let palette = ["", "#ffffff", "#000000"];
        assert_eq!(
            color_option_values(&palette, "#ffffff"),
            ["", "#ffffff", "#000000"]
        );
        assert_eq!(
            color_option_values(&palette, "#123456"),
            ["", "#ffffff", "#000000", "#123456"]
        );
        assert_eq!(color_swatch(""), None);
        assert_eq!(color_swatch("#fff"), Some("#fff"));
    }

    #[test]
    fn select_values_and_lookup() {
        assert_eq!(option_select_value(None), "");
        assert_eq!(option_select_value(Some("serif")), "serif");
        assert_eq!(numeric_option_select_value(None), "");
        assert_eq!(numeric_option_select_value(Some(0.75)), "0.75");
        assert_eq!(numeric_option_select_value(Some(1.0)), "1");
        let values = vec!["".to_string(), "0.5".to_string(), "1".to_string()];
        assert_eq!(find_option_index(&values, "0.5"), Some(1));
        assert_eq!(find_option_index(&values, "missing"), None);
    }

    #[test]
    fn slider_math() {
        assert_eq!(slider_percent_value(0.756), 76);
        assert_eq!(slider_percent_bound(0.05), 5.0);
        assert_eq!(slider_input_value(75.0), 0.75);
        assert_eq!(background_opacity_slider_value(None, 0.8), 0.8);
        assert_eq!(background_opacity_slider_value(Some(0.3), 0.8), 0.3);
        assert_eq!(preview_slider_value(0.8, 0.8), None);
        assert_eq!(preview_slider_value(0.9, 0.8), Some(0.9));
        assert!(is_setting_changed(&"serif", &"sans"));
        assert!(!is_setting_changed(&0.75, &0.75));
    }

    #[test]
    fn locale_names_and_preferred_value() {
        assert_eq!(caption_locale_name("en", Some("English"), None), "English");
        assert_eq!(
            caption_locale_name("xx", Some("xx"), Some("Fallback")),
            "Fallback"
        );
        assert_eq!(caption_locale_name("xx", None, None), "xx");
        assert_eq!(
            caption_locale_name("xx", Some(""), Some("Fallback")),
            "Fallback"
        );
        assert_eq!(
            preferred_caption_select_value("en", &["", "en", "de"]),
            "en"
        );
        assert_eq!(preferred_caption_select_value("fr", &["", "en"]), "");
        assert_eq!(STYLE_CONTROLS.len(), 8);
        assert_eq!(STYLE_CONTROLS[3].setting, "fontScaleFactor");
        assert!(STYLE_CONTROLS[3].slider && STYLE_CONTROLS[5].slider);
    }
}

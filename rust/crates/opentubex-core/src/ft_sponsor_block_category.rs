//! Port of the pure logic in
//! `src/renderer/components/FtSponsorBlockCategory/FtSponsorBlockCategory.vue`.
//!
//! Caller boundary: rendering, the store getters and dispatches, the
//! default settings, the color palettes and names, color translations,
//! reading the tile's computed `--primary-color`, and the color picker
//! stay with the caller. This module holds the category table, the skip
//! options, the effective values, and the color choice rules. There is
//! no JS unit test for this component; the tests below follow the
//! source branches.

/// `SKIP_VALUES`: the skip options every category but highlight offers.
pub const SKIP_VALUES: [&str; 4] = ["autoSkip", "promptToSkip", "showInSeekBar", "doNothing"];
/// `HIGHLIGHT_SKIP_VALUES`: highlights can't auto-skip.
pub const HIGHLIGHT_SKIP_VALUES: [&str; 3] = ["promptToSkip", "showInSeekBar", "doNothing"];
/// The color picker's starting preset hex before the tile is read.
pub const DEFAULT_PRESET_HEX: &str = "#000000";
/// The custom-color picker does not allow alpha.
pub const PICKER_ALLOW_ALPHA: bool = false;

/// One SponsorBlock category row: its setting key suffix, the store
/// dispatch that updates it, and its translation keys.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Category {
    pub name: &'static str,
    pub setting_suffix: &'static str,
    pub dispatch_action: &'static str,
    pub name_key: &'static str,
    pub description_key: &'static str,
}

/// The ten categories the component knows, in source order.
pub const CATEGORIES: [Category; 10] = [
    Category {
        name: "sponsor",
        setting_suffix: "Sponsor",
        dispatch_action: "updateSponsorBlockSponsor",
        name_key: "Video.Sponsor Block category.sponsor",
        description_key: "Settings.SponsorBlock Settings.Category Descriptions.sponsor",
    },
    Category {
        name: "self-promotion",
        setting_suffix: "SelfPromo",
        dispatch_action: "updateSponsorBlockSelfPromo",
        name_key: "Video.Sponsor Block category.self-promotion",
        description_key: "Settings.SponsorBlock Settings.Category Descriptions.self-promotion",
    },
    Category {
        name: "interaction",
        setting_suffix: "Interaction",
        dispatch_action: "updateSponsorBlockInteraction",
        name_key: "Video.Sponsor Block category.interaction",
        description_key: "Settings.SponsorBlock Settings.Category Descriptions.interaction",
    },
    Category {
        name: "intro",
        setting_suffix: "Intro",
        dispatch_action: "updateSponsorBlockIntro",
        name_key: "Video.Sponsor Block category.intro",
        description_key: "Settings.SponsorBlock Settings.Category Descriptions.intro",
    },
    Category {
        name: "outro",
        setting_suffix: "Outro",
        dispatch_action: "updateSponsorBlockOutro",
        name_key: "Video.Sponsor Block category.outro",
        description_key: "Settings.SponsorBlock Settings.Category Descriptions.outro",
    },
    Category {
        name: "recap",
        setting_suffix: "Recap",
        dispatch_action: "updateSponsorBlockRecap",
        name_key: "Video.Sponsor Block category.recap",
        description_key: "Settings.SponsorBlock Settings.Category Descriptions.recap",
    },
    Category {
        name: "hook",
        setting_suffix: "Hook",
        dispatch_action: "updateSponsorBlockHook",
        name_key: "Video.Sponsor Block category.hook",
        description_key: "Settings.SponsorBlock Settings.Category Descriptions.hook",
    },
    Category {
        name: "music offtopic",
        setting_suffix: "MusicOffTopic",
        dispatch_action: "updateSponsorBlockMusicOffTopic",
        name_key: "Video.Sponsor Block category.music offtopic",
        description_key: "Settings.SponsorBlock Settings.Category Descriptions.music offtopic",
    },
    Category {
        name: "filler",
        setting_suffix: "Filler",
        dispatch_action: "updateSponsorBlockFiller",
        name_key: "Video.Sponsor Block category.filler",
        description_key: "Settings.SponsorBlock Settings.Category Descriptions.filler",
    },
    Category {
        name: "highlight",
        setting_suffix: "Highlight",
        dispatch_action: "updateSponsorBlockHighlight",
        name_key: "Video.Sponsor Block category.highlight",
        description_key: "Settings.SponsorBlock Settings.Category Descriptions.highlight",
    },
];

/// The category row for a name, or none for an unknown category.
pub fn category(name: &str) -> Option<Category> {
    CATEGORIES.iter().copied().find(|entry| entry.name == name)
}

/// `settingKey`: `sponsorBlock` plus the suffix. An unknown category
/// interpolates `undefined`, as the source's lookup does.
pub fn setting_key(category_name: &str) -> String {
    match category(category_name) {
        Some(entry) => format!("sponsorBlock{}", entry.setting_suffix),
        None => "sponsorBlockundefined".to_string(),
    }
}

/// `translatedCategoryName`: the name key, empty for unknown.
pub fn category_name_key(category_name: &str) -> &'static str {
    category(category_name).map_or("", |entry| entry.name_key)
}

/// `translatedCategoryDescription`: the description key, empty for
/// unknown.
pub fn category_description_key(category_name: &str) -> &'static str {
    category(category_name).map_or("", |entry| entry.description_key)
}

/// The dispatch `updateSponsorCategory` calls; unknown categories
/// dispatch nothing.
pub fn dispatch_action(category_name: &str) -> Option<&'static str> {
    category(category_name).map(|entry| entry.dispatch_action)
}

/// `selectableSkipValues`.
pub fn selectable_skip_values(category_name: &str) -> &'static [&'static str] {
    if category_name == "highlight" {
        &HIGHLIGHT_SKIP_VALUES
    } else {
        &SKIP_VALUES
    }
}

/// The translation key of a skip option's name.
pub fn skip_name_key(value: &str) -> Option<&'static str> {
    match value {
        "autoSkip" => Some("Settings.SponsorBlock Settings.Skip Options.Auto Skip"),
        "promptToSkip" => Some("Settings.SponsorBlock Settings.Skip Options.Prompt To Skip"),
        "showInSeekBar" => Some("Settings.SponsorBlock Settings.Skip Options.Show In Seek Bar"),
        "doNothing" => Some("Settings.SponsorBlock Settings.Skip Options.Do Nothing"),
        _ => None,
    }
}

/// `skipNames`: the name keys in selectable order.
pub fn skip_name_keys(category_name: &str) -> Vec<&'static str> {
    selectable_skip_values(category_name)
        .iter()
        .filter_map(|value| skip_name_key(value))
        .collect()
}

/// `SKIP_ICONS`: the icon of a skip option.
pub fn skip_icon(value: &str) -> Option<[&'static str; 2]> {
    match value {
        "autoSkip" => Some(["fas", "forward-step"]),
        "promptToSkip" => Some(["fas", "message"]),
        "showInSeekBar" => Some(["fas", "seek-bar-marker"]),
        "doNothing" => Some(["fas", "eye-slash"]),
        _ => None,
    }
}

/// `skipIcons`: the icons in selectable order.
pub fn skip_icons(category_name: &str) -> Vec<[&'static str; 2]> {
    selectable_skip_values(category_name)
        .iter()
        .filter_map(|value| skip_icon(value))
        .collect()
}

/// A category's stored `{ color, skip }` values.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SponsorBlockValues {
    pub color: String,
    pub skip: String,
}

/// `sponsorBlockValues`: the stored values, except a highlight stored
/// as `autoSkip` reads as `promptToSkip`. The stored value itself is
/// untouched, so unrelated updates keep it.
pub fn effective_values(category_name: &str, stored: &SponsorBlockValues) -> SponsorBlockValues {
    let mut values = stored.clone();
    if category_name == "highlight" && values.skip == "autoSkip" {
        values.skip = "promptToSkip".to_string();
    }
    values
}

/// `isValueChanged`: `Object.is` against the default, which for these
/// strings is plain inequality.
pub fn is_value_changed(current: &str, default: &str) -> bool {
    current != default
}

/// `updateColor`'s payload: the stored values with the color replaced.
pub fn with_color(stored: &SponsorBlockValues, color: &str) -> SponsorBlockValues {
    SponsorBlockValues {
        color: color.to_string(),
        skip: stored.skip.clone(),
    }
}

/// `updateSkipOption`'s payload: the stored values with the skip
/// replaced.
pub fn with_skip(stored: &SponsorBlockValues, skip: &str) -> SponsorBlockValues {
    SponsorBlockValues {
        color: stored.color.clone(),
        skip: skip.to_string(),
    }
}

/// Which property a reset or change check names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Property {
    Color,
    Skip,
}

/// `resetValue`'s payload: the stored values with one property back at
/// its default.
pub fn reset_property(
    stored: &SponsorBlockValues,
    property: Property,
    defaults: &SponsorBlockValues,
) -> SponsorBlockValues {
    match property {
        Property::Color => with_color(stored, &defaults.color),
        Property::Skip => with_skip(stored, &defaults.skip),
    }
}

/// The current value of a property in the effective values, as
/// `isValueChanged` reads it.
pub fn property_value(values: &SponsorBlockValues, property: Property) -> &str {
    match property {
        Property::Color => &values.color,
        Property::Skip => &values.skip,
    }
}

/// `isHexColor` from the colors helper: exactly `#` plus six hex
/// digits, either case.
pub fn is_hex_color(value: &str) -> bool {
    let bytes = value.as_bytes();
    bytes.len() == 7 && bytes[0] == b'#' && bytes[1..].iter().all(u8::is_ascii_hexdigit)
}

/// `customColorSelected`.
pub fn custom_color_selected(color: &str) -> bool {
    is_hex_color(color)
}

/// `presetColor`: the preset the category uses, or none for a custom
/// color. An unknown preset name falls back to the default color.
pub fn preset_color<'a>(
    color: &'a str,
    color_names: &[&str],
    default_color: &'a str,
) -> Option<&'a str> {
    if custom_color_selected(color) {
        None
    } else if color_names.contains(&color) {
        Some(color)
    } else {
        Some(default_color)
    }
}

/// `tileClass`: presets show through the same `main` color classes as
/// the seek bar's markers, unless a draft color is being edited.
pub fn tile_class(draft_color: Option<&str>, preset: Option<&str>) -> Option<String> {
    match (draft_color, preset) {
        (None, Some(preset)) => Some(format!("main{preset}")),
        _ => None,
    }
}

/// `tileStyle`'s `--primary-color`: present only without a tile class,
/// showing the draft while editing, else the stored color.
pub fn tile_style_color(
    tile_class: Option<&str>,
    draft_color: Option<&str>,
    color: &str,
) -> Option<String> {
    if tile_class.is_some() {
        None
    } else {
        Some(draft_color.unwrap_or(color).to_string())
    }
}

/// `calculateColorLuminance` from the colors helper: the check color
/// that reads on the given color, black on light colors and white on
/// dark or unparseable ones.
pub fn calculate_color_luminance(color_value: &str) -> &'static str {
    let values = color_components(color_value);
    let Some([red, green, blue]) = values else {
        return "#FFFFFF";
    };
    let luminance = (0.299 * red + 0.587 * green + 0.114 * blue) / 255.0;
    if luminance > 0.5 {
        "#000000"
    } else {
        "#FFFFFF"
    }
}

/// The first three numeric components, as the helper reads them: hex
/// pairs after `#` (a four-character value doubles each digit), else
/// the first three numbers in the string. A missing or unparseable
/// component yields none, which the helper treats as white.
pub fn color_components(color_value: &str) -> Option<[f64; 3]> {
    if let Some(hex) = color_value.strip_prefix('#') {
        let cut: String = if color_value.len() == 4 {
            hex.chars().flat_map(|digit| [digit, digit]).collect()
        } else {
            hex.chars().take(6).collect()
        };
        let mut components = [0.0; 3];
        for (index, component) in components.iter_mut().enumerate() {
            let pair: String = cut.chars().skip(index * 2).take(2).collect();
            *component = parse_hex_prefix(&pair)?;
        }
        Some(components)
    } else {
        let numbers = extract_numbers(color_value);
        if numbers.len() < 3 {
            return None;
        }
        Some([numbers[0], numbers[1], numbers[2]])
    }
}

/// `parseInt(text, 16)`: the longest leading hex run, none when there
/// is no leading hex digit.
pub fn parse_hex_prefix(text: &str) -> Option<f64> {
    let digits: String = text.chars().take_while(char::is_ascii_hexdigit).collect();
    if digits.is_empty() {
        None
    } else {
        i64::from_str_radix(&digits, 16)
            .ok()
            .map(|value| value as f64)
    }
}

/// The numbers the helper's `/\d+(\.\d+)?/g` match finds.
pub fn extract_numbers(text: &str) -> Vec<f64> {
    let chars: Vec<char> = text.chars().collect();
    let mut numbers = Vec::new();
    let mut index = 0;
    while index < chars.len() {
        if chars[index].is_ascii_digit() {
            let start = index;
            while index < chars.len() && chars[index].is_ascii_digit() {
                index += 1;
            }
            if index + 1 < chars.len() && chars[index] == '.' && chars[index + 1].is_ascii_digit() {
                index += 1;
                while index < chars.len() && chars[index].is_ascii_digit() {
                    index += 1;
                }
            }
            let literal: String = chars[start..index].iter().collect();
            if let Ok(value) = literal.parse::<f64>() {
                numbers.push(value);
            }
        } else {
            index += 1;
        }
    }
    numbers
}

/// `customSwatchStyle`: the custom swatch shows the custom color while
/// one is used or edited, with its check color. Returns the
/// `--swatch-color` and `--swatch-check-color` pair.
pub fn custom_swatch_style(
    draft_color: Option<&str>,
    color: &str,
) -> Option<(String, &'static str)> {
    let shown = match draft_color {
        Some(draft) => Some(draft),
        None if custom_color_selected(color) => Some(color),
        None => None,
    }?;
    Some((shown.to_string(), calculate_color_luminance(shown)))
}

/// Whether the preset hex is re-read from the tile: only while a
/// preset shows and no draft covers it, and the tile exists. While a
/// draft shows, the tile has its color instead of the preset's.
pub fn preset_hex_read(preset: Option<&str>, draft_color: Option<&str>, tile_exists: bool) -> bool {
    preset.is_some() && draft_color.is_none() && tile_exists
}

/// The preset hex after a read: the resolved `--primary-color`, or
/// black when it does not resolve.
pub fn preset_hex_after_read(resolved: Option<&str>) -> String {
    resolved.unwrap_or(DEFAULT_PRESET_HEX).to_string()
}

/// `startColor`: the picker starts from the current color, so a custom
/// color is a small change from a preset. Lowercased.
pub fn start_color(custom_selected: bool, color: &str, preset_hex: &str) -> String {
    if custom_selected {
        color.to_lowercase()
    } else {
        preset_hex.to_lowercase()
    }
}

/// `pickerColor`: the draft while editing, else the start color.
pub fn picker_color<'a>(draft_color: Option<&'a str>, start: &'a str) -> &'a str {
    draft_color.unwrap_or(start)
}

/// `applyCustomColor`: the color to store, lowercased, only when a
/// draft exists and differs from the start color. The draft clears
/// either way, which the caller does.
pub fn apply_custom_color(draft_color: Option<&str>, start: &str) -> Option<String> {
    let draft = draft_color?;
    let lowered = draft.to_lowercase();
    if lowered != start {
        Some(lowered)
    } else {
        None
    }
}

/// `paletteColors`: the named palette's colors, empty for an unknown
/// palette. The caller supplies the palettes as name/color-list pairs.
pub fn palette_colors<'a, T>(palettes: &'a [(&str, Vec<T>)], palette_name: &str) -> &'a [T] {
    palettes
        .iter()
        .find(|(name, _)| *name == palette_name)
        .map_or(&[], |(_, colors)| colors.as_slice())
}

/// Whether a swatch radio is checked: the stored color is that preset.
pub fn swatch_checked(color: &str, swatch_name: &str) -> bool {
    color == swatch_name
}

/// The swatch face class: the `main` class of the preset name.
pub fn swatch_face_class(swatch_name: &str) -> String {
    format!("main{swatch_name}")
}

/// The swatches' radiogroup label: category name, colon, the category
/// color label.
pub fn swatches_aria_label(category_label: &str, category_color_label: &str) -> String {
    format!("{category_label}: {category_color_label}")
}

/// The custom color picker's label, in the same shape.
pub fn custom_color_label(category_label: &str, custom_color_label: &str) -> String {
    format!("{category_label}: {custom_color_label}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn values(color: &str, skip: &str) -> SponsorBlockValues {
        SponsorBlockValues {
            color: color.to_string(),
            skip: skip.to_string(),
        }
    }

    #[test]
    fn category_table_and_unknown_category() {
        assert_eq!(CATEGORIES.len(), 10);
        assert_eq!(setting_key("sponsor"), "sponsorBlockSponsor");
        assert_eq!(setting_key("self-promotion"), "sponsorBlockSelfPromo");
        assert_eq!(setting_key("music offtopic"), "sponsorBlockMusicOffTopic");
        assert_eq!(setting_key("unknown"), "sponsorBlockundefined");
        assert_eq!(
            category_name_key("highlight"),
            "Video.Sponsor Block category.highlight"
        );
        assert_eq!(category_name_key("unknown"), "");
        assert_eq!(category_description_key("unknown"), "");
        assert_eq!(dispatch_action("filler"), Some("updateSponsorBlockFiller"));
        assert_eq!(dispatch_action("unknown"), None);
    }

    #[test]
    fn highlight_cannot_auto_skip() {
        assert_eq!(selectable_skip_values("sponsor"), &SKIP_VALUES[..]);
        assert_eq!(
            selectable_skip_values("highlight"),
            &HIGHLIGHT_SKIP_VALUES[..]
        );
        assert_eq!(skip_name_keys("highlight").len(), 3);
        assert_eq!(skip_icons("sponsor").len(), 4);
        assert_eq!(skip_icon("autoSkip"), Some(["fas", "forward-step"]));
        assert_eq!(skip_icon("bogus"), None);
        assert_eq!(skip_name_key("bogus"), None);
    }

    #[test]
    fn highlight_auto_skip_reads_as_prompt_but_stays_stored() {
        let stored = values("Yellow", "autoSkip");
        let effective = effective_values("highlight", &stored);
        assert_eq!(effective.skip, "promptToSkip");
        assert_eq!(stored.skip, "autoSkip");
        // Other categories and other values pass through.
        assert_eq!(effective_values("sponsor", &stored).skip, "autoSkip");
        assert_eq!(
            effective_values("highlight", &values("Yellow", "doNothing")).skip,
            "doNothing"
        );
        // Updating the color keeps the stored autoSkip.
        assert_eq!(with_color(&stored, "Red").skip, "autoSkip");
    }

    #[test]
    fn updates_and_resets_keep_the_other_property() {
        let stored = values("Red", "autoSkip");
        let defaults = values("Green", "showInSeekBar");
        assert_eq!(with_skip(&stored, "doNothing"), values("Red", "doNothing"));
        assert_eq!(
            reset_property(&stored, Property::Color, &defaults),
            values("Green", "autoSkip")
        );
        assert_eq!(
            reset_property(&stored, Property::Skip, &defaults),
            values("Red", "showInSeekBar")
        );
        assert_eq!(property_value(&stored, Property::Color), "Red");
        assert!(is_value_changed("Red", "Green"));
        assert!(!is_value_changed("Red", "Red"));
    }

    #[test]
    fn hex_color_detection() {
        assert!(is_hex_color("#a1B2c3"));
        assert!(custom_color_selected("#000000"));
        assert!(!is_hex_color("#abc"));
        assert!(!is_hex_color("#a1b2c3d4"));
        assert!(!is_hex_color("a1b2c3"));
        assert!(!is_hex_color("#gggggg"));
        assert!(!is_hex_color("Red"));
        assert!(!is_hex_color(""));
    }

    #[test]
    fn preset_color_fallbacks() {
        let names = ["Red", "Green", "Blue"];
        assert_eq!(preset_color("Red", &names, "Green"), Some("Red"));
        assert_eq!(preset_color("Mauve", &names, "Green"), Some("Green"));
        assert_eq!(preset_color("#123456", &names, "Green"), None);
    }

    #[test]
    fn tile_class_and_style() {
        assert_eq!(tile_class(None, Some("Red")).as_deref(), Some("mainRed"));
        assert_eq!(tile_class(Some("#123456"), Some("Red")), None);
        assert_eq!(tile_class(None, None), None);
        assert_eq!(tile_style_color(Some("mainRed"), None, "Red"), None);
        assert_eq!(
            tile_style_color(None, Some("#123456"), "Red").as_deref(),
            Some("#123456")
        );
        assert_eq!(
            tile_style_color(None, None, "#abcdef").as_deref(),
            Some("#abcdef")
        );
    }

    #[test]
    fn luminance_picks_the_readable_check_color() {
        assert_eq!(calculate_color_luminance("#ffffff"), "#000000");
        assert_eq!(calculate_color_luminance("#000000"), "#FFFFFF");
        // Four-character hex doubles each digit: #fff is white.
        assert_eq!(calculate_color_luminance("#fff"), "#000000");
        assert_eq!(calculate_color_luminance("#000"), "#FFFFFF");
        // rgb() text reads its first three numbers.
        assert_eq!(calculate_color_luminance("rgb(255, 255, 255)"), "#000000");
        assert_eq!(calculate_color_luminance("rgb(0, 0, 0)"), "#FFFFFF");
        // Unparseable and short values fall back to white.
        assert_eq!(calculate_color_luminance("Red"), "#FFFFFF");
        assert_eq!(calculate_color_luminance("rgb(255, 255)"), "#FFFFFF");
        assert_eq!(calculate_color_luminance("#zz0000"), "#FFFFFF");
    }

    #[test]
    fn color_component_parsing_edges() {
        assert_eq!(color_components("#ff8000"), Some([255.0, 128.0, 0.0]));
        // parseInt keeps a leading hex run: "1z" reads as 1.
        assert_eq!(parse_hex_prefix("1z"), Some(1.0));
        assert_eq!(parse_hex_prefix("zz"), None);
        assert_eq!(
            extract_numbers("rgba(10, 20.5, 30, 0.5)"),
            vec![10.0, 20.5, 30.0, 0.5]
        );
        assert!(extract_numbers("no numbers").is_empty());
    }

    #[test]
    fn custom_swatch_shows_draft_or_custom_color() {
        assert_eq!(
            custom_swatch_style(Some("#ffffff"), "Red"),
            Some(("#ffffff".to_string(), "#000000"))
        );
        assert_eq!(
            custom_swatch_style(None, "#000000"),
            Some(("#000000".to_string(), "#FFFFFF"))
        );
        assert_eq!(custom_swatch_style(None, "Red"), None);
    }

    #[test]
    fn preset_hex_reading_rules() {
        assert!(preset_hex_read(Some("Red"), None, true));
        assert!(!preset_hex_read(Some("Red"), Some("#123456"), true));
        assert!(!preset_hex_read(None, None, true));
        assert!(!preset_hex_read(Some("Red"), None, false));
        assert_eq!(preset_hex_after_read(Some("#ff0000")), "#ff0000");
        assert_eq!(preset_hex_after_read(None), "#000000");
    }

    #[test]
    fn picker_start_and_apply() {
        assert_eq!(start_color(true, "#AABBCC", "#000000"), "#aabbcc");
        assert_eq!(start_color(false, "Red", "#FF0000"), "#ff0000");
        assert_eq!(picker_color(Some("#111111"), "#ff0000"), "#111111");
        assert_eq!(picker_color(None, "#ff0000"), "#ff0000");
        assert_eq!(
            apply_custom_color(Some("#AABBCC"), "#ff0000").as_deref(),
            Some("#aabbcc")
        );
        // Same color in another case stores nothing.
        assert_eq!(apply_custom_color(Some("#FF0000"), "#ff0000"), None);
        assert_eq!(apply_custom_color(None, "#ff0000"), None);
    }

    #[test]
    fn palette_lookup_and_swatch_labels() {
        let palettes = vec![("default", vec!["Red", "Green"]), ("pastel", vec!["Pink"])];
        assert_eq!(palette_colors(&palettes, "pastel"), ["Pink"]);
        assert!(palette_colors(&palettes, "missing").is_empty());
        assert!(swatch_checked("Red", "Red"));
        assert!(!swatch_checked("#ff0000", "Red"));
        assert_eq!(swatch_face_class("Red"), "mainRed");
        assert_eq!(
            swatches_aria_label("Sponsor", "Category Color"),
            "Sponsor: Category Color"
        );
        assert_eq!(
            custom_color_label("Sponsor", "Custom Color"),
            "Sponsor: Custom Color"
        );
    }
}

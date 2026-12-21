//! Caption settings, ported from
//! `src/renderer/helpers/player/caption-settings.js`.
//! The unit tests below mirror `tests/unit/caption-settings.test.mjs`.
//!
//! Shaka renders the captions and offers their style in the player's
//! captions menu, so the saved settings use the options of its text
//! displayer configuration. Positions, font families and edge styles
//! are saved by the names of Shaka's enums, colors and opacities as
//! Shaka takes them.

/// Keys of `shaka.config.PositionArea`.
pub const CAPTION_POSITION_AREAS: [&str; 10] = [
    "DEFAULT",
    "TOP_LEFT",
    "TOP_CENTER",
    "TOP_RIGHT",
    "CENTER_LEFT",
    "CENTER",
    "CENTER_RIGHT",
    "BOTTOM_LEFT",
    "BOTTOM_CENTER",
    "BOTTOM_RIGHT",
];

/// `shaka.config.FontFamily`, the default font family is the one of the app.
pub const CAPTION_FONT_FAMILIES: [(&str, &str); 5] = [
    ("DEFAULT", ""),
    (
        "MONOSPACED_SERIF",
        "\"Courier New\", Courier, \"Nimbus Mono L\", \"Cutive Mono\", monospace",
    ),
    (
        "PROPORTIONAL_SERIF",
        "\"Times New Roman\", Times, Georgia, Cambria, \"PT Serif Caption\", serif",
    ),
    (
        "MONOSPACED_SANS_SERIF",
        "\"Deja Vu Sans Mono\", \"Lucida Console\", Monaco, Consolas, \"PT Mono\", monospace",
    ),
    (
        "PROPORTIONAL_SANS_SERIF",
        "Roboto, Arial, Helvetica, Verdana, \"PT Sans Caption\", sans-serif",
    ),
];

/// Keys of `shaka.config.CharacterEdgeStyle`.
pub const CAPTION_EDGE_STYLES: [&str; 6] = [
    "DEFAULT",
    "NONE",
    "DROP_SHADOW",
    "RAISED",
    "DEPRESSED",
    "OUTLINE",
];

/// The colors of Shaka's color menus, an empty string keeps the color of
/// the captions.
pub const CAPTION_COLORS: [(&str, &str); 9] = [
    ("", "Default"),
    ("#fff", "White"),
    ("#ff0", "Yellow"),
    ("#0f0", "Green"),
    ("#0ff", "Cyan"),
    ("#00f", "Blue"),
    ("#f0f", "Magenta"),
    ("#f00", "Red"),
    ("#080808", "Black"),
];

/// The opacities of Shaka's opacity menus, `None` keeps the opacity of
/// the captions.
pub const CAPTION_FONT_OPACITIES: [Option<f64>; 5] =
    [None, Some(0.25), Some(0.5), Some(0.75), Some(1.0)];
/// Common background opacities, offered as presets beside the slider.
pub const CAPTION_BACKGROUND_OPACITIES: [Option<f64>; 6] = [
    None,
    Some(0.0),
    Some(0.25),
    Some(0.5),
    Some(0.75),
    Some(1.0),
];
/// The step of the background opacity slider.
pub const CAPTION_BACKGROUND_OPACITY_STEP: f64 = 0.05;

/// The range and step of the font size slider.
pub const MIN_CAPTION_FONT_SCALE_FACTOR: f64 = 0.5;
pub const MAX_CAPTION_FONT_SCALE_FACTOR: f64 = 4.0;
pub const CAPTION_FONT_SCALE_FACTOR_STEP: f64 = 0.05;

/// Common font sizes, offered as presets beside the slider.
pub const CAPTION_FONT_SCALE_FACTORS: [f64; 11] =
    [0.5, 0.75, 1.0, 1.25, 1.5, 1.75, 2.0, 2.5, 3.0, 3.5, 4.0];

// Player height at which captions get Shaka's font size (a 16:9 player
// at 960px wide). Captions scale with the player from there, so a 1080p
// fullscreen player shows them twice as large.
const REFERENCE_PLAYER_HEIGHT: f64 = 540.0;

// Keeps captions legible in tiny players, where a purely proportional
// size would be unreadable.
const MIN_CAPTION_PLAYER_SCALE: f64 = 0.5;

// Share of the player height a single line of captions may take up at most.
const MAX_CAPTION_FONT_SIZE_RATIO: f64 = 0.1;

// Shaka's font size for captions, which its font sizes scale.
const CAPTION_FONT_SIZE: f64 = 20.0;

#[derive(Debug, Clone, PartialEq)]
pub struct CaptionSettings {
    pub font_family: String,
    pub font_color: String,
    pub font_opacity: Option<f64>,
    pub font_scale_factor: f64,
    pub background_color: String,
    pub background_opacity: Option<f64>,
    pub character_edge_style: String,
    pub position_area: String,
}

/// Shaka's defaults, except for the position: YouTube positions some
/// cues, for example with position:63%, so the captions are kept at the
/// bottom center unless the user picks the default.
pub fn default_caption_settings() -> CaptionSettings {
    CaptionSettings {
        font_family: "DEFAULT".to_string(),
        font_color: String::new(),
        font_opacity: None,
        font_scale_factor: 1.0,
        background_color: String::new(),
        background_opacity: None,
        character_edge_style: "DEFAULT".to_string(),
        position_area: "BOTTOM_CENTER".to_string(),
    }
}

/// Anchors of the settings before Shaka's style options, which had no
/// centered row.
pub const LEGACY_ANCHORS: [(&str, &str); 6] = [
    ("top-left", "TOP_LEFT"),
    ("top-center", "TOP_CENTER"),
    ("top-right", "TOP_RIGHT"),
    ("bottom-left", "BOTTOM_LEFT"),
    ("bottom-center", "BOTTOM_CENTER"),
    ("bottom-right", "BOTTOM_RIGHT"),
];

/// Edge styles of the settings before Shaka's style options, and of the
/// Video.js player before them.
pub const LEGACY_EDGE_STYLES: [(&str, &str); 7] = [
    ("none", "DEFAULT"),
    ("outline", "OUTLINE"),
    ("uniform", "OUTLINE"),
    ("dropShadow", "DROP_SHADOW"),
    ("dropshadow", "DROP_SHADOW"),
    ("raised", "RAISED"),
    ("depressed", "DEPRESSED"),
];

/// One saved value as the parser sees it. Objects and arrays collapse
/// to `Other`: no setting reads inside them.
#[derive(Debug, Clone, PartialEq)]
pub enum CaptionValue {
    Str(String),
    Num(f64),
    Bool(bool),
    Null,
    Other,
}

/// Lowercases a color and shortens it to the form of Shaka's palette
/// when it is one of its colors. The colors the earlier settings had by
/// default become the default again.
fn normalize_color(value: Option<&CaptionValue>, legacy_default: &str) -> String {
    let Some(CaptionValue::Str(value)) = value else {
        return String::new();
    };
    let hex = value.strip_prefix('#').unwrap_or_default();
    if !(hex.len() == 3 || hex.len() == 6) || !hex.chars().all(|c| c.is_ascii_hexdigit()) {
        return String::new();
    }
    let mut color = value.to_lowercase();
    if color.len() == 4 {
        let digits: Vec<char> = color.chars().skip(1).collect();
        color = format!("#{0}{0}{1}{1}{2}{2}", digits[0], digits[1], digits[2]);
    }
    if color == legacy_default {
        return String::new();
    }
    let digits: Vec<char> = color.chars().collect();
    let short = if digits[1] == digits[2] && digits[3] == digits[4] && digits[5] == digits[6] {
        format!("#{}{}{}", digits[1], digits[3], digits[5])
    } else {
        color.clone()
    };
    if CAPTION_COLORS.iter().any(|(name, _)| *name == short) {
        short
    } else {
        color
    }
}

/// `Number.parseFloat`: the longest numeric prefix, if any.
fn parse_float_prefix(text: &str) -> Option<f64> {
    let text = text.trim_start();
    let mut end = 0;
    let bytes = text.as_bytes();
    if end < bytes.len() && (bytes[end] == b'+' || bytes[end] == b'-') {
        end += 1;
    }
    if text[end..].starts_with("Infinity") {
        return Some(if text.starts_with('-') {
            f64::NEG_INFINITY
        } else {
            f64::INFINITY
        });
    }
    let mut digits = false;
    while end < bytes.len() && bytes[end].is_ascii_digit() {
        end += 1;
        digits = true;
    }
    if end < bytes.len() && bytes[end] == b'.' {
        end += 1;
        while end < bytes.len() && bytes[end].is_ascii_digit() {
            end += 1;
            digits = true;
        }
    }
    if !digits {
        return None;
    }
    if end < bytes.len() && (bytes[end] == b'e' || bytes[end] == b'E') {
        let mut exponent_end = end + 1;
        if exponent_end < bytes.len()
            && (bytes[exponent_end] == b'+' || bytes[exponent_end] == b'-')
        {
            exponent_end += 1;
        }
        let exponent_digits = exponent_end;
        while exponent_end < bytes.len() && bytes[exponent_end].is_ascii_digit() {
            exponent_end += 1;
        }
        if exponent_end > exponent_digits {
            end = exponent_end;
        }
    }
    text[..end].parse().ok()
}

fn number_like(value: Option<&CaptionValue>) -> Option<f64> {
    match value {
        Some(CaptionValue::Num(number)) => Some(*number),
        Some(CaptionValue::Str(text)) => parse_float_prefix(text),
        _ => None,
    }
}

fn normalize_opacity(value: Option<&CaptionValue>, legacy_default: Option<f64>) -> Option<f64> {
    let opacity = number_like(value)?;
    if !opacity.is_finite() || Some(opacity) == legacy_default {
        return None;
    }
    Some(opacity.clamp(0.0, 1.0))
}

/// Keeps a font size within the range of the slider and snaps it to its step.
pub fn normalize_font_scale_factor(value: Option<&CaptionValue>) -> f64 {
    let Some(scale) = number_like(value).filter(|scale| scale.is_finite()) else {
        return default_caption_settings().font_scale_factor;
    };
    // Math.round rounds halves up; the clamp below absorbs the rest.
    let stepped =
        (scale / CAPTION_FONT_SCALE_FACTOR_STEP + 0.5).floor() * CAPTION_FONT_SCALE_FACTOR_STEP;
    // Removes floating-point noise, such as 1.3 becoming 1.3000000000000003
    let stepped: f64 = format!("{stepped:.2}").parse().unwrap_or(stepped);
    stepped.clamp(MIN_CAPTION_FONT_SCALE_FACTOR, MAX_CAPTION_FONT_SCALE_FACTOR)
}

fn normalize_name(value: Option<&CaptionValue>, names: &[&str], fallback: &str) -> String {
    match value {
        Some(CaptionValue::Str(name)) if names.contains(&name.as_str()) => name.clone(),
        _ => fallback.to_string(),
    }
}

/// Parses the saved caption settings, including the ones saved before
/// Shaka's style options and by the legacy Video.js player. Their
/// vertical position and edge color have no counterpart. `fields` is
/// the saved object; a missing key is absent, a saved `null` is
/// [`CaptionValue::Null`].
pub fn parse_caption_settings(fields: &[(String, CaptionValue)]) -> CaptionSettings {
    let get = |key: &str| {
        fields
            .iter()
            .rev()
            .find(|(name, _)| name == key)
            .map(|(_, value)| value)
    };
    // `a ?? b`: the first that is present and not null.
    let coalesce = |keys: &[&str]| {
        keys.iter()
            .filter_map(|key| get(key))
            .find(|value| **value != CaptionValue::Null)
    };
    let legacy_lookup = |table: &[(&str, &str)], key: &str| match get(key) {
        Some(CaptionValue::Str(name)) => table
            .iter()
            .find(|(legacy, _)| *legacy == name)
            .map(|(_, current)| CaptionValue::Str(current.to_string())),
        _ => None,
    };

    let defaults = default_caption_settings();
    // Every setting is saved together, so only earlier settings lack
    // the font color.
    let legacy = get("fontColor").is_none();
    let font_families: Vec<&str> = CAPTION_FONT_FAMILIES
        .iter()
        .map(|(name, _)| *name)
        .collect();

    let edge_style = coalesce(&["characterEdgeStyle"])
        .cloned()
        .or_else(|| legacy_lookup(&LEGACY_EDGE_STYLES, "edgeStyle"));
    let position_area = coalesce(&["positionArea"])
        .cloned()
        .or_else(|| legacy_lookup(&LEGACY_ANCHORS, "anchor"));

    CaptionSettings {
        font_family: normalize_name(get("fontFamily"), &font_families, &defaults.font_family),
        font_color: normalize_color(
            if legacy {
                coalesce(&["textColor", "color"])
            } else {
                get("fontColor")
            },
            if legacy { "#ffffff" } else { "" },
        ),
        font_opacity: normalize_opacity(get("fontOpacity"), None),
        font_scale_factor: normalize_font_scale_factor(coalesce(&[
            "fontScaleFactor",
            "fontScale",
            "fontPercent",
        ])),
        background_color: normalize_color(
            get("backgroundColor"),
            if legacy { "#000000" } else { "" },
        ),
        // Only the earlier default background, black at 80%, is Shaka's default
        background_opacity: normalize_opacity(
            get("backgroundOpacity"),
            if legacy && normalize_color(get("backgroundColor"), "#000000").is_empty() {
                Some(0.8)
            } else {
                None
            },
        ),
        character_edge_style: normalize_name(
            edge_style.as_ref(),
            &CAPTION_EDGE_STYLES,
            &defaults.character_edge_style,
        ),
        position_area: normalize_name(
            position_area.as_ref(),
            &CAPTION_POSITION_AREAS,
            &defaults.position_area,
        ),
    }
}

/// Parses the saved settings from their JSON string form; anything that
/// is not a JSON object parses as the defaults, like the JS helper.
pub fn parse_caption_settings_json(value: &str) -> CaptionSettings {
    parse_caption_settings(&parse_json_object(value).unwrap_or_default())
}

/// A flat JSON object reader: enough for the saved settings, whose
/// values are strings, numbers, booleans and null. Nested values are
/// skipped and reported as [`CaptionValue::Other`].
fn parse_json_object(text: &str) -> Option<Vec<(String, CaptionValue)>> {
    let mut parser = JsonParser {
        bytes: text.as_bytes(),
        text,
        pos: 0,
    };
    parser.skip_whitespace();
    if !parser.eat(b'{') {
        return None;
    }
    let mut fields = Vec::new();
    parser.skip_whitespace();
    if parser.eat(b'}') {
        return Some(fields);
    }
    loop {
        parser.skip_whitespace();
        let key = parser.string()?;
        parser.skip_whitespace();
        if !parser.eat(b':') {
            return None;
        }
        let value = parser.value()?;
        fields.push((key, value));
        parser.skip_whitespace();
        if parser.eat(b'}') {
            return Some(fields);
        }
        if !parser.eat(b',') {
            return None;
        }
    }
}

struct JsonParser<'a> {
    bytes: &'a [u8],
    text: &'a str,
    pos: usize,
}

impl JsonParser<'_> {
    fn skip_whitespace(&mut self) {
        while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_whitespace() {
            self.pos += 1;
        }
    }

    fn eat(&mut self, byte: u8) -> bool {
        if self.bytes.get(self.pos) == Some(&byte) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    fn string(&mut self) -> Option<String> {
        if !self.eat(b'"') {
            return None;
        }
        let mut result = String::new();
        loop {
            let byte = *self.bytes.get(self.pos)?;
            self.pos += 1;
            match byte {
                b'"' => return Some(result),
                b'\\' => {
                    let escape = *self.bytes.get(self.pos)?;
                    self.pos += 1;
                    match escape {
                        b'"' => result.push('"'),
                        b'\\' => result.push('\\'),
                        b'/' => result.push('/'),
                        b'b' => result.push('\u{8}'),
                        b'f' => result.push('\u{c}'),
                        b'n' => result.push('\n'),
                        b'r' => result.push('\r'),
                        b't' => result.push('\t'),
                        b'u' => {
                            let hex = self.text.get(self.pos..self.pos + 4)?;
                            let code = u32::from_str_radix(hex, 16).ok()?;
                            self.pos += 4;
                            result.push(char::from_u32(code).unwrap_or('\u{fffd}'));
                        }
                        _ => return None,
                    }
                }
                _ => {
                    // Copy the whole UTF-8 character.
                    let start = self.pos - 1;
                    let mut end = self.pos;
                    while end < self.bytes.len() && self.bytes[end] & 0xC0 == 0x80 {
                        end += 1;
                    }
                    result.push_str(&self.text[start..end]);
                    self.pos = end;
                }
            }
        }
    }

    fn value(&mut self) -> Option<CaptionValue> {
        self.skip_whitespace();
        match *self.bytes.get(self.pos)? {
            b'"' => self.string().map(CaptionValue::Str),
            b'{' | b'[' => {
                self.skip_nested()?;
                Some(CaptionValue::Other)
            }
            b't' => self.literal("true").map(|()| CaptionValue::Bool(true)),
            b'f' => self.literal("false").map(|()| CaptionValue::Bool(false)),
            b'n' => self.literal("null").map(|()| CaptionValue::Null),
            _ => {
                let start = self.pos;
                while self.pos < self.bytes.len()
                    && matches!(
                        self.bytes[self.pos],
                        b'-' | b'+' | b'.' | b'e' | b'E' | b'0'..=b'9'
                    )
                {
                    self.pos += 1;
                }
                self.text[start..self.pos]
                    .parse::<f64>()
                    .ok()
                    .map(CaptionValue::Num)
            }
        }
    }

    fn literal(&mut self, literal: &str) -> Option<()> {
        if self.text[self.pos..].starts_with(literal) {
            self.pos += literal.len();
            Some(())
        } else {
            None
        }
    }

    fn skip_nested(&mut self) -> Option<()> {
        let mut depth = 0usize;
        loop {
            match *self.bytes.get(self.pos)? {
                b'"' => {
                    self.string()?;
                }
                b'{' | b'[' => {
                    depth += 1;
                    self.pos += 1;
                }
                b'}' | b']' => {
                    depth -= 1;
                    self.pos += 1;
                    if depth == 0 {
                        return Some(());
                    }
                }
                _ => self.pos += 1,
            }
        }
    }
}

pub fn are_caption_settings_default(settings: &CaptionSettings) -> bool {
    *settings == default_caption_settings()
}

/// The position of the secondary captions, at the opposite edge of the
/// main captions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SecondaryCaptionPosition {
    pub at_top: bool,
    pub align: &'static str,
    pub align_items: &'static str,
}

pub fn get_secondary_caption_position(position_area: &str) -> SecondaryCaptionPosition {
    let mut parts = position_area.split('_');
    let row = parts.next().unwrap_or_default();
    let column = parts.next().unwrap_or_default();
    let (align, align_items) = match column {
        "LEFT" => ("left", "flex-start"),
        "RIGHT" => ("right", "flex-end"),
        _ => ("center", "center"),
    };
    SecondaryCaptionPosition {
        at_top: row != "TOP",
        align,
        align_items,
    }
}

/// Captions are sized in pixels, so they are scaled with the player to
/// cover the same share of the video in every player size, from the
/// scroll mini player to fullscreen. `player_height` is in CSS pixels.
pub fn get_caption_player_scale(player_height: f64) -> f64 {
    if !player_height.is_finite() || player_height <= 0.0 {
        return 1.0;
    }
    (player_height / REFERENCE_PLAYER_HEIGHT).max(MIN_CAPTION_PLAYER_SCALE)
}

/// The `--caption-font-size` variable. A large font size can outgrow a
/// small player even after it was scaled down, so the scaled size is
/// capped at a share of the player height that always leaves room for a
/// couple of lines of captions.
pub fn get_caption_player_variables(player_height: f64, font_scale_factor: f64) -> String {
    let mut font_size = CAPTION_FONT_SIZE * get_caption_player_scale(player_height);
    if player_height.is_finite() && player_height > 0.0 {
        font_size = font_size
            .min((player_height * MAX_CAPTION_FONT_SIZE_RATIO).round() / font_scale_factor);
    }
    let rounded = (font_size * 100.0).round() / 100.0;
    format!("{}px", js_number(rounded))
}

/// The opacity of the background while it has none of its own, like in
/// Shaka: opaque with a background color, or the 80% of Shaka's black
/// background.
pub fn get_default_background_opacity(background_color: &str) -> f64 {
    if background_color.is_empty() {
        0.8
    } else {
        1.0
    }
}

fn color_with_opacity(color: &str, opacity: f64) -> String {
    let hex: String = if color.len() == 4 {
        color
            .chars()
            .flat_map(|c| if c == '#' { vec![c] } else { vec![c, c] })
            .collect()
    } else {
        color.to_string()
    };
    let channel = |index: usize| u8::from_str_radix(&hex[index..index + 2], 16).unwrap_or_default();
    format!(
        "rgb({} {} {} / {})",
        channel(1),
        channel(3),
        channel(5),
        js_number(opacity)
    )
}

/// Styles captions that Shaka doesn't render, the secondary captions and
/// the sample in the settings, like Shaka's text displayer styles the
/// cues that have no style of their own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CaptionStyle {
    pub color: String,
    pub font_family: String,
    pub font_size: String,
    pub text_shadow: String,
    pub background: String,
}

pub fn get_caption_style(settings: &CaptionSettings) -> CaptionStyle {
    let font_opacity = settings.font_opacity.unwrap_or(1.0);
    // Shaka's edge styles, in 1/32 of the font size
    let dark = format!("rgb(34 34 34 / {})", js_number(font_opacity));
    let light = format!("rgb(204 204 204 / {})", js_number(font_opacity));
    let text_shadow = match settings.character_edge_style.as_str() {
        "DROP_SHADOW" => [3.0, 4.0, 5.0]
            .iter()
            .map(|blur| format!("0.0625em 0.0625em {}em {dark}", js_number(blur / 32.0)))
            .collect::<Vec<_>>()
            .join(", "),
        "RAISED" => [1.0, 2.0, 3.0]
            .iter()
            .map(|offset| {
                format!(
                    "{}em {}em {dark}",
                    js_number(offset / 32.0),
                    js_number(offset / 32.0)
                )
            })
            .collect::<Vec<_>>()
            .join(", "),
        "DEPRESSED" => format!("0.03125em 0.03125em {light}, -0.03125em -0.03125em {dark}"),
        "OUTLINE" => vec![format!("0 0 0.0625em {dark}"); 5].join(", "),
        _ => "none".to_string(),
    };

    CaptionStyle {
        color: color_with_opacity(
            if settings.font_color.is_empty() {
                "#fff"
            } else {
                &settings.font_color
            },
            font_opacity,
        ),
        font_family: CAPTION_FONT_FAMILIES
            .iter()
            .find(|(name, _)| *name == settings.font_family)
            .map(|(_, family)| *family)
            .filter(|family| !family.is_empty())
            .unwrap_or("inherit")
            .to_string(),
        font_size: format!(
            "calc(var(--caption-font-size, 20px) * {})",
            js_number(settings.font_scale_factor)
        ),
        text_shadow,
        background: color_with_opacity(
            if settings.background_color.is_empty() {
                "#000"
            } else {
                &settings.background_color
            },
            settings
                .background_opacity
                .unwrap_or_else(|| get_default_background_opacity(&settings.background_color)),
        ),
    }
}

/// JavaScript's number-to-string for the values this module formats.
fn js_number(value: f64) -> String {
    if value == value.trunc() && value.abs() < 1e21 {
        format!("{}", value as i64)
    } else {
        format!("{value}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fields(pairs: &[(&str, CaptionValue)]) -> Vec<(String, CaptionValue)> {
        pairs
            .iter()
            .map(|(key, value)| (key.to_string(), value.clone()))
            .collect()
    }

    fn text(value: &str) -> CaptionValue {
        CaptionValue::Str(value.to_string())
    }

    // Mirrors 'scales captions with the player, so they cover the same
    // share of it in every size'.
    #[test]
    fn scales_with_the_player() {
        // a 960x540 player shows Shaka's size
        assert_eq!(get_caption_player_scale(540.0), 1.0);
        // a larger watch page player and fullscreen grow them in proportion
        assert_eq!(get_caption_player_scale(720.0), 720.0 / 540.0);
        assert_eq!(get_caption_player_scale(1080.0), 2.0);
        // the scroll mini player (360x202 by default) shrinks them
        assert_eq!(get_caption_player_scale(270.0), 0.5);
    }

    // Mirrors 'caps the scaled font size at a share of the player height'.
    #[test]
    fn caps_the_scaled_font_size() {
        // 400% would take up 15% of the player per line, so it is
        // limited to 10%
        assert_eq!(get_caption_player_variables(540.0, 4.0), "13.5px");
        assert_eq!(get_caption_player_variables(1080.0, 4.0), "27px");
        // in the mini player, the floor that keeps the default size
        // legible makes 400% too large as well
        assert_eq!(get_caption_player_variables(202.0, 4.0), "5px");
        assert_eq!(get_caption_player_variables(202.0, 1.0), "10px");
    }

    // Mirrors 'leaves the font size uncapped until the player has been
    // measured'.
    #[test]
    fn uncapped_until_measured() {
        assert_eq!(get_caption_player_variables(0.0, 4.0), "20px");
    }

    // Mirrors 'defaults to Shaka's style with the captions at the bottom
    // center'.
    #[test]
    fn defaults_to_shaka_style() {
        assert_eq!(
            parse_caption_settings_json("{}"),
            default_caption_settings()
        );
        assert_eq!(
            parse_caption_settings_json("not json"),
            default_caption_settings()
        );
        assert_eq!(default_caption_settings().position_area, "BOTTOM_CENTER");
    }

    // Mirrors 'keeps the options of Shaka's captions style'.
    #[test]
    fn keeps_shaka_options() {
        let settings = CaptionSettings {
            font_family: "MONOSPACED_SERIF".to_string(),
            font_color: "#ff0".to_string(),
            font_opacity: Some(0.5),
            font_scale_factor: 1.5,
            background_color: "#080808".to_string(),
            background_opacity: Some(0.0),
            character_edge_style: "RAISED".to_string(),
            position_area: "CENTER_LEFT".to_string(),
        };
        assert_eq!(
            parse_caption_settings_json(
                r##"{"fontFamily":"MONOSPACED_SERIF","fontColor":"#ff0","fontOpacity":0.5,"fontScaleFactor":1.5,"backgroundColor":"#080808","backgroundOpacity":0,"characterEdgeStyle":"RAISED","positionArea":"CENTER_LEFT"}"##
            ),
            settings
        );

        // Choosing the defaults keeps them, including the source
        // positions of the cues
        let mut defaults = default_caption_settings();
        defaults.position_area = "DEFAULT".to_string();
        assert_eq!(
            parse_caption_settings(&fields(&[
                ("fontFamily", text("DEFAULT")),
                ("fontColor", text("")),
                ("fontOpacity", CaptionValue::Null),
                ("fontScaleFactor", CaptionValue::Num(1.0)),
                ("backgroundColor", text("")),
                ("backgroundOpacity", CaptionValue::Null),
                ("characterEdgeStyle", text("DEFAULT")),
                ("positionArea", text("DEFAULT")),
            ])),
            defaults
        );
    }

    // Mirrors 'reads the settings saved before Shaka's style options'.
    #[test]
    fn reads_pre_shaka_settings() {
        // The previous defaults become the new ones
        assert_eq!(
            parse_caption_settings(&fields(&[
                ("textColor", text("#ffffff")),
                ("backgroundColor", text("#000000")),
                ("backgroundOpacity", CaptionValue::Num(0.8)),
                ("fontScale", CaptionValue::Num(1.0)),
                ("verticalPosition", CaptionValue::Num(0.0)),
                ("anchor", text("bottom-center")),
                ("edgeStyle", text("none")),
                ("edgeColor", text("#000000")),
            ])),
            default_caption_settings()
        );

        let mut expected = default_caption_settings();
        // Shortened to the colors of Shaka's palette, other colors are kept
        expected.font_color = "#ff0".to_string();
        expected.background_color = "#3f51b5".to_string();
        expected.background_opacity = Some(0.5);
        expected.font_scale_factor = 4.0;
        expected.character_edge_style = "DROP_SHADOW".to_string();
        expected.position_area = "TOP_RIGHT".to_string();
        assert_eq!(
            parse_caption_settings(&fields(&[
                ("textColor", text("#FFFF00")),
                ("backgroundColor", text("#3f51b5")),
                ("backgroundOpacity", CaptionValue::Num(0.5)),
                ("fontScale", CaptionValue::Num(4.0)),
                ("verticalPosition", CaptionValue::Num(0.2)),
                ("anchor", text("top-right")),
                ("edgeStyle", text("dropShadow")),
                ("edgeColor", text("#ffffff")),
            ])),
            expected
        );

        // 80% was only the default opacity of the default background
        assert_eq!(
            parse_caption_settings(&fields(&[
                ("backgroundColor", text("#3f51b5")),
                ("backgroundOpacity", CaptionValue::Num(0.8)),
            ]))
            .background_opacity,
            Some(0.8)
        );
        assert_eq!(
            parse_caption_settings(&fields(&[
                ("backgroundColor", text("#000000")),
                ("backgroundOpacity", CaptionValue::Num(0.8)),
            ]))
            .background_opacity,
            None
        );

        // Font sizes between the presets are kept, snapped to the 5%
        // steps of the slider
        let scale = |pairs: &[(&str, CaptionValue)]| {
            parse_caption_settings(&fields(pairs)).font_scale_factor
        };
        assert_eq!(scale(&[("fontScale", CaptionValue::Num(1.3))]), 1.3);
        assert_eq!(scale(&[("fontScaleFactor", CaptionValue::Num(1.35))]), 1.35);
        assert_eq!(scale(&[("fontScaleFactor", CaptionValue::Num(1.33))]), 1.35);
        assert_eq!(scale(&[("fontScale", CaptionValue::Num(10.0))]), 4.0);
        assert_eq!(scale(&[("fontScale", CaptionValue::Num(0.0))]), 0.5);
    }

    // Mirrors 'reads the caption settings of the legacy Video.js player'.
    #[test]
    fn reads_legacy_videojs_settings() {
        let settings = parse_caption_settings(&fields(&[
            ("color", text("#0f0")),
            ("fontPercent", CaptionValue::Num(1.5)),
            ("edgeStyle", text("uniform")),
        ]));
        assert_eq!(settings.font_color, "#0f0");
        assert_eq!(settings.font_scale_factor, 1.5);
        assert_eq!(settings.character_edge_style, "OUTLINE");
    }

    #[test]
    fn style_and_secondary_position() {
        assert!(are_caption_settings_default(&default_caption_settings()));
        let style = get_caption_style(&default_caption_settings());
        assert_eq!(style.color, "rgb(255 255 255 / 1)");
        assert_eq!(style.background, "rgb(0 0 0 / 0.8)");
        assert_eq!(style.font_family, "inherit");
        assert_eq!(style.text_shadow, "none");
        assert_eq!(
            get_secondary_caption_position("TOP_LEFT"),
            SecondaryCaptionPosition {
                at_top: false,
                align: "left",
                align_items: "flex-start",
            }
        );
        assert_eq!(get_default_background_opacity("#000"), 1.0);
        assert_eq!(get_default_background_opacity(""), 0.8);
    }
}

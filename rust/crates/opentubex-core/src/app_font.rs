//! Port of `src/renderer/helpers/appFont.js`.

pub const DEFAULT_APP_FONT: &str = "Geist Variable";
pub const SYSTEM_APP_FONT: &str = "system";
pub const MIN_FONT_SIZE: u32 = 75;
pub const MAX_FONT_SIZE: u32 = 150;

const APP_FONT_FALLBACKS: &str =
    "system-ui, sans-serif, 'Apple Color Emoji', 'Segoe UI Emoji', 'Segoe UI Symbol', 'Noto Color Emoji'";

fn has_control_characters(value: &str) -> bool {
    value.chars().any(|c| (c as u32) <= 31 || (c as u32) == 127)
}

/// `None` mirrors a non-string setting value.
pub fn normalize_app_font(value: Option<&str>) -> &str {
    let Some(value) = value else {
        return DEFAULT_APP_FONT;
    };
    // JavaScript `trim` whitespace set (Rust's differs, e.g. U+FEFF).
    let font = value.trim_matches(|c: char| {
        matches!(c, '\t'..='\r' | ' ' | '\u{a0}' | '\u{1680}' | '\u{2000}'..='\u{200a}'
            | '\u{2028}' | '\u{2029}' | '\u{202f}' | '\u{205f}' | '\u{3000}' | '\u{feff}')
    });
    // JavaScript `length` counts UTF-16 code units.
    if font == SYSTEM_APP_FONT
        || (!font.is_empty() && font.encode_utf16().count() <= 200 && !has_control_characters(font))
    {
        font
    } else {
        DEFAULT_APP_FONT
    }
}

pub fn get_app_font_family(value: Option<&str>) -> String {
    let font = normalize_app_font(value);
    if font == SYSTEM_APP_FONT {
        return APP_FONT_FALLBACKS.to_string();
    }
    let quoted = font.replace('\\', "\\\\").replace('"', "\\\"");
    format!("\"{quoted}\", {APP_FONT_FALLBACKS}")
}

#[cfg(test)]
mod tests {
    use super::*;

    // Mirrors tests/unit/app-font.test.mjs.
    #[test]
    fn falls_back_from_invalid_app_font_settings() {
        assert_eq!(normalize_app_font(None), DEFAULT_APP_FONT);
        assert_eq!(normalize_app_font(Some("")), DEFAULT_APP_FONT);
        assert_eq!(normalize_app_font(Some("Invalid\nFont")), DEFAULT_APP_FONT);
        assert_eq!(normalize_app_font(Some(&"a".repeat(201))), DEFAULT_APP_FONT);
    }

    #[test]
    fn keeps_valid_fonts_and_builds_the_family() {
        assert_eq!(normalize_app_font(Some("  Inter  ")), "Inter");
        assert_eq!(normalize_app_font(Some("system")), SYSTEM_APP_FONT);
        assert_eq!(get_app_font_family(Some("system")), APP_FONT_FALLBACKS);
        assert_eq!(
            get_app_font_family(Some("Inter")),
            format!("\"Inter\", {APP_FONT_FALLBACKS}")
        );
        assert_eq!(
            get_app_font_family(Some(r#"A"B\C"#)),
            format!("\"A\\\"B\\\\C\", {APP_FONT_FALLBACKS}")
        );
        assert_eq!(
            get_app_font_family(None),
            format!("\"{DEFAULT_APP_FONT}\", {APP_FONT_FALLBACKS}")
        );
    }
}

//! Hex color helpers of custom themes, ported from
//! `hexColorToRgbComponents`, `customThemeBackdropBlur`, and the
//! private derivations around them in `src/customTheme.js`.
//!
//! Caller boundary: the caller supplies theme colors it has already
//! validated as `#rrggbb` or `#rrggbbaa` (the JavaScript
//! `HEX_COLOR_PATTERN` check in `normalizeCustomTheme`), or `None`
//! for a missing or non-string color where a derivation takes one.
//! `cssColorToHex` from the same file already lives in `colors.rs`.
//! No JavaScript unit test covers these helpers directly; the tests
//! below cover the branches of their source.

/// The red, green, and blue of a hex color as a space-separated
/// decimal list, for a CSS custom property such as
/// `--accent-color-rgb`. Like the JavaScript global match, it reads
/// the first three pairs of hex digits it finds anywhere in the
/// string, so an alpha pair is dropped. A string with no hex pair
/// gives an empty list here, where the JavaScript match is `null`
/// and reading it throws.
pub fn hex_color_to_rgb_components(color: &str) -> String {
    hex_pairs(color)
        .into_iter()
        .take(3)
        .map(|component| component.to_string())
        .collect::<Vec<_>>()
        .join(" ")
}

/// The alpha of a `#rrggbbaa` color, or 255 for a color without an
/// alpha pair. `None` when a nine-character color's alpha pair is
/// not hex, where the JavaScript parse gives `NaN`.
pub fn hex_color_alpha(color: &str) -> Option<u32> {
    if color.len() == 9 {
        u32::from_str_radix(color.get(7..9)?, 16).ok()
    } else {
        Some(255)
    }
}

/// Formats RGB components and an alpha as `#rrggbb`, appending the
/// alpha pair only when it is under 255, as the JavaScript does.
/// Components are not clamped: a value over 255 writes three hex
/// digits, as `toString(16).padStart(2, '0')` does.
pub fn format_hex_color(rgb: [i64; 3], alpha: i64) -> String {
    let mut color = String::from("#");
    for component in rgb {
        color.push_str(&format!("{component:02x}"));
    }
    if alpha < 255 {
        color.push_str(&format!("{alpha:02x}"));
    }
    color
}

/// The backdrop filter for a theme color at a blur strength: blur
/// only applies over a translucent color, and only at a positive
/// strength. The strength prints as the JavaScript template prints
/// the number, so a whole strength has no decimal point.
pub fn custom_theme_backdrop_blur(color: &str, strength: f64) -> String {
    if hex_color_alpha(color).is_some_and(|alpha| alpha < 255) && strength > 0.0 {
        format!("blur({strength}px)")
    } else {
        "none".to_string()
    }
}

/// The scrollbar-active color derived from the scrollbar-hover
/// color: the hover color mixed toward white, at a stronger alpha.
/// `None` for a missing or invalid color, as the JavaScript
/// derivation returns `undefined`.
pub fn derive_scrollbar_active_color(hover_color: Option<&str>) -> Option<String> {
    let hover_color = hover_color.filter(|color| is_hex_color(color))?;
    let components = hex_pairs(hover_color);
    let hover_alpha = f64::from(*components.get(3).unwrap_or(&255)) / 255.0;
    let mixed_alpha = hover_alpha * 0.8 + 0.2;
    let rgb = [0, 1, 2].map(|index| {
        ((f64::from(components[index]) * hover_alpha * 0.8 + 255.0 * 0.2) / mixed_alpha).round()
            as i64
    });
    let alpha = (mixed_alpha * 255.0).round() as i64;
    Some(format_hex_color(rgb, alpha))
}

/// The watched-thumbnail overlay derived from the background: the
/// background at a fixed `b3` alpha. `None` for a missing or
/// invalid color.
pub fn derive_watched_thumbnail_overlay_color(background: Option<&str>) -> Option<String> {
    let background = background.filter(|color| is_hex_color(color))?;
    Some(format!("{}b3", &background[..7]))
}

/// The thumbnail badge color derived from the card background: the
/// same color at 85% of its alpha, as badges used to show it.
/// `None` for a missing or invalid color.
pub fn derive_thumbnail_badge_color(card_background: Option<&str>) -> Option<String> {
    let card_background = card_background.filter(|color| is_hex_color(color))?;
    let rgb = [0, 1, 2].map(|index| i64::from(hex_pairs(card_background)[index]));
    let alpha = (f64::from(hex_color_alpha(card_background)?) * 0.85).round() as i64;
    Some(format_hex_color(rgb, alpha))
}

/// The thumbnail badge blur derived from the card blur, which only
/// applies to a transparent card. The caller passes the card blur
/// as the JavaScript value it may be missing: `None` stays `None`
/// for a transparent card, and an opaque card derives no blur.
pub fn derive_thumbnail_badge_blur(card_background: &str, card_blur: Option<f64>) -> Option<f64> {
    if hex_color_alpha(card_background).is_some_and(|alpha| alpha < 255) {
        card_blur
    } else {
        Some(0.0)
    }
}

/// Whether a color is `#rrggbb` or `#rrggbbaa`, the JavaScript
/// `HEX_COLOR_PATTERN`.
fn is_hex_color(color: &str) -> bool {
    let digits = match color.strip_prefix('#') {
        Some(digits) if digits.len() == 6 || digits.len() == 8 => digits,
        _ => return false,
    };
    digits.bytes().all(|byte| byte.is_ascii_hexdigit())
}

/// Every non-overlapping pair of hex digits in the string, in
/// order, as the JavaScript `/[\da-f]{2}/gi` match reads them.
fn hex_pairs(color: &str) -> Vec<u32> {
    let bytes = color.as_bytes();
    let mut pairs = Vec::new();
    let mut index = 0;
    while index + 1 < bytes.len() {
        if bytes[index].is_ascii_hexdigit() && bytes[index + 1].is_ascii_hexdigit() {
            pairs.push(u32::from_str_radix(&color[index..index + 2], 16).unwrap_or(0));
            index += 2;
        } else {
            index += 1;
        }
    }
    pairs
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rgb_components_drop_the_alpha_pair() {
        assert_eq!(hex_color_to_rgb_components("#1a2b3c"), "26 43 60");
        assert_eq!(hex_color_to_rgb_components("#1a2b3c80"), "26 43 60");
        assert_eq!(hex_color_to_rgb_components("#FF0000"), "255 0 0");
        // Pairs are found anywhere, and a lone trailing digit is left.
        assert_eq!(hex_color_to_rgb_components("#abc"), "171");
        assert_eq!(hex_color_to_rgb_components("red"), "237");
        assert_eq!(hex_color_to_rgb_components("xyz"), "");
    }

    #[test]
    fn alpha_defaults_to_opaque() {
        assert_eq!(hex_color_alpha("#1a2b3c"), Some(255));
        assert_eq!(hex_color_alpha("#1a2b3c80"), Some(128));
        assert_eq!(hex_color_alpha("#1a2b3cZZ"), None);
    }

    #[test]
    fn backdrop_blur_needs_translucency_and_strength() {
        assert_eq!(custom_theme_backdrop_blur("#1a2b3c80", 12.0), "blur(12px)");
        assert_eq!(
            custom_theme_backdrop_blur("#1a2b3c80", 12.5),
            "blur(12.5px)"
        );
        assert_eq!(custom_theme_backdrop_blur("#1a2b3c", 12.0), "none");
        assert_eq!(custom_theme_backdrop_blur("#1a2b3cff", 12.0), "none");
        assert_eq!(custom_theme_backdrop_blur("#1a2b3c80", 0.0), "none");
        assert_eq!(custom_theme_backdrop_blur("#1a2b3c80", f64::NAN), "none");
    }

    #[test]
    fn derivations_follow_their_source() {
        assert_eq!(
            derive_watched_thumbnail_overlay_color(Some("#1a2b3c80")).as_deref(),
            Some("#1a2b3cb3")
        );
        assert_eq!(derive_watched_thumbnail_overlay_color(Some("red")), None);
        assert_eq!(derive_watched_thumbnail_overlay_color(None), None);
        // 85% of an opaque alpha is 217, written d9.
        assert_eq!(
            derive_thumbnail_badge_color(Some("#1a2b3c")).as_deref(),
            Some("#1a2b3cd9")
        );
        assert_eq!(derive_thumbnail_badge_color(None), None);
        assert_eq!(
            derive_thumbnail_badge_blur("#1a2b3c80", Some(8.0)),
            Some(8.0)
        );
        assert_eq!(derive_thumbnail_badge_blur("#1a2b3c80", None), None);
        assert_eq!(derive_thumbnail_badge_blur("#1a2b3c", Some(8.0)), Some(0.0));
    }

    #[test]
    fn scrollbar_active_mixes_toward_white() {
        // Opaque black: channels become 255 * 0.2 = 51, alpha stays
        // opaque and is not written.
        assert_eq!(
            derive_scrollbar_active_color(Some("#000000")).as_deref(),
            Some("#333333")
        );
        // Fully transparent: the mix is all white at alpha 51.
        assert_eq!(
            derive_scrollbar_active_color(Some("#00000000")).as_deref(),
            Some("#ffffff33")
        );
        assert_eq!(derive_scrollbar_active_color(Some("#00000")), None);
        assert_eq!(derive_scrollbar_active_color(None), None);
    }

    #[test]
    fn format_hex_color_appends_only_translucent_alpha() {
        assert_eq!(format_hex_color([26, 43, 60], 255), "#1a2b3c");
        assert_eq!(format_hex_color([26, 43, 60], 128), "#1a2b3c80");
        assert_eq!(format_hex_color([5, 0, 255], 0), "#0500ff00");
    }
}

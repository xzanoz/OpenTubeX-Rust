//! Android system bars, ported from `updateSystemBarsStyle` in
//! `src/renderer/composables/useAppTheme.js` and
//! `setAndroidSystemBarsBackground` in
//! `src/renderer/helpers/androidUi.js` (with `calculateColorLuminance`
//! from `src/renderer/helpers/colors.js`). The unit tests below mirror
//! `tests/unit/android-system-bars.test.mjs`.
//!
//! The caller reads the computed styles and applies the returned update
//! through Capacitor; this module only decides the colors and style.

/// `SystemBarsStyle` values the original passes to Capacitor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SystemBarsStyle {
    Light,
    Dark,
}

/// What the caller should apply: the native inset background and the
/// status bar style.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SystemBarsUpdate {
    pub background: String,
    pub follow_system: bool,
    pub style: SystemBarsStyle,
}

/// The readable text color for a background: black on light colors,
/// white on dark or unparseable ones, as in `calculateColorLuminance`.
pub fn calculate_color_luminance(color_value: &str) -> &'static str {
    let values: Option<[f64; 3]> = if let Some(hex) = color_value.strip_prefix('#') {
        let expanded: String = if color_value.len() == 4 {
            hex.chars().flat_map(|c| [c, c]).collect()
        } else {
            hex.chars().take(6).collect()
        };
        let mut rgb = [0.0; 3];
        let mut parsed = expanded.len() == 6;
        for (index, value) in rgb.iter_mut().enumerate() {
            match u8::from_str_radix(&expanded[index * 2..index * 2 + 2], 16) {
                Ok(component) => *value = f64::from(component),
                Err(_) => parsed = false,
            }
        }
        parsed.then_some(rgb)
    } else {
        // The original takes the first three numbers in the value.
        let mut numbers = Vec::new();
        let mut current = String::new();
        for c in color_value.chars() {
            if c.is_ascii_digit() || (c == '.' && current.contains(|d: char| d.is_ascii_digit())) {
                current.push(c);
            } else if !current.is_empty() {
                numbers.push(current.parse().unwrap_or(f64::NAN));
                current.clear();
            }
        }
        if !current.is_empty() {
            numbers.push(current.parse().unwrap_or(f64::NAN));
        }
        (numbers.len() >= 3).then(|| [numbers[0], numbers[1], numbers[2]])
    };

    match values {
        Some([r, g, b]) if [r, g, b].iter().all(|value| !value.is_nan()) => {
            if (0.299 * r + 0.587 * g + 0.114 * b) / 255.0 > 0.5 {
                "#000000"
            } else {
                "#FFFFFF"
            }
        }
        _ => "#FFFFFF",
    }
}

/// The system bar update for the current theme, or `None` off native
/// platforms or without the SystemBars plugin. Native video makes the
/// WebView transparent, so the theme backdrop (`--bg-color`) decides the
/// contrast, falling back to the body background when it is unset.
pub fn system_bars_update(
    is_native_platform: bool,
    system_bars_plugin_available: bool,
    theme_background: &str,
    body_background: &str,
    base_theme: &str,
) -> Option<SystemBarsUpdate> {
    if !is_native_platform || !system_bars_plugin_available {
        return None;
    }
    let background = {
        let theme_background = theme_background.trim();
        if theme_background.is_empty() {
            body_background
        } else {
            theme_background
        }
    };
    let uses_dark_icons = calculate_color_luminance(background) == "#000000";
    Some(SystemBarsUpdate {
        background: background.to_string(),
        follow_system: matches!(base_theme, "system" | "dynamic"),
        style: if uses_dark_icons {
            SystemBarsStyle::Light
        } else {
            SystemBarsStyle::Dark
        },
    })
}

/// Colors native inset padding used by Android WebViews without
/// edge-to-edge CSS: expands a short hex color and skips platforms
/// without AndroidUi. Returns the color and `follow_system` to pass on.
pub fn android_system_bars_background(
    platform_is_android: bool,
    color: &str,
    follow_system: bool,
) -> Option<(String, bool)> {
    if !platform_is_android {
        return None;
    }
    let hex = match color.as_bytes() {
        [b'#', r, g, b]
            if r.is_ascii_hexdigit() && g.is_ascii_hexdigit() && b.is_ascii_hexdigit() =>
        {
            let (r, g, b) = (*r as char, *g as char, *b as char);
            format!("#{r}{r}{g}{g}{b}{b}")
        }
        _ => color.to_string(),
    };
    Some((hex, follow_system))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_bar_contrast_uses_the_theme_color_while_native_video_is_transparent() {
        // The body background is transparent; --bg-color carries the theme.
        let light =
            system_bars_update(true, true, "#f1f1f1", "rgba(0, 0, 0, 0)", "system").unwrap();
        let dark = system_bars_update(true, true, "#111111", "rgba(0, 0, 0, 0)", "dark").unwrap();
        assert_eq!(
            [light.style, dark.style],
            [SystemBarsStyle::Light, SystemBarsStyle::Dark]
        );
        assert_eq!(
            [
                (light.background.as_str(), light.follow_system),
                (dark.background.as_str(), dark.follow_system),
            ],
            [("#f1f1f1", true), ("#111111", false)]
        );
    }

    #[test]
    fn native_inset_colors_expand_short_hex_and_skip_platforms_without_android_ui() {
        assert_eq!(
            android_system_bars_background(true, "#000", false),
            Some(("#000000".to_string(), false))
        );
        assert_eq!(
            android_system_bars_background(true, "#f1f1f1", true),
            Some(("#f1f1f1".to_string(), true))
        );
        assert_eq!(android_system_bars_background(false, "#fff", false), None);
    }
}

//! Port of the pure logic in
//! `src/renderer/components/FtColorPicker/FtColorPicker.vue`: hex parsing
//! and formatting, RGB/HSV conversion, the saturation/value pad and its
//! keyboard steps, and the reset/copy/source-list decisions.
//!
//! Caller boundary: Vue, the popover, pointer capture, clipboard, timers,
//! i18n, and placement stay with the caller. It passes pointer coordinates
//! and element bounds in. Numbers are `f64` like JS; `Math.round`,
//! `Math.min`/`Math.max`, and `%` keep their JS edge behavior (halves round
//! toward positive infinity, and `NaN` propagates).

/// A parsed hex color; alpha defaults to 255 without an alpha part.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rgba {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

/// Unrounded RGB channels, as `hsvToRgb` returns them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rgb {
    pub r: f64,
    pub g: f64,
    pub b: f64,
}

/// Hue in degrees (rounded), saturation and value in percent.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hsv {
    pub h: f64,
    pub s: f64,
    pub v: f64,
}

/// JS `Math.round`: halves go toward positive infinity, unlike Rust's
/// round-half-away-from-zero, so `-0.5` rounds to `-0`.
pub fn js_round(number: f64) -> f64 {
    (number + 0.5).floor()
}

/// JS `Math.min(maximum, Math.max(minimum, number))`: a `NaN` anywhere
/// makes the result `NaN`, unlike `f64::clamp`.
pub fn clamp(number: f64, minimum: f64, maximum: f64) -> f64 {
    if number.is_nan() || minimum.is_nan() || maximum.is_nan() {
        return f64::NAN;
    }
    number.max(minimum).min(maximum)
}

/// `parseHex`: trims, lowercases, adds a missing `#`, expands 3/4-digit
/// shorthand by doubling each digit, and accepts 6 or 8 hex digits.
pub fn parse_hex(input: &str) -> Option<Rgba> {
    let trimmed = input.trim().to_lowercase();
    let hex = if trimmed.starts_with('#') {
        trimmed
    } else {
        format!("#{trimmed}")
    };
    let digits = &hex[1..];
    let expanded;
    let digits = if (digits.len() == 3 || digits.len() == 4)
        && digits.chars().all(|c| c.is_ascii_hexdigit())
    {
        expanded = digits.chars().flat_map(|c| [c, c]).collect::<String>();
        &expanded
    } else {
        digits
    };
    if !(digits.len() == 6 || digits.len() == 8) || !digits.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let channel = |range: std::ops::Range<usize>| {
        u8::from_str_radix(&digits[range], 16).expect("checked hex digits")
    };
    Some(Rgba {
        r: channel(0..2),
        g: channel(2..4),
        b: channel(4..6),
        a: if digits.len() == 8 {
            channel(6..8)
        } else {
            255
        },
    })
}

fn hex_component(component: f64) -> String {
    // Math.round(component).toString(16).padStart(2, '0'): values outside
    // 0..=255 keep their extra digits or minus sign, and NaN stringifies
    // as "NaN", which padStart leaves alone.
    let rounded = js_round(component);
    if rounded.is_nan() {
        return "NaN".to_string();
    }
    if rounded.is_infinite() {
        return if rounded > 0.0 {
            "Infinity"
        } else {
            "-Infinity"
        }
        .to_string();
    }
    let value = rounded as i64;
    if value < 0 {
        format!("-{value:x}", value = value.unsigned_abs())
    } else {
        format!("{value:02x}")
    }
}

/// `formatHex`: the alpha part appears only when the unrounded alpha is
/// below 255, so 254.6 prints `ff` and a `NaN` alpha prints nothing.
pub fn format_hex(rgb: Rgb, alpha: f64) -> String {
    let mut out = format!(
        "#{}{}{}",
        hex_component(rgb.r),
        hex_component(rgb.g),
        hex_component(rgb.b)
    );
    if alpha < 255.0 {
        out.push_str(&hex_component(alpha));
    }
    out
}

/// `rgbToHsv`: hue is rounded to whole degrees in `0..360`, saturation is
/// 0 for black, and achromatic colors report hue 0.
pub fn rgb_to_hsv(r: f64, g: f64, b: f64) -> Hsv {
    let red = r / 255.0;
    let green = g / 255.0;
    let blue = b / 255.0;
    let max = red.max(green).max(blue);
    let min = red.min(green).min(blue);
    let delta = max - min;
    let mut hue = 0.0;
    if delta != 0.0 {
        if max == red {
            hue = 60.0 * (((green - blue) / delta) % 6.0);
        } else if max == green {
            hue = 60.0 * ((blue - red) / delta + 2.0);
        } else {
            hue = 60.0 * ((red - green) / delta + 4.0);
        }
    }
    Hsv {
        h: js_round((hue + 360.0) % 360.0),
        s: if max == 0.0 { 0.0 } else { delta / max * 100.0 },
        v: max * 100.0,
    }
}

/// `hsvToRgb`: channels come back unrounded in `0..=255` for in-range
/// input; out-of-range hues fall into the last section, as in the
/// original's if/else chain.
pub fn hsv_to_rgb(h: f64, s: f64, v: f64) -> Rgb {
    let saturation = s / 100.0;
    let brightness = v / 100.0;
    let chroma = brightness * saturation;
    let section = h / 60.0;
    let x = chroma * (1.0 - (section % 2.0 - 1.0).abs());
    let matched = brightness - chroma;
    let rgb = if section < 1.0 {
        [chroma, x, 0.0]
    } else if section < 2.0 {
        [x, chroma, 0.0]
    } else if section < 3.0 {
        [0.0, chroma, x]
    } else if section < 4.0 {
        [0.0, x, chroma]
    } else if section < 5.0 {
        [x, 0.0, chroma]
    } else {
        [chroma, 0.0, x]
    };
    Rgb {
        r: (rgb[0] + matched) * 255.0,
        g: (rgb[1] + matched) * 255.0,
        b: (rgb[2] + matched) * 255.0,
    }
}

/// The opaque hex of the current HSV selection.
pub fn opaque_hex(h: f64, s: f64, v: f64) -> String {
    format_hex(hsv_to_rgb(h, s, v), 255.0)
}

/// The color `emitCurrentColor` sends; alpha is forced opaque when the
/// picker does not allow it.
pub fn emitted_color(h: f64, s: f64, v: f64, alpha: f64, allow_alpha: bool) -> String {
    format_hex(hsv_to_rgb(h, s, v), if allow_alpha { alpha } else { 255.0 })
}

pub fn supports_blur(blur_value: Option<f64>) -> bool {
    blur_value.is_some()
}

pub fn is_transparent(alpha: f64) -> bool {
    alpha < 255.0
}

/// `` `${Math.round(alpha / 255 * 100)}%` ``.
pub fn opacity_label(alpha: f64) -> String {
    format!("{}%", js_number(js_round(alpha / 255.0 * 100.0)))
}

/// `` `${blurStrength} px` ``.
pub fn blur_label(blur_strength: f64) -> String {
    format!("{} px", js_number(blur_strength))
}

/// JS number-to-string for the values these labels show: integers without
/// a decimal point, and `-0` as `0`.
fn js_number(number: f64) -> String {
    if number == 0.0 {
        return "0".to_string();
    }
    if number.fract() == 0.0 && number.is_finite() {
        return format!("{}", number as i64);
    }
    format!("{number}")
}

/// `normalizedColor`: unparseable colors pass through unchanged, and alpha
/// is dropped when the picker does not allow it.
pub fn normalized_color(color: &str, allow_alpha: bool) -> String {
    match parse_hex(color) {
        None => color.to_string(),
        Some(parsed) => format_hex(
            Rgb {
                r: f64::from(parsed.r),
                g: f64::from(parsed.g),
                b: f64::from(parsed.b),
            },
            if allow_alpha {
                f64::from(parsed.a)
            } else {
                255.0
            },
        ),
    }
}

/// The color a hex commit, reset, or copy-from emits, or `None` when the
/// input does not parse.
pub fn committed_color(input: &str, allow_alpha: bool) -> Option<String> {
    let parsed = parse_hex(input)?;
    let alpha = if allow_alpha { parsed.a } else { 255 };
    Some(format_hex(
        Rgb {
            r: f64::from(parsed.r),
            g: f64::from(parsed.g),
            b: f64::from(parsed.b),
        },
        f64::from(alpha),
    ))
}

/// Reset is disabled while the model still equals the color from when the
/// picker opened and the blur is unchanged.
pub fn reset_disabled(
    model_value: &str,
    color_when_opened: &str,
    allow_alpha: bool,
    blur: Option<(f64, f64)>,
) -> bool {
    normalized_color(model_value, allow_alpha) == normalized_color(color_when_opened, allow_alpha)
        && blur.is_none_or(|(strength, when_opened)| strength == when_opened)
}

/// Whether `syncFromModel` applies an incoming model value: the echo of
/// the picker's own last emission is swallowed once, unless forced.
pub fn sync_applies(color: &str, last_emitted: Option<&str>, force: bool) -> bool {
    force || last_emitted != Some(color)
}

/// The HSV/alpha state `syncFromModel` derives from a model color.
/// Achromatic colors do not encode a hue, so the current hue is kept.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SyncedColor {
    pub hue: f64,
    pub saturation: f64,
    pub value: f64,
    pub alpha: f64,
}

pub fn synced_color(color: &str, current_hue: f64, allow_alpha: bool) -> Option<SyncedColor> {
    let parsed = parse_hex(color)?;
    let hsv = rgb_to_hsv(
        f64::from(parsed.r),
        f64::from(parsed.g),
        f64::from(parsed.b),
    );
    Some(SyncedColor {
        hue: if hsv.s > 0.0 { hsv.h } else { current_hue },
        saturation: hsv.s,
        value: hsv.v,
        alpha: if allow_alpha {
            f64::from(parsed.a)
        } else {
            255.0
        },
    })
}

/// Saturation/value from a pointer position over the pad, clamped to
/// `0..=100`; a zero-size pad yields the original's `NaN`/`Infinity`
/// arithmetic through `clamp`.
pub fn saturation_value_from_pointer(
    x: f64,
    y: f64,
    left: f64,
    top: f64,
    width: f64,
    height: f64,
) -> (f64, f64) {
    let saturation = clamp((x - left) / width * 100.0, 0.0, 100.0);
    let value = 100.0 - clamp((y - top) / height * 100.0, 0.0, 100.0);
    (saturation, value)
}

/// Arrow-key adjustment of the pad: 1 per press, 10 with Shift, clamped.
/// `None` for keys the pad does not handle.
pub fn adjust_saturation_value(
    saturation: f64,
    value: f64,
    key: &str,
    shift: bool,
) -> Option<(f64, f64)> {
    let step = if shift { 10.0 } else { 1.0 };
    match key {
        "ArrowLeft" => Some((clamp(saturation - step, 0.0, 100.0), value)),
        "ArrowRight" => Some((clamp(saturation + step, 0.0, 100.0), value)),
        "ArrowUp" => Some((saturation, clamp(value + step, 0.0, 100.0))),
        "ArrowDown" => Some((saturation, clamp(value - step, 0.0, 100.0))),
        _ => None,
    }
}

/// Whether the color-source list opens above its button: only when less
/// than 230px remains below and more than 230px is free above, after the
/// viewport correction shift.
pub fn color_sources_above(
    inner_height: f64,
    button_bottom: f64,
    button_top: f64,
    shift: f64,
) -> bool {
    inner_height - button_bottom - shift < 230.0 && button_top + shift > 230.0
}

/// The picker is constrained when its natural height exceeds the placed
/// maximum by more than half a pixel; no maximum means unconstrained.
pub fn is_constrained(natural_height: f64, max_height: Option<f64>) -> bool {
    max_height.is_some_and(|max| natural_height > max + 0.5)
}

/// The copy button's i18n label key for its state.
pub fn copy_button_label_key(copied: bool) -> &'static str {
    if copied {
        "Color Picker.Color Copied"
    } else {
        "Color Picker.Copy Color"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_hex_forms() {
        assert_eq!(
            parse_hex("#ff8000"),
            Some(Rgba {
                r: 255,
                g: 128,
                b: 0,
                a: 255
            })
        );
        assert_eq!(
            parse_hex(" #F80 "),
            Some(Rgba {
                r: 255,
                g: 136,
                b: 0,
                a: 255
            })
        );
        assert_eq!(
            parse_hex("f80c"),
            Some(Rgba {
                r: 255,
                g: 136,
                b: 0,
                a: 204
            })
        );
        assert_eq!(
            parse_hex("#11223344"),
            Some(Rgba {
                r: 17,
                g: 34,
                b: 51,
                a: 68
            })
        );
        assert_eq!(parse_hex("#12345"), None);
        assert_eq!(parse_hex("#1234567"), None);
        assert_eq!(parse_hex("#gggggg"), None);
        assert_eq!(parse_hex(""), None);
        assert_eq!(parse_hex("#"), None);
    }

    #[test]
    fn formats_hex_with_js_rounding() {
        let rgb = Rgb {
            r: 255.4,
            g: 127.5,
            b: 0.49,
        };
        assert_eq!(format_hex(rgb, 255.0), "#ff8000");
        assert_eq!(format_hex(rgb, 128.0), "#ff800080");
        // Alpha below 255 prints even when it rounds up to ff.
        assert_eq!(format_hex(rgb, 254.6), "#ff8000ff");
        assert_eq!(format_hex(rgb, f64::NAN), "#ff8000");
        // Math.round(-0.5) is -0, printed as 00.
        assert_eq!(
            format_hex(
                Rgb {
                    r: -0.5,
                    g: -1.0,
                    b: 256.0
                },
                255.0
            ),
            "#00-1100"
        );
    }

    #[test]
    fn rgb_hsv_round_trip() {
        assert_eq!(
            rgb_to_hsv(255.0, 0.0, 0.0),
            Hsv {
                h: 0.0,
                s: 100.0,
                v: 100.0
            }
        );
        assert_eq!(rgb_to_hsv(0.0, 255.0, 0.0).h, 120.0);
        assert_eq!(rgb_to_hsv(0.0, 0.0, 255.0).h, 240.0);
        // Negative hue wraps into range.
        assert_eq!(rgb_to_hsv(255.0, 0.0, 128.0).h, 330.0);
        assert_eq!(
            rgb_to_hsv(0.0, 0.0, 0.0),
            Hsv {
                h: 0.0,
                s: 0.0,
                v: 0.0
            }
        );
        assert_eq!(rgb_to_hsv(128.0, 128.0, 128.0).s, 0.0);
        assert_eq!(
            hsv_to_rgb(0.0, 100.0, 100.0),
            Rgb {
                r: 255.0,
                g: 0.0,
                b: 0.0
            }
        );
        assert_eq!(
            hsv_to_rgb(120.0, 100.0, 100.0),
            Rgb {
                r: 0.0,
                g: 255.0,
                b: 0.0
            }
        );
        assert_eq!(
            hsv_to_rgb(360.0, 100.0, 100.0),
            Rgb {
                r: 255.0,
                g: 0.0,
                b: 0.0
            }
        );
        assert_eq!(opaque_hex(240.0, 100.0, 100.0), "#0000ff");
        assert_eq!(emitted_color(240.0, 100.0, 100.0, 128.0, true), "#0000ff80");
        assert_eq!(emitted_color(240.0, 100.0, 100.0, 128.0, false), "#0000ff");
    }

    #[test]
    fn labels_and_flags() {
        assert_eq!(opacity_label(255.0), "100%");
        assert_eq!(opacity_label(0.0), "0%");
        assert_eq!(opacity_label(127.5), "50%");
        assert_eq!(blur_label(12.0), "12 px");
        assert_eq!(blur_label(-0.0), "0 px");
        assert!(supports_blur(Some(0.0)));
        assert!(!supports_blur(None));
        assert!(is_transparent(254.0));
        assert!(!is_transparent(255.0));
        assert_eq!(copy_button_label_key(true), "Color Picker.Color Copied");
        assert_eq!(copy_button_label_key(false), "Color Picker.Copy Color");
    }

    #[test]
    fn normalization_and_commit() {
        assert_eq!(normalized_color("#F80", true), "#ff8800");
        assert_eq!(normalized_color("#ff880080", false), "#ff8800");
        assert_eq!(normalized_color("not-a-color", true), "not-a-color");
        assert_eq!(committed_color("f80", true).as_deref(), Some("#ff8800"));
        assert_eq!(
            committed_color("#ff880080", false).as_deref(),
            Some("#ff8800")
        );
        assert_eq!(committed_color("#xyz", true), None);
    }

    #[test]
    fn reset_and_sync_decisions() {
        assert!(reset_disabled("#f80", "#ff8800", true, None));
        assert!(!reset_disabled("#f81", "#ff8800", true, None));
        assert!(reset_disabled("#f80", "#ff8800", true, Some((4.0, 4.0))));
        assert!(!reset_disabled("#f80", "#ff8800", true, Some((5.0, 4.0))));
        assert!(!sync_applies("#ff8800", Some("#ff8800"), false));
        assert!(sync_applies("#ff8800", Some("#ff8800"), true));
        assert!(sync_applies("#ff8800", Some("#000000"), false));
        assert!(sync_applies("#ff8800", None, false));
    }

    #[test]
    fn sync_keeps_hue_for_achromatic() {
        let synced = synced_color("#808080", 210.0, true).unwrap();
        assert_eq!(synced.hue, 210.0);
        assert_eq!(synced.alpha, 255.0);
        let synced = synced_color("#ff000080", 210.0, false).unwrap();
        assert_eq!(synced.hue, 0.0);
        assert_eq!(synced.alpha, 255.0);
        let synced = synced_color("#ff000080", 210.0, true).unwrap();
        assert_eq!(synced.alpha, 128.0);
        assert_eq!(synced_color("nope", 210.0, true), None);
    }

    #[test]
    fn pointer_and_keyboard_pad() {
        assert_eq!(
            saturation_value_from_pointer(50.0, 25.0, 0.0, 0.0, 100.0, 100.0),
            (50.0, 75.0)
        );
        assert_eq!(
            saturation_value_from_pointer(-10.0, 110.0, 0.0, 0.0, 100.0, 100.0),
            (0.0, 0.0)
        );
        let (s, v) = saturation_value_from_pointer(0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
        assert!(s.is_nan() && v.is_nan());
        assert_eq!(
            adjust_saturation_value(50.0, 50.0, "ArrowLeft", false),
            Some((49.0, 50.0))
        );
        assert_eq!(
            adjust_saturation_value(50.0, 50.0, "ArrowUp", true),
            Some((50.0, 60.0))
        );
        assert_eq!(
            adjust_saturation_value(0.0, 100.0, "ArrowDown", true),
            Some((0.0, 90.0))
        );
        assert_eq!(adjust_saturation_value(50.0, 50.0, "Home", false), None);
    }

    #[test]
    fn placement_decisions() {
        assert!(color_sources_above(600.0, 500.0, 300.0, 0.0));
        assert!(!color_sources_above(600.0, 300.0, 300.0, 0.0));
        assert!(!color_sources_above(600.0, 500.0, 200.0, 0.0));
        assert!(is_constrained(500.0, Some(400.0)));
        assert!(!is_constrained(400.5, Some(400.0)));
        assert!(!is_constrained(500.0, None));
    }

    #[test]
    fn clamp_propagates_nan() {
        assert_eq!(clamp(5.0, 0.0, 10.0), 5.0);
        assert_eq!(clamp(-5.0, 0.0, 10.0), 0.0);
        assert!(clamp(f64::NAN, 0.0, 10.0).is_nan());
        assert_eq!(js_round(2.5), 3.0);
        assert_eq!(js_round(-2.5), -2.0);
    }
}

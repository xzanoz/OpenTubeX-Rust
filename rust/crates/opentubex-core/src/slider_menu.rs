//! Slider settings menu helpers, ported from
//! `src/renderer/components/FtShakaVideoPlayer/player-components/sliderMenu.js`.
//!
//! Caller boundary: DOM creation, Shaka's `RangeElement`, event listeners,
//! and applying classes, backgrounds, and ARIA attributes stay with the
//! caller. This module owns the pure decisions: the step buttons, the
//! preset `dataset.value` strings, the track fill gradient, and which
//! preset is chosen, with JavaScript `Number`/`String`/`Object.is`
//! semantics preserved.

pub const MENU_CLASS: &str = "ft-slider-menu";
pub const SECTION_CLASS: &str = "shaka-playback-rate-slider-section";
pub const VALUE_CLASS: &str = "shaka-playback-rate-value";
pub const ROW_CLASS: &str = "shaka-playback-rate-slider-row";
pub const STEP_BUTTON_CLASSES: [&str; 2] = ["shaka-playback-rate-step-btn", "shaka-no-propagation"];
pub const SLIDER_CONTAINER_CLASSES: [&str; 2] = [
    "shaka-playback-rate-slider-container",
    "shaka-no-propagation",
];
pub const SLIDER_CLASSES: [&str; 1] = ["shaka-playback-rate-slider"];
pub const PRESETS_CLASS: &str = "shaka-playback-rate-presets";
pub const PRESET_BUTTON_CLASS: &str = "shaka-playback-rate-preset-btn";
pub const PRESET_ROLE: &str = "menuitemradio";
pub const CHOSEN_CLASS: &str = "shaka-chosen-item";

/// One step button beside the slider: its label (also its `ariaLabel` and
/// text) and the delta a click passes to `onStep`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StepButton {
    pub label: &'static str,
    pub delta: f64,
}

/// The decrease and increase buttons, in the order they are appended
/// around the slider. The decrease label is U+2212, not a hyphen.
pub fn step_buttons(step: f64) -> [StepButton; 2] {
    [
        StepButton {
            label: "\u{2212}",
            delta: -step,
        },
        StepButton {
            label: "+",
            delta: step,
        },
    ]
}

/// `String(preset)`, stored as the preset button's `dataset.value`.
pub fn preset_dataset_value(preset: f64) -> String {
    js_number_to_string(preset)
}

/// The fill percentage of `fillSlider`: `(value - min) / (max - min) * 100`,
/// unclamped, so out-of-range values and a zero range behave as in JS.
pub fn fill_percent(value: f64, min: f64, max: f64) -> f64 {
    (value - min) / (max - min) * 100.0
}

/// The `linear-gradient` background `fillSlider` sets, from the config's
/// `playbackRateBarColors` base and level colors.
pub fn slider_background(value: f64, min: f64, max: f64, base: &str, level: &str) -> String {
    let percent = js_number_to_string(fill_percent(value, min, max));
    format!(
        "linear-gradient(to right, {level} 0%, {level} {percent}%, {base} {percent}%, {base} 100%)"
    )
}

/// How one preset button ends up after `choosePreset`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PresetState {
    pub chosen: bool,
    /// `String(chosen)`, assigned to `ariaChecked`.
    pub aria_checked: &'static str,
}

/// `choosePreset` over the buttons' `dataset.value`s (`None` when unset,
/// which `Number(undefined)` reads as NaN). A button is chosen when
/// `Object.is(Number(dataset.value), value)`.
pub fn choose_preset(dataset_values: &[Option<&str>], value: f64) -> Vec<PresetState> {
    dataset_values
        .iter()
        .map(|dataset| {
            let parsed = dataset.map_or(f64::NAN, parse_js_number);
            let chosen = object_is(parsed, value);
            PresetState {
                chosen,
                aria_checked: if chosen { "true" } else { "false" },
            }
        })
        .collect()
}

/// JavaScript `Object.is` for numbers: NaN equals NaN, +0 differs from -0.
pub fn object_is(a: f64, b: f64) -> bool {
    (a.is_nan() && b.is_nan()) || a.to_bits() == b.to_bits()
}

/// JavaScript `Number(string)`: surrounding whitespace is trimmed, an empty
/// string is 0, `0x`/`0b`/`0o` literals are unsigned, and anything that is
/// not a numeric literal is NaN.
pub fn parse_js_number(text: &str) -> f64 {
    let trimmed = text.trim_matches(|c: char| c.is_whitespace() || c == '\u{feff}');
    if trimmed.is_empty() {
        return 0.0;
    }
    match trimmed {
        "Infinity" | "+Infinity" => return f64::INFINITY,
        "-Infinity" => return f64::NEG_INFINITY,
        _ => {}
    }
    if let Some(digits) = trimmed
        .strip_prefix("0x")
        .or_else(|| trimmed.strip_prefix("0X"))
    {
        return parse_radix(digits, 16);
    }
    if let Some(digits) = trimmed
        .strip_prefix("0b")
        .or_else(|| trimmed.strip_prefix("0B"))
    {
        return parse_radix(digits, 2);
    }
    if let Some(digits) = trimmed
        .strip_prefix("0o")
        .or_else(|| trimmed.strip_prefix("0O"))
    {
        return parse_radix(digits, 8);
    }
    if !is_js_decimal(trimmed) {
        return f64::NAN;
    }
    trimmed.parse::<f64>().unwrap_or(f64::NAN)
}

fn parse_radix(digits: &str, radix: u32) -> f64 {
    if digits.is_empty() {
        return f64::NAN;
    }
    let mut value = 0.0f64;
    for digit in digits.chars() {
        match digit.to_digit(radix) {
            Some(d) => value = value * f64::from(radix) + f64::from(d),
            None => return f64::NAN,
        }
    }
    value
}

/// The decimal grammar `Number` accepts: an optional sign, digits with an
/// optional fraction (or a bare fraction), and an optional exponent.
fn is_js_decimal(text: &str) -> bool {
    let body = text
        .strip_prefix('+')
        .or_else(|| text.strip_prefix('-'))
        .unwrap_or(text);
    let (mantissa, exponent) = match body.split_once(['e', 'E']) {
        Some((mantissa, exponent)) => (mantissa, Some(exponent)),
        None => (body, None),
    };
    let mantissa_ok = match mantissa.split_once('.') {
        Some((int, frac)) => {
            (!int.is_empty() || !frac.is_empty())
                && int.chars().all(|c| c.is_ascii_digit())
                && frac.chars().all(|c| c.is_ascii_digit())
        }
        None => !mantissa.is_empty() && mantissa.chars().all(|c| c.is_ascii_digit()),
    };
    if !mantissa_ok {
        return false;
    }
    match exponent {
        None => true,
        Some(exponent) => {
            let digits = exponent
                .strip_prefix('+')
                .or_else(|| exponent.strip_prefix('-'))
                .unwrap_or(exponent);
            !digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit())
        }
    }
}

/// JavaScript `String(number)` (base 10): shortest round-trip digits, plain
/// decimal notation for exponents in -6..=20, exponential outside that.
pub fn js_number_to_string(value: f64) -> String {
    if value.is_nan() {
        return "NaN".to_string();
    }
    if value.is_infinite() {
        return if value > 0.0 { "Infinity" } else { "-Infinity" }.to_string();
    }
    if value == 0.0 {
        // String(-0) is "0" too.
        return "0".to_string();
    }
    let sign = if value < 0.0 { "-" } else { "" };
    // Rust's lower-exp format gives shortest round-trip digits as d.dddde<exp>.
    let sci = format!("{:e}", value.abs());
    let (mantissa, exponent) = sci.split_once('e').expect("exp format has e");
    let exponent: i32 = exponent.parse().expect("exp format exponent");
    let digits: String = mantissa.chars().filter(|c| *c != '.').collect();
    let digits = digits.trim_end_matches('0');
    let digits = if digits.is_empty() { "0" } else { digits };
    // Position of the decimal point relative to the digit string.
    let point = exponent + 1;
    let len = digits.len() as i32;
    if (-5..=21).contains(&point) {
        if point <= 0 {
            format!("{sign}0.{}{digits}", "0".repeat((-point) as usize))
        } else if point >= len {
            format!("{sign}{digits}{}", "0".repeat((point - len) as usize))
        } else {
            format!(
                "{sign}{}.{}",
                &digits[..point as usize],
                &digits[point as usize..]
            )
        }
    } else {
        let mantissa = if len == 1 {
            digits.to_string()
        } else {
            format!("{}.{}", &digits[..1], &digits[1..])
        };
        let exp_sign = if exponent >= 0 { "+" } else { "-" };
        format!("{sign}{mantissa}e{exp_sign}{}", exponent.abs())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn step_buttons_wrap_the_slider() {
        let [decrease, increase] = step_buttons(0.25);
        assert_eq!(decrease.label, "\u{2212}");
        assert_eq!(decrease.delta, -0.25);
        assert_eq!(increase.label, "+");
        assert_eq!(increase.delta, 0.25);
        // A zero or negative step is passed through, not corrected.
        assert_eq!(step_buttons(0.0)[0].delta, 0.0);
        assert_eq!(step_buttons(-1.0)[1].delta, -1.0);
    }

    #[test]
    fn fill_percent_is_unclamped() {
        assert_eq!(fill_percent(1.0, 0.0, 2.0), 50.0);
        assert_eq!(fill_percent(3.0, 0.0, 2.0), 150.0);
        assert_eq!(fill_percent(-1.0, 0.0, 2.0), -50.0);
        assert!(fill_percent(1.0, 1.0, 1.0).is_nan());
        assert_eq!(fill_percent(2.0, 1.0, 1.0), f64::INFINITY);
    }

    #[test]
    fn background_gradient_matches_js_template() {
        assert_eq!(
            slider_background(1.5, 0.5, 2.5, "#base", "#level"),
            "linear-gradient(to right, #level 0%, #level 50%, #base 50%, #base 100%)"
        );
        assert_eq!(
            slider_background(0.1 + 0.2, 0.0, 1.0, "b", "l"),
            "linear-gradient(to right, l 0%, l 30.000000000000004%, \
             b 30.000000000000004%, b 100%)"
        );
    }

    #[test]
    fn choose_preset_marks_only_the_matching_value() {
        let states = choose_preset(&[Some("0.5"), Some("1"), Some("1.5")], 1.0);
        assert_eq!(
            states.iter().map(|s| s.chosen).collect::<Vec<_>>(),
            [false, true, false]
        );
        assert_eq!(states[1].aria_checked, "true");
        assert_eq!(states[0].aria_checked, "false");
        assert!(choose_preset(&[], 1.0).is_empty());
    }

    #[test]
    fn choose_preset_uses_object_is_and_number_parsing() {
        // Object.is: NaN matches NaN (including an unset dataset), -0 is not +0.
        let states = choose_preset(&[None, Some("abc"), Some("-0"), Some("0")], f64::NAN);
        assert_eq!(
            states.iter().map(|s| s.chosen).collect::<Vec<_>>(),
            [true, true, false, false]
        );
        let states = choose_preset(&[Some("-0"), Some("0"), Some("")], 0.0);
        assert_eq!(
            states.iter().map(|s| s.chosen).collect::<Vec<_>>(),
            [false, true, true]
        );
        // Number(" 0x10 ") is 16; Number("-0x10") is NaN.
        assert!(choose_preset(&[Some(" 0x10 ")], 16.0)[0].chosen);
        assert!(!choose_preset(&[Some("-0x10")], -16.0)[0].chosen);
    }

    #[test]
    fn parse_js_number_edge_cases() {
        assert_eq!(parse_js_number(""), 0.0);
        assert_eq!(parse_js_number(" \t\n"), 0.0);
        assert_eq!(parse_js_number(".5"), 0.5);
        assert_eq!(parse_js_number("5."), 5.0);
        assert_eq!(parse_js_number("+1e3"), 1000.0);
        assert_eq!(parse_js_number("0b101"), 5.0);
        assert_eq!(parse_js_number("0o17"), 15.0);
        assert_eq!(parse_js_number("Infinity"), f64::INFINITY);
        assert_eq!(parse_js_number("-Infinity"), f64::NEG_INFINITY);
        for nan in ["1_000", "0x", "1e", ".", "+", "inf", "NaN", "1.2.3", "0b2"] {
            assert!(parse_js_number(nan).is_nan(), "{nan}");
        }
    }

    #[test]
    fn js_number_to_string_matches_js() {
        let cases = [
            (0.0, "0"),
            (-0.0, "0"),
            (1.5, "1.5"),
            (-2.25, "-2.25"),
            (100.0, "100"),
            (0.000001, "0.000001"),
            (0.0000001, "1e-7"),
            (1e20, "100000000000000000000"),
            (1e21, "1e+21"),
            (1.23e21, "1.23e+21"),
            (f64::NAN, "NaN"),
            (f64::INFINITY, "Infinity"),
            (f64::NEG_INFINITY, "-Infinity"),
        ];
        for (value, expected) in cases {
            assert_eq!(js_number_to_string(value), expected, "{value}");
            assert_eq!(preset_dataset_value(value), expected);
        }
    }

    #[test]
    fn dataset_values_round_trip_through_choose_preset() {
        let presets = [0.25, 0.5, 1.0, 1.25, 2.0];
        let datasets: Vec<String> = presets.iter().map(|p| preset_dataset_value(*p)).collect();
        let refs: Vec<Option<&str>> = datasets.iter().map(|d| Some(d.as_str())).collect();
        let states = choose_preset(&refs, 1.25);
        assert_eq!(
            states.iter().map(|s| s.chosen).collect::<Vec<_>>(),
            [false, false, false, true, false]
        );
    }
}

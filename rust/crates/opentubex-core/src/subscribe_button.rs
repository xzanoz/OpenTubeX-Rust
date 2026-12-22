//! Subscribe button width, ported from
//! `src/renderer/helpers/subscribeButton.js`.
//!
//! Caller boundary: the caller owns the DOM. It measures the
//! `.subscribeButton` element and passes the pieces in: the button's
//! own width, whether a `.subscribeLabel` exists and its width,
//! whether the button carries the `compact` class, the computed style
//! values as their raw strings, and the `.ft-icon` width (`0.0` when
//! there is no icon, as the JavaScript `?? 0`). No JavaScript unit test
//! covers this function, so the tests below cover the branches of the
//! source directly.

/// The measurements `labeledSubscribeButtonWidth` reads from the DOM.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SubscribeButtonMeasurements<'a> {
    /// `button.getBoundingClientRect().width`
    pub button_width: f64,
    /// Whether `button.querySelector('.subscribeLabel')` found a label.
    pub has_label: bool,
    /// The label's `getBoundingClientRect().width`, when it exists.
    pub label_width: f64,
    /// `button.classList.contains('compact')`
    pub compact: bool,
    /// `--subscribe-button-min-size` from the computed style.
    pub min_size: &'a str,
    pub padding_inline_start: &'a str,
    pub padding_inline_end: &'a str,
    pub border_inline_start_width: &'a str,
    pub border_inline_end_width: &'a str,
    /// The `.ft-icon` width, or `0.0` when there is no icon.
    pub icon_width: f64,
    pub column_gap: &'a str,
}

/// The JavaScript `px`: `Number.parseFloat(value) || 0`. `parseFloat`
/// reads a numeric prefix after leading whitespace (sign, digits,
/// fraction, exponent, or `Infinity`) and ignores the rest, so
/// `"12.5px"` is 12.5 and `"0x10"` is 0; no numeric prefix is `NaN`,
/// and `NaN` and `0` both become `0` through `|| 0`.
pub fn px(value: &str) -> f64 {
    let parsed = parse_float_prefix(value);
    if parsed == 0.0 || parsed.is_nan() {
        0.0
    } else {
        parsed
    }
}

fn parse_float_prefix(value: &str) -> f64 {
    let bytes = value.as_bytes();
    let mut index = 0;
    while index < bytes.len() && bytes[index].is_ascii_whitespace() {
        index += 1;
    }
    let start = index;
    if index < bytes.len() && (bytes[index] == b'+' || bytes[index] == b'-') {
        index += 1;
    }
    if value[index..].starts_with("Infinity") {
        return if start < index && bytes[start] == b'-' {
            f64::NEG_INFINITY
        } else {
            f64::INFINITY
        };
    }
    let mut digits = false;
    while index < bytes.len() && bytes[index].is_ascii_digit() {
        index += 1;
        digits = true;
    }
    if index < bytes.len() && bytes[index] == b'.' {
        index += 1;
        while index < bytes.len() && bytes[index].is_ascii_digit() {
            index += 1;
            digits = true;
        }
    }
    if !digits {
        return f64::NAN;
    }
    // An exponent only counts when digits follow the optional sign;
    // otherwise parseFloat stops before the `e`.
    if index < bytes.len() && (bytes[index] == b'e' || bytes[index] == b'E') {
        let mut exponent = index + 1;
        if exponent < bytes.len() && (bytes[exponent] == b'+' || bytes[exponent] == b'-') {
            exponent += 1;
        }
        if exponent < bytes.len() && bytes[exponent].is_ascii_digit() {
            index = exponent;
            while index < bytes.len() && bytes[index].is_ascii_digit() {
                index += 1;
            }
        }
    }
    value[start..index].parse().unwrap_or(f64::NAN)
}

/// Width the subscribe button would take with its label shown. The
/// compact button keeps its label measurable but has its own minimum,
/// so this rebuilds the width from its parts. A button without a
/// label, or one that is not compact, keeps its measured width.
pub fn labeled_subscribe_button_width(measurements: &SubscribeButtonMeasurements<'_>) -> f64 {
    if !measurements.has_label || !measurements.compact {
        return measurements.button_width;
    }
    let parts = px(measurements.padding_inline_start)
        + px(measurements.padding_inline_end)
        + px(measurements.border_inline_start_width)
        + px(measurements.border_inline_end_width)
        + measurements.icon_width
        + px(measurements.column_gap)
        + measurements.label_width;
    // Math.max propagates NaN, unlike f64::max.
    let minimum = px(measurements.min_size);
    if minimum.is_nan() || parts.is_nan() {
        f64::NAN
    } else if minimum > parts {
        minimum
    } else {
        parts
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn compact() -> SubscribeButtonMeasurements<'static> {
        SubscribeButtonMeasurements {
            button_width: 40.0,
            has_label: true,
            label_width: 70.0,
            compact: true,
            min_size: "36px",
            padding_inline_start: "12px",
            padding_inline_end: "12px",
            border_inline_start_width: "1px",
            border_inline_end_width: "1px",
            icon_width: 20.0,
            column_gap: "8px",
        }
    }

    #[test]
    fn px_reads_a_numeric_prefix_like_parse_float() {
        assert_eq!(px("12.5px"), 12.5);
        assert_eq!(px("  -3.25em"), -3.25);
        assert_eq!(px(".5px"), 0.5);
        assert_eq!(px("5.px"), 5.0);
        assert_eq!(px("1e2px"), 100.0);
        assert_eq!(px("1e"), 1.0);
        assert_eq!(px("12abc34"), 12.0);
        assert_eq!(px("0x10"), 0.0);
        assert_eq!(px("Infinity"), f64::INFINITY);
        assert_eq!(px("-Infinitypx"), f64::NEG_INFINITY);
    }

    #[test]
    fn px_turns_missing_and_zero_values_into_zero() {
        for value in ["", "px", "auto", "0px", "-0px", ".", "+", "e5"] {
            assert_eq!(px(value), 0.0, "{value:?}");
        }
    }

    #[test]
    fn non_compact_or_unlabeled_button_keeps_its_width() {
        let mut measurements = compact();
        measurements.compact = false;
        assert_eq!(labeled_subscribe_button_width(&measurements), 40.0);
        measurements.compact = true;
        measurements.has_label = false;
        assert_eq!(labeled_subscribe_button_width(&measurements), 40.0);
    }

    #[test]
    fn compact_width_is_rebuilt_from_its_parts() {
        // 12 + 12 + 1 + 1 + 20 (icon) + 8 (gap) + 70 (label) = 124.
        assert_eq!(labeled_subscribe_button_width(&compact()), 124.0);
    }

    #[test]
    fn minimum_size_wins_over_smaller_parts() {
        let mut measurements = compact();
        measurements.min_size = "200px";
        assert_eq!(labeled_subscribe_button_width(&measurements), 200.0);
    }

    #[test]
    fn missing_icon_and_unset_style_values_count_as_zero() {
        let mut measurements = compact();
        measurements.icon_width = 0.0;
        measurements.column_gap = "";
        measurements.min_size = "";
        // 12 + 12 + 1 + 1 + 0 + 0 + 70 = 96.
        assert_eq!(labeled_subscribe_button_width(&measurements), 96.0);
    }

    #[test]
    fn nan_measurement_propagates_like_math_max() {
        let mut measurements = compact();
        measurements.label_width = f64::NAN;
        assert!(labeled_subscribe_button_width(&measurements).is_nan());
    }
}

//! Port of `src/renderer/components/FtSlider/FtSlider.vue`.
//!
//! Caller boundary: rendering the range input, the touch-range directive,
//! tooltips, the settings-row description injection, `useId`, and emitting
//! `change`/`input`/`reset` stay with the caller; this module keeps the
//! pure value logic: fill progress, display precision from the step, the
//! displayed and widest values, the minimum-value label decision, the
//! `aria-describedby` value, and the default-value sync decision. There
//! is no JavaScript unit test for this module; the tests below come from
//! the source branches.

/// JavaScript `Math.max`: a `NaN` argument makes the result `NaN`, unlike
/// Rust's `f64::max`, which returns the non-`NaN` operand.
fn js_max(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else {
        a.max(b)
    }
}

/// JavaScript `Math.min`, with the same `NaN` propagation as [`js_max`].
fn js_min(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else {
        a.min(b)
    }
}

/// The component's props. `None` is a prop the caller did not pass, which
/// Vue fills with the default.
#[derive(Debug, Clone, PartialEq)]
pub struct FtSliderProps {
    pub label: String,
    pub default_value: f64,
    pub min_value: f64,
    pub max_value: f64,
    pub step: f64,
    pub value_extension: Option<Option<String>>,
    pub min_value_label: Option<String>,
    pub disabled: Option<bool>,
    pub hide_label: Option<bool>,
    pub tooltip: Option<String>,
    pub setting_key: Option<String>,
    pub is_changed: Option<Option<bool>>,
}

impl FtSliderProps {
    /// `valueExtension`, default `null`.
    pub fn value_extension(&self) -> Option<&str> {
        self.value_extension.as_ref().and_then(|v| v.as_deref())
    }

    /// `minValueLabel`, default `''`: shown instead of the minimum value
    /// when it turns the setting off or makes it automatic.
    pub fn min_value_label(&self) -> &str {
        self.min_value_label.as_deref().unwrap_or("")
    }

    pub fn disabled(&self) -> bool {
        self.disabled.unwrap_or(false)
    }

    /// `hideLabel`, default `false`: shows only the value, for sliders
    /// beside a visible title such as a settings row's.
    pub fn hide_label(&self) -> bool {
        self.hide_label.unwrap_or(false)
    }

    pub fn tooltip(&self) -> &str {
        self.tooltip.as_deref().unwrap_or("")
    }

    pub fn setting_key(&self) -> &str {
        self.setting_key.as_deref().unwrap_or("")
    }

    /// `isChanged`, default `null`.
    pub fn is_changed(&self) -> Option<bool> {
        self.is_changed.unwrap_or(None)
    }

    /// The `progress` computed value: how full the track is, 0..=100, or 0
    /// when the range is empty or inverted.
    pub fn progress(&self, current_value: f64) -> f64 {
        let range = self.max_value - self.min_value;
        if range > 0.0 {
            js_max(
                0.0,
                js_min(100.0, (current_value - self.min_value) / range * 100.0),
            )
        } else {
            0.0
        }
    }

    /// The `showsMinValueLabel` computed value.
    pub fn shows_min_value_label(&self, current_value: f64) -> bool {
        self.min_value_label() != "" && current_value == self.min_value
    }

    /// The `displayValue` computed value: the current value at the step's
    /// precision. Rust's fixed formatting rounds half to even on the exact
    /// binary value where JavaScript `toFixed` rounds half up; the two
    /// can differ on exact decimal halves, which binary steps rarely hit.
    pub fn display_value(&self, current_value: f64) -> String {
        format!("{:.*}", value_precision(self.step), current_value)
    }

    /// The `widestValue` computed value: room reserved for the complete
    /// value and unit, without spacing them apart. Lengths are compared
    /// as in the source; the formatted numbers are ASCII, so byte length
    /// matches JavaScript string length.
    pub fn widest_value(&self) -> String {
        let precision = value_precision(self.step);
        let min = format!("{:.*}", precision, self.min_value);
        let max = format!("{:.*}", precision, self.max_value);
        let widest = if min.len() > max.len() { min } else { max };
        format!("{}{}", widest, self.value_extension().unwrap_or(""))
    }
}

/// The `valuePrecision` computed value: decimal places implied by the
/// step. The source splits `String(step)` on `e` and subtracts the
/// exponent from the coefficient's decimal places; formatting the step in
/// normalized scientific notation gives the same coefficient and exponent
/// for every finite step, so the arithmetic is identical.
pub fn value_precision(step: f64) -> usize {
    let text = format!("{step:e}");
    let (coefficient, exponent) = match text.split_once('e') {
        Some((coefficient, exponent)) => (coefficient, exponent.parse::<i64>().unwrap_or(0)),
        None => (text.as_str(), 0),
    };
    let decimals = coefficient
        .split_once('.')
        .map_or(0, |(_, fraction)| fraction.len() as i64);
    (decimals - exponent).max(0) as usize
}

/// The `describedBy` computed value: a slider in a settings row is also
/// described by the row's description. `row_description_id` is the
/// injected id's value, `None` outside a row; an empty id counts as
/// absent, as `|| undefined` does in the source.
pub fn described_by(row_description_id: Option<&str>) -> Option<&str> {
    row_description_id.filter(|id| !id.is_empty())
}

/// The default-value watcher decision: the new value to adopt, or `None`
/// when the current value already equals it. The caller applies new
/// bounds before the value, or a range input clamps it to the old max,
/// and runs the watcher with post flush.
pub fn synced_value(current_value: f64, default_value: f64) -> Option<f64> {
    if current_value != default_value {
        Some(default_value)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn props() -> FtSliderProps {
        FtSliderProps {
            label: "Volume".to_string(),
            default_value: 50.0,
            min_value: 0.0,
            max_value: 100.0,
            step: 1.0,
            value_extension: None,
            min_value_label: None,
            disabled: None,
            hide_label: None,
            tooltip: None,
            setting_key: None,
            is_changed: None,
        }
    }

    #[test]
    fn prop_defaults() {
        let p = props();
        assert_eq!(p.value_extension(), None);
        assert_eq!(p.min_value_label(), "");
        assert!(!p.disabled());
        assert!(!p.hide_label());
        assert_eq!(p.tooltip(), "");
        assert_eq!(p.setting_key(), "");
        assert_eq!(p.is_changed(), None);
    }

    #[test]
    fn progress_within_and_beyond_range() {
        let p = props();
        assert_eq!(p.progress(0.0), 0.0);
        assert_eq!(p.progress(25.0), 25.0);
        assert_eq!(p.progress(100.0), 100.0);
        assert_eq!(p.progress(150.0), 100.0);
        assert_eq!(p.progress(-10.0), 0.0);
        assert!(p.progress(f64::NAN).is_nan());
    }

    #[test]
    fn progress_empty_or_inverted_range_is_zero() {
        let mut p = props();
        p.min_value = 50.0;
        p.max_value = 50.0;
        assert_eq!(p.progress(50.0), 0.0);
        p.max_value = 0.0;
        assert_eq!(p.progress(25.0), 0.0);
    }

    #[test]
    fn value_precision_from_step() {
        assert_eq!(value_precision(1.0), 0);
        assert_eq!(value_precision(5.0), 0);
        assert_eq!(value_precision(10.0), 0);
        assert_eq!(value_precision(0.1), 1);
        assert_eq!(value_precision(0.25), 2);
        assert_eq!(value_precision(0.01), 2);
        assert_eq!(value_precision(2.5), 1);
        assert_eq!(value_precision(0.0000001), 7);
        assert_eq!(value_precision(0.0), 0);
    }

    #[test]
    fn shows_min_value_label_only_at_minimum() {
        let mut p = props();
        assert!(!p.shows_min_value_label(0.0));
        p.min_value_label = Some("Off".to_string());
        assert!(p.shows_min_value_label(0.0));
        assert!(!p.shows_min_value_label(1.0));
    }

    #[test]
    fn display_and_widest_value() {
        let mut p = props();
        p.step = 0.5;
        assert_eq!(p.display_value(12.5), "12.5");
        assert_eq!(p.widest_value(), "100.0");
        p.min_value = -100.0;
        p.max_value = 50.0;
        p.value_extension = Some(Some("%".to_string()));
        assert_eq!(p.widest_value(), "-100.0%");
        // Equal lengths keep the maximum, as the source's `>` does.
        p.min_value = 0.0;
        p.max_value = 9.0;
        p.step = 1.0;
        p.value_extension = Some(None);
        assert_eq!(p.widest_value(), "9");
    }

    #[test]
    fn described_by_row() {
        assert_eq!(described_by(None), None);
        assert_eq!(described_by(Some("")), None);
        assert_eq!(described_by(Some("row-desc")), Some("row-desc"));
    }

    #[test]
    fn synced_value_only_on_change() {
        assert_eq!(synced_value(50.0, 50.0), None);
        assert_eq!(synced_value(50.0, 60.0), Some(60.0));
    }
}

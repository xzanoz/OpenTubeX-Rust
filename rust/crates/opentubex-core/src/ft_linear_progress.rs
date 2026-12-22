//! Port of `src/renderer/components/FtLinearProgress/FtLinearProgress.vue`.
//!
//! Caller boundary: rendering the bar and tracking whether it is on
//! screen (`useOnScreen`, so its wave does not keep running off screen)
//! stay with the caller; this module keeps the pure value logic: the
//! clamped percent, the progress fraction for the CSS custom property,
//! and the `aria-valuenow` decision. There is no JavaScript unit test
//! for this module; the tests below come from the source branches.

/// The component's props. `None` is a prop the caller did not pass, which
/// Vue fills with the default.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FtLinearProgressProps {
    pub value: Option<f64>,
    pub indeterminate: Option<bool>,
    pub flat: Option<bool>,
}

impl FtLinearProgressProps {
    /// `value`: percent from 0 to 100, ignored while indeterminate;
    /// default 0.
    pub fn value(&self) -> f64 {
        self.value.unwrap_or(0.0)
    }

    pub fn indeterminate(&self) -> bool {
        self.indeterminate.unwrap_or(false)
    }

    /// `flat`: the flat variant, for secondary progress below a wavy
    /// indicator.
    pub fn flat(&self) -> bool {
        self.flat.unwrap_or(false)
    }

    /// The `percent` computed value:
    /// `Math.min(100, Math.max(0, props.value || 0))`. The `|| 0` turns a
    /// `NaN` or zero value into 0 before clamping.
    pub fn percent(&self) -> f64 {
        let value = self.value();
        let value = if value == 0.0 || value.is_nan() {
            0.0
        } else {
            value
        };
        value.clamp(0.0, 100.0)
    }

    /// The `--progress-fraction` custom property value, `percent / 100`.
    pub fn progress_fraction(&self) -> f64 {
        self.percent() / 100.0
    }

    /// The `aria-valuenow` attribute: absent while indeterminate, the
    /// clamped percent otherwise. `aria-valuemin` and `aria-valuemax`
    /// are the constants 0 and 100 in the template.
    pub fn aria_value_now(&self) -> Option<f64> {
        if self.indeterminate() {
            None
        } else {
            Some(self.percent())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn props() -> FtLinearProgressProps {
        FtLinearProgressProps {
            value: None,
            indeterminate: None,
            flat: None,
        }
    }

    #[test]
    fn prop_defaults() {
        let p = props();
        assert_eq!(p.value(), 0.0);
        assert!(!p.indeterminate());
        assert!(!p.flat());
        assert_eq!(p.percent(), 0.0);
        assert_eq!(p.progress_fraction(), 0.0);
        assert_eq!(p.aria_value_now(), Some(0.0));
    }

    #[test]
    fn percent_clamps_to_range() {
        let mut p = props();
        p.value = Some(42.5);
        assert_eq!(p.percent(), 42.5);
        assert_eq!(p.progress_fraction(), 0.425);
        p.value = Some(150.0);
        assert_eq!(p.percent(), 100.0);
        p.value = Some(-10.0);
        assert_eq!(p.percent(), 0.0);
        p.value = Some(f64::INFINITY);
        assert_eq!(p.percent(), 100.0);
        p.value = Some(f64::NEG_INFINITY);
        assert_eq!(p.percent(), 0.0);
    }

    #[test]
    fn percent_nan_becomes_zero() {
        let mut p = props();
        p.value = Some(f64::NAN);
        assert_eq!(p.percent(), 0.0);
    }

    #[test]
    fn aria_value_now_absent_while_indeterminate() {
        let mut p = props();
        p.value = Some(42.5);
        p.indeterminate = Some(true);
        assert_eq!(p.aria_value_now(), None);
        // The percent itself is still computed; only the attribute and
        // the caller's rendering ignore it.
        assert_eq!(p.percent(), 42.5);
        p.indeterminate = Some(false);
        assert_eq!(p.aria_value_now(), Some(42.5));
    }
}

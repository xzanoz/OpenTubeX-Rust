//! Port of `src/renderer/constants/tabWidth.js`. There is no JS unit test
//! for this module; the tests below cover the branches of the source
//! functions.
//!
//! The caller converts the stored setting with the JS `Number(value)`
//! semantics before calling (so a missing value arrives as NaN, `null` as
//! 0, and a numeric string as its number) and applies the returned style
//! pair, or no style at all when it is `None`.

pub const MIN_FIXED_TAB_WIDTH: f64 = 80.0;
pub const MAX_FIXED_TAB_WIDTH: f64 = 320.0;
pub const FIXED_TAB_WIDTH_STEP: f64 = 10.0;
/// The Tab Width slider's Auto position, one step below the narrowest width.
pub const AUTO_TAB_WIDTH_SLIDER_VALUE: f64 = MIN_FIXED_TAB_WIDTH - FIXED_TAB_WIDTH_STEP;

/// The width of every tab, or 0 to size tabs to their titles.
pub fn normalize_fixed_tab_width(value: f64) -> f64 {
    if !value.is_finite() || value <= 0.0 {
        0.0
    } else {
        value.clamp(MIN_FIXED_TAB_WIDTH, MAX_FIXED_TAB_WIDTH)
    }
}

/// The style that applies the tab width setting to a tab bar, as a
/// property name and value pair.
pub fn fixed_tab_width_style(value: f64) -> Option<(&'static str, String)> {
    let width = normalize_fixed_tab_width(value);
    if width == 0.0 {
        None
    } else {
        Some(("--fixed-tab-width", format!("{width}px")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn widths_within_range_are_kept() {
        assert_eq!(normalize_fixed_tab_width(80.0), 80.0);
        assert_eq!(normalize_fixed_tab_width(150.0), 150.0);
        assert_eq!(normalize_fixed_tab_width(199.5), 199.5);
        assert_eq!(normalize_fixed_tab_width(320.0), 320.0);
    }

    #[test]
    fn positive_widths_outside_range_are_clamped() {
        assert_eq!(normalize_fixed_tab_width(1.0), MIN_FIXED_TAB_WIDTH);
        assert_eq!(normalize_fixed_tab_width(79.9), MIN_FIXED_TAB_WIDTH);
        assert_eq!(normalize_fixed_tab_width(320.1), MAX_FIXED_TAB_WIDTH);
        assert_eq!(normalize_fixed_tab_width(1000.0), MAX_FIXED_TAB_WIDTH);
    }

    #[test]
    fn auto_and_non_finite_widths_become_zero() {
        assert_eq!(AUTO_TAB_WIDTH_SLIDER_VALUE, 70.0);
        assert_eq!(normalize_fixed_tab_width(0.0), 0.0);
        assert_eq!(normalize_fixed_tab_width(-80.0), 0.0);
        assert_eq!(normalize_fixed_tab_width(f64::NAN), 0.0);
        assert_eq!(normalize_fixed_tab_width(f64::INFINITY), 0.0);
        assert_eq!(normalize_fixed_tab_width(f64::NEG_INFINITY), 0.0);
    }

    #[test]
    fn style_is_the_custom_property_or_nothing_for_auto() {
        assert_eq!(
            fixed_tab_width_style(150.0),
            Some(("--fixed-tab-width", "150px".to_string()))
        );
        assert_eq!(
            fixed_tab_width_style(199.5),
            Some(("--fixed-tab-width", "199.5px".to_string()))
        );
        assert_eq!(
            fixed_tab_width_style(1000.0),
            Some(("--fixed-tab-width", "320px".to_string()))
        );
        assert_eq!(fixed_tab_width_style(0.0), None);
        assert_eq!(fixed_tab_width_style(f64::NAN), None);
    }
}

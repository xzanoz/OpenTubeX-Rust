//! Port of `src/renderer/constants/tabHeight.js`. There is no JS unit test
//! for this module; the tests below cover the branches of the source
//! function.
//!
//! The caller converts the stored setting with the JS `Number(value)`
//! semantics before calling (so a missing value arrives as NaN, `null` as
//! 0, and a numeric string as its number) and applies the returned height.

pub const DEFAULT_VERTICAL_TAB_HEIGHT: f64 = 30.0;
pub const MIN_VERTICAL_TAB_HEIGHT: f64 = 24.0;
pub const MAX_VERTICAL_TAB_HEIGHT: f64 = 56.0;
pub const VERTICAL_TAB_HEIGHT_STEP: f64 = 2.0;

pub fn normalize_vertical_tab_height(value: f64) -> f64 {
    if value.is_finite() {
        value.clamp(MIN_VERTICAL_TAB_HEIGHT, MAX_VERTICAL_TAB_HEIGHT)
    } else {
        DEFAULT_VERTICAL_TAB_HEIGHT
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn heights_within_range_are_kept() {
        assert_eq!(normalize_vertical_tab_height(24.0), 24.0);
        assert_eq!(normalize_vertical_tab_height(30.0), 30.0);
        assert_eq!(normalize_vertical_tab_height(41.5), 41.5);
        assert_eq!(normalize_vertical_tab_height(56.0), 56.0);
    }

    #[test]
    fn heights_outside_range_are_clamped() {
        assert_eq!(normalize_vertical_tab_height(0.0), MIN_VERTICAL_TAB_HEIGHT);
        assert_eq!(
            normalize_vertical_tab_height(-10.0),
            MIN_VERTICAL_TAB_HEIGHT
        );
        assert_eq!(normalize_vertical_tab_height(23.9), MIN_VERTICAL_TAB_HEIGHT);
        assert_eq!(normalize_vertical_tab_height(56.1), MAX_VERTICAL_TAB_HEIGHT);
        assert_eq!(
            normalize_vertical_tab_height(1000.0),
            MAX_VERTICAL_TAB_HEIGHT
        );
    }

    #[test]
    fn non_finite_heights_become_the_default() {
        assert_eq!(
            normalize_vertical_tab_height(f64::NAN),
            DEFAULT_VERTICAL_TAB_HEIGHT
        );
        assert_eq!(
            normalize_vertical_tab_height(f64::INFINITY),
            DEFAULT_VERTICAL_TAB_HEIGHT
        );
        assert_eq!(
            normalize_vertical_tab_height(f64::NEG_INFINITY),
            DEFAULT_VERTICAL_TAB_HEIGHT
        );
    }
}

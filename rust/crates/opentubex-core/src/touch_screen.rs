//! Port of `src/renderer/helpers/touchScreen.js`. There is no JS unit
//! test for this module; the tests below cover the branches of the
//! source functions.
//!
//! Caller boundary: the caller reads `navigator.maxTouchPoints` and the
//! `(pointer: coarse)` media query in the browser (the thin JS side) and
//! passes the results in; `None` stands for the value being unavailable,
//! which the source treats as false in both checks.

/// The media query the source asks for the main input being a finger.
pub const COARSE_POINTER_QUERY: &str = "(pointer: coarse)";

/// Whether the device has a touch screen, the same check Shaka uses to
/// turn on its touch gestures.
pub fn has_touch_screen(max_touch_points: Option<i64>) -> bool {
    matches!(max_touch_points, Some(points) if points > 0)
}

/// Whether the main input is a finger rather than a mouse.
pub fn has_coarse_pointer(coarse_pointer_matches: Option<bool>) -> bool {
    coarse_pointer_matches == Some(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn touch_points_above_zero_mean_a_touch_screen() {
        assert!(has_touch_screen(Some(1)));
        assert!(has_touch_screen(Some(10)));
    }

    #[test]
    fn zero_negative_or_missing_touch_points_do_not() {
        assert!(!has_touch_screen(Some(0)));
        assert!(!has_touch_screen(Some(-1)));
        assert!(!has_touch_screen(None));
    }

    #[test]
    fn only_a_matching_coarse_pointer_query_counts() {
        assert!(has_coarse_pointer(Some(true)));
        assert!(!has_coarse_pointer(Some(false)));
        assert!(!has_coarse_pointer(None));
    }
}

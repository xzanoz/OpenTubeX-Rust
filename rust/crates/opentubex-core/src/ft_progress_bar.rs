//! Port of `src/renderer/components/FtProgressBar/FtProgressBar.vue`
//! (pure logic).
//!
//! Caller boundary: rendering the bar and calling the `progress`
//! function prop (a function so only this bar re-renders when the
//! percentage changes) stay with the caller; it feeds the percentage
//! in. There is no JavaScript unit test for this component; the tests
//! below follow the source branches.

/// `Math.min(100, Math.max(0, progress())) / 100`: the percentage
/// clamped to 0..=100 as a 0..=1 fraction for `--progress-fraction`.
/// Unlike `f64::clamp`, a NaN percentage stays NaN, as `Math.max`/
/// `Math.min` propagate it.
pub fn progress_fraction(percent: f64) -> f64 {
    let at_least_zero = if percent.is_nan() || percent > 0.0 {
        percent
    } else {
        0.0
    };
    let clamped = if at_least_zero.is_nan() || at_least_zero < 100.0 {
        at_least_zero
    } else {
        100.0
    };
    clamped / 100.0
}

/// The active segment renders (`v-show`) only above zero; at exactly
/// zero, below it, or NaN it is hidden.
pub fn shows_active(percent: f64) -> bool {
    progress_fraction(percent) > 0.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fraction_is_the_clamped_percentage() {
        assert_eq!(progress_fraction(0.0), 0.0);
        assert_eq!(progress_fraction(50.0), 0.5);
        assert_eq!(progress_fraction(100.0), 1.0);
        assert_eq!(progress_fraction(12.5), 0.125);
    }

    #[test]
    fn out_of_range_percentages_clamp() {
        assert_eq!(progress_fraction(-5.0), 0.0);
        assert_eq!(progress_fraction(150.0), 1.0);
        assert_eq!(progress_fraction(f64::INFINITY), 1.0);
        assert_eq!(progress_fraction(f64::NEG_INFINITY), 0.0);
    }

    #[test]
    fn nan_stays_nan_and_hides_the_active_segment() {
        assert!(progress_fraction(f64::NAN).is_nan());
        assert!(!shows_active(f64::NAN));
    }

    #[test]
    fn active_segment_only_above_zero() {
        assert!(shows_active(0.1));
        assert!(shows_active(100.0));
        assert!(!shows_active(0.0));
        assert!(!shows_active(-1.0));
    }
}

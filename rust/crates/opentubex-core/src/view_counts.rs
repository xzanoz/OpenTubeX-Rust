//! Port of `src/renderer/helpers/viewCounts.js`.

/// Checks whether a number looks like it was rounded for display by YouTube,
/// e.g. 14000 (14K) or 3500000 (3.5M), by verifying that it matches the precision
/// that YouTube's compact numbers have: at most one decimal place for the leading
/// digit and no decimal places from the second digit onwards.
pub fn is_rounded_number(number: f64) -> bool {
    if !number.is_finite() || number < 1000.0 {
        return false;
    }

    // 1000 for thousands, 1000000 for millions and so on
    let magnitude = 10f64.powf(3.0 * (number.log10() / 3.0).floor());

    // e.g. 3500000 is allowed to be 3.5M, but 12300000 must be 12M, so it isn't a rounded number
    let step = if number / magnitude < 10.0 {
        magnitude / 10.0
    } else {
        magnitude
    };

    number % step == 0.0
}

#[cfg(test)]
mod tests {
    use super::*;

    // Mirrors tests/unit/view-counts.test.mjs, which asserts these counts are
    // shortened via compact notation because isRoundedNumber returns true.
    #[test]
    fn shortens_the_view_counts_that_youtube_already_rounded() {
        for count in [1000.0, 1400.0, 14000.0, 143000.0, 3500000.0, 1200000000.0] {
            assert!(is_rounded_number(count), "{count}");
        }
    }

    #[test]
    fn rejects_unrounded_and_out_of_range_numbers() {
        assert!(!is_rounded_number(999.0));
        assert!(!is_rounded_number(1401.0));
        // 12300000 would display as 12M, so it is not a rounded number.
        assert!(!is_rounded_number(12300000.0));
        assert!(!is_rounded_number(f64::NAN));
        assert!(!is_rounded_number(f64::INFINITY));
    }
}

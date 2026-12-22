//! Download sizes, ported from `src/renderer/helpers/fileSize.js`.
//!
//! The JavaScript formats the number with an `Intl.NumberFormat` for the
//! current locale (falling back to English) and caches one formatter per
//! locale and fraction-digit count, because constructing them is expensive
//! and this runs once per download row. There is no locale data here: the
//! caller gets the English formatting, with thousands grouped by commas,
//! and localizes itself if it needs another locale's digits or separator.

/// Format a byte count in binary units, with one fraction digit below
/// ten of a unit and none above. Non-finite and non-positive counts are
/// `0 B`, and the unit stops at tebibytes however large the count is.
pub fn format_bytes(bytes: f64) -> String {
    if !bytes.is_finite() || bytes <= 0.0 {
        return "0 B".to_string();
    }

    const UNITS: [&str; 5] = ["B", "KiB", "MiB", "GiB", "TiB"];
    let unit_index =
        ((bytes.ln() / 1024f64.ln()).floor() as i64).clamp(0, UNITS.len() as i64 - 1) as usize;
    let value = bytes / 1024f64.powi(unit_index as i32);

    // Intl rounds half up, where Rust's `{:.1}` rounds half to even, so
    // round first and then print the already-rounded value.
    let rounded = if value < 10.0 {
        (value * 10.0).round() / 10.0
    } else {
        value.round()
    };
    format!("{} {}", group_thousands(rounded), UNITS[unit_index])
}

/// The English `Intl.NumberFormat` rendering of a non-negative value that
/// is already rounded to at most one fraction digit: commas every three
/// integer digits, and no trailing `.0`.
fn group_thousands(value: f64) -> String {
    let text = format!("{value:.1}");
    let (integer, fraction) = text.split_once('.').unwrap_or((&text, "0"));
    let mut grouped = String::new();
    for (index, digit) in integer.chars().enumerate() {
        if index > 0 && (integer.len() - index) % 3 == 0 {
            grouped.push(',');
        }
        grouped.push(digit);
    }
    if fraction == "0" {
        grouped
    } else {
        format!("{grouped}.{fraction}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn non_finite_and_non_positive_counts_are_zero() {
        for bytes in [0.0, -1.0, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert_eq!(format_bytes(bytes), "0 B", "{bytes}");
        }
    }

    #[test]
    fn bytes_below_a_kibibyte_stay_in_bytes() {
        assert_eq!(format_bytes(0.5), "0.5 B");
        assert_eq!(format_bytes(1.0), "1 B");
        assert_eq!(format_bytes(512.0), "512 B");
        assert_eq!(format_bytes(1023.0), "1,023 B");
    }

    #[test]
    fn one_fraction_digit_below_ten_of_a_unit() {
        assert_eq!(format_bytes(1024.0), "1 KiB");
        assert_eq!(format_bytes(1536.0), "1.5 KiB");
        assert_eq!(format_bytes(9.0 * 1024.0), "9 KiB");
        assert_eq!(format_bytes(10.0 * 1024.0), "10 KiB");
        assert_eq!(format_bytes(100.0 * 1024.0), "100 KiB");
        assert_eq!(format_bytes(1023.0 * 1024.0), "1,023 KiB");
    }

    #[test]
    fn larger_units_and_the_tebibyte_cap() {
        assert_eq!(format_bytes(1024f64.powi(2)), "1 MiB");
        assert_eq!(format_bytes(1_234_567.0), "1.2 MiB");
        assert_eq!(format_bytes(1024f64.powi(3)), "1 GiB");
        assert_eq!(format_bytes(1024f64.powi(4)), "1 TiB");
        assert_eq!(format_bytes(1024f64.powi(5)), "1,024 TiB");
    }

    #[test]
    fn rounding_matches_intl_half_up() {
        // 2.25 KiB: Intl gives 2.3, where round-half-to-even gives 2.2.
        assert_eq!(format_bytes(2304.0), "2.3 KiB");
        // Just under ten rounds up to a whole ten, with no fraction digit.
        assert_eq!(format_bytes(9.95 * 1024.0), "10 KiB");
        assert_eq!(format_bytes(999.5), "1,000 B");
    }
}

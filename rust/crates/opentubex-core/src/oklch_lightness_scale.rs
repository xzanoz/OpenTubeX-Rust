//! Decision behind the oklch lightness probe, ported from
//! `src/renderer/helpers/oklchLightnessScale.js`.
//!
//! Caller boundary: the JS module is a side-effect import that creates a
//! probe element, reads its computed color, and sets `--oklch-l` on the
//! document element. DOM access stays with the caller; this module only
//! parses the computed color and decides whether the scale must be raised.
//! No JS parity test exists for this module, so the tests below cover the
//! branches of the source directly.

/// CSS custom property the caller sets when the scale must be raised.
pub const OKLCH_L_PROPERTY: &str = "--oklch-l";

/// Value the caller assigns to [`OKLCH_L_PROPERTY`] on the old scale.
pub const RAISED_OKLCH_L: &str = "100";

/// The lightness number in a computed `oklch(...)` color, mirroring
/// `Number(/oklch\(([\d.]+)/.exec(color)?.[1])`: the first run of digits
/// and dots after `oklch(`, parsed as a number. A missing match or an
/// unparsable run (such as `1.2.3`) gives NaN, as in JavaScript.
pub fn parse_oklch_lightness(computed_color: Option<&str>) -> f64 {
    let Some(color) = computed_color else {
        return f64::NAN;
    };
    let Some(start) = color.find("oklch(").map(|index| index + "oklch(".len()) else {
        return f64::NAN;
    };
    let digits: String = color[start..]
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '.')
        .collect();
    if digits.is_empty() {
        return f64::NAN;
    }
    digits.parse().unwrap_or(f64::NAN)
}

/// Whether `--oklch-l` must be raised to 100. Electron's modern Chromium
/// always uses the specified 0..1 scale, so it never probes. Elsewhere the
/// probe color `oklch(from oklch(0.5 0 0) calc(l + 0.25) 0 0)` computes to
/// 0.75 on the specified scale and about 0.5025 on the old 0..100 scale, so
/// anything under 0.6 means the old scale. NaN (no readable probe) compares
/// false, leaving the property untouched, as in JavaScript.
pub fn should_raise_oklch_lightness(is_electron: bool, computed_color: Option<&str>) -> bool {
    !is_electron && parse_oklch_lightness(computed_color) < 0.6
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_the_lightness_number() {
        assert_eq!(parse_oklch_lightness(Some("oklch(0.75 0 0)")), 0.75);
        assert_eq!(parse_oklch_lightness(Some("oklch(50.25% 0 0)")), 50.25);
        assert_eq!(parse_oklch_lightness(Some("oklch(.5 0 0)")), 0.5);
    }

    #[test]
    fn unreadable_colors_are_nan() {
        assert!(parse_oklch_lightness(None).is_nan());
        assert!(parse_oklch_lightness(Some("rgb(0, 0, 0)")).is_nan());
        assert!(parse_oklch_lightness(Some("oklch(1.2.3 0 0)")).is_nan());
        assert!(parse_oklch_lightness(Some("oklch( 0 0)")).is_nan());
    }

    #[test]
    fn raises_only_on_the_old_scale_outside_electron() {
        // Old scale: (50 + 0.25)% reads back as a fraction under 0.6.
        assert!(should_raise_oklch_lightness(
            false,
            Some("oklch(0.5025 0 0)")
        ));
        // Specified scale: 0.75, no raise.
        assert!(!should_raise_oklch_lightness(
            false,
            Some("oklch(0.75 0 0)")
        ));
        // Electron never probes, whatever the color says.
        assert!(!should_raise_oklch_lightness(
            true,
            Some("oklch(0.5025 0 0)")
        ));
        // No readable probe: NaN < 0.6 is false.
        assert!(!should_raise_oklch_lightness(false, None));
    }
}

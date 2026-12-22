//! `ContrastCurve` behind `src/materialTheme.js`, ported from
//! `@material/material-color-utilities` 0.4.0
//! `dynamiccolor/contrast_curve.js`: a value (usually a required
//! contrast ratio) that changes with the scheme's contrast level.
//!
//! Parity: no JavaScript unit test of the library exists in this repo,
//! so the tests assert reference values produced by running the
//! installed 0.4.0 library under Node.
//!
//! Caller boundary: none, this is pure interpolation. `materialTheme.js`
//! always builds schemes at contrast level 0, where `get` returns
//! `normal`; the other levels exist for the library's general contract.

/// Values at contrast levels -1.0, 0.0, 0.5, and 1.0 respectively.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ContrastCurve {
    pub low: f64,
    pub normal: f64,
    pub medium: f64,
    pub high: f64,
}

fn lerp(start: f64, stop: f64, amount: f64) -> f64 {
    (1.0 - amount) * start + amount * stop
}

impl ContrastCurve {
    pub const fn new(low: f64, normal: f64, medium: f64, high: f64) -> Self {
        ContrastCurve {
            low,
            normal,
            medium,
            high,
        }
    }

    /// The value at `contrast_level`, piecewise-linear between the four
    /// anchor levels and clamped outside -1..=1, as in the source.
    pub fn get(&self, contrast_level: f64) -> f64 {
        if contrast_level <= -1.0 {
            self.low
        } else if contrast_level < 0.0 {
            lerp(self.low, self.normal, (contrast_level - (-1.0)) / 1.0)
        } else if contrast_level < 0.5 {
            lerp(self.normal, self.medium, (contrast_level - 0.0) / 0.5)
        } else if contrast_level < 1.0 {
            lerp(self.medium, self.high, (contrast_level - 0.5) / 0.5)
        } else {
            self.high
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Reference values from the installed 0.4.0 library under Node:
    // new ContrastCurve(3, 4.5, 7, 11).get(level).
    #[test]
    fn get_matches_the_library_at_every_anchor_and_between() {
        let curve = ContrastCurve::new(3.0, 4.5, 7.0, 11.0);
        let cases = [
            (-2.0, 3.0),
            (-1.0, 3.0),
            (-0.5, 3.75),
            (0.0, 4.5),
            (0.25, 5.75),
            (0.5, 7.0),
            (0.75, 9.0),
            (1.0, 11.0),
            (2.0, 11.0),
        ];
        for (level, expected) in cases {
            assert_eq!(curve.get(level), expected, "level {level}");
        }
    }

    #[test]
    fn level_zero_is_the_normal_value_material_theme_uses() {
        // The on-primary curve from the 2021 color spec.
        assert_eq!(ContrastCurve::new(4.5, 7.0, 11.0, 21.0).get(0.0), 7.0);
        // A flat curve stays flat at every level.
        let flat = ContrastCurve::new(1.0, 1.0, 1.0, 1.0);
        for level in [-1.0, -0.25, 0.0, 0.5, 1.0] {
            assert_eq!(flat.get(level), 1.0);
        }
    }
}

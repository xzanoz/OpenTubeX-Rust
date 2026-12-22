//! Contrast-ratio tone math behind `src/materialTheme.js`, ported from
//! `@material/material-color-utilities` 0.4.0 `contrast/contrast.js`
//! (the `Contrast` class), the first piece of the scheme/dynamic-color
//! layer above `material_hct`. The two L* conversions are transcribed
//! from the same library's `utils/color_utils.js`; they already exist in
//! `material_hct` and are repeated here only so this module compiles and
//! tests standalone, integration may deduplicate them.
//!
//! Parity: no JavaScript unit test of the library exists in this repo,
//! so the tests assert reference values produced by running the
//! installed 0.4.0 library under Node. `tests/unit/dynamic-colors.test.mjs`
//! only asserts relations between resolved colors.
//!
//! Caller boundary: none, this is pure tone math. Tones outside 0..=100
//! and ratios outside 1..=21 keep the JavaScript behavior (`-1.0` from
//! the safe forms, clamped tones in `ratio_of_tones`).

fn lab_f(t: f64) -> f64 {
    let e = 216.0 / 24389.0;
    let kappa = 24389.0 / 27.0;
    if t > e {
        t.powf(1.0 / 3.0)
    } else {
        (kappa * t + 16.0) / 116.0
    }
}

fn lab_invf(ft: f64) -> f64 {
    let e = 216.0 / 24389.0;
    let kappa = 24389.0 / 27.0;
    let ft3 = ft * ft * ft;
    if ft3 > e {
        ft3
    } else {
        (116.0 * ft - 16.0) / kappa
    }
}

fn y_from_lstar(lstar: f64) -> f64 {
    100.0 * lab_invf((lstar + 16.0) / 116.0)
}

fn lstar_from_y(y: f64) -> f64 {
    lab_f(y / 100.0) * 116.0 - 16.0
}

fn clamp_double(min: f64, max: f64, input: f64) -> f64 {
    if input < min {
        min
    } else if input > max {
        max
    } else {
        input
    }
}

/// Contrast ratio (1 to 21) between two tones; tones are clamped to
/// 0..=100 first, as in the source.
pub fn ratio_of_tones(tone_a: f64, tone_b: f64) -> f64 {
    let tone_a = clamp_double(0.0, 100.0, tone_a);
    let tone_b = clamp_double(0.0, 100.0, tone_b);
    ratio_of_ys(y_from_lstar(tone_a), y_from_lstar(tone_b))
}

pub fn ratio_of_ys(y1: f64, y2: f64) -> f64 {
    let lighter = if y1 > y2 { y1 } else { y2 };
    let darker = if lighter == y2 { y1 } else { y2 };
    (lighter + 5.0) / (darker + 5.0)
}

/// A tone >= `tone` reaching `ratio` against it, or -1 when unreachable
/// or `tone` is outside 0..=100. The +0.4 keeps the ratio after gamut
/// mapping, per the source comment.
pub fn lighter(tone: f64, ratio: f64) -> f64 {
    if !(0.0..=100.0).contains(&tone) {
        return -1.0;
    }
    let dark_y = y_from_lstar(tone);
    let light_y = ratio * (dark_y + 5.0) - 5.0;
    let real_contrast = ratio_of_ys(light_y, dark_y);
    let delta = (real_contrast - ratio).abs();
    if real_contrast < ratio && delta > 0.04 {
        return -1.0;
    }
    let return_value = lstar_from_y(light_y) + 0.4;
    if !(0.0..=100.0).contains(&return_value) {
        return -1.0;
    }
    return_value
}

/// A tone <= `tone` reaching `ratio` against it, or -1 when unreachable
/// or `tone` is outside 0..=100.
pub fn darker(tone: f64, ratio: f64) -> f64 {
    if !(0.0..=100.0).contains(&tone) {
        return -1.0;
    }
    let light_y = y_from_lstar(tone);
    let dark_y = (light_y + 5.0) / ratio - 5.0;
    let real_contrast = ratio_of_ys(light_y, dark_y);
    let delta = (real_contrast - ratio).abs();
    if real_contrast < ratio && delta > 0.04 {
        return -1.0;
    }
    let return_value = lstar_from_y(dark_y) - 0.4;
    if !(0.0..=100.0).contains(&return_value) {
        return -1.0;
    }
    return_value
}

/// `lighter`, but 100 instead of -1 when the ratio is unreachable. The
/// result is always a valid tone, it just may not reach the ratio.
pub fn lighter_unsafe(tone: f64, ratio: f64) -> f64 {
    let lighter_safe = lighter(tone, ratio);
    if lighter_safe < 0.0 {
        100.0
    } else {
        lighter_safe
    }
}

/// `darker`, but 0 instead of -1 when the ratio is unreachable.
pub fn darker_unsafe(tone: f64, ratio: f64) -> f64 {
    let darker_safe = darker(tone, ratio);
    if darker_safe < 0.0 {
        0.0
    } else {
        darker_safe
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(actual: f64, expected: f64) {
        assert!((actual - expected).abs() < 1e-9, "{actual} != {expected}");
    }

    // Reference values from the installed 0.4.0 library under Node.
    #[test]
    fn ratio_of_tones_matches_the_library() {
        close(ratio_of_tones(0.0, 100.0), 21.0);
        close(ratio_of_tones(50.0, 50.0), 1.0);
        // Out-of-range tones clamp before the ratio.
        close(ratio_of_tones(-10.0, 200.0), 21.0);
        close(ratio_of_tones(30.0, 80.0), 5.489659073285103);
        close(ratio_of_ys(100.0, 0.0), 21.0);
        close(ratio_of_ys(18.42, 2.5), 3.122666666666667);
    }

    #[test]
    fn lighter_and_darker_match_the_library() {
        close(lighter(20.0, 4.5), 62.86602448744208);
        close(lighter(30.0, 3.0), 60.92280351705485);
        close(lighter(0.0, 4.5), 49.28395864072102);
        close(darker(80.0, 4.5), 35.013842669647914);
        close(darker(70.0, 3.0), 37.88708557411892);
        close(darker(100.0, 4.5), 49.497934273204415);
        close(darker(50.0, 4.5), 1.4440329218107082);
    }

    #[test]
    fn unreachable_or_invalid_is_minus_one() {
        // T50 cannot reach 4.5 by going lighter; T90 cannot either.
        assert_eq!(lighter(50.0, 4.5), -1.0);
        assert_eq!(lighter(90.0, 4.5), -1.0);
        assert_eq!(lighter(0.0, 21.0), -1.0);
        assert_eq!(darker(10.0, 4.5), -1.0);
        assert_eq!(darker(100.0, 21.0), -1.0);
        assert_eq!(lighter(-1.0, 4.5), -1.0);
        assert_eq!(darker(101.0, 4.5), -1.0);
    }

    #[test]
    fn unsafe_forms_clamp_to_the_tone_range() {
        assert_eq!(lighter_unsafe(90.0, 4.5), 100.0);
        assert_eq!(darker_unsafe(10.0, 4.5), 0.0);
        close(lighter_unsafe(20.0, 4.5), 62.86602448744208);
        close(darker_unsafe(80.0, 4.5), 35.013842669647914);
    }
}

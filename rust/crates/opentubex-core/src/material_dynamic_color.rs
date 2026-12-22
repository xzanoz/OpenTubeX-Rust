//! `DynamicColor` tone resolution behind `src/materialTheme.js`,
//! ported from `@material/material-color-utilities` 0.4.0
//! `dynamiccolor/dynamic_color.js`: `foregroundTone` and friends, the
//! definition validation, and both spec delegates' `getTone` (2021,
//! which `materialTheme.js` uses through the default spec version, and
//! 2025). The contrast helpers are transcribed from
//! `contrast/contrast.js` so this module compiles standalone; they
//! also live in `material_contrast`, integration may deduplicate.
//!
//! Parity: no JavaScript unit test of the library exists in this repo,
//! so `foreground_tone`/`enable_light_foreground` assert reference
//! values from the installed 0.4.0 library under Node and the
//! `get_tone_*` tests follow the branches of the source.
//!
//! Caller boundary: a `DynamicColor` in the source is closures over a
//! scheme (palette, tone, background, contrast curve, tone-delta
//! pair). Here the caller evaluates those closures and passes plain
//! tones and desired ratios in; recursion into background and pair
//! roles is likewise the caller's. Turning the resolved tone into a
//! color is `material_hct`'s `TonalPalette` (2021) or an HCT at the
//! palette hue and multiplied chroma (2025), also the caller's. The
//! HCT cache is not ported; it is memoization, not logic.

// ---------------------------------------------------------------------
// Contrast helpers (contrast/contrast.js, via color_utils L*)
// ---------------------------------------------------------------------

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

fn ratio_of_tones(tone_a: f64, tone_b: f64) -> f64 {
    let tone_a = clamp_double(0.0, 100.0, tone_a);
    let tone_b = clamp_double(0.0, 100.0, tone_b);
    let y1 = y_from_lstar(tone_a);
    let y2 = y_from_lstar(tone_b);
    let lighter = if y1 > y2 { y1 } else { y2 };
    let darker = if lighter == y2 { y1 } else { y2 };
    (lighter + 5.0) / (darker + 5.0)
}

fn lighter(tone: f64, ratio: f64) -> f64 {
    if !(0.0..=100.0).contains(&tone) {
        return -1.0;
    }
    let dark_y = y_from_lstar(tone);
    let light_y = ratio * (dark_y + 5.0) - 5.0;
    let real_contrast = {
        let lighter_y = if light_y > dark_y { light_y } else { dark_y };
        let darker_y = if lighter_y == dark_y { light_y } else { dark_y };
        (lighter_y + 5.0) / (darker_y + 5.0)
    };
    if real_contrast < ratio && (real_contrast - ratio).abs() > 0.04 {
        return -1.0;
    }
    let return_value = lstar_from_y(light_y) + 0.4;
    if !(0.0..=100.0).contains(&return_value) {
        return -1.0;
    }
    return_value
}

fn darker(tone: f64, ratio: f64) -> f64 {
    if !(0.0..=100.0).contains(&tone) {
        return -1.0;
    }
    let light_y = y_from_lstar(tone);
    let dark_y = (light_y + 5.0) / ratio - 5.0;
    let real_contrast = {
        let lighter_y = if light_y > dark_y { light_y } else { dark_y };
        let darker_y = if lighter_y == dark_y { light_y } else { dark_y };
        (lighter_y + 5.0) / (darker_y + 5.0)
    };
    if real_contrast < ratio && (real_contrast - ratio).abs() > 0.04 {
        return -1.0;
    }
    let return_value = lstar_from_y(dark_y) - 0.4;
    if !(0.0..=100.0).contains(&return_value) {
        return -1.0;
    }
    return_value
}

fn lighter_unsafe(tone: f64, ratio: f64) -> f64 {
    let safe = lighter(tone, ratio);
    if safe < 0.0 {
        100.0
    } else {
        safe
    }
}

fn darker_unsafe(tone: f64, ratio: f64) -> f64 {
    let safe = darker(tone, ratio);
    if safe < 0.0 {
        0.0
    } else {
        safe
    }
}

// ---------------------------------------------------------------------
// DynamicColor statics
// ---------------------------------------------------------------------

/// The foreground tone reaching `ratio` against `bg_tone` as closely
/// as possible, preferring the side people prefer for that background.
pub fn foreground_tone(bg_tone: f64, ratio: f64) -> f64 {
    let lighter_tone = lighter_unsafe(bg_tone, ratio);
    let darker_tone = darker_unsafe(bg_tone, ratio);
    let lighter_ratio = ratio_of_tones(lighter_tone, bg_tone);
    let darker_ratio = ratio_of_tones(darker_tone, bg_tone);
    if tone_prefers_light_foreground(bg_tone) {
        // Edge case from the source: a very high desired ratio that
        // neither side reaches, with a negligible difference between
        // them, still prefers lighter (Tonal Spot on-primary-container
        // briefly turning black between high and max contrast).
        let negligible_difference = (lighter_ratio - darker_ratio).abs() < 0.1
            && lighter_ratio < ratio
            && darker_ratio < ratio;
        if lighter_ratio >= ratio || lighter_ratio >= darker_ratio || negligible_difference {
            lighter_tone
        } else {
            darker_tone
        }
    } else if darker_ratio >= ratio || darker_ratio >= lighter_ratio {
        darker_tone
    } else {
        lighter_tone
    }
}

/// People prefer white foregrounds on ~T60-70; T60 itself is excluded
/// so dark monochrome tertiary-container is not adjusted (source).
pub fn tone_prefers_light_foreground(tone: f64) -> bool {
    tone.round() < 60.0
}

/// Whether `tone` can reach 4.5 contrast with a lighter color.
pub fn tone_allows_light_foreground(tone: f64) -> bool {
    tone.round() <= 49.0
}

/// Pulls a tone that prefers but cannot support a light foreground
/// down to T49, where white reaches 4.5.
pub fn enable_light_foreground(tone: f64) -> f64 {
    if tone_prefers_light_foreground(tone) && !tone_allows_light_foreground(tone) {
        49.0
    } else {
        tone
    }
}

/// The initial tone `fromPalette` uses when no tone is given: the
/// background's resolved tone, or 50 without a background. The caller
/// supplies the background tone it resolved.
pub fn initial_tone_from_background(background_tone: Option<f64>) -> f64 {
    background_tone.unwrap_or(50.0)
}

/// The constructor's definition checks, as an error message instead of
/// a throw. `name` is the color's library name.
pub fn validate_definition(
    name: &str,
    has_background: bool,
    has_second_background: bool,
    has_contrast_curve: bool,
) -> Result<(), String> {
    if !has_background && has_second_background {
        return Err(format!(
            "Color {name} has secondBackground defined, but background is not defined."
        ));
    }
    if !has_background && has_contrast_curve {
        return Err(format!(
            "Color {name} has contrastCurve defined, but background is not defined."
        ));
    }
    if has_background && !has_contrast_curve {
        return Err(format!(
            "Color {name} has background defined, but contrastCurve is not defined."
        ));
    }
    Ok(())
}

/// `extendSpecVersion`'s validation: an extended color must keep the
/// original's name and background-ness.
pub fn validate_extended_color(
    original_name: &str,
    original_is_background: bool,
    spec_version: &str,
    extended_name: &str,
    extended_is_background: bool,
) -> Result<(), String> {
    if original_name != extended_name {
        return Err(format!(
            "Attempting to extend color {original_name} with color {extended_name} of different name for spec version {spec_version}."
        ));
    }
    if original_is_background != extended_is_background {
        let original_kind = if original_is_background {
            "background"
        } else {
            "foreground"
        };
        let extended_kind = if extended_is_background {
            "background"
        } else {
            "foreground"
        };
        return Err(format!(
            "Attempting to extend color {original_name} as a {original_kind} with color {extended_name} as a {extended_kind} for spec version {spec_version}."
        ));
    }
    Ok(())
}

/// `extendSpecVersion`'s per-field choice: the extended color's value
/// under its spec version, the original's otherwise.
pub fn choose_spec_value<T>(
    scheme_spec_version: &str,
    extended_spec_version: &str,
    original: T,
    extended: T,
) -> T {
    if scheme_spec_version == extended_spec_version {
        extended
    } else {
        original
    }
}

// ---------------------------------------------------------------------
// getTone delegates, over caller-evaluated inputs
// ---------------------------------------------------------------------

/// A background the caller resolved: its tone, the ratio this color's
/// contrast curve demands at the scheme's contrast level, and the
/// second background's tone when there is one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Background {
    pub tone: f64,
    pub desired_ratio: f64,
    pub second_tone: Option<f64>,
}

/// The 2021 tone-delta case, pre-read by the caller: which side this
/// color is, both roles' initial tones, and, when this color has a
/// background and both roles have contrast curves, the background tone
/// with each role's desired ratio.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DeltaPair2021 {
    pub am_nearer: bool,
    pub nearer_tone: f64,
    pub farther_tone: f64,
    pub delta: f64,
    pub stay_together: bool,
    pub background: Option<(f64, f64, f64)>,
}

/// 2021 `getTone`. With a tone-delta pair the pair decides; otherwise
/// the initial tone stands unless it misses its background ratio (or
/// contrast is decreasing), with the T50-59 awkward-zone adjustment
/// for backgrounds and the dual-background adjustment last.
pub fn get_tone_2021(
    initial_tone: f64,
    is_background: bool,
    is_dark: bool,
    contrast_level: f64,
    background: Option<Background>,
    delta_pair: Option<DeltaPair2021>,
) -> f64 {
    let decreasing_contrast = contrast_level < 0.0;
    if let Some(pair) = delta_pair {
        let expansion_dir = if is_dark { 1.0 } else { -1.0 };
        let mut n_tone = pair.nearer_tone;
        let mut f_tone = pair.farther_tone;
        if let Some((bg_tone, n_contrast, f_contrast)) = pair.background {
            if ratio_of_tones(bg_tone, n_tone) < n_contrast {
                n_tone = foreground_tone(bg_tone, n_contrast);
            }
            if ratio_of_tones(bg_tone, f_tone) < f_contrast {
                f_tone = foreground_tone(bg_tone, f_contrast);
            }
            if decreasing_contrast {
                n_tone = foreground_tone(bg_tone, n_contrast);
                f_tone = foreground_tone(bg_tone, f_contrast);
            }
        }
        if (f_tone - n_tone) * expansion_dir < pair.delta {
            // Expand farther to match the delta...
            f_tone = clamp_double(0.0, 100.0, n_tone + pair.delta * expansion_dir);
            if (f_tone - n_tone) * expansion_dir < pair.delta {
                // ...or contract nearer when farther hit the bound.
                n_tone = clamp_double(0.0, 100.0, f_tone - pair.delta * expansion_dir);
            }
        }
        // Avoids the 50-59 awkward zone.
        if (50.0..60.0).contains(&n_tone) {
            if expansion_dir > 0.0 {
                n_tone = 60.0;
                f_tone = f_tone.max(n_tone + pair.delta * expansion_dir);
            } else {
                n_tone = 49.0;
                f_tone = f_tone.min(n_tone + pair.delta * expansion_dir);
            }
        } else if (50.0..60.0).contains(&f_tone) {
            if pair.stay_together {
                if expansion_dir > 0.0 {
                    n_tone = 60.0;
                    f_tone = f_tone.max(n_tone + pair.delta * expansion_dir);
                } else {
                    n_tone = 49.0;
                    f_tone = f_tone.min(n_tone + pair.delta * expansion_dir);
                }
            } else if expansion_dir > 0.0 {
                f_tone = 60.0;
            } else {
                f_tone = 49.0;
            }
        }
        return if pair.am_nearer { n_tone } else { f_tone };
    }

    let mut answer = initial_tone;
    let Some(background) = background else {
        return answer;
    };
    let desired_ratio = background.desired_ratio;
    if ratio_of_tones(background.tone, answer) < desired_ratio {
        answer = foreground_tone(background.tone, desired_ratio);
    }
    if decreasing_contrast {
        answer = foreground_tone(background.tone, desired_ratio);
    }
    if is_background && (50.0..60.0).contains(&answer) {
        answer = if ratio_of_tones(49.0, background.tone) >= desired_ratio {
            49.0
        } else {
            60.0
        };
    }
    let Some(second_tone) = background.second_tone else {
        return answer;
    };
    dual_background_tone(answer, background.tone, second_tone, desired_ratio)
}

fn dual_background_tone(answer: f64, bg_tone1: f64, bg_tone2: f64, desired_ratio: f64) -> f64 {
    let upper = bg_tone1.max(bg_tone2);
    let lower = bg_tone1.min(bg_tone2);
    if ratio_of_tones(upper, answer) >= desired_ratio
        && ratio_of_tones(lower, answer) >= desired_ratio
    {
        return answer;
    }
    let light_option = lighter(upper, desired_ratio);
    let dark_option = darker(lower, desired_ratio);
    let mut availables = Vec::new();
    if light_option != -1.0 {
        availables.push(light_option);
    }
    if dark_option != -1.0 {
        availables.push(dark_option);
    }
    let prefers_light =
        tone_prefers_light_foreground(bg_tone1) || tone_prefers_light_foreground(bg_tone2);
    if prefers_light {
        return if light_option < 0.0 {
            100.0
        } else {
            light_option
        };
    }
    if availables.len() == 1 {
        return availables[0];
    }
    if dark_option < 0.0 {
        0.0
    } else {
        dark_option
    }
}

/// How the 2025 delegate fulfills a tone-delta constraint.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeltaConstraint2025 {
    Exact,
    Nearer,
    Farther,
}

/// The 2025 tone-delta case, pre-read by the caller: this color's
/// initial tone, the other role's resolved tone, and the signed delta
/// (see `material_tone_delta_pair`'s `absolute_delta_2025`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DeltaPair2025 {
    pub am_role_a: bool,
    pub ref_tone: f64,
    pub absolute_delta: f64,
    pub constraint: DeltaConstraint2025,
}

/// 2025 `getTone`. `name_ends_fixed_dim` is the source's
/// `name.endsWith('_fixed_dim')` exemption from the background
/// awkward-zone clamp.
pub fn get_tone_2025(
    initial_tone: f64,
    is_background: bool,
    name_ends_fixed_dim: bool,
    contrast_level: f64,
    background: Option<Background>,
    delta_pair: Option<DeltaPair2025>,
) -> f64 {
    if let Some(pair) = delta_pair {
        let relative_delta = pair.absolute_delta * if pair.am_role_a { 1.0 } else { -1.0 };
        let mut self_tone = initial_tone;
        match pair.constraint {
            DeltaConstraint2025::Exact => {
                self_tone = clamp_double(0.0, 100.0, pair.ref_tone + relative_delta);
            }
            DeltaConstraint2025::Nearer => {
                self_tone = if relative_delta > 0.0 {
                    clamp_double(
                        0.0,
                        100.0,
                        clamp_double(pair.ref_tone, pair.ref_tone + relative_delta, self_tone),
                    )
                } else {
                    clamp_double(
                        0.0,
                        100.0,
                        clamp_double(pair.ref_tone + relative_delta, pair.ref_tone, self_tone),
                    )
                };
            }
            DeltaConstraint2025::Farther => {
                self_tone = if relative_delta > 0.0 {
                    clamp_double(pair.ref_tone + relative_delta, 100.0, self_tone)
                } else {
                    clamp_double(0.0, pair.ref_tone + relative_delta, self_tone)
                };
            }
        }
        if let Some(background) = background {
            self_tone = if ratio_of_tones(background.tone, self_tone) >= background.desired_ratio
                && contrast_level >= 0.0
            {
                self_tone
            } else {
                foreground_tone(background.tone, background.desired_ratio)
            };
        }
        return avoid_awkward_zone_2025(self_tone, is_background, name_ends_fixed_dim);
    }

    let mut answer = initial_tone;
    let Some(background) = background else {
        return answer;
    };
    let desired_ratio = background.desired_ratio;
    answer = if ratio_of_tones(background.tone, answer) >= desired_ratio && contrast_level >= 0.0 {
        answer
    } else {
        foreground_tone(background.tone, desired_ratio)
    };
    answer = avoid_awkward_zone_2025(answer, is_background, name_ends_fixed_dim);
    let Some(second_tone) = background.second_tone else {
        return answer;
    };
    dual_background_tone(answer, background.tone, second_tone, desired_ratio)
}

fn avoid_awkward_zone_2025(tone: f64, is_background: bool, name_ends_fixed_dim: bool) -> f64 {
    if is_background && !name_ends_fixed_dim {
        if tone >= 57.0 {
            clamp_double(65.0, 100.0, tone)
        } else {
            clamp_double(0.0, 49.0, tone)
        }
    } else {
        tone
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
    fn foreground_tone_matches_the_library() {
        close(foreground_tone(90.0, 7.0), 30.51331539857094);
        close(foreground_tone(10.0, 7.0), 68.33365888150453);
        close(foreground_tone(50.0, 4.5), 1.4440329218107082);
        close(foreground_tone(60.0, 4.5), 16.876739524157045);
        close(foreground_tone(49.0, 4.5), 99.09913289184654);
    }

    #[test]
    fn enable_light_foreground_matches_the_library() {
        let cases = [
            (49.0, 49.0),
            (49.6, 49.0),
            (50.0, 49.0),
            (59.4, 49.0),
            (59.6, 59.6),
            (60.0, 60.0),
        ];
        for (tone, expected) in cases {
            assert_eq!(enable_light_foreground(tone), expected, "tone {tone}");
        }
        assert!(tone_prefers_light_foreground(59.4));
        assert!(!tone_prefers_light_foreground(59.6));
        assert!(tone_allows_light_foreground(49.4));
        assert!(!tone_allows_light_foreground(49.6));
    }

    #[test]
    fn definition_validation_matches_the_constructor() {
        assert!(validate_definition("primary", true, false, true).is_ok());
        assert!(validate_definition("surface", false, false, false).is_ok());
        assert!(validate_definition("x", false, true, false)
            .unwrap_err()
            .contains("secondBackground"));
        assert!(validate_definition("x", false, false, true)
            .unwrap_err()
            .contains("contrastCurve"));
        assert!(validate_definition("x", true, false, false)
            .unwrap_err()
            .contains("contrastCurve is not defined"));
        assert_eq!(initial_tone_from_background(None), 50.0);
        assert_eq!(initial_tone_from_background(Some(98.0)), 98.0);
    }

    #[test]
    fn extended_color_validation_and_choice() {
        assert!(validate_extended_color("primary", true, "2025", "primary", true).is_ok());
        assert!(
            validate_extended_color("primary", true, "2025", "secondary", true)
                .unwrap_err()
                .contains("different name")
        );
        assert!(
            validate_extended_color("primary", true, "2025", "primary", false)
                .unwrap_err()
                .contains("as a background")
        );
        assert_eq!(choose_spec_value("2025", "2025", 40.0, 41.0), 41.0);
        assert_eq!(choose_spec_value("2021", "2025", 40.0, 41.0), 40.0);
    }

    #[test]
    fn tone_2021_without_background_stands() {
        assert_eq!(get_tone_2021(98.0, true, false, 0.0, None, None), 98.0);
        assert_eq!(get_tone_2021(6.0, true, true, -1.0, None, None), 6.0);
    }

    #[test]
    fn tone_2021_good_enough_is_not_improved() {
        // Primary T40 on the highest light surface (surface-dim T87)
        // already beats its 4.5 curve value at contrast level 0.
        let bg = Background {
            tone: 87.0,
            desired_ratio: 4.5,
            second_tone: None,
        };
        assert_eq!(get_tone_2021(40.0, true, false, 0.0, Some(bg), None), 40.0);
        // Decreasing contrast pulls it to the bare minimum instead.
        let pulled = get_tone_2021(40.0, true, false, -1.0, Some(bg), None);
        close(pulled, foreground_tone(87.0, 4.5));
        assert!(pulled > 40.0);
    }

    #[test]
    fn tone_2021_missed_ratio_is_repaired() {
        let bg = Background {
            tone: 87.0,
            desired_ratio: 7.0,
            second_tone: None,
        };
        let repaired = get_tone_2021(80.0, false, false, 0.0, Some(bg), None);
        close(repaired, foreground_tone(87.0, 7.0));
        assert!(ratio_of_tones(87.0, repaired) >= 7.0);
    }

    #[test]
    fn tone_2021_delta_pair_expands_and_avoids_the_awkward_zone() {
        // Light primary-container (nearer, T90) / primary (farther,
        // T40), delta 10, on surface-dim T87 with curves 1 and 4.5:
        // both already satisfy contrast and the delta, tones stand.
        let pair = DeltaPair2021 {
            am_nearer: true,
            nearer_tone: 90.0,
            farther_tone: 40.0,
            delta: 10.0,
            stay_together: false,
            background: Some((87.0, 1.0, 4.5)),
        };
        assert_eq!(
            get_tone_2021(90.0, true, false, 0.0, None, Some(pair)),
            90.0
        );
        let farther = DeltaPair2021 {
            am_nearer: false,
            ..pair
        };
        assert_eq!(
            get_tone_2021(40.0, true, false, 0.0, None, Some(farther)),
            40.0
        );
        // Dark pair squeezed into the awkward zone: nearer T55 moves
        // to 60 and farther keeps the delta above it.
        let squeezed = DeltaPair2021 {
            am_nearer: true,
            nearer_tone: 55.0,
            farther_tone: 58.0,
            delta: 10.0,
            stay_together: false,
            background: None,
        };
        assert_eq!(
            get_tone_2021(55.0, true, true, 0.0, None, Some(squeezed)),
            60.0
        );
        let squeezed_farther = DeltaPair2021 {
            am_nearer: false,
            ..squeezed
        };
        assert_eq!(
            get_tone_2021(58.0, true, true, 0.0, None, Some(squeezed_farther)),
            70.0
        );
    }

    #[test]
    fn tone_2025_delta_constraints_and_awkward_zone() {
        let exact = DeltaPair2025 {
            am_role_a: true,
            ref_tone: 40.0,
            absolute_delta: 10.0,
            constraint: DeltaConstraint2025::Exact,
        };
        assert_eq!(
            get_tone_2025(90.0, false, false, 0.0, None, Some(exact)),
            50.0
        );
        // As role B the sign flips.
        let exact_b = DeltaPair2025 {
            am_role_a: false,
            ..exact
        };
        assert_eq!(
            get_tone_2025(90.0, false, false, 0.0, None, Some(exact_b)),
            30.0
        );
        // Background tones clamp out of 50..65 unless fixed-dim: the
        // exact pair lands on T50, clamped to 49, exempt when fixed-dim.
        assert_eq!(
            get_tone_2025(90.0, true, false, 0.0, None, Some(exact)),
            49.0
        );
        assert_eq!(
            get_tone_2025(90.0, true, true, 0.0, None, Some(exact)),
            50.0
        );
        let exact57 = DeltaPair2025 {
            ref_tone: 47.0,
            ..exact
        };
        assert_eq!(
            get_tone_2025(90.0, true, false, 0.0, None, Some(exact57)),
            65.0
        );
    }

    #[test]
    fn tone_2025_background_clamp_without_pair() {
        let bg = Background {
            tone: 98.0,
            desired_ratio: 1.0,
            second_tone: None,
        };
        // T55 already beats ratio 1, then the background clamp pulls
        // it to 49 (below 57).
        assert_eq!(get_tone_2025(55.0, true, false, 0.0, Some(bg), None), 49.0);
        assert_eq!(get_tone_2025(55.0, false, false, 0.0, Some(bg), None), 55.0);
    }
}

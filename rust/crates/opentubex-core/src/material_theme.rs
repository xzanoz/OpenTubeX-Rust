//! The decisions of `src/materialTheme.js` around Material Color
//! Utilities: which palettes a seed expands to, how Android shade numbers
//! map to HCT tones, how a wallpaper palette becomes a scheme, and the
//! black-surface overrides. The constants and seed normalization are in
//! `material_theme_constants`.
//!
//! Caller boundary, stated plainly: `Hct`, `TonalPalette`, `SchemeTonalSpot`
//! and `DynamicScheme` from `@material/material-color-utilities` are not
//! reimplemented here. A full HCT/CAM16 port without the library's own
//! values to test against would claim a parity it cannot prove, so the
//! color math stays with the caller (the documented JS bridge), which
//! supplies each palette's tone colors and each role's resolved color.
//! This module decides the wiring those values flow through. There is no
//! direct JavaScript unit test of these decisions —
//! `tests/unit/dynamic-colors.test.mjs` asserts relations between resolved
//! colors — so the tests below follow the branches of the source instead.

/// Android resource shade numbers, lightest to darkest.
pub const SHADES: [u16; 13] = [0, 10, 50, 100, 200, 300, 400, 500, 600, 700, 800, 900, 1000];

/// Android shades run in the opposite direction to HCT tones.
pub fn shade_tone(shade: u16) -> f64 {
    100.0 - f64::from(shade) / 10.0
}

/// The five palette families of a seed palette, in source order, each
/// paired with the `SchemeTonalSpot` palette it comes from.
pub const SEED_FAMILIES: [(&str, &str); 5] = [
    ("accent1", "primaryPalette"),
    ("accent2", "secondaryPalette"),
    ("accent3", "tertiaryPalette"),
    ("neutral1", "neutralPalette"),
    ("neutral2", "neutralVariantPalette"),
];

/// Black surfaces step up from pure black, matching the regular Black
/// theme's elevation: role to neutral-palette tone.
pub const BLACK_SURFACE_TONES: [(&str, f64); 6] = [
    ("surface", 0.0),
    ("surfaceContainerLowest", 0.0),
    ("surfaceContainerLow", 4.0),
    ("surfaceContainer", 8.0),
    ("surfaceContainerHigh", 12.0),
    ("surfaceContainerHighest", 16.0),
];

/// How one family of a wallpaper palette becomes a tonal palette. The
/// family's shade-500 color anchors it either way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TonalPlan {
    /// Keep the anchor's hue and chroma (`TonalPalette.fromHct`).
    FromHct,
    /// Keep the hue, cap the chroma (`TonalPalette.fromHueAndChroma`), so
    /// expressive wallpaper palettes cannot tint black surfaces, text, and
    /// outlines.
    CappedChroma(f64),
}

/// Preserve Android's wallpaper palettes while resolving Material 3 roles.
/// Black keeps the accent palettes but caps neutral chroma.
pub fn tonal_plan(family: &str, anchor_chroma: f64, black: bool) -> TonalPlan {
    let max_chroma = if !black {
        f64::INFINITY
    } else if family == "neutral1" {
        4.0
    } else if family == "neutral2" {
        8.0
    } else {
        f64::INFINITY
    };
    if anchor_chroma > max_chroma {
        TonalPlan::CappedChroma(max_chroma)
    } else {
        TonalPlan::FromHct
    }
}

/// The scheme template is a tonal-spot scheme seeded from `accent1`'s
/// shade 500, dark when either dark or black is asked for, at contrast
/// level 0. Returns `(seed_family, seed_shade, is_dark, contrast_level)`.
pub fn scheme_template(dark: bool, black: bool) -> (&'static str, u16, bool, f64) {
    ("accent1", 500, dark || black, 0.0)
}

/// The seed palette's own scheme is always the light tonal-spot scheme at
/// contrast level 0, whatever theme the palette will serve.
pub fn seed_scheme_is_dark() -> bool {
    false
}

/// Applies the black-surface overrides to resolved roles: each listed
/// role takes the neutral palette's color at its tone, supplied by the
/// caller. Roles not listed, and every role when not black, keep the
/// scheme's color.
pub fn apply_black_surfaces(
    roles: &mut [(String, String)],
    black: bool,
    neutral_tone_color: impl Fn(f64) -> String,
) {
    if !black {
        return;
    }
    for (role, tone) in BLACK_SURFACE_TONES {
        if let Some(entry) = roles.iter_mut().find(|(name, _)| name == role) {
            entry.1 = neutral_tone_color(tone);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shades_run_opposite_to_tones() {
        assert_eq!(shade_tone(0), 100.0);
        assert_eq!(shade_tone(500), 50.0);
        assert_eq!(shade_tone(1000), 0.0);
        let tones: Vec<f64> = SHADES.iter().map(|shade| shade_tone(*shade)).collect();
        assert_eq!(
            tones,
            [100.0, 99.0, 95.0, 90.0, 80.0, 70.0, 60.0, 50.0, 40.0, 30.0, 20.0, 10.0, 0.0]
        );
    }

    #[test]
    fn seed_families_map_to_scheme_palettes_in_order() {
        assert_eq!(
            SEED_FAMILIES.map(|(family, _)| family),
            ["accent1", "accent2", "accent3", "neutral1", "neutral2"]
        );
        assert!(!seed_scheme_is_dark());
    }

    #[test]
    fn black_caps_only_neutral_chroma_and_only_when_exceeded() {
        for family in ["accent1", "accent2", "accent3", "neutral1", "neutral2"] {
            assert_eq!(tonal_plan(family, 80.0, false), TonalPlan::FromHct);
        }
        assert_eq!(tonal_plan("accent1", 80.0, true), TonalPlan::FromHct);
        assert_eq!(
            tonal_plan("neutral1", 80.0, true),
            TonalPlan::CappedChroma(4.0)
        );
        assert_eq!(
            tonal_plan("neutral2", 80.0, true),
            TonalPlan::CappedChroma(8.0)
        );
        // At or under the cap the anchor palette is kept as is.
        assert_eq!(tonal_plan("neutral1", 4.0, true), TonalPlan::FromHct);
        assert_eq!(tonal_plan("neutral2", 2.0, true), TonalPlan::FromHct);
    }

    #[test]
    fn the_template_is_dark_for_dark_or_black() {
        assert_eq!(scheme_template(false, false), ("accent1", 500, false, 0.0));
        assert_eq!(scheme_template(true, false), ("accent1", 500, true, 0.0));
        assert_eq!(scheme_template(false, true), ("accent1", 500, true, 0.0));
        assert_eq!(scheme_template(true, true), ("accent1", 500, true, 0.0));
    }

    #[test]
    fn black_surfaces_step_up_from_pure_black() {
        let mut roles = vec![
            ("surface".to_string(), "#111111".to_string()),
            ("surfaceContainerLow".to_string(), "#222222".to_string()),
            ("surfaceContainerHighest".to_string(), "#333333".to_string()),
            ("primary".to_string(), "#abcdef".to_string()),
        ];
        apply_black_surfaces(&mut roles, false, |tone| format!("tone{tone}"));
        assert_eq!(roles[0].1, "#111111");
        apply_black_surfaces(&mut roles, true, |tone| format!("tone{tone}"));
        assert_eq!(roles[0].1, "tone0");
        assert_eq!(roles[1].1, "tone4");
        assert_eq!(roles[2].1, "tone16");
        // Accent roles keep the scheme's color.
        assert_eq!(roles[3].1, "#abcdef");
    }
}

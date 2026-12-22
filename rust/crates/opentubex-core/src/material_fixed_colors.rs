//! The fixed-color role definitions of the 2021 dynamic-color spec
//! behind `src/materialTheme.js`, ported from
//! `@material/material-color-utilities` 0.4.0
//! `dynamiccolor/color_spec_2021.js`: the twelve `*Fixed`,
//! `*FixedDim`, `on*Fixed`, and `on*FixedVariant` roles for the
//! primary, secondary, and tertiary palettes. `material_color_roles`
//! covers the roles `materialTheme.js` resolves and leaves these
//! out; the 2025 spec overrides the same twelve roles with different
//! rules, which are not ported here.
//!
//! Parity: no JavaScript unit test of the library exists in this
//! repo, so the tests follow the source table and assert initial
//! tones the installed 0.4.0 library resolved under Node for seed
//! `#6750a4` (tonal-spot light: primary fixed 90, fixed dim 80, on
//! primary fixed 10, on primary fixed variant 30; monochrome:
//! primary fixed 40).
//!
//! Caller boundary: this is the definition table only, in the same
//! shape as `material_color_roles`. Resolving a role's tone against
//! its background, second background, and tone-delta pair is
//! `material_dynamic_color`; turning tone plus palette into a color
//! is `material_hct`. Fixed tones do not depend on dark mode, only
//! on whether the scheme is monochrome.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Palette {
    Primary,
    Secondary,
    Tertiary,
}

/// A background a fixed role resolves against: the scheme's highest
/// surface (surface-bright in dark, surface-dim in light), or one of
/// the fixed roles by name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Background {
    HighestSurface,
    Role(&'static str),
}

/// The tone-delta constraint as the source declares it: each fixed /
/// fixed-dim pair is declared on both roles, `lighter`, staying
/// together, delta 10.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DeltaPair {
    pub role_a: &'static str,
    pub role_b: &'static str,
    pub delta: f64,
    pub polarity: &'static str,
    pub stay_together: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FixedColorRole {
    /// The scheme getter name, as in `MaterialDynamicColors`.
    pub name: &'static str,
    /// The library color name (`DynamicColor.name`).
    pub library_name: &'static str,
    pub palette: Palette,
    /// Initial tone in a non-monochrome scheme.
    pub tone: f64,
    /// Initial tone in a monochrome scheme, when it differs. The one
    /// role without an override is `onSecondaryFixed`.
    pub monochrome_tone: Option<f64>,
    pub is_background: bool,
    pub background: Background,
    /// Only the `on*Fixed*` roles have one: the fixed role, while
    /// `background` is its dim partner.
    pub second_background: Option<Background>,
    /// Contrast curve anchors (contrast levels -1, 0, 0.5, 1).
    pub contrast_curve: [f64; 4],
    pub tone_delta_pair: Option<DeltaPair>,
}

impl FixedColorRole {
    /// The role's initial tone before background/pair adjustment.
    pub fn initial_tone(&self, is_monochrome: bool) -> f64 {
        if is_monochrome {
            if let Some(tone) = self.monochrome_tone {
                return tone;
            }
        }
        self.tone
    }
}

const fn lighter_pair(role_a: &'static str, role_b: &'static str) -> Option<DeltaPair> {
    Some(DeltaPair {
        role_a,
        role_b,
        delta: 10.0,
        polarity: "lighter",
        stay_together: true,
    })
}

#[allow(clippy::too_many_arguments)]
const fn role(
    name: &'static str,
    library_name: &'static str,
    palette: Palette,
    tone: f64,
    monochrome_tone: Option<f64>,
    is_background: bool,
    background: Background,
    second_background: Option<Background>,
    contrast_curve: [f64; 4],
    tone_delta_pair: Option<DeltaPair>,
) -> FixedColorRole {
    FixedColorRole {
        name,
        library_name,
        palette,
        tone,
        monochrome_tone,
        is_background,
        background,
        second_background,
        contrast_curve,
        tone_delta_pair,
    }
}

use Background::{HighestSurface, Role};
use Palette::{Primary, Secondary, Tertiary};

/// The twelve fixed roles in source order: primary, secondary, then
/// tertiary, each fixed, fixed dim, on fixed, on fixed variant.
pub const FIXED_COLOR_ROLES_2021: [FixedColorRole; 12] = [
    role(
        "primaryFixed",
        "primary_fixed",
        Primary,
        90.0,
        Some(40.0),
        true,
        HighestSurface,
        None,
        [1.0, 1.0, 3.0, 4.5],
        lighter_pair("primaryFixed", "primaryFixedDim"),
    ),
    role(
        "primaryFixedDim",
        "primary_fixed_dim",
        Primary,
        80.0,
        Some(30.0),
        true,
        HighestSurface,
        None,
        [1.0, 1.0, 3.0, 4.5],
        lighter_pair("primaryFixed", "primaryFixedDim"),
    ),
    role(
        "onPrimaryFixed",
        "on_primary_fixed",
        Primary,
        10.0,
        Some(100.0),
        false,
        Role("primaryFixedDim"),
        Some(Role("primaryFixed")),
        [4.5, 7.0, 11.0, 21.0],
        None,
    ),
    role(
        "onPrimaryFixedVariant",
        "on_primary_fixed_variant",
        Primary,
        30.0,
        Some(90.0),
        false,
        Role("primaryFixedDim"),
        Some(Role("primaryFixed")),
        [3.0, 4.5, 7.0, 11.0],
        None,
    ),
    role(
        "secondaryFixed",
        "secondary_fixed",
        Secondary,
        90.0,
        Some(80.0),
        true,
        HighestSurface,
        None,
        [1.0, 1.0, 3.0, 4.5],
        lighter_pair("secondaryFixed", "secondaryFixedDim"),
    ),
    role(
        "secondaryFixedDim",
        "secondary_fixed_dim",
        Secondary,
        80.0,
        Some(70.0),
        true,
        HighestSurface,
        None,
        [1.0, 1.0, 3.0, 4.5],
        lighter_pair("secondaryFixed", "secondaryFixedDim"),
    ),
    role(
        "onSecondaryFixed",
        "on_secondary_fixed",
        Secondary,
        10.0,
        None,
        false,
        Role("secondaryFixedDim"),
        Some(Role("secondaryFixed")),
        [4.5, 7.0, 11.0, 21.0],
        None,
    ),
    role(
        "onSecondaryFixedVariant",
        "on_secondary_fixed_variant",
        Secondary,
        30.0,
        Some(25.0),
        false,
        Role("secondaryFixedDim"),
        Some(Role("secondaryFixed")),
        [3.0, 4.5, 7.0, 11.0],
        None,
    ),
    role(
        "tertiaryFixed",
        "tertiary_fixed",
        Tertiary,
        90.0,
        Some(40.0),
        true,
        HighestSurface,
        None,
        [1.0, 1.0, 3.0, 4.5],
        lighter_pair("tertiaryFixed", "tertiaryFixedDim"),
    ),
    role(
        "tertiaryFixedDim",
        "tertiary_fixed_dim",
        Tertiary,
        80.0,
        Some(30.0),
        true,
        HighestSurface,
        None,
        [1.0, 1.0, 3.0, 4.5],
        lighter_pair("tertiaryFixed", "tertiaryFixedDim"),
    ),
    role(
        "onTertiaryFixed",
        "on_tertiary_fixed",
        Tertiary,
        10.0,
        Some(100.0),
        false,
        Role("tertiaryFixedDim"),
        Some(Role("tertiaryFixed")),
        [4.5, 7.0, 11.0, 21.0],
        None,
    ),
    role(
        "onTertiaryFixedVariant",
        "on_tertiary_fixed_variant",
        Tertiary,
        30.0,
        Some(90.0),
        false,
        Role("tertiaryFixedDim"),
        Some(Role("tertiaryFixed")),
        [3.0, 4.5, 7.0, 11.0],
        None,
    ),
];

/// Look a fixed role up by its scheme getter name.
pub fn fixed_color_role(name: &str) -> Option<&'static FixedColorRole> {
    FIXED_COLOR_ROLES_2021.iter().find(|role| role.name == name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tonal_spot_initial_tones_match_the_library() {
        // Resolved tones Node printed for a tonal-spot light scheme
        // from seed #6750a4; at contrast level 0 the backgrounds do
        // not move these roles off their initial tones.
        assert_eq!(
            fixed_color_role("primaryFixed")
                .unwrap()
                .initial_tone(false),
            90.0
        );
        assert_eq!(
            fixed_color_role("primaryFixedDim")
                .unwrap()
                .initial_tone(false),
            80.0
        );
        assert_eq!(
            fixed_color_role("onPrimaryFixed")
                .unwrap()
                .initial_tone(false),
            10.0
        );
        assert_eq!(
            fixed_color_role("onPrimaryFixedVariant")
                .unwrap()
                .initial_tone(false),
            30.0
        );
        assert_eq!(
            fixed_color_role("secondaryFixed")
                .unwrap()
                .initial_tone(false),
            90.0
        );
        assert_eq!(
            fixed_color_role("tertiaryFixed")
                .unwrap()
                .initial_tone(false),
            90.0
        );
    }

    #[test]
    fn monochrome_tones_match_the_library_and_source() {
        // Node resolved primaryFixed to tone 40 in a monochrome
        // scheme from the same seed; the rest follow the source.
        assert_eq!(
            fixed_color_role("primaryFixed").unwrap().initial_tone(true),
            40.0
        );
        assert_eq!(
            fixed_color_role("secondaryFixed")
                .unwrap()
                .initial_tone(true),
            80.0
        );
        assert_eq!(
            fixed_color_role("onSecondaryFixedVariant")
                .unwrap()
                .initial_tone(true),
            25.0
        );
        // onSecondaryFixed is the one role with no monochrome
        // override, so it keeps tone 10 either way.
        assert_eq!(
            fixed_color_role("onSecondaryFixed")
                .unwrap()
                .initial_tone(true),
            10.0
        );
    }

    #[test]
    fn table_shape_follows_the_source() {
        assert_eq!(FIXED_COLOR_ROLES_2021.len(), 12);
        for role in &FIXED_COLOR_ROLES_2021 {
            if role.name.contains("FixedDim")
                || role.name.ends_with("Fixed") && !role.name.starts_with("on")
            {
                assert!(role.is_background, "{}", role.name);
                assert_eq!(role.background, Background::HighestSurface);
                let pair = role.tone_delta_pair.unwrap();
                assert_eq!(pair.delta, 10.0);
                assert_eq!(pair.polarity, "lighter");
                assert!(pair.stay_together);
                assert_eq!(role.contrast_curve, [1.0, 1.0, 3.0, 4.5]);
            } else {
                assert!(!role.is_background, "{}", role.name);
                assert!(role.tone_delta_pair.is_none());
                // Background is the dim partner, second background
                // the fixed role itself.
                let Background::Role(background) = role.background else {
                    panic!("{} background", role.name)
                };
                assert!(background.ends_with("FixedDim"), "{}", role.name);
                assert!(matches!(
                    role.second_background,
                    Some(Background::Role(second)) if second.ends_with("Fixed")
                ));
            }
        }
        assert!(fixed_color_role("primary").is_none());
    }
}

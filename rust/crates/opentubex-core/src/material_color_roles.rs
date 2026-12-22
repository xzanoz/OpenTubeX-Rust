//! The 2021 dynamic-color role definitions behind
//! `src/materialTheme.js`, ported from
//! `@material/material-color-utilities` 0.4.0
//! `dynamiccolor/color_spec_2021.js`: every role in
//! `MATERIAL_COLOR_ROLES` (`src/materialThemeConstants.js`), in that
//! order, plus `surfaceDim`/`surfaceBright`, which the other roles
//! name as their background through `highestSurface`. Fixed colors,
//! palette key colors, and the 2025 spec's role table are not used by
//! `materialTheme.js` and are not ported here.
//!
//! Parity: no JavaScript unit test of the library exists in this repo;
//! `tests/unit/dynamic-colors.test.mjs` asserts relations between
//! resolved colors. The tests below follow the source table and check
//! the role order against `MATERIAL_COLOR_ROLES`.
//!
//! Caller boundary: this is the definition table only. Resolving a
//! role's tone against its background and pair is
//! `material_dynamic_color`; turning tone plus palette into a color
//! is `material_hct`. Three fidelity/content initial tones need
//! helpers that are not ported yet (desired-chroma search, dislike
//! fix, and the foreground-tone of a container), so `initial_tone`
//! returns `None` for exactly those and the caller supplies them.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Palette {
    Primary,
    Secondary,
    Tertiary,
    Neutral,
    NeutralVariant,
    Error,
}

/// An initial tone: fixed, or a contrast curve evaluated at the
/// scheme's contrast level (anchors -1, 0, 0.5, 1).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ToneValue {
    Fixed(f64),
    Curve([f64; 4]),
}

impl ToneValue {
    pub fn at(&self, contrast_level: f64) -> f64 {
        match self {
            ToneValue::Fixed(tone) => *tone,
            ToneValue::Curve([low, normal, medium, high]) => {
                let lerp =
                    |start: f64, stop: f64, amount: f64| (1.0 - amount) * start + amount * stop;
                if contrast_level <= -1.0 {
                    *low
                } else if contrast_level < 0.0 {
                    lerp(*low, *normal, contrast_level + 1.0)
                } else if contrast_level < 0.5 {
                    lerp(*normal, *medium, contrast_level / 0.5)
                } else if contrast_level < 1.0 {
                    lerp(*medium, *high, (contrast_level - 0.5) / 0.5)
                } else {
                    *high
                }
            }
        }
    }
}

/// Which variant family the scheme is, as far as role tones care:
/// the source's `isMonochrome` and `isFidelity` (fidelity or content).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VariantKind {
    Monochrome,
    FidelityOrContent,
    Other,
}

/// A fidelity/content initial tone that is not a plain number.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FidelityTone {
    /// The source color's own tone (primary container).
    SourceTone,
    /// `foregroundTone(container tone, 4.5)`; caller computes it.
    ForegroundOfContainer,
    /// `findDesiredChromaByTone` on the secondary palette; caller.
    DesiredChroma,
    /// Dislike-fixed tertiary container tone; caller.
    DislikeFixed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Background {
    None,
    /// `highestSurface`: surface-bright in dark, surface-dim in light.
    HighestSurface,
    Role(&'static str),
}

/// The tone-delta constraint as the source declares it; polarity is
/// the library string (`nearer` for every pair in this table).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DeltaPair {
    pub role_a: &'static str,
    pub role_b: &'static str,
    pub delta: f64,
    pub polarity: &'static str,
    pub stay_together: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ColorRole {
    /// The scheme getter name, as in `MATERIAL_COLOR_ROLES`.
    pub name: &'static str,
    /// The library color name (`DynamicColor.name`).
    pub library_name: &'static str,
    pub palette: Palette,
    pub tone_light: ToneValue,
    pub tone_dark: ToneValue,
    /// Monochrome `(light, dark)` override, when the source has one.
    pub monochrome_tones: Option<(f64, f64)>,
    pub fidelity_tone: Option<FidelityTone>,
    pub is_background: bool,
    pub background: Background,
    /// Contrast curve anchors, present exactly when a background is.
    pub contrast_curve: Option<[f64; 4]>,
    pub tone_delta_pair: Option<DeltaPair>,
}

impl ColorRole {
    /// The role's initial tone before background/pair adjustment, or
    /// `None` for the fidelity tones the caller must supply.
    pub fn initial_tone(
        &self,
        is_dark: bool,
        variant: VariantKind,
        source_tone: f64,
        contrast_level: f64,
    ) -> Option<f64> {
        if variant == VariantKind::FidelityOrContent {
            match self.fidelity_tone {
                Some(FidelityTone::SourceTone) => return Some(source_tone),
                Some(_) => return None,
                None => {}
            }
        }
        if variant == VariantKind::Monochrome {
            if let Some((light, dark)) = self.monochrome_tones {
                return Some(if is_dark { dark } else { light });
            }
        }
        Some(
            if is_dark {
                self.tone_dark
            } else {
                self.tone_light
            }
            .at(contrast_level),
        )
    }
}

/// `highestSurface(scheme)`: the background most roles resolve
/// against.
pub fn highest_surface_name(is_dark: bool) -> &'static str {
    if is_dark {
        "surfaceBright"
    } else {
        "surfaceDim"
    }
}

const fn fixed(tone: f64) -> ToneValue {
    ToneValue::Fixed(tone)
}

const fn curve(low: f64, normal: f64, medium: f64, high: f64) -> ToneValue {
    ToneValue::Curve([low, normal, medium, high])
}

const fn nearer_pair(role_a: &'static str, role_b: &'static str) -> Option<DeltaPair> {
    Some(DeltaPair {
        role_a,
        role_b,
        delta: 10.0,
        polarity: "nearer",
        stay_together: false,
    })
}

#[allow(clippy::too_many_arguments)]
const fn role(
    name: &'static str,
    library_name: &'static str,
    palette: Palette,
    tone_light: ToneValue,
    tone_dark: ToneValue,
    monochrome_tones: Option<(f64, f64)>,
    fidelity_tone: Option<FidelityTone>,
    is_background: bool,
    background: Background,
    contrast_curve: Option<[f64; 4]>,
    tone_delta_pair: Option<DeltaPair>,
) -> ColorRole {
    ColorRole {
        name,
        library_name,
        palette,
        tone_light,
        tone_dark,
        monochrome_tones,
        fidelity_tone,
        is_background,
        background,
        contrast_curve,
        tone_delta_pair,
    }
}

use Background::{HighestSurface, None as NoBackground, Role};
use Palette::{Error, Neutral, NeutralVariant, Primary, Secondary, Tertiary};

/// The first 26 entries are `MATERIAL_COLOR_ROLES` in order; the last
/// two are the `highestSurface` dependencies.
pub const COLOR_ROLES_2021: [ColorRole; 28] = [
    role(
        "primary",
        "primary",
        Primary,
        fixed(40.0),
        fixed(80.0),
        Some((0.0, 100.0)),
        None,
        true,
        HighestSurface,
        Some([3.0, 4.5, 7.0, 7.0]),
        nearer_pair("primary_container", "primary"),
    ),
    role(
        "onPrimary",
        "on_primary",
        Primary,
        fixed(100.0),
        fixed(20.0),
        Some((90.0, 10.0)),
        None,
        false,
        Role("primary"),
        Some([4.5, 7.0, 11.0, 21.0]),
        None,
    ),
    role(
        "primaryContainer",
        "primary_container",
        Primary,
        fixed(90.0),
        fixed(30.0),
        Some((25.0, 85.0)),
        Some(FidelityTone::SourceTone),
        true,
        HighestSurface,
        Some([1.0, 1.0, 3.0, 4.5]),
        nearer_pair("primary_container", "primary"),
    ),
    role(
        "onPrimaryContainer",
        "on_primary_container",
        Primary,
        fixed(30.0),
        fixed(90.0),
        Some((100.0, 0.0)),
        Some(FidelityTone::ForegroundOfContainer),
        false,
        Role("primaryContainer"),
        Some([3.0, 4.5, 7.0, 11.0]),
        None,
    ),
    role(
        "secondary",
        "secondary",
        Secondary,
        fixed(40.0),
        fixed(80.0),
        None,
        None,
        true,
        HighestSurface,
        Some([3.0, 4.5, 7.0, 7.0]),
        nearer_pair("secondary_container", "secondary"),
    ),
    role(
        "onSecondary",
        "on_secondary",
        Secondary,
        fixed(100.0),
        fixed(20.0),
        Some((100.0, 10.0)),
        None,
        false,
        Role("secondary"),
        Some([4.5, 7.0, 11.0, 21.0]),
        None,
    ),
    role(
        "secondaryContainer",
        "secondary_container",
        Secondary,
        fixed(90.0),
        fixed(30.0),
        Some((85.0, 30.0)),
        Some(FidelityTone::DesiredChroma),
        true,
        HighestSurface,
        Some([1.0, 1.0, 3.0, 4.5]),
        nearer_pair("secondary_container", "secondary"),
    ),
    role(
        "onSecondaryContainer",
        "on_secondary_container",
        Secondary,
        fixed(30.0),
        fixed(90.0),
        Some((10.0, 90.0)),
        Some(FidelityTone::ForegroundOfContainer),
        false,
        Role("secondaryContainer"),
        Some([3.0, 4.5, 7.0, 11.0]),
        None,
    ),
    role(
        "tertiary",
        "tertiary",
        Tertiary,
        fixed(40.0),
        fixed(80.0),
        Some((25.0, 90.0)),
        None,
        true,
        HighestSurface,
        Some([3.0, 4.5, 7.0, 7.0]),
        nearer_pair("tertiary_container", "tertiary"),
    ),
    role(
        "onTertiary",
        "on_tertiary",
        Tertiary,
        fixed(100.0),
        fixed(20.0),
        Some((90.0, 10.0)),
        None,
        false,
        Role("tertiary"),
        Some([4.5, 7.0, 11.0, 21.0]),
        None,
    ),
    role(
        "tertiaryContainer",
        "tertiary_container",
        Tertiary,
        fixed(90.0),
        fixed(30.0),
        Some((49.0, 60.0)),
        Some(FidelityTone::DislikeFixed),
        true,
        HighestSurface,
        Some([1.0, 1.0, 3.0, 4.5]),
        nearer_pair("tertiary_container", "tertiary"),
    ),
    role(
        "onTertiaryContainer",
        "on_tertiary_container",
        Tertiary,
        fixed(30.0),
        fixed(90.0),
        Some((100.0, 0.0)),
        Some(FidelityTone::ForegroundOfContainer),
        false,
        Role("tertiaryContainer"),
        Some([3.0, 4.5, 7.0, 11.0]),
        None,
    ),
    role(
        "surface",
        "surface",
        Neutral,
        fixed(98.0),
        fixed(6.0),
        None,
        None,
        true,
        NoBackground,
        None,
        None,
    ),
    role(
        "surfaceContainerLowest",
        "surface_container_lowest",
        Neutral,
        fixed(100.0),
        curve(4.0, 4.0, 2.0, 0.0),
        None,
        None,
        true,
        NoBackground,
        None,
        None,
    ),
    role(
        "surfaceContainerLow",
        "surface_container_low",
        Neutral,
        curve(96.0, 96.0, 96.0, 95.0),
        curve(10.0, 10.0, 11.0, 12.0),
        None,
        None,
        true,
        NoBackground,
        None,
        None,
    ),
    role(
        "surfaceContainer",
        "surface_container",
        Neutral,
        curve(94.0, 94.0, 92.0, 90.0),
        curve(12.0, 12.0, 16.0, 20.0),
        None,
        None,
        true,
        NoBackground,
        None,
        None,
    ),
    role(
        "surfaceContainerHigh",
        "surface_container_high",
        Neutral,
        curve(92.0, 92.0, 88.0, 85.0),
        curve(17.0, 17.0, 21.0, 25.0),
        None,
        None,
        true,
        NoBackground,
        None,
        None,
    ),
    role(
        "surfaceContainerHighest",
        "surface_container_highest",
        Neutral,
        curve(90.0, 90.0, 84.0, 80.0),
        curve(22.0, 22.0, 26.0, 30.0),
        None,
        None,
        true,
        NoBackground,
        None,
        None,
    ),
    role(
        "onSurface",
        "on_surface",
        Neutral,
        fixed(10.0),
        fixed(90.0),
        None,
        None,
        false,
        HighestSurface,
        Some([4.5, 7.0, 11.0, 21.0]),
        None,
    ),
    role(
        "onSurfaceVariant",
        "on_surface_variant",
        NeutralVariant,
        fixed(30.0),
        fixed(80.0),
        None,
        None,
        false,
        HighestSurface,
        Some([3.0, 4.5, 7.0, 11.0]),
        None,
    ),
    role(
        "outline",
        "outline",
        NeutralVariant,
        fixed(50.0),
        fixed(60.0),
        None,
        None,
        false,
        HighestSurface,
        Some([1.5, 3.0, 4.5, 7.0]),
        None,
    ),
    role(
        "outlineVariant",
        "outline_variant",
        NeutralVariant,
        fixed(80.0),
        fixed(30.0),
        None,
        None,
        false,
        HighestSurface,
        Some([1.0, 1.0, 3.0, 4.5]),
        None,
    ),
    role(
        "error",
        "error",
        Error,
        fixed(40.0),
        fixed(80.0),
        None,
        None,
        true,
        HighestSurface,
        Some([3.0, 4.5, 7.0, 7.0]),
        nearer_pair("error_container", "error"),
    ),
    role(
        "onError",
        "on_error",
        Error,
        fixed(100.0),
        fixed(20.0),
        None,
        None,
        false,
        Role("error"),
        Some([4.5, 7.0, 11.0, 21.0]),
        None,
    ),
    role(
        "errorContainer",
        "error_container",
        Error,
        fixed(90.0),
        fixed(30.0),
        None,
        None,
        true,
        HighestSurface,
        Some([1.0, 1.0, 3.0, 4.5]),
        nearer_pair("error_container", "error"),
    ),
    role(
        "onErrorContainer",
        "on_error_container",
        Error,
        fixed(30.0),
        fixed(90.0),
        Some((10.0, 90.0)),
        None,
        false,
        Role("errorContainer"),
        Some([3.0, 4.5, 7.0, 11.0]),
        None,
    ),
    role(
        "surfaceDim",
        "surface_dim",
        Neutral,
        curve(87.0, 87.0, 80.0, 75.0),
        fixed(6.0),
        None,
        None,
        true,
        NoBackground,
        None,
        None,
    ),
    role(
        "surfaceBright",
        "surface_bright",
        Neutral,
        fixed(98.0),
        curve(24.0, 24.0, 29.0, 34.0),
        None,
        None,
        true,
        NoBackground,
        None,
        None,
    ),
];

pub fn role_by_name(name: &str) -> Option<&'static ColorRole> {
    COLOR_ROLES_2021.iter().find(|role| role.name == name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_26_roles_are_material_color_roles_in_order() {
        // MATERIAL_COLOR_ROLES from src/materialThemeConstants.js.
        let expected = [
            "primary",
            "onPrimary",
            "primaryContainer",
            "onPrimaryContainer",
            "secondary",
            "onSecondary",
            "secondaryContainer",
            "onSecondaryContainer",
            "tertiary",
            "onTertiary",
            "tertiaryContainer",
            "onTertiaryContainer",
            "surface",
            "surfaceContainerLowest",
            "surfaceContainerLow",
            "surfaceContainer",
            "surfaceContainerHigh",
            "surfaceContainerHighest",
            "onSurface",
            "onSurfaceVariant",
            "outline",
            "outlineVariant",
            "error",
            "onError",
            "errorContainer",
            "onErrorContainer",
        ];
        let names: Vec<&str> = COLOR_ROLES_2021[..26].iter().map(|r| r.name).collect();
        assert_eq!(names, expected);
        assert_eq!(COLOR_ROLES_2021[26].name, "surfaceDim");
        assert_eq!(COLOR_ROLES_2021[27].name, "surfaceBright");
    }

    #[test]
    fn tonal_spot_initial_tones_light_and_dark() {
        // Contrast level 0, as materialTheme.js builds schemes.
        let tone = |name: &str, is_dark: bool| {
            role_by_name(name)
                .unwrap()
                .initial_tone(is_dark, VariantKind::Other, 0.0, 0.0)
                .unwrap()
        };
        assert_eq!(tone("primary", false), 40.0);
        assert_eq!(tone("primary", true), 80.0);
        assert_eq!(tone("onPrimary", false), 100.0);
        assert_eq!(tone("primaryContainer", false), 90.0);
        assert_eq!(tone("primaryContainer", true), 30.0);
        assert_eq!(tone("surface", false), 98.0);
        assert_eq!(tone("surface", true), 6.0);
        assert_eq!(tone("surfaceContainerLow", false), 96.0);
        assert_eq!(tone("surfaceContainerLow", true), 10.0);
        assert_eq!(tone("surfaceContainerHighest", true), 22.0);
        assert_eq!(tone("onSurface", false), 10.0);
        assert_eq!(tone("outline", true), 60.0);
        assert_eq!(tone("errorContainer", false), 90.0);
        assert_eq!(tone("surfaceDim", false), 87.0);
        assert_eq!(tone("surfaceBright", true), 24.0);
    }

    #[test]
    fn surface_tone_curves_move_with_contrast_level() {
        let dim = role_by_name("surfaceDim").unwrap();
        assert_eq!(
            dim.initial_tone(false, VariantKind::Other, 0.0, 1.0),
            Some(75.0)
        );
        assert_eq!(
            dim.initial_tone(false, VariantKind::Other, 0.0, 0.5),
            Some(80.0)
        );
        // Dark surface-dim is fixed at 6 at every level.
        assert_eq!(
            dim.initial_tone(true, VariantKind::Other, 0.0, 1.0),
            Some(6.0)
        );
    }

    #[test]
    fn monochrome_overrides_apply_only_where_declared() {
        let tone = |name: &str, is_dark: bool| {
            role_by_name(name)
                .unwrap()
                .initial_tone(is_dark, VariantKind::Monochrome, 0.0, 0.0)
                .unwrap()
        };
        assert_eq!(tone("primary", false), 0.0);
        assert_eq!(tone("primary", true), 100.0);
        assert_eq!(tone("tertiaryContainer", false), 49.0);
        assert_eq!(tone("tertiaryContainer", true), 60.0);
        // Secondary has no monochrome override in the source.
        assert_eq!(tone("secondary", false), 40.0);
        assert_eq!(tone("onError", false), 100.0);
    }

    #[test]
    fn fidelity_tones_source_or_caller_supplied() {
        let fidelity = VariantKind::FidelityOrContent;
        assert_eq!(
            role_by_name("primaryContainer")
                .unwrap()
                .initial_tone(false, fidelity, 42.0, 0.0),
            Some(42.0)
        );
        for name in [
            "onPrimaryContainer",
            "secondaryContainer",
            "onSecondaryContainer",
            "tertiaryContainer",
            "onTertiaryContainer",
        ] {
            assert_eq!(
                role_by_name(name)
                    .unwrap()
                    .initial_tone(false, fidelity, 42.0, 0.0),
                None,
                "{name}"
            );
        }
        // Roles without a fidelity tone keep their plain tone.
        assert_eq!(
            role_by_name("primary")
                .unwrap()
                .initial_tone(false, fidelity, 42.0, 0.0),
            Some(40.0)
        );
    }

    #[test]
    fn backgrounds_curves_and_pairs_are_consistent() {
        for role in COLOR_ROLES_2021 {
            // The DynamicColor constructor requires curve iff background.
            assert_eq!(
                role.background != Background::None,
                role.contrast_curve.is_some(),
                "{}",
                role.name
            );
            if let Background::Role(background) = role.background {
                assert!(role_by_name(background).is_some(), "{}", role.name);
            }
            if let Some(pair) = role.tone_delta_pair {
                assert_eq!(pair.delta, 10.0);
                assert_eq!(pair.polarity, "nearer");
                assert!(!pair.stay_together);
                // One side of the pair is this role (by library name).
                assert!(
                    pair.role_a == role.library_name || pair.role_b == role.library_name,
                    "{}",
                    role.name
                );
            }
        }
        assert_eq!(highest_surface_name(false), "surfaceDim");
        assert_eq!(highest_surface_name(true), "surfaceBright");
        assert!(role_by_name("nope").is_none());
    }
}

//! The surface role definitions of the 2025 dynamic-color spec
//! behind `src/materialTheme.js`, ported from
//! `@material/material-color-utilities` 0.4.0
//! `dynamiccolor/color_spec_2025.js`: `surface` through
//! `inverseOnSurface`, plus the file's helpers (`getCurve`,
//! `findBestToneForChroma`, `tMaxC`, `tMinC`). The 2021 table is in
//! `material_color_roles` and `material_fixed_colors`; the 2025
//! accent roles (primary/secondary/tertiary/error and their fixed
//! partners) are not ported here yet. `materialTheme.js` itself
//! resolves the 2021 spec, so nothing in the app reads this yet.
//!
//! Parity: no JavaScript unit test of the library exists in this
//! repo, so the tests assert initial tones and chroma multipliers
//! the installed 0.4.0 library produced under Node for seed
//! `#6750a4` across variants, dark mode, and the watch platform.
//! Resolved tones of the `on*` roles depend on background contrast
//! adjustment (`material_dynamic_color`), so only their initial
//! tone rule and contrast curve are asserted here.
//!
//! Caller boundary: the caller supplies the scheme context (variant,
//! dark, platform, neutral palette hue) and resolves each role
//! against its background. An initial tone of `FromBackground` is
//! the source's default: the background role's resolved tone, or 50
//! with no background. `TMaxC` needs the palette's solved chroma at
//! candidate tones, which is `material_hct`'s job; `t_max_c` takes
//! that as a closure. Turning tone, palette, and chroma multiplier
//! into a color is likewise the caller's. In the source these roles
//! extend the 2021 definitions and apply only when the scheme's
//! spec version is 2025; choosing the spec is the caller's.

/// The library's variant numbers, in source order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Variant {
    Monochrome = 0,
    Neutral = 1,
    TonalSpot = 2,
    Vibrant = 3,
    Expressive = 4,
    Fidelity = 5,
    Content = 6,
    Rainbow = 7,
    FruitSalad = 8,
}

/// What a role definition reads from the scheme. `is_phone` is the
/// source's `platform === 'phone'`; every other platform (watch)
/// takes the same branches. `neutral_hue` is the neutral palette's
/// hue, for the yellow checks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SchemeContext {
    pub variant: Variant,
    pub is_dark: bool,
    pub is_phone: bool,
    pub neutral_hue: f64,
}

/// `Hct.isYellow`.
pub fn is_yellow(hue: f64) -> bool {
    (105.0..125.0).contains(&hue)
}

/// `getCurve`: the contrast curve for a given default contrast, as
/// anchors at contrast levels -1, 0, 0.5, 1.
pub fn get_curve(default_contrast: f64) -> [f64; 4] {
    match default_contrast {
        1.5 => [1.5, 1.5, 3.0, 5.5],
        3.0 => [3.0, 3.0, 4.5, 7.0],
        4.5 => [4.5, 4.5, 7.0, 11.0],
        6.0 => [6.0, 6.0, 7.0, 11.0],
        7.0 => [7.0, 7.0, 11.0, 21.0],
        9.0 => [9.0, 9.0, 11.0, 21.0],
        11.0 => [11.0, 11.0, 21.0, 21.0],
        21.0 => [21.0, 21.0, 21.0, 21.0],
        // Shouldn't happen, as the source says.
        other => [other, other, 7.0, 21.0],
    }
}

/// `findBestToneForChroma`: search from `tone` toward lower
/// (`by_decreasing_tone`) or higher tones for the first tone whose
/// solved chroma reaches the target, keeping the best candidate
/// seen. `solved_chroma_at` is the caller's `Hct.from(hue, chroma,
/// tone).chroma` for the palette hue and target chroma.
pub fn find_best_tone_for_chroma(
    chroma: f64,
    tone: f64,
    by_decreasing_tone: bool,
    solved_chroma_at: impl Fn(f64) -> f64,
) -> f64 {
    let mut answer = tone;
    let mut tone = tone;
    let mut best_chroma = solved_chroma_at(answer);
    while best_chroma < chroma {
        if !(0.0..=100.0).contains(&tone) {
            break;
        }
        tone += if by_decreasing_tone { -1.0 } else { 1.0 };
        let new_chroma = solved_chroma_at(tone);
        if best_chroma < new_chroma {
            best_chroma = new_chroma;
            answer = tone;
        }
    }
    answer
}

/// `tMaxC`: the maximum tone for a given chroma in the palette,
/// clamped to the bounds. The target chroma is the palette chroma
/// times `chroma_multiplier`.
pub fn t_max_c(
    palette_chroma: f64,
    lower_bound: f64,
    upper_bound: f64,
    chroma_multiplier: f64,
    solved_chroma_at: impl Fn(f64) -> f64,
) -> f64 {
    let answer = find_best_tone_for_chroma(
        palette_chroma * chroma_multiplier,
        100.0,
        true,
        solved_chroma_at,
    );
    answer.clamp(lower_bound, upper_bound)
}

/// `tMinC`: the minimum tone for a given chroma in the palette,
/// clamped to the bounds.
pub fn t_min_c(
    palette_chroma: f64,
    lower_bound: f64,
    upper_bound: f64,
    solved_chroma_at: impl Fn(f64) -> f64,
) -> f64 {
    let answer = find_best_tone_for_chroma(palette_chroma, 0.0, false, solved_chroma_at);
    answer.clamp(lower_bound, upper_bound)
}

/// A background a surface role resolves against.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Background {
    /// `highestSurface`: surface-bright in dark, surface-dim in
    /// light.
    HighestSurface,
    SurfaceContainerHigh,
    InverseSurface,
}

/// A role's initial tone before background adjustment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum InitialTone {
    Fixed(f64),
    /// The source default when no tone is declared: the background
    /// role's resolved tone.
    FromBackground,
    /// `tMaxC(neutralPalette, 0, 100, 1.1)`, the vibrant
    /// `onSurface` tone; the caller evaluates it with `t_max_c`.
    NeutralTMaxC,
}

/// One 2025 surface role, resolved against a scheme context. Every
/// role here uses the neutral palette.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SurfaceRole2025 {
    /// The scheme getter name, as in `MaterialDynamicColors`.
    pub name: &'static str,
    /// The library color name (`DynamicColor.name`).
    pub library_name: &'static str,
    pub is_background: bool,
    pub background: Option<Background>,
    /// Contrast curve anchors, present exactly when a background
    /// is.
    pub contrast_curve: Option<[f64; 4]>,
    pub chroma_multiplier: f64,
    pub initial_tone: InitialTone,
}

/// The fourteen surface roles in source order.
pub const SURFACE_ROLE_NAMES_2025: [&str; 14] = [
    "surface",
    "surfaceDim",
    "surfaceBright",
    "surfaceContainerLowest",
    "surfaceContainerLow",
    "surfaceContainer",
    "surfaceContainerHigh",
    "surfaceContainerHighest",
    "onSurface",
    "onSurfaceVariant",
    "outline",
    "outlineVariant",
    "inverseSurface",
    "inverseOnSurface",
];

fn role(
    name: &'static str,
    library_name: &'static str,
    is_background: bool,
    background: Option<Background>,
    contrast_curve: Option<[f64; 4]>,
    chroma_multiplier: f64,
    initial_tone: InitialTone,
) -> SurfaceRole2025 {
    SurfaceRole2025 {
        name,
        library_name,
        is_background,
        background,
        contrast_curve,
        chroma_multiplier,
        initial_tone,
    }
}

/// The dim/bright chroma multiplier pattern, gated on one side of
/// dark mode by the caller: neutral 2.5, tonal spot 1.7, expressive
/// 2.7 for yellow hues else 1.75, vibrant 1.36, anything else 1.
fn dim_bright_multiplier(ctx: &SchemeContext) -> f64 {
    match ctx.variant {
        Variant::Neutral => 2.5,
        Variant::TonalSpot => 1.7,
        Variant::Expressive => {
            if is_yellow(ctx.neutral_hue) {
                2.7
            } else {
                1.75
            }
        }
        Variant::Vibrant => 1.36,
        _ => 1.0,
    }
}

/// The phone-gated container multiplier pattern: neutral, tonal
/// spot, expressive (yellow, other), and vibrant values differ per
/// container level; off phone, or any other variant, it is 1.
fn container_multiplier(
    ctx: &SchemeContext,
    neutral: f64,
    tonal_spot: f64,
    expressive_yellow: f64,
    expressive: f64,
    vibrant: f64,
) -> f64 {
    if !ctx.is_phone {
        return 1.0;
    }
    match ctx.variant {
        Variant::Neutral => neutral,
        Variant::TonalSpot => tonal_spot,
        Variant::Expressive => {
            if is_yellow(ctx.neutral_hue) {
                expressive_yellow
            } else {
                expressive
            }
        }
        Variant::Vibrant => vibrant,
        _ => 1.0,
    }
}

/// The phone-gated multiplier shared by `onSurface`,
/// `onSurfaceVariant`, `outline`, and `outlineVariant`.
fn on_surface_multiplier(ctx: &SchemeContext) -> f64 {
    if !ctx.is_phone {
        return 1.0;
    }
    match ctx.variant {
        Variant::Neutral => 2.2,
        Variant::TonalSpot => 1.7,
        Variant::Expressive => {
            if is_yellow(ctx.neutral_hue) {
                if ctx.is_dark {
                    3.0
                } else {
                    2.3
                }
            } else {
                1.6
            }
        }
        _ => 1.0,
    }
}

/// The background the `on*` surface roles resolve against: highest
/// surface on phone, surface container high elsewhere.
fn on_surface_background(ctx: &SchemeContext) -> Option<Background> {
    Some(if ctx.is_phone {
        Background::HighestSurface
    } else {
        Background::SurfaceContainerHigh
    })
}

/// A light-mode surface tone that steps down for yellow hues and
/// vibrant schemes: yellow, vibrant, then the default.
fn light_surface_tone(ctx: &SchemeContext, yellow: f64, vibrant: f64, default: f64) -> f64 {
    if is_yellow(ctx.neutral_hue) {
        yellow
    } else if ctx.variant == Variant::Vibrant {
        vibrant
    } else {
        default
    }
}

/// Resolve one 2025 surface role by its scheme getter name, or
/// `None` for a role this module does not cover.
pub fn surface_role_2025(name: &str, ctx: &SchemeContext) -> Option<SurfaceRole2025> {
    use InitialTone::{Fixed, FromBackground, NeutralTMaxC};
    let dark = ctx.is_dark;
    Some(match name {
        "surface" => role(
            "surface",
            "surface",
            true,
            None,
            None,
            1.0,
            Fixed(if !ctx.is_phone {
                0.0
            } else if dark {
                4.0
            } else {
                light_surface_tone(ctx, 99.0, 97.0, 98.0)
            }),
        ),
        "surfaceDim" => role(
            "surfaceDim",
            "surface_dim",
            true,
            None,
            None,
            if dark {
                1.0
            } else {
                dim_bright_multiplier(ctx)
            },
            Fixed(if dark {
                4.0
            } else {
                light_surface_tone(ctx, 90.0, 85.0, 87.0)
            }),
        ),
        "surfaceBright" => role(
            "surfaceBright",
            "surface_bright",
            true,
            None,
            None,
            if dark {
                dim_bright_multiplier(ctx)
            } else {
                1.0
            },
            Fixed(if dark {
                18.0
            } else {
                light_surface_tone(ctx, 99.0, 97.0, 98.0)
            }),
        ),
        "surfaceContainerLowest" => role(
            "surfaceContainerLowest",
            "surface_container_lowest",
            true,
            None,
            None,
            1.0,
            Fixed(if dark { 0.0 } else { 100.0 }),
        ),
        "surfaceContainerLow" => role(
            "surfaceContainerLow",
            "surface_container_low",
            true,
            None,
            None,
            container_multiplier(ctx, 1.3, 1.25, 1.3, 1.15, 1.08),
            Fixed(if !ctx.is_phone {
                15.0
            } else if dark {
                6.0
            } else {
                light_surface_tone(ctx, 98.0, 95.0, 96.0)
            }),
        ),
        "surfaceContainer" => role(
            "surfaceContainer",
            "surface_container",
            true,
            None,
            None,
            container_multiplier(ctx, 1.6, 1.4, 1.6, 1.3, 1.15),
            Fixed(if !ctx.is_phone {
                20.0
            } else if dark {
                9.0
            } else {
                light_surface_tone(ctx, 96.0, 92.0, 94.0)
            }),
        ),
        "surfaceContainerHigh" => role(
            "surfaceContainerHigh",
            "surface_container_high",
            true,
            None,
            None,
            container_multiplier(ctx, 1.9, 1.5, 1.95, 1.45, 1.22),
            Fixed(if !ctx.is_phone {
                25.0
            } else if dark {
                12.0
            } else {
                light_surface_tone(ctx, 94.0, 90.0, 92.0)
            }),
        ),
        "surfaceContainerHighest" => role(
            "surfaceContainerHighest",
            "surface_container_highest",
            true,
            None,
            None,
            // Not phone-gated in the source, unlike the other
            // containers.
            match ctx.variant {
                Variant::Neutral => 2.2,
                Variant::TonalSpot => 1.7,
                Variant::Expressive => {
                    if is_yellow(ctx.neutral_hue) {
                        2.3
                    } else {
                        1.6
                    }
                }
                Variant::Vibrant => 1.29,
                _ => 1.0,
            },
            Fixed(if dark {
                15.0
            } else {
                light_surface_tone(ctx, 92.0, 88.0, 90.0)
            }),
        ),
        "onSurface" => role(
            "onSurface",
            "on_surface",
            false,
            on_surface_background(ctx),
            Some(get_curve(if dark && ctx.is_phone { 11.0 } else { 9.0 })),
            on_surface_multiplier(ctx),
            if ctx.variant == Variant::Vibrant {
                NeutralTMaxC
            } else {
                FromBackground
            },
        ),
        "onSurfaceVariant" => role(
            "onSurfaceVariant",
            "on_surface_variant",
            false,
            on_surface_background(ctx),
            Some(get_curve(if ctx.is_phone {
                if dark {
                    6.0
                } else {
                    4.5
                }
            } else {
                7.0
            })),
            on_surface_multiplier(ctx),
            FromBackground,
        ),
        "outline" => role(
            "outline",
            "outline",
            false,
            on_surface_background(ctx),
            Some(get_curve(if ctx.is_phone { 3.0 } else { 4.5 })),
            on_surface_multiplier(ctx),
            FromBackground,
        ),
        "outlineVariant" => role(
            "outlineVariant",
            "outline_variant",
            false,
            on_surface_background(ctx),
            Some(get_curve(if ctx.is_phone { 1.5 } else { 3.0 })),
            on_surface_multiplier(ctx),
            FromBackground,
        ),
        "inverseSurface" => role(
            "inverseSurface",
            "inverse_surface",
            true,
            None,
            None,
            1.0,
            Fixed(if dark { 98.0 } else { 4.0 }),
        ),
        "inverseOnSurface" => role(
            "inverseOnSurface",
            "inverse_on_surface",
            false,
            Some(Background::InverseSurface),
            Some(get_curve(7.0)),
            1.0,
            FromBackground,
        ),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx(variant: Variant, is_dark: bool, is_phone: bool) -> SchemeContext {
        // Neutral hue Node printed for seed #6750a4 schemes; vibrant
        // and expressive shift it by 10, which changes nothing here.
        SchemeContext {
            variant,
            is_dark,
            is_phone,
            neutral_hue: 298.980997210704,
        }
    }

    fn fixed_tone(name: &str, ctx: &SchemeContext) -> f64 {
        match surface_role_2025(name, ctx).unwrap().initial_tone {
            InitialTone::Fixed(tone) => tone,
            other => panic!("{name} tone {other:?}"),
        }
    }

    fn multiplier(name: &str, ctx: &SchemeContext) -> f64 {
        surface_role_2025(name, ctx).unwrap().chroma_multiplier
    }

    #[test]
    fn tonal_spot_phone_matches_the_library() {
        // Node, spec 2025 tonal-spot phone from seed #6750a4, light
        // then dark: (role, tone, chroma multiplier) for the roles
        // with a fixed initial tone.
        let light = ctx(Variant::TonalSpot, false, true);
        let dark = ctx(Variant::TonalSpot, true, true);
        let cases = [
            ("surface", 98.0, 1.0, 4.0, 1.0),
            ("surfaceDim", 87.0, 1.7, 4.0, 1.0),
            ("surfaceBright", 98.0, 1.0, 18.0, 1.7),
            ("surfaceContainerLowest", 100.0, 1.0, 0.0, 1.0),
            ("surfaceContainerLow", 96.0, 1.25, 6.0, 1.25),
            ("surfaceContainer", 94.0, 1.4, 9.0, 1.4),
            ("surfaceContainerHigh", 92.0, 1.5, 12.0, 1.5),
            ("surfaceContainerHighest", 90.0, 1.7, 15.0, 1.7),
            ("inverseSurface", 4.0, 1.0, 98.0, 1.0),
        ];
        for (name, light_tone, light_mult, dark_tone, dark_mult) in cases {
            assert_eq!(fixed_tone(name, &light), light_tone, "{name} light tone");
            assert_eq!(multiplier(name, &light), light_mult, "{name} light mult");
            assert_eq!(fixed_tone(name, &dark), dark_tone, "{name} dark tone");
            assert_eq!(multiplier(name, &dark), dark_mult, "{name} dark mult");
        }
        // The on* roles start from their background and carry the
        // 1.7 tonal-spot multiplier on phone.
        for name in ["onSurface", "onSurfaceVariant", "outline", "outlineVariant"] {
            let resolved = surface_role_2025(name, &light).unwrap();
            assert_eq!(resolved.initial_tone, InitialTone::FromBackground, "{name}");
            assert_eq!(resolved.background, Some(Background::HighestSurface));
            assert_eq!(resolved.chroma_multiplier, 1.7, "{name}");
        }
        assert_eq!(
            surface_role_2025("onSurface", &dark)
                .unwrap()
                .contrast_curve,
            Some([11.0, 11.0, 21.0, 21.0])
        );
        assert_eq!(
            surface_role_2025("onSurface", &light)
                .unwrap()
                .contrast_curve,
            Some([9.0, 9.0, 11.0, 21.0])
        );
    }

    #[test]
    fn variant_and_platform_branches_match_the_library() {
        // Vibrant light phone: surface tones step down, multipliers
        // are the vibrant column, onSurface starts at tMaxC.
        let vibrant = ctx(Variant::Vibrant, false, true);
        assert_eq!(fixed_tone("surface", &vibrant), 97.0);
        assert_eq!(fixed_tone("surfaceDim", &vibrant), 85.0);
        assert_eq!(multiplier("surfaceDim", &vibrant), 1.36);
        assert_eq!(fixed_tone("surfaceContainerHighest", &vibrant), 88.0);
        assert_eq!(multiplier("surfaceContainerHighest", &vibrant), 1.29);
        assert_eq!(
            surface_role_2025("onSurface", &vibrant)
                .unwrap()
                .initial_tone,
            InitialTone::NeutralTMaxC
        );
        assert_eq!(multiplier("onSurface", &vibrant), 1.0);
        // Neutral light phone multipliers.
        let neutral = ctx(Variant::Neutral, false, true);
        assert_eq!(multiplier("surfaceDim", &neutral), 2.5);
        assert_eq!(multiplier("surfaceContainerLow", &neutral), 1.3);
        assert_eq!(multiplier("surfaceContainerHighest", &neutral), 2.2);
        assert_eq!(multiplier("onSurface", &neutral), 2.2);
        // Expressive dark phone multipliers.
        let expressive = ctx(Variant::Expressive, true, true);
        assert_eq!(multiplier("surfaceBright", &expressive), 1.75);
        assert_eq!(multiplier("surfaceContainer", &expressive), 1.3);
        assert_eq!(multiplier("onSurface", &expressive), 1.6);
        // Watch tonal spot: surface is black, containers take the
        // fixed watch tones, multipliers fall back to 1 except the
        // ungated dim/highest, and on* roles resolve against
        // surface container high.
        let watch = ctx(Variant::TonalSpot, false, false);
        assert_eq!(fixed_tone("surface", &watch), 0.0);
        assert_eq!(fixed_tone("surfaceContainerLow", &watch), 15.0);
        assert_eq!(fixed_tone("surfaceContainer", &watch), 20.0);
        assert_eq!(fixed_tone("surfaceContainerHigh", &watch), 25.0);
        assert_eq!(multiplier("surfaceContainer", &watch), 1.0);
        assert_eq!(multiplier("surfaceDim", &watch), 1.7);
        assert_eq!(multiplier("surfaceContainerHighest", &watch), 1.7);
        let on_surface = surface_role_2025("onSurface", &watch).unwrap();
        assert_eq!(
            on_surface.background,
            Some(Background::SurfaceContainerHigh)
        );
        assert_eq!(on_surface.chroma_multiplier, 1.0);
    }

    #[test]
    fn yellow_hue_branches_follow_the_source() {
        // A yellow neutral hue (105..125) takes the yellow tones
        // and the expressive yellow multipliers.
        let mut yellow = ctx(Variant::Expressive, false, true);
        yellow.neutral_hue = 110.0;
        assert_eq!(fixed_tone("surface", &yellow), 99.0);
        assert_eq!(fixed_tone("surfaceDim", &yellow), 90.0);
        assert_eq!(multiplier("surfaceDim", &yellow), 2.7);
        assert_eq!(multiplier("onSurface", &yellow), 2.3);
        yellow.is_dark = true;
        assert_eq!(multiplier("onSurface", &yellow), 3.0);
        assert!(is_yellow(105.0));
        assert!(!is_yellow(125.0));
    }

    #[test]
    fn helpers_follow_the_source() {
        assert_eq!(get_curve(1.5), [1.5, 1.5, 3.0, 5.5]);
        assert_eq!(get_curve(21.0), [21.0, 21.0, 21.0, 21.0]);
        assert_eq!(get_curve(2.0), [2.0, 2.0, 7.0, 21.0]);
        // Solved chroma peaks at tone 50 in this stand-in palette:
        // searching down from 100 for chroma 40 stops at tone 70,
        // where the stand-in first reaches it; tMaxC clamps.
        let solved = |tone: f64| 50.0 - (tone - 50.0).abs() / 2.0;
        assert_eq!(find_best_tone_for_chroma(40.0, 100.0, true, solved), 70.0);
        assert_eq!(find_best_tone_for_chroma(40.0, 0.0, false, solved), 30.0);
        assert_eq!(t_max_c(40.0, 0.0, 60.0, 1.0, solved), 60.0);
        assert_eq!(t_min_c(40.0, 0.0, 100.0, solved), 30.0);
        // Unreachable chroma: the search runs to the bound and
        // returns the best tone seen.
        assert_eq!(find_best_tone_for_chroma(60.0, 100.0, true, solved), 50.0);
    }

    #[test]
    fn table_covers_the_surface_roles_only() {
        let context = ctx(Variant::TonalSpot, false, true);
        for name in SURFACE_ROLE_NAMES_2025 {
            assert!(surface_role_2025(name, &context).is_some(), "{name}");
        }
        // Accent roles are the unported remainder of the 2025 file.
        assert!(surface_role_2025("primary", &context).is_none());
    }
}

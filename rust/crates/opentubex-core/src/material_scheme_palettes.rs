//! `DynamicScheme` palette selection behind `src/materialTheme.js`,
//! ported from `@material/material-color-utilities` 0.4.0
//! `dynamiccolor/dynamic_scheme.js` (both palette delegates),
//! `dynamiccolor/variant.js`, and `scheme/scheme_tonal_spot.js`.
//! Palettes are returned as hue/chroma pairs for the caller's
//! `material_hct` `TonalPalette::from_hue_and_chroma`.
//!
//! Parity: no JavaScript unit test of the library exists in this repo,
//! so the tests assert palette hue/chroma reference values produced by
//! running the installed 0.4.0 library under Node (seed `#6750a4`,
//! HCT hue 298.9810, chroma 47.8565).
//!
//! Caller boundary: the source color's HCT comes from the caller
//! (`material_hct`). Two tertiary palettes need the temperature cache
//! and dislike analyzer (Content analogous, Fidelity complement);
//! those return `None` here and stay with the caller until those
//! pieces are ported. Explicit palette overrides in the
//! `DynamicScheme` constructor are the caller's choice, as in
//! `materialTheme.js`'s wallpaper scheme; `error_palette` returning
//! `None` means the constructor's fallback palette applies.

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

impl Variant {
    pub fn from_number(number: u8) -> Option<Self> {
        match number {
            0 => Some(Variant::Monochrome),
            1 => Some(Variant::Neutral),
            2 => Some(Variant::TonalSpot),
            3 => Some(Variant::Vibrant),
            4 => Some(Variant::Expressive),
            5 => Some(Variant::Fidelity),
            6 => Some(Variant::Content),
            7 => Some(Variant::Rainbow),
            8 => Some(Variant::FruitSalad),
            _ => None,
        }
    }

    pub fn name(&self) -> &'static str {
        match self {
            Variant::Monochrome => "MONOCHROME",
            Variant::Neutral => "NEUTRAL",
            Variant::TonalSpot => "TONAL_SPOT",
            Variant::Vibrant => "VIBRANT",
            Variant::Expressive => "EXPRESSIVE",
            Variant::Fidelity => "FIDELITY",
            Variant::Content => "CONTENT",
            Variant::Rainbow => "RAINBOW",
            Variant::FruitSalad => "FRUIT_SALAD",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpecVersion {
    V2021,
    V2025,
}

impl SpecVersion {
    pub fn as_str(&self) -> &'static str {
        match self {
            SpecVersion::V2021 => "2021",
            SpecVersion::V2025 => "2025",
        }
    }
}

/// `DynamicScheme.DEFAULT_SPEC_VERSION` / `DEFAULT_PLATFORM`, and the
/// defaults `SchemeTonalSpot` passes through.
pub const DEFAULT_SPEC_VERSION: SpecVersion = SpecVersion::V2021;
pub const DEFAULT_PLATFORM: &str = "phone";

/// Only expressive, vibrant, tonal-spot, and neutral keep a requested
/// spec version; every other variant falls back to 2021.
pub fn maybe_fallback_spec_version(spec_version: SpecVersion, variant: Variant) -> SpecVersion {
    match variant {
        Variant::Expressive | Variant::Vibrant | Variant::TonalSpot | Variant::Neutral => {
            spec_version
        }
        _ => SpecVersion::V2021,
    }
}

/// What `new SchemeTonalSpot(source, isDark, contrastLevel)` fixes:
/// variant tonal-spot, the given mode and contrast, default spec and
/// platform unless overridden.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SchemeTonalSpot {
    pub is_dark: bool,
    pub contrast_level: f64,
    pub spec_version: SpecVersion,
    pub platform: &'static str,
}

impl SchemeTonalSpot {
    pub fn new(is_dark: bool, contrast_level: f64) -> Self {
        SchemeTonalSpot {
            is_dark,
            contrast_level,
            spec_version: DEFAULT_SPEC_VERSION,
            platform: DEFAULT_PLATFORM,
        }
    }

    pub fn variant(&self) -> Variant {
        Variant::TonalSpot
    }
}

fn sanitize_degrees_double(degrees: f64) -> f64 {
    let degrees = degrees % 360.0;
    if degrees < 0.0 {
        degrees + 360.0
    } else {
        degrees
    }
}

/// Piecewise hue: the `hues` entry whose breakpoint range contains
/// the source hue, sanitized; the source hue when none matches.
pub fn piecewise_hue(source_hue: f64, hue_breakpoints: &[f64], hues: &[f64]) -> f64 {
    let size = (hue_breakpoints.len().saturating_sub(1)).min(hues.len());
    for i in 0..size {
        if source_hue >= hue_breakpoints[i] && source_hue < hue_breakpoints[i + 1] {
            return sanitize_degrees_double(hues[i]);
        }
    }
    source_hue
}

/// The source hue rotated by the piecewise rotation for its range.
/// With no usable ranges the rotation is 0, per the source guard.
pub fn rotated_hue(source_hue: f64, hue_breakpoints: &[f64], rotations: &[f64]) -> f64 {
    let mut rotation = piecewise_hue(source_hue, hue_breakpoints, rotations);
    if (hue_breakpoints.len() as i64 - 1).min(rotations.len() as i64) <= 0 {
        rotation = 0.0;
    }
    sanitize_degrees_double(source_hue + rotation)
}

fn is_blue(hue: f64) -> bool {
    (250.0..270.0).contains(&hue)
}

fn is_yellow(hue: f64) -> bool {
    (105.0..125.0).contains(&hue)
}

/// A palette as the hue/chroma `TonalPalette.fromHueAndChroma` takes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PaletteSpec {
    pub hue: f64,
    pub chroma: f64,
}

fn palette(hue: f64, chroma: f64) -> Option<PaletteSpec> {
    Some(PaletteSpec { hue, chroma })
}

/// The scheme inputs palette selection reads. `platform` is `"phone"`
/// or anything else (the source compares against `'phone'` only).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SchemeInputs {
    pub source_hue: f64,
    pub source_chroma: f64,
    pub variant: Variant,
    pub is_dark: bool,
    pub platform: &'static str,
    pub spec_version: SpecVersion,
}

impl SchemeInputs {
    fn is_phone(&self) -> bool {
        self.platform == "phone"
    }
}

pub fn primary_palette(inputs: &SchemeInputs) -> Option<PaletteSpec> {
    let hue = inputs.source_hue;
    if inputs.spec_version == SpecVersion::V2025 {
        match inputs.variant {
            Variant::Neutral => {
                let chroma = if inputs.is_phone() {
                    if is_blue(hue) {
                        12.0
                    } else {
                        8.0
                    }
                } else if is_blue(hue) {
                    16.0
                } else {
                    12.0
                };
                return palette(hue, chroma);
            }
            Variant::TonalSpot => {
                return palette(
                    hue,
                    if inputs.is_phone() && inputs.is_dark {
                        26.0
                    } else {
                        32.0
                    },
                );
            }
            Variant::Expressive => {
                let chroma = if inputs.is_phone() {
                    if inputs.is_dark {
                        36.0
                    } else {
                        48.0
                    }
                } else {
                    40.0
                };
                return palette(hue, chroma);
            }
            Variant::Vibrant => {
                return palette(hue, if inputs.is_phone() { 74.0 } else { 56.0 });
            }
            _ => {}
        }
    }
    match inputs.variant {
        Variant::Content | Variant::Fidelity => palette(hue, inputs.source_chroma),
        Variant::FruitSalad => palette(sanitize_degrees_double(hue - 50.0), 48.0),
        Variant::Monochrome => palette(hue, 0.0),
        Variant::Neutral => palette(hue, 12.0),
        Variant::Rainbow => palette(hue, 48.0),
        Variant::TonalSpot => palette(hue, 36.0),
        Variant::Expressive => palette(sanitize_degrees_double(hue + 240.0), 40.0),
        Variant::Vibrant => palette(hue, 200.0),
    }
}

pub fn secondary_palette(inputs: &SchemeInputs) -> Option<PaletteSpec> {
    let hue = inputs.source_hue;
    if inputs.spec_version == SpecVersion::V2025 {
        match inputs.variant {
            Variant::Neutral => {
                let chroma = if inputs.is_phone() {
                    if is_blue(hue) {
                        6.0
                    } else {
                        4.0
                    }
                } else if is_blue(hue) {
                    10.0
                } else {
                    6.0
                };
                return palette(hue, chroma);
            }
            Variant::TonalSpot => return palette(hue, 16.0),
            Variant::Expressive => {
                let rotated = rotated_hue(
                    hue,
                    &[0.0, 105.0, 140.0, 204.0, 253.0, 278.0, 300.0, 333.0, 360.0],
                    &[-160.0, 155.0, -100.0, 96.0, -96.0, -156.0, -165.0, -160.0],
                );
                let chroma = if inputs.is_phone() {
                    if inputs.is_dark {
                        16.0
                    } else {
                        24.0
                    }
                } else {
                    24.0
                };
                return palette(rotated, chroma);
            }
            Variant::Vibrant => {
                let rotated = rotated_hue(
                    hue,
                    &[0.0, 38.0, 105.0, 140.0, 333.0, 360.0],
                    &[-14.0, 10.0, -14.0, 10.0, -14.0],
                );
                return palette(rotated, if inputs.is_phone() { 56.0 } else { 36.0 });
            }
            _ => {}
        }
    }
    match inputs.variant {
        Variant::Content | Variant::Fidelity => palette(
            hue,
            (inputs.source_chroma - 32.0).max(inputs.source_chroma * 0.5),
        ),
        Variant::FruitSalad => palette(sanitize_degrees_double(hue - 50.0), 36.0),
        Variant::Monochrome => palette(hue, 0.0),
        Variant::Neutral => palette(hue, 8.0),
        Variant::Rainbow | Variant::TonalSpot => palette(hue, 16.0),
        Variant::Expressive => palette(
            rotated_hue(
                hue,
                &[0.0, 21.0, 51.0, 121.0, 151.0, 191.0, 271.0, 321.0, 360.0],
                &[45.0, 95.0, 45.0, 20.0, 45.0, 90.0, 45.0, 45.0, 45.0],
            ),
            24.0,
        ),
        Variant::Vibrant => palette(
            rotated_hue(
                hue,
                &[0.0, 41.0, 61.0, 101.0, 131.0, 181.0, 251.0, 301.0, 360.0],
                &[18.0, 15.0, 10.0, 12.0, 15.0, 18.0, 15.0, 12.0, 12.0],
            ),
            24.0,
        ),
    }
}

/// `None` for Content/Fidelity: those need the temperature cache and
/// dislike analyzer, which are not ported yet.
pub fn tertiary_palette(inputs: &SchemeInputs) -> Option<PaletteSpec> {
    let hue = inputs.source_hue;
    if inputs.spec_version == SpecVersion::V2025 {
        match inputs.variant {
            Variant::Neutral => {
                let rotated = rotated_hue(
                    hue,
                    &[0.0, 38.0, 105.0, 161.0, 204.0, 278.0, 333.0, 360.0],
                    &[-32.0, 26.0, 10.0, -39.0, 24.0, -15.0, -32.0],
                );
                return palette(rotated, if inputs.is_phone() { 20.0 } else { 36.0 });
            }
            Variant::TonalSpot => {
                let rotated = rotated_hue(
                    hue,
                    &[0.0, 20.0, 71.0, 161.0, 333.0, 360.0],
                    &[-40.0, 48.0, -32.0, 40.0, -32.0],
                );
                return palette(rotated, if inputs.is_phone() { 28.0 } else { 32.0 });
            }
            Variant::Expressive => {
                let rotated = rotated_hue(
                    hue,
                    &[0.0, 105.0, 140.0, 204.0, 253.0, 278.0, 300.0, 333.0, 360.0],
                    &[-165.0, 160.0, -105.0, 101.0, -101.0, -160.0, -170.0, -165.0],
                );
                return palette(rotated, 48.0);
            }
            Variant::Vibrant => {
                let rotated = rotated_hue(
                    hue,
                    &[0.0, 38.0, 71.0, 105.0, 140.0, 161.0, 253.0, 333.0, 360.0],
                    &[-72.0, 35.0, 24.0, -24.0, 62.0, 50.0, 62.0, -72.0],
                );
                return palette(rotated, 56.0);
            }
            _ => {}
        }
    }
    match inputs.variant {
        Variant::Content | Variant::Fidelity => None,
        Variant::FruitSalad => palette(hue, 36.0),
        Variant::Monochrome => palette(hue, 0.0),
        Variant::Neutral => palette(hue, 16.0),
        Variant::Rainbow | Variant::TonalSpot => palette(sanitize_degrees_double(hue + 60.0), 24.0),
        Variant::Expressive => palette(
            rotated_hue(
                hue,
                &[0.0, 21.0, 51.0, 121.0, 151.0, 191.0, 271.0, 321.0, 360.0],
                &[120.0, 120.0, 20.0, 45.0, 20.0, 15.0, 20.0, 120.0, 120.0],
            ),
            32.0,
        ),
        Variant::Vibrant => palette(
            rotated_hue(
                hue,
                &[0.0, 41.0, 61.0, 101.0, 131.0, 181.0, 251.0, 301.0, 360.0],
                &[35.0, 30.0, 20.0, 25.0, 30.0, 35.0, 30.0, 25.0, 25.0],
            ),
            32.0,
        ),
    }
}

fn expressive_neutral_hue_2025(source_hue: f64) -> f64 {
    rotated_hue(
        source_hue,
        &[0.0, 71.0, 124.0, 253.0, 278.0, 300.0, 360.0],
        &[10.0, 0.0, 10.0, 0.0, 10.0, 0.0],
    )
}

fn expressive_neutral_chroma_2025(inputs: &SchemeInputs) -> f64 {
    let neutral_hue = expressive_neutral_hue_2025(inputs.source_hue);
    if inputs.is_phone() {
        if inputs.is_dark {
            if is_yellow(neutral_hue) {
                6.0
            } else {
                14.0
            }
        } else {
            18.0
        }
    } else {
        12.0
    }
}

fn vibrant_neutral_hue_2025(source_hue: f64) -> f64 {
    rotated_hue(
        source_hue,
        &[0.0, 38.0, 105.0, 140.0, 333.0, 360.0],
        &[-14.0, 10.0, -14.0, 10.0, -14.0],
    )
}

fn vibrant_neutral_chroma_2025(inputs: &SchemeInputs) -> f64 {
    let neutral_hue = vibrant_neutral_hue_2025(inputs.source_hue);
    if inputs.is_phone() || is_blue(neutral_hue) {
        28.0
    } else {
        20.0
    }
}

pub fn neutral_palette(inputs: &SchemeInputs) -> Option<PaletteSpec> {
    let hue = inputs.source_hue;
    if inputs.spec_version == SpecVersion::V2025 {
        match inputs.variant {
            Variant::Neutral => {
                return palette(hue, if inputs.is_phone() { 1.4 } else { 6.0 });
            }
            Variant::TonalSpot => {
                return palette(hue, if inputs.is_phone() { 5.0 } else { 10.0 });
            }
            Variant::Expressive => {
                return palette(
                    expressive_neutral_hue_2025(hue),
                    expressive_neutral_chroma_2025(inputs),
                );
            }
            Variant::Vibrant => {
                return palette(
                    vibrant_neutral_hue_2025(hue),
                    vibrant_neutral_chroma_2025(inputs),
                );
            }
            _ => {}
        }
    }
    match inputs.variant {
        Variant::Content | Variant::Fidelity => palette(hue, inputs.source_chroma / 8.0),
        Variant::FruitSalad => palette(hue, 10.0),
        Variant::Monochrome | Variant::Rainbow => palette(hue, 0.0),
        Variant::Neutral => palette(hue, 2.0),
        Variant::TonalSpot => palette(hue, 6.0),
        Variant::Expressive => palette(sanitize_degrees_double(hue + 15.0), 8.0),
        Variant::Vibrant => palette(hue, 10.0),
    }
}

pub fn neutral_variant_palette(inputs: &SchemeInputs) -> Option<PaletteSpec> {
    let hue = inputs.source_hue;
    if inputs.spec_version == SpecVersion::V2025 {
        match inputs.variant {
            Variant::Neutral => {
                return palette(hue, (if inputs.is_phone() { 1.4 } else { 6.0 }) * 2.2);
            }
            Variant::TonalSpot => {
                return palette(hue, (if inputs.is_phone() { 5.0 } else { 10.0 }) * 1.7);
            }
            Variant::Expressive => {
                let neutral_hue = expressive_neutral_hue_2025(hue);
                let factor = if (105.0..125.0).contains(&neutral_hue) {
                    1.6
                } else {
                    2.3
                };
                return palette(neutral_hue, expressive_neutral_chroma_2025(inputs) * factor);
            }
            Variant::Vibrant => {
                return palette(
                    vibrant_neutral_hue_2025(hue),
                    vibrant_neutral_chroma_2025(inputs) * 1.29,
                );
            }
            _ => {}
        }
    }
    match inputs.variant {
        Variant::Content | Variant::Fidelity => palette(hue, inputs.source_chroma / 8.0 + 4.0),
        Variant::FruitSalad => palette(hue, 16.0),
        Variant::Monochrome => palette(hue, 0.0),
        Variant::Neutral => palette(hue, 2.0),
        Variant::Rainbow => palette(hue, 0.0),
        Variant::TonalSpot => palette(hue, 8.0),
        Variant::Expressive => palette(sanitize_degrees_double(hue + 15.0), 12.0),
        Variant::Vibrant => palette(hue, 12.0),
    }
}

/// The 2021 delegate has no error palette (`None`, so the constructor
/// fallback `FALLBACK_ERROR_PALETTE` applies); 2025 derives one for
/// its four spec-keeping variants.
pub fn error_palette(inputs: &SchemeInputs) -> Option<PaletteSpec> {
    if inputs.spec_version != SpecVersion::V2025 {
        return None;
    }
    let error_hue = piecewise_hue(
        inputs.source_hue,
        &[0.0, 3.0, 13.0, 23.0, 33.0, 43.0, 153.0, 273.0, 360.0],
        &[12.0, 22.0, 32.0, 12.0, 22.0, 32.0, 22.0, 12.0],
    );
    let chroma = match inputs.variant {
        Variant::Neutral => {
            if inputs.is_phone() {
                50.0
            } else {
                40.0
            }
        }
        Variant::TonalSpot => {
            if inputs.is_phone() {
                60.0
            } else {
                48.0
            }
        }
        Variant::Expressive => {
            if inputs.is_phone() {
                64.0
            } else {
                48.0
            }
        }
        Variant::Vibrant => {
            if inputs.is_phone() {
                80.0
            } else {
                60.0
            }
        }
        _ => return None,
    };
    palette(error_hue, chroma)
}

/// The constructor's error palette when the delegate returns none.
pub const FALLBACK_ERROR_PALETTE: PaletteSpec = PaletteSpec {
    hue: 25.0,
    chroma: 84.0,
};

#[cfg(test)]
mod tests {
    use super::*;

    // Seed #6750a4 under Node: HCT hue 298.980997210704, chroma
    // 47.8565263749703. Palette values below are the library's.
    fn inputs(variant: Variant, is_dark: bool, spec_version: SpecVersion) -> SchemeInputs {
        SchemeInputs {
            source_hue: 298.980997210704,
            source_chroma: 47.8565263749703,
            variant,
            is_dark,
            platform: "phone",
            spec_version,
        }
    }

    fn close(actual: f64, expected: f64) {
        assert!((actual - expected).abs() < 1e-4, "{actual} != {expected}");
    }

    #[test]
    fn tonal_spot_2021_palettes_match_the_library() {
        for is_dark in [false, true] {
            let inputs = inputs(Variant::TonalSpot, is_dark, SpecVersion::V2021);
            let primary = primary_palette(&inputs).unwrap();
            close(primary.hue, 298.9810);
            assert_eq!(primary.chroma, 36.0);
            assert_eq!(secondary_palette(&inputs).unwrap().chroma, 16.0);
            let tertiary = tertiary_palette(&inputs).unwrap();
            close(tertiary.hue, 358.9810);
            assert_eq!(tertiary.chroma, 24.0);
            assert_eq!(neutral_palette(&inputs).unwrap().chroma, 6.0);
            assert_eq!(neutral_variant_palette(&inputs).unwrap().chroma, 8.0);
            assert_eq!(error_palette(&inputs), None);
            assert_eq!(FALLBACK_ERROR_PALETTE.hue, 25.0);
            assert_eq!(FALLBACK_ERROR_PALETTE.chroma, 84.0);
        }
    }

    #[test]
    fn tonal_spot_2025_dark_palettes_match_the_library() {
        let inputs = inputs(Variant::TonalSpot, true, SpecVersion::V2025);
        assert_eq!(primary_palette(&inputs).unwrap().chroma, 26.0);
        assert_eq!(secondary_palette(&inputs).unwrap().chroma, 16.0);
        let tertiary = tertiary_palette(&inputs).unwrap();
        close(tertiary.hue, 338.9810);
        assert_eq!(tertiary.chroma, 28.0);
        assert_eq!(neutral_palette(&inputs).unwrap().chroma, 5.0);
        close(neutral_variant_palette(&inputs).unwrap().chroma, 8.5);
        let error = error_palette(&inputs).unwrap();
        assert_eq!(error.hue, 12.0);
        assert_eq!(error.chroma, 60.0);
    }

    #[test]
    fn spec_version_falls_back_except_for_four_variants() {
        for variant in [
            Variant::Expressive,
            Variant::Vibrant,
            Variant::TonalSpot,
            Variant::Neutral,
        ] {
            assert_eq!(
                maybe_fallback_spec_version(SpecVersion::V2025, variant),
                SpecVersion::V2025
            );
        }
        for variant in [
            Variant::Monochrome,
            Variant::Fidelity,
            Variant::Content,
            Variant::Rainbow,
            Variant::FruitSalad,
        ] {
            assert_eq!(
                maybe_fallback_spec_version(SpecVersion::V2025, variant),
                SpecVersion::V2021
            );
        }
        assert_eq!(DEFAULT_SPEC_VERSION, SpecVersion::V2021);
        assert_eq!(DEFAULT_PLATFORM, "phone");
        let scheme = SchemeTonalSpot::new(false, 0.0);
        assert_eq!(scheme.variant(), Variant::TonalSpot);
        assert_eq!(scheme.spec_version, SpecVersion::V2021);
    }

    #[test]
    fn piecewise_and_rotated_hue_match_the_library() {
        // Node: getPiecewiseHue(Hct 150, [0,101,210,360], [26,39,28]).
        assert_eq!(
            piecewise_hue(150.0, &[0.0, 101.0, 210.0, 360.0], &[26.0, 39.0, 28.0]),
            39.0
        );
        // No range matches: the source hue stands.
        assert_eq!(
            piecewise_hue(400.0, &[0.0, 101.0, 210.0, 360.0], &[26.0, 39.0, 28.0]),
            400.0
        );
        // Rotations wrap past 360.
        assert_eq!(
            rotated_hue(350.0, &[0.0, 101.0, 210.0, 360.0], &[26.0, -39.0, 28.0]),
            18.0
        );
        // No usable ranges: rotation 0.
        assert_eq!(rotated_hue(350.0, &[0.0], &[]), 350.0);
    }

    #[test]
    fn variant_numbers_and_names() {
        assert_eq!(Variant::from_number(2), Some(Variant::TonalSpot));
        assert_eq!(Variant::TonalSpot.name(), "TONAL_SPOT");
        assert_eq!(Variant::from_number(9), None);
    }

    #[test]
    fn content_and_fidelity_tertiary_stay_with_the_caller() {
        for variant in [Variant::Content, Variant::Fidelity] {
            let inputs = inputs(variant, false, SpecVersion::V2021);
            assert_eq!(tertiary_palette(&inputs), None);
            // Their other palettes are plain hue/chroma math.
            close(primary_palette(&inputs).unwrap().chroma, 47.8565263749703);
            close(
                secondary_palette(&inputs).unwrap().chroma,
                47.8565263749703 * 0.5,
            );
            close(
                neutral_palette(&inputs).unwrap().chroma,
                47.8565263749703 / 8.0,
            );
        }
    }

    #[test]
    fn monochrome_and_rainbow_zero_chroma_where_the_source_does() {
        let mono = inputs(Variant::Monochrome, false, SpecVersion::V2021);
        assert_eq!(primary_palette(&mono).unwrap().chroma, 0.0);
        assert_eq!(neutral_variant_palette(&mono).unwrap().chroma, 0.0);
        let rainbow = inputs(Variant::Rainbow, false, SpecVersion::V2021);
        assert_eq!(neutral_palette(&rainbow).unwrap().chroma, 0.0);
        assert_eq!(primary_palette(&rainbow).unwrap().chroma, 48.0);
    }
}

//! The core-palette hue/chroma sets behind `src/materialTheme.js`,
//! ported from `@material/material-color-utilities` 0.4.0
//! `palettes/core_palette.js` and `palettes/core_palettes.js`. The
//! library marks `CorePalette` deprecated in favor of
//! `DynamicScheme` (ported as `material_scheme_palettes`), but it is
//! still exported and still the shape older theme code reads, so the
//! sets are ported as-is.
//!
//! Parity: no JavaScript unit test of the library exists in this
//! repo, so the tests assert palette hue/chroma values the installed
//! 0.4.0 library produced under Node for seed `#6750a4` (HCT hue
//! 298.9810, chroma 47.8565), in both the regular and content forms.
//!
//! Caller boundary: palettes are hue/chroma pairs here, for the
//! caller's `material_hct` `TonalPalette::from_hue_and_chroma`. The
//! source color's HCT comes from the caller too. In
//! `createPaletteFromColors` each override color contributes a
//! different slot of its own core palette (secondary/tertiary/error
//! contribute their `a1`, neutral its `n1`, neutral variant its
//! `n2`); that slot choice is encoded in `from_colors`, and the
//! caller passes each override color's hue/chroma.

/// One tonal palette as the library constructs it: hue and chroma.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PaletteSpec {
    pub hue: f64,
    pub chroma: f64,
}

const fn spec(hue: f64, chroma: f64) -> PaletteSpec {
    PaletteSpec { hue, chroma }
}

/// `CorePalette`: five palettes from one color, plus the fixed error
/// palette. Field names are the library's (`a1` primary accent, `a2`
/// secondary, `a3` tertiary, `n1` neutral, `n2` neutral variant).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CorePalette {
    pub a1: PaletteSpec,
    pub a2: PaletteSpec,
    pub a3: PaletteSpec,
    pub n1: PaletteSpec,
    pub n2: PaletteSpec,
    pub error: PaletteSpec,
}

impl CorePalette {
    /// `CorePalette.of` / `contentOf`: the sets for a source color
    /// with the given HCT hue and chroma. The error palette is
    /// always hue 25, chroma 84.
    pub fn from_hue_chroma(hue: f64, chroma: f64, is_content: bool) -> Self {
        let error = spec(25.0, 84.0);
        if is_content {
            CorePalette {
                a1: spec(hue, chroma),
                a2: spec(hue, chroma / 3.0),
                a3: spec(hue + 60.0, chroma / 2.0),
                n1: spec(hue, (chroma / 12.0).min(4.0)),
                n2: spec(hue, (chroma / 6.0).min(8.0)),
                error,
            }
        } else {
            CorePalette {
                a1: spec(hue, chroma.max(48.0)),
                a2: spec(hue, 16.0),
                a3: spec(hue + 60.0, 24.0),
                n1: spec(hue, 4.0),
                n2: spec(hue, 8.0),
                error,
            }
        }
    }

    /// `CorePalette.fromColors` / `contentFromColors`: start from the
    /// primary color's core palette, then replace slots from any
    /// override colors present. Each override is that color's HCT
    /// hue/chroma; which slot it contributes follows the source.
    pub fn from_colors(
        primary: (f64, f64),
        secondary: Option<(f64, f64)>,
        tertiary: Option<(f64, f64)>,
        error: Option<(f64, f64)>,
        neutral: Option<(f64, f64)>,
        neutral_variant: Option<(f64, f64)>,
        is_content: bool,
    ) -> Self {
        let mut palette = CorePalette::from_hue_chroma(primary.0, primary.1, is_content);
        if let Some((hue, chroma)) = secondary {
            palette.a2 = CorePalette::from_hue_chroma(hue, chroma, is_content).a1;
        }
        if let Some((hue, chroma)) = tertiary {
            palette.a3 = CorePalette::from_hue_chroma(hue, chroma, is_content).a1;
        }
        if let Some((hue, chroma)) = error {
            palette.error = CorePalette::from_hue_chroma(hue, chroma, is_content).a1;
        }
        if let Some((hue, chroma)) = neutral {
            palette.n1 = CorePalette::from_hue_chroma(hue, chroma, is_content).n1;
        }
        if let Some((hue, chroma)) = neutral_variant {
            palette.n2 = CorePalette::from_hue_chroma(hue, chroma, is_content).n2;
        }
        palette
    }
}

/// `CorePalettes`: the container a scheme is built from, five tonal
/// palettes with no logic of its own.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CorePalettes {
    pub primary: PaletteSpec,
    pub secondary: PaletteSpec,
    pub tertiary: PaletteSpec,
    pub neutral: PaletteSpec,
    pub neutral_variant: PaletteSpec,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(actual: f64, expected: f64) {
        assert!(
            (actual - expected).abs() < 1e-9,
            "expected {expected}, got {actual}"
        );
    }

    #[test]
    fn regular_set_matches_the_library() {
        // Node: CorePalette.of(argbFromHex('#6750a4')).
        let palette = CorePalette::from_hue_chroma(298.980997210704, 47.8565263749703, false);
        close(palette.a1.hue, 298.980997210704);
        close(palette.a1.chroma, 48.0);
        close(palette.a2.chroma, 16.0);
        close(palette.a3.hue, 358.980997210704);
        close(palette.a3.chroma, 24.0);
        close(palette.n1.chroma, 4.0);
        close(palette.n2.chroma, 8.0);
        close(palette.error.hue, 25.0);
        close(palette.error.chroma, 84.0);
    }

    #[test]
    fn content_set_matches_the_library() {
        // Node: CorePalette.contentOf(argbFromHex('#6750a4')).
        let palette = CorePalette::from_hue_chroma(298.980997210704, 47.8565263749703, true);
        close(palette.a1.chroma, 47.8565263749703);
        close(palette.a2.chroma, 15.952175458323433);
        close(palette.a3.hue, 358.980997210704);
        close(palette.a3.chroma, 23.92826318748515);
        close(palette.n1.chroma, 3.9880438645808582);
        close(palette.n2.chroma, 7.9760877291617165);
        close(palette.error.chroma, 84.0);
    }

    #[test]
    fn caps_and_floor_follow_the_source() {
        // A vivid source keeps its chroma in the regular a1 (the 48
        // is a floor), and the content neutrals cap at 4 and 8.
        let vivid = CorePalette::from_hue_chroma(120.0, 90.0, false);
        close(vivid.a1.chroma, 90.0);
        let content = CorePalette::from_hue_chroma(120.0, 90.0, true);
        close(content.n1.chroma, 4.0);
        close(content.n2.chroma, 8.0);
        close(content.a3.hue, 180.0);
    }

    #[test]
    fn from_colors_replaces_the_source_slots() {
        let palette = CorePalette::from_colors(
            (300.0, 48.0),
            Some((200.0, 30.0)),
            Some((100.0, 30.0)),
            Some((10.0, 60.0)),
            Some((280.0, 20.0)),
            Some((260.0, 20.0)),
            false,
        );
        // Secondary/tertiary/error contribute their a1: own hue,
        // chroma floored at 48.
        close(palette.a2.hue, 200.0);
        close(palette.a2.chroma, 48.0);
        close(palette.a3.hue, 100.0);
        close(palette.error.hue, 10.0);
        close(palette.error.chroma, 60.0);
        // Neutral/neutral variant contribute n1/n2: own hue, fixed
        // chroma 4/8.
        close(palette.n1.hue, 280.0);
        close(palette.n1.chroma, 4.0);
        close(palette.n2.hue, 260.0);
        close(palette.n2.chroma, 8.0);
        // No overrides: the primary set stands.
        let plain = CorePalette::from_colors((300.0, 48.0), None, None, None, None, None, false);
        assert_eq!(plain, CorePalette::from_hue_chroma(300.0, 48.0, false));
    }
}

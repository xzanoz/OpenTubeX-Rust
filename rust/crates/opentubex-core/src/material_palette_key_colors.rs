//! The palette key-color role definitions of the 2021 dynamic-color
//! spec behind `src/materialTheme.js`, ported from
//! `@material/material-color-utilities` 0.4.0
//! `dynamiccolor/color_spec_2021.js`: the six `*PaletteKeyColor`
//! roles, one per scheme palette. `material_color_roles` covers the
//! roles `materialTheme.js` resolves and leaves these out. The 2025
//! spec inherits these six unchanged.
//!
//! Parity: no JavaScript unit test of the library exists in this
//! repo, so the tests assert key-color tones the installed 0.4.0
//! library resolved under Node for a tonal-spot light scheme from
//! seed `#6750a4`.
//!
//! Caller boundary: a key-color role has no tone of its own; its
//! tone is its palette's key color tone, which `material_hct`'s
//! `TonalPalette` already computes (`key_color`). This module only
//! names which palette each role reads, so the caller supplies the
//! six key-color tones in palette order and gets each role's tone
//! back. There is no background, contrast curve, or tone-delta pair
//! on these roles in the source.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Palette {
    Primary,
    Secondary,
    Tertiary,
    Neutral,
    NeutralVariant,
    Error,
}

impl Palette {
    /// Position in the scheme's palette order, matching the index
    /// into the key-color tone array the caller supplies.
    pub fn index(self) -> usize {
        match self {
            Palette::Primary => 0,
            Palette::Secondary => 1,
            Palette::Tertiary => 2,
            Palette::Neutral => 3,
            Palette::NeutralVariant => 4,
            Palette::Error => 5,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PaletteKeyColorRole {
    /// The scheme getter name, as in `MaterialDynamicColors`.
    pub name: &'static str,
    /// The library color name (`DynamicColor.name`).
    pub library_name: &'static str,
    pub palette: Palette,
}

impl PaletteKeyColorRole {
    /// The role's tone: its palette's key color tone, from the six
    /// tones the caller supplies in palette order.
    pub fn tone(&self, key_color_tones: [f64; 6]) -> f64 {
        key_color_tones[self.palette.index()]
    }
}

use Palette::{Error, Neutral, NeutralVariant, Primary, Secondary, Tertiary};

/// The six palette key-color roles in source order.
pub const PALETTE_KEY_COLOR_ROLES: [PaletteKeyColorRole; 6] = [
    PaletteKeyColorRole {
        name: "primaryPaletteKeyColor",
        library_name: "primary_palette_key_color",
        palette: Primary,
    },
    PaletteKeyColorRole {
        name: "secondaryPaletteKeyColor",
        library_name: "secondary_palette_key_color",
        palette: Secondary,
    },
    PaletteKeyColorRole {
        name: "tertiaryPaletteKeyColor",
        library_name: "tertiary_palette_key_color",
        palette: Tertiary,
    },
    PaletteKeyColorRole {
        name: "neutralPaletteKeyColor",
        library_name: "neutral_palette_key_color",
        palette: Neutral,
    },
    PaletteKeyColorRole {
        name: "neutralVariantPaletteKeyColor",
        library_name: "neutral_variant_palette_key_color",
        palette: NeutralVariant,
    },
    PaletteKeyColorRole {
        name: "errorPaletteKeyColor",
        library_name: "error_palette_key_color",
        palette: Error,
    },
];

/// Look a palette key-color role up by its scheme getter name.
pub fn palette_key_color_role(name: &str) -> Option<&'static PaletteKeyColorRole> {
    PALETTE_KEY_COLOR_ROLES
        .iter()
        .find(|role| role.name == name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tones_read_the_matching_palette_key_color() {
        // Key-color tones Node printed for the six palettes of a
        // tonal-spot light scheme from seed #6750a4, in palette
        // order (primary, secondary, tertiary, neutral, neutral
        // variant, error).
        let tones = [
            50.03987199166242,
            50.14071827465462,
            50.05036344583803,
            50.09997986335429,
            49.968701310963795,
            50.06767986742766,
        ];
        for (role, expected) in PALETTE_KEY_COLOR_ROLES.iter().zip(tones) {
            assert_eq!(role.tone(tones), expected, "{}", role.name);
        }
    }

    #[test]
    fn table_covers_each_palette_once_in_source_order() {
        let names: Vec<&str> = PALETTE_KEY_COLOR_ROLES
            .iter()
            .map(|role| role.name)
            .collect();
        assert_eq!(
            names,
            [
                "primaryPaletteKeyColor",
                "secondaryPaletteKeyColor",
                "tertiaryPaletteKeyColor",
                "neutralPaletteKeyColor",
                "neutralVariantPaletteKeyColor",
                "errorPaletteKeyColor",
            ]
        );
        for (index, role) in PALETTE_KEY_COLOR_ROLES.iter().enumerate() {
            assert_eq!(role.palette.index(), index);
        }
        assert!(palette_key_color_role("primary").is_none());
    }
}

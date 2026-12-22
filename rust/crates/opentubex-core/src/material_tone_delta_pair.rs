//! `ToneDeltaPair` behind `src/materialTheme.js`, ported from
//! `@material/material-color-utilities` 0.4.0
//! `dynamiccolor/tone_delta_pair.js`, plus the two polarity readings
//! the 2021 and 2025 tone delegates in `dynamiccolor/dynamic_color.js`
//! apply to it. Roles are named by their library color name (for
//! example `primary_container`) instead of holding `DynamicColor`
//! objects, so this module stays standalone; the caller maps names to
//! roles.
//!
//! Parity: no JavaScript unit test of the library exists in this repo,
//! so the tests follow the branches of the source instead.
//!
//! Caller boundary: resolving the two roles' tones is the caller's
//! (`material_dynamic_color`); this module only documents the
//! constraint and how each spec reads its polarity. A negative `delta`
//! has undefined behavior in the source and is not sanitized here.

/// How role A's tone relates to role B's. The first three are the 2021
/// polarities; `relative_*` arrived with the 2025 spec and flips with
/// the surface trend (lighter in light mode, darker in dark mode).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TonePolarity {
    Darker,
    Lighter,
    Nearer,
    RelativeDarker,
    RelativeLighter,
}

impl TonePolarity {
    /// The library's string form, or `None` for anything else.
    pub fn from_library_str(value: &str) -> Option<Self> {
        match value {
            "darker" => Some(TonePolarity::Darker),
            "lighter" => Some(TonePolarity::Lighter),
            "nearer" => Some(TonePolarity::Nearer),
            "relative_darker" => Some(TonePolarity::RelativeDarker),
            "relative_lighter" => Some(TonePolarity::RelativeLighter),
            _ => None,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            TonePolarity::Darker => "darker",
            TonePolarity::Lighter => "lighter",
            TonePolarity::Nearer => "nearer",
            TonePolarity::RelativeDarker => "relative_darker",
            TonePolarity::RelativeLighter => "relative_lighter",
        }
    }
}

/// How the 2025 delegate fulfills the constraint; 2021 ignores it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeltaConstraint {
    Exact,
    Nearer,
    Farther,
}

impl DeltaConstraint {
    pub fn from_library_str(value: &str) -> Option<Self> {
        match value {
            "exact" => Some(DeltaConstraint::Exact),
            "nearer" => Some(DeltaConstraint::Nearer),
            "farther" => Some(DeltaConstraint::Farther),
            _ => None,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            DeltaConstraint::Exact => "exact",
            DeltaConstraint::Nearer => "nearer",
            DeltaConstraint::Farther => "farther",
        }
    }
}

/// A tone-distance constraint between two roles: A's tone should sit
/// `delta` away from B's, on the side `polarity` describes.
/// `stay_together` keeps both roles on the same side of the awkward
/// T50-59 zone (2021 delegate).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ToneDeltaPair {
    pub role_a: &'static str,
    pub role_b: &'static str,
    pub delta: f64,
    pub polarity: TonePolarity,
    pub stay_together: bool,
    pub constraint: DeltaConstraint,
}

impl ToneDeltaPair {
    /// The source defaults an omitted constraint to `'exact'`.
    pub fn new(
        role_a: &'static str,
        role_b: &'static str,
        delta: f64,
        polarity: TonePolarity,
        stay_together: bool,
        constraint: Option<DeltaConstraint>,
    ) -> Self {
        ToneDeltaPair {
            role_a,
            role_b,
            delta,
            polarity,
            stay_together,
            constraint: constraint.unwrap_or(DeltaConstraint::Exact),
        }
    }

    /// 2021 reading: whether A is the "nearer" role (closer to the
    /// surface), the one the farther role expands away from.
    pub fn a_is_nearer_2021(&self, is_dark: bool) -> bool {
        self.polarity == TonePolarity::Nearer
            || (self.polarity == TonePolarity::Lighter && !is_dark)
            || (self.polarity == TonePolarity::Darker && is_dark)
    }

    /// 2025 reading: the signed delta A should hold against B, negative
    /// when A ends up darker than B under this polarity and mode.
    pub fn absolute_delta_2025(&self, is_dark: bool) -> f64 {
        let negative = self.polarity == TonePolarity::Darker
            || (self.polarity == TonePolarity::RelativeLighter && is_dark)
            || (self.polarity == TonePolarity::RelativeDarker && !is_dark);
        if negative {
            -self.delta
        } else {
            self.delta
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pair(polarity: TonePolarity) -> ToneDeltaPair {
        ToneDeltaPair::new("a", "b", 10.0, polarity, false, None)
    }

    #[test]
    fn constraint_defaults_to_exact() {
        assert_eq!(
            pair(TonePolarity::Nearer).constraint,
            DeltaConstraint::Exact
        );
        let farther = ToneDeltaPair::new(
            "a",
            "b",
            10.0,
            TonePolarity::RelativeLighter,
            true,
            Some(DeltaConstraint::Farther),
        );
        assert_eq!(farther.constraint, DeltaConstraint::Farther);
        assert!(farther.stay_together);
    }

    #[test]
    fn string_forms_round_trip() {
        for polarity in [
            TonePolarity::Darker,
            TonePolarity::Lighter,
            TonePolarity::Nearer,
            TonePolarity::RelativeDarker,
            TonePolarity::RelativeLighter,
        ] {
            assert_eq!(
                TonePolarity::from_library_str(polarity.as_str()),
                Some(polarity)
            );
        }
        assert_eq!(TonePolarity::from_library_str("sideways"), None);
        for constraint in [
            DeltaConstraint::Exact,
            DeltaConstraint::Nearer,
            DeltaConstraint::Farther,
        ] {
            assert_eq!(
                DeltaConstraint::from_library_str(constraint.as_str()),
                Some(constraint)
            );
        }
        assert_eq!(DeltaConstraint::from_library_str("exactish"), None);
    }

    #[test]
    fn nearer_reading_2021_flips_with_mode() {
        // 'nearer' is nearer in both modes (the container/primary pairs).
        assert!(pair(TonePolarity::Nearer).a_is_nearer_2021(false));
        assert!(pair(TonePolarity::Nearer).a_is_nearer_2021(true));
        // 'lighter' (the fixed/fixed-dim pairs): A nearer only in light.
        assert!(pair(TonePolarity::Lighter).a_is_nearer_2021(false));
        assert!(!pair(TonePolarity::Lighter).a_is_nearer_2021(true));
        // 'darker' is the mirror image.
        assert!(!pair(TonePolarity::Darker).a_is_nearer_2021(false));
        assert!(pair(TonePolarity::Darker).a_is_nearer_2021(true));
        // Relative polarities are not 2021 polarities: never nearer.
        assert!(!pair(TonePolarity::RelativeLighter).a_is_nearer_2021(false));
        assert!(!pair(TonePolarity::RelativeDarker).a_is_nearer_2021(true));
    }

    #[test]
    fn absolute_delta_2025_signs_by_polarity_and_mode() {
        assert_eq!(pair(TonePolarity::Darker).absolute_delta_2025(false), -10.0);
        assert_eq!(pair(TonePolarity::Darker).absolute_delta_2025(true), -10.0);
        assert_eq!(pair(TonePolarity::Lighter).absolute_delta_2025(false), 10.0);
        assert_eq!(pair(TonePolarity::Nearer).absolute_delta_2025(true), 10.0);
        // Relative polarities flip sign between light and dark.
        assert_eq!(
            pair(TonePolarity::RelativeLighter).absolute_delta_2025(false),
            10.0
        );
        assert_eq!(
            pair(TonePolarity::RelativeLighter).absolute_delta_2025(true),
            -10.0
        );
        assert_eq!(
            pair(TonePolarity::RelativeDarker).absolute_delta_2025(false),
            -10.0
        );
        assert_eq!(
            pair(TonePolarity::RelativeDarker).absolute_delta_2025(true),
            10.0
        );
    }
}

//! The dislike analyzer behind `src/materialTheme.js`, ported from
//! `@material/material-color-utilities` 0.4.0
//! `dislike/dislike_analyzer.js`: dark yellow-greens are universally
//! disliked, and the fix lightens them to tone 70. The 2021 role table
//! in `material_color_roles` names this fix for the fidelity/content
//! tertiary container; the scheme palettes in
//! `material_scheme_palettes` need it for the fidelity tertiary.
//!
//! Parity: no JavaScript unit test of the library exists in this repo,
//! so the tests assert reference values produced by running the
//! installed 0.4.0 library under Node. The library judges the HCT it
//! is handed, whose hue/chroma/tone are the solved color's, not the
//! requested ones, so the boundary cases below feed the solved
//! triples Node printed.
//!
//! Caller boundary: colors are plain hue/chroma/tone triples here.
//! Turning a fixed triple back into a color (the source's
//! `Hct.from(hue, chroma, 70)`, whose solved tone lands near but not
//! exactly on 70) is `material_hct`'s job, as is solving the input
//! color's triple in the first place.

/// A color as the analyzer sees it: HCT hue, chroma, and tone.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HctTriple {
    pub hue: f64,
    pub chroma: f64,
    pub tone: f64,
}

/// `DislikeAnalyzer.isDisliked`: a dark yellow-green that is not
/// neutral. Each dimension is rounded before it is compared, as in
/// the source.
pub fn is_disliked(color: HctTriple) -> bool {
    let hue_passes = color.hue.round() >= 90.0 && color.hue.round() <= 111.0;
    let chroma_passes = color.chroma.round() > 16.0;
    let tone_passes = color.tone.round() < 65.0;
    hue_passes && chroma_passes && tone_passes
}

/// `DislikeAnalyzer.fixIfDisliked`: a disliked color is lightened to
/// tone 70 at the same hue and chroma; anything else is returned
/// unchanged.
pub fn fix_if_disliked(color: HctTriple) -> HctTriple {
    if is_disliked(color) {
        HctTriple {
            hue: color.hue,
            chroma: color.chroma,
            tone: 70.0,
        }
    } else {
        color
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn triple(hue: f64, chroma: f64, tone: f64) -> HctTriple {
        HctTriple { hue, chroma, tone }
    }

    #[test]
    fn dark_yellow_green_is_disliked_and_lightened() {
        // Solved triples Node printed for Hct.from(100, 20, 50) and
        // Hct.from(90, 17, 64); both were disliked, and the fix
        // requested tone 70 (solved to 69.897 and 70.074 there).
        let first = triple(99.9245835358514, 19.75123239004249, 49.91473479097813);
        assert!(is_disliked(first));
        assert_eq!(
            fix_if_disliked(first),
            triple(first.hue, first.chroma, 70.0)
        );
        let second = triple(90.22123157347903, 17.32399012795617, 64.11359817502273);
        assert!(is_disliked(second));
        assert_eq!(fix_if_disliked(second).tone, 70.0);
    }

    #[test]
    fn each_boundary_can_save_a_color() {
        // Chroma: solved Hct.from(111, 16, 50) rounds to chroma 16,
        // which is not > 16.
        let low_chroma = triple(110.97290549834742, 15.990443254147934, 50.157116224485534);
        assert!(!is_disliked(low_chroma));
        assert_eq!(fix_if_disliked(low_chroma), low_chroma);
        // Hue: solved Hct.from(89.6, 20, 50) rounds to hue 89.
        assert!(!is_disliked(triple(
            89.25408089319049,
            20.007080411396288,
            49.89002624401546
        )));
        // Tone: solved Hct.from(100, 20, 65) and Hct.from(100, 20,
        // 64.6) both round to tone 65, which is not < 65.
        assert!(!is_disliked(triple(
            100.3312827452084,
            20.126708170644726,
            64.95737680125303
        )));
        assert!(!is_disliked(triple(
            100.31139692506747,
            20.159539795121223,
            64.58111521808843
        )));
    }

    #[test]
    fn rounding_edges_follow_the_source() {
        // Hue 111.4 rounds into the window, 111.5 rounds out of it;
        // chroma 16.5 rounds up past the bar; tone 64.4 rounds under.
        assert!(is_disliked(triple(111.4, 16.5, 64.4)));
        assert!(!is_disliked(triple(111.5, 20.0, 50.0)));
        assert!(!is_disliked(triple(89.4, 20.0, 50.0)));
        assert!(is_disliked(triple(89.5, 20.0, 50.0)));
    }
}

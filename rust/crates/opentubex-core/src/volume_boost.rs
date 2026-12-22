//! Port of `src/renderer/helpers/player/volumeBoost.js`.
//!
//! Caller boundary: `FtShakaVideoPlayer.vue` owns the stored per-tab boost
//! and applying the gain; it converts the saved value with JS `Number(...)`
//! before this clamp, so non-numeric saved values arrive here as `NaN`.
//! No JS unit test imports this module directly, so the tests below are
//! derived from the branches of the source.

/// Gain multipliers applied on top of the player volume. Higher levels clip
/// audibly on already loud videos.
pub const VOLUME_BOOST_LEVELS: [f64; 5] = [1.0, 1.25, 1.5, 1.75, 2.0];

pub const DEFAULT_VOLUME_BOOST: f64 = VOLUME_BOOST_LEVELS[0];

/// The step of the volume boost slider, between the levels.
pub const VOLUME_BOOST_STEP: f64 = 0.05;

/// Clamp a saved boost into the supported range, defaulting when it is not a
/// finite number.
pub fn sanitize_volume_boost(boost: f64) -> f64 {
    if boost.is_finite() {
        boost.clamp(DEFAULT_VOLUME_BOOST, VOLUME_BOOST_LEVELS[4])
    } else {
        DEFAULT_VOLUME_BOOST
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_values_inside_the_range() {
        for level in VOLUME_BOOST_LEVELS {
            assert_eq!(sanitize_volume_boost(level), level);
        }
        // Values between levels are kept; the slider step is the caller's.
        assert_eq!(sanitize_volume_boost(1.4), 1.4);
    }

    #[test]
    fn clamps_values_outside_the_range() {
        assert_eq!(sanitize_volume_boost(0.0), DEFAULT_VOLUME_BOOST);
        assert_eq!(sanitize_volume_boost(-3.0), DEFAULT_VOLUME_BOOST);
        assert_eq!(sanitize_volume_boost(2.5), 2.0);
    }

    #[test]
    fn non_finite_values_default() {
        assert_eq!(sanitize_volume_boost(f64::NAN), DEFAULT_VOLUME_BOOST);
        assert_eq!(sanitize_volume_boost(f64::INFINITY), DEFAULT_VOLUME_BOOST);
        assert_eq!(
            sanitize_volume_boost(f64::NEG_INFINITY),
            DEFAULT_VOLUME_BOOST
        );
    }
}

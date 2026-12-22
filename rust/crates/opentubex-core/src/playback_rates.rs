//! Playback-rate slider bounds and menu presets, ported from
//! `src/renderer/helpers/player/playbackRates.js`.
//!
//! Caller boundary: the player UI owns the configured maximum rate and
//! renders the returned presets; this module only filters the fixed list.
//! No JavaScript unit test covers this module, so the tests below are
//! derived from the branches of the source.

/// Playback speed sliders and swipes move in fine steps regardless of the
/// interval setting, which only sets the step of the - and + buttons and
/// the keyboard shortcuts. The minimum lies on every interval's grid.
pub const PLAYBACK_RATE_SLIDER_MIN: f64 = 0.1;
pub const PLAYBACK_RATE_SLIDER_STEP: f64 = 0.05;

// Few enough to fit on one row of the menu.
const PLAYBACK_RATE_PRESETS: [f64; 7] = [0.5, 1.0, 1.25, 1.5, 1.75, 2.0, 3.0];

/// The playback speed menu's presets: common speeds up to the maximum
/// rate. The slider reaches every other speed, so the list stays short.
pub fn get_playback_rate_presets(maximum: f64) -> Vec<f64> {
    PLAYBACK_RATE_PRESETS
        .into_iter()
        .filter(|rate| *rate <= maximum)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slider_bounds_match_the_source() {
        assert_eq!(PLAYBACK_RATE_SLIDER_MIN, 0.1);
        assert_eq!(PLAYBACK_RATE_SLIDER_STEP, 0.05);
    }

    #[test]
    fn presets_stop_at_the_maximum() {
        assert_eq!(get_playback_rate_presets(3.0), PLAYBACK_RATE_PRESETS);
        assert_eq!(get_playback_rate_presets(10.0), PLAYBACK_RATE_PRESETS);
        assert_eq!(get_playback_rate_presets(1.5), vec![0.5, 1.0, 1.25, 1.5]);
        assert_eq!(get_playback_rate_presets(1.0), vec![0.5, 1.0]);
    }

    #[test]
    fn presets_below_the_first_or_nan_are_empty() {
        assert!(get_playback_rate_presets(0.49).is_empty());
        assert!(get_playback_rate_presets(f64::NAN).is_empty());
    }
}

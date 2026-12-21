//! Port of `getVoiceOverPlaybackRate` from
//! `src/renderer/components/FtShakaVideoPlayer/opentubex/useVoiceOverTranslation.js`;
//! the rest of that module is Vue player wiring, not pure logic.

const MAX_AUDIO_DRIFT_SECONDS: f64 = 0.75;
const AUDIO_DRIFT_DEADBAND_SECONDS: f64 = 0.05;
const MAX_AUDIO_RATE_ADJUSTMENT: f64 = 0.05;
const AUDIO_SYNC_GAIN: f64 = 0.25;

/// Smoothly correct voice-over drift without seeking for ordinary scheduling
/// jitter. `drift` is the difference between the video and voice-over
/// positions; `None` means a seek is required.
pub fn get_voice_over_playback_rate(playback_rate: f64, drift: f64) -> Option<f64> {
    let wall_clock_drift = drift / playback_rate;

    if wall_clock_drift.abs() > MAX_AUDIO_DRIFT_SECONDS {
        return None;
    }
    if wall_clock_drift.abs() <= AUDIO_DRIFT_DEADBAND_SECONDS {
        return Some(playback_rate);
    }

    // Manual clamp so NaN propagates as it does through Math.max/Math.min,
    // unlike f64::max/f64::min which discard it.
    let scaled = wall_clock_drift * AUDIO_SYNC_GAIN;
    #[allow(clippy::manual_clamp)]
    let adjustment = if scaled < -MAX_AUDIO_RATE_ADJUSTMENT {
        -MAX_AUDIO_RATE_ADJUSTMENT
    } else if scaled > MAX_AUDIO_RATE_ADJUSTMENT {
        MAX_AUDIO_RATE_ADJUSTMENT
    } else {
        scaled
    };
    Some(playback_rate * (1.0 + adjustment))
}

#[cfg(test)]
mod tests {
    use super::*;

    // Mirrors tests/unit/voice-over-translation-sync.test.mjs.
    #[test]
    fn corrects_ordinary_voice_over_drift_with_a_bounded_playback_rate_adjustment() {
        assert_eq!(get_voice_over_playback_rate(2.0, 0.2), Some(2.05));
        assert_eq!(get_voice_over_playback_rate(2.0, 0.8), Some(2.1));
        assert_eq!(get_voice_over_playback_rate(2.0, -0.8), Some(1.9));
    }
}

//! Pure decisions of `usePlayerAudioOutput`
//! (`src/renderer/components/FtShakaVideoPlayer/opentubex/usePlayerAudioOutput.js`),
//! the player's output gains and mono downmix.
//!
//! Caller boundary: the media element and its patched `volume`
//! property, the Web Audio graph, event listeners, and unmount cleanup
//! stay with the caller. There is no JavaScript unit test for this
//! composable, so the tests below follow its rules. Preserved quirks:
//! attenuation stages only turn audio down and scale the element
//! volume, keeping Chromium's playback path; only boost and mono build
//! the Web Audio graph, because an element can never be detached from
//! it again; `volume` keeps reporting the user's volume so controls
//! and saved volumes never see the attenuation.

/// One output gain stage.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GainStage {
    VoiceOver,
    Boost,
    Loudness,
    Background,
}

impl GainStage {
    /// Attenuation stages scale the element volume; boost goes through
    /// Web Audio instead.
    pub fn is_attenuation(self) -> bool {
        matches!(self, Self::VoiceOver | Self::Loudness | Self::Background)
    }
}

/// The four stage gains, all unity by default.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gains {
    pub voice_over: f64,
    pub boost: f64,
    pub loudness: f64,
    pub background: f64,
}

impl Default for Gains {
    fn default() -> Self {
        Self {
            voice_over: 1.0,
            boost: 1.0,
            loudness: 1.0,
            background: 1.0,
        }
    }
}

impl Gains {
    /// Combined attenuation: the product of the attenuation stages,
    /// each clamped to `[0, 1]` so they only turn audio down.
    pub fn attenuation(&self) -> f64 {
        [self.voice_over, self.loudness, self.background]
            .iter()
            .fold(1.0, |product, gain| product * gain.clamp(0.0, 1.0))
    }

    /// Element volume for a user volume under the current attenuation.
    pub fn element_volume(&self, user_volume: f64) -> f64 {
        user_volume * self.attenuation()
    }
}

/// Why a user volume assignment is rejected, mirroring the patched
/// setter's `TypeError` and `IndexSizeError`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VolumeError {
    NonFinite,
    OutOfRange,
}

/// Validates a user volume: finite and within `[0, 1]`.
pub fn validate_volume(volume: f64) -> Result<f64, VolumeError> {
    if !volume.is_finite() {
        Err(VolumeError::NonFinite)
    } else if !(0.0..=1.0).contains(&volume) {
        Err(VolumeError::OutOfRange)
    } else {
        Ok(volume)
    }
}

/// Whether a `volumechange` event is suppressed: user volume and muted
/// state match what was last reported, so the event came from a gain
/// change, not the user.
pub fn suppress_volume_change(
    user_volume: f64,
    muted: bool,
    reported_volume: f64,
    reported_muted: bool,
) -> bool {
    user_volume == reported_volume && muted == reported_muted
}

/// Whether a synthetic `volumechange` must be dispatched after a user
/// volume change: the element volume did not move (a gain mutes it),
/// so no native event fired.
pub fn needs_synthetic_volume_change(
    volume: f64,
    previous_volume: f64,
    element_volume: f64,
    previous_element_volume: f64,
) -> bool {
    volume != previous_volume && element_volume == previous_element_volume
}

/// Whether setting a gain needs the Web Audio graph built: only boost
/// away from unity does.
pub fn gain_needs_graph(stage: GainStage, value: f64, graph_built: bool) -> bool {
    !stage.is_attenuation() && !graph_built && value != 1.0
}

/// Whether enabling mono needs the graph built.
pub fn mono_needs_graph(enabled: bool, graph_built: bool) -> bool {
    enabled && !graph_built
}

/// Mono node's `channelCountMode`: explicit single channel downmixes
/// every input channel into both ears.
pub fn mono_channel_count_mode(mono: bool) -> &'static str {
    if mono {
        "explicit"
    } else {
        "max"
    }
}

/// Boost ramp time constant for `setTargetAtTime`, in seconds.
pub const BOOST_RAMP_SECONDS: f64 = 0.015;

/// Whether a suspended context resumes: the routed video is playing,
/// so an interruption such as a phone call does not leave it silent.
pub fn should_resume(context_suspended: bool, video_paused: Option<bool>) -> bool {
    context_suspended && video_paused == Some(false)
}

/// Whether a running context suspends: the routed video is paused, so
/// it does not keep rendering silence.
pub fn should_suspend(context_running: bool, video_paused: Option<bool>) -> bool {
    context_running && video_paused == Some(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn attenuation_multiplies_clamped_downward_stages() {
        let gains = Gains {
            voice_over: 0.5,
            boost: 2.0,
            loudness: 0.8,
            background: 1.5,
        };
        assert_eq!(gains.attenuation(), 0.4);
        assert_eq!(gains.element_volume(0.5), 0.2);
        assert_eq!(Gains::default().attenuation(), 1.0);
        assert!(GainStage::VoiceOver.is_attenuation());
        assert!(!GainStage::Boost.is_attenuation());
    }

    #[test]
    fn volume_validation_matches_the_patched_setter() {
        assert_eq!(validate_volume(0.0), Ok(0.0));
        assert_eq!(validate_volume(1.0), Ok(1.0));
        assert_eq!(validate_volume(f64::NAN), Err(VolumeError::NonFinite));
        assert_eq!(validate_volume(f64::INFINITY), Err(VolumeError::NonFinite));
        assert_eq!(validate_volume(-0.1), Err(VolumeError::OutOfRange));
        assert_eq!(validate_volume(1.1), Err(VolumeError::OutOfRange));
    }

    #[test]
    fn gain_events_are_suppressed_and_muted_changes_synthesized() {
        assert!(suppress_volume_change(0.5, false, 0.5, false));
        assert!(!suppress_volume_change(0.6, false, 0.5, false));
        assert!(!suppress_volume_change(0.5, true, 0.5, false));
        assert!(needs_synthetic_volume_change(0.6, 0.5, 0.0, 0.0));
        assert!(!needs_synthetic_volume_change(0.5, 0.5, 0.0, 0.0));
        assert!(!needs_synthetic_volume_change(0.6, 0.5, 0.3, 0.25));
    }

    #[test]
    fn only_boost_and_mono_build_the_graph() {
        assert!(gain_needs_graph(GainStage::Boost, 1.5, false));
        assert!(!gain_needs_graph(GainStage::Boost, 1.0, false));
        assert!(!gain_needs_graph(GainStage::Boost, 1.5, true));
        assert!(!gain_needs_graph(GainStage::Loudness, 0.5, false));
        assert!(mono_needs_graph(true, false));
        assert!(!mono_needs_graph(false, false));
        assert_eq!(mono_channel_count_mode(true), "explicit");
        assert_eq!(mono_channel_count_mode(false), "max");
    }

    #[test]
    fn context_follows_playback_state() {
        assert!(should_resume(true, Some(false)));
        assert!(!should_resume(true, Some(true)));
        assert!(!should_resume(true, None));
        assert!(should_suspend(true, Some(true)));
        assert!(!should_suspend(true, Some(false)));
        assert!(!should_suspend(false, Some(true)));
    }
}

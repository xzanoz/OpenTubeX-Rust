//! Port of `src/renderer/helpers/mobileHaptics.js`.
//!
//! Caller boundary: the Vue `watch`, the Capacitor Haptics plugin, and
//! the Android UI bridge stay with the caller, which registers the
//! watch, performs the returned action, and logs the warning below
//! when a feedback promise rejects. The store getters are passed in,
//! as in the original, so that helpers using haptics do not load the
//! store. There is no direct JavaScript unit test for this module; the
//! tests below follow the branches of the source.

/// Console warning when updating the WebView haptic feedback setting
/// fails.
pub const UPDATE_HAPTIC_FEEDBACK_WARNING: &str = "Could not update WebView haptic feedback";

/// Console warning when a haptic feedback call fails.
pub const HAPTIC_FEEDBACK_FAILED_WARNING: &str = "Haptic feedback failed";

/// The store getters haptics reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HapticGetters {
    /// `getHapticFeedback`: whether haptic feedback is on.
    pub haptic_feedback: bool,
    /// `getHapticFeedbackIgnoresSystemSetting`: whether Android
    /// feedback ignores the system setting.
    pub ignores_system_setting: bool,
}

/// The haptic feedback a light touch performs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LightHaptic {
    /// iOS always applies its own system haptics setting, so the
    /// caller runs Capacitor's light impact.
    IosLightImpact,
    /// Android feedback through the native bridge, honoring the
    /// ignore-system-setting preference.
    Android { ignores_system_setting: bool },
}

/// The module's state: the getters once initialized, none before.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MobileHaptics {
    getters: Option<HapticGetters>,
}

impl MobileHaptics {
    pub fn new() -> Self {
        Self::default()
    }

    /// `initializeHapticFeedback`: keeps the getters and, because the
    /// watch is immediate, reports the enabled value the caller pushes
    /// to Android at once. Later changes go through
    /// [`MobileHaptics::on_haptic_feedback_changed`].
    pub fn initialize(&mut self, getters: HapticGetters) -> bool {
        self.getters = Some(getters);
        getters.haptic_feedback
    }

    /// The watch callback: a changed enabled value is pushed to
    /// Android, and the kept getters follow it.
    pub fn on_haptic_feedback_changed(&mut self, enabled: bool) -> bool {
        if let Some(getters) = &mut self.getters {
            getters.haptic_feedback = enabled;
        }
        enabled
    }

    /// `lightHaptic`: nothing outside Capacitor, before
    /// initialization, or while haptic feedback is off; otherwise the
    /// platform's light feedback.
    pub fn light_haptic(&self, is_capacitor: bool, is_ios: bool) -> Option<LightHaptic> {
        let getters = self.getters?;
        if !is_capacitor || !getters.haptic_feedback {
            return None;
        }
        if is_ios {
            Some(LightHaptic::IosLightImpact)
        } else {
            Some(LightHaptic::Android {
                ignores_system_setting: getters.ignores_system_setting,
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn initialized(haptic_feedback: bool, ignores_system_setting: bool) -> MobileHaptics {
        let mut haptics = MobileHaptics::new();
        let pushed = haptics.initialize(HapticGetters {
            haptic_feedback,
            ignores_system_setting,
        });
        assert_eq!(pushed, haptic_feedback);
        haptics
    }

    #[test]
    fn nothing_happens_before_initialization_or_outside_capacitor() {
        let haptics = MobileHaptics::new();
        assert_eq!(haptics.light_haptic(true, true), None);
        assert_eq!(haptics.light_haptic(true, false), None);
        let haptics = initialized(true, false);
        assert_eq!(haptics.light_haptic(false, true), None);
        assert_eq!(haptics.light_haptic(false, false), None);
    }

    #[test]
    fn disabled_feedback_stays_silent_on_both_platforms() {
        let haptics = initialized(false, true);
        assert_eq!(haptics.light_haptic(true, true), None);
        assert_eq!(haptics.light_haptic(true, false), None);
    }

    #[test]
    fn ios_impacts_and_android_honors_the_ignore_setting() {
        assert_eq!(
            initialized(true, true).light_haptic(true, true),
            Some(LightHaptic::IosLightImpact)
        );
        assert_eq!(
            initialized(true, true).light_haptic(true, false),
            Some(LightHaptic::Android {
                ignores_system_setting: true
            })
        );
        assert_eq!(
            initialized(true, false).light_haptic(true, false),
            Some(LightHaptic::Android {
                ignores_system_setting: false
            })
        );
    }

    #[test]
    fn changes_push_to_android_and_gate_later_feedback() {
        let mut haptics = initialized(true, false);
        assert!(!haptics.on_haptic_feedback_changed(false));
        assert_eq!(haptics.light_haptic(true, false), None);
        assert!(haptics.on_haptic_feedback_changed(true));
        assert_eq!(
            haptics.light_haptic(true, false),
            Some(LightHaptic::Android {
                ignores_system_setting: false
            })
        );
    }
}

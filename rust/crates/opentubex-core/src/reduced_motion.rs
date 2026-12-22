//! Reduced motion preference, ported from
//! `src/renderer/helpers/reducedMotion.js`.
//!
//! Caller boundary: the caller owns `window.matchMedia('(prefers-
//! reduced-motion: reduce)')`, its `change` listener, and writing
//! `document.documentElement.dataset.reducedMotion`. It passes the
//! media query's current `matches` in and applies the dataset value
//! this module returns, both at startup and on every change, exactly
//! where the JavaScript calls `applyReducedMotionPreference`. No
//! JavaScript unit test covers this file, so the tests below cover the
//! branches of the source directly.

/// The stored preference, as the JavaScript string holds it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ReducedMotionPreference {
    #[default]
    System,
    On,
    Off,
}

impl ReducedMotionPreference {
    /// `setReducedMotionPreference`: anything outside
    /// `'system' | 'on' | 'off'` becomes `'system'`.
    pub fn from_setting(value: &str) -> Self {
        match value {
            "on" => Self::On,
            "off" => Self::Off,
            _ => Self::System,
        }
    }
}

/// Whether motion is reduced for this preference and the system media
/// query's current state.
pub fn is_reduced_motion(preference: ReducedMotionPreference, system_matches: bool) -> bool {
    preference == ReducedMotionPreference::On
        || (preference == ReducedMotionPreference::System && system_matches)
}

/// The `data-reduced-motion` value the JavaScript writes to the root
/// element.
pub fn reduced_motion_dataset_value(
    preference: ReducedMotionPreference,
    system_matches: bool,
) -> &'static str {
    if is_reduced_motion(preference, system_matches) {
        "reduce"
    } else {
        "no-preference"
    }
}

/// `isReducedMotionEnabled`: reads the dataset value back, so only the
/// exact `'reduce'` the writer produced counts.
pub fn is_reduced_motion_enabled(dataset_value: Option<&str>) -> bool {
    dataset_value == Some("reduce")
}

/// The module-level `preference` variable: starts at `'system'`, and
/// every set re-applies, so `set` returns the dataset value to write.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ReducedMotion {
    preference: ReducedMotionPreference,
}

impl ReducedMotion {
    pub fn preference(&self) -> ReducedMotionPreference {
        self.preference
    }

    /// The dataset value for the current preference, for startup and
    /// for media-query changes.
    pub fn dataset_value(&self, system_matches: bool) -> &'static str {
        reduced_motion_dataset_value(self.preference, system_matches)
    }

    /// `setReducedMotionPreference(value)` plus its re-apply: returns
    /// the dataset value to write.
    pub fn set(&mut self, value: &str, system_matches: bool) -> &'static str {
        self.preference = ReducedMotionPreference::from_setting(value);
        self.dataset_value(system_matches)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preference_normalizes_unknown_values_to_system() {
        assert_eq!(
            ReducedMotionPreference::from_setting("system"),
            ReducedMotionPreference::System
        );
        assert_eq!(
            ReducedMotionPreference::from_setting("on"),
            ReducedMotionPreference::On
        );
        assert_eq!(
            ReducedMotionPreference::from_setting("off"),
            ReducedMotionPreference::Off
        );
        for value in ["", "ON", "reduce", "no-preference"] {
            assert_eq!(
                ReducedMotionPreference::from_setting(value),
                ReducedMotionPreference::System,
                "{value}"
            );
        }
    }

    #[test]
    fn dataset_value_follows_preference_and_system() {
        use ReducedMotionPreference::{Off, On, System};
        assert_eq!(reduced_motion_dataset_value(On, false), "reduce");
        assert_eq!(reduced_motion_dataset_value(On, true), "reduce");
        assert_eq!(reduced_motion_dataset_value(Off, true), "no-preference");
        assert_eq!(reduced_motion_dataset_value(Off, false), "no-preference");
        assert_eq!(reduced_motion_dataset_value(System, true), "reduce");
        assert_eq!(reduced_motion_dataset_value(System, false), "no-preference");
    }

    #[test]
    fn enabled_reads_only_the_exact_reduce_value() {
        assert!(is_reduced_motion_enabled(Some("reduce")));
        assert!(!is_reduced_motion_enabled(Some("no-preference")));
        assert!(!is_reduced_motion_enabled(Some("")));
        assert!(!is_reduced_motion_enabled(None));
    }

    #[test]
    fn state_starts_at_system_and_set_reapplies() {
        let mut motion = ReducedMotion::default();
        assert_eq!(motion.preference(), ReducedMotionPreference::System);
        assert_eq!(motion.dataset_value(true), "reduce");
        assert_eq!(motion.set("off", true), "no-preference");
        assert_eq!(motion.set("bogus", true), "reduce");
        assert_eq!(motion.preference(), ReducedMotionPreference::System);
        assert_eq!(motion.set("on", false), "reduce");
    }
}

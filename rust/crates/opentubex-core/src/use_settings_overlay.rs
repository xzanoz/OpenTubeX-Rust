//! Port of `src/renderer/composables/useSettingsOverlay.js`.
//!
//! Caller boundary: Vue's `inject`, the mount hook, the synchronous
//! watcher, and the dismiss callback itself stay with the caller.
//! This module owns the active state and the dismiss decision:
//! settings-owned overlays dismiss when their window closes or locks.
//! There is no JavaScript unit test for this module; the tests below
//! cover the branches of the source function.

/// The settings window's active flag as one overlay sees it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SettingsOverlay {
    active: bool,
}

impl SettingsOverlay {
    /// `inject(settingsSubpageKey, null)?.isActive ?? ref(true)`:
    /// without a settings window the overlay is always active. The
    /// caller passes the injected window's current value, or `None`
    /// when there is no window.
    pub fn new(injected_active: Option<bool>) -> Self {
        Self {
            active: injected_active.unwrap_or(true),
        }
    }

    pub fn is_active(&self) -> bool {
        self.active
    }

    /// `onMounted`: dismiss when the window is already inactive.
    pub fn on_mount(&self) -> bool {
        !self.active
    }

    /// The watcher, which the caller runs with `flush: 'sync'`:
    /// dismiss as soon as the window becomes inactive, never on
    /// becoming active.
    pub fn on_active_change(&mut self, active: bool) -> bool {
        self.active = active;
        !active
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn without_a_settings_window_the_overlay_stays_active() {
        let mut overlay = SettingsOverlay::new(None);
        assert!(overlay.is_active());
        assert!(!overlay.on_mount());
        assert!(!overlay.on_active_change(true));
    }

    #[test]
    fn mounting_in_an_inactive_window_dismisses_at_once() {
        let overlay = SettingsOverlay::new(Some(false));
        assert!(!overlay.is_active());
        assert!(overlay.on_mount());
    }

    #[test]
    fn closing_or_locking_the_window_dismisses_the_overlay() {
        let mut overlay = SettingsOverlay::new(Some(true));
        assert!(!overlay.on_mount());
        assert!(overlay.on_active_change(false));
        assert!(!overlay.is_active());
        // Reopening does not dismiss; closing again does.
        assert!(!overlay.on_active_change(true));
        assert!(overlay.on_active_change(false));
    }
}

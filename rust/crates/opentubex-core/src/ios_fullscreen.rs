//! iOS fullscreen, ported from
//! `src/renderer/helpers/player/iosFullscreen.js`.
//! The unit tests below mirror `tests/unit/ios-fullscreen.test.mjs`.
//!
//! WebKit element fullscreen dismisses on dock scrolling and keyboard
//! focus, so the app's full-window presentation is used while preserving
//! Shaka's controls. Shaka's rotation handler calls its compiled document
//! fullscreen entry directly, so Shaka's rotation option stays off and
//! rotation is handled here. There is no DOM here: while bound, the
//! caller installs these answers as the controls' `isFullScreenSupported`,
//! `isFullScreenEnabled` and `toggleFullScreen` (and every alias of the
//! original methods), feeds orientation changes in, and applies the
//! `setEnabled` value each call returns, if any.

/// Whether the fullscreen overrides and the orientation listener are
/// bound.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct IosFullscreen {
    bound: bool,
}

impl IosFullscreen {
    pub fn new() -> Self {
        Self { bound: false }
    }

    /// Bind the overrides and the orientation listener.
    pub fn bind(&mut self) {
        self.bound = true;
    }

    /// Remove the orientation listener and restore Shaka's methods (the
    /// cleanup function the bind call returns).
    pub fn cleanup(&mut self) {
        self.bound = false;
    }

    pub fn is_bound(&self) -> bool {
        self.bound
    }

    /// `isFullScreenSupported`: always true while bound, so swipes, dock
    /// scrolling and keyboard input stay app-owned instead of asking
    /// WebKit for element fullscreen.
    pub fn is_full_screen_supported(&self) -> bool {
        self.bound
    }

    /// `toggleFullScreen` (and its compiled alias): the value to pass to
    /// `setEnabled`, or `None` once restored, when Shaka's own method
    /// runs again.
    pub fn toggle_full_screen(&self, is_enabled: bool) -> Option<bool> {
        self.bound.then_some(!is_enabled)
    }

    /// One orientation `change`: the value to pass to `setEnabled` when
    /// rotation may toggle the app full window, or `None` when rotation
    /// is not allowed or the orientation already matches. The caller
    /// only calls this while an orientation object exists, as the
    /// JavaScript listener is only added then.
    pub fn orientation_change(
        &self,
        orientation_type: &str,
        is_enabled: bool,
        can_rotate: bool,
    ) -> Option<bool> {
        if !self.bound || !can_rotate {
            return None;
        }
        let landscape = orientation_type.contains("landscape");
        (landscape != is_enabled).then_some(landscape)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fullscreen_stays_app_owned_for_swipes_dock_scrolling_and_keyboard_input() {
        let mut fullscreen = IosFullscreen::new();
        fullscreen.bind();
        let mut enabled = false;
        assert!(fullscreen.is_full_screen_supported());
        for _ in 0..3 {
            // The compiled alias and the named method are the same toggle.
            enabled = fullscreen.toggle_full_screen(enabled).unwrap();
            assert!(enabled);
            // Browser focus/fullscreen events cannot change the app's
            // presentation: `isFullScreenEnabled` reads `enabled` itself.
            enabled = fullscreen.toggle_full_screen(enabled).unwrap();
            assert!(!enabled);
        }
        fullscreen.cleanup();
        // Restored: Shaka's own methods run again, so no override answers.
        assert!(!fullscreen.is_full_screen_supported());
        assert_eq!(fullscreen.toggle_full_screen(enabled), None);
    }

    #[test]
    fn rotation_toggles_the_app_full_window_instead_of_webkit_fullscreen() {
        let mut fullscreen = IosFullscreen::new();
        fullscreen.bind();
        let mut enabled = false;
        let mut can_rotate = true;
        fn rotate(
            fullscreen: &IosFullscreen,
            orientation_type: &str,
            enabled: &mut bool,
            can_rotate: bool,
        ) {
            if let Some(value) =
                fullscreen.orientation_change(orientation_type, *enabled, can_rotate)
            {
                *enabled = value;
            }
        }
        rotate(&fullscreen, "landscape-primary", &mut enabled, can_rotate);
        assert!(enabled);
        rotate(&fullscreen, "portrait-primary", &mut enabled, can_rotate);
        assert!(!enabled);
        can_rotate = false;
        rotate(&fullscreen, "landscape-secondary", &mut enabled, can_rotate);
        assert!(!enabled);
        can_rotate = true;
        fullscreen.cleanup();
        rotate(&fullscreen, "landscape-primary", &mut enabled, can_rotate);
        assert!(!enabled);
    }

    #[test]
    fn an_orientation_that_already_matches_changes_nothing() {
        let mut fullscreen = IosFullscreen::new();
        fullscreen.bind();
        assert_eq!(
            fullscreen.orientation_change("landscape-primary", true, true),
            None
        );
        assert_eq!(
            fullscreen.orientation_change("portrait-secondary", false, true),
            None
        );
    }
}

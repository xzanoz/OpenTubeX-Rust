//! Port of the fullscreen-brightness lifecycle: `isAppHidden`
//! (`src/renderer/helpers/appVisibility.js`), `setFullscreenBrightness`
//! and `reset` (`src/renderer/helpers/mobilePlayerAdjustments.js`), and
//! the `mobileFullscreenBrightnessActive` / reset-preserve watchers in
//! `src/renderer/components/FtShakaVideoPlayer/FtShakaVideoPlayer.vue`.
//! The unit tests below mirror
//! `tests/unit/mobile-player-adjustment-lifecycle.test.mjs`.
//!
//! Caller boundary: native brightness reads/writes and Vue reactivity stay
//! with the caller; this is the state those calls follow. A write is
//! returned as the value to write, `None` for no write.

/// `isAppHidden`: Android may keep Chromium active while its window is
/// hidden, so the native visibility wins over `document.hidden`.
pub fn is_app_hidden(android_visible: Option<bool>, document_hidden: bool) -> bool {
    match android_visible {
        None => document_hidden,
        Some(visible) => !visible,
    }
}

/// `mobileFullscreenBrightnessActive`.
#[derive(Clone, Copy, Debug, Default)]
pub struct BrightnessGate {
    pub is_capacitor: bool,
    pub is_active_tab: bool,
    pub scroll_mini_player_active: bool,
    /// `mobileAdjustmentsVisible`, i.e. `!isAppHidden()`.
    pub adjustments_visible: bool,
    pub is_fullscreen: bool,
    pub fullscreen_brightness_setting: bool,
}

pub fn fullscreen_brightness_active(gate: &BrightnessGate) -> bool {
    gate.is_capacitor
        && gate.is_active_tab
        && !gate.scroll_mini_player_active
        && gate.adjustments_visible
        && gate.is_fullscreen
        && gate.fullscreen_brightness_setting
}

/// Whether a reset preserves the current gesture: revealing retained Watch
/// during an upward drag must not cancel the gesture that caused it, and a
/// committed close survives visibility changes for the same video.
/// Changing the video cancels the pending close.
#[derive(Clone, Copy, Debug, Default)]
pub struct ResetContext {
    pub same_video: bool,
    pub mini_player_dragging: bool,
    pub is_active_tab: bool,
    pub visible: bool,
    pub previous_visible: bool,
    pub dismiss_settling: bool,
}

pub fn reset_preserves_gesture(context: &ResetContext) -> bool {
    context.same_video
        && ((context.mini_player_dragging && context.is_active_tab && context.visible)
            || (context.dismiss_settling && context.visible != context.previous_visible))
}

/// The brightness bookkeeping of `createMobilePlayerAdjustments`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BrightnessState {
    pub original: Option<f64>,
    pub fullscreen_saved: Option<f64>,
}

impl BrightnessState {
    /// `setFullscreenBrightness`: enabling reads the current level (the
    /// caller passes it as `read`), remembers it once, and writes full
    /// brightness; disabling writes the remembered level back once.
    pub fn set_fullscreen(&mut self, enabled: bool, read: f64) -> Option<f64> {
        if enabled {
            if self.original.is_none() {
                self.original = Some(read);
            }
            if self.fullscreen_saved.is_none() {
                self.fullscreen_saved = Some(read);
            }
            Some(1.0)
        } else {
            self.fullscreen_saved.take()
        }
    }

    /// `reset`: writes the original level back and forgets both.
    pub fn reset(&mut self) -> Option<f64> {
        self.fullscreen_saved = None;
        self.original.take()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fullscreen_brightness_follows_android_visibility() {
        // Chromium remains visible throughout; Android visibility drives it.
        let document_hidden = false;
        let mut brightness = 0.3;
        let mut state = BrightnessState::default();
        let gate = |android_visible: bool, is_fullscreen: bool| BrightnessGate {
            is_capacitor: true,
            is_active_tab: true,
            adjustments_visible: !is_app_hidden(Some(android_visible), document_hidden),
            is_fullscreen,
            fullscreen_brightness_setting: true,
            ..Default::default()
        };
        let apply = |state: &mut BrightnessState, brightness: &mut f64, gate: &BrightnessGate| {
            if let Some(write) =
                state.set_fullscreen(fullscreen_brightness_active(gate), *brightness)
            {
                *brightness = write;
            }
        };

        apply(&mut state, &mut brightness, &gate(true, true));
        assert_eq!(brightness, 1.0);

        // Home restores brightness even when Chromium is still visible
        assert!(!document_hidden);
        apply(&mut state, &mut brightness, &gate(false, true));
        assert_eq!(brightness, 0.3);

        // Returning to fullscreen reapplies the preference
        apply(&mut state, &mut brightness, &gate(true, true));
        assert_eq!(brightness, 1.0);
    }

    #[test]
    fn hiding_preserves_a_committed_dismissal_but_a_new_video_cancels_it() {
        let settling = ResetContext {
            same_video: true,
            dismiss_settling: true,
            visible: false,
            previous_visible: true,
            ..Default::default()
        };
        assert!(reset_preserves_gesture(&settling));
        // Returning preserves the same pending close
        assert!(reset_preserves_gesture(&ResetContext {
            visible: true,
            previous_visible: false,
            ..settling
        }));
        // Changing video cancels the pending close
        assert!(!reset_preserves_gesture(&ResetContext {
            same_video: false,
            ..settling
        }));
    }
}

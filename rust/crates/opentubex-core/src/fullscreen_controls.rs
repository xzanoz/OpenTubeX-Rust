//! The fullscreen swipe controls behavior of
//! `tests/android/fullscreen-controls.test.mjs`, over the player in
//! `src/renderer/components/FtShakaVideoPlayer/FtShakaVideoPlayer.vue`
//! (which exposes the setting as `data-playing-interface-hide-delay`).
//!
//! Caller boundary: touch events, the Shaka controls container and its
//! `shown` attribute, the idle timer, and entering or leaving real
//! fullscreen stay with the caller. This module owns the decisions the
//! test pins down: which hide delay a touch schedules, how surface taps
//! toggle the controls, and that fullscreen swipes never toggle
//! playback.

/// Shaka's inline idle delay. The swipe into fullscreen must schedule
/// the configured fullscreen delay instead of merely restarting a timer
/// with this default.
pub const INLINE_HIDE_DELAY_MS: u64 = 3_000;

/// The hide delay a touch schedules, in milliseconds: the
/// `PlayingInterfaceHideDelay` setting (in seconds) in fullscreen, the
/// inline default outside it.
pub fn hide_delay_ms(fullscreen: bool, playing_interface_hide_delay_seconds: u64) -> u64 {
    if fullscreen {
        playing_interface_hide_delay_seconds * 1_000
    } else {
        INLINE_HIDE_DELAY_MS
    }
}

/// What the caller does after an event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ControlsAction {
    /// Nothing changes.
    None,
    /// Enter fullscreen, show the controls, and schedule their hide
    /// after this many milliseconds.
    EnterFullscreen { hide_after_ms: u64 },
    /// Leave fullscreen. Playback is untouched.
    ExitFullscreen,
    /// Show the controls and schedule their hide after this many
    /// milliseconds.
    ShowControls { hide_after_ms: u64 },
    /// Hide the controls now (a tap while they are shown).
    HideControls,
    /// The idle delay elapsed: hide the controls.
    AutoHideControls,
}

/// The controls state the test drives: fullscreen or not, shown or not,
/// and the configured fullscreen hide delay in seconds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FullscreenControls {
    fullscreen: bool,
    shown: bool,
    hide_delay_seconds: u64,
}

impl FullscreenControls {
    /// Inline, controls hidden, with the `PlayingInterfaceHideDelay`
    /// setting the caller read from the store.
    pub fn new(playing_interface_hide_delay_seconds: u64) -> Self {
        Self {
            fullscreen: false,
            shown: false,
            hide_delay_seconds: playing_interface_hide_delay_seconds,
        }
    }

    pub fn is_fullscreen(&self) -> bool {
        self.fullscreen
    }

    /// Whether the controls container carries `shown="true"`.
    pub fn controls_shown(&self) -> bool {
        self.shown
    }

    /// The `data-playing-interface-hide-delay` value: the setting, in
    /// seconds, as the player renders it.
    pub fn hide_delay_attribute(&self) -> String {
        self.hide_delay_seconds.to_string()
    }

    /// An upward swipe on the player surface, with
    /// `EnableMobileFullscreenSwipe` as `swipe_enabled`: enters
    /// fullscreen and shows the controls, whose hide is scheduled with
    /// the fullscreen delay from the swipe's touchend. Already
    /// fullscreen, or the setting off, changes nothing.
    pub fn on_swipe_up(&mut self, swipe_enabled: bool) -> ControlsAction {
        if !swipe_enabled || self.fullscreen {
            return ControlsAction::None;
        }
        self.fullscreen = true;
        self.shown = true;
        ControlsAction::EnterFullscreen {
            hide_after_ms: hide_delay_ms(true, self.hide_delay_seconds),
        }
    }

    /// A downward swipe: leaves fullscreen without toggling playback.
    pub fn on_swipe_down(&mut self, swipe_enabled: bool) -> ControlsAction {
        if !swipe_enabled || !self.fullscreen {
            return ControlsAction::None;
        }
        self.fullscreen = false;
        self.shown = false;
        ControlsAction::ExitFullscreen
    }

    /// A surface tap: reveals hidden controls once (scheduling their
    /// auto-hide), and hides shown controls immediately. Either way the
    /// controls can still auto-hide after the next reveal.
    pub fn on_surface_tap(&mut self) -> ControlsAction {
        if self.shown {
            self.shown = false;
            ControlsAction::HideControls
        } else {
            self.shown = true;
            ControlsAction::ShowControls {
                hide_after_ms: hide_delay_ms(self.fullscreen, self.hide_delay_seconds),
            }
        }
    }

    /// The idle timer fired: the controls hide, button panel and seek
    /// bar with them.
    pub fn on_idle_timeout(&mut self) -> ControlsAction {
        if self.shown {
            self.shown = false;
            ControlsAction::AutoHideControls
        } else {
            ControlsAction::None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // The Android test's settings: fullscreen swipe on, hide delay 5 s.
    fn controls() -> FullscreenControls {
        FullscreenControls::new(5)
    }

    #[test]
    fn swipe_up_enters_fullscreen_with_the_configured_hide_delay() {
        let mut controls = controls();
        assert!(!controls.is_fullscreen() && !controls.controls_shown());
        // The swipe's touchend must schedule the 5 s hide, not the 3 s
        // inline default.
        assert_eq!(
            controls.on_swipe_up(true),
            ControlsAction::EnterFullscreen {
                hide_after_ms: 5_000
            }
        );
        assert!(controls.is_fullscreen() && controls.controls_shown());
        assert_eq!(controls.hide_delay_attribute(), "5");
        // Then the idle delay hides them.
        assert_eq!(controls.on_idle_timeout(), ControlsAction::AutoHideControls);
        assert!(!controls.controls_shown());
    }

    #[test]
    fn surface_taps_reveal_once_hide_and_still_auto_hide() {
        let mut controls = controls();
        controls.on_swipe_up(true);
        controls.on_idle_timeout();

        // A fresh tap reveals the controls...
        assert_eq!(
            controls.on_surface_tap(),
            ControlsAction::ShowControls {
                hide_after_ms: 5_000
            }
        );
        assert!(controls.controls_shown());
        // ...the next tap hides them at once...
        assert_eq!(controls.on_surface_tap(), ControlsAction::HideControls);
        assert!(!controls.controls_shown());
        // ...and a reveal after that still allows them to auto-hide.
        assert_eq!(
            controls.on_surface_tap(),
            ControlsAction::ShowControls {
                hide_after_ms: 5_000
            }
        );
        assert_eq!(controls.on_idle_timeout(), ControlsAction::AutoHideControls);
        assert!(!controls.controls_shown());
    }

    #[test]
    fn swipe_down_leaves_fullscreen_without_touching_playback() {
        let mut controls = controls();
        controls.on_swipe_up(true);
        controls.on_idle_timeout();
        assert_eq!(controls.on_swipe_down(true), ControlsAction::ExitFullscreen);
        assert!(!controls.is_fullscreen());
        // No playback state lives here to toggle: the action carries
        // nothing but the fullscreen exit.
    }

    #[test]
    fn inline_taps_use_the_default_delay_and_disabled_swipes_do_nothing() {
        let mut controls = controls();
        assert_eq!(controls.on_swipe_up(false), ControlsAction::None);
        assert!(!controls.is_fullscreen());
        assert_eq!(
            controls.on_surface_tap(),
            ControlsAction::ShowControls {
                hide_after_ms: INLINE_HIDE_DELAY_MS
            }
        );
        assert_eq!(hide_delay_ms(false, 5), 3_000);
        assert_eq!(hide_delay_ms(true, 5), 5_000);
        // Swiping the wrong way for the current state is a no-op.
        assert_eq!(controls.on_swipe_down(true), ControlsAction::None);
        controls.on_swipe_up(true);
        assert_eq!(controls.on_swipe_up(true), ControlsAction::None);
    }
}

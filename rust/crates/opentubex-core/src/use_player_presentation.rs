//! Port of `src/renderer/components/FtShakaVideoPlayer/opentubex/usePlayerPresentation.js`.
//! There is no JS unit test for this module; the tests below cover the
//! branches of the source predicates.
//!
//! Caller boundary: the Vue refs arrive as plain booleans the caller
//! keeps current, and Shaka's live fullscreen answer arrives as
//! `Option<bool>` (`None` for a missing UI, controls, or method, which
//! the source's optional chaining plus `Boolean(...)` turns into
//! `false`). Reactivity stays with the caller.

/// Whether the player is shown fullscreen or full window.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PlayerPresentation {
    /// Native fullscreen, as of the last fullscreen change the player
    /// handled.
    pub is_fullscreen: bool,
    pub full_window_enabled: bool,
    /// Android's fullscreen host covers the page in document
    /// fullscreen, and after leaving it until the device has rotated
    /// back.
    pub android_fullscreen_host_active: bool,
}

impl PlayerPresentation {
    /// The reactive counterpart of
    /// [`PlayerPresentation::is_fullscreen_or_full_window`]: it follows
    /// the handled fullscreen state instead of asking Shaka.
    pub fn fullscreen_or_full_window(&self) -> bool {
        self.is_fullscreen || self.full_window_enabled
    }

    /// Android's fullscreen host keeps the full-window layout while it
    /// covers the page.
    pub fn full_window_layout(&self) -> bool {
        self.full_window_enabled || self.android_fullscreen_host_active
    }

    /// Shaka knows about a fullscreen change before the player has
    /// handled its `fullscreenchange` event, so this asks Shaka: the
    /// caller passes `getUi()?.getControls?.()?.isFullScreenEnabled?.()`.
    pub fn is_native_fullscreen_active(shaka_answer: Option<bool>) -> bool {
        shaka_answer.unwrap_or(false)
    }

    /// Whether the panels open in the player's docks rather than
    /// beside it.
    pub fn is_fullscreen_or_full_window(&self, shaka_answer: Option<bool>) -> bool {
        Self::is_native_fullscreen_active(shaka_answer) || self.full_window_enabled
    }

    /// Whether the player covers the screen, also while Android's
    /// fullscreen host stays after leaving fullscreen, which keeps the
    /// controls lock usable during the rotation back.
    pub fn is_player_fullscreen_or_full_window(&self, shaka_answer: Option<bool>) -> bool {
        self.is_fullscreen_or_full_window(shaka_answer) || self.android_fullscreen_host_active
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_all_off() {
        let presentation = PlayerPresentation::default();
        assert!(!presentation.fullscreen_or_full_window());
        assert!(!presentation.full_window_layout());
        assert!(!presentation.is_fullscreen_or_full_window(None));
        assert!(!presentation.is_player_fullscreen_or_full_window(None));
    }

    #[test]
    fn handled_fullscreen_only_counts_for_the_reactive_predicate() {
        let presentation = PlayerPresentation {
            is_fullscreen: true,
            ..PlayerPresentation::default()
        };
        assert!(presentation.fullscreen_or_full_window());
        // The live predicates ask Shaka, not the handled state.
        assert!(!presentation.is_fullscreen_or_full_window(Some(false)));
        assert!(presentation.is_fullscreen_or_full_window(Some(true)));
    }

    #[test]
    fn full_window_counts_everywhere() {
        let presentation = PlayerPresentation {
            full_window_enabled: true,
            ..PlayerPresentation::default()
        };
        assert!(presentation.fullscreen_or_full_window());
        assert!(presentation.full_window_layout());
        assert!(presentation.is_fullscreen_or_full_window(None));
        assert!(presentation.is_player_fullscreen_or_full_window(None));
    }

    #[test]
    fn android_host_keeps_layout_and_coverage_but_not_docks() {
        let presentation = PlayerPresentation {
            android_fullscreen_host_active: true,
            ..PlayerPresentation::default()
        };
        assert!(!presentation.fullscreen_or_full_window());
        assert!(presentation.full_window_layout());
        assert!(!presentation.is_fullscreen_or_full_window(Some(false)));
        assert!(presentation.is_player_fullscreen_or_full_window(Some(false)));
    }

    #[test]
    fn missing_shaka_chain_is_not_fullscreen() {
        assert!(!PlayerPresentation::is_native_fullscreen_active(None));
        assert!(!PlayerPresentation::is_native_fullscreen_active(Some(
            false
        )));
        assert!(PlayerPresentation::is_native_fullscreen_active(Some(true)));
    }
}

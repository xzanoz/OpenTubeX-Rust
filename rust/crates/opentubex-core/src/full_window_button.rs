//! Port of
//! `src/renderer/components/FtShakaVideoPlayer/player-components/FullWindowButton.js`.
//! There is no JS unit test for this module; the tests below cover
//! the branches of the source.
//!
//! Caller boundary: Shaka Player stays in the thin JS bridge, so the
//! caller owns the button, label, icon, and menu-switch DOM, the
//! click and `setFullWindow` event listeners, and resolving the
//! label keys through i18n (including the keyboard-shortcut template
//! `addKeyboardShortcutToActionTitle` applies). This module keeps
//! the state and what each state presents.

/// The button's classes.
pub const BUTTON_CLASSES: [&str; 2] = ["full-window-button", "shaka-tooltip"];

/// The label's classes; the label only shows in the overflow menu.
pub const LABEL_CLASSES: [&str; 3] = [
    "shaka-overflow-button-label",
    "shaka-overflow-menu-only",
    "shaka-simple-overflow-button-label-inline",
];

/// The class of the span showing the current ON/OFF state.
pub const CURRENT_STATE_CLASS: &str = "shaka-current-selection-span";

/// The class that hides the button while a submenu is open.
pub const HIDDEN_CLASS: &str = "shaka-hidden";

/// The keyboard shortcut shown in the label
/// (`KeyboardShortcuts.VIDEO_PLAYER.GENERAL.FULLWINDOW`).
pub const FULL_WINDOW_SHORTCUT: &str = "s";

/// `PlayerIcons.OPEN_IN_FULL_FILLED`, shown while full window is off.
pub const OPEN_IN_FULL_ICON_PATH: &str = "M160-120q-17 0-28.5-11.5T120-160v-240q0-17 11.5-28.5T160-440q17 0 28.5 11.5T200-400v144l504-504H560q-17 0-28.5-11.5T520-800q0-17 11.5-28.5T560-840h240q17 0 28.5 11.5T840-800v240q0 17-11.5 28.5T800-520q-17 0-28.5-11.5T760-560v-144L256-200h144q17 0 28.5-11.5T440-160q0 17-11.5 28.5T400-120H160Z";

/// `PlayerIcons.CLOSE_FULLSCREEN_FILLED`, shown while full window
/// is on.
pub const CLOSE_FULLSCREEN_ICON_PATH: &str = "M400-344 164-108q-11 11-28 11t-28-11q-11-11-11-28t11-28l236-236H200q-17 0-28.5-11.5T160-440q0-17 11.5-28.5T200-480h240q17 0 28.5 11.5T480-440v240q0 17-11.5 28.5T440-160q-17 0-28.5-11.5T400-200v-144Zm216-216h144q17 0 28.5 11.5T800-520q0 17-11.5-28.5T760-480H520q-17 0-28.5-11.5T480-520v-240q0-17 11.5-28.5T520-800q17 0 28.5 11.5T560-760v144l236-236q11-11 28-11t28 11q11 11 11 28t-11 28L616-560Z";

/// The full-window button's state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FullWindowButton {
    full_window_enabled: bool,
    sub_menu_opened: bool,
}

/// What one state presents; the caller resolves the keys and applies
/// the values to the DOM.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FullWindowPresentation {
    /// The icon path to show.
    pub icon_path: &'static str,
    /// Shaka's localization key for the current state, `ON` or `OFF`.
    pub current_state_key: &'static str,
    /// The i18n key of the action label, which is also the button's
    /// aria label before the shortcut is appended.
    pub label_key: &'static str,
    /// The shortcut appended to the label.
    pub shortcut: &'static str,
    /// The button's `ariaPressed` value.
    pub aria_pressed: &'static str,
    /// Whether the button is hidden because a submenu is open
    /// (`checkAvailability`).
    pub hidden: bool,
}

impl FullWindowButton {
    pub fn new(full_window_enabled: bool) -> Self {
        Self {
            full_window_enabled,
            sub_menu_opened: false,
        }
    }

    pub fn full_window_enabled(&self) -> bool {
        self.full_window_enabled
    }

    /// A click asks for the opposite state: the `detail` of the
    /// `setFullWindow` event the caller dispatches. The state itself
    /// only changes when that event comes back.
    pub fn click_detail(&self) -> bool {
        !self.full_window_enabled
    }

    /// A `setFullWindow` event: adopt its detail and close any open
    /// submenu, then the caller refreshes the strings and
    /// availability from `presentation`.
    pub fn on_set_full_window(&mut self, enabled: bool) {
        self.full_window_enabled = enabled;
        self.sub_menu_opened = false;
    }

    /// Shaka sets this while the overflow submenu is open.
    pub fn set_sub_menu_opened(&mut self, opened: bool) {
        self.sub_menu_opened = opened;
    }

    pub fn presentation(&self) -> FullWindowPresentation {
        if self.full_window_enabled {
            FullWindowPresentation {
                icon_path: CLOSE_FULLSCREEN_ICON_PATH,
                current_state_key: "ON",
                label_key: "Video.Player.Exit Full Window",
                shortcut: FULL_WINDOW_SHORTCUT,
                aria_pressed: "true",
                hidden: self.sub_menu_opened,
            }
        } else {
            FullWindowPresentation {
                icon_path: OPEN_IN_FULL_ICON_PATH,
                current_state_key: "OFF",
                label_key: "Video.Player.Full Window",
                shortcut: FULL_WINDOW_SHORTCUT,
                aria_pressed: "false",
                hidden: self.sub_menu_opened,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn off_state_offers_full_window() {
        let button = FullWindowButton::new(false);
        let shown = button.presentation();
        assert_eq!(shown.icon_path, OPEN_IN_FULL_ICON_PATH);
        assert_eq!(shown.current_state_key, "OFF");
        assert_eq!(shown.label_key, "Video.Player.Full Window");
        assert_eq!(shown.shortcut, "s");
        assert_eq!(shown.aria_pressed, "false");
        assert!(!shown.hidden);
        assert!(button.click_detail());
        // The click alone does not flip the state.
        assert!(!button.full_window_enabled());
    }

    #[test]
    fn on_state_offers_leaving_full_window() {
        let button = FullWindowButton::new(true);
        let shown = button.presentation();
        assert_eq!(shown.icon_path, CLOSE_FULLSCREEN_ICON_PATH);
        assert_eq!(shown.current_state_key, "ON");
        assert_eq!(shown.label_key, "Video.Player.Exit Full Window");
        assert_eq!(shown.aria_pressed, "true");
        assert!(!button.click_detail());
    }

    #[test]
    fn set_full_window_event_adopts_the_detail_and_closes_the_submenu() {
        let mut button = FullWindowButton::new(false);
        button.set_sub_menu_opened(true);
        assert!(button.presentation().hidden);
        button.on_set_full_window(true);
        assert!(button.full_window_enabled());
        assert!(!button.presentation().hidden);
        button.on_set_full_window(false);
        assert!(!button.full_window_enabled());
    }
}

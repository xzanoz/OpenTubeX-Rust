//! Port of the pure state and presentation logic of
//! `src/renderer/components/FtShakaVideoPlayer/player-components/TheatreModeButton.js`.
//! There is no JavaScript unit test for this module; the tests below
//! cover the branches of the source class.
//!
//! The caller owns the DOM, Shaka, events, localization, and the
//! keyboard-shortcut suffix formatting (`addKeyboardShortcutToActionTitle`):
//! it renders the returned icon, state key, and label key, dispatches
//! the click detail as `toggleTheatreMode`, and feeds `toggleTheatreMode`
//! and `syncTheatreMode` event details back in.

/// Classes the source puts on the button element.
pub const BUTTON_CLASSES: [&str; 2] = ["theatre-button", "shaka-tooltip"];

/// Classes the source puts on the overflow label element.
pub const LABEL_CLASSES: [&str; 3] = [
    "shaka-overflow-button-label",
    "shaka-overflow-menu-only",
    "shaka-simple-overflow-button-label-inline",
];

/// The keyboard shortcut the caller appends to the label
/// (`KeyboardShortcuts.VIDEO_PLAYER.GENERAL.THEATRE_MODE`).
pub const THEATRE_MODE_SHORTCUT: &str = "t";

/// The player icon shown for each state; the caller maps these to the
/// `PlayerIcons` path data.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TheatreModeIcon {
    /// `PlayerIcons.RECTANGLE_DEFAULT`, shown while theatre mode is off.
    RectangleDefault,
    /// `PlayerIcons.VARIABLES_DEFAULT`, shown while theatre mode is on.
    VariablesDefault,
}

/// What the caller renders for the current state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TheatreModePresentation {
    pub icon: TheatreModeIcon,
    /// Shaka localization key for the current-selection span.
    pub state_key: &'static str,
    /// Whether the button carries the `ft-active` highlight class.
    pub active: bool,
    /// Translation key of the base label, before the shortcut suffix.
    /// The source uses it for both the name span and `aria-label`.
    pub label_key: &'static str,
    /// Whether the button carries `shaka-hidden` because a submenu is open.
    pub hidden: bool,
}

/// The button's remembered theatre-mode state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TheatreModeButton {
    enabled: bool,
}

impl TheatreModeButton {
    pub fn new(theatre_mode_enabled: bool) -> Self {
        Self {
            enabled: theatre_mode_enabled,
        }
    }

    pub fn enabled(&self) -> bool {
        self.enabled
    }

    /// A click only dispatches `toggleTheatreMode` with the opposite
    /// state; the button's own state changes when that event comes
    /// back through [`Self::on_toggle_event`], so repeated clicks
    /// without the event dispatch the same detail.
    pub fn click_detail(&self) -> bool {
        !self.enabled
    }

    /// The `toggleTheatreMode` listener: adopt the event detail.
    pub fn on_toggle_event(&mut self, detail: bool) {
        self.enabled = detail;
    }

    /// The `syncTheatreMode` listener, for changes made without a
    /// button click: adopt the event detail the same way.
    pub fn on_sync_event(&mut self, detail: bool) {
        self.enabled = detail;
    }

    /// `updateLocalizedStrings` plus the submenu visibility toggle.
    pub fn presentation(&self, sub_menu_opened: bool) -> TheatreModePresentation {
        if self.enabled {
            TheatreModePresentation {
                icon: TheatreModeIcon::VariablesDefault,
                state_key: "ON",
                active: true,
                label_key: "Video.Player.Exit Theatre Mode",
                hidden: sub_menu_opened,
            }
        } else {
            TheatreModePresentation {
                icon: TheatreModeIcon::RectangleDefault,
                state_key: "OFF",
                active: false,
                label_key: "Video.Player.Theatre Mode",
                hidden: sub_menu_opened,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn off_state_presentation() {
        let button = TheatreModeButton::new(false);
        assert_eq!(
            button.presentation(false),
            TheatreModePresentation {
                icon: TheatreModeIcon::RectangleDefault,
                state_key: "OFF",
                active: false,
                label_key: "Video.Player.Theatre Mode",
                hidden: false,
            }
        );
    }

    #[test]
    fn on_state_presentation() {
        let button = TheatreModeButton::new(true);
        assert_eq!(
            button.presentation(false),
            TheatreModePresentation {
                icon: TheatreModeIcon::VariablesDefault,
                state_key: "ON",
                active: true,
                label_key: "Video.Player.Exit Theatre Mode",
                hidden: false,
            }
        );
    }

    #[test]
    fn submenu_open_hides_in_both_states() {
        assert!(TheatreModeButton::new(false).presentation(true).hidden);
        assert!(TheatreModeButton::new(true).presentation(true).hidden);
    }

    #[test]
    fn click_dispatches_the_opposite_state_without_changing_it() {
        let off = TheatreModeButton::new(false);
        assert!(off.click_detail());
        assert!(off.click_detail());
        assert!(!off.enabled());

        let on = TheatreModeButton::new(true);
        assert!(!on.click_detail());
        assert!(on.enabled());
    }

    #[test]
    fn toggle_event_adopts_the_detail() {
        let mut button = TheatreModeButton::new(false);
        let detail = button.click_detail();
        button.on_toggle_event(detail);
        assert!(button.enabled());
        assert!(!button.click_detail());
        button.on_toggle_event(false);
        assert!(!button.enabled());
    }

    #[test]
    fn sync_event_adopts_the_detail_and_is_idempotent() {
        let mut button = TheatreModeButton::new(false);
        button.on_sync_event(true);
        button.on_sync_event(true);
        assert!(button.enabled());
        assert_eq!(button.presentation(false).state_key, "ON");
        button.on_sync_event(false);
        assert_eq!(button.presentation(false).state_key, "OFF");
    }

    #[test]
    fn constants_match_the_source() {
        assert_eq!(BUTTON_CLASSES, ["theatre-button", "shaka-tooltip"]);
        assert_eq!(LABEL_CLASSES[0], "shaka-overflow-button-label");
        assert_eq!(THEATRE_MODE_SHORTCUT, "t");
    }
}

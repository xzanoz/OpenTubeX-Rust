//! Port of the pure decisions in
//! `src/renderer/components/FtShakaVideoPlayer/player-components/AndroidPictureInPictureButton.js`.
//!
//! Caller boundary: Shaka's UI element and icon, the DOM button and
//! label, event wiring, and localization stay with the caller. This
//! module holds the class names, the event and label keys, and the
//! visibility decision.

/// Classes on the button itself.
pub const BUTTON_CLASSES: [&str; 3] = ["shaka-pip-button", "shaka-tooltip", "shaka-no-propagation"];
/// Classes on the overflow-menu label inside the button.
pub const LABEL_CLASSES: [&str; 3] = [
    "shaka-overflow-button-label",
    "shaka-overflow-menu-only",
    "shaka-simple-overflow-button-label-inline",
];
/// Shaka material icon shown on the button.
pub const ICON_NAME: &str = "PIP";
/// Event a click dispatches on the player's event target.
pub const CLICK_EVENT: &str = "enterAndroidPictureInPicture";
/// Event on the player's event target that refreshes the label; the
/// label is also set once at construction.
pub const LOCALE_CHANGED_EVENT: &str = "localeChanged";
/// Localization key of both the visible name and the `aria-label`.
pub const LABEL_KEY: &str = "KeyboardShortcutPrompt.Picture in Picture";
/// Class toggled for visibility.
pub const HIDDEN_CLASS: &str = "shaka-hidden";

/// What one visibility update sets. `checkAvailability` runs the same
/// update, so both paths share this decision.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ButtonState {
    /// The `shaka-hidden` class: the overflow submenu is open, where
    /// the button's own overflow entry already covers it.
    pub hidden: bool,
    /// Localization key for the name span text and the `aria-label`,
    /// which are always the same string.
    pub label_key: &'static str,
}

/// The button state for the overflow menu's open flag.
pub fn button_state(is_sub_menu_opened: bool) -> ButtonState {
    ButtonState {
        hidden: is_sub_menu_opened,
        label_key: LABEL_KEY,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hidden_only_while_the_submenu_is_open() {
        assert!(button_state(true).hidden);
        assert!(!button_state(false).hidden);
    }

    #[test]
    fn label_key_is_the_picture_in_picture_string() {
        assert_eq!(
            button_state(false).label_key,
            "KeyboardShortcutPrompt.Picture in Picture"
        );
        assert_eq!(button_state(true).label_key, button_state(false).label_key);
    }
}

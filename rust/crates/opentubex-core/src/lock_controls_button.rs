//! The lock-controls overflow button, ported from
//! `src/renderer/components/FtShakaVideoPlayer/player-components/LockControlsButton.js`.
//!
//! The button locks the touch controls of a full-screen player from the
//! overflow menu. It shows only while no submenu is open and the caller
//! reports locking as available (checked whenever the menu opens), and
//! clicking it hides the settings menus and dispatches
//! `lockTouchControls`.
//!
//! There is no direct JavaScript unit test for this module, so the tests
//! below cover each branch of the source instead.
//!
//! Caller boundary: the caller owns the DOM, the Shaka element, the Vue
//! icon render, and the translation. This module carries the
//! class/event/icon names and the visibility, label, click, and release
//! decisions the caller applies. The Shaka player itself stays in the
//! documented JS bridge; this is the control logic around it.

/// Class on the button element, beside `shaka-no-propagation`.
pub const LOCK_CONTROLS_BUTTON_CLASS: &str = "lock-controls-button";
pub const NO_PROPAGATION_CLASS: &str = "shaka-no-propagation";
/// Class toggled on the button while it must not show. Shaka focuses
/// the first entry without this class when the menu opens.
pub const HIDDEN_CLASS: &str = "shaka-hidden";
/// Classes on the label element inside the button.
pub const LABEL_CLASSES: [&str; 3] = [
    "shaka-overflow-button-label",
    "shaka-overflow-menu-only",
    "shaka-simple-overflow-button-label-inline",
];

/// The icon rendered into the button, re-rendered whenever the icon
/// pack changes. The caller resolves the pack and renders it.
pub const LOCK_ICON_NAME: &str = "lock";
pub const LOCK_ICON_SIZE: u32 = 24;
pub const LOCK_ICON_VIEW_BOX: &str = "0 0 24 24";
/// The icon's SVG is decorative: `aria-hidden` is always `"true"`.
pub const LOCK_ICON_ARIA_HIDDEN: bool = true;

/// Translation key for the button label, applied to both the name span
/// and the button's `aria-label`, and refreshed on `localeChanged`.
pub const LOCK_CONTROLS_LABEL_KEY: &str = "Video.Player.Lock Controls.Lock Controls";
pub const LOCALE_CHANGED_EVENT: &str = "localeChanged";
/// Event dispatched on the player's event target when clicked.
pub const LOCK_TOUCH_CONTROLS_EVENT: &str = "lockTouchControls";

/// Whether the button carries [`HIDDEN_CLASS`]: hidden while a submenu
/// is open or locking is unavailable.
pub fn is_hidden(is_sub_menu_opened: bool, is_available: bool) -> bool {
    is_sub_menu_opened || !is_available
}

/// The label the caller applies: the same translated string goes to the
/// name span's text and the button's `aria-label`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LockControlsLabel {
    pub name_text: String,
    pub aria_label: String,
}

pub fn label(translated: impl Into<String>) -> LockControlsLabel {
    let translated = translated.into();
    LockControlsLabel {
        name_text: translated.clone(),
        aria_label: translated,
    }
}

/// One step of the click handler, in source order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LockControlsClickAction {
    /// `controls.hideSettingsMenus()`
    HideSettingsMenus,
    /// Dispatch `lockTouchControls` on the event target.
    DispatchLockTouchControls,
}

/// The button's released state. Release stops the icon-pack watch and
/// renders `null` into the icon; both are the caller's to perform, and
/// releasing again is a no-op, as in the source.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LockControlsButton {
    released: bool,
}

impl LockControlsButton {
    pub fn new() -> Self {
        Self::default()
    }

    /// `checkAvailability()` and the constructor both refresh visibility
    /// from the submenu state and the availability check.
    pub fn check_availability(&self, is_sub_menu_opened: bool, is_available: bool) -> bool {
        is_hidden(is_sub_menu_opened, is_available)
    }

    /// The click handler's actions, in order.
    pub fn click(&self) -> [LockControlsClickAction; 2] {
        [
            LockControlsClickAction::HideSettingsMenus,
            LockControlsClickAction::DispatchLockTouchControls,
        ]
    }

    pub fn release(&mut self) {
        self.released = true;
    }

    pub fn is_released(&self) -> bool {
        self.released
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hidden_while_submenu_open_or_unavailable() {
        assert!(!is_hidden(false, true));
        assert!(is_hidden(true, true));
        assert!(is_hidden(false, false));
        assert!(is_hidden(true, false));

        let button = LockControlsButton::new();
        assert_eq!(
            button.check_availability(false, true),
            is_hidden(false, true)
        );
        assert_eq!(
            button.check_availability(true, false),
            is_hidden(true, false)
        );
    }

    #[test]
    fn click_hides_menus_then_dispatches_lock_event() {
        let button = LockControlsButton::new();
        assert_eq!(
            button.click(),
            [
                LockControlsClickAction::HideSettingsMenus,
                LockControlsClickAction::DispatchLockTouchControls,
            ]
        );
        assert_eq!(LOCK_TOUCH_CONTROLS_EVENT, "lockTouchControls");
    }

    #[test]
    fn label_goes_to_name_span_and_aria_label() {
        let view = label("Lock Controls");
        assert_eq!(view.name_text, "Lock Controls");
        assert_eq!(view.aria_label, "Lock Controls");
        assert_eq!(
            LOCK_CONTROLS_LABEL_KEY,
            "Video.Player.Lock Controls.Lock Controls"
        );
    }

    #[test]
    fn element_and_icon_names_match_the_source() {
        assert_eq!(LOCK_CONTROLS_BUTTON_CLASS, "lock-controls-button");
        assert_eq!(HIDDEN_CLASS, "shaka-hidden");
        assert_eq!(LOCK_ICON_NAME, "lock");
        assert_eq!(LOCK_ICON_SIZE, 24);
        assert_eq!(LOCK_ICON_VIEW_BOX, "0 0 24 24");
        assert!(std::hint::black_box(LOCK_ICON_ARIA_HIDDEN));
        assert_eq!(LOCALE_CHANGED_EVENT, "localeChanged");
    }

    #[test]
    fn release_is_idempotent() {
        let mut button = LockControlsButton::new();
        assert!(!button.is_released());
        button.release();
        button.release();
        assert!(button.is_released());
    }
}

//! The player menu toggle switch, ported from
//! `src/renderer/components/FtShakaVideoPlayer/player-components/menuSwitch.js`.
//!
//! The JavaScript appends a switch after a menu toggle's label; it follows
//! the state the button reports through `aria-pressed` or `ft-active`, and
//! the tiles and the control bar hide it. The button carries
//! `ft-menu-switch-shown` while the switch shows, so the menu can hide the
//! On and Off text without a `:has()`, which would restyle every entry's
//! label whenever any entry changes.
//!
//! The caller owns the DOM and the Vue render of the thumb icons; this
//! module carries the element/class names and the shown/released state
//! the caller applies.

pub const MENU_SWITCH_CLASS: &str = "ft-menu-switch";
pub const MENU_SWITCH_THUMB_CLASS: &str = "ft-menu-switch-thumb";
pub const MENU_SWITCH_SHOWN_CLASS: &str = "ft-menu-switch-shown";
pub const MENU_SWITCH_ON_ICON_CLASS: &str = "ft-menu-switch-on-icon";
pub const MENU_SWITCH_OFF_ICON_CLASS: &str = "ft-menu-switch-off-icon";

/// The thumb icons of the app's switches (`FtToggleSwitch`), as
/// `(class, icon pack prefix, icon name)`; the caller resolves the pack
/// and renders them into the thumb.
pub const MENU_SWITCH_ICONS: [(&str, &str, &str); 2] = [
    (MENU_SWITCH_ON_ICON_CLASS, "fas", "check"),
    (MENU_SWITCH_OFF_ICON_CLASS, "fas", "minus"),
];

/// What the caller applies to the switch element and its button.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MenuSwitchView {
    /// `element.hidden`
    pub hidden: bool,
    /// Whether the button carries [`MENU_SWITCH_SHOWN_CLASS`].
    pub button_shown_class: bool,
    /// The switch is decorative: `aria-hidden` is always `"true"`.
    pub aria_hidden: bool,
}

/// One appended switch. It starts shown, as appended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MenuSwitch {
    shown: bool,
    released: bool,
}

impl Default for MenuSwitch {
    fn default() -> Self {
        Self::new()
    }
}

impl MenuSwitch {
    pub fn new() -> Self {
        Self {
            shown: true,
            released: false,
        }
    }

    pub fn view(&self) -> MenuSwitchView {
        MenuSwitchView {
            hidden: !self.shown,
            button_shown_class: self.shown,
            aria_hidden: true,
        }
    }

    /// Shows or hides the switch, returning the view to apply. The button
    /// class follows the same flag, so the On/Off text hides exactly while
    /// the switch shows.
    pub fn set_shown(&mut self, shown: bool) -> MenuSwitchView {
        self.shown = shown;
        self.view()
    }

    /// Releases the thumb's render (`render(null, thumb)`). Idempotent,
    /// like rendering `null` again; the element itself stays the caller's
    /// to remove with the button.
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
    fn starts_shown_with_the_button_class() {
        let switch = MenuSwitch::new();
        assert_eq!(
            switch.view(),
            MenuSwitchView {
                hidden: false,
                button_shown_class: true,
                aria_hidden: true,
            }
        );
        assert!(!switch.is_released());
    }

    #[test]
    fn hiding_drops_the_button_class_and_showing_restores_it() {
        let mut switch = MenuSwitch::new();
        let hidden = switch.set_shown(false);
        assert!(hidden.hidden);
        assert!(!hidden.button_shown_class);
        assert!(hidden.aria_hidden);
        let shown = switch.set_shown(true);
        assert!(!shown.hidden);
        assert!(shown.button_shown_class);
    }

    #[test]
    fn release_is_idempotent() {
        let mut switch = MenuSwitch::new();
        switch.release();
        switch.release();
        assert!(switch.is_released());
    }

    #[test]
    fn thumb_icons_are_check_and_minus() {
        assert_eq!(
            MENU_SWITCH_ICONS,
            [
                ("ft-menu-switch-on-icon", "fas", "check"),
                ("ft-menu-switch-off-icon", "fas", "minus"),
            ]
        );
    }
}

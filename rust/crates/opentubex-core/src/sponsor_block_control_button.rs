//! Port of the pure logic of
//! `src/renderer/components/FtShakaVideoPlayer/player-components/SponsorBlockControlButton.js`.
//!
//! Caller boundary: Shaka's element and icon, the DOM button and its
//! classes, event listening, and i18n stay with the caller. It passes
//! `is_sub_menu` from the Shaka element and the localized label with
//! its shortcut appended (`localizeAndAddKeyboardShortcutToActionTitle`
//! over [`SponsorBlockButtonType::default_shortcut`]), applies
//! `hidden` as the `shaka-hidden` class, and dispatches the configured
//! event name on click. No JavaScript unit test covers this button, so
//! the tests below follow the branches of the source.

/// Listened to for visibility changes.
pub const STATE_CHANGED_EVENT: &str = "sponsorBlockSubmissionStateChanged";
pub const BUTTON_CLASSES: [&str; 2] = ["shaka-tooltip", "ft-shaka-sponsorblock-button"];
pub const LABEL_CLASSES: [&str; 3] = [
    "shaka-overflow-button-label",
    "shaka-overflow-menu-only",
    "shaka-simple-overflow-button-label-inline",
];
pub const HIDDEN_CLASS: &str = "shaka-hidden";

/// The `type` option of the button.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SponsorBlockButtonType {
    Start,
    End,
    Menu,
    Cancel,
    Clear,
}

impl SponsorBlockButtonType {
    /// The `SHORTCUT_CODES` entry: the key into
    /// `KeyboardShortcuts.VIDEO_PLAYER.SPONSORBLOCK`.
    pub fn shortcut_code(self) -> &'static str {
        match self {
            Self::Start => "START_SPONSORBLOCK_SEGMENT",
            Self::End => "END_SPONSORBLOCK_SEGMENT",
            Self::Menu => "OPEN_SPONSORBLOCK_SUBMISSION_MENU",
            Self::Cancel => "CANCEL_SPONSORBLOCK_SEGMENT",
            Self::Clear => "CLEAR_SPONSORBLOCK_SEGMENTS",
        }
    }

    /// The shortcut that code maps to in `src/constants.js`; empty
    /// means the label carries no shortcut.
    pub fn default_shortcut(self) -> &'static str {
        match self {
            Self::Start | Self::End => ";",
            Self::Menu => "'",
            Self::Cancel | Self::Clear => "",
        }
    }

    /// The type's name as announced in `visibleButtons`.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Start => "start",
            Self::End => "end",
            Self::Menu => "menu",
            Self::Cancel => "cancel",
            Self::Clear => "clear",
        }
    }
}

/// The button's label and class state. The label text and the aria
/// label are always the same string.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SponsorBlockControlButton {
    button_type: SponsorBlockButtonType,
    is_sub_menu: bool,
    hidden: bool,
    label: String,
}

impl SponsorBlockControlButton {
    /// The constructor: strings localize, then visibility applies
    /// with no visible buttons, so the button starts hidden whether
    /// or not it is a submenu button.
    pub fn new(
        button_type: SponsorBlockButtonType,
        is_sub_menu: bool,
        localised_label: &str,
    ) -> Self {
        let mut button = Self {
            button_type,
            is_sub_menu,
            hidden: is_sub_menu,
            label: String::new(),
        };
        button.update_localised_strings(localised_label);
        button.update_visibility(&[]);
        button
    }

    pub fn button_type(&self) -> SponsorBlockButtonType {
        self.button_type
    }

    pub fn is_sub_menu(&self) -> bool {
        self.is_sub_menu
    }

    pub fn is_hidden(&self) -> bool {
        self.hidden
    }

    pub fn label(&self) -> &str {
        &self.label
    }

    pub fn aria_label(&self) -> &str {
        &self.label
    }

    /// `updateLocalisedStrings_`, also the `localeChanged` handler.
    pub fn update_localised_strings(&mut self, localised_label: &str) {
        self.label = localised_label.to_string();
    }

    /// `updateVisibility_`: a submenu button stays hidden, and any
    /// other button shows only while its type is announced visible.
    pub fn update_visibility(&mut self, visible_buttons: &[SponsorBlockButtonType]) {
        self.hidden = self.is_sub_menu || !visible_buttons.contains(&self.button_type);
    }
}

#[cfg(test)]
mod tests {
    use super::SponsorBlockButtonType::*;
    use super::*;

    #[test]
    fn shortcut_codes_and_defaults_follow_the_type() {
        assert_eq!(Start.shortcut_code(), "START_SPONSORBLOCK_SEGMENT");
        assert_eq!(End.shortcut_code(), "END_SPONSORBLOCK_SEGMENT");
        assert_eq!(Menu.shortcut_code(), "OPEN_SPONSORBLOCK_SUBMISSION_MENU");
        assert_eq!(Cancel.shortcut_code(), "CANCEL_SPONSORBLOCK_SEGMENT");
        assert_eq!(Clear.shortcut_code(), "CLEAR_SPONSORBLOCK_SEGMENTS");
        assert_eq!(Start.default_shortcut(), ";");
        assert_eq!(End.default_shortcut(), ";");
        assert_eq!(Menu.default_shortcut(), "'");
        assert_eq!(Cancel.default_shortcut(), "");
        assert_eq!(Clear.default_shortcut(), "");
        assert_eq!(
            [Start, End, Menu, Cancel, Clear].map(|t| t.as_str()),
            ["start", "end", "menu", "cancel", "clear"]
        );
    }

    #[test]
    fn starts_hidden_with_label_as_aria_label() {
        for is_sub_menu in [false, true] {
            let button = SponsorBlockControlButton::new(Start, is_sub_menu, "Start segment (;)");
            assert!(button.is_hidden());
            assert_eq!(button.label(), "Start segment (;)");
            assert_eq!(button.aria_label(), button.label());
            assert_eq!(button.button_type(), Start);
            assert_eq!(button.is_sub_menu(), is_sub_menu);
        }
    }

    #[test]
    fn shows_only_while_its_type_is_announced() {
        let mut button = SponsorBlockControlButton::new(End, false, "End segment (;)");
        button.update_visibility(&[Start, End]);
        assert!(!button.is_hidden());
        button.update_visibility(&[Start, Menu]);
        assert!(button.is_hidden());
        button.update_visibility(&[End, End]);
        assert!(!button.is_hidden());
        button.update_visibility(&[]);
        assert!(button.is_hidden());
    }

    #[test]
    fn submenu_button_never_shows() {
        let mut button = SponsorBlockControlButton::new(Menu, true, "Submit segment (')");
        button.update_visibility(&[Menu, Start, End, Cancel, Clear]);
        assert!(button.is_hidden());
    }

    #[test]
    fn locale_change_replaces_label_and_aria_label() {
        let mut button = SponsorBlockControlButton::new(Cancel, false, "Cancel segment");
        button.update_visibility(&[Cancel]);
        button.update_localised_strings("Annuler le segment");
        assert_eq!(button.label(), "Annuler le segment");
        assert_eq!(button.aria_label(), "Annuler le segment");
        assert!(!button.is_hidden());
    }
}

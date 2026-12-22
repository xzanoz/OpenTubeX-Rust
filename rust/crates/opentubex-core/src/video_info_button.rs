//! Port of the pure logic in
//! `src/renderer/components/FtShakaVideoPlayer/player-components/VideoInfoButton.js`.
//! There is no JS unit test for this module; the tests below cover the
//! branches of the source visibility rule.
//!
//! Caller boundary: DOM construction, the Shaka icon, localization of
//! [`LABEL_KEY`], and event dispatch stay with the caller. The caller
//! supplies the availability check's current answer whenever the menu
//! opens, as the source re-checks it in `checkAvailability`.

/// Classes on the button element.
pub const BUTTON_CLASSES: [&str; 2] = ["video-info-button", "shaka-no-propagation"];
/// Classes on the label element.
pub const LABEL_CLASSES: [&str; 3] = [
    "shaka-overflow-button-label",
    "shaka-overflow-menu-only",
    "shaka-simple-overflow-button-label-inline",
];
/// `PlayerIcons` entry the caller renders into the button.
pub const ICON_NAME: &str = "INFO_FILLED";
/// Localization key for the label text, which is also the aria label.
pub const LABEL_KEY: &str = "Video.Metadata";
/// Event dispatched on click, after the settings menus are hidden.
pub const CLICK_EVENT: &str = "toggleVideoInfo";
/// Class toggled to hide the button.
pub const HIDDEN_CLASS: &str = "shaka-hidden";

/// Whether the button carries [`HIDDEN_CLASS`]: hidden inside a
/// submenu, and hidden while unavailable. Shaka focuses the first
/// entry without that class when the menu opens, so an unavailable
/// button must not stay visible.
pub fn is_hidden(is_sub_menu_opened: bool, is_available: bool) -> bool {
    is_sub_menu_opened || !is_available
}

/// What a click does, in order: hide the settings menus, then
/// dispatch [`CLICK_EVENT`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VideoInfoClick {
    pub hide_settings_menus: bool,
    pub event_name: &'static str,
}

pub fn click() -> VideoInfoClick {
    VideoInfoClick {
        hide_settings_menus: true,
        event_name: CLICK_EVENT,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn available_outside_submenu_is_visible() {
        assert!(!is_hidden(false, true));
    }

    #[test]
    fn submenu_hides_even_when_available() {
        assert!(is_hidden(true, true));
    }

    #[test]
    fn unavailable_is_hidden() {
        assert!(is_hidden(false, false));
        assert!(is_hidden(true, false));
    }

    #[test]
    fn click_hides_menus_and_toggles_info() {
        let outcome = click();
        assert!(outcome.hide_settings_menus);
        assert_eq!(outcome.event_name, "toggleVideoInfo");
    }
}

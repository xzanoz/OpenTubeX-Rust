//! Port of the pure state decisions in
//! `src/renderer/components/FtShakaVideoPlayer/player-components/AutoplayToggle.js`.
//!
//! The caller owns Shaka, the DOM, icon paths (`PlayerIcons`), events,
//! and localization; it keeps the enabled flag, passes it in, and
//! applies the icon/text/aria choices returned here. There is no JS
//! unit test for this component; the tests below follow the source
//! branches.

pub const BUTTON_CLASSES: [&str; 2] = ["autoplay-toggle", "shaka-tooltip"];
pub const SWITCH_CLASS: &str = "ft-autoplay-switch";
pub const THUMB_CLASS: &str = "ft-autoplay-switch-thumb";
pub const LABEL_CLASSES: [&str; 3] = [
    "shaka-overflow-button-label",
    "shaka-overflow-menu-only",
    "shaka-simple-overflow-button-label-inline",
];
pub const CURRENT_STATE_CLASS: &str = "shaka-current-selection-span";
/// Event dispatched on click, with the new value as its detail.
pub const TOGGLE_EVENT: &str = "toggleAutoplay";
/// Event that sets the toggle's state from outside.
pub const SET_EVENT: &str = "setAutoplay";
pub const NAME_KEY: &str = "Video.Autoplay";
pub const ON_KEY: &str = "ON";
pub const OFF_KEY: &str = "OFF";

/// The switch thumb icon: play while autoplay is on, pause while off.
/// The caller maps these to `PlayerIcons.PLAY_CIRCLE_FILLED` /
/// `PAUSE_CIRCLE_FILLED`. Construction starts with the pause icon and
/// the first localized-strings update corrects it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThumbIcon {
    PlayCircleFilled,
    PauseCircleFilled,
}

pub fn thumb_icon(autoplay_enabled: bool) -> ThumbIcon {
    if autoplay_enabled {
        ThumbIcon::PlayCircleFilled
    } else {
        ThumbIcon::PauseCircleFilled
    }
}

/// The `toggleAutoplay` detail a click dispatches: the negation of the
/// current state. The toggle does not flip itself; it waits for the
/// matching `setAutoplay` event.
pub fn click_detail(autoplay_enabled: bool) -> bool {
    !autoplay_enabled
}

/// The localized strings for one render. `on_label`/`off_label` are the
/// resolved Shaka `ON`/`OFF` strings; the aria label is an i18n key the
/// caller translates.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LocalizedStrings {
    pub name_key: &'static str,
    pub icon: ThumbIcon,
    pub current_state: String,
    pub aria_pressed: &'static str,
    pub aria_label_key: &'static str,
}

pub fn localized_strings(
    autoplay_enabled: bool,
    on_label: &str,
    off_label: &str,
) -> LocalizedStrings {
    LocalizedStrings {
        name_key: NAME_KEY,
        icon: thumb_icon(autoplay_enabled),
        current_state: if autoplay_enabled {
            on_label
        } else {
            off_label
        }
        .to_string(),
        aria_pressed: if autoplay_enabled { "true" } else { "false" },
        aria_label_key: if autoplay_enabled {
            "Video.Player.Autoplay is on"
        } else {
            "Video.Player.Autoplay is off"
        },
    }
}

/// The button hides (`shaka-hidden`) while a submenu is open.
pub fn hidden(is_sub_menu_opened: bool) -> bool {
    is_sub_menu_opened
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn on_state_uses_play_icon_and_on_strings() {
        let strings = localized_strings(true, "On", "Off");
        assert_eq!(strings.icon, ThumbIcon::PlayCircleFilled);
        assert_eq!(strings.current_state, "On");
        assert_eq!(strings.aria_pressed, "true");
        assert_eq!(strings.aria_label_key, "Video.Player.Autoplay is on");
        assert_eq!(strings.name_key, "Video.Autoplay");
    }

    #[test]
    fn off_state_uses_pause_icon_and_off_strings() {
        let strings = localized_strings(false, "On", "Off");
        assert_eq!(strings.icon, ThumbIcon::PauseCircleFilled);
        assert_eq!(strings.current_state, "Off");
        assert_eq!(strings.aria_pressed, "false");
        assert_eq!(strings.aria_label_key, "Video.Player.Autoplay is off");
    }

    #[test]
    fn click_dispatches_the_negation_and_submenu_hides() {
        assert!(click_detail(false));
        assert!(!click_detail(true));
        assert!(hidden(true));
        assert!(!hidden(false));
    }
}

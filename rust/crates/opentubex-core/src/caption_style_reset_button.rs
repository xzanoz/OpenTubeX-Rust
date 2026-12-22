//! Port of the pure decisions in
//! `src/renderer/components/FtShakaVideoPlayer/player-components/CaptionStyleResetButton.js`.
//! There is no JavaScript unit test for this component, so the tests
//! below follow the branches of the source instead.
//!
//! Caller boundary: Shaka, the DOM, the reset callback that restores
//! the default caption settings, the `RESET` icon, and localization
//! stay with the caller, which passes the submenu, config, and track
//! verdicts in and applies the visibility returned here.

/// Classes on the button.
pub const BUTTON_CLASSES: [&str; 2] = ["shaka-caption-style-reset-button", "shaka-tooltip"];
/// Classes on the overflow-menu label inside the button.
pub const LABEL_CLASSES: [&str; 2] = ["shaka-overflow-button-label", "shaka-overflow-menu-only"];
/// Localization key resolved for both the button's aria label and
/// the label text.
pub const LABEL_KEY: &str = "RESET";
/// Class toggled on the button while it is unavailable.
pub const HIDDEN_CLASS: &str = "shaka-hidden";

/// What makes the caller re-run the availability and label updates:
/// localization changes refresh the label, player state changes
/// refresh availability.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RefreshTrigger {
    LocaleUpdated,
    LocaleChanged,
    Loading,
    Unloading,
    TracksChanged,
}

/// Every event the button listens to, in registration order.
pub const REFRESH_TRIGGERS: [RefreshTrigger; 5] = [
    RefreshTrigger::LocaleUpdated,
    RefreshTrigger::LocaleChanged,
    RefreshTrigger::Loading,
    RefreshTrigger::Unloading,
    RefreshTrigger::TracksChanged,
];

/// Whether the button is hidden. Like Shaka's style menus, it is
/// only available while there are captions: it hides while a submenu
/// is open, when caption styles are not configured, or when the
/// player has no text tracks.
pub fn is_hidden(
    sub_menu_opened: bool,
    captions_styles_configured: bool,
    text_track_count: usize,
) -> bool {
    sub_menu_opened || !captions_styles_configured || text_track_count == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn available_only_with_captions_and_no_submenu() {
        assert!(!is_hidden(false, true, 1));
        assert!(!is_hidden(false, true, 12));
    }

    #[test]
    fn each_blocker_hides_the_button() {
        assert!(is_hidden(true, true, 1));
        assert!(is_hidden(false, false, 1));
        assert!(is_hidden(false, true, 0));
        assert!(is_hidden(true, false, 0));
    }

    #[test]
    fn refresh_triggers_cover_locale_and_player_events() {
        // Registration order in the source: the two localization
        // events first, then the three player events.
        assert_eq!(REFRESH_TRIGGERS[0], RefreshTrigger::LocaleUpdated);
        assert_eq!(REFRESH_TRIGGERS[1], RefreshTrigger::LocaleChanged);
        assert_eq!(REFRESH_TRIGGERS[2], RefreshTrigger::Loading);
        assert_eq!(REFRESH_TRIGGERS[3], RefreshTrigger::Unloading);
        assert_eq!(REFRESH_TRIGGERS[4], RefreshTrigger::TracksChanged);
    }
}

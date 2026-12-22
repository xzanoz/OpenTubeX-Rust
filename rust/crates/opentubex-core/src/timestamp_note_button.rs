//! Port of the pure logic in
//! `src/renderer/components/FtShakaVideoPlayer/player-components/TimestampNoteButton.js`.
//! There is no JS unit test for this module; the tests below cover the
//! branches of the source visibility rule.
//!
//! Caller boundary: DOM construction, the Shaka icon, localization of
//! [`LABEL_KEY`], appending the keyboard shortcut to the title, and
//! event dispatch stay with the caller, which re-runs the label
//! update on `localeChanged`.

/// Classes on the button element.
pub const BUTTON_CLASSES: [&str; 2] = ["timestamp-note-button", "shaka-tooltip"];
/// Classes on the label element.
pub const LABEL_CLASSES: [&str; 3] = [
    "shaka-overflow-button-label",
    "shaka-overflow-menu-only",
    "shaka-simple-overflow-button-label-inline",
];
/// `PlayerIcons` entry the caller renders into the button.
pub const ICON_NAME: &str = "EDIT_NOTE_DEFAULT";
/// Localization key for the action title.
pub const LABEL_KEY: &str = "Video.Player.Timestamp Notes.Take Note";
/// `KeyboardShortcuts.VIDEO_PLAYER.GENERAL.TAKE_TIMESTAMP_NOTE`.
pub const SHORTCUT: &str = "n";
/// Event dispatched on click.
pub const CLICK_EVENT: &str = "takeTimestampNote";
/// Class toggled to hide the button.
pub const HIDDEN_CLASS: &str = "shaka-hidden";

/// Whether the button carries [`HIDDEN_CLASS`]: only inside a
/// submenu.
pub fn is_hidden(is_sub_menu_opened: bool) -> bool {
    is_sub_menu_opened
}

/// The visible name and the aria label are the same string: the
/// localized title with the shortcut appended, as built by the
/// caller. Returns `(name_span_text, aria_label)`.
pub fn label_texts(localized_title_with_shortcut: &str) -> (&str, &str) {
    (localized_title_with_shortcut, localized_title_with_shortcut)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hidden_only_in_submenu() {
        assert!(is_hidden(true));
        assert!(!is_hidden(false));
    }

    #[test]
    fn name_and_aria_label_match() {
        let (name, aria) = label_texts("Take note (n)");
        assert_eq!(name, "Take note (n)");
        assert_eq!(aria, name);
    }
}

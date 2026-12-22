//! Port of the pure decisions in
//! `src/renderer/components/FtShakaVideoPlayer/player-components/CaptionToggleButton.js`.
//!
//! Caller boundary: Shaka's UI element, the DOM button and icons, event
//! wiring and localization stay with the caller. This module holds the
//! outlined icon's path, the class names, the events that refresh the
//! button, and what an update decides from the text tracks.

/// The outlined closed-captions icon; the filled one is Shaka's own
/// `CLOSED_CAPTIONS` material icon.
pub const CLOSED_CAPTIONS_OUTLINED: &str = "M200-160q-33 0-56.5-23.5T120-240v-480q0-33 23.5-56.5T200-800h560q33 0 56.5 23.5T840-720v480q0 33-23.5 56.5T760-160H200Zm0-80h560v-480H200v480Zm80-120h120q17 0 28.5-11.5T440-400v-20q0-9-6-15t-15-6h-18q-9 0-15 6t-6 15h-80v-120h80q0 9 6 15t15 6h18q9 0 15-6t6-15v-20q0-17-11.5-28.5T400-600H280q-17 0-28.5 11.5T240-560v160q0 17 11.5 28.5T280-360Zm400-240H560q-17 0-28.5 11.5T520-560v160q0 17 11.5 28.5T560-360h120q17 0 28.5-11.5T720-400v-20q0-9-6-15t-15-6h-18q-9 0-15 6t-6 15h-80v-120h80q0 9 6 15t15 6h18q9 0 15-6t6-15v-20q0-17-11.5-28.5T680-600ZM200-240v-480 480Z";

/// Classes on the button itself.
pub const BUTTON_CLASSES: [&str; 3] = [
    "caption-toggle-button",
    "shaka-no-propagation",
    "shaka-tooltip",
];
/// Classes on the outlined icon's SVG.
pub const OUTLINED_ICON_CLASSES: [&str; 2] =
    ["ft-caption-toggle-icon", "ft-caption-toggle-icon-outlined"];
/// Classes on the filled icon's SVG.
pub const FILLED_ICON_CLASSES: [&str; 2] =
    ["ft-caption-toggle-icon", "ft-caption-toggle-icon-filled"];
/// Class of the slash shown over the icon; it is `aria-hidden`.
pub const SLASH_CLASS: &str = "ft-caption-toggle-slash";
/// Localization key of the button's `aria-label`.
pub const LABEL_KEY: &str = "CAPTIONS";
/// Player events that refresh the button, besides a locale change on
/// the controls' event target and the initial update.
pub const PLAYER_UPDATE_EVENTS: [&str; 5] = [
    "loading",
    "loaded",
    "unloading",
    "textchanged",
    "trackschanged",
];
/// Event on the controls' target that refreshes the button.
pub const LOCALE_CHANGED_EVENT: &str = "localeChanged";

/// What one update sets on the button.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ButtonState {
    /// Localization key for `aria-label`, resolved by the caller.
    pub aria_label_key: &'static str,
    /// Captions are on: some text track is active.
    pub captions_enabled: bool,
    /// The `aria-pressed` value, `"true"` or `"false"` as set in the
    /// source.
    pub aria_pressed: &'static str,
    /// The `shaka-hidden` class: there are no text tracks at all.
    pub hidden: bool,
}

/// The button state for the player's text tracks, given as each track's
/// `active` flag. An empty slice mirrors `getTextTracks()` returning
/// `null` or no tracks.
pub fn button_state(track_active: &[bool]) -> ButtonState {
    let captions_enabled = track_active.iter().any(|active| *active);
    ButtonState {
        aria_label_key: LABEL_KEY,
        captions_enabled,
        aria_pressed: if captions_enabled { "true" } else { "false" },
        hidden: track_active.is_empty(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_tracks_hides_the_button() {
        let state = button_state(&[]);
        assert!(state.hidden);
        assert!(!state.captions_enabled);
        assert_eq!(state.aria_pressed, "false");
        assert_eq!(state.aria_label_key, "CAPTIONS");
    }

    #[test]
    fn inactive_tracks_show_an_unpressed_button() {
        let state = button_state(&[false, false]);
        assert!(!state.hidden);
        assert!(!state.captions_enabled);
        assert_eq!(state.aria_pressed, "false");
    }

    #[test]
    fn any_active_track_presses_the_button() {
        for tracks in [&[true][..], &[false, true][..], &[true, true][..]] {
            let state = button_state(tracks);
            assert!(!state.hidden);
            assert!(state.captions_enabled);
            assert_eq!(state.aria_pressed, "true");
        }
    }

    #[test]
    fn icon_and_classes_match_the_source() {
        assert!(CLOSED_CAPTIONS_OUTLINED.starts_with("M200-160"));
        assert!(CLOSED_CAPTIONS_OUTLINED.ends_with("480Z"));
        assert!(BUTTON_CLASSES.contains(&"caption-toggle-button"));
        assert!(OUTLINED_ICON_CLASSES.contains(&"ft-caption-toggle-icon-outlined"));
        assert!(FILLED_ICON_CLASSES.contains(&"ft-caption-toggle-icon-filled"));
        assert_eq!(SLASH_CLASS, "ft-caption-toggle-slash");
        assert!(PLAYER_UPDATE_EVENTS.contains(&"trackschanged"));
        assert_eq!(LOCALE_CHANGED_EVENT, "localeChanged");
    }
}

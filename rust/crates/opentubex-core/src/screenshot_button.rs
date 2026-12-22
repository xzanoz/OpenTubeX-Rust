//! Port of the pure decisions in
//! `src/renderer/components/FtShakaVideoPlayer/player-components/ScreenshotButton.js`.
//!
//! The caller owns the DOM/Shaka element, the icon rendering and the i18n
//! lookup; this module decides the button's classes, label, visibility in
//! the overflow menu and the click event name.

/// `KeyboardShortcuts.VIDEO_PLAYER.GENERAL.TAKE_SCREENSHOT` in
/// `src/constants.js`.
pub const TAKE_SCREENSHOT_SHORTCUT: &str = "u";

/// `PlayerIcons.PHOTO_CAMERA_FILLED` in `src/constants.js`.
pub const PHOTO_CAMERA_FILLED_ICON: &str = "M480-260q75 0 127.5-52.5T660-440q0-75-52.5-127.5T480-620q-75 0-127.5 52.5T300-440q0 75 52.5 127.5T480-260Zm0-80q-42 0-71-29t-29-71q0-42 29-71t71-29q42 0 71 29t29 71q0 42-29 71t-71 29ZM160-120q-33 0-56.5-23.5T80-200v-480q0-33 23.5-56.5T160-760h126l50-54q11-12 26.5-19t32.5-7h170q17 0 32.5 7t26.5 19l50 54h126q33 0 56.5 23.5T880-680v480q0 33-23.5 56.5T800-120H160Z";

/// Custom event dispatched on the player event target when clicked.
pub const TAKE_SCREENSHOT_EVENT: &str = "takeScreenshot";

/// i18n key for the button title.
pub const TITLE_KEY: &str = "Video.Player.Take Screenshot";

/// Classes always on the button element.
pub const BUTTON_CLASSES: [&str; 2] = ["screenshot-button", "shaka-tooltip"];

/// Classes always on the overflow-menu label element.
pub const LABEL_CLASSES: [&str; 3] = [
    "shaka-overflow-button-label",
    "shaka-overflow-menu-only",
    "shaka-simple-overflow-button-label-inline",
];

/// Class toggled by `checkAvailability`.
pub const HIDDEN_CLASS: &str = "shaka-hidden";

/// Label text, mirroring `addKeyboardShortcutToActionTitle`: an empty
/// shortcut returns the title unchanged, otherwise the caller formats the
/// localized `KeyboardShortcutTemplate` from the title and shortcut. The
/// same string is used for the visible name span and `aria-label`.
pub fn label<F>(title: &str, shortcut: &str, format_template: F) -> String
where
    F: FnOnce(&str, &str) -> String,
{
    if shortcut.is_empty() {
        title.to_owned()
    } else {
        format_template(title, shortcut)
    }
}

/// `checkAvailability`: the button is hidden while a submenu is open.
pub fn is_hidden(is_sub_menu_opened: bool) -> bool {
    is_sub_menu_opened
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn constants_match_source() {
        assert_eq!(TAKE_SCREENSHOT_SHORTCUT, "u");
        assert_eq!(TAKE_SCREENSHOT_EVENT, "takeScreenshot");
        assert_eq!(TITLE_KEY, "Video.Player.Take Screenshot");
        assert_eq!(BUTTON_CLASSES, ["screenshot-button", "shaka-tooltip"]);
        assert_eq!(
            LABEL_CLASSES,
            [
                "shaka-overflow-button-label",
                "shaka-overflow-menu-only",
                "shaka-simple-overflow-button-label-inline"
            ]
        );
        assert_eq!(HIDDEN_CLASS, "shaka-hidden");
        assert!(PHOTO_CAMERA_FILLED_ICON.starts_with("M480-260"));
        assert!(PHOTO_CAMERA_FILLED_ICON.ends_with("H160Z"));
    }

    #[test]
    fn label_appends_shortcut_through_template() {
        let text = label("Take Screenshot", TAKE_SCREENSHOT_SHORTCUT, |t, s| {
            format!("{t} ({s})")
        });
        assert_eq!(text, "Take Screenshot (u)");
    }

    #[test]
    fn label_without_shortcut_is_title_only() {
        // JS: `if (!shortcut) return actionTitle`, so the template is
        // never consulted for an empty shortcut.
        let text = label("Take Screenshot", "", |_, _| panic!("template used"));
        assert_eq!(text, "Take Screenshot");
    }

    #[test]
    fn label_keeps_empty_title() {
        assert_eq!(label("", "", |_, _| unreachable!()), "");
        assert_eq!(label("", "u", |t, s| format!("{t}|{s}")), "|u");
    }

    #[test]
    fn hidden_only_while_submenu_open() {
        assert!(is_hidden(true));
        assert!(!is_hidden(false));
    }
}

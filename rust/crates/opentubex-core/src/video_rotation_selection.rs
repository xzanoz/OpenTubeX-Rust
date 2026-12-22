//! Port of the pure selection and label logic of
//! `src/renderer/components/FtShakaVideoPlayer/player-components/VideoRotationSelection.js`.
//! There is no JavaScript unit test for this module; the tests below
//! cover the branches of the source class.
//!
//! The caller owns the DOM, Shaka, Vue reactivity, icons, focus, and
//! localization: it builds one option button per rotation, renders
//! the returned label keys, moves the checkmark, and focuses the
//! selected option when told to. The rotation values themselves are
//! `VIDEO_ROTATIONS` from the video rotation helper, already ported
//! in `video_rotation.rs`.

/// Clockwise rotations offered by the menu, in degrees, in menu order.
pub const ROTATION_OPTIONS: [f64; 4] = [0.0, 90.0, 180.0, 270.0];

/// Translation key of the menu entry, name span, and back span.
pub const MENU_LABEL_KEY: &str = "Video.Player.Rotate Video.Rotate Video";

/// Shaka localization key of the back button's `aria-label`.
pub const BACK_LABEL_KEY: &str = "BACK";

/// Classes the source puts on the entry button and the menu.
pub const BUTTON_CLASSES: [&str; 2] = ["rotate-video-button", "shaka-tooltip-status"];
pub const MENU_CLASS: &str = "rotate-video-menu";

/// Translation key of one rotation's option label (`ROTATION_LABELS`).
///
/// `None` is a rotation outside the map: in the source,
/// `ROTATION_LABELS[rotation]()` then throws, after the option
/// buttons have already been updated.
pub fn rotation_label_key(rotation: f64) -> Option<&'static str> {
    // Exact matches only, as with the source's object keys; `-0.0`
    // keys the same entry as `0.0` in both languages.
    if rotation == 0.0 {
        Some("Video.Player.Rotate Video.Off")
    } else if rotation == 90.0 {
        Some("Video.Player.Rotate Video.Right")
    } else if rotation == 180.0 {
        Some("Video.Player.Rotate Video.Upside Down")
    } else if rotation == 270.0 {
        Some("Video.Player.Rotate Video.Left")
    } else {
        None
    }
}

/// One option button's state after a selection update.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RotationOptionState {
    pub rotation: f64,
    /// The `aria-checked` attribute value, `"true"` or `"false"`.
    pub aria_checked: &'static str,
    /// Whether the label span carries `shaka-chosen-item` and the
    /// button holds the checkmark icon.
    pub chosen: bool,
}

/// The result of `updateSelection_` for one rotation value.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RotationSelectionUpdate {
    pub options: [RotationOptionState; 4],
    /// Index of the option to focus: the selected one, but only
    /// while the menu is visible (its `offsetParent` is not null),
    /// so updates elsewhere do not pull focus into the menu.
    pub focus_index: Option<usize>,
    /// Translation key of the status text, also set as the button's
    /// `shaka-status` attribute. `None` when the source would throw
    /// on an unknown rotation before setting either.
    pub status_label_key: Option<&'static str>,
    /// Whether the entry button carries `ft-active` (highlighted
    /// while the video is turned). `None` when the source would
    /// throw before toggling it, leaving the previous state.
    pub active: Option<bool>,
}

/// `updateSelection_`: `option_visible` is each option button's
/// `offsetParent !== null`, in menu order.
pub fn update_selection(rotation: f64, option_visible: [bool; 4]) -> RotationSelectionUpdate {
    let mut focus_index = None;
    let options = ROTATION_OPTIONS.map(|option| {
        let selected = option == rotation;
        RotationOptionState {
            rotation: option,
            aria_checked: if selected { "true" } else { "false" },
            chosen: selected,
        }
    });
    for (index, option) in options.iter().enumerate() {
        if option.chosen && option_visible[index] {
            focus_index = Some(index);
        }
    }
    let status_label_key = rotation_label_key(rotation);
    RotationSelectionUpdate {
        options,
        focus_index,
        status_label_key,
        active: status_label_key.map(|_| rotation != 0.0),
    }
}

/// Whether the entry button carries `shaka-hidden` because a submenu
/// is open (`checkAvailability`).
pub fn entry_hidden(sub_menu_opened: bool) -> bool {
    sub_menu_opened
}

#[cfg(test)]
mod tests {
    use super::*;

    const VISIBLE: [bool; 4] = [true; 4];
    const HIDDEN: [bool; 4] = [false; 4];

    #[test]
    fn label_keys_for_each_rotation() {
        assert_eq!(
            rotation_label_key(0.0),
            Some("Video.Player.Rotate Video.Off")
        );
        assert_eq!(
            rotation_label_key(90.0),
            Some("Video.Player.Rotate Video.Right")
        );
        assert_eq!(
            rotation_label_key(180.0),
            Some("Video.Player.Rotate Video.Upside Down")
        );
        assert_eq!(
            rotation_label_key(270.0),
            Some("Video.Player.Rotate Video.Left")
        );
        // JavaScript object keys fold `-0` into `"0"`.
        assert_eq!(
            rotation_label_key(-0.0),
            Some("Video.Player.Rotate Video.Off")
        );
    }

    #[test]
    fn unknown_rotations_have_no_label() {
        for rotation in [45.0, -90.0, 360.0, 90.5, f64::NAN, f64::INFINITY] {
            assert_eq!(rotation_label_key(rotation), None, "rotation {rotation}");
        }
    }

    #[test]
    fn selecting_a_rotation_checks_only_that_option() {
        let update = update_selection(180.0, VISIBLE);
        assert_eq!(
            update.options.map(|option| option.aria_checked),
            ["false", "false", "true", "false"]
        );
        assert_eq!(
            update.options.map(|option| option.chosen),
            [false, false, true, false]
        );
        assert_eq!(
            update.options.map(|option| option.rotation),
            ROTATION_OPTIONS
        );
        assert_eq!(update.focus_index, Some(2));
        assert_eq!(
            update.status_label_key,
            Some("Video.Player.Rotate Video.Upside Down")
        );
        assert_eq!(update.active, Some(true));
    }

    #[test]
    fn zero_rotation_is_not_active() {
        let update = update_selection(0.0, VISIBLE);
        assert_eq!(update.focus_index, Some(0));
        assert_eq!(update.active, Some(false));
        assert_eq!(
            update.status_label_key,
            Some("Video.Player.Rotate Video.Off")
        );
    }

    #[test]
    fn hidden_menu_does_not_take_focus() {
        assert_eq!(update_selection(90.0, HIDDEN).focus_index, None);
        // Only the selected option's visibility matters.
        let partly = [true, false, true, true];
        assert_eq!(update_selection(90.0, partly).focus_index, None);
        assert_eq!(update_selection(270.0, partly).focus_index, Some(3));
    }

    #[test]
    fn unknown_rotation_unchecks_all_and_sets_no_status() {
        let update = update_selection(45.0, VISIBLE);
        assert!(update.options.iter().all(|option| !option.chosen));
        assert_eq!(update.focus_index, None);
        assert_eq!(update.status_label_key, None);
        assert_eq!(update.active, None);
    }

    #[test]
    fn submenu_open_hides_the_entry() {
        assert!(entry_hidden(true));
        assert!(!entry_hidden(false));
    }

    #[test]
    fn constants_match_the_source() {
        assert_eq!(ROTATION_OPTIONS, [0.0, 90.0, 180.0, 270.0]);
        assert_eq!(MENU_LABEL_KEY, "Video.Player.Rotate Video.Rotate Video");
        assert_eq!(BACK_LABEL_KEY, "BACK");
        assert_eq!(
            BUTTON_CLASSES,
            ["rotate-video-button", "shaka-tooltip-status"]
        );
        assert_eq!(MENU_CLASS, "rotate-video-menu");
    }
}

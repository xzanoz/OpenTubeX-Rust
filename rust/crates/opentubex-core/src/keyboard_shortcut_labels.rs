//! Port of `src/renderer/helpers/keyboardShortcutLabels.js`.
//!
//! The caller supplies the translator `t` (the renderer's i18n function)
//! and whether this is a Capacitor build; the label keys and shortcut
//! names, and their order, are the module's own. There is no direct
//! JavaScript unit test for this module; the tests below are written from
//! the branches of the source.

/// One row per labelled shortcut: the translation key of its label, the
/// shortcut names that carry that label, and whether the row is left out
/// on Capacitor, where there is no full-window mode to toggle.
pub const KEYBOARD_SHORTCUT_LABEL_ROWS: &[(&str, &[&str], bool)] = &[
    ("CommandPalette.Open", &["OPEN_COMMAND_PALETTE"], false),
    (
        "KeyboardShortcutPrompt.Show Keyboard Shortcuts",
        &["SHOW_SHORTCUTS"],
        false,
    ),
    (
        "KeyboardShortcutPrompt.History Backward",
        &["HISTORY_BACKWARD", "HISTORY_BACKWARD_ALT_MAC"],
        false,
    ),
    (
        "KeyboardShortcutPrompt.History Forward",
        &["HISTORY_FORWARD", "HISTORY_FORWARD_ALT_MAC"],
        false,
    ),
    (
        "KeyboardShortcutPrompt.Navigate to Settings",
        &["NAVIGATE_TO_SETTINGS"],
        false,
    ),
    (
        "Downloads.Open Downloads",
        &["NAVIGATE_TO_DOWNLOADS"],
        false,
    ),
    (
        "KeyboardShortcutPrompt.Navigate to History",
        &["NAVIGATE_TO_HISTORY", "NAVIGATE_TO_HISTORY_MAC"],
        false,
    ),
    (
        "KeyboardShortcutPrompt.Refresh Subscriptions",
        &["REFRESH_SUBSCRIPTIONS"],
        false,
    ),
    ("KeyboardShortcutPrompt.New Window", &["NEW_WINDOW"], false),
    (
        "KeyboardShortcutPrompt.Reopen Closed Window",
        &["RESTORE_CLOSED_WINDOW"],
        false,
    ),
    ("KeyboardShortcutPrompt.New Tab", &["NEW_TAB"], false),
    (
        "KeyboardShortcutPrompt.New Incognito Tab",
        &["NEW_INCOGNITO_TAB"],
        false,
    ),
    ("KeyboardShortcutPrompt.Close Tab", &["CLOSE_TAB"], false),
    (
        "KeyboardShortcutPrompt.Reload Tab",
        &["RELOAD_TAB", "RELOAD_TAB_ALT"],
        false,
    ),
    (
        "KeyboardShortcutPrompt.Reopen Closed Tab",
        &["RESTORE_CLOSED_TAB"],
        false,
    ),
    ("KeyboardShortcutPrompt.Next Tab", &["NEXT_TAB"], false),
    ("KeyboardShortcutPrompt.Previous Tab", &["PREV_TAB"], false),
    (
        "KeyboardShortcutPrompt.Switch to Tab",
        &["SWITCH_TO_TAB"],
        false,
    ),
    ("Tab Organizer.Title", &["OPEN_TAB_ORGANIZER"], false),
    (
        "KeyboardShortcutPrompt.Toggle Tab Orientation",
        &["TOGGLE_TAB_ORIENTATION"],
        false,
    ),
    (
        "KeyboardShortcutPrompt.Minimize Window",
        &["MINIMIZE_WINDOW"],
        false,
    ),
    (
        "KeyboardShortcutPrompt.Close Window",
        &["CLOSE_WINDOW"],
        false,
    ),
    (
        "KeyboardShortcutPrompt.Toggle Developer Tools",
        &["TOGGLE_DEVTOOLS"],
        false,
    ),
    ("KeyboardShortcutPrompt.Reset Zoom", &["RESET_ZOOM"], false),
    ("KeyboardShortcutPrompt.Zoom In", &["ZOOM_IN"], false),
    ("KeyboardShortcutPrompt.Zoom Out", &["ZOOM_OUT"], false),
    (
        "KeyboardShortcutPrompt.Focus Search",
        &[
            "FOCUS_SEARCH",
            "FOCUS_SEARCH_ALT",
            "FOCUS_SEARCH_ALT_MAC",
            "FOCUS_SEARCH_ALT_SLASH",
        ],
        false,
    ),
    (
        "KeyboardShortcutPrompt.Search in New Window",
        &["SEARCH_IN_NEW_WINDOW"],
        false,
    ),
    (
        "KeyboardShortcutPrompt.Find in Page",
        &["FIND_IN_PAGE"],
        false,
    ),
    (
        "KeyboardShortcutPrompt.Find Next Match",
        &["FIND_NEXT", "FIND_NEXT_ALT", "FIND_NEXT_ALT_ENTER"],
        false,
    ),
    (
        "KeyboardShortcutPrompt.Find Previous Match",
        &[
            "FIND_PREVIOUS",
            "FIND_PREVIOUS_ALT",
            "FIND_PREVIOUS_ALT_ENTER",
        ],
        false,
    ),
    ("Share.Copy Link", &["COPY_CURRENT_URL"], false),
    ("KeyboardShortcutPrompt.Refresh", &["REFRESH"], false),
    (
        "KeyboardShortcutPrompt.Mark Seen or Watched",
        &["MARK_SEEN_OR_WATCHED"],
        false,
    ),
    ("KeyboardShortcutPrompt.Captions", &["CAPTIONS"], false),
    (
        "KeyboardShortcutPrompt.Theatre Mode",
        &["THEATRE_MODE"],
        false,
    ),
    ("KeyboardShortcutPrompt.Fullscreen", &["FULLSCREEN"], false),
    ("KeyboardShortcutPrompt.Full Window", &["FULLWINDOW"], true),
    (
        "KeyboardShortcutPrompt.Picture in Picture",
        &["PICTURE_IN_PICTURE"],
        false,
    ),
    ("KeyboardShortcutPrompt.Mute", &["MUTE"], false),
    ("KeyboardShortcutPrompt.Volume Up", &["VOLUME_UP"], false),
    (
        "KeyboardShortcutPrompt.Volume Down",
        &["VOLUME_DOWN"],
        false,
    ),
    (
        "KeyboardShortcutPrompt.Take Screenshot",
        &["TAKE_SCREENSHOT"],
        false,
    ),
    (
        "KeyboardShortcutPrompt.Video Zoom In",
        &["VIDEO_ZOOM_IN"],
        false,
    ),
    (
        "KeyboardShortcutPrompt.Video Zoom Out",
        &["VIDEO_ZOOM_OUT"],
        false,
    ),
    (
        "KeyboardShortcutPrompt.Rotate Video Clockwise",
        &["ROTATE_VIDEO_CLOCKWISE"],
        false,
    ),
    (
        "KeyboardShortcutPrompt.Rotate Video Counterclockwise",
        &["ROTATE_VIDEO_COUNTERCLOCKWISE"],
        false,
    ),
    ("KeyboardShortcutPrompt.Stats", &["STATS"], false),
    (
        "KeyboardShortcutPrompt.Toggle Quick Bookmark",
        &["TOGGLE_QUICK_BOOKMARK"],
        false,
    ),
    (
        "User Playlists.Add to Playlist",
        &["OPEN_ADD_TO_PLAYLIST"],
        false,
    ),
    (
        "Video.Player.Timestamp Notes.Take Note",
        &["TAKE_TIMESTAMP_NOTE"],
        false,
    ),
    (
        "Video.Player.Timestamp Notes.Add Marker",
        &["ADD_TIMESTAMP_MARKER"],
        false,
    ),
    ("Video.Player.Hide Video", &["TOGGLE_HIDE_VIDEO"], false),
    ("KeyboardShortcutPrompt.Play", &["PLAY", "PLAY_ALT"], false),
    (
        "KeyboardShortcutPrompt.Large Rewind",
        &["LARGE_REWIND"],
        false,
    ),
    (
        "KeyboardShortcutPrompt.Large Fast Forward",
        &["LARGE_FAST_FORWARD"],
        false,
    ),
    (
        "KeyboardShortcutPrompt.Small Rewind",
        &["SMALL_REWIND"],
        false,
    ),
    (
        "KeyboardShortcutPrompt.Small Fast Forward",
        &["SMALL_FAST_FORWARD"],
        false,
    ),
    (
        "KeyboardShortcutPrompt.Decrease Video Speed",
        &["DECREASE_VIDEO_SPEED", "DECREASE_VIDEO_SPEED_ALT"],
        false,
    ),
    (
        "KeyboardShortcutPrompt.Increase Video Speed",
        &["INCREASE_VIDEO_SPEED", "INCREASE_VIDEO_SPEED_ALT"],
        false,
    ),
    (
        "KeyboardShortcutPrompt.Toggle Normal Playback Speed",
        &["TOGGLE_NORMAL_PLAYBACK_SPEED"],
        false,
    ),
    (
        "KeyboardShortcutPrompt.Toggle Skip Silence",
        &["TOGGLE_SKIP_SILENCE"],
        false,
    ),
    (
        "KeyboardShortcutPrompt.Set A-B Repeat Point A",
        &["SET_AB_REPEAT_START"],
        false,
    ),
    (
        "KeyboardShortcutPrompt.Set A-B Repeat Point B",
        &["SET_AB_REPEAT_END"],
        false,
    ),
    (
        "KeyboardShortcutPrompt.Clear A-B Repeat",
        &["CLEAR_AB_REPEAT"],
        false,
    ),
    ("KeyboardShortcutPrompt.Home", &["HOME"], false),
    ("KeyboardShortcutPrompt.End", &["END"], false),
    ("KeyboardShortcutPrompt.Undo Seek", &["UNDO_SEEK"], false),
    ("KeyboardShortcutPrompt.Redo Seek", &["REDO_SEEK"], false),
    (
        "KeyboardShortcutPrompt.Skip by Tenths",
        &["SKIP_N_TENTHS"],
        false,
    ),
    (
        "KeyboardShortcutPrompt.Last Chapter",
        &["LAST_CHAPTER"],
        false,
    ),
    (
        "KeyboardShortcutPrompt.Next Chapter",
        &["NEXT_CHAPTER"],
        false,
    ),
    ("KeyboardShortcutPrompt.Last Frame", &["LAST_FRAME"], false),
    ("KeyboardShortcutPrompt.Next Frame", &["NEXT_FRAME"], false),
    (
        "KeyboardShortcutPrompt.Skip to Next Video",
        &["SKIP_TO_NEXT"],
        false,
    ),
    (
        "KeyboardShortcutPrompt.Skip to Previous Video",
        &["SKIP_TO_PREV"],
        false,
    ),
    (
        "Video.Player.SponsorBlock.StartSegmentNow",
        &["START_SPONSORBLOCK_SEGMENT"],
        false,
    ),
    (
        "Video.Player.SponsorBlock.SetSegmentEndNow",
        &["END_SPONSORBLOCK_SEGMENT"],
        false,
    ),
    (
        "Video.Player.SponsorBlock.OpenSubmissionMenu",
        &["OPEN_SPONSORBLOCK_SUBMISSION_MENU"],
        false,
    ),
    (
        "Video.Player.SponsorBlock.CancelCurrentSegment",
        &["CANCEL_SPONSORBLOCK_SEGMENT"],
        false,
    ),
    (
        "Video.Player.SponsorBlock.ClearSegments",
        &["CLEAR_SPONSORBLOCK_SEGMENTS"],
        false,
    ),
];

/// The label of every keyboard shortcut, in display order, each with the
/// shortcut names it labels. `t` translates a label key; `is_capacitor`
/// drops the full-window row, as in JavaScript.
pub fn keyboard_shortcut_label_mappings(
    t: impl Fn(&str) -> String,
    is_capacitor: bool,
) -> Vec<(String, Vec<&'static str>)> {
    KEYBOARD_SHORTCUT_LABEL_ROWS
        .iter()
        .filter(|(_, _, non_capacitor_only)| !is_capacitor || !non_capacitor_only)
        .map(|(label_key, names, _)| (t(label_key), names.to_vec()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn identity(key: &str) -> String {
        key.to_string()
    }

    #[test]
    fn every_row_is_listed_in_javascript_order() {
        let mappings = keyboard_shortcut_label_mappings(identity, false);
        assert_eq!(mappings.len(), 81);
        assert_eq!(
            mappings[0],
            (
                "CommandPalette.Open".to_string(),
                vec!["OPEN_COMMAND_PALETTE"]
            )
        );
        assert_eq!(
            mappings[26],
            (
                "KeyboardShortcutPrompt.Focus Search".to_string(),
                vec![
                    "FOCUS_SEARCH",
                    "FOCUS_SEARCH_ALT",
                    "FOCUS_SEARCH_ALT_MAC",
                    "FOCUS_SEARCH_ALT_SLASH"
                ]
            )
        );
        assert_eq!(
            mappings[80],
            (
                "Video.Player.SponsorBlock.ClearSegments".to_string(),
                vec!["CLEAR_SPONSORBLOCK_SEGMENTS"]
            )
        );
    }

    #[test]
    fn capacitor_drops_only_the_full_window_row() {
        let desktop = keyboard_shortcut_label_mappings(identity, false);
        let capacitor = keyboard_shortcut_label_mappings(identity, true);
        assert_eq!(capacitor.len(), desktop.len() - 1);
        assert!(desktop
            .iter()
            .any(|(_, names)| names == &vec!["FULLWINDOW"]));
        assert!(!capacitor
            .iter()
            .any(|(_, names)| names.contains(&"FULLWINDOW")));
        // The rows around it keep their order.
        let fullscreen = capacitor
            .iter()
            .position(|(_, names)| names == &vec!["FULLSCREEN"])
            .unwrap();
        assert_eq!(capacitor[fullscreen + 1].1, vec!["PICTURE_IN_PICTURE"]);
    }

    #[test]
    fn labels_come_from_the_translator() {
        let mappings = keyboard_shortcut_label_mappings(|key| format!("<{key}>"), false);
        assert_eq!(mappings[31].0, "<Share.Copy Link>");
        assert_eq!(mappings[31].1, vec!["COPY_CURRENT_URL"]);
    }
}

//! Port of `src/renderer/helpers/controlBarButtons.js`.
//! The unit tests mirror `tests/unit/control-bar-buttons.test.mjs`,
//! plus a derived case for the preview menu buttons.
//!
//! The `mobile` and `capacitor` parameters stand in for the original's
//! `process.env.IS_CAPACITOR` default.

/// One button at the end of the player's control bar. Mobile players
/// always use the compact layout, which never shows the desktop-only
/// buttons. The chapters button stays next to the time, wherever it
/// is in the order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ControlBarButtonDefinition {
    pub id: &'static str,
    pub label_key: &'static str,
    pub icon: [&'static str; 2],
    pub desktop_only: bool,
    pub required: bool,
}

const fn button(
    id: &'static str,
    label_key: &'static str,
    icon: &'static str,
    desktop_only: bool,
) -> ControlBarButtonDefinition {
    ControlBarButtonDefinition {
        id,
        label_key,
        icon: ["fas", icon],
        desktop_only,
        required: false,
    }
}

pub const CONTROL_BAR_BUTTON_DEFINITIONS: [ControlBarButtonDefinition; 16] = [
    button("chapters", "Chapters.Chapters", "list", false),
    button(
        "quality",
        "Settings.Interface Customizer.Resolution",
        "sliders",
        true,
    ),
    button("audioTracks", "Video.Player.Audio Tracks", "podcast", true),
    button(
        "playbackRate",
        "Settings.Player Settings.Playback Speed",
        "gauge",
        true,
    ),
    button(
        "loop",
        "Settings.Interface Customizer.Loop",
        "retweet",
        true,
    ),
    button("screenshot", "Video.Player.Take Screenshot", "camera", true),
    button(
        "timestampNote",
        "Video.Player.Timestamp Notes.Take Note",
        "note-sticky",
        true,
    ),
    // Phones can add it too, for marking moments without opening the menu
    button(
        "timestampMarker",
        "Video.Player.Timestamp Notes.Add Marker",
        "flag",
        false,
    ),
    button("autoplay", "Video.Autoplay", "autoplay", true),
    button("hideVideo", "Video.Player.Hide Video", "video-slash", true),
    button(
        "captions",
        "Settings.Player Settings.Caption Appearance.Captions",
        "closed-captioning",
        false,
    ),
    ControlBarButtonDefinition {
        required: true,
        ..button(
            "menu",
            "Settings.Interface Customizer.Player Menu",
            "gear",
            false,
        )
    },
    button(
        "pictureInPicture",
        "Settings.Player Settings.Default Viewing Mode.Picture in Picture",
        "picture-in-picture",
        false,
    ),
    button(
        "theatreMode",
        "Video.Player.Theatre Mode",
        "theatre-mode",
        true,
    ),
    button(
        "fullWindow",
        "Video.Player.Full Window",
        "full-window",
        true,
    ),
    button(
        "fullscreen",
        "Settings.Interface Customizer.Fullscreen",
        "fullscreen",
        false,
    ),
];

pub fn get_control_bar_button_definitions(
    mobile: bool,
) -> Vec<&'static ControlBarButtonDefinition> {
    CONTROL_BAR_BUTTON_DEFINITIONS
        .iter()
        .filter(|definition| !mobile || !definition.desktop_only)
        .collect()
}

/// Matches the layout each platform had before the buttons were
/// customizable.
pub fn get_default_control_bar_buttons(mobile: bool) -> &'static [&'static str] {
    if mobile {
        &[
            "chapters",
            "captions",
            "pictureInPicture",
            "menu",
            "fullscreen",
        ]
    } else {
        &[
            "chapters",
            "screenshot",
            "autoplay",
            "captions",
            "menu",
            "pictureInPicture",
            "theatreMode",
            "fullWindow",
            "fullscreen",
        ]
    }
}

/// Buttons of the full control bar that are not on it, which the
/// player menu offers instead. Capacitor tablets and TVs also use the
/// full control bar, although their customizer only offers the
/// compact buttons, so the desktop-only buttons that they support
/// stay reachable this way.
pub fn get_removed_control_bar_buttons(
    control_bar_buttons: &[&str],
    capacitor: bool,
) -> Vec<&'static str> {
    get_control_bar_button_definitions(false)
        .iter()
        .map(|definition| definition.id)
        .filter(|id| !control_bar_buttons.contains(id) && (!capacitor || *id != "fullWindow"))
        .collect()
}

/// Removed control bar buttons that the Interface Customizer previews
/// in the player menu, in their definition order. Captions have their
/// own menu entry, and fullscreen has none. On Capacitor, phones use
/// the compact menu, which always has autoplay but no theatre mode,
/// and tablets and TVs only show theatre mode in wide players, so the
/// preview leaves it out there.
pub fn get_preview_menu_control_bar_buttons(
    control_bar_buttons: &[&str],
    capacitor: bool,
) -> Vec<&'static str> {
    get_removed_control_bar_buttons(control_bar_buttons, capacitor)
        .into_iter()
        .filter(|id| {
            *id != "captions" && *id != "fullscreen" && !(capacitor && *id == "theatreMode")
        })
        .collect()
}

/// Removes unknown and duplicate buttons while preserving the
/// selected order. The player menu holds every other control, so it
/// is always kept. `None` mirrors a non-array value, which falls back
/// to the defaults, and a `None` entry mirrors a non-string one.
pub fn normalize_control_bar_buttons(
    value: Option<&[Option<&str>]>,
    mobile: bool,
) -> Vec<&'static str> {
    let Some(value) = value else {
        return get_default_control_bar_buttons(mobile).to_vec();
    };
    let definitions = get_control_bar_button_definitions(mobile);
    let mut buttons: Vec<&'static str> = Vec::new();
    for id in value.iter().flatten() {
        if let Some(definition) = definitions.iter().find(|definition| definition.id == *id) {
            if !buttons.contains(&definition.id) {
                buttons.push(definition.id);
            }
        }
    }
    if !buttons.contains(&"menu") {
        buttons.push("menu");
    }
    buttons
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(definitions: Vec<&ControlBarButtonDefinition>) -> Vec<&str> {
        definitions.iter().map(|definition| definition.id).collect()
    }

    // Mirrors tests/unit/control-bar-buttons.test.mjs.
    #[test]
    fn mobile_only_offers_the_buttons_of_its_compact_control_bar() {
        assert_eq!(
            ids(get_control_bar_button_definitions(true)),
            [
                "chapters",
                "timestampMarker",
                "captions",
                "menu",
                "pictureInPicture",
                "fullscreen"
            ]
        );
        assert_eq!(
            ids(get_control_bar_button_definitions(false)),
            CONTROL_BAR_BUTTON_DEFINITIONS
                .iter()
                .map(|definition| definition.id)
                .collect::<Vec<_>>()
        );
        assert_eq!(
            normalize_control_bar_buttons(
                Some(&[
                    Some("fullscreen"),
                    Some("theatreMode"),
                    Some("menu"),
                    Some("autoplay")
                ]),
                true,
            ),
            ["fullscreen", "menu"]
        );
    }

    #[test]
    fn the_player_menu_offers_the_buttons_that_are_not_on_the_full_control_bar() {
        let menu_controls = ["quality", "audioTracks", "playbackRate", "loop"];
        assert_eq!(
            get_removed_control_bar_buttons(get_default_control_bar_buttons(false), false),
            [
                &menu_controls[..],
                &["timestampNote", "timestampMarker", "hideVideo"]
            ]
            .concat()
        );
        assert_eq!(
            get_removed_control_bar_buttons(&["captions", "menu", "fullscreen"], false),
            [
                "chapters",
                "quality",
                "audioTracks",
                "playbackRate",
                "loop",
                "screenshot",
                "timestampNote",
                "timestampMarker",
                "autoplay",
                "hideVideo",
                "pictureInPicture",
                "theatreMode",
                "fullWindow",
            ]
        );
        let mut with_quality_and_loop = vec!["quality", "loop"];
        with_quality_and_loop.extend(get_default_control_bar_buttons(false));
        assert_eq!(
            get_removed_control_bar_buttons(&with_quality_and_loop, false),
            [
                "audioTracks",
                "playbackRate",
                "timestampNote",
                "timestampMarker",
                "hideVideo"
            ]
        );
        // Capacitor tablets and TVs use the full control bar with the compact buttons,
        // and have no full-window mode
        assert_eq!(
            get_removed_control_bar_buttons(get_default_control_bar_buttons(true), true),
            [
                &menu_controls[..],
                &[
                    "screenshot",
                    "timestampNote",
                    "timestampMarker",
                    "autoplay",
                    "hideVideo",
                    "theatreMode"
                ],
            ]
            .concat()
        );
    }

    #[test]
    fn keeps_a_custom_order_discards_invalid_entries_and_always_keeps_the_menu() {
        assert_eq!(
            normalize_control_bar_buttons(
                Some(&[
                    Some("fullscreen"),
                    None,
                    Some("captions"),
                    Some("fullscreen"),
                    Some("unknown"),
                    None,
                    Some("menu"),
                ]),
                false,
            ),
            ["fullscreen", "captions", "menu"]
        );
        assert_eq!(
            normalize_control_bar_buttons(Some(&[Some("fullscreen")]), false),
            ["fullscreen", "menu"]
        );
        assert_eq!(normalize_control_bar_buttons(Some(&[]), true), ["menu"]);
    }

    // Derived from getPreviewMenuControlBarButtons, which the
    // JavaScript test does not import.
    #[test]
    fn the_preview_menu_leaves_out_captions_fullscreen_and_capacitor_theatre_mode() {
        assert_eq!(
            get_preview_menu_control_bar_buttons(get_default_control_bar_buttons(false), false),
            [
                "quality",
                "audioTracks",
                "playbackRate",
                "loop",
                "timestampNote",
                "timestampMarker",
                "hideVideo"
            ]
        );
        assert_eq!(
            get_preview_menu_control_bar_buttons(&["menu"], true),
            [
                "chapters",
                "quality",
                "audioTracks",
                "playbackRate",
                "loop",
                "screenshot",
                "timestampNote",
                "timestampMarker",
                "autoplay",
                "hideVideo",
                "pictureInPicture",
            ]
        );
        assert_eq!(
            normalize_control_bar_buttons(None, true),
            get_default_control_bar_buttons(true)
        );
    }
}

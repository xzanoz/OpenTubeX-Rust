//! Port of `src/renderer/helpers/playerMenuControls.js`.
//! Tests mirror `tests/unit/player-menu-controls.test.mjs`.
//! Stored values arrive as `Option<&[Option<&str>]>`: the outer `None`
//! is a non-array value, an inner `None` a non-string entry; the caller
//! passes `mobile`/`ios` for the JavaScript build-time platform flags.

/// One player menu control. Controls with a setting key only exist while
/// that setting turns their feature on (`inverted` when the setting
/// disables it). Control bar buttons that are not on the control bar join
/// the menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlayerMenuControlDefinition {
    pub id: &'static str,
    pub label_key: &'static str,
    pub icon: [&'static str; 2],
    pub setting_key: Option<&'static str>,
    pub inverted: bool,
    pub mobile_only: bool,
    pub desktop_only: bool,
    pub unavailable_on_ios: bool,
}

#[allow(clippy::too_many_arguments)]
const fn def(
    id: &'static str,
    label_key: &'static str,
    icon: [&'static str; 2],
    setting_key: Option<&'static str>,
    inverted: bool,
    mobile_only: bool,
    desktop_only: bool,
    unavailable_on_ios: bool,
) -> PlayerMenuControlDefinition {
    PlayerMenuControlDefinition {
        id,
        label_key,
        icon,
        setting_key,
        inverted,
        mobile_only,
        desktop_only,
        unavailable_on_ios,
    }
}

pub const PLAYER_MENU_CONTROL_DEFINITIONS: &[PlayerMenuControlDefinition] = &[
    def(
        "audioTracks",
        "Video.Player.Audio Tracks",
        ["fas", "podcast"],
        None,
        false,
        false,
        false,
        false,
    ),
    def(
        "captions",
        "Settings.Player Settings.Caption Appearance.Captions",
        ["fas", "closed-captioning"],
        None,
        false,
        false,
        false,
        false,
    ),
    def(
        "playbackRate",
        "Settings.Player Settings.Playback Speed",
        ["fas", "gauge"],
        None,
        false,
        false,
        false,
        false,
    ),
    def(
        "quality",
        "Settings.Interface Customizer.Resolution",
        ["fas", "sliders"],
        None,
        false,
        false,
        false,
        false,
    ),
    def(
        "sleepTimer",
        "Video.Player.Sleep Timer.Sleep Timer",
        ["fas", "clock"],
        None,
        false,
        false,
        false,
        false,
    ),
    def(
        "autoplay",
        "Video.Autoplay",
        ["fas", "autoplay"],
        None,
        false,
        false,
        false,
        false,
    ),
    def(
        "seekHistory",
        "Video.Player.Seek History.Seek History",
        ["fas", "clock-rotate-left"],
        Some("enableSeekHistory"),
        false,
        false,
        false,
        false,
    ),
    def(
        "chapters",
        "Chapters.Chapters",
        ["fas", "list"],
        None,
        false,
        false,
        false,
        false,
    ),
    def(
        "skipSilence",
        "Settings.Player Settings.Skip Silence",
        ["fas", "forward-step"],
        Some("showSkipSilenceButton"),
        false,
        false,
        false,
        true,
    ),
    def(
        "voiceOverTranslation",
        "Settings.Player Settings.Voice-over Translation.Title",
        ["fas", "language"],
        None,
        false,
        false,
        false,
        true,
    ),
    def(
        "musicVisualizer",
        "Settings.Player Settings.Music Visualizer",
        ["fas", "music"],
        None,
        false,
        false,
        false,
        false,
    ),
    def(
        "musicMode",
        "Video.Player.Music Mode",
        ["fas", "headphones"],
        Some("showMusicModeToggle"),
        false,
        false,
        false,
        false,
    ),
    def(
        "ambientMode",
        "Global.Ambient Mode",
        ["fas", "sun"],
        None,
        false,
        false,
        false,
        false,
    ),
    def(
        "lightsOff",
        "Settings.Player Settings.Lights Off",
        ["fas", "moon"],
        Some("showLightsOffToggle"),
        false,
        false,
        false,
        false,
    ),
    def(
        "hideVideo",
        "Video.Player.Hide Video",
        ["fas", "video-slash"],
        Some("showHideVideoToggle"),
        false,
        false,
        false,
        false,
    ),
    def(
        "videoZoom",
        "Video.Player.Zoom.Zoom",
        ["fas", "magnifying-glass"],
        Some("enableVideoZoom"),
        false,
        false,
        false,
        false,
    ),
    def(
        "mirrorVideo",
        "Settings.Player Settings.Mirror Video",
        ["fas", "flip-horizontal"],
        Some("showMirrorVideoToggle"),
        false,
        false,
        false,
        false,
    ),
    def(
        "rotateVideo",
        "Video.Player.Rotate Video.Rotate Video",
        ["fas", "rotate-right"],
        Some("showRotateVideoMenu"),
        false,
        false,
        false,
        false,
    ),
    def(
        "volumeBoost",
        "Video.Player.Volume Boost.Volume Boost",
        ["fas", "volume-high"],
        Some("showVolumeBoostToggle"),
        false,
        false,
        false,
        true,
    ),
    def(
        "monoAudio",
        "Settings.Player Settings.Mono Audio",
        ["fas", "speaker"],
        Some("showMonoAudioToggle"),
        false,
        false,
        false,
        true,
    ),
    def(
        "loop",
        "Settings.Interface Customizer.Loop",
        ["fas", "retweet"],
        None,
        false,
        false,
        false,
        false,
    ),
    def(
        "abRepeat",
        "Video.Player.A-B Repeat.A-B Repeat",
        ["fas", "right-left"],
        Some("disableAbRepeat"),
        true,
        false,
        false,
        false,
    ),
    def(
        "screenshot",
        "Video.Player.Take Screenshot",
        ["fas", "camera"],
        Some("enableScreenshot"),
        false,
        false,
        false,
        false,
    ),
    def(
        "timestampNote",
        "Video.Player.Timestamp Notes.Take Note",
        ["fas", "note-sticky"],
        Some("enableTimestampNotes"),
        false,
        false,
        false,
        false,
    ),
    def(
        "timestampMarker",
        "Video.Player.Timestamp Notes.Add Marker",
        ["fas", "flag"],
        Some("enableTimestampNotes"),
        false,
        false,
        false,
        false,
    ),
    def(
        "lockControls",
        "Video.Player.Lock Controls.Lock Controls",
        ["fas", "lock"],
        None,
        false,
        true,
        false,
        true,
    ),
    def(
        "pictureInPicture",
        "Settings.Player Settings.Default Viewing Mode.Picture in Picture",
        ["fas", "picture-in-picture"],
        None,
        false,
        false,
        false,
        false,
    ),
    def(
        "theatreMode",
        "Video.Player.Theatre Mode",
        ["fas", "theatre-mode"],
        None,
        false,
        false,
        true,
        false,
    ),
    def(
        "fullWindow",
        "Video.Player.Full Window",
        ["fas", "full-window"],
        None,
        false,
        false,
        true,
        false,
    ),
];

pub fn get_player_menu_control_definitions(
    mobile: bool,
    ios: bool,
) -> Vec<&'static PlayerMenuControlDefinition> {
    PLAYER_MENU_CONTROL_DEFINITIONS
        .iter()
        .filter(|control| {
            (if mobile {
                !control.desktop_only
            } else {
                !control.mobile_only
            }) && (!ios || !control.unavailable_on_ios)
        })
        .collect()
}

/// The menu order each platform had before it was customizable. The
/// compact menu of phones starts with the playback settings.
pub fn get_default_player_menu_controls(mobile: bool) -> Vec<&'static str> {
    let ids: Vec<&str> = PLAYER_MENU_CONTROL_DEFINITIONS
        .iter()
        .map(|control| control.id)
        .collect();
    if !mobile {
        return ids;
    }
    let first = [
        "quality",
        "playbackRate",
        "captions",
        "audioTracks",
        "sleepTimer",
        "seekHistory",
        "autoplay",
        "chapters",
    ];
    first
        .iter()
        .copied()
        .chain(ids.into_iter().filter(|id| !first.contains(id)))
        .collect()
}

/// Orders every control, so a control keeps its place while it is on the
/// control bar or hidden. Unknown and duplicate entries are removed, and
/// missing controls are added at their default position.
pub fn normalize_player_menu_controls(
    value: Option<&[Option<&str>]>,
    mobile: bool,
) -> Vec<&'static str> {
    let defaults = get_default_player_menu_controls(mobile);
    let Some(value) = value else {
        return defaults;
    };
    let mut order: Vec<&str> = Vec::new();
    for id in value.iter().flatten() {
        if let Some(id) = defaults.iter().find(|default| **default == *id) {
            if !order.contains(id) {
                order.push(id);
            }
        }
    }
    for (index, id) in defaults.iter().enumerate() {
        if order.contains(id) {
            continue;
        }
        let previous = defaults[..index]
            .iter()
            .rev()
            .find(|other| order.contains(other));
        let at = match previous {
            None => 0,
            Some(previous) => order.iter().position(|other| other == previous).unwrap() + 1,
        };
        order.insert(at, id);
    }
    order
}

/// Removes unknown and duplicate controls.
pub fn normalize_hidden_player_menu_controls(value: Option<&[Option<&str>]>) -> Vec<&'static str> {
    let Some(value) = value else {
        return Vec::new();
    };
    let mut hidden: Vec<&str> = Vec::new();
    for id in value.iter().flatten() {
        if let Some(control) = PLAYER_MENU_CONTROL_DEFINITIONS
            .iter()
            .find(|control| control.id == *id)
        {
            if !hidden.contains(&control.id) {
                hidden.push(control.id);
            }
        }
    }
    hidden
}

/// Controls on the control bar show there instead, so they are never hidden.
pub fn without_control_bar_buttons<'a>(
    hidden_controls: &[&'a str],
    control_bar_buttons: &[&str],
) -> Vec<&'a str> {
    hidden_controls
        .iter()
        .copied()
        .filter(|id| !control_bar_buttons.contains(id))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_a_custom_order_and_adds_missing_controls_after_their_default_neighbor() {
        let order = normalize_player_menu_controls(
            Some(&[
                Some("loop"),
                Some("unknown"),
                Some("loop"),
                Some("audioTracks"),
                None,
            ]),
            false,
        );
        // The controls that follow loop by default keep following it,
        // before the next custom entry.
        let defaults = get_default_player_menu_controls(false);
        let after_loop = &defaults[defaults.iter().position(|id| *id == "loop").unwrap() + 1..];
        let mut expected = vec!["loop"];
        expected.extend_from_slice(after_loop);
        expected.push("audioTracks");
        assert_eq!(&order[..after_loop.len() + 2], &expected[..]);
        assert_eq!(order.last(), Some(&"monoAudio"));
        let mut sorted = order.clone();
        sorted.sort_unstable();
        let mut sorted_defaults = defaults;
        sorted_defaults.sort_unstable();
        assert_eq!(sorted, sorted_defaults);
    }

    #[test]
    fn hides_only_known_controls_including_ones_with_a_setting_of_their_own() {
        assert!(normalize_hidden_player_menu_controls(None).is_empty());
        assert_eq!(
            normalize_hidden_player_menu_controls(Some(&[
                Some("ambientMode"),
                Some("unknown"),
                Some("lightsOff"),
                Some("ambientMode"),
                Some("sleepTimer"),
            ])),
            ["ambientMode", "lightsOff", "sleepTimer"]
        );
    }
}

//! Mini player control definitions and normalization, ported from
//! `src/renderer/helpers/miniPlayerControls.js`.
//! The JavaScript module has no direct unit test for the normalization
//! (`tests/unit/mini-player-lifecycle.test.mjs` only passes the defaults
//! and `phoneMiniPlayerFitsOneRow` into a lifecycle harness), so the tests
//! below cover each branch of the source instead.
//!
//! Caller boundary: `None` stands for a stored value that is not an array,
//! which falls back to the defaults; non-string entries of a stored array
//! are dropped by the caller, as the JavaScript original filters them out.

/// A playback button the mini players can show, in one row, in saved order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MiniPlayerButtonDefinition {
    pub id: &'static str,
    pub label_key: &'static str,
    pub icon: [&'static str; 2],
    pub required: bool,
}

/// A fixed-place element shown or hidden by a switch instead of ordering.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MiniPlayerSwitchDefinition {
    pub id: &'static str,
    pub label_key: &'static str,
}

const fn button(
    id: &'static str,
    label_key: &'static str,
    icon: [&'static str; 2],
) -> MiniPlayerButtonDefinition {
    MiniPlayerButtonDefinition {
        id,
        label_key,
        icon,
        required: false,
    }
}

pub const MINI_PLAYER_BUTTON_DEFINITIONS: [MiniPlayerButtonDefinition; 5] = [
    button("previous", "Video.Previous", ["fas", "backward-step"]),
    button(
        "rewind",
        "Video.Player.Scroll Mini Player.Rewind 10 seconds",
        ["fas", "rewind-10"],
    ),
    MiniPlayerButtonDefinition {
        required: true,
        ..button(
            "playPause",
            "Settings.Mini Player Controls.Play and Pause",
            ["fas", "play"],
        )
    },
    button(
        "forward",
        "Video.Player.Scroll Mini Player.Forward 10 seconds",
        ["fas", "forward-10"],
    ),
    button("next", "Video.Next", ["fas", "forward-step"]),
];

pub const FLOATING_MINI_PLAYER_SWITCH_DEFINITIONS: [MiniPlayerSwitchDefinition; 2] = [
    MiniPlayerSwitchDefinition {
        id: "title",
        label_key: "Settings.Mini Player Controls.Video Title",
    },
    MiniPlayerSwitchDefinition {
        id: "volume",
        label_key: "Settings.Channel Settings.Volume",
    },
];

pub const PHONE_MINI_PLAYER_SWITCH_DEFINITIONS: [MiniPlayerSwitchDefinition; 1] =
    [MiniPlayerSwitchDefinition {
        id: "title",
        label_key: "Settings.Mini Player Controls.Title and Channel",
    }];

pub const DEFAULT_FLOATING_MINI_PLAYER_CONTROLS: [&str; 4] =
    ["volume", "previous", "playPause", "next"];
pub const DEFAULT_PHONE_MINI_PLAYER_CONTROLS: [&str; 6] = [
    "title",
    "previous",
    "rewind",
    "playPause",
    "forward",
    "next",
];
/// What the Compact mobile mini player switch, which this list replaced,
/// showed without expanding the bar.
pub const COMPACT_PHONE_MINI_PLAYER_CONTROLS: [&str; 2] = ["title", "playPause"];

fn is_button_id(id: &str) -> bool {
    MINI_PLAYER_BUTTON_DEFINITIONS
        .iter()
        .any(|definition| definition.id == id)
}

fn normalize<'a>(
    value: Option<&[&'a str]>,
    defaults: &[&'static str],
    switch_definitions: &[MiniPlayerSwitchDefinition],
) -> Vec<&'a str>
where
    'static: 'a,
{
    let Some(value) = value else {
        return defaults.to_vec();
    };
    let mut ids: Vec<&str> = Vec::new();
    for id in value {
        let known = is_button_id(id)
            || switch_definitions
                .iter()
                .any(|definition| definition.id == *id);
        if known && !ids.contains(id) {
            ids.push(id);
        }
    }
    if !ids.contains(&"playPause") {
        ids.push("playPause");
    }
    ids
}

/// Removes unknown and duplicate entries and keeps the play/pause button.
pub fn normalize_floating_mini_player_controls<'a>(value: Option<&[&'a str]>) -> Vec<&'a str> {
    normalize(
        value,
        &DEFAULT_FLOATING_MINI_PLAYER_CONTROLS,
        &FLOATING_MINI_PLAYER_SWITCH_DEFINITIONS,
    )
}

/// Removes unknown and duplicate entries and keeps the play/pause button.
pub fn normalize_phone_mini_player_controls<'a>(value: Option<&[&'a str]>) -> Vec<&'a str> {
    normalize(
        value,
        &DEFAULT_PHONE_MINI_PLAYER_CONTROLS,
        &PHONE_MINI_PLAYER_SWITCH_DEFINITIONS,
    )
}

/// The playback buttons of a list, in their order.
pub fn get_mini_player_buttons<'a>(controls: &[&'a str]) -> Vec<&'a str> {
    controls
        .iter()
        .copied()
        .filter(|id| is_button_id(id))
        .collect()
}

/// Whether the phone bar fits its buttons in one row: beside the title when
/// there are few, and always without the title, which leaves them its space.
pub fn phone_mini_player_fits_one_row(controls: &[&str]) -> bool {
    !controls.contains(&"title") || get_mini_player_buttons(controls).len() <= 2
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn non_array_values_fall_back_to_the_defaults() {
        assert_eq!(
            normalize_floating_mini_player_controls(None),
            DEFAULT_FLOATING_MINI_PLAYER_CONTROLS
        );
        assert_eq!(
            normalize_phone_mini_player_controls(None),
            DEFAULT_PHONE_MINI_PLAYER_CONTROLS
        );
    }

    #[test]
    fn removes_unknown_and_duplicate_entries_and_keeps_play_pause() {
        assert_eq!(
            normalize_floating_mini_player_controls(Some(&[
                "next", "removed", "next", "volume", "title",
            ])),
            ["next", "volume", "title", "playPause"]
        );
        // The phone bar has no volume switch.
        assert_eq!(
            normalize_phone_mini_player_controls(Some(&["volume", "title", "previous"])),
            ["title", "previous", "playPause"]
        );
        assert_eq!(
            normalize_phone_mini_player_controls(Some(&[])),
            ["playPause"]
        );
    }

    #[test]
    fn buttons_keep_their_order_without_the_switches() {
        assert_eq!(
            get_mini_player_buttons(&DEFAULT_PHONE_MINI_PLAYER_CONTROLS),
            ["previous", "rewind", "playPause", "forward", "next"]
        );
    }

    #[test]
    fn phone_bar_fits_one_row_beside_a_title_only_with_few_buttons() {
        assert!(phone_mini_player_fits_one_row(
            &COMPACT_PHONE_MINI_PLAYER_CONTROLS
        ));
        assert!(phone_mini_player_fits_one_row(&[
            "title",
            "previous",
            "playPause"
        ]));
        assert!(!phone_mini_player_fits_one_row(
            &DEFAULT_PHONE_MINI_PLAYER_CONTROLS
        ));
        assert!(phone_mini_player_fits_one_row(&[
            "previous",
            "rewind",
            "playPause",
            "forward",
            "next"
        ]));
    }
}

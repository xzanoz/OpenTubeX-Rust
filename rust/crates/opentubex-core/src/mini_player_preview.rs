//! The layout decisions of
//! `src/renderer/components/Settings/Appearance/InterfaceCustomizer/MiniPlayerPreview.vue`.
//!
//! Caller boundary: Vue/DOM rendering, the store getters, i18n, and the
//! mini-player control helpers (`getMiniPlayerButtons`,
//! `MINI_PLAYER_BUTTON_DEFINITIONS`, `phoneMiniPlayerFitsOneRow`, whose
//! logic lives in `mini_player_controls`) stay with the caller, which
//! passes the chosen control ids, the button definitions, and the
//! translated labels in. There is no direct JavaScript unit test for
//! this component, so the tests below follow the branches of the source
//! instead.

/// Class on the preview root, beside the layout class.
pub const PREVIEW_CLASS: &str = "miniPlayerPreview";
/// Placeholder cards behind the preview player.
pub const PREVIEW_CARD_COUNT: usize = 6;
/// Placeholder items in the mobile bottom bar.
pub const BOTTOM_BAR_ITEM_COUNT: usize = 4;
/// The play/pause button, shown with a pause icon in the preview and
/// kept between the buttons before and after it when floating.
pub const PLAY_PAUSE_ID: &str = "playPause";
/// Icon parts (`['fas', 'pause']`) the preview shows for play/pause.
pub const PLAY_PAUSE_ICON: [&str; 2] = ["fas", "pause"];

/// Which mini player the preview imitates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PreviewLayout {
    /// The floating mini player of the desktop apps.
    Desktop,
    /// The bar of the mobile apps.
    Mobile,
}

impl PreviewLayout {
    /// The layout class on the preview root.
    pub fn class(self) -> &'static str {
        match self {
            PreviewLayout::Desktop => "desktop",
            PreviewLayout::Mobile => "mobile",
        }
    }

    /// Which store getter's controls the preview shows: the phone
    /// controls on mobile, the floating controls otherwise.
    pub fn controls_source(self) -> &'static str {
        match self {
            PreviewLayout::Mobile => "getPhoneMiniPlayerControls",
            PreviewLayout::Desktop => "getFloatingMiniPlayerControls",
        }
    }

    /// The floating player renders only on desktop; the bar otherwise.
    pub fn shows_floating(self) -> bool {
        self == PreviewLayout::Desktop
    }

    /// The placeholder bottom bar renders only on mobile.
    pub fn shows_bottom_bar(self) -> bool {
        self == PreviewLayout::Mobile
    }
}

/// One button definition as the caller resolved it from
/// `MINI_PLAYER_BUTTON_DEFINITIONS`, with its translated label.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ButtonDefinition {
    pub id: String,
    pub icon: Vec<String>,
    pub label: String,
}

/// One button as the preview renders it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PreviewButton {
    pub id: String,
    /// The definition's icon, except play/pause, which shows pause.
    pub icon: Vec<String>,
    pub label: String,
    /// Whether this is the play/pause button (`previewPlay` class).
    pub is_play_pause: bool,
}

/// The preview buttons for the ids `getMiniPlayerButtons` returned, in
/// order. `None` when an id has no definition, where the original throws
/// destructuring the missing definition.
pub fn preview_buttons(
    button_ids: &[String],
    definitions: &[ButtonDefinition],
) -> Option<Vec<PreviewButton>> {
    button_ids
        .iter()
        .map(|id| {
            let definition = definitions.iter().find(|button| &button.id == id)?;
            let is_play_pause = id == PLAY_PAUSE_ID;
            Some(PreviewButton {
                id: id.clone(),
                icon: if is_play_pause {
                    PLAY_PAUSE_ICON
                        .iter()
                        .map(|part| part.to_string())
                        .collect()
                } else {
                    definition.icon.clone()
                },
                label: definition.label.clone(),
                is_play_pause,
            })
        })
        .collect()
}

/// Whether a control is among the chosen controls (`controls.includes`).
pub fn has_control(controls: &[String], control: &str) -> bool {
    controls.iter().any(|chosen| chosen == control)
}

/// One group of the floating preview's button row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FloatingGroup {
    pub id: &'static str,
    pub buttons: Vec<PreviewButton>,
}

/// The floating row's start/center/end groups, split around play/pause
/// like the floating mini player. Without a play/pause button the
/// original's `findIndex` yields -1 and its slices put every button but
/// the last in `start`, none in `center`, and all of them in `end`;
/// that is reproduced as-is.
pub fn floating_groups(buttons: &[PreviewButton]) -> Vec<FloatingGroup> {
    let center = buttons
        .iter()
        .position(|button| button.id == PLAY_PAUSE_ID)
        .map(|index| index as i64)
        .unwrap_or(-1);
    let slice = |from: i64, to: Option<i64>| -> Vec<PreviewButton> {
        let len = buttons.len() as i64;
        let start = if from < 0 {
            (len + from).max(0)
        } else {
            from.min(len)
        };
        let end = match to {
            None => len,
            Some(to) if to < 0 => (len + to).max(0),
            Some(to) => to.min(len),
        };
        if end <= start {
            Vec::new()
        } else {
            buttons[start as usize..end as usize].to_vec()
        }
    };
    vec![
        FloatingGroup {
            id: "start",
            buttons: slice(0, Some(center)),
        },
        FloatingGroup {
            id: "center",
            buttons: slice(center, Some(center + 1)),
        },
        FloatingGroup {
            id: "end",
            buttons: slice(center + 1, None),
        },
    ]
}

/// The classes of the mobile preview bar beside `previewBar`:
/// `singleRow` when the phone controls fit one row, `untitled` when the
/// title control is off.
pub fn bar_classes(single_row: bool, controls: &[String]) -> Vec<&'static str> {
    let mut classes = Vec::new();
    if single_row {
        classes.push("singleRow");
    }
    if !has_control(controls, "title") {
        classes.push("untitled");
    }
    classes
}

/// The `--preview-buttons` custom property: how many buttons the bar
/// holds.
pub fn preview_buttons_property(buttons: &[PreviewButton]) -> usize {
    buttons.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn definition(id: &str) -> ButtonDefinition {
        ButtonDefinition {
            id: id.to_string(),
            icon: vec!["fas".to_string(), format!("icon-{id}")],
            label: format!("Label {id}"),
        }
    }

    fn buttons(ids: &[&str]) -> Vec<PreviewButton> {
        let definitions: Vec<ButtonDefinition> = ids.iter().map(|id| definition(id)).collect();
        let ids: Vec<String> = ids.iter().map(|id| id.to_string()).collect();
        preview_buttons(&ids, &definitions).unwrap()
    }

    #[test]
    fn layout_picks_controls_and_surface() {
        assert_eq!(PreviewLayout::Desktop.class(), "desktop");
        assert_eq!(
            PreviewLayout::Desktop.controls_source(),
            "getFloatingMiniPlayerControls"
        );
        assert!(PreviewLayout::Desktop.shows_floating());
        assert!(!PreviewLayout::Desktop.shows_bottom_bar());
        assert_eq!(
            PreviewLayout::Mobile.controls_source(),
            "getPhoneMiniPlayerControls"
        );
        assert!(!PreviewLayout::Mobile.shows_floating());
        assert!(PreviewLayout::Mobile.shows_bottom_bar());
    }

    #[test]
    fn play_pause_shows_the_pause_icon() {
        let rendered = buttons(&["previous", "playPause", "next"]);
        assert_eq!(rendered[0].icon, ["fas", "icon-previous"]);
        assert_eq!(rendered[1].icon, ["fas", "pause"]);
        assert!(rendered[1].is_play_pause);
        assert!(!rendered[0].is_play_pause);
        assert_eq!(rendered[2].label, "Label next");
    }

    #[test]
    fn a_missing_definition_fails_like_the_original() {
        assert_eq!(
            preview_buttons(&["nope".to_string()], &[definition("playPause")]),
            None
        );
    }

    #[test]
    fn floating_groups_split_around_play_pause() {
        let groups = floating_groups(&buttons(&["a", "playPause", "b", "c"]));
        let ids: Vec<Vec<&str>> = groups
            .iter()
            .map(|group| {
                group
                    .buttons
                    .iter()
                    .map(|button| button.id.as_str())
                    .collect()
            })
            .collect();
        assert_eq!(groups[0].id, "start");
        assert_eq!(ids, [vec!["a"], vec!["playPause"], vec!["b", "c"]]);
        // Play/pause first or last leaves an empty outer group.
        let groups = floating_groups(&buttons(&["playPause", "b"]));
        assert!(groups[0].buttons.is_empty());
        assert_eq!(groups[2].buttons.len(), 1);
    }

    #[test]
    fn floating_groups_without_play_pause_match_the_js_slices() {
        let groups = floating_groups(&buttons(&["a", "b", "c"]));
        let counts: Vec<usize> = groups.iter().map(|group| group.buttons.len()).collect();
        assert_eq!(counts, [2, 0, 3]);
    }

    #[test]
    fn bar_classes_follow_title_and_single_row() {
        let titled = vec!["title".to_string()];
        assert_eq!(bar_classes(true, &titled), ["singleRow"]);
        assert_eq!(bar_classes(false, &[]), ["untitled"]);
        assert_eq!(bar_classes(true, &[]), ["singleRow", "untitled"]);
        assert!(bar_classes(false, &titled).is_empty());
        assert!(has_control(&titled, "title"));
        assert!(!has_control(&titled, "volume"));
        assert_eq!(preview_buttons_property(&buttons(&["a", "b"])), 2);
    }
}

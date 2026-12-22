//! Port of the pure logic in
//! `src/renderer/components/WatchChannelSettingsButton/WatchChannelSettingsButton.vue`:
//! which per-channel settings the save button offers, their labels and
//! disabled state, and the mobile bottom-sheet rows.
//!
//! Caller boundary: translated labels, the formatted saved value and the
//! `String(...)` forms of current and saved values come from the caller
//! (`None` is a JS `null` current value or an `undefined` saved value).
//! Saving and removing stay with the caller.

/// The settings that can be remembered per channel, in menu order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChannelPreferenceType {
    PlaybackSpeed,
    VideoQuality,
    SubtitlesState,
    Volume,
}

impl ChannelPreferenceType {
    pub fn as_str(self) -> &'static str {
        match self {
            ChannelPreferenceType::PlaybackSpeed => "playbackSpeed",
            ChannelPreferenceType::VideoQuality => "videoQuality",
            ChannelPreferenceType::SubtitlesState => "subtitlesState",
            ChannelPreferenceType::Volume => "volume",
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            ChannelPreferenceType::PlaybackSpeed => "gauge",
            ChannelPreferenceType::VideoQuality => "photo-film",
            ChannelPreferenceType::SubtitlesState => "closed-captioning",
            ChannelPreferenceType::Volume => "volume-high",
        }
    }

    pub fn label_key(self) -> &'static str {
        match self {
            ChannelPreferenceType::PlaybackSpeed => "Video.Save Channel Playback Speed",
            ChannelPreferenceType::VideoQuality => "Video.Save Channel Video Quality",
            ChannelPreferenceType::SubtitlesState => "Video.Save Channel Subtitles State",
            ChannelPreferenceType::Volume => "Video.Save Channel Volume",
        }
    }

    pub fn setting_label_key(self) -> &'static str {
        match self {
            ChannelPreferenceType::PlaybackSpeed => "Settings.Player Settings.Playback Speed",
            ChannelPreferenceType::VideoQuality => "Settings.Channel Settings.Video Quality",
            ChannelPreferenceType::SubtitlesState => "Search Listing.Label.Subtitles",
            ChannelPreferenceType::Volume => "Settings.Channel Settings.Volume",
        }
    }

    pub fn auto_update_key(self) -> &'static str {
        match self {
            ChannelPreferenceType::PlaybackSpeed => "autoUpdateChannelPlaybackSpeeds",
            ChannelPreferenceType::VideoQuality => "autoUpdateChannelVideoQualities",
            ChannelPreferenceType::SubtitlesState => "autoUpdateChannelSubtitlesStates",
            ChannelPreferenceType::Volume => "autoUpdateChannelVolumes",
        }
    }
}

pub const CHANNEL_PREFERENCE_TYPES: [ChannelPreferenceType; 4] = [
    ChannelPreferenceType::PlaybackSpeed,
    ChannelPreferenceType::VideoQuality,
    ChannelPreferenceType::SubtitlesState,
    ChannelPreferenceType::Volume,
];

/// The store getter that reads an auto-update key:
/// `get` plus the key with its first letter upper-cased.
pub fn auto_update_getter_name(auto_update_key: &str) -> String {
    let mut chars = auto_update_key.chars();
    match chars.next() {
        Some(first) => format!(
            "get{}{}",
            first.to_uppercase().collect::<String>(),
            chars.as_str()
        ),
        None => "get".to_string(),
    }
}

/// Caller-supplied state for one preference type.
#[derive(Debug, Clone, Copy)]
pub struct ActionInput<'a> {
    pub preference_type: ChannelPreferenceType,
    /// The type applies to the playing media (the `types` prop).
    pub included: bool,
    /// The setting saves on its own, so it needs no button.
    pub auto_update: bool,
    /// `String(current)`, `None` while the player value is still null.
    pub current: Option<&'a str>,
    /// `String(savedValue)`, `None` when nothing is saved.
    pub saved_value: Option<&'a str>,
    /// The translated save label.
    pub label: &'a str,
    /// The translated setting name.
    pub setting_label: &'a str,
    /// The translated already-set label, with setting and value filled in.
    pub already_set_label: &'a str,
    /// The formatted saved value, empty when nothing is saved.
    pub formatted_value: &'a str,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Action {
    pub preference_type: ChannelPreferenceType,
    pub label: String,
    pub setting_label: String,
    pub icon: &'static str,
    pub saved: bool,
    pub disabled: bool,
}

/// The offered actions, in `CHANNEL_PREFERENCE_TYPES` order as given.
/// Nothing is offered while channel settings are disabled or the channel
/// is unknown (empty id). Volume is never offered on Capacitor, where
/// phones keep the system volume.
pub fn actions(
    channel_settings_enabled: bool,
    channel_id: &str,
    is_capacitor: bool,
    inputs: &[ActionInput<'_>],
) -> Vec<Action> {
    if !channel_settings_enabled || channel_id.is_empty() {
        return Vec::new();
    }
    inputs
        .iter()
        .filter(|input| {
            input.included
                && !input.auto_update
                && (input.preference_type != ChannelPreferenceType::Volume || !is_capacitor)
        })
        .map(|input| {
            let saved = input.saved_value.is_some();
            // Player-driven values stay null until initialization
            // finishes; keep the action disabled so the parent handler
            // cannot silently no-op.
            let is_already_current = match (input.current, input.saved_value) {
                (Some(current), Some(saved_value)) => saved_value == current,
                _ => false,
            };
            let label = if is_already_current {
                input.already_set_label.to_string()
            } else if saved {
                format!("{}: {}", input.label, input.formatted_value)
            } else {
                input.label.to_string()
            };
            Action {
                preference_type: input.preference_type,
                label,
                setting_label: input.setting_label.to_string(),
                icon: input.preference_type.icon(),
                saved,
                disabled: input.current.is_none() || is_already_current,
            }
        })
        .collect()
}

/// The button only renders when there is at least one action.
pub fn button_visible(actions: &[Action]) -> bool {
    !actions.is_empty()
}

/// The check overlay shows when any action has a saved value.
pub fn overlay_icon(actions: &[Action]) -> Option<&'static str> {
    if actions.iter().any(|action| action.saved) {
        Some("check")
    } else {
        None
    }
}

/// The forget (trash) button is disabled until a value is saved.
pub fn remove_disabled(action: &Action) -> bool {
    !action.saved
}

/// One row of the mobile bottom sheet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MobileAction {
    Save {
        preference_type: ChannelPreferenceType,
        label: String,
        icon: &'static str,
        enabled: bool,
    },
    Separator,
    /// Saved values get their own rows, since the sheet has no room for
    /// trailing buttons. The caller formats the forget label from the
    /// setting label.
    Forget {
        preference_type: ChannelPreferenceType,
        setting_label: String,
        icon: &'static str,
    },
}

/// Save rows, a separator (always present), then a forget row per saved
/// action.
pub fn mobile_actions(actions: &[Action]) -> Vec<MobileAction> {
    let mut rows: Vec<MobileAction> = actions
        .iter()
        .map(|action| MobileAction::Save {
            preference_type: action.preference_type,
            label: action.label.clone(),
            icon: action.icon,
            enabled: !action.disabled,
        })
        .collect();
    rows.push(MobileAction::Separator);
    rows.extend(
        actions
            .iter()
            .filter(|action| action.saved)
            .map(|action| MobileAction::Forget {
                preference_type: action.preference_type,
                setting_label: action.setting_label.clone(),
                icon: "trash",
            }),
    );
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    use ChannelPreferenceType::*;

    fn input<'a>(
        preference_type: ChannelPreferenceType,
        current: Option<&'a str>,
        saved_value: Option<&'a str>,
    ) -> ActionInput<'a> {
        ActionInput {
            preference_type,
            included: true,
            auto_update: false,
            current,
            saved_value,
            label: "Save",
            setting_label: "Setting",
            already_set_label: "Already set",
            formatted_value: "1.5x",
        }
    }

    #[test]
    fn nothing_offered_when_disabled_or_channel_unknown() {
        let inputs = [input(PlaybackSpeed, Some("1"), None)];
        assert!(actions(false, "UC1", false, &inputs).is_empty());
        assert!(actions(true, "", false, &inputs).is_empty());
        assert_eq!(actions(true, "UC1", false, &inputs).len(), 1);
    }

    #[test]
    fn filters_excluded_auto_update_and_capacitor_volume() {
        let mut excluded = input(PlaybackSpeed, Some("1"), None);
        excluded.included = false;
        let mut auto = input(VideoQuality, Some("720"), None);
        auto.auto_update = true;
        let volume = input(Volume, Some("0.5"), None);
        let inputs = [excluded, auto, volume];
        assert_eq!(actions(true, "UC1", false, &inputs).len(), 1);
        assert!(actions(true, "UC1", true, &inputs).is_empty());
    }

    #[test]
    fn labels_for_unsaved_saved_and_already_current() {
        let unsaved = actions(true, "UC1", false, &[input(PlaybackSpeed, Some("1"), None)]);
        assert_eq!(unsaved[0].label, "Save");
        assert!(!unsaved[0].saved);
        assert!(!unsaved[0].disabled);

        let saved = actions(
            true,
            "UC1",
            false,
            &[input(PlaybackSpeed, Some("2"), Some("1.5"))],
        );
        assert_eq!(saved[0].label, "Save: 1.5x");
        assert!(saved[0].saved);
        assert!(!saved[0].disabled);

        // String comparison: "1.50" is not already current for "1.5".
        let different = actions(
            true,
            "UC1",
            false,
            &[input(PlaybackSpeed, Some("1.5"), Some("1.50"))],
        );
        assert_eq!(different[0].label, "Save: 1.5x");

        let current = actions(
            true,
            "UC1",
            false,
            &[input(PlaybackSpeed, Some("1.5"), Some("1.5"))],
        );
        assert_eq!(current[0].label, "Already set");
        assert!(current[0].disabled);
    }

    #[test]
    fn null_current_disables_even_when_saved() {
        let result = actions(true, "UC1", false, &[input(Volume, None, Some("0.5"))]);
        assert!(result[0].disabled);
        assert_eq!(result[0].label, "Save: 1.5x");
        assert!(!remove_disabled(&result[0]));
    }

    #[test]
    fn button_and_overlay_visibility() {
        assert!(!button_visible(&[]));
        assert_eq!(overlay_icon(&[]), None);
        let result = actions(
            true,
            "UC1",
            false,
            &[
                input(PlaybackSpeed, Some("1"), None),
                input(Volume, Some("0.5"), Some("0.5")),
            ],
        );
        assert!(button_visible(&result));
        assert_eq!(overlay_icon(&result), Some("check"));
        assert!(remove_disabled(&result[0]));
    }

    #[test]
    fn mobile_rows_save_separator_forget() {
        let result = actions(
            true,
            "UC1",
            false,
            &[
                input(PlaybackSpeed, Some("1"), None),
                input(Volume, None, Some("0.5")),
            ],
        );
        let rows = mobile_actions(&result);
        assert_eq!(rows.len(), 4);
        assert!(matches!(rows[0], MobileAction::Save { enabled: true, .. }));
        assert!(matches!(rows[1], MobileAction::Save { enabled: false, .. }));
        assert_eq!(rows[2], MobileAction::Separator);
        assert_eq!(
            rows[3],
            MobileAction::Forget {
                preference_type: Volume,
                setting_label: "Setting".to_string(),
                icon: "trash",
            }
        );
        // The separator is present even with no actions.
        assert_eq!(mobile_actions(&[]), [MobileAction::Separator]);
    }

    #[test]
    fn type_metadata_and_getter_names() {
        assert_eq!(CHANNEL_PREFERENCE_TYPES.len(), 4);
        assert_eq!(PlaybackSpeed.as_str(), "playbackSpeed");
        assert_eq!(SubtitlesState.icon(), "closed-captioning");
        assert_eq!(
            auto_update_getter_name(PlaybackSpeed.auto_update_key()),
            "getAutoUpdateChannelPlaybackSpeeds"
        );
        assert_eq!(auto_update_getter_name(""), "get");
    }
}

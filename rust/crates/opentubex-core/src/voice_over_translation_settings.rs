//! Port of
//! `src/renderer/components/Settings/AddOns/VoiceOverTranslationSettings.vue`:
//! the voice-over translation settings section.
//!
//! Caller boundary: the store, `useSetting`, translation, and the
//! settings row components stay with the caller. This module records
//! which rows exist, when they show, the language choices and their
//! fallback, and the slider ranges. There is no JavaScript unit test
//! for this component; the tests below come from the source
//! branches.

pub const SECTION_TITLE_KEY: &str = "Settings.Player Settings.Voice-over Translation.Title";
pub const SECTION_ATTRIBUTION_KEY: &str =
    "Settings.Player Settings.Voice-over Translation.Attribution";
pub const SECTION_ICON: [&str; 2] = ["fas", "headphones"];
pub const HINT_KEY: &str =
    "Settings.Player Settings.Voice-over Translation.Supported Source Languages";
/// The hint's opacity while translation is disabled (the `disabled`
/// class); enabled it is fully opaque.
pub const HINT_DISABLED_OPACITY: f64 = 0.38;

/// The section title: the translated title and attribution joined
/// with one space, as the template interpolates them.
pub fn section_title(title: &str, attribution: &str) -> String {
    format!("{title} {attribution}")
}

/// One settings row, in template order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SettingsRow {
    /// The store setting the row edits, when it edits one directly.
    pub setting: Option<&'static str>,
    pub title_key: &'static str,
    pub description_key: Option<&'static str>,
    pub icon: [&'static str; 2],
    /// Rows after the enable switch only show while it is on.
    pub only_when_enabled: bool,
}

pub const ROWS: [SettingsRow; 5] = [
    SettingsRow {
        setting: Some("useVoiceOverTranslation"),
        title_key: "Settings.Player Settings.Voice-over Translation.Enable",
        description_key: Some("Tooltips.Player Settings.Voice-over Translation"),
        icon: ["fas", "headphones"],
        only_when_enabled: false,
    },
    SettingsRow {
        setting: Some("voiceOverTranslationPrepareInBackground"),
        title_key: "Settings.Player Settings.Voice-over Translation.Prepare in Background",
        description_key: Some(
            "Settings.Player Settings.Voice-over Translation.Background Preparation Tooltip",
        ),
        icon: ["fas", "downloading"],
        only_when_enabled: true,
    },
    SettingsRow {
        // The language select dispatches
        // `updateVoiceOverTranslationLanguage` instead of writing the
        // setting directly; see `LANGUAGE_SETTING`.
        setting: None,
        title_key: "Settings.Player Settings.Voice-over Translation.Language",
        description_key: None,
        icon: ["fas", "language"],
        only_when_enabled: true,
    },
    SettingsRow {
        setting: Some("voiceOverTranslationVolume"),
        title_key: "Settings.Player Settings.Voice-over Translation.Voice Volume",
        description_key: None,
        icon: ["fas", "volume-high"],
        only_when_enabled: true,
    },
    SettingsRow {
        setting: Some("voiceOverTranslationOriginalVolume"),
        title_key: "Settings.Player Settings.Voice-over Translation.Original Volume",
        description_key: None,
        icon: ["fas", "volume-low"],
        only_when_enabled: true,
    },
];

/// The rows shown for the current enable-switch state. The hint
/// paragraph under the rows always shows; only its `disabled`
/// class changes.
pub fn visible_rows(enabled: bool) -> Vec<SettingsRow> {
    ROWS.iter()
        .copied()
        .filter(|row| enabled || !row.only_when_enabled)
        .collect()
}

/// Whether the supported-languages hint carries the `disabled`
/// class.
pub fn hint_disabled(enabled: bool) -> bool {
    !enabled
}

/// The setting the language select shows, and the store action its
/// change dispatches.
pub const LANGUAGE_SETTING: &str = "voiceOverTranslationLanguage";
pub const LANGUAGE_CHANGE_ACTION: &str = "updateVoiceOverTranslationLanguage";

/// The response languages offered, in select order.
pub const LANGUAGE_VALUES: [&str; 3] = ["en", "ru", "kk"];

/// The translation keys naming [`LANGUAGE_VALUES`], in the same
/// order.
pub const LANGUAGE_NAME_KEYS: [&str; 3] = [
    "Settings.Player Settings.Voice-over Translation.English",
    "Settings.Player Settings.Voice-over Translation.Russian",
    "Settings.Player Settings.Voice-over Translation.Kazakh",
];

/// The language the select shows: the stored value when it is one of
/// the offered values, English otherwise. The `includes` check is
/// exact, so case or surrounding space falls back too.
pub fn shown_language(stored: Option<&str>) -> &'static str {
    match stored {
        Some(value) => LANGUAGE_VALUES
            .iter()
            .copied()
            .find(|offered| *offered == value)
            .unwrap_or("en"),
        None => "en",
    }
}

/// The name key for a language value, after the same fallback the
/// select applies.
pub fn language_name_key(stored: Option<&str>) -> &'static str {
    let shown = shown_language(stored);
    let index = LANGUAGE_VALUES
        .iter()
        .position(|offered| *offered == shown)
        .unwrap_or(0);
    LANGUAGE_NAME_KEYS[index]
}

/// A volume slider's range, shared by both sliders.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SliderSpec {
    pub setting: &'static str,
    pub min_value: i64,
    pub max_value: i64,
    pub step: i64,
    pub value_extension: &'static str,
}

pub const VOICE_VOLUME_SLIDER: SliderSpec = SliderSpec {
    setting: "voiceOverTranslationVolume",
    min_value: 0,
    max_value: 100,
    step: 1,
    value_extension: "%",
};

pub const ORIGINAL_VOLUME_SLIDER: SliderSpec = SliderSpec {
    setting: "voiceOverTranslationOriginalVolume",
    min_value: 0,
    max_value: 100,
    step: 1,
    value_extension: "%",
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn section_title_joins_title_and_attribution() {
        assert_eq!(
            section_title("Voice-over", "by Yandex"),
            "Voice-over by Yandex"
        );
        // The template always interpolates both, even when empty.
        assert_eq!(section_title("", ""), " ");
    }

    #[test]
    fn only_the_enable_row_shows_while_disabled() {
        let rows = visible_rows(false);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].setting, Some("useVoiceOverTranslation"));
        assert!(hint_disabled(false));
    }

    #[test]
    fn every_row_shows_while_enabled_in_template_order() {
        let rows = visible_rows(true);
        assert_eq!(rows.len(), 5);
        let settings: Vec<_> = rows.iter().map(|row| row.setting).collect();
        assert_eq!(
            settings,
            [
                Some("useVoiceOverTranslation"),
                Some("voiceOverTranslationPrepareInBackground"),
                None,
                Some("voiceOverTranslationVolume"),
                Some("voiceOverTranslationOriginalVolume"),
            ]
        );
        assert!(!hint_disabled(true));
    }

    #[test]
    fn offered_languages_show_as_stored() {
        for value in LANGUAGE_VALUES {
            assert_eq!(shown_language(Some(value)), value);
        }
    }

    #[test]
    fn unknown_languages_fall_back_to_english() {
        assert_eq!(shown_language(None), "en");
        assert_eq!(shown_language(Some("")), "en");
        assert_eq!(shown_language(Some("de")), "en");
        // `includes` is exact: no case folding, no trimming.
        assert_eq!(shown_language(Some("EN")), "en");
        assert_eq!(shown_language(Some("ru ")), "en");
        assert_eq!(shown_language(Some(" kk")), "en");
    }

    #[test]
    fn language_names_line_up_with_values() {
        assert_eq!(language_name_key(Some("en")), LANGUAGE_NAME_KEYS[0]);
        assert_eq!(language_name_key(Some("ru")), LANGUAGE_NAME_KEYS[1]);
        assert_eq!(language_name_key(Some("kk")), LANGUAGE_NAME_KEYS[2]);
        assert_eq!(language_name_key(Some("de")), LANGUAGE_NAME_KEYS[0]);
        assert_eq!(language_name_key(None), LANGUAGE_NAME_KEYS[0]);
    }

    #[test]
    fn both_sliders_share_the_percent_range() {
        for slider in [VOICE_VOLUME_SLIDER, ORIGINAL_VOLUME_SLIDER] {
            assert_eq!(slider.min_value, 0);
            assert_eq!(slider.max_value, 100);
            assert_eq!(slider.step, 1);
            assert_eq!(slider.value_extension, "%");
        }
        assert_ne!(VOICE_VOLUME_SLIDER.setting, ORIGINAL_VOLUME_SLIDER.setting);
    }

    #[test]
    fn slider_settings_match_their_rows() {
        let rows = visible_rows(true);
        assert_eq!(rows[3].setting, Some(VOICE_VOLUME_SLIDER.setting));
        assert_eq!(rows[4].setting, Some(ORIGINAL_VOLUME_SLIDER.setting));
    }
}

//! Setting presets, ported from `src/renderer/helpers/settingPresets.js`.
//!
//! Caller boundary: reading and writing the settings themselves stays with
//! the caller, which passes defaults in and reads current values through a
//! closure, as in the JavaScript original. The buffer values spread into
//! the data-saver presets come from `BUFFER_PRESETS` in
//! `src/renderer/helpers/player/buffering.js`; they are inlined here so
//! this file stands alone. `queueSettingPresetApply` chains promises in
//! JavaScript; here the queue is an explicit state machine the caller
//! drains one choice at a time, and a failed choice is returned to the
//! caller to log (JavaScript logs it with `console.error` and the returned
//! promise still resolves). The tests below mirror
//! `tests/unit/setting-presets.test.mjs`.

use std::collections::VecDeque;

/// One setting value. `Undefined` mirrors a missing key in JavaScript,
/// whose presets still carry the key with an `undefined` value.
#[derive(Clone, Debug, PartialEq)]
pub enum SettingValue {
    Undefined,
    Bool(bool),
    Text(String),
    Number(f64),
}

impl From<bool> for SettingValue {
    fn from(value: bool) -> Self {
        SettingValue::Bool(value)
    }
}

impl From<&str> for SettingValue {
    fn from(value: &str) -> Self {
        SettingValue::Text(value.to_string())
    }
}

impl From<String> for SettingValue {
    fn from(value: String) -> Self {
        SettingValue::Text(value)
    }
}

impl From<f64> for SettingValue {
    fn from(value: f64) -> Self {
        SettingValue::Number(value)
    }
}

/// Settings by key, in insertion order like a JavaScript object.
pub type SettingValues = Vec<(String, SettingValue)>;

/// Presets by name, in insertion order; the first match wins, as with
/// `Object.entries(...).find(...)` in the original.
pub type SettingPresets = Vec<(String, SettingValues)>;

/// Video quality the data saver plays at most.
pub const DATA_SAVER_QUALITY: &str = "480";

fn lookup<'a>(values: &'a SettingValues, key: &str) -> &'a SettingValue {
    values
        .iter()
        .find(|(name, _)| name == key)
        .map(|(_, value)| value)
        .unwrap_or(&SettingValue::Undefined)
}

fn entry(key: &str, value: SettingValue) -> (String, SettingValue) {
    (key.to_string(), value)
}

/// `...BUFFER_PRESETS.default` / `...BUFFER_PRESETS.dataSaver` from
/// `buffering.js`, spread in that object's key order.
fn buffer_preset(data_saver: bool) -> SettingValues {
    vec![
        entry(
            "bufferAhead",
            SettingValue::Number(if data_saver { 15.0 } else { 180.0 }),
        ),
        entry("bufferBehind", SettingValue::Number(300.0)),
        entry("bufferBeforePlaying", SettingValue::Number(0.0)),
    ]
}

/// Data saver levels: Off uses the defaults, On metered networks only limits
/// what can follow the network type, and Always also plays lower qualities,
/// buffers less and loads no thumbnail previews.
pub fn get_data_saver_presets(
    defaults: &SettingValues,
    supports_metered_networks: bool,
) -> SettingPresets {
    let metered: SettingValues = if supports_metered_networks {
        vec![entry(
            "meteredNetworkQualityLimit",
            lookup(defaults, "meteredNetworkQualityLimit").clone(),
        )]
    } else {
        Vec::new()
    };
    let mut off = vec![entry(
        "defaultQuality",
        lookup(defaults, "defaultQuality").clone(),
    )];
    off.extend(metered.iter().cloned());
    off.push(entry("thumbnailDataSaverMode", "off".into()));
    off.push(entry(
        "thumbnailPreviewMode",
        lookup(defaults, "thumbnailPreviewMode").clone(),
    ));
    off.extend(buffer_preset(false));

    let mut presets = vec![("off".to_string(), off.clone())];
    if supports_metered_networks {
        // `{ ...off, meteredNetworkQualityLimit, thumbnailDataSaverMode }`:
        // overwritten keys keep their original position.
        let mut metered_preset = off;
        for (key, value) in [
            entry("meteredNetworkQualityLimit", DATA_SAVER_QUALITY.into()),
            entry("thumbnailDataSaverMode", "metered".into()),
        ] {
            match metered_preset.iter_mut().find(|(name, _)| *name == key) {
                Some(existing) => existing.1 = value,
                None => metered_preset.push((key, value)),
            }
        }
        presets.push(("metered".to_string(), metered_preset));
    }
    let mut always = vec![entry("defaultQuality", DATA_SAVER_QUALITY.into())];
    always.extend(metered);
    always.push(entry("thumbnailDataSaverMode", "always".into()));
    always.push(entry("thumbnailPreviewMode", "off".into()));
    always.extend(buffer_preset(true));
    presets.push(("always".to_string(), always));
    presets
}

const LIGHT_FOCUS_KEYS: [&str; 6] = [
    "hideRecommendedVideos",
    "hideEndScreenRecommendations",
    "hideRecommendationDetails",
    "hideEndScreenAnnotations",
    "hidePopularityGraph",
    "hideChannelShorts",
];

const STRICT_FOCUS_KEYS: [&str; 14] = [
    "hideRecommendedVideos",
    "hideEndScreenRecommendations",
    "hideRecommendationDetails",
    "hideEndScreenAnnotations",
    "hidePopularityGraph",
    "hideChannelShorts",
    "hideComments",
    "hideLiveChat",
    "hideLiveChatReplay",
    "hideVideoLikesAndDislikes",
    "hideVideoViews",
    "hideChannelSubscriptions",
    "hideSubscriptionsShorts",
    "hideStartupSplash",
];

/// Distraction-free levels: Light hides recommendations, and Strict also
/// hides comments, chat, counts and Shorts. Off shows them all again. Like
/// hiding recommendations by hand, Light and Strict stop playing them next.
pub fn get_focus_presets(defaults: &SettingValues) -> SettingPresets {
    let level = |hidden_keys: &[&str]| -> SettingValues {
        STRICT_FOCUS_KEYS
            .iter()
            .map(|key| {
                let value = if hidden_keys.contains(key) {
                    SettingValue::Bool(true)
                } else {
                    lookup(defaults, key).clone()
                };
                entry(key, value)
            })
            .collect()
    };
    let with_play_next_off = |mut values: SettingValues| {
        values.push(entry("playNextVideo", SettingValue::Bool(false)));
        values
    };
    vec![
        ("off".to_string(), level(&[])),
        (
            "light".to_string(),
            with_play_next_off(level(&LIGHT_FOCUS_KEYS)),
        ),
        (
            "strict".to_string(),
            with_play_next_off(level(&STRICT_FOCUS_KEYS)),
        ),
    ]
}

/// The preset whose settings all have their current values, or `custom`.
/// `read` returns `SettingValue::Undefined` for a key with no value.
pub fn find_setting_preset(
    presets: &SettingPresets,
    read: impl Fn(&str) -> SettingValue,
) -> String {
    presets
        .iter()
        .find(|(_, values)| values.iter().all(|(key, value)| read(key) == *value))
        .map(|(name, _)| name.clone())
        .unwrap_or_else(|| "custom".to_string())
}

/// The settings a preset changes from their current values.
pub fn get_setting_preset_changes(
    preset: &SettingValues,
    read: impl Fn(&str) -> SettingValue,
) -> SettingValues {
    preset
        .iter()
        .filter(|(key, value)| read(key) != *value)
        .cloned()
        .collect()
}

/// Runs preset choices one after another across every row, even ones that
/// were closed and opened again, so each choice compares against the values
/// the previous one saved. A choice still queued when the settings scope,
/// such as the active profile, changes is dropped, as it would edit the new
/// one.
///
/// The caller queues a choice with the scope read at queue time, then calls
/// [`SettingPresetApplyQueue::run_next`] with the scope read again when the
/// choice's turn comes — the two reads `queueSettingPresetApply` makes.
/// `run_next` returns `None` when nothing is queued, `Some(Ok(()))` when
/// the choice ran or was dropped, and `Some(Err(error))` when it failed;
/// a failure does not stop later choices.
type PresetChoice = Box<dyn FnMut() -> Result<(), String>>;

pub struct SettingPresetApplyQueue<S> {
    pending: VecDeque<(S, PresetChoice)>,
}

impl<S: PartialEq> SettingPresetApplyQueue<S> {
    pub fn new() -> Self {
        SettingPresetApplyQueue {
            pending: VecDeque::new(),
        }
    }

    /// Queues one choice, remembering the scope it was made in.
    pub fn queue(&mut self, scope: S, apply: impl FnMut() -> Result<(), String> + 'static) {
        self.pending.push_back((scope, Box::new(apply)));
    }

    /// Whether any choice is still queued.
    pub fn is_empty(&self) -> bool {
        self.pending.is_empty()
    }

    /// Runs the oldest queued choice if the scope is still the one it was
    /// queued in; drops it otherwise.
    pub fn run_next(&mut self, current_scope: &S) -> Option<Result<(), String>> {
        let (scope, mut apply) = self.pending.pop_front()?;
        if scope != *current_scope {
            return Some(Ok(()));
        }
        Some(apply())
    }
}

impl<S: PartialEq> Default for SettingPresetApplyQueue<S> {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    fn defaults() -> SettingValues {
        let mut values: SettingValues = vec![
            entry("defaultQuality", "720".into()),
            entry("meteredNetworkQualityLimit", "none".into()),
            entry("thumbnailPreviewMode", "animated".into()),
        ];
        for key in STRICT_FOCUS_KEYS {
            values.push(entry(key, SettingValue::Bool(false)));
        }
        values
    }

    /// Applies changes like the settings store, and reads them back.
    struct Settings {
        values: SettingValues,
    }

    impl Settings {
        fn with(values: SettingValues) -> Self {
            let mut settings = defaults();
            settings.push(entry("thumbnailDataSaverMode", "off".into()));
            settings.extend(buffer_preset(false));
            for (key, value) in values {
                match settings.iter_mut().find(|(name, _)| *name == key) {
                    Some(existing) => existing.1 = value,
                    None => settings.push((key, value)),
                }
            }
            Settings { values: settings }
        }

        fn read(&self, key: &str) -> SettingValue {
            lookup(&self.values, key).clone()
        }

        fn apply(&mut self, preset: &SettingValues) {
            for (key, value) in get_setting_preset_changes(preset, |key| self.read(key)) {
                match self.values.iter_mut().find(|(name, _)| *name == key) {
                    Some(existing) => existing.1 = value,
                    None => self.values.push((key, value)),
                }
            }
        }
    }

    fn preset<'a>(presets: &'a SettingPresets, name: &str) -> &'a SettingValues {
        &presets.iter().find(|(preset, _)| preset == name).unwrap().1
    }

    #[test]
    fn data_saver_levels_round_trip_and_leave_unrelated_settings_alone() {
        let presets = get_data_saver_presets(&defaults(), true);
        let mut settings = Settings::with(Vec::new());
        assert_eq!(
            find_setting_preset(&presets, |key| settings.read(key)),
            "off"
        );

        settings.apply(preset(&presets, "always"));
        assert_eq!(
            find_setting_preset(&presets, |key| settings.read(key)),
            "always"
        );
        assert_eq!(
            settings.read("defaultQuality"),
            SettingValue::Text(DATA_SAVER_QUALITY.to_string())
        );
        assert_eq!(settings.read("bufferAhead"), SettingValue::Number(15.0));
        assert_eq!(
            settings.read("thumbnailPreviewMode"),
            SettingValue::Text("off".to_string())
        );

        settings.apply(preset(&presets, "metered"));
        assert_eq!(
            find_setting_preset(&presets, |key| settings.read(key)),
            "metered"
        );
        // Only what can follow the network type is limited.
        assert_eq!(
            settings.read("defaultQuality"),
            SettingValue::Text("720".to_string())
        );
        assert_eq!(
            settings.read("meteredNetworkQualityLimit"),
            SettingValue::Text(DATA_SAVER_QUALITY.to_string())
        );

        settings.apply(preset(&presets, "off"));
        assert_eq!(
            find_setting_preset(&presets, |key| settings.read(key)),
            "off"
        );
        assert_eq!(
            settings.read("thumbnailDataSaverMode"),
            SettingValue::Text("off".to_string())
        );
        assert_eq!(settings.read("bufferAhead"), SettingValue::Number(180.0));
    }

    #[test]
    fn data_saver_offers_no_metered_level_where_metered_networks_are_unknown() {
        let presets = get_data_saver_presets(&defaults(), false);
        let names: Vec<&str> = presets.iter().map(|(name, _)| name.as_str()).collect();
        assert_eq!(names, ["off", "always"]);
        assert!(presets.iter().all(|(_, values)| values
            .iter()
            .all(|(key, _)| key != "meteredNetworkQualityLimit")));
    }

    #[test]
    fn changing_one_of_the_settings_by_hand_makes_the_choice_custom() {
        let presets = get_data_saver_presets(&defaults(), false);
        let settings = Settings::with(vec![entry("defaultQuality", "1080".into())]);
        assert_eq!(
            find_setting_preset(&presets, |key| settings.read(key)),
            "custom"
        );
    }

    #[test]
    fn focus_levels_hide_more_with_each_level_and_show_everything_again_when_off() {
        let presets = get_focus_presets(&defaults());
        let mut settings = Settings::with(vec![
            entry("hidePlaylists", SettingValue::Bool(true)),
            entry("playNextVideo", SettingValue::Bool(true)),
        ]);
        assert_eq!(
            find_setting_preset(&presets, |key| settings.read(key)),
            "off"
        );

        settings.apply(preset(&presets, "light"));
        assert_eq!(
            find_setting_preset(&presets, |key| settings.read(key)),
            "light"
        );
        assert_eq!(
            settings.read("hideRecommendedVideos"),
            SettingValue::Bool(true)
        );
        // Like hiding recommendations by hand, this stops playing them next.
        assert_eq!(settings.read("playNextVideo"), SettingValue::Bool(false));
        assert_eq!(settings.read("hideComments"), SettingValue::Bool(false));

        settings.apply(preset(&presets, "strict"));
        assert_eq!(
            find_setting_preset(&presets, |key| settings.read(key)),
            "strict"
        );
        assert_eq!(settings.read("hideComments"), SettingValue::Bool(true));

        settings.apply(preset(&presets, "off"));
        assert_eq!(
            find_setting_preset(&presets, |key| settings.read(key)),
            "off"
        );
        assert_eq!(
            settings.read("hideRecommendedVideos"),
            SettingValue::Bool(false)
        );
        // Switches outside the levels keep their own values.
        assert_eq!(settings.read("hidePlaylists"), SettingValue::Bool(true));
    }

    #[test]
    fn a_preset_choice_still_queued_when_the_profile_changes_is_dropped() {
        // The JavaScript test lets the first choice start, switches profile
        // while the second is still queued, then finishes the first. Here
        // running the first choice is that start-and-finish in one step.
        let profile = Rc::new(RefCell::new("A".to_string()));
        let writes = Rc::new(RefCell::new(Vec::new()));
        let mut queue = SettingPresetApplyQueue::new();
        for label in ["strict", "light"] {
            let profile = Rc::clone(&profile);
            let writes = Rc::clone(&writes);
            queue.queue("A".to_string(), move || {
                writes
                    .borrow_mut()
                    .push(format!("{label} in {}", profile.borrow()));
                Ok(())
            });
        }
        assert_eq!(queue.run_next(&"A".to_string()), Some(Ok(())));
        *profile.borrow_mut() = "B".to_string();
        assert_eq!(queue.run_next(&"B".to_string()), Some(Ok(())));
        assert_eq!(*writes.borrow(), ["strict in A"]);

        let profile_now = Rc::clone(&profile);
        let writes_now = Rc::clone(&writes);
        queue.queue("B".to_string(), move || {
            writes_now
                .borrow_mut()
                .push(format!("off in {}", profile_now.borrow()));
            Ok(())
        });
        assert_eq!(queue.run_next(&"B".to_string()), Some(Ok(())));
        assert_eq!(*writes.borrow(), ["strict in A", "off in B"]);
        assert!(queue.is_empty());
        assert_eq!(queue.run_next(&"B".to_string()), None);
    }

    #[test]
    fn a_failed_choice_does_not_stop_later_ones() {
        let mut queue = SettingPresetApplyQueue::new();
        queue.queue("A", || Err("write failed".to_string()));
        let ran = Rc::new(RefCell::new(false));
        let ran_now = Rc::clone(&ran);
        queue.queue("A", move || {
            *ran_now.borrow_mut() = true;
            Ok(())
        });
        assert_eq!(queue.run_next(&"A"), Some(Err("write failed".to_string())));
        assert_eq!(queue.run_next(&"A"), Some(Ok(())));
        assert!(*ran.borrow());
    }
}

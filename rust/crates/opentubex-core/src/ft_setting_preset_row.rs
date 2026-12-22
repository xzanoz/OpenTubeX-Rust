//! Port of `src/renderer/components/FtSettingPresetRow/FtSettingPresetRow.vue`
//! (pure logic).
//!
//! Caller boundary: rendering the row and select, reading the settings
//! from the store, finding which preset the current values match
//! (`findSettingPreset`, ported in `setting_presets`), diffing a chosen
//! preset against the current values, and dispatching the updates
//! through the preset queue stay with the caller. Presets arrive as
//! ordered `(name, setting keys)` pairs, the order they are offered
//! in, and names as ordered `(preset, label)` pairs. This module
//! derives the select's options and runs the requested-preset tracking
//! that keeps the latest choice shown while its settings save. There
//! is no JavaScript unit test for this component; the tests below
//! follow the source branches.

/// The preset a reset applies when the row doesn't name another.
pub fn default_preset() -> &'static str {
    "off"
}

/// Every setting key any preset sets, deduplicated in first-seen order
/// (the original's `[...new Set(...)]`), so the select can watch them
/// for changes.
pub fn setting_keys<'a>(presets: &[(&str, &[&'a str])]) -> Vec<&'a str> {
    let mut keys: Vec<&str> = Vec::new();
    for (_, preset_keys) in presets {
        for key in *preset_keys {
            if !keys.contains(key) {
                keys.push(key);
            }
        }
    }
    keys
}

/// The select's values: the preset names in offered order. `custom` is
/// only an option while the values match no preset, as picking it
/// changes nothing; the original appends it unconditionally then, even
/// if a preset is itself named `custom`.
pub fn preset_values(presets: &[(&str, &[&str])], current_preset: &str) -> Vec<String> {
    let mut values: Vec<String> = presets.iter().map(|(name, _)| name.to_string()).collect();
    if current_preset == "custom" {
        values.push("custom".to_string());
    }
    values
}

/// The select's labels, looked up by value; a value without a name is
/// `None`, the original's `undefined`.
pub fn preset_names<'a>(values: &[String], names: &[(&str, &'a str)]) -> Vec<Option<&'a str>> {
    values
        .iter()
        .map(|value| {
            names
                .iter()
                .find(|(name, _)| name == value)
                .map(|(_, label)| *label)
        })
        .collect()
}

/// What the select shows: the latest requested preset while its
/// settings are still being saved, else the preset the values match.
/// The original's `requestedPreset ?? preset` keeps even an empty
/// requested name.
pub fn select_value<'a>(requested: Option<&'a str>, preset: &'a str) -> &'a str {
    requested.unwrap_or(preset)
}

/// The select is marked changed while the matched preset is not the
/// row's default.
pub fn is_changed(preset: &str, default_preset: &str) -> bool {
    preset != default_preset
}

/// The store getter for a setting key: `get` plus the key with its
/// first letter uppercased. An empty key is `None`; the original reads
/// `key[0].toUpperCase()` and throws there.
pub fn getter_name(key: &str) -> Option<String> {
    Some(format!("get{}", capitalized(key)?))
}

/// The store action that updates a setting key, named like the getter.
pub fn dispatch_name(key: &str) -> Option<String> {
    Some(format!("update{}", capitalized(key)?))
}

fn capitalized(key: &str) -> Option<String> {
    let mut chars = key.chars();
    let first = chars.next()?;
    Some(first.to_uppercase().chain(chars).collect())
}

/// The requested-preset tracking: the latest choice and how many
/// choices have been made, so a save that finishes late doesn't clear
/// a newer choice.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PresetRequests {
    pub requested: Option<String>,
    pub latest_request: u64,
}

impl PresetRequests {
    /// A preset was chosen (or reset to the default). An unknown name,
    /// whose values are `undefined`, starts nothing and returns
    /// `None`; otherwise the choice is shown at once and the returned
    /// request number identifies its save.
    pub fn apply(&mut self, presets: &[(&str, &[&str])], name: &str) -> Option<u64> {
        if !presets.iter().any(|(preset, _)| *preset == name) {
            return None;
        }
        self.requested = Some(name.to_string());
        self.latest_request += 1;
        Some(self.latest_request)
    }

    /// A save settled. Only the latest request clears the shown
    /// choice; returns whether it did.
    pub fn finish(&mut self, request: u64) -> bool {
        if request != self.latest_request {
            return false;
        }
        self.requested = None;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn presets() -> Vec<(&'static str, &'static [&'static str])> {
        vec![
            ("off", &[][..]),
            ("dataSaver", &["defaultQuality", "bufferAhead"][..]),
            ("quality", &["defaultQuality", "videoPlaybackEngine"][..]),
        ]
    }

    #[test]
    fn setting_keys_deduplicate_in_first_seen_order() {
        assert_eq!(
            setting_keys(&presets()),
            ["defaultQuality", "bufferAhead", "videoPlaybackEngine"]
        );
        assert_eq!(setting_keys(&[]), Vec::<&str>::new());
        assert_eq!(setting_keys(&[("off", &[][..])]), Vec::<&str>::new());
    }

    #[test]
    fn custom_is_only_offered_while_it_matches() {
        assert_eq!(
            preset_values(&presets(), "off"),
            ["off", "dataSaver", "quality"]
        );
        assert_eq!(
            preset_values(&presets(), "custom"),
            ["off", "dataSaver", "quality", "custom"]
        );
        // Appended even when a preset is already named custom, as in
        // the original's spread.
        let named_custom = [("custom", &[][..])];
        assert_eq!(preset_values(&named_custom, "custom"), ["custom", "custom"]);
    }

    #[test]
    fn names_look_up_by_value() {
        let values = preset_values(&presets(), "custom");
        let names = [
            ("off", "Off"),
            ("dataSaver", "Data saver"),
            ("custom", "Custom"),
        ];
        assert_eq!(
            preset_names(&values, &names),
            [Some("Off"), Some("Data saver"), None, Some("Custom")]
        );
    }

    #[test]
    fn requested_preset_shows_until_it_saves() {
        assert_eq!(select_value(Some("quality"), "off"), "quality");
        assert_eq!(select_value(None, "off"), "off");
        // `??` keeps an empty requested name; only null falls through.
        assert_eq!(select_value(Some(""), "off"), "");
    }

    #[test]
    fn changed_means_not_the_default() {
        assert_eq!(default_preset(), "off");
        assert!(!is_changed("off", default_preset()));
        assert!(is_changed("custom", default_preset()));
        assert!(is_changed("off", "quality"));
    }

    #[test]
    fn store_names_capitalize_the_key() {
        assert_eq!(
            getter_name("autoplayVideos").as_deref(),
            Some("getAutoplayVideos")
        );
        assert_eq!(
            dispatch_name("autoplayVideos").as_deref(),
            Some("updateAutoplayVideos")
        );
        assert_eq!(getter_name("URL").as_deref(), Some("getURL"));
        assert_eq!(getter_name("a").as_deref(), Some("getA"));
        assert_eq!(getter_name(""), None);
        assert_eq!(dispatch_name(""), None);
    }

    #[test]
    fn latest_request_owns_the_shown_choice() {
        let presets = presets();
        let mut requests = PresetRequests::default();
        // An unknown preset starts nothing.
        assert_eq!(requests.apply(&presets, "nope"), None);
        assert_eq!(requests.requested, None);

        let first = requests.apply(&presets, "dataSaver").unwrap();
        assert_eq!(requests.requested.as_deref(), Some("dataSaver"));
        let second = requests.apply(&presets, "quality").unwrap();
        assert_eq!(requests.requested.as_deref(), Some("quality"));

        // The earlier save settling doesn't clear the newer choice.
        assert!(!requests.finish(first));
        assert_eq!(requests.requested.as_deref(), Some("quality"));
        assert!(requests.finish(second));
        assert_eq!(requests.requested, None);
    }
}

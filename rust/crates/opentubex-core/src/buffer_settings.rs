//! Port of the pure logic in
//! `src/renderer/components/Settings/Playback/BufferSettings.vue`:
//! the preset picker, the three sliders, and applying a preset.
//!
//! Caller boundary: the Vue template, the store getters and dispatch,
//! and translation stay with the caller. Preset values are the ones
//! the component imports from `helpers/player/buffering.js`; the
//! ranges and preset matching themselves live in that helper's port.
//! This module decides which options the picker offers, what each
//! slider is, and which settings a preset pick actually changes.

/// The three buffer settings, in seconds, as the store holds them.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BufferSettings {
    pub buffer_ahead: f64,
    pub buffer_behind: f64,
    pub buffer_before_playing: f64,
}

impl BufferSettings {
    pub fn get(&self, key: &str) -> Option<f64> {
        match key {
            "bufferAhead" => Some(self.buffer_ahead),
            "bufferBehind" => Some(self.buffer_behind),
            "bufferBeforePlaying" => Some(self.buffer_before_playing),
            _ => None,
        }
    }
}

/// One named preset and its values, in picker order.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BufferPreset {
    pub value: &'static str,
    pub settings: BufferSettings,
}

/// `BUFFER_PRESETS` from the buffering helper, in `Object.keys` order.
pub const BUFFER_PRESETS: [BufferPreset; 3] = [
    BufferPreset {
        value: "dataSaver",
        settings: BufferSettings {
            buffer_ahead: 15.0,
            buffer_behind: 300.0,
            buffer_before_playing: 0.0,
        },
    },
    BufferPreset {
        value: "default",
        settings: BufferSettings {
            buffer_ahead: 180.0,
            buffer_behind: 300.0,
            buffer_before_playing: 0.0,
        },
    },
    BufferPreset {
        value: "smooth",
        settings: BufferSettings {
            buffer_ahead: 600.0,
            buffer_behind: 300.0,
            buffer_before_playing: 3.0,
        },
    },
];

/// The preset a value names, or `None` for `custom` and anything
/// unknown: `BUFFER_PRESETS[value]` is `undefined` for both.
pub fn preset_by_value(value: &str) -> Option<&'static BufferPreset> {
    BUFFER_PRESETS.iter().find(|preset| preset.value == value)
}

/// Options the picker offers. `custom` is only an option while the
/// values match no preset, because picking it would change nothing.
pub fn preset_values(current_preset: &str) -> Vec<&'static str> {
    let mut values: Vec<&'static str> = BUFFER_PRESETS.iter().map(|preset| preset.value).collect();
    if current_preset == "custom" {
        values.push("custom");
    }
    values
}

/// The translation key naming a picker value; unknown values have no
/// name (`names[value]` is `undefined`).
pub fn preset_name_key(value: &str) -> Option<&'static str> {
    match value {
        "dataSaver" => Some("Settings.Player Settings.Buffering.Presets.Data Saver"),
        "default" => Some("Settings.Player Settings.Buffering.Presets.Default"),
        "smooth" => Some("Settings.Player Settings.Buffering.Presets.Smooth Playback"),
        "custom" => Some("Settings.Player Settings.Buffering.Presets.Custom"),
        _ => None,
    }
}

/// Names aligned with [`preset_values`].
pub fn preset_name_keys(current_preset: &str) -> Vec<Option<&'static str>> {
    preset_values(current_preset)
        .into_iter()
        .map(preset_name_key)
        .collect()
}

/// The picker's changed marker: anything but the default preset,
/// including `custom`.
pub fn preset_is_changed(current_preset: &str) -> bool {
    current_preset != "default"
}

/// One slider row: setting key, label and hint keys, icon, tooltip
/// key, and the store action a change dispatches.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BufferSlider {
    pub key: &'static str,
    pub label_key: &'static str,
    pub hint_key: &'static str,
    pub icon: &'static str,
    pub tooltip_key: &'static str,
    pub action: &'static str,
}

/// The three sliders, in display order. Each tooltip interpolates the
/// default preset's value for its key; see [`default_value_label`].
pub const SLIDERS: [BufferSlider; 3] = [
    BufferSlider {
        key: "bufferAhead",
        label_key: "Settings.Player Settings.Buffering.Buffer Ahead",
        hint_key: "Settings.Player Settings.Buffering.Buffer Ahead Hint",
        icon: "forward",
        tooltip_key: "Settings.Player Settings.Buffering.Buffer Ahead Tooltip",
        action: "updateBufferAhead",
    },
    BufferSlider {
        key: "bufferBehind",
        label_key: "Settings.Player Settings.Buffering.Rewind Buffer",
        hint_key: "Settings.Player Settings.Buffering.Rewind Buffer Hint",
        icon: "backward-step",
        tooltip_key: "Settings.Player Settings.Buffering.Rewind Buffer Tooltip",
        action: "updateBufferBehind",
    },
    BufferSlider {
        key: "bufferBeforePlaying",
        label_key: "Settings.Player Settings.Buffering.Buffer Before Playing",
        hint_key: "Settings.Player Settings.Buffering.Buffer Before Playing Hint",
        icon: "play",
        tooltip_key: "Settings.Player Settings.Buffering.Buffer Before Playing Tooltip",
        action: "updateBufferBeforePlaying",
    },
];

/// The default preset's value for a key as the tooltip shows it,
/// e.g. `180s`. Unknown keys have no label.
pub fn default_value_label(key: &str) -> Option<String> {
    let default = preset_by_value("default")?.settings.get(key)?;
    // JavaScript interpolates the number; these are whole seconds.
    Some(format!("{}s", default as i64))
}

/// Applying a preset dispatches only the settings whose current value
/// differs, in slider order. `custom` and unknown values dispatch
/// nothing. A `NaN` current value differs from everything, so it is
/// always dispatched over, as `!==` behaves in JavaScript.
pub fn apply_preset(value: &str, current: BufferSettings) -> Vec<(&'static str, f64)> {
    let Some(preset) = preset_by_value(value) else {
        return Vec::new();
    };
    SLIDERS
        .iter()
        .filter_map(|slider| {
            let target = preset.settings.get(slider.key)?;
            let now = current.get(slider.key)?;
            (now != target).then_some((slider.action, target))
        })
        .collect()
}

/// Resetting the picker applies the default preset.
pub fn reset_preset(current: BufferSettings) -> Vec<(&'static str, f64)> {
    apply_preset("default", current)
}

#[cfg(test)]
mod tests {
    use super::*;

    const DEFAULT: BufferSettings = BufferSettings {
        buffer_ahead: 180.0,
        buffer_behind: 300.0,
        buffer_before_playing: 0.0,
    };

    #[test]
    fn custom_is_offered_only_while_values_match_no_preset() {
        assert_eq!(preset_values("default"), ["dataSaver", "default", "smooth"]);
        assert_eq!(
            preset_values("custom"),
            ["dataSaver", "default", "smooth", "custom"]
        );
        // Any other current value behaves like a named preset.
        assert_eq!(preset_values("smooth").len(), 3);
    }

    #[test]
    fn names_align_with_values_and_unknowns_have_none() {
        let names = preset_name_keys("custom");
        assert_eq!(names.len(), 4);
        assert!(names.iter().all(Option::is_some));
        assert_eq!(preset_name_key("bogus"), None);
        assert!(preset_is_changed("custom"));
        assert!(preset_is_changed("dataSaver"));
        assert!(!preset_is_changed("default"));
    }

    #[test]
    fn sliders_cover_each_setting_once() {
        let keys: Vec<&str> = SLIDERS.iter().map(|slider| slider.key).collect();
        assert_eq!(keys, ["bufferAhead", "bufferBehind", "bufferBeforePlaying"]);
        assert_eq!(default_value_label("bufferAhead").as_deref(), Some("180s"));
        assert_eq!(default_value_label("bufferBehind").as_deref(), Some("300s"));
        assert_eq!(
            default_value_label("bufferBeforePlaying").as_deref(),
            Some("0s")
        );
        assert_eq!(default_value_label("nope"), None);
    }

    #[test]
    fn applying_a_preset_dispatches_only_differences() {
        // Already default: nothing to dispatch.
        assert!(apply_preset("default", DEFAULT).is_empty());
        // Data saver differs only in buffer ahead.
        assert_eq!(
            apply_preset("dataSaver", DEFAULT),
            [("updateBufferAhead", 15.0)]
        );
        // Smooth differs ahead and before playing, in slider order.
        assert_eq!(
            apply_preset("smooth", DEFAULT),
            [
                ("updateBufferAhead", 600.0),
                ("updateBufferBeforePlaying", 3.0)
            ]
        );
    }

    #[test]
    fn custom_and_unknown_presets_change_nothing() {
        assert!(apply_preset("custom", DEFAULT).is_empty());
        assert!(apply_preset("bogus", DEFAULT).is_empty());
        assert!(apply_preset("", DEFAULT).is_empty());
    }

    #[test]
    fn nan_and_negative_zero_follow_javascript_equality() {
        let nan = BufferSettings {
            buffer_ahead: f64::NAN,
            ..DEFAULT
        };
        assert_eq!(apply_preset("default", nan), [("updateBufferAhead", 180.0)]);
        // -0 === 0 in JavaScript, so no dispatch for that slider.
        let neg_zero = BufferSettings {
            buffer_before_playing: -0.0,
            ..DEFAULT
        };
        assert!(apply_preset("default", neg_zero).is_empty());
        assert_eq!(reset_preset(nan), apply_preset("default", nan));
    }
}

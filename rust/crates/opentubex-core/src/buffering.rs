//! Port of `src/renderer/helpers/player/buffering.js`.

/// Seconds of video shaka-player keeps around the playhead, as configured
/// by the user. Non-finite values mirror `NaN`/`undefined` in the original
/// and resolve to the default preset's values.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BufferSettings {
    /// How much is loaded ahead of the playhead.
    pub buffer_ahead: f64,
    /// How much already watched video stays loaded for rewinding.
    pub buffer_behind: f64,
    /// How much has to be loaded before playback starts or continues
    /// after a stall.
    pub buffer_before_playing: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BufferSettingRange {
    pub min: f64,
    pub max: f64,
    pub step: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BufferSettingRanges {
    pub buffer_ahead: BufferSettingRange,
    pub buffer_behind: BufferSettingRange,
    pub buffer_before_playing: BufferSettingRange,
}

pub const BUFFER_SETTING_RANGES: BufferSettingRanges = BufferSettingRanges {
    buffer_ahead: BufferSettingRange {
        min: 10.0,
        max: 600.0,
        step: 5.0,
    },
    buffer_behind: BufferSettingRange {
        min: 10.0,
        max: 600.0,
        step: 5.0,
    },
    // Shaka requires the buffering goal to be at least the rebuffering goal,
    // so this can't go above the lowest buffer ahead
    buffer_before_playing: BufferSettingRange {
        min: 0.0,
        max: 10.0,
        step: 1.0,
    },
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BufferPresets {
    pub data_saver: BufferSettings,
    pub default: BufferSettings,
    pub smooth: BufferSettings,
}

pub const BUFFER_PRESETS: BufferPresets = BufferPresets {
    data_saver: BufferSettings {
        buffer_ahead: 15.0,
        buffer_behind: 300.0,
        buffer_before_playing: 0.0,
    },
    // YouTube uses these values and they seem to work well in FreeTube too
    default: BufferSettings {
        buffer_ahead: 180.0,
        buffer_behind: 300.0,
        buffer_before_playing: 0.0,
    },
    smooth: BufferSettings {
        buffer_ahead: 600.0,
        buffer_behind: 300.0,
        buffer_before_playing: 3.0,
    },
};

pub const BUFFER_SETTING_KEYS: [&str; 3] = ["bufferAhead", "bufferBehind", "bufferBeforePlaying"];

/// A rebuffering goal of 0 turns off shaka-player's own buffering detection,
/// so playback that should resume right away still needs a tiny one.
const MIN_REBUFFERING_GOAL: f64 = 0.02;

/// Returns `"dataSaver"`, `"default"`, `"smooth"` or `"custom"`.
pub fn find_buffer_preset(settings: &BufferSettings) -> &'static str {
    if *settings == BUFFER_PRESETS.data_saver {
        "dataSaver"
    } else if *settings == BUFFER_PRESETS.default {
        "default"
    } else if *settings == BUFFER_PRESETS.smooth {
        "smooth"
    } else {
        "custom"
    }
}

fn resolve_buffer_setting(range: BufferSettingRange, default: f64, value: f64) -> f64 {
    if !value.is_finite() {
        return default;
    }

    value.clamp(range.min, range.max)
}

/// The `bufferingGoal`/`bufferBehind`/`rebufferingGoal` fields of
/// shaka-player's streaming configuration.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BufferingConfig {
    pub buffering_goal: f64,
    pub buffer_behind: f64,
    pub rebuffering_goal: f64,
}

/// `progressive`: the browser loads a single file itself (`src=`) instead
/// of shaka-player streaming segments. `hidden`: a paused video in a
/// hidden tab only buffers enough to start playing.
pub fn get_buffering_config(
    settings: &BufferSettings,
    progressive: bool,
    hidden: bool,
) -> BufferingConfig {
    let buffering_goal = resolve_buffer_setting(
        BUFFER_SETTING_RANGES.buffer_ahead,
        BUFFER_PRESETS.default.buffer_ahead,
        settings.buffer_ahead,
    );
    BufferingConfig {
        // The lowest buffer ahead is also the highest rebuffering goal
        buffering_goal: if hidden {
            buffering_goal.min(BUFFER_SETTING_RANGES.buffer_ahead.min)
        } else {
            buffering_goal
        },
        buffer_behind: resolve_buffer_setting(
            BUFFER_SETTING_RANGES.buffer_behind,
            BUFFER_PRESETS.default.buffer_behind,
            settings.buffer_behind,
        ),
        // The browser decides how far ahead it loads a progressive file, which can be less than the
        // rebuffering goal (about 2 seconds for long downloads). shaka-player then holds playback forever.
        rebuffering_goal: if progressive {
            MIN_REBUFFERING_GOAL
        } else {
            resolve_buffer_setting(
                BUFFER_SETTING_RANGES.buffer_before_playing,
                BUFFER_PRESETS.default.buffer_before_playing,
                settings.buffer_before_playing,
            )
            .max(MIN_REBUFFERING_GOAL)
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Mirrors tests/unit/buffering.test.mjs.
    #[test]
    #[allow(clippy::assertions_on_constants)]
    fn the_buffering_goal_can_never_be_lower_than_the_rebuffering_goal() {
        // shaka-player rejects configurations where it is
        assert!(
            BUFFER_SETTING_RANGES.buffer_ahead.min
                >= BUFFER_SETTING_RANGES.buffer_before_playing.max
        );
    }

    #[test]
    fn playback_that_resumes_right_away_keeps_buffering_detection_on() {
        let config = get_buffering_config(
            &BufferSettings {
                buffer_before_playing: 0.0,
                ..BUFFER_PRESETS.default
            },
            false,
            false,
        );
        assert!(config.rebuffering_goal > 0.0);

        let config = get_buffering_config(
            &BufferSettings {
                buffer_before_playing: 5.0,
                ..BUFFER_PRESETS.default
            },
            false,
            false,
        );
        assert_eq!(config.rebuffering_goal, 5.0);
    }

    #[test]
    fn progressive_files_start_playing_as_soon_as_the_browser_can_play_them() {
        assert_eq!(
            get_buffering_config(&BUFFER_PRESETS.smooth, true, false),
            BufferingConfig {
                buffering_goal: BUFFER_PRESETS.smooth.buffer_ahead,
                buffer_behind: BUFFER_PRESETS.smooth.buffer_behind,
                rebuffering_goal: get_buffering_config(&BUFFER_PRESETS.default, false, false)
                    .rebuffering_goal,
            }
        );
    }

    #[test]
    fn out_of_range_and_unusable_values_are_corrected() {
        assert_eq!(
            get_buffering_config(
                &BufferSettings {
                    buffer_ahead: 5000.0,
                    buffer_behind: -1.0,
                    buffer_before_playing: 50.0
                },
                false,
                false,
            ),
            BufferingConfig {
                buffering_goal: BUFFER_SETTING_RANGES.buffer_ahead.max,
                buffer_behind: BUFFER_SETTING_RANGES.buffer_behind.min,
                rebuffering_goal: BUFFER_SETTING_RANGES.buffer_before_playing.max,
            }
        );

        // NaN, undefined and Infinity in the original
        assert_eq!(
            get_buffering_config(
                &BufferSettings {
                    buffer_ahead: f64::NAN,
                    buffer_behind: f64::NAN,
                    buffer_before_playing: f64::INFINITY,
                },
                false,
                false,
            ),
            BufferingConfig {
                buffering_goal: 180.0,
                buffer_behind: 300.0,
                rebuffering_goal: 0.02
            }
        );
    }

    #[test]
    fn presets_are_found_by_exact_values() {
        assert_eq!(find_buffer_preset(&BUFFER_PRESETS.data_saver), "dataSaver");
        assert_eq!(find_buffer_preset(&BUFFER_PRESETS.default), "default");
        assert_eq!(find_buffer_preset(&BUFFER_PRESETS.smooth), "smooth");
        assert_eq!(
            find_buffer_preset(&BufferSettings {
                buffer_ahead: 181.0,
                ..BUFFER_PRESETS.default
            }),
            "custom"
        );
    }

    #[test]
    fn a_hidden_tab_only_buffers_enough_to_start_playing() {
        assert_eq!(
            get_buffering_config(&BUFFER_PRESETS.smooth, false, true).buffering_goal,
            BUFFER_SETTING_RANGES.buffer_ahead.min
        );
    }
}

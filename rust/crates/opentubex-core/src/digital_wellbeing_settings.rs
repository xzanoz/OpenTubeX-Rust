//! Port of the pure logic of
//! `src/renderer/components/Settings/Focus/DigitalWellbeingSettings.vue`:
//! the select option lists, which rows show, and how minute options are
//! labeled.
//!
//! Caller boundary: the store, i18n (label keys are returned),
//! `formatWholeMinutes`/`formatTime` rendering, and dispatching setting
//! updates stay with the caller.

/// One select option: persisted value, label key, optional icon.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SettingOption {
    pub value: &'static str,
    pub label_key: &'static str,
    pub icon: Option<&'static str>,
}

const PREFIX: &str = "Settings.Distraction Free Settings.Digital Wellbeing.";

pub const GRAYSCALE_MODES: [&str; 4] = ["off", "always", "bedtime", "limit"];
pub const GRAYSCALE_SCOPES: [&str; 3] = ["app", "content", "notDownloaded"];
pub const BREAK_REMINDER_ACTIONS: [&str; 2] = ["remind", "pause"];
pub const DAILY_LIMIT_ACTIONS: [&str; 3] = ["remind", "pause", "fit"];
pub const LIMIT_DEVICES: [&str; 2] = ["all", "local"];

pub fn grayscale_mode_options() -> [SettingOption; 4] {
    [
        SettingOption {
            value: "off",
            label_key: "Settings.Distraction Free Settings.Digital Wellbeing.Off",
            icon: Some("xmark"),
        },
        SettingOption {
            value: "always",
            label_key: "Settings.Distraction Free Settings.Digital Wellbeing.Always",
            icon: Some("circle-half-stroke"),
        },
        SettingOption {
            value: "bedtime",
            label_key: "Settings.Distraction Free Settings.Digital Wellbeing.During Bedtime",
            icon: Some("moon"),
        },
        SettingOption {
            value: "limit",
            label_key: "Settings.Distraction Free Settings.Digital Wellbeing.After the Daily Limit",
            icon: Some("clock"),
        },
    ]
}

pub fn grayscale_scope_options() -> [SettingOption; 3] {
    [
        SettingOption {
            value: "app",
            label_key: "Settings.Distraction Free Settings.Digital Wellbeing.Whole App",
            icon: None,
        },
        SettingOption {
            value: "content",
            label_key: "Settings.Distraction Free Settings.Digital Wellbeing.Videos and Images",
            icon: None,
        },
        SettingOption {
            value: "notDownloaded",
            label_key:
                "Settings.Distraction Free Settings.Digital Wellbeing.Videos and Images Not Downloaded",
            icon: None,
        },
    ]
}

pub fn break_reminder_action_options() -> [SettingOption; 2] {
    [
        SettingOption {
            value: "remind",
            label_key: "Settings.Distraction Free Settings.Digital Wellbeing.Remind Me",
            icon: Some("bell"),
        },
        SettingOption {
            value: "pause",
            label_key: "Settings.Distraction Free Settings.Digital Wellbeing.Pause Playback",
            icon: Some("pause"),
        },
    ]
}

/// Break reminder actions plus "only play videos that fit".
pub fn daily_limit_action_options() -> [SettingOption; 3] {
    let [remind, pause] = break_reminder_action_options();
    [
        remind,
        pause,
        SettingOption {
            value: "fit",
            label_key:
                "Settings.Distraction Free Settings.Digital Wellbeing.Only Play Videos That Fit",
            icon: Some("hourglass-end"),
        },
    ]
}

pub fn limit_device_options() -> [SettingOption; 2] {
    [
        SettingOption {
            value: "all",
            label_key: "Stats.All devices",
            icon: None,
        },
        SettingOption {
            value: "local",
            label_key: "Settings.Sync Settings.This Device",
            icon: None,
        },
    ]
}

/// `BEDTIME_TIMES`: every half hour as `HH:MM`, `00:00` through `23:30`.
pub fn bedtime_times() -> Vec<String> {
    (0..48)
        .map(|index| {
            format!(
                "{:02}:{}",
                index / 2,
                if index % 2 == 0 { "00" } else { "30" }
            )
        })
        .collect()
}

/// Split a bedtime option for the caller's localized `formatTime` call:
/// `time.split(':').map(Number)` on a 2000-01-01 date.
pub fn bedtime_time_parts(time: &str) -> (f64, f64) {
    let mut parts = time.split(':');
    let hours = parts.next().map_or(f64::NAN, js_number);
    let minutes = parts.next().map_or(f64::NAN, js_number);
    (hours, minutes)
}

/// JS `Number(value)` for the strings a select can emit: surrounding
/// whitespace and an empty string become 0, `0x`/`0b`/`0o` prefixes
/// parse in their radix, anything unparsable is NaN.
pub fn js_number(value: &str) -> f64 {
    let trimmed = value.trim_matches(|c: char| c.is_whitespace() || c == '\u{feff}');
    if trimmed.is_empty() {
        return 0.0;
    }
    for (prefix, radix) in [
        ("0x", 16),
        ("0X", 16),
        ("0b", 2),
        ("0B", 2),
        ("0o", 8),
        ("0O", 8),
    ] {
        if let Some(digits) = trimmed.strip_prefix(prefix) {
            return i64::from_str_radix(digits, radix)
                .map(|parsed| parsed as f64)
                .unwrap_or(f64::NAN);
        }
    }
    match trimmed {
        "Infinity" | "+Infinity" => f64::INFINITY,
        "-Infinity" => f64::NEG_INFINITY,
        _ => trimmed.parse().unwrap_or(f64::NAN),
    }
}

/// How a minute option is labeled. The caller renders `WholeMinutes`
/// with `formatWholeMinutes` and `Every` through the Every key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MinutesOptionLabel {
    Off,
    WholeMinutes(i64),
    Every(i64),
}

pub const OFF_LABEL_KEY: &str = "Settings.Distraction Free Settings.Digital Wellbeing.Off";
pub const EVERY_LABEL_KEY: &str = "Settings.Distraction Free Settings.Digital Wellbeing.Every";

/// `formatMinutesOption`: 0 is Off, anything else (including negative
/// values a corrupted setting could hold) is a duration.
pub fn minutes_option_label(minutes: i64) -> MinutesOptionLabel {
    if minutes == 0 {
        MinutesOptionLabel::Off
    } else {
        MinutesOptionLabel::WholeMinutes(minutes)
    }
}

/// `formatIntervalOption`: 0 is Off, anything else is "Every <duration>".
pub fn interval_option_label(minutes: i64) -> MinutesOptionLabel {
    if minutes == 0 {
        MinutesOptionLabel::Off
    } else {
        MinutesOptionLabel::Every(minutes)
    }
}

/// Numeric selects bind `String(value)` and dispatch `Number($event)`.
pub fn numeric_select_value(value: i64) -> String {
    value.to_string()
}

pub fn numeric_select_dispatch(selected: &str) -> f64 {
    js_number(selected)
}

/// Upload notifications can be silenced only when the platform supports
/// them and notifications are not off.
pub fn upload_notifications_available(supported: bool, notification_mode: &str) -> bool {
    supported && notification_mode != "off"
}

/// The settings the row visibility reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WellbeingSettings<'a> {
    pub grayscale_mode: &'a str,
    pub daily_watch_time_limit: i64,
    pub daily_shorts_limit: i64,
    pub break_reminder_interval: i64,
    pub bedtime_reminder: bool,
    pub upload_notifications_available: bool,
}

/// Which conditional rows render.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RowVisibility {
    pub grayscale_scope: bool,
    pub limit_devices: bool,
    pub daily_limit_action: bool,
    pub break_reminder_action: bool,
    /// Bedtime start and end; grayscale during bedtime uses them too.
    pub bedtime_times: bool,
    pub bedtime_wait_for_video_end: bool,
    pub bedtime_silence_notifications: bool,
}

pub fn row_visibility(settings: &WellbeingSettings<'_>) -> RowVisibility {
    RowVisibility {
        grayscale_scope: settings.grayscale_mode != "off",
        limit_devices: settings.daily_watch_time_limit != 0,
        daily_limit_action: settings.daily_watch_time_limit != 0
            || settings.daily_shorts_limit != 0,
        break_reminder_action: settings.break_reminder_interval != 0,
        bedtime_times: settings.bedtime_reminder || settings.grayscale_mode == "bedtime",
        bedtime_wait_for_video_end: settings.bedtime_reminder,
        bedtime_silence_notifications: settings.upload_notifications_available,
    }
}

/// The dispatch action a setting change uses (`update` + setting name).
/// Kept as data so the caller dispatches exactly what the template does.
pub const SETTING_ACTIONS: [(&str, &str); 10] = [
    ("grayscaleMode", "updateGrayscaleMode"),
    ("grayscaleScope", "updateGrayscaleScope"),
    ("dailyWatchTimeLimit", "updateDailyWatchTimeLimit"),
    (
        "dailyWatchTimeLimitDevices",
        "updateDailyWatchTimeLimitDevices",
    ),
    ("dailyShortsLimit", "updateDailyShortsLimit"),
    ("dailyLimitAction", "updateDailyLimitAction"),
    ("breakReminderInterval", "updateBreakReminderInterval"),
    ("breakReminderAction", "updateBreakReminderAction"),
    ("bedtimeStart", "updateBedtimeStart"),
    ("bedtimeEnd", "updateBedtimeEnd"),
];

/// The section's translation prefix, for callers building sibling keys.
pub fn label_prefix() -> &'static str {
    PREFIX
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn option_lists_keep_values_icons_and_order() {
        let modes = grayscale_mode_options();
        assert_eq!(
            modes.map(|option| option.value),
            ["off", "always", "bedtime", "limit"]
        );
        assert_eq!(modes[1].icon, Some("circle-half-stroke"));
        assert_eq!(
            grayscale_scope_options().map(|option| option.value),
            GRAYSCALE_SCOPES
        );
        assert_eq!(
            daily_limit_action_options().map(|option| option.value),
            DAILY_LIMIT_ACTIONS
        );
        assert_eq!(daily_limit_action_options()[2].icon, Some("hourglass-end"));
        assert_eq!(limit_device_options()[0].label_key, "Stats.All devices");
    }

    #[test]
    fn bedtime_times_cover_the_day_in_half_hours() {
        let times = bedtime_times();
        assert_eq!(times.len(), 48);
        assert_eq!(times[0], "00:00");
        assert_eq!(times[1], "00:30");
        assert_eq!(times[25], "12:30");
        assert_eq!(times[47], "23:30");
    }

    #[test]
    fn bedtime_parts_parse_like_js() {
        assert_eq!(bedtime_time_parts("07:30"), (7.0, 30.0));
        assert_eq!(bedtime_time_parts("00:00"), (0.0, 0.0));
        let (hours, minutes) = bedtime_time_parts("noon");
        assert!(hours.is_nan() && minutes.is_nan());
    }

    #[test]
    fn js_number_edge_cases() {
        assert_eq!(js_number(""), 0.0);
        assert_eq!(js_number("  15  "), 15.0);
        assert_eq!(js_number("0x10"), 16.0);
        assert_eq!(js_number("0b101"), 5.0);
        assert_eq!(js_number("-3.5"), -3.5);
        assert_eq!(js_number("Infinity"), f64::INFINITY);
        assert!(js_number("abc").is_nan());
        assert!(js_number("12px").is_nan());
    }

    #[test]
    fn minute_option_labels() {
        assert_eq!(minutes_option_label(0), MinutesOptionLabel::Off);
        assert_eq!(
            minutes_option_label(90),
            MinutesOptionLabel::WholeMinutes(90)
        );
        // A corrupted negative setting is a duration, not Off.
        assert_eq!(
            minutes_option_label(-15),
            MinutesOptionLabel::WholeMinutes(-15)
        );
        assert_eq!(interval_option_label(0), MinutesOptionLabel::Off);
        assert_eq!(interval_option_label(30), MinutesOptionLabel::Every(30));
    }

    #[test]
    fn numeric_select_round_trip() {
        assert_eq!(numeric_select_value(0), "0");
        assert_eq!(numeric_select_dispatch("120"), 120.0);
        assert_eq!(numeric_select_dispatch(""), 0.0);
    }

    #[test]
    fn upload_notification_availability() {
        assert!(upload_notifications_available(true, "all"));
        assert!(!upload_notifications_available(true, "off"));
        assert!(!upload_notifications_available(false, "all"));
    }

    fn settings() -> WellbeingSettings<'static> {
        WellbeingSettings {
            grayscale_mode: "off",
            daily_watch_time_limit: 0,
            daily_shorts_limit: 0,
            break_reminder_interval: 0,
            bedtime_reminder: false,
            upload_notifications_available: false,
        }
    }

    #[test]
    fn all_off_hides_every_conditional_row() {
        let visibility = row_visibility(&settings());
        assert_eq!(
            visibility,
            RowVisibility {
                grayscale_scope: false,
                limit_devices: false,
                daily_limit_action: false,
                break_reminder_action: false,
                bedtime_times: false,
                bedtime_wait_for_video_end: false,
                bedtime_silence_notifications: false,
            }
        );
    }

    #[test]
    fn limits_and_grayscale_show_their_rows() {
        let mut current = settings();
        current.grayscale_mode = "bedtime";
        current.daily_shorts_limit = 30;
        current.break_reminder_interval = 45;
        let visibility = row_visibility(&current);
        assert!(visibility.grayscale_scope);
        assert!(!visibility.limit_devices);
        assert!(visibility.daily_limit_action);
        assert!(visibility.break_reminder_action);
        // Grayscale during bedtime shows the bedtime hours on its own.
        assert!(visibility.bedtime_times);
        assert!(!visibility.bedtime_wait_for_video_end);
    }

    #[test]
    fn bedtime_reminder_shows_its_rows() {
        let mut current = settings();
        current.bedtime_reminder = true;
        current.upload_notifications_available = true;
        current.daily_watch_time_limit = 120;
        let visibility = row_visibility(&current);
        assert!(visibility.bedtime_times);
        assert!(visibility.bedtime_wait_for_video_end);
        assert!(visibility.bedtime_silence_notifications);
        assert!(visibility.limit_devices);
        assert!(visibility.daily_limit_action);
    }

    #[test]
    fn setting_actions_match_template_dispatches() {
        assert_eq!(SETTING_ACTIONS.len(), 10);
        assert!(SETTING_ACTIONS.contains(&("bedtimeEnd", "updateBedtimeEnd")));
        assert_eq!(
            label_prefix(),
            "Settings.Distraction Free Settings.Digital Wellbeing."
        );
        assert!(OFF_LABEL_KEY.starts_with(label_prefix()));
    }
}

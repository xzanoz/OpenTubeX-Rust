//! Port of `src/renderer/helpers/digitalWellbeing.js`.
//!
//! Caller boundary: local dates arrive as broken-down year/month/day and
//! hour/minute fields (the JS `Date` getters), `None` mirrors a JS
//! `null`/`undefined` time-of-day or window bound, and the duration
//! formatters return the translation key plus values for the caller to
//! pass to its `t` function instead of calling it here.

/// Remaining time at which a limit warns before it is reached.
pub const LIMIT_WARNING_SECONDS: f64 = 5.0 * 60.0;
/// Time the "15 more minutes" answer adds to a reached limit.
pub const LIMIT_EXTENSION_SECONDS: f64 = 15.0 * 60.0;
pub const BEDTIME_SNOOZE_MS: u64 = 10 * 60_000;
/// Playback that has not reported time for this long is considered stopped.
pub const PLAYBACK_ACTIVE_MS: u64 = 20_000;
/// A pause this long counts as a break and restarts the break reminder interval.
pub const BREAK_RESET_GAP_MS: u64 = 10 * 60_000;

pub const DAILY_LIMIT_MINUTES: &[u32] = &[0, 15, 30, 45, 60, 90, 120, 180, 240, 300, 360, 480];
pub const SHORTS_LIMIT_MINUTES: &[u32] = &[0, 5, 10, 15, 20, 30, 45, 60, 90, 120];
pub const BREAK_INTERVAL_MINUTES: &[u32] = &[0, 15, 30, 45, 60, 90, 120, 180];

/// `toDateKey` from `watchStatsPeriods.js`, on the caller's local date fields.
pub fn local_date_key(year: i32, month: u32, day: u32) -> String {
    format!("{year:04}-{month:02}-{day:02}")
}

/// Parses a time of day as `HH:MM` into minutes since midnight.
pub fn parse_time_of_day(value: Option<&str>) -> Option<u32> {
    let bytes = value?.as_bytes();
    if bytes.len() != 5 || bytes[2] != b':' {
        return None;
    }
    let digit = |byte: u8| byte.is_ascii_digit().then(|| u32::from(byte - b'0'));
    let hours = digit(bytes[0])? * 10 + digit(bytes[1])?;
    let minutes = digit(bytes[3])? * 10 + digit(bytes[4])?;
    (hours < 24 && minutes < 60).then_some(hours * 60 + minutes)
}

/// Whether a time of day falls in `[start, end)`. Windows may cross midnight;
/// equal start and end times describe no window.
pub fn is_within_daily_window(minute_of_day: u32, start: Option<u32>, end: Option<u32>) -> bool {
    let (Some(start), Some(end)) = (start, end) else {
        return false;
    };
    if start == end {
        return false;
    }
    if start < end {
        minute_of_day >= start && minute_of_day < end
    } else {
        minute_of_day >= start || minute_of_day < end
    }
}

pub fn minute_of_day(hours: u32, minutes: u32) -> u32 {
    hours * 60 + minutes
}

/// Identifies the night a bedtime window belongs to: the date it started, so a
/// window crossing midnight is one night. `date` is the caller's local
/// year/month/day and `minute` its minute of day.
pub fn bedtime_night_key(date: (i32, u32, u32), minute: u32, start: u32) -> String {
    let (mut year, mut month, mut day) = date;
    if minute < start {
        if day > 1 {
            day -= 1;
        } else if month > 1 {
            month -= 1;
            day = days_in_month(year, month);
        } else {
            year -= 1;
            month = 12;
            day = 31;
        }
    }
    local_date_key(year, month, day)
}

fn days_in_month(year: i32, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        _ if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) => 29,
        _ => 28,
    }
}

/// The `'off' | 'ok' | 'warning' | 'reached'` strings of the original.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DailyLimitStatus {
    Off,
    Ok,
    Warning,
    Reached,
}

impl DailyLimitStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            DailyLimitStatus::Off => "off",
            DailyLimitStatus::Ok => "ok",
            DailyLimitStatus::Warning => "warning",
            DailyLimitStatus::Reached => "reached",
        }
    }
}

/// `limit_minutes` 0 turns the limit off; `extra_seconds` is time added after
/// the limit was reached and `ignored` whether it is ignored for the day.
pub fn daily_limit_status(
    used_seconds: f64,
    limit_minutes: f64,
    extra_seconds: f64,
    ignored: bool,
) -> DailyLimitStatus {
    if limit_minutes.partial_cmp(&0.0) != Some(std::cmp::Ordering::Greater) || ignored {
        return DailyLimitStatus::Off;
    }
    let remaining = limit_minutes * 60.0 + extra_seconds - used_seconds;
    if remaining <= 0.0 {
        return DailyLimitStatus::Reached;
    }
    if remaining <= LIMIT_WARNING_SECONDS && limit_minutes * 60.0 > LIMIT_WARNING_SECONDS {
        DailyLimitStatus::Warning
    } else {
        DailyLimitStatus::Ok
    }
}

/// A Stats duration string for the caller to translate: the key and the
/// `hours`/`minutes` values the original passes with it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DurationText {
    pub key: &'static str,
    pub hours: Option<i64>,
    pub minutes: Option<i64>,
}

pub fn format_whole_minutes(total_minutes: i64) -> DurationText {
    // Math.floor for the hours, JS `%` (sign of the dividend) for the rest.
    let hours = total_minutes.div_euclid(60);
    let minutes = total_minutes % 60;
    if hours == 0 {
        DurationText {
            key: "Stats.Minutes",
            hours: None,
            minutes: Some(minutes),
        }
    } else if minutes == 0 {
        DurationText {
            key: "Stats.Hours",
            hours: Some(hours),
            minutes: None,
        }
    } else {
        DurationText {
            key: "Stats.Hours and minutes",
            hours: Some(hours),
            minutes: Some(minutes),
        }
    }
}

/// Watch time in seconds, rounded to whole minutes.
pub fn format_watch_duration(seconds: f64) -> DurationText {
    if seconds <= 0.0 {
        return DurationText {
            key: "Stats.Minutes",
            hours: None,
            minutes: Some(0),
        };
    }
    if seconds < 60.0 {
        return DurationText {
            key: "Stats.Less than a minute",
            hours: None,
            minutes: None,
        };
    }
    // Positive here, so Rust's round-half-away-from-zero matches Math.round.
    format_whole_minutes((seconds / 60.0).round() as i64)
}

#[cfg(test)]
mod tests {
    use super::*;

    // Mirrors tests/unit/digital-wellbeing.test.mjs.
    #[test]
    fn daily_windows_can_cross_midnight_and_equal_times_describe_none() {
        let start = Some(22 * 60);
        let end = Some(6 * 60);
        assert!(is_within_daily_window(23 * 60, start, end));
        assert!(is_within_daily_window(5 * 60 + 59, start, end));
        assert!(!is_within_daily_window(6 * 60, start, end));
        assert!(!is_within_daily_window(21 * 60 + 59, start, end));
        assert!(is_within_daily_window(
            14 * 60,
            Some(13 * 60),
            Some(15 * 60)
        ));
        assert!(!is_within_daily_window(
            15 * 60,
            Some(13 * 60),
            Some(15 * 60)
        ));
        assert!(!is_within_daily_window(60, Some(60), Some(60)));
        assert!(!is_within_daily_window(60, None, Some(120)));
        assert!(!is_within_daily_window(60, Some(0), None));
    }

    #[test]
    fn daily_limits_warn_five_minutes_ahead_then_stop() {
        let status =
            |used, limit, extra, ignored| daily_limit_status(used, limit, extra, ignored).as_str();
        assert_eq!(status(10_000.0, 0.0, 0.0, false), "off");
        assert_eq!(status(0.0, 60.0, 0.0, false), "ok");
        assert_eq!(status(55.0 * 60.0, 60.0, 0.0, false), "warning");
        assert_eq!(status(60.0 * 60.0, 60.0, 0.0, false), "reached");
        assert_eq!(status(60.0 * 60.0, 60.0, 15.0 * 60.0, false), "ok");
        assert_eq!(status(60.0 * 60.0, 60.0, 0.0, true), "off");
        // A limit shorter than the warning time reaches it without a warning.
        assert_eq!(status(4.0 * 60.0, 5.0, 0.0, false), "ok");
        assert_eq!(status(0.0, f64::NAN, 0.0, false), "off");
    }

    #[test]
    fn parses_times_of_day() {
        assert_eq!(parse_time_of_day(Some("00:00")), Some(0));
        assert_eq!(parse_time_of_day(Some("23:59")), Some(23 * 60 + 59));
        assert_eq!(parse_time_of_day(Some("24:00")), None);
        assert_eq!(parse_time_of_day(Some("12:60")), None);
        assert_eq!(parse_time_of_day(Some("1:00")), None);
        assert_eq!(parse_time_of_day(Some("12:00:00")), None);
        assert_eq!(parse_time_of_day(Some("")), None);
        assert_eq!(parse_time_of_day(None), None);
    }

    #[test]
    fn bedtime_night_is_the_date_the_window_started() {
        assert_eq!(
            bedtime_night_key((2026, 12, 22), 23 * 60, 22 * 60),
            "2026-12-22"
        );
        assert_eq!(bedtime_night_key((2026, 12, 22), 60, 22 * 60), "2026-12-21");
        assert_eq!(bedtime_night_key((2026, 3, 1), 60, 22 * 60), "2026-02-28");
        assert_eq!(bedtime_night_key((2028, 3, 1), 60, 22 * 60), "2028-02-29");
        assert_eq!(bedtime_night_key((2027, 1, 1), 60, 22 * 60), "2026-12-31");
        assert_eq!(minute_of_day(23, 59), 23 * 60 + 59);
        assert_eq!(local_date_key(2026, 1, 2), "2026-01-02");
    }

    #[test]
    fn formats_durations_as_translation_keys() {
        assert_eq!(format_whole_minutes(45).key, "Stats.Minutes");
        assert_eq!(format_whole_minutes(45).minutes, Some(45));
        assert_eq!(format_whole_minutes(120).key, "Stats.Hours");
        assert_eq!(format_whole_minutes(120).hours, Some(2));
        let both = format_whole_minutes(125);
        assert_eq!(both.key, "Stats.Hours and minutes");
        assert_eq!((both.hours, both.minutes), (Some(2), Some(5)));

        assert_eq!(format_watch_duration(0.0).minutes, Some(0));
        assert_eq!(format_watch_duration(-5.0).key, "Stats.Minutes");
        assert_eq!(format_watch_duration(59.0).key, "Stats.Less than a minute");
        assert_eq!(format_watch_duration(60.0).minutes, Some(1));
        assert_eq!(format_watch_duration(90.0).minutes, Some(2));
    }
}

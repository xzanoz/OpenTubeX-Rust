//! Pure decisions of `src/renderer/views/Stats/Stats.vue`.
//!
//! Caller boundary: Vue reactivity, store getters, routing, i18n/date and
//! duration formatting, device sync helpers, period bucketing and DOM
//! measurement/focus stay with the caller. It hands in numbers, date keys
//! and already-bucketed points.

pub const DAY_SECONDS: u64 = 24 * 60 * 60;
pub const RESET_PROMPT_VALUES: [&str; 2] = ["reset", "cancel"];
/// Denser charts show only the dot of the current point until pointed at.
pub const DENSE_POINTS: usize = 31;
pub const TOOLTIP_CHANNELS: usize = 3;
pub const DEFAULT_RANGE: &str = "14";
pub const SUMMARY_ICONS: [&str; 4] = ["calendar-day", "calendar-days", "clock", "gauge"];
pub const WEEKLY_TOTALS_WEEKS: usize = 8;
pub const MIN_WEEKLY_PERCENT: f64 = 3.0;
pub const LABELS_FIT: f64 = 14.0;
pub const CHART_WIDTH: f64 = 680.0;
pub const CHART_LEFT: f64 = 10.0;
pub const CHART_BASELINE_Y: f64 = 190.0;
pub const CHART_HEIGHT: f64 = 160.0;
pub const MIN_PLAYBACK_SPEED_INTERVAL: f64 = 0.05;

pub fn is_local_device_selected(sync_visible: bool, selected: &str) -> bool {
    !sync_visible || selected == "local"
}
pub fn has_data(seconds_by_date: &[f64]) -> bool {
    seconds_by_date.iter().any(|seconds| *seconds > 0.0)
}
pub fn watch_stats_visible(remember_history: bool, enable_watch_stats: bool) -> bool {
    remember_history && enable_watch_stats
}
/// `all`, `local`, then the other devices in order.
pub fn device_values<'a>(other_device_ids: &[&'a str]) -> Vec<&'a str> {
    let mut values = vec!["all", "local"];
    values.extend_from_slice(other_device_ids);
    values
}
/// A selection that vanished falls back to all devices.
pub fn valid_selected_device<'a>(values: &[&str], selected: &'a str) -> &'a str {
    if values.contains(&selected) {
        selected
    } else {
        "all"
    }
}
/// Fallback device icon when the platform is unknown.
pub fn device_icon<'a>(platform: Option<&str>, platform_icon: Option<&'a str>) -> &'a str {
    match platform {
        Some(p) if !p.is_empty() => platform_icon.unwrap_or("devices"),
        _ => "devices",
    }
}

/// Speed choices from the interval up to the maximum, keeping a selected
/// speed that is off-grid. Values are rounded to two decimals, as strings.
pub fn playback_speed_values(interval: f64, maximum: f64, selected: f64) -> Vec<String> {
    let interval = interval.max(MIN_PLAYBACK_SPEED_INTERVAL);
    let mut speeds = Vec::new();
    let mut speed = interval;
    while speed <= maximum {
        speeds.push((speed * 100.0).round() / 100.0);
        speed += interval;
    }
    if selected.is_finite() && !speeds.contains(&selected) {
        speeds.push(selected);
        speeds.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    }
    speeds.iter().map(|speed| format!("{speed}")).collect()
}

/// The historical adjustment prompt opens once, for local data only.
pub fn should_open_historical_adjustment(
    mounted: bool,
    local_selected: bool,
    has_estimate: bool,
    historical_speed_set: bool,
    already_shown: bool,
) -> bool {
    mounted && local_selected && has_estimate && !historical_speed_set && !already_shown
}
pub fn reset_allowed(option: Option<&str>, local_selected: bool) -> bool {
    option == Some("reset") && local_selected
}

pub fn total_seconds(seconds_by_date: &[f64]) -> f64 {
    seconds_by_date.iter().sum()
}
/// Average over calendar days since the first recorded date, inclusive.
/// `elapsed_days` is the rounded day difference; `None` means no data.
pub fn daily_average_seconds(total: f64, elapsed_days: Option<i64>) -> f64 {
    match elapsed_days {
        None => 0.0,
        Some(days) => total / (days + 1).max(1) as f64,
    }
}
pub fn remaining_daily_seconds(
    limit_minutes: f64,
    extra_seconds: f64,
    recorded_seconds: f64,
    unrecorded_seconds: f64,
) -> f64 {
    limit_minutes * 60.0 + extra_seconds - recorded_seconds - unrecorded_seconds
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TodayHint {
    SoFarToday,
    LeftOfLimit,
    LimitReached,
}
/// The limit hint only applies to the devices the limit counts.
pub fn today_hint(
    limit_minutes: f64,
    ignored: bool,
    sync_visible: bool,
    selected: &str,
    limit_devices: &str,
    remaining_seconds: f64,
) -> TodayHint {
    if limit_minutes == 0.0 || ignored || (sync_visible && selected != limit_devices) {
        TodayHint::SoFarToday
    } else if remaining_seconds > 0.0 {
        TodayHint::LeftOfLimit
    } else {
        TodayHint::LimitReached
    }
}

pub fn period_eyebrow_key(unit: &str) -> Option<&'static str> {
    match unit {
        "day" => Some("Stats.Day by day"),
        "week" => Some("Stats.Week by week"),
        "month" => Some("Stats.Month by month"),
        _ => None,
    }
}
/// Date keys sort lexicographically, so the period filter is a comparison.
pub fn in_period(date_key: &str, start_key: &str) -> bool {
    date_key >= start_key
}
pub fn is_dense_chart(point_count: usize) -> bool {
    point_count > DENSE_POINTS
}
/// About fourteen labels fit below the chart.
pub fn label_step(point_count: usize) -> usize {
    (point_count as f64 / LABELS_FIT).ceil() as usize
}
pub fn period_maximum(seconds: &[f64]) -> f64 {
    seconds.iter().fold(0.0_f64, |max, s| max.max(*s))
}
/// One chart point; a zero maximum still scales against 1.
pub fn chart_point(index: usize, point_count: usize, seconds: f64, maximum: f64) -> (f64, f64) {
    let maximum = if maximum == 0.0 { 1.0 } else { maximum };
    let step = CHART_WIDTH / (point_count.saturating_sub(1).max(1)) as f64;
    (
        CHART_LEFT + index as f64 * step,
        CHART_BASELINE_Y - (seconds / maximum) * CHART_HEIGHT,
    )
}
/// Arrow keys follow reading direction; Home/End jump to the ends.
pub fn point_key_target(key: &str, rtl: bool, index: usize, last: usize) -> Option<usize> {
    let forward = if rtl { "ArrowLeft" } else { "ArrowRight" };
    let backward = if rtl { "ArrowRight" } else { "ArrowLeft" };
    let target = if key == forward {
        index as i64 + 1
    } else if key == backward {
        index as i64 - 1
    } else if key == "Home" {
        0
    } else if key == "End" {
        last as i64
    } else {
        return None;
    };
    Some(target.clamp(0, last as i64) as usize)
}

/// Monotone cubic (Fritsch-Carlson) path through evenly spaced points, so
/// the line stays smooth without overshooting or dipping below zero.
/// Needs at least two points, as in the source.
pub fn smooth_path(points: &[(f64, f64)]) -> String {
    let step = points[1].0 - points[0].0;
    let slopes: Vec<f64> = points
        .windows(2)
        .map(|pair| (pair[1].1 - pair[0].1) / step)
        .collect();
    let mut tangents: Vec<f64> = (0..points.len())
        .map(|index| {
            if index == 0 {
                slopes[0]
            } else if index == points.len() - 1 {
                slopes[index - 1]
            } else if slopes[index - 1] * slopes[index] <= 0.0 {
                0.0
            } else {
                (slopes[index - 1] + slopes[index]) / 2.0
            }
        })
        .collect();
    for (index, slope) in slopes.iter().enumerate() {
        if *slope == 0.0 {
            tangents[index] = 0.0;
            tangents[index + 1] = 0.0;
            continue;
        }
        let before = tangents[index] / slope;
        let after = tangents[index + 1] / slope;
        let magnitude = before * before + after * after;
        if magnitude > 9.0 {
            let scale = 3.0 / magnitude.sqrt();
            tangents[index] = scale * before * slope;
            tangents[index + 1] = scale * after * slope;
        }
    }
    let mut path = String::new();
    for (index, point) in points.iter().enumerate() {
        if index == 0 {
            path = format!("M {} {}", point.0, point.1);
        } else {
            let previous = points[index - 1];
            let third = step / 3.0;
            path = format!(
                "{path} C {} {}, {} {}, {} {}",
                previous.0 + third,
                previous.1 + tangents[index - 1] * third,
                point.0 - third,
                point.1 - tangents[index] * third,
                point.0,
                point.1
            );
        }
    }
    path
}

/// Weekly bar share; any watched week keeps a visible sliver.
pub fn weekly_percentage(seconds: f64, maximum: f64) -> f64 {
    if maximum == 0.0 {
        0.0
    } else {
        ((seconds / maximum) * 100.0).max(if seconds > 0.0 {
            MIN_WEEKLY_PERCENT
        } else {
            0.0
        })
    }
}
/// Device segment edge fades; fractional boundaries count past 1px.
pub fn device_segment_fades(rtl: bool, offset: f64, remaining: f64) -> (bool, bool) {
    if rtl {
        (remaining > 1.0, offset > 1.0)
    } else {
        (offset > 1.0, remaining > 1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn devices_and_visibility() {
        assert!(is_local_device_selected(false, "other"));
        assert!(is_local_device_selected(true, "local"));
        assert!(!is_local_device_selected(true, "all"));
        assert!(has_data(&[0.0, 5.0]));
        assert!(!has_data(&[0.0]));
        assert!(watch_stats_visible(true, true));
        assert_eq!(device_values(&["phone"]), ["all", "local", "phone"]);
        assert_eq!(valid_selected_device(&["all", "local"], "gone"), "all");
        assert_eq!(valid_selected_device(&["all", "phone"], "phone"), "phone");
        assert_eq!(device_icon(None, Some("mobile")), "devices");
        assert_eq!(device_icon(Some("android"), Some("mobile")), "mobile");
    }

    #[test]
    fn speeds_prompts_and_totals() {
        assert_eq!(
            playback_speed_values(0.25, 1.0, 1.0),
            ["0.25", "0.5", "0.75", "1"]
        );
        assert_eq!(playback_speed_values(0.5, 1.0, 0.75), ["0.5", "0.75", "1"]);
        assert!(should_open_historical_adjustment(
            true, true, true, false, false
        ));
        assert!(!should_open_historical_adjustment(
            true, true, true, true, false
        ));
        assert!(reset_allowed(Some("reset"), true));
        assert!(!reset_allowed(Some("cancel"), true));
        assert!(!reset_allowed(None, true));
        assert_eq!(total_seconds(&[10.0, 20.0]), 30.0);
        assert_eq!(daily_average_seconds(100.0, None), 0.0);
        assert_eq!(daily_average_seconds(90.0, Some(2)), 30.0);
        assert_eq!(remaining_daily_seconds(60.0, 0.0, 1800.0, 60.0), 1740.0);
        assert_eq!(
            today_hint(0.0, false, false, "local", "local", 5.0),
            TodayHint::SoFarToday
        );
        assert_eq!(
            today_hint(60.0, false, true, "phone", "local", 5.0),
            TodayHint::SoFarToday
        );
        assert_eq!(
            today_hint(60.0, false, false, "local", "local", 5.0),
            TodayHint::LeftOfLimit
        );
        assert_eq!(
            today_hint(60.0, false, false, "local", "local", 0.0),
            TodayHint::LimitReached
        );
    }

    #[test]
    fn chart_math() {
        assert_eq!(period_eyebrow_key("week"), Some("Stats.Week by week"));
        assert_eq!(period_eyebrow_key("year"), None);
        assert!(in_period("2026-12-23", "2026-12-01"));
        assert!(!in_period("2026-11-30", "2026-12-01"));
        assert!(is_dense_chart(32));
        assert!(!is_dense_chart(31));
        assert_eq!(label_step(14), 1);
        assert_eq!(label_step(15), 2);
        assert_eq!(period_maximum(&[3.0, 9.0]), 9.0);
        assert_eq!(chart_point(0, 2, 0.0, 0.0), (10.0, 190.0));
        assert_eq!(chart_point(1, 2, 50.0, 100.0), (690.0, 110.0));
        assert_eq!(point_key_target("ArrowRight", false, 0, 4), Some(1));
        assert_eq!(point_key_target("ArrowRight", true, 0, 4), Some(0));
        assert_eq!(point_key_target("End", false, 0, 4), Some(4));
        assert_eq!(point_key_target("a", false, 0, 4), None);
        assert_eq!(weekly_percentage(0.0, 100.0), 0.0);
        assert_eq!(weekly_percentage(1.0, 100.0), 3.0);
        assert_eq!(weekly_percentage(50.0, 100.0), 50.0);
        assert_eq!(device_segment_fades(false, 2.0, 0.0), (true, false));
        assert_eq!(device_segment_fades(true, 2.0, 0.0), (false, true));
    }

    #[test]
    fn smooth_path_is_monotone_cubic() {
        let path = smooth_path(&[(10.0, 190.0), (350.0, 110.0), (690.0, 110.0)]);
        assert!(path.starts_with("M 10 190 C "));
        assert!(path.ends_with(", 690 110"));
        // Flat second segment: tangents at its ends are zeroed.
        assert!(path.contains("576.6666666666666 110"));
    }
}

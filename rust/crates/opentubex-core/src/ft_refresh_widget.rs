//! Port of the pure logic in
//! `src/renderer/components/FtRefreshWidget/FtRefreshWidget.vue`.
//!
//! Caller boundary: rendering, the one-second ticker, visibility and
//! tab lifecycle listeners, the store shortcut lookup, and relative
//! time formatting stay with the caller. This module holds the
//! countdown math, the hourglass spin decision, when the ticker
//! should run, and what the refresh button and pull-to-refresh emit.

/// Circumference of the countdown ring, `2 * Math.PI * 7`.
pub const COUNTDOWN_CIRCUMFERENCE: f64 = 2.0 * std::f64::consts::PI * 7.0;
/// Milliseconds in the final minute.
pub const FINAL_MINUTE_MS: f64 = 60.0 * 1000.0;
/// Ticker period in milliseconds.
pub const TICKER_MS: u64 = 1000;
/// Default of the `nextAutoRefreshAt` and `autoRefreshInterval`
/// props: no auto refresh scheduled.
pub const DEFAULT_NEXT_AUTO_REFRESH_AT: f64 = 0.0;
/// Extra class on the countdown in its final minute.
pub const FINAL_MINUTE_CLASS: &str = "finalMinute";
/// Extra class while the hourglass spins.
pub const SPIN_CLASS: &str = "spinHourglass";

/// Milliseconds left until the auto refresh, never negative.
pub fn remaining(next_auto_refresh_at: f64, now: f64) -> f64 {
    let left = next_auto_refresh_at - now;
    if left.is_nan() {
        // `Math.max(NaN, 0)` is NaN.
        f64::NAN
    } else if left >= 0.0 {
        left
    } else {
        0.0
    }
}

/// Whole minutes left, rounding up, so the last partial minute is 1.
pub fn remaining_minutes(remaining_ms: f64) -> f64 {
    (remaining_ms / FINAL_MINUTE_MS).ceil()
}

/// The final minute includes the moment the countdown reaches zero.
pub fn is_final_minute(remaining_ms: f64) -> bool {
    remaining_ms <= FINAL_MINUTE_MS
}

/// What the countdown watcher does to the hourglass spin: a new
/// timestamp or interval stops it, a minute ticking down (but not
/// into the final minute) starts it, anything else leaves it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpinAction {
    Start,
    Stop,
    Keep,
}

/// The watcher on `[nextAutoRefreshAt, autoRefreshInterval,
/// remainingMinutes]`.
pub fn spin_action(
    timestamp: f64,
    interval: f64,
    minutes: f64,
    previous_timestamp: f64,
    previous_interval: f64,
    previous_minutes: f64,
) -> SpinAction {
    if timestamp != previous_timestamp || interval != previous_interval {
        SpinAction::Stop
    } else if minutes < previous_minutes && minutes > 1.0 {
        SpinAction::Start
    } else {
        SpinAction::Keep
    }
}

/// The unit of a relative time value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RelativeUnit {
    Second,
    Minute,
    Hour,
}

impl RelativeUnit {
    /// The unit name handed to `Intl.RelativeTimeFormat`.
    pub fn name(self) -> &'static str {
        match self {
            RelativeUnit::Second => "second",
            RelativeUnit::Minute => "minute",
            RelativeUnit::Hour => "hour",
        }
    }
}

/// `Math.round` for the non-negative values used here: halves round
/// up.
fn js_round(value: f64) -> f64 {
    (value + 0.5).floor()
}

/// `getRelativeTimeValue`: the signed value and unit for the tooltip,
/// rounding to seconds, then minutes, then hours as each grows.
pub fn relative_time_value(remaining_ms: f64) -> (i64, RelativeUnit) {
    let direction: i64 = if remaining_ms < 0.0 { -1 } else { 1 };
    let abs_seconds = js_round(remaining_ms.abs() / 1000.0).max(0.0);
    if abs_seconds < 60.0 {
        return (direction * abs_seconds as i64, RelativeUnit::Second);
    }
    let abs_minutes = js_round(abs_seconds / 60.0);
    if abs_minutes < 60.0 {
        return (direction * abs_minutes as i64, RelativeUnit::Minute);
    }
    (
        direction * js_round(abs_minutes / 60.0) as i64,
        RelativeUnit::Hour,
    )
}

/// The tooltip shows only when an auto refresh is scheduled with an
/// interval.
pub fn tooltip_shown(next_auto_refresh_at: f64, auto_refresh_interval: f64) -> bool {
    next_auto_refresh_at > 0.0 && auto_refresh_interval > 0.0
}

/// The `--countdown-offset` value: the ring's stroke offset for the
/// elapsed fraction, snapped to half pixels so its transition does
/// not repaint every frame. Progress is capped at 1, so a remaining
/// time past the interval shows a full ring.
pub fn countdown_offset(remaining_ms: f64, auto_refresh_interval: f64) -> f64 {
    let ratio = remaining_ms / auto_refresh_interval;
    let progress = if ratio.is_nan() {
        f64::NAN
    } else if ratio <= 1.0 {
        ratio
    } else {
        1.0
    };
    js_round(COUNTDOWN_CIRCUMFERENCE * (1.0 - progress) * 2.0) / 2.0
}

/// The countdown is on screen, and so needs its per-second tick,
/// only while scheduled, the document is visible, and the tab is
/// presented (`None` when there is no tab context).
pub fn countdown_visible(
    next_auto_refresh_at: f64,
    auto_refresh_interval: f64,
    document_visible: bool,
    tab_presented: Option<bool>,
) -> bool {
    next_auto_refresh_at > 0.0
        && auto_refresh_interval > 0.0
        && document_visible
        && tab_presented.unwrap_or(true)
}

/// Starting the ticker is a no-op while one already runs.
pub fn should_start_ticker(ticker_running: bool) -> bool {
    !ticker_running
}

/// The refresh button is disabled only while no refresh runs and
/// refreshing is disabled; while a refresh runs it stays enabled so
/// it can cancel.
pub fn button_disabled(refresh_in_progress: bool, disable_refresh: bool) -> bool {
    !refresh_in_progress && disable_refresh
}

/// The button icon name (both `fas` in the source): a cross while a
/// refresh runs, the rotate arrows otherwise.
pub fn button_icon(refresh_in_progress: bool) -> &'static str {
    if refresh_in_progress {
        "xmark"
    } else {
        "arrows-rotate"
    }
}

/// What activating the button emits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClickAction {
    Cancel,
    Click,
}

/// `click`: the same button cancels a running refresh.
pub fn click_action(refresh_in_progress: bool) -> ClickAction {
    if refresh_in_progress {
        ClickAction::Cancel
    } else {
        ClickAction::Click
    }
}

/// What a pull-to-refresh request does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PullAction {
    /// The tab is not presented; the request is left unhandled.
    Ignored,
    /// Handled, but no refresh starts.
    Handled,
    /// Handled, and a refresh starts.
    HandledAndRefresh,
}

/// The tab lifecycle pull-to-refresh handler.
pub fn pull_to_refresh(
    tab_presented: Option<bool>,
    disable_refresh: bool,
    refresh_in_progress: bool,
) -> PullAction {
    if tab_presented == Some(false) {
        return PullAction::Ignored;
    }
    if !disable_refresh && !refresh_in_progress {
        PullAction::HandledAndRefresh
    } else {
        PullAction::Handled
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remaining_never_goes_negative() {
        assert_eq!(remaining(10_000.0, 4_000.0), 6_000.0);
        assert_eq!(remaining(4_000.0, 10_000.0), 0.0);
        assert!(remaining(f64::NAN, 0.0).is_nan());
    }

    #[test]
    fn minutes_round_up_and_final_minute_includes_zero() {
        assert_eq!(remaining_minutes(0.0), 0.0);
        assert_eq!(remaining_minutes(1.0), 1.0);
        assert_eq!(remaining_minutes(60_000.0), 1.0);
        assert_eq!(remaining_minutes(60_001.0), 2.0);
        assert!(is_final_minute(60_000.0));
        assert!(is_final_minute(0.0));
        assert!(!is_final_minute(60_001.0));
    }

    #[test]
    fn spin_starts_on_minute_ticks_outside_the_final_minute() {
        // Same schedule, minutes ticked 5 to 4: spin.
        assert_eq!(
            spin_action(100.0, 60.0, 4.0, 100.0, 60.0, 5.0),
            SpinAction::Start
        );
        // Ticking into the final minute does not spin.
        assert_eq!(
            spin_action(100.0, 60.0, 1.0, 100.0, 60.0, 2.0),
            SpinAction::Keep
        );
        // No tick, no change.
        assert_eq!(
            spin_action(100.0, 60.0, 4.0, 100.0, 60.0, 4.0),
            SpinAction::Keep
        );
    }

    #[test]
    fn spin_stops_on_a_new_schedule() {
        assert_eq!(
            spin_action(200.0, 60.0, 4.0, 100.0, 60.0, 5.0),
            SpinAction::Stop
        );
        assert_eq!(
            spin_action(100.0, 30.0, 4.0, 100.0, 60.0, 5.0),
            SpinAction::Stop
        );
    }

    #[test]
    fn relative_time_seconds() {
        assert_eq!(relative_time_value(0.0), (0, RelativeUnit::Second));
        assert_eq!(relative_time_value(400.0), (0, RelativeUnit::Second));
        assert_eq!(relative_time_value(500.0), (1, RelativeUnit::Second));
        assert_eq!(relative_time_value(59_499.0), (59, RelativeUnit::Second));
        // Past times are negative; -0 shows as 0.
        assert_eq!(relative_time_value(-30_000.0), (-30, RelativeUnit::Second));
        assert_eq!(relative_time_value(-400.0), (0, RelativeUnit::Second));
    }

    #[test]
    fn relative_time_minutes_and_hours() {
        // 59.5 seconds rounds to 60, which becomes one minute.
        assert_eq!(relative_time_value(59_500.0), (1, RelativeUnit::Minute));
        assert_eq!(relative_time_value(90_000.0), (2, RelativeUnit::Minute));
        assert_eq!(
            relative_time_value(59.0 * 60_000.0),
            (59, RelativeUnit::Minute)
        );
        // 59.5 minutes rounds to 60, which becomes one hour.
        assert_eq!(
            relative_time_value(59.5 * 60_000.0),
            (1, RelativeUnit::Hour)
        );
        assert_eq!(
            relative_time_value(150.0 * 60_000.0),
            (3, RelativeUnit::Hour)
        );
        assert_eq!(
            relative_time_value(-120.0 * 60_000.0),
            (-2, RelativeUnit::Hour)
        );
    }

    #[test]
    fn tooltip_needs_a_schedule_and_interval() {
        assert!(tooltip_shown(100.0, 60.0));
        assert!(!tooltip_shown(0.0, 60.0));
        assert!(!tooltip_shown(100.0, 0.0));
        assert!(!tooltip_shown(-100.0, 60.0));
    }

    #[test]
    fn countdown_offset_snaps_to_half_pixels() {
        // Nothing elapsed: no offset. All elapsed: full circumference,
        // snapped.
        assert_eq!(countdown_offset(60_000.0, 60_000.0), 0.0);
        assert_eq!(countdown_offset(0.0, 60_000.0), 44.0);
        // Half elapsed is half the circumference, snapped to 22.
        assert_eq!(countdown_offset(30_000.0, 60_000.0), 22.0);
        // Remaining past the interval caps progress at a full ring.
        assert_eq!(countdown_offset(120_000.0, 60_000.0), 0.0);
        assert!(countdown_offset(0.0, 0.0).is_nan());
    }

    #[test]
    fn countdown_visible_gates_the_ticker() {
        assert!(countdown_visible(100.0, 60.0, true, None));
        assert!(countdown_visible(100.0, 60.0, true, Some(true)));
        assert!(!countdown_visible(100.0, 60.0, true, Some(false)));
        assert!(!countdown_visible(100.0, 60.0, false, None));
        assert!(!countdown_visible(0.0, 60.0, true, None));
        assert!(!countdown_visible(100.0, 0.0, true, None));
        assert!(should_start_ticker(false));
        assert!(!should_start_ticker(true));
    }

    #[test]
    fn button_state_and_click() {
        assert!(button_disabled(false, true));
        assert!(!button_disabled(true, true));
        assert!(!button_disabled(false, false));
        assert_eq!(button_icon(true), "xmark");
        assert_eq!(button_icon(false), "arrows-rotate");
        assert_eq!(click_action(true), ClickAction::Cancel);
        assert_eq!(click_action(false), ClickAction::Click);
    }

    #[test]
    fn pull_to_refresh_rules() {
        assert_eq!(
            pull_to_refresh(Some(false), false, false),
            PullAction::Ignored
        );
        assert_eq!(
            pull_to_refresh(Some(true), false, false),
            PullAction::HandledAndRefresh
        );
        assert_eq!(
            pull_to_refresh(None, false, false),
            PullAction::HandledAndRefresh
        );
        assert_eq!(pull_to_refresh(None, true, false), PullAction::Handled);
        assert_eq!(pull_to_refresh(None, false, true), PullAction::Handled);
    }
}

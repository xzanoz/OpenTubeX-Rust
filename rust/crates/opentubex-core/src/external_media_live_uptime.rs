//! Port of `src/renderer/views/ExternalMedia/ExternalMediaLiveUptime.vue`.
//!
//! Caller boundary: the timer, the `IntersectionObserver`, the
//! `visibilitychange` listener, `isAppHidden`, i18n, and formatting the
//! duration as a timestamp (`formatDurationAsTimestamp`) stay with the
//! caller; this module keeps the pure decisions: whether the uptime
//! ticks, the delay to the next uptime second, and the uptime in seconds
//! to format. There is no JavaScript unit test for this module; the tests
//! below come from the source branches.

/// The component's props. `started_at` is when the stream started, in ms
/// since the epoch; `active` defaults to `true` when the caller does not
/// pass it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExternalMediaLiveUptimeProps {
    pub started_at: i64,
    pub active: Option<bool>,
}

impl ExternalMediaLiveUptimeProps {
    pub fn active(&self) -> bool {
        self.active.unwrap_or(true)
    }
}

/// The `update` decision: nobody sees the uptime offscreen, in a
/// background tab, or in a hidden app, so it only ticks while active, on
/// screen, and the app is not hidden. The caller clears any pending
/// timer first and starts one only when this returns `true`.
pub fn should_tick(active: bool, on_screen: bool, app_hidden: bool) -> bool {
    active && on_screen && !app_hidden
}

/// The `tick` timer delay in ms: until the next second of the uptime, not
/// of the clock. On an exact uptime second the delay is a full 1000 ms,
/// matching `1000 - (((now - startedAt) % 1000) + 1000) % 1000`, including
/// for a `started_at` in the future.
pub fn next_tick_delay_ms(now_ms: i64, started_at_ms: i64) -> i64 {
    1000 - (now_ms - started_at_ms).rem_euclid(1000)
}

/// The seconds handed to `formatDurationAsTimestamp` for the `uptime`
/// computed value: elapsed seconds, floored at zero before the stream
/// starts. Fractional seconds are kept, as in the source.
pub fn uptime_seconds(now_ms: i64, started_at_ms: i64) -> f64 {
    ((now_ms - started_at_ms) as f64 / 1000.0).max(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn active_defaults_to_true() {
        let props = ExternalMediaLiveUptimeProps {
            started_at: 1_000,
            active: None,
        };
        assert!(props.active());
        let props = ExternalMediaLiveUptimeProps {
            started_at: 1_000,
            active: Some(false),
        };
        assert!(!props.active());
    }

    #[test]
    fn should_tick_needs_all_three_conditions() {
        assert!(should_tick(true, true, false));
        assert!(!should_tick(false, true, false));
        assert!(!should_tick(true, false, false));
        assert!(!should_tick(true, true, true));
        assert!(!should_tick(false, false, true));
    }

    #[test]
    fn next_tick_delay_aligns_to_uptime_second() {
        assert_eq!(next_tick_delay_ms(10_000, 10_000), 1000);
        assert_eq!(next_tick_delay_ms(10_001, 10_000), 999);
        assert_eq!(next_tick_delay_ms(10_999, 10_000), 1);
        assert_eq!(next_tick_delay_ms(11_000, 10_000), 1000);
        // The alignment follows started_at, not the wall clock second.
        assert_eq!(next_tick_delay_ms(10_250, 10_100), 850);
    }

    #[test]
    fn next_tick_delay_before_start() {
        // JavaScript: (-500 % 1000 + 1000) % 1000 = 500, delay 500.
        assert_eq!(next_tick_delay_ms(9_500, 10_000), 500);
        assert_eq!(next_tick_delay_ms(9_000, 10_000), 1000);
        assert_eq!(next_tick_delay_ms(8_999, 10_000), 1);
    }

    #[test]
    fn uptime_seconds_elapsed_and_floored() {
        assert_eq!(uptime_seconds(10_000, 10_000), 0.0);
        assert_eq!(uptime_seconds(71_500, 10_000), 61.5);
        assert_eq!(uptime_seconds(9_000, 10_000), 0.0);
    }
}

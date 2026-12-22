//! Port of the pure decisions in
//! `src/renderer/components/DownloadActivityTime/DownloadActivityTime.vue`.
//!
//! Caller boundary: the per-second clock (`useSecondsClock`), rendering,
//! and formatting the seconds as a timestamp
//! (`formatDurationAsTimestamp`, which floors to whole seconds) stay
//! with the caller. This module holds the elapsed-seconds value handed
//! to that formatter, so the once-a-second re-render stays confined to
//! this text while a download prepares or processes without progress.

/// Class of the rendered span.
pub const ROOT_CLASS: &str = "downloadActivityTime";
/// Text the `::before` rule puts in front of the time.
pub const PREFIX: &str = "• ";

/// Seconds from `since_ms` to `now_ms`, both Unix timestamps in
/// milliseconds: `Math.max(0, (now - since) / 1000)`. A start in the
/// future clamps to zero rather than counting negative, the fraction
/// is kept for the formatter to floor, and a `NaN` on either side
/// stays `NaN`, as `Math.max` propagates it where Rust's `f64::max`
/// would drop it.
pub fn elapsed_seconds(now_ms: f64, since_ms: f64) -> f64 {
    let seconds = (now_ms - since_ms) / 1000.0;
    if seconds.is_nan() || seconds > 0.0 {
        seconds
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn elapsed_keeps_the_fraction() {
        assert_eq!(elapsed_seconds(61_500.0, 1_000.0), 60.5);
        assert_eq!(elapsed_seconds(1_001.0, 1_000.0), 0.001);
        assert_eq!(elapsed_seconds(1_000.0, 1_000.0), 0.0);
    }

    #[test]
    fn a_future_start_clamps_to_positive_zero() {
        let clamped = elapsed_seconds(1_000.0, 61_000.0);
        assert_eq!(clamped, 0.0);
        assert!(clamped.is_sign_positive());
        // An infinite start is as far in the future as it gets.
        assert_eq!(elapsed_seconds(1_000.0, f64::INFINITY), 0.0);
    }

    #[test]
    fn nan_and_infinity_follow_math_max() {
        assert!(elapsed_seconds(f64::NAN, 1_000.0).is_nan());
        assert!(elapsed_seconds(1_000.0, f64::NAN).is_nan());
        assert!(elapsed_seconds(f64::INFINITY, f64::INFINITY).is_nan());
        assert_eq!(elapsed_seconds(f64::INFINITY, 1_000.0), f64::INFINITY);
    }
}

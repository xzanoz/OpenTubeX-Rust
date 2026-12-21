//! Port of `src/renderer/helpers/player/ytDlpFormatAvailability.js`.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub const MAX_YT_DLP_FORMAT_AVAILABILITY_WAIT_MS: f64 = 15_000.0;

/// Matches yt-dlp's whole-second comparison when calculating its download
/// delay. `available_at` is a Unix timestamp in seconds, `now` one in
/// milliseconds.
pub fn get_yt_dlp_format_availability_wait_ms(available_at: Option<f64>, now: f64) -> f64 {
    available_at.unwrap_or(0.0) * 1000.0 - (now / 1000.0).floor() * 1000.0
}

/// Waits for a shortly delayed format, while rejecting stale or unexpectedly
/// distant timestamps so they cannot hold up every usable playback format.
/// Blocking, unlike the original's promise; callers run it off the UI thread.
pub fn wait_for_yt_dlp_format_availability(available_at: Option<f64>) -> bool {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis() as f64)
        .unwrap_or(0.0);
    let wait_ms = get_yt_dlp_format_availability_wait_ms(available_at, now);

    if wait_ms > MAX_YT_DLP_FORMAT_AVAILABILITY_WAIT_MS {
        return false;
    }
    if wait_ms > 0.0 {
        std::thread::sleep(Duration::from_millis(wait_ms as u64));
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    // Mirrors tests/unit/yt-dlp-format-availability.test.mjs.
    #[test]
    fn rejects_an_unexpectedly_long_delay() {
        let now_seconds = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs() as f64;
        let available_at = now_seconds + MAX_YT_DLP_FORMAT_AVAILABILITY_WAIT_MS / 1000.0 + 1.0;
        assert!(!wait_for_yt_dlp_format_availability(Some(available_at)));
    }

    #[test]
    fn wait_uses_whole_seconds_and_missing_means_available() {
        // 1_700_000_000.9s floors to the whole second, like yt-dlp.
        assert_eq!(
            get_yt_dlp_format_availability_wait_ms(Some(1_700_000_005.0), 1_700_000_000_900.0),
            5_000.0
        );
        assert!(wait_for_yt_dlp_format_availability(None));
    }
}

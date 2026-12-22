//! Pure decisions of `src/main/realtimeAudio.js`: raising audio
//! thread priority through RealtimeKit on Linux.
//!
//! Caller boundary: D-Bus (`dbus-native`), `prlimit` execution,
//! reading `/proc/<pid>/task`, timers, and logging stay with the
//! caller; this module only classifies threads and computes limits,
//! clamps, retries, and audible-renderer counts. No JS unit test
//! exists, so tests follow the source rules. Preserved quirks:
//! thread names are the Linux 15-character truncations, a too-low
//! realtime time limit marks the thread permanently failed, and
//! retries are at most once per rescan interval.

/// RealtimeKit D-Bus destination, path, and interface.
pub const RTKIT_DESTINATION: &str = "org.freedesktop.RealtimeKit1";
pub const RTKIT_PATH: &str = "/org/freedesktop/RealtimeKit1";
pub const RTKIT_INTERFACE: &str = "org.freedesktop.RealtimeKit1";

/// Thread names (15-char truncated) raised to realtime scheduling.
pub const RENDERER_REALTIME_THREADS: &[&str] = &["AudioOutputDevi"];
pub const AUDIO_SERVICE_REALTIME_THREADS: &[&str] = &["threaded-ml"];
/// Demux/decode thread: high priority only, too long for realtime.
pub const HIGH_PRIORITY_THREADS: &[&str] = &["Media"];

/// Chromium's values when RLIMIT_RTPRIO lets it raise threads itself.
pub const REALTIME_PRIORITY: i64 = 8;
pub const NICE_LEVEL: i64 = -10;
/// Rescan interval while any renderer is audible, in ms.
pub const RESCAN_INTERVAL_MS: u64 = 5_000;
/// Failed threads retry a few times, at most once per interval.
pub const MAX_ATTEMPTS: u32 = 3;
/// Below this realtime CPU time limit (microseconds) a thread could
/// be stopped right away, so realtime is refused.
pub const MIN_REALTIME_TIME_LIMIT_US: f64 = 50_000.0;

/// How a thread should be raised, if at all.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Raise {
    Realtime,
    HighPriority,
    None,
}

pub fn classify(name: &str, realtime_names: &[&str], high_names: &[&str]) -> Raise {
    if realtime_names.contains(&name) {
        Raise::Realtime
    } else if high_names.contains(&name) {
        Raise::HighPriority
    } else {
        Raise::None
    }
}

/// Priority clamped to RealtimeKit's maximum, nice level clamped to
/// its minimum: `Math.min(8, max)`, `Math.max(-10, min)`.
pub fn clamped_priority(max_priority: i64) -> i64 {
    REALTIME_PRIORITY.min(max_priority)
}

pub fn clamped_nice_level(min_nice_level: i64) -> i64 {
    NICE_LEVEL.max(min_nice_level)
}

/// One `prlimit --raw` limit token: `unlimited` is infinity.
pub fn parse_limit(token: &str) -> Option<f64> {
    if token == "unlimited" {
        Some(f64::INFINITY)
    } else {
        token.parse().ok()
    }
}

/// Parse `SOFT HARD` prlimit output.
pub fn parse_limits(stdout: &str) -> Option<(f64, f64)> {
    let mut parts = stdout.split_whitespace();
    Some((parse_limit(parts.next()?)?, parse_limit(parts.next()?)?))
}

/// The limit to set: `min(hard, maximum)`, refused below the safe
/// minimum. `Some(limit)` also tells whether prlimit must run:
/// only when soft or hard differs from it (see `needs_prlimit`).
pub fn realtime_time_limit(hard_limit: f64, maximum: f64) -> Option<f64> {
    let limit = hard_limit.min(maximum);
    (limit >= MIN_REALTIME_TIME_LIMIT_US).then_some(limit)
}

pub fn needs_prlimit(soft_limit: f64, hard_limit: f64, limit: f64) -> bool {
    soft_limit != limit || hard_limit != limit
}

/// A failed thread's retry state.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Failure {
    pub attempts: u32,
    pub retry_at_ms: f64,
}

impl Failure {
    /// Permanent failure for a too-low time limit.
    pub fn permanent() -> Self {
        Self {
            attempts: MAX_ATTEMPTS,
            retry_at_ms: f64::INFINITY,
        }
    }

    /// Next failure after an error at `now_ms`.
    pub fn after_error(previous: Option<Failure>, now_ms: f64) -> Self {
        Self {
            attempts: previous.map_or(1, |f| f.attempts + 1),
            retry_at_ms: now_ms + RESCAN_INTERVAL_MS as f64,
        }
    }

    /// Whether a scan must skip this thread: already raised, out of
    /// attempts, or still inside the retry interval. Immediate
    /// rescans on audio changes must not use up retries.
    pub fn blocks_scan(&self, now_ms: f64) -> bool {
        self.attempts >= MAX_ATTEMPTS || now_ms < self.retry_at_ms
    }
}

/// Audible web-contents count per renderer process: `+1`/`-1`,
/// removed at zero. Returns the new count (`0` means stop scanning
/// that process; no audible renderers at all stops the timer).
pub fn audible_count(current: u32, audible: bool) -> u32 {
    if audible {
        current + 1
    } else {
        current.saturating_sub(1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thread_classification() {
        assert_eq!(
            classify(
                "AudioOutputDevi",
                RENDERER_REALTIME_THREADS,
                HIGH_PRIORITY_THREADS
            ),
            Raise::Realtime
        );
        assert_eq!(
            classify("Media", RENDERER_REALTIME_THREADS, HIGH_PRIORITY_THREADS),
            Raise::HighPriority
        );
        assert_eq!(
            classify("threaded-ml", AUDIO_SERVICE_REALTIME_THREADS, &[]),
            Raise::Realtime
        );
        assert_eq!(
            classify("Media", AUDIO_SERVICE_REALTIME_THREADS, &[]),
            Raise::None
        );
    }

    #[test]
    fn clamps_follow_realtimekit_bounds() {
        assert_eq!(clamped_priority(20), 8);
        assert_eq!(clamped_priority(5), 5);
        assert_eq!(clamped_nice_level(-20), -10);
        assert_eq!(clamped_nice_level(-5), -5);
    }

    #[test]
    fn prlimit_parsing_and_limit_choice() {
        assert_eq!(
            parse_limits("unlimited unlimited\n"),
            Some((f64::INFINITY, f64::INFINITY))
        );
        assert_eq!(parse_limits("100000 200000"), Some((100_000.0, 200_000.0)));
        assert_eq!(parse_limits(""), None);
        assert_eq!(
            realtime_time_limit(f64::INFINITY, 200_000.0),
            Some(200_000.0)
        );
        assert_eq!(realtime_time_limit(60_000.0, 200_000.0), Some(60_000.0));
        assert_eq!(realtime_time_limit(10_000.0, 200_000.0), None);
        assert!(needs_prlimit(0.0, 200_000.0, 200_000.0));
        assert!(!needs_prlimit(200_000.0, 200_000.0, 200_000.0));
    }

    #[test]
    fn retry_budget_and_interval() {
        let first = Failure::after_error(None, 1_000.0);
        assert_eq!(first.attempts, 1);
        assert!(first.blocks_scan(1_000.0));
        assert!(!first.blocks_scan(6_000.0));
        let third =
            Failure::after_error(Some(Failure::after_error(Some(first), 6_000.0)), 11_000.0);
        assert_eq!(third.attempts, MAX_ATTEMPTS);
        assert!(third.blocks_scan(f64::MAX));
        assert!(Failure::permanent().blocks_scan(f64::MAX));
    }

    #[test]
    fn audible_counts_share_a_renderer() {
        assert_eq!(audible_count(0, true), 1);
        assert_eq!(audible_count(1, true), 2);
        assert_eq!(audible_count(2, false), 1);
        assert_eq!(audible_count(1, false), 0);
        assert_eq!(audible_count(0, false), 0);
    }
}

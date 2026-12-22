//! Port of the pure decisions in `src/renderer/helpers/removedVideos.js`.
//!
//! Caller boundary: the store getters, the Local/Invidious requests and
//! their fallback, the abort/timeout signals, the Electron claim/report
//! IPC, the pending listener, and logging stay with the caller. It hands
//! in the getter values, each classified status, each view count, and
//! each claim's ID counts, and runs the checks this module schedules.
//! Classification itself (`classifyPlayerAvailability` and friends in
//! `src/removedVideos.js`) is not ported here.

/// How long one availability or view-count check may take.
pub const CHECK_TIMEOUT_MS: u64 = 20_000;

/// `supportsRemovedVideoTracking`: only the desktop app's main process
/// tracks removed videos. The caller passes its `IS_ELECTRON` build flag.
pub fn supports_removed_video_tracking(is_electron: bool) -> bool {
    is_electron
}

/// Tracking also needs the metadata history it compares against.
pub fn is_removed_video_tracking_enabled(
    supports: bool,
    enable_video_metadata_cache: bool,
    track_removed_videos: bool,
) -> bool {
    supports && enable_video_metadata_cache && track_removed_videos
}

/// The status a check may report. `uncertain` is not an answer: the
/// original throws so the fallback API gets its turn, which the caller
/// does when this returns `None`.
pub fn certain_status(status: &str) -> Option<&str> {
    (status != "uncertain").then_some(status)
}

/// What one video check reports: its certain status, or `uncertain` when
/// every attempt failed or stayed uncertain.
pub fn check_video_outcome(result: Result<&str, ()>) -> &str {
    match result {
        Ok(status) => certain_status(status).unwrap_or("uncertain"),
        Err(()) => "uncertain",
    }
}

/// A view count is exact only as a non-negative safe integer
/// (`isViewCount` in `src/removedVideos.js`).
pub fn is_view_count(count: f64) -> bool {
    count.is_finite() && count >= 0.0 && count.fract() == 0.0 && count <= 9_007_199_254_740_991.0
}

/// The exact count, or `None` when no API gave one; the original throws
/// on a non-count so the fallback API gets its turn.
pub fn exact_view_count(count: Option<f64>) -> Option<f64> {
    count.filter(|count| is_view_count(*count))
}

/// Invidious reports 0 when it cannot read the count, so 0 is no answer.
pub fn invidious_view_count(total_views: Option<f64>) -> Option<f64> {
    exact_view_count(total_views.filter(|views| *views != 0.0))
}

/// Which About layout holds the view-count text: `view_count.text` wins,
/// `metadata.view_count` is the other layout. The caller parses the text
/// in the request language.
pub fn about_view_count_text<'a>(
    view_count_text: Option<&'a str>,
    metadata_view_count: Option<&'a str>,
) -> Option<&'a str> {
    view_count_text.or(metadata_view_count)
}

/// Whether a claim asks for nothing, which ends the claim loop. A missing
/// claim (`None`) ends it too.
pub fn claim_is_empty(claim: Option<(usize, usize)>) -> bool {
    matches!(claim, None | Some((0, 0)))
}

/// The `checking`/`checkAgain` pair: overlapping requests join the
/// running pass and ask for one more, instead of checking twice at once.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct RemovedVideoCheckLoop {
    checking: bool,
    check_again: bool,
}

/// What a `checkRemovedVideos` call should do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CheckRequest {
    /// Tracking is off; resolve without checking.
    Disabled,
    /// Start the loop now.
    Start,
    /// A loop is running; it will run once more after this pass.
    JoinRunning,
}

impl RemovedVideoCheckLoop {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn request(&mut self, enabled: bool) -> CheckRequest {
        if !enabled {
            return CheckRequest::Disabled;
        }
        if self.checking {
            self.check_again = true;
            return CheckRequest::JoinRunning;
        }
        self.checking = true;
        CheckRequest::Start
    }

    /// One pass finished. Returns whether to run another pass; when it
    /// returns `false` the loop has stopped and a later request starts
    /// a fresh one. The caller calls this after a failed pass too, as
    /// the original clears `checking` in a `finally`.
    pub fn finish_pass(&mut self) -> bool {
        if self.check_again {
            self.check_again = false;
            true
        } else {
            self.checking = false;
            false
        }
    }

    pub fn is_checking(&self) -> bool {
        self.checking
    }
}

/// What `startRemovedVideoChecks` sets up. Without support it returns a
/// no-op stop function and neither checks nor listens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StartChecks {
    pub check_now: bool,
    pub watch_enabled: bool,
    pub listen_pending: bool,
}

pub fn start_removed_video_checks(supports: bool) -> StartChecks {
    StartChecks {
        check_now: supports,
        watch_enabled: supports,
        listen_pending: supports,
    }
}

/// The watcher only re-checks when tracking turns on; checks that came
/// due while it was off wait for that.
pub fn should_check_on_enabled_change(enabled: bool) -> bool {
    enabled
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tracking_needs_support_and_both_settings() {
        assert!(supports_removed_video_tracking(true));
        assert!(!supports_removed_video_tracking(false));
        assert!(is_removed_video_tracking_enabled(true, true, true));
        assert!(!is_removed_video_tracking_enabled(false, true, true));
        assert!(!is_removed_video_tracking_enabled(true, false, true));
        assert!(!is_removed_video_tracking_enabled(true, true, false));
    }

    #[test]
    fn uncertain_is_not_a_certain_status() {
        assert_eq!(certain_status("available"), Some("available"));
        assert_eq!(certain_status("deleted"), Some("deleted"));
        assert_eq!(certain_status("uncertain"), None);
        assert_eq!(check_video_outcome(Ok("private")), "private");
        assert_eq!(check_video_outcome(Ok("uncertain")), "uncertain");
        assert_eq!(check_video_outcome(Err(())), "uncertain");
    }

    #[test]
    fn view_counts_must_be_exact() {
        assert!(is_view_count(0.0));
        assert!(is_view_count(1_234_567.0));
        assert!(is_view_count(9_007_199_254_740_991.0));
        assert!(!is_view_count(-1.0));
        assert!(!is_view_count(1.5));
        assert!(!is_view_count(f64::NAN));
        assert!(!is_view_count(f64::INFINITY));
        assert!(!is_view_count(9_007_199_254_740_992.0));
        assert_eq!(exact_view_count(Some(42.0)), Some(42.0));
        assert_eq!(exact_view_count(Some(4.2)), None);
        assert_eq!(exact_view_count(None), None);
    }

    #[test]
    fn invidious_zero_means_unread() {
        assert_eq!(invidious_view_count(Some(0.0)), None);
        assert_eq!(invidious_view_count(Some(7.0)), Some(7.0));
        assert_eq!(invidious_view_count(None), None);
    }

    #[test]
    fn about_layout_prefers_view_count_text() {
        assert_eq!(
            about_view_count_text(Some("1 views"), Some("2")),
            Some("1 views")
        );
        assert_eq!(about_view_count_text(None, Some("2")), Some("2"));
        assert_eq!(about_view_count_text(None, None), None);
        // An empty string is present in JS, so it still wins over metadata.
        assert_eq!(about_view_count_text(Some(""), Some("2")), Some(""));
    }

    #[test]
    fn empty_claims_end_the_loop() {
        assert!(claim_is_empty(None));
        assert!(claim_is_empty(Some((0, 0))));
        assert!(!claim_is_empty(Some((1, 0))));
        assert!(!claim_is_empty(Some((0, 1))));
    }

    #[test]
    fn overlapping_requests_join_and_rerun_once() {
        let mut loop_ = RemovedVideoCheckLoop::new();
        assert_eq!(loop_.request(false), CheckRequest::Disabled);
        assert!(!loop_.is_checking());
        assert_eq!(loop_.request(true), CheckRequest::Start);
        assert_eq!(loop_.request(true), CheckRequest::JoinRunning);
        assert_eq!(loop_.request(true), CheckRequest::JoinRunning);
        // Two joins still mean one extra pass, as in the original flag.
        assert!(loop_.finish_pass());
        assert!(loop_.is_checking());
        assert!(!loop_.finish_pass());
        assert!(!loop_.is_checking());
        assert_eq!(loop_.request(true), CheckRequest::Start);
    }

    #[test]
    fn disabled_request_does_not_join_a_running_loop() {
        let mut loop_ = RemovedVideoCheckLoop::new();
        assert_eq!(loop_.request(true), CheckRequest::Start);
        assert_eq!(loop_.request(false), CheckRequest::Disabled);
        assert!(!loop_.finish_pass());
    }

    #[test]
    fn start_sets_up_only_with_support() {
        assert_eq!(
            start_removed_video_checks(true),
            StartChecks {
                check_now: true,
                watch_enabled: true,
                listen_pending: true
            }
        );
        assert_eq!(
            start_removed_video_checks(false),
            StartChecks {
                check_now: false,
                watch_enabled: false,
                listen_pending: false
            }
        );
        assert!(should_check_on_enabled_change(true));
        assert!(!should_check_on_enabled_change(false));
    }
}

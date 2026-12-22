//! Requesting the paid-promotion disclosure during a video load, ported
//! from `requestPaidPromotion` and its call sites inside
//! `loadLocalVideoInfo` in `src/renderer/helpers/api/local.js`. Reading
//! the duration out of a response is already ported in
//! `paid_promotion` (`getPaidPromotionDurationMs`).
//!
//! Caller boundary: the player script, the `/player` request and its
//! promise, and the playback-start signal stay with the caller, which
//! starts the request when this module says so and feeds the outcome
//! back. There is no direct JavaScript unit test for this scheduling,
//! so the tests follow the source branches.

/// The `/player` request the disclosure is read from. The current WEB
/// player response does not include it; ANDROID exposes it as a
/// lightweight player overlay, requested once the script signature
/// timestamp is ready, without waiting for the token. `parse: false`
/// keeps the raw response, whose overlay the duration is read from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PaidPromotionRequest {
    pub path: &'static str,
    pub video_id: String,
    pub client: &'static str,
    pub racy_check_ok: bool,
    pub content_check_ok: bool,
    pub signature_timestamp: i64,
    pub parse: bool,
}

pub fn paid_promotion_request(video_id: &str, signature_timestamp: i64) -> PaidPromotionRequest {
    PaidPromotionRequest {
        path: "/player",
        video_id: video_id.to_string(),
        client: "ANDROID",
        racy_check_ok: true,
        content_check_ok: true,
        signature_timestamp,
        parse: false,
    }
}

/// When the first request starts. Live streams can need the Android
/// response's manifest before they play, so a known live or post-live
/// DVR video requests it at once; other videos only need the
/// disclosure, so it waits until it cannot slow down the start of
/// playback.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StartTiming {
    Immediately,
    AfterPlaybackStarts,
}

/// `knownDetails?.isLive || knownDetails?.isPostLiveDvr`: a missing
/// details object or field (`None`) is falsy, like `false`.
pub fn start_timing(is_live: Option<bool>, is_post_live_dvr: Option<bool>) -> StartTiming {
    if is_live == Some(true) || is_post_live_dvr == Some(true) {
        StartTiming::Immediately
    } else {
        StartTiming::AfterPlaybackStarts
    }
}

/// The deferred start survives a failed playback-start signal:
/// `afterPlaybackStarts().catch(() => {}).then(requestPaidPromotion)`
/// requests either way, because a failure must not fail the load.
pub fn requests_after_playback_signal(playback_start_failed: bool) -> bool {
    let _ = playback_start_failed;
    true
}

/// The memoized request: `paidPromotionRequest ??= ...` starts it once
/// per load, and every later caller shares that promise. A failure is
/// caught into `null`, so the memo stays and is never retried.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PaidPromotionGate {
    started: bool,
}

impl PaidPromotionGate {
    pub fn new() -> Self {
        Self::default()
    }

    /// Whether this call starts the request, or joins the one already
    /// started (or already failed into `null`).
    pub fn request(&mut self) -> bool {
        if self.started {
            false
        } else {
            self.started = true;
            true
        }
    }

    pub fn has_started(&self) -> bool {
        self.started
    }
}

/// Filling the load's duration from the Android response:
/// `if (response?.data) paidPromotionDurationMs ??= getPaidPromotionDurationMs(response.data)`.
/// A response without data, or one whose disclosure reads as `None`,
/// leaves the duration unset for a later source; a duration already
/// set, even to zero, is kept.
pub fn fill_duration(
    current: Option<f64>,
    response_has_data: bool,
    response_duration_ms: Option<f64>,
) -> Option<f64> {
    if current.is_some() || !response_has_data {
        current
    } else {
        response_duration_ms
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_request_asks_android_for_the_raw_response() {
        let request = paid_promotion_request("abc123", 19_999);
        assert_eq!(request.path, "/player");
        assert_eq!(request.video_id, "abc123");
        assert_eq!(request.client, "ANDROID");
        assert!(request.racy_check_ok);
        assert!(request.content_check_ok);
        assert_eq!(request.signature_timestamp, 19_999);
        assert!(!request.parse);
    }

    #[test]
    fn live_videos_request_at_once() {
        assert_eq!(
            start_timing(Some(true), Some(false)),
            StartTiming::Immediately
        );
        assert_eq!(
            start_timing(Some(false), Some(true)),
            StartTiming::Immediately
        );
        assert_eq!(start_timing(Some(true), None), StartTiming::Immediately);
    }

    #[test]
    fn other_videos_wait_for_playback() {
        assert_eq!(
            start_timing(Some(false), Some(false)),
            StartTiming::AfterPlaybackStarts
        );
        // No known details yet: both fields read as undefined.
        assert_eq!(start_timing(None, None), StartTiming::AfterPlaybackStarts);
    }

    #[test]
    fn a_failed_playback_signal_still_requests() {
        assert!(requests_after_playback_signal(true));
        assert!(requests_after_playback_signal(false));
    }

    #[test]
    fn the_request_starts_once_and_is_never_retried() {
        let mut gate = PaidPromotionGate::new();
        assert!(!gate.has_started());
        assert!(gate.request());
        assert!(gate.has_started());
        // Later callers, including after a failure caught into null,
        // share the first promise instead of starting another.
        assert!(!gate.request());
        assert!(!gate.request());
    }

    #[test]
    fn the_duration_fills_only_when_unset_and_present() {
        assert_eq!(fill_duration(None, true, Some(5_000.0)), Some(5_000.0));
        // No data in the response: nothing to read.
        assert_eq!(fill_duration(None, false, Some(5_000.0)), None);
        // Data without a disclosure reads as null, so a later source
        // can still fill it.
        assert_eq!(fill_duration(None, true, None), None);
    }

    #[test]
    fn a_set_duration_is_kept() {
        assert_eq!(
            fill_duration(Some(10_000.0), true, Some(5_000.0)),
            Some(10_000.0)
        );
        // Zero is set, not unset: `??=` only fills null and undefined.
        assert_eq!(fill_duration(Some(0.0), true, Some(5_000.0)), Some(0.0));
    }
}

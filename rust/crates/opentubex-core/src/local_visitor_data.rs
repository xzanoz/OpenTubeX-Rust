//! The spare visitor-data pool of `src/renderer/helpers/api/local.js`:
//! `fetchVisitorData`, `takeVisitorData`, `warmLocalVisitorData`,
//! and the warming trigger inside `localApiFetch`.
//!
//! Caller boundary: the HTTP request, its abort signal, and the
//! settings reads stay with the caller. In-flight requests are
//! opaque IDs the caller assigns, as the source holds promises;
//! the pool only decides when a spare exists, when a refill
//! starts, and when a failure clears the spare or starts the
//! retry delay. Each visitor data is used for one video only, so
//! the requests of different videos stay unlinked, and the next
//! one is fetched ahead so only the first video waits for it.

/// How long a failed warm-up blocks the next one:
/// `VISITOR_WARM_RETRY_DELAY_MS`.
pub const VISITOR_WARM_RETRY_DELAY_MS: i64 = 15_000;

/// The default deadline of a visitor-data request, shared with
/// the visionOS streams request it feeds.
pub const VISITOR_DATA_TIMEOUT_MS: u64 = 5_000;

/// The request `fetchVisitorData` sends. `recover` is whether a
/// failure may wait in the network-recovery queue; an optional
/// warm-up must not hold other requests up, so it passes false,
/// which the source turns into `skipNetworkRecovery`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VisitorDataRequest {
    pub url: &'static str,
    pub method: &'static str,
    pub skip_network_recovery: bool,
    pub content_type: &'static str,
    /// The WEB client version of `Constants.CLIENTS.WEB.VERSION`,
    /// supplied by the caller.
    pub client_version: String,
}

pub fn visitor_data_request(recover: bool, web_client_version: &str) -> VisitorDataRequest {
    VisitorDataRequest {
        url: "https://www.youtube.com/youtubei/v1/visitor_id?prettyPrint=false",
        method: "POST",
        skip_network_recovery: !recover,
        content_type: "application/json",
        client_version: web_client_version.to_string(),
    }
}

/// Why a visitor-data request produced nothing usable, with the
/// source's error messages.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VisitorDataError {
    HttpStatus(u16),
    MissingVisitorData,
}

impl VisitorDataError {
    pub fn message(&self) -> String {
        match self {
            VisitorDataError::HttpStatus(status) => {
                format!("visitor_id responded with HTTP {status}")
            }
            VisitorDataError::MissingVisitorData => {
                "visitor_id responded without visitor data".to_string()
            }
        }
    }
}

/// `fetchVisitorData`'s reading of the answer: a non-OK status
/// fails before the body is read, and `responseContext.visitorData`
/// must be a string, though an empty one passes, as the source
/// checks only the type.
pub fn visitor_data_from_response(
    ok: bool,
    status: u16,
    visitor_data: Option<&str>,
) -> Result<String, VisitorDataError> {
    if !ok {
        return Err(VisitorDataError::HttpStatus(status));
    }
    match visitor_data {
        Some(data) => Ok(data.to_string()),
        None => Err(VisitorDataError::MissingVisitorData),
    }
}

/// Whether a finished `localApiFetch` response warms a spare: any
/// successful YouTube API call that is neither the visitor-id
/// request itself nor a `/player` request, which already carry
/// their own visitor data. `raw_url` is the string form of the
/// request input, missing when the input had neither `href` nor
/// `url`.
pub fn should_warm_after_response(ok: bool, raw_url: Option<&str>) -> bool {
    ok && raw_url.is_some_and(|url| {
        url.starts_with("https://www.youtube.com/youtubei/v1/")
            && !url.contains("/visitor_id")
            && !url.contains("/player")
    })
}

/// The settings and platform facts `warmLocalVisitorData` reads,
/// gathered by the caller.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WarmGates {
    pub supports_local_api: bool,
    /// `store.getters.getBackendPreference === 'local'`
    pub backend_is_local: bool,
    /// yt-dlp is supported and chosen as the playback engine, so
    /// the visionOS streams the spare feeds are not used.
    pub yt_dlp_engine: bool,
    /// `wantsVisionOsStreams()` with no video, as the warm-up
    /// calls it.
    pub wants_visionos_streams: bool,
}

/// The pool state: the spare request, if one is in flight or
/// ready, and when a warm-up last failed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct VisitorPool {
    spare: Option<u64>,
    last_warm_failure_at: i64,
}

impl VisitorPool {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn has_spare(&self) -> bool {
        self.spare.is_some()
    }

    /// `takeVisitorData`: hand out the spare, or `None` when the
    /// caller must fetch one for this video itself. Either way
    /// the spare slot is empty afterwards; the refill starts only
    /// when the taken request succeeds, through
    /// [`VisitorPool::taken_succeeded`].
    pub fn take(&mut self) -> Option<u64> {
        self.spare.take()
    }

    /// The taken request succeeded: start fetching the next spare
    /// under `refill_id`, unless a warm-up already filled the
    /// slot meanwhile. Returns whether the caller should start
    /// that fetch. A taken request that fails starts no refill,
    /// so the caller simply does not call this.
    pub fn taken_succeeded(&mut self, refill_id: u64) -> bool {
        if self.spare.is_some() {
            return false;
        }
        self.spare = Some(refill_id);
        true
    }

    /// A refill started by [`VisitorPool::taken_succeeded`]
    /// failed: clear the slot only if it still holds that
    /// request. Unlike a warm-up failure this sets no retry
    /// delay, so the next warm-up may try at once.
    pub fn refill_failed(&mut self, refill_id: u64) {
        if self.spare == Some(refill_id) {
            self.spare = None;
        }
    }

    /// `warmLocalVisitorData`'s gate: no spare already, the retry
    /// delay since the last warm-up failure has passed, and the
    /// local visionOS playback the spare feeds is actually in
    /// use. The failure time starts at 0, so the first warm-up
    /// is never delayed.
    pub fn may_warm(&self, now_ms: i64, gates: WarmGates) -> bool {
        self.spare.is_none()
            && now_ms - self.last_warm_failure_at >= VISITOR_WARM_RETRY_DELAY_MS
            && gates.supports_local_api
            && gates.backend_is_local
            && !gates.yt_dlp_engine
            && gates.wants_visionos_streams
    }

    /// Start a warm-up under `request_id` if [`VisitorPool::may_warm`]
    /// allows it. The fetch runs outside the network-recovery
    /// queue, as the source wraps it in `withoutNetworkRecovery`
    /// with `recover: false`.
    pub fn start_warm(&mut self, now_ms: i64, gates: WarmGates, request_id: u64) -> bool {
        if !self.may_warm(now_ms, gates) {
            return false;
        }
        self.spare = Some(request_id);
        true
    }

    /// A warm-up failed: the retry delay runs from now even if
    /// the slot was taken meanwhile, and the slot clears only if
    /// it still holds this request.
    pub fn warm_failed(&mut self, request_id: u64, now_ms: i64) {
        self.last_warm_failure_at = now_ms;
        if self.spare == Some(request_id) {
            self.spare = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gates() -> WarmGates {
        WarmGates {
            supports_local_api: true,
            backend_is_local: true,
            yt_dlp_engine: false,
            wants_visionos_streams: true,
        }
    }

    #[test]
    fn the_request_skips_recovery_only_when_asked() {
        let request = visitor_data_request(true, "2.20261222.00.00");
        assert_eq!(request.method, "POST");
        assert!(!request.skip_network_recovery);
        assert_eq!(request.client_version, "2.20261222.00.00");
        assert!(visitor_data_request(false, "v").skip_network_recovery);
    }

    #[test]
    fn only_a_string_visitor_data_is_accepted() {
        assert_eq!(
            visitor_data_from_response(true, 200, Some("abc")),
            Ok("abc".to_string())
        );
        // An empty string is a string, as the source checks.
        assert_eq!(
            visitor_data_from_response(true, 200, Some("")),
            Ok(String::new())
        );
        assert_eq!(
            visitor_data_from_response(true, 200, None),
            Err(VisitorDataError::MissingVisitorData)
        );
        assert_eq!(
            visitor_data_from_response(false, 403, Some("abc")),
            Err(VisitorDataError::HttpStatus(403))
        );
        assert_eq!(
            VisitorDataError::HttpStatus(403).message(),
            "visitor_id responded with HTTP 403"
        );
    }

    #[test]
    fn successful_api_calls_warm_but_player_and_visitor_calls_do_not() {
        let browse = Some("https://www.youtube.com/youtubei/v1/browse?prettyPrint=false");
        assert!(should_warm_after_response(true, browse));
        assert!(!should_warm_after_response(false, browse));
        assert!(!should_warm_after_response(
            true,
            Some("https://www.youtube.com/youtubei/v1/player?prettyPrint=false")
        ));
        assert!(!should_warm_after_response(
            true,
            Some("https://www.youtube.com/youtubei/v1/visitor_id?prettyPrint=false")
        ));
        assert!(!should_warm_after_response(
            true,
            Some("https://music.youtube.com/youtubei/v1/browse")
        ));
        assert!(!should_warm_after_response(true, None));
    }

    #[test]
    fn taking_the_spare_refills_only_after_success() {
        let mut pool = VisitorPool::new();
        assert_eq!(pool.take(), None);
        assert!(pool.taken_succeeded(1));
        assert!(pool.has_spare());
        assert_eq!(pool.take(), Some(1));
        assert!(!pool.has_spare());
        // The refill for the next video starts on success.
        assert!(pool.taken_succeeded(2));
        assert_eq!(pool.take(), Some(2));
    }

    #[test]
    fn a_warm_up_that_filled_the_slot_blocks_the_refill() {
        let mut pool = VisitorPool::new();
        assert_eq!(pool.take(), None);
        assert!(pool.start_warm(100_000, gates(), 7));
        assert!(!pool.taken_succeeded(8));
        assert_eq!(pool.take(), Some(7));
    }

    #[test]
    fn a_failed_refill_clears_only_its_own_slot_and_sets_no_delay() {
        let mut pool = VisitorPool::new();
        assert!(pool.taken_succeeded(1));
        pool.refill_failed(2);
        assert!(pool.has_spare());
        pool.refill_failed(1);
        assert!(!pool.has_spare());
        // No retry delay: a warm-up may start immediately.
        assert!(pool.start_warm(100_000, gates(), 3));
    }

    #[test]
    fn warm_up_gates_and_retry_delay() {
        let mut pool = VisitorPool::new();
        assert!(pool.start_warm(100_000, gates(), 1));
        // A spare already exists.
        assert!(!pool.start_warm(100_000, gates(), 2));
        pool.warm_failed(1, 100_000);
        assert!(!pool.may_warm(100_000 + VISITOR_WARM_RETRY_DELAY_MS - 1, gates()));
        assert!(pool.may_warm(100_000 + VISITOR_WARM_RETRY_DELAY_MS, gates()));

        let now = 200_000;
        for closed in [
            WarmGates {
                supports_local_api: false,
                ..gates()
            },
            WarmGates {
                backend_is_local: false,
                ..gates()
            },
            WarmGates {
                yt_dlp_engine: true,
                ..gates()
            },
            WarmGates {
                wants_visionos_streams: false,
                ..gates()
            },
        ] {
            assert!(!pool.may_warm(now, closed));
        }
    }

    #[test]
    fn a_superseded_warm_failure_still_starts_the_delay() {
        let mut pool = VisitorPool::new();
        assert!(pool.start_warm(100_000, gates(), 1));
        assert_eq!(pool.take(), Some(1));
        assert!(pool.taken_succeeded(2));
        // The warm-up's failure lands after its slot was reused.
        pool.warm_failed(1, 110_000);
        assert_eq!(pool.take(), Some(2));
        assert!(!pool.may_warm(110_000, gates()));
    }
}

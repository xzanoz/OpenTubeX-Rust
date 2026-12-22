//! The visionOS streams cache of `src/renderer/helpers/api/local.js`
//! (`rememberVisionOsStreams`, `getVisionOsStreams`,
//! `getLocalPreviewFormats`, `getVisionOsStreamsData`, and the cache
//! side of `refreshVisionOsVideoInfo`).
//!
//! Caller boundary: the `/player` request and its promise stay with the
//! caller, which identifies each request by an opaque id and reports
//! when it settles and with what. `now_ms` is `Date.now()`, and whether
//! visionOS streams are enabled for a video is the caller's
//! `isVisionOsStreamsEnabled` (ported in `visionos_streams`). Clearing
//! the cache models `forgetLocalApiIpAddressState` replacing the map:
//! the generation changes, so a preview or refresh started before it
//! can tell it must not refill the new cache. No JavaScript unit test
//! covers this cache directly, so the tests follow the source branches.

/// A prefetched or played visionOS response can start the same video
/// again for this long. Its streams stay valid for hours, and it keeps
/// the visitor data of that video, so reusing it links no other video
/// to it.
pub const VISIONOS_STREAMS_REUSE_MS: i64 = 10 * 60 * 1000;
/// How many videos' responses the cache keeps, oldest out first.
pub const VISIONOS_STREAMS_CACHE_SIZE: usize = 8;

/// One remembered request: the video, when it started, and the
/// caller's identity for the request promise.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VisionOsStreamsEntry {
    pub video_id: String,
    pub request_id: u64,
    pub started_at_ms: i64,
}

/// The cache, in the insertion order the JavaScript `Map` iterates:
/// remembering a video again moves it to the newest end.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct VisionOsStreamsCache {
    entries: Vec<VisionOsStreamsEntry>,
    generation: u64,
}

/// What `getVisionOsStreams` does for a video.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VisionOsStreamsLookup {
    /// A recent response is reused: the request to return.
    Reuse(u64),
    /// A hover preview: request with the preview signal, and share it
    /// with Watch only if it completes uncancelled (see
    /// [`VisionOsStreamsCache::remember_preview`]). `cached` is the
    /// entry that was there when the preview started, if any, and
    /// `generation` the cache it started against.
    Preview {
        cached: Option<u64>,
        generation: u64,
    },
    /// Request afresh and remember it at once.
    Request,
}

impl VisionOsStreamsCache {
    pub fn new() -> Self {
        Self::default()
    }

    /// Which cache this is: it changes when the cache is replaced, as
    /// after an IP address change, so late work from before can tell.
    pub fn generation(&self) -> u64 {
        self.generation
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// The remembered entry for a video, if any.
    pub fn get(&self, video_id: &str) -> Option<&VisionOsStreamsEntry> {
        self.entries.iter().find(|entry| entry.video_id == video_id)
    }

    /// Forgets everything, as a new map: pending previews and
    /// refreshes from before must not refill the cache for the new IP.
    pub fn clear(&mut self) {
        self.entries.clear();
        self.generation = self.generation.wrapping_add(1);
    }

    /// Remembers a request for a video, evicting the oldest entries
    /// past [`VISIONOS_STREAMS_CACHE_SIZE`]. When the request settles
    /// without streams, the caller reports it through
    /// [`Self::settle`], which forgets it again so the next load of
    /// the video asks again.
    pub fn remember(&mut self, video_id: &str, request_id: u64, now_ms: i64) {
        self.entries.retain(|entry| entry.video_id != video_id);
        self.entries.push(VisionOsStreamsEntry {
            video_id: video_id.to_owned(),
            request_id,
            started_at_ms: now_ms,
        });
        while self.entries.len() > VISIONOS_STREAMS_CACHE_SIZE {
            self.entries.remove(0);
        }
    }

    /// A remembered request settled: without streams (`has_streams`
    /// false) it is forgotten, but only if it is still the entry
    /// remembered for the video; a newer request for the same video
    /// stays. Returns whether an entry was forgotten.
    pub fn settle(&mut self, video_id: &str, request_id: u64, has_streams: bool) -> bool {
        if has_streams {
            return false;
        }
        let before = self.entries.len();
        self.entries
            .retain(|entry| entry.video_id != video_id || entry.request_id != request_id);
        self.entries.len() != before
    }

    /// Forgets one video's entry, whatever request it holds, as the
    /// refresh does after a failed or expired response so the page
    /// reload that follows does not start again with it.
    pub fn forget(&mut self, video_id: &str) {
        self.entries.retain(|entry| entry.video_id != video_id);
    }

    /// `getVisionOsStreams`: reuse a response younger than
    /// [`VISIONOS_STREAMS_REUSE_MS`] while visionOS streams stay
    /// enabled for the video, preview with the hover signal when one
    /// is given, and otherwise request and remember. An entry exactly
    /// at the reuse limit is no longer reused, and neither is one
    /// from the future of a clock that went backwards only when it is
    /// older than the limit in the other direction, exactly as the
    /// source's subtraction reads.
    pub fn lookup(
        &self,
        video_id: &str,
        now_ms: i64,
        enabled: bool,
        has_preview_signal: bool,
    ) -> VisionOsStreamsLookup {
        let cached = self.get(video_id);
        if let Some(entry) = cached {
            if now_ms - entry.started_at_ms < VISIONOS_STREAMS_REUSE_MS && enabled {
                return VisionOsStreamsLookup::Reuse(entry.request_id);
            }
        }
        if has_preview_signal {
            // A click can cancel the hover. Share only completed
            // previews with Watch.
            return VisionOsStreamsLookup::Preview {
                cached: cached.map(|entry| entry.request_id),
                generation: self.generation,
            };
        }
        VisionOsStreamsLookup::Request
    }

    /// A preview finished: it is remembered only when it brought
    /// streams, was not cancelled, the cache was not replaced
    /// meanwhile, and nothing else was remembered for the video
    /// meanwhile. Returns whether it was remembered.
    pub fn remember_preview(
        &mut self,
        video_id: &str,
        request_id: u64,
        now_ms: i64,
        lookup: VisionOsStreamsLookup,
        has_streams: bool,
        aborted: bool,
    ) -> bool {
        let VisionOsStreamsLookup::Preview { cached, generation } = lookup else {
            return false;
        };
        if !has_streams
            || aborted
            || generation != self.generation
            || self.get(video_id).map(|entry| entry.request_id) != cached
        {
            return false;
        }
        self.remember(video_id, request_id, now_ms);
        true
    }

    /// Whether a refresh that started against `generation` may still
    /// use its result: not when the cache was replaced meanwhile.
    pub fn refresh_still_current(&self, generation: u64) -> bool {
        generation == self.generation
    }
}

/// Whether `getLocalPreviewFormats` asks for the preview at all:
/// hovering needs neither watch metadata nor the media prefetch, and
/// without the local API or with visionOS streams disabled for the
/// video it answers no formats.
pub fn preview_formats_requested(supports_local_api: bool, enabled: bool) -> bool {
    supports_local_api && enabled
}

/// `getVisionOsStreamsData`: the `expiresInSeconds` the response
/// carries once its age is taken off, as youtubei.js counts the
/// streams' expiry from when it parses the response. `None` keeps
/// the response as it is: when the value is not a finite number
/// (the caller passes `Number(data.streamingData?.expiresInSeconds)`,
/// so a missing field is NaN) or the response is at most a second
/// old, future timestamps included. The result never goes below
/// zero and is written as JavaScript writes the number.
pub fn adjusted_expires_in_seconds(
    expires_in_seconds: f64,
    received_at_ms: i64,
    now_ms: i64,
) -> Option<String> {
    let age_seconds = ((now_ms - received_at_ms) as f64 / 1000.0).floor();
    if !expires_in_seconds.is_finite() || age_seconds <= 0.0 {
        return None;
    }
    Some(js_number_string(
        (expires_in_seconds - age_seconds).max(0.0),
    ))
}

/// `String(number)` for the magnitudes an expiry can hold: whole
/// numbers without a fraction, other values in shortest form.
fn js_number_string(value: f64) -> String {
    if value == value.trunc() && value.abs() < 1e15 {
        format!("{}", value as i64)
    } else {
        format!("{value}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cache_with(video_id: &str, request_id: u64, started_at_ms: i64) -> VisionOsStreamsCache {
        let mut cache = VisionOsStreamsCache::new();
        cache.remember(video_id, request_id, started_at_ms);
        cache
    }

    #[test]
    fn reuses_a_recent_response_until_the_limit() {
        let cache = cache_with("video1", 7, 1_000);
        assert_eq!(
            cache.lookup("video1", 1_000, true, false),
            VisionOsStreamsLookup::Reuse(7)
        );
        assert_eq!(
            cache.lookup("video1", 1_000 + VISIONOS_STREAMS_REUSE_MS - 1, true, false),
            VisionOsStreamsLookup::Reuse(7)
        );
        // Exactly at the limit the response is requested again.
        assert_eq!(
            cache.lookup("video1", 1_000 + VISIONOS_STREAMS_REUSE_MS, true, false),
            VisionOsStreamsLookup::Request
        );
        // Disabled for this video, even a fresh response is not reused.
        assert_eq!(
            cache.lookup("video1", 1_000, false, false),
            VisionOsStreamsLookup::Request
        );
        assert_eq!(
            cache.lookup("other", 1_000, true, false),
            VisionOsStreamsLookup::Request
        );
    }

    #[test]
    fn a_preview_is_shared_only_when_it_completes_uncancelled() {
        let mut cache = cache_with("video1", 7, 0);
        // Too old to reuse, so the hover previews against the old entry.
        let lookup = cache.lookup("video1", VISIONOS_STREAMS_REUSE_MS, true, true);
        assert_eq!(
            lookup,
            VisionOsStreamsLookup::Preview {
                cached: Some(7),
                generation: 0
            }
        );
        assert!(cache.remember_preview("video1", 8, 600_000, lookup, true, false));
        assert_eq!(cache.get("video1").map(|entry| entry.request_id), Some(8));

        // Cancelled, empty, or overtaken previews are not remembered.
        for (has_streams, aborted) in [(false, false), (true, true)] {
            let mut cache = VisionOsStreamsCache::new();
            let lookup = cache.lookup("video1", 0, true, true);
            assert!(!cache.remember_preview("video1", 1, 0, lookup, has_streams, aborted));
            assert!(cache.is_empty());
        }
        let mut cache = VisionOsStreamsCache::new();
        let lookup = cache.lookup("video1", 0, true, true);
        cache.remember("video1", 2, 0);
        assert!(!cache.remember_preview("video1", 1, 0, lookup, true, false));
        assert_eq!(cache.get("video1").map(|entry| entry.request_id), Some(2));
    }

    #[test]
    fn clearing_the_cache_strands_previews_and_refreshes() {
        let mut cache = VisionOsStreamsCache::new();
        let lookup = cache.lookup("video1", 0, true, true);
        let generation = cache.generation();
        cache.clear();
        assert!(!cache.remember_preview("video1", 1, 0, lookup, true, false));
        assert!(cache.is_empty());
        assert!(!cache.refresh_still_current(generation));
        assert!(cache.refresh_still_current(cache.generation()));
    }

    #[test]
    fn remembering_evicts_the_oldest_and_moves_repeats_to_the_newest() {
        let mut cache = VisionOsStreamsCache::new();
        for index in 0..VISIONOS_STREAMS_CACHE_SIZE {
            cache.remember(&format!("video{index}"), index as u64, index as i64);
        }
        assert_eq!(cache.len(), VISIONOS_STREAMS_CACHE_SIZE);
        // Re-remembering the oldest makes it the newest, so the next
        // new video evicts the one after it instead.
        cache.remember("video0", 100, 100);
        cache.remember("video8", 8, 8);
        assert_eq!(cache.len(), VISIONOS_STREAMS_CACHE_SIZE);
        assert_eq!(cache.get("video0").map(|entry| entry.request_id), Some(100));
        assert!(cache.get("video1").is_none());
        assert!(cache.get("video8").is_some());
    }

    #[test]
    fn a_request_without_streams_is_forgotten_unless_replaced() {
        let mut cache = cache_with("video1", 7, 0);
        assert!(!cache.settle("video1", 7, true));
        assert!(cache.get("video1").is_some());
        // A newer request for the same video is not the settled one.
        cache.remember("video1", 8, 1);
        assert!(!cache.settle("video1", 7, false));
        assert_eq!(cache.get("video1").map(|entry| entry.request_id), Some(8));
        assert!(cache.settle("video1", 8, false));
        assert!(cache.is_empty());
        assert!(!cache.settle("video1", 8, false));
    }

    #[test]
    fn preview_formats_need_the_local_api_and_enabled_streams() {
        assert!(preview_formats_requested(true, true));
        assert!(!preview_formats_requested(false, true));
        assert!(!preview_formats_requested(true, false));
        assert!(!preview_formats_requested(false, false));
    }

    #[test]
    fn expiry_loses_the_age_of_the_response() {
        // Ten seconds old: 3600 becomes 3590, written as a string.
        assert_eq!(
            adjusted_expires_in_seconds(3600.0, 0, 10_000).as_deref(),
            Some("3590")
        );
        // Partial seconds floor away.
        assert_eq!(
            adjusted_expires_in_seconds(3600.0, 0, 10_999).as_deref(),
            Some("3590")
        );
        // At most a second old, or from the future, it stays as it is.
        assert_eq!(adjusted_expires_in_seconds(3600.0, 0, 999), None);
        assert_eq!(adjusted_expires_in_seconds(3600.0, 5_000, 0), None);
        // Already expired stays at zero, never negative.
        assert_eq!(
            adjusted_expires_in_seconds(5.0, 0, 60_000).as_deref(),
            Some("0")
        );
        // A missing or unparsable expiry is NaN and stays untouched.
        assert_eq!(adjusted_expires_in_seconds(f64::NAN, 0, 60_000), None);
        assert_eq!(adjusted_expires_in_seconds(f64::INFINITY, 0, 60_000), None);
        // Fractional expiries keep their fraction.
        assert_eq!(
            adjusted_expires_in_seconds(90.5, 0, 10_000).as_deref(),
            Some("80.5")
        );
    }
}

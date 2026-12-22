//! Cached media transport decisions, ported from
//! `createCachedMediaTransport` and `rememberShakaSegmentResponse` in
//! `src/renderer/helpers/player/mediaPrefixCache.js`. The cache
//! bookkeeping is ported in `media_prefix_cache_state`, the stream
//! keys and byte ranges in `media_prefix_range`.
//!
//! Caller boundary: Shaka, the base networking plugin, waiting for
//! range bytes, slicing and merging buffers, and holding the cached
//! bytes stay with the caller (the player bridge), which feeds each
//! range's facts in and performs the request each plan names. Byte
//! offsets are `i64`, the JavaScript numbers the original computes
//! with. There is no direct JavaScript unit test for these decisions
//! (the media-prefix test drives the whole cache), so the tests
//! follow the branches of the source.

/// The largest Shaka response the transport stores on a cache miss.
pub const MAX_CACHEABLE_SHAKA_SEGMENT_BYTES: i64 = 1_536_000;
/// The furthest byte offset a stored Shaka response may start at.
pub const MAX_CACHEABLE_SHAKA_OFFSET: i64 = 2_000_000;
/// The smallest cached overlap worth stitching a tail fetch onto.
pub const MIN_OVERLAP_FOR_TAIL_STITCH: i64 = 64 * 1024;

/// One cached range, reduced to the fields the transport reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TransportRange<'a> {
    /// Inclusive first byte.
    pub start: i64,
    /// Inclusive last byte originally requested.
    pub requested_end: i64,
    /// Bytes received from `start` so far.
    pub received_bytes: i64,
    pub done: bool,
    pub failed: bool,
    /// The host the range is being fetched from.
    pub host: &'a str,
}

/// Whether a range may serve a request from `request_host`: a retry
/// on another server, such as the backup one after a timeout, must
/// not wait for the stalled request of the first, so a still
/// streaming range only serves its own host. A finished range serves
/// any host.
pub fn range_usable(range: &TransportRange<'_>, request_host: &str) -> bool {
    !range.failed && (range.done || range.host == request_host)
}

/// Whether a range covers `[start, end]`, by what it requested or,
/// once done, by what it actually received.
fn range_covers(range: &TransportRange<'_>, start: i64, end: i64) -> bool {
    range.start <= start
        && (range.requested_end >= end || (range.done && range.start + range.received_bytes > end))
}

/// The first usable range covering the whole request, complete or
/// still streaming.
pub fn covering_range_index(
    ranges: &[TransportRange<'_>],
    start: i64,
    end: i64,
    request_host: &str,
) -> Option<usize> {
    ranges
        .iter()
        .position(|range| range_usable(range, request_host) && range_covers(range, start, end))
}

/// The first usable range overlapping the request's head by at least
/// [`MIN_OVERLAP_FOR_TAIL_STITCH`] bytes without covering it, so only
/// the missing tail needs fetching.
pub fn overlapping_range_index(
    ranges: &[TransportRange<'_>],
    start: i64,
    end: i64,
    request_host: &str,
) -> Option<usize> {
    ranges.iter().position(|range| {
        range_usable(range, request_host)
            && range.start <= start
            && range.requested_end >= start
            && range.requested_end < end
            && range.requested_end - start + 1 >= MIN_OVERLAP_FOR_TAIL_STITCH
    })
}

/// What the transport does with one segment request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransportPlan {
    /// Not a cacheable googlevideo range request: the base plugin
    /// takes it untouched.
    Delegate,
    /// A cached range covers the request; wait for `need_bytes` of
    /// it (from its own start) and slice the answer out.
    FullHit { range_index: usize, need_bytes: i64 },
    /// A cached range covers the head; fetch only
    /// `tail_start..=end` in parallel and stitch.
    TailStitch { range_index: usize, tail_start: i64 },
    /// Nothing usable is cached: delegate, and store a small initial
    /// response for the next request.
    MissCache,
}

/// Plan one segment request. `byte_range` is `parseByteRange`'s
/// answer, its end `None` for an open-ended range; `entry_fresh` is
/// whether a cache entry exists and is within its TTL, in which case
/// the caller also refreshes its last-used time.
pub fn transport_plan(
    has_stream_key: bool,
    byte_range: Option<(i64, Option<i64>)>,
    entry_fresh: bool,
    ranges: &[TransportRange<'_>],
    request_host: &str,
) -> TransportPlan {
    let (start, end) = match (has_stream_key, byte_range) {
        (true, Some((start, Some(end)))) => (start, end),
        _ => return TransportPlan::Delegate,
    };
    if entry_fresh {
        if let Some(index) = covering_range_index(ranges, start, end, request_host) {
            return TransportPlan::FullHit {
                range_index: index,
                need_bytes: end - ranges[index].start + 1,
            };
        }
        if let Some(index) = overlapping_range_index(ranges, start, end, request_host) {
            return TransportPlan::TailStitch {
                range_index: index,
                tail_start: ranges[index].requested_end + 1,
            };
        }
    }
    TransportPlan::MissCache
}

/// What a full hit resolves to once the wait ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FullHitOutcome {
    /// Slice the cached bytes and answer from cache.
    Serve,
    /// The prefetch failed or came up short: fall back to the
    /// player's own request.
    Fallback,
    /// The player aborted: a recoverable operation-aborted error.
    Aborted,
}

/// Decide a full hit after waiting for its bytes. A response shorter
/// than requested falls back, as a failed one does.
pub fn full_hit_outcome(
    aborted: bool,
    failed: bool,
    received_bytes: i64,
    need_bytes: i64,
) -> FullHitOutcome {
    if aborted {
        FullHitOutcome::Aborted
    } else if failed || received_bytes < need_bytes {
        FullHitOutcome::Fallback
    } else {
        FullHitOutcome::Serve
    }
}

/// The `range` query value for a tail fetch, whose range lives in
/// the URL so no `Range` header may ask for the whole segment.
pub fn tail_range_value(tail_start: i64, end: i64) -> String {
    format!("{tail_start}-{end}")
}

/// Whether a header name is the `Range` header a tail request drops,
/// matched case-insensitively.
pub fn is_range_header(name: &str) -> bool {
    name.eq_ignore_ascii_case("range")
}

/// What a tail stitch resolves to once the head and tail arrive.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StitchOutcome {
    /// Merge head and tail and answer from cache.
    Merged,
    /// Let the base plugin fetch the whole segment cleanly.
    Fallback,
    /// The player aborted: a recoverable operation-aborted error.
    Aborted,
}

/// The facts a stitch validation reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StitchFacts {
    pub aborted: bool,
    /// Whether a full-request fallback already ran; Shaka retries it
    /// itself, so its error propagates instead of fetching again.
    pub fallback_already_ran: bool,
    pub head_failed: bool,
    pub head_received_bytes: i64,
    pub head_need_bytes: i64,
    /// The tail response's byte length, `None` without data.
    pub tail_bytes: Option<i64>,
    /// The exact tail length the stitch asked for.
    pub tail_need_bytes: i64,
    /// Whether the tail body is an application-level redirect
    /// (`startsWithHttp`).
    pub tail_starts_with_http: bool,
    /// On Capacitor a redirect body is not second-guessed here.
    pub is_capacitor: bool,
}

/// Validate a stitch. A redirect body, a gap, or extra tail bytes
/// all fall back to a clean full fetch.
pub fn stitch_outcome(facts: &StitchFacts) -> StitchOutcome {
    if facts.aborted {
        return StitchOutcome::Aborted;
    }
    if facts.head_failed
        || facts.head_received_bytes < facts.head_need_bytes
        || facts.tail_bytes != Some(facts.tail_need_bytes)
        || (!facts.is_capacitor && facts.tail_starts_with_http)
    {
        return StitchOutcome::Fallback;
    }
    StitchOutcome::Merged
}

/// Whether a stitch failure fetches the full segment itself or
/// propagates: once the fallback ran, Shaka retries it.
pub fn stitch_failure_fetches(fallback_already_ran: bool) -> bool {
    !fallback_already_ran
}

/// Whether a completed Shaka response is stored in the cache: a
/// small initial segment, not an application-level redirect body,
/// and not already covered by a cached range. `range_start` is
/// `parseByteRange`'s start, `None` without a byte range.
pub fn should_remember_response(
    has_stream_key: bool,
    range_start: Option<i64>,
    data_bytes: Option<i64>,
    starts_with_http: bool,
    ranges: &[TransportRange<'_>],
) -> bool {
    let (Some(start), Some(bytes)) = (range_start, data_bytes) else {
        return false;
    };
    if !has_stream_key
        || start > MAX_CACHEABLE_SHAKA_OFFSET
        || bytes == 0
        || bytes > MAX_CACHEABLE_SHAKA_SEGMENT_BYTES
        || starts_with_http
    {
        return false;
    }
    let end = start + bytes - 1;
    !ranges
        .iter()
        .any(|range| !range.failed && range_covers(range, start, end))
}

/// Whether a cache-miss response may still fill the cache: a
/// response requested before the cache was cleared must not fill it
/// again.
pub fn should_cache_miss(
    response_present: bool,
    requested_generation: u64,
    current_generation: u64,
) -> bool {
    response_present && requested_generation == current_generation
}

#[cfg(test)]
mod tests {
    use super::*;

    fn range(
        start: i64,
        requested_end: i64,
        received: i64,
        done: bool,
        host: &str,
    ) -> TransportRange<'_> {
        TransportRange {
            start,
            requested_end,
            received_bytes: received,
            done,
            failed: false,
            host,
        }
    }

    #[test]
    fn streaming_ranges_only_serve_their_host() {
        let streaming = range(0, 999, 500, false, "rr1---sn.googlevideo.com");
        assert!(range_usable(&streaming, "rr1---sn.googlevideo.com"));
        assert!(!range_usable(&streaming, "rr2---sn.googlevideo.com"));
        let done = range(0, 999, 1000, true, "rr1---sn.googlevideo.com");
        assert!(range_usable(&done, "rr2---sn.googlevideo.com"));
        let failed = TransportRange {
            failed: true,
            ..done
        };
        assert!(!range_usable(&failed, "rr1---sn.googlevideo.com"));
    }

    #[test]
    fn plan_delegates_uncacheable_requests() {
        let ranges = [range(0, 999, 1000, true, "h")];
        assert_eq!(
            transport_plan(false, Some((0, Some(99))), true, &ranges, "h"),
            TransportPlan::Delegate
        );
        assert_eq!(
            transport_plan(true, None, true, &ranges, "h"),
            TransportPlan::Delegate
        );
        // An open-ended range delegates too.
        assert_eq!(
            transport_plan(true, Some((0, None)), true, &ranges, "h"),
            TransportPlan::Delegate
        );
    }

    #[test]
    fn plan_full_hit_counts_need_from_range_start() {
        let ranges = [range(100, 999, 900, true, "h")];
        assert_eq!(
            transport_plan(true, Some((200, Some(299))), true, &ranges, "h"),
            TransportPlan::FullHit {
                range_index: 0,
                need_bytes: 200
            }
        );
        // A done range covers by received bytes past its request.
        let short_request = [range(0, 99, 500, true, "h")];
        assert_eq!(
            transport_plan(true, Some((0, Some(499))), true, &short_request, "h"),
            TransportPlan::FullHit {
                range_index: 0,
                need_bytes: 500
            }
        );
        assert_eq!(
            transport_plan(true, Some((0, Some(500))), true, &short_request, "h"),
            TransportPlan::MissCache
        );
        // A stale entry is not consulted.
        assert_eq!(
            transport_plan(true, Some((200, Some(299))), false, &ranges, "h"),
            TransportPlan::MissCache
        );
    }

    #[test]
    fn plan_tail_stitch_needs_the_minimum_overlap() {
        let head = range(0, MIN_OVERLAP_FOR_TAIL_STITCH - 1, 0, false, "h");
        assert_eq!(
            transport_plan(
                true,
                Some((0, Some(MIN_OVERLAP_FOR_TAIL_STITCH))),
                true,
                &[head],
                "h"
            ),
            TransportPlan::TailStitch {
                range_index: 0,
                tail_start: MIN_OVERLAP_FOR_TAIL_STITCH
            }
        );
        // One byte less of overlap is a miss.
        let short_head = range(0, MIN_OVERLAP_FOR_TAIL_STITCH - 2, 0, false, "h");
        assert_eq!(
            transport_plan(
                true,
                Some((0, Some(MIN_OVERLAP_FOR_TAIL_STITCH))),
                true,
                &[short_head],
                "h"
            ),
            TransportPlan::MissCache
        );
        assert_eq!(tail_range_value(65_536, 99_999), "65536-99999");
        assert!(is_range_header("Range"));
        assert!(is_range_header("range"));
        assert!(!is_range_header("X-Range"));
    }

    #[test]
    fn full_hit_and_stitch_outcomes() {
        assert_eq!(
            full_hit_outcome(false, false, 200, 200),
            FullHitOutcome::Serve
        );
        assert_eq!(
            full_hit_outcome(false, false, 199, 200),
            FullHitOutcome::Fallback
        );
        assert_eq!(
            full_hit_outcome(false, true, 200, 200),
            FullHitOutcome::Fallback
        );
        assert_eq!(
            full_hit_outcome(true, true, 0, 200),
            FullHitOutcome::Aborted
        );

        let good = StitchFacts {
            aborted: false,
            fallback_already_ran: false,
            head_failed: false,
            head_received_bytes: 100,
            head_need_bytes: 100,
            tail_bytes: Some(50),
            tail_need_bytes: 50,
            tail_starts_with_http: false,
            is_capacitor: false,
        };
        assert_eq!(stitch_outcome(&good), StitchOutcome::Merged);
        assert_eq!(
            stitch_outcome(&StitchFacts {
                tail_bytes: Some(51),
                ..good
            }),
            StitchOutcome::Fallback
        );
        assert_eq!(
            stitch_outcome(&StitchFacts {
                tail_bytes: None,
                ..good
            }),
            StitchOutcome::Fallback
        );
        // A redirect body falls back except on Capacitor.
        assert_eq!(
            stitch_outcome(&StitchFacts {
                tail_starts_with_http: true,
                ..good
            }),
            StitchOutcome::Fallback
        );
        assert_eq!(
            stitch_outcome(&StitchFacts {
                tail_starts_with_http: true,
                is_capacitor: true,
                ..good
            }),
            StitchOutcome::Merged
        );
        assert_eq!(
            stitch_outcome(&StitchFacts {
                aborted: true,
                ..good
            }),
            StitchOutcome::Aborted
        );
        assert!(stitch_failure_fetches(false));
        assert!(!stitch_failure_fetches(true));
    }

    #[test]
    fn remember_only_small_initial_uncovered_segments() {
        let none: [TransportRange<'_>; 0] = [];
        assert!(should_remember_response(
            true,
            Some(0),
            Some(1000),
            false,
            &none
        ));
        assert!(should_remember_response(
            true,
            Some(MAX_CACHEABLE_SHAKA_OFFSET),
            Some(MAX_CACHEABLE_SHAKA_SEGMENT_BYTES),
            false,
            &none
        ));
        assert!(!should_remember_response(
            true,
            Some(MAX_CACHEABLE_SHAKA_OFFSET + 1),
            Some(1000),
            false,
            &none
        ));
        assert!(!should_remember_response(
            true,
            Some(0),
            Some(MAX_CACHEABLE_SHAKA_SEGMENT_BYTES + 1),
            false,
            &none
        ));
        assert!(!should_remember_response(
            true,
            Some(0),
            Some(0),
            false,
            &none
        ));
        assert!(!should_remember_response(true, Some(0), None, false, &none));
        assert!(!should_remember_response(
            true,
            None,
            Some(1000),
            false,
            &none
        ));
        assert!(!should_remember_response(
            false,
            Some(0),
            Some(1000),
            false,
            &none
        ));
        assert!(!should_remember_response(
            true,
            Some(0),
            Some(1000),
            true,
            &none
        ));
        // Already covered, by request or by received bytes.
        let covering = [range(0, 999, 1000, true, "h")];
        assert!(!should_remember_response(
            true,
            Some(0),
            Some(1000),
            false,
            &covering
        ));
        assert!(should_remember_response(
            true,
            Some(1000),
            Some(1000),
            false,
            &covering
        ));
        // A failed range covers nothing.
        let failed = [TransportRange {
            failed: true,
            ..covering[0]
        }];
        assert!(should_remember_response(
            true,
            Some(0),
            Some(1000),
            false,
            &failed
        ));
    }

    #[test]
    fn miss_caching_respects_the_cache_generation() {
        assert!(should_cache_miss(true, 3, 3));
        assert!(!should_cache_miss(true, 3, 4));
        assert!(!should_cache_miss(false, 3, 3));
    }
}

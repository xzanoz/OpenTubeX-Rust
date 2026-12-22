//! Prefetch planning decisions, ported from `prefetchVisionOsMedia`
//! in `src/renderer/helpers/player/mediaPrefixCache.js`. Format
//! selection is ported in `media_prefix_prefetch`, the group
//! bookkeeping in `media_prefix_cache_state`.
//!
//! Caller boundary: fetching, aborting controllers, picking formats,
//! waiting for the index bytes, and parsing `sidx` stay with the
//! caller (the player bridge), which feeds the active groups and each
//! format's facts in and performs the aborts and range fetches each
//! plan names. Times are seconds, byte offsets `i64`, as the
//! JavaScript numbers the original computes with. There is no direct
//! JavaScript unit test for these decisions, so the tests follow the
//! branches of the source.

/// The largest resumed segment worth prefetching.
pub const RESUME_SEGMENT_MAX_BYTES: i64 = 1_536_000;

/// Whether there is anything to prefetch: the adaptive formats must
/// be a non-empty array.
pub fn prefetch_formats_present(is_array: bool, formats_len: usize) -> bool {
    is_array && formats_len > 0
}

/// The resume position a prefetch starts from: `Number(startTime)`
/// past two seconds, else the beginning. A missing or non-numeric
/// start time arrives as `NaN`, which is not past two seconds.
pub fn normalized_start_time(start_time: f64) -> f64 {
    if start_time > 2.0 {
        start_time
    } else {
        0.0
    }
}

/// Which prefetch slot a call fills.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrefetchKind {
    /// The video the viewer is opening.
    Intent,
    /// The video expected next.
    Upcoming,
}

/// An active prefetch group, reduced to what planning reads.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ActiveGroup<'a> {
    pub video_id: &'a str,
    pub start_time: f64,
}

/// What starting a prefetch does to the active groups.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PrefetchStart {
    /// Navigation already started an exact resumed-timestamp prefetch
    /// for this video; a segment-0 fetch must not overwrite it.
    ReturnEarly,
    /// Proceed with the group the plan describes.
    Proceed {
        /// Abort the intent group of another video.
        abort_intent: bool,
        /// Abort the upcoming group of another video.
        abort_upcoming: bool,
        /// The upcoming group for this video becomes the intent group.
        adopt_upcoming: bool,
        /// The surviving group is reused, controllers and all, so
        /// opening another video can abort every request of this one.
        reuse_group: bool,
        /// The group's start time after this call.
        group_start_time: f64,
    },
}

/// Plan the start of a prefetch. The group is registered before the
/// formats are picked, so a later call for the same video sees the
/// resume position of one still picking them; the caller bumps the
/// kind's generation either way it proceeds.
pub fn prefetch_start(
    kind: PrefetchKind,
    video_id: &str,
    start_time: f64,
    exact_start: bool,
    intent: Option<ActiveGroup<'_>>,
    upcoming: Option<ActiveGroup<'_>>,
) -> PrefetchStart {
    let mut abort_intent = false;
    let mut abort_upcoming = false;
    let mut intent = intent;
    let mut upcoming = upcoming;
    match kind {
        PrefetchKind::Intent => {
            if let Some(active) = intent {
                if active.video_id != video_id {
                    abort_intent = true;
                    intent = None;
                } else if active.start_time > 0.0 && start_time == 0.0 && !exact_start {
                    return PrefetchStart::ReturnEarly;
                }
            }
        }
        PrefetchKind::Upcoming => {
            if let Some(active) = upcoming {
                if active.video_id != video_id {
                    abort_upcoming = true;
                    upcoming = None;
                }
            }
        }
    }
    let mut adopt_upcoming = false;
    if kind == PrefetchKind::Intent && upcoming.is_some_and(|active| active.video_id == video_id) {
        adopt_upcoming = true;
        intent = upcoming.take();
    }
    let active = match kind {
        PrefetchKind::Intent => intent,
        PrefetchKind::Upcoming => upcoming,
    };
    let reuse_group = active.is_some_and(|group| group.video_id == video_id);
    let group_start_time = if start_time > 0.0 || exact_start {
        start_time
    } else if reuse_group {
        active.map_or(start_time, |group| group.start_time)
    } else {
        start_time
    };
    PrefetchStart::Proceed {
        abort_intent,
        abort_upcoming,
        adopt_upcoming,
        reuse_group,
        group_start_time,
    }
}

/// Whether a prefetch that was picking formats may still fetch: a
/// newer prefetch of the same kind, or a cleared cache, supersedes
/// it.
pub fn prefetch_generation_current(captured: u64, current: u64) -> bool {
    captured == current
}

/// Whether only the index is prefetched: asked for, or implied by a
/// resume position.
pub fn prefetch_index_only(index_only_option: bool, start_time: f64) -> bool {
    index_only_option || start_time > 0.0
}

/// One cached range, reduced to what prefix reuse reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PrefixRange {
    pub start: i64,
    pub requested_end: i64,
    pub failed: bool,
}

/// The existing range already fetching this prefix, if any: a failed
/// range or one starting later does not count.
pub fn existing_prefix_range_index(ranges: &[PrefixRange], prefix_end: i64) -> Option<usize> {
    ranges
        .iter()
        .position(|range| !range.failed && range.start == 0 && range.requested_end >= prefix_end)
}

/// A resumed MP4 stream's index wait: once `need_bytes` of the prefix
/// arrive, the `sidx` between `index_start` and `index_end` names the
/// exact resumed segment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ResumeIndexWait {
    pub index_start: f64,
    pub index_end: f64,
    pub need_bytes: f64,
}

/// Plan the resume index wait for one format, or `None` when the
/// stream is not a resumed MP4 with a usable index range. The index
/// bounds arrive as `Number(format.indexRange?.start)` and its end,
/// `NaN` when missing.
pub fn resume_index_wait(
    start_time: f64,
    index_only_option: bool,
    mime_type: Option<&str>,
    index_start: f64,
    index_end: f64,
) -> Option<ResumeIndexWait> {
    if start_time <= 0.0 || index_only_option {
        return None;
    }
    if !mime_type.is_some_and(|mime| mime.contains("/mp4")) {
        return None;
    }
    if !index_start.is_finite() || !index_end.is_finite() || index_end <= index_start {
        return None;
    }
    Some(ResumeIndexWait {
        index_start,
        index_end,
        need_bytes: index_end + 1.0,
    })
}

/// Whether the resumed segment the index named is fetched: the group
/// must still be the active one (the prefix can belong to another
/// group that outlives this one), the segment must fit the cap, and
/// no cached range may already cover it.
pub fn resume_segment_fetch(
    segment: Option<(i64, i64)>,
    prefix_failed: bool,
    group_still_active: bool,
    ranges: &[PrefixRange],
) -> Option<(i64, i64)> {
    let (start, end) = segment?;
    if prefix_failed || !group_still_active {
        return None;
    }
    if end - start + 1 > RESUME_SEGMENT_MAX_BYTES {
        return None;
    }
    let covered = ranges
        .iter()
        .any(|range| !range.failed && range.start <= start && range.requested_end >= end);
    if covered {
        None
    } else {
        Some((start, end))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn group(video_id: &str, start_time: f64) -> Option<ActiveGroup<'_>> {
        Some(ActiveGroup {
            video_id,
            start_time,
        })
    }

    #[test]
    fn start_time_needs_more_than_two_seconds() {
        assert_eq!(normalized_start_time(30.0), 30.0);
        assert_eq!(normalized_start_time(2.0), 0.0);
        assert_eq!(normalized_start_time(2.5), 2.5);
        assert_eq!(normalized_start_time(0.0), 0.0);
        assert_eq!(normalized_start_time(f64::NAN), 0.0);
        assert!(prefetch_formats_present(true, 1));
        assert!(!prefetch_formats_present(true, 0));
        assert!(!prefetch_formats_present(false, 3));
    }

    #[test]
    fn intent_for_another_video_aborts_and_adopts() {
        assert_eq!(
            prefetch_start(
                PrefetchKind::Intent,
                "b",
                0.0,
                false,
                group("a", 0.0),
                group("b", 12.0),
            ),
            PrefetchStart::Proceed {
                abort_intent: true,
                abort_upcoming: false,
                adopt_upcoming: true,
                reuse_group: true,
                // The adopted group's resume position stands.
                group_start_time: 12.0,
            }
        );
        assert_eq!(
            prefetch_start(PrefetchKind::Intent, "b", 0.0, false, group("a", 0.0), None),
            PrefetchStart::Proceed {
                abort_intent: true,
                abort_upcoming: false,
                adopt_upcoming: false,
                reuse_group: false,
                group_start_time: 0.0,
            }
        );
    }

    #[test]
    fn segment_zero_does_not_overwrite_a_resume() {
        assert_eq!(
            prefetch_start(
                PrefetchKind::Intent,
                "a",
                0.0,
                false,
                group("a", 30.0),
                None
            ),
            PrefetchStart::ReturnEarly
        );
        // An exact start at zero is deliberate and proceeds.
        assert_eq!(
            prefetch_start(PrefetchKind::Intent, "a", 0.0, true, group("a", 30.0), None),
            PrefetchStart::Proceed {
                abort_intent: false,
                abort_upcoming: false,
                adopt_upcoming: false,
                reuse_group: true,
                group_start_time: 0.0,
            }
        );
        // A new resume position replaces the group's.
        assert_eq!(
            prefetch_start(
                PrefetchKind::Intent,
                "a",
                45.0,
                false,
                group("a", 30.0),
                None
            ),
            PrefetchStart::Proceed {
                abort_intent: false,
                abort_upcoming: false,
                adopt_upcoming: false,
                reuse_group: true,
                group_start_time: 45.0,
            }
        );
    }

    #[test]
    fn upcoming_aborts_only_another_video() {
        assert_eq!(
            prefetch_start(
                PrefetchKind::Upcoming,
                "b",
                0.0,
                false,
                group("a", 0.0),
                group("c", 0.0),
            ),
            PrefetchStart::Proceed {
                abort_intent: false,
                abort_upcoming: true,
                adopt_upcoming: false,
                reuse_group: false,
                group_start_time: 0.0,
            }
        );
        assert_eq!(
            prefetch_start(
                PrefetchKind::Upcoming,
                "b",
                9.0,
                false,
                None,
                group("b", 0.0)
            ),
            PrefetchStart::Proceed {
                abort_intent: false,
                abort_upcoming: false,
                adopt_upcoming: false,
                reuse_group: true,
                group_start_time: 9.0,
            }
        );
        assert!(prefetch_generation_current(4, 4));
        assert!(!prefetch_generation_current(4, 5));
        assert!(prefetch_index_only(false, 3.0));
        assert!(prefetch_index_only(true, 0.0));
        assert!(!prefetch_index_only(false, 0.0));
    }

    #[test]
    fn existing_prefix_must_start_at_zero_and_cover() {
        let ranges = [
            PrefixRange {
                start: 100,
                requested_end: 9999,
                failed: false,
            },
            PrefixRange {
                start: 0,
                requested_end: 9999,
                failed: true,
            },
            PrefixRange {
                start: 0,
                requested_end: 500,
                failed: false,
            },
        ];
        assert_eq!(existing_prefix_range_index(&ranges, 500), Some(2));
        assert_eq!(existing_prefix_range_index(&ranges, 501), None);
        assert_eq!(existing_prefix_range_index(&[], 0), None);
    }

    #[test]
    fn resume_index_wait_needs_mp4_and_a_real_index() {
        let wait = resume_index_wait(
            30.0,
            false,
            Some("video/mp4; codecs=\"avc1\""),
            100.0,
            199.0,
        );
        assert_eq!(
            wait,
            Some(ResumeIndexWait {
                index_start: 100.0,
                index_end: 199.0,
                need_bytes: 200.0,
            })
        );
        assert_eq!(
            resume_index_wait(30.0, false, Some("audio/webm"), 100.0, 199.0),
            None
        );
        assert_eq!(resume_index_wait(30.0, false, None, 100.0, 199.0), None);
        assert_eq!(
            resume_index_wait(0.0, false, Some("video/mp4"), 100.0, 199.0),
            None
        );
        assert_eq!(
            resume_index_wait(30.0, true, Some("video/mp4"), 100.0, 199.0),
            None
        );
        assert_eq!(
            resume_index_wait(30.0, false, Some("video/mp4"), f64::NAN, 199.0),
            None
        );
        assert_eq!(
            resume_index_wait(30.0, false, Some("video/mp4"), 199.0, 199.0),
            None
        );
    }

    #[test]
    fn resume_segment_respects_cap_coverage_and_group() {
        let none: [PrefixRange; 0] = [];
        assert_eq!(
            resume_segment_fetch(Some((1000, 1999)), false, true, &none),
            Some((1000, 1999))
        );
        // Exactly at the cap still fetches; one byte over does not.
        assert_eq!(
            resume_segment_fetch(Some((0, RESUME_SEGMENT_MAX_BYTES - 1)), false, true, &none),
            Some((0, RESUME_SEGMENT_MAX_BYTES - 1))
        );
        assert_eq!(
            resume_segment_fetch(Some((0, RESUME_SEGMENT_MAX_BYTES)), false, true, &none),
            None
        );
        assert_eq!(resume_segment_fetch(None, false, true, &none), None);
        assert_eq!(
            resume_segment_fetch(Some((1000, 1999)), true, true, &none),
            None
        );
        assert_eq!(
            resume_segment_fetch(Some((1000, 1999)), false, false, &none),
            None
        );
        let covering = [PrefixRange {
            start: 500,
            requested_end: 2000,
            failed: false,
        }];
        assert_eq!(
            resume_segment_fetch(Some((1000, 1999)), false, true, &covering),
            None
        );
        let failed_covering = [PrefixRange {
            failed: true,
            ..covering[0]
        }];
        assert_eq!(
            resume_segment_fetch(Some((1000, 1999)), false, true, &failed_covering),
            Some((1000, 1999))
        );
    }
}

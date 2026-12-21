//! Invidious channel videos, ported from
//! `src/renderer/helpers/api/invidious-channel-videos.js`.
//!
//! Enrichment runs one scoped thread per fallback entry under the same
//! process-wide limit of three detail requests the JavaScript module
//! shares across channel fetches, handing slots to waiters in the order
//! they asked. The caller supplies the detail fetch itself.

use std::collections::VecDeque;
use std::sync::{Condvar, Mutex};

const FALLBACK_PUBLICATION_DATE_MAX_AGE_MS: f64 = 5.0 * 60.0 * 1000.0;
const PUBLICATION_DATE_ENRICHMENT_CONCURRENCY: usize = 3;

/// A channel entry as this module reads and rewrites it. `None` is a
/// missing JavaScript field.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ChannelVideo {
    pub video_id: String,
    /// Milliseconds since the epoch, as Invidious channel cards carry it.
    pub published: Option<f64>,
    pub published_text: Option<String>,
    pub view_count: Option<i64>,
    pub view_count_text: Option<String>,
    pub live_now: bool,
    pub is_upcoming: bool,
    pub is_invidious_publication_date_fallback: bool,
    pub is_invidious_publication_date_enriched: bool,
}

/// Exact video metadata from the detail fetch. `published` is in seconds,
/// as the video endpoint carries it; `None` is a non-number value.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct VideoDetails {
    pub published: Option<f64>,
    pub published_text: Option<String>,
    pub view_count: Option<i64>,
    pub view_count_text: Option<String>,
}

/// YouTube sometimes omits publication and view metadata from channel
/// cards. Invidious represents those missing values as the current time
/// and zero views. `fetched_at` is milliseconds since the epoch.
pub fn uses_fallback_invidious_publication_date(video: &ChannelVideo, fetched_at: f64) -> bool {
    !video.live_now
        && !video.is_upcoming
        && video.view_count == Some(0)
        && video.published.is_some_and(f64::is_finite)
        && (fetched_at - video.published.unwrap()).abs() <= FALLBACK_PUBLICATION_DATE_MAX_AGE_MS
}

struct LimiterState {
    active: usize,
    waiting: VecDeque<u64>,
    next_ticket: u64,
}

static LIMITER: Mutex<LimiterState> = Mutex::new(LimiterState {
    active: 0,
    waiting: VecDeque::new(),
    next_ticket: 0,
});
static LIMITER_CHANGED: Condvar = Condvar::new();

fn with_enrichment_limit<T>(task: impl FnOnce() -> T) -> T {
    let mut state = LIMITER.lock().unwrap();
    if state.active < PUBLICATION_DATE_ENRICHMENT_CONCURRENCY && state.waiting.is_empty() {
        state.active += 1;
    } else {
        let ticket = state.next_ticket;
        state.next_ticket += 1;
        state.waiting.push_back(ticket);
        while state.waiting.front() != Some(&ticket)
            || state.active >= PUBLICATION_DATE_ENRICHMENT_CONCURRENCY
        {
            state = LIMITER_CHANGED.wait(state).unwrap();
        }
        state.waiting.pop_front();
        state.active += 1;
    }
    drop(state);

    let result = task();

    let mut state = LIMITER.lock().unwrap();
    state.active -= 1;
    drop(state);
    LIMITER_CHANGED.notify_all();
    result
}

/// Fetches exact video metadata only for channel entries using Invidious'
/// fallback. Entries that cannot be enriched keep their channel metadata,
/// marked as fallback; untouched entries pass through unchanged.
pub fn enrich_fallback_invidious_publication_dates<E>(
    videos: &[ChannelVideo],
    fetch_video_details: &(dyn Fn(&str) -> Result<VideoDetails, E> + Sync),
    fetched_at: f64,
) -> Vec<ChannelVideo> {
    std::thread::scope(|scope| {
        let handles: Vec<_> = videos
            .iter()
            .map(|video| {
                scope.spawn(move || {
                    if !uses_fallback_invidious_publication_date(video, fetched_at) {
                        return video.clone();
                    }
                    let fallback_video = ChannelVideo {
                        is_invidious_publication_date_fallback: true,
                        ..video.clone()
                    };
                    let details = with_enrichment_limit(|| fetch_video_details(&video.video_id));
                    match details {
                        Ok(details) if details.published.is_some() => ChannelVideo {
                            published: details.published.map(|seconds| seconds * 1000.0),
                            published_text: details.published_text,
                            view_count: details.view_count,
                            view_count_text: details.view_count_text,
                            is_invidious_publication_date_enriched: true,
                            ..video.clone()
                        },
                        _ => fallback_video,
                    }
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|handle| handle.join().unwrap())
            .collect()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    // Date.parse('2026-08-12T16:00:00Z')
    const NOW: f64 = 1_786_550_400_000.0;

    fn video() -> ChannelVideo {
        ChannelVideo {
            video_id: "xLPCqKawpZc".to_owned(),
            published: Some(NOW - 2.0 * 60_000.0),
            view_count: Some(0),
            ..Default::default()
        }
    }

    #[test]
    fn detects_invidious_current_time_publication_fallbacks() {
        assert!(uses_fallback_invidious_publication_date(&video(), NOW));
        assert!(!uses_fallback_invidious_publication_date(
            &ChannelVideo {
                view_count: Some(1),
                ..video()
            },
            NOW
        ));
        assert!(!uses_fallback_invidious_publication_date(
            &ChannelVideo {
                published: Some(NOW - 6.0 * 60_000.0),
                ..video()
            },
            NOW
        ));
        assert!(!uses_fallback_invidious_publication_date(
            &ChannelVideo {
                live_now: true,
                ..video()
            },
            NOW
        ));
        assert!(!uses_fallback_invidious_publication_date(
            &ChannelVideo {
                is_upcoming: true,
                ..video()
            },
            NOW
        ));
    }

    #[test]
    fn replaces_fallback_metadata_with_video_details() {
        // Date.parse('2025-12-30T21:00:06Z') / 1000
        let exact_published_seconds = 1_767_128_406.0;
        let result = enrich_fallback_invidious_publication_dates(
            &[video()],
            &|video_id| {
                assert_eq!(video_id, "xLPCqKawpZc");
                Ok::<_, ()>(VideoDetails {
                    published: Some(exact_published_seconds),
                    published_text: Some("7 months ago".to_owned()),
                    view_count: Some(620_420),
                    view_count_text: Some("620K views".to_owned()),
                })
            },
            NOW,
        );
        assert_eq!(
            result[0],
            ChannelVideo {
                published: Some(exact_published_seconds * 1000.0),
                published_text: Some("7 months ago".to_owned()),
                view_count: Some(620_420),
                view_count_text: Some("620K views".to_owned()),
                is_invidious_publication_date_enriched: true,
                ..video()
            }
        );
    }

    #[test]
    fn does_not_request_details_for_entries_with_valid_channel_metadata() {
        let valid = ChannelVideo {
            published: Some(NOW - 7.0 * 30.0 * 24.0 * 60.0 * 60_000.0),
            view_count: Some(620_420),
            ..video()
        };
        let result = enrich_fallback_invidious_publication_dates(
            std::slice::from_ref(&valid),
            &|_| -> Result<VideoDetails, ()> { panic!("details should not be requested") },
            NOW,
        );
        assert_eq!(result[0], valid);
    }

    #[test]
    fn keeps_channel_metadata_when_details_cannot_be_fetched() {
        let result = enrich_fallback_invidious_publication_dates(
            &[video()],
            &|_| Err::<VideoDetails, _>("unavailable"),
            NOW,
        );
        assert_eq!(
            result[0],
            ChannelVideo {
                is_invidious_publication_date_fallback: true,
                ..video()
            }
        );
        // A non-number published in the details is the same fallback.
        let result = enrich_fallback_invidious_publication_dates(
            &[video()],
            &|_| Ok::<_, ()>(VideoDetails::default()),
            NOW,
        );
        assert!(result[0].is_invidious_publication_date_fallback);
    }

    #[test]
    fn shares_the_enrichment_request_limit_across_channel_fetches() {
        #[derive(Default)]
        struct Gate {
            active: usize,
            maximum: usize,
            started: usize,
            allowed: usize,
        }
        let gate = Arc::new((Mutex::new(Gate::default()), Condvar::new()));
        let fetch = {
            let gate = Arc::clone(&gate);
            move |_: &str| {
                let (lock, changed) = &*gate;
                let mut state = lock.lock().unwrap();
                let sequence = state.started;
                state.started += 1;
                state.active += 1;
                state.maximum = state.maximum.max(state.active);
                changed.notify_all();
                while state.allowed <= sequence {
                    state = changed.wait(state).unwrap();
                }
                state.active -= 1;
                Ok::<_, ()>(VideoDetails {
                    published: Some(NOW / 1000.0),
                    ..Default::default()
                })
            }
        };
        let channel_videos: Vec<ChannelVideo> = (0..4)
            .map(|index| ChannelVideo {
                video_id: format!("video-{index}"),
                ..video()
            })
            .collect();
        let enrichments: Vec<_> = (0..2)
            .map(|_| {
                let channel_videos = channel_videos.clone();
                let fetch = fetch.clone();
                std::thread::spawn(move || {
                    enrich_fallback_invidious_publication_dates(&channel_videos, &fetch, NOW);
                })
            })
            .collect();

        let (lock, changed) = &*gate;
        let mut state = lock.lock().unwrap();
        while state.active < 3 {
            state = changed.wait(state).unwrap();
        }
        assert_eq!(state.maximum, 3);
        // Release requests one at a time, as the JavaScript test does.
        while state.allowed < 8 {
            state.allowed += 1;
            changed.notify_all();
            let released = state.allowed;
            while state.started <= released && released < 8 {
                state = changed.wait(state).unwrap();
            }
        }
        drop(state);
        for enrichment in enrichments {
            enrichment.join().unwrap();
        }
        assert_eq!(lock.lock().unwrap().maximum, 3);
    }
}

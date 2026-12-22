//! Port of `src/renderer/helpers/subscriptionCollaborationChecks.js`.
//! Tests mirror `tests/unit/subscription-collaboration-checks.test.mjs`.
//! The caller owns the video cache, history lookup and fetching: it hands
//! cache entries in as structs (with each found video's watched state
//! already resolved) and runs the checks this module selects. Times are
//! epoch milliseconds; a cache timestamp the caller cannot express as one
//! arrives as `None`, which the JavaScript treats as an invalid date.

use std::collections::{HashMap, HashSet};

const DAY_MS: f64 = 24.0 * 60.0 * 60.0 * 1000.0;

/// A channel's Home tab is checked for collaborations at most this often.
pub const COLLABORATION_CHECK_INTERVAL_MS: f64 = DAY_MS;

/// Channels whose last check found no collaborations are checked this often.
pub const COLLABORATION_CHECK_INTERVAL_WITHOUT_COLLABORATIONS_MS: f64 = 7.0 * DAY_MS;

/// Each video refresh checks at most this many channels.
pub const COLLABORATION_CHECKS_PER_REFRESH: usize = 12;

/// How far before the last check a publication time may fall and still
/// count as new (`NEW_CONTENT_PUBLICATION_TOLERANCE_MS`).
pub const NEW_CONTENT_PUBLICATION_TOLERANCE_MS: f64 = 60.0 * 60.0 * 1000.0;

/// A cached or found video, reduced to the fields the decisions read.
/// `is_new` is `None` when the entry carries no New-feed state yet.
#[derive(Debug, Clone, PartialEq)]
pub struct CollaborationVideo {
    pub video_id: String,
    pub is_collaboration: bool,
    pub is_new: Option<bool>,
    pub arrived_new: Option<bool>,
    pub shared_new: Option<bool>,
    pub is_members_only: Option<bool>,
    pub published_ms: Option<f64>,
    /// Resolved by the caller from history; only read for found videos.
    pub watched: bool,
}

impl CollaborationVideo {
    pub fn new(video_id: &str) -> Self {
        Self {
            video_id: video_id.to_string(),
            is_collaboration: false,
            is_new: None,
            arrived_new: None,
            shared_new: None,
            is_members_only: None,
            published_ms: None,
            watched: false,
        }
    }
}

/// A channel's cached videos and collaboration-check state. `videos` is
/// `None` when the cache holds no upload list for the channel.
#[derive(Debug, Clone, PartialEq)]
pub struct VideoCacheEntry {
    pub videos: Option<Vec<CollaborationVideo>>,
    pub timestamp_ms: Option<f64>,
    pub collaborations_checked_at: Option<f64>,
    /// The separate-profile feed scope the cached entries carry, if any.
    pub subscription_feed_scope: Option<String>,
}

/// When the channel's Home tab is due for its next collaboration check:
/// immediately if it was never checked, otherwise a day after the last
/// successful check, or a week after it if that found no collaborations.
fn collaboration_check_due_time(cache_entry: Option<&VideoCacheEntry>, now: f64) -> f64 {
    let checked_at = cache_entry.and_then(|entry| entry.collaborations_checked_at);
    // A check stored with a clock that was ahead is repeated.
    let Some(checked_at) =
        checked_at.filter(|checked_at| checked_at.is_finite() && *checked_at <= now)
    else {
        return f64::NEG_INFINITY;
    };
    let found = cache_entry
        .and_then(|entry| entry.videos.as_ref())
        .is_some_and(|videos| videos.iter().any(|video| video.is_collaboration));
    checked_at
        + if found {
            COLLABORATION_CHECK_INTERVAL_MS
        } else {
            COLLABORATION_CHECK_INTERVAL_WITHOUT_COLLABORATIONS_MS
        }
}

/// The channels to check for collaborations, never checked ones first,
/// then the most overdue. Channels without cached uploads wait for their
/// uploads, which the collaborations are stored with. A failed check
/// stays due, but queues behind the channels that were due before it
/// failed, so channels that keep failing don't take every refresh's
/// checks. `failed_at` maps a channel ID to when its last check failed.
pub fn select_subscription_collaboration_checks<'a>(
    channels: &'a [String],
    video_cache: &HashMap<String, VideoCacheEntry>,
    now: f64,
    failed_at: &HashMap<String, f64>,
) -> Vec<&'a String> {
    let mut due: Vec<(&String, f64)> = channels
        .iter()
        .filter(|id| {
            video_cache
                .get(*id)
                .is_some_and(|entry| entry.videos.is_some())
        })
        .map(|id| (id, collaboration_check_due_time(video_cache.get(id), now)))
        .filter(|(_, due)| *due <= now)
        .map(|(id, due)| {
            let order = due.max(failed_at.get(id).copied().unwrap_or(f64::NEG_INFINITY));
            (id, order)
        })
        .collect();
    // Stable, like the JavaScript sort: equal orders keep channel order.
    due.sort_by(|a, b| a.1.total_cmp(&b.1));
    due.truncate(COLLABORATION_CHECKS_PER_REFRESH);
    due.into_iter().map(|(id, _)| id).collect()
}

/// The channel's cached uploads followed by the collaborations a check
/// found, which replace the cached ones. New collaborations are
/// recognized against the last check, as the uploads against the last
/// fetch. Unwatched ones that were not cached and were published since
/// the last check are new too, even when none of the cached ones is
/// listed, but not on the first check.
///
/// The found videos' New-feed state is reconciled the way
/// `reconcileFetchedSubscriptionEntries` does for `videoId` entries:
/// previously new stays new, a members-only video that became public and
/// videos listed before the first previously cached one (published
/// plausibly recently) arrived new, and watched videos are never new.
/// Upcoming-premiere scheduling fields and publication-date repair stay
/// with the caller, which owns the full entry shape.
pub fn merge_subscription_collaborations(
    cache_entry: &VideoCacheEntry,
    collaborations: &[CollaborationVideo],
) -> Vec<CollaborationVideo> {
    let cached_videos = cache_entry.videos.as_deref().unwrap_or(&[]);
    let uploads: Vec<CollaborationVideo> = cached_videos
        .iter()
        .filter(|video| !video.is_collaboration)
        .cloned()
        .collect();
    let upload_ids: HashSet<&str> = uploads
        .iter()
        .map(|video| video.video_id.as_str())
        .collect();
    let cached: Vec<&CollaborationVideo> = cached_videos
        .iter()
        .filter(|video| video.is_collaboration)
        .collect();
    let cached_ids: HashSet<&str> = cached.iter().map(|video| video.video_id.as_str()).collect();
    let checked_at = cache_entry.collaborations_checked_at;

    let found: Vec<&CollaborationVideo> = collaborations
        .iter()
        .filter(|video| !upload_ids.contains(video.video_id.as_str()))
        .collect();
    let first_previously_cached = if cached.is_empty() {
        None
    } else {
        found
            .iter()
            .position(|video| cached_ids.contains(video.video_id.as_str()))
    };
    // The last check, or the cache fetch when there was no check yet.
    let previous_fetch_time = checked_at.or(cache_entry.timestamp_ms);

    let mut merged = uploads;
    for (index, video) in found.iter().enumerate() {
        let previous = cached
            .iter()
            .find(|cached| cached.video_id == video.video_id)
            .copied();
        let was_previously_new = previous.is_some_and(|previous| previous.is_new == Some(true));
        let became_public = previous.is_some_and(|previous| previous.is_members_only == Some(true))
            && video.is_members_only == Some(false);
        let plausibly_recent = match (previous_fetch_time, video.published_ms) {
            (Some(fetch), Some(published)) => {
                fetch.is_finite()
                    && published.is_finite()
                    && published >= fetch - NEW_CONTENT_PUBLICATION_TOLERANCE_MS
            }
            _ => false,
        };
        let newly_fetched = first_previously_cached.is_some_and(|first| first > 0 && index < first)
            && plausibly_recent;
        let arrived_new = became_public || newly_fetched;

        let mut reconciled = (*video).clone();
        reconciled.is_new = Some(!video.watched && (was_previously_new || arrived_new));
        let was_shared = match &cache_entry.subscription_feed_scope {
            None => was_previously_new,
            Some(_) => previous.is_some_and(|previous| previous.shared_new == Some(true)),
        };
        if previous
            .and_then(|previous| previous.arrived_new)
            .unwrap_or(was_shared)
            || arrived_new
        {
            reconciled.arrived_new = Some(true);
        }
        if cache_entry.subscription_feed_scope.is_some() {
            reconciled.shared_new = Some(was_shared || arrived_new);
        }

        let published_since_check = checked_at.is_some_and(|checked_at| {
            !cached_ids.contains(video.video_id.as_str())
                && video.published_ms.is_some_and(|published| {
                    published >= checked_at - NEW_CONTENT_PUBLICATION_TOLERANCE_MS
                })
                && !video.watched
        });
        if reconciled.is_new != Some(true) && published_since_check {
            reconciled.is_new = Some(true);
            reconciled.arrived_new = Some(true);
            // In a separate profile's feeds, the shared profiles see it as new too.
            if reconciled.shared_new.is_some() {
                reconciled.shared_new = Some(true);
            }
        }
        merged.push(reconciled);
    }
    merged
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOUR: f64 = 60.0 * 60.0 * 1000.0;
    const DAY: f64 = 24.0 * HOUR;
    // Date.UTC(2026, 10, 20, 12)
    const NOW: f64 = 1_795_176_000_000.0;

    fn collaboration(video_id: &str) -> CollaborationVideo {
        CollaborationVideo {
            is_collaboration: true,
            ..CollaborationVideo::new(video_id)
        }
    }

    fn entry(videos: Vec<CollaborationVideo>, checked_at: Option<f64>) -> VideoCacheEntry {
        VideoCacheEntry {
            videos: Some(videos),
            timestamp_ms: None,
            collaborations_checked_at: checked_at,
            subscription_feed_scope: None,
        }
    }

    fn select(
        channels: &[String],
        cache: &HashMap<String, VideoCacheEntry>,
        failed_at: &HashMap<String, f64>,
    ) -> Vec<String> {
        select_subscription_collaboration_checks(channels, cache, NOW, failed_at)
            .into_iter()
            .cloned()
            .collect()
    }

    #[test]
    fn collaboration_checks_take_never_checked_first_then_the_most_overdue_up_to_the_cap() {
        let cache: HashMap<String, VideoCacheEntry> = [
            (
                "found23h",
                entry(
                    vec![collaboration("collaboration")],
                    Some(NOW - 23.0 * HOUR),
                ),
            ),
            (
                "found25h",
                entry(
                    vec![collaboration("collaboration")],
                    Some(NOW - 25.0 * HOUR),
                ),
            ),
            ("none6d", entry(vec![], Some(NOW - 6.0 * DAY))),
            ("none8d", entry(vec![], Some(NOW - 8.0 * DAY))),
            ("neverA", entry(vec![], None)),
            ("futureClock", entry(vec![], Some(NOW + DAY))),
            (
                "neverB",
                entry(vec![CollaborationVideo::new("upload")], None),
            ),
        ]
        .into_iter()
        .map(|(id, entry)| (id.to_string(), entry))
        .collect();
        let mut channels: Vec<String> = [
            "found23h",
            "found25h",
            "none6d",
            "none8d",
            "neverA",
            "futureClock",
            "neverB",
        ]
        .iter()
        .map(|id| id.to_string())
        .collect();
        channels.push("uncached".into());

        // Daily after finding collaborations, weekly after finding none,
        // and channels without cached uploads wait.
        assert_eq!(
            select(&channels, &cache, &HashMap::new()),
            ["neverA", "futureClock", "neverB", "none8d", "found25h"]
        );
        let failed_at: HashMap<String, f64> = [
            ("neverA".to_string(), NOW - HOUR / 2.0),
            ("none8d".to_string(), NOW - 2.0 * HOUR),
        ]
        .into_iter()
        .collect();
        // A failed check stays due behind the channels that were due
        // before it failed.
        assert_eq!(
            select(&channels, &cache, &failed_at),
            ["futureClock", "neverB", "none8d", "found25h", "neverA"]
        );

        let many: Vec<String> = (0..30).map(|i| format!("UC{i}")).collect();
        let many_cache: HashMap<String, VideoCacheEntry> = many
            .iter()
            .enumerate()
            .map(|(i, id)| {
                let checked_at = if i < 20 {
                    Some(NOW - 8.0 * DAY - i as f64)
                } else {
                    None
                };
                (id.clone(), entry(vec![], checked_at))
            })
            .collect();
        assert_eq!(
            select(&many, &many_cache, &HashMap::new()),
            [
                "UC20", "UC21", "UC22", "UC23", "UC24", "UC25", "UC26", "UC27", "UC28", "UC29",
                "UC19", "UC18"
            ]
        );
    }

    fn found(video_id: &str, published_ms: f64, watched: bool) -> CollaborationVideo {
        CollaborationVideo {
            published_ms: Some(published_ms),
            watched,
            ..collaboration(video_id)
        }
    }

    fn ids_and_new(videos: &[CollaborationVideo]) -> Vec<(&str, Option<bool>)> {
        videos
            .iter()
            .map(|video| (video.video_id.as_str(), video.is_new))
            .collect()
    }

    #[test]
    fn found_collaborations_replace_the_cached_ones_after_the_uploads() {
        let mut upload = CollaborationVideo::new("upload");
        upload.is_new = Some(false);
        let mut kept = collaboration("kept");
        kept.is_new = Some(false);
        let mut removed = collaboration("removed");
        removed.is_new = Some(false);
        let cache_entry = VideoCacheEntry {
            timestamp_ms: Some(NOW - HOUR),
            ..entry(vec![upload, kept, removed], Some(NOW - 2.0 * DAY))
        };
        let videos = merge_subscription_collaborations(
            &cache_entry,
            &[
                found("fresh", NOW - DAY, false),
                found("upload", NOW - DAY, false),
                found("kept", NOW - 3.0 * DAY, false),
            ],
        );
        // New only when published since the last check.
        assert_eq!(
            ids_and_new(&videos),
            [
                ("upload", Some(false)),
                ("fresh", Some(true)),
                ("kept", Some(false))
            ]
        );

        let found_videos = [
            found("fresh", NOW - DAY, false),
            found("watched", NOW - DAY, true),
            found("old", NOW - 3.0 * DAY, false),
        ];
        let after_finding_none = VideoCacheEntry {
            timestamp_ms: Some(NOW - HOUR),
            ..entry(
                vec![CollaborationVideo::new("upload")],
                Some(NOW - 2.0 * DAY),
            )
        };
        // Without cached collaborations to compare with, the last check
        // tells which are new.
        assert_eq!(
            ids_and_new(&merge_subscription_collaborations(
                &after_finding_none,
                &found_videos
            )),
            [
                ("upload", None),
                ("fresh", Some(true)),
                ("watched", Some(false)),
                ("old", Some(false))
            ]
        );
        // Nothing is new on the first check.
        let first_check = VideoCacheEntry {
            collaborations_checked_at: None,
            ..after_finding_none
        };
        let new_flags: Vec<Option<bool>> =
            merge_subscription_collaborations(&first_check, &found_videos)
                .iter()
                .map(|video| video.is_new)
                .collect();
        assert_eq!(new_flags, [None, Some(false), Some(false), Some(false)]);
    }
}

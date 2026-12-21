//! Port of `src/renderer/helpers/subscriptionUploadCheck.js`.
//! Tests mirror `tests/unit/subscription-upload-check.test.mjs`.
//! Timestamps are ms since 1970; the caller converts `Date`/string stamps.

use std::collections::HashSet;

/// Feeds cached longer than this are fetched in full even without new uploads,
/// so view counts and other metadata still update.
pub const UPLOAD_CHECK_MAX_CACHE_AGE_MS: i64 = 6 * 60 * 60 * 1000;

/// Automatic refreshes leave out channels whose feed was fetched this recently.
pub const RECENT_SUBSCRIPTION_FETCH_MS: i64 = 10 * 60 * 1000;

// YouTube's channel feed lists only this many of the newest uploads.
const CHANNEL_RSS_ENTRY_LIMIT: usize = 15;

// Uploads can reach the channel pages and feeds a while after their
// publication time, so ones published shortly before the last fetch may be new.
const UPLOAD_LISTING_DELAY_MS: i64 = 2 * 60 * 60 * 1000;

#[derive(Debug, Default, Clone, Copy)]
pub struct CachedVideo {
    pub is_collaboration: bool,
    pub is_upcoming: bool,
    pub premiere: bool,
    pub is_premiere: bool,
    pub live_now: bool,
    pub is_live: bool,
}

#[derive(Debug, Default, Clone)]
pub struct CacheEntry {
    pub timestamp: Option<i64>,
    /// `None` when the cached entry carries no video list.
    pub videos: Option<Vec<CachedVideo>>,
}

pub fn is_subscription_feed_recently_fetched(cache_entry: Option<&CacheEntry>, now: i64) -> bool {
    match cache_entry.and_then(|entry| entry.timestamp) {
        Some(fetched_at) => fetched_at <= now && now - fetched_at < RECENT_SUBSCRIPTION_FETCH_MS,
        None => false,
    }
}

/// Whether the cached feed may be kept when the channel has no new uploads.
/// Scheduled and live entries change state without a new upload, so their
/// feeds are always fetched. Collaborations are not in the fetched feed, so
/// theirs don't count.
pub fn can_keep_subscription_feed_without_new_uploads(
    cache_entry: Option<&CacheEntry>,
    now: i64,
) -> bool {
    let Some(entry) = cache_entry else {
        return false;
    };
    let Some(fetched_at) = entry.timestamp else {
        return false;
    };
    if !(fetched_at <= now && now - fetched_at < UPLOAD_CHECK_MAX_CACHE_AGE_MS) {
        return false;
    }
    let Some(videos) = &entry.videos else {
        return false;
    };
    !videos.iter().any(|video| {
        !video.is_collaboration
            && (video.is_upcoming
                || video.premiere
                || video.is_premiere
                || video.live_now
                || video.is_live)
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Feed {
    Videos,
    Shorts,
    Live,
}

#[derive(Debug, Clone)]
pub struct Upload {
    pub video_id: String,
    pub published: i64,
    pub is_short: bool,
}

/// Whether the channel's upload feed shows nothing for `feed` that was
/// published since the last fetch and is missing from the caches. Older
/// uploads that the last fetch did not return belong to other feeds, such as
/// live stream recordings in the videos check. Requires the upload feed to
/// reach back to the last fetch, as newer uploads may have dropped out of it.
pub fn has_no_new_subscription_uploads(
    feed: Feed,
    cache_entry: Option<&CacheEntry>,
    uploads: &[Upload],
    known_video_ids: &HashSet<String>,
) -> bool {
    let Some(fetched_at) = cache_entry.and_then(|entry| entry.timestamp) else {
        return false;
    };
    if uploads.is_empty() {
        return false;
    }
    if uploads.len() >= CHANNEL_RSS_ENTRY_LIMIT
        && uploads.iter().map(|upload| upload.published).min().unwrap() > fetched_at
    {
        return false;
    }

    let wants_shorts = feed == Feed::Shorts;
    uploads
        .iter()
        .filter(|upload| {
            upload.is_short == wants_shorts
                && upload.published > fetched_at - UPLOAD_LISTING_DELAY_MS
        })
        .all(|upload| known_video_ids.contains(&upload.video_id))
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAY: i64 = 24 * 60 * 60 * 1000;
    // 2026-01-10T00:00:00Z, as in the JS test.
    const FETCHED_AT: i64 = 1_768_003_200_000;

    fn upload(video_id: &str, published: i64, is_short: bool) -> Upload {
        Upload {
            video_id: video_id.to_string(),
            published,
            is_short,
        }
    }

    #[test]
    fn only_uploads_published_since_the_last_fetch_count_and_only_for_their_feed() {
        let uploads = vec![
            upload("newShort", FETCHED_AT + DAY, true),
            upload("knownVideo", FETCHED_AT - 30 * 60 * 1000, false),
            // Published long before the last fetch, which did not return it
            upload("liveRecording", FETCHED_AT - 2 * DAY, false),
        ];
        let cache = CacheEntry {
            timestamp: Some(FETCHED_AT),
            videos: None,
        };
        let known: HashSet<String> = ["knownVideo".to_string()].into();

        assert!(has_no_new_subscription_uploads(
            Feed::Videos,
            Some(&cache),
            &uploads,
            &known
        ));
        assert!(has_no_new_subscription_uploads(
            Feed::Live,
            Some(&cache),
            &uploads,
            &known
        ));
        assert!(!has_no_new_subscription_uploads(
            Feed::Shorts,
            Some(&cache),
            &uploads,
            &known
        ));
        // Uploads shortly before the last fetch may be new
        assert!(!has_no_new_subscription_uploads(
            Feed::Videos,
            Some(&cache),
            &uploads,
            &HashSet::new()
        ));
    }

    #[test]
    fn a_full_upload_feed_that_starts_after_the_last_fetch_may_have_dropped_new_uploads() {
        let uploads: Vec<Upload> = (0..15)
            .map(|index| {
                upload(
                    &format!("short{index}"),
                    FETCHED_AT + (index + 1) * 60_000,
                    true,
                )
            })
            .collect();
        let cache = CacheEntry {
            timestamp: Some(FETCHED_AT),
            videos: None,
        };

        assert!(!has_no_new_subscription_uploads(
            Feed::Videos,
            Some(&cache),
            &uploads,
            &HashSet::new()
        ));
        assert!(has_no_new_subscription_uploads(
            Feed::Videos,
            Some(&cache),
            &uploads[1..],
            &HashSet::new()
        ));
    }

    #[test]
    fn recent_and_keepable_cache_checks() {
        let entry = |timestamp, videos| CacheEntry { timestamp, videos };
        assert!(is_subscription_feed_recently_fetched(
            Some(&entry(Some(FETCHED_AT), None)),
            FETCHED_AT + RECENT_SUBSCRIPTION_FETCH_MS - 1
        ));
        assert!(!is_subscription_feed_recently_fetched(
            Some(&entry(Some(FETCHED_AT), None)),
            FETCHED_AT + RECENT_SUBSCRIPTION_FETCH_MS
        ));
        assert!(!is_subscription_feed_recently_fetched(None, FETCHED_AT));

        let plain = CachedVideo::default();
        assert!(can_keep_subscription_feed_without_new_uploads(
            Some(&entry(Some(FETCHED_AT), Some(vec![plain]))),
            FETCHED_AT + 1
        ));
        let live = CachedVideo {
            is_live: true,
            ..plain
        };
        assert!(!can_keep_subscription_feed_without_new_uploads(
            Some(&entry(Some(FETCHED_AT), Some(vec![live]))),
            FETCHED_AT + 1
        ));
        let collaboration_live = CachedVideo {
            is_collaboration: true,
            ..live
        };
        assert!(can_keep_subscription_feed_without_new_uploads(
            Some(&entry(Some(FETCHED_AT), Some(vec![collaboration_live]))),
            FETCHED_AT + 1
        ));
        assert!(!can_keep_subscription_feed_without_new_uploads(
            Some(&entry(Some(FETCHED_AT), None)),
            FETCHED_AT + 1
        ));
        assert!(!can_keep_subscription_feed_without_new_uploads(
            Some(&entry(Some(FETCHED_AT), Some(vec![plain]))),
            FETCHED_AT + UPLOAD_CHECK_MAX_CACHE_AGE_MS
        ));
    }
}

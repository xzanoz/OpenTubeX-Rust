//! Port of `src/renderer/helpers/subscription-entries.js`.
//!
//! Caller boundary: fetching, caches, and history stay with the caller.
//! Dates arrive as milliseconds (`premiere_date_ms` is the parsed
//! `premiereDate`, `NaN` when it did not parse; `None` is a null or
//! absent field), `now` stands in for `Date.now()`, and the caller says
//! which IDs history counts as watched (`isHistoryEntryWatched` in
//! `src/history.js`). Fields these decisions never read are not
//! represented; `separate_profile_feed_states` is an opaque token the
//! caller maps back to the stored object.

/// Scraped relative publication dates are approximate, so allow a small
/// amount of rounding around the previous fetch without admitting
/// genuinely old items.
pub const NEW_CONTENT_PUBLICATION_TOLERANCE_MS: f64 = 60.0 * 60.0 * 1000.0;

/// One subscription feed entry (video or post), as far as these
/// decisions read it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SubscriptionEntry {
    pub id: Option<String>,
    pub published: Option<f64>,
    pub published_time: Option<f64>,
    pub is_new_in_subscription_feed: Option<bool>,
    pub arrived_new_in_subscription_feed: Option<bool>,
    pub shared_new_in_subscription_feed: Option<bool>,
    pub subscription_feed_scope: Option<String>,
    pub separate_profile_feed_states: Option<String>,
    pub is_members_only: Option<bool>,
    pub is_upcoming: Option<bool>,
    pub premiere: Option<bool>,
    pub is_premiere: Option<bool>,
    pub live_now: Option<bool>,
    /// Parsed `premiereDate` in milliseconds; `NaN` if it did not parse.
    pub premiere_date_ms: Option<f64>,
    /// `premiereTimestamp`, in seconds.
    pub premiere_timestamp: Option<f64>,
    pub subscription_feed_published: Option<f64>,
    pub is_rss: Option<bool>,
    pub is_invidious_publication_date_enriched: Option<bool>,
    pub is_invidious_publication_date_fallback: Option<bool>,
    pub published_text: Option<String>,
    pub view_count: Option<f64>,
    pub view_count_text: Option<String>,
    pub thumbnail_url: Option<String>,
    pub is_collaboration: Option<bool>,
}

impl SubscriptionEntry {
    pub fn new(id: &str) -> Self {
        Self {
            id: Some(id.to_string()),
            ..Self::default()
        }
    }
}

/// The scheduled premiere time, if the entry carries a usable one. A
/// present but unparseable `premiereDate` gives no time and does not
/// fall back to `premiereTimestamp`, as in the original.
pub fn get_upcoming_premiere_timestamp(entry: &SubscriptionEntry) -> Option<f64> {
    if let Some(timestamp) = entry.premiere_date_ms {
        return (!timestamp.is_nan()).then_some(timestamp);
    }
    if let Some(seconds) = entry.premiere_timestamp {
        let timestamp = seconds * 1000.0;
        return timestamp.is_finite().then_some(timestamp);
    }
    None
}

/// Marks a premiere as live once its scheduled time has arrived.
pub fn update_upcoming_premiere_state(entry: &SubscriptionEntry, now: f64) -> SubscriptionEntry {
    let premiere_timestamp = get_upcoming_premiere_timestamp(entry);
    let marked_upcoming = entry.is_upcoming == Some(true)
        || entry.premiere == Some(true)
        // Local API entries can carry only the scheduled date in older caches.
        || (entry.premiere_date_ms.is_some()
            && entry.is_upcoming.is_none()
            && entry.premiere.is_none());
    if premiere_timestamp.is_some_and(|timestamp| timestamp <= now) && marked_upcoming {
        let mut updated = entry.clone();
        updated.is_upcoming = Some(false);
        updated.premiere = Some(false);
        updated.live_now = Some(true);
        updated
    } else {
        entry.clone()
    }
}

fn is_upcoming_at(entry: &SubscriptionEntry, now: f64) -> bool {
    match get_upcoming_premiere_timestamp(entry) {
        Some(scheduled) => scheduled > now,
        None => entry.is_upcoming == Some(true) || entry.premiere == Some(true),
    }
}

/// Where an entry sorts: upcoming entries keep their announcement
/// position unless scheduled live streams sort first.
pub fn get_subscription_video_sort_timestamp(
    entry: &SubscriptionEntry,
    show_scheduled_live_streams_first: bool,
    now: f64,
) -> Option<f64> {
    if !show_scheduled_live_streams_first
        && is_upcoming_at(entry, now)
        && entry
            .subscription_feed_published
            .is_some_and(|published| published.is_finite())
    {
        return entry.subscription_feed_published;
    }
    entry.published
}

/// Gives pre-setting cache entries a stable announcement position before
/// they are fetched and reconciled again.
pub fn ensure_upcoming_subscription_feed_published(
    entry: &SubscriptionEntry,
    fallback_timestamp: f64,
    now: f64,
) -> SubscriptionEntry {
    if entry
        .subscription_feed_published
        .is_some_and(|published| published.is_finite())
    {
        return entry.clone();
    }
    if !is_upcoming_at(entry, now) || !fallback_timestamp.is_finite() {
        return entry.clone();
    }
    let mut updated = entry.clone();
    updated.subscription_feed_published = Some(fallback_timestamp);
    updated
}

/// Adds exact announcement dates supplied by RSS to scraped upcoming
/// entries. `rss_videos` are `(video_id, published)` pairs; a later
/// pair for the same ID wins, as in the original's `Map`.
pub fn merge_upcoming_subscription_feed_published(
    videos: &[SubscriptionEntry],
    rss_videos: &[(Option<&str>, Option<f64>)],
) -> Vec<SubscriptionEntry> {
    let mut published_by_id: Vec<(&str, f64)> = Vec::new();
    for (video_id, published) in rss_videos {
        if let (Some(video_id), Some(published)) = (video_id, published) {
            if published.is_finite() {
                match published_by_id.iter_mut().find(|(id, _)| id == video_id) {
                    Some(slot) => slot.1 = *published,
                    None => published_by_id.push((video_id, *published)),
                }
            }
        }
    }
    videos
        .iter()
        .map(|video| {
            if video.is_upcoming != Some(true) && video.premiere != Some(true) {
                return video.clone();
            }
            match video
                .id
                .as_deref()
                .and_then(|id| published_by_id.iter().find(|(rss_id, _)| *rss_id == id))
            {
                Some((_, published)) => {
                    let mut updated = video.clone();
                    updated.subscription_feed_published = Some(*published);
                    updated
                }
                None => video.clone(),
            }
        })
        .collect()
}

/// The announcement position of an upcoming entry: its exact date, or
/// the fallback when it has none usable.
fn subscription_feed_published_timestamp(
    entry: &SubscriptionEntry,
    fallback: Option<f64>,
) -> Option<f64> {
    match entry.subscription_feed_published {
        None => fallback,
        Some(published) if published.is_finite() => Some(published),
        Some(_) => fallback,
    }
}

/// Adds YouTube's selected portrait thumbnails to dated Shorts entries
/// without replacing the exact publication and view metadata supplied by
/// RSS. `thumbnail_entries` are `(video_id, thumbnail_url)` pairs.
pub fn merge_subscription_short_thumbnails(
    entries: &[SubscriptionEntry],
    thumbnail_entries: &[(Option<&str>, Option<&str>)],
) -> Vec<SubscriptionEntry> {
    let mut thumbnails: Vec<(&str, &str)> = Vec::new();
    for (video_id, thumbnail_url) in thumbnail_entries {
        if let (Some(video_id), Some(thumbnail_url)) = (video_id, thumbnail_url) {
            if !video_id.is_empty() && !thumbnail_url.is_empty() {
                match thumbnails.iter_mut().find(|(id, _)| id == video_id) {
                    Some(slot) => slot.1 = thumbnail_url,
                    None => thumbnails.push((video_id, thumbnail_url)),
                }
            }
        }
    }
    entries
        .iter()
        .map(|entry| {
            match entry
                .id
                .as_deref()
                .and_then(|id| thumbnails.iter().find(|(thumb_id, _)| *thumb_id == id))
            {
                Some((_, thumbnail_url)) => {
                    let mut updated = entry.clone();
                    updated.thumbnail_url = Some((*thumbnail_url).to_string());
                    updated
                }
                None => entry.clone(),
            }
        })
        .collect()
}

/// Premieres and live streams have publication dates that legitimately
/// change; scraped dates of other entries drift on every fetch.
fn has_volatile_publication_date(entry: &SubscriptionEntry) -> bool {
    entry.live_now == Some(true)
        || entry.is_upcoming == Some(true)
        || entry.premiere_date_ms.is_some()
        || entry.premiere_timestamp.is_some()
}

fn keep_previous_publication_date(
    entry: &SubscriptionEntry,
    previous: &SubscriptionEntry,
    post: bool,
) -> bool {
    let (current, old) = if post {
        (entry.published_time, previous.published_time)
    } else {
        (entry.published, previous.published)
    };
    old.is_some_and(|value| value.is_finite())
        && current.is_some_and(|value| value.is_finite())
        && !has_volatile_publication_date(entry)
        && !has_volatile_publication_date(previous)
        // Exact video metadata must replace Invidious' cached current-time fallback.
        && !(entry.is_invidious_publication_date_enriched == Some(true)
            && previous.is_invidious_publication_date_enriched != Some(true))
        // RSS feeds report exact dates, so they may replace a scraped estimate.
        && !(entry.is_rss == Some(true) && previous.is_rss != Some(true))
}

/// Inputs of [`reconcile_fetched_subscription_entries`] beyond the
/// entry lists.
#[derive(Debug, Clone, Copy)]
pub struct ReconcileOptions<'a> {
    /// `true` for posts (`postId`/`publishedTime`), `false` for videos.
    pub post: bool,
    /// When the channel was last fetched successfully, in milliseconds;
    /// `None` or `NaN` when unknown.
    pub previous_fetch_time: Option<f64>,
    /// IDs history counts as watched.
    pub watched_ids: &'a [&'a str],
    /// Stands in for `Date.now()`.
    pub now: f64,
}

/// Keeps previously-new entries marked and marks unwatched leading
/// entries which were plausibly published since the previous successful
/// channel fetch. Missing caches, old reordered entries, and responses
/// without overlap are not presented as newly published. Publication
/// dates of entries which were already cached are kept, so that
/// refetching a channel doesn't reorder the feed.
pub fn reconcile_fetched_subscription_entries(
    entries: &[SubscriptionEntry],
    previous_entries: Option<&[SubscriptionEntry]>,
    options: ReconcileOptions<'_>,
) -> Vec<SubscriptionEntry> {
    let previous_by_id: Option<Vec<(&str, &SubscriptionEntry)>> =
        previous_entries.map(|previous| {
            let mut by_id: Vec<(&str, &SubscriptionEntry)> = Vec::new();
            for entry in previous {
                if let Some(id) = entry.id.as_deref() {
                    match by_id.iter_mut().find(|(known, _)| *known == id) {
                        Some(slot) => slot.1 = entry,
                        None => by_id.push((id, entry)),
                    }
                }
            }
            by_id
        });
    let first_previously_fetched_index = match &previous_by_id {
        Some(by_id) if !by_id.is_empty() => entries
            .iter()
            .position(|entry| {
                entry
                    .id
                    .as_deref()
                    .is_some_and(|id| by_id.iter().any(|(known, _)| *known == id))
            })
            .map(|index| index as isize)
            .unwrap_or(-1),
        _ => -1,
    };
    let previous_fetch_time = options.previous_fetch_time.unwrap_or(f64::NAN);
    // The entries a separate profile's feeds show, whose state is that
    // profile's. The history tells only whether that profile watched an entry.
    let scope = previous_entries.and_then(|previous| {
        previous
            .iter()
            .find_map(|entry| entry.subscription_feed_scope.clone())
    });

    entries
        .iter()
        .enumerate()
        .map(|(index, entry)| {
            let published_time = entry.published.or(entry.published_time);
            let is_plausibly_recent = previous_fetch_time.is_finite()
                && published_time.is_some_and(|published| {
                    published.is_finite()
                        && published >= previous_fetch_time - NEW_CONTENT_PUBLICATION_TOLERANCE_MS
                });
            let is_watched = !options.post
                && entry
                    .id
                    .as_deref()
                    .is_some_and(|id| options.watched_ids.contains(&id));
            let previous_entry = previous_by_id.as_ref().and_then(|by_id| {
                entry
                    .id
                    .as_deref()
                    .and_then(|id| by_id.iter().find(|(known, _)| *known == id))
                    .map(|(_, previous)| *previous)
            });
            let was_previously_new =
                previous_entry.is_some_and(|p| p.is_new_in_subscription_feed == Some(true));
            let became_public = !options.post
                && previous_entry.is_some_and(|p| p.is_members_only == Some(true))
                && entry.is_members_only == Some(false);
            let is_newly_fetched = first_previously_fetched_index > 0
                && (index as isize) < first_previously_fetched_index
                && is_plausibly_recent;
            let arrived_new = became_public || is_newly_fetched;

            let mut reconciled = entry.clone();
            reconciled.is_new_in_subscription_feed =
                Some(!is_watched && (was_previously_new || arrived_new));
            // Every profile sees what arrived as new, until it sees it.
            // Entries that never were new leave it out, like those cached
            // by earlier versions.
            let was_shared = if scope.is_none() {
                was_previously_new
            } else {
                previous_entry.is_some_and(|p| p.shared_new_in_subscription_feed == Some(true))
            };
            let previously_arrived = previous_entry
                .and_then(|p| p.arrived_new_in_subscription_feed)
                .unwrap_or(was_shared);
            reconciled.arrived_new_in_subscription_feed =
                (previously_arrived || arrived_new).then_some(true);
            if !became_public {
                if let Some(states) =
                    previous_entry.and_then(|p| p.separate_profile_feed_states.clone())
                {
                    reconciled.separate_profile_feed_states = Some(states);
                }
            }
            if let Some(scope) = &scope {
                reconciled.shared_new_in_subscription_feed = Some(was_shared || arrived_new);
                reconciled.subscription_feed_scope = Some(scope.clone());
            }

            if entry.is_upcoming == Some(true) || entry.premiere == Some(true) {
                let scheduled = get_upcoming_premiere_timestamp(entry);
                let previous_feed = previous_entry
                    .map(|p| subscription_feed_published_timestamp(p, None))
                    .unwrap_or(None);
                let fetched_feed = subscription_feed_published_timestamp(entry, None);
                // Some backends expose the scheduled start as both
                // publication fields. That is not an announcement date, so
                // use first-seen time instead.
                reconciled.subscription_feed_published = [fetched_feed, previous_feed]
                    .into_iter()
                    .flatten()
                    .find(|timestamp| Some(*timestamp) != scheduled)
                    .or_else(|| {
                        Some(if previous_fetch_time.is_finite() {
                            previous_fetch_time
                        } else {
                            options.now
                        })
                    });
            }

            // A public release replaces the members-only upload date.
            if let Some(previous) = previous_entry {
                if !became_public && keep_previous_publication_date(entry, previous, options.post) {
                    if options.post {
                        reconciled.published_time = previous.published_time;
                    } else {
                        reconciled.published = previous.published;
                    }
                }
            }

            if entry.is_invidious_publication_date_fallback == Some(true)
                && previous_entry
                    .is_some_and(|p| p.is_invidious_publication_date_enriched == Some(true))
            {
                let previous = previous_entry.unwrap();
                reconciled.published_text = previous.published_text.clone();
                reconciled.view_count = previous.view_count;
                reconciled.view_count_text = previous.view_count_text.clone();
                reconciled.is_invidious_publication_date_enriched = Some(true);
                reconciled.is_invidious_publication_date_fallback = None;
            }

            reconciled
        })
        .collect()
}

/// Channel pages return raw entries without New-feed state, while
/// subscription refreshes reconcile that state before updating the
/// cache. Reconcile only the raw entries so opening a channel cannot
/// clear previously-new items.
pub fn ensure_subscription_feed_entry_state(
    entries: &[SubscriptionEntry],
    previous_entries: Option<&[SubscriptionEntry]>,
    options: ReconcileOptions<'_>,
) -> Vec<SubscriptionEntry> {
    if entries
        .iter()
        .all(|entry| entry.is_new_in_subscription_feed.is_some())
    {
        return entries.to_vec();
    }
    reconcile_fetched_subscription_entries(entries, previous_entries, options)
}

/// Video IDs the RSS premiere lookup has already resolved as "not a
/// premiere", recovered from the caches the subscription refresh
/// persists. Only a `false` verdict is reusable. `caches` holds each
/// channel cache's videos, flattened by the caller.
pub fn collect_resolved_non_premiere_video_ids(caches: &[Vec<SubscriptionEntry>]) -> Vec<String> {
    let mut video_ids: Vec<String> = Vec::new();
    for cache in caches {
        for video in cache {
            if video.is_upcoming == Some(false) {
                if let Some(id) = &video.id {
                    if !video_ids.contains(id) {
                        video_ids.push(id.clone());
                    }
                }
            }
        }
    }
    video_ids
}

/// The outcome of an RSS premiere lookup.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct RssPremiereVerdict {
    pub failed: bool,
    pub is_upcoming: bool,
    pub is_live: bool,
    pub is_premiere: Option<bool>,
    pub premiere_date_ms: Option<f64>,
}

/// Applies the outcome of an RSS premiere lookup to an entry. A failed
/// lookup deliberately leaves no verdict behind, so the next refresh
/// looks it up again.
pub fn apply_rss_premiere_verdict(
    entry: &SubscriptionEntry,
    verdict: RssPremiereVerdict,
) -> SubscriptionEntry {
    if verdict.failed {
        return entry.clone();
    }
    if !verdict.is_upcoming {
        let mut updated = entry.clone();
        updated.is_upcoming = Some(false);
        if verdict.is_live {
            updated.live_now = Some(true);
        }
        return updated;
    }
    let mut enriched = entry.clone();
    enriched.is_upcoming = Some(true);
    enriched.subscription_feed_published =
        subscription_feed_published_timestamp(entry, entry.published);
    if verdict.is_premiere.is_some() {
        enriched.is_premiere = verdict.is_premiere;
    }
    if let Some(premiere_date) = verdict.premiere_date_ms {
        enriched.premiere_date_ms = Some(premiere_date);
        enriched.published = Some(premiere_date);
    }
    enriched
}

/// Collaborations come from an extra request that only foreground video
/// refreshes make, so cache writes without them keep the cached ones.
/// Without the setting, they are dropped.
pub fn keep_cached_subscription_collaborations(
    videos: &[SubscriptionEntry],
    previous_videos: Option<&[SubscriptionEntry]>,
    include: bool,
    fetched: bool,
) -> Vec<SubscriptionEntry> {
    if !include {
        return if videos
            .iter()
            .any(|video| video.is_collaboration == Some(true))
        {
            videos
                .iter()
                .filter(|video| video.is_collaboration != Some(true))
                .cloned()
                .collect()
        } else {
            videos.to_vec()
        };
    }
    let previous = match previous_videos {
        Some(previous)
            if !fetched
                && previous
                    .iter()
                    .any(|video| video.is_collaboration == Some(true)) =>
        {
            previous
        }
        _ => return videos.to_vec(),
    };
    let mut kept = videos.to_vec();
    for video in previous {
        if video.is_collaboration == Some(true)
            && !videos.iter().any(|current| current.id == video.id)
        {
            kept.push(video.clone());
        }
    }
    kept
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id: &str) -> SubscriptionEntry {
        SubscriptionEntry::new(id)
    }

    #[test]
    fn premiere_timestamp_prefers_date_over_seconds() {
        let mut video = entry("a");
        assert_eq!(get_upcoming_premiere_timestamp(&video), None);
        video.premiere_timestamp = Some(1_700_000_000.0);
        assert_eq!(
            get_upcoming_premiere_timestamp(&video),
            Some(1_700_000_000_000.0)
        );
        video.premiere_date_ms = Some(5.0);
        assert_eq!(get_upcoming_premiere_timestamp(&video), Some(5.0));
        // An unparseable date blocks the seconds fallback.
        video.premiere_date_ms = Some(f64::NAN);
        assert_eq!(get_upcoming_premiere_timestamp(&video), None);
        video.premiere_date_ms = None;
        video.premiere_timestamp = Some(f64::INFINITY);
        assert_eq!(get_upcoming_premiere_timestamp(&video), None);
    }

    #[test]
    fn premiere_goes_live_at_its_time() {
        let mut video = entry("a");
        video.premiere_date_ms = Some(100.0);
        video.is_upcoming = Some(true);
        assert_eq!(update_upcoming_premiere_state(&video, 99.0), video);
        let live = update_upcoming_premiere_state(&video, 100.0);
        assert_eq!(live.is_upcoming, Some(false));
        assert_eq!(live.premiere, Some(false));
        assert_eq!(live.live_now, Some(true));
        // Older caches carry only the date, with no flags at all.
        let mut dateless_flags = entry("b");
        dateless_flags.premiere_date_ms = Some(100.0);
        assert_eq!(
            update_upcoming_premiere_state(&dateless_flags, 100.0).live_now,
            Some(true)
        );
        // An explicit false flag means it was already resolved.
        dateless_flags.is_upcoming = Some(false);
        assert_eq!(
            update_upcoming_premiere_state(&dateless_flags, 100.0),
            dateless_flags
        );
    }

    #[test]
    fn sort_timestamp_uses_announcement_for_upcoming() {
        let mut video = entry("a");
        video.published = Some(900.0);
        video.subscription_feed_published = Some(100.0);
        video.premiere_timestamp = Some(2.0); // scheduled at 2000
        assert_eq!(
            get_subscription_video_sort_timestamp(&video, false, 1000.0),
            Some(100.0)
        );
        assert_eq!(
            get_subscription_video_sort_timestamp(&video, true, 1000.0),
            Some(900.0)
        );
        // Once the premiere time passes it is no longer upcoming.
        assert_eq!(
            get_subscription_video_sort_timestamp(&video, false, 3000.0),
            Some(900.0)
        );
        video.subscription_feed_published = Some(f64::NAN);
        assert_eq!(
            get_subscription_video_sort_timestamp(&video, false, 1000.0),
            Some(900.0)
        );
    }

    #[test]
    fn ensure_feed_published_fills_only_upcoming_gaps() {
        let mut video = entry("a");
        video.is_upcoming = Some(true);
        assert_eq!(
            ensure_upcoming_subscription_feed_published(&video, 50.0, 0.0)
                .subscription_feed_published,
            Some(50.0)
        );
        video.subscription_feed_published = Some(10.0);
        assert_eq!(
            ensure_upcoming_subscription_feed_published(&video, 50.0, 0.0)
                .subscription_feed_published,
            Some(10.0)
        );
        video.subscription_feed_published = None;
        video.is_upcoming = Some(false);
        assert_eq!(
            ensure_upcoming_subscription_feed_published(&video, 50.0, 0.0)
                .subscription_feed_published,
            None
        );
        video.is_upcoming = Some(true);
        assert_eq!(
            ensure_upcoming_subscription_feed_published(&video, f64::NAN, 0.0)
                .subscription_feed_published,
            None
        );
    }

    #[test]
    fn rss_dates_and_thumbnails_merge_by_id() {
        let mut upcoming = entry("a");
        upcoming.premiere = Some(true);
        let plain = entry("b");
        let merged = merge_upcoming_subscription_feed_published(
            &[upcoming, plain],
            &[
                (Some("a"), Some(1.0)),
                (Some("a"), Some(2.0)),
                (Some("b"), Some(3.0)),
                (None, Some(4.0)),
                (Some("c"), Some(f64::NAN)),
            ],
        );
        assert_eq!(merged[0].subscription_feed_published, Some(2.0));
        assert_eq!(merged[1].subscription_feed_published, None);

        let merged = merge_subscription_short_thumbnails(
            &[entry("a"), entry("b")],
            &[
                (Some("a"), Some("thumb")),
                (Some("b"), Some("")),
                (Some(""), Some("x")),
            ],
        );
        assert_eq!(merged[0].thumbnail_url.as_deref(), Some("thumb"));
        assert_eq!(merged[1].thumbnail_url, None);
    }

    fn options<'a>(watched: &'a [&'a str]) -> ReconcileOptions<'a> {
        ReconcileOptions {
            post: false,
            previous_fetch_time: Some(10_000_000.0),
            watched_ids: watched,
            now: 20_000_000.0,
        }
    }

    #[test]
    fn reconcile_marks_only_plausible_leading_entries_new() {
        let mut previous = entry("old");
        previous.published = Some(1_000.0);
        let mut fresh = entry("fresh");
        fresh.published = Some(10_000_000.0);
        let mut old_again = entry("old");
        old_again.published = Some(9_000_000.0); // drifted scraped date
        let result = reconcile_fetched_subscription_entries(
            &[fresh, old_again],
            Some(&[previous]),
            options(&[]),
        );
        assert_eq!(result[0].is_new_in_subscription_feed, Some(true));
        assert_eq!(result[0].arrived_new_in_subscription_feed, Some(true));
        assert_eq!(result[1].is_new_in_subscription_feed, Some(false));
        assert_eq!(result[1].arrived_new_in_subscription_feed, None);
        // The cached publication date is kept against drift.
        assert_eq!(result[1].published, Some(1_000.0));
    }

    #[test]
    fn reconcile_without_overlap_or_cache_marks_nothing_new() {
        let mut fresh = entry("fresh");
        fresh.published = Some(10_000_000.0);
        let result = reconcile_fetched_subscription_entries(&[fresh.clone()], None, options(&[]));
        assert_eq!(result[0].is_new_in_subscription_feed, Some(false));
        // Overlap at index 0: nothing leads it, so nothing is new.
        let result =
            reconcile_fetched_subscription_entries(&[fresh.clone()], Some(&[fresh]), options(&[]));
        assert_eq!(result[0].is_new_in_subscription_feed, Some(false));
        // Too old to be plausible, even leading the overlap.
        let mut stale = entry("stale");
        stale.published = Some(0.0);
        let mut known = entry("known");
        known.published = Some(0.0);
        let result = reconcile_fetched_subscription_entries(
            &[stale, known.clone()],
            Some(&[known]),
            options(&[]),
        );
        assert_eq!(result[0].is_new_in_subscription_feed, Some(false));
    }

    #[test]
    fn reconcile_watched_and_members_only_transitions() {
        let mut previous = entry("a");
        previous.is_new_in_subscription_feed = Some(true);
        previous.is_members_only = Some(true);
        previous.published = Some(1.0);
        let mut current = entry("a");
        current.is_members_only = Some(false);
        current.published = Some(5_000_000.0);
        // Became public: new again, and the public date replaces the old.
        let result = reconcile_fetched_subscription_entries(
            &[current.clone()],
            Some(&[previous.clone()]),
            options(&[]),
        );
        assert_eq!(result[0].is_new_in_subscription_feed, Some(true));
        assert_eq!(result[0].published, Some(5_000_000.0));
        // Watched entries lose the new mark.
        let result =
            reconcile_fetched_subscription_entries(&[current], Some(&[previous]), options(&["a"]));
        assert_eq!(result[0].is_new_in_subscription_feed, Some(false));
        assert_eq!(result[0].arrived_new_in_subscription_feed, Some(true));
    }

    #[test]
    fn reconcile_upcoming_feed_position_skips_scheduled_time() {
        let mut current = entry("a");
        current.is_upcoming = Some(true);
        current.premiere_timestamp = Some(30.0); // scheduled at 30000
        current.subscription_feed_published = Some(30_000.0);
        let result = reconcile_fetched_subscription_entries(&[current], None, options(&[]));
        // Falls back to the previous fetch time, not the scheduled start.
        assert_eq!(result[0].subscription_feed_published, Some(10_000_000.0));
    }

    #[test]
    fn reconcile_scope_and_enriched_fallback_carry_over() {
        let mut previous = entry("a");
        previous.subscription_feed_scope = Some("profile-1".to_string());
        previous.shared_new_in_subscription_feed = Some(true);
        previous.is_invidious_publication_date_enriched = Some(true);
        previous.published_text = Some("3 days ago".to_string());
        previous.view_count = Some(12.0);
        let mut current = entry("a");
        current.is_invidious_publication_date_fallback = Some(true);
        let result =
            reconcile_fetched_subscription_entries(&[current], Some(&[previous]), options(&[]));
        assert_eq!(
            result[0].subscription_feed_scope.as_deref(),
            Some("profile-1")
        );
        assert_eq!(result[0].shared_new_in_subscription_feed, Some(true));
        assert_eq!(result[0].published_text.as_deref(), Some("3 days ago"));
        assert_eq!(result[0].view_count, Some(12.0));
        assert_eq!(result[0].is_invidious_publication_date_enriched, Some(true));
        assert_eq!(result[0].is_invidious_publication_date_fallback, None);
    }

    #[test]
    fn ensure_state_skips_fully_marked_entries() {
        let mut marked = entry("a");
        marked.is_new_in_subscription_feed = Some(true);
        let result = ensure_subscription_feed_entry_state(&[marked.clone()], None, options(&[]));
        assert_eq!(result, vec![marked]);
        let raw = entry("b");
        let result = ensure_subscription_feed_entry_state(&[raw], None, options(&[]));
        assert_eq!(result[0].is_new_in_subscription_feed, Some(false));
    }

    #[test]
    fn resolved_non_premieres_collect_false_verdicts_only() {
        let mut resolved = entry("a");
        resolved.is_upcoming = Some(false);
        let mut upcoming = entry("b");
        upcoming.is_upcoming = Some(true);
        let unknown = entry("c");
        let ids = collect_resolved_non_premiere_video_ids(&[
            vec![resolved.clone(), upcoming],
            vec![resolved, unknown],
        ]);
        assert_eq!(ids, ["a"]);
    }

    #[test]
    fn rss_verdict_applies_or_leaves_no_trace() {
        let mut video = entry("a");
        video.published = Some(100.0);
        let failed = RssPremiereVerdict {
            failed: true,
            ..Default::default()
        };
        assert_eq!(apply_rss_premiere_verdict(&video, failed), video);
        let live = RssPremiereVerdict {
            is_live: true,
            ..Default::default()
        };
        let applied = apply_rss_premiere_verdict(&video, live);
        assert_eq!(applied.is_upcoming, Some(false));
        assert_eq!(applied.live_now, Some(true));
        let premiere = RssPremiereVerdict {
            is_upcoming: true,
            is_premiere: Some(true),
            premiere_date_ms: Some(500.0),
            ..Default::default()
        };
        let applied = apply_rss_premiere_verdict(&video, premiere);
        assert_eq!(applied.is_upcoming, Some(true));
        assert_eq!(applied.subscription_feed_published, Some(100.0));
        assert_eq!(applied.published, Some(500.0));
        assert_eq!(applied.premiere_date_ms, Some(500.0));
    }

    #[test]
    fn collaborations_follow_setting_and_fetch() {
        let mut collab = entry("c");
        collab.is_collaboration = Some(true);
        let plain = entry("a");
        // Setting off drops collaborations.
        assert_eq!(
            keep_cached_subscription_collaborations(
                &[plain.clone(), collab.clone()],
                None,
                false,
                false
            ),
            vec![plain.clone()]
        );
        // Cache write without a fetch keeps the cached collaboration.
        assert_eq!(
            keep_cached_subscription_collaborations(
                &[plain.clone()],
                Some(&[collab.clone()]),
                true,
                false
            ),
            vec![plain.clone(), collab.clone()]
        );
        // A foreground fetch is authoritative, and duplicates stay out.
        assert_eq!(
            keep_cached_subscription_collaborations(
                &[plain.clone()],
                Some(&[collab.clone()]),
                true,
                true
            ),
            vec![plain.clone()]
        );
        assert_eq!(
            keep_cached_subscription_collaborations(
                &[collab.clone()],
                Some(&[collab.clone()]),
                true,
                false
            ),
            vec![collab]
        );
    }
}

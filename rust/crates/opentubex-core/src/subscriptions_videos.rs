//! Port of `src/renderer/components/SubscriptionsVideos.vue` (pure logic only).
//!
//! Caller boundary: Vue reactivity, the store, timers, gestures, remote
//! refresh, and `getUpcomingPremiereTimestamp` /
//! `getSubscriptionsForFeed` stay with the caller. It supplies cache-entry
//! video counts, premiere timestamps, and store flags, then performs the
//! load action returned here.

/// `refresh-tab` prop passed to `SubscriptionsTabUi`.
pub const REFRESH_TAB: &str = "videos";
/// i18n key for the exposed refresh title.
pub const REFRESH_TITLE_KEY: &str = "Global.Videos";
/// `2 ** 31 - 1`, the largest delay `setTimeout` accepts without overflow.
pub const MAX_TIMEOUT_MS: i64 = (1 << 31) - 1;
/// Imported `MAX_INCREMENTAL_SUBSCRIPTION_FEED_ENTRIES`.
pub const MAX_INCREMENTAL_SUBSCRIPTION_FEED_ENTRIES: usize = 5000;

/// `isLargeCachedFeed`: true once the summed cached video counts pass the
/// incremental-entry limit. `None` mirrors a missing `videos` array.
pub fn is_large_cached_feed(video_counts: &[Option<usize>]) -> bool {
    let mut count = 0usize;
    for entry_count in video_counts {
        count += entry_count.unwrap_or(0);
        if count > MAX_INCREMENTAL_SUBSCRIPTION_FEED_ENTRIES {
            return true;
        }
    }
    false
}

/// `nextUpcomingPremiereTimestamp` over already-extracted timestamps.
/// `tab_presented` is `isTabPresented?.value`: only `Some(false)` hides it.
pub fn next_upcoming_premiere_timestamp(
    timestamps: &[Option<i64>],
    now: i64,
    tab_presented: Option<bool>,
    refresh_or_import_active: bool,
    last_refresh_timestamp: Option<i64>,
    cache_entry_count: usize,
) -> Option<i64> {
    if tab_presented == Some(false) || refresh_or_import_active {
        return None;
    }
    // JS `!refreshTimestamp`: null and 0 both count as absent.
    if last_refresh_timestamp.unwrap_or(0) == 0 && cache_entry_count == 0 {
        return None;
    }
    timestamps
        .iter()
        .filter_map(|timestamp| *timestamp)
        .filter(|timestamp| *timestamp > now)
        .min()
}

/// Delay `scheduleNextPremiereUpdate` passes to `setTimeout`.
pub fn premiere_update_delay_ms(timestamp: i64, now: i64) -> i64 {
    (timestamp - now).clamp(0, MAX_TIMEOUT_MS)
}

/// Whether `loadVideosFromCacheForAllActiveProfileChannels` must invalidate
/// the processed feed before reading it.
pub fn subscription_videos_feed_is_stale(
    processed_at: i64,
    next_premiere_timestamp: Option<i64>,
    now: i64,
) -> bool {
    processed_at > now || next_premiere_timestamp.is_some_and(|next| next <= now)
}

/// What a load entry point should do next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VideosLoadAction {
    /// Load from remote (automatic, so recently fetched channels are left out).
    LoadRemoteAutomatic,
    /// Show the cache; `attempted_fetch` is the value to assign first.
    ShowCache { attempted_fetch: bool },
    /// Cache is not ready yet; do nothing and wait for the watcher.
    WaitForCache,
}

/// `loadVideosFromRemoteFirstPerWindowSometimes` decision, before its
/// cache fallback runs through [`load_videos_from_cache_sometimes`].
pub fn first_per_window_load_action(
    fetch_subscriptions_automatically: bool,
    first_auto_fetch_already_run: bool,
) -> Option<VideosLoadAction> {
    if fetch_subscriptions_automatically && !first_auto_fetch_already_run {
        Some(VideosLoadAction::LoadRemoteAutomatic)
    } else {
        None
    }
}

/// `loadVideosFromCacheSometimes` decision.
pub fn load_videos_from_cache_sometimes(
    subscription_cache_ready: bool,
    cache_for_all_active_channels_present: bool,
    fetch_subscriptions_automatically: bool,
) -> VideosLoadAction {
    if !subscription_cache_ready {
        VideosLoadAction::WaitForCache
    } else if cache_for_all_active_channels_present {
        VideosLoadAction::ShowCache {
            attempted_fetch: true,
        }
    } else if fetch_subscriptions_automatically {
        VideosLoadAction::LoadRemoteAutomatic
    } else {
        VideosLoadAction::ShowCache {
            attempted_fetch: false,
        }
    }
}

/// Watcher key over channel ids, so name/thumbnail changes do not refire it.
pub fn channel_ids_key(channel_ids: &[&str]) -> String {
    channel_ids.join(",")
}

/// Whether the partial-cache watcher reloads the full cache.
pub fn should_reload_after_partial_cache(
    partial: bool,
    was_partial: bool,
    remote_refresh_running: bool,
    subscription_cache_ready: bool,
) -> bool {
    !partial && was_partial && !remote_refresh_running && subscription_cache_ready
}

/// Whether the cache-ready watcher reloads, given the remote state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CacheReadyAction {
    LoadFromCacheSometimes,
    LoadFromCache,
    DoNothing,
}

/// Branch taken when `subscriptionCacheReady` first becomes true.
pub fn cache_ready_action(
    already_loaded_remotely: bool,
    remote_refresh_running: bool,
) -> CacheReadyAction {
    if !already_loaded_remotely {
        CacheReadyAction::LoadFromCacheSometimes
    } else if !remote_refresh_running {
        CacheReadyAction::LoadFromCache
    } else {
        CacheReadyAction::DoNothing
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn large_feed_trips_only_past_the_limit() {
        assert!(!is_large_cached_feed(&[Some(5000), None]));
        assert!(is_large_cached_feed(&[Some(4999), Some(2), Some(9999)]));
        assert!(!is_large_cached_feed(&[]));
    }

    #[test]
    fn next_premiere_is_the_soonest_future_one() {
        let stamps = [None, Some(50), Some(300), Some(200)];
        assert_eq!(
            next_upcoming_premiere_timestamp(&stamps, 100, None, false, Some(1), 1),
            Some(200)
        );
        assert_eq!(
            next_upcoming_premiere_timestamp(&stamps, 100, Some(false), false, Some(1), 1),
            None
        );
        assert_eq!(
            next_upcoming_premiere_timestamp(&stamps, 100, None, true, Some(1), 1),
            None
        );
        assert_eq!(
            next_upcoming_premiere_timestamp(&stamps, 100, None, false, None, 0),
            None
        );
        assert_eq!(
            next_upcoming_premiere_timestamp(&stamps, 100, None, false, Some(0), 2),
            Some(200)
        );
    }

    #[test]
    fn premiere_delay_clamps_to_timeout_range() {
        assert_eq!(premiere_update_delay_ms(150, 100), 50);
        assert_eq!(premiere_update_delay_ms(50, 100), 0);
        assert_eq!(premiere_update_delay_ms(i64::MAX / 2, 0), MAX_TIMEOUT_MS);
    }

    #[test]
    fn stale_feed_checks() {
        assert!(subscription_videos_feed_is_stale(101, None, 100));
        assert!(subscription_videos_feed_is_stale(90, Some(100), 100));
        assert!(!subscription_videos_feed_is_stale(90, Some(101), 100));
        assert!(!subscription_videos_feed_is_stale(100, None, 100));
    }

    #[test]
    fn load_decisions() {
        assert_eq!(
            first_per_window_load_action(true, false),
            Some(VideosLoadAction::LoadRemoteAutomatic)
        );
        assert_eq!(first_per_window_load_action(true, true), None);
        assert_eq!(first_per_window_load_action(false, false), None);
        assert_eq!(
            load_videos_from_cache_sometimes(false, true, true),
            VideosLoadAction::WaitForCache
        );
        assert_eq!(
            load_videos_from_cache_sometimes(true, true, false),
            VideosLoadAction::ShowCache {
                attempted_fetch: true
            }
        );
        assert_eq!(
            load_videos_from_cache_sometimes(true, false, true),
            VideosLoadAction::LoadRemoteAutomatic
        );
        assert_eq!(
            load_videos_from_cache_sometimes(true, false, false),
            VideosLoadAction::ShowCache {
                attempted_fetch: false
            }
        );
    }

    #[test]
    fn keys_and_watchers() {
        assert_eq!(channel_ids_key(&["a", "b"]), "a,b");
        assert!(should_reload_after_partial_cache(false, true, false, true));
        assert!(!should_reload_after_partial_cache(true, true, false, true));
        assert!(!should_reload_after_partial_cache(false, true, true, true));
        assert_eq!(
            cache_ready_action(false, true),
            CacheReadyAction::LoadFromCacheSometimes
        );
        assert_eq!(
            cache_ready_action(true, false),
            CacheReadyAction::LoadFromCache
        );
        assert_eq!(cache_ready_action(true, true), CacheReadyAction::DoNothing);
    }
}

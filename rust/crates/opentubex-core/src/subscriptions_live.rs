//! Pure load/scheduling decisions of `SubscriptionsLive.vue`
//! (`src/renderer/components/SubscriptionsLive.vue`), the live
//! subscriptions tab.
//!
//! Caller boundary: Vue lifecycle/watchers, the store, cache and
//! remote refresh, timers, page gestures, and video-list processing
//! stay with the caller. No JS unit test exists, so tests follow
//! the source rules. Preserved quirks: auto-fetch runs once per
//! window, the scheduled-start timer clamps to the maximum
//! `setTimeout` delay, and a refresh ending during a tab swipe is
//! deferred by the caller.

/// Largest `setTimeout` delay: `2 ** 31 - 1` ms.
pub const MAX_TIMEOUT_MS: i64 = 2_147_483_647;
/// Feed identifier this tab refreshes.
pub const FEED: &str = "live";

/// Earliest upcoming premiere/start timestamp strictly after now,
/// used to move started streams out of their announcement slot.
pub fn next_scheduled_start(timestamps: &[i64], now_ms: i64) -> Option<i64> {
    timestamps.iter().copied().filter(|ts| *ts > now_ms).min()
}

/// Timer delay for the next scheduled start, clamped to
/// `[0, MAX_TIMEOUT_MS]`. `None` when inactive or nothing is
/// scheduled (a refresh can finish after the tab was hidden).
pub fn scheduled_start_delay(
    is_active: bool,
    next_start_ms: Option<i64>,
    now_ms: i64,
) -> Option<i64> {
    if !is_active {
        return None;
    }
    next_start_ms.map(|start| (start - now_ms).clamp(0, MAX_TIMEOUT_MS))
}

/// What loading from cache-or-remote should do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoadAction {
    /// Cache not ready: cannot load reliably yet.
    WaitForCache,
    LoadFromCache,
    LoadFromRemoteAutomatic,
}

/// `loadVideosFromCacheSometimes`: full cache wins, then automatic
/// remote fetch, else whatever cache the profile has.
pub fn load_sometimes(
    cache_ready: bool,
    cache_present_for_all_channels: bool,
    fetch_automatically: bool,
) -> LoadAction {
    if !cache_ready {
        LoadAction::WaitForCache
    } else if cache_present_for_all_channels {
        LoadAction::LoadFromCache
    } else if fetch_automatically {
        LoadAction::LoadFromRemoteAutomatic
    } else {
        LoadAction::LoadFromCache
    }
}

/// Whether the attempted-fetch flag is set by `load_sometimes`:
/// true with a full cache or a remote load, false when auto-fetch
/// is off and partial cache shows. Unchanged while waiting.
pub fn attempted_fetch(action: LoadAction, cache_present_for_all_channels: bool) -> Option<bool> {
    match action {
        LoadAction::WaitForCache => None,
        LoadAction::LoadFromRemoteAutomatic => Some(true),
        // Full cache counts as attempted; partial cache shown
        // because auto-fetch is off does not.
        LoadAction::LoadFromCache => Some(cache_present_for_all_channels),
    }
}

/// First load per window: remote only when auto-fetch is on and it
/// has not already run this window.
pub fn first_load_is_remote(fetch_automatically: bool, already_ran_this_window: bool) -> bool {
    fetch_automatically && !already_ran_this_window
}

/// When the cache becomes ready after startup: reload from cache
/// unless already loaded remotely; if the automatic refresh ended
/// before the cache loaded, load the cache it missed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CacheReadyAction {
    LoadSometimes,
    LoadFromCache,
    Nothing,
}

pub fn on_cache_ready(
    already_loaded_remotely: bool,
    remote_refresh_running: bool,
) -> CacheReadyAction {
    if !already_loaded_remotely {
        CacheReadyAction::LoadSometimes
    } else if !remote_refresh_running {
        CacheReadyAction::LoadFromCache
    } else {
        CacheReadyAction::Nothing
    }
}

/// Startup shows a trimmed cache first; reload the whole cache once
/// it replaces the partial one, unless a refresh is running.
pub fn on_partial_cache_replaced(
    partial: bool,
    was_partial: bool,
    remote_refresh_running: bool,
    cache_ready: bool,
) -> bool {
    !partial && was_partial && !remote_refresh_running && cache_ready
}

/// Cache entries for the active channels, in channel order,
/// skipping channels without an entry.
pub fn cache_entries_for_channels<'a, T>(
    channel_ids: &[&str],
    lookup: impl Fn(&str) -> Option<&'a T>,
) -> Vec<&'a T> {
    channel_ids.iter().filter_map(|id| lookup(id)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn next_start_is_earliest_future() {
        assert_eq!(next_scheduled_start(&[100, 300, 200], 150), Some(200));
        assert_eq!(next_scheduled_start(&[100, 150], 150), None);
        assert_eq!(next_scheduled_start(&[], 0), None);
    }

    #[test]
    fn timer_delay_clamps_and_respects_active() {
        assert_eq!(scheduled_start_delay(true, Some(5_000), 1_000), Some(4_000));
        assert_eq!(scheduled_start_delay(true, Some(500), 1_000), Some(0));
        assert_eq!(
            scheduled_start_delay(true, Some(i64::MAX / 2), 0),
            Some(MAX_TIMEOUT_MS)
        );
        assert_eq!(scheduled_start_delay(false, Some(5_000), 1_000), None);
        assert_eq!(scheduled_start_delay(true, None, 1_000), None);
    }

    #[test]
    fn load_decisions() {
        assert_eq!(load_sometimes(false, true, true), LoadAction::WaitForCache);
        assert_eq!(load_sometimes(true, true, false), LoadAction::LoadFromCache);
        assert_eq!(
            load_sometimes(true, false, true),
            LoadAction::LoadFromRemoteAutomatic
        );
        assert_eq!(
            load_sometimes(true, false, false),
            LoadAction::LoadFromCache
        );
        assert_eq!(attempted_fetch(LoadAction::WaitForCache, true), None);
        assert!(first_load_is_remote(true, false));
        assert!(!first_load_is_remote(true, true));
        assert!(!first_load_is_remote(false, false));
    }

    #[test]
    fn cache_ready_and_partial_replacement() {
        assert_eq!(on_cache_ready(false, true), CacheReadyAction::LoadSometimes);
        assert_eq!(on_cache_ready(true, false), CacheReadyAction::LoadFromCache);
        assert_eq!(on_cache_ready(true, true), CacheReadyAction::Nothing);
        assert!(on_partial_cache_replaced(false, true, false, true));
        assert!(!on_partial_cache_replaced(true, true, false, true));
        assert!(!on_partial_cache_replaced(false, true, true, true));
    }

    #[test]
    fn entries_skip_missing_channels() {
        let entries = cache_entries_for_channels(&["a", "b", "c"], |id| match id {
            "a" => Some(&1),
            "c" => Some(&3),
            _ => None,
        });
        assert_eq!(entries, vec![&1, &3]);
    }
}

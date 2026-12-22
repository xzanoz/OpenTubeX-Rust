//! Port of the pure decisions in
//! `src/renderer/components/SubscriptionsShorts.vue`: the Shorts
//! subscriptions tab, loading from the cache or remotely.
//!
//! Caller boundary: Vue rendering and watchers, the store, the cache
//! itself, fetching and processing videos, page gestures, and the tab
//! UI stay with the caller; this module decides which load each state
//! triggers. There is no JavaScript unit test for this component, so
//! the tests below follow its rules. Preserved quirks: the automatic
//! fetch runs once per window, a refresh that ends during a tab swipe
//! must not stall it, startup shows the trimmed cache until the whole
//! one replaces it, and whatever is cached shows right away while a
//! remote refresh replaces it channel by channel.

/// The feed this tab loads.
pub const FEED: &str = "shorts";
/// Refresh tab name handed to the tab UI.
pub const REFRESH_TAB: &str = "shorts";
/// Store commit marking the first automatic fetch as run.
pub const FIRST_AUTO_FETCH_COMMIT: &str = "setSubscriptionForShortsFirstAutoFetchRun";

/// Which load a state triggers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Load {
    /// Load the cached videos for all active profile channels.
    FromCache,
    /// Fetch remotely, automatically (leaving out channels fetched
    /// moments ago).
    FromRemoteAutomatic,
    /// Show the available cache, marking the fetch not attempted.
    FromCacheNotAttempted,
    /// Nothing yet: the cache cannot be read reliably.
    Wait,
}

/// The first load when the tab mounts: fetch automatically only when
/// automatic fetching is on and it has not run this window yet,
/// otherwise fall through to the cache rules.
pub fn first_load(
    fetch_automatically: bool,
    first_auto_fetch_run: bool,
    cache_ready: bool,
    cache_present_for_all: bool,
) -> Load {
    if fetch_automatically && !first_auto_fetch_run {
        Load::FromRemoteAutomatic
    } else {
        load_from_cache_sometimes(cache_ready, cache_present_for_all, fetch_automatically)
    }
}

/// Loading from the cache sometimes: wait until it is ready, show it
/// when every channel is cached, fetch when automatic fetching is on,
/// and otherwise show what cache there is without an attempt.
pub fn load_from_cache_sometimes(
    cache_ready: bool,
    cache_present_for_all: bool,
    fetch_automatically: bool,
) -> Load {
    if !cache_ready {
        Load::Wait
    } else if cache_present_for_all {
        Load::FromCache
    } else if fetch_automatically {
        Load::FromRemoteAutomatic
    } else {
        Load::FromCacheNotAttempted
    }
}

/// What the cache becoming ready triggers, when it was not ready at
/// setup: the cache rules if nothing loaded remotely yet, a plain
/// cache load if the automatic refresh already ended, else nothing.
pub fn on_cache_ready(
    already_loaded_remotely: bool,
    remote_refresh_running: bool,
    cache_present_for_all: bool,
    fetch_automatically: bool,
) -> Option<Load> {
    if !already_loaded_remotely {
        Some(load_from_cache_sometimes(
            true,
            cache_present_for_all,
            fetch_automatically,
        ))
    } else if !remote_refresh_running {
        Some(Load::FromCache)
    } else {
        None
    }
}

/// Whether the whole cache replaces the trimmed startup cache: it
/// stopped being partial, no remote refresh is running, and the cache
/// is ready.
pub fn reloads_on_cache_completed(
    partial: bool,
    was_partial: bool,
    remote_refresh_running: bool,
    cache_ready: bool,
) -> bool {
    !partial && was_partial && !remote_refresh_running && cache_ready
}

/// Whether a refresh timestamp change reloads from the cache, after
/// page gestures so a tab swipe is not stalled.
pub fn reloads_on_refresh(cache_ready: bool) -> bool {
    cache_ready
}

/// Whether a channel update reloads from the cache, showing channels
/// fetched so far instead of waiting for the whole refresh.
pub fn reloads_on_channel_update(cache_ready: bool) -> bool {
    cache_ready
}

/// The cache entries for the active channels, in channel order,
/// skipping channels with no entry. `None` stands for a missing or
/// null entry.
pub fn cache_entries<'a, T: ?Sized>(entries: &[Option<&'a T>]) -> Vec<&'a T> {
    entries.iter().filter_map(|entry| *entry).collect()
}

/// All cached videos flattened in entry order; an entry without
/// videos contributes none. Processing them stays with the caller.
pub fn cached_videos<'a, T>(entries: &[Option<&'a [T]>]) -> Vec<&'a T> {
    entries
        .iter()
        .filter_map(|entry| *entry)
        .flat_map(|videos| videos.iter())
        .collect()
}

/// The watch key for the active subscription list: channel ids joined,
/// so name and thumbnail updates do not retrigger a load. A change
/// clears the last success timestamp and shows loading again.
pub fn channel_ids_key(ids: &[&str]) -> String {
    ids.join(",")
}

/// Whether cached videos show immediately when a remote refresh
/// starts: the cache is ready and holds something.
pub fn shows_cache_before_remote(cache_ready: bool, cache_entry_count: usize) -> bool {
    cache_ready && cache_entry_count > 0
}

/// What a finished remote refresh does: reload from the cache after
/// page gestures and record the success timestamp when it refreshed,
/// reload at once when it was cancelled or failed but the cache is
/// ready, and clear loading either way.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RemoteFinish {
    pub reload_after_gestures: bool,
    pub records_success: bool,
    pub reload_now: bool,
}

pub fn remote_finish(refreshed: bool, cache_ready: bool) -> RemoteFinish {
    RemoteFinish {
        reload_after_gestures: refreshed,
        records_success: refreshed,
        reload_now: !refreshed && cache_ready,
    }
}

/// Whether the tab reports new content: only what the tab UI says.
pub fn has_new_content(tab_ui_has_new: Option<bool>) -> bool {
    tab_ui_has_new == Some(true)
}

/// Whether items render with the custom Shorts player.
pub fn youtube_style_shorts(use_custom_shorts_player: bool) -> bool {
    use_custom_shorts_player
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_load_fetches_once_per_window() {
        assert_eq!(
            first_load(true, false, false, false),
            Load::FromRemoteAutomatic
        );
        assert_eq!(first_load(true, true, true, true), Load::FromCache);
        assert_eq!(
            first_load(false, false, true, false),
            Load::FromCacheNotAttempted
        );
        assert_eq!(first_load(false, false, false, false), Load::Wait);
    }

    #[test]
    fn cache_sometimes_branches() {
        assert_eq!(load_from_cache_sometimes(false, true, true), Load::Wait);
        assert_eq!(
            load_from_cache_sometimes(true, true, false),
            Load::FromCache
        );
        assert_eq!(
            load_from_cache_sometimes(true, false, true),
            Load::FromRemoteAutomatic
        );
        assert_eq!(
            load_from_cache_sometimes(true, false, false),
            Load::FromCacheNotAttempted
        );
    }

    #[test]
    fn cache_ready_and_completion_watchers() {
        assert_eq!(
            on_cache_ready(false, false, true, false),
            Some(Load::FromCache)
        );
        assert_eq!(
            on_cache_ready(true, false, false, false),
            Some(Load::FromCache)
        );
        assert_eq!(on_cache_ready(true, true, true, true), None);
        assert!(reloads_on_cache_completed(false, true, false, true));
        assert!(!reloads_on_cache_completed(true, true, false, true));
        assert!(!reloads_on_cache_completed(false, false, false, true));
        assert!(!reloads_on_cache_completed(false, true, true, true));
        assert!(!reloads_on_cache_completed(false, true, false, false));
        assert!(reloads_on_refresh(true));
        assert!(!reloads_on_channel_update(false));
    }

    #[test]
    fn cache_entries_flatten_in_channel_order() {
        let first = [1, 2];
        let third = [3];
        let entries: [Option<&[i32]>; 3] = [Some(&first), None, Some(&third)];
        assert_eq!(cache_entries(&entries).len(), 2);
        assert_eq!(cached_videos(&entries), [&1, &2, &3]);
        assert_eq!(channel_ids_key(&["a", "b"]), "a,b");
        assert_eq!(channel_ids_key(&[]), "");
    }

    #[test]
    fn remote_refresh_finish_rules() {
        assert!(shows_cache_before_remote(true, 1));
        assert!(!shows_cache_before_remote(true, 0));
        assert!(!shows_cache_before_remote(false, 1));
        assert_eq!(
            remote_finish(true, false),
            RemoteFinish {
                reload_after_gestures: true,
                records_success: true,
                reload_now: false,
            }
        );
        assert_eq!(
            remote_finish(false, true),
            RemoteFinish {
                reload_after_gestures: false,
                records_success: false,
                reload_now: true,
            }
        );
        assert!(!remote_finish(false, false).reload_now);
        assert!(has_new_content(Some(true)));
        assert!(!has_new_content(Some(false)));
        assert!(!has_new_content(None));
        assert!(youtube_style_shorts(true));
    }
}

//! Port of the pure decisions in
//! `src/renderer/components/SubscriptionPosts/SubscriptionsPosts.vue`,
//! the community posts tab of the subscriptions view.
//!
//! Caller boundary: Vue rendering and watchers, the store, the
//! subscription cache, fetching from remote, and the tab UI stay
//! with the caller. This module holds the forbidden-author filter,
//! when posts are unavailable, and the cache-versus-remote loading
//! decisions. Preserved quirk: forbidden texts match against the
//! lowercased author as-is, so a forbidden text with capitals never
//! matches.

/// Posts shown at first in the tab list.
pub const INITIAL_DATA_LIMIT: usize = 20;

/// Whether a post survives the forbidden-titles filter: dropped
/// when its author, lowercased, contains any forbidden text.
pub fn post_kept(author: &str, forbidden_texts: &[&str]) -> bool {
    let author = author.to_lowercase();
    !forbidden_texts.iter().any(|text| author.contains(text))
}

/// Whether posts cannot load at all: a Yattee backend has no posts,
/// and only the local API fallback can load them. The RSS notice is
/// separate and shows whenever RSS feeds are on.
pub fn posts_unavailable(
    backend_is_yattee: bool,
    supports_local_api: bool,
    backend_fallback: bool,
) -> bool {
    backend_is_yattee && !(supports_local_api && backend_fallback)
}

pub fn rss_notice_shown(use_rss_feeds: bool) -> bool {
    use_rss_feeds
}

/// The cache entries that exist for the active channels, in channel
/// order: channels without an entry are skipped, not waited for.
pub fn present_cache_entries<'a, T>(
    channel_ids: &[&str],
    entry_for: impl Fn(&str) -> Option<&'a T>,
) -> Vec<&'a T> {
    channel_ids.iter().filter_map(|id| entry_for(id)).collect()
}

/// Cache posts newest first, by published time.
pub fn sort_posts_newest_first<T>(posts: &mut [T], published_time: impl Fn(&T) -> i64) {
    posts.sort_by_key(|post| std::cmp::Reverse(published_time(post)));
}

/// What loading on view-visible (or startup) does next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoadStep {
    /// The cache is not ready; nothing can load reliably yet.
    WaitForCache,
    /// A cache entry exists for every active channel; show it.
    ShowCache,
    /// Fetch from remote, showing whatever cache exists meanwhile.
    FetchRemote,
    /// Auto fetch is off; show the cache that is available.
    ShowPartialCache,
}

/// The load decision once the cache state is known: full cache
/// shows, missing cache fetches when automatic fetching is on, and
/// otherwise the partial cache shows.
pub fn load_step(
    cache_ready: bool,
    cache_for_all_present: bool,
    fetch_automatically: bool,
) -> LoadStep {
    if !cache_ready {
        LoadStep::WaitForCache
    } else if cache_for_all_present {
        LoadStep::ShowCache
    } else if fetch_automatically {
        LoadStep::FetchRemote
    } else {
        LoadStep::ShowPartialCache
    }
}

/// Whether showing the cache counts as an attempted fetch: it does
/// when the full cache was present, and not when auto fetch is off
/// and only a partial cache could show.
pub fn attempted_fetch(step: LoadStep) -> bool {
    matches!(step, LoadStep::ShowCache | LoadStep::FetchRemote)
}

/// The first load of a window: fetch remotely only when automatic
/// fetching is on and this window has not auto-fetched posts yet;
/// either way the window then counts as having run it when it did
/// fetch. RSS feeds skip the remote first load entirely.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FirstLoad {
    FetchRemoteAndMarkRun,
    LoadFromCache,
    SkippedForRss,
}

pub fn first_load(
    use_rss_feeds: bool,
    fetch_automatically: bool,
    first_auto_fetch_already_run: bool,
) -> FirstLoad {
    if use_rss_feeds {
        FirstLoad::SkippedForRss
    } else if fetch_automatically && !first_auto_fetch_already_run {
        FirstLoad::FetchRemoteAndMarkRun
    } else {
        FirstLoad::LoadFromCache
    }
}

/// What to do when the subscription cache becomes ready after the
/// view already mounted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CacheReadyStep {
    /// Nothing loaded remotely yet; run the normal load decision.
    LoadSometimes,
    /// The automatic refresh ended before the cache loaded; show
    /// the cache now.
    ShowCache,
    /// A remote refresh is still running and will show its result.
    WaitForRefresh,
}

pub fn cache_ready_step(
    already_loaded_remotely: bool,
    remote_refresh_running: bool,
) -> CacheReadyStep {
    if !already_loaded_remotely {
        CacheReadyStep::LoadSometimes
    } else if remote_refresh_running {
        CacheReadyStep::WaitForRefresh
    } else {
        CacheReadyStep::ShowCache
    }
}

/// Whether the whole cache replaces the trimmed startup cache: only
/// on the partial-to-full change, with no refresh running and the
/// cache ready.
pub fn partial_cache_replaced(
    partial: bool,
    was_partial: bool,
    remote_refresh_running: bool,
    cache_ready: bool,
) -> bool {
    !partial && was_partial && !remote_refresh_running && cache_ready
}

/// Whether a finished remote refresh reloads from cache: a refresh
/// that produced posts does (after page gestures); one that was
/// cancelled, never ran, or failed also does when the cache is
/// ready, because a retried cache load waited for it.
pub fn reload_after_refresh(refreshed: bool, cache_ready: bool) -> bool {
    refreshed || cache_ready
}

/// Whether cached posts show right away while a remote refresh
/// runs: when the cache is ready and holds anything for the active
/// channels.
pub fn show_cache_during_refresh(cache_ready: bool, cache_entry_count: usize) -> bool {
    cache_ready && cache_entry_count > 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn forbidden_author_filter() {
        assert!(post_kept("Some Channel", &["spam"]));
        assert!(!post_kept("Spam Channel", &["spam"]));
        // Capitals in the forbidden text never match the lowercased author.
        assert!(post_kept("Spam Channel", &["Spam"]));
        assert!(post_kept("Anyone", &[]));
    }

    #[test]
    fn unavailable_only_for_yattee_without_local_fallback() {
        assert!(posts_unavailable(true, false, false));
        assert!(posts_unavailable(true, true, false));
        assert!(!posts_unavailable(true, true, true));
        assert!(!posts_unavailable(false, false, false));
        assert!(rss_notice_shown(true));
        assert!(!rss_notice_shown(false));
        assert_eq!(INITIAL_DATA_LIMIT, 20);
    }

    #[test]
    fn cache_entries_skip_missing_channels() {
        let entries = [("a", 1), ("c", 3)];
        let present = present_cache_entries(&["a", "b", "c"], |id| {
            entries.iter().find(|(key, _)| *key == id).map(|(_, v)| v)
        });
        assert_eq!(present, [&1, &3]);
        let mut posts = [("old", 10), ("new", 30), ("mid", 20)];
        sort_posts_newest_first(&mut posts, |post| post.1);
        assert_eq!(posts.map(|post| post.0), ["new", "mid", "old"]);
    }

    #[test]
    fn load_decisions() {
        assert_eq!(load_step(false, true, true), LoadStep::WaitForCache);
        assert_eq!(load_step(true, true, false), LoadStep::ShowCache);
        assert_eq!(load_step(true, false, true), LoadStep::FetchRemote);
        assert_eq!(load_step(true, false, false), LoadStep::ShowPartialCache);
        assert!(attempted_fetch(LoadStep::ShowCache));
        assert!(attempted_fetch(LoadStep::FetchRemote));
        assert!(!attempted_fetch(LoadStep::ShowPartialCache));
        assert_eq!(first_load(true, true, false), FirstLoad::SkippedForRss);
        assert_eq!(
            first_load(false, true, false),
            FirstLoad::FetchRemoteAndMarkRun
        );
        assert_eq!(first_load(false, true, true), FirstLoad::LoadFromCache);
        assert_eq!(first_load(false, false, false), FirstLoad::LoadFromCache);
    }

    #[test]
    fn cache_ready_and_refresh_decisions() {
        assert_eq!(cache_ready_step(false, true), CacheReadyStep::LoadSometimes);
        assert_eq!(cache_ready_step(true, true), CacheReadyStep::WaitForRefresh);
        assert_eq!(cache_ready_step(true, false), CacheReadyStep::ShowCache);
        assert!(partial_cache_replaced(false, true, false, true));
        assert!(!partial_cache_replaced(true, true, false, true));
        assert!(!partial_cache_replaced(false, true, true, true));
        assert!(reload_after_refresh(true, false));
        assert!(reload_after_refresh(false, true));
        assert!(!reload_after_refresh(false, false));
        assert!(show_cache_during_refresh(true, 1));
        assert!(!show_cache_during_refresh(true, 0));
        assert!(!show_cache_during_refresh(false, 1));
    }
}

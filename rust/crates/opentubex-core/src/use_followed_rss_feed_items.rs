//! Port of `src/renderer/composables/useFollowedRssFeedItems.js`.
//! There is no JavaScript unit test for this module; the tests below
//! cover the branches of the source composable.
//!
//! The caller owns reactivity, the store, and the feed cache: it
//! passes the followed feeds (or none while disabled), the cached
//! items, and whether the cache is ready, and runs the refresh when
//! [`refresh_decision`] asks for one, handing it the feeds and the
//! cached URLs as the source does.

/// A followed RSS feed, as far as this module reads it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FollowedFeed<'a> {
    pub url: &'a str,
    pub avatar: Option<&'a str>,
}

/// The feeds in effect: none while the composable is disabled.
pub fn effective_feeds<'a>(
    enabled: bool,
    followed: &'a [FollowedFeed<'a>],
) -> &'a [FollowedFeed<'a>] {
    if enabled {
        followed
    } else {
        &[]
    }
}

/// The followed feed URLs, deduplicated in first-seen order, as the
/// source's `Set`.
pub fn feed_urls<'a>(feeds: &[FollowedFeed<'a>]) -> Vec<&'a str> {
    let mut urls: Vec<&str> = Vec::new();
    for feed in feeds {
        if !urls.contains(&feed.url) {
            urls.push(feed.url);
        }
    }
    urls
}

/// The avatar per feed URL, as the source's `Map`: a repeated URL
/// keeps its first position but takes the last avatar, and a missing
/// avatar is `None`.
pub fn feed_avatars<'a>(feeds: &[FollowedFeed<'a>]) -> Vec<(&'a str, Option<&'a str>)> {
    let mut avatars: Vec<(&str, Option<&str>)> = Vec::new();
    for feed in feeds {
        match avatars.iter_mut().find(|(url, _)| *url == feed.url) {
            Some(entry) => entry.1 = feed.avatar,
            None => avatars.push((feed.url, feed.avatar)),
        }
    }
    avatars
}

/// The cached items of the followed feeds. Removed feeds disappear
/// right away, without waiting for the next refresh, and no followed
/// feeds means no items at all.
pub fn followed_items<'a, T>(
    urls: &[&str],
    items: &'a [T],
    feed_url: impl Fn(&T) -> &str,
) -> Vec<&'a T> {
    if urls.is_empty() {
        return Vec::new();
    }
    items
        .iter()
        .filter(|item| urls.contains(&feed_url(item)))
        .collect()
}

/// Whether the items aren't known yet: feeds are followed but the
/// cache they load from is not ready.
pub fn cache_loading(feed_count: usize, cache_ready: bool) -> bool {
    feed_count > 0 && !cache_ready
}

/// What the feeds watcher does once the cache has loaded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RefreshDecision {
    /// No feeds followed, so nothing loads.
    SkipNoFeeds,
    /// The feeds changed while the cache loaded; the watcher runs
    /// again for the new ones.
    SkipStale,
    /// Every followed feed has cached items.
    SkipAllCached,
    /// Some followed feed has no cached items; refresh, which loads
    /// only the feeds without cached items.
    Refresh,
}

/// Decides the refresh after the cache loads. `is_current` says the
/// feeds the watcher started with are still the followed ones.
pub fn refresh_decision(urls: &[&str], is_current: bool, cached_urls: &[&str]) -> RefreshDecision {
    if urls.is_empty() {
        return RefreshDecision::SkipNoFeeds;
    }
    if !is_current {
        return RefreshDecision::SkipStale;
    }
    if urls.iter().any(|url| !cached_urls.contains(url)) {
        RefreshDecision::Refresh
    } else {
        RefreshDecision::SkipAllCached
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FEEDS: &[FollowedFeed] = &[
        FollowedFeed {
            url: "https://a.example/feed",
            avatar: Some("a.png"),
        },
        FollowedFeed {
            url: "https://b.example/feed",
            avatar: None,
        },
        FollowedFeed {
            url: "https://a.example/feed",
            avatar: Some("a2.png"),
        },
    ];

    #[test]
    fn disabled_means_no_feeds() {
        assert_eq!(effective_feeds(true, FEEDS).len(), 3);
        assert!(effective_feeds(false, FEEDS).is_empty());
    }

    #[test]
    fn urls_deduplicate_in_first_seen_order() {
        assert_eq!(
            feed_urls(FEEDS),
            ["https://a.example/feed", "https://b.example/feed"]
        );
        assert!(feed_urls(&[]).is_empty());
    }

    #[test]
    fn avatars_keep_first_position_and_last_value() {
        assert_eq!(
            feed_avatars(FEEDS),
            [
                ("https://a.example/feed", Some("a2.png")),
                ("https://b.example/feed", None),
            ]
        );
    }

    #[test]
    fn items_of_removed_feeds_disappear() {
        let items = [
            ("one", "https://a.example/feed"),
            ("two", "https://gone.example/feed"),
            ("three", "https://b.example/feed"),
        ];
        let urls = feed_urls(FEEDS);
        let kept: Vec<&str> = followed_items(&urls, &items, |item| item.1)
            .iter()
            .map(|item| item.0)
            .collect();
        assert_eq!(kept, ["one", "three"]);
        assert!(followed_items(&[], &items, |item| item.1).is_empty());
    }

    #[test]
    fn cache_loading_needs_feeds_and_an_unready_cache() {
        assert!(cache_loading(2, false));
        assert!(!cache_loading(2, true));
        assert!(!cache_loading(0, false));
    }

    #[test]
    fn refresh_only_for_uncached_current_feeds() {
        let urls = ["https://a.example/feed", "https://b.example/feed"];
        assert_eq!(
            refresh_decision(&urls, true, &["https://a.example/feed"]),
            RefreshDecision::Refresh
        );
        assert_eq!(
            refresh_decision(&urls, true, &urls),
            RefreshDecision::SkipAllCached
        );
        // Extra cached URLs of removed feeds change nothing.
        assert_eq!(
            refresh_decision(&urls[..1], true, &urls),
            RefreshDecision::SkipAllCached
        );
        assert_eq!(
            refresh_decision(&urls, false, &[]),
            RefreshDecision::SkipStale
        );
        assert_eq!(
            refresh_decision(&[], false, &[]),
            RefreshDecision::SkipNoFeeds
        );
    }
}

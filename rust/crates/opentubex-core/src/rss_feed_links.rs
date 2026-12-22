//! Links from feed names and cached media files to the RSS tab, ported
//! from `src/renderer/helpers/rssFeedLinks.js`.
//!
//! Caller boundary: the Vue computed values, the store's followed feeds,
//! the visible subscription tabs, the cached RSS items, and
//! `normalizeHttpUrl` stay with the caller, which hands their current
//! values in. The caller also renders the router link and runs
//! `setRssFeedFilter` for the click, and touches the cached-items promise
//! when a lookup asks it to load the cache. No JS unit test covers this
//! file, so the tests below follow the branches of the source.

/// One followed RSS feed, as the store lists it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FollowedFeed {
    pub url: String,
    pub title: String,
}

/// The router-link attributes for a feed name. Feeds have no page, so
/// their names link to the RSS tab with only their items, like the feeds
/// of the channel list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RssFeedLink {
    /// Always `/subscriptions`.
    pub path: &'static str,
    /// The `tab` query value, always `feeds`.
    pub tab: &'static str,
    /// The `rssFeed` query value: the feed's own URL.
    pub rss_feed: String,
    /// The `data-tab-title` attribute: the feed title, or its URL when
    /// it has none.
    pub data_tab_title: String,
    /// The feed URL the click applies as the header's filter. The page
    /// only applies the query when it changes, so a link to the address
    /// that is already open, after the header's filter changed, applies
    /// it on click instead.
    pub on_click_feed_url: String,
}

/// The followed feed for a URL. A later duplicate wins, like building a
/// JavaScript `Map` from the store list.
fn followed_feed<'a>(followed: &'a [FollowedFeed], feed_url: &str) -> Option<&'a FollowedFeed> {
    followed.iter().rfind(|feed| feed.url == feed_url)
}

/// The attributes of the router link for a feed, or `None` when the feed
/// isn't followed or the RSS tab is hidden.
pub fn get_rss_feed_link_attributes(
    feed_url: &str,
    followed: &[FollowedFeed],
    visible_subscription_tabs: &[&str],
) -> Option<RssFeedLink> {
    let feed = followed_feed(followed, feed_url)?;
    if !visible_subscription_tabs.contains(&"feeds") {
        return None;
    }
    Some(RssFeedLink {
        path: "/subscriptions",
        tab: "feeds",
        rss_feed: feed.url.clone(),
        data_tab_title: if feed.title.is_empty() {
            feed.url.clone()
        } else {
            feed.title.clone()
        },
        on_click_feed_url: feed.url.clone(),
    })
}

/// One cached RSS item, reduced to the fields the media-file lookup
/// reads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CachedFeedItem {
    pub url: String,
    pub feed_url: String,
    /// Whether the item is a media file enclosure.
    pub enclosure: bool,
}

/// The followed feeds of the cached media files, such as podcast
/// episodes, by the files' addresses. Removed feeds keep their cached
/// items for a while, so a file that another followed feed also lists
/// links to that one; the first followed listing of a file wins.
pub fn media_file_feed_urls(
    items: &[CachedFeedItem],
    followed: &[FollowedFeed],
) -> Vec<(String, String)> {
    let mut feed_urls: Vec<(String, String)> = Vec::new();
    for item in items {
        if item.enclosure
            && !feed_urls.iter().any(|(url, _)| url == &item.url)
            && followed_feed(followed, &item.feed_url).is_some()
        {
            feed_urls.push((item.url.clone(), item.feed_url.clone()));
        }
    }
    feed_urls
}

/// The one-shot cache request of `findMediaFileFeedUrl`: the cached
/// items only load on their own for the pages that list them, so the
/// first lookup that can answer asks the caller to touch the cache.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MediaFileFeedLookup {
    cache_requested: bool,
}

impl MediaFileFeedLookup {
    pub fn new() -> Self {
        Self::default()
    }

    /// The followed feed of a media file, such as a podcast episode in
    /// the history or a playlist, whose entries don't save their feed.
    /// `normalized_href` is the file address after the caller's
    /// `normalizeHttpUrl`, `None` when that rejected it. The second
    /// return value tells the caller to load the cached items, once;
    /// a lookup that cannot answer (nothing followed, RSS tab hidden)
    /// does not spend that request.
    pub fn find_media_file_feed_url(
        &mut self,
        normalized_href: Option<&str>,
        followed_count: usize,
        visible_subscription_tabs: &[&str],
        media_file_feed_urls: &[(String, String)],
    ) -> (Option<String>, bool) {
        if followed_count == 0 || !visible_subscription_tabs.contains(&"feeds") {
            return (None, false);
        }
        let load_cache = !self.cache_requested;
        self.cache_requested = true;
        let found = normalized_href.and_then(|href| {
            media_file_feed_urls
                .iter()
                .find(|(url, _)| url == href)
                .map(|(_, feed_url)| feed_url.clone())
        });
        (found, load_cache)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn feed(url: &str, title: &str) -> FollowedFeed {
        FollowedFeed {
            url: url.to_string(),
            title: title.to_string(),
        }
    }

    fn item(url: &str, feed_url: &str, enclosure: bool) -> CachedFeedItem {
        CachedFeedItem {
            url: url.to_string(),
            feed_url: feed_url.to_string(),
            enclosure,
        }
    }

    #[test]
    fn followed_feed_links_to_the_rss_tab() {
        let followed = [feed("https://example.com/feed", "Example")];
        let link = get_rss_feed_link_attributes(
            "https://example.com/feed",
            &followed,
            &["videos", "feeds"],
        )
        .expect("link");
        assert_eq!(link.path, "/subscriptions");
        assert_eq!(link.tab, "feeds");
        assert_eq!(link.rss_feed, "https://example.com/feed");
        assert_eq!(link.data_tab_title, "Example");
        assert_eq!(link.on_click_feed_url, "https://example.com/feed");
    }

    #[test]
    fn untitled_feed_uses_its_url_as_tab_title() {
        let followed = [feed("https://example.com/feed", "")];
        let link = get_rss_feed_link_attributes("https://example.com/feed", &followed, &["feeds"])
            .expect("link");
        assert_eq!(link.data_tab_title, "https://example.com/feed");
    }

    #[test]
    fn no_link_when_unfollowed_or_rss_tab_hidden() {
        let followed = [feed("https://example.com/feed", "Example")];
        assert_eq!(
            get_rss_feed_link_attributes("https://other.example/feed", &followed, &["feeds"]),
            None
        );
        assert_eq!(
            get_rss_feed_link_attributes("https://example.com/feed", &followed, &["videos"]),
            None
        );
    }

    #[test]
    fn later_duplicate_feed_wins() {
        let followed = [
            feed("https://example.com/feed", "Old title"),
            feed("https://example.com/feed", "New title"),
        ];
        let link = get_rss_feed_link_attributes("https://example.com/feed", &followed, &["feeds"])
            .expect("link");
        assert_eq!(link.data_tab_title, "New title");
    }

    #[test]
    fn media_files_map_to_the_first_followed_feed_listing_them() {
        let followed = [
            feed("https://a.example/feed", "A"),
            feed("https://b.example/feed", "B"),
        ];
        let items = [
            // A removed feed's cached copy does not claim the file.
            item(
                "https://cdn.example/ep1.mp3",
                "https://gone.example/feed",
                true,
            ),
            item(
                "https://cdn.example/ep1.mp3",
                "https://a.example/feed",
                true,
            ),
            item(
                "https://cdn.example/ep1.mp3",
                "https://b.example/feed",
                true,
            ),
            // Plain posts are not media files.
            item("https://example.com/post", "https://a.example/feed", false),
        ];
        assert_eq!(
            media_file_feed_urls(&items, &followed),
            vec![(
                "https://cdn.example/ep1.mp3".to_string(),
                "https://a.example/feed".to_string(),
            )]
        );
    }

    #[test]
    fn lookup_answers_and_requests_the_cache_once() {
        let map = vec![(
            "https://cdn.example/ep1.mp3".to_string(),
            "https://a.example/feed".to_string(),
        )];
        let mut lookup = MediaFileFeedLookup::new();
        assert_eq!(
            lookup.find_media_file_feed_url(
                Some("https://cdn.example/ep1.mp3"),
                1,
                &["feeds"],
                &map
            ),
            (Some("https://a.example/feed".to_string()), true)
        );
        assert_eq!(
            lookup.find_media_file_feed_url(
                Some("https://cdn.example/ep1.mp3"),
                1,
                &["feeds"],
                &map
            ),
            (Some("https://a.example/feed".to_string()), false)
        );
        assert_eq!(
            lookup.find_media_file_feed_url(
                Some("https://cdn.example/other.mp3"),
                1,
                &["feeds"],
                &map
            ),
            (None, false)
        );
        assert_eq!(
            lookup.find_media_file_feed_url(None, 1, &["feeds"], &map),
            (None, false)
        );
    }

    #[test]
    fn lookup_that_cannot_answer_does_not_spend_the_cache_request() {
        let map = vec![(
            "https://cdn.example/ep1.mp3".to_string(),
            "https://a.example/feed".to_string(),
        )];
        let mut lookup = MediaFileFeedLookup::new();
        assert_eq!(
            lookup.find_media_file_feed_url(
                Some("https://cdn.example/ep1.mp3"),
                0,
                &["feeds"],
                &map
            ),
            (None, false)
        );
        assert_eq!(
            lookup.find_media_file_feed_url(
                Some("https://cdn.example/ep1.mp3"),
                1,
                &["videos"],
                &map
            ),
            (None, false)
        );
        // The first lookup that can answer still loads the cache.
        assert_eq!(
            lookup.find_media_file_feed_url(
                Some("https://cdn.example/ep1.mp3"),
                1,
                &["feeds"],
                &map
            ),
            (Some("https://a.example/feed".to_string()), true)
        );
    }
}

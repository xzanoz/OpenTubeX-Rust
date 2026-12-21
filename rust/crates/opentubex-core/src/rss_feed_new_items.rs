//! Port of `src/renderer/helpers/rssFeedNewItems.js`.
//! Tests mirror `tests/unit/rss-feed-new-items.test.mjs`.
//! The caller owns `localStorage`/JSON for the announced-items record and
//! passes the parsed entries to [`filter_announced_rss_feed_items`].

use std::collections::HashSet;

/// Feeds can surface older items, for example when an episode is republished.
const MAXIMUM_AGE_MS: i64 = 7 * 86_400_000;

/// A load that shares no item with the previous ones announces at most this
/// many, as when a feed listing a few items got more new ones meanwhile.
const UNMATCHED_LOAD_LIMIT: usize = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RssFeedItem<'a> {
    pub id: &'a str,
    pub is_new: bool,
    pub published: Option<i64>,
}

/// The items of a freshly loaded feed to announce: those that appeared since
/// its previous load. The first load of a feed has nothing to compare to, so
/// it announces nothing. A load that shares no item with the previous ones
/// either found only new items, as with a feed that lists only its latest,
/// or the feed changed the IDs of its items. It announces the newest few
/// items published after the previous load's newest, which items with new
/// IDs aren't.
///
/// `seen_ids` is the feed's seen history, `None` before it first loaded.
/// `is_marked` says whether the user marked the item seen or unseen, which
/// they can do on another device before it loads here.
pub fn find_announced_rss_feed_items<'a>(
    items: &'a [RssFeedItem<'a>],
    previous_items: &[RssFeedItem<'_>],
    seen_ids: Option<&[&str]>,
    is_marked: impl Fn(&RssFeedItem<'a>) -> bool,
    now: i64,
) -> Vec<&'a RssFeedItem<'a>> {
    if seen_ids.is_none() && previous_items.is_empty() {
        return Vec::new();
    }
    let previous_ids: HashSet<&str> = previous_items.iter().map(|item| item.id).collect();
    let seen_before: HashSet<&str> = seen_ids.unwrap_or(&[]).iter().copied().collect();
    let is_known =
        |item: &RssFeedItem<'_>| previous_ids.contains(item.id) || seen_before.contains(item.id);
    let announced: Vec<&RssFeedItem<'a>> = items
        .iter()
        .filter(|item| {
            item.is_new
                && !is_known(item)
                && !is_marked(item)
                && item
                    .published
                    .is_none_or(|published| now - published <= MAXIMUM_AGE_MS)
        })
        .collect();
    // A feed that loaded empty before, such as a live stream feed, announces
    // its first item, also when it had items before that.
    if previous_items.is_empty() || items.iter().any(is_known) {
        return announced;
    }

    let Some(newest_before) = previous_items
        .iter()
        .filter_map(|item| item.published)
        .max()
    else {
        return Vec::new();
    };
    let mut announced: Vec<&RssFeedItem<'a>> = announced
        .into_iter()
        .filter(|item| {
            item.published
                .is_some_and(|published| published > newest_before)
        })
        .collect();
    announced.sort_by_key(|item| std::cmp::Reverse(item.published.unwrap_or(0)));
    announced.truncate(UNMATCHED_LOAD_LIMIT);
    announced
}

/// The items the windows announced, newest first, so that windows refreshing
/// at the same time announce each item once, and so that seen marks of items
/// that left their feed since still read their news.
pub const ANNOUNCED_RSS_FEED_ITEMS_KEY: &str = "rssFeedAnnouncedItems";

/// One announced item: `key` identifies the item's seen mark, `url` its news.
/// Keeps only entries whose key and url are both strings, as the stored
/// record is filtered on read; anything unparsable reads as empty upstream.
pub fn filter_announced_rss_feed_items<'a>(
    entries: &[(Option<&'a str>, Option<&'a str>)],
) -> Vec<(&'a str, &'a str)> {
    entries
        .iter()
        .filter_map(|(key, url)| match (key, url) {
            (Some(key), Some(url)) => Some((*key, *url)),
            _ => None,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_768_003_200_000; // Date.UTC(2026, 0, 10)
    const DAY: i64 = 86_400_000;

    fn item(id: &str, is_new: bool, published: Option<i64>) -> RssFeedItem<'_> {
        RssFeedItem {
            id,
            is_new,
            published,
        }
    }

    fn fresh(id: &str) -> RssFeedItem<'_> {
        item(id, true, Some(NOW - DAY))
    }

    fn ids<'a>(items: &[&RssFeedItem<'a>]) -> Vec<&'a str> {
        items.iter().map(|item| item.id).collect()
    }

    #[test]
    fn a_feed_announces_the_items_that_appeared_since_its_previous_load() {
        let items = [
            fresh("c"),
            item("b", false, Some(NOW - DAY)),
            item("a", false, Some(NOW - DAY)),
        ];
        let previous = [
            item("b", false, Some(NOW - DAY)),
            item("a", false, Some(NOW - DAY)),
        ];
        assert_eq!(
            ids(&find_announced_rss_feed_items(
                &items,
                &previous,
                Some(&["b", "a"]),
                |_| false,
                NOW
            )),
            ["c"]
        );
        // Items that were new before were announced then, and seen ones came back.
        let items = [fresh("c"), fresh("b"), fresh("a")];
        let previous = [fresh("b")];
        assert_eq!(
            ids(&find_announced_rss_feed_items(
                &items,
                &previous,
                Some(&["a"]),
                |_| false,
                NOW
            )),
            ["c"]
        );
    }

    #[test]
    fn the_first_load_and_a_load_that_replaced_its_items_announce_nothing() {
        let items = [fresh("b"), fresh("a")];
        assert!(find_announced_rss_feed_items(&items, &[], None, |_| false, NOW).is_empty());
        // The feed changed the IDs of the items it had.
        let items = [
            item("y", true, Some(NOW - 2 * DAY)),
            item("x", true, Some(NOW - 3 * DAY)),
        ];
        let previous = [
            item("b", false, Some(NOW - 2 * DAY)),
            item("a", false, Some(NOW - 3 * DAY)),
        ];
        assert!(find_announced_rss_feed_items(
            &items,
            &previous,
            Some(&["b", "a"]),
            |_| false,
            NOW
        )
        .is_empty());
        // Without dates to tell new items from them.
        let items = [item("y", true, None)];
        let previous = [item("b", false, None)];
        assert!(
            find_announced_rss_feed_items(&items, &previous, Some(&["b"]), |_| false, NOW)
                .is_empty()
        );
        // A feed that loaded empty before announces its first item,
        // also when it had items before that.
        let items = [fresh("a")];
        assert_eq!(
            ids(&find_announced_rss_feed_items(
                &items,
                &[],
                Some(&[]),
                |_| false,
                NOW
            )),
            ["a"]
        );
        let items = [fresh("b")];
        assert_eq!(
            ids(&find_announced_rss_feed_items(
                &items,
                &[],
                Some(&["a"]),
                |_| false,
                NOW
            )),
            ["b"]
        );
    }

    #[test]
    fn a_load_sharing_no_item_announces_the_newest_few_published_since() {
        // A feed that lists only its latest item.
        let items = [item("b", true, Some(NOW - DAY))];
        let previous = [item("a", false, Some(NOW - 2 * DAY))];
        assert_eq!(
            ids(&find_announced_rss_feed_items(
                &items,
                &previous,
                Some(&["a"]),
                |_| false,
                NOW
            )),
            ["b"]
        );
        // A feed that got more new items than it lists, with some it had
        // under new IDs.
        let mut items: Vec<RssFeedItem<'_>> = (1..=5)
            .map(|hours| RssFeedItem {
                id: Box::leak(format!("new{hours}").into_boxed_str()),
                is_new: true,
                published: Some(NOW - hours * 3_600_000),
            })
            .collect();
        items.push(item("renamed", true, Some(NOW - 2 * DAY)));
        let previous = [item("a", false, Some(NOW - 2 * DAY))];
        assert_eq!(
            ids(&find_announced_rss_feed_items(
                &items,
                &previous,
                Some(&["a"]),
                |_| false,
                NOW
            )),
            ["new1", "new2", "new3"]
        );
    }

    #[test]
    fn items_marked_elsewhere_and_old_items_that_resurface_are_not_announced() {
        let previous = [item("a", false, Some(NOW - DAY))];
        let items = [fresh("c"), fresh("b"), item("a", false, Some(NOW - DAY))];
        assert_eq!(
            ids(&find_announced_rss_feed_items(
                &items,
                &previous,
                Some(&["a"]),
                |item| item.id == "c",
                NOW
            )),
            ["b"]
        );
        let items = [
            item("b", true, Some(NOW - 30 * DAY)),
            item("a", false, Some(NOW - DAY)),
        ];
        assert!(
            find_announced_rss_feed_items(&items, &previous, Some(&["a"]), |_| false, NOW)
                .is_empty()
        );
        // Items without a date are announced.
        let items = [item("b", true, None), item("a", false, Some(NOW - DAY))];
        assert_eq!(
            ids(&find_announced_rss_feed_items(
                &items,
                &previous,
                Some(&["a"]),
                |_| false,
                NOW
            )),
            ["b"]
        );
    }

    #[test]
    fn stored_announced_items_keep_only_string_key_and_url() {
        assert_eq!(ANNOUNCED_RSS_FEED_ITEMS_KEY, "rssFeedAnnouncedItems");
        assert_eq!(
            filter_announced_rss_feed_items(&[
                (Some("k"), Some("https://example.test")),
                (Some("k"), None),
                (None, Some("https://example.test")),
            ]),
            [("k", "https://example.test")]
        );
    }
}

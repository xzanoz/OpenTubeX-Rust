//! RSS feed actions, ported from
//! `src/renderer/helpers/rssFeedActions.js`.
//!
//! Caller boundary: the caller owns the store dispatch, fetching and
//! normalizing feed URLs, the confirmation prompt, toasts, and the
//! Android background hold. It passes the followed feeds in and saves
//! the lists this module returns; a save reporting `false` is the
//! caller's cue for the not-saved toast. The remembered order of
//! removed feeds is the caller's state, threaded through the plans.
//! `mergeRememberedOrder` from `src/orderedItems.js` is reproduced
//! here so the module stands alone.

/// A followed RSS feed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RssFeed {
    pub url: String,
    pub title: String,
}

/// Toast message keys and icons, as the JavaScript passes them to the
/// translator and `showToast`.
pub const INVALID_FEED_URL_KEY: &str = "Subscriptions.RSS Feeds.Invalid Feed URL";
pub const FEED_ALREADY_FOLLOWED_KEY: &str = "Subscriptions.RSS Feeds.Feed Already Followed";
pub const FEED_REQUIRES_BROWSER_CHECK_KEY: &str =
    "Subscriptions.RSS Feeds.Feed Requires Browser Check";
pub const FEED_COULD_NOT_BE_LOADED_KEY: &str = "Subscriptions.RSS Feeds.Feed Could Not Be Loaded";
pub const FEEDS_COULD_NOT_BE_SAVED_KEY: &str = "Subscriptions.RSS Feeds.Feeds Could Not Be Saved";
pub const FEEDS_REMOVED_KEY: &str = "Subscriptions.RSS Feeds.Feeds Removed";
pub const ERROR_ICON: [&str; 2] = ["fas", "circle-exclamation"];
pub const REMOVED_ICON: [&str; 2] = ["fas", "trash"];
pub const UNDO_ICON: [&str; 2] = ["fas", "arrow-rotate-left"];

/// What `followRssFeed` does with the entered text, once the caller
/// has normalized it to an HTTP URL or failed to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FollowDecision {
    /// Toast `INVALID_FEED_URL_KEY` and stop.
    InvalidUrl,
    /// Toast `FEED_ALREADY_FOLLOWED_KEY` and stop.
    AlreadyFollowed,
    /// Load the feed at this URL first, which rejects addresses that
    /// aren't feeds and finds its title.
    Load(String),
}

pub fn follow_decision(normalized_url: Option<&str>, followed: &[RssFeed]) -> FollowDecision {
    match normalized_url {
        None => FollowDecision::InvalidUrl,
        Some(url) if followed.iter().any(|feed| feed.url == url) => FollowDecision::AlreadyFollowed,
        Some(url) => FollowDecision::Load(url.to_string()),
    }
}

/// `showRssFeedError`: the toast key for a load failure. The caller
/// reports whether the error is a `PlatformBrowserCheckError`.
pub fn rss_feed_error_key(is_browser_check_error: bool) -> &'static str {
    if is_browser_check_error {
        FEED_REQUIRES_BROWSER_CHECK_KEY
    } else {
        FEED_COULD_NOT_BE_LOADED_KEY
    }
}

/// The followed list with a newly loaded feed appended, unless a feed
/// with its URL is followed by save time, such as by sync.
pub fn followed_with_added(followed: &[RssFeed], feed: &RssFeed) -> Vec<RssFeed> {
    if followed.iter().any(|existing| existing.url == feed.url) {
        followed.to_vec()
    } else {
        let mut followed = followed.to_vec();
        followed.push(feed.clone());
        followed
    }
}

/// `mergeRememberedOrder` from `src/orderedItems.js`: `ids` with the
/// remembered IDs that `include` accepts reinserted after the neighbor
/// they last followed, so undoing removals in any order puts every
/// item back between the same neighbors.
pub fn merge_remembered_order(
    ids: &[String],
    remembered_ids: &[String],
    include: impl Fn(&str) -> bool,
) -> Vec<String> {
    let mut present: Vec<&str> = ids.iter().map(String::as_str).collect();
    // Insertions by anchor; `None` is the start, before every id.
    let mut insertions: Vec<(Option<&str>, Vec<&str>)> = Vec::new();
    let mut anchor: Option<&str> = None;
    for id in remembered_ids {
        if present.contains(&id.as_str()) {
            anchor = Some(id);
        } else if include(id) {
            present.push(id);
            match insertions.iter_mut().find(|(key, _)| *key == anchor) {
                Some((_, group)) => group.push(id),
                None => insertions.push((anchor, vec![id])),
            }
        }
    }
    if insertions.is_empty() {
        return ids.to_vec();
    }
    let group = |anchor: Option<&str>| -> &[&str] {
        insertions
            .iter()
            .find(|(key, _)| *key == anchor)
            .map_or(&[], |(_, group)| group)
    };
    let mut merged: Vec<String> = group(None).iter().map(|id| id.to_string()).collect();
    for id in ids {
        merged.push(id.clone());
        merged.extend(group(Some(id)).iter().map(|id| id.to_string()));
    }
    merged
}

/// The confirmation `removeRssFeeds` asks before unfollowing, like
/// before unsubscribing from YouTube channels.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RemovalPrompt {
    /// Nothing selected: no prompt, no removal.
    None,
    /// `Channels.Unsubscribe Prompt` with this channel name: the
    /// feed's title, or its URL when it has none or is not followed.
    Single { channel_name: String },
    /// `Subscriptions.RSS Feeds.Unsubscribe Selected Prompt` with the
    /// count, as both the parameter and the plural.
    Selected { count: usize },
}

pub fn removal_prompt(urls: &[String], followed: &[RssFeed]) -> RemovalPrompt {
    match urls {
        [] => RemovalPrompt::None,
        [url] => {
            let title = followed
                .iter()
                .find(|feed| &feed.url == url)
                .map(|feed| feed.title.as_str())
                .filter(|title| !title.is_empty());
            RemovalPrompt::Single {
                channel_name: title.unwrap_or(url).to_string(),
            }
        }
        urls => RemovalPrompt::Selected { count: urls.len() },
    }
}

/// A confirmed removal: what was removed (for the toast and its undo),
/// the followed list to save, and the new remembered order, which
/// keeps the removed feeds between their neighbors.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemovalPlan {
    pub removed: Vec<RssFeed>,
    pub remaining: Vec<RssFeed>,
    pub remembered_order: Vec<String>,
}

/// The removal half of `removeRssFeeds`, once confirmed. `None` when
/// none of the URLs is followed: the list and the remembered order
/// stay as they are and no toast shows.
pub fn plan_removal(
    followed: &[RssFeed],
    urls: &[String],
    remembered_order: &[String],
) -> Option<RemovalPlan> {
    let removed: Vec<RssFeed> = followed
        .iter()
        .filter(|feed| urls.contains(&feed.url))
        .cloned()
        .collect();
    if removed.is_empty() {
        return None;
    }
    let followed_urls: Vec<String> = followed.iter().map(|feed| feed.url.clone()).collect();
    Some(RemovalPlan {
        remaining: followed
            .iter()
            .filter(|feed| !urls.contains(&feed.url))
            .cloned()
            .collect(),
        remembered_order: merge_remembered_order(&followed_urls, remembered_order, |_| true),
        removed,
    })
}

/// The undo half: the followed list with the removed feeds restored
/// as they were saved. Feeds followed again meanwhile, such as by
/// sync, stay where they are; feeds that no remembered order holds,
/// such as after reopening the settings, go last. `None` when the
/// list would not change, so nothing is saved.
pub fn undo_removal(
    followed: &[RssFeed],
    removed: &[RssFeed],
    remembered_order: &[String],
) -> Option<Vec<RssFeed>> {
    // Maps by URL, as in the JavaScript: a later duplicate wins.
    let by_url =
        |feeds: &[RssFeed], url: &str| feeds.iter().rev().find(|feed| feed.url == url).cloned();
    let followed_urls: Vec<String> = followed.iter().map(|feed| feed.url.clone()).collect();
    let order = merge_remembered_order(&followed_urls, remembered_order, |url| {
        removed.iter().any(|feed| feed.url == url)
    });
    let restored: Vec<RssFeed> = order
        .iter()
        .filter_map(|url| by_url(followed, url).or_else(|| by_url(removed, url)))
        .collect();
    let missing: Vec<RssFeed> = removed
        .iter()
        .filter(|feed| !order.contains(&feed.url))
        .cloned()
        .collect();
    if restored.len() == followed.len() && missing.is_empty() {
        None
    } else {
        Some([restored, missing].concat())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn feed(url: &str, title: &str) -> RssFeed {
        RssFeed {
            url: url.to_string(),
            title: title.to_string(),
        }
    }

    fn strings(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| value.to_string()).collect()
    }

    #[test]
    fn follow_decisions() {
        let followed = vec![feed("https://a.example/feed", "A")];
        assert_eq!(follow_decision(None, &followed), FollowDecision::InvalidUrl);
        assert_eq!(
            follow_decision(Some("https://a.example/feed"), &followed),
            FollowDecision::AlreadyFollowed
        );
        assert_eq!(
            follow_decision(Some("https://b.example/feed"), &followed),
            FollowDecision::Load("https://b.example/feed".to_string())
        );
        assert_eq!(rss_feed_error_key(true), FEED_REQUIRES_BROWSER_CHECK_KEY);
        assert_eq!(rss_feed_error_key(false), FEED_COULD_NOT_BE_LOADED_KEY);
    }

    #[test]
    fn added_feed_appends_once() {
        let followed = vec![feed("a", "A")];
        assert_eq!(
            followed_with_added(&followed, &feed("b", "B")),
            vec![feed("a", "A"), feed("b", "B")]
        );
        // Followed again by save time: the existing entry stays.
        assert_eq!(
            followed_with_added(&followed, &feed("a", "A2")),
            vec![feed("a", "A")]
        );
    }

    #[test]
    fn merge_remembered_order_cases() {
        // Nothing remembered or nothing included: ids unchanged.
        assert_eq!(
            merge_remembered_order(&strings(&["a", "b"]), &[], |_| true),
            strings(&["a", "b"])
        );
        assert_eq!(
            merge_remembered_order(&strings(&["a"]), &strings(&["x", "a"]), |_| false),
            strings(&["a"])
        );
        // Removed items return after their last present neighbor;
        // leading ones go first, in remembered order.
        assert_eq!(
            merge_remembered_order(
                &strings(&["b", "d"]),
                &strings(&["a", "b", "c", "d", "e"]),
                |_| true
            ),
            strings(&["a", "b", "c", "d", "e"])
        );
        // A remembered duplicate is inserted once.
        assert_eq!(
            merge_remembered_order(&strings(&["b"]), &strings(&["a", "a", "b"]), |_| true),
            strings(&["a", "b"])
        );
        // Excluded items do not become anchors.
        assert_eq!(
            merge_remembered_order(&strings(&["b"]), &strings(&["x", "a", "b"]), |id| id != "x"),
            strings(&["a", "b"])
        );
    }

    #[test]
    fn removal_prompts() {
        let followed = vec![feed("a", "A"), feed("b", "")];
        assert_eq!(removal_prompt(&[], &followed), RemovalPrompt::None);
        assert_eq!(
            removal_prompt(&strings(&["a"]), &followed),
            RemovalPrompt::Single {
                channel_name: "A".to_string()
            }
        );
        assert_eq!(
            removal_prompt(&strings(&["b"]), &followed),
            RemovalPrompt::Single {
                channel_name: "b".to_string()
            }
        );
        assert_eq!(
            removal_prompt(&strings(&["gone"]), &followed),
            RemovalPrompt::Single {
                channel_name: "gone".to_string()
            }
        );
        assert_eq!(
            removal_prompt(&strings(&["a", "b"]), &followed),
            RemovalPrompt::Selected { count: 2 }
        );
    }

    #[test]
    fn removal_and_undo_round_trip() {
        let followed = vec![
            feed("a", "A"),
            feed("b", "B"),
            feed("c", "C"),
            feed("d", "D"),
        ];
        let plan = plan_removal(&followed, &strings(&["b", "d"]), &[]).unwrap();
        assert_eq!(plan.removed, vec![feed("b", "B"), feed("d", "D")]);
        assert_eq!(plan.remaining, vec![feed("a", "A"), feed("c", "C")]);
        assert_eq!(plan.remembered_order, strings(&["a", "b", "c", "d"]));

        // Undoing one removal first still leaves the other its place.
        let plan2 = plan_removal(&followed, &strings(&["b"]), &plan.remembered_order).unwrap();
        let restored = undo_removal(&plan2.remaining, &plan2.removed, &plan2.remembered_order);
        assert_eq!(restored, Some(followed.clone()));

        assert_eq!(plan_removal(&followed, &strings(&["gone"]), &[]), None);
        assert_eq!(plan_removal(&followed, &[], &[]), None);
    }

    #[test]
    fn undo_keeps_refollowed_and_appends_unknown() {
        // b was followed again meanwhile with a new title: it stays.
        let followed = vec![feed("a", "A"), feed("b", "B new"), feed("c", "C")];
        let removed = vec![feed("b", "B")];
        assert_eq!(
            undo_removal(&followed, &removed, &strings(&["a", "b", "c"])),
            None
        );
        // No remembered order holds the removed feed: it goes last.
        let restored = undo_removal(&followed, &[feed("z", "Z")], &[]);
        assert_eq!(
            restored,
            Some(vec![
                feed("a", "A"),
                feed("b", "B new"),
                feed("c", "C"),
                feed("z", "Z")
            ])
        );
        // Nothing removed and nothing remembered: no save.
        assert_eq!(undo_removal(&followed, &[], &[]), None);
    }
}

//! A hashtag feed's Shorts tab, ported from `hasHashtagShortsTab`,
//! `getHashtagShortsTab`, and `getHashtagShortsLocal` in
//! `src/renderer/helpers/api/local.js`.
//!
//! Caller boundary: the youtubei.js hashtag feed stays with the
//! caller, which hands in its tabs in page order with each tab
//! endpoint's metadata URL, and calls the chosen tab's endpoint
//! itself. YouTube lists only a few videos on a hashtag's main tab,
//! without a continuation, and paginates its Shorts tab, which is
//! why the Shorts tab is fetched on its own. No JavaScript unit test
//! covers this selection directly, so the tests follow the source
//! branches.

/// One tab of a hashtag page: `tab.endpoint.metadata.url`, missing
/// when the endpoint carries no metadata URL.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HashtagTab<'a> {
    pub endpoint_url: Option<&'a str>,
}

/// `getHashtagShortsTab`: the first tab whose endpoint URL ends in
/// `/shorts`, as an index into `tabs`. A feed without a contents
/// memo, or without such a tab, has none; the caller passes an empty
/// slice for a missing memo, as `?.getType(...)` then finds nothing.
/// The match is the source's plain suffix test, so a URL merely
/// ending in the word, such as `/all-shorts`, does not count, while
/// a longer path ending in `/shorts` does.
pub fn hashtag_shorts_tab(tabs: &[HashtagTab<'_>]) -> Option<usize> {
    tabs.iter()
        .position(|tab| tab.endpoint_url.is_some_and(|url| url.ends_with("/shorts")))
}

/// `hasHashtagShortsTab`: whether the feed has a Shorts tab to
/// paginate.
pub fn has_hashtag_shorts_tab(tabs: &[HashtagTab<'_>]) -> bool {
    hashtag_shorts_tab(tabs).is_some()
}

/// What `getHashtagShortsLocal` does: call the Shorts tab's endpoint
/// and wrap the answer as a feed. Without a Shorts tab the source
/// would call through `undefined` and throw, so callers ask
/// [`has_hashtag_shorts_tab`] first; that case comes back as
/// [`HashtagShortsPlan::NoShortsTab`] here instead of a throw.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HashtagShortsPlan {
    /// Call this tab's endpoint with the feed's actions.
    CallTab(usize),
    NoShortsTab,
}

/// The plan for fetching a hashtag's Shorts.
pub fn hashtag_shorts_plan(tabs: &[HashtagTab<'_>]) -> HashtagShortsPlan {
    match hashtag_shorts_tab(tabs) {
        Some(index) => HashtagShortsPlan::CallTab(index),
        None => HashtagShortsPlan::NoShortsTab,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tab(url: Option<&str>) -> HashtagTab<'_> {
        HashtagTab { endpoint_url: url }
    }

    #[test]
    fn finds_the_first_shorts_tab() {
        let tabs = [
            tab(Some("/hashtag/cats")),
            tab(Some("/hashtag/cats/shorts")),
            tab(Some("/hashtag/dogs/shorts")),
        ];
        assert_eq!(hashtag_shorts_tab(&tabs), Some(1));
        assert!(has_hashtag_shorts_tab(&tabs));
        assert_eq!(hashtag_shorts_plan(&tabs), HashtagShortsPlan::CallTab(1));
    }

    #[test]
    fn a_feed_without_a_shorts_tab_has_none() {
        let tabs = [tab(Some("/hashtag/cats")), tab(None)];
        assert_eq!(hashtag_shorts_tab(&tabs), None);
        assert!(!has_hashtag_shorts_tab(&tabs));
        assert_eq!(hashtag_shorts_plan(&tabs), HashtagShortsPlan::NoShortsTab);
        // No contents memo at all.
        assert_eq!(hashtag_shorts_tab(&[]), None);
        assert!(!has_hashtag_shorts_tab(&[]));
    }

    #[test]
    fn only_a_trailing_shorts_segment_counts() {
        // The suffix test is literal: a query after it, a longer
        // final segment, and a bare word all miss.
        for url in [
            "/hashtag/cats/shorts?hl=en",
            "/hashtag/cats/all-shorts",
            "/hashtag/cats/shorts/",
            "shorts",
            "",
        ] {
            assert_eq!(hashtag_shorts_tab(&[tab(Some(url))]), None, "{url}");
        }
        // Any path ending in the segment counts, even a short one.
        assert_eq!(hashtag_shorts_tab(&[tab(Some("/shorts"))]), Some(0));
        assert_eq!(
            hashtag_shorts_tab(&[tab(Some("https://www.youtube.com/hashtag/cats/shorts"))]),
            Some(0)
        );
    }
}

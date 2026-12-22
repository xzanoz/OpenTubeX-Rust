//! Loading a hashtag page, ported from `getHashtagLocal`,
//! `hasHashtagShortsTab` / `getHashtagShortsTab`, and
//! `getHashtagShortsLocal` in `src/renderer/helpers/api/local.js`.
//! The header parsing is already ported in `local_hashtag_header`.
//!
//! Caller boundary: creating the Innertube session, fetching the
//! hashtag feed, and calling a tab's endpoint stay with the caller,
//! which feeds each tab's endpoint URL in. A tab without an endpoint
//! URL is `None`. There is no JavaScript unit test for these
//! helpers, so the tests follow the source branches.

/// How the hashtag session is created. YouTube returns empty pages
/// when continuing the Shorts tab with a locally generated session,
/// so the session is generated remotely, and the caller's signal
/// also covers the hashtag's continuations.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HashtagRequestPlan<'a> {
    /// The hashtag exactly as given: no `#` is added or stripped and
    /// nothing is trimmed.
    pub hashtag: &'a str,
    pub generate_session_locally: bool,
}

pub fn hashtag_request_plan(hashtag: &str) -> HashtagRequestPlan<'_> {
    HashtagRequestPlan {
        hashtag,
        generate_session_locally: false,
    }
}

/// The suffix that names the Shorts tab. Tabs are matched by URL
/// because their titles are localized.
pub const SHORTS_TAB_URL_SUFFIX: &str = "/shorts";

/// The index of the Shorts tab: the first tab whose endpoint URL
/// ends with `/shorts`, as a plain suffix match.
pub fn shorts_tab_index(tab_urls: &[Option<&str>]) -> Option<usize> {
    tab_urls
        .iter()
        .position(|url| url.is_some_and(|url| url.ends_with(SHORTS_TAB_URL_SUFFIX)))
}

/// Whether the hashtag page has a Shorts tab at all.
pub fn has_shorts_tab(tab_urls: &[Option<&str>]) -> bool {
    shorts_tab_index(tab_urls).is_some()
}

/// Which tab `getHashtagShortsLocal` loads: YouTube lists only a
/// few videos on a hashtag's main tab, without a continuation, and
/// paginates its Shorts tab. `None` mirrors the source calling the
/// endpoint of a tab that is not there, which throws; callers check
/// [`has_shorts_tab`] first.
pub fn shorts_load_tab(tab_urls: &[Option<&str>]) -> Option<usize> {
    shorts_tab_index(tab_urls)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_hashtag_passes_through_and_the_session_is_remote() {
        let plan = hashtag_request_plan("#lofi");
        assert_eq!(plan.hashtag, "#lofi");
        assert!(!plan.generate_session_locally);
        assert_eq!(hashtag_request_plan(" lofi ").hashtag, " lofi ");
        assert_eq!(hashtag_request_plan("").hashtag, "");
    }

    #[test]
    fn the_first_shorts_url_wins() {
        let tabs = [
            Some("https://www.youtube.com/hashtag/lofi"),
            None,
            Some("https://www.youtube.com/hashtag/lofi/shorts"),
            Some("https://www.youtube.com/hashtag/other/shorts"),
        ];
        assert_eq!(shorts_tab_index(&tabs), Some(2));
        assert!(has_shorts_tab(&tabs));
        assert_eq!(shorts_load_tab(&tabs), Some(2));
    }

    #[test]
    fn only_the_exact_suffix_counts() {
        for url in [
            "https://www.youtube.com/hashtag/lofi/shorts/",
            "https://www.youtube.com/hashtag/lofi/SHORTS",
            "https://www.youtube.com/hashtag/lofi/shorts?foo=bar",
            "https://www.youtube.com/hashtag/lofishorts",
            "",
        ] {
            assert_eq!(shorts_tab_index(&[Some(url)]), None, "{url}");
        }
        // A bare suffix still ends with it, as `endsWith` sees it.
        assert_eq!(shorts_tab_index(&[Some("/shorts")]), Some(0));
    }

    #[test]
    fn no_shorts_tab_means_no_load() {
        assert_eq!(shorts_tab_index(&[]), None);
        assert!(!has_shorts_tab(&[
            None,
            Some("https://www.youtube.com/hashtag/lofi")
        ]));
        assert_eq!(shorts_load_tab(&[None]), None);
    }
}

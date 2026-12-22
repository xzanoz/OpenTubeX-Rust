//! Trending region requests, ported from `getTrendingInfo` and
//! `getTrendingInfoLocal` in `src/renderer/views/Trending/Trending.vue`.
//! Tests mirror `tests/unit/trending-region-requests.test.mjs`.
//!
//! Caller boundary: the caller performs the fetch, commits the cache and
//! timestamp, shows toasts, and restores focus. This module only decides
//! whether a request may start and what its completion means, so a result
//! for a region changed while loading is discarded and refetched.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Category {
    Gaming,
    Music,
    Sports,
    Podcasts,
}

impl Category {
    fn index(self) -> usize {
        match self {
            Category::Gaming => 0,
            Category::Music => 1,
            Category::Sports => 2,
            Category::Podcasts => 3,
        }
    }
}

/// What starting a request requires of the caller.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Started {
    pub category: Category,
    pub region: String,
    /// A refresh clears the category's cache before fetching.
    pub clear_cache: bool,
}

/// What a finished request requires of the caller.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Completion {
    /// Commit the results for this category and region, and stamp the refresh.
    Commit,
    /// Record the load error; toast only when the category is still current.
    RecordError { toast: bool },
    /// The region changed while loading: discard silently and refetch.
    DiscardAndRefetch,
    /// The region changed and another tab is current: discard silently.
    Discard,
}

#[derive(Clone, Debug)]
pub struct TrendingRequests {
    pub region: String,
    pub current_tab: Category,
    pub backend_supported: bool,
    loading: [bool; 4],
    pub error: [bool; 4],
}

impl TrendingRequests {
    pub fn new(region: impl Into<String>, current_tab: Category) -> Self {
        Self {
            region: region.into(),
            current_tab,
            backend_supported: true,
            loading: [false; 4],
            error: [false; 4],
        }
    }

    pub fn is_loading(&self, category: Category) -> bool {
        self.loading[category.index()]
    }

    /// `getTrendingInfo`: no request while the category loads or the backend
    /// is unsupported.
    pub fn start(&mut self, refresh: bool) -> Option<Started> {
        let category = self.current_tab;
        if self.loading[category.index()] || !self.backend_supported {
            return None;
        }
        self.loading[category.index()] = true;
        self.error[category.index()] = false;
        Some(Started {
            category,
            region: self.region.clone(),
            clear_cache: refresh,
        })
    }

    /// The request for `started` resolved (`ok`) or rejected. Loading always
    /// clears, as in the JS `finally`.
    pub fn finish(&mut self, started: &Started, ok: bool) -> Completion {
        self.loading[started.category.index()] = false;
        if started.region != self.region {
            return if self.current_tab == started.category {
                Completion::DiscardAndRefetch
            } else {
                Completion::Discard
            };
        }
        if ok {
            Completion::Commit
        } else {
            self.error[started.category.index()] = true;
            Completion::RecordError {
                toast: self.current_tab == started.category,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_request_for_a_region_changed_while_loading_is_discarded_and_refetched() {
        for ok in [true, false] {
            let mut trending = TrendingRequests::new("DE", Category::Gaming);
            let first = trending.start(false).unwrap();
            assert_eq!(
                (first.region.as_str(), first.category),
                ("DE", Category::Gaming)
            );
            trending.region = "US".into();
            assert_eq!(trending.finish(&first, ok), Completion::DiscardAndRefetch);
            assert!(!trending.error[Category::Gaming.index()]);
            assert!(!trending.is_loading(Category::Gaming));

            let second = trending.start(false).unwrap();
            assert_eq!(second.region, "US");
            assert_eq!(trending.finish(&second, true), Completion::Commit);
        }
    }

    #[test]
    fn current_region_failure_records_the_error_and_toasts() {
        let mut trending = TrendingRequests::new("US", Category::Music);
        let started = trending.start(true).unwrap();
        assert!(started.clear_cache);
        // A second start while loading is refused.
        assert_eq!(trending.start(false), None);
        assert_eq!(
            trending.finish(&started, false),
            Completion::RecordError { toast: true }
        );
        assert!(trending.error[Category::Music.index()]);
    }

    #[test]
    fn unsupported_backend_and_tab_change() {
        let mut trending = TrendingRequests::new("DE", Category::Gaming);
        trending.backend_supported = false;
        assert_eq!(trending.start(false), None);
        trending.backend_supported = true;
        let started = trending.start(false).unwrap();
        trending.region = "US".into();
        trending.current_tab = Category::Sports;
        assert_eq!(trending.finish(&started, true), Completion::Discard);
    }
}

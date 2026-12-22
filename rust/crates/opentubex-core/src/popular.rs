//! Popular feed page state, ported from
//! `src/renderer/views/Popular/Popular.vue`.
//!
//! Caller boundary: the caller owns fetching the Invidious popular
//! feed, the store cache and refresh timestamp, relative-time
//! formatting, and the error toast. It feeds the cached result count
//! in and applies the state transitions below. No JavaScript unit
//! test covers this view, so the tests cover the source branches
//! directly.

/// The cached popular results as JavaScript holds them: the store
/// getter returns an array or `null`; `undefined` is kept distinct
/// because the component tests it differently.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PopularCache {
    Null,
    Undefined,
    Items(usize),
}

/// What the template body shows, in `v-if` order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PopularView {
    Loader,
    Results,
    Empty,
    LoadError,
    /// No branch matches: loading finished without results, a load,
    /// or a failure. The template renders nothing.
    Blank,
}

/// The component state: shown result count plus the three flags.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PopularState {
    pub shown_count: usize,
    pub is_loading: bool,
    pub has_loaded: bool,
    pub load_failed: bool,
}

impl PopularState {
    /// Setup: `shownResults` is the cache or an empty array (both
    /// `null` and `undefined` are falsy), `hasLoaded` is whether
    /// the cache is not exactly `null` (so `undefined` counts as
    /// loaded), and nothing is loading or failed yet.
    pub fn from_cache(cache: PopularCache) -> Self {
        Self {
            shown_count: match cache {
                PopularCache::Items(count) => count,
                PopularCache::Null | PopularCache::Undefined => 0,
            },
            is_loading: false,
            has_loaded: cache != PopularCache::Null,
            load_failed: false,
        }
    }

    /// `onMounted`: fetch only when nothing is shown, so a warm
    /// cache skips the fetch and an empty cached array refetches.
    pub fn fetches_on_mount(&self) -> bool {
        self.shown_count == 0
    }

    /// `fetchPopularInfo` start: loading, and `hasLoaded` cleared.
    /// `loadFailed` and the shown results are left as they were.
    pub fn begin_fetch(&mut self) {
        self.is_loading = true;
        self.has_loaded = false;
    }

    /// Fetch success: the caller also stamps the refresh time and
    /// caches these items; here the shown results replace the old
    /// ones and loading ends loaded. `loadFailed` is not cleared.
    pub fn fetch_succeeded(&mut self, item_count: usize) {
        self.shown_count = item_count;
        self.has_loaded = true;
        self.is_loading = false;
    }

    /// Fetch failure: loading ends failed; shown results and
    /// `hasLoaded` stay as the fetch start left them.
    pub fn fetch_failed(&mut self) {
        self.is_loading = false;
        self.load_failed = true;
    }

    /// The template branch: loader while loading, then results,
    /// then the empty message once loaded, then the error message.
    pub fn view(&self) -> PopularView {
        if self.is_loading {
            PopularView::Loader
        } else if self.shown_count > 0 {
            PopularView::Results
        } else if self.has_loaded {
            PopularView::Empty
        } else if self.load_failed {
            PopularView::LoadError
        } else {
            PopularView::Blank
        }
    }

    /// The refresh widget is disabled while loading, and the feed
    /// refresh shortcut only fires when not loading.
    pub fn refresh_enabled(&self) -> bool {
        !self.is_loading
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn null_cache_starts_unloaded_and_fetches() {
        let state = PopularState::from_cache(PopularCache::Null);
        assert_eq!(state.shown_count, 0);
        assert!(!state.has_loaded);
        assert!(state.fetches_on_mount());
        assert_eq!(state.view(), PopularView::Blank);
    }

    #[test]
    fn undefined_cache_counts_as_loaded_but_still_fetches() {
        let state = PopularState::from_cache(PopularCache::Undefined);
        assert_eq!(state.shown_count, 0);
        assert!(state.has_loaded);
        assert!(state.fetches_on_mount());
        assert_eq!(state.view(), PopularView::Empty);
    }

    #[test]
    fn warm_cache_shows_results_without_fetching() {
        let state = PopularState::from_cache(PopularCache::Items(12));
        assert!(state.has_loaded);
        assert!(!state.fetches_on_mount());
        assert_eq!(state.view(), PopularView::Results);
    }

    #[test]
    fn empty_cached_array_refetches() {
        let state = PopularState::from_cache(PopularCache::Items(0));
        assert!(state.has_loaded);
        assert!(state.fetches_on_mount());
        assert_eq!(state.view(), PopularView::Empty);
    }

    #[test]
    fn successful_fetch_replaces_results_and_loads() {
        let mut state = PopularState::from_cache(PopularCache::Null);
        state.begin_fetch();
        assert_eq!(state.view(), PopularView::Loader);
        assert!(!state.refresh_enabled());
        state.fetch_succeeded(3);
        assert_eq!(state.shown_count, 3);
        assert!(state.has_loaded);
        assert!(state.refresh_enabled());
        assert_eq!(state.view(), PopularView::Results);
    }

    #[test]
    fn successful_empty_fetch_shows_empty_message() {
        let mut state = PopularState::from_cache(PopularCache::Null);
        state.begin_fetch();
        state.fetch_succeeded(0);
        assert_eq!(state.view(), PopularView::Empty);
    }

    #[test]
    fn failed_fetch_shows_error_and_keeps_old_results() {
        let mut state = PopularState::from_cache(PopularCache::Items(2));
        state.begin_fetch();
        assert!(!state.has_loaded);
        state.fetch_failed();
        assert!(state.load_failed);
        assert_eq!(state.shown_count, 2);
        assert_eq!(state.view(), PopularView::Results);

        let mut cold = PopularState::from_cache(PopularCache::Null);
        cold.begin_fetch();
        cold.fetch_failed();
        assert_eq!(cold.view(), PopularView::LoadError);
    }

    #[test]
    fn retry_after_failure_keeps_failed_flag_until_success_branch() {
        let mut state = PopularState::from_cache(PopularCache::Null);
        state.begin_fetch();
        state.fetch_failed();
        state.begin_fetch();
        assert!(state.load_failed);
        assert_eq!(state.view(), PopularView::Loader);
        state.fetch_succeeded(0);
        assert!(state.load_failed);
        assert_eq!(state.view(), PopularView::Empty);
    }
}

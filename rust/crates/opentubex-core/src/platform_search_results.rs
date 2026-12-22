//! The pure search-state decisions of
//! `src/renderer/components/PlatformSearchResults/PlatformSearchResults.vue`:
//! which of the loader, error, next-page button, and end-of-results
//! line shows, and the generation guard that drops stale pages.
//!
//! Caller boundary: Vue reactivity and rendering, i18n, the store,
//! the platform search itself (network), browser-check detection,
//! error appearance, and merging appended results
//! (`appendPlatformResults`) stay with the caller, which supplies
//! the flags and the merged page. There is no JavaScript unit test
//! for this component, so the tests below follow its code.
//! Preserved quirks: a stale page or error changes nothing, not
//! even the loading flag; a fresh search clears results and
//! continuation but a next-page search keeps both until its page
//! lands; and the retry button shows for a later page only when
//! the failure is a browser check the user can pass.

/// What a failed page shows above the results.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlatformSearchErrorMessage {
    /// `Platforms.Browser Check`: the failure can be passed.
    BrowserCheck,
    /// `Platforms.Load Error`: any other failure.
    LoadError,
}

/// The loader replaces everything only while the first page loads;
/// later pages keep the results on screen.
pub fn show_loader(loading: bool, result_count: usize) -> bool {
    loading && result_count == 0
}

/// The error message is compact when results already show below it.
pub fn error_is_compact(result_count: usize) -> bool {
    result_count > 0
}

/// Which error message shows, from whether the failure is a
/// browser check the user can pass.
pub fn error_message(can_pass_browser_check: bool) -> PlatformSearchErrorMessage {
    if can_pass_browser_check {
        PlatformSearchErrorMessage::BrowserCheck
    } else {
        PlatformSearchErrorMessage::LoadError
    }
}

/// The retry button: always for a failed first page, and for a
/// failed later page only when a browser check failed it (later
/// pages otherwise retry through their next-page button).
pub fn show_retry(result_count: usize, can_pass_browser_check: bool) -> bool {
    result_count == 0 || can_pass_browser_check
}

/// The next-page button shows while a continuation remains.
pub fn show_next_page(has_continuation: bool) -> bool {
    has_continuation
}

/// The end-of-results line: no continuation and no error. It is
/// the `v-else-if` of the next-page button, so an error with no
/// continuation shows neither.
pub fn show_no_more_results(has_continuation: bool, has_error: bool) -> bool {
    !has_continuation && !has_error
}

/// The next-page wrapper's key, which restarts its auto-loading
/// whenever the search identity or revision changes.
pub fn auto_load_key(platform_id: &str, search_type: &str, query: &str, revision: u64) -> String {
    format!("{platform_id}:{search_type}:{query}:{revision}")
}

/// Whether `loadMore` may start: not already loading, and a
/// continuation remains.
pub fn can_load_more(loading: bool, has_continuation: bool) -> bool {
    !loading && has_continuation
}

/// A failed page: what failed, and whether it was a later page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlatformSearchError<E> {
    /// The failure itself.
    pub cause: E,
    /// Whether the failed search was loading a later page; the
    /// retry button repeats that same search.
    pub more: bool,
}

/// The component's search state: results, continuation, loading,
/// the last error, and the generation counter.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlatformSearchState<R, E> {
    /// Results on screen.
    pub results: Vec<R>,
    /// Continuation for the next page, if any.
    pub continuation: Option<String>,
    /// Whether a search is running.
    pub loading: bool,
    /// The last page's failure, if it failed.
    pub error: Option<PlatformSearchError<E>>,
    generation: u64,
}

impl<R, E> Default for PlatformSearchState<R, E> {
    fn default() -> Self {
        Self {
            results: Vec::new(),
            continuation: None,
            loading: false,
            error: None,
            generation: 0,
        }
    }
}

impl<R, E> PlatformSearchState<R, E> {
    /// A fresh component: no results, no continuation, not loading.
    pub fn new() -> Self {
        Self::default()
    }

    /// Starts a search and returns its generation token. Loading
    /// starts and the error clears; a fresh search also clears the
    /// results and continuation, a later-page search keeps them.
    pub fn begin_search(&mut self, more: bool) -> u64 {
        self.generation += 1;
        self.loading = true;
        self.error = None;
        if !more {
            self.results.clear();
            self.continuation = None;
        }
        self.generation
    }

    /// The continuation a search passes to the platform: the stored
    /// one for a later page, none for a fresh search.
    pub fn request_continuation(&self, more: bool) -> Option<&str> {
        if more {
            self.continuation.as_deref()
        } else {
            None
        }
    }

    /// Applies a landed page unless a newer search superseded it,
    /// in which case nothing changes. `merge` is the caller's
    /// append of the page onto the current results, used only for
    /// a later page; a fresh page replaces the results.
    pub fn apply_page(
        &mut self,
        generation: u64,
        more: bool,
        page_results: Vec<R>,
        continuation: Option<String>,
        merge: impl FnOnce(&[R], Vec<R>) -> Vec<R>,
    ) -> bool {
        if generation != self.generation {
            return false;
        }
        self.results = if more {
            merge(&self.results, page_results)
        } else {
            page_results
        };
        self.continuation = continuation;
        true
    }

    /// Records a failed page unless a newer search superseded it.
    pub fn apply_error(&mut self, generation: u64, cause: E, more: bool) -> bool {
        if generation != self.generation {
            return false;
        }
        self.error = Some(PlatformSearchError { cause, more });
        true
    }

    /// The search's `finally`: loading clears only for the current
    /// generation, so a stale search finishing does not hide the
    /// loader of the search that replaced it.
    pub fn finish_search(&mut self, generation: u64) {
        if generation == self.generation {
            self.loading = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loader_only_replaces_an_empty_list() {
        assert!(show_loader(true, 0));
        assert!(!show_loader(true, 3));
        assert!(!show_loader(false, 0));
    }

    #[test]
    fn error_presentation_and_retry_visibility() {
        assert!(!error_is_compact(0));
        assert!(error_is_compact(1));
        assert_eq!(
            error_message(true),
            PlatformSearchErrorMessage::BrowserCheck
        );
        assert_eq!(error_message(false), PlatformSearchErrorMessage::LoadError);
        assert!(show_retry(0, false));
        assert!(show_retry(5, true));
        assert!(!show_retry(5, false));
    }

    #[test]
    fn next_page_and_end_of_results_are_exclusive() {
        assert!(show_next_page(true));
        assert!(!show_no_more_results(true, false));
        assert!(show_no_more_results(false, false));
        assert!(!show_no_more_results(false, true));
        assert!(can_load_more(false, true));
        assert!(!can_load_more(true, true));
        assert!(!can_load_more(false, false));
    }

    #[test]
    fn auto_load_key_names_the_search() {
        assert_eq!(
            auto_load_key("peertube", "videos", "cats", 2),
            "peertube:videos:cats:2"
        );
    }

    #[test]
    fn fresh_search_clears_and_later_page_keeps() {
        let mut state: PlatformSearchState<i32, &str> = PlatformSearchState::new();
        let first = state.begin_search(false);
        assert!(state.apply_page(
            first,
            false,
            vec![1, 2],
            Some("next".to_owned()),
            |_, page| page
        ));
        state.finish_search(first);
        assert!(!state.loading);
        assert_eq!(state.request_continuation(true), Some("next"));
        assert_eq!(state.request_continuation(false), None);

        let more = state.begin_search(true);
        assert_eq!(state.results, vec![1, 2]);
        assert_eq!(state.continuation.as_deref(), Some("next"));
        assert!(state.apply_page(more, true, vec![3], None, |old, page| {
            old.iter().copied().chain(page).collect()
        }));
        assert_eq!(state.results, vec![1, 2, 3]);
        assert_eq!(state.continuation, None);

        state.begin_search(false);
        assert!(state.results.is_empty());
        assert_eq!(state.continuation, None);
        assert!(state.loading);
    }

    #[test]
    fn stale_generation_changes_nothing() {
        let mut state: PlatformSearchState<i32, &str> = PlatformSearchState::new();
        let stale = state.begin_search(false);
        let current = state.begin_search(false);
        assert!(!state.apply_page(stale, false, vec![9], Some("x".to_owned()), |_, page| page));
        assert!(!state.apply_error(stale, "boom", false));
        state.finish_search(stale);
        assert!(state.loading);
        assert!(state.results.is_empty());
        assert_eq!(state.error, None);

        assert!(state.apply_error(current, "boom", true));
        assert_eq!(
            state.error,
            Some(PlatformSearchError {
                cause: "boom",
                more: true
            })
        );
        state.finish_search(current);
        assert!(!state.loading);
    }
}

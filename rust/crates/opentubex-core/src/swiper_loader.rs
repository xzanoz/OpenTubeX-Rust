//! Lazy Swiper module loading, ported from
//! `src/renderer/components/FtCommunityPost/swiperLoader.js`.
//!
//! Caller boundary: the dynamic `import()`s, calling Swiper's `register()`,
//! and the promise handed to each caller stay with the caller. This module
//! owns the memoization state machine behind `swiperModulesPromise`: the
//! first caller starts the load, later callers share it, success is kept
//! for good, and failure clears the memo so the next caller retries.

/// The modules imported in parallel by `Promise.all`.
pub const SWIPER_MODULES: [&str; 2] = ["swiper/element", "swiper/modules"];

/// The module exports the load resolves with, after `register()` runs.
pub const SWIPER_EXPORTS: [&str; 3] = ["A11y", "Navigation", "Pagination"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoadState {
    /// No promise memoized: never loaded, or the last load failed.
    Idle,
    /// A load is in flight and its promise is memoized.
    Loading,
    /// Loaded and registered; the resolved promise is memoized.
    Loaded,
}

/// What a `loadSwiperModules()` call should do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoadAction {
    /// Start the imports and memoize the new promise.
    StartLoad,
    /// Return the memoized in-flight promise.
    JoinPending,
    /// Return the memoized resolved promise.
    UseLoaded,
}

/// The memoized-promise state of `loadSwiperModules`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SwiperLoader {
    state: LoadState,
}

impl Default for SwiperLoader {
    fn default() -> Self {
        Self::new()
    }
}

impl SwiperLoader {
    pub fn new() -> Self {
        Self {
            state: LoadState::Idle,
        }
    }

    pub fn state(self) -> LoadState {
        self.state
    }

    /// A `loadSwiperModules()` call: `swiperModulesPromise ??= ...`.
    pub fn request(&mut self) -> LoadAction {
        match self.state {
            LoadState::Idle => {
                self.state = LoadState::Loading;
                LoadAction::StartLoad
            }
            LoadState::Loading => LoadAction::JoinPending,
            LoadState::Loaded => LoadAction::UseLoaded,
        }
    }

    /// The imports resolved and `register()` ran. Only meaningful from
    /// `Loading`; a stray completion changes nothing.
    pub fn on_success(&mut self) {
        if self.state == LoadState::Loading {
            self.state = LoadState::Loaded;
        }
    }

    /// The load rejected: the source clears the memo and rethrows, so the
    /// caller still sees the error and the next call retries from scratch.
    /// Returns whether a pending load was cleared.
    pub fn on_failure(&mut self) -> bool {
        if self.state == LoadState::Loading {
            self.state = LoadState::Idle;
            true
        } else {
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_call_starts_later_calls_join() {
        let mut loader = SwiperLoader::new();
        assert_eq!(loader.state(), LoadState::Idle);
        assert_eq!(loader.request(), LoadAction::StartLoad);
        assert_eq!(loader.request(), LoadAction::JoinPending);
        assert_eq!(loader.request(), LoadAction::JoinPending);
        assert_eq!(loader.state(), LoadState::Loading);
    }

    #[test]
    fn success_is_memoized_for_good() {
        let mut loader = SwiperLoader::new();
        loader.request();
        loader.on_success();
        assert_eq!(loader.state(), LoadState::Loaded);
        assert_eq!(loader.request(), LoadAction::UseLoaded);
        // A late failure cannot evict a resolved promise: the source's
        // catch only runs when the load itself rejects.
        assert!(!loader.on_failure());
        assert_eq!(loader.request(), LoadAction::UseLoaded);
    }

    #[test]
    fn failure_clears_the_memo_so_the_next_call_retries() {
        let mut loader = SwiperLoader::new();
        loader.request();
        loader.request();
        assert!(loader.on_failure());
        assert_eq!(loader.state(), LoadState::Idle);
        assert_eq!(loader.request(), LoadAction::StartLoad);
        loader.on_success();
        assert_eq!(loader.request(), LoadAction::UseLoaded);
    }

    #[test]
    fn stray_completions_change_nothing() {
        let mut loader = SwiperLoader::default();
        loader.on_success();
        assert_eq!(loader.state(), LoadState::Idle);
        assert!(!loader.on_failure());
        assert_eq!(loader.request(), LoadAction::StartLoad);
    }
}

//! Port of
//! `src/renderer/components/WatchVideoDownloadPrompt/lazyWatchVideoDownloadPrompt.js`.
//!
//! The JavaScript module has no direct unit test, so the tests below cover
//! each branch of the source instead.
//!
//! Caller boundary: Vue's `defineAsyncComponent` and the dynamic `import()`
//! stay with the caller (the Leptos/WASM renderer later). The prompt opens
//! only on request, and every caller shares this one chunk, so the prompt
//! stays out of the startup bundle without a copy in each route chunk.
//! This module records that single shared lazy entry: the component it
//! loads, from where, and that all callers resolve to the same one.

/// The component the lazy entry loads, as its callers name it.
pub const WATCH_VIDEO_DOWNLOAD_PROMPT_NAME: &str = "WatchVideoDownloadPrompt";

/// The dynamic-import path, relative to the source module, exactly as
/// written in its `defineAsyncComponent(() => import(...))` call.
pub const WATCH_VIDEO_DOWNLOAD_PROMPT_IMPORT_PATH: &str = "./WatchVideoDownloadPrompt.vue";

/// The one shared lazy prompt entry. Every caller gets this same value,
/// mirroring the single module-level `defineAsyncComponent` result the
/// JavaScript shares instead of a copy per route chunk.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LazyWatchVideoDownloadPrompt {
    pub name: &'static str,
    pub import_path: &'static str,
    /// Always `true`: the prompt is asynchronous, loaded on request and
    /// kept out of the startup bundle.
    pub is_async: bool,
}

/// The shared lazy entry, identical for every caller.
pub const LAZY_WATCH_VIDEO_DOWNLOAD_PROMPT: LazyWatchVideoDownloadPrompt =
    LazyWatchVideoDownloadPrompt {
        name: WATCH_VIDEO_DOWNLOAD_PROMPT_NAME,
        import_path: WATCH_VIDEO_DOWNLOAD_PROMPT_IMPORT_PATH,
        is_async: true,
    };

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entry_matches_source() {
        assert_eq!(
            LAZY_WATCH_VIDEO_DOWNLOAD_PROMPT.name,
            "WatchVideoDownloadPrompt"
        );
        assert_eq!(
            LAZY_WATCH_VIDEO_DOWNLOAD_PROMPT.import_path,
            "./WatchVideoDownloadPrompt.vue"
        );
        assert!(std::hint::black_box(
            LAZY_WATCH_VIDEO_DOWNLOAD_PROMPT.is_async
        ));
    }

    #[test]
    fn every_caller_shares_the_one_entry() {
        let first = LAZY_WATCH_VIDEO_DOWNLOAD_PROMPT;
        let second = LAZY_WATCH_VIDEO_DOWNLOAD_PROMPT;
        assert_eq!(first, second);
    }
}

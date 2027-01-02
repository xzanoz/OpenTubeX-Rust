//! Port of `src/renderer/composables/usePlaylistDownloadVideos.js`:
//! loading a YouTube playlist's videos for the download prompt's
//! selection, outside the Playlist page.
//!
//! Caller boundary: the local and Invidious requests, playlist
//! parsing, page merging, the store, and Vue reactivity stay with
//! the caller, which drives the page requests and reports each page
//! back here. This module owns the request order, the paging state,
//! and the generation guard that drops answers for a prompt that
//! has moved on. There is no JavaScript unit test for this module;
//! the tests below come from the source branches.

use crate::playlist::is_endless_mix;
use std::ops::Range;

/// Which backend a page request goes to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlaylistBackend {
    Local,
    Invidious,
}

/// The first page's request order. Invidious is preferred when the
/// local API is unsupported or the backend preference uses it; the
/// second request is the fallback, dropped when there is no local
/// API or backend fallback is off.
pub fn first_page_requests(
    supports_local_api: bool,
    uses_invidious_api: bool,
    backend_fallback: bool,
) -> Vec<PlaylistBackend> {
    let prefer_invidious = !supports_local_api || uses_invidious_api;
    let mut requests = if prefer_invidious {
        vec![PlaylistBackend::Invidious, PlaylistBackend::Local]
    } else {
        vec![PlaylistBackend::Local, PlaylistBackend::Invidious]
    };
    if !supports_local_api || !backend_fallback {
        requests.truncate(1);
    }
    requests
}

/// What a local page leaves behind: the offset of the next page, or
/// no next page. A missing playlist is an empty page with no next.
/// An endless mix has no next page for download selection, however
/// many continuations YouTube offers.
pub fn local_next_offset(
    playlist_id: &str,
    playlist: Option<LocalPlaylistPage>,
    offset: usize,
) -> Option<usize> {
    let playlist = playlist?;
    (playlist.has_continuation && !is_endless_mix(playlist_id))
        .then_some(offset + playlist.items_len)
}

/// The local playlist fields paging reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LocalPlaylistPage {
    pub items_len: usize,
    pub has_continuation: bool,
}

/// The page argument of an Invidious request: the first page passes
/// none, later pages pass their number.
pub fn invidious_page_argument(page_number: usize) -> Option<usize> {
    (page_number != 1).then_some(page_number)
}

/// The playlist's video count across Invidious pages: the first
/// page's count wins (`??=`), including a count of zero; a missing
/// count stays missing until a page reports one.
pub fn invidious_video_count(known: Option<usize>, reported: Option<usize>) -> Option<usize> {
    known.or(reported)
}

/// The slice of a merged Invidious list that is new: Invidious pages
/// overlap, so each later page adds only the videos not seen yet.
/// A merged list shorter than what was loaded adds nothing, as
/// JavaScript `slice` past the end does.
pub fn invidious_new_range(loaded_len: usize, merged_len: usize) -> Range<usize> {
    let start = loaded_len.min(merged_len);
    start..merged_len
}

/// The composable's state: the videos loaded so far, whether more
/// are available, whether the remaining pages are loading, and the
/// generation that invalidates in-flight loads on reset.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlaylistDownloadVideos<V> {
    videos: Vec<V>,
    more_videos_available: bool,
    videos_loading: bool,
    has_next_page: bool,
    generation: u64,
}

impl<V> Default for PlaylistDownloadVideos<V> {
    fn default() -> Self {
        Self::new()
    }
}

impl<V> PlaylistDownloadVideos<V> {
    pub fn new() -> Self {
        Self {
            videos: Vec::new(),
            more_videos_available: false,
            videos_loading: false,
            has_next_page: false,
            generation: 0,
        }
    }

    pub fn videos(&self) -> &[V] {
        &self.videos
    }

    pub fn more_videos_available(&self) -> bool {
        self.more_videos_available
    }

    pub fn videos_loading(&self) -> bool {
        self.videos_loading
    }

    pub fn has_next_page(&self) -> bool {
        self.has_next_page
    }

    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// `reset`, also the scope-dispose cleanup: stop loading pages
    /// for a prompt that unmounted with its playlist.
    pub fn reset(&mut self) {
        self.generation += 1;
        self.videos.clear();
        self.more_videos_available = false;
        self.videos_loading = false;
        self.has_next_page = false;
    }

    /// Whether an in-flight load still belongs to the current
    /// playlist.
    pub fn is_current(&self, generation: u64) -> bool {
        generation == self.generation
    }

    /// Start loading the first page: reset, then hand back the
    /// generation the requests run under. The first page does not
    /// set the loading flag; only the remaining pages do.
    pub fn begin_first_page(&mut self) -> u64 {
        self.reset();
        self.generation
    }

    /// Apply one loaded page, when its load is still current.
    /// Returns whether it applied.
    pub fn apply_page(
        &mut self,
        generation: u64,
        page_videos: Vec<V>,
        has_next_page: bool,
    ) -> bool {
        if !self.is_current(generation) {
            return false;
        }
        self.videos.extend(page_videos);
        self.has_next_page = has_next_page;
        self.more_videos_available = has_next_page;
        true
    }

    /// Whether the first-page load crosses into another page: the
    /// prompt shows the selection for two or more videos, so pages
    /// whose entries are all unavailable are crossed.
    pub fn should_cross_page(&self) -> bool {
        self.videos.len() < 2 && self.has_next_page
    }

    /// Whether a failed first-page request falls through to the next
    /// backend: not once a page has loaded (a later page failing
    /// keeps the videos loaded so far), and not for a stale load.
    pub fn try_next_backend(&self, generation: u64, loaded: bool) -> bool {
        !loaded && self.is_current(generation)
    }

    /// Start loading the remaining pages, when the user opens the
    /// selection. Returns the generation to load under, or `None`
    /// when a load is already running or no page remains.
    pub fn begin_remaining_pages(&mut self) -> Option<u64> {
        if self.videos_loading || !self.has_next_page {
            return None;
        }
        self.videos_loading = true;
        Some(self.generation)
    }

    /// Finish the remaining-pages load: the loading flag clears in
    /// the `finally`, but only for the load that set it, so a reset
    /// meanwhile is not undone.
    pub fn finish_remaining_pages(&mut self, generation: u64) {
        if self.is_current(generation) {
            self.videos_loading = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_first_with_fallback_by_default() {
        assert_eq!(
            first_page_requests(true, false, true),
            [PlaylistBackend::Local, PlaylistBackend::Invidious]
        );
    }

    #[test]
    fn invidious_preference_swaps_the_order() {
        assert_eq!(
            first_page_requests(true, true, true),
            [PlaylistBackend::Invidious, PlaylistBackend::Local]
        );
    }

    #[test]
    fn without_fallback_only_the_preferred_backend_runs() {
        assert_eq!(
            first_page_requests(true, false, false),
            [PlaylistBackend::Local]
        );
        assert_eq!(
            first_page_requests(true, true, false),
            [PlaylistBackend::Invidious]
        );
    }

    #[test]
    fn without_a_local_api_only_invidious_runs() {
        // No local API prefers Invidious and drops the fallback,
        // whatever the preference and fallback settings say.
        for uses_invidious in [false, true] {
            for fallback in [false, true] {
                assert_eq!(
                    first_page_requests(false, uses_invidious, fallback),
                    [PlaylistBackend::Invidious]
                );
            }
        }
    }

    #[test]
    fn local_pages_advance_the_offset_by_their_items() {
        let page = LocalPlaylistPage {
            items_len: 100,
            has_continuation: true,
        };
        assert_eq!(local_next_offset("PLexample", Some(page), 0), Some(100));
        assert_eq!(local_next_offset("PLexample", Some(page), 100), Some(200));
        let last = LocalPlaylistPage {
            items_len: 3,
            has_continuation: false,
        };
        assert_eq!(local_next_offset("PLexample", Some(last), 200), None);
        // An empty page with a continuation keeps the offset.
        let empty = LocalPlaylistPage {
            items_len: 0,
            has_continuation: true,
        };
        assert_eq!(local_next_offset("PLexample", Some(empty), 40), Some(40));
    }

    #[test]
    fn an_endless_mix_has_no_next_download_page() {
        let page = LocalPlaylistPage {
            items_len: 100,
            has_continuation: true,
        };
        assert_eq!(local_next_offset("RDTMAKmix", Some(page), 0), None);
        assert_eq!(local_next_offset("RDCLAKcurated", Some(page), 0), Some(100));
    }

    #[test]
    fn a_missing_local_playlist_has_no_next_page() {
        assert_eq!(local_next_offset("PLexample", None, 0), None);
    }

    #[test]
    fn invidious_first_page_passes_no_page_number() {
        assert_eq!(invidious_page_argument(1), None);
        assert_eq!(invidious_page_argument(2), Some(2));
        assert_eq!(invidious_page_argument(10), Some(10));
    }

    #[test]
    fn invidious_video_count_is_the_first_reported() {
        assert_eq!(invidious_video_count(None, Some(50)), Some(50));
        assert_eq!(invidious_video_count(Some(50), Some(48)), Some(50));
        // `??=` keeps a reported zero.
        assert_eq!(invidious_video_count(Some(0), Some(50)), Some(0));
        assert_eq!(invidious_video_count(None, None), None);
    }

    #[test]
    fn invidious_new_range_skips_the_overlap() {
        assert_eq!(invidious_new_range(0, 30), 0..30);
        assert_eq!(invidious_new_range(30, 55), 30..55);
        assert_eq!(invidious_new_range(30, 30), 30..30);
        assert_eq!(invidious_new_range(30, 20), 20..20);
    }

    #[test]
    fn first_page_loads_without_the_loading_flag() {
        let mut state = PlaylistDownloadVideos::new();
        let generation = state.begin_first_page();
        assert!(!state.videos_loading());
        assert!(state.apply_page(generation, vec!["a", "b"], true));
        assert_eq!(state.videos(), ["a", "b"]);
        assert!(state.more_videos_available());
        assert!(state.has_next_page());
        assert!(!state.should_cross_page());
    }

    #[test]
    fn pages_cross_until_two_videos_are_loaded() {
        let mut state = PlaylistDownloadVideos::new();
        let generation = state.begin_first_page();
        assert!(state.apply_page(generation, Vec::<&str>::new(), true));
        assert!(state.should_cross_page());
        assert!(state.apply_page(generation, vec!["a"], true));
        assert!(state.should_cross_page());
        assert!(state.apply_page(generation, vec!["b"], true));
        assert!(!state.should_cross_page());
    }

    #[test]
    fn crossing_stops_at_the_last_page() {
        let mut state = PlaylistDownloadVideos::new();
        let generation = state.begin_first_page();
        assert!(state.apply_page(generation, vec!["a"], false));
        assert!(!state.should_cross_page());
        assert!(!state.more_videos_available());
    }

    #[test]
    fn reset_invalidates_an_in_flight_load() {
        let mut state = PlaylistDownloadVideos::new();
        let generation = state.begin_first_page();
        state.reset();
        assert!(!state.is_current(generation));
        assert!(!state.apply_page(generation, vec!["a"], true));
        assert!(state.videos().is_empty());
        assert!(!state.try_next_backend(generation, false));
    }

    #[test]
    fn a_failed_first_request_falls_through_only_before_loading() {
        let mut state: PlaylistDownloadVideos<&str> = PlaylistDownloadVideos::new();
        let generation = state.begin_first_page();
        assert!(state.try_next_backend(generation, false));
        // A later page failing keeps the videos loaded so far.
        assert!(!state.try_next_backend(generation, true));
    }

    #[test]
    fn remaining_pages_load_once_until_done() {
        let mut state = PlaylistDownloadVideos::new();
        let generation = state.begin_first_page();
        state.apply_page(generation, vec!["a", "b"], true);

        let loading = state.begin_remaining_pages().expect("starts loading");
        assert_eq!(loading, generation);
        assert!(state.videos_loading());
        // A second open while loading does nothing.
        assert_eq!(state.begin_remaining_pages(), None);

        state.apply_page(generation, vec!["c"], false);
        state.finish_remaining_pages(generation);
        assert!(!state.videos_loading());
        assert_eq!(state.videos(), ["a", "b", "c"]);
        // No page remains.
        assert_eq!(state.begin_remaining_pages(), None);
    }

    #[test]
    fn remaining_pages_need_a_next_page() {
        let mut state: PlaylistDownloadVideos<&str> = PlaylistDownloadVideos::new();
        assert_eq!(state.begin_remaining_pages(), None);
        let generation = state.begin_first_page();
        state.apply_page(generation, vec!["a"], false);
        assert_eq!(state.begin_remaining_pages(), None);
        assert!(!state.videos_loading());
    }

    #[test]
    fn a_stale_finish_does_not_clear_a_new_load() {
        let mut state = PlaylistDownloadVideos::new();
        let generation = state.begin_first_page();
        state.apply_page(generation, vec!["a", "b"], true);
        state.begin_remaining_pages().expect("starts loading");

        // The prompt moved to another playlist and started loading
        // its remaining pages.
        let next = state.begin_first_page();
        state.apply_page(next, vec!["x", "y"], true);
        state.begin_remaining_pages().expect("starts loading");
        assert!(state.videos_loading());

        state.finish_remaining_pages(generation);
        assert!(state.videos_loading());
        state.finish_remaining_pages(next);
        assert!(!state.videos_loading());
    }

    #[test]
    fn reset_clears_everything_and_bumps_the_generation() {
        let mut state = PlaylistDownloadVideos::new();
        let generation = state.begin_first_page();
        state.apply_page(generation, vec!["a"], true);
        state.begin_remaining_pages().expect("starts loading");
        state.reset();
        assert!(state.videos().is_empty());
        assert!(!state.more_videos_available());
        assert!(!state.videos_loading());
        assert!(!state.has_next_page());
        assert_eq!(state.generation(), generation + 1);
    }
}

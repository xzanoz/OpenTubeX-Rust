//! Port of the pure decisions in
//! `src/renderer/views/Home/HomeYouTubeRecommendations.vue`.
//!
//! Caller boundary: Vue rendering, the feed object and its `load` and
//! `loadMore` calls, the blur check per video, the list-type composable, and
//! the auto-load revision stay with the caller. This module holds the prop
//! defaults and which block renders for a given feed state.

/// Translation key of the failed status.
pub const FAILED_KEY: &str = "YouTube Account.Recommendations Failed";
/// Translation key of the empty status.
pub const EMPTY_KEY: &str = "Home Page.No recommendations";
/// Translation key of the retry button.
pub const TRY_AGAIN_KEY: &str = "Settings.Sync Settings.Try Again";
/// Translation key of the load-more buttons.
pub const LOAD_MORE_KEY: &str = "Subscriptions.Load More Videos";

/// The component props besides the required feed, with the Vue defaults.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HomeYouTubeRecommendationsProps {
    pub preview: bool,
    pub auto_load: bool,
}

impl Default for HomeYouTubeRecommendationsProps {
    fn default() -> Self {
        HomeYouTubeRecommendationsProps {
            preview: false,
            auto_load: true,
        }
    }
}

/// The feed state the template reads. `has_continuation` is the truthiness
/// of the feed's continuation value.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FeedState {
    pub loading: bool,
    pub video_count: usize,
    pub failed: bool,
    pub has_continuation: bool,
}

/// Which block renders, in template order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FeedBlock {
    /// The loader, while the first page loads.
    Loader,
    /// The empty status with its message and optional button.
    EmptyStatus,
    /// The overview's preview slot.
    Preview,
    /// The full grid.
    Grid,
}

/// Loading with videos already present keeps showing them; the loader only
/// replaces an empty feed. The preview slot only wins over the grid, never
/// over the loader or the empty status.
pub fn feed_block(feed: FeedState, preview: bool) -> FeedBlock {
    if feed.loading && feed.video_count == 0 {
        FeedBlock::Loader
    } else if feed.video_count == 0 {
        FeedBlock::EmptyStatus
    } else if preview {
        FeedBlock::Preview
    } else {
        FeedBlock::Grid
    }
}

/// The empty-status message key: failure wins over plain emptiness.
pub fn empty_message_key(failed: bool) -> &'static str {
    if failed {
        FAILED_KEY
    } else {
        EMPTY_KEY
    }
}

/// The empty-status button. A failed feed retries; otherwise a continuation
/// can still hold unhidden videos, so it offers to load more.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EmptyButton {
    TryAgain,
    LoadMore,
    None,
}

pub fn empty_button(feed: FeedState) -> EmptyButton {
    if feed.failed {
        EmptyButton::TryAgain
    } else if feed.has_continuation {
        EmptyButton::LoadMore
    } else {
        EmptyButton::None
    }
}

/// The root `aria-busy` binding mirrors the loading flag.
pub fn aria_busy(loading: bool) -> bool {
    loading
}

/// Whether the grid lays out as a grid: any list type but `list`.
pub fn grid_layout(list_type: &str) -> bool {
    list_type != "list"
}

/// Whether the auto-load wrapper renders under the grid: only with a
/// continuation to load.
pub fn shows_auto_load(has_continuation: bool) -> bool {
    has_continuation
}

/// Whether auto-loading is paused: after a failure the button retries
/// instead, and the prop can turn auto-loading off entirely.
pub fn auto_load_paused(failed: bool, auto_load: bool) -> bool {
    failed || !auto_load
}

/// The entry layout handed to each recommendation: the list type as-is.
pub fn entry_layout(list_type: &str) -> &str {
    list_type
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prop_defaults_match_vue() {
        let props = HomeYouTubeRecommendationsProps::default();
        assert!(!props.preview);
        assert!(props.auto_load);
    }

    #[test]
    fn loader_only_for_empty_loading_feed() {
        let loading_empty = FeedState {
            loading: true,
            ..FeedState::default()
        };
        assert_eq!(feed_block(loading_empty, false), FeedBlock::Loader);
        assert_eq!(feed_block(loading_empty, true), FeedBlock::Loader);
        let loading_with_videos = FeedState {
            loading: true,
            video_count: 3,
            ..FeedState::default()
        };
        assert_eq!(feed_block(loading_with_videos, false), FeedBlock::Grid);
    }

    #[test]
    fn empty_status_beats_preview() {
        let empty = FeedState::default();
        assert_eq!(feed_block(empty, true), FeedBlock::EmptyStatus);
        let with_videos = FeedState {
            video_count: 1,
            ..FeedState::default()
        };
        assert_eq!(feed_block(with_videos, true), FeedBlock::Preview);
        assert_eq!(feed_block(with_videos, false), FeedBlock::Grid);
    }

    #[test]
    fn empty_message_and_button() {
        assert_eq!(empty_message_key(true), FAILED_KEY);
        assert_eq!(empty_message_key(false), EMPTY_KEY);
        let failed = FeedState {
            failed: true,
            has_continuation: true,
            ..FeedState::default()
        };
        assert_eq!(empty_button(failed), EmptyButton::TryAgain);
        let continuation = FeedState {
            has_continuation: true,
            ..FeedState::default()
        };
        assert_eq!(empty_button(continuation), EmptyButton::LoadMore);
        assert_eq!(empty_button(FeedState::default()), EmptyButton::None);
    }

    #[test]
    fn grid_and_auto_load_rules() {
        assert!(grid_layout("grid"));
        assert!(!grid_layout("list"));
        assert!(grid_layout(""));
        assert_eq!(entry_layout("list"), "list");
        assert!(shows_auto_load(true));
        assert!(!shows_auto_load(false));
        assert!(auto_load_paused(true, true));
        assert!(auto_load_paused(false, false));
        assert!(!auto_load_paused(false, true));
        assert!(aria_busy(true));
        assert!(!aria_busy(false));
    }
}

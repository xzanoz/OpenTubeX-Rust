//! The pure decisions of `useHomeYouTubeRecommendations.js`
//! (`src/renderer/composables/useHomeYouTubeRecommendations.js`), the
//! YouTube account's recommendations on Home: which videos show, which
//! are blurred, page deduplication, and when another page loads.
//!
//! Caller boundary: Vue reactivity and watchers, the store getters,
//! fetching recommendations and live-music categories, the watched,
//! subscription, block-list and preference matchers themselves, and
//! error logging stay with the caller, which passes their boolean
//! results in. There is no JavaScript unit test for this composable,
//! so the tests below follow its rules. Preserved quirks: at most
//! three pages load in one call, and only while a page adds no
//! visible video; a first page replaces the list while later pages
//! append; blocked channels match by author name because TV tiles
//! carry no channel ID.

/// Pages that only add hidden videos load the next one, up to this
/// many, in one load call.
pub const MAX_HIDDEN_PAGES: usize = 3;

/// The per-video facts the visibility filter reads, after the caller
/// has run its matchers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct VideoFacts {
    pub is_short: bool,
    pub is_music: bool,
    /// A live stream found to be music, which its tile does not mark.
    pub is_live_music: bool,
    /// From a subscribed channel while those are hidden.
    pub from_hidden_subscription: bool,
    /// The author name is a blocked channel's saved name.
    pub author_blocked: bool,
    pub hidden_by_preferences: bool,
}

/// Whether a video shows in the grid: Shorts have their own feeds,
/// music hides on request, and blocked items stay only when they
/// are shown blurred.
pub fn is_visible(video: VideoFacts, hide_music: bool, blur_blocked_items: bool) -> bool {
    !video.is_short
        && !(hide_music && (video.is_music || video.is_live_music))
        && !video.from_hidden_subscription
        && (blur_blocked_items || !video.author_blocked)
        && !video.hidden_by_preferences
}

/// Blocked items stay in the list, blurred, when that is turned on:
/// blocked by author name or by the block lists.
pub fn is_blurred(
    blur_blocked_items: bool,
    author_blocked: bool,
    blurred_by_block_lists: bool,
) -> bool {
    blur_blocked_items && (author_blocked || blurred_by_block_lists)
}

/// The videos a fetched page adds: those not already listed and not
/// repeated within the page, in page order. A first page passes no
/// existing IDs, so it replaces the list.
pub fn added_video_ids<'a>(existing: &[&str], page: &[&'a str]) -> Vec<&'a str> {
    let mut seen: Vec<&str> = existing.to_vec();
    page.iter()
        .filter(|id| {
            let fresh = !seen.contains(id);
            if fresh {
                seen.push(id);
            }
            fresh
        })
        .copied()
        .collect()
}

/// Whether a load fetches another page after page `page` (zero
/// based): it stops once a page added a visible video or the feed
/// has no continuation, and after [`MAX_HIDDEN_PAGES`] pages.
pub fn should_fetch_next_page(
    page: usize,
    visible_before: usize,
    visible_after: usize,
    has_continuation: bool,
) -> bool {
    page + 1 < MAX_HIDDEN_PAGES && visible_after <= visible_before && has_continuation
}

/// Load when Home first shows the feed, as the section did when it
/// mounted; switching between its row and tab loads nothing again.
pub fn should_load_on_active(active: bool, loaded: bool) -> bool {
    active && !loaded
}

/// `loadMore` only runs with a continuation and no load in flight.
pub fn can_load_more(has_continuation: bool, loading: bool) -> bool {
    has_continuation && !loading
}

/// A channel switch or a newer load bumps the generation; results
/// from an older one are dropped and never clear the loading flag.
pub fn is_current_generation(current: u64, generation: u64) -> bool {
    current == generation
}

/// Live music is only looked up for videos not already known to be
/// live music, and only when hiding music is on.
pub fn needs_live_music_lookup(hide_music: bool, already_known: bool) -> bool {
    hide_music && !already_known
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn visibility_rules() {
        let plain = VideoFacts::default();
        assert!(is_visible(plain, false, false));
        assert!(!is_visible(
            VideoFacts {
                is_short: true,
                ..plain
            },
            false,
            false
        ));
        let music = VideoFacts {
            is_live_music: true,
            ..plain
        };
        assert!(is_visible(music, false, false));
        assert!(!is_visible(music, true, false));
        let blocked = VideoFacts {
            author_blocked: true,
            ..plain
        };
        assert!(!is_visible(blocked, false, false));
        assert!(is_visible(blocked, false, true));
        assert!(!is_visible(
            VideoFacts {
                hidden_by_preferences: true,
                ..plain
            },
            false,
            true
        ));
    }

    #[test]
    fn blurred_needs_the_setting_and_a_block() {
        assert!(is_blurred(true, true, false));
        assert!(is_blurred(true, false, true));
        assert!(!is_blurred(false, true, true));
        assert!(!is_blurred(true, false, false));
    }

    #[test]
    fn pages_dedupe_against_the_list_and_themselves() {
        assert_eq!(added_video_ids(&[], &["a", "b", "a"]), ["a", "b"]);
        assert_eq!(added_video_ids(&["a"], &["a", "c"]), ["c"]);
    }

    #[test]
    fn hidden_pages_stop_at_three_or_on_a_visible_video() {
        assert!(should_fetch_next_page(0, 0, 0, true));
        assert!(should_fetch_next_page(1, 2, 2, true));
        assert!(!should_fetch_next_page(2, 2, 2, true));
        assert!(!should_fetch_next_page(0, 0, 1, true));
        assert!(!should_fetch_next_page(0, 0, 0, false));
    }

    #[test]
    fn load_gates() {
        assert!(should_load_on_active(true, false));
        assert!(!should_load_on_active(true, true));
        assert!(can_load_more(true, false));
        assert!(!can_load_more(true, true));
        assert!(!can_load_more(false, false));
        assert!(is_current_generation(2, 2));
        assert!(!is_current_generation(1, 2));
        assert!(needs_live_music_lookup(true, false));
        assert!(!needs_live_music_lookup(true, true));
    }
}

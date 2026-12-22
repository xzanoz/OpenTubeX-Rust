//! Port of `src/renderer/components/SubscriptionsNew.vue`.
//!
//! Caller boundary: Vue reactivity, the store, feed refresh and filtering
//! helpers, and DOM animation stay with the caller, which passes counts
//! and flags in. This module holds the category, loading, content, and
//! refresh decisions of the New subscriptions feed.

pub const ACTIVE_CATEGORIES: &[&str] = &["videos", "shorts", "live", "posts", "feeds", "platforms"];
pub const FEED_TYPES: &[&str] = &["videos", "shorts", "live", "posts"];
pub const OTHER_SECTION_IDS: &[&str] = &["platforms", "feeds"];
/// The mark-all-as-seen removal fade.
pub const REMOVAL_ANIMATION_DURATION_MS: f64 = 200.0;
pub const REMOVAL_ANIMATION_EASING: &str = "ease-in";
pub const REMOVAL_ANIMATION_FILL: &str = "forwards";
pub const REMOVAL_TRANSLATE_Y: &str = "translateY(-10px)";

/// The `activeCategory` prop validator: `None` is the combined view.
pub fn is_valid_active_category(category: Option<&str>) -> bool {
    category.is_none_or(|category| ACTIVE_CATEGORIES.contains(&category))
}

pub fn show_combined_view(active_category: Option<&str>) -> bool {
    active_category.is_none()
}

/// Anything but `oldest` sorts newest first.
pub fn sort_by(setting: &str) -> &'static str {
    if setting == "oldest" {
        "oldest"
    } else {
        "newest"
    }
}

/// Which feed list a category tab displays; combined, feeds, and platforms
/// fall through to videos.
pub fn displayed_category(active_category: Option<&str>) -> &'static str {
    match active_category {
        Some("shorts") => "shorts",
        Some("live") => "live",
        Some("posts") => "posts",
        _ => "videos",
    }
}

/// Full width is a single-column grid, so its items render as grid cards.
pub fn feed_item_layout(list_type: &str) -> &'static str {
    if list_type == "list" {
        "list"
    } else {
        "grid"
    }
}

/// Vue would otherwise end a section's fade after its CSS duration, before
/// a slowed fade finishes.
pub fn section_durations(reduced_motion: bool, animation_speed_multiplier: f64) -> (f64, f64) {
    (
        0.0,
        if reduced_motion {
            0.0
        } else {
            REMOVAL_ANIMATION_DURATION_MS / animation_speed_multiplier
        },
    )
}

pub fn refresh_or_import_active(refresh_in_progress: bool, import_tab_present: bool) -> bool {
    refresh_in_progress || import_tab_present
}

/// Whether the cached feed is large enough to publish in batches. The
/// caller passes the imported entry cap; counting stops past it.
pub fn is_large_cached_feed(entry_counts: &[usize], max_incremental_entries: usize) -> bool {
    let mut total = 0usize;
    for count in entry_counts {
        total += count;
        if total > max_incremental_entries {
            return true;
        }
    }
    false
}

/// The tab of another platform, or the combined feed while it includes no
/// subscription feed.
pub fn shows_only_other_items(
    active_category: Option<&str>,
    new_feed_source_count: usize,
    rss_available: bool,       // enabled and included
    platforms_available: bool, // channels exist and included
) -> bool {
    matches!(active_category, Some("feeds") | Some("platforms"))
        || (show_combined_view(active_category)
            && new_feed_source_count == 0
            && (rss_available || platforms_available))
}

/// An other-platform section shows when it has items and either the
/// combined view or its own tab is active.
pub fn other_section_shown(
    item_count: usize,
    active_category: Option<&str>,
    section_id: &str,
) -> bool {
    item_count > 0 && (show_combined_view(active_category) || active_category == Some(section_id))
}

pub fn has_additional_content(shorts: usize, live: usize, posts: usize) -> bool {
    shorts > 0 || live > 0 || posts > 0
}

pub fn rss_feeds_loading(refreshing: bool, cache_loading: bool) -> bool {
    refreshing || cache_loading
}

pub fn platform_feed_loading(refreshing: bool, channel_count: usize, cache_ready: bool) -> bool {
    refreshing || (channel_count > 0 && !cache_ready)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LoadingFacts {
    pub shows_only_other_items: bool,
    pub subscription_cache_ready: bool,
    pub feed_refresh_in_progress: bool,
    /// The category currently refreshing matches the active tab.
    pub refreshing_active_category: bool,
    pub is_refreshing: bool,
    pub rss_feeds_loading: bool,
    pub platform_feed_loading: bool,
}

/// A category tab only waits for its own feed, not for every feed that the
/// refresh still has to fetch before or after it.
pub fn is_loading(active_category: Option<&str>, facts: LoadingFacts) -> bool {
    if active_category == Some("platforms") {
        return facts.platform_feed_loading;
    }
    if facts.shows_only_other_items {
        return facts.rss_feeds_loading
            || (show_combined_view(active_category) && facts.platform_feed_loading);
    }
    if !facts.subscription_cache_ready {
        return true;
    }
    if !show_combined_view(active_category) {
        return facts.feed_refresh_in_progress && facts.refreshing_active_category;
    }
    facts.is_refreshing || facts.rss_feeds_loading || facts.platform_feed_loading
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ContentCounts {
    pub videos: usize,
    pub shorts: usize,
    pub live: usize,
    pub posts: usize,
    pub rss_items: usize,
    pub platform_items: usize,
    pub shown_other_sections: usize,
    pub displayed_entries: usize,
}

pub fn has_new_content(
    active_category: Option<&str>,
    shows_only_other_items: bool,
    counts: ContentCounts,
) -> bool {
    if shows_only_other_items {
        return counts.shown_other_sections > 0;
    }
    if !show_combined_view(active_category) {
        return counts.displayed_entries > 0;
    }
    counts.videos > 0
        || has_additional_content(counts.shorts, counts.live, counts.posts)
        || counts.rss_items > 0
        || counts.platform_items > 0
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HasNewContentByCategory {
    pub videos: bool,
    pub shorts: bool,
    pub live: bool,
    pub posts: bool,
    pub feeds: bool,
    pub platforms: bool,
}

pub fn has_new_content_by_category(counts: ContentCounts) -> HasNewContentByCategory {
    HasNewContentByCategory {
        videos: counts.videos > 0,
        shorts: counts.shorts > 0,
        live: counts.live > 0,
        posts: counts.posts > 0,
        feeds: counts.rss_items > 0,
        platforms: counts.platform_items > 0,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RefreshAction {
    PlatformFeed,
    RssFeeds,
    /// Refreshes the RSS feeds and the channels on other platforms too.
    AllFeeds,
    Nothing,
}

pub fn refresh_action(
    active_category: Option<&str>,
    platform_channel_count: usize,
    rss_feed_count: usize,
) -> RefreshAction {
    match active_category {
        Some("platforms") => {
            if platform_channel_count > 0 {
                RefreshAction::PlatformFeed
            } else {
                RefreshAction::Nothing
            }
        }
        Some("feeds") => {
            if rss_feed_count > 0 {
                RefreshAction::RssFeeds
            } else {
                RefreshAction::Nothing
            }
        }
        _ => RefreshAction::AllFeeds,
    }
}

/// The subscription feeds handle the shortcut themselves; this view only
/// takes it for the other-platform items while not loading.
pub fn refresh_shortcut_enabled(
    shows_only_other_items: bool,
    rss_feed_count: usize,
    platform_channel_count: usize,
    is_loading: bool,
) -> bool {
    shows_only_other_items && (rss_feed_count > 0 || platform_channel_count > 0) && !is_loading
}

/// A new RSS item shows when included, marked new, and not watched.
pub fn rss_item_shown(includes_rss_feeds: bool, is_new: bool, watched: bool) -> bool {
    includes_rss_feeds && is_new && !watched
}

/// A new platform item shows when included, marked new, from a followed
/// channel, and not watched. Every broadcast of a channel shares its
/// address, so live streams are never watched; clips never reach here.
pub fn platform_item_shown(
    includes_platforms: bool,
    is_new: bool,
    followed_channel: bool,
    is_live: bool,
    watched: bool,
) -> bool {
    includes_platforms && is_new && followed_channel && (is_live || !watched)
}

/// Oldest-first reverses the newest-first list.
pub fn apply_sort_order<T>(items: Vec<T>, sort_by: &str) -> Vec<T> {
    if sort_by == "oldest" {
        items.into_iter().rev().collect()
    } else {
        items
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn categories_and_sort_normalize() {
        assert!(is_valid_active_category(None));
        assert!(is_valid_active_category(Some("feeds")));
        assert!(!is_valid_active_category(Some("channels")));
        assert!(show_combined_view(None));
        assert_eq!(sort_by("oldest"), "oldest");
        assert_eq!(sort_by("newest"), "newest");
        assert_eq!(sort_by("anything"), "newest");
        assert_eq!(displayed_category(Some("shorts")), "shorts");
        assert_eq!(displayed_category(Some("feeds")), "videos");
        assert_eq!(displayed_category(None), "videos");
        assert_eq!(feed_item_layout("list"), "list");
        assert_eq!(feed_item_layout("grid"), "grid");
        assert_eq!(feed_item_layout("full"), "grid");
    }

    #[test]
    fn durations_and_large_feed_threshold() {
        assert_eq!(section_durations(true, 2.0), (0.0, 0.0));
        assert_eq!(section_durations(false, 2.0), (0.0, 100.0));
        assert_eq!(section_durations(false, 0.5), (0.0, 400.0));
        assert!(refresh_or_import_active(false, true));
        assert!(!is_large_cached_feed(&[100, 200], 500));
        assert!(!is_large_cached_feed(&[500], 500));
        assert!(is_large_cached_feed(&[300, 201], 500));
    }

    #[test]
    fn only_other_items_rules() {
        assert!(shows_only_other_items(Some("feeds"), 3, false, false));
        assert!(shows_only_other_items(Some("platforms"), 3, false, false));
        assert!(shows_only_other_items(None, 0, true, false));
        assert!(shows_only_other_items(None, 0, false, true));
        assert!(!shows_only_other_items(None, 1, true, true));
        assert!(!shows_only_other_items(None, 0, false, false));
        assert!(!shows_only_other_items(Some("videos"), 0, true, true));
        assert!(other_section_shown(2, None, "feeds"));
        assert!(other_section_shown(2, Some("feeds"), "feeds"));
        assert!(!other_section_shown(2, Some("platforms"), "feeds"));
        assert!(!other_section_shown(0, None, "feeds"));
    }

    #[test]
    fn loading_waits_for_the_right_feed() {
        let ready = LoadingFacts {
            subscription_cache_ready: true,
            ..LoadingFacts::default()
        };
        // Platforms tab waits only for the platform feed.
        assert!(is_loading(
            Some("platforms"),
            LoadingFacts {
                platform_feed_loading: true,
                ..ready
            }
        ));
        assert!(!is_loading(Some("platforms"), ready));
        // No cache yet: loading regardless of tab.
        assert!(is_loading(Some("videos"), LoadingFacts::default()));
        // A category tab waits only while its own feed refreshes.
        assert!(is_loading(
            Some("videos"),
            LoadingFacts {
                feed_refresh_in_progress: true,
                refreshing_active_category: true,
                ..ready
            }
        ));
        assert!(!is_loading(
            Some("videos"),
            LoadingFacts {
                feed_refresh_in_progress: true,
                refreshing_active_category: false,
                ..ready
            }
        ));
        // Combined waits for any source.
        assert!(is_loading(
            None,
            LoadingFacts {
                rss_feeds_loading: true,
                ..ready
            }
        ));
        assert!(!is_loading(None, ready));
        // Only-other combined also waits for platforms.
        assert!(is_loading(
            None,
            LoadingFacts {
                shows_only_other_items: true,
                platform_feed_loading: true,
                ..ready
            }
        ));
        assert!(!is_loading(
            Some("feeds"),
            LoadingFacts {
                shows_only_other_items: true,
                platform_feed_loading: true,
                ..ready
            }
        ));
    }

    #[test]
    fn has_new_content_rules() {
        let counts = ContentCounts {
            shorts: 1,
            shown_other_sections: 1,
            displayed_entries: 0,
            ..ContentCounts::default()
        };
        assert!(has_new_content(None, true, counts));
        assert!(!has_new_content(Some("videos"), false, counts));
        assert!(has_new_content(None, false, counts));
        assert!(!has_new_content(None, false, ContentCounts::default()));
        let by_category = has_new_content_by_category(ContentCounts {
            videos: 2,
            rss_items: 1,
            ..ContentCounts::default()
        });
        assert!(by_category.videos && by_category.feeds);
        assert!(!by_category.shorts && !by_category.platforms);
    }

    #[test]
    fn refresh_routing() {
        assert_eq!(
            refresh_action(Some("platforms"), 2, 0),
            RefreshAction::PlatformFeed
        );
        assert_eq!(
            refresh_action(Some("platforms"), 0, 2),
            RefreshAction::Nothing
        );
        assert_eq!(refresh_action(Some("feeds"), 0, 2), RefreshAction::RssFeeds);
        assert_eq!(refresh_action(Some("feeds"), 2, 0), RefreshAction::Nothing);
        assert_eq!(refresh_action(None, 0, 0), RefreshAction::AllFeeds);
        assert_eq!(
            refresh_action(Some("videos"), 0, 0),
            RefreshAction::AllFeeds
        );
        assert!(refresh_shortcut_enabled(true, 1, 0, false));
        assert!(!refresh_shortcut_enabled(true, 1, 0, true));
        assert!(!refresh_shortcut_enabled(false, 1, 1, false));
    }

    #[test]
    fn item_eligibility_and_order() {
        assert!(rss_item_shown(true, true, false));
        assert!(!rss_item_shown(true, true, true));
        assert!(!rss_item_shown(false, true, false));
        assert!(platform_item_shown(true, true, true, false, false));
        // Live streams are never watched.
        assert!(platform_item_shown(true, true, true, true, true));
        assert!(!platform_item_shown(true, true, false, true, false));
        assert_eq!(apply_sort_order(vec![1, 2, 3], "oldest"), [3, 2, 1]);
        assert_eq!(apply_sort_order(vec![1, 2, 3], "newest"), [1, 2, 3]);
        assert!(rss_feeds_loading(false, true));
        assert!(platform_feed_loading(false, 2, false));
        assert!(!platform_feed_loading(false, 0, false));
    }
}

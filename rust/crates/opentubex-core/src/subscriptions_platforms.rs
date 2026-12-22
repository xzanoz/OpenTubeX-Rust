//! Port of the pure decisions in
//! `src/renderer/components/SubscriptionsPlatforms/SubscriptionsPlatforms.vue`:
//! the followed-channels panel of the other platforms, its live,
//! videos, and clips sections, and its refresh error banner.
//!
//! Caller boundary: Vue rendering, the platform feed and its refresh,
//! followed channels and avatars, the subscription filters applied to
//! each section (their surviving items are supplied here), focus
//! handling, and timers stay with the caller. There is no JavaScript
//! unit test for this component, so the tests below follow its rules.
//! Preserved quirks: unfollowed channels vanish at once, clips never
//! count as new content and have no seen actions, a dismissed banner
//! stays dismissed until the set of failed channels changes, and full
//! width list layout still renders grid cards.

use std::collections::BTreeSet;

/// One feed item as far as the panel decides: its platform, id, the
/// channel it belongs to, and whether it is new.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Item<'a> {
    pub platform: &'a str,
    pub id: &'a str,
    pub channel_id: &'a str,
    pub is_new: bool,
}

/// The section kinds, in display order.
pub const SECTION_IDS: [&str; 3] = ["live", "videos", "clips"];

/// One shown section with its item keys, `section:platform:id`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Section<'a> {
    pub id: &'static str,
    pub items: Vec<Item<'a>>,
    pub keys: Vec<String>,
}

/// Builds the sections from the feed: an item survives only while its
/// channel is followed (by `platform:id` key) and it passes the active
/// platform filter (`all` passes everything); empty sections drop.
pub fn build_sections<'a>(
    feed: [&[Item<'a>]; 3],
    followed_keys: &BTreeSet<String>,
    active_platform_filter: &str,
) -> Vec<Section<'a>> {
    SECTION_IDS
        .iter()
        .zip(feed)
        .filter_map(|(id, items)| {
            let items: Vec<Item> = items
                .iter()
                .copied()
                .filter(|item| {
                    followed_keys.contains(&format!("{}:{}", item.platform, item.channel_id))
                        && (active_platform_filter == "all"
                            || item.platform == active_platform_filter)
                })
                .collect();
            (!items.is_empty()).then(|| Section {
                id,
                keys: items
                    .iter()
                    .map(|item| format!("{id}:{}:{}", item.platform, item.id))
                    .collect(),
                items,
            })
        })
        .collect()
}

/// The sections a tab shows: all of them, or only its category.
pub fn shown_sections<'a>(
    sections: Vec<Section<'a>>,
    active_category: Option<&str>,
) -> Vec<Section<'a>> {
    match active_category {
        None => sections,
        Some(category) => sections
            .into_iter()
            .filter(|section| section.id == category)
            .collect(),
    }
}

/// Whether a section heading shows: only in the all-categories view.
pub fn shows_heading(active_category: Option<&str>) -> bool {
    active_category.is_none()
}

/// Whether seen actions are offered for a section: clips come from
/// viewers, so they have none.
pub fn seen_actions(section_id: &str) -> bool {
    section_id != "clips"
}

/// Whether a section holds new content: clips never count.
pub fn section_has_new(section: &Section) -> bool {
    section.id != "clips" && section.items.iter().any(|item| item.is_new)
}

/// The new items a view shows, which mark-all-as-seen marks: every
/// shown section's new items except clips.
pub fn shown_new_items<'a>(sections: &[Section<'a>]) -> Vec<Item<'a>> {
    sections
        .iter()
        .filter(|section| section.id != "clips")
        .flat_map(|section| section.items.iter().copied().filter(|item| item.is_new))
        .collect()
}

/// Whether the panel is loading: refreshing, or channels are followed
/// but the cache has not loaded, so they do not show empty first.
pub fn is_loading(refreshing: bool, followed_count: usize, cache_ready: bool) -> bool {
    refreshing || (followed_count > 0 && !cache_ready)
}

/// The failed channels still followed, in feed order.
pub fn failed_channels<'a>(
    failed_keys: &[&'a str],
    followed_keys: &BTreeSet<String>,
) -> Vec<&'a str> {
    failed_keys
        .iter()
        .copied()
        .filter(|key| followed_keys.contains(*key))
        .collect()
}

/// Whether the error banner shows: loaded, failures present, and not
/// dismissed. Its status region stays mounted either way so screen
/// readers announce it when it appears.
pub fn banner_shown(loading: bool, failed_count: usize, dismissed: bool) -> bool {
    !loading && failed_count > 0 && !dismissed
}

/// Whether a change to the failed set reopens a dismissed banner: the
/// set of keys differs, order alone does not count.
pub fn banner_reopens(previous: &[&str], value: &[&str]) -> bool {
    let before: BTreeSet<&str> = previous.iter().copied().collect();
    value.len() != before.len() || value.iter().any(|key| !before.contains(key))
}

/// What the panel body shows instead of sections.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Body {
    Skeleton,
    EmptyMessage,
    Sections,
}

/// The panel body: a skeleton while loading with nothing, the empty
/// message when loaded with nothing and no banner, else the sections.
pub fn body(loading: bool, has_items: bool, banner: bool) -> Body {
    if loading && !has_items {
        Body::Skeleton
    } else if !loading && !has_items && !banner {
        Body::EmptyMessage
    } else {
        Body::Sections
    }
}

/// The item layout: list stays list, everything else (full width
/// included) renders grid cards.
pub fn layout(list_type: &str) -> &'static str {
    if list_type == "list" {
        "list"
    } else {
        "grid"
    }
}

/// Whether an item is in the first screen, rendered eagerly.
pub fn first_screen(index: usize, first_screen_count: usize) -> bool {
    index < first_screen_count
}

/// Whether the refresh shortcut is live: channels followed and not
/// already loading.
pub fn refresh_shortcut_enabled(followed_count: usize, loading: bool) -> bool {
    followed_count > 0 && !loading
}

/// Error banner close button size and padding.
pub const BANNER_CLOSE_SIZE_PX: f64 = 16.0;
pub const BANNER_CLOSE_PADDING_PX: f64 = 6.0;

#[cfg(test)]
mod tests {
    use super::*;

    fn item<'a>(platform: &'a str, id: &'a str, channel_id: &'a str, is_new: bool) -> Item<'a> {
        Item {
            platform,
            id,
            channel_id,
            is_new,
        }
    }

    fn followed() -> BTreeSet<String> {
        ["twitch:c1".to_string(), "kick:c2".to_string()].into()
    }

    #[test]
    fn sections_drop_unfollowed_filtered_and_empty() {
        let live = [
            item("twitch", "s1", "c1", true),
            item("twitch", "s2", "gone", true),
        ];
        let videos = [item("kick", "v1", "c2", false)];
        let clips: [Item; 0] = [];
        let sections = build_sections([&live, &videos, &clips], &followed(), "all");
        assert_eq!(sections.len(), 2);
        assert_eq!(sections[0].id, "live");
        assert_eq!(sections[0].keys, ["live:twitch:s1"]);
        let sections = build_sections([&live, &videos, &clips], &followed(), "kick");
        assert_eq!(sections.len(), 1);
        assert_eq!(sections[0].id, "videos");
    }

    #[test]
    fn tabs_show_one_category_without_heading() {
        let live = [item("twitch", "s1", "c1", false)];
        let clips = [item("kick", "k1", "c2", true)];
        let sections = build_sections([&live, &[], &clips], &followed(), "all");
        assert!(shows_heading(None));
        assert!(!shows_heading(Some("clips")));
        let shown = shown_sections(sections, Some("clips"));
        assert_eq!(shown.len(), 1);
        assert!(!seen_actions("clips"));
        assert!(seen_actions("live"));
    }

    #[test]
    fn clips_never_count_as_new() {
        let live = [item("twitch", "s1", "c1", true)];
        let clips = [item("kick", "k1", "c2", true)];
        let sections = build_sections([&live, &[], &clips], &followed(), "all");
        assert!(section_has_new(&sections[0]));
        assert!(!section_has_new(&sections[1]));
        let new = shown_new_items(&sections);
        assert_eq!(new.len(), 1);
        assert_eq!(new[0].id, "s1");
    }

    #[test]
    fn loading_and_banner_rules() {
        assert!(is_loading(true, 0, true));
        assert!(is_loading(false, 2, false));
        assert!(!is_loading(false, 0, false));
        assert!(!is_loading(false, 2, true));
        assert_eq!(
            failed_channels(&["twitch:c1", "twitch:gone"], &followed()),
            ["twitch:c1"]
        );
        assert!(banner_shown(false, 1, false));
        assert!(!banner_shown(true, 1, false));
        assert!(!banner_shown(false, 1, true));
        assert!(!banner_reopens(&["a", "b"], &["b", "a"]));
        assert!(banner_reopens(&["a"], &["a", "b"]));
        assert!(banner_reopens(&["a", "b"], &["a", "c"]));
    }

    #[test]
    fn body_layout_and_shortcut() {
        assert_eq!(body(true, false, false), Body::Skeleton);
        assert_eq!(body(false, false, false), Body::EmptyMessage);
        assert_eq!(body(false, false, true), Body::Sections);
        assert_eq!(body(false, true, false), Body::Sections);
        assert_eq!(layout("list"), "list");
        assert_eq!(layout("grid"), "grid");
        assert_eq!(layout("fullWidth"), "grid");
        assert!(first_screen(0, 4));
        assert!(!first_screen(4, 4));
        assert!(refresh_shortcut_enabled(1, false));
        assert!(!refresh_shortcut_enabled(0, false));
        assert!(!refresh_shortcut_enabled(1, true));
    }
}

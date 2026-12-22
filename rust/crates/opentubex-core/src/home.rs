//! Pure decisions of `src/renderer/views/Home/Home.vue`.
//!
//! Caller boundary: Vue reactivity, the store, routing, i18n, observers,
//! animation frames, reminder loading and thumbnail URL building stay with
//! the caller. It hands in section ids, counts and plain flags.

pub const MAX_EMPTY_RECOMMENDATION_PAGES: usize = 3;
pub const RECOMMENDATION_MOUNT_BATCH: usize = 6;
pub const HOME_FEED_SECTION_IDS: [&str; 2] = ["recommendations", "youtubeRecommendations"];
pub const SECTION_IDS: [&str; 9] = [
    "recommendations",
    "youtubeRecommendations",
    "continueWatching",
    "newSinceLastVisit",
    "watchQueue",
    "playlists",
    "recentDownloads",
    "reminders",
    "watchStats",
];
pub const SUBSCRIPTION_FEED_TYPES: [&str; 4] = ["videos", "shorts", "live", "posts"];
pub const THUMBNAIL_FRAMES: [&str; 3] = ["start", "middle", "end"];
pub const OVERVIEW_TAB: &str = "overview";
pub const NEW_SUBSCRIPTIONS_PATH: &str = "/subscriptions";
pub const YOUTUBE_THUMBNAIL_ORIGIN: &str = "https://i.ytimg.com";
pub const SECTION_LABEL_KEYS: [(&str, &str); 9] = [
    ("recommendations", "Home Page.Recommended for you"),
    ("youtubeRecommendations", "YouTube Account.Recommendations"),
    ("continueWatching", "Home Page.Continue watching"),
    ("newSinceLastVisit", "Home Page.New since last visit"),
    ("watchQueue", "Home Page.Watch queue"),
    ("playlists", "Home Page.Recent playlists"),
    ("recentDownloads", "Home Page.Recent downloads"),
    ("reminders", "Home Page.Upcoming reminders"),
    ("watchStats", "Home Page.Watch statistics"),
];

/// Sections this build/profile can show at all.
pub fn section_supported(
    id: &str,
    supports_yt_dlp: bool,
    supports_live_reminders: bool,
    notification_mode_off: bool,
    signed_in_to_youtube: bool,
) -> bool {
    (supports_yt_dlp || id != "recentDownloads")
        && ((supports_live_reminders && !notification_mode_off) || id != "reminders")
        && (id != "youtubeRecommendations" || signed_in_to_youtube)
}

/// A feed that is the only visible section fills the overview.
pub fn only_section_forced_full(visible_count: usize, first_id: Option<&str>) -> bool {
    visible_count == 1 && first_id.is_some_and(|id| HOME_FEED_SECTION_IDS.contains(&id))
}

/// What one automatic recommendation page means for loading more: a page
/// that added cards or failed partway continues, empty pages retry a few
/// times and then wait for the button, a cancelled page pauses on error.
pub fn recommendation_page_outcome(
    published: bool,
    grew: bool,
    has_error: bool,
    empty_pages_so_far: usize,
) -> &'static str {
    if !published {
        if has_error {
            "pause"
        } else {
            "stop"
        }
    } else if grew {
        "done"
    } else if empty_pages_so_far + 1 >= MAX_EMPTY_RECOMMENDATION_PAGES {
        "pause"
    } else {
        "retry"
    }
}

/// Tabs beside the overview, for feeds shown but not already full. The
/// local recommendations tab also needs the feature on and some history.
pub fn home_tab_ids(
    recommendations_visible_not_full: bool,
    recommendations_enabled: bool,
    recommendations_have_history: bool,
    youtube_visible_not_full: bool,
) -> Vec<&'static str> {
    let mut tabs = vec![OVERVIEW_TAB];
    if recommendations_visible_not_full && recommendations_enabled && recommendations_have_history {
        tabs.push("recommendations");
    }
    if youtube_visible_not_full {
        tabs.push("youtubeRecommendations");
    }
    tabs
}

/// A requested tab that no longer exists falls back to the overview.
pub fn active_tab<'a>(requested: Option<&'a str>, tabs: &[&str]) -> &'a str {
    requested
        .filter(|tab| tabs.contains(tab))
        .unwrap_or(OVERVIEW_TAB)
}

/// The overview tab drops the `tab` query parameter.
pub fn tab_query_value(id: &str) -> Option<&str> {
    if id == OVERVIEW_TAB {
        None
    } else {
        Some(id)
    }
}

pub fn tab_change_needed(current: Option<&str>, id: &str) -> bool {
    current.unwrap_or(OVERVIEW_TAB) != id
}

/// Keyboard tab movement wraps; arrows flip in RTL.
pub fn adjacent_tab_index(tab_count: usize, index: usize, key: &str, rtl: bool) -> usize {
    match key {
        "Home" => 0,
        "End" => tab_count - 1,
        _ => {
            let forward = (key == "ArrowRight") != rtl;
            let step: i64 = if forward { 1 } else { -1 };
            (index as i64 + step).rem_euclid(tab_count as i64) as usize
        }
    }
}

/// Recent playlists skip the empty built-ins, newest activity first.
pub fn recent_playlist_included(id: &str, video_count: usize) -> bool {
    video_count > 0 || !matches!(id, "favorites" | "watchLater")
}

pub fn recent_playlist_timestamp(
    last_played_at: Option<i64>,
    last_updated_at: Option<i64>,
    created_at: Option<i64>,
) -> i64 {
    last_played_at
        .or(last_updated_at)
        .or(created_at)
        .unwrap_or(0)
}

/// A refresh snapshot is reused only while every entry is the same download.
pub fn download_entries_reused(
    previous_len: Option<usize>,
    same_downloads: bool,
    new_len: usize,
) -> bool {
    previous_len == Some(new_len) && same_downloads
}

pub fn subscription_refresh_active(refresh_in_progress: bool, import_tab_present: bool) -> bool {
    refresh_in_progress || import_tab_present
}

/// Releasing the new-subscription snapshot waits for refresh and for the
/// tab to be presented again.
pub fn snapshot_release(refresh_active: bool, tab_presented: Option<bool>) -> &'static str {
    if refresh_active {
        "keep"
    } else if tab_presented == Some(false) {
        "pending"
    } else {
        "release"
    }
}

pub fn watch_stats_available(remember_history: bool, enable_watch_stats: bool) -> bool {
    remember_history && enable_watch_stats
}

pub fn has_watch_stats(seconds_by_date: &[f64]) -> bool {
    seconds_by_date.iter().any(|seconds| *seconds > 0.0)
}

pub fn thumbnail_origin<'a>(backend: &str, invidious_instance: &'a str) -> &'a str {
    if backend == "invidious" {
        invidious_instance
    } else {
        YOUTUBE_THUMBNAIL_ORIGIN
    }
}

/// Which thumbnail a shelf video uses, in priority order.
pub fn video_thumbnail_source(
    preference: &str,
    is_video_id: bool,
    has_own_thumbnail: bool,
    has_stored_thumbnail: bool,
    is_external_media_id: bool,
) -> &'static str {
    if preference == "hidden" {
        "placeholder"
    } else if THUMBNAIL_FRAMES.contains(&preference) && is_video_id {
        "frame"
    } else if has_own_thumbnail {
        "own"
    } else if has_stored_thumbnail {
        "stored"
    } else if is_external_media_id {
        "placeholder"
    } else {
        "maxres"
    }
}

pub fn playlist_thumbnail_source(
    preference: &str,
    has_custom: bool,
    video_count: usize,
) -> &'static str {
    if preference == "hidden" {
        "placeholder"
    } else if has_custom {
        "custom"
    } else if video_count > 0 {
        "first-video"
    } else {
        "placeholder"
    }
}

pub fn section_label_key(section_id: &str) -> &str {
    SECTION_LABEL_KEYS
        .iter()
        .find(|(id, _)| *id == section_id)
        .map(|(_, key)| *key)
        .unwrap_or(section_id)
}

/// Section content presence from shelf counts and gates.
pub fn section_has_content(id: &str, count: usize, gate_open: bool) -> bool {
    match id {
        "recommendations" | "youtubeRecommendations" => true,
        "newSinceLastVisit" | "watchStats" => gate_open && count > 0,
        _ => count > 0,
    }
}

/// Before activity is ready only the revealed prefix of sections renders.
pub fn rendered_section_count(
    activity_ready: bool,
    visible_count: usize,
    revealed_count: usize,
) -> usize {
    if activity_ready {
        visible_count
    } else {
        revealed_count.min(visible_count)
    }
}

/// Any visible section besides an empty recommendations feed is activity.
pub fn has_visible_activity(section_ids: &[&str], recommendation_count: usize) -> bool {
    section_ids
        .iter()
        .any(|id| *id != "recommendations" || recommendation_count > 0)
}

/// A feed in full loads more on scroll only when nothing follows it; a
/// feed tab always loads more. Returns the section id, if any.
pub fn auto_load_section_id<'a>(
    active_tab: &'a str,
    last_visible_with_content: Option<&'a str>,
) -> Option<&'a str> {
    if active_tab == OVERVIEW_TAB {
        last_visible_with_content
    } else {
        Some(active_tab)
    }
}

/// Recommendation cards mount a batch per frame until all are mounted.
pub fn recommendation_mount_continues(
    frame_pending: bool,
    rendered: bool,
    mount_limit: usize,
    recommendation_count: usize,
) -> bool {
    !frame_pending && rendered && mount_limit < recommendation_count
}

pub fn next_mount_limit(mount_limit: usize) -> usize {
    mount_limit + RECOMMENDATION_MOUNT_BATCH
}

/// New-subscription entry title falls back to its post text, then Posts.
pub fn entry_title_source(has_title: bool, has_post_text: bool) -> &'static str {
    if has_title {
        "title"
    } else if has_post_text {
        "postText"
    } else {
        "posts-label"
    }
}

pub fn category_label_key(category: &str) -> &str {
    match category {
        "videos" => "Global.Videos",
        "shorts" => "Global.Shorts",
        "live" => "Global.Live",
        "posts" => "Global.Posts",
        other => other,
    }
}

pub fn category_icon(category: &str) -> &'static str {
    match category {
        "videos" => "video",
        "shorts" => "clapperboard",
        "live" => "tower-broadcast",
        _ => "message",
    }
}

/// Entry route kind and whether it carries the shorts query.
pub fn entry_route(category: &str, has_post_id: bool) -> (&'static str, bool) {
    if has_post_id {
        ("post", false)
    } else {
        ("watch", category == "shorts")
    }
}

pub fn watch_progress_percent(progress: f64, duration: f64) -> f64 {
    if !progress.is_finite() || !duration.is_finite() || duration <= 0.0 {
        0.0
    } else {
        (progress / duration * 100.0).clamp(0.0, 100.0)
    }
}

/// Shelf clicks act only on a plain primary click.
pub fn plain_primary_click(button: i64, meta: bool, ctrl: bool, shift: bool, alt: bool) -> bool {
    button == 0 && !meta && !ctrl && !shift && !alt
}

/// Continue-watching route for external media versus YouTube videos.
pub fn continue_watching_path(is_external_media_id: bool) -> &'static str {
    if is_external_media_id {
        "/external-media"
    } else {
        "/watch"
    }
}

/// Activating an existing tab needs tabs on this platform and a plain click.
pub fn tab_activation_allowed(
    is_electron: bool,
    is_capacitor: bool,
    tabs_enabled: bool,
    plain_click: bool,
) -> bool {
    (is_electron || (is_capacitor && tabs_enabled)) && plain_click
}

/// Setting a section full only applies to feed sections.
pub fn section_full_kept(id: &str, full: bool) -> bool {
    full && HOME_FEED_SECTION_IDS.contains(&id)
}

/// Download shelf status label; running transfers keep the short status.
pub fn download_status_key<'a>(status: &str, activity_text: &'a str) -> &'a str {
    if status != "downloading" && !activity_text.is_empty() {
        return activity_text;
    }
    match status {
        "queued" => "Downloads.Queued",
        "paused" => "Downloads.Paused",
        "pausing" => "Downloads.Pausing",
        "preparing" => "Downloads.Preparing",
        "downloading" => "Downloads.Downloading",
        "processing" => "Downloads.Processing",
        _ => "Downloads.Download Complete",
    }
}

/// A download opens its watch page only with a playable video/audio file;
/// its playlist query prefers the playlist id over the user-playlist key.
pub fn download_route(mode: &str, first_file_video_id: Option<&str>) -> bool {
    matches!(mode, "video" | "audio") && first_file_video_id.is_some()
}

pub fn download_playlist_query<'a>(
    playlist_id: Option<&'a str>,
    playlist_key: Option<&'a str>,
) -> Option<(&'a str, bool)> {
    if let Some(id) = playlist_id.filter(|id| !id.is_empty()) {
        Some((id, false))
    } else {
        playlist_key
            .filter(|key| !key.is_empty())
            .map(|key| (key, true))
    }
}

/// Recommendation click feedback counts primary and middle clicks.
pub fn recommendation_click_counted(button: i64) -> bool {
    button <= 1
}

/// Revealing sections one per frame finishes at the visible count; the
/// saved overview scroll returns only when there was one.
pub fn reveal_finished(revealed_count: usize, visible_count: usize) -> bool {
    revealed_count >= visible_count
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn section_support_and_full() {
        assert!(!section_supported(
            "recentDownloads",
            false,
            true,
            false,
            true
        ));
        assert!(!section_supported("reminders", true, true, true, true));
        assert!(!section_supported(
            "youtubeRecommendations",
            true,
            true,
            false,
            false
        ));
        assert!(section_supported("playlists", false, false, true, false));
        assert!(only_section_forced_full(1, Some("recommendations")));
        assert!(!only_section_forced_full(1, Some("playlists")));
    }

    #[test]
    fn tabs() {
        assert_eq!(
            home_tab_ids(true, true, false, true),
            ["overview", "youtubeRecommendations"]
        );
        assert_eq!(active_tab(Some("gone"), &["overview"]), "overview");
        assert_eq!(tab_query_value("overview"), None);
        assert_eq!(adjacent_tab_index(3, 2, "ArrowRight", false), 0);
        assert_eq!(adjacent_tab_index(3, 0, "ArrowRight", true), 2);
        assert_eq!(adjacent_tab_index(3, 1, "End", false), 2);
    }

    #[test]
    fn recommendation_loading() {
        assert_eq!(recommendation_page_outcome(true, true, false, 0), "done");
        assert_eq!(recommendation_page_outcome(true, false, false, 0), "retry");
        assert_eq!(recommendation_page_outcome(true, false, false, 2), "pause");
        assert_eq!(recommendation_page_outcome(false, false, true, 0), "pause");
        assert_eq!(recommendation_page_outcome(false, false, false, 0), "stop");
        assert!(recommendation_mount_continues(false, true, 6, 20));
        assert!(!recommendation_mount_continues(false, true, 24, 20));
    }

    #[test]
    fn shelves_and_thumbnails() {
        assert!(!recent_playlist_included("favorites", 0));
        assert!(recent_playlist_included("custom", 0));
        assert_eq!(recent_playlist_timestamp(None, Some(5), Some(9)), 5);
        assert_eq!(
            video_thumbnail_source("middle", true, true, true, false),
            "frame"
        );
        assert_eq!(
            video_thumbnail_source("hidden", true, true, true, false),
            "placeholder"
        );
        assert_eq!(
            video_thumbnail_source("default", false, false, false, true),
            "placeholder"
        );
        assert_eq!(
            video_thumbnail_source("default", false, false, false, false),
            "maxres"
        );
        assert_eq!(
            playlist_thumbnail_source("default", false, 0),
            "placeholder"
        );
        assert_eq!(
            thumbnail_origin("local", "https://inv.example"),
            YOUTUBE_THUMBNAIL_ORIGIN
        );
    }

    #[test]
    fn entries_progress_and_downloads() {
        assert_eq!(entry_route("shorts", false), ("watch", true));
        assert_eq!(entry_route("shorts", true), ("post", false));
        assert_eq!(category_icon("posts"), "message");
        assert_eq!(watch_progress_percent(150.0, 100.0), 100.0);
        assert_eq!(watch_progress_percent(10.0, 0.0), 0.0);
        assert_eq!(
            download_status_key("downloading", "50%"),
            "Downloads.Downloading"
        );
        assert_eq!(
            download_status_key("paused", "Paused at 50%"),
            "Paused at 50%"
        );
        assert_eq!(
            download_playlist_query(None, Some("pl")),
            Some(("pl", true))
        );
        assert!(!download_route("audio", None));
    }
}

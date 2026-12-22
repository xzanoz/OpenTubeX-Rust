//! Pure decisions of `src/renderer/views/Playlist/Playlist.vue`.
//!
//! Caller boundary: Vue reactivity, the store, routing, i18n, local and
//! Invidious fetching, search batches, drag reorder, preload cache checks
//! and bookmark writes stay with the caller. It hands in route values,
//! counts and plain flags.

pub const USER_PLAYLIST_VISIBLE_LIMIT: usize = 100;
pub const MOBILE_WIDTH_THRESHOLD: f64 = 680.0;
pub const PLAYLIST_HEIGHT_COMPACT_THRESHOLD: f64 = 500.0;
pub const PLAYLIST_PRELOAD_CONFIRM_THRESHOLD: usize = 50;
pub const GET_PLAYLIST_INFO_DEBOUNCE_MS: u64 = 100;
pub const PRELOAD_EXPIRY_TIMER_MAX_MS: i64 = 2_147_483_647;
pub const CUSTOM_SORT: &str = "custom";
/// `Object.values(SORT_BY_VALUES)` order, as the user sort select shows.
pub const USER_SORT_BY_SELECT_VALUES: [&str; 11] = [
    "date_added_descending",
    "date_added_ascending",
    "published_descending",
    "published_ascending",
    "author_ascending",
    "author_descending",
    "video_title_ascending",
    "video_title_descending",
    "video_duration_ascending",
    "video_duration_descending",
    "custom",
];
pub const LIKED_VIDEOS_PLAYLIST_ID: &str = "LL";
pub const INFO_SOURCES: [&str; 2] = ["local", "invidious"];

/// YouTube playlists start at the first video the members-only settings
/// show; user playlists at their first video. Index into the shown items.
pub fn start_video_index(is_user_playlist: bool, hidden_by_preferences: &[bool]) -> Option<usize> {
    if is_user_playlist {
        if hidden_by_preferences.is_empty() {
            None
        } else {
            Some(0)
        }
    } else {
        hidden_by_preferences.iter().position(|hidden| !hidden)
    }
}

pub fn playlist_preload_available(supports_yt_dlp: bool, playback_engine: &str) -> bool {
    supports_yt_dlp && playback_engine == "yt-dlp"
}

/// Unique, non-empty video ids in load order.
pub fn preload_video_ids<'a>(video_ids: &[Option<&'a str>]) -> Vec<&'a str> {
    let mut ids: Vec<&str> = Vec::new();
    for id in video_ids.iter().flatten() {
        if !id.is_empty() && !ids.contains(id) {
            ids.push(id);
        }
    }
    ids
}

/// Remote playlists only load their first page, so the reported total
/// counts toward the confirmation threshold too.
pub fn preload_requires_confirmation(
    confirm_setting: bool,
    video_count: usize,
    loaded_ids: usize,
) -> bool {
    confirm_setting && video_count.max(loaded_ids) > PLAYLIST_PRELOAD_CONFIRM_THRESHOLD
}

/// Preload completeness expires with the cached sources; the timer delay
/// is clamped to what a timeout accepts.
pub fn preload_expiry_delay_ms(usable_until: i64, now: i64) -> i64 {
    (usable_until - now + 1).clamp(0, PRELOAD_EXPIRY_TIMER_MAX_MS)
}

pub fn preload_complete_shown(
    is_loading: bool,
    has_unknown_videos: bool,
    usable_until: Option<i64>,
) -> bool {
    !is_loading && !has_unknown_videos && usable_until.is_some()
}

/// Videos whose removal can still be undone leave the shown list.
pub fn without_pending_deletions<'a>(
    item_ids: &[Option<&'a str>],
    pending: &[&str],
) -> Vec<Option<&'a str>> {
    if pending.is_empty() {
        return item_ids.to_vec();
    }
    item_ids
        .iter()
        .copied()
        .filter(|id| !id.is_some_and(|id| pending.contains(&id)))
        .collect()
}

pub fn has_published_dates(published: &[Option<f64>]) -> bool {
    published
        .iter()
        .any(|date| date.is_some_and(|value| value.is_finite() && value != 0.0))
}

/// Remote playlists start in YouTube's order; an unlisted remote sort
/// falls back to custom.
pub fn remote_sort_order<'a>(requested: &'a str, allowed: &[&str]) -> &'a str {
    if allowed.contains(&requested) {
        requested
    } else {
        CUSTOM_SORT
    }
}

pub fn linked_playlist_thumbnail(query_value: Option<&str>) -> &str {
    query_value.unwrap_or("")
}

/// Small windows and the TV layout show playlist info like list view; this
/// never changes the item layout.
pub fn page_layout(
    tv_layout: bool,
    compact_layout: bool,
    playlist_view_type: &str,
) -> &'static str {
    if tv_layout || compact_layout || playlist_view_type == "list" {
        "list"
    } else {
        "grid"
    }
}

pub fn compact_layout(window_width: f64, window_height: f64) -> bool {
    window_width <= MOBILE_WIDTH_THRESHOLD || window_height <= PLAYLIST_HEIGHT_COMPACT_THRESHOLD
}

/// The selected user playlist exists only for a user-playlist route with
/// a non-empty id.
pub fn user_playlist_selected(is_user_requested: bool, playlist_id: Option<&str>) -> bool {
    is_user_requested && playlist_id.is_some_and(|id| !id.is_empty())
}

pub fn more_video_data_available(
    is_user_playlist: bool,
    visible_limit: usize,
    filtered_count: usize,
    info_source: &str,
    next_invidious_page: bool,
    has_continuation: bool,
) -> bool {
    if is_user_playlist {
        visible_limit < filtered_count
    } else if info_source == "invidious" {
        next_invidious_page
    } else {
        has_continuation
    }
}

pub fn processed_search_query(query: &str) -> &str {
    query.trim()
}

pub fn in_video_search_mode(query: &str) -> bool {
    !processed_search_query(query).is_empty()
}

pub fn search_query_text_present(query_value: Option<&str>) -> bool {
    query_value.is_some_and(|text| !text.is_empty())
}

pub fn is_user_playlist_requested(playlist_type: Option<&str>) -> bool {
    playlist_type == Some("user")
}

/// Shows are playlists whose episodes YouTube also lists by season.
pub fn is_show_requested(show_query: Option<&str>) -> bool {
    show_query == Some("1")
}

pub fn requested_season(season_query: Option<&str>) -> &str {
    season_query.unwrap_or("")
}

/// A show with one season would list the same episodes either way.
pub fn season_select_shown(season_count: usize) -> bool {
    season_count > 1
}

pub fn season_select_values<'a>(seasons: &[&'a str]) -> Vec<&'a str> {
    let mut values = vec![""];
    values.extend_from_slice(seasons);
    values
}

/// Unknown videos remain while a remote playlist has more pages.
pub fn preload_has_unknown_videos(
    is_user_playlist: bool,
    info_source: &str,
    next_invidious_page: bool,
    has_continuation: bool,
) -> bool {
    !is_user_playlist
        && if info_source == "invidious" {
            next_invidious_page
        } else {
            has_continuation
        }
}

pub fn playlist_bookmarked(is_user_playlist: bool, has_bookmark: bool) -> bool {
    !is_user_playlist && has_bookmark
}

/// The quick bookmark button hides only on its own target playlist.
pub fn quick_bookmark_button_enabled(
    selected_playlist_id: Option<&str>,
    quick_bookmark_playlist_id: Option<&str>,
) -> bool {
    selected_playlist_id.is_none() || selected_playlist_id != quick_bookmark_playlist_id
}

/// User playlists keep members-only videos; YouTube playlists follow the
/// channel settings. Returns indices kept.
pub fn available_item_indices(
    is_user_playlist: bool,
    hidden_by_preferences: &[bool],
) -> Vec<usize> {
    hidden_by_preferences
        .iter()
        .enumerate()
        .filter(|(_, hidden)| is_user_playlist || !**hidden)
        .map(|(index, _)| index)
        .collect()
}

/// Search results stand once a search finished; before that, and without
/// a query, the available items show.
pub fn filtered_items_source(in_search_mode: bool, search_finished: bool) -> &'static str {
    if in_search_mode && search_finished {
        "searched"
    } else {
        "available"
    }
}

pub fn is_sort_order_custom(sort_order: &str) -> bool {
    sort_order == CUSTOM_SORT
}

/// Sorting waits for the remaining pages instead of reordering per page.
pub fn sorted_items_source(loading_pages_for_sort: bool) -> &'static str {
    if loading_pages_for_sort {
        "last-shown"
    } else {
        "sorted"
    }
}

/// User playlists page their filtered items by the visible limit.
pub fn visible_item_count(
    is_user_playlist: bool,
    visible_limit: usize,
    filtered_count: usize,
) -> usize {
    if is_user_playlist && visible_limit < filtered_count {
        visible_limit
    } else {
        filtered_count
    }
}

/// Search, sorting and the download selection each load the remaining
/// remote pages while they are active.
pub fn loading_pages_for(
    active: bool,
    is_user_playlist: bool,
    more_available: bool,
    next_page_error: &str,
) -> bool {
    active && !is_user_playlist && more_available && next_page_error.is_empty()
}

pub fn next_page_load_starts(
    loading_for_search: bool,
    loading_for_sort: bool,
    loading_for_download: bool,
    is_loading_more: bool,
    is_loading: bool,
) -> bool {
    (loading_for_search || loading_for_sort || loading_for_download)
        && !is_loading_more
        && !is_loading
}

/// Sort loading progress; a season's total is unknown until loaded. The
/// raw local entry count includes hidden entries.
pub fn sort_loading_progress(
    listed_season: &str,
    info_source: &str,
    fetched_local_count: usize,
    loaded_videos: usize,
    video_count: usize,
) -> Option<(usize, usize)> {
    if !listed_season.is_empty() {
        return None;
    }
    let loaded = if info_source == "local" {
        fetched_local_count
    } else {
        loaded_videos
    };
    Some((loaded, loaded.max(video_count)))
}

pub fn sort_by_select_values<'a>(
    is_user_playlist: bool,
    remote_values: &[&'a str],
) -> Vec<&'a str> {
    if is_user_playlist {
        USER_SORT_BY_SELECT_VALUES.to_vec()
    } else {
        remote_values.to_vec()
    }
}

/// Sort label keys; custom reads Default for remote playlists. Unknown
/// sorts show their raw value.
pub fn sort_label_key(value: &str, is_user_playlist: bool) -> &str {
    match value {
        CUSTOM_SORT => {
            if is_user_playlist {
                "Playlist.Sort By.Custom"
            } else {
                "Playlist.Sort By.Default"
            }
        }
        "date_added_descending" => "Playlist.Sort By.DateAddedNewest",
        "date_added_ascending" => "Playlist.Sort By.DateAddedOldest",
        "published_descending" => "Playlist.Sort By.PublishedNewest",
        "published_ascending" => "Playlist.Sort By.PublishedOldest",
        "video_title_ascending" => "Playlist.Sort By.VideoTitleAscending",
        "video_title_descending" => "Playlist.Sort By.VideoTitleDescending",
        "author_ascending" => "Playlist.Sort By.AuthorAscending",
        "author_descending" => "Playlist.Sort By.AuthorDescending",
        "video_duration_ascending" => "Playlist.Sort By.VideoDurationAscending",
        "video_duration_descending" => "Playlist.Sort By.VideoDurationDescending",
        other => other,
    }
}

/// Where a sort change is saved: remote sorts stay on the page.
pub fn sort_order_saved_to(is_user_playlist: bool) -> &'static str {
    if is_user_playlist {
        "store"
    } else {
        "page"
    }
}

/// Total duration and whether missing lengths make it approximate.
pub fn total_duration(lengths: &[Option<f64>]) -> (f64, bool) {
    let total: f64 = lengths.iter().flatten().sum();
    let approximate = lengths.iter().any(Option::is_none);
    (total, approximate)
}

pub fn shown_video_count(is_user_playlist: bool, shown_count: usize, video_count: usize) -> usize {
    if is_user_playlist {
        shown_count
    } else {
        video_count
    }
}

/// Which fetch a playlist load uses, and the missing-playlist error.
pub fn playlist_load_source(
    is_user_playlist: bool,
    user_playlists_ready: bool,
    playlist_exists: bool,
    supports_local_api: bool,
    uses_invidious: bool,
) -> &'static str {
    if is_user_playlist {
        if !user_playlists_ready {
            "wait"
        } else if playlist_exists {
            "user"
        } else {
            "missing-error"
        }
    } else if !supports_local_api || uses_invidious {
        "invidious"
    } else {
        "local"
    }
}

pub fn is_youtube_liked_videos(youtube_playlist_id: Option<&str>) -> bool {
    youtube_playlist_id == Some(LIKED_VIDEOS_PLAYLIST_ID)
}

/// Moving videos needs a user playlist outside search, in custom order,
/// with no removal pending and not YouTube's liked order.
pub fn can_move_videos(
    is_user_playlist: bool,
    in_search_mode: bool,
    sort_is_custom: bool,
    pending_removal_in_progress: bool,
    is_liked_videos: bool,
) -> bool {
    is_user_playlist
        && !in_search_mode
        && sort_is_custom
        && !pending_removal_in_progress
        && !is_liked_videos
}

pub fn video_dragging_possible(can_move: bool, shown_count: usize) -> bool {
    can_move && shown_count >= 2
}

/// Page title: playlist and channel joined, or the unavailable label on
/// error when neither is known.
pub fn page_title(title: &str, channel: &str, has_error: bool) -> String {
    let joined = match (title.is_empty(), channel.is_empty()) {
        (false, false) => format!("{title} | {channel}"),
        (false, true) => title.to_string(),
        (true, false) => channel.to_string(),
        (true, true) => String::new(),
    };
    if joined.is_empty() && has_error {
        "Playlist.Playlist Title Unavailable".to_string()
    } else {
        joined
    }
}

/// The search query rides the route only while non-empty; other query
/// parameters stay.
pub fn route_search_query(query: &str) -> Option<&str> {
    if query.is_empty() {
        None
    } else {
        Some(query)
    }
}

/// Cache the playlist only when transitioning to one of its videos; watch
/// pages load a chosen season themselves.
pub fn watch_transition_cache(
    is_loading: bool,
    to_path: &str,
    to_playlist_id: Option<&str>,
    playlist_id: &str,
    listed_season: &str,
) -> &'static str {
    if is_loading || !to_path.starts_with("/watch") || to_playlist_id != Some(playlist_id) {
        "keep"
    } else if !listed_season.is_empty() {
        "clear"
    } else {
        "cache"
    }
}

/// A query-only replace stays on this playlist and must not flush pending
/// deletions before the undo window elapses.
pub fn is_departure(to_path: &str, playlist_id: &str) -> bool {
    to_path != format!("/playlist/{playlist_id}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preload_rules() {
        assert!(playlist_preload_available(true, "yt-dlp"));
        assert_eq!(
            preload_video_ids(&[Some("a"), None, Some(""), Some("a"), Some("b")]),
            ["a", "b"]
        );
        assert!(preload_requires_confirmation(true, 60, 10));
        assert!(!preload_requires_confirmation(true, 50, 50));
        assert_eq!(preload_expiry_delay_ms(1000, 900), 101);
        assert_eq!(preload_expiry_delay_ms(0, 900), 0);
    }

    #[test]
    fn route_and_season_rules() {
        assert!(is_user_playlist_requested(Some("user")));
        assert!(is_show_requested(Some("1")));
        assert!(!season_select_shown(1));
        assert_eq!(season_select_values(&["1", "2"]), ["", "1", "2"]);
        assert_eq!(page_layout(false, true, "grid"), "list");
        assert!(compact_layout(680.0, 900.0));
        assert!(compact_layout(1200.0, 500.0));
        assert!(!compact_layout(1200.0, 900.0));
    }

    #[test]
    fn items_and_paging() {
        assert_eq!(start_video_index(false, &[true, false]), Some(1));
        assert_eq!(start_video_index(true, &[true]), Some(0));
        assert_eq!(
            without_pending_deletions(&[Some("a"), Some("b"), None], &["b"]),
            [Some("a"), None]
        );
        assert!(has_published_dates(&[None, Some(5.0)]));
        assert!(!has_published_dates(&[Some(0.0), None]));
        assert_eq!(available_item_indices(true, &[true, false]), [0, 1]);
        assert_eq!(available_item_indices(false, &[true, false]), [1]);
        assert_eq!(visible_item_count(true, 100, 250), 100);
        assert!(more_video_data_available(
            false,
            100,
            0,
            "invidious",
            true,
            false
        ));
        assert!(loading_pages_for(true, false, true, ""));
        assert!(!loading_pages_for(true, false, true, "boom"));
    }

    #[test]
    fn sort_rules() {
        assert_eq!(
            remote_sort_order("published_descending", &["custom"]),
            "custom"
        );
        assert_eq!(sort_label_key("custom", false), "Playlist.Sort By.Default");
        assert_eq!(sort_label_key("custom", true), "Playlist.Sort By.Custom");
        assert_eq!(sort_label_key("mystery", true), "mystery");
        assert_eq!(
            sort_loading_progress("", "local", 80, 60, 100),
            Some((80, 100))
        );
        assert_eq!(sort_loading_progress("2", "local", 80, 60, 100), None);
        assert_eq!(total_duration(&[Some(10.0), None, Some(5.0)]), (15.0, true));
    }

    #[test]
    fn move_title_and_transition() {
        assert!(can_move_videos(true, false, true, false, false));
        assert!(!can_move_videos(true, false, true, false, true));
        assert!(video_dragging_possible(true, 2));
        assert_eq!(page_title("Mix", "Chan", false), "Mix | Chan");
        assert_eq!(
            page_title("", "", true),
            "Playlist.Playlist Title Unavailable"
        );
        assert_eq!(
            watch_transition_cache(false, "/watch/abc", Some("pl"), "pl", ""),
            "cache"
        );
        assert_eq!(
            watch_transition_cache(false, "/watch/abc", Some("pl"), "pl", "2"),
            "clear"
        );
        assert!(!is_departure("/playlist/pl", "pl"));
        assert_eq!(
            playlist_load_source(true, false, false, true, false),
            "wait"
        );
        assert_eq!(
            playlist_load_source(false, true, true, false, false),
            "invidious"
        );
    }
}

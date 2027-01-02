//! Pure decisions of `src/renderer/views/Playlist/Playlist.vue`.
//!
//! Caller boundary: Vue reactivity, the store, routing, i18n, local and
//! Invidious fetching, search batches, drag reorder, preload cache checks
//! and bookmark writes stay with the caller. It hands in route values,
//! counts and plain flags.

pub const USER_PLAYLIST_VISIBLE_LIMIT: usize = 100;
pub const MOBILE_WIDTH_THRESHOLD: f64 = 680.0;
/// Matches the media query that stacks playlist info above the
/// videos; there search and sort collapse to buttons beside the
/// title instead of the wide field and select row.
pub const STACKED_LAYOUT_MAX_WIDTH: f64 = 850.0;
/// Typing in the playlist search emits after this pause; closing
/// before it fires must cancel the pending query.
pub const SEARCH_QUERY_DEBOUNCE_MS: u64 = 250;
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

/// YouTube generates a mix (`RD…`) page by page and never ends it, so
/// waiting for its last page loads forever. Its curated playlists
/// (`RDCL…`) do end. Port of `isEndlessMix` in
/// `src/renderer/helpers/playlists.js`.
pub fn is_endless_mix(playlist_id: &str) -> bool {
    playlist_id.starts_with("RD") && !playlist_id.starts_with("RDCL")
}

/// A mix as the playlist page sees it: a user playlist is never a mix,
/// whatever its id looks like.
pub fn is_mix_playlist(is_user_playlist: bool, playlist_id: &str) -> bool {
    !is_user_playlist && is_endless_mix(playlist_id)
}

/// The pages that searching, sorting, preloading, and selecting
/// downloads load first. A mix has no last page, so those cover only
/// the videos loaded so far.
pub fn remaining_pages_available(
    is_user_playlist: bool,
    playlist_id: &str,
    more_video_data_available: bool,
) -> bool {
    !is_user_playlist && !is_endless_mix(playlist_id) && more_video_data_available
}

/// Whether scrolling may load another page. Another page would keep
/// reordering a sorted mix, and a search without results would keep
/// the end of the list in view and load page after page.
pub fn next_page_available(
    more_video_data_available: bool,
    is_mix: bool,
    in_video_search_mode: bool,
    sort_is_custom: bool,
) -> bool {
    more_video_data_available && !(is_mix && (in_video_search_mode || !sort_is_custom))
}

/// Actions on a user playlist or an endless mix take the videos the
/// page lists, while those on other playlists load the whole playlist
/// (copy, queue, download selection).
pub fn uses_listed_videos(is_user_playlist: bool, playlist_id: &str) -> bool {
    is_user_playlist || is_endless_mix(playlist_id)
}

/// `+` while a remote playlist still has unloaded videos.
pub fn unloaded_videos_suffix(
    more_video_data_available: bool,
    is_user_playlist: bool,
) -> &'static str {
    if more_video_data_available && !is_user_playlist {
        "+"
    } else {
        ""
    }
}

/// The video count as shown: a mix count gains the unloaded suffix
/// (`100+`), other playlists show the plain formatted count.
pub fn video_count_label(
    formatted_count: &str,
    playlist_id: &str,
    more_video_data_available: bool,
    is_user_playlist: bool,
) -> String {
    if is_endless_mix(playlist_id) {
        format!(
            "{formatted_count}{}",
            unloaded_videos_suffix(more_video_data_available, is_user_playlist)
        )
    } else {
        formatted_count.to_string()
    }
}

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

/// Playlist info stacks above the videos at phone widths.
pub fn stacked_layout(window_width: f64) -> bool {
    window_width <= STACKED_LAYOUT_MAX_WIDTH
}

/// Collapsed controls give way to the edit form, which replaces
/// the title row entirely.
pub fn controls_collapsed(stacked_layout: bool, edit_mode: bool) -> bool {
    stacked_layout && !edit_mode
}

/// Searching one playlist is offered for more than one shown video,
/// and stays offered while a search is running even if it narrows
/// the list to one.
pub fn search_video_mode_allowed(shown_video_count: usize, in_video_search_mode: bool) -> bool {
    shown_video_count > 1 || in_video_search_mode
}

/// Whether the sort control is offered at all: nothing loaded and
/// nothing more to load hides it; a user playlist needs two shown
/// videos, a remote one two available or a non-custom order kept
/// visible so it can be changed back.
pub fn sort_shown(
    is_user_playlist: bool,
    shown_count: usize,
    available_count: usize,
    more_video_data_available: bool,
    sort_order_custom: bool,
) -> bool {
    if available_count == 0 && !more_video_data_available {
        return false;
    }
    if is_user_playlist {
        shown_count > 1
    } else {
        available_count > 1 || !sort_order_custom
    }
}

/// The collapsed header offers its sort button when sorting or a
/// season choice applies, however few rows are loaded yet.
pub fn sort_allowed(sort_shown: bool, season_select_shown: bool) -> bool {
    sort_shown || season_select_shown
}

/// Where the playlist search and sort controls render.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlaylistControls {
    /// Search and sort buttons beside the title, phone layout.
    pub collapsed: bool,
    /// The wide title in the stats row; the collapsed header
    /// carries its own title instead.
    pub wide_title: bool,
    /// The wide search field row under the stats.
    pub wide_search_row: bool,
    /// The row under the info card; collapsed it only carries the
    /// loading-pages-for-sort notice.
    pub sort_row: bool,
    pub sort_select: bool,
    pub season_select: bool,
}

pub fn playlist_controls(
    stacked_layout: bool,
    edit_mode: bool,
    search_video_mode_allowed: bool,
    sort_shown: bool,
    season_select_shown: bool,
    loading_pages_for_sort: bool,
) -> PlaylistControls {
    let collapsed = controls_collapsed(stacked_layout, edit_mode);
    PlaylistControls {
        collapsed,
        wide_title: !collapsed,
        wide_search_row: search_video_mode_allowed && !collapsed,
        sort_row: if collapsed {
            loading_pages_for_sort
        } else {
            sort_shown || season_select_shown
        },
        sort_select: !collapsed,
        season_select: season_select_shown && !collapsed,
    }
}

/// The search query as typed, plus the debounced emit still
/// pending. The same state backs the collapsed and wide fields,
/// so the query and the chosen sort survive switching layouts;
/// closing the search cancels a pending emit so a query typed
/// just before Escape cannot come back and re-filter the list.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PlaylistSearchQuery {
    pub query: String,
    pending_emit: Option<String>,
}

impl PlaylistSearchQuery {
    pub fn update(&mut self, query: &str) {
        self.query = query.to_owned();
        self.pending_emit = Some(query.to_owned());
    }

    /// The debounce fired: hand the caller the query to emit.
    pub fn take_pending_emit(&mut self) -> Option<String> {
        self.pending_emit.take()
    }

    /// Closing clears the field and drops any pending emit.
    pub fn close(&mut self) {
        self.query.clear();
        self.pending_emit = None;
    }
}

/// Rows to show from an already sorted list: a finished search
/// keeps only its matches, in sorted order, so the chosen sort
/// persists while searching; before a search finishes, and
/// without a query, every sorted row shows.
pub fn filtered_sorted_indices(
    sorted_indices: &[usize],
    matches: &[bool],
    in_search_mode: bool,
    search_finished: bool,
) -> Vec<usize> {
    if !in_search_mode || !search_finished {
        return sorted_indices.to_vec();
    }
    sorted_indices
        .iter()
        .copied()
        .filter(|index| matches.get(*index).copied().unwrap_or(false))
        .collect()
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

/// Search, sorting and the download selection load the remaining
/// pages only while [`remaining_pages_available`] holds, so a mix
/// never loads them in the background.
pub fn loading_pages_for_remaining(
    active: bool,
    remaining_pages_available: bool,
    next_page_error: &str,
) -> bool {
    active && remaining_pages_available && next_page_error.is_empty()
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

/// YouTube does not say how many videos a mix has, so the loaded ones
/// count: a missing or non-finite reported total falls back to the
/// shown count, as a user playlist always does.
pub fn shown_video_count_reported(
    is_user_playlist: bool,
    shown_count: usize,
    reported_video_count: Option<f64>,
) -> usize {
    match reported_video_count {
        Some(count) if !is_user_playlist && count.is_finite() => count.max(0.0) as usize,
        _ => shown_count,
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
    fn endless_mix_detection() {
        assert!(is_endless_mix("RDTMAKexample"));
        assert!(is_endless_mix("RD"));
        assert!(!is_endless_mix("RDCLAK5uy_example"));
        assert!(!is_endless_mix("PLexample"));
        assert!(!is_endless_mix("rdmix"));
        assert!(!is_endless_mix(""));
        assert!(!is_mix_playlist(true, "RDTMAKexample"));
        assert!(is_mix_playlist(false, "RDTMAKexample"));
    }

    #[test]
    fn endless_mix_never_loads_remaining_pages() {
        // Search, sort, preload, and download selection all gate on
        // remaining pages: a mix covers only its loaded videos.
        assert!(!remaining_pages_available(false, "RDTMAKmix", true));
        assert!(remaining_pages_available(false, "RDCLAKcurated", true));
        assert!(remaining_pages_available(false, "PLexample", true));
        assert!(!remaining_pages_available(true, "PLexample", true));
        assert!(!remaining_pages_available(false, "PLexample", false));
        for active in [true] {
            assert!(!loading_pages_for_remaining(
                active,
                remaining_pages_available(false, "RDTMAKmix", true),
                ""
            ));
            assert!(loading_pages_for_remaining(
                active,
                remaining_pages_available(false, "PLexample", true),
                ""
            ));
        }
        assert!(!loading_pages_for_remaining(true, true, "boom"));
        assert!(!loading_pages_for_remaining(false, true, ""));
    }

    #[test]
    fn endless_mix_scroll_load_more_guards() {
        // Plain scrolling still pages a mix; searching or sorting it
        // must not, or the list end stays in view / keeps reordering.
        assert!(next_page_available(true, true, false, true));
        assert!(!next_page_available(true, true, true, true));
        assert!(!next_page_available(true, true, false, false));
        assert!(next_page_available(true, false, true, false));
        assert!(!next_page_available(false, true, false, true));
    }

    #[test]
    fn endless_mix_uses_listed_videos_and_counts_loaded() {
        assert!(uses_listed_videos(false, "RDTMAKmix"));
        assert!(uses_listed_videos(true, "PLexample"));
        assert!(!uses_listed_videos(false, "RDCLAKcurated"));
        assert_eq!(shown_video_count_reported(false, 100, None), 100);
        assert_eq!(shown_video_count_reported(false, 100, Some(f64::NAN)), 100);
        assert_eq!(shown_video_count_reported(false, 100, Some(400.0)), 400);
        assert_eq!(shown_video_count_reported(true, 7, Some(400.0)), 7);
        assert_eq!(video_count_label("100", "RDTMAKmix", true, false), "100+");
        assert_eq!(video_count_label("100", "RDTMAKmix", false, false), "100");
        assert_eq!(video_count_label("400", "PLexample", true, false), "400");
        // Preload confirmation counts the loaded mix videos, so a
        // large loaded mix still confirms.
        assert!(preload_requires_confirmation(
            true,
            shown_video_count_reported(false, 100, None),
            100
        ));
        assert!(!preload_requires_confirmation(
            true,
            shown_video_count_reported(false, 30, None),
            30
        ));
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
    #[test]
    fn collapsed_controls_follow_stacked_layout_and_edit_mode() {
        assert!(stacked_layout(412.0));
        assert!(stacked_layout(850.0));
        assert!(!stacked_layout(1200.0));
        assert!(controls_collapsed(true, false));
        assert!(!controls_collapsed(true, true));
        assert!(!controls_collapsed(false, false));

        // Phone: buttons beside the title, no wide field or select
        // row; the row under the card only reports sort loading.
        let phone = playlist_controls(true, false, true, true, true, false);
        assert!(phone.collapsed && !phone.wide_title && !phone.wide_search_row);
        assert!(!phone.sort_row && !phone.sort_select && !phone.season_select);
        assert!(playlist_controls(true, false, true, true, false, true).sort_row);
        // Wide: title, search field, sort and season selects.
        let wide = playlist_controls(false, false, true, true, true, false);
        assert!(!wide.collapsed && wide.wide_title && wide.wide_search_row);
        assert!(wide.sort_row && wide.sort_select && wide.season_select);
        // Editing on a phone restores the wide title, no collapse.
        let editing = playlist_controls(true, true, true, false, false, false);
        assert!(!editing.collapsed && editing.wide_title && !editing.sort_row);
    }

    #[test]
    fn search_and_sort_offering_by_count() {
        assert!(search_video_mode_allowed(2, false));
        assert!(!search_video_mode_allowed(1, false));
        assert!(search_video_mode_allowed(1, true));

        assert!(!sort_shown(true, 5, 0, false, true));
        assert!(sort_shown(true, 2, 2, false, true));
        assert!(!sort_shown(true, 1, 1, false, false));
        assert!(sort_shown(false, 0, 2, true, true));
        // A remote playlist sorted away from custom keeps the
        // control even with one row in, so it can be undone.
        assert!(sort_shown(false, 1, 1, true, false));
        assert!(!sort_shown(false, 1, 1, false, true));
        assert!(sort_allowed(false, true));
        assert!(!sort_allowed(false, false));
    }

    #[test]
    fn closing_search_cancels_the_pending_query() {
        let mut search = PlaylistSearchQuery::default();
        search.update("bravo");
        assert_eq!(search.take_pending_emit().as_deref(), Some("bravo"));
        // Typed then closed inside the debounce window: nothing
        // is left to emit, so the full sorted list returns.
        search.update("charlie");
        search.close();
        assert_eq!(search.query, "");
        assert_eq!(search.take_pending_emit(), None);
    }

    #[test]
    fn sort_persists_while_searching() {
        // Sorted title-ascending order of three rows; only the
        // middle title matches the query.
        let sorted = [2, 0, 1];
        let matches = [false, false, true];
        assert_eq!(filtered_sorted_indices(&sorted, &matches, true, true), [2]);
        assert_eq!(
            filtered_sorted_indices(&sorted, &[true, false, true], true, true),
            [2, 0]
        );
        // Unfinished search and no query show the sorted list whole.
        assert_eq!(
            filtered_sorted_indices(&sorted, &matches, true, false),
            sorted
        );
        assert_eq!(
            filtered_sorted_indices(&sorted, &matches, false, true),
            sorted
        );
    }
}

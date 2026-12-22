//! Port of the pure header-layout, search, and suggestion logic of
//! `src/renderer/components/TopNav/TopNav.vue`.
//!
//! Caller boundary: the caller owns Vue, the store, DOM measurement, the
//! router and tab navigation service, suggestion and preview requests,
//! URL parsing helpers, and i18n. It supplies measured header geometry,
//! store values, and resolved labels, and applies the layout, destination,
//! and visibility decisions returned here.

pub const TABLET_VIEWPORT_QUERY: &str = "(min-width: 768px)";
pub const COMPACT_LOGO_BASE_WIDTH: f64 = 440.0;
pub const COMPACT_HEADER_MAX_WIDTH: f64 = 680.0;
pub const COMPACT_HEADER_BASE_WIDTH: f64 = 240.0;
pub const NARROW_HEADER_WIDTH: f64 = 480.0;
/// A 48px touch target plus the 4px gap, per header shortcut.
pub const SHORTCUT_SPACE_PER_BUTTON: f64 = 52.0;
pub const SEARCH_RESULTS_DISPLAY_LIMIT: usize = 14;
pub const SEARCH_SUGGESTION_DEBOUNCE_MS: u64 = 200;
pub const LINK_PREVIEW_WAIT_MS: u64 = 250;
pub const SEARCH_HISTORY_TITLE_TIMEOUT_MS: u64 = 30_000;
pub const SEARCH_HREF_CACHE_LIMIT: usize = 1000;
pub const LINK_BATCH_THUMBNAIL_LIMIT: usize = 3;
pub const CHANNEL_PREVIEW_AVATAR_SIZE: u32 = 108;
pub const OUTSIDE_PRESS_FOLLOW_UP_EVENTS: [&str; 8] = [
    "pointerup",
    "mousedown",
    "mouseup",
    "touchstart",
    "touchend",
    "contextmenu",
    "click",
    "auxclick",
];

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HeaderMetrics {
    pub width: f64,
    pub navigation: f64,
    pub actions: f64,
    pub logo_text: f64,
    pub shortcut_space: f64,
}

pub fn compact_logo(metrics: HeaderMetrics, hide_search_bar: bool) -> bool {
    !hide_search_bar
        && metrics.width
            < COMPACT_LOGO_BASE_WIDTH
                + 2.0 * (metrics.navigation + metrics.logo_text).max(metrics.actions)
}

/// Equal space is reserved on each side of the centered search.
pub fn header_side_space(metrics: HeaderMetrics, compact_logo: bool) -> f64 {
    (metrics.navigation + if compact_logo { 0.0 } else { metrics.logo_text }).max(metrics.actions)
}

pub fn compact_header(metrics: HeaderMetrics) -> bool {
    metrics.width <= COMPACT_HEADER_MAX_WIDTH
        || metrics.width < COMPACT_HEADER_BASE_WIDTH + 2.0 * metrics.navigation.max(metrics.actions)
}

/// The TV layout's rail opens the search over the page, like on phones.
pub fn phone_layout(
    tv_layout: bool,
    is_capacitor: bool,
    compact_header: bool,
    capacitor_tablet_layout: bool,
) -> bool {
    tv_layout
        || if is_capacitor {
            compact_header || !capacitor_tablet_layout
        } else {
            compact_header
        }
}

pub fn narrow_header(metrics: HeaderMetrics) -> bool {
    metrics.width < NARROW_HEADER_WIDTH
}

pub fn compact_phone_actions(phone_layout: bool, narrow_header: bool) -> bool {
    phone_layout && narrow_header
}

pub fn header_shortcuts_overflow(
    phone_layout: bool,
    shortcut_space: f64,
    show_downloads_button: bool,
    show_settings_button: bool,
) -> bool {
    let buttons = show_downloads_button as u32 + show_settings_button as u32;
    phone_layout && shortcut_space < SHORTCUT_SPACE_PER_BUTTON * f64::from(buttons)
}

/// Phones hide the history arrows unless asked; TV always hides them.
pub fn phone_history_buttons(tv_layout: bool, setting: &str) -> &str {
    if tv_layout {
        "none"
    } else {
        setting
    }
}

/// Width of one measured header group: items, gaps between them, and the
/// group's own chrome. The caller measures the children.
pub fn measured_group_width(item_sizes: &[f64], gap: f64, chrome: f64) -> f64 {
    let total: f64 = item_sizes.iter().sum();
    total + (item_sizes.len().saturating_sub(1) as f64) * gap + chrome
}

/// Space left for header shortcuts. Budget phone shortcuts against the
/// logo icon so hiding the name cannot make them appear again.
pub fn shortcut_space(
    width: f64,
    phone_layout: bool,
    navigation_space: f64,
    navigation_width: f64,
    section_gap: f64,
    actions_without_shortcuts: f64,
    hide_search_bar: bool,
) -> f64 {
    width
        - if phone_layout {
            navigation_space
        } else {
            navigation_width
        }
        - section_gap
        - actions_without_shortcuts
        - if hide_search_bar {
            0.0
        } else {
            SHORTCUT_SPACE_PER_BUTTON
        }
}

pub fn sync_indicator_label(sync_settings_label: &str, sync_label: &str) -> String {
    format!("{sync_settings_label}: {sync_label}")
}

/// Search pages always pin the phone search so their query stays visible.
pub fn phone_search_pinned(
    phone_layout: bool,
    tv_layout: bool,
    hide_search_bar: bool,
    show_search_container: bool,
    always_show_mobile_search_bar: bool,
    presented_route_path: &str,
) -> bool {
    phone_layout
        && !tv_layout
        && !hide_search_bar
        && !show_search_container
        && (always_show_mobile_search_bar || presented_route_path.starts_with("/search/"))
}

pub fn use_watch_side_nav_overlay(
    hide_side_bar_on_watch_pages: bool,
    is_player_route: bool,
) -> bool {
    hide_side_bar_on_watch_pages && is_player_route
}

pub fn expand_collapse_side_bar_label_key(is_side_nav_open: bool) -> &'static str {
    if is_side_nav_open {
        "Compact side navigation"
    } else {
        "Expand side navigation"
    }
}

pub fn landing_page_path(landing_page: &str) -> String {
    format!("/{landing_page}")
}

pub fn navigation_history_addendum(option_count: usize, hint: &str) -> String {
    if option_count == 0 {
        String::new()
    } else {
        format!("\n{hint}")
    }
}

/// History movement: offset 0 does nothing; back and forward default to
/// one step.
pub fn history_offset(offset: Option<i64>, forward: bool) -> Option<i64> {
    let offset = offset.unwrap_or(if forward { 1 } else { -1 });
    (offset != 0).then_some(offset)
}

pub fn downloads_window_open(settings_window_open: bool, view: Option<&str>) -> bool {
    settings_window_open && view == Some("downloads")
}

pub fn settings_window_open(settings_window_open: bool, view: Option<&str>) -> bool {
    settings_window_open && !matches!(view, Some("about" | "downloads"))
}

pub fn show_downloads_button(
    supports_yt_dlp: bool,
    enable_downloads: bool,
    move_to_header: bool,
    minimized: bool,
    view: Option<&str>,
) -> bool {
    supports_yt_dlp
        && enable_downloads
        && move_to_header
        && !(minimized && view == Some("downloads"))
}

pub fn show_settings_button(
    is_electron: bool,
    is_capacitor: bool,
    move_to_header: bool,
    minimized: bool,
    view: Option<&str>,
) -> bool {
    (is_electron || is_capacitor)
        && move_to_header
        && (!minimized || matches!(view, Some("about" | "downloads")))
}

pub fn minimized_settings_window_title_key(view: Option<&str>) -> &'static str {
    match view {
        Some("about") => "About.About",
        Some("downloads") => "Settings.Download Settings.Download Settings",
        _ => "Settings.Settings",
    }
}

pub fn minimized_settings_window_icon(view: Option<&str>) -> [&'static str; 2] {
    match view {
        Some("about") => ["fas", "circle-info"],
        Some("downloads") => ["fas", "download"],
        _ => ["fas", "gear"],
    }
}

/// Toggling a header window closes it to its icon when open, else opens it.
pub fn window_toggle_action(is_open: bool) -> &'static str {
    if is_open {
        "closeSettingsWindowToIcon"
    } else {
        "openSettingsWindowFromIcon"
    }
}

/// Actions for text linking several videos. The web build opens tabs in
/// the browser, whose popup blocker stops all but the first, so the tabs
/// action is native-only.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LinkBatchAction {
    pub id: &'static str,
    pub label_key: &'static str,
    pub icon: [&'static str; 2],
}

pub fn link_batch_actions(is_native: bool, tabs_enabled: bool) -> Vec<LinkBatchAction> {
    let mut actions = vec![
        LinkBatchAction {
            id: "queue",
            label_key: "Video.Add to Queue",
            icon: ["fas", "add-to-queue"],
        },
        LinkBatchAction {
            id: "playlist",
            label_key: "User Playlists.Add to Playlist",
            icon: ["fas", "playlist-add"],
        },
    ];
    if is_native && tabs_enabled {
        actions.push(LinkBatchAction {
            id: "tabs",
            label_key: "Search Bar.Open in New Tabs",
            icon: ["fas", "arrow-up-right-from-square"],
        });
    }
    actions
}

/// Link-batch thumbnails load from the video host, like the preview of one
/// link, which only shows with search suggestions.
pub fn link_batch_thumbnail_count(enable_search_suggestions: bool, video_count: usize) -> usize {
    if enable_search_suggestions {
        video_count.min(LINK_BATCH_THUMBNAIL_LIMIT)
    } else {
        0
    }
}

/// Display text of a search-history entry: a link shows its title, a
/// search shows its query with any filter labels the caller resolved.
pub fn search_history_display_text(
    query: &str,
    link_type: Option<&str>,
    title: Option<&str>,
    filter_labels: &[&str],
) -> String {
    if link_type.is_some() {
        return title.unwrap_or(query).to_string();
    }
    if filter_labels.is_empty() {
        query.to_string()
    } else {
        format!("{query} ({})", filter_labels.join(", "))
    }
}

pub fn search_history_aria_label_key(link_type: Option<&str>) -> Option<&'static str> {
    match link_type {
        Some("video") => Some("Search Bar.Video Link"),
        Some("channel") => Some("Search Bar.Channel Link"),
        _ => None,
    }
}

pub fn search_history_icon(link_type: Option<&str>) -> &'static str {
    match link_type {
        Some("video") => "circle-play",
        Some("channel") => "circle-user",
        _ => "clock-rotate-left",
    }
}

/// The suggestion list: history first, then suggestions that are not
/// already in the history, up to the display limit. An empty query shows
/// the latest history alone.
pub fn active_data_list(
    history_names: &[&str],
    suggestions: &[&str],
    enable_suggestions: bool,
    using_only_history: bool,
) -> Vec<String> {
    let mut results: Vec<String> = history_names.iter().map(|name| name.to_string()).collect();
    if using_only_history || !enable_suggestions {
        return results;
    }
    for suggestion in suggestions {
        if history_names.contains(suggestion) {
            continue;
        }
        results.push(suggestion.to_string());
        if results.len() == SEARCH_RESULTS_DISPLAY_LIMIT {
            break;
        }
    }
    results
}

/// Rows before the history count are removable history entries; the rest
/// are plain suggestions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DataListRow {
    pub is_removeable: bool,
    pub is_search_history: bool,
}

pub fn data_list_row(index: usize, history_entries_count: usize) -> DataListRow {
    let is_history = index < history_entries_count;
    DataListRow {
        is_removeable: is_history,
        is_search_history: is_history,
    }
}

/// Arrow disabling: logical tabs report their own history; otherwise the
/// browser navigation state decides when it exists.
pub fn arrow_disabled(
    uses_logical_tabs: bool,
    logical_can_go: bool,
    has_current_route: bool,
    browser_can_go: Option<bool>,
) -> bool {
    if uses_logical_tabs {
        !logical_can_go
    } else if has_current_route {
        browser_can_go.is_some_and(|can_go| !can_go)
    } else {
        false
    }
}

/// The filter values clearing search filters commits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClearedSearchFilters {
    pub prioritize: &'static str,
    pub time: &'static str,
    pub search_type: &'static str,
    pub duration: &'static str,
    pub features_empty: bool,
    pub value_changed: bool,
}

pub const CLEARED_SEARCH_FILTERS: ClearedSearchFilters = ClearedSearchFilters {
    prioritize: "relevance",
    time: "",
    search_type: "all",
    duration: "",
    features_empty: true,
    value_changed: false,
};

/// Whether selected search settings differ from the cleared defaults.
pub fn search_filter_value_changed(
    prioritize: &str,
    time: &str,
    search_type: &str,
    duration: &str,
    feature_count: usize,
) -> bool {
    prioritize != "relevance"
        || !time.is_empty()
        || search_type != "all"
        || !duration.is_empty()
        || feature_count > 0
}

fn percent_decode(encoded: &str) -> Option<String> {
    let bytes = encoded.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' {
            let hex = encoded.get(index + 1..index + 3)?;
            decoded.push(u8::from_str_radix(hex, 16).ok()?);
            index += 3;
        } else {
            decoded.push(bytes[index]);
            index += 1;
        }
    }
    String::from_utf8(decoded).ok()
}

/// The submitted query of a search path, decoded; a malformed escape
/// stays as written, like the `decodeURIComponent` catch.
pub fn search_text_from_path(path: &str) -> Option<String> {
    let encoded = path.strip_prefix("/search/")?;
    if encoded.is_empty() {
        return None;
    }
    Some(percent_decode(encoded).unwrap_or_else(|| encoded.to_string()))
}

/// URLs need a scheme separator, and handles are the only scheme-less text
/// treated as one. The caller tests the channel-handle pattern.
pub fn is_plain_search_text(query_text: &str, is_channel_handle: bool) -> bool {
    !query_text.contains(':') && !is_channel_handle
}

/// Count of `https?://` links followed by non-whitespace, case-insensitive.
pub fn web_link_count(text: &str) -> usize {
    let lower = text.to_lowercase();
    let mut count = 0;
    let mut rest = lower.as_str();
    loop {
        let http = rest.find("http://");
        let https = rest.find("https://");
        let (start, scheme_len) = match (http, https) {
            (Some(a), Some(b)) if a < b => (a, 7),
            (Some(a), None) => (a, 7),
            (_, Some(b)) => (b, 8),
            (None, None) => break,
        };
        let after = &rest[start + scheme_len..];
        if after.chars().next().is_some_and(|c| !c.is_whitespace()) {
            count += 1;
        }
        rest = after;
    }
    count
}

pub fn contains_web_link(text: &str) -> bool {
    web_link_count(text) > 0
}

/// Whether the text may link to several videos, such as links copied from
/// a chat.
pub fn may_contain_link_batch(query_text: &str) -> bool {
    web_link_count(query_text) >= 2
}

/// Where a submitted search goes, from the caller's URL classification.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SearchDestination {
    TextSearch,
    ExternalMedia,
    Watch {
        video_id: String,
        query: Vec<(&'static str, String)>,
    },
    Playlist {
        playlist_id: String,
    },
    Search {
        query: String,
    },
    Hashtag {
        hashtag: String,
    },
    Post {
        post_id: String,
    },
    Channel {
        channel_id: String,
        sub_path: String,
        url: String,
    },
    Listing {
        path: String,
    },
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UrlClassification {
    pub url_type: String,
    pub video_id: String,
    pub timestamp: Option<String>,
    pub playlist_id: Option<String>,
    pub comment_id: Option<String>,
    pub is_short: bool,
    pub search_query: String,
    pub hashtag: String,
    pub post_id: String,
    pub channel_id: String,
    pub sub_path: String,
    pub url: String,
}

pub fn search_destination(
    classification: &UrlClassification,
    open_external_media: bool,
) -> SearchDestination {
    match classification.url_type.as_str() {
        "video" => {
            let mut query = Vec::new();
            if classification.is_short {
                query.push(("short", "true".to_string()));
            }
            if let Some(timestamp) = classification
                .timestamp
                .as_ref()
                .filter(|value| !value.is_empty())
            {
                query.push(("timestamp", timestamp.clone()));
            }
            if let Some(playlist_id) = classification
                .playlist_id
                .as_ref()
                .filter(|value| !value.is_empty())
            {
                query.push(("playlistId", playlist_id.clone()));
            }
            if let Some(comment_id) = classification
                .comment_id
                .as_ref()
                .filter(|value| !value.is_empty())
            {
                query.push(("commentId", comment_id.clone()));
            }
            SearchDestination::Watch {
                video_id: classification.video_id.clone(),
                query,
            }
        }
        "playlist" => SearchDestination::Playlist {
            playlist_id: classification.playlist_id.clone().unwrap_or_default(),
        },
        "search" => SearchDestination::Search {
            query: classification.search_query.clone(),
        },
        "hashtag" => SearchDestination::Hashtag {
            hashtag: classification.hashtag.clone(),
        },
        "post" => SearchDestination::Post {
            post_id: classification.post_id.clone(),
        },
        "channel" => SearchDestination::Channel {
            channel_id: classification.channel_id.clone(),
            sub_path: classification.sub_path.clone(),
            url: classification.url.clone(),
        },
        "trending" | "subscriptions" | "history" | "userplaylists" => SearchDestination::Listing {
            path: format!("/{}", classification.url_type),
        },
        _ if open_external_media => SearchDestination::ExternalMedia,
        _ => SearchDestination::TextSearch,
    }
}

/// What submitting a search opens, from the event modifiers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SearchOpenPlan {
    pub do_create_new_window: bool,
    pub do_create_new_tab: bool,
    pub background: bool,
    pub make_active: bool,
}

pub fn search_open_plan(
    shift_key: bool,
    ctrl_or_cmd_pressed: bool,
    is_middle_click: bool,
    event_is_click: bool,
    open_new_tabs_in_background: bool,
) -> SearchOpenPlan {
    let do_create_new_window = shift_key;
    let do_create_new_tab = (ctrl_or_cmd_pressed || is_middle_click) && !do_create_new_window;
    // Ctrl/Cmd+Enter switches to the new tab, but clicks open it like
    // links do.
    let background =
        is_middle_click || (do_create_new_tab && event_is_click && open_new_tabs_in_background);
    SearchOpenPlan {
        do_create_new_window,
        do_create_new_tab,
        background,
        make_active: !background,
    }
}

/// Whether a link's title is loaded here: not in a new window, not in a
/// lazy tab, and a new tab only counts inside Electron.
pub fn link_loads_here(
    do_create_new_window: bool,
    lazy_load: bool,
    do_create_new_tab: bool,
    is_electron: bool,
) -> bool {
    !do_create_new_window && !lazy_load && (!do_create_new_tab || is_electron)
}

/// Suggestions for links are never useful, and would send them to the
/// suggestion service.
pub fn should_load_suggestions(
    enable_suggestions: bool,
    query: &str,
    contains_web_link: bool,
) -> bool {
    enable_suggestions && !query.trim().is_empty() && !contains_web_link
}

/// The same query is not requested twice while one is in flight or done.
pub fn suggestion_request_duplicate(
    query: &str,
    last_suggestion_query: &str,
    request_in_flight: bool,
    completed_query: Option<&str>,
) -> bool {
    query == last_suggestion_query && (request_in_flight || completed_query == Some(query.trim()))
}

/// A link preview loads for non-plain text, and for link batches even
/// when suggestions are off.
pub fn should_update_link_preview(
    is_plain_search_text: bool,
    enable_suggestions: bool,
    may_contain_link_batch: bool,
) -> bool {
    !is_plain_search_text && (enable_suggestions || may_contain_link_batch)
}

/// Preview details joined with a middle dot, skipping blanks. The caller
/// formats the duration.
pub fn link_preview_details(author: Option<&str>, duration: Option<&str>) -> String {
    [author, duration]
        .into_iter()
        .flatten()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" • ")
}

/// Channel preview avatar at twice the displayed size instead of the 176px
/// default: the first `=s<digits>` size is rewritten.
pub fn channel_preview_avatar(url: Option<&str>) -> Option<String> {
    let url = url.filter(|value| !value.is_empty())?;
    let bytes = url.as_bytes();
    let mut index = 0;
    while index + 2 < bytes.len() {
        if bytes[index] == b'=' && bytes[index + 1] == b's' && bytes[index + 2].is_ascii_digit() {
            let mut end = index + 2;
            while end < bytes.len() && bytes[end].is_ascii_digit() {
                end += 1;
            }
            return Some(format!(
                "{}=s{}{}",
                &url[..index],
                CHANNEL_PREVIEW_AVATAR_SIZE,
                &url[end..]
            ));
        }
        index += 1;
    }
    Some(url.to_string())
}

/// Blank titles, which imported watch history can contain, fall through to
/// the next source.
pub fn non_blank_title(title: Option<&str>) -> Option<&str> {
    title.filter(|value| !value.trim().is_empty())
}

/// The href cache clears before it grows past its limit; typed suggestions
/// add entries for as long as the app runs.
pub fn href_cache_clears(current_size: usize) -> bool {
    current_size >= SEARCH_HREF_CACHE_LIMIT
}

/// The focused phone search closes on the first press outside it and keeps
/// that press from reaching the page underneath.
pub fn outside_press_swallows(
    phone_layout: bool,
    show_search_container: bool,
    has_container: bool,
    focus_inside_container: bool,
    target_inside_container: bool,
) -> bool {
    phone_layout
        && show_search_container
        && has_container
        && focus_inside_container
        && !target_inside_container
}

/// Follow-up events of a swallowed press. Returns whether to swallow this
/// event and whether the swallow state ends. Keyboard clicks have no
/// detail and never belong to the swallowed press; window touch listeners
/// are passive, so touches only stop propagating.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SwallowOutcome {
    pub swallow: bool,
    pub prevent_default: bool,
    pub state_ends: bool,
}

pub fn swallow_follow_up_event(swallowing: bool, event_type: &str, detail: i64) -> SwallowOutcome {
    if !swallowing {
        return SwallowOutcome {
            swallow: false,
            prevent_default: false,
            state_ends: false,
        };
    }
    let is_click = matches!(event_type, "click" | "auxclick");
    if is_click && detail == 0 {
        return SwallowOutcome {
            swallow: false,
            prevent_default: false,
            state_ends: true,
        };
    }
    SwallowOutcome {
        swallow: true,
        prevent_default: !event_type.starts_with("touch"),
        state_ends: is_click,
    }
}

/// The focus-search shortcut works anywhere; the slash shortcut only
/// outside text inputs.
pub fn focus_search_shortcut(
    hide_search_bar: bool,
    focus_shortcut_pressed: bool,
    slash_shortcut_pressed: bool,
    typing_in_input: bool,
) -> bool {
    !hide_search_bar && (focus_shortcut_pressed || (slash_shortcut_pressed && !typing_in_input))
}

pub fn can_focus_search(hide_search_bar: bool) -> bool {
    !hide_search_bar
}

/// Closing phone search needs the phone layout with the search shown.
pub fn can_close_phone_search(phone_layout: bool, show_search_container: bool) -> bool {
    phone_layout && show_search_container
}

#[cfg(test)]
mod tests {
    use super::*;

    fn metrics(width: f64, navigation: f64, actions: f64) -> HeaderMetrics {
        HeaderMetrics {
            width,
            navigation,
            actions,
            logo_text: 80.0,
            shortcut_space: width,
        }
    }

    #[test]
    fn header_layout_thresholds() {
        assert!(compact_logo(metrics(600.0, 100.0, 100.0), false));
        assert!(!compact_logo(metrics(900.0, 100.0, 100.0), false));
        assert!(!compact_logo(metrics(600.0, 100.0, 100.0), true));
        assert_eq!(
            header_side_space(metrics(900.0, 100.0, 150.0), false),
            180.0
        );
        assert_eq!(header_side_space(metrics(900.0, 100.0, 150.0), true), 150.0);
        assert!(compact_header(metrics(680.0, 0.0, 0.0)));
        assert!(compact_header(metrics(700.0, 300.0, 0.0)));
        assert!(!compact_header(metrics(900.0, 100.0, 100.0)));
        assert!(phone_layout(true, false, false, true));
        assert!(phone_layout(false, true, false, false));
        assert!(!phone_layout(false, true, false, true));
        assert!(narrow_header(metrics(479.0, 0.0, 0.0)));
        assert!(compact_phone_actions(true, true));
        assert!(header_shortcuts_overflow(true, 100.0, true, true));
        assert!(!header_shortcuts_overflow(true, 104.0, true, true));
        assert_eq!(phone_history_buttons(true, "both"), "none");
        assert_eq!(phone_history_buttons(false, "both"), "both");
    }

    #[test]
    fn header_measurement() {
        assert_eq!(measured_group_width(&[40.0, 40.0], 4.0, 12.0), 96.0);
        assert_eq!(measured_group_width(&[], 4.0, 12.0), 12.0);
        assert_eq!(
            shortcut_space(800.0, false, 100.0, 180.0, 8.0, 100.0, false),
            460.0
        );
        assert_eq!(
            shortcut_space(800.0, true, 100.0, 180.0, 8.0, 100.0, true),
            592.0
        );
        assert_eq!(sync_indicator_label("Sync", "Syncing"), "Sync: Syncing");
        assert!(phone_search_pinned(
            true,
            false,
            false,
            false,
            false,
            "/search/cats"
        ));
        assert!(!phone_search_pinned(
            true, false, false, true, true, "/home"
        ));
        assert!(use_watch_side_nav_overlay(true, true));
        assert_eq!(
            expand_collapse_side_bar_label_key(true),
            "Compact side navigation"
        );
        assert_eq!(landing_page_path("subscriptions"), "/subscriptions");
        assert_eq!(navigation_history_addendum(0, "hint"), "");
        assert_eq!(navigation_history_addendum(2, "hint"), "\nhint");
        assert_eq!(history_offset(None, false), Some(-1));
        assert_eq!(history_offset(Some(0), true), None);
    }

    #[test]
    fn header_windows_and_actions() {
        assert!(downloads_window_open(true, Some("downloads")));
        assert!(!settings_window_open(true, Some("about")));
        assert!(settings_window_open(true, Some("sync")));
        assert!(show_downloads_button(true, true, true, false, None));
        assert!(!show_downloads_button(
            true,
            true,
            true,
            true,
            Some("downloads")
        ));
        assert!(show_settings_button(
            false,
            true,
            true,
            true,
            Some("downloads")
        ));
        assert!(!show_settings_button(false, false, true, false, None));
        assert_eq!(
            minimized_settings_window_title_key(Some("about")),
            "About.About"
        );
        assert_eq!(
            minimized_settings_window_icon(Some("downloads")),
            ["fas", "download"]
        );
        assert_eq!(window_toggle_action(true), "closeSettingsWindowToIcon");
        assert_eq!(link_batch_actions(false, true).len(), 2);
        assert_eq!(link_batch_actions(true, true).len(), 3);
        assert_eq!(link_batch_thumbnail_count(true, 5), 3);
        assert_eq!(link_batch_thumbnail_count(false, 5), 0);
    }

    #[test]
    fn search_history_rows() {
        assert_eq!(
            search_history_display_text("cats", Some("video"), Some("Cat Video"), &[]),
            "Cat Video"
        );
        assert_eq!(
            search_history_display_text("cats", Some("video"), None, &[]),
            "cats"
        );
        assert_eq!(
            search_history_display_text("cats", None, None, &["Today", "HD"]),
            "cats (Today, HD)"
        );
        assert_eq!(
            search_history_aria_label_key(Some("channel")),
            Some("Search Bar.Channel Link")
        );
        assert_eq!(search_history_aria_label_key(None), None);
        assert_eq!(search_history_icon(Some("video")), "circle-play");
        assert_eq!(search_history_icon(None), "clock-rotate-left");
        assert_eq!(
            active_data_list(&["cats"], &["cats", "dogs"], true, false),
            ["cats", "dogs"]
        );
        assert_eq!(active_data_list(&["cats"], &["dogs"], true, true), ["cats"]);
        assert_eq!(
            active_data_list(&["cats"], &["dogs"], false, false),
            ["cats"]
        );
        assert!(data_list_row(0, 1).is_removeable);
        assert!(!data_list_row(1, 1).is_search_history);
    }

    #[test]
    fn arrows_filters_and_paths() {
        assert!(arrow_disabled(true, false, true, Some(true)));
        assert!(arrow_disabled(false, true, true, Some(false)));
        assert!(!arrow_disabled(false, true, false, Some(false)));
        assert!(!search_filter_value_changed("relevance", "", "all", "", 0));
        assert!(search_filter_value_changed("popularity", "", "all", "", 0));
        assert_eq!(
            search_text_from_path("/search/cute%20cats").as_deref(),
            Some("cute cats")
        );
        assert_eq!(search_text_from_path("/search/%zz").as_deref(), Some("%zz"));
        assert_eq!(search_text_from_path("/watch/x"), None);
        assert_eq!(search_text_from_path("/search/"), None);
    }

    #[test]
    fn plain_text_and_links() {
        assert!(is_plain_search_text("cute cats", false));
        assert!(!is_plain_search_text("https://example.com", false));
        assert!(!is_plain_search_text("@somehandle", true));
        assert_eq!(
            web_link_count("see https://a.example and HTTP://b.example"),
            2
        );
        assert_eq!(web_link_count("https:// spaced"), 0);
        assert!(contains_web_link("go https://a.example"));
        assert!(may_contain_link_batch(
            "https://a.example https://b.example"
        ));
        assert!(!may_contain_link_batch("https://a.example"));
    }

    #[test]
    fn destinations_and_open_plan() {
        let video = UrlClassification {
            url_type: "video".to_string(),
            video_id: "abc".to_string(),
            timestamp: Some("42".to_string()),
            is_short: true,
            ..UrlClassification::default()
        };
        assert_eq!(
            search_destination(&video, false),
            SearchDestination::Watch {
                video_id: "abc".to_string(),
                query: vec![
                    ("short", "true".to_string()),
                    ("timestamp", "42".to_string())
                ]
            }
        );
        let listing = UrlClassification {
            url_type: "trending".to_string(),
            ..UrlClassification::default()
        };
        assert_eq!(
            search_destination(&listing, false),
            SearchDestination::Listing {
                path: "/trending".to_string()
            }
        );
        let invalid = UrlClassification {
            url_type: "invalid_url".to_string(),
            ..UrlClassification::default()
        };
        assert_eq!(
            search_destination(&invalid, true),
            SearchDestination::ExternalMedia
        );
        assert_eq!(
            search_destination(&invalid, false),
            SearchDestination::TextSearch
        );
        let middle = search_open_plan(false, false, true, false, false);
        assert!(middle.do_create_new_tab);
        assert!(middle.background);
        assert!(!middle.make_active);
        let window = search_open_plan(true, true, false, false, false);
        assert!(window.do_create_new_window);
        assert!(!window.do_create_new_tab);
        assert!(link_loads_here(false, false, true, true));
        assert!(!link_loads_here(false, false, true, false));
    }

    #[test]
    fn suggestions_and_previews() {
        assert!(should_load_suggestions(true, "cats", false));
        assert!(!should_load_suggestions(true, "https://a.example", true));
        assert!(suggestion_request_duplicate("cats", "cats", true, None));
        assert!(suggestion_request_duplicate(
            "cats",
            "cats",
            false,
            Some("cats")
        ));
        assert!(!suggestion_request_duplicate("dogs", "cats", true, None));
        assert!(should_update_link_preview(false, false, true));
        assert!(!should_update_link_preview(true, true, true));
        assert_eq!(
            link_preview_details(Some("Author"), Some("1:23")),
            "Author • 1:23"
        );
        assert_eq!(link_preview_details(None, None), "");
        assert_eq!(
            channel_preview_avatar(Some("https://img.example/a=s176-c")).as_deref(),
            Some("https://img.example/a=s108-c")
        );
        assert_eq!(channel_preview_avatar(Some("")), None);
        assert_eq!(non_blank_title(Some(" Title ")), Some(" Title "));
        assert_eq!(non_blank_title(Some("  ")), None);
        assert!(href_cache_clears(1000));
        assert!(!href_cache_clears(999));
    }

    #[test]
    fn outside_press_and_shortcuts() {
        assert!(outside_press_swallows(true, true, true, true, false));
        assert!(!outside_press_swallows(true, true, true, true, true));
        let touch = swallow_follow_up_event(true, "touchend", 1);
        assert!(touch.swallow);
        assert!(!touch.prevent_default);
        assert!(!touch.state_ends);
        let click = swallow_follow_up_event(true, "click", 1);
        assert!(click.swallow);
        assert!(click.prevent_default);
        assert!(click.state_ends);
        let keyboard_click = swallow_follow_up_event(true, "click", 0);
        assert!(!keyboard_click.swallow);
        assert!(keyboard_click.state_ends);
        assert!(!swallow_follow_up_event(false, "click", 1).swallow);
        assert!(focus_search_shortcut(false, true, false, true));
        assert!(!focus_search_shortcut(false, false, true, true));
        assert!(focus_search_shortcut(false, false, true, false));
        assert!(!can_focus_search(true));
        assert!(can_close_phone_search(true, true));
    }
}

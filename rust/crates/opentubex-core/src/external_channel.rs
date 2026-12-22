//! Port of `src/renderer/views/ExternalChannel/ExternalChannel.vue`
//! (pure logic).
//!
//! Caller boundary: rendering, routing, the store, platform fetches,
//! the recent-channel cache, tab title/avatar, and focus stay with
//! the caller, which passes their verdicts in. That includes
//! `canPassBrowserCheck`, `platformErrorAppearance`, and
//! `appendPlatformResults` (the caller hands over the already
//! appended results of a later page). Label fields carry translation
//! keys, not translated text. There is no JavaScript unit test for
//! this view; the tests below follow the source branches.

use std::collections::HashMap;

/// The channel tabs the view knows icons and labels for.
pub const KNOWN_TABS: [&str; 4] = ["videos", "tracks", "clips", "playlists"];
/// Tab the view starts on before a channel loads.
pub const DEFAULT_CURRENT_TAB: &str = "videos";
/// Translation key when the channel name is unavailable for the tab
/// title.
pub const CHANNEL_NAME_UNAVAILABLE_KEY: &str = "Channel.Channel Name Unavailable";
/// Translation key for the not-found message.
pub const CHANNEL_NOT_FOUND_KEY: &str = "Platforms.Channel Not Found";
/// Translation key when a browser check can still be passed.
pub const BROWSER_CHECK_KEY: &str = "Platforms.Browser Check";
/// Translation key for a plain load failure.
pub const LOAD_ERROR_KEY: &str = "Platforms.Load Error";
/// Translation key for an empty tab.
pub const EMPTY_TAB_KEY: &str = "Platforms.Empty Tab";
/// Translation key for the follower count.
pub const FOLLOWER_COUNT_KEY: &str = "Platforms.Follower Count";
/// Translation key for the open-website button.
pub const OPEN_WEBSITE_KEY: &str = "Platforms.Open Website";
/// Translation key for the fetch-more button.
pub const FETCH_MORE_KEY: &str = "Search Filters.Fetch more results";
/// Fallback avatar icon while no avatar loads.
pub const AVATAR_FALLBACK_ICON: [&str; 2] = ["fas", "circle-user"];
/// Icon of the empty-tab message.
pub const EMPTY_TAB_ICON: [&str; 2] = ["fas", "box-archive"];
/// Icon of the fetch-more button.
pub const FETCH_MORE_ICON: [&str; 2] = ["fas", "magnifying-glass"];
/// Open-website button icon, size, and padding.
pub const OPEN_WEBSITE_ICON: [&str; 2] = ["fas", "arrow-up-right-from-square"];
/// Open-website button size.
pub const OPEN_WEBSITE_BUTTON_SIZE: u32 = 20;
/// Open-website button padding.
pub const OPEN_WEBSITE_BUTTON_PADDING: u32 = 8;
/// Open-website button theme.
pub const OPEN_WEBSITE_BUTTON_THEME: &str = "base-no-default";

/// The icon for a channel tab, if the view knows the tab.
pub fn tab_icon(tab: &str) -> Option<[&'static str; 2]> {
    match tab {
        "videos" => Some(["fas", "video"]),
        "tracks" => Some(["fas", "music"]),
        "clips" => Some(["fas", "film"]),
        "playlists" => Some(["fas", "list"]),
        _ => None,
    }
}

/// The label translation key for a channel tab, if known.
pub fn tab_label_key(tab: &str) -> Option<&'static str> {
    match tab {
        "videos" => Some("Global.Videos"),
        "tracks" => Some("Platforms.Tracks"),
        "clips" => Some("Subscriptions.Platforms.Clips"),
        "playlists" => Some("Platforms.Playlists"),
        _ => None,
    }
}

/// A route query value as the view reads it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QueryValue<'a> {
    /// A single string value.
    Text(&'a str),
    /// Anything else: an array, a number, `null`, or absent.
    Other,
}

/// The channel id from the route: only a string query value counts,
/// everything else is the empty string.
pub fn channel_id(query_id: QueryValue<'_>) -> &str {
    match query_id {
        QueryValue::Text(id) => id,
        QueryValue::Other => "",
    }
}

/// The tab a load opens on: the requested tab while the platform
/// offers it, else the platform's first tab. A platform with no
/// channel tabs yields `None`, the source's `undefined`.
pub fn initial_tab<'a>(channel_tabs: &[&'a str], requested: Option<&str>) -> Option<&'a str> {
    match requested {
        Some(tab) if channel_tabs.contains(&tab) => {
            channel_tabs.iter().copied().find(|known| *known == tab)
        }
        _ => channel_tabs.first().copied(),
    }
}

/// What the view's top level shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChannelView {
    /// Fullscreen loader.
    Loading,
    /// The error card with its retry button.
    Error,
    /// The channel card and the tab panel.
    Content,
}

/// The top-level state: loading wins, then a missing channel is the
/// error card.
pub fn channel_view(is_loading: bool, has_channel: bool) -> ChannelView {
    if is_loading {
        ChannelView::Loading
    } else if !has_channel {
        ChannelView::Error
    } else {
        ChannelView::Content
    }
}

/// Which message the error card shows. Not found, or no platform at
/// all, is always the not-found message; otherwise a passable
/// browser check gets its own wording.
pub fn error_message_key(
    not_found: bool,
    has_platform: bool,
    can_pass_browser_check: bool,
) -> &'static str {
    if not_found || !has_platform {
        CHANNEL_NOT_FOUND_KEY
    } else if can_pass_browser_check {
        BROWSER_CHECK_KEY
    } else {
        LOAD_ERROR_KEY
    }
}

/// Whether the follower count shows: a count must exist (`null` and
/// `undefined` are `None`; `0` counts) and the setting must allow it.
pub fn show_follower_count(follower_count: Option<f64>, hide_channel_subscriptions: bool) -> bool {
    follower_count.is_some() && !hide_channel_subscriptions
}

/// Whether the follow button shows.
pub fn show_follow_button(hide_unsubscribe_button: bool) -> bool {
    !hide_unsubscribe_button
}

/// Whether a truthy channel field (banner, description) renders.
/// `None` is absent, `null`, or `undefined`; an empty string is
/// falsy in the source and also hides.
pub fn show_channel_field(field: Option<&str>) -> bool {
    field.is_some_and(|value| !value.is_empty())
}

/// The avatar image source: `channel.avatar ?? ''`. Only `null` and
/// `undefined` fall back; an empty string stays empty.
pub fn avatar_src(avatar: Option<&str>) -> &str {
    avatar.unwrap_or("")
}

/// Whether the channel tab bar shows: only with more than one tab.
pub fn show_tab_bar(channel_tabs: &[&str]) -> bool {
    channel_tabs.len() > 1
}

/// The tab panel's role: `tabpanel` only while a tab bar exists.
pub fn panel_role(channel_tabs: &[&str]) -> Option<&'static str> {
    show_tab_bar(channel_tabs).then_some("tabpanel")
}

/// The DOM id of a tab button: `${panelId}-${tab}`.
pub fn tab_dom_id(panel_id: &str, tab: &str) -> String {
    format!("{panel_id}-{tab}")
}

/// A tab button's `tabindex`: the current tab is in the tab order,
/// the rest are reached by arrow keys.
pub fn tab_tabindex(current_tab: &str, tab: &str) -> i32 {
    if current_tab == tab {
        0
    } else {
        -1
    }
}

/// One tab's page state. `cause_present` stands for the opaque error
/// value the source keeps for the retry button and error appearance;
/// the caller owns the value itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PageState<R> {
    pub results: Vec<R>,
    pub continuation: Option<String>,
    pub loading: bool,
    pub error: bool,
    pub cause_present: bool,
    pub loaded: bool,
}

impl<R> PageState<R> {
    /// The placeholder page for a tab that has no state yet: empty,
    /// still loading, nothing loaded.
    pub fn placeholder() -> Self {
        PageState {
            results: Vec::new(),
            continuation: None,
            loading: true,
            error: false,
            cause_present: false,
            loaded: false,
        }
    }

    /// A fresh page entry as `loadPage` creates it before fetching.
    pub fn fresh() -> Self {
        PageState {
            loading: false,
            ..PageState::placeholder()
        }
    }

    /// A remembered page restored from the recent-channel cache: its
    /// results and continuation return, marked loaded and clear of
    /// any loading or error state.
    pub fn restored(results: Vec<R>, continuation: Option<String>) -> Self {
        PageState {
            results,
            continuation,
            loading: false,
            error: false,
            cause_present: false,
            loaded: true,
        }
    }
}

/// What a tab panel shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PageView {
    /// Loader, while the first page is on its way.
    Loading,
    /// The load error with its retry button.
    Error,
    /// The empty-tab message.
    Empty,
    /// The result list.
    Results,
}

/// The panel state for a page. The loader only replaces an empty
/// list, so loading more keeps the results on screen; an error wins
/// over emptiness.
pub fn page_view<R>(page: &PageState<R>) -> PageView {
    if page.loading && page.results.is_empty() {
        PageView::Loading
    } else if page.error {
        PageView::Error
    } else if page.results.is_empty() {
        PageView::Empty
    } else {
        PageView::Results
    }
}

/// Whether the error's retry button shows. Later pages try again
/// with their next-page button, unless a browser check fails them,
/// so a loaded page only retries here for a passable check.
pub fn show_page_retry<R>(page: &PageState<R>, can_pass_browser_check: bool) -> bool {
    !page.loaded || can_pass_browser_check
}

/// What the page retry button runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PageRetryAction {
    /// Load the next page again.
    LoadMore,
    /// Load the tab's first page again.
    LoadPage,
}

/// The retry action for a page: a loaded page retries its next page,
/// an unloaded one its first.
pub fn page_retry_action<R>(page: &PageState<R>) -> PageRetryAction {
    if page.loaded {
        PageRetryAction::LoadMore
    } else {
        PageRetryAction::LoadPage
    }
}

/// Whether the fetch-more wrapper shows: while a continuation
/// exists. After a failed page, the button tries again, so the
/// wrapper stays and only pauses.
pub fn show_fetch_more<R>(page: &PageState<R>) -> bool {
    page.continuation.is_some()
}

/// Whether the fetch-more wrapper is paused: while the page is in
/// error.
pub fn fetch_more_paused<R>(page: &PageState<R>) -> bool {
    page.error
}

/// Whether the error message is compact: once a page has loaded.
pub fn error_message_compact<R>(page: &PageState<R>) -> bool {
    page.loaded
}

/// Load generations. Every channel load, and every tab reload,
/// invalidates the requests of the load it replaces; a finishing
/// request only applies while its generation is still current.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LoadGeneration {
    current: u64,
}

impl LoadGeneration {
    /// Start a channel load and take its generation.
    pub fn begin_load(&mut self) -> u64 {
        self.current += 1;
        self.current
    }

    /// A tab reload invalidates in-flight requests without starting
    /// a load itself.
    pub fn invalidate(&mut self) {
        self.current += 1;
    }

    /// Whether a request of `generation` may still apply its result.
    pub fn is_current(&self, generation: u64) -> bool {
        generation == self.current
    }

    /// The generation a page load captures when it starts.
    pub fn capture(&self) -> u64 {
        self.current
    }
}

/// What starting a channel load decides before any fetch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChannelLoadStart {
    /// No platform or no channel id: not found, loading ends, and
    /// the tab title is the platform name or the unavailable label.
    NotFound { title_is_platform_name: bool },
    /// Fetch the channel and its first page.
    Fetch,
}

/// The start decision for a channel load.
pub fn channel_load_start(has_platform: bool, channel_id: &str) -> ChannelLoadStart {
    if !has_platform || channel_id.is_empty() {
        ChannelLoadStart::NotFound {
            title_is_platform_name: has_platform,
        }
    } else {
        ChannelLoadStart::Fetch
    }
}

/// The outcome of the channel fetch, as far as the view reads it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChannelFetchOutcome {
    /// A channel (with its first page loading alongside).
    Found,
    /// The platform answered `null`: not found, no error kept.
    Null,
    /// The fetch threw; the error is kept for the retry appearance.
    Threw,
}

/// The channel state after a fetch outcome: whether a channel is
/// shown, whether it counts as not found, and whether an error is
/// kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChannelFetchState {
    pub has_channel: bool,
    pub not_found: bool,
    pub error_kept: bool,
}

/// The state a fetch outcome leaves, once its generation is current.
pub fn channel_fetch_state(outcome: ChannelFetchOutcome) -> ChannelFetchState {
    match outcome {
        ChannelFetchOutcome::Found => ChannelFetchState {
            has_channel: true,
            not_found: false,
            error_kept: false,
        },
        ChannelFetchOutcome::Null => ChannelFetchState {
            has_channel: false,
            not_found: true,
            error_kept: false,
        },
        ChannelFetchOutcome::Threw => ChannelFetchState {
            has_channel: false,
            not_found: false,
            error_kept: true,
        },
    }
}

/// Whether `loadPage` starts a fetch: never while one is already
/// running for the tab, and a loaded tab only fetches for more.
pub fn should_load_page<R>(page: &PageState<R>, more: bool) -> bool {
    !page.loading && (!page.loaded || more)
}

/// The continuation a page fetch asks for: the current one when
/// loading more, `null` for a first page.
pub fn requested_continuation<R>(page: &PageState<R>, more: bool) -> Option<&str> {
    if more {
        page.continuation.as_deref()
    } else {
        None
    }
}

/// Apply a successful page fetch. For a later page the caller passes
/// the results already appended to the shown ones; a first page
/// replaces them. Either way the page is loaded and error-free.
pub fn apply_page_success<R>(
    page: &mut PageState<R>,
    results: Vec<R>,
    continuation: Option<String>,
) {
    page.results = results;
    page.continuation = continuation;
    page.loaded = true;
    page.error = false;
    page.cause_present = false;
    page.loading = false;
}

/// Apply a failed page fetch: the error and its cause are kept, the
/// results and continuation stay as they were.
pub fn apply_page_failure<R>(page: &mut PageState<R>) {
    page.error = true;
    page.cause_present = true;
    page.loading = false;
}

/// The pages worth remembering for going back to the channel: only
/// loaded tabs, with their results and continuation.
pub fn rememberable_pages<R: Clone>(
    pages: &HashMap<String, PageState<R>>,
) -> HashMap<String, (Vec<R>, Option<String>)> {
    pages
        .iter()
        .filter(|(_, page)| page.loaded)
        .map(|(tab, page)| {
            (
                tab.clone(),
                (page.results.clone(), page.continuation.clone()),
            )
        })
        .collect()
}

/// Whether changing to a tab replaces the route query, so back and
/// reload return to the tab. The replacement preserves scroll.
pub fn should_replace_route_tab(route_tab: Option<&str>, tab: &str) -> bool {
    route_tab != Some(tab)
}

/// The tab an arrow key moves to from `tab`, wrapping around. Only
/// `ArrowLeft` steps back; any other key steps forward, as the
/// source's handler only distinguishes left. A tab the platform does
/// not offer keeps the source's `-1` index arithmetic. No tabs at
/// all yields `None`, where the source would select `undefined`.
pub fn focus_next_tab<'a>(channel_tabs: &[&'a str], tab: &str, key: &str) -> Option<&'a str> {
    if channel_tabs.is_empty() {
        return None;
    }
    let len = channel_tabs.len() as i64;
    let index = channel_tabs
        .iter()
        .position(|known| *known == tab)
        .map_or(-1, |position| position as i64);
    let step = if key == "ArrowLeft" { len - 1 } else { 1 };
    let next = (index + step).rem_euclid(len);
    Some(channel_tabs[next as usize])
}

/// Whether a tab reload forgets the remembered channel: only while
/// a platform and channel id are on the route.
pub fn forget_on_reload(has_platform: bool, channel_id: &str) -> bool {
    has_platform && !channel_id.is_empty()
}

/// The route query keys whose change reloads the channel. A tab
/// change alone does not.
pub const RELOAD_QUERY_KEYS: [&str; 2] = ["platform", "id"];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tab_icons_and_labels() {
        assert_eq!(tab_icon("videos"), Some(["fas", "video"]));
        assert_eq!(tab_icon("tracks"), Some(["fas", "music"]));
        assert_eq!(tab_icon("clips"), Some(["fas", "film"]));
        assert_eq!(tab_icon("playlists"), Some(["fas", "list"]));
        assert_eq!(tab_icon("about"), None);
        assert_eq!(tab_label_key("videos"), Some("Global.Videos"));
        assert_eq!(tab_label_key("tracks"), Some("Platforms.Tracks"));
        assert_eq!(
            tab_label_key("clips"),
            Some("Subscriptions.Platforms.Clips")
        );
        assert_eq!(tab_label_key("playlists"), Some("Platforms.Playlists"));
        assert_eq!(tab_label_key("about"), None);
        assert_eq!(DEFAULT_CURRENT_TAB, "videos");
    }

    #[test]
    fn channel_id_only_from_a_string_query() {
        assert_eq!(channel_id(QueryValue::Text("abc")), "abc");
        assert_eq!(channel_id(QueryValue::Text("")), "");
        assert_eq!(channel_id(QueryValue::Other), "");
    }

    #[test]
    fn initial_tab_prefers_the_requested_one() {
        let tabs = ["videos", "playlists"];
        assert_eq!(initial_tab(&tabs, Some("playlists")), Some("playlists"));
        assert_eq!(initial_tab(&tabs, Some("tracks")), Some("videos"));
        assert_eq!(initial_tab(&tabs, None), Some("videos"));
        assert_eq!(initial_tab(&[], Some("videos")), None);
    }

    #[test]
    fn channel_view_states() {
        assert_eq!(channel_view(true, false), ChannelView::Loading);
        assert_eq!(channel_view(true, true), ChannelView::Loading);
        assert_eq!(channel_view(false, false), ChannelView::Error);
        assert_eq!(channel_view(false, true), ChannelView::Content);
    }

    #[test]
    fn error_message_choice() {
        assert_eq!(error_message_key(true, true, true), CHANNEL_NOT_FOUND_KEY);
        assert_eq!(error_message_key(false, false, true), CHANNEL_NOT_FOUND_KEY);
        assert_eq!(error_message_key(false, true, true), BROWSER_CHECK_KEY);
        assert_eq!(error_message_key(false, true, false), LOAD_ERROR_KEY);
    }

    #[test]
    fn follower_count_and_follow_button_visibility() {
        assert!(show_follower_count(Some(0.0), false));
        assert!(show_follower_count(Some(1200.0), false));
        assert!(!show_follower_count(None, false));
        assert!(!show_follower_count(Some(1200.0), true));
        assert!(show_follow_button(false));
        assert!(!show_follow_button(true));
    }

    #[test]
    fn channel_fields_keep_js_falsiness_and_nullishness() {
        assert!(show_channel_field(Some("banner.jpg")));
        assert!(!show_channel_field(Some("")));
        assert!(!show_channel_field(None));
        assert_eq!(avatar_src(Some("avatar.jpg")), "avatar.jpg");
        assert_eq!(avatar_src(Some("")), "");
        assert_eq!(avatar_src(None), "");
    }

    #[test]
    fn tab_bar_and_panel_aria() {
        assert!(!show_tab_bar(&["videos"]));
        assert!(show_tab_bar(&["videos", "playlists"]));
        assert!(!show_tab_bar(&[]));
        assert_eq!(panel_role(&["videos"]), None);
        assert_eq!(panel_role(&["videos", "playlists"]), Some("tabpanel"));
        assert_eq!(tab_dom_id("panel", "videos"), "panel-videos");
        assert_eq!(tab_tabindex("videos", "videos"), 0);
        assert_eq!(tab_tabindex("videos", "playlists"), -1);
    }

    #[test]
    fn page_state_shapes() {
        let placeholder = PageState::<i32>::placeholder();
        assert!(placeholder.results.is_empty());
        assert_eq!(placeholder.continuation, None);
        assert!(placeholder.loading);
        assert!(!placeholder.loaded);

        let fresh = PageState::<i32>::fresh();
        assert!(!fresh.loading);
        assert!(!fresh.loaded);

        let restored = PageState::restored(vec![1, 2], Some("next".to_string()));
        assert_eq!(restored.results, [1, 2]);
        assert_eq!(restored.continuation.as_deref(), Some("next"));
        assert!(restored.loaded);
        assert!(!restored.loading);
        assert!(!restored.error);
    }

    #[test]
    fn page_view_states() {
        let mut page = PageState::<i32>::placeholder();
        assert_eq!(page_view(&page), PageView::Loading);
        page.loading = false;
        assert_eq!(page_view(&page), PageView::Empty);
        page.error = true;
        assert_eq!(page_view(&page), PageView::Error);
        // Loading more keeps the results on screen.
        page.error = false;
        page.results = vec![1];
        page.loading = true;
        assert_eq!(page_view(&page), PageView::Results);
    }

    #[test]
    fn page_retry_rules() {
        let mut page = PageState::<i32>::fresh();
        assert!(show_page_retry(&page, false));
        assert_eq!(page_retry_action(&page), PageRetryAction::LoadPage);
        assert!(!error_message_compact(&page));

        page.loaded = true;
        assert!(!show_page_retry(&page, false));
        assert!(show_page_retry(&page, true));
        assert_eq!(page_retry_action(&page), PageRetryAction::LoadMore);
        assert!(error_message_compact(&page));
    }

    #[test]
    fn fetch_more_follows_the_continuation() {
        let mut page = PageState::<i32>::fresh();
        assert!(!show_fetch_more(&page));
        page.continuation = Some("next".to_string());
        assert!(show_fetch_more(&page));
        assert!(!fetch_more_paused(&page));
        page.error = true;
        assert!(show_fetch_more(&page));
        assert!(fetch_more_paused(&page));
    }

    #[test]
    fn generations_invalidate_replaced_loads() {
        let mut generation = LoadGeneration::default();
        let first = generation.begin_load();
        assert!(generation.is_current(first));
        let second = generation.begin_load();
        assert!(!generation.is_current(first));
        assert!(generation.is_current(second));
        assert_eq!(generation.capture(), second);
        generation.invalidate();
        assert!(!generation.is_current(second));
    }

    #[test]
    fn channel_load_start_decision() {
        assert_eq!(channel_load_start(true, "abc"), ChannelLoadStart::Fetch);
        assert_eq!(
            channel_load_start(true, ""),
            ChannelLoadStart::NotFound {
                title_is_platform_name: true
            }
        );
        assert_eq!(
            channel_load_start(false, "abc"),
            ChannelLoadStart::NotFound {
                title_is_platform_name: false
            }
        );
    }

    #[test]
    fn channel_fetch_outcomes() {
        assert_eq!(
            channel_fetch_state(ChannelFetchOutcome::Found),
            ChannelFetchState {
                has_channel: true,
                not_found: false,
                error_kept: false
            }
        );
        assert_eq!(
            channel_fetch_state(ChannelFetchOutcome::Null),
            ChannelFetchState {
                has_channel: false,
                not_found: true,
                error_kept: false
            }
        );
        assert_eq!(
            channel_fetch_state(ChannelFetchOutcome::Threw),
            ChannelFetchState {
                has_channel: false,
                not_found: false,
                error_kept: true
            }
        );
    }

    #[test]
    fn page_load_guard_and_continuation() {
        let mut page = PageState::<i32>::fresh();
        assert!(should_load_page(&page, false));
        page.loading = true;
        assert!(!should_load_page(&page, false));
        assert!(!should_load_page(&page, true));
        page.loading = false;
        page.loaded = true;
        page.continuation = Some("next".to_string());
        assert!(!should_load_page(&page, false));
        assert!(should_load_page(&page, true));
        assert_eq!(requested_continuation(&page, true), Some("next"));
        assert_eq!(requested_continuation(&page, false), None);
    }

    #[test]
    fn applying_page_results() {
        let mut page = PageState::restored(vec![1], Some("next".to_string()));
        page.loading = true;
        page.error = true;
        page.cause_present = true;
        apply_page_success(&mut page, vec![1, 2], None);
        assert_eq!(page.results, [1, 2]);
        assert_eq!(page.continuation, None);
        assert!(page.loaded);
        assert!(!page.loading);
        assert!(!page.error);
        assert!(!page.cause_present);

        page.loading = true;
        apply_page_failure(&mut page);
        assert!(page.error);
        assert!(page.cause_present);
        assert!(!page.loading);
        // Results survive a failed later page.
        assert_eq!(page.results, [1, 2]);
    }

    #[test]
    fn only_loaded_pages_are_remembered() {
        let mut pages = HashMap::new();
        pages.insert(
            "videos".to_string(),
            PageState::restored(vec![1], Some("next".to_string())),
        );
        pages.insert("playlists".to_string(), PageState::<i32>::fresh());
        let remembered = rememberable_pages(&pages);
        assert_eq!(remembered.len(), 1);
        assert_eq!(remembered["videos"].0, [1]);
        assert_eq!(remembered["videos"].1.as_deref(), Some("next"));
    }

    #[test]
    fn route_tab_replacement() {
        assert!(should_replace_route_tab(None, "videos"));
        assert!(should_replace_route_tab(Some("playlists"), "videos"));
        assert!(!should_replace_route_tab(Some("videos"), "videos"));
    }

    #[test]
    fn arrow_keys_wrap_between_tabs() {
        let tabs = ["videos", "tracks", "playlists"];
        assert_eq!(
            focus_next_tab(&tabs, "videos", "ArrowRight"),
            Some("tracks")
        );
        assert_eq!(
            focus_next_tab(&tabs, "playlists", "ArrowRight"),
            Some("videos")
        );
        assert_eq!(
            focus_next_tab(&tabs, "videos", "ArrowLeft"),
            Some("playlists")
        );
        assert_eq!(focus_next_tab(&tabs, "tracks", "ArrowLeft"), Some("videos"));
        // Anything that is not ArrowLeft steps forward.
        assert_eq!(focus_next_tab(&tabs, "videos", "ArrowDown"), Some("tracks"));
        assert_eq!(
            focus_next_tab(&["videos"], "videos", "ArrowLeft"),
            Some("videos")
        );
        assert_eq!(focus_next_tab(&[], "videos", "ArrowRight"), None);
    }

    #[test]
    fn arrow_keys_with_unknown_tab_keep_minus_one_arithmetic() {
        let tabs = ["videos", "tracks", "playlists"];
        assert_eq!(focus_next_tab(&tabs, "bogus", "ArrowRight"), Some("videos"));
        assert_eq!(focus_next_tab(&tabs, "bogus", "ArrowLeft"), Some("tracks"));
    }

    #[test]
    fn reload_forgets_only_a_routed_channel() {
        assert!(forget_on_reload(true, "abc"));
        assert!(!forget_on_reload(true, ""));
        assert!(!forget_on_reload(false, "abc"));
        assert_eq!(RELOAD_QUERY_KEYS, ["platform", "id"]);
    }
}

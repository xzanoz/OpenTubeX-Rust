//! Port of the pure decisions in `src/renderer/views/Hashtag/Hashtag.vue`.
//!
//! Caller boundary: Vue rendering, routing, the store, local and Invidious
//! requests, parsing their responses, toasts, tab focus, and number
//! formatting stay with the caller. This module holds the page state and
//! its reset, the hashtag normalization, the tab and status decisions, and
//! the fallback and retry branches.

/// Translation key of the load error status.
pub const LOAD_ERROR_KEY: &str = "Hashtag.Load Error";
/// Translation key of the empty status.
pub const EMPTY_KEY: &str = "Hashtag.This hashtag does not currently have any videos";
/// Translation key of the unsupported-page status.
pub const UNSUPPORTED_KEY: &str = "Yattee Server.Unsupported page";

/// The two tabs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HashtagTab {
    #[default]
    Videos,
    Shorts,
}

/// Which backend served the videos.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ApiUsed {
    #[default]
    Local,
    Invidious,
}

/// The page state `resetData` restores, plus the counts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HashtagState {
    pub is_loading: bool,
    pub unsupported: bool,
    pub load_failed: bool,
    pub shorts_load_failed: bool,
    pub has_feed: bool,
    pub has_continuation: bool,
    pub current_tab: HashtagTab,
    pub shorts_count: usize,
    pub has_shorts_continuation: bool,
    pub shorts_loaded: bool,
    pub is_loading_shorts: bool,
    pub video_count: Option<i64>,
    pub channel_count: Option<i64>,
    pub videos_count: usize,
    pub api_used: ApiUsed,
    pub page_number: u64,
    pub is_loading_more: bool,
    pub next_page_failed: bool,
    pub has_more_videos: bool,
}

impl Default for HashtagState {
    fn default() -> Self {
        HashtagState {
            is_loading: true,
            unsupported: false,
            load_failed: false,
            shorts_load_failed: false,
            has_feed: false,
            has_continuation: false,
            current_tab: HashtagTab::Videos,
            shorts_count: 0,
            has_shorts_continuation: false,
            shorts_loaded: false,
            is_loading_shorts: false,
            video_count: None,
            channel_count: None,
            videos_count: 0,
            api_used: ApiUsed::Local,
            page_number: 1,
            is_loading_more: false,
            next_page_failed: false,
            has_more_videos: false,
        }
    }
}

impl HashtagState {
    /// `resetData`: everything back to the initial state. The hashtag
    /// itself and the request generation are not part of the reset.
    pub fn reset(&mut self) {
        *self = HashtagState::default();
    }

    /// Items shown for the current tab.
    pub fn shown_count(&self) -> usize {
        match self.current_tab {
            HashtagTab::Shorts => self.shorts_count,
            HashtagTab::Videos => self.videos_count,
        }
    }

    /// Whether another page exists for the current tab.
    pub fn has_more_results(&self) -> bool {
        match self.current_tab {
            HashtagTab::Shorts => self.has_shorts_continuation,
            HashtagTab::Videos => self.has_more_videos,
        }
    }

    /// The auto-load wrapper key: `${currentTab}:${autoLoadRevision}`.
    pub fn auto_load_key(&self, revision: u64) -> String {
        let tab = match self.current_tab {
            HashtagTab::Videos => "videos",
            HashtagTab::Shorts => "shorts",
        };
        format!("{tab}:{revision}")
    }
}

/// Why normalizing a hashtag failed: `decodeURIComponent` throws a
/// `URIError` on a malformed percent escape or invalid UTF-8.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DecodeError {
    MalformedEscape,
    InvalidUtf8,
}

/// `decodeURIComponent(route.params.hashtag).toLowerCase()`: hashtag pages
/// only exist in lowercase. `+` stays a plus; only `%XX` escapes decode.
pub fn normalize_hashtag(raw: &str) -> Result<String, DecodeError> {
    let bytes = raw.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' {
            let hex = bytes
                .get(index + 1..index + 3)
                .ok_or(DecodeError::MalformedEscape)?;
            let text = std::str::from_utf8(hex).map_err(|_| DecodeError::MalformedEscape)?;
            let byte = u8::from_str_radix(text, 16).map_err(|_| DecodeError::MalformedEscape)?;
            decoded.push(byte);
            index += 3;
        } else {
            decoded.push(bytes[index]);
            index += 1;
        }
    }
    let text = String::from_utf8(decoded).map_err(|_| DecodeError::InvalidUtf8)?;
    Ok(text.to_lowercase())
}

/// The tab title set once loading settles: `#<hashtag>`.
pub fn tab_title(hashtag: &str) -> String {
    format!("#{hashtag}")
}

/// How a count is formatted; the caller formats the number itself. Rounded
/// counts stay compact.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CountFormat {
    Plain,
    Compact,
}

pub fn count_format(is_rounded: bool) -> CountFormat {
    if is_rounded {
        CountFormat::Compact
    } else {
        CountFormat::Plain
    }
}

/// The stats line: the present count texts joined with a bullet. Empty
/// texts are filtered out, as `.filter(Boolean)` does; no counts give the
/// empty string, which hides the line.
pub fn stats_text(video_text: Option<&str>, channel_text: Option<&str>) -> String {
    [video_text, channel_text]
        .into_iter()
        .flatten()
        .filter(|text| !text.is_empty())
        .collect::<Vec<_>>()
        .join(" • ")
}

/// Whether the Shorts tab exists: a feed is loaded and it has the tab.
pub fn has_shorts_tab(has_feed: bool, feed_has_shorts_tab: bool) -> bool {
    has_feed && feed_has_shorts_tab
}

/// A tab's `tabindex`: the selected tab is focusable, the other is not.
pub fn tab_index(selected: bool) -> i32 {
    if selected {
        0
    } else {
        -1
    }
}

/// Which tab labels the panel, when the Shorts tab exists at all.
pub fn panel_labelled_by(has_shorts: bool, current_tab: HashtagTab) -> Option<HashtagTab> {
    if has_shorts {
        Some(current_tab)
    } else {
        None
    }
}

/// Whether Shorts render YouTube-style: the Shorts tab with the custom
/// Shorts player.
pub fn youtube_style_shorts(current_tab: HashtagTab, use_custom_player: bool) -> bool {
    current_tab == HashtagTab::Shorts && use_custom_player
}

/// What the panel body shows, in template order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PanelBody {
    ShortsLoader,
    List,
    Unsupported,
    LoadError,
    Empty,
}

/// Inputs to the panel-body decision.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PanelInputs {
    pub current_tab: HashtagTab,
    pub is_loading_shorts: bool,
    pub shown_count: usize,
    pub unsupported: bool,
    pub load_failed: bool,
    pub shorts_load_failed: bool,
}

pub fn panel_body(inputs: PanelInputs) -> PanelBody {
    if inputs.current_tab == HashtagTab::Shorts && inputs.is_loading_shorts {
        PanelBody::ShortsLoader
    } else if inputs.shown_count > 0 {
        PanelBody::List
    } else if inputs.unsupported {
        PanelBody::Unsupported
    } else if match inputs.current_tab {
        HashtagTab::Shorts => inputs.shorts_load_failed,
        HashtagTab::Videos => inputs.load_failed,
    } {
        PanelBody::LoadError
    } else {
        PanelBody::Empty
    }
}

/// What the load-error retry button does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RetryAction {
    ReloadHashtag,
    ChangeToShorts,
}

pub fn retry_action(current_tab: HashtagTab) -> RetryAction {
    match current_tab {
        HashtagTab::Shorts => RetryAction::ChangeToShorts,
        HashtagTab::Videos => RetryAction::ReloadHashtag,
    }
}

/// What renders under the list: the fetch-more wrapper, the no-more
/// message, or nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PaginationFooter {
    FetchMore,
    NoMoreResults,
    None,
}

pub fn pagination_footer(has_more: bool, shown_count: usize) -> PaginationFooter {
    if has_more {
        PaginationFooter::FetchMore
    } else if shown_count > 0 {
        PaginationFooter::NoMoreResults
    } else {
        PaginationFooter::None
    }
}

/// Which backend the first load uses: local only with local API support
/// and a `local` preference.
pub fn first_load_is_local(supports_local_api: bool, backend_preference: &str) -> bool {
    supports_local_api && backend_preference == "local"
}

/// Whether an Invidious request carries the fallback signal: only the
/// first page falls back.
pub fn invidious_fallback_signal(page: u64) -> bool {
    page == 1
}

/// After an Invidious page loads: more pages exist while pages come back
/// non-empty, and the page number advances.
pub fn invidious_page_result(fetched_count: usize, page_number: u64) -> (bool, u64) {
    (fetched_count > 0, page_number + 1)
}

/// What an Invidious failure does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InvidiousFailure {
    /// A later page failed: keep the videos and wait for a retry.
    WaitForRetry,
    /// Fall back to the local backend from scratch.
    FallBackToLocal,
    /// Show the unsupported or load-error status.
    ShowStatus { unsupported: bool },
}

/// Inputs to the Invidious failure branch.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct InvidiousFailureInputs {
    pub page: u64,
    pub is_unsupported_error: bool,
    pub supports_local_api: bool,
    pub uses_invidious_api: bool,
    pub backend_fallback: bool,
}

pub fn invidious_failure(inputs: InvidiousFailureInputs) -> InvidiousFailure {
    if inputs.page > 1 {
        InvidiousFailure::WaitForRetry
    } else if inputs.supports_local_api && inputs.uses_invidious_api && inputs.backend_fallback {
        InvidiousFailure::FallBackToLocal
    } else {
        InvidiousFailure::ShowStatus {
            unsupported: inputs.is_unsupported_error,
        }
    }
}

/// Whether the error toast shows for an Invidious failure: unsupported
/// pages get the status message instead.
pub fn shows_invidious_error_toast(is_unsupported_error: bool) -> bool {
    !is_unsupported_error
}

/// What a local failure does on the first load.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LocalFailure {
    FallBackToInvidious,
    ShowLoadError,
}

/// Only a `local` preference with fallback enabled retries on Invidious.
pub fn local_failure(backend_preference: &str, backend_fallback: bool) -> LocalFailure {
    if backend_preference == "local" && backend_fallback {
        LocalFailure::FallBackToInvidious
    } else {
        LocalFailure::ShowLoadError
    }
}

/// Whether a response still applies: its generation is the current one.
pub fn generation_current(generation: u64, current: u64) -> bool {
    generation == current
}

/// Whether the route watcher reloads: only for the page's own route; a
/// leaving page just invalidates its responses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RouteChange {
    Reload,
    Invalidate,
}

pub fn route_change(is_own_route: bool) -> RouteChange {
    if is_own_route {
        RouteChange::Reload
    } else {
        RouteChange::Invalidate
    }
}

/// Whether a tab keydown moves focus: Alt-modified arrows are left alone.
pub fn focus_tab_applies(alt_key: bool) -> bool {
    !alt_key
}

/// Whether switching to a tab starts loading Shorts: only the Shorts tab,
/// once, and not while a load is already running.
pub fn change_tab_loads_shorts(
    tab: HashtagTab,
    shorts_loaded: bool,
    is_loading_shorts: bool,
) -> bool {
    tab == HashtagTab::Shorts && !shorts_loaded && !is_loading_shorts
}

/// Which continuation a fetch-more loads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FetchMore {
    ShortsContinuation,
    LocalContinuation,
    InvidiousPage,
    Nothing,
}

/// Fetch-more is ignored while one is already running; the videos tab
/// follows whichever backend served it.
pub fn fetch_more(
    is_loading_more: bool,
    current_tab: HashtagTab,
    supports_local_api: bool,
    api_used: ApiUsed,
) -> FetchMore {
    if is_loading_more {
        FetchMore::Nothing
    } else if current_tab == HashtagTab::Shorts {
        FetchMore::ShortsContinuation
    } else if supports_local_api && api_used == ApiUsed::Local {
        FetchMore::LocalContinuation
    } else if api_used == ApiUsed::Invidious {
        FetchMore::InvidiousPage
    } else {
        FetchMore::Nothing
    }
}

/// The fetch-more `finally` block: loading-more clears only for the current
/// generation, and a failure from the previous tab must not pause the
/// selected one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FetchMoreFinally {
    pub clear_loading_more: bool,
    pub clear_next_page_failed: bool,
}

pub fn fetch_more_finally(
    generation: u64,
    current_generation: u64,
    started_tab: HashtagTab,
    current_tab: HashtagTab,
) -> FetchMoreFinally {
    let current = generation_current(generation, current_generation);
    FetchMoreFinally {
        clear_loading_more: current,
        clear_next_page_failed: current && current_tab != started_tab,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reset_restores_initial_state() {
        let mut state = HashtagState {
            is_loading: false,
            current_tab: HashtagTab::Shorts,
            videos_count: 12,
            page_number: 4,
            next_page_failed: true,
            ..HashtagState::default()
        };
        state.reset();
        assert_eq!(state, HashtagState::default());
        assert!(state.is_loading);
        assert_eq!(state.page_number, 1);
        assert_eq!(state.api_used, ApiUsed::Local);
    }

    #[test]
    fn normalize_lowercases_and_decodes() {
        assert_eq!(normalize_hashtag("ShiorinSketch").unwrap(), "shiorinsketch");
        assert_eq!(normalize_hashtag("%E3%81%82").unwrap(), "あ");
        assert_eq!(normalize_hashtag("a+b").unwrap(), "a+b");
        assert_eq!(normalize_hashtag("Caf%C3%A9").unwrap(), "café");
        assert_eq!(normalize_hashtag("%"), Err(DecodeError::MalformedEscape));
        assert_eq!(normalize_hashtag("%zz"), Err(DecodeError::MalformedEscape));
        assert_eq!(normalize_hashtag("%C3%28"), Err(DecodeError::InvalidUtf8));
        assert_eq!(tab_title("abc"), "#abc");
    }

    #[test]
    fn stats_line_joining() {
        assert_eq!(
            stats_text(Some("47M videos"), Some("1K channels")),
            "47M videos • 1K channels"
        );
        assert_eq!(stats_text(Some("5 videos"), None), "5 videos");
        assert_eq!(stats_text(Some(""), Some("2 channels")), "2 channels");
        assert_eq!(stats_text(None, None), "");
        assert_eq!(count_format(true), CountFormat::Compact);
        assert_eq!(count_format(false), CountFormat::Plain);
    }

    #[test]
    fn tabs_and_panel_labels() {
        assert!(has_shorts_tab(true, true));
        assert!(!has_shorts_tab(false, true));
        assert_eq!(tab_index(true), 0);
        assert_eq!(tab_index(false), -1);
        assert_eq!(
            panel_labelled_by(true, HashtagTab::Shorts),
            Some(HashtagTab::Shorts)
        );
        assert_eq!(panel_labelled_by(false, HashtagTab::Videos), None);
        assert!(youtube_style_shorts(HashtagTab::Shorts, true));
        assert!(!youtube_style_shorts(HashtagTab::Videos, true));
        assert!(focus_tab_applies(false));
        assert!(!focus_tab_applies(true));
    }

    #[test]
    fn panel_body_precedence() {
        let base = PanelInputs::default();
        assert_eq!(panel_body(base), PanelBody::Empty);
        assert_eq!(
            panel_body(PanelInputs {
                shown_count: 3,
                unsupported: true,
                ..base
            }),
            PanelBody::List
        );
        assert_eq!(
            panel_body(PanelInputs {
                unsupported: true,
                load_failed: true,
                ..base
            }),
            PanelBody::Unsupported
        );
        assert_eq!(
            panel_body(PanelInputs {
                load_failed: true,
                ..base
            }),
            PanelBody::LoadError
        );
        let shorts = PanelInputs {
            current_tab: HashtagTab::Shorts,
            is_loading_shorts: true,
            shown_count: 3,
            ..base
        };
        assert_eq!(panel_body(shorts), PanelBody::ShortsLoader);
        let shorts_failed = PanelInputs {
            current_tab: HashtagTab::Shorts,
            shorts_load_failed: true,
            load_failed: false,
            ..base
        };
        assert_eq!(panel_body(shorts_failed), PanelBody::LoadError);
        assert_eq!(
            retry_action(HashtagTab::Shorts),
            RetryAction::ChangeToShorts
        );
        assert_eq!(retry_action(HashtagTab::Videos), RetryAction::ReloadHashtag);
    }

    #[test]
    fn pagination_footer_rules() {
        assert_eq!(pagination_footer(true, 0), PaginationFooter::FetchMore);
        assert_eq!(pagination_footer(false, 5), PaginationFooter::NoMoreResults);
        assert_eq!(pagination_footer(false, 0), PaginationFooter::None);
        let mut state = HashtagState {
            has_more_videos: true,
            ..HashtagState::default()
        };
        assert!(state.has_more_results());
        state.current_tab = HashtagTab::Shorts;
        assert!(!state.has_more_results());
        state.shorts_count = 7;
        assert_eq!(state.shown_count(), 7);
        assert_eq!(state.auto_load_key(3), "shorts:3");
    }

    #[test]
    fn backend_choice_and_pages() {
        assert!(first_load_is_local(true, "local"));
        assert!(!first_load_is_local(true, "invidious"));
        assert!(!first_load_is_local(false, "local"));
        assert!(invidious_fallback_signal(1));
        assert!(!invidious_fallback_signal(2));
        assert_eq!(invidious_page_result(20, 1), (true, 2));
        assert_eq!(invidious_page_result(0, 3), (false, 4));
    }

    #[test]
    fn failure_branches() {
        let base = InvidiousFailureInputs {
            page: 1,
            supports_local_api: true,
            uses_invidious_api: true,
            backend_fallback: true,
            ..InvidiousFailureInputs::default()
        };
        assert_eq!(invidious_failure(base), InvidiousFailure::FallBackToLocal);
        assert_eq!(
            invidious_failure(InvidiousFailureInputs { page: 2, ..base }),
            InvidiousFailure::WaitForRetry
        );
        assert_eq!(
            invidious_failure(InvidiousFailureInputs {
                backend_fallback: false,
                is_unsupported_error: true,
                ..base
            }),
            InvidiousFailure::ShowStatus { unsupported: true }
        );
        assert!(!shows_invidious_error_toast(true));
        assert!(shows_invidious_error_toast(false));
        assert_eq!(
            local_failure("local", true),
            LocalFailure::FallBackToInvidious
        );
        assert_eq!(local_failure("local", false), LocalFailure::ShowLoadError);
        assert_eq!(
            local_failure("invidious", true),
            LocalFailure::ShowLoadError
        );
    }

    #[test]
    fn generation_and_route_guards() {
        assert!(generation_current(2, 2));
        assert!(!generation_current(1, 2));
        assert_eq!(route_change(true), RouteChange::Reload);
        assert_eq!(route_change(false), RouteChange::Invalidate);
    }

    #[test]
    fn tab_switch_and_fetch_more() {
        assert!(change_tab_loads_shorts(HashtagTab::Shorts, false, false));
        assert!(!change_tab_loads_shorts(HashtagTab::Shorts, true, false));
        assert!(!change_tab_loads_shorts(HashtagTab::Shorts, false, true));
        assert!(!change_tab_loads_shorts(HashtagTab::Videos, false, false));
        assert_eq!(
            fetch_more(true, HashtagTab::Videos, true, ApiUsed::Local),
            FetchMore::Nothing
        );
        assert_eq!(
            fetch_more(false, HashtagTab::Shorts, false, ApiUsed::Invidious),
            FetchMore::ShortsContinuation
        );
        assert_eq!(
            fetch_more(false, HashtagTab::Videos, true, ApiUsed::Local),
            FetchMore::LocalContinuation
        );
        assert_eq!(
            fetch_more(false, HashtagTab::Videos, true, ApiUsed::Invidious),
            FetchMore::InvidiousPage
        );
        assert_eq!(
            fetch_more(false, HashtagTab::Videos, false, ApiUsed::Local),
            FetchMore::Nothing
        );
        let finally = fetch_more_finally(1, 1, HashtagTab::Videos, HashtagTab::Shorts);
        assert!(finally.clear_loading_more && finally.clear_next_page_failed);
        let stale = fetch_more_finally(1, 2, HashtagTab::Videos, HashtagTab::Shorts);
        assert!(!stale.clear_loading_more && !stale.clear_next_page_failed);
    }
}

//! Application shell: hash routing and the side navigation frame.
//!
//! Routes come from [`crate::data::parse_route`]; screens render
//! from the [`AppData`] the shell hands in (default state until the
//! shell supplies storage). Parameterized routes (search, channel,
//! playlist, watch) fetch their document from the configured
//! Invidious instance (`defaultInvidiousInstance` setting): through
//! the Tauri shell's allowlisted `invidious_get` command when
//! running in Tauri (its allowlist covers search, channels,
//! playlists, and videos), otherwise with web `fetch` against
//! [`crate::data::route_api_urls`]. Each shows loading, error, and
//! empty states instead of invented content; the last fetched
//! route is cached so re-renders and subscribe toggles do not
//! refetch. Paginated routes (channel tabs by continuation,
//! search and playlist by page number) keep their merged items
//! and next-page marker in that cache and offer Load more; a
//! failed next page keeps the items already shown. The chosen
//! locale's real YAML is fetched from
//! `static/locales/` in the background at startup and again
//! whenever `currentLocale` changes in Settings, and swapped in
//! when it arrives; until then the built-in tables render and a
//! failed fetch falls back to `en-US`, so locale loading never
//! blocks the first paint.
//!
//! Two Vue routes collapse in `parse_route`: `/settings`, `/about`,
//! and `/downloads` all parse as [`Route::RedirectRoot`] because the
//! Vue main window redirects them to `/`. This shell renders the
//! settings and about screens itself, so `RedirectRoot` shows
//! Settings and `#/about` is kept as its own destination before
//! parsing; `#/downloads` therefore also lands on Settings until a
//! downloads destination exists.

use leptos::prelude::*;
use serde_json::{json, Value};

use crate::data::{
    continuation_from_document, invidious_instance, merge_page_items, next_page_url, page_items,
    paged_route_url, parse_route, AppData, Route,
};
#[cfg(target_arch = "wasm32")]
use crate::data::{merge_route_documents, route_api_urls};
use crate::screens::extra::{
    date_key, normalize_timestamp_notes, stats_from_value, About, AboutInfo, Hashtag, HashtagInfo,
    Popular, Post, PostStatus, RemovedVideos, Stats, TimestampNotes, Trending,
};
use crate::screens::home::{FeedStatus, Home, Subscriptions};
use crate::screens::library::{History, SubscribedChannels, UserPlaylists};
use crate::screens::misc::{
    playlist_from_value, search_results_from_value, ChannelHeader, ChannelInfo, PlaylistHeader,
    PlaylistList, SearchKind, SearchResults, SettingDef, Settings, VideoRow, WatchInfo, WatchShell,
};

/// Top-level screens the shell can show, one per route kind plus
/// the about screen `parse_route` folds into `RedirectRoot`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    Home,
    Subscriptions,
    SubscribedChannels,
    Trending,
    Popular,
    History,
    UserPlaylists,
    Stats,
    Notes,
    Settings,
    About,
    Search,
    Channel,
    Playlist,
    Watch,
    Hashtag,
    Post,
    RemovedVideos,
    Unsupported,
}

/// Where the shell currently is: a parsed route, the about screen,
/// or a hash no route matches (shown as unsupported, not hidden).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Destination {
    Route(Route),
    About,
    Unknown(String),
}

/// The screen a route renders. `Default` is the landing
/// placeholder, replaced by Home like the Vue startup redirect.
pub fn screen_for_route(route: &Route) -> Screen {
    match route {
        Route::Default | Route::Home => Screen::Home,
        Route::Subscriptions => Screen::Subscriptions,
        Route::SubscribedChannels => Screen::SubscribedChannels,
        Route::Trending => Screen::Trending,
        Route::Popular => Screen::Popular,
        Route::History => Screen::History,
        Route::UserPlaylists => Screen::UserPlaylists,
        Route::Stats => Screen::Stats,
        Route::Notes => Screen::Notes,
        Route::RedirectRoot => Screen::Settings,
        Route::Search { .. } => Screen::Search,
        Route::Channel { .. } => Screen::Channel,
        Route::Playlist { .. } => Screen::Playlist,
        Route::Watch { .. } => Screen::Watch,
        Route::Hashtag { .. } => Screen::Hashtag,
        Route::Post { .. } => Screen::Post,
        Route::RemovedVideos => Screen::RemovedVideos,
        Route::ExternalMedia
        | Route::ExternalChannel
        | Route::ExternalPlaylist
        | Route::ExternalCategory
        | Route::Twitch => Screen::Unsupported,
    }
}

pub fn screen_for_destination(destination: &Destination) -> Screen {
    match destination {
        Destination::Route(route) => screen_for_route(route),
        Destination::About => Screen::About,
        Destination::Unknown(_) => Screen::Unsupported,
    }
}

/// Side navigation in display order: label and destination.
/// Settings goes through `RedirectRoot`, its parsed route.
pub const NAV_ITEMS: &[(&str, Destination)] = &[
    ("Home", Destination::Route(Route::Home)),
    ("Subscriptions", Destination::Route(Route::Subscriptions)),
    ("Channels", Destination::Route(Route::SubscribedChannels)),
    ("Trending", Destination::Route(Route::Trending)),
    ("Popular", Destination::Route(Route::Popular)),
    ("History", Destination::Route(Route::History)),
    ("Playlists", Destination::Route(Route::UserPlaylists)),
    ("Stats", Destination::Route(Route::Stats)),
    ("Notes", Destination::Route(Route::Notes)),
    ("Settings", Destination::Route(Route::RedirectRoot)),
    ("About", Destination::About),
];

/// Destination for a `location.hash` value (`#/watch/abc`, ``).
/// `#/about` stays distinct from the other `RedirectRoot` paths;
/// an unmatched hash is kept as [`Destination::Unknown`].
pub fn destination_from_hash(hash: &str) -> Destination {
    let path = hash.strip_prefix('#').unwrap_or(hash);
    let path = path.split(['?', '&']).next().unwrap_or(path);
    if path.trim_matches('/') == "about" {
        return Destination::About;
    }
    match parse_route(hash) {
        Some(route) => Destination::Route(route),
        None => Destination::Unknown(hash.to_owned()),
    }
}

/// The hash a destination is reached by. `RedirectRoot` keeps the
/// settings path it was opened from instead of its Vue target `/`.
pub fn hash_for_destination(destination: &Destination) -> String {
    match destination {
        Destination::Route(Route::RedirectRoot) => "#/settings".to_owned(),
        Destination::Route(route) => format!("#{}", route.to_path()),
        Destination::About => "#/about".to_owned(),
        Destination::Unknown(hash) => hash.clone(),
    }
}

/// Settings rows from the stored settings map: booleans toggle,
/// everything else edits as text (numbers and arrays keep their
/// JSON spelling until the shell supplies real definitions with
/// panels and labels; all rows sit in the general panel).
pub fn settings_defs(data: &AppData) -> Vec<SettingDef> {
    data.settings
        .iter()
        .map(|(key, value)| {
            let (kind, value) = match value {
                Value::Bool(_) => ("toggle", value.clone()),
                Value::String(_) => ("text", value.clone()),
                other => ("text", Value::String(other.to_string())),
            };
            SettingDef::from_value(&json!({
                "key": key,
                "label": key,
                "panel": "general",
                "kind": kind,
                "value": value,
            }))
        })
        .collect()
}

/// Watch-time days from the settings map's store shape
/// (`watchSecondsByDate` / `watchChannelsByDate`), if present.
fn stats_days(data: &AppData) -> Vec<crate::screens::extra::WatchDay> {
    let mut doc = serde_json::Map::new();
    for key in ["watchSecondsByDate", "watchChannelsByDate"] {
        if let Some(value) = data.setting(key) {
            doc.insert(key.to_owned(), value.clone());
        }
    }
    stats_from_value(&Value::Object(doc))
}

#[cfg(target_arch = "wasm32")]
fn now_ms() -> i64 {
    leptos::web_sys::js_sys::Date::now() as i64
}

#[cfg(not(target_arch = "wasm32"))]
fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis() as i64)
        .unwrap_or(0)
}

/// Minutes east of UTC; only the browser knows the viewer's zone.
#[cfg(target_arch = "wasm32")]
fn utc_offset_minutes() -> i64 {
    // `getTimezoneOffset` counts minutes west of UTC.
    -(leptos::web_sys::js_sys::Date::new_0().get_timezone_offset() as i64)
}

#[cfg(not(target_arch = "wasm32"))]
fn utc_offset_minutes() -> i64 {
    0
}

// Hash access goes through `leptos::web_sys` (a re-export) plus
// `js_sys::Reflect` for `location.hash`: the `web-sys` `Location`
// feature is not enabled by leptos/tachys and this crate has no
// direct `web-sys` dependency, so `window.location()` is not
// callable. `Window` and `EventTarget` are enabled, which covers
// the `hashchange` listener.
#[cfg(target_arch = "wasm32")]
fn current_hash() -> String {
    use leptos::web_sys::js_sys::Reflect;
    use wasm_bindgen::JsValue;
    let Some(window) = leptos::web_sys::window() else {
        return String::new();
    };
    Reflect::get(&window, &JsValue::from_str("location"))
        .ok()
        .and_then(|location| Reflect::get(&location, &JsValue::from_str("hash")).ok())
        .and_then(|hash| hash.as_string())
        .unwrap_or_default()
}

#[cfg(target_arch = "wasm32")]
fn set_hash(hash: &str) {
    use leptos::web_sys::js_sys::Reflect;
    use wasm_bindgen::JsValue;
    if let Some(window) = leptos::web_sys::window() {
        if let Ok(location) = Reflect::get(&window, &JsValue::from_str("location")) {
            let _ = Reflect::set(
                &location,
                &JsValue::from_str("hash"),
                &JsValue::from_str(hash),
            );
        }
    }
}

fn loading_note(what: &str) -> impl IntoView {
    let message = format!("Loading {what}…");
    view! { <p class="route-loading" role="status">{message}</p> }
}

fn error_note(message: &str) -> impl IntoView {
    let message = message.to_owned();
    view! { <p class="route-error feed-error" role="alert">{message}</p> }
}

/// Fetch state of the one parameterized route the shell caches,
/// keyed by instance plus route path.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
enum FetchState {
    Loading,
    Error(String),
    Ready(RoutePage),
}

/// How the next page of a route is addressed: a continuation
/// token (channel tabs) or a page number (search, playlist).
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
enum NextPage {
    Continuation(String),
    Page(u32),
}

/// One fetched route document plus its pagination state: the
/// merged item rows across every page fetched so far, where the
/// next page lives (`None` on the last page), and the Load more
/// attempt in flight or failed. A failed attempt keeps `items`
/// and `next`, so the button stays as a retry.
#[derive(Clone, Debug, PartialEq)]
struct RoutePage {
    doc: Value,
    items: Vec<Value>,
    next: Option<NextPage>,
    loading_more: bool,
    load_error: Option<String>,
}

/// Pagination state for a route's first document. Channel tabs
/// page by the continuation [`crate::data::merge_route_documents`]
/// preserved on the merged document; search and playlist page by
/// number, stopping at the playlist's `videoCount` when it says
/// the first page already holds everything. Watch (comments are
/// not fetched yet), hashtag (no first fetch yet), channel home
/// and about have no next page here.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
fn initial_page(route: &Route, doc: Value) -> RoutePage {
    let items: Vec<Value> = match route {
        Route::Channel { .. } => doc
            .get("tabItems")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default(),
        Route::Search { .. } | Route::Playlist { .. } => page_items(&doc).to_vec(),
        _ => Vec::new(),
    };
    let next = match route {
        Route::Channel { .. } => continuation_from_document(&doc)
            .filter(|token| next_page_url("", route, token).is_some())
            .map(NextPage::Continuation),
        Route::Search { .. } if !items.is_empty() => Some(NextPage::Page(2)),
        Route::Playlist { .. } if !items.is_empty() && !playlist_complete(&doc, items.len()) => {
            Some(NextPage::Page(2))
        }
        _ => None,
    };
    RoutePage {
        doc,
        items,
        next,
        loading_more: false,
        load_error: None,
    }
}

/// Whether a playlist document's `videoCount` says `held` rows
/// are all of them. No count means unknown, not complete.
fn playlist_complete(doc: &Value, held: usize) -> bool {
    doc.get("videoCount")
        .and_then(Value::as_i64)
        .is_some_and(|total| total >= 0 && held >= total as usize)
}

/// Starts a Load more attempt: the page to fetch, or `None`
/// when there is no next page or one is already in flight
/// (double clicks fetch once).
fn begin_load_more(page: &mut RoutePage) -> Option<NextPage> {
    if page.loading_more {
        return None;
    }
    let next = page.next.clone()?;
    page.loading_more = true;
    page.load_error = None;
    Some(next)
}

/// Folds one fetched next page into the state. Success merges
/// rows without duplicates and advances the marker: a fresh
/// continuation token (a repeated token or a page with nothing
/// new ends the list instead of looping), the next page number
/// (an empty or all-duplicate page, or reaching `videoCount`,
/// ends it). Failure, including an `error` field in the
/// document, records the message and keeps items and marker.
fn apply_next_page(page: &mut RoutePage, route: &Route, result: Result<Value, String>) {
    page.loading_more = false;
    let doc = match result.and_then(|doc| match doc.get("error") {
        Some(Value::String(message)) => Err(message.clone()),
        Some(other) => Err(other.to_string()),
        None => Ok(doc),
    }) {
        Ok(doc) => doc,
        Err(message) => {
            page.load_error = Some(message);
            return;
        }
    };
    page.load_error = None;
    let added = merge_page_items(&mut page.items, page_items(&doc));
    page.next = match &page.next {
        Some(NextPage::Continuation(previous)) if added > 0 => continuation_from_document(&doc)
            .filter(|token| token != previous && next_page_url("", route, token).is_some())
            .map(NextPage::Continuation),
        Some(NextPage::Page(number)) if added > 0 => {
            let complete = matches!(route, Route::Playlist { .. })
                && (playlist_complete(&doc, page.items.len())
                    || playlist_complete(&page.doc, page.items.len()));
            (!complete).then(|| NextPage::Page(number + 1))
        }
        _ => None,
    };
}

/// The API URL of the next page, from the data layer's builders.
fn next_page_api_url(instance: &str, route: &Route, next: &NextPage) -> Option<String> {
    match next {
        NextPage::Continuation(token) => next_page_url(instance, route, token),
        NextPage::Page(number) => paged_route_url(instance, route, *number),
    }
}

/// The shell `invidious_get` path for an API URL this shell
/// built: the URL minus its `{instance}/api/v1/` prefix, which
/// is exactly the allowlist's spelling (`channels/<id>/videos?
/// continuation=…`, `search/?q=…&page=2`, `playlists/<id>?
/// page=2`). `None` when the URL is not under that prefix.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
fn shell_path_for_api_url(instance: &str, url: &str) -> Option<String> {
    url.strip_prefix(instance)?
        .strip_prefix("/api/v1/")
        .map(str::to_owned)
}

type RouteFetchCache = RwSignal<Option<(String, FetchState)>>;

/// The fetch state for a parameterized route, starting the fetch
/// on first sight of its key. Reading the cache subscribes the
/// caller, so completion re-renders the screen; a matching key
/// (re-render, subscribe toggle, back navigation) never refetches.
fn route_fetch(cache: RouteFetchCache, route: &Route, snapshot: &AppData) -> FetchState {
    let instance = invidious_instance(snapshot);
    let key = format!(
        "{}|{}",
        instance.as_deref().unwrap_or_default(),
        route.to_path()
    );
    if let Some((cached_key, state)) = cache.get() {
        if cached_key == key {
            return state;
        }
    }
    let Some(instance) = instance else {
        let state = FetchState::Error(
            "No Invidious instance is configured. Set defaultInvidiousInstance in Settings."
                .to_owned(),
        );
        cache.set(Some((key, state.clone())));
        return state;
    };
    cache.set(Some((key.clone(), FetchState::Loading)));
    start_route_fetch(key, route.clone(), instance, cache);
    FetchState::Loading
}

/// Runs the fetch and stores its outcome under `key`, unless the
/// user has already moved to another route (its key wins).
#[cfg(target_arch = "wasm32")]
fn start_route_fetch(key: String, route: Route, instance: String, cache: RouteFetchCache) {
    let done_route = route.clone();
    let done: Box<dyn FnOnce(Result<Value, String>)> = Box::new(move |result| {
        if cache
            .get_untracked()
            .is_some_and(|(cached_key, _)| cached_key == key)
        {
            cache.set(Some((
                key,
                match result {
                    Ok(doc) => FetchState::Ready(initial_page(&done_route, doc)),
                    Err(message) => FetchState::Error(message),
                },
            )));
        }
    });
    // In Tauri every parameterized route goes through the shell
    // command (its allowlist covers search/channels/playlists/
    // videos); the plain web fetches the instance directly.
    let paths = invidious_shell_paths(&route);
    if !paths.is_empty() {
        if let Some(core) = tauri_core() {
            tauri_invidious_all(
                core,
                instance,
                paths,
                Box::new(move |result| {
                    done(result.and_then(|docs| merge_route_documents(&route, docs)));
                }),
            );
            return;
        }
    }
    let urls = route_api_urls(&instance, &route);
    fetch_urls(
        urls,
        Box::new(move |result| {
            done(result.and_then(|docs| merge_route_documents(&route, docs)));
        }),
    );
}

#[cfg(not(target_arch = "wasm32"))]
fn start_route_fetch(key: String, _route: Route, _instance: String, cache: RouteFetchCache) {
    cache.set(Some((
        key,
        FetchState::Error(
            "Fetching needs the browser or the Tauri shell; this host build has neither."
                .to_owned(),
        ),
    )));
}

/// Load more click: marks the cached page loading and fetches
/// its next page through the same transport as the first page
/// (Tauri shell command when present, web fetch otherwise).
/// The outcome folds back only while the cache still holds
/// this route's page awaiting that same next page, so a late
/// answer never lands on another route.
fn load_more(cache: RouteFetchCache, route: Route, instance: String) {
    let key = format!("{instance}|{}", route.to_path());
    let mut next = None;
    cache.update(|cached| {
        if let Some((cached_key, FetchState::Ready(page))) = cached {
            if *cached_key == key {
                next = begin_load_more(page);
            }
        }
    });
    let Some(next) = next else {
        return;
    };
    let Some(url) = next_page_api_url(&instance, &route, &next) else {
        finish_load_more(
            cache,
            key,
            route,
            next,
            Err("This page has no next-page address.".to_owned()),
        );
        return;
    };
    start_load_more(cache, key, route, instance, next, url);
}

fn finish_load_more(
    cache: RouteFetchCache,
    key: String,
    route: Route,
    next: NextPage,
    result: Result<Value, String>,
) {
    cache.update(|cached| {
        if let Some((cached_key, FetchState::Ready(page))) = cached {
            if *cached_key == key && page.loading_more && page.next.as_ref() == Some(&next) {
                apply_next_page(page, &route, result);
            }
        }
    });
}

#[cfg(target_arch = "wasm32")]
fn start_load_more(
    cache: RouteFetchCache,
    key: String,
    route: Route,
    instance: String,
    next: NextPage,
    url: String,
) {
    let done: Box<dyn FnOnce(Result<Value, String>)> = Box::new(move |result| {
        finish_load_more(cache, key, route, next, result);
    });
    if let Some(core) = tauri_core() {
        match shell_path_for_api_url(&instance, &url) {
            Some(path) => {
                tauri_invidious_all(
                    core,
                    instance,
                    vec![(path, None)],
                    Box::new(move |result| {
                        done(result.and_then(|mut docs| {
                            if docs.is_empty() {
                                Err("no document fetched for this page".to_owned())
                            } else {
                                Ok(docs.remove(0))
                            }
                        }));
                    }),
                );
                return;
            }
            None => {
                done(Err(format!(
                    "The Tauri shell cannot fetch this page: {url}"
                )));
                return;
            }
        }
    }
    fetch_json(url, done);
}

#[cfg(not(target_arch = "wasm32"))]
fn start_load_more(
    cache: RouteFetchCache,
    key: String,
    route: Route,
    _instance: String,
    next: NextPage,
    _url: String,
) {
    finish_load_more(
        cache,
        key,
        route,
        next,
        Err(
            "Fetching needs the browser or the Tauri shell; this host build has neither."
                .to_owned(),
        ),
    );
}

/// Load more button plus its error note, under a paginated
/// route's items. Nothing renders on the last page; a failed
/// attempt keeps the button as the retry and says why above it.
fn load_more_view(
    cache: RouteFetchCache,
    route: Route,
    snapshot: &AppData,
    page: &RoutePage,
) -> AnyView {
    let Some(instance) = invidious_instance(snapshot) else {
        return view! { <span></span> }.into_any();
    };
    let error = page.load_error.clone();
    let button = page.next.as_ref().map(|_| {
        let label = if page.loading_more {
            crate::i18n::tr("Global.Loading More", "Loading more")
        } else if matches!(&route, Route::Channel { tab: Some(tab), .. } if tab == "playlists") {
            crate::i18n::tr("User Playlists.Load More Playlists", "Load more playlists")
        } else if matches!(route, Route::Search { .. }) {
            crate::i18n::tr("Theme Discovery.Load More", "Load more")
        } else {
            crate::i18n::tr("Subscriptions.Load More Videos", "Load more videos")
        };
        let loading = page.loading_more;
        view! {
            <button
                type="button"
                class="load-more"
                disabled=loading
                aria-busy=loading.then_some("true")
                on:click=move |_| load_more(cache, route.clone(), instance.clone())
            >
                <svg
                    aria-hidden="true"
                    focusable="false"
                    width="16"
                    height="16"
                    viewBox="0 0 16 16"
                >
                    <path
                        d="M8 3v10M3 8h10"
                        fill="none"
                        stroke="currentColor"
                        stroke-width="2"
                        stroke-linecap="round"
                    />
                </svg>
                {label}
            </button>
        }
    });
    view! {
        <div class="load-more-row">
            {error.map(|message| error_note(&message))}
            {button}
        </div>
    }
    .into_any()
}

// Promise plumbing through `Reflect` + `js_sys::Function`, like the
// hash access above: no `web-sys` fetch feature and no
// `wasm-bindgen-futures` dependency in this crate.
#[cfg(target_arch = "wasm32")]
mod promise {
    use leptos::web_sys::js_sys::{Function, Reflect, JSON};
    use wasm_bindgen::{JsCast, JsValue};

    pub type Done = Box<dyn FnOnce(Result<serde_json::Value, String>)>;

    /// A callback both promise branches can hold; whichever fires
    /// first takes it, the other finds nothing.
    pub type SharedDone<T> = std::rc::Rc<std::cell::RefCell<Option<Box<dyn FnOnce(T)>>>>;

    pub fn share<T>(done: Box<dyn FnOnce(T)>) -> SharedDone<T> {
        std::rc::Rc::new(std::cell::RefCell::new(Some(done)))
    }

    pub fn finish<T>(done: &SharedDone<T>, result: T) {
        if let Some(done) = done.borrow_mut().take() {
            done(result);
        }
    }

    fn function(value: &JsValue, name: &str) -> Option<Function> {
        Reflect::get(value, &JsValue::from_str(name))
            .ok()?
            .dyn_into::<Function>()
            .ok()
    }

    pub fn error_text(value: &JsValue) -> String {
        if let Some(text) = value.as_string() {
            return text;
        }
        if let Ok(message) = Reflect::get(value, &JsValue::from_str("message")) {
            if let Some(text) = message.as_string() {
                if !text.is_empty() {
                    return text;
                }
            }
        }
        JSON::stringify(value)
            .ok()
            .and_then(|text| JsValue::from(text).as_string())
            .unwrap_or_else(|| "request failed".to_owned())
    }

    pub fn to_json(value: &JsValue) -> Result<serde_json::Value, String> {
        let text = JSON::stringify(value)
            .map_err(|error| error_text(&error))?
            .as_string()
            .ok_or_else(|| "response was not JSON".to_owned())?;
        serde_json::from_str(&text).map_err(|error| error.to_string())
    }

    /// `promise.then(on_ok, on_err)`; `on_ok` may return another
    /// promise, which the chain then waits on.
    pub fn then(
        promise: &JsValue,
        on_ok: Box<dyn FnOnce(JsValue) -> JsValue>,
        on_err: Box<dyn FnOnce(JsValue)>,
    ) {
        let Some(then) = function(promise, "then") else {
            on_err(JsValue::from_str("request did not return a promise"));
            return;
        };
        let ok = wasm_bindgen::closure::Closure::once_into_js(move |value: JsValue| on_ok(value));
        let err = wasm_bindgen::closure::Closure::once_into_js(move |value: JsValue| {
            on_err(value);
            JsValue::UNDEFINED
        });
        let _ = then.call2(promise, &ok, &err);
    }

    /// Calls `object[name](args...)`, returning its result.
    pub fn call(object: &JsValue, name: &str, args: &[JsValue]) -> Result<JsValue, String> {
        let function = function(object, name).ok_or_else(|| format!("{name} is not available"))?;
        match args {
            [] => function.call0(object),
            [one] => function.call1(object, one),
            [one, two] => function.call2(object, one, two),
            _ => return Err(format!("too many arguments for {name}")),
        }
        .map_err(|error| error_text(&error))
    }

    pub fn get(object: &JsValue, name: &str) -> Option<JsValue> {
        Reflect::get(object, &JsValue::from_str(name))
            .ok()
            .filter(|value| !value.is_undefined() && !value.is_null())
    }
}

/// GETs `url` and reads the body with `response[method]()` (`json`
/// or `text`), handing back the HTTP status and the raw body value.
#[cfg(target_arch = "wasm32")]
type BodyDone = Box<dyn FnOnce(Result<(i64, wasm_bindgen::JsValue), String>)>;

#[cfg(target_arch = "wasm32")]
fn fetch_body(url: String, method: &'static str, done: BodyDone) {
    use wasm_bindgen::JsValue;
    let done = promise::share(done);
    let Some(window) = leptos::web_sys::window() else {
        promise::finish(&done, Err("no browser window".to_owned()));
        return;
    };
    let window: JsValue = window.into();
    let fetch_promise = match promise::call(&window, "fetch", &[JsValue::from_str(&url)]) {
        Ok(promise) => promise,
        Err(message) => {
            promise::finish(&done, Err(message));
            return;
        }
    };
    let done_ok = done.clone();
    promise::then(
        &fetch_promise,
        Box::new(move |response| {
            let status = promise::get(&response, "status")
                .and_then(|status| status.as_f64())
                .unwrap_or(0.0) as i64;
            match promise::call(&response, method, &[]) {
                Ok(body_promise) => {
                    let done_body = done_ok.clone();
                    promise::then(
                        &body_promise,
                        Box::new(move |body| {
                            promise::finish(&done_body, Ok((status, body)));
                            JsValue::UNDEFINED
                        }),
                        Box::new(move |error| {
                            promise::finish(
                                &done_ok,
                                Err(format!(
                                    "HTTP {status} without a readable body: {}",
                                    promise::error_text(&error)
                                )),
                            );
                        }),
                    );
                }
                Err(message) => promise::finish(&done_ok, Err(message)),
            }
            JsValue::UNDEFINED
        }),
        Box::new(move |error| {
            promise::finish(
                &done,
                Err(format!(
                    "Could not reach the server: {}",
                    promise::error_text(&error)
                )),
            );
        }),
    );
}

/// GETs one API URL as JSON. A non-OK status still parses the body
/// (Invidious reports errors there); only a body without an `error`
/// field turns the status itself into the error.
#[cfg(target_arch = "wasm32")]
fn fetch_json(url: String, done: promise::Done) {
    fetch_body(
        url,
        "json",
        Box::new(move |result| {
            done(result.and_then(|(status, json)| {
                promise::to_json(&json).and_then(|doc| {
                    if (200..300).contains(&status) || doc.get("error").is_some() {
                        Ok(doc)
                    } else {
                        Err(format!("Invidious instance answered HTTP {status}"))
                    }
                })
            }));
        }),
    );
}

/// GETs one URL as text (locale YAML); a non-OK status is an error,
/// so a missing locale file never parses as messages.
#[cfg(target_arch = "wasm32")]
fn fetch_text(url: String, done: Box<dyn FnOnce(Result<String, String>)>) {
    fetch_body(
        url,
        "text",
        Box::new(move |result| {
            done(result.and_then(|(status, body)| {
                if (200..300).contains(&status) {
                    body.as_string()
                        .ok_or_else(|| "response was not text".to_owned())
                } else {
                    Err(format!("HTTP {status}"))
                }
            }));
        }),
    );
}

/// Runs `fetch_one` over `items` in order, collecting the documents
/// (channel header before its tab document); first error wins.
#[cfg(target_arch = "wasm32")]
fn fetch_all<T: 'static>(
    mut items: Vec<T>,
    fetch_one: std::rc::Rc<dyn Fn(T, promise::Done)>,
    done: Box<dyn FnOnce(Result<Vec<Value>, String>)>,
) {
    if items.is_empty() {
        done(Ok(Vec::new()));
        return;
    }
    let item = items.remove(0);
    let next = fetch_one.clone();
    fetch_one(
        item,
        Box::new(move |result| match result {
            Ok(doc) => fetch_all(
                items,
                next,
                Box::new(move |rest| {
                    done(rest.map(|mut docs| {
                        docs.insert(0, doc);
                        docs
                    }))
                }),
            ),
            Err(message) => done(Err(message)),
        }),
    );
}

#[cfg(target_arch = "wasm32")]
fn fetch_urls(urls: Vec<String>, done: Box<dyn FnOnce(Result<Vec<Value>, String>)>) {
    fetch_all(urls, std::rc::Rc::new(fetch_json), done);
}

/// Shell `invidious_get` arguments `(path, query)` for a
/// parameterized route, mirroring [`crate::data::route_api_urls`]
/// in the shell allowlist's spelling: search text rides in the
/// `query` argument, the live tab is `streams`. Empty for routes
/// that need no fetch.
#[cfg(any(target_arch = "wasm32", test))]
fn invidious_shell_paths(route: &Route) -> Vec<(String, Option<String>)> {
    match route {
        Route::Search { query } => vec![("search".to_owned(), Some(query.clone()))],
        Route::Watch { id } => vec![(format!("videos/{id}"), None)],
        Route::Playlist { id } => vec![(format!("playlists/{id}"), None)],
        Route::Channel { id, tab } => {
            let channel = format!("channels/{id}");
            let tab_endpoint = match tab.as_deref() {
                Some("videos") => Some("videos"),
                Some("shorts") => Some("shorts"),
                Some("live") => Some("streams"),
                Some("playlists") => Some("playlists"),
                _ => None,
            };
            match tab_endpoint {
                Some(endpoint) => vec![
                    (channel.clone(), None),
                    (format!("{channel}/{endpoint}"), None),
                ],
                None => vec![(channel, None)],
            }
        }
        _ => Vec::new(),
    }
}

/// `window.__TAURI__.core` when running in the Tauri shell (the
/// shell enables `withGlobalTauri`); `None` on the plain web.
#[cfg(target_arch = "wasm32")]
fn tauri_core() -> Option<wasm_bindgen::JsValue> {
    use wasm_bindgen::JsValue;
    leptos::web_sys::window()
        .map(JsValue::from)
        .and_then(|window| promise::get(&window, "__TAURI__"))
        .and_then(|tauri| promise::get(&tauri, "core"))
        .filter(|core| promise::get(core, "invoke").is_some())
}

/// One `invoke('invidious_get', {instance, path, query})` call.
#[cfg(target_arch = "wasm32")]
fn tauri_invidious_all(
    core: wasm_bindgen::JsValue,
    instance: String,
    paths: Vec<(String, Option<String>)>,
    done: Box<dyn FnOnce(Result<Vec<Value>, String>)>,
) {
    use wasm_bindgen::JsValue;
    let fetch_one = std::rc::Rc::new(
        move |(path, query): (String, Option<String>), done: promise::Done| {
            let args = serde_json::json!({
                "instance": instance,
                "path": path,
                "query": query,
            });
            let promise = leptos::web_sys::js_sys::JSON::parse(&args.to_string())
                .map_err(|error| promise::error_text(&error))
                .and_then(|args| {
                    promise::call(&core, "invoke", &[JsValue::from_str("invidious_get"), args])
                });
            match promise {
                Ok(promise) => {
                    let done = promise::share(done);
                    let done_ok = done.clone();
                    promise::then(
                        &promise,
                        Box::new(move |json| {
                            promise::finish(&done_ok, promise::to_json(&json));
                            JsValue::UNDEFINED
                        }),
                        Box::new(move |error| {
                            promise::finish(&done, Err(promise::error_text(&error)));
                        }),
                    );
                }
                Err(message) => done(Err(message)),
            }
        },
    );
    fetch_all(paths, fetch_one, done);
}

/// Resolved locale code plus the YAML URLs to fetch for it:
/// `en-US.yaml` first, then the chosen locale's file when it is
/// not English. Resolution runs against the active-locale codes
/// baked into [`crate::i18n::ACTIVE_LOCALES`], so `id-ID` loads
/// `id.yaml` and unknown/`system` codes load plain English.
fn locale_yaml_urls(code: &str) -> (String, Vec<String>) {
    use crate::i18n::locale_load::{locale_file_name, resolve_locale_code};
    let available: Vec<String> = crate::i18n::ACTIVE_LOCALES
        .iter()
        .map(|code| (*code).to_owned())
        .collect();
    let resolved = resolve_locale_code(code, &available);
    let mut urls = vec![format!(
        "static/locales/{}",
        locale_file_name(crate::i18n::DEFAULT_LOCALE)
    )];
    if resolved != crate::i18n::DEFAULT_LOCALE {
        urls.push(format!("static/locales/{}", locale_file_name(&resolved)));
    }
    (resolved, urls)
}

/// The `currentLocale` setting, defaulting to English when it is
/// missing or not a string.
fn current_locale_code(data: &AppData) -> String {
    data.settings
        .get("currentLocale")
        .and_then(|value| value.as_str())
        .unwrap_or(crate::i18n::DEFAULT_LOCALE)
        .to_owned()
}

/// Built-in table for a code, English when the code has none;
/// renders while the real YAML loads and after a failed fetch.
fn builtin_locale(code: &str) -> crate::i18n::Locale {
    crate::i18n::Locale::builtin(code).unwrap_or_else(|| {
        crate::i18n::Locale::builtin(crate::i18n::DEFAULT_LOCALE).expect("en builtin")
    })
}

/// Fetches the real locale YAML in the background and swaps it in
/// with [`crate::i18n::set_locale`], recording the resolved code
/// in `requested` so a fetch that finishes after the user picked
/// another locale is dropped. A failed chosen-locale fetch still
/// applies the real English file; a failed English fetch applies
/// built-in `en-US`. Never blocks the first paint.
#[cfg(target_arch = "wasm32")]
fn load_locale_yaml(code: String, requested: RwSignal<Option<String>>) {
    use crate::i18n::locale_load::{locale_after_fetch, locale_fetch_is_current};
    let (resolved, mut urls) = locale_yaml_urls(&code);
    requested.set(Some(resolved.clone()));
    let english_url = urls.remove(0);
    // Promise callbacks run outside the reactive owner tree, so
    // capture it here for `set_locale`'s context lookup.
    let owner = Owner::current();
    fetch_text(
        english_url,
        Box::new(move |english| {
            let english = english.ok();
            let has_english = english.is_some();
            let apply = move |chosen: Option<String>| {
                if !locale_fetch_is_current(requested.get_untracked().as_deref(), &resolved) {
                    return;
                }
                let locale = locale_after_fetch(&resolved, english.as_deref(), chosen.as_deref());
                match &owner {
                    Some(owner) => owner.with(|| crate::i18n::set_locale(locale)),
                    None => crate::i18n::set_locale(locale),
                };
            };
            match (has_english, urls.into_iter().next()) {
                (true, Some(chosen_url)) => {
                    fetch_text(chosen_url, Box::new(move |chosen| apply(chosen.ok())));
                }
                _ => apply(None),
            }
        }),
    );
}

/// Channel tab body from the merged channel document and the
/// pagination state's merged rows: video rows for
/// home/videos/shorts/live, playlist rows for playlists, the
/// description for about. Empty tabs say so.
fn channel_tab_content(
    doc: &Value,
    items: &[Value],
    tab: Option<&str>,
    go: Callback<Route>,
) -> AnyView {
    let items = items.to_vec();
    match tab {
        Some("about") => {
            let description = doc
                .get("description")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned();
            if description.is_empty() {
                view! { <p class="empty">"No description"</p> }.into_any()
            } else {
                view! { <p class="channel-description">{description}</p> }.into_any()
            }
        }
        Some("playlists") => {
            if items.is_empty() {
                return view! { <p class="empty">"No playlists"</p> }.into_any();
            }
            view! {
                <ul class="channel-playlists">
                    {items
                        .into_iter()
                        .filter_map(|item| {
                            let id = item.get("playlistId")?.as_str()?.to_owned();
                            let title = item
                                .get("title")
                                .and_then(Value::as_str)
                                .unwrap_or_default()
                                .to_owned();
                            Some(view! {
                                <li>
                                    <button
                                        class="search-result"
                                        data-kind="playlist"
                                        on:click=move |_| {
                                            go.run(Route::Playlist { id: id.clone() });
                                        }
                                    >
                                        <span class="result-title">{title}</span>
                                    </button>
                                </li>
                            })
                        })
                        .collect_view()}
                </ul>
            }
            .into_any()
        }
        _ => {
            let rows: Vec<VideoRow> = items.iter().map(VideoRow::from_value).collect();
            if rows.is_empty() {
                view! { <p class="empty">"No videos"</p> }.into_any()
            } else {
                view! {
                    <PlaylistList
                        items=rows
                        on_open=Callback::new(move |item: VideoRow| {
                            go.run(Route::Watch { id: item.video_id });
                        })
                    />
                }
                .into_any()
            }
        }
    }
}

fn render_destination(
    destination: Destination,
    data: RwSignal<AppData>,
    navigate: Callback<Destination>,
    fetch_cache: RouteFetchCache,
) -> AnyView {
    let snapshot = data.get();
    let go = Callback::new(move |route: Route| navigate.run(Destination::Route(route)));
    match destination {
        Destination::About => view! {
            <About info=AboutInfo {
                version: env!("CARGO_PKG_VERSION").to_owned(),
                ..Default::default()
            }/>
        }
        .into_any(),
        Destination::Unknown(hash) => view! {
            <section class="unsupported">
                <h2>"Unsupported page"</h2>
                <p role="status">{format!("No screen matches {hash} yet.")}</p>
            </section>
        }
        .into_any(),
        Destination::Route(route) => match route {
            Route::Default | Route::Home => view! { <Home/> }.into_any(),
            // No feed documents in AppData yet; the screens show
            // their empty states until the shell fetches feeds.
            Route::Subscriptions => view! {
                <Subscriptions
                    now_ms=now_ms()
                    utc_offset_minutes=utc_offset_minutes() as i32
                />
            }
            .into_any(),
            Route::SubscribedChannels => {
                view! { <SubscribedChannels channels=snapshot.subscriptions()/> }.into_any()
            }
            Route::Trending => view! { <Trending/> }.into_any(),
            Route::Popular => view! { <Popular/> }.into_any(),
            Route::History => view! {
                <History
                    entries=snapshot.history.clone()
                    now_ms=now_ms()
                    utc_offset_minutes=utc_offset_minutes()
                    on_remove=Callback::new(move |video_id: String| {
                        data.update(|data| {
                            data.history.retain(|entry| entry.video_id != video_id);
                        });
                    })
                />
            }
            .into_any(),
            Route::UserPlaylists => {
                view! { <UserPlaylists playlists=snapshot.playlists.clone()/> }.into_any()
            }
            Route::Stats => view! {
                <Stats
                    days=stats_days(&snapshot)
                    today=date_key(now_ms().div_euclid(86_400_000))
                />
            }
            .into_any(),
            Route::Notes => {
                let notes = snapshot
                    .setting("timestampNotes")
                    .map(normalize_timestamp_notes)
                    .unwrap_or_default();
                view! {
                    <TimestampNotes
                        notes=notes
                        enabled=snapshot.setting_bool("enableTimestampNotes", true)
                        on_open=Callback::new(move |route: String| {
                            go.run(destination_from_hash(&route).into_route());
                        })
                        on_delete=Callback::new(move |ids: Vec<String>| {
                            data.update(|data| {
                                if let Some(Value::Array(notes)) =
                                    data.settings.get_mut("timestampNotes")
                                {
                                    notes.retain(|note| {
                                        note.get("id")
                                            .and_then(Value::as_str)
                                            .is_none_or(|id| !ids.iter().any(|gone| gone == id))
                                    });
                                }
                            });
                        })
                    />
                }
                .into_any()
            }
            Route::RedirectRoot => view! {
                <Settings
                    defs=settings_defs(&snapshot)
                    on_change=Callback::new(move |(key, value): (String, Value)| {
                        data.update(|data| {
                            data.settings.insert(key, value);
                        });
                    })
                />
            }
            .into_any(),
            Route::RemovedVideos => view! { <RemovedVideos/> }.into_any(),
            Route::Search { query } => {
                let route = Route::Search {
                    query: query.clone(),
                };
                match route_fetch(fetch_cache, &route, &snapshot) {
                    FetchState::Loading => loading_note("search results").into_any(),
                    FetchState::Error(message) => error_note(&message).into_any(),
                    FetchState::Ready(page) => view! {
                        <div>
                        <SearchResults
                            query=query
                            items=search_results_from_value(&Value::Array(page.items.clone()))
                            on_open=Callback::new(
                                move |item: crate::screens::misc::SearchResultItem| {
                                    go.run(match item.kind {
                                        SearchKind::Video => Route::Watch { id: item.id },
                                        SearchKind::Channel => Route::Channel {
                                            id: item.id,
                                            tab: None,
                                        },
                                        SearchKind::Playlist => {
                                            Route::Playlist { id: item.id }
                                        }
                                    });
                                },
                            )
                        />
                        {load_more_view(fetch_cache, route.clone(), &snapshot, &page)}
                        </div>
                    }
                    .into_any(),
                }
            }
            Route::Channel { id, tab } => {
                let route = Route::Channel {
                    id: id.clone(),
                    tab: tab.clone(),
                };
                let state = route_fetch(fetch_cache, &route, &snapshot);
                let subscribed = snapshot.is_subscribed(&id);
                let (info, tabs, content, load_more) = match &state {
                    FetchState::Ready(page) => {
                        let doc = &page.doc;
                        let mut info = ChannelInfo::from_value(doc);
                        if info.id.is_empty() {
                            info.id = id.clone();
                        }
                        info.is_subscribed = subscribed;
                        // Only tabs this shell fetches; community
                        // and channel search have no fetch yet.
                        let supported = ["home", "videos", "shorts", "live", "playlists", "about"];
                        let mut tabs: Vec<String> = doc
                            .get("tabs")
                            .and_then(Value::as_array)
                            .map(|tabs| {
                                tabs.iter()
                                    .filter_map(Value::as_str)
                                    .filter(|tab| supported.contains(tab))
                                    .map(str::to_owned)
                                    .collect()
                            })
                            .unwrap_or_default();
                        if !tabs.iter().any(|tab| tab == "home") {
                            tabs.insert(0, "home".to_owned());
                        }
                        if !tabs.iter().any(|tab| tab == "about") {
                            tabs.push("about".to_owned());
                        }
                        (
                            info,
                            tabs,
                            channel_tab_content(doc, &page.items, tab.as_deref(), go),
                            load_more_view(fetch_cache, route.clone(), &snapshot, page),
                        )
                    }
                    FetchState::Loading => (
                        ChannelInfo {
                            id: id.clone(),
                            is_subscribed: subscribed,
                            ..Default::default()
                        },
                        vec!["home".to_owned()],
                        loading_note("channel").into_any(),
                        view! { <span></span> }.into_any(),
                    ),
                    FetchState::Error(message) => (
                        ChannelInfo {
                            id: id.clone(),
                            is_subscribed: subscribed,
                            ..Default::default()
                        },
                        vec!["home".to_owned()],
                        error_note(message).into_any(),
                        view! { <span></span> }.into_any(),
                    ),
                };
                let channel_id = id.clone();
                view! {
                    <div>
                        <ChannelHeader
                            info=info
                            tabs=tabs
                            current_tab=tab.unwrap_or_else(|| "home".to_owned())
                            on_tab=Callback::new(move |tab: String| {
                                go.run(Route::Channel {
                                    id: channel_id.clone(),
                                    tab: Some(tab),
                                });
                            })
                            on_subscribe=Callback::new(move |channel_id: String| {
                                data.update(|data| {
                                    if !data.remove_subscription(&channel_id) {
                                        data.add_subscription(json!({ "id": channel_id }));
                                    }
                                });
                            })
                        />
                        {content}
                        {load_more}
                    </div>
                }
                .into_any()
            }
            Route::Playlist { id } => {
                let route = Route::Playlist { id: id.clone() };
                match route_fetch(fetch_cache, &route, &snapshot) {
                    FetchState::Loading => loading_note("playlist videos").into_any(),
                    FetchState::Error(message) => error_note(&message).into_any(),
                    FetchState::Ready(page) => {
                        let (mut info, _) = playlist_from_value(&page.doc);
                        let items: Vec<VideoRow> =
                            page.items.iter().map(VideoRow::from_value).collect();
                        if info.id.is_empty() {
                            info.id = id.clone();
                        }
                        if info.title.is_empty() {
                            if let Some(known) = snapshot.playlist(&id) {
                                info.title = known.name.clone();
                            }
                        }
                        let empty = items.is_empty();
                        view! {
                            <div>
                                <PlaylistHeader
                                    info=info
                                    items=items.clone()
                                    on_play=Callback::new(move |video_id: String| {
                                        go.run(Route::Watch { id: video_id });
                                    })
                                />
                                {if empty {
                                    view! { <p class="empty">"No videos in this playlist"</p> }
                                        .into_any()
                                } else {
                                    view! {
                                        <PlaylistList
                                            items=items
                                            on_open=Callback::new(move |item: VideoRow| {
                                                go.run(Route::Watch { id: item.video_id });
                                            })
                                        />
                                    }
                                    .into_any()
                                }}
                                {load_more_view(fetch_cache, route.clone(), &snapshot, &page)}
                            </div>
                        }
                        .into_any()
                    }
                }
            }
            Route::Watch { id } => {
                let route = Route::Watch { id: id.clone() };
                match route_fetch(fetch_cache, &route, &snapshot) {
                    FetchState::Loading => view! {
                        <div>
                            {loading_note("video")}
                            <WatchShell
                                info=WatchInfo { video_id: id, ..Default::default() }
                                queue=Vec::new()
                            />
                        </div>
                    }
                    .into_any(),
                    FetchState::Error(message) => view! {
                        <div>
                            {error_note(&message)}
                            <WatchShell
                                info=WatchInfo { video_id: id, ..Default::default() }
                                queue=Vec::new()
                            />
                        </div>
                    }
                    .into_any(),
                    FetchState::Ready(page) => {
                        let mut info = WatchInfo::from_value(&page.doc);
                        if info.video_id.is_empty() {
                            info.video_id = id;
                        }
                        let queue: Vec<VideoRow> = page
                            .doc
                            .get("recommendedVideos")
                            .and_then(Value::as_array)
                            .map(|videos| videos.iter().map(VideoRow::from_value).collect())
                            .unwrap_or_default();
                        view! {
                            <WatchShell
                                info=info
                                queue=queue
                                on_queue_open=Callback::new(move |item: VideoRow| {
                                    go.run(Route::Watch { id: item.video_id });
                                })
                            />
                        }
                        .into_any()
                    }
                }
            }
            Route::Hashtag { tag } => view! {
                <Hashtag
                    info=HashtagInfo { tag, ..Default::default() }
                    status=FeedStatus::Loading
                />
            }
            .into_any(),
            Route::Post { .. } => view! { <Post status=PostStatus::Loading/> }.into_any(),
            Route::ExternalMedia
            | Route::ExternalChannel
            | Route::ExternalPlaylist
            | Route::ExternalCategory
            | Route::Twitch => view! {
                <section class="unsupported">
                    <h2>"Unsupported page"</h2>
                    <p role="status">"This page is not available in this shell yet."</p>
                </section>
            }
            .into_any(),
        },
    }
}

impl Destination {
    /// The route behind a destination, for callbacks that hand
    /// back a path (timestamp notes open `/watch/…` routes).
    fn into_route(self) -> Route {
        match self {
            Destination::Route(route) => route,
            Destination::About => Route::RedirectRoot,
            Destination::Unknown(_) => Route::Default,
        }
    }
}

/// Mount entry point with default state, for `mount_to_body(App)`
/// in `main.rs`; a shell holding state mounts [`AppShell`] instead.
#[allow(non_snake_case)]
pub fn App() -> impl IntoView {
    view! { <AppShell/> }
}

/// The application: side navigation plus the routed screen.
/// `data` is the shell-supplied state; without it the default
/// (main profile only) state renders.
#[component]
pub fn AppShell(#[prop(optional)] data: Option<AppData>) -> impl IntoView {
    let data = RwSignal::new(data.unwrap_or_default());
    // Screen labels read through i18n. The built-in en/id tables
    // render first; the effect below loads the real locale YAML
    // in the background at startup and reloads it whenever
    // `currentLocale` changes in Settings, swapping the built-in
    // table in at once and the YAML in when it arrives. Deduping
    // on the resolved code keeps unrelated data updates and
    // same-locale edits (`id` to `id-ID`) from refetching.
    crate::i18n::provide_locale(builtin_locale(&current_locale_code(&data.get_untracked())));
    let requested_locale = RwSignal::new(None::<String>);
    // The effect runs under its own owner; capture this one so
    // `set_locale` finds the locale context provided above.
    let owner = Owner::current();
    Effect::new(move |previous: Option<String>| {
        let code = data.with(current_locale_code);
        let resolved = locale_yaml_urls(&code).0;
        if crate::i18n::locale_load::locale_reload_needed(previous.as_deref(), &resolved) {
            let locale = builtin_locale(&resolved);
            match &owner {
                Some(owner) => owner.with(|| crate::i18n::set_locale(locale)),
                None => crate::i18n::set_locale(locale),
            };
            #[cfg(target_arch = "wasm32")]
            load_locale_yaml(code, requested_locale);
            #[cfg(not(target_arch = "wasm32"))]
            let _ = (code, requested_locale);
        }
        resolved
    });
    #[cfg(target_arch = "wasm32")]
    let initial = destination_from_hash(&current_hash());
    #[cfg(not(target_arch = "wasm32"))]
    let initial = Destination::Route(Route::Home);
    let destination = RwSignal::new(initial);
    let fetch_cache: RouteFetchCache = RwSignal::new(None);

    // Clicking updates the hash in the browser (the hashchange
    // listener then sets the signal) and the signal directly on
    // the host, where there is no hash.
    let navigate = Callback::new(move |target: Destination| {
        #[cfg(target_arch = "wasm32")]
        set_hash(&hash_for_destination(&target));
        destination.set(target);
    });

    #[cfg(target_arch = "wasm32")]
    {
        use wasm_bindgen::JsCast;
        let on_hash_change = wasm_bindgen::closure::Closure::<dyn FnMut()>::new(move || {
            destination.set(destination_from_hash(&current_hash()));
        });
        if let Some(window) = leptos::web_sys::window() {
            let _ = window.add_event_listener_with_callback(
                "hashchange",
                on_hash_change.as_ref().unchecked_ref(),
            );
        }
        // The listener lives as long as the app.
        on_hash_change.forget();
    }

    view! {
        <div class="app">
            <nav class="side-nav" aria-label="Main">
                {NAV_ITEMS
                    .iter()
                    .map(|(label, target)| {
                        let target = target.clone();
                        let screen = screen_for_destination(&target);
                        view! {
                            <button
                                type="button"
                                class:active=move || {
                                    screen_for_destination(&destination.get()) == screen
                                }
                                aria-current=move || {
                                    (screen_for_destination(&destination.get()) == screen)
                                        .then_some("page")
                                }
                                on:click=move |_| navigate.run(target.clone())
                            >
                                {*label}
                            </button>
                        }
                    })
                    .collect_view()}
            </nav>
            <main>
                {move || render_destination(destination.get(), data, navigate, fetch_cache)}
            </main>
        </div>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nav_covers_the_main_screens_in_order() {
        let labels: Vec<&str> = NAV_ITEMS.iter().map(|(label, _)| *label).collect();
        assert_eq!(
            labels,
            [
                "Home",
                "Subscriptions",
                "Channels",
                "Trending",
                "Popular",
                "History",
                "Playlists",
                "Stats",
                "Notes",
                "Settings",
                "About",
            ]
        );
        // Settings reaches its screen through RedirectRoot.
        assert_eq!(NAV_ITEMS[9].1, Destination::Route(Route::RedirectRoot));
        assert_eq!(screen_for_destination(&NAV_ITEMS[9].1), Screen::Settings);
        assert_eq!(screen_for_destination(&NAV_ITEMS[10].1), Screen::About);
    }

    #[test]
    fn routes_map_to_screens() {
        assert_eq!(screen_for_route(&Route::Default), Screen::Home);
        assert_eq!(screen_for_route(&Route::RedirectRoot), Screen::Settings);
        assert_eq!(
            screen_for_route(&Route::Watch { id: "x".into() }),
            Screen::Watch
        );
        assert_eq!(
            screen_for_route(&Route::Search { query: "q".into() }),
            Screen::Search
        );
        assert_eq!(
            screen_for_route(&Route::Channel {
                id: "c".into(),
                tab: Some("videos".into())
            }),
            Screen::Channel
        );
        assert_eq!(screen_for_route(&Route::Twitch), Screen::Unsupported);
        assert_eq!(
            screen_for_route(&Route::RemovedVideos),
            Screen::RemovedVideos
        );
    }

    #[test]
    fn hash_destinations_round_trip() {
        for (_, target) in NAV_ITEMS {
            assert_eq!(
                &destination_from_hash(&hash_for_destination(target)),
                target
            );
        }
        assert_eq!(
            destination_from_hash("#/watch/abc?t=1"),
            Destination::Route(Route::Watch { id: "abc".into() })
        );
        assert_eq!(
            destination_from_hash(""),
            Destination::Route(Route::Default)
        );
        assert_eq!(
            destination_from_hash("#/settings/profile"),
            Destination::Route(Route::RedirectRoot)
        );
        assert_eq!(destination_from_hash("#/about"), Destination::About);
        assert_eq!(
            destination_from_hash("#/nope"),
            Destination::Unknown("#/nope".into())
        );
        assert_eq!(
            hash_for_destination(&Destination::Route(Route::Search {
                query: "a b".into()
            })),
            "#/search/a%20b"
        );
    }

    #[test]
    fn shell_paths_cover_the_parameterized_routes() {
        // Search text rides in the query argument, not the path.
        assert_eq!(
            invidious_shell_paths(&Route::Search {
                query: "a b&c".into()
            }),
            [("search".to_owned(), Some("a b&c".to_owned()))]
        );
        assert_eq!(
            invidious_shell_paths(&Route::Watch { id: "v1".into() }),
            [("videos/v1".to_owned(), None)]
        );
        assert_eq!(
            invidious_shell_paths(&Route::Playlist { id: "p1".into() }),
            [("playlists/p1".to_owned(), None)]
        );
        // Channel header first, tab document second; live is the
        // allowlist's `streams`, home/about need no tab document.
        assert_eq!(
            invidious_shell_paths(&Route::Channel {
                id: "c1".into(),
                tab: Some("live".into())
            }),
            [
                ("channels/c1".to_owned(), None),
                ("channels/c1/streams".to_owned(), None)
            ]
        );
        assert_eq!(
            invidious_shell_paths(&Route::Channel {
                id: "c1".into(),
                tab: Some("about".into())
            }),
            [("channels/c1".to_owned(), None)]
        );
        assert!(invidious_shell_paths(&Route::Home).is_empty());
    }

    #[test]
    fn locale_yaml_urls_resolve_against_active_locales() {
        assert_eq!(
            locale_yaml_urls("id-ID"),
            (
                "id".to_owned(),
                vec![
                    "static/locales/en-US.yaml".to_owned(),
                    "static/locales/id.yaml".to_owned()
                ]
            )
        );
        assert_eq!(
            locale_yaml_urls("es-AR").1,
            [
                "static/locales/en-US.yaml".to_owned(),
                "static/locales/es-AR.yaml".to_owned()
            ]
        );
        // system/unknown/English load the English file only.
        for code in ["system", "xx-YY", "en", "en-US", ""] {
            assert_eq!(
                locale_yaml_urls(code),
                (
                    "en-US".to_owned(),
                    vec!["static/locales/en-US.yaml".to_owned()]
                ),
                "{code:?}"
            );
        }
    }

    #[test]
    fn current_locale_code_reads_the_setting() {
        let mut data = AppData::default();
        assert_eq!(current_locale_code(&data), "en-US");
        data.settings.insert("currentLocale".into(), json!("id-ID"));
        assert_eq!(current_locale_code(&data), "id-ID");
        // A non-string edit falls back to English, not a fetch.
        data.settings.insert("currentLocale".into(), json!(80));
        assert_eq!(current_locale_code(&data), "en-US");
        assert_eq!(builtin_locale("id").code, "id");
        assert_eq!(builtin_locale("es-AR").code, "en-US");
    }

    #[test]
    fn settings_defs_infer_kinds_from_stored_values() {
        let mut data = AppData::default();
        data.settings.insert("autoplay".into(), json!(true));
        data.settings.insert("theme".into(), json!("dark"));
        data.settings.insert("volume".into(), json!(80));
        let defs = settings_defs(&data);
        assert_eq!(defs.len(), 3);
        assert_eq!(defs[0].key, "autoplay");
        assert_eq!(defs[0].value, json!(true));
        assert_eq!(defs[1].value, json!("dark"));
        // Numbers edit as their JSON spelling.
        assert_eq!(defs[2].value, json!("80"));
        assert!(defs.iter().all(|def| def.panel == "general"));
    }

    #[test]
    fn initial_page_marks_continuation_and_page_routes() {
        let channel = Route::Channel {
            id: "c1".into(),
            tab: Some("videos".into()),
        };
        let page = initial_page(
            &channel,
            json!({"tabItems": [{"videoId": "v1"}], "continuation": "tok1"}),
        );
        assert_eq!(page.items.len(), 1);
        assert_eq!(page.next, Some(NextPage::Continuation("tok1".into())));
        // Home and about carry no continuation, token or not.
        for tab in [None, Some("home".into()), Some("about".into())] {
            let route = Route::Channel {
                id: "c1".into(),
                tab,
            };
            let page = initial_page(
                &route,
                json!({"tabItems": [{"videoId": "v1"}], "continuation": "tok1"}),
            );
            assert_eq!(page.next, None);
        }
        // Search pages by number; an empty first page is the end.
        let search = Route::Search { query: "q".into() };
        assert_eq!(
            initial_page(&search, json!([{"videoId": "v1"}])).next,
            Some(NextPage::Page(2))
        );
        assert_eq!(initial_page(&search, json!([])).next, None);
        // Playlist stops when videoCount says page one is all.
        let playlist = Route::Playlist { id: "p1".into() };
        assert_eq!(
            initial_page(
                &playlist,
                json!({"videoCount": 3, "videos": [{"videoId": "v1"}]})
            )
            .next,
            Some(NextPage::Page(2))
        );
        assert_eq!(
            initial_page(
                &playlist,
                json!({"videoCount": 1, "videos": [{"videoId": "v1"}]})
            )
            .next,
            None
        );
        // Watch has no next page until comments are fetched.
        let watch = Route::Watch { id: "v1".into() };
        assert_eq!(
            initial_page(&watch, json!({"continuation": "tok"})).next,
            None
        );
    }

    #[test]
    fn apply_next_page_merges_without_duplicates_and_advances() {
        let channel = Route::Channel {
            id: "c1".into(),
            tab: Some("videos".into()),
        };
        let mut page = initial_page(
            &channel,
            json!({"tabItems": [{"videoId": "v1"}, {"videoId": "v2"}], "continuation": "tok1"}),
        );
        assert_eq!(
            begin_load_more(&mut page),
            Some(NextPage::Continuation("tok1".into()))
        );
        // A second click while loading starts nothing.
        assert_eq!(begin_load_more(&mut page), None);
        apply_next_page(
            &mut page,
            &channel,
            Ok(json!({"videos": [{"videoId": "v2"}, {"videoId": "v3"}], "continuation": "tok2"})),
        );
        let ids: Vec<&str> = page
            .items
            .iter()
            .filter_map(|item| item.get("videoId")?.as_str())
            .collect();
        assert_eq!(ids, ["v1", "v2", "v3"]);
        assert_eq!(page.next, Some(NextPage::Continuation("tok2".into())));
        assert!(!page.loading_more);
        assert_eq!(page.load_error, None);
        // A page with nothing new ends the list, token or not.
        begin_load_more(&mut page);
        apply_next_page(
            &mut page,
            &channel,
            Ok(json!({"videos": [{"videoId": "v3"}], "continuation": "tok3"})),
        );
        assert_eq!(page.next, None);
        assert_eq!(page.items.len(), 3);
    }

    #[test]
    fn apply_next_page_failure_keeps_items_and_marker() {
        let search = Route::Search { query: "q".into() };
        let mut page = initial_page(&search, json!([{"videoId": "v1"}]));
        begin_load_more(&mut page);
        apply_next_page(&mut page, &search, Err("HTTP 500".into()));
        assert_eq!(page.items.len(), 1);
        assert_eq!(page.next, Some(NextPage::Page(2)));
        assert_eq!(page.load_error.as_deref(), Some("HTTP 500"));
        assert!(!page.loading_more);
        // An error document is a failure too, and the retry works.
        begin_load_more(&mut page);
        assert_eq!(page.load_error, None);
        apply_next_page(&mut page, &search, Ok(json!({"error": "quota"})));
        assert_eq!(page.load_error.as_deref(), Some("quota"));
        assert_eq!(page.next, Some(NextPage::Page(2)));
        begin_load_more(&mut page);
        apply_next_page(&mut page, &search, Ok(json!([{"videoId": "v2"}])));
        assert_eq!(page.items.len(), 2);
        assert_eq!(page.next, Some(NextPage::Page(3)));
        // An empty page ends page-numbered routes.
        begin_load_more(&mut page);
        apply_next_page(&mut page, &search, Ok(json!([])));
        assert_eq!(page.next, None);
        assert_eq!(page.items.len(), 2);
    }

    #[test]
    fn playlist_next_page_stops_at_video_count() {
        let playlist = Route::Playlist { id: "p1".into() };
        let mut page = initial_page(
            &playlist,
            json!({"videoCount": 2, "videos": [{"videoId": "v1"}]}),
        );
        begin_load_more(&mut page);
        apply_next_page(
            &mut page,
            &playlist,
            Ok(json!({"videoCount": 2, "videos": [{"videoId": "v2"}]})),
        );
        assert_eq!(page.items.len(), 2);
        assert_eq!(page.next, None);
    }

    #[test]
    fn next_page_urls_and_shell_paths_agree() {
        let instance = "https://inv.example";
        let channel = Route::Channel {
            id: "c1".into(),
            tab: Some("live".into()),
        };
        let url = next_page_api_url(instance, &channel, &NextPage::Continuation("tok/1".into()))
            .expect("channel continuation url");
        assert_eq!(
            url,
            "https://inv.example/api/v1/channels/c1/streams?continuation=tok%2F1"
        );
        assert_eq!(
            shell_path_for_api_url(instance, &url).as_deref(),
            Some("channels/c1/streams?continuation=tok%2F1")
        );
        let search = Route::Search {
            query: "a b".into(),
        };
        let url = next_page_api_url(instance, &search, &NextPage::Page(2)).expect("search url");
        assert_eq!(
            shell_path_for_api_url(instance, &url).as_deref(),
            Some("search/?q=a%20b&page=2")
        );
        let playlist = Route::Playlist { id: "p1".into() };
        let url = next_page_api_url(instance, &playlist, &NextPage::Page(3)).expect("playlist url");
        assert_eq!(
            shell_path_for_api_url(instance, &url).as_deref(),
            Some("playlists/p1?page=3")
        );
        assert_eq!(
            shell_path_for_api_url(instance, "https://other.example/api/v1/search"),
            None
        );
    }
}

//! Application shell: hash routing and the side navigation frame.
//!
//! Routes come from [`crate::data::parse_route`]; screens render
//! from the [`AppData`] the shell hands in (default state until the
//! shell supplies storage). Parameterized routes (search, channel,
//! playlist, watch) fetch their document from the configured
//! Invidious instance (`defaultInvidiousInstance` setting): through
//! the Tauri shell's allowlisted `invidious_get` command for watch
//! when running in Tauri, otherwise with web `fetch` against
//! [`crate::data::route_api_urls`]. Each shows loading, error, and
//! empty states instead of invented content; the last fetched
//! route is cached so re-renders and subscribe toggles do not
//! refetch.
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

use crate::data::{invidious_instance, parse_route, AppData, Route};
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
    Ready(Value),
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
    let done: Box<dyn FnOnce(Result<Value, String>)> = Box::new(move |result| {
        if cache
            .get_untracked()
            .is_some_and(|(cached_key, _)| cached_key == key)
        {
            cache.set(Some((
                key,
                match result {
                    Ok(doc) => FetchState::Ready(doc),
                    Err(message) => FetchState::Error(message),
                },
            )));
        }
    });
    // Watch goes through the Tauri shell command when present: it
    // is the one parameterized path its allowlist already covers
    // (`videos/<id>`). Search/channel/playlist fetch the instance
    // directly until the shell allowlist grows those paths.
    let done = if let Route::Watch { id } = &route {
        match tauri_invidious_video(&instance, id, done) {
            // Taken by the shell command.
            None => return,
            Some(done) => done,
        }
    } else {
        done
    };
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

// Promise plumbing through `Reflect` + `js_sys::Function`, like the
// hash access above: no `web-sys` fetch feature and no
// `wasm-bindgen-futures` dependency in this crate.
#[cfg(target_arch = "wasm32")]
mod promise {
    use leptos::web_sys::js_sys::{Function, Reflect, JSON};
    use wasm_bindgen::{JsCast, JsValue};

    pub type Done = Box<dyn FnOnce(Result<serde_json::Value, String>)>;

    /// A `Done` both promise branches can hold; whichever fires
    /// first takes it, the other finds nothing.
    pub type SharedDone = std::rc::Rc<std::cell::RefCell<Option<Done>>>;

    pub fn share(done: Done) -> SharedDone {
        std::rc::Rc::new(std::cell::RefCell::new(Some(done)))
    }

    pub fn finish(done: &SharedDone, result: Result<serde_json::Value, String>) {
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

/// GETs one API URL as JSON. A non-OK status still parses the body
/// (Invidious reports errors there); only a body without an `error`
/// field turns the status itself into the error.
#[cfg(target_arch = "wasm32")]
fn fetch_json(url: String, done: promise::Done) {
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
            match promise::call(&response, "json", &[]) {
                Ok(json_promise) => {
                    let done_json = done_ok.clone();
                    promise::then(
                        &json_promise,
                        Box::new(move |json| {
                            let result = promise::to_json(&json).and_then(|doc| {
                                if (200..300).contains(&status) || doc.get("error").is_some() {
                                    Ok(doc)
                                } else {
                                    Err(format!("Invidious instance answered HTTP {status}"))
                                }
                            });
                            promise::finish(&done_json, result);
                            JsValue::UNDEFINED
                        }),
                        Box::new(move |error| {
                            promise::finish(
                                &done_ok,
                                Err(format!(
                                    "Invidious instance answered HTTP {status} without JSON: {}",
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
                    "Could not reach the Invidious instance: {}",
                    promise::error_text(&error)
                )),
            );
        }),
    );
}

#[cfg(target_arch = "wasm32")]
fn fetch_urls(mut urls: Vec<String>, done: Box<dyn FnOnce(Result<Vec<Value>, String>)>) {
    if urls.is_empty() {
        done(Ok(Vec::new()));
        return;
    }
    let url = urls.remove(0);
    fetch_json(
        url,
        Box::new(move |result| match result {
            Ok(doc) => fetch_urls(
                urls,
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

/// `window.__TAURI__.core.invoke('invidious_get', {instance, path})`
/// when running in the Tauri shell. Returns `done` back untouched
/// on the plain web, where the caller falls back to `fetch`.
#[cfg(target_arch = "wasm32")]
fn tauri_invidious_video(
    instance: &str,
    video_id: &str,
    done: promise::Done,
) -> Option<promise::Done> {
    use wasm_bindgen::JsValue;
    let core = leptos::web_sys::window()
        .map(JsValue::from)
        .and_then(|window| promise::get(&window, "__TAURI__"))
        .and_then(|tauri| promise::get(&tauri, "core"))
        .filter(|core| promise::get(core, "invoke").is_some());
    let Some(core) = core else {
        return Some(done);
    };
    let args = serde_json::json!({
        "instance": instance,
        "path": format!("videos/{video_id}"),
    });
    let Ok(args) = leptos::web_sys::js_sys::JSON::parse(&args.to_string()) else {
        return Some(done);
    };
    match promise::call(&core, "invoke", &[JsValue::from_str("invidious_get"), args]) {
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
            None
        }
        Err(message) => {
            done(Err(message));
            None
        }
    }
}

/// Channel tab body from the merged channel document: video rows
/// for home/videos/shorts/live, playlist rows for playlists, the
/// description for about. Empty tabs say so.
fn channel_tab_content(doc: &Value, tab: Option<&str>, go: Callback<Route>) -> AnyView {
    let items = doc
        .get("tabItems")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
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
                    FetchState::Ready(doc) => view! {
                        <SearchResults
                            query=query
                            items=search_results_from_value(&doc)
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
                let (info, tabs, content) = match &state {
                    FetchState::Ready(doc) => {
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
                        (info, tabs, channel_tab_content(doc, tab.as_deref(), go))
                    }
                    FetchState::Loading => (
                        ChannelInfo {
                            id: id.clone(),
                            is_subscribed: subscribed,
                            ..Default::default()
                        },
                        vec!["home".to_owned()],
                        loading_note("channel").into_any(),
                    ),
                    FetchState::Error(message) => (
                        ChannelInfo {
                            id: id.clone(),
                            is_subscribed: subscribed,
                            ..Default::default()
                        },
                        vec!["home".to_owned()],
                        error_note(message).into_any(),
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
                    </div>
                }
                .into_any()
            }
            Route::Playlist { id } => {
                let route = Route::Playlist { id: id.clone() };
                match route_fetch(fetch_cache, &route, &snapshot) {
                    FetchState::Loading => loading_note("playlist videos").into_any(),
                    FetchState::Error(message) => error_note(&message).into_any(),
                    FetchState::Ready(doc) => {
                        let (mut info, items) = playlist_from_value(&doc);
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
                    FetchState::Ready(doc) => {
                        let mut info = WatchInfo::from_value(&doc);
                        if info.video_id.is_empty() {
                            info.video_id = id;
                        }
                        let queue: Vec<VideoRow> = doc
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
    // Screen labels read through i18n; until locale YAML files are
    // loaded by the shell, the built-in en/id tables apply and every
    // other code falls back to the English labels.
    let locale_code = data
        .get_untracked()
        .settings
        .get("currentLocale")
        .and_then(|value| value.as_str())
        .unwrap_or("en-US")
        .to_owned();
    crate::i18n::provide_locale(
        crate::i18n::Locale::builtin(&locale_code)
            .unwrap_or_else(|| crate::i18n::Locale::builtin("en-US").expect("en builtin")),
    );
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
}

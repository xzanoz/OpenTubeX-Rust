//! Application shell: hash routing and the side navigation frame.
//!
//! Routes come from [`crate::data::parse_route`]; screens render
//! from the [`AppData`] the shell hands in (default state until the
//! shell supplies storage). Parameterized routes whose document the
//! shell has not fetched yet render their screen shell with a
//! loading note instead of invented content.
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

use crate::data::{parse_route, AppData, Route};
use crate::screens::extra::{
    date_key, normalize_timestamp_notes, stats_from_value, About, AboutInfo, Hashtag, HashtagInfo,
    Popular, Post, PostStatus, RemovedVideos, Stats, TimestampNotes, Trending,
};
use crate::screens::home::{FeedStatus, Home, Subscriptions};
use crate::screens::library::{History, SubscribedChannels, UserPlaylists};
use crate::screens::misc::{
    ChannelHeader, ChannelInfo, PlaylistHeader, PlaylistInfo, SearchKind, SearchResults,
    SettingDef, Settings, VideoRow, WatchInfo, WatchShell, CHANNEL_TABS,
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

fn render_destination(
    destination: Destination,
    data: RwSignal<AppData>,
    navigate: Callback<Destination>,
) -> AnyView {
    let snapshot = data.get();
    let go = move |route: Route| navigate.run(Destination::Route(route));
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
                            go(destination_from_hash(&route).into_route());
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
            Route::Search { query } => view! {
                <div>
                    {loading_note("search results")}
                    <SearchResults
                        query=query
                        items=Vec::new()
                        on_open=Callback::new(move |item: crate::screens::misc::SearchResultItem| {
                            go(match item.kind {
                                SearchKind::Video => Route::Watch { id: item.id },
                                SearchKind::Channel => Route::Channel { id: item.id, tab: None },
                                SearchKind::Playlist => Route::Playlist { id: item.id },
                            });
                        })
                    />
                </div>
            }
            .into_any(),
            Route::Channel { id, tab } => {
                let subscribed = snapshot.is_subscribed(&id);
                let channel_id = id.clone();
                view! {
                    <div>
                        <ChannelHeader
                            info=ChannelInfo {
                                id: id.clone(),
                                is_subscribed: subscribed,
                                ..Default::default()
                            }
                            tabs=CHANNEL_TABS.iter().map(|(id, _)| (*id).to_owned()).collect()
                            current_tab=tab.unwrap_or_else(|| "home".to_owned())
                            on_tab=Callback::new(move |tab: String| {
                                go(Route::Channel {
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
                        {loading_note("channel")}
                    </div>
                }
                .into_any()
            }
            Route::Playlist { id } => {
                let known = snapshot.playlist(&id).cloned();
                let info = match &known {
                    Some(playlist) => PlaylistInfo {
                        id: playlist.id.clone(),
                        title: playlist.name.clone(),
                        video_count: Some(playlist.video_count as i64),
                        ..Default::default()
                    },
                    None => PlaylistInfo {
                        id: id.clone(),
                        ..Default::default()
                    },
                };
                view! {
                    <div>
                        <PlaylistHeader info=info items=Vec::new()/>
                        {loading_note("playlist videos")}
                    </div>
                }
                .into_any()
            }
            Route::Watch { id } => view! {
                <div>
                    {loading_note("video")}
                    <WatchShell
                        info=WatchInfo { video_id: id, ..Default::default() }
                        queue=Vec::new()
                        on_queue_open=Callback::new(move |item: VideoRow| {
                            go(Route::Watch { id: item.video_id });
                        })
                    />
                </div>
            }
            .into_any(),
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
    #[cfg(target_arch = "wasm32")]
    let initial = destination_from_hash(&current_hash());
    #[cfg(not(target_arch = "wasm32"))]
    let initial = Destination::Route(Route::Home);
    let destination = RwSignal::new(initial);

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
                {move || render_destination(destination.get(), data, navigate)}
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

//! Application shell: hash routing and the side navigation frame.
//!
//! Routes come from [`crate::data::parse_route`]; screens render
//! from the [`AppData`] the shell hands in; without a shell, the
//! web build persists settings, subscriptions, history, and
//! playlists in `localStorage` (see [`crate::persist`]).
//! Parameterized routes
//! (search, channel, playlist, watch) fetch their document from
//! the backend [`crate::data::route_backend_plan`] picks: the
//! local Innertube API for watch/search when the shell injected
//! a session into the settings carrier, otherwise the configured
//! Invidious instance (`defaultInvidiousInstance` setting),
//! retrying once on the other backend only when
//! `backendFallback` allows it (`requestWithFallback` in the
//! JavaScript). Innertube for watch/search goes through the
//! Tauri shell's `innertube_fetch` command when the shell is
//! present (endpoint, body, and session API key from
//! [`crate::data::innertube_request_for_route`]); without a
//! shell it goes out as a web `fetch` POST with credentials
//! omitted, like `localApiFetch`'s web branch: a plain browser
//! origin cannot read youtube.com answers without the browser
//! extension (CORS), so that failure is named in the error
//! instead of hidden, and either failure falls back to the
//! next backend in the plan when the plan allows it.
//! Invidious goes through
//! the Tauri shell's allowlisted `invidious_get` command when
//! running in Tauri (its allowlist covers search, channels,
//! playlists, and videos), otherwise with web `fetch` against
//! [`crate::data::route_api_urls`]. Each shows loading, error, and
//! empty states instead of invented content; the last fetched
//! route is cached so re-renders and subscribe toggles do not
//! refetch. Paginated routes (channel tabs and watch comments by
//! continuation, search, playlist, and hashtag by page number)
//! keep their merged items and next-page marker in that cache and
//! offer Load more; a failed next page keeps the items already
//! shown. Watch comments fetch in their own cache under the video,
//! so a comments failure never takes the video down with it. The
//! shell allowlist also covers hashtag, community, channel search,
//! and comments. Settings
//! loads the public instance list through the same web fetch when
//! its Advanced panel first shows. The chosen
//! locale's real YAML (plus its `static/locales/ai/` completion
//! catalog while `useAITranslationCompletions` is on) is fetched
//! from `static/locales/` in the background at startup and again
//! whenever `currentLocale` changes in Settings or the browser
//! fires `languagechange` under the `system` setting, and swapped in
//! when it arrives; until then the built-in tables render and a
//! failed fetch falls back to `en-US`, so locale loading never
//! blocks the first paint.
//!
//! Two Vue routes collapse in `parse_route`: `/settings`, `/about`,
//! and `/downloads` all parse as [`Route::RedirectRoot`] because the
//! Vue main window redirects them to `/`. This shell renders the
//! settings, about, and downloads screens itself, so `RedirectRoot`
//! shows Settings and `#/about` / `#/downloads` are kept as their
//! own destinations before parsing. Downloads reads the shell's
//! `ytDlpDownloads` map from the settings carrier; cancel/stop,
//! pause, and resume go to the shell's `ytdlp_download_cancel`/
//! `ytdlp_download_pause`/`ytdlp_download_resume` commands when
//! running in Tauri (the rows are yt-dlp records, so the native
//! `download_*` registry is never touched with their ids), retry
//! and retry-all restart a row through `ytdlp_download_start`
//! from its `retryPayload` like Downloads.vue, pause-all and
//! resume-all fan out to the per-row commands, and clearing or
//! reordering a queued row edits the carrier list while
//! `ytdlp_download_move` swaps the shell queue the same way.
//! Live progress merges in from the shell's `yt-dlp-download`
//! events and an initial `ytdlp_download_list`, so a restored
//! queue shows with current status instead of stale carrier
//! rows, and a finished row's Add to queue writes its playable
//! files into the `watchQueue` carrier, which Home lists
//! and the watch page plays through as its Up Next queue
//! (a queued row leaves the carrier as it opens, by click
//! or by autoplay after `ended`). Watch
//! fetches DeArrow branding and SponsorBlock segments from the
//! app (see `sponsor_fetch`) and merges them into the watch info
//! the player starts with; SponsorBlock community chapters fetch
//! after the document is Ready, when its own chapters are known
//! absent (see `sponsor_chapters_fetch`), and a live, upcoming,
//! or ended stream's YouTube live chat polls its Innertube
//! continuation into the panel under the player, a replay
//! releasing its messages at the player's position (see
//! `live_chat_fetch`, through the shell's `innertube_fetch` in
//! Tauri and a direct POST on the plain web). The watch screen shows the cast menu
//! when the `castProtocols` setting enables a protocol; DLNA
//! discovery and sessions use the shell's `cast_discover`,
//! `cast_start`, and `cast_stop` commands, and Google Cast/FCast
//! discovery runs in the picker through `remote_cast_discover`
//! with sessions through `remote_cast_start`/`remote_cast_stop`.
//! Watch also mounts the JS player bridge into `#player-bridge`
//! (see `mount_player_bridge`); commands sent before the player
//! attaches queue and flush in order. Bridge player events also
//! feed the watch-statistics tracker and the timestamp-note
//! button under the player (`watch_extras_view`); both gather
//! into pending state that persists directly on the plain web
//! and merges into the data signal when the viewer leaves the
//! video, so recording never remounts the player mid-playback.
//! External media is one UI, not two:
//! `ExternalMediaScreen` alone renders the route, and its
//! `loadExternal` command is translated here to the bridge's
//! `mountExternal` host command (embed iframe or direct stream in
//! the same `#player-bridge` container), so no second embed player
//! renders beside it. An external home/search document's
//! `continuation` drives its Load more button through the same
//! fetch path as its first page; a failed next page keeps the
//! cards already shown. The Twitch page's live/search
//! `continuation` rides the same state, stale guard, and
//! deduplicating merge. The Twitch screens get the
//! account from the `twitchAccount` settings carrier (identity
//! only, never the token) with rewards and the
//! send/redeem/sign-in/out callbacks as explicit `None`s until
//! the shell wires them, so signed-out and not-wired states
//! render honestly; following is a local setting, so its toggle
//! works on the plain web too and persists with the settings. A
//! SABR watch document on the plain web, where no shell injects the UMP hook, shows a
//! plain-language notice above the player: a fallback stream is
//! playing, or none can and the desktop app is the way to watch.
//! Watch autoplay-next settings reach the host
//! as [`autoplay_host_config`] (`playNextVideo` / `defaultInterval`);
//! `WatchShell` has no countdown props at this HEAD, so the values
//! ride on the watch wrapper as data attributes until it grows
//! `autoplay_next` / `autoplay_interval_secs` props (the `Player`
//! field names) for the coordinator to forward them into. The tab bar holds every open tab
//! in renderer state (add, close, and switch from the bar or
//! the `app-menu` new/close/next/previous/reopen ids); in the
//! Tauri shell that state is also persisted as the tab session
//! through `tab_session_load`/`tab_session_save`/
//! `tab_session_clear` (restored at startup per
//! `startupBehavior`, saved whenever tabs change) and
//! `app-menu` events map to renderer actions. On the plain
//! web the same tab session persists in `localStorage`
//! through [`crate::persist`] instead (restored at startup
//! per `startupBehavior`, saved whenever tabs change, an
//! explicitly opened hash appended after the restored tabs);
//! only the menu is a no-op there. The web session holds
//! open tabs and the active id, not the closed stack. The
//! menu's incognito tab opens a tab that never reaches either
//! session, the closed stack, or watch history. Settings
//! theme changes apply to the document root at once (the
//! resolved light/dark palette plus `data-theme` attributes);
//! pairing requests land in a shell-owned state signal: in
//! the Tauri shell they run through the shell's
//! `pairing_action` command and poll `pairing_status`
//! after a used invite (until the transfer lands in the
//! sync settings) and after a created invite (until the
//! invited device registers and its request lands as a
//! confirm step); approving another device's code sends this
//! device's sync account fields with that one request and
//! an `approved` reply lands as approved. On the plain web
//! they report honestly that pairing needs the shell,
//! instead of pending forever. Shell
//! deep links land the same way: at startup the renderer
//! takes the queued link through `deep_link_take` and then
//! listens for `deep-link` events, mapping each YouTube URL
//! onto the hash routes above (`destination_from_deep_link`);
//! on the plain web neither runs. Native context-menu tab
//! actions land as `context-menu` events (`open-in-new-tab`
//! with an in-app hash route and the incognito flag) and open
//! that route in a new tab; the menu's window, download, and
//! clipboard items run in the shell and never reach the
//! renderer, and the plain web has no such menu.
//! Home, Subscriptions,
//! Trending, and Popular read their videos from the settings
//! carrier (`homeVideos`, `subscriptionVideos`,
//! `trendingVideos`, `popularVideos`, each a video array or
//! a `{videos: [...]}` document), like `ytDlpDownloads`;
//! Home recommendations likewise read `homeRecommendationVideos`,
//! falling back to the fetched Home feed rows as candidates; the
//! Refresh button drops both carriers and refetches, so its
//! loading and error states are the fetch's own. With
//! `useRssFeeds`, each Home/Subscriptions channel reads its RSS
//! feed instead of the backend scraper (YouTube's feed on the
//! local backend, the instance's uploads-playlist feed on
//! Invidious, never Yattee), and channels that fail on one
//! backend retry once on the next backend in the plan, their
//! rows merged over the first attempt's. Each RSS refresh is
//! conditional on the persisted feed cache (`rss:<feedUrl>` in
//! [`crate::persist`]): stored `ETag`/`Last-Modified` go out as
//! `If-None-Match`/`If-Modified-Since`, a 304 serves the cached
//! rows, and a fresh body replaces the cached rows and
//! validators. In the Tauri shell the refresh is the shell's
//! `rss_refresh_feed` command (outside the webview's CORS
//! limits, validators in and out as invoke arguments/reply);
//! on the plain web it is the conditional fetch itself. A shell
//! failure is the channel's error, never a silent web retry.
//! The trending carrier is the default (gaming) category;
//! picking another tab fetches
//! that category through the local API. Absent carriers keep the
//! screens' empty states. Tray settings (`useTrayIcon`,
//! `hideToTrayOnClose`, `hideToTrayOnMinimize`) also write
//! through the shell's `datastore_upsert`, which applies them to
//! the tray at once; on the plain web that write is a no-op and
//! only the local setting changes. Closing a shell window asks
//! first when `confirmCloseApp` /
//! `confirmCloseWindowWithMultipleTabs` say so (never when
//! hide-to-tray will hide it instead); declining prevents the
//! close and invokes the shell's `tray_cancel_closing` so a
//! tray Close mark cannot leak into the next close. The plain
//! web intercepts nothing.

use leptos::prelude::*;
use opentubex_core::tab_session_store::{
    sanitize_closed_tabs, sanitize_persisted_tab_state, sanitize_tab_session, RawPersistedTab,
    MAX_CLOSED_TABS, MAX_SESSION_TABS,
};
use serde_json::{json, Value};

#[cfg(any(target_arch = "wasm32", test))]
use crate::data::comments_first_page_url;
#[cfg(target_arch = "wasm32")]
use crate::data::external_document;
#[cfg(target_arch = "wasm32")]
use crate::data::external_followup_requests;
#[cfg(target_arch = "wasm32")]
use crate::data::external_home_next_document;
#[cfg(target_arch = "wasm32")]
use crate::data::innertube_document_for_route;
#[cfg(any(target_arch = "wasm32", test))]
use crate::data::innertube_request_for_route;
#[cfg(target_arch = "wasm32")]
use crate::data::merge_route_documents;
#[cfg(any(target_arch = "wasm32", test))]
use crate::data::route_api_urls;
#[cfg(target_arch = "wasm32")]
use crate::data::{
    branding_response, chapters_response, dearrow_branding_request, feed_document_outcome,
    feed_retry_plan, innertube_subscription_requests, innertube_trending_document,
    innertube_trending_request, merge_feed_documents, segments_response, sponsor_chapters_request,
    sponsor_segments_request, subscription_channels, subscription_feed_document,
    subscription_feed_urls, FeedChannel,
};
use crate::data::{
    channel_search_url, comment_replies_url, comments_next_continuation, comments_next_page_url,
    continuation_from_document, external_fetch_requests, external_home_next_requests,
    external_platforms, feed_cache_after_response, feed_cache_revalidation,
    innertube_context_from_settings, invidious_instance, merge_external_home_documents,
    merge_page_items, next_page_url, page_items, paged_route_url, parse_route, playlist_document,
    route_backend_plan, trending_region, AppData, Backend, ExternalRequest, ExternalTarget,
    FeedCache, FeedCacheError, FeedRevalidation, InnertubeContext, Route,
};
#[cfg(target_arch = "wasm32")]
use crate::data::{innertube_search_document, innertube_search_request};
use crate::screens::external::cards_from_value;
use crate::screens::external::{
    categories_from_value, channels_from_value, items_from_value, playlists_from_value,
    twitch_channel_login, twitch_channel_rewards_from_value, twitch_live_login, ExternalCategory,
    ExternalCategoryScreen, ExternalChannel, ExternalChannelScreen, ExternalItem,
    ExternalMediaScreen, ExternalPlaylist, ExternalPlaylistScreen, TwitchAccount,
    TwitchActionState, TwitchChannelRewards, TwitchScreen, TwitchSignInPending,
};
#[cfg(target_arch = "wasm32")]
use crate::screens::external::{fetch_external_shell_get, odysee_relay_url, shell_fetch_platform};
use crate::screens::external_home::ExternalHomeScreen;
#[cfg(any(target_arch = "wasm32", test))]
use crate::screens::extra::parse_youtube_live_chat_replay;
#[cfg(target_arch = "wasm32")]
use crate::screens::extra::youtube_live_chat_available;
use crate::screens::extra::{
    append_youtube_live_chat, apply_youtube_live_chat_removal, cast_control_args,
    cast_media_state_from_value, cast_protocols, channel_search_results_from_value,
    community_page_from_value, create_timestamp_note, date_key, downloads_from_value,
    find_nearby_note, normalize_hashtag, normalize_timestamp_notes, normalize_trending_tab,
    record_watch_seconds, select_dlna_source, stats_from_value, videos_from_value,
    watch_cast_power_save, About, AboutInfo, CastControls, CastFormat, CastMediaState, CastMenu,
    CastOption, CastProtocolState, ChannelCommunity, ChannelSearchPanel, ChannelSearchResult,
    ChannelWatch, Download, Downloads, Hashtag, HashtagInfo, Popular, Post, PostInfo, PostStatus,
    RemovedVideos, Stats, TimestampNote, TimestampNotes, Trending, YoutubeLiveChat,
    YoutubeLiveChatReplayEvent, TIMESTAMP_NOTES_MAX,
};
use crate::screens::home::{FeedStatus, Home, HomeRecommendations, Subscriptions};
use crate::screens::library::{History, HistoryEntry, SubscribedChannels, UserPlaylists};
use crate::screens::misc::{
    invidious_manifest_src, landing_page_route, pairing_state_from_reply, playlist_from_value,
    resolve_manifest_src, search_results_from_value, sync_deletion_prompt_from_value,
    ChannelHeader, ChannelInfo, InvidiousInstancesState, PairingAction, PairingState,
    PlaylistHeader, PlaylistList, SearchKind, SearchResults, SettingDef, Settings,
    SyncDeletionChoice, SyncDeletionPrompt, ThemeChange, VideoRow, WatchInfo, WatchShell,
};
#[cfg(target_arch = "wasm32")]
use crate::screens::misc::{INVIDIOUS_INSTANCES_STATIC_PATH, INVIDIOUS_INSTANCES_URL};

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
    Downloads,
    Settings,
    About,
    Search,
    Channel,
    Playlist,
    Watch,
    Hashtag,
    Post,
    RemovedVideos,
    External,
    Unsupported,
}

/// Where the shell currently is: a parsed route, the about or
/// downloads screen, or a hash no route matches (shown as
/// unsupported, not hidden).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Destination {
    Route(Route),
    About,
    Downloads,
    /// One external platform's landing (`#/platform/<id>`): the
    /// channels followed there and, for Twitch, the way into its
    /// live page. Watching needs no account; an account only
    /// adds follow, chat, rewards, and private playlists.
    Platform(String),
    /// The "Platform lain" menu itself (`#/external-home`
    /// without a platform, `#/platform`): every platform one
    /// tap away, so a shared bare link lands somewhere real
    /// instead of the unsupported page.
    PlatformMenu,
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
        Route::External(_) => Screen::External,
    }
}

pub fn screen_for_destination(destination: &Destination) -> Screen {
    match destination {
        Destination::Route(route) => screen_for_route(route),
        Destination::About => Screen::About,
        Destination::Downloads => Screen::Downloads,
        Destination::Platform(_) | Destination::PlatformMenu => Screen::External,
        Destination::Unknown(_) => Screen::Unsupported,
    }
}

/// Side navigation in display order: label and destination.
/// YouTube stays in front; the external platforms are not rows
/// here but one expandable "Platform lain" menu the shell
/// renders after Playlists (see [`platform_nav_items`]), so
/// they are one tap away without filling a phone screen.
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
    ("Downloads", Destination::Downloads),
    ("Settings", Destination::Route(Route::RedirectRoot)),
    ("About", Destination::About),
];

/// Where the "Platform lain" menu sits in [`NAV_ITEMS`]: after
/// Playlists, so the YouTube rows come first and the menu is
/// still in the first screenful of the phone bottom bar.
pub const PLATFORM_MENU_AFTER: usize = 6;

/// The expandable menu's label, as Zan named it (24 Dec 2026).
pub const PLATFORM_MENU_LABEL: &str = "Platform lain";

/// Section heading over the YouTube rows, so YouTube is named
/// in front instead of implied by Home/Trending (Zan, 25 Dec
/// 2026: "YouTube nya malah gak ada"). On phones the Home
/// button itself carries this label in the bottom bar.
pub const YOUTUBE_SECTION_LABEL: &str = "YouTube";

/// The eight external platforms in the "Platform lain" menu, in
/// the platform metadata's usual order: label and landing.
/// Every platform lands on its own page; Twitch's page also
/// leads into its live/categories/search screen.
pub fn platform_nav_items() -> Vec<(&'static str, Destination)> {
    external_platforms()
        .iter()
        .map(|meta| (meta.name, Destination::Platform(meta.id.to_owned())))
        .collect()
}

/// Whether a destination is one the "Platform lain" menu owns,
/// so the menu button can show it is the current section.
pub fn is_platform_destination(destination: &Destination) -> bool {
    matches!(
        destination,
        Destination::Platform(_)
            | Destination::PlatformMenu
            | Destination::Route(Route::External(_))
    )
}

/// Destination for a `location.hash` value (`#/watch/abc`, ``).
/// `#/about` and `#/downloads` stay distinct from the other
/// `RedirectRoot` paths; an unmatched hash is kept as
/// [`Destination::Unknown`].
pub fn destination_from_hash(hash: &str) -> Destination {
    let path = hash.strip_prefix('#').unwrap_or(hash);
    let path = path.split(['?', '&']).next().unwrap_or(path);
    match path.trim_matches('/') {
        "about" => return Destination::About,
        "downloads" => return Destination::Downloads,
        _ => {}
    }
    if let Some(id) = path
        .trim_matches('/')
        .strip_prefix("platform/")
        .filter(|id| external_platforms().iter().any(|meta| meta.id == *id))
    {
        return Destination::Platform(id.to_owned());
    }
    match parse_route(hash) {
        Some(route) => Destination::Route(route),
        // A bare external-home link names no platform; it is
        // the menu link that gets shared, so it opens the menu.
        None if matches!(path.trim_matches('/'), "external-home" | "platform") => {
            Destination::PlatformMenu
        }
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
        Destination::Downloads => "#/downloads".to_owned(),
        Destination::Platform(id) => format!("#/platform/{id}"),
        Destination::PlatformMenu => "#/external-home".to_owned(),
        Destination::Unknown(hash) => hash.clone(),
    }
}

/// Hash shown while `destination` is active. An incognito tab
/// shows the neutral landing hash: its real route must not
/// reach the URL bar, browser history, or a reload, where it
/// would come back as a normal, persistable tab.
#[allow(dead_code)]
fn hash_for_tab(destination: &Destination, incognito: bool) -> String {
    if incognito {
        "#/".to_owned()
    } else {
        hash_for_destination(destination)
    }
}

/// Percent/`+` decoding for one deep-link query value or path
/// segment; malformed escapes stay literal instead of failing
/// the whole link.
fn deep_link_decode(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b'%' if i + 2 < bytes.len() => match u8::from_str_radix(&raw[i + 1..i + 3], 16) {
                Ok(byte) => {
                    out.push(byte);
                    i += 3;
                }
                Err(_) => {
                    out.push(bytes[i]);
                    i += 1;
                }
            },
            byte => {
                out.push(byte);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn deep_link_query(query: &str, key: &str) -> Option<String> {
    query.split('&').find_map(|pair| {
        let (name, value) = pair.split_once('=').unwrap_or((pair, ""));
        (name == key && !value.is_empty()).then(|| deep_link_decode(value))
    })
}

/// YouTube ids (video, channel, playlist, post) and handles:
/// the characters those ids actually use, nothing that could
/// smuggle another path segment into a hash route.
fn deep_link_id(raw: &str) -> Option<String> {
    let id = deep_link_decode(raw);
    (!id.is_empty()
        && id.len() <= 128
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '@')))
    .then_some(id)
}

/// The destination a shell deep link opens, or `None` when the
/// link is not one this renderer can show (unknown host,
/// missing id, junk): the caller then stays where it is
/// instead of navigating somewhere invented. The shell
/// already normalized the link to a web URL
/// (`get_normalized_link_arg`); the app-protocol prefixes and
/// internal hash/path forms are accepted too so an event
/// carrying them still lands. Watch wins over a playlist the
/// same link also names, like YouTube itself.
pub fn destination_from_deep_link(url: &str) -> Option<Destination> {
    // A deep link is untrusted input: past this length it is
    // junk, and letting it through would put a multi-kilobyte
    // query in the tab title, the hash, and the saved session
    // (whose sanitizer then drops the tab silently).
    if url.len() > 4096 {
        return None;
    }
    let mut link = url.trim();
    for prefix in ["opentubex://", "freetube://", "opentubex:", "freetube:"] {
        if let Some(rest) = link.strip_prefix(prefix) {
            link = rest;
            break;
        }
    }
    // Qt-style links that lost the colon: `https//www.youtube…`.
    let repaired;
    if link.starts_with("https//") || link.starts_with("http//") {
        let (scheme, rest) = link.split_once("//").unwrap_or((link, ""));
        repaired = format!("{scheme}://{rest}");
        link = &repaired;
    }
    if link.starts_with('#') || link.starts_with('/') {
        return match destination_from_hash(link) {
            Destination::Unknown(_) => None,
            destination => Some(destination),
        };
    }
    let (scheme, rest) = link.split_once("://")?;
    if !scheme.eq_ignore_ascii_case("http") && !scheme.eq_ignore_ascii_case("https") {
        return None;
    }
    let (authority, tail) = match rest.find(['/', '?', '#']) {
        Some(index) => (&rest[..index], &rest[index..]),
        None => (rest, ""),
    };
    // One trailing dot is the same host (`www.youtube.com.`
    // is a valid spelling a shared link can carry).
    let host = authority
        .rsplit('@')
        .next()
        .unwrap_or_default()
        .split(':')
        .next()
        .unwrap_or_default();
    let host = host.strip_suffix('.').unwrap_or(host).to_ascii_lowercase();
    let short_host = matches!(host.as_str(), "youtu.be" | "www.youtu.be");
    if !short_host
        && !matches!(
            host.as_str(),
            "youtube.com"
                | "www.youtube.com"
                | "m.youtube.com"
                | "music.youtube.com"
                | "youtube-nocookie.com"
                | "www.youtube-nocookie.com"
        )
    {
        return None;
    }
    let (path, query) = match tail.split_once('?') {
        Some((path, query)) => (path, query.split('#').next().unwrap_or_default()),
        None => (tail.split('#').next().unwrap_or_default(), ""),
    };
    let segments: Vec<&str> = path.split('/').filter(|part| !part.is_empty()).collect();
    let route = |route: Route| Some(Destination::Route(route));
    if short_host {
        return deep_link_id(segments.first()?).map(|id| Destination::Route(Route::Watch { id }));
    }
    let channel_tab = |rest: &[&str]| {
        rest.first()
            .copied()
            .filter(|tab| {
                matches!(
                    *tab,
                    "videos" | "shorts" | "streams" | "live" | "playlists" | "community" | "about"
                )
            })
            .map(str::to_owned)
    };
    match segments.as_slice() {
        [] => route(Route::Home),
        ["watch"] => match deep_link_query(query, "v").and_then(|id| deep_link_id(&id)) {
            Some(id) => route(Route::Watch { id }),
            None => deep_link_query(query, "list")
                .and_then(|id| deep_link_id(&id))
                .map(|id| Destination::Route(Route::Playlist { id })),
        },
        ["shorts" | "live" | "embed" | "v", id, ..] => {
            deep_link_id(id).map(|id| Destination::Route(Route::Watch { id }))
        }
        ["playlist"] => deep_link_query(query, "list")
            .and_then(|id| deep_link_id(&id))
            .map(|id| Destination::Route(Route::Playlist { id })),
        // Byte caps, not character caps: the hash route
        // percent-encodes every non-ASCII byte, so a
        // 512-character multibyte query would pass here and
        // then have its tab silently dropped by the session
        // sanitizer's url cap. Control characters never
        // belong in a query or tag either; they only spoof
        // the tab label.
        ["results"] => deep_link_query(query, "search_query")
            .filter(|query| {
                !query.trim().is_empty()
                    && query.len() <= 512
                    && !query.chars().any(char::is_control)
            })
            .map(|query| Destination::Route(Route::Search { query })),
        ["channel", id, rest @ ..] => deep_link_id(id).map(|id| {
            Destination::Route(Route::Channel {
                id,
                tab: channel_tab(rest),
            })
        }),
        // Handles and legacy names ride as the channel id; the
        // channel fetch resolves or honestly errors on them.
        [handle, rest @ ..] if handle.starts_with('@') => deep_link_id(handle).map(|id| {
            Destination::Route(Route::Channel {
                id,
                tab: channel_tab(rest),
            })
        }),
        ["c" | "user", name, ..] => {
            deep_link_id(name).map(|id| Destination::Route(Route::Channel { id, tab: None }))
        }
        ["hashtag", tag, ..] => {
            let tag = deep_link_decode(tag);
            (!tag.trim().is_empty() && tag.len() <= 128 && !tag.chars().any(char::is_control))
                .then_some(Destination::Route(Route::Hashtag { tag }))
        }
        ["post", id, ..] => deep_link_id(id).map(|id| Destination::Route(Route::Post { id })),
        ["feed", "subscriptions"] => route(Route::Subscriptions),
        ["feed", "trending"] => route(Route::Trending),
        ["feed", "popular"] => route(Route::Popular),
        _ => None,
    }
}

/// What a deep-link event's acknowledgement still owes the
/// user: the ack takes the shell's queued link so a reload
/// does not replay it, but a second link delivered between
/// the event and the ack has replaced that queue entry, and
/// discarding the taken value would drop it silently. A
/// taken link that differs from the event's is that second
/// link, so it navigates too (its own event, if it still
/// arrives, lands on the same destination). The same link,
/// an empty queue, or an unmappable taken link owes nothing.
fn deep_link_ack_destination(event_url: &str, taken: Option<&str>) -> Option<Destination> {
    taken
        .filter(|taken| *taken != event_url)
        .and_then(destination_from_deep_link)
}

/// One open tab: a stable id plus the destination it shows.
/// The active tab's destination is also the shell's current
/// destination; inactive tabs keep theirs for switching back.
#[derive(Clone, Debug, PartialEq, Eq)]
struct TabState {
    id: String,
    destination: Destination,
    /// Incognito tabs live only in memory: never saved to a
    /// tab session, never reopened from the closed stack,
    /// and watching in one records no history.
    incognito: bool,
    /// Pinned flag as the session stores it (`isPinned`),
    /// flipped from the tab bar by [`toggle_tab_pinned`].
    pinned: bool,
    /// Title as the session stores it; empty means derive it
    /// from the destination ([`tab_title`]). Navigating the
    /// tab clears it, so a stored title never labels a page
    /// it no longer shows.
    title: String,
}

impl TabState {
    fn new(id: String, destination: Destination, incognito: bool) -> Self {
        Self {
            id,
            destination,
            incognito,
            pinned: false,
            title: String::new(),
        }
    }

    /// The label the tab bar and the session carry: the
    /// stored title when there is one, else the destination's.
    fn display_title(&self) -> String {
        if self.title.is_empty() {
            tab_title(&self.destination)
        } else {
            self.title.clone()
        }
    }

    /// Points the tab at a new destination, dropping the
    /// stored title that belonged to the old one.
    fn navigate_to(&mut self, destination: Destination) {
        if self.destination != destination {
            self.title.clear();
        }
        self.destination = destination;
    }
}

/// Tab bar label for a destination: the nav label where one
/// exists, otherwise the route's own subject (search query,
/// video/channel/playlist id), so tabs stay tellable apart
/// before any document loads.
fn tab_title(destination: &Destination) -> String {
    if let Some((label, _)) = NAV_ITEMS.iter().find(|(_, target)| target == destination) {
        return nav_label_text(label);
    }
    match destination {
        Destination::Route(Route::Search { query }) => {
            crate::i18n::tr_format("Global.Tab Search", "Search: {query}", &[("query", query)])
        }
        Destination::Route(Route::Watch { id }) => {
            crate::i18n::tr_format("Global.Tab Watch", "Watch {id}", &[("id", id)])
        }
        Destination::Route(Route::Channel { id, .. }) => {
            crate::i18n::tr_format("Global.Tab Channel", "Channel {id}", &[("id", id)])
        }
        Destination::Route(Route::Playlist { id }) => {
            crate::i18n::tr_format("Global.Tab Playlist", "Playlist {id}", &[("id", id)])
        }
        Destination::Route(Route::Hashtag { tag }) => format!("#{tag}"),
        Destination::Route(Route::Post { id }) => {
            crate::i18n::tr_format("Global.Tab Post", "Post {id}", &[("id", id)])
        }
        Destination::Route(Route::RemovedVideos) => {
            crate::i18n::tr("Global.Removed videos", "Removed videos")
        }
        Destination::Route(Route::Default) => "Home".to_owned(),
        Destination::Route(_) => "OpenTubeX".to_owned(),
        Destination::About => "About".to_owned(),
        Destination::Downloads => "Downloads".to_owned(),
        Destination::Platform(id) => external_platforms()
            .iter()
            .find(|meta| meta.id == id)
            .map_or_else(|| id.clone(), |meta| meta.name.to_owned()),
        Destination::PlatformMenu => PLATFORM_MENU_LABEL.to_owned(),
        Destination::Unknown(hash) => hash.clone(),
    }
}

/// A fresh tab id no open or closed tab already uses.
fn fresh_tab_id(tabs: &[TabState], closed: &[TabState]) -> String {
    let mut number = tabs.len() + closed.len() + 1;
    loop {
        let id = format!("tab-{number}");
        if !tabs.iter().chain(closed).any(|tab| tab.id == id) {
            return id;
        }
        number += 1;
    }
}

/// Opens `destination` as a new tab at the end and returns its
/// id, or `None` at [`MAX_SESSION_TABS`] (the caller then stays
/// on the current tab instead of opening one that cannot be
/// shown or saved). The caller makes it active.
fn open_tab(
    tabs: &mut Vec<TabState>,
    closed: &[TabState],
    destination: Destination,
    incognito: bool,
) -> Option<String> {
    if tabs.len() >= MAX_SESSION_TABS {
        return None;
    }
    let id = fresh_tab_id(tabs, closed);
    tabs.push(TabState::new(id.clone(), destination, incognito));
    Some(id)
}

/// Closes tab `id`, pushing it onto `closed` for reopen.
/// Returns the destination to show when the closed tab was
/// active (the neighbor that took its place, or the previous
/// tab at the end), `None` when the active tab is untouched.
/// Closing the last tab replaces it with a fresh Home tab,
/// like the Electron tab service, and still records the
/// closed one.
fn close_tab(
    tabs: &mut Vec<TabState>,
    closed: &mut Vec<TabState>,
    active: &str,
    id: &str,
) -> Option<(String, Destination)> {
    let index = tabs.iter().position(|tab| tab.id == id)?;
    let tab = tabs.remove(index);
    if !tab.incognito && !matches!(tab.destination, Destination::Unknown(_)) {
        closed.push(tab);
        if closed.len() > MAX_CLOSED_TABS {
            closed.remove(0);
        }
    }
    if tabs.is_empty() {
        let home = Destination::Route(Route::Home);
        // The strip is empty, so the cap cannot refuse this.
        let new_id = open_tab(tabs, closed, home.clone(), false)?;
        return Some((new_id, home));
    }
    if active != id {
        return None;
    }
    let next = &tabs[index.min(tabs.len() - 1)];
    Some((next.id.clone(), next.destination.clone()))
}

/// The tab after (`forward`) or before the active one,
/// wrapping at both ends; `None` with fewer than two tabs.
fn cycle_tab<'a>(tabs: &'a [TabState], active: &str, forward: bool) -> Option<&'a TabState> {
    if tabs.len() < 2 {
        return None;
    }
    let index = tabs.iter().position(|tab| tab.id == active)?;
    let next = if forward {
        (index + 1) % tabs.len()
    } else {
        (index + tabs.len() - 1) % tabs.len()
    };
    Some(&tabs[next])
}

/// Flips tab `id`'s pinned flag (`setTabPinned`): the tab
/// moves to the pinned block's edge, so pinned tabs stay
/// first in strip order (pinning lands it after the tabs
/// already pinned, unpinning before the first unpinned
/// one). Answers whether a tab matched; the caller saves
/// through the usual session effect. An incognito tab
/// toggles in memory only, since it never persists.
fn toggle_tab_pinned(tabs: &mut [TabState], id: &str) -> bool {
    let Some(tab) = tabs.iter_mut().find(|tab| tab.id == id) else {
        return false;
    };
    tab.pinned = !tab.pinned;
    // Stable partition, not just moving this tab to the
    // edge: a restored or merged strip can hold pinned tabs
    // scattered among unpinned ones, and the edge insert
    // alone would leave the block broken.
    tabs.sort_by_key(|tab| !tab.pinned);
    true
}

/// Reopens the most recently closed tab, keeping its pinned
/// flag and stored title, and returns its fresh id for the
/// caller to activate. `None` at [`MAX_SESSION_TABS`] with
/// the closed stack untouched, so the tab is still there to
/// reopen after another closes instead of being popped and
/// lost. Incognito and unknown-hash entries never reopen
/// (closing and restoring already keep them out; this is
/// the last gate) and drop so the next entry can.
fn reopen_tab(tabs: &mut Vec<TabState>, closed: &mut Vec<TabState>) -> Option<String> {
    if tabs.len() >= MAX_SESSION_TABS {
        return None;
    }
    while let Some(mut tab) = closed.pop() {
        if tab.incognito || matches!(tab.destination, Destination::Unknown(_)) {
            continue;
        }
        tab.id = fresh_tab_id(tabs, closed);
        let id = tab.id.clone();
        if tab.pinned {
            let edge = tabs.iter().filter(|other| other.pinned).count();
            tabs.insert(edge, tab);
        } else {
            tabs.push(tab);
        }
        return Some(id);
    }
    None
}

/// One sanitized tab as the shell session stores it.
fn tab_session_entry(tab: &crate::persist::PersistedTab) -> Value {
    json!({
        "id": tab.id,
        "url": tab.url,
        "title": tab.title,
        "isPinned": tab.is_pinned,
    })
}

/// The tab session this renderer persists through the shell's
/// `tab_session_save`: every open tab, the active id, and the
/// closed stack, through the core sanitizer (incognito and
/// malformed tabs drop, duplicate ids keep the first open and
/// newest closed entry, the caps keep the active tab and the
/// newest closed entries, and a dropped or stale active id
/// falls back to the first saved tab). Unknown-hash tabs are
/// never worth restoring and drop before it, so they eat no
/// cap slot. `None` when no tab can be saved at all. The
/// closed stack is oldest first; the core takes it newest
/// first and returns it oldest first.
fn tabs_session_value(tabs: &[TabState], active: &str, closed: &[TabState]) -> Option<Value> {
    let open: Vec<crate::persist::PersistedTab> = tabs
        .iter()
        .filter(|tab| !matches!(tab.destination, Destination::Unknown(_)))
        .map(persisted_tab)
        .collect();
    let closed: Vec<crate::persist::PersistedTab> = closed
        .iter()
        .filter(|tab| !matches!(tab.destination, Destination::Unknown(_)))
        .map(persisted_tab)
        .collect();
    let (state, closed) = sanitize_tab_session(
        open.iter().map(crate::persist::PersistedTab::raw),
        Some(active),
        closed.iter().rev().map(crate::persist::PersistedTab::raw),
    );
    Some(json!({
        "tabs": state.tabs.iter().map(tab_session_entry).collect::<Vec<_>>(),
        "activeTabId": state.active_tab_id?,
        "closedTabs": closed.iter().map(tab_session_entry).collect::<Vec<_>>(),
    }))
}

/// One session entry as core sanitizer input; entries without
/// a string id and url are not tabs and drop here, the rest
/// are sanitized by the core.
fn raw_session_tab(value: &Value) -> Option<RawPersistedTab<'_>> {
    Some(RawPersistedTab {
        id: value.get("id")?.as_str()?,
        url: value.get("url")?.as_str()?,
        title: value
            .get("title")
            .and_then(Value::as_str)
            .unwrap_or_default(),
        is_pinned: value
            .get("isPinned")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        is_incognito: value
            .get("isIncognito")
            .or_else(|| value.get("incognito"))
            .and_then(Value::as_bool)
            .unwrap_or(false),
    })
}

/// Whether a stored url restores as a tab at all: urls no
/// route matches (external links, junk) never restore. The
/// core sanitizer does not know routes, so this filter runs
/// before it and unroutable entries eat no cap slot and
/// block no later tab with the same id.
fn restorable_url(url: &str) -> bool {
    matches!(
        destination_from_hash(url),
        Destination::Route(_)
            | Destination::About
            | Destination::Downloads
            | Destination::Platform(_)
            | Destination::PlatformMenu
    )
}

/// A sanitized tab as renderer state. A title that is just
/// the derived label drops, so the bar re-derives it in the
/// current locale.
fn tab_from_persisted(tab: crate::persist::PersistedTab) -> TabState {
    let destination = destination_from_hash(&tab.url);
    let title = if tab.title == tab_title(&destination) {
        String::new()
    } else {
        tab.title
    };
    TabState {
        id: tab.id,
        destination,
        incognito: false,
        pinned: tab.is_pinned,
        title,
    }
}

/// A restored session: open tabs, the active tab id, and the
/// closed stack.
type RestoredSession = (Vec<TabState>, String, Vec<TabState>);

/// A saved session as renderer state: open tabs, the active
/// tab id, and the closed stack, through the one core
/// sanitizer the shell and the web persist layer also call
/// (incognito and malformed tabs drop, duplicate ids keep
/// the first open and newest closed entry, the caps keep
/// the active tab and the newest closed entries, a closed
/// id that is open again drops before the cap, and a stale
/// active id falls back to the first tab). `None` when no
/// tab restores. The stored closed stack is oldest first;
/// the core takes it newest first.
fn tabs_from_session(session: &Value) -> Option<RestoredSession> {
    let entries = |key: &str| {
        session
            .get(key)
            .and_then(Value::as_array)
            .map_or(&[][..], Vec::as_slice)
    };
    let (state, closed) = sanitize_tab_session(
        entries("tabs")
            .iter()
            .filter_map(raw_session_tab)
            .filter(|tab| restorable_url(tab.url)),
        session.get("activeTabId").and_then(Value::as_str),
        entries("closedTabs")
            .iter()
            .rev()
            .filter_map(raw_session_tab)
            .filter(|tab| restorable_url(tab.url)),
    );
    Some((
        state.tabs.into_iter().map(tab_from_persisted).collect(),
        state.active_tab_id?,
        closed.into_iter().map(tab_from_persisted).collect(),
    ))
}

/// A `tab_session_load` reply as renderer state, keeping a
/// failed invoke apart from "nothing to restore": `Err` only
/// when the invoke itself rejected. The shell command returns
/// `null` alike for no saved session, a corrupt file, and a
/// read error (its return type is `Option`, not `Result`), so
/// an `Ok` reply with no restorable tab cannot honestly be
/// reported as a read failure; it stays `Ok(None)` and raises
/// no banner. Only the rejected invoke is a failure the
/// renderer can see and report.
fn session_load_reply(reply: Result<Value, String>) -> Result<Option<RestoredSession>, String> {
    reply.map(|session| tabs_from_session(&session))
}

/// One tab as the persisted session stores it, pin and title
/// included; incognito tabs carry their flag so the core
/// sanitizer drops them before storage.
fn persisted_tab(tab: &TabState) -> crate::persist::PersistedTab {
    crate::persist::PersistedTab {
        id: tab.id.clone(),
        url: hash_for_destination(&tab.destination),
        title: tab.display_title(),
        is_pinned: tab.pinned,
        is_incognito: tab.incognito,
    }
}

/// The closed stack as the persisted web session stores it:
/// unknown-hash tabs drop out like open ones, and the persist
/// sanitizer caps the stack at the newest entries and drops
/// incognito ones before anything reaches storage.
fn persisted_closed_tabs(closed: &[TabState]) -> Vec<crate::persist::PersistedTab> {
    closed
        .iter()
        .filter(|tab| !matches!(tab.destination, Destination::Unknown(_)))
        .map(persisted_tab)
        .collect()
}

/// Open tabs as the persisted web session, through the core
/// sanitizer like [`tabs_session_value`]: unknown-hash tabs
/// drop out before it, incognito and malformed tabs drop in
/// it, the cap keeps the active tab, and a dropped or stale
/// active id falls back to the first saved tab.
fn persisted_tab_state(tabs: &[TabState], active: &str) -> crate::persist::PersistedTabState {
    let tabs: Vec<crate::persist::PersistedTab> = tabs
        .iter()
        .filter(|tab| !matches!(tab.destination, Destination::Unknown(_)))
        .map(persisted_tab)
        .collect();
    sanitize_persisted_tab_state(
        tabs.iter().map(crate::persist::PersistedTab::raw),
        Some(active),
    )
}

/// The persisted web session as renderer state, through the
/// same core sanitizer as the shell session: incognito and
/// unroutable tabs never restore. `None` when no tab
/// restores.
fn tabs_from_persisted(
    state: &crate::persist::PersistedTabState,
) -> Option<(Vec<TabState>, String)> {
    let state = sanitize_persisted_tab_state(
        state
            .tabs
            .iter()
            .map(crate::persist::PersistedTab::raw)
            .filter(|tab| restorable_url(tab.url)),
        state.active_tab_id.as_deref(),
    );
    Some((
        state.tabs.into_iter().map(tab_from_persisted).collect(),
        state.active_tab_id?,
    ))
}

/// The persisted closed stack as renderer state, through the
/// same core sanitizer: incognito and unroutable entries
/// never restore, an entry whose id is open again drops
/// before the cap instead of eating a slot, and the stack
/// caps at the newest entries. The stored stack is oldest
/// first; the core takes it newest first.
fn closed_tabs_from_persisted(
    closed: &[crate::persist::PersistedTab],
    open: &[TabState],
) -> Vec<TabState> {
    let open: Vec<crate::persist::PersistedTab> = open.iter().map(persisted_tab).collect();
    sanitize_closed_tabs(
        closed
            .iter()
            .rev()
            .map(crate::persist::PersistedTab::raw)
            .filter(|tab| restorable_url(tab.url)),
        &open,
    )
    .into_iter()
    .map(tab_from_persisted)
    .collect()
}

/// Session tabs plus the tabs already open when the restore
/// reply lands (an explicit startup hash, or a tab opened
/// while loading): the open tabs append after the restored
/// ones, keeping their active tab shown, with fresh ids
/// where a restored tab already uses theirs. `saved_active`
/// is the session's own active tab: when the startup hash
/// reuses a restored tab (below) and several restored tabs
/// share that destination, the saved active one is the tab
/// the user left shown, so it wins over the first match;
/// without that, a reload landed on the first duplicate
/// (index 0 when every tab showed Home) instead of the tab
/// that was active last.
fn merge_open_tabs(
    mut tabs: Vec<TabState>,
    closed: &[TabState],
    open: Vec<TabState>,
    open_active: &str,
    reuse_duplicates: bool,
    saved_active: Option<&str>,
) -> (Vec<TabState>, String) {
    let mut active = tabs
        .first()
        .map(|tab| tab.id.clone())
        .unwrap_or_else(|| "main".to_owned());
    // Only the first open tab naming the active id claims
    // it; a duplicate id later in the list is a different
    // tab and must not steal the shown one.
    let mut active_claimed = false;
    for tab in open {
        // The startup hash often names a tab the session already
        // restored (reloading #/trending): reuse that tab instead
        // of showing the same destination twice. Only the
        // startup merge asks for this; a session restore must
        // keep duplicate tabs the user deliberately opened.
        let held = reuse_duplicates.then(|| {
            let matches = |held: &TabState| {
                held.destination == tab.destination && held.incognito == tab.incognito
            };
            tabs.iter()
                .find(|held| Some(held.id.as_str()) == saved_active && matches(held))
                .or_else(|| tabs.iter().find(|held| matches(held)))
        });
        if let Some(Some(held)) = held {
            if tab.id == open_active && !active_claimed {
                active = held.id.clone();
                active_claimed = true;
            }
            continue;
        }
        // A closed tab holding the same id counts as a
        // collision too: reopening it later must not
        // duplicate this tab's id in the strip.
        let id = if tabs.iter().chain(closed).any(|held| held.id == tab.id) {
            fresh_tab_id(&tabs, closed)
        } else {
            tab.id.clone()
        };
        if tab.id == open_active && !active_claimed {
            active = id.clone();
            active_claimed = true;
        }
        tabs.push(TabState { id, ..tab });
    }
    // Appending can scatter pinned tabs (the already-open
    // pinned ones land after restored unpinned ones); the
    // pinned block goes first again, relative order kept,
    // before the cap trim so pinned tabs survive it.
    tabs.sort_by_key(|tab| !tab.pinned);
    // Restored plus already-open can pass the cap even though
    // each side respected it: drop from the tail, never the
    // active tab.
    while tabs.len() > MAX_SESSION_TABS {
        let Some(index) = tabs.iter().rposition(|tab| tab.id != active) else {
            break;
        };
        tabs.remove(index);
    }
    (tabs, active)
}

/// The destination the `landingPage` setting opens at
/// startup, through the setting's own allowlist
/// ([`landing_page_route`]): a stale or hostile value (a
/// watch path, a traversal) falls back to Home instead of
/// becoming the startup destination.
fn landing_destination(setting: Option<&str>) -> Destination {
    Destination::Route(setting.and_then(landing_page_route).unwrap_or(Route::Home))
}

/// `loadLandingPage` startup: the saved tabs stay (unloaded in
/// the original; here destinations only), with the landing
/// page shown instead of the saved active one. Replacing the
/// strip with a lone landing tab would let the next session
/// save overwrite the saved session and lose every restored
/// tab.
fn landing_tabs(
    mut tabs: Vec<TabState>,
    closed: &[TabState],
    saved_active: &str,
    landing: Destination,
) -> (Vec<TabState>, String) {
    if let Some(held_id) = tabs
        .iter()
        .find(|tab| tab.destination == landing && !tab.incognito)
        .map(|tab| tab.id.clone())
    {
        return (tabs, held_id);
    }
    match open_tab(&mut tabs, closed, landing, false) {
        Some(id) => (tabs, id),
        // Full strip: show the saved active tab rather than
        // dropping a restored tab to make room.
        None => (tabs, saved_active.to_owned()),
    }
}

/// The tab a browser-history move out of an incognito tab
/// lands on: the normal tab already showing that destination,
/// else the first normal tab (which then takes the history
/// destination). `None` when only incognito tabs are open.
#[cfg(any(target_arch = "wasm32", test))]
fn history_return_tab(tabs: &[TabState], target: &Destination) -> Option<String> {
    tabs.iter()
        .find(|tab| !tab.incognito && &tab.destination == target)
        .or_else(|| tabs.iter().find(|tab| !tab.incognito))
        .map(|tab| tab.id.clone())
}

/// What startup does with the saved tab session, from the
/// `startupBehavior` setting (default `loadLastActiveTab`, like
/// `settingsDefaults.js`). The three restore behaviors all
/// restore every saved tab with its active tab shown (the
/// loaded/unloaded distinction has no renderer state here);
/// `loadLandingPage` restores the tabs but shows Home (see
/// [`landing_tabs`]) and `emptySession` clears the saved
/// session without restoring it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum StartupTabAction {
    Restore,
    Landing,
    Clear,
}

fn startup_tab_action(behavior: Option<&str>) -> StartupTabAction {
    match behavior {
        Some("loadLandingPage") => StartupTabAction::Landing,
        Some("emptySession") => StartupTabAction::Clear,
        _ => StartupTabAction::Restore,
    }
}

/// Whether a restored session may replace the startup
/// destination: only the empty-hash landing placeholder, never a
/// hash the window was explicitly opened with.
fn restore_replaces(initial: &Destination) -> bool {
    matches!(initial, Destination::Route(Route::Default))
}

/// Whether a shell-raised deletion review may replace the
/// one already pending: never while the user is deciding,
/// so the items under review cannot swap mid-choice. The
/// shell may raise it again after a dismiss.
fn accept_sync_deletion(
    current: &Option<SyncDeletionPrompt>,
    next: SyncDeletionPrompt,
) -> Option<SyncDeletionPrompt> {
    if current.is_some() {
        None
    } else {
        Some(next)
    }
}

/// The choice spelling the shell's `sync_deletion_resolve`
/// command takes, matching the legacy `on_action` payload.
fn sync_deletion_choice_name(choice: SyncDeletionChoice) -> &'static str {
    match choice {
        SyncDeletionChoice::Keep => "keep",
        SyncDeletionChoice::Delete => "delete",
        SyncDeletionChoice::Dismiss => "dismiss",
    }
}

/// A renderer action for one `app-menu` event id from the shell.
/// Window actions (new window, minimize, zoom, fullscreen,
/// devtools, close window) run in the shell and are never
/// emitted; ids with no renderer equivalent yet (inspect
/// element, GPU internals) map to `None` and are ignored,
/// not faked.
#[derive(Clone, Debug, PartialEq, Eq)]
enum MenuAction {
    Navigate(Destination),
    NewTab,
    NewIncognitoTab,
    CloseTab,
    NextTab,
    PreviousTab,
    ReopenClosedTab,
    HistoryBack,
    HistoryForward,
    Reload,
    RestoreSession,
}

fn menu_action(id: &str) -> Option<MenuAction> {
    let route = |route: Route| Some(MenuAction::Navigate(Destination::Route(route)));
    match id {
        "new-tab" => Some(MenuAction::NewTab),
        "new-incognito-tab" => Some(MenuAction::NewIncognitoTab),
        "close-tab" => Some(MenuAction::CloseTab),
        "next-tab" => Some(MenuAction::NextTab),
        "previous-tab" => Some(MenuAction::PreviousTab),
        "reopen-closed-tab" => Some(MenuAction::ReopenClosedTab),
        "navigate-home" => route(Route::Home),
        "navigate-subscriptions" => route(Route::Subscriptions),
        "navigate-channels" => route(Route::SubscribedChannels),
        "navigate-trending" => route(Route::Trending),
        "navigate-popular" => route(Route::Popular),
        "navigate-playlists" => route(Route::UserPlaylists),
        "navigate-history" => route(Route::History),
        "navigate-downloads" => Some(MenuAction::Navigate(Destination::Downloads)),
        // Preferences and the profile manager both live on the
        // settings screen in this shell.
        "preferences" | "profile-manager" => route(Route::RedirectRoot),
        "history-back" => Some(MenuAction::HistoryBack),
        "history-forward" => Some(MenuAction::HistoryForward),
        "reload-tab" => Some(MenuAction::Reload),
        "reopen-closed-window" => Some(MenuAction::RestoreSession),
        _ => None,
    }
}

/// A renderer action for one `context-menu` event payload from
/// the shell. Only the tab items are emitted (open link or
/// search selection in a new tab, plain or incognito); the
/// menu's window, download, and clipboard items run in the
/// shell. The payload's link title is not carried: tab labels
/// come from the destination, like every other tab. A route
/// that is not an in-app hash route this shell renders maps
/// to `None` and is ignored, not opened as a blank tab.
#[derive(Clone, Debug, PartialEq, Eq)]
enum ContextMenuAction {
    OpenTab {
        destination: Destination,
        incognito: bool,
    },
}

fn context_menu_action(payload: &Value) -> Option<ContextMenuAction> {
    if payload.get("action")?.as_str()? != "open-in-new-tab" {
        return None;
    }
    let route = payload.get("route")?.as_str()?;
    if !route.starts_with("#/") {
        return None;
    }
    let destination = destination_from_hash(route);
    if matches!(destination, Destination::Unknown(_)) {
        return None;
    }
    Some(ContextMenuAction::OpenTab {
        destination,
        incognito: payload
            .get("incognito")
            .and_then(Value::as_bool)
            .unwrap_or(false),
    })
}

/// Whether a built-in base theme is a light theme. `None`
/// for `system`, `dynamic`, custom themes, and unknown
/// names, which follow the system scheme instead.
#[cfg(any(target_arch = "wasm32", test))]
fn theme_is_light(theme: &str) -> Option<bool> {
    Some(match theme {
        "light"
        | "openTubeXLight"
        | "materialLight"
        | "pastelPink"
        | "catppuccinLatte"
        | "everforestLightHard"
        | "everforestLightMedium"
        | "everforestLightLow"
        | "gruvboxLight"
        | "solarizedLight"
        | "tokyoNightDay"
        | "rosePineDawn"
        | "kanagawaLotus"
        | "ayuLight" => true,
        "dark"
        | "black"
        | "openTubeXDark"
        | "materialDark"
        | "materialBlack"
        | "nordic"
        | "catppuccinFrappe"
        | "catppuccinMacchiato"
        | "catppuccinMocha"
        | "dracula"
        | "everforestDarkHard"
        | "everforestDarkMedium"
        | "everforestDarkLow"
        | "gruvboxDark"
        | "solarizedDark"
        | "tokyoNightNight"
        | "tokyoNightStorm"
        | "tokyoNightMoon"
        | "rosePine"
        | "rosePineMoon"
        | "kanagawaWave"
        | "kanagawaDragon"
        | "ayuDark"
        | "ayuMirage"
        | "oneDark"
        | "carbonfox" => false,
        _ => return None,
    })
}

/// The theme the renderer shows: the `baseTheme` setting,
/// resolving `system` through `systemLightTheme` /
/// `systemDarkTheme` and the OS scheme, plus whether it is
/// light. Defaults match Settings (`system`,
/// `openTubeXLight`, `openTubeXDark`).
#[cfg(any(target_arch = "wasm32", test))]
fn resolved_theme(data: &AppData, system_dark: bool) -> (String, bool) {
    let setting = |key: &str, fallback: &str| {
        data.setting(key)
            .and_then(Value::as_str)
            .filter(|value| !value.is_empty())
            .unwrap_or(fallback)
            .to_owned()
    };
    let base = setting("baseTheme", "system");
    let theme = if base == "system" {
        if system_dark {
            setting("systemDarkTheme", "openTubeXDark")
        } else {
            setting("systemLightTheme", "openTubeXLight")
        }
    } else {
        base
    };
    // Hot Pink was removed upstream; a saved selection (base
    // or system-dark pick) falls back to dark, never a class
    // with no stylesheet behind it.
    let theme = if theme == "hotPink" {
        "dark".to_owned()
    } else {
        theme
    };
    let light = theme_is_light(&theme).unwrap_or(!system_dark);
    (theme, light)
}

/// A strict `#rgb` / `#rrggbb` color as RGB channels. Anything
/// else (named colors, alpha suffixes, CSS fragments) is
/// rejected, so a stored custom theme can never inject CSS
/// through a color value.
#[cfg(any(target_arch = "wasm32", test))]
fn parse_hex_color(value: &str) -> Option<(u8, u8, u8)> {
    let hex = value.strip_prefix('#')?;
    if !matches!(hex.len(), 3 | 6) || !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    let channel = |text: &str| u8::from_str_radix(text, 16).ok();
    if hex.len() == 3 {
        let nibble = |index: usize| channel(&hex[index..index + 1]).map(|value| value * 17);
        Some((nibble(0)?, nibble(1)?, nibble(2)?))
    } else {
        Some((
            channel(&hex[0..2])?,
            channel(&hex[2..4])?,
            channel(&hex[4..6])?,
        ))
    }
}

/// Every `CUSTOM_THEME_COLORS` field in `src/customTheme.js`
/// with the CSS property the original renderer sets for it
/// and its `LEGACY_CUSTOM_THEME_COLOR_FALLBACKS` field, if
/// any. The shell emits all of them, like
/// `getThemeAppearance`, on top of the simplified renderer
/// tokens above.
#[cfg(any(target_arch = "wasm32", test))]
#[rustfmt::skip]
const CUSTOM_THEME_COLOR_PROPERTIES: [(&str, &str, Option<&str>); 59] = [
    ("primaryText", "--primary-text-color", None),
    ("secondaryText", "--secondary-text-color", None),
    ("tertiaryText", "--tertiary-text-color", None),
    ("border", "--border-color", Some("tertiaryText")),
    ("subtleSurface", "--subtle-surface-color", Some("tertiaryText")),
    ("title", "--title-color", None),
    ("selectionBackground", "--selection-background-color", Some("primary")),
    ("selectionText", "--selection-text-color", Some("textWithPrimary")),
    ("logoPrimary", "--logo-primary-color", None),
    ("logoSecondary", "--logo-secondary-color", None),
    ("logoTertiary", "--logo-tertiary-color", None),
    ("logoPressed", "--logo-pressed-color", Some("logoTertiary")),
    ("background", "--bg-color", None),
    ("cardBackground", "--card-bg-color", None),
    ("secondaryCardBackground", "--secondary-card-bg-color", None),
    ("watchedThumbnailOverlay", "--watched-thumbnail-overlay-color", None),
    ("thumbnailBadgeBackground", "--thumbnail-badge-bg-color", None),
    ("favoriteIcon", "--favorite-icon-color", None),
    ("error", "--red-500", None),
    ("scrollbar", "--scrollbar-color", None),
    ("scrollbarHover", "--scrollbar-color-hover", None),
    ("scrollbarActive", "--scrollbar-color-active", None),
    ("scrollbarTextHover", "--scrollbar-text-color-hover", None),
    ("dropdownHover", "--dropdown-item-hover-color", Some("scrollbarHover")),
    ("dropdownHoverText", "--dropdown-item-hover-text-color", Some("scrollbarTextHover")),
    ("sideNav", "--side-nav-color", None),
    ("sideNavHover", "--side-nav-hover-color", None),
    ("sideNavHoverText", "--side-nav-hover-text-color", None),
    ("sideNavActive", "--side-nav-active-color", None),
    ("sideNavActiveText", "--side-nav-active-text-color", None),
    ("headerHover", "--header-button-hover-color", Some("sideNavHover")),
    ("headerHoverText", "--header-button-hover-text-color", Some("sideNavHoverText")),
    ("headerPressed", "--header-button-pressed-color", Some("tertiaryText")),
    ("headerPressedText", "--header-button-pressed-text-color", Some("sideNavActiveText")),
    ("coloredHeaderHover", "--colored-header-button-hover-color", Some("primaryHover")),
    ("coloredHeaderHoverText", "--colored-header-button-hover-text-color", Some("textWithPrimary")),
    ("coloredHeaderPressed", "--colored-header-button-pressed-color", Some("primaryActive")),
    ("coloredHeaderPressedText", "--colored-header-button-pressed-text-color", Some("textWithPrimary")),
    ("searchBar", "--search-bar-color", None),
    ("settingsSearchBar", "--settings-search-bar-color", None),
    ("instanceMenu", "--instance-menu-color", None),
    ("primaryInput", "--primary-input-color", None),
    ("primaryShadow", "--primary-shadow-color", None),
    ("primary", "--primary-color", None),
    ("primaryHover", "--primary-color-hover", None),
    ("primaryActive", "--primary-color-active", None),
    ("textWithPrimary", "--text-with-main-color", None),
    ("accent", "--accent-color", None),
    ("accentHover", "--accent-color-hover", None),
    ("accentActive", "--accent-color-active", None),
    ("accentLight", "--accent-color-light", None),
    ("accentVisited", "--accent-color-visited", None),
    ("textWithAccent", "--text-with-accent-color", None),
    ("link", "--link-color", None),
    ("linkVisited", "--link-visited-color", None),
    ("destructive", "--destructive-color", None),
    ("destructiveHover", "--destructive-hover-color", None),
    ("destructiveActive", "--destructive-active-color", None),
    ("destructiveText", "--destructive-text-color", None),
];

/// `CUSTOM_THEME_BLURS` in `src/customTheme.js`: the color
/// field whose alpha gates the blur, and its property.
#[cfg(any(target_arch = "wasm32", test))]
const CUSTOM_THEME_BLUR_PROPERTIES: [(&str, &str); 6] = [
    ("cardBackground", "--card-bg-blur"),
    ("secondaryCardBackground", "--secondary-card-blur"),
    ("searchBar", "--search-bar-blur"),
    ("settingsSearchBar", "--settings-search-bar-blur"),
    ("primaryInput", "--primary-input-blur"),
    ("thumbnailBadgeBackground", "--thumbnail-badge-blur"),
];

/// A strict `#rrggbb` / `#rrggbbaa` color, the
/// `HEX_COLOR_PATTERN` of `src/customTheme.js`, as RGBA
/// channels. Anything else is rejected, so a stored custom
/// theme can never inject CSS through a color value.
#[cfg(any(target_arch = "wasm32", test))]
fn parse_hex_color_alpha(value: &str) -> Option<(u8, u8, u8, u8)> {
    let hex = value.strip_prefix('#')?;
    if !matches!(hex.len(), 6 | 8) || !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    let channel = |index: usize| u8::from_str_radix(&hex[index..index + 2], 16).ok();
    Some((
        channel(0)?,
        channel(2)?,
        channel(4)?,
        if hex.len() == 8 { channel(6)? } else { 255 },
    ))
}

/// An RGBA color rewritten from its parsed channels: plain
/// hex when opaque, `rgba()` when the stored alpha shows.
#[cfg(any(target_arch = "wasm32", test))]
fn css_hex_color((red, green, blue, alpha): (u8, u8, u8, u8)) -> String {
    if alpha == 255 {
        format!("#{red:02x}{green:02x}{blue:02x}")
    } else {
        let alpha = format!("{:.3}", f64::from(alpha) / 255.0);
        let alpha = alpha.trim_end_matches('0').trim_end_matches('.');
        format!("rgba({red}, {green}, {blue}, {alpha})")
    }
}

/// The custom palette for a resolved `custom:<id>` theme: the
/// colors from the `customThemes` setting (the array itself,
/// or its JSON spelling, as in
/// `screens::misc::custom_theme_seed`), as inline custom
/// properties over the built-in light/dark palette, plus
/// whether the theme is light: its stored `isDark` when it
/// carries one (the editor's Dark Theme toggle, which
/// `getThemeAppearance` reads as `data-custom-theme`), else
/// the background luminance `upsert_custom_theme` stores as
/// `isDark`. Background and accent are required; the other
/// `src/customTheme.js` fields that map onto a renderer token
/// (text, surfaces, border, error, shadow) apply only when
/// present and valid, so a missing or broken field keeps the
/// built-in palette value for that token. `None` for a
/// non-custom theme, a missing id, or a missing/invalid
/// background or accent, so the caller falls back to the
/// built-in palette instead of painting a broken theme.
#[cfg(any(target_arch = "wasm32", test))]
fn custom_theme_palette(
    custom_themes: Option<&Value>,
    theme: &str,
) -> Option<(bool, Vec<(&'static str, String)>)> {
    let id = theme.strip_prefix("custom:").filter(|id| !id.is_empty())?;
    let doc = match custom_themes? {
        Value::String(raw) => serde_json::from_str(raw).ok()?,
        other => other.clone(),
    };
    let theme = doc
        .as_array()?
        .iter()
        .find(|item| item.get("id").and_then(Value::as_str) == Some(id))?;
    let colors = theme.get("colors")?;
    let blurs = theme.get("blurs");
    let color = |key: &str| {
        colors
            .get(key)
            .and_then(Value::as_str)
            .and_then(parse_hex_color)
    };
    let background = color("background")?;
    // The editor seed falls back from accent to primary; the
    // same fallback here keeps imported themes painting, and
    // the hover shade follows whichever field supplied it.
    let (accent, accent_hover) = match color("accent") {
        Some(accent) => (accent, color("accentHover").unwrap_or(accent)),
        None => {
            let primary = color("primary")?;
            (primary, color("primaryHover").unwrap_or(primary))
        }
    };
    let luminance = 0.2126 * f64::from(background.0)
        + 0.7152 * f64::from(background.1)
        + 0.0722 * f64::from(background.2);
    // A synced or imported theme can carry an `isDark` that
    // disagrees with its background; the toggle wins, as in
    // the original renderer, or its light/dark base palette
    // and `color-scheme` paint against the author's choice.
    let light = theme
        .get("isDark")
        .and_then(Value::as_bool)
        .map_or(luminance >= 128.0, |is_dark| !is_dark);
    let hex = |(red, green, blue): (u8, u8, u8)| format!("#{red:02x}{green:02x}{blue:02x}");
    let mut properties = vec![
        (
            "color-scheme",
            if light { "light" } else { "dark" }.to_owned(),
        ),
        ("--bg", hex(background)),
        ("--accent", hex(accent)),
        ("--accent-hover", hex(accent_hover)),
        (
            "--accent-soft",
            format!(
                "rgba({}, {}, {}, {})",
                accent.0,
                accent.1,
                accent.2,
                if light { "0.1" } else { "0.16" }
            ),
        ),
    ];
    // Optional fields, named as in `CUSTOM_THEME_COLORS` in
    // `src/customTheme.js`. Each applies only when it parses
    // as a strict hex color; otherwise the token keeps the
    // built-in palette value `apply_theme` already set.
    // `border` keeps the legacy fallback to `tertiaryText`
    // that `normalizeCustomTheme` applies.
    for (token, field) in [
        ("--text", "primaryText"),
        ("--text-muted", "secondaryText"),
        ("--bg-raised", "cardBackground"),
        ("--bg-hover", "sideNavHover"),
        ("--bg-input", "searchBar"),
        ("--error", "error"),
    ] {
        if let Some(value) = color(field) {
            properties.push((token, hex(value)));
        }
    }
    if let Some(value) = color("border").or_else(|| color("tertiaryText")) {
        properties.push(("--border", hex(value)));
    }
    // `primaryShadow` is a color, not a full shadow; keep the
    // built-in geometry and alpha, recolored from its channels.
    if let Some((red, green, blue)) = color("primaryShadow") {
        properties.push((
            "--shadow",
            format!(
                "0 8px 24px rgba({red}, {green}, {blue}, {})",
                if light { "0.14" } else { "0.45" }
            ),
        ));
    }
    // Every remaining `CUSTOM_THEME_COLORS` field under its
    // original property name, alpha included, like
    // `getThemeAppearance` in `src/renderer/helpers/customTheme.js`.
    // A field applies only when it parses as strict
    // `#rrggbb`/`#rrggbbaa`; a missing or broken one takes its
    // legacy fallback field, and the three colors
    // `normalizeCustomTheme` derives (watched overlay, badge,
    // scrollbar pressed) derive the same way. Anything still
    // unresolved emits nothing, so no token paints a guess.
    let rgba = |key: &str| {
        colors
            .get(key)
            .and_then(Value::as_str)
            .and_then(parse_hex_color_alpha)
    };
    let resolved = |field: &str, fallback: Option<&str>| {
        rgba(field)
            .or_else(|| fallback.and_then(rgba))
            .or_else(|| match field {
                "watchedThumbnailOverlay" => {
                    rgba("background").map(|(red, green, blue, _)| (red, green, blue, 0xb3))
                }
                "thumbnailBadgeBackground" => {
                    rgba("cardBackground").map(|(red, green, blue, alpha)| {
                        (red, green, blue, (f64::from(alpha) * 0.85).round() as u8)
                    })
                }
                "scrollbarActive" => rgba("scrollbarHover").map(|(red, green, blue, alpha)| {
                    let hover_alpha = f64::from(alpha) / 255.0;
                    let mixed_alpha = hover_alpha * 0.8 + 0.2;
                    let mix = |channel: u8| {
                        ((f64::from(channel) * hover_alpha * 0.8 + 255.0 * 0.2) / mixed_alpha)
                            .round() as u8
                    };
                    (
                        mix(red),
                        mix(green),
                        mix(blue),
                        (mixed_alpha * 255.0).round() as u8,
                    )
                }),
                _ => None,
            })
    };
    for (field, property, fallback) in CUSTOM_THEME_COLOR_PROPERTIES {
        if let Some(value) = resolved(field, fallback) {
            properties.push((property, css_hex_color(value)));
        }
    }
    // `hexColorToRgbComponents(colors.accent)`, as the
    // original renderer sets it beside the color properties.
    properties.push((
        "--accent-color-rgb",
        format!("{} {} {}", accent.0, accent.1, accent.2),
    ));
    // `CUSTOM_THEME_BLURS` through `customThemeBackdropBlur`:
    // a blur only shows over a translucent color, strengths
    // clamp to the 0..=40 `normalizeCustomTheme` keeps, and
    // a missing badge blur derives from the card blur when
    // the card itself is translucent.
    let blur_strength = |field: &str| {
        blurs
            .and_then(|blurs| blurs.get(field))
            .and_then(Value::as_f64)
            .filter(|value| value.is_finite())
            .map(|value| value.round().clamp(0.0, 40.0))
    };
    for (field, property) in CUSTOM_THEME_BLUR_PROPERTIES {
        let strength = blur_strength(field).unwrap_or_else(|| {
            if field == "thumbnailBadgeBackground"
                && rgba("cardBackground").is_some_and(|(_, _, _, alpha)| alpha < 255)
            {
                blur_strength("cardBackground").unwrap_or(0.0)
            } else {
                0.0
            }
        });
        let translucent = resolved(field, None).is_some_and(|(_, _, _, alpha)| alpha < 255);
        properties.push((
            property,
            if translucent && strength > 0.0 {
                format!("blur({strength:.0}px)")
            } else {
                "none".to_owned()
            },
        ));
    }
    Some((light, properties))
}

/// Inline palette for a built-in theme. Every palette names
/// the same tokens: a token left out keeps the `styles.css`
/// value, which follows the OS scheme, so a black theme on a
/// light OS painted near-black text (`--text: #1a1a1a`) on a
/// black background.
#[cfg(any(target_arch = "wasm32", test))]
fn builtin_palette(light: bool, black: bool) -> &'static [(&'static str, &'static str)] {
    if light {
        &[
            ("color-scheme", "light"),
            ("--bg", "#f6f5f4"),
            ("--bg-raised", "#fff"),
            ("--bg-hover", "#ebe8e6"),
            ("--bg-input", "#ebe8e6"),
            ("--text", "#1a1a1a"),
            ("--text-muted", "#4f4f4f"),
            ("--border", "rgba(26, 26, 26, 0.12)"),
            ("--accent", "#f34132"),
            ("--accent-hover", "#d9362a"),
            ("--accent-soft", "rgba(243, 65, 50, 0.12)"),
            ("--error", "#d9362a"),
            ("--shadow", "0 8px 24px rgba(0, 0, 0, 0.14)"),
            ("--shadow-card", "0 1px 3px rgba(26, 26, 26, 0.08)"),
        ]
    } else if black {
        &[
            ("color-scheme", "dark"),
            ("--bg", "#000"),
            ("--bg-raised", "#0a0a0a"),
            ("--bg-hover", "#1a1a1a"),
            ("--bg-input", "#000"),
            ("--text", "#f2f2f2"),
            ("--text-muted", "#a3a3a3"),
            ("--border", "rgba(255, 255, 255, 0.12)"),
            ("--accent", "#e62117"),
            ("--accent-hover", "#c81e15"),
            ("--accent-soft", "rgba(230, 33, 23, 0.16)"),
            ("--error", "#ff6b61"),
            ("--shadow", "0 8px 24px rgba(0, 0, 0, 0.45)"),
            ("--shadow-card", "0 1px 3px rgba(0, 0, 0, 0.4)"),
        ]
    } else {
        &[
            ("color-scheme", "dark"),
            ("--bg", "#111"),
            ("--bg-raised", "#1a1a1a"),
            ("--bg-hover", "#262626"),
            ("--bg-input", "#1e1e1e"),
            ("--text", "#f2f2f2"),
            ("--text-muted", "#a3a3a3"),
            ("--border", "rgba(255, 255, 255, 0.12)"),
            ("--accent", "#f34132"),
            ("--accent-hover", "#d9362a"),
            ("--accent-soft", "rgba(243, 65, 50, 0.18)"),
            ("--error", "#ff6b61"),
            ("--shadow", "0 8px 24px rgba(0, 0, 0, 0.45)"),
            ("--shadow-card", "0 1px 3px rgba(0, 0, 0, 0.4)"),
        ]
    }
}

/// Applies the resolved theme to the document root: the
/// `data-theme` / `data-main-color` / `data-sec-color`
/// attributes and the light, dark, or black palette from
/// `styles.css` as inline custom properties, so a Settings
/// change (or an import) repaints at once instead of waiting
/// for the OS scheme. Named themes share their light/dark
/// palette until their own tokens land in `styles.css`; a
/// `custom:<id>` theme overlays its stored colors on the
/// palette its luminance selects, and a missing
/// or broken custom theme keeps the built-in palette.
fn apply_theme(data: &AppData) {
    #[cfg(target_arch = "wasm32")]
    {
        use wasm_bindgen::JsValue;
        let Some(window) = leptos::web_sys::window().map(JsValue::from) else {
            return;
        };
        let system_dark = promise::call(
            &window,
            "matchMedia",
            &[JsValue::from_str("(prefers-color-scheme: dark)")],
        )
        .ok()
        .and_then(|query| promise::get(&query, "matches"))
        .and_then(|matches| matches.as_bool())
        .unwrap_or(true);
        let (theme, light) = resolved_theme(data, system_dark);
        let Some(root) = promise::get(&window, "document")
            .and_then(|document| promise::get(&document, "documentElement"))
        else {
            return;
        };
        let setting = |key: &str| {
            data.setting(key)
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned()
        };
        for (name, value) in [
            ("data-theme", theme.as_str()),
            ("data-main-color", &setting("mainColor")),
            ("data-sec-color", &setting("secColor")),
        ] {
            let _ = promise::call(
                &root,
                "setAttribute",
                &[JsValue::from_str(name), JsValue::from_str(value)],
            );
        }
        let Some(style) = promise::get(&root, "style") else {
            return;
        };
        // Clear every custom-theme property first, like
        // `applyThemeToDocument`, so switching back to a
        // built-in theme (whose palette does not name them,
        // and the black palette skips some simplified tokens)
        // never leaves the old custom colors painting.
        for property in CUSTOM_THEME_COLOR_PROPERTIES
            .iter()
            .map(|(_, property, _)| *property)
            .chain(
                CUSTOM_THEME_BLUR_PROPERTIES
                    .iter()
                    .map(|(_, property)| *property),
            )
            .chain([
                "--accent-color-rgb",
                "--text",
                "--text-muted",
                "--border",
                "--error",
                "--shadow",
            ])
        {
            let _ = promise::call(&style, "removeProperty", &[JsValue::from_str(property)]);
        }
        let custom = custom_theme_palette(data.setting("customThemes"), &theme);
        let light = custom.as_ref().map_or(light, |(light, _)| *light);
        let black = matches!(theme.as_str(), "black" | "materialBlack");
        let palette = builtin_palette(light, black);
        for (name, value) in palette {
            let _ = promise::call(
                &style,
                "setProperty",
                &[JsValue::from_str(name), JsValue::from_str(value)],
            );
        }
        if let Some((_, properties)) = &custom {
            for (name, value) in properties {
                let _ = promise::call(
                    &style,
                    "setProperty",
                    &[JsValue::from_str(name), JsValue::from_str(value)],
                );
            }
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _ = data;
}

/// Points the document at the active locale: `lang` on the
/// root (screen readers and hyphenation follow it) and `dir`
/// on root and body, like the `watch(locale)` in
/// `src/renderer/App.vue`. Called with the code of the locale
/// actually applied, so a failed fetch that fell back to
/// English also resets direction instead of leaving RTL
/// chrome around English labels.
fn apply_locale_document(code: &str) {
    #[cfg(target_arch = "wasm32")]
    {
        use wasm_bindgen::JsValue;
        let Some(window) = leptos::web_sys::window().map(JsValue::from) else {
            return;
        };
        let Some(document) = promise::get(&window, "document") else {
            return;
        };
        let direction = crate::i18n::locale_direction(code);
        if let Some(root) = promise::get(&document, "documentElement") {
            for (name, value) in [("lang", code), ("dir", direction)] {
                let _ = promise::call(
                    &root,
                    "setAttribute",
                    &[JsValue::from_str(name), JsValue::from_str(value)],
                );
            }
        }
        if let Some(body) = promise::get(&document, "body") {
            let _ = promise::call(
                &body,
                "setAttribute",
                &[JsValue::from_str("dir"), JsValue::from_str(direction)],
            );
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _ = code;
}

/// The pairing outcome the plain web can honestly report:
/// the exchange runs in the Tauri shell, so a web request
/// ends in this error in the shell-owned [`PairingState`]
/// instead of pending forever, and no invoke is attempted.
fn pairing_unavailable(_action: &PairingAction) -> PairingState {
    PairingState::Error(
        "Pairing needs the Tauri shell; the web build cannot pair devices.".to_owned(),
    )
}

/// Which pairing request is current: a new request bumps the
/// generation, so a late reply or poll from the previous one
/// is dropped instead of overwriting the newer state.
static PAIRING_GENERATION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

fn pairing_generation_current(generation: u64) -> bool {
    PAIRING_GENERATION.load(std::sync::atomic::Ordering::Relaxed) == generation
}

/// How often a used invite asks the shell whether the other
/// device approved, and how many asks before giving up
/// (about five minutes at this interval).
const PAIRING_POLL_SECS: f64 = 5.0;
const PAIRING_POLL_ATTEMPTS: u32 = 60;

/// Fills the approver fields of an approving `Use`
/// (`invite: false`) from the sync settings this device
/// already holds: Settings leaves them `None`, and the
/// shell needs them to seal the transfer for the device
/// being approved. A setting with no non-empty value stays
/// `None` and the shell rejects an incomplete approver
/// honestly instead of the renderer guessing. Any other
/// request has its approver fields cleared, so this
/// device's account secrets never ride a create or an
/// invite. The filled values are never logged.
fn fill_pairing_approver(data: &AppData, action: &mut PairingAction) {
    let PairingAction::Use {
        invite,
        account_id,
        account_token,
        privacy_key,
        privacy_salt,
        username,
        ..
    } = action
    else {
        return;
    };
    let setting = |key: &str| {
        data.setting(key)
            .and_then(Value::as_str)
            .filter(|value| !value.is_empty())
            .map(str::to_owned)
    };
    let approving = !*invite;
    *account_id = approving
        .then(|| setting("syncServerTokenAccountId"))
        .flatten();
    *account_token = approving.then(|| setting("syncServerToken")).flatten();
    *privacy_key = approving.then(|| setting("syncServerPrivacyKey")).flatten();
    *privacy_salt = approving
        .then(|| setting("syncServerPrivacySalt"))
        .flatten();
    *username = approving.then(|| setting("syncServerUsername")).flatten();
}

/// The shell's `pairing_action` arguments for one request,
/// camelCase keys per Tauri's command macro; the side the
/// request does not carry stays null. The approver fields
/// (`accountToken`, `privacyKey`, `privacySalt`, `username`,
/// and `accountId` on `Use`) go out only on an approving
/// `Use`; stray values on an invite are dropped here,
/// never sent.
fn pairing_action_args(action: &PairingAction) -> Value {
    match action {
        PairingAction::Create {
            device_name,
            origin,
            account_id,
            device_id,
        } => json!({
            "action": "createPairingCode",
            "deviceName": device_name,
            "code": Value::Null,
            "origin": origin,
            "invite": false,
            "accountId": account_id,
            "deviceId": device_id,
            "accountToken": Value::Null,
            "privacyKey": Value::Null,
            "privacySalt": Value::Null,
            "username": Value::Null,
        }),
        PairingAction::Receive {
            device_name,
            origin,
            device_id,
        } => json!({
            "action": "createReceiverPairingCode",
            "deviceName": device_name,
            "code": Value::Null,
            "origin": origin,
            "invite": false,
            "accountId": Value::Null,
            "deviceId": device_id,
            "accountToken": Value::Null,
            "privacyKey": Value::Null,
            "privacySalt": Value::Null,
            "username": Value::Null,
        }),
        PairingAction::ConfirmReceiver { origin } | PairingAction::CancelReceiver { origin } => {
            json!({
                "action": if matches!(action, PairingAction::ConfirmReceiver { .. }) {
                    "confirmReceiverPairing"
                } else {
                    "cancelReceiverPairing"
                },
                "deviceName": "",
                "code": Value::Null,
                "origin": origin,
                "invite": false,
                "accountId": Value::Null,
                "deviceId": Value::Null,
                "accountToken": Value::Null,
                "privacyKey": Value::Null,
                "privacySalt": Value::Null,
                "username": Value::Null,
            })
        }
        PairingAction::Use {
            code,
            origin,
            invite,
            device_name,
            device_id,
            account_id,
            account_token,
            privacy_key,
            privacy_salt,
            username,
        } => {
            let approving = !*invite;
            json!({
                "action": "usePairingCode",
                "deviceName": device_name,
                "code": code,
                "origin": origin,
                "invite": invite,
                "accountId": approving.then(|| account_id.clone()).flatten(),
                "deviceId": device_id,
                "accountToken": approving.then(|| account_token.clone()).flatten(),
                "privacyKey": approving.then(|| privacy_key.clone()).flatten(),
                "privacySalt": approving.then(|| privacy_salt.clone()).flatten(),
                "username": approving.then(|| username.clone()).flatten(),
            })
        }
    }
}

/// One non-empty string field of a shell pairing reply. The
/// error names no value: replies carry codes and secrets.
fn pairing_reply_str<'a>(reply: &'a Value, key: &str) -> Result<&'a str, String> {
    reply
        .get(key)
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| "The shell returned an unexpected pairing reply.".to_owned())
}

/// A `pairing_action` reply as the state Settings renders:
/// the created code, or the approval this device just
/// gave. `approving` marks an approving `Use`
/// (`invite: false`), the only request an `approved` reply
/// may answer, and the only request a `created` reply may
/// not answer: an approver seals a transfer, it never mints
/// a code to show. The screen's reply parser validates both
/// shapes; a paired or waiting reply here carries no
/// transfer to save, so it is an error, never a faked
/// pairing.
fn pairing_action_state(reply: &Value, approving: bool) -> Result<PairingState, String> {
    match pairing_state_from_reply(reply) {
        Ok(state @ PairingState::Created { .. }) if !approving => Ok(state),
        Ok(state @ PairingState::Approved { .. }) if approving => Ok(state),
        // A cancelled receiver flow lands back at idle.
        Ok(state @ PairingState::Idle) if !approving => Ok(state),
        Ok(_) => Err("The shell returned an unexpected pairing reply.".to_owned()),
        Err(message) => Err(message),
    }
}

/// What one `pairing_status` reply means: keep waiting,
/// the invited device registered and its request awaits
/// the user's confirmation, or the transfer landed and
/// these sync settings are saved through the same
/// settings data `on_change` writes. `Confirm`'s code
/// carries the pairing secret; `Debug` redacts it.
#[derive(PartialEq, Eq)]
enum PairingStatus {
    Waiting,
    /// A receiver-QR transfer verified in the shell;
    /// the user must confirm the comparison code
    /// before anything is saved.
    Verify {
        comparison_code: String,
        origin: String,
    },
    Confirm {
        code: String,
        comparison_code: String,
        recipient_device_name: String,
        origin: String,
    },
    Paired {
        origin: String,
        settings: Vec<(&'static str, String)>,
    },
}

impl std::fmt::Debug for PairingStatus {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Waiting => formatter.write_str("Waiting"),
            Self::Verify {
                comparison_code,
                origin,
            } => formatter
                .debug_struct("Verify")
                .field("comparison_code", comparison_code)
                .field("origin", origin)
                .finish(),
            Self::Confirm {
                comparison_code,
                recipient_device_name,
                origin,
                ..
            } => formatter
                .debug_struct("Confirm")
                .field("code", &"[redacted]")
                .field("comparison_code", comparison_code)
                .field("recipient_device_name", recipient_device_name)
                .field("origin", origin)
                .finish(),
            Self::Paired { origin, settings } => formatter
                .debug_struct("Paired")
                .field("origin", origin)
                .field(
                    "settings",
                    &settings.iter().map(|(key, _)| *key).collect::<Vec<_>>(),
                )
                .finish(),
        }
    }
}

/// One transfer field in the shape the core validators
/// accept (mirrored caps/charsets; the web crate does not
/// depend on core): bounded, no whitespace or controls, and
/// only `allowed` bytes. The error names no value.
fn pairing_transfer_field(
    reply: &Value,
    key: &str,
    max: usize,
    allowed: impl Fn(u8) -> bool,
) -> Result<String, String> {
    let value = pairing_reply_str(reply, key)?;
    if value.len() > max || !value.bytes().all(allowed) {
        return Err("The shell returned an unexpected pairing reply.".to_owned());
    }
    Ok(value.to_owned())
}

/// What one `pairing_status` reply means for the invite
/// this device used, whose `expected_origin` came from the
/// code the user entered: a waiting or paired reply for any
/// other origin is not this flow's outcome and saves
/// nothing. Paired fields are validated before they reach
/// the settings store, so a malformed reply cannot park an
/// unbounded or control-bearing token, key, or device name
/// there.
fn pairing_status_outcome(reply: &Value, expected_origin: &str) -> Result<PairingStatus, String> {
    let unexpected = || "The shell returned an unexpected pairing reply.".to_owned();
    if pairing_reply_str(reply, "origin")? != expected_origin {
        return Err(unexpected());
    }
    match reply.get("state").and_then(Value::as_str) {
        Some("waiting") => Ok(PairingStatus::Waiting),
        Some("verify") => {
            let comparison_code = pairing_reply_str(reply, "comparisonCode")?;
            if comparison_code.len() != 6
                || !comparison_code.bytes().all(|byte| byte.is_ascii_digit())
            {
                return Err(unexpected());
            }
            Ok(PairingStatus::Verify {
                comparison_code: comparison_code.to_owned(),
                origin: expected_origin.to_owned(),
            })
        }
        Some("confirm") => {
            // The invited device registered: its request
            // code (secret-bearing, held only to send back
            // on approval), the comparison code the user
            // checks, and its name, all bounded as in the
            // paired arm before they reach the panel.
            let code = pairing_transfer_field(reply, "code", 4096, |byte| {
                byte.is_ascii_alphanumeric() || matches!(byte, b':' | b'_' | b'-')
            })?;
            let comparison_code = pairing_reply_str(reply, "comparisonCode")?;
            if comparison_code.len() != 6
                || !comparison_code.bytes().all(|byte| byte.is_ascii_digit())
            {
                return Err(unexpected());
            }
            let recipient_device_name = reply
                .get("recipientDeviceName")
                .and_then(Value::as_str)
                .filter(|name| {
                    !name.is_empty() && name.len() <= 240 && !name.chars().any(char::is_control)
                })
                .ok_or_else(unexpected)?;
            Ok(PairingStatus::Confirm {
                code,
                comparison_code: comparison_code.to_owned(),
                recipient_device_name: recipient_device_name.to_owned(),
                origin: expected_origin.to_owned(),
            })
        }
        Some("paired") => {
            let transfer = reply.get("transfer").ok_or_else(unexpected)?;
            // The verification code proves the transfer is the
            // one this device asked for; it must be the
            // six-digit shape and is never stored or logged.
            let code = pairing_reply_str(transfer, "verificationCode")?;
            if code.len() != 6 || !code.bytes().all(|byte| byte.is_ascii_digit()) {
                return Err(unexpected());
            }
            let username = pairing_reply_str(transfer, "username")?;
            if username.len() > 512
                || username.trim() != username
                || username.chars().any(char::is_control)
            {
                return Err(unexpected());
            }
            // A device may honestly have no name yet; the
            // field must still be a bounded, control-free
            // string (core caps names at 240 bytes).
            let device_name = reply
                .get("recipientDeviceName")
                .and_then(Value::as_str)
                .filter(|name| name.len() <= 240 && !name.chars().any(char::is_control))
                .ok_or_else(unexpected)?;
            Ok(PairingStatus::Paired {
                origin: expected_origin.to_owned(),
                settings: vec![
                    ("syncServerUrl", expected_origin.to_owned()),
                    ("syncServerUsername", username.to_owned()),
                    (
                        "syncServerToken",
                        pairing_transfer_field(transfer, "token", 4096, |byte| {
                            byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'.' | b'-')
                        })?,
                    ),
                    (
                        "syncServerPrivacyKey",
                        pairing_transfer_field(transfer, "key", 64, |byte| {
                            byte.is_ascii_alphanumeric() || matches!(byte, b'+' | b'/' | b'=')
                        })?,
                    ),
                    (
                        "syncServerPrivacySalt",
                        pairing_transfer_field(transfer, "salt", 64, |byte| {
                            byte.is_ascii_alphanumeric() || matches!(byte, b'+' | b'/' | b'=')
                        })?,
                    ),
                    (
                        "syncServerDeviceId",
                        pairing_transfer_field(reply, "recipientDeviceId", 128, |byte| {
                            byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-')
                        })?,
                    ),
                    ("syncServerDeviceName", device_name.to_owned()),
                ],
            })
        }
        _ => Err(unexpected()),
    }
}

/// Consecutive shell errors one poll tolerates before
/// surfacing the failure: the shell restores its recipient
/// flow after a failed status check, so a transient network
/// error is worth a few retries, while a terminal refusal
/// (request changed, unverifiable transfer) still surfaces
/// within a few intervals instead of at the poll timeout.
const PAIRING_POLL_ERROR_RETRIES: u32 = 3;

/// The poll budget after one shell error, or `None` when
/// the error must surface: retries and attempts both run
/// down, so error retries never extend the overall wait.
fn pairing_poll_after_error(attempts_left: u32, retries_left: u32) -> Option<(u32, u32)> {
    (attempts_left > 1 && retries_left > 0).then(|| (attempts_left - 1, retries_left - 1))
}

/// Runs one pairing request: pending at once, the shell's
/// `pairing_action` in the Tauri shell, the honest
/// unavailable error on the plain web. A used invite then
/// polls for the approval, and a created invite polls
/// for the invited device to register (the source
/// `pollInvite`), landing as a confirm step.
fn start_pairing(
    mut action: PairingAction,
    data: RwSignal<AppData>,
    pairing_state: RwSignal<PairingState>,
) {
    let generation = PAIRING_GENERATION.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
    if !in_tauri_shell() {
        pairing_state.set(pairing_unavailable(&action));
        return;
    }
    pairing_state.set(PairingState::pending(&action));
    let poll_after = matches!(
        &action,
        PairingAction::Create { .. }
            | PairingAction::Receive { .. }
            | PairingAction::Use { invite: true, .. }
    );
    // The origin the invite named; poll replies for any
    // other origin are not this flow's outcome.
    let poll_origin = match &action {
        PairingAction::Use { origin, .. }
        | PairingAction::Create { origin, .. }
        | PairingAction::Receive { origin, .. }
        | PairingAction::ConfirmReceiver { origin }
        | PairingAction::CancelReceiver { origin } => origin.clone(),
    };
    // A receiver confirm answers with the paired reply
    // and its transfer, saved like a polled pairing.
    let confirming = matches!(&action, PairingAction::ConfirmReceiver { .. });
    // An approving `Use` sends this device's sync account
    // for the shell to seal; every other request sends
    // nulls. Filled at send time, in the shell only, and
    // never logged.
    fill_pairing_approver(&data.get_untracked(), &mut action);
    let approving = matches!(&action, PairingAction::Use { invite: false, .. });
    invoke_shell(
        "pairing_action",
        pairing_action_args(&action),
        Box::new(move |reply| {
            if !pairing_generation_current(generation) {
                return;
            }
            match reply {
                Ok(reply) if confirming => match pairing_status_outcome(&reply, &poll_origin) {
                    Ok(PairingStatus::Paired { origin, settings }) => {
                        data.update(|data| {
                            for (key, value) in settings {
                                data.settings.insert(key.to_owned(), json!(value));
                            }
                        });
                        pairing_state.set(PairingState::Paired { origin });
                    }
                    Ok(_) => pairing_state.set(PairingState::Error(
                        "The shell returned an unexpected pairing reply.".to_owned(),
                    )),
                    Err(message) => pairing_state.set(PairingState::Error(message)),
                },
                Ok(reply) => match pairing_action_state(&reply, approving) {
                    Ok(state) => {
                        pairing_state.set(state);
                        if poll_after {
                            poll_pairing_status(
                                data,
                                pairing_state,
                                generation,
                                poll_origin,
                                PAIRING_POLL_ATTEMPTS,
                                PAIRING_POLL_ERROR_RETRIES,
                            );
                        }
                    }
                    Err(message) => pairing_state.set(PairingState::Error(message)),
                },
                Err(message) => pairing_state.set(PairingState::Error(message)),
            }
        }),
    );
}

/// Asks the shell for the used invite's outcome until it
/// pairs, fails, or the attempts run out. Off wasm
/// `after_secs` never fires, so nothing polls there.
fn poll_pairing_status(
    data: RwSignal<AppData>,
    pairing_state: RwSignal<PairingState>,
    generation: u64,
    expected_origin: String,
    attempts_left: u32,
    retries_left: u32,
) {
    if attempts_left == 0 {
        if pairing_generation_current(generation) {
            pairing_state.set(PairingState::Error(
                "Pairing timed out waiting for the other device. Try again.".to_owned(),
            ));
        }
        return;
    }
    after_secs(
        PAIRING_POLL_SECS,
        Box::new(move || {
            if !pairing_generation_current(generation) {
                return;
            }
            invoke_shell(
                "pairing_status",
                json!({}),
                Box::new(move |reply| {
                    if !pairing_generation_current(generation) {
                        return;
                    }
                    match reply {
                        Ok(reply) => match pairing_status_outcome(&reply, &expected_origin) {
                            // A waiting reply proves the shell
                            // flow is alive, so the transient
                            // error budget starts over.
                            Ok(PairingStatus::Waiting) => poll_pairing_status(
                                data,
                                pairing_state,
                                generation,
                                expected_origin,
                                attempts_left - 1,
                                PAIRING_POLL_ERROR_RETRIES,
                            ),
                            Ok(PairingStatus::Verify {
                                comparison_code,
                                origin,
                            }) => {
                                pairing_state.set(PairingState::Verify {
                                    comparison_code,
                                    origin,
                                });
                            }
                            Ok(PairingStatus::Confirm {
                                code,
                                comparison_code,
                                recipient_device_name,
                                origin,
                            }) => {
                                pairing_state.set(PairingState::Confirm {
                                    code,
                                    comparison_code,
                                    recipient_device_name,
                                    origin,
                                });
                            }
                            Ok(PairingStatus::Paired { origin, settings }) => {
                                data.update(|data| {
                                    for (key, value) in settings {
                                        data.settings.insert(key.to_owned(), json!(value));
                                    }
                                });
                                pairing_state.set(PairingState::Paired { origin });
                            }
                            Err(message) => pairing_state.set(PairingState::Error(message)),
                        },
                        Err(message) => {
                            match pairing_poll_after_error(attempts_left, retries_left) {
                                Some((attempts_left, retries_left)) => poll_pairing_status(
                                    data,
                                    pairing_state,
                                    generation,
                                    expected_origin,
                                    attempts_left,
                                    retries_left,
                                ),
                                None => pairing_state.set(PairingState::Error(message)),
                            }
                        }
                    }
                }),
            );
        }),
    );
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

/// Downloads from the shell's `ytDlpDownloads` store map, carried
/// in the settings map until `AppData` grows its own field; absent
/// (the web shell has no download engine) means the empty state.
fn downloads_from_data(data: &AppData) -> Vec<Download> {
    data.setting("ytDlpDownloads")
        .map(downloads_from_value)
        .unwrap_or_default()
}

/// A locally unique id for a note or queue item: the JavaScript
/// uses `crypto.randomUUID` / random hex, which the plain web
/// build cannot assume (insecure contexts lack it), so a clock
/// stamp plus a process counter stands in. Uniqueness within
/// this tab's carrier is what the dedupe checks need.
fn unique_local_id(prefix: &str, now_ms: i64) -> String {
    static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let count = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    format!("{prefix}-{now_ms}-{count}")
}

fn timestamp_note_value(note: &TimestampNote) -> Value {
    json!({
        "id": note.id,
        "videoId": note.video_id,
        "externalUrl": note.external_url,
        "title": note.title,
        "channelName": note.channel_name,
        "thumbnail": note.thumbnail,
        "seconds": note.seconds,
        "text": note.text,
        "createdAt": note.created_at_ms,
        "updatedAt": note.updated_at_ms,
    })
}

/// Why a drafted note was not added.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum NoteAdd {
    /// An empty note (a marker) already sits within two seconds
    /// of this moment, as `findNearbyTimestampNote` guards.
    MarkerExists(i64),
    Invalid,
    Full,
}

/// Validates one drafted note against the notes already kept
/// (`createTimestampNote` plus the marker guard in
/// `saveTimestampNote`/`addTimestampMarker`).
fn prepare_timestamp_note(
    existing: &[TimestampNote],
    draft: TimestampNote,
) -> Result<TimestampNote, NoteAdd> {
    let note = create_timestamp_note(draft).ok_or(NoteAdd::Invalid)?;
    if existing.len() >= TIMESTAMP_NOTES_MAX {
        return Err(NoteAdd::Full);
    }
    if note.text.is_empty() {
        if let Some(nearby) = find_nearby_note(
            existing,
            &note.video_id,
            &note.external_url,
            note.seconds,
            2,
        ) {
            return Err(NoteAdd::MarkerExists(nearby.seconds));
        }
    }
    if existing.iter().any(|kept| kept.id == note.id) {
        return Err(NoteAdd::Invalid);
    }
    Ok(note)
}

/// Appends one prepared note to the `timestampNotes` carrier,
/// normalizing what is already there the way
/// `updateTimestampNotes` does. Answers whether it landed.
fn append_timestamp_note(data: &mut AppData, note: &TimestampNote) -> bool {
    let mut notes = data
        .setting("timestampNotes")
        .map(normalize_timestamp_notes)
        .unwrap_or_default();
    if notes.len() >= TIMESTAMP_NOTES_MAX || notes.iter().any(|kept| kept.id == note.id) {
        return false;
    }
    notes.push(note.clone());
    data.settings.insert(
        "timestampNotes".to_owned(),
        Value::Array(notes.iter().map(timestamp_note_value).collect()),
    );
    true
}

/// Records played seconds into the `watchSecondsByDate` /
/// `watchChannelsByDate` carrier (`recordWatchTime`'s store
/// shape), gated like `recordsWatchStats`: history and watch
/// statistics both on. The save effect persists the carrier
/// with the rest of the settings.
fn record_watch_stats(
    data: &mut AppData,
    date: &str,
    seconds: i64,
    channel: Option<ChannelWatch>,
) -> bool {
    if !data.setting_bool("rememberHistory", true) || !data.setting_bool("enableWatchStats", true) {
        return false;
    }
    let mut days = stats_days(data);
    if !record_watch_seconds(&mut days, date, seconds, channel) {
        return false;
    }
    let mut by_date = serde_json::Map::new();
    let mut channels_by_date = serde_json::Map::new();
    for day in &days {
        by_date.insert(day.date.clone(), json!(day.seconds));
        if !day.channels.is_empty() {
            channels_by_date.insert(
                day.date.clone(),
                Value::Array(
                    day.channels
                        .iter()
                        .map(|channel| {
                            json!({
                                "id": channel.id,
                                "name": channel.name,
                                "seconds": channel.seconds,
                                "videos": channel.videos,
                                "completed": channel.completed,
                            })
                        })
                        .collect(),
                ),
            );
        }
    }
    data.settings
        .insert("watchSecondsByDate".to_owned(), Value::Object(by_date));
    data.settings.insert(
        "watchChannelsByDate".to_owned(),
        Value::Object(channels_by_date),
    );
    true
}

/// Most watch-queue items the carrier keeps. The JavaScript
/// queue is unbounded, but this one rides in `localStorage`
/// next to the settings, so a runaway add stops here instead
/// of evicting the whole document at save time.
const WATCH_QUEUE_MAX: usize = 1_000;

/// The downloads row's Add to queue (`queueDownload`): every
/// playable file of the download joins the `watchQueue`
/// carrier in file order, with the route that opens it. An
/// external-media download queues only through a file video
/// id here; the JavaScript knows it by its address, which the
/// carrier row does not carry, so such a row honestly reports
/// nothing to queue. Answers how many items landed.
fn queue_download(data: &mut AppData, id: i64, queue_item_id: &str) -> Result<usize, String> {
    let download = downloads_from_data(data)
        .into_iter()
        .find(|download| download.id == id)
        .ok_or_else(|| "That download is no longer in the list.".to_owned())?;
    if download.external_media {
        // Its file ids are the extractor's, not YouTube's;
        // queueing them as watch ids would open the wrong video.
        return Err("This download has no file to queue.".to_owned());
    }
    let carrier = download_carrier_row(data, id)
        .cloned()
        .unwrap_or(Value::Null);
    let text = |key: &str| {
        carrier
            .get(key)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .chars()
            .take(512)
            .collect::<String>()
    };
    let videos: Vec<Value> = download
        .files
        .iter()
        .filter(|file| file.available && !file.video_id.is_empty())
        .enumerate()
        .map(|(index, file)| {
            json!({
                "videoId": file.video_id,
                "title": if file.title.is_empty() { download.title.clone() } else { file.title.clone() },
                "author": if file.author.is_empty() { text("author") } else { file.author.clone() },
                "authorId": text("authorId"),
                "thumbnail": text("thumbnail"),
                "route": {
                    "path": format!("/watch/{}", file.video_id),
                    "query": { "downloadId": id.to_string() },
                },
                "queueItemId": format!("{queue_item_id}-{index}"),
            })
        })
        .collect();
    if videos.is_empty() {
        return Err("This download has no file to queue.".to_owned());
    }
    let mut queue = match data.setting("watchQueue") {
        Some(Value::Array(items)) => items.clone(),
        _ => Vec::new(),
    };
    if queue.len() + videos.len() > WATCH_QUEUE_MAX {
        return Err("The watch queue is full.".to_owned());
    }
    let added = videos.len();
    queue.extend(videos);
    data.settings
        .insert("watchQueue".to_owned(), Value::Array(queue));
    Ok(added)
}

/// The `watchQueue` carrier as playable rows, in queue
/// order, each with its `queueItemId` (empty when the row
/// carries none). Rows without a video id can neither play
/// nor be removed by identity, so they drop here; text caps
/// ride on `VideoRow::from_value`, and a thumbnail that is
/// not https drops instead of reaching an `img` src.
fn watch_queue_rows(data: &AppData) -> Vec<(String, VideoRow)> {
    let Some(Value::Array(items)) = data.setting("watchQueue") else {
        return Vec::new();
    };
    items
        .iter()
        .take(WATCH_QUEUE_MAX)
        .filter_map(|item| {
            let mut row = VideoRow::from_value(item);
            if row.video_id.is_empty()
                || row
                    .video_id
                    .chars()
                    .any(|c| c.is_whitespace() || c.is_control())
            {
                return None;
            }
            if !row.thumbnail.starts_with("https://") {
                row.thumbnail.clear();
            }
            let queue_item_id = item
                .get("queueItemId")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .chars()
                .take(512)
                .collect();
            Some((queue_item_id, row))
        })
        .collect()
}

/// Removes one queued item (`removeVideoFromWatchQueue`):
/// by `queueItemId` when given, else the first row with
/// that video id. Answers whether a row left the carrier.
fn remove_watch_queue_item(data: &mut AppData, queue_item_id: &str, video_id: &str) -> bool {
    let Some(Value::Array(items)) = data.setting("watchQueue").cloned() else {
        return false;
    };
    let mut items = items;
    let position = items.iter().position(|item| {
        if queue_item_id.is_empty() {
            item.get("videoId").and_then(Value::as_str) == Some(video_id)
        } else {
            item.get("queueItemId").and_then(Value::as_str) == Some(queue_item_id)
        }
    });
    let Some(position) = position else {
        return false;
    };
    items.remove(position);
    data.settings
        .insert("watchQueue".to_owned(), Value::Array(items));
    true
}

/// Moves one queued item one step (`moveVideoInWatchQueue`
/// with the neighboring row as target): by `queueItemId`
/// when given, else the first row with that video id, like
/// [`remove_watch_queue_item`]. Answers whether it moved;
/// at either end, or when the row is gone, nothing changes.
/// Rows the playable view drops still count as neighbors,
/// so a step can land behind one; they never render or
/// play, and the next step passes them.
fn move_watch_queue_item(
    data: &mut AppData,
    queue_item_id: &str,
    video_id: &str,
    offset: isize,
) -> bool {
    let Some(Value::Array(items)) = data.setting("watchQueue").cloned() else {
        return false;
    };
    let mut items = items;
    let Some(index) = items.iter().position(|item| {
        if queue_item_id.is_empty() {
            item.get("videoId").and_then(Value::as_str) == Some(video_id)
        } else {
            item.get("queueItemId").and_then(Value::as_str) == Some(queue_item_id)
        }
    }) else {
        return false;
    };
    let Some(target) = index
        .checked_add_signed(offset)
        .filter(|t| *t < items.len())
    else {
        return false;
    };
    items.swap(index, target);
    data.settings
        .insert("watchQueue".to_owned(), Value::Array(items));
    true
}

/// Empties the queue (`clearWatchQueue`). Answers whether
/// anything was queued.
fn clear_watch_queue(data: &mut AppData) -> bool {
    let had = matches!(data.setting("watchQueue"), Some(Value::Array(items)) if !items.is_empty());
    if had {
        data.settings
            .insert("watchQueue".to_owned(), Value::Array(Vec::new()));
    }
    had
}

thread_local! {
    /// The watch page the queue last opened (`playedVideoId`
    /// in the JavaScript store) and whether the current
    /// watch page was that opening, so a following copy of
    /// the same video stays queued to play again while a
    /// copy queued behind a video opened from elsewhere
    /// drops (`dropQueuedCopyOfCurrentVideo`).
    static QUEUE_OPENED: std::cell::RefCell<(String, bool)> =
        const { std::cell::RefCell::new((String::new(), false)) };
}

/// Opens one queued row: it leaves the carrier first
/// (`playQueuedVideo`), then its watch page opens.
fn open_watch_queue_item(
    data: RwSignal<AppData>,
    go: Callback<Route>,
    queue_item_id: String,
    video_id: String,
) {
    data.update(|data| {
        remove_watch_queue_item(data, &queue_item_id, &video_id);
    });
    QUEUE_OPENED.with(|slot| *slot.borrow_mut() = (video_id.clone(), true));
    go.run(Route::Watch { id: video_id });
}

/// The queue rows a watch page shows and autoplays through:
/// the carrier rows (capped like the recommended rows they
/// replace), minus a front copy of the video already
/// playing when it was not opened from the queue, which
/// also leaves the carrier so it cannot replay after the
/// next queued video. Empty when nothing is queued, and
/// the caller keeps its recommended rows then.
fn watch_queue_for_watch(
    data: RwSignal<AppData>,
    snapshot: &AppData,
    video_id: &str,
) -> Vec<(String, VideoRow)> {
    let opened_from_queue = QUEUE_OPENED.with(|slot| {
        let mut slot = slot.borrow_mut();
        if slot.0 != video_id {
            *slot = (video_id.to_owned(), false);
        }
        slot.1
    });
    let mut rows = watch_queue_rows(snapshot);
    if !opened_from_queue
        && rows
            .first()
            .is_some_and(|(_, row)| row.video_id == video_id)
    {
        let (queue_item_id, _) = rows.remove(0);
        data.update(|data| {
            remove_watch_queue_item(data, &queue_item_id, video_id);
        });
    }
    rows.truncate(50);
    rows
}

/// The Home watch-queue section: queued rows in order,
/// click to play (the row leaves the queue), move buttons
/// step a row up or down, remove drops one without
/// playing, and Clear Queue empties the carrier. Nothing
/// renders when the queue is empty or the section is
/// hidden in the layout, like Home.vue's section.
fn watch_queue_view(data: RwSignal<AppData>, snapshot: &AppData, go: Callback<Route>) -> AnyView {
    if !home_section_visible(snapshot, "watchQueue") {
        return ().into_any();
    }
    let rows = watch_queue_rows(snapshot);
    if rows.is_empty() {
        return ().into_any();
    }
    let count = rows.len();
    let items = rows
        .into_iter()
        .take(50)
        .map(|(queue_item_id, row)| {
            let title = if row.title.is_empty() {
                row.video_id.clone()
            } else {
                row.title.clone()
            };
            let play_id = queue_item_id.clone();
            let play_video = row.video_id.clone();
            let remove_title = title.clone();
            let remove_video = row.video_id.clone();
            let move_title = title.clone();
            let move_id = queue_item_id.clone();
            let move_video = row.video_id.clone();
            view! {
                <li>
                    <button
                        type="button"
                        on:click=move |_| {
                            open_watch_queue_item(data, go, play_id.clone(), play_video.clone())
                        }
                    >
                        {title}
                        {(!row.author.is_empty()).then(|| view! {
                            <span>{format!(" - {}", row.author)}</span>
                        })}
                    </button>
                    <button
                        type="button"
                        aria-label=format!(
                            "{}: {move_title}",
                            crate::i18n::tr("Video.Move Video Up", "Move up in queue"),
                        )
                        on:click={
                            let queue_item_id = move_id.clone();
                            let video_id = move_video.clone();
                            move |_| {
                                let queue_item_id = queue_item_id.clone();
                                let video_id = video_id.clone();
                                data.update(|data| {
                                    move_watch_queue_item(data, &queue_item_id, &video_id, -1);
                                });
                            }
                        }
                    >
                        "\u{2191}"
                    </button>
                    <button
                        type="button"
                        aria-label=format!(
                            "{}: {move_title}",
                            crate::i18n::tr("Video.Move Video Down", "Move down in queue"),
                        )
                        on:click=move |_| {
                            let queue_item_id = move_id.clone();
                            let video_id = move_video.clone();
                            data.update(|data| {
                                move_watch_queue_item(data, &queue_item_id, &video_id, 1);
                            });
                        }
                    >
                        "\u{2193}"
                    </button>
                    <button
                        type="button"
                        aria-label=format!(
                            "{}: {remove_title}",
                            crate::i18n::tr("Video.Remove Video from Queue", "Remove from Queue"),
                        )
                        on:click=move |_| {
                            let queue_item_id = queue_item_id.clone();
                            let video_id = remove_video.clone();
                            data.update(|data| {
                                remove_watch_queue_item(data, &queue_item_id, &video_id);
                            });
                        }
                    >
                        "\u{00d7}"
                    </button>
                </li>
            }
        })
        .collect_view();
    view! {
        <section class="watch-queue-home" data-home-section="watchQueue">
            <h2>
                {crate::i18n::tr("Home Page.Watch queue", "Watch queue")}
                {format!(" ({count})")}
            </h2>
            <button
                type="button"
                on:click=move |_| {
                    data.update(|data| {
                        clear_watch_queue(data);
                    });
                }
            >
                {crate::i18n::tr("Video.Clear Queue", "Clear Queue")}
            </button>
            <ol>{items}</ol>
        </section>
    }
    .into_any()
}

/// Played-time accumulation from bridge events, mirroring
/// `createWatchTimeTracker`: timeupdate ticks while playing
/// add their wall-clock gap (a gap over five seconds is a
/// suspended timer, not playback), ten pending seconds flush,
/// and pause/end flush the rest. The position rides along for
/// the note button.
#[derive(Clone, Debug, Default, PartialEq)]
struct WatchTimeTracker {
    playing: bool,
    last_tick_ms: Option<i64>,
    pending_ms: i64,
    position_secs: Option<f64>,
    completed: bool,
}

impl WatchTimeTracker {
    /// One bridge event; answers `(seconds, completed)` to
    /// record when a flush is due. `completed` marks the video
    /// finished, once, on `ended`.
    fn on_event(
        &mut self,
        kind: &str,
        current_time: Option<f64>,
        now_ms: i64,
    ) -> Option<(i64, bool)> {
        let kind = kind.strip_prefix("video:").unwrap_or(kind);
        if let Some(position) = current_time.filter(|position| position.is_finite()) {
            if matches!(kind, "timeupdate" | "seeked" | "pause" | "ended") {
                self.position_secs = Some(position.max(0.0));
            }
        }
        match kind {
            "play" | "playing" => {
                self.playing = true;
                self.last_tick_ms = None;
                None
            }
            "timeupdate" => {
                if !self.playing {
                    self.last_tick_ms = None;
                    return None;
                }
                if let Some(last) = self.last_tick_ms {
                    let elapsed = now_ms - last;
                    if elapsed > 0 && elapsed <= 5_000 {
                        self.pending_ms = self.pending_ms.saturating_add(elapsed);
                    }
                }
                self.last_tick_ms = Some(now_ms);
                (self.pending_ms >= 10_000).then(|| (self.take_pending(), false))
            }
            "waiting" => {
                self.playing = false;
                self.last_tick_ms = None;
                None
            }
            "pause" | "error" => {
                self.playing = false;
                self.last_tick_ms = None;
                let seconds = self.take_pending();
                (seconds > 0).then_some((seconds, false))
            }
            "ended" => {
                self.playing = false;
                self.last_tick_ms = None;
                let seconds = self.take_pending();
                let completed = !self.completed;
                self.completed = true;
                (seconds > 0 || completed).then_some((seconds, completed))
            }
            _ => None,
        }
    }

    /// Whole pending seconds, keeping the sub-second remainder
    /// for the next flush.
    fn take_pending(&mut self) -> i64 {
        let seconds = self.pending_ms / 1_000;
        self.pending_ms -= seconds * 1_000;
        seconds
    }
}

/// Notes and played seconds gathered on the watch page but not
/// yet merged into the data signal. Merging mid-playback would
/// re-render the destination and remount the player from zero
/// (the watch screen remounts on every state change), so they
/// ride here, persist directly on the plain web, and merge
/// when the viewer leaves the video.
#[derive(Clone, Debug, Default)]
struct PendingWatch {
    video_id: String,
    channel_id: String,
    channel_name: String,
    incognito: bool,
    notes: Vec<TimestampNote>,
    stats: Vec<(String, i64, Option<ChannelWatch>)>,
}

impl PendingWatch {
    fn is_empty(&self) -> bool {
        self.notes.is_empty() && self.stats.is_empty()
    }
}

type PlaybackTap = std::rc::Rc<dyn Fn(&str, Option<f64>)>;

thread_local! {
    static PENDING_WATCH: std::cell::RefCell<PendingWatch> =
        const { std::cell::RefCell::new(PendingWatch {
            video_id: String::new(),
            channel_id: String::new(),
            channel_name: String::new(),
            incognito: false,
            notes: Vec::new(),
            stats: Vec::new(),
        }) };
    static WATCH_TRACKER: std::cell::RefCell<(String, WatchTimeTracker)> =
        const { std::cell::RefCell::new((String::new(), WatchTimeTracker {
            playing: false,
            last_tick_ms: None,
            pending_ms: 0,
            position_secs: None,
            completed: false,
        })) };
    /// The watch page's bridge-event tap, registered by
    /// `watch_extras_view`; `bridge_mount` forwards every player
    /// event here beside `emitEvent`.
    static PLAYBACK_TAP: std::cell::RefCell<Option<PlaybackTap>> =
        const { std::cell::RefCell::new(None) };
}

/// Applies pending notes and stats to one data document.
fn apply_pending_watch(data: &mut AppData, pending: &PendingWatch) -> bool {
    let mut changed = false;
    for note in &pending.notes {
        changed |= append_timestamp_note(data, note);
    }
    if !pending.incognito {
        for (date, seconds, channel) in &pending.stats {
            changed |= record_watch_stats(data, date, *seconds, channel.clone());
        }
    }
    changed
}

/// The document a queued save writes: the newest base signal
/// with the pending watch extras still unmerged at flush
/// time. Both `queue_save` callers read through this, so
/// whichever queued last in the one-slot queue writes a
/// superset of the other instead of dropping the pending
/// notes/stats (or newer base changes) the replaced save
/// carried. After `merge_pending_watch` the pending slot is
/// empty and the base already carries the extras, so a save
/// flushed then counts nothing twice.
fn document_with_pending(mut document: AppData, pending: &PendingWatch) -> AppData {
    apply_pending_watch(&mut document, pending);
    document
}

fn current_pending_watch() -> PendingWatch {
    PENDING_WATCH.with(|slot| slot.borrow().clone())
}

/// Persists pending watch extras without touching the data
/// signal, so playback is not remounted by its own statistics.
/// Only where the save effect would run (`persist_enabled`):
/// a shell-owned document keeps its own persistence, and the
/// pending merge on leaving the video is its write.
fn persist_pending_watch(
    data: RwSignal<AppData>,
    persist_enabled: bool,
    persist_status: RwSignal<Option<crate::persist::SaveOutcome>>,
) {
    if !persist_enabled {
        return;
    }
    let pending = current_pending_watch();
    if pending.is_empty() {
        return;
    }
    let mut document = data.get_untracked();
    if apply_pending_watch(&mut document, &pending) {
        // Same banner as the save effect: a note the form just
        // called saved, or flushed watch seconds, must not
        // vanish on a full/blocked store without a word. The
        // queue holds one save, so whichever of this and the
        // effect queued last reports for both documents; the
        // read is lazy (newest base + pending at flush), not
        // this gate's snapshot, so it cannot go stale either.
        crate::persist::queue_save(
            move || document_with_pending(data.get_untracked(), &current_pending_watch()),
            move |outcome| {
                persist_status.set(match outcome {
                    crate::persist::SaveOutcome::Saved => None,
                    other => Some(other),
                });
            },
        );
    }
}

/// Merges pending watch extras into the data signal when the
/// viewer is no longer on their video, flushing the tracker's
/// remaining whole seconds first. Runs before the destination
/// snapshot, so the screen being entered already sees them;
/// the pending slot clears before the signal write, so the
/// re-render that write causes finds nothing to merge again.
fn merge_pending_watch(data: RwSignal<AppData>, watch_video_id: Option<&str>) {
    let pending = PENDING_WATCH.with(|slot| {
        let mut pending = slot.borrow_mut();
        if pending.is_empty() || watch_video_id == Some(pending.video_id.as_str()) {
            return None;
        }
        let seconds = WATCH_TRACKER.with(|tracker| {
            let mut tracker = tracker.borrow_mut();
            if tracker.0 == pending.video_id {
                tracker.1.take_pending()
            } else {
                0
            }
        });
        if seconds > 0 && !pending.incognito {
            let date = date_key((now_ms() + utc_offset_minutes() * 60_000).div_euclid(86_400_000));
            let channel = (!pending.channel_id.is_empty()).then(|| ChannelWatch {
                id: pending.channel_id.clone(),
                name: pending.channel_name.clone(),
                seconds,
                videos: vec![pending.video_id.clone()],
                completed: Vec::new(),
            });
            pending.stats.push((date, seconds, channel));
        }
        Some(std::mem::take(&mut *pending))
    });
    if let Some(pending) = pending {
        PLAYBACK_TAP.with(|slot| *slot.borrow_mut() = None);
        data.update(|data| {
            apply_pending_watch(data, &pending);
        });
    }
}

/// Feed videos from one settings-carrier key (`homeVideos`,
/// `subscriptionVideos`, `trendingVideos`, `popularVideos`):
/// a video array or a `{videos: [...]}` document, parsed by
/// the same reader the route documents use. Absent (the shell
/// supplied no feed) is the screen's empty state, not an error.
fn feed_state(state: FetchState) -> (Vec<crate::model::VideoItem>, FeedStatus) {
    match state {
        FetchState::Loading => (Vec::new(), FeedStatus::Loading),
        FetchState::Error(message) => (Vec::new(), FeedStatus::Error(message)),
        FetchState::Ready(page) => {
            // Partial per-channel failures ride the document;
            // banner them above whatever rows arrived instead of
            // silently dropping them.
            let status = match feed_document_errors(&page.doc) {
                Some(message) => FeedStatus::Error(message),
                None => FeedStatus::Ready,
            };
            (videos_from_value(&page.doc), status)
        }
    }
}

/// One fetched document's `error` field as an error, mirroring
/// the data layer's reader: a `null` or `false` error is the
/// no-error spelling some answers carry beside their rows,
/// never the message "null"; an empty message still fails,
/// with words instead of a blank error state. The message is
/// capped: it is shown to the user, and an instance's error
/// body is not.
fn document_error(doc: &Value) -> Option<String> {
    let message = match doc.get("error") {
        Some(Value::String(message)) if !message.trim().is_empty() => message.clone(),
        Some(Value::String(_)) => "the instance returned an empty error".to_owned(),
        Some(Value::Null | Value::Bool(false)) | None => return None,
        Some(other) => other.to_string(),
    };
    Some(message.chars().take(1024).collect())
}

/// A fetched document, or its [`document_error`] as the failure.
fn reject_error_document(doc: Value) -> Result<Value, String> {
    match document_error(&doc) {
        Some(message) => Err(message),
        None => Ok(doc),
    }
}

/// Banner lines for a feed document's per-channel `errors`,
/// capped so hundreds of dead subscriptions do not bury the
/// feed. `None` when the document carries no usable error
/// (Trending/Popular documents never do).
fn feed_document_errors(doc: &Value) -> Option<String> {
    let mut lines: Vec<String> = doc
        .get("errors")?
        .as_array()?
        .iter()
        .filter_map(|error| {
            // `error: null` beside a real `message` is no error
            // spelling, not a reason to drop the line.
            let message = ["error", "message"]
                .iter()
                .filter_map(|key| error.get(key).and_then(Value::as_str))
                .find(|message| !message.trim().is_empty())?;
            let message: String = message.chars().take(1024).collect();
            let message = &message;
            Some(match error.get("channelId").and_then(Value::as_str) {
                Some(channel) if !channel.is_empty() => format!("{channel}: {message}"),
                _ => message.to_owned(),
            })
        })
        .collect();
    if lines.is_empty() {
        return None;
    }
    if lines.len() > 5 {
        let rest = lines.len() - 5;
        lines.truncate(5);
        lines.push(format!("\u{2026}and {rest} more channel errors"));
    }
    Some(lines.join("\n"))
}

fn feed_videos(data: &AppData, key: &str) -> Vec<crate::model::VideoItem> {
    data.setting(key).map(videos_from_value).unwrap_or_default()
}

/// Home section layout entries (`homeSectionLayout`): stored as
/// JSON text (settings defaults) or already an array when the
/// shell supplied it parsed. Anything else is no layout.
fn home_section_entries(data: &AppData) -> Vec<Value> {
    match data.setting("homeSectionLayout") {
        Some(Value::Array(entries)) => entries.clone(),
        Some(Value::String(text)) => serde_json::from_str::<Value>(text)
            .ok()
            .and_then(|value| value.as_array().cloned())
            .unwrap_or_default(),
        _ => Vec::new(),
    }
}

/// Whether one Home section shows (`visibleSections` in
/// Home.vue): a section the layout never mentions, or mentions
/// without `visible: false`, is shown.
fn home_section_visible(data: &AppData, id: &str) -> bool {
    !home_section_entries(data).iter().any(|entry| {
        entry.get("id").and_then(Value::as_str) == Some(id)
            && entry.get("visible").and_then(Value::as_bool) == Some(false)
    })
}

/// The layout with one section's visibility set
/// (`setSectionVisibility` in Home.vue), written back in the
/// shape it was stored in. A layout without the section gains
/// it, so hiding works before any customization was saved.
fn home_section_layout_with_visibility(data: &AppData, id: &str, visible: bool) -> Value {
    let mut entries = home_section_entries(data);
    match entries
        .iter_mut()
        .find(|entry| entry.get("id").and_then(Value::as_str) == Some(id))
    {
        Some(entry) => {
            if let Some(object) = entry.as_object_mut() {
                object.insert("visible".to_owned(), json!(visible));
            }
        }
        None => entries.push(json!({ "id": id, "visible": visible })),
    }
    match data.setting("homeSectionLayout") {
        Some(Value::Array(_)) => Value::Array(entries),
        _ => Value::String(Value::Array(entries).to_string()),
    }
}

/// The Home recommendations prop: hidden only when the section
/// layout hides it; otherwise the carrier cards when the shell
/// supplied them, else the Home feed rows as candidates with
/// the feed fetch's own status, so Refresh (which drops the
/// carriers and refetches) shows real loading and error states
/// instead of a settled empty section. Plus the enable setting
/// and whether watch history exists to learn from.
fn home_recommendations(
    data: &AppData,
    feed: &[crate::model::VideoItem],
    feed_status: &FeedStatus,
) -> Option<HomeRecommendations> {
    home_section_visible(data, "recommendations").then(|| {
        let carrier = feed_videos(data, "homeRecommendationVideos");
        let (videos, status) = if carrier.is_empty() {
            (feed.to_vec(), feed_status.clone())
        } else {
            (carrier, FeedStatus::Ready)
        };
        HomeRecommendations {
            videos,
            status,
            enabled: data.setting_bool("enableHomeRecommendations", false),
            have_history: !data.history.is_empty(),
        }
    })
}

/// The shell command one Settings change forwards to, when the
/// shell owns the effect: the tray preferences write through
/// `datastore_upsert`, whose settings write applies them to the
/// tray at once (Electron's `tray.configure` on change). Any
/// other key, or a non-boolean tray value, forwards nothing;
/// on the plain web the caller skips the invoke entirely, so
/// the toggle is an honest local-only no-op there.
fn tray_shell_command(key: &str, value: &Value) -> Option<(&'static str, Value)> {
    match key {
        "useTrayIcon" | "hideToTrayOnClose" | "hideToTrayOnMinimize" => {
            value.as_bool().map(|enabled| {
                (
                    "datastore_upsert",
                    json!({
                        "name": "settings",
                        "doc": { "_id": key, "value": enabled },
                    }),
                )
            })
        }
        _ => None,
    }
}

/// Whether a route fetch refreshes the subscription feeds:
/// Home and Subscriptions both read every subscribed channel,
/// so either one running is a background subscription refresh
/// the tray should outlive the windows for.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
fn refreshes_subscriptions(route: &Route) -> bool {
    matches!(route, Route::Home | Route::Subscriptions)
}

/// One subscription refresh starting or finishing against the
/// count already running: the new count, plus the tray state
/// to invoke when this crosses between none and some. Overlapping
/// refreshes (navigating Home to Subscriptions mid-fetch, a
/// retry) invoke nothing, so the tray is told once at the first
/// start and once at the last finish, never spammed per fetch.
/// A finish with nothing running (a stray settle) changes
/// nothing instead of underflowing.
fn tray_refresh_transition(active: u32, started: bool) -> (u32, Option<bool>) {
    if started {
        (active + 1, (active == 0).then_some(true))
    } else if active <= 1 {
        (0, (active == 1).then_some(false))
    } else {
        (active - 1, None)
    }
}

/// Subscription refreshes this renderer has in flight, for
/// [`tray_refresh_transition`].
static TRAY_REFRESH_ACTIVE: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// Tells the shell tray a subscription refresh started or
/// finished (`tray_set_background_refresh`), so the icon stays
/// as the way back in while feeds refresh without windows.
/// Only the none-to-some and some-to-none transitions invoke;
/// on the plain web there is no tray, so the invoke is skipped
/// entirely and this is a true no-op.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
fn note_tray_background_refresh(started: bool) {
    let mut transition = None;
    let _ = TRAY_REFRESH_ACTIVE.fetch_update(
        std::sync::atomic::Ordering::Relaxed,
        std::sync::atomic::Ordering::Relaxed,
        |active| {
            let (next, change) = tray_refresh_transition(active, started);
            transition = change;
            Some(next)
        },
    );
    if let Some(refreshing) = transition {
        if in_tauri_shell() {
            // No surface of its own (the fetch that settled
            // already reported itself), but a refused tray
            // state must not vanish: the icon would stay, or
            // vanish, for the wrong reason.
            invoke_shell(
                "tray_set_background_refresh",
                json!({ "refreshing": refreshing }),
                Box::new(|reply| {
                    if reply.is_err() {
                        log_shell_failure("tray_set_background_refresh");
                    }
                }),
            );
        }
    }
}

/// The confirmation a window close asks for, if any: Electron's
/// `confirmCloseApp` for the last window and
/// `confirmCloseWindowWithMultipleTabs` for a window holding
/// several tabs (`src/main/index.js` close handler). The
/// renderer cannot see the other shell windows, so one tab
/// stands in for the last window and several tabs for the
/// multiple-tabs case. Hide-to-tray wins first, like Electron:
/// the shell hides the window instead of closing it, so no
/// prompt shows. A tray Close is marked closing in the shell
/// and bypasses the hide there, but the renderer cannot tell
/// it from the window's own close button, so with
/// hide-to-tray on it closes without a prompt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ClosePrompt {
    App,
    Window,
}

fn close_prompt(
    tab_count: usize,
    confirm_close_app: bool,
    confirm_close_window: bool,
    use_tray_icon: bool,
    hide_to_tray_on_close: bool,
) -> Option<ClosePrompt> {
    if use_tray_icon && hide_to_tray_on_close && tab_count > 0 {
        None
    } else if tab_count > 1 {
        confirm_close_window.then_some(ClosePrompt::Window)
    } else {
        confirm_close_app.then_some(ClosePrompt::App)
    }
}

/// Tells the shell tray the user declined this window's close
/// (`tray_cancel_closing`, Electron's `cancelClosing`), so an
/// explicit tray Close the prompt aborted stops bypassing
/// hide-to-tray and the next close is judged on the
/// preferences again. Idempotent in the shell; on the plain
/// web there is no tray, so the invoke is skipped entirely
/// and this is a true no-op.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
fn note_tray_cancel_closing() {
    if in_tauri_shell() {
        // A refused cancel leaves the tray Close mark set, so
        // the next close bypasses hide-to-tray; log it instead
        // of dropping the reply.
        invoke_shell(
            "tray_cancel_closing",
            json!({}),
            Box::new(|reply| {
                if reply.is_err() {
                    log_shell_failure("tray_cancel_closing");
                }
            }),
        );
    }
}

/// One channel's RSS feed URL for a backend (`useRssFeeds`):
/// YouTube's channel feed on the local backend
/// (`getChannelVideosLocalRSS`), the instance's
/// uploads-playlist feed on Invidious
/// (`getChannelVideosInvidiousRSS`, `UULF…` like
/// `getChannelPlaylistId`); Invidious without an instance has
/// no feed to read.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
fn rss_feed_url(backend: Backend, instance: Option<&str>, channel_id: &str) -> Option<String> {
    match backend {
        Backend::Local => Some(format!(
            "https://www.youtube.com/feeds/videos.xml?channel_id={channel_id}"
        )),
        Backend::Invidious => {
            let playlist = match channel_id.strip_prefix("UC") {
                Some(rest) => format!("UULF{rest}"),
                None => channel_id.to_owned(),
            };
            instance.map(|instance| format!("{instance}/feed/playlist/{playlist}"))
        }
    }
}

/// One channel's RSS XML as the `{videos: [...]}` document
/// `subscription_feed_document` folds in, rows in the
/// Invidious shape the feed reader normalizes. A body that is
/// not a subscription feed is the channel's error, so the
/// backend retry sees it like any other channel failure.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
fn rss_feed_document(xml: &str, channel_id: &str) -> Result<Value, String> {
    let feed = opentubex_core::feed_rss::parse_subscription_rss(xml, channel_id)
        .map_err(|error| error.message().to_owned())?;
    let videos: Vec<Value> = feed
        .videos
        .into_iter()
        .map(|video| {
            json!({
                "videoId": video.video_id,
                "title": video.title,
                "author": video.author,
                "authorId": video.author_id,
                "published": video.published_ms,
                "viewCount": video.view_count,
                "lengthSeconds": 0,
                "isShort": video.is_short,
                "isRSS": true,
                "type": video.type_,
            })
        })
        .collect();
    Ok(json!({ "videos": videos }))
}

/// The feed-cache document id for one RSS feed URL
/// (`rss:<feedUrl>` in `src/feedCache.js`).
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
fn rss_cache_id(url: &str) -> String {
    format!("rss:{url}")
}

/// Conditional request headers for a cached feed: the stored
/// validators as `If-None-Match`/`If-Modified-Since`, decided
/// by [`feed_cache_revalidation`] with no freshness window
/// (every Home/Subscriptions refresh revalidates, like the
/// source). This is the renderer side of the conditional
/// refresh `refresh_rss_feed` in `opentubex-net`'s `rss.rs`
/// models end to end; this crate does not depend on the net
/// crate (its transport is synchronous, the renderer's fetch
/// is not), so the shared rules live in [`crate::data`], the
/// shell command supplies the request in Tauri, and the fetch
/// below supplies it on the plain web. Validators go out
/// only with cached rows to serve on a 304, and blank,
/// overlong, or control-character values drop.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
fn rss_conditional_headers(cached: Option<&FeedCache>) -> Vec<(String, String)> {
    match feed_cache_revalidation(cached, now_ms(), 0) {
        FeedRevalidation::Conditional(headers) => headers,
        FeedRevalidation::Fresh | FeedRevalidation::Full => Vec::new(),
    }
}

/// One RSS response folded against the cache, returning the
/// channel document and the cache entry to store. The fold
/// itself is [`feed_cache_after_response`]: a 304 serves the
/// cached rows and folds its validators into the stored
/// pair, a 2xx replaces rows, seen IDs, and validators
/// wholesale, and anything else is its HTTP error, never an
/// empty feed. A 2xx body that is not a subscription feed is
/// the channel's parse error, for the backend retry, and the
/// cache keeps its old entry.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
fn rss_feed_outcome(
    status: i64,
    response_headers: &[(String, String)],
    body: &str,
    channel_id: &str,
    url: &str,
    cached: Option<&FeedCache>,
) -> Result<(Value, crate::persist::FeedCacheEntry), String> {
    let fresh_doc = if (200..=299).contains(&status) {
        Some(rss_feed_document(body, channel_id)?)
    } else {
        None
    };
    let fresh = fresh_doc.as_ref().map(|doc| {
        let items = doc["videos"].as_array().cloned().unwrap_or_default();
        let seen = items
            .iter()
            .filter_map(|video| video["videoId"].as_str().map(str::to_owned))
            .collect();
        (items, seen)
    });
    let entry = feed_cache_after_response(
        cached,
        &rss_cache_id(url),
        u16::try_from(status).unwrap_or(0),
        response_headers,
        fresh,
        now_ms(),
    )
    .map_err(|error| feed_cache_error_text(error, status))?;
    let doc = fresh_doc.unwrap_or_else(|| json!({ "videos": entry.items.clone() }));
    Ok((doc, entry.to_persist_entry()))
}

/// A cache-fold failure as the channel's error text: the HTTP
/// status the retry branches on, never an empty feed.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
fn feed_cache_error_text(error: FeedCacheError, status: i64) -> String {
    match error {
        FeedCacheError::Http(status) => format!("HTTP {status}"),
        FeedCacheError::NotModifiedWithoutCache => "HTTP 304".to_owned(),
        FeedCacheError::MissingItems | FeedCacheError::InvalidId => format!("HTTP {status}"),
    }
}

/// `rss_refresh_feed` invoke arguments (camelCase keys, per
/// Tauri's command macro) for one channel feed: the feed URL,
/// the Invidious instance it must sit under (`null` for
/// YouTube's feed), and the cached validators. Validators ride
/// only with cached rows to serve on a 304 and drop when blank,
/// overlong, or control-bearing, exactly as
/// [`rss_conditional_headers`] decides for the web fetch; the
/// feed type is `videos`, the one tab Home/Subscriptions read.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
fn rss_shell_args(
    url: &str,
    instance: Option<&str>,
    channel_id: &str,
    cached: Option<&FeedCache>,
) -> Value {
    let headers = rss_conditional_headers(cached);
    let validator = |name: &str| {
        headers
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.clone())
    };
    json!({
        "url": url,
        "instance": instance,
        "channelId": channel_id,
        "feedType": "videos",
        "etag": validator("If-None-Match"),
        "lastModified": validator("If-Modified-Since"),
    })
}

/// One `rss_refresh_feed` reply folded against the cache, the
/// shell twin of [`rss_feed_outcome`]: `updated` replaces rows,
/// seen IDs, and validators wholesale (a `null` validator pair
/// clears the stored one, as a 2xx without validators does),
/// `notModified` serves the cached rows and folds the reply's
/// validators into the stored pair. Anything else, a missing
/// video list, or a malformed validator is the channel's
/// error, never an empty feed; the cache keeps its old entry.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
fn rss_shell_outcome(
    reply: &Value,
    url: &str,
    cached: Option<&FeedCache>,
) -> Result<(Value, crate::persist::FeedCacheEntry), String> {
    let mut headers: Vec<(String, String)> = Vec::new();
    for (key, header) in [("etag", "etag"), ("lastModified", "last-modified")] {
        match reply.get(key) {
            Some(Value::String(value)) => headers.push((header.to_owned(), value.clone())),
            Some(Value::Null) | None => {}
            Some(_) => return Err("RSS shell reply had a malformed validator".to_owned()),
        }
    }
    let (status, fresh) = match reply.get("status").and_then(Value::as_str) {
        Some("updated") => {
            let videos = reply
                .get("videos")
                .and_then(Value::as_array)
                .ok_or_else(|| "RSS shell reply had no videos".to_owned())?
                .clone();
            let seen = videos
                .iter()
                .filter_map(|video| video["videoId"].as_str().map(str::to_owned))
                .collect();
            (200, Some((videos, seen)))
        }
        Some("notModified") => match reply.get("videos") {
            Some(Value::Null) | None => (304, None),
            Some(_) => return Err("RSS shell reply was malformed".to_owned()),
        },
        _ => return Err("RSS shell reply had an unknown status".to_owned()),
    };
    let entry = feed_cache_after_response(
        cached,
        &rss_cache_id(url),
        status,
        &headers,
        fresh,
        now_ms(),
    )
    .map_err(|error| feed_cache_error_text(error, i64::from(status)))?;
    let doc = json!({ "videos": entry.items.clone() });
    Ok((doc, entry.to_persist_entry()))
}

/// Stores one refreshed feed in the persisted feed cache,
/// replacing its previous document and keeping every other
/// feed. The save effect writes it to `localStorage` when the
/// route fetch settles (it tracks the fetch cache for this).
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
fn store_rss_feed_cache(entry: crate::persist::FeedCacheEntry) {
    let mut cache = crate::persist::feed_cache();
    match cache.iter_mut().find(|kept| kept.id == entry.id) {
        Some(kept) => *kept = entry,
        None => cache.push(entry),
    }
    crate::persist::set_feed_cache(cache);
}

/// Idle cast protocol states from the `castProtocols` setting
/// (`googleCast` / `fcast` / `dlna`, Watch.vue's gate), in
/// WatchCast order. No options yet: the picker fills Google
/// Cast/FCast through `remote_cast_discover` and DLNA through
/// this page's `cast_discover` handler when refresh is chosen.
fn cast_states_from_data(data: &AppData) -> Vec<CastProtocolState> {
    let enabled: Vec<&str> = data
        .setting("castProtocols")
        .and_then(Value::as_array)
        .map(|items| items.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    cast_protocols(
        enabled.contains(&"googleCast"),
        enabled.contains(&"fcast"),
        enabled.contains(&"dlna"),
    )
    .into_iter()
    .map(|protocol| CastProtocolState {
        protocol,
        busy: false,
        casting: false,
        loading: false,
        options: Vec::new(),
    })
    .collect()
}

/// The shell command a download row action maps to, when the Tauri
/// shell has one. The rows are yt-dlp records (`ytDlpDownloads`),
/// so they map to the `ytdlp_download_*` commands, never the
/// native `download_*` registry whose ids are a different space.
/// Retry restarts through `download_retry_args`, move edits
/// the carrier, and queue writes the watch queue; log, open,
/// and file removal have no shell command yet, so they return
/// `None` and the caller says so.
fn download_shell_command(action: &str, id: i64) -> Option<(&'static str, Value)> {
    match action {
        "cancel" | "stop" if id > 0 => Some(("ytdlp_download_cancel", json!({ "id": id }))),
        "pause" if id > 0 => Some(("ytdlp_download_pause", json!({ "id": id }))),
        "resume" if id > 0 => Some(("ytdlp_download_resume", json!({ "id": id }))),
        "move-earlier" if id > 0 => Some(("ytdlp_download_move", json!({ "id": id, "delta": -1 }))),
        "move-later" if id > 0 => Some(("ytdlp_download_move", json!({ "id": id, "delta": 1 }))),
        _ => None,
    }
}

/// One `ytDlpDownloads` carrier row by id (map keyed by id, or
/// array of rows), the same shapes `apply_download_list_action`
/// edits.
fn download_carrier_row(data: &AppData, id: i64) -> Option<&Value> {
    match data.setting("ytDlpDownloads")? {
        Value::Object(map) => map
            .iter()
            .find(|(key, row)| {
                row.get("id")
                    .and_then(Value::as_i64)
                    .unwrap_or_else(|| key.parse().unwrap_or(0))
                    == id
            })
            .map(|(_, row)| row),
        Value::Array(rows) => rows
            .iter()
            .find(|row| row.get("id").and_then(Value::as_i64) == Some(id)),
        _ => None,
    }
}

/// Splits a custom argument string the way a shell would
/// (`splitArguments` in the JavaScript): whitespace separates,
/// quotes group and are removed, a backslash escapes the next
/// character outside single quotes.
fn split_custom_args(args: &str) -> Vec<String> {
    let mut arguments = Vec::new();
    let mut current = String::new();
    let mut quote: Option<char> = None;
    let mut started = false;
    let mut chars = args.chars();
    while let Some(character) = chars.next() {
        match quote {
            Some('\'') => {
                if character == '\'' {
                    quote = None;
                } else {
                    current.push(character);
                }
            }
            Some(_) => match character {
                '"' => quote = None,
                '\\' => {
                    if let Some(next) = chars.next() {
                        current.push(next);
                    }
                }
                _ => current.push(character),
            },
            None => match character {
                '\'' | '"' => {
                    quote = Some(character);
                    started = true;
                }
                '\\' => {
                    started = true;
                    if let Some(next) = chars.next() {
                        current.push(next);
                    }
                }
                character if character.is_whitespace() => {
                    if started {
                        arguments.push(std::mem::take(&mut current));
                        started = false;
                    }
                }
                _ => {
                    started = true;
                    current.push(character);
                }
            },
        }
    }
    if started {
        arguments.push(current);
    }
    arguments
}

/// `ytdlp_download_start` arguments restarting one carrier row,
/// from its `retryPayload` when it has one and from the row
/// itself otherwise, like `retryDownload` in Downloads.vue. The
/// shell takes exactly one target (external URL, local playlist
/// video ids, remote playlist, or one video), so the payload's
/// other identity fields are dropped instead of sent along to be
/// rejected. Quality and format the shell would reject are
/// omitted rather than failing the whole retry. `None` means the
/// row has nothing to restart.
fn download_retry_args(data: &AppData, id: i64) -> Option<Value> {
    let row = download_carrier_row(data, id)?;
    let payload = row.get("retryPayload").filter(|value| value.is_object());
    let source = payload.unwrap_or(row);
    let text = |value: &Value, key: &str| {
        value
            .get(key)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|text| !text.is_empty())
            .map(str::to_owned)
    };
    let mode = text(source, "mode")
        .or_else(|| text(row, "mode"))
        .filter(|mode| matches!(mode.as_str(), "video" | "audio" | "subtitles" | "custom"))
        .unwrap_or_else(|| "video".to_owned());
    let mut args = json!({
        "executable": null,
        "binarySource": null,
        "videoId": null,
        "externalUrl": null,
        "playlistId": null,
        "videoIds": null,
        "playlistIndexes": null,
        "playlistTitle": null,
        "videoCount": null,
        "mode": mode,
        "quality": null,
        "format": null,
        "customArgs": null,
        "cookiesFile": null,
        "cookiesBrowser": null,
        "cookiesBrowserProfile": null,
    });
    let video_ids: Vec<String> = source
        .get("videoIds")
        .and_then(Value::as_array)
        .map(|ids| {
            ids.iter()
                .filter_map(Value::as_str)
                .map(str::trim)
                .filter(|id| !id.is_empty())
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();
    let playlist_id = text(source, "playlistId").or_else(|| text(row, "playlistId"));
    // Downloads.vue's fallback payload marks any row with a
    // playlist id as a playlist retry; a real payload says so
    // itself through `isPlaylist`.
    let is_playlist = source
        .get("isPlaylist")
        .and_then(Value::as_bool)
        .unwrap_or(payload.is_none() && playlist_id.is_some());
    if let Some(external_url) = text(source, "externalUrl") {
        args["externalUrl"] = json!(external_url);
    } else if !video_ids.is_empty() {
        let indexes: Vec<i64> = source
            .get("playlistIndexes")
            .and_then(Value::as_array)
            .map(|indexes| indexes.iter().filter_map(Value::as_i64).collect())
            .unwrap_or_default();
        if indexes.len() == video_ids.len() && indexes.iter().all(|index| *index > 0) {
            args["playlistIndexes"] = json!(indexes);
        }
        args["playlistTitle"] = json!(text(source, "title").or_else(|| text(row, "title")));
        args["videoIds"] = json!(video_ids);
    } else if is_playlist && playlist_id.is_some() {
        args["playlistId"] = json!(playlist_id);
    } else if let Some(video_id) = text(source, "videoId").or_else(|| text(row, "videoId")) {
        args["videoId"] = json!(video_id);
    } else if playlist_id.is_some() {
        args["playlistId"] = json!(playlist_id);
    } else {
        return None;
    }
    if let Some(count) = source
        .get("videoCount")
        .and_then(Value::as_i64)
        .filter(|count| *count > 0)
    {
        args["videoCount"] = json!(count);
    }
    if let Some(quality) = text(source, "quality").filter(|quality| {
        (3..=4).contains(&quality.len()) && quality.bytes().all(|byte| byte.is_ascii_digit())
    }) {
        args["quality"] = json!(quality);
    }
    let format = match mode.as_str() {
        "audio" => text(source, "audioFormat")
            .filter(|format| matches!(format.as_str(), "mp3" | "m4a" | "opus" | "flac")),
        "video" => text(source, "videoFormat")
            .filter(|format| matches!(format.as_str(), "mp4" | "mkv" | "webm")),
        _ => None,
    };
    if let Some(format) = format {
        args["format"] = json!(format);
    }
    let custom_args = match source.get("customArgs") {
        Some(Value::String(text)) => split_custom_args(text),
        Some(Value::Array(items)) => items
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect(),
        _ => Vec::new(),
    };
    if !custom_args.is_empty() {
        args["customArgs"] = json!(custom_args);
    }
    Some(args)
}

/// Points a carrier row at the download the shell just started
/// for its retry: the row keeps its title and retry payload, but
/// its id and status become the running download's, so pause and
/// cancel reach the new job instead of the failed one.
fn apply_download_retry_started(data: &mut AppData, id: i64, new_id: i64) -> bool {
    let Some(carrier) = data.settings.get_mut("ytDlpDownloads") else {
        return false;
    };
    match carrier {
        Value::Object(map) => {
            let Some(key) = map
                .iter()
                .find(|(key, row)| {
                    row.get("id")
                        .and_then(Value::as_i64)
                        .unwrap_or_else(|| key.parse().unwrap_or(0))
                        == id
                })
                .map(|(key, _)| key.clone())
            else {
                return false;
            };
            let Some(mut row) = map.remove(&key) else {
                return false;
            };
            if let Value::Object(fields) = &mut row {
                fields.insert("id".to_owned(), json!(new_id));
                fields.insert("status".to_owned(), json!("downloading"));
            }
            map.insert(new_id.to_string(), row);
            true
        }
        Value::Array(rows) => match rows
            .iter_mut()
            .find(|row| row.get("id").and_then(Value::as_i64) == Some(id))
        {
            Some(Value::Object(fields)) => {
                fields.insert("id".to_owned(), json!(new_id));
                fields.insert("status".to_owned(), json!("downloading"));
                true
            }
            _ => false,
        },
        _ => false,
    }
}

/// Row ids a bulk download action fans out to, matching the
/// queue actions in the JavaScript: pause-all skips live
/// recordings, retry-all takes failed rows only.
fn download_bulk_targets(downloads: &[Download], action: &str) -> Vec<i64> {
    downloads
        .iter()
        .filter(|download| download.id > 0)
        .filter(|download| match action {
            "pause-all" => {
                matches!(
                    download.status.as_str(),
                    "queued" | "preparing" | "downloading" | "processing"
                ) && !download.live
            }
            "resume-all" => matches!(
                download.status.as_str(),
                "paused" | "pausing" | "interrupted"
            ),
            "retry-all" => download.status == "failed",
            _ => false,
        })
        .map(|download| download.id)
        .collect()
}

/// Restarts one download row through the shell and points the
/// carrier row at the new job when the shell confirms it started.
/// Download ids with a retry invoke in flight, so a double
/// click (or a second retry-all from a stale snapshot) cannot
/// start the same row twice and orphan the second job.
static DOWNLOAD_RETRIES_IN_FLIGHT: std::sync::LazyLock<
    std::sync::Mutex<std::collections::HashSet<i64>>,
> = std::sync::LazyLock::new(|| std::sync::Mutex::new(std::collections::HashSet::new()));

fn claim_download_retry(id: i64) -> bool {
    DOWNLOAD_RETRIES_IN_FLIGHT
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .insert(id)
}

fn release_download_retry(id: i64) {
    DOWNLOAD_RETRIES_IN_FLIGHT
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .remove(&id);
}

fn start_download_retry(data: RwSignal<AppData>, notice: RwSignal<String>, id: i64) {
    let Some(args) = data.with_untracked(|data| download_retry_args(data, id)) else {
        notice.set("This download has nothing to retry.".to_owned());
        return;
    };
    if !claim_download_retry(id) {
        notice.set("That download is already retrying.".to_owned());
        return;
    }
    notice.set("Asking the shell…".to_owned());
    invoke_shell(
        "ytdlp_download_start",
        args,
        Box::new(move |reply| {
            release_download_retry(id);
            match reply {
                Ok(reply) => match reply.get("id").and_then(Value::as_i64).filter(|id| *id > 0) {
                    Some(new_id) => {
                        data.update(|data| {
                            apply_download_retry_started(data, id, new_id);
                        });
                        notice.set("Retry started.".to_owned());
                    }
                    None => notice.set("The shell did not start the retry.".to_owned()),
                },
                Err(message) => notice.set(message),
            }
        }),
    );
}

/// Whether a `ytdlp_download_pause`/`resume`/`cancel` reply
/// confirms the action: the shell answers a plain bool, so
/// only `true` confirms. Any other `Ok` shape is a shell
/// mismatch, never a pretend success, like the move reply.
fn download_reply_confirmed(reply: &Result<Value, String>) -> bool {
    matches!(reply, Ok(Value::Bool(true)))
}

/// Fans one bulk pause/resume out to the per-row shell commands
/// and reports how many rows the shell confirmed, once every
/// reply is in.
fn run_download_bulk(
    data: RwSignal<AppData>,
    notice: RwSignal<String>,
    action: &str,
    targets: Vec<i64>,
) {
    let (row_action, verb) = match action {
        "pause-all" => ("pause", "paused"),
        _ => ("resume", "resumed"),
    };
    if targets.is_empty() {
        notice.set(format!("Nothing to {row_action}."));
        return;
    }
    let jobs: Vec<(i64, &'static str, Value)> = targets
        .into_iter()
        .filter_map(|id| {
            download_shell_command(row_action, id).map(|(command, args)| (id, command, args))
        })
        .collect();
    let total = jobs.len();
    notice.set(format!(
        "Asking the shell to {row_action} {total} downloads…"
    ));
    // (replies in, confirmed, last error)
    let progress = std::rc::Rc::new(std::cell::RefCell::new((0usize, 0usize, None::<String>)));
    for (id, command, args) in jobs {
        let progress = std::rc::Rc::clone(&progress);
        invoke_shell(
            command,
            args,
            Box::new(move |reply| {
                let confirmed = download_reply_confirmed(&reply);
                // Do not write the carrier status from the bulk
                // reply: the shell's yt-dlp-download snapshot owns
                // it (queued/pausing/downloading as they really
                // are). Writing "downloading"/"paused" here could
                // overwrite a queued snapshot that arrived first
                // and freeze a stale status while waiting for a
                // slot.
                let _ = (data, id);
                let mut progress = progress.borrow_mut();
                progress.0 += 1;
                if confirmed {
                    progress.1 += 1;
                }
                match reply {
                    Err(message) => progress.2 = Some(message),
                    // A non-bool reply confirmed nothing; name
                    // it in the summary instead of counting
                    // the row as done or silently unconfirmed.
                    Ok(value) if !matches!(value, Value::Bool(_)) => {
                        progress.2 = Some("The shell did not confirm the action.".to_owned());
                    }
                    Ok(_) => {}
                }
                if progress.0 == total {
                    let mut message = format!("{} of {total} downloads {verb}.", progress.1);
                    if let Some(error) = &progress.2 {
                        message.push_str(&format!(" Last error: {error}"));
                    }
                    notice.set(message);
                }
            }),
        );
    }
}

/// List-only download actions applied to the `ytDlpDownloads`
/// carrier (map keyed by id, or array of rows): `clear` removes the
/// row, `cancelled` marks it after the shell confirms the cancel,
/// `clear-failed` drops failed/canceled/skipped/missing rows, and
/// `move-earlier`/`move-later` swap `queuePosition` with the
/// neighboring queued row (the `move` action in
/// `src/main/ytDlpDownloads.js`, peers ordered by
/// `compareQueuedDownloads`). Returns whether anything changed.
/// File deletion is not here: that is the shell's
/// `download_remove`. The move edits the carrier here and the
/// shell command `ytdlp_download_move` swaps the same order in
/// the shell queue, whose drain follows `queuePosition`.
fn apply_download_list_action(data: &mut AppData, id: i64, action: &str) -> bool {
    let Some(carrier) = data.settings.get_mut("ytDlpDownloads") else {
        return false;
    };
    if let Some(delta) = match action {
        "move-earlier" => Some(-1isize),
        "move-later" => Some(1),
        _ => None,
    } {
        return move_download_in_carrier(carrier, id, delta);
    }
    let row_id = |key: &str, row: &Value| {
        row.get("id")
            .and_then(Value::as_i64)
            .unwrap_or_else(|| key.parse().unwrap_or(0))
    };
    let clearable = |row: &Value| {
        matches!(
            row.get("status").and_then(Value::as_str),
            Some("failed" | "cancelled" | "skipped")
        ) || (row.get("status").and_then(Value::as_str) == Some("completed")
            && row.get("availability").and_then(Value::as_str) == Some("missing"))
    };
    match carrier {
        Value::Object(map) => match action {
            "clear" => {
                let before = map.len();
                map.retain(|key, row| row_id(key, row) != id);
                map.len() != before
            }
            status @ ("cancelled" | "paused" | "downloading") => match map
                .iter_mut()
                .find(|(key, row)| row_id(key, row) == id)
                .map(|(_, row)| row)
            {
                Some(Value::Object(row)) => {
                    row.insert("status".to_owned(), json!(status));
                    true
                }
                _ => false,
            },
            "clear-failed" => {
                let before = map.len();
                map.retain(|_, row| !clearable(row));
                map.len() != before
            }
            _ => false,
        },
        Value::Array(rows) => match action {
            "clear" => {
                let before = rows.len();
                rows.retain(|row| row_id("", row) != id);
                rows.len() != before
            }
            status @ ("cancelled" | "paused" | "downloading") => {
                match rows.iter_mut().find(|row| row_id("", row) == id) {
                    Some(Value::Object(row)) => {
                        row.insert("status".to_owned(), json!(status));
                        true
                    }
                    _ => false,
                }
            }
            "clear-failed" => {
                let before = rows.len();
                rows.retain(|row| !clearable(row));
                rows.len() != before
            }
            _ => false,
        },
        _ => false,
    }
}

/// Merges one shell download snapshot (`yt-dlp-download` event or
/// `ytdlp_download_list` row) into the `ytDlpDownloads` carrier:
/// live fields overwrite, carrier-only fields (title, files,
/// retry payload) stay. A job the carrier does not know yet (a
/// restored queue after relaunch) gets its own row, so it shows
/// instead of running invisibly. Returns whether anything changed.
fn apply_download_snapshot(data: &mut AppData, snapshot: &Value) -> bool {
    let Some(id) = snapshot
        .get("id")
        .and_then(Value::as_i64)
        .filter(|id| *id > 0)
    else {
        return false;
    };
    if snapshot.get("status").and_then(Value::as_str).is_none() {
        return false;
    }
    const LIVE_FIELDS: &[&str] = &[
        "status",
        "started",
        "queuePosition",
        "percent",
        "speed",
        "eta",
        "destination",
        "destinationCount",
        "destinations",
        "errorMessage",
        "hasLog",
        "mode",
        "videoId",
        "playlistId",
    ];
    let carrier = data
        .settings
        .entry("ytDlpDownloads".to_owned())
        .or_insert_with(|| json!({}));
    if !matches!(carrier, Value::Object(_) | Value::Array(_)) {
        *carrier = json!({});
    }
    let row_id = |key: &str, row: &Value| {
        row.get("id")
            .and_then(Value::as_i64)
            .unwrap_or_else(|| key.parse().unwrap_or(0))
    };
    let row = match carrier {
        Value::Object(map) => {
            let key = map
                .iter()
                .find(|(key, row)| row_id(key, row) == id)
                .map(|(key, _)| key.clone())
                .unwrap_or_else(|| id.to_string());
            map.entry(key).or_insert_with(|| json!({ "id": id }))
        }
        Value::Array(rows) => {
            let at = rows
                .iter()
                .position(|row| row_id("", row) == id)
                .unwrap_or_else(|| {
                    rows.push(json!({ "id": id }));
                    rows.len() - 1
                });
            &mut rows[at]
        }
        _ => return false,
    };
    let Value::Object(fields) = row else {
        return false;
    };
    let mut changed = false;
    for field in LIVE_FIELDS {
        if let Some(value) = snapshot.get(field) {
            // An empty shell value must not erase a carrier value
            // (a job built before its request was stored).
            // A null error/speed/eta/destination is the shell
            // clearing it; a null mode/videoId is just absent.
            if (matches!(value, Value::Null)
                && !matches!(*field, "errorMessage" | "speed" | "eta" | "destination"))
                || value.as_str() == Some("")
                || (field == &"destinations"
                    && value.as_array().is_some_and(|items| items.is_empty())
                    && fields
                        .get("destinations")
                        .and_then(Value::as_array)
                        .is_some_and(|items| !items.is_empty()))
            {
                continue;
            }
            if fields.get(*field) != Some(value) {
                fields.insert((*field).to_owned(), value.clone());
                changed = true;
            }
        }
    }
    if fields.get("id").and_then(Value::as_i64) != Some(id) {
        fields.insert("id".to_owned(), json!(id));
        changed = true;
    }
    changed
}

/// Swaps one queued row's `queuePosition` (falling back to its id,
/// as the JavaScript does) with the peer `delta` places away.
/// Peers are the rows still waiting: `queued`, or `paused` before
/// they ever started. A row at the edge, or not waiting, does not
/// move.
fn move_download_in_carrier(carrier: &mut Value, id: i64, delta: isize) -> bool {
    let mut rows: Vec<(i64, &mut Value)> = match carrier {
        Value::Object(map) => map
            .iter_mut()
            .map(|(key, row)| (key.parse().unwrap_or(0), row))
            .collect(),
        Value::Array(rows) => rows.iter_mut().map(|row| (0, row)).collect(),
        _ => return false,
    };
    let row_id =
        |fallback: i64, row: &Value| row.get("id").and_then(Value::as_i64).unwrap_or(fallback);
    let mut peers: Vec<usize> = rows
        .iter()
        .enumerate()
        .filter(|(_, (_, row))| {
            matches!(
                row.get("status").and_then(Value::as_str),
                Some("queued" | "paused")
            ) && row.get("started").and_then(Value::as_bool) != Some(true)
        })
        .map(|(index, _)| index)
        .collect();
    peers.sort_by_key(|&index| {
        let (fallback, row) = &rows[index];
        let id = row_id(*fallback, row);
        (
            row.get("queuePosition")
                .and_then(Value::as_i64)
                .unwrap_or(id),
            id,
        )
    });
    let Some(at) = peers
        .iter()
        .position(|&index| row_id(rows[index].0, rows[index].1) == id)
    else {
        return false;
    };
    let Some(&other) = peers.get(at.wrapping_add_signed(delta)) else {
        return false;
    };
    let position = |index: usize, rows: &[(i64, &mut Value)]| {
        let (fallback, row) = &rows[index];
        row.get("queuePosition")
            .and_then(Value::as_i64)
            .unwrap_or_else(|| row_id(*fallback, row))
    };
    // Duplicate positions (restored/hand-edited carrier) would
    // make every swap a no-op forever; renumber peers in their
    // current order first, like the shell's move does.
    let mut positions: Vec<i64> = peers.iter().map(|&index| position(index, &rows)).collect();
    positions.sort_unstable();
    if positions.windows(2).any(|pair| pair[0] == pair[1]) {
        let base = positions[0].min(i64::MAX - peers.len() as i64);
        for (rank, &index) in peers.iter().enumerate() {
            if let Value::Object(row) = &mut *rows[index].1 {
                row.insert("queuePosition".to_owned(), json!(base + rank as i64));
            }
        }
    }
    let (mine, theirs) = (position(peers[at], &rows), position(other, &rows));
    debug_assert_ne!(mine, theirs);
    for (index, value) in [(peers[at], theirs), (other, mine)] {
        if let Value::Object(row) = &mut *rows[index].1 {
            row.insert("queuePosition".to_owned(), json!(value));
        }
    }
    true
}

/// Cast menu options from the shell's `cast_discover` reply
/// (`[{id, name, address}]`); rows without an id cannot be chosen
/// and are dropped, a missing name falls back to the id.
fn cast_options_from_discover(reply: &Value) -> Vec<CastOption> {
    reply
        .as_array()
        .map(|devices| {
            devices
                .iter()
                .filter_map(|device| {
                    let id = device.get("id").and_then(Value::as_str)?;
                    if id.is_empty() {
                        return None;
                    }
                    let name = device
                        .get("name")
                        .and_then(Value::as_str)
                        .filter(|name| !name.is_empty())
                        .unwrap_or(id);
                    Some(CastOption {
                        label: name.to_owned(),
                        value: id.to_owned(),
                        disabled: false,
                        active: false,
                        divider: false,
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

/// The DLNA media URL for a watch document: the tallest complete
/// MP4 from `formatStreams` (adaptive formats need separate audio,
/// which the shell cannot mux yet). `None` means nothing castable,
/// and the caller says so instead of starting a doomed session.
fn cast_media_url(doc: &Value) -> Option<String> {
    let formats: Vec<CastFormat> = doc
        .get("formatStreams")
        .and_then(Value::as_array)
        .map(|streams| {
            streams
                .iter()
                .filter_map(|stream| {
                    let url = stream.get("url").and_then(Value::as_str)?;
                    let mime_type = stream
                        .get("type")
                        .or_else(|| stream.get("mimeType"))
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_owned();
                    let height = stream
                        .get("height")
                        .and_then(Value::as_i64)
                        .or_else(|| {
                            stream
                                .get("qualityLabel")
                                .or_else(|| stream.get("quality"))
                                .and_then(Value::as_str)
                                .and_then(|label| label.split('p').next())
                                .and_then(|height| height.trim().parse().ok())
                        })
                        .unwrap_or(0);
                    Some(CastFormat {
                        mime_type,
                        url: url.to_owned(),
                        height,
                        requires_separate_audio: false,
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    select_dlna_source(&formats).map(|source| source.url)
}

/// The `remote_cast_start` arguments for a chosen Google Cast
/// or FCast receiver, mirroring the DLNA `cast_start` fields
/// plus the protocol id the shell parses. `None` for DLNA,
/// which keeps its own command.
fn remote_cast_start_args(
    protocol: &str,
    device_id: &str,
    media_url: &str,
    title: &str,
) -> Option<Value> {
    matches!(protocol, "google" | "fcast").then(|| {
        json!({
            "protocol": protocol,
            "deviceId": device_id,
            "mediaUrl": media_url,
            "title": title,
        })
    })
}

/// A remote cast reply as a result: the shell answers session
/// failures in-band as `{error, errorCode}`, so an `Ok` reply
/// carrying `error` is a failure with that message, never a
/// pretend success. A start's `castId` is returned for the
/// later status/control/stop calls; other replies return
/// `None` here.
fn remote_cast_reply(reply: Result<Value, String>) -> Result<Option<String>, String> {
    let reply = reply?;
    if let Some(error) = document_error(&reply) {
        return Err(error);
    }
    Ok(reply
        .get("castId")
        .and_then(Value::as_str)
        .filter(|id| !id.is_empty())
        .map(str::to_owned))
}

/// A `remote_cast_status`/`remote_cast_control` reply as media
/// state: in-band `{error}` and transport failures are errors,
/// a disconnected session is `None`, never a pretend state.
fn cast_media_reply(reply: Result<Value, String>) -> Result<Option<CastMediaState>, String> {
    Ok(match cast_media_state_from_value(&reply?)? {
        Some(state) if state.connected => Some(state),
        _ => None,
    })
}

/// Drops one remote cast session everywhere it shows: picker
/// state, stored session id, and the media controls when they
/// belong to this protocol.
fn clear_remote_cast_session(
    cast_states: RwSignal<Vec<CastProtocolState>>,
    cast_ids: RwSignal<Vec<(String, String)>>,
    cast_media: RwSignal<Option<(String, CastMediaState)>>,
    protocol: &str,
) {
    cast_states.update(|states| {
        if let Some(state) = states
            .iter_mut()
            .find(|state| state.protocol.id() == protocol)
        {
            state.busy = false;
            state.casting = false;
            for option in &mut state.options {
                option.active = false;
            }
        }
    });
    cast_ids.update(|ids| ids.retain(|(id_protocol, _)| id_protocol != protocol));
    cast_media.update(|media| {
        if media
            .as_ref()
            .is_some_and(|(media_protocol, _)| media_protocol == protocol)
        {
            *media = None;
        }
    });
}

/// One status/control round trip for a remote cast session.
/// The busy flag guards double clicks and is always released;
/// a fresh state fills the controls, a disconnected reply
/// clears the session like a stop, and an error is shown
/// without dropping the session. A reply for a session that
/// was stopped (or superseded) meanwhile is ignored.
#[allow(clippy::too_many_arguments)]
fn request_cast_media(
    command: &'static str,
    args: Value,
    protocol: String,
    cast_states: RwSignal<Vec<CastProtocolState>>,
    cast_ids: RwSignal<Vec<(String, String)>>,
    cast_media: RwSignal<Option<(String, CastMediaState)>>,
    cast_error: RwSignal<String>,
    cast_control_busy: RwSignal<bool>,
) {
    if cast_control_busy.get_untracked() {
        return;
    }
    cast_control_busy.set(true);
    invoke_shell(
        command,
        args,
        Box::new(move |reply| {
            cast_control_busy.set(false);
            let registered = cast_ids
                .with_untracked(|ids| ids.iter().any(|(id_protocol, _)| id_protocol == &protocol));
            if !registered {
                return;
            }
            match cast_media_reply(reply) {
                Ok(Some(state)) => {
                    cast_media.update(|media| {
                        if media
                            .as_ref()
                            .is_none_or(|(media_protocol, _)| media_protocol == &protocol)
                        {
                            *media = Some((protocol.clone(), state));
                        }
                    });
                    cast_error.set(String::new());
                }
                Ok(None) => {
                    clear_remote_cast_session(cast_states, cast_ids, cast_media, &protocol);
                    cast_error.set("Cast session disconnected.".to_owned());
                }
                Err(message) => cast_error.set(message),
            }
        }),
    );
}

/// DeArrow correction and SponsorBlock segments fetched for one
/// watch page, merged into its `WatchInfo` (document-supplied
/// values win; these only fill gaps).
#[derive(Clone, Debug, Default, PartialEq)]
struct SponsorData {
    correction: Option<crate::player::Correction>,
    segments: Vec<crate::player::SponsorSegment>,
    policy: crate::player::SponsorSkipPolicy,
    /// Community chapters fetched after the watch document was
    /// Ready, and the video+setting stamp that asked for them:
    /// a late answer whose stamp no longer matches is dropped.
    chapters: Vec<crate::player::Chapter>,
    chapters_key: Option<String>,
}

type SponsorCache = RwSignal<Option<(String, SponsorData)>>;

/// SponsorBlock categories to ask for: the player's
/// `SPONSORBLOCK_CATEGORIES`, minus any whose
/// `sponsorBlock<Category>.skip` setting is `doNothing` (the JS
/// `sponsorSkips` seek-bar rule). A missing setting means the
/// shell did not merge defaults, so the category stays in.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
fn sponsor_categories(data: &AppData) -> Vec<&'static str> {
    SPONSOR_CATEGORY_KEYS
        .into_iter()
        .filter(|(_, key)| {
            data.setting(key)
                .and_then(|value| value.get("skip"))
                .and_then(Value::as_str)
                != Some("doNothing")
        })
        .map(|(category, _)| category)
        .collect()
}

/// SponsorBlock category → its `sponsorBlock<Category>` setting.
const SPONSOR_CATEGORY_KEYS: [(&str, &str); 10] = [
    ("sponsor", "sponsorBlockSponsor"),
    ("selfpromo", "sponsorBlockSelfPromo"),
    ("interaction", "sponsorBlockInteraction"),
    ("intro", "sponsorBlockIntro"),
    ("outro", "sponsorBlockOutro"),
    ("preview", "sponsorBlockRecap"),
    ("hook", "sponsorBlockHook"),
    ("music_offtopic", "sponsorBlockMusicOffTopic"),
    ("filler", "sponsorBlockFiller"),
    ("poi_highlight", "sponsorBlockHighlight"),
];

/// The per-category skip policy the player enforces. A missing
/// or unknown `skip` value means the shell did not merge
/// defaults, so the `settingsDefaults.js` choice applies:
/// `sponsor` auto-skips, the rest prompt.
fn sponsor_skip_policy(data: &AppData) -> crate::player::SponsorSkipPolicy {
    let mut policy = crate::player::SponsorSkipPolicy {
        auto: Vec::new(),
        prompt: Vec::new(),
    };
    for (category, key) in SPONSOR_CATEGORY_KEYS {
        match data
            .setting(key)
            .and_then(|value| value.get("skip"))
            .and_then(Value::as_str)
        {
            Some("autoSkip") => policy.auto.push(category.to_owned()),
            Some("promptToSkip") => policy.prompt.push(category.to_owned()),
            Some("doNothing") => {}
            _ if category == "sponsor" => policy.auto.push(category.to_owned()),
            _ => policy.prompt.push(category.to_owned()),
        }
    }
    policy
}

/// The DeArrow/SponsorBlock data for a watch page, starting the
/// fetch on first sight of the video (in parallel with the route
/// fetch, so it usually lands before the document renders).
/// Reading the cache subscribes the caller, so a late answer
/// re-renders the watch page with the merged data, like the
/// comments fetch. Settings gate every request through
/// `crate::data`; with all toggles off nothing is fetched. A
/// failed request leaves that half empty for this video (the JS
/// logs and moves on) instead of erroring the watch page.
fn sponsor_fetch(cache: SponsorCache, video_id: &str, snapshot: &AppData) -> SponsorData {
    let policy = sponsor_skip_policy(snapshot);
    let key = format!(
        "{video_id}|{}|{}|{}|{policy:?}",
        snapshot.setting_bool("useSponsorBlock", false),
        snapshot.setting_bool("useDeArrowTitles", false),
        snapshot.setting_bool("useDeArrowThumbnails", false),
    );
    if let Some((cached_key, data)) = cache.get() {
        if cached_key == key {
            return data;
        }
    }
    cache.set(Some((
        key.clone(),
        SponsorData {
            policy: policy.clone(),
            ..Default::default()
        },
    )));
    #[cfg(target_arch = "wasm32")]
    start_sponsor_fetch(cache, key, video_id.to_owned(), snapshot.clone());
    #[cfg(not(target_arch = "wasm32"))]
    let _ = (cache, key);
    SponsorData {
        policy,
        ..Default::default()
    }
}

/// The SponsorBlock/DeArrow hash prefix of a video id
/// (`getVideoHash`): WebCrypto SHA-256, handed to `done` as the
/// prefix `crate::data` builds its requests from. No window or
/// no WebCrypto means no fetch, like a failed request.
#[cfg(target_arch = "wasm32")]
fn video_hash_prefix(video_id: String, done: Box<dyn FnOnce(String)>) {
    use leptos::web_sys::js_sys::Uint8Array;
    use wasm_bindgen::JsValue;

    let Some(window) = leptos::web_sys::window().map(JsValue::from) else {
        return;
    };
    let digest = promise::get(&window, "crypto")
        .and_then(|crypto| promise::get(&crypto, "subtle"))
        .and_then(|subtle| {
            let bytes = Uint8Array::from(video_id.as_bytes());
            promise::call(
                &subtle,
                "digest",
                &[JsValue::from_str("SHA-256"), JsValue::from(bytes)],
            )
            .ok()
        });
    let Some(digest) = digest else {
        // No WebCrypto (or the digest call itself refused):
        // SponsorBlock/DeArrow stay off for this video, and
        // the console says why instead of the features just
        // never appearing.
        log_console_warn("SponsorBlock video hash unavailable");
        return;
    };
    let done = promise::share(done);
    promise::then(
        &digest,
        Box::new(move |buffer| {
            let prefix = crate::player::hash_prefix(&Uint8Array::new(&buffer).to_vec());
            promise::finish(&done, prefix);
            JsValue::UNDEFINED
        }),
        Box::new(|_| log_console_warn("SponsorBlock video hash failed")),
    );
}

/// WASM side of [`sponsor_fetch`]: digest the video id, build
/// the requests `crate::data` allows, fetch both as text, and
/// merge each parsed answer into the cache entry while it is
/// still this video's.
#[cfg(target_arch = "wasm32")]
fn start_sponsor_fetch(cache: SponsorCache, key: String, video_id: String, snapshot: AppData) {
    video_hash_prefix(
        video_id.clone(),
        Box::new(move |prefix| {
            if let Some(request) = dearrow_branding_request(&snapshot, &prefix) {
                let (cache, key, video_id) = (cache, key.clone(), video_id.clone());
                fetch_body(
                    request.url,
                    "text",
                    MAX_JSON_BODY_BYTES,
                    None,
                    Box::new(move |result| {
                        // The JS logs a failed DeArrow fetch and
                        // moves on; do the same instead of
                        // dropping it with the correction.
                        let (status, body) = match result {
                            Ok(answer) => answer,
                            Err(message) => {
                                log_console_warn(&format!("DeArrow fetch failed: {message}"));
                                return;
                            }
                        };
                        let Some(body) = body.as_string() else {
                            log_console_warn("DeArrow fetch failed: response was not text");
                            return;
                        };
                        match branding_response(status as u16, &body, &video_id) {
                            Ok(correction) => cache.update(|cached| {
                                if let Some((cached_key, data)) = cached {
                                    if *cached_key == key {
                                        data.correction = Some(correction);
                                    }
                                }
                            }),
                            Err(message) => {
                                log_console_warn(&format!("DeArrow fetch failed: {message}"));
                            }
                        }
                    }),
                );
            }
            let categories = sponsor_categories(&snapshot);
            if let Some(request) = sponsor_segments_request(&snapshot, &prefix, &categories, &[]) {
                fetch_body(
                    request.url,
                    "text",
                    MAX_JSON_BODY_BYTES,
                    None,
                    Box::new(move |result| {
                        // The JS logs a failed SponsorBlock
                        // fetch and moves on; do the same
                        // instead of dropping it with the
                        // segments. A 404 is an empty list
                        // inside `segments_response`, not an
                        // error, so this stays quiet then.
                        let (status, body) = match result {
                            Ok(answer) => answer,
                            Err(message) => {
                                log_console_warn(&format!("SponsorBlock fetch failed: {message}"));
                                return;
                            }
                        };
                        let Some(body) = body.as_string() else {
                            log_console_warn("SponsorBlock fetch failed: response was not text");
                            return;
                        };
                        // fetch_body does not carry statusText; the
                        // plain-text reason in the body is the
                        // message that matters.
                        match segments_response(status as u16, "", &body, &video_id) {
                            Ok(segments) => cache.update(|cached| {
                                if let Some((cached_key, data)) = cached {
                                    if *cached_key == key {
                                        data.segments = segments;
                                    }
                                }
                            }),
                            Err(message) => {
                                log_console_warn(&format!("SponsorBlock fetch failed: {message}"));
                            }
                        }
                    }),
                );
            }
        }),
    );
}

/// The stamp a community-chapters fetch is keyed by: the video
/// plus every setting that can change its answer, so toggling
/// SponsorBlock, hiding chapters, or pointing at another
/// SponsorBlock server asks again instead of serving the old
/// answer, and another video never inherits it.
fn sponsor_chapters_key(video_id: &str, snapshot: &AppData) -> String {
    format!(
        "{video_id}|chapters|{}|{}|{}",
        snapshot.setting_bool("useSponsorBlock", false),
        snapshot.setting_bool("hideChapters", false),
        snapshot.setting_str("sponsorBlockUrl", ""),
    )
}

/// Marks `key` as the chapters fetch in flight (or done) on
/// this entry; `false` when it already was, so a re-render
/// never refetches. A new stamp clears the old chapters: they
/// belonged to the old video or setting.
fn begin_sponsor_chapters(data: &mut SponsorData, key: &str) -> bool {
    if data.chapters_key.as_deref() == Some(key) {
        return false;
    }
    data.chapters_key = Some(key.to_owned());
    data.chapters.clear();
    true
}

/// Lands a chapters answer only while its stamp is still the
/// entry's: the user moved to another video or changed a
/// setting meanwhile, and the stale answer is dropped whole.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
fn finish_sponsor_chapters(
    data: &mut SponsorData,
    key: &str,
    chapters: Vec<crate::player::Chapter>,
) -> bool {
    if data.chapters_key.as_deref() != Some(key) {
        return false;
    }
    data.chapters = chapters;
    true
}

/// SponsorBlock community chapters for a Ready watch document
/// (`getSponsorBlockCommunityChapters`), fetched only now that
/// the document says whether it has chapters of its own, is
/// live, and how long it is: the planner in `crate::data`
/// refuses every case the document already answers, and
/// `WatchInfo::apply_fetched_chapters` re-checks on merge.
/// Reading the cache subscribes the caller, so the answer
/// re-renders the watch page with the chapters merged; a
/// failed fetch leaves the page chapterless, like the JS.
fn sponsor_chapters_fetch(
    cache: SponsorCache,
    video_id: &str,
    snapshot: &AppData,
    info: &WatchInfo,
) -> Vec<crate::player::Chapter> {
    let key = sponsor_chapters_key(video_id, snapshot);
    // The document gates, before any digest or request: a page
    // with chapters, a live video, hidden chapters, or an
    // unknown length never asks. Nothing is stamped, so a
    // setting change that opens a gate asks on that render.
    if !info.chapters.is_empty() || info.is_live || info.hide_chapters || info.length_seconds <= 0 {
        return Vec::new();
    }
    let mut start = false;
    let chapters = match cache.get() {
        Some((sponsor_key, mut data)) => {
            start = begin_sponsor_chapters(&mut data, &key);
            if start {
                // The sponsor entry keeps its own key; only
                // the chapters stamp inside it moved.
                cache.set(Some((sponsor_key, data)));
                Vec::new()
            } else {
                data.chapters
            }
        }
        None => Vec::new(),
    };
    if start {
        #[cfg(target_arch = "wasm32")]
        start_sponsor_chapters_fetch(
            cache,
            key,
            video_id.to_owned(),
            snapshot.clone(),
            info.length_seconds,
        );
        #[cfg(not(target_arch = "wasm32"))]
        let _ = (cache, key, video_id, snapshot);
    }
    chapters
}

/// WASM side of [`sponsor_chapters_fetch`]: digest, the
/// planner's request, and the parsed answer back under its
/// stamp. `chapters_response` also gets the requested video as
/// the current one: the stamp check in
/// [`finish_sponsor_chapters`] is the stale guard here, since
/// the entry it lands on is replaced whole on navigation.
#[cfg(target_arch = "wasm32")]
fn start_sponsor_chapters_fetch(
    cache: SponsorCache,
    key: String,
    video_id: String,
    snapshot: AppData,
    length_seconds: i64,
) {
    video_hash_prefix(
        video_id.clone(),
        Box::new(move |prefix| {
            let Some(request) =
                sponsor_chapters_request(&snapshot, &prefix, false, false, false, length_seconds)
            else {
                return;
            };
            fetch_body(
                request.url,
                "text",
                MAX_JSON_BODY_BYTES,
                None,
                Box::new(move |result| {
                    // Like the segments fetch: log and leave
                    // the page chapterless, never drop the
                    // failure with the chapters. A 404 is an
                    // empty list inside `chapters_response`.
                    let (status, body) = match result {
                        Ok(answer) => answer,
                        Err(message) => {
                            log_console_warn(&format!(
                                "SponsorBlock chapters fetch failed: {message}"
                            ));
                            return;
                        }
                    };
                    let Some(body) = body.as_string() else {
                        log_console_warn(
                            "SponsorBlock chapters fetch failed: response was not text",
                        );
                        return;
                    };
                    match chapters_response(
                        status as u16,
                        "",
                        &body,
                        &video_id,
                        &video_id,
                        length_seconds,
                    ) {
                        Ok(chapters) => cache.update(|cached| {
                            if let Some((_, data)) = cached {
                                finish_sponsor_chapters(data, &key, chapters);
                            }
                        }),
                        Err(message) => {
                            log_console_warn(&format!(
                                "SponsorBlock chapters fetch failed: {message}"
                            ));
                        }
                    }
                }),
            );
        }),
    );
}

/// YouTube live chat for one watch page: the rows shown, the
/// failure that stopped polling (rows already shown stay), and
/// whether a poll is still running. Keyed by video plus the
/// settings that gate it, like the sponsor cache; leaving the
/// video clears it (see the expiry effect in `App`), which is
/// also what stops the poll loop. `expected` is the watch
/// document saying live or upcoming, so its loading and error
/// notes show; a replay is only known once `/next` answers
/// (`is_replay`, then `available`), and until then a probe of
/// an ordinary video stays silent instead of flashing a panel
/// it may never fill.
#[derive(Clone, Debug, Default, PartialEq)]
struct LiveChatState {
    key: String,
    messages: Vec<opentubex_core::live_chat_message_text::ParsedLiveChatComment>,
    error: Option<String>,
    pending: bool,
    expected: bool,
    is_replay: bool,
    available: bool,
}

type LiveChatCache = RwSignal<Option<LiveChatState>>;

/// One thing a live-chat page said, in page order: a removal
/// after an add in the same page must land after it.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
enum LiveChatEvent {
    Add(Box<opentubex_core::live_chat_message_text::ParsedLiveChatComment>),
    Remove(opentubex_core::live_chat_removal::LiveChatRemoval),
}

fn live_chat_key(video_id: &str, snapshot: &AppData) -> String {
    format!(
        "{video_id}|livechat|{}|{}|{}",
        snapshot.setting_bool("hideLiveChat", false),
        snapshot.setting_bool("hideLiveChatReplay", false),
        snapshot.setting_str("innertubeClientVersion", ""),
    )
}

/// An upcoming stream per the watch document: Invidious'
/// `isUpcoming`, or the raw `/player` `videoDetails.isUpcoming`
/// a document that kept it carries. The normalized Innertube
/// document drops both, so an upcoming stream there is found
/// by the `/next` probe instead and only its error note is
/// lost, never the chat.
fn live_chat_doc_upcoming(doc: &Value) -> bool {
    doc.get("isUpcoming").and_then(Value::as_bool) == Some(true)
        || doc
            .get("videoDetails")
            .and_then(|details| details.get("isUpcoming"))
            .and_then(Value::as_bool)
            == Some(true)
}

/// Whether a `/next` `liveChatRenderer` is a replay of an ended
/// stream (`isReplay`, the flag youtubei.js reads into
/// `livechat.is_replay`) rather than a live or upcoming chat.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
fn live_chat_renderer_is_replay(renderer: &Value) -> bool {
    renderer.get("isReplay").and_then(Value::as_bool) == Some(true)
}

/// A continuation token the shell may hand back to Innertube:
/// the same bound `crate::data` puts on paging tokens (16 KiB,
/// no whitespace or controls an oversized or smuggled token
/// would carry).
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
fn valid_live_chat_continuation(token: &str) -> bool {
    !token.is_empty()
        && token.len() <= 16 * 1024
        && !token.chars().any(|c| c.is_whitespace() || c.is_control())
}

/// One Innertube POST for live chat, built here because
/// `crate::data` has no live-chat planner yet: only the three
/// endpoints the chat needs (`/next` for the first
/// continuation, `/live_chat/get_live_chat` to poll a live or
/// upcoming chat, `/live_chat/get_live_chat_replay` for an
/// ended stream's replay), the session context
/// `innertube_context_from_settings` resolved, and the caller's
/// fields. In the Tauri shell the request rides the shell's
/// allowlisted `innertube_fetch` command (`next` /
/// `live_chat/get_live_chat` / `live_chat/get_live_chat_replay`,
/// see [`fetch_live_chat`]); on the plain web the POST below is
/// the transport, and where CORS stops it the panel shows that
/// failure instead of an empty chat. An API key outside the key
/// charset is left off rather than encoded into a different
/// key, on either transport.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
fn live_chat_request(
    context: &InnertubeContext,
    endpoint: &str,
    fields: Value,
) -> Option<crate::data::InnertubeRequest> {
    if !matches!(
        endpoint,
        "/next" | "/live_chat/get_live_chat" | "/live_chat/get_live_chat_replay"
    ) {
        return None;
    }
    let mut client = serde_json::Map::new();
    client.insert(
        "clientName".into(),
        Value::String(context.client_name.clone()),
    );
    client.insert(
        "clientVersion".into(),
        Value::String(context.client_version.clone()),
    );
    client.insert("hl".into(), Value::String(context.hl.clone()));
    client.insert("gl".into(), Value::String(context.gl.clone()));
    if let Some(visitor) = &context.visitor_data {
        client.insert("visitorData".into(), Value::String(visitor.clone()));
    }
    let mut body = serde_json::Map::new();
    body.insert("context".into(), serde_json::json!({ "client": client }));
    if let Value::Object(fields) = fields {
        body.extend(fields);
    }
    let mut url =
        format!("https://www.youtube.com/youtubei/v1{endpoint}?prettyPrint=false&alt=json");
    if let Some(api_key) = context.api_key.as_deref().filter(|key| valid_api_key(key)) {
        url.push_str("&key=");
        url.push_str(api_key);
    }
    let mut headers = vec![
        ("Accept".to_owned(), "*/*".to_owned()),
        ("Content-Type".to_owned(), "application/json".to_owned()),
        (
            "X-Youtube-Client-Version".to_owned(),
            context.client_version.clone(),
        ),
    ];
    if let Some(name_id) = context
        .client_name_id
        .clone()
        .or_else(|| (context.client_name == "WEB").then(|| "1".to_owned()))
    {
        headers.push(("X-Youtube-Client-Name".to_owned(), name_id));
    }
    if let Some(visitor) = &context.visitor_data {
        headers.push(("X-Goog-Visitor-Id".to_owned(), visitor.clone()));
    }
    Some(crate::data::InnertubeRequest {
        url,
        headers,
        body: Value::Object(body),
    })
}

/// A session API key in the charset both transports accept
/// (the shell rejects anything else instead of forwarding
/// it into the `key` query parameter).
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
fn valid_api_key(key: &str) -> bool {
    !key.is_empty()
        && key
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
}

/// Arguments for the shell's `innertube_fetch` command for
/// one live-chat request: the allowlisted endpoint name
/// (no leading slash, like `player`/`search`/`browse`), the
/// body [`live_chat_request`] built, and the session API
/// key when it passes [`valid_api_key`]. `None` for any
/// other endpoint, so the caller never invokes blindly.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
fn live_chat_shell_args(
    context: &InnertubeContext,
    endpoint: &str,
    request: &crate::data::InnertubeRequest,
) -> Option<Value> {
    let endpoint = match endpoint {
        "/next" => "next",
        "/live_chat/get_live_chat" => "live_chat/get_live_chat",
        "/live_chat/get_live_chat_replay" => "live_chat/get_live_chat_replay",
        _ => return None,
    };
    Some(json!({
        "endpoint": endpoint,
        "body": request.body,
        "apiKey": context.api_key.as_deref().filter(|key| valid_api_key(key)),
    }))
}

/// One live-chat Innertube POST: the shell's CORS-free
/// `innertube_fetch` in Tauri, the direct web POST
/// otherwise (the plain-web path, unchanged).
#[cfg(target_arch = "wasm32")]
fn fetch_live_chat(
    shell_args: Option<Value>,
    request: crate::data::InnertubeRequest,
    done: Box<dyn FnOnce(Result<Value, String>)>,
) {
    if in_tauri_shell() {
        if let Some(args) = shell_args {
            invoke_shell("innertube_fetch", args, done);
            return;
        }
    }
    fetch_post_json(request, done);
}

/// Innertube text as plain text for the chat rows: `simpleText`,
/// or runs joined (an emoji run contributes its shortcut, the
/// text form a plain row can show).
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
fn live_chat_text(value: Option<&Value>) -> String {
    let Some(value) = value else {
        return String::new();
    };
    if let Some(text) = value.get("simpleText").and_then(Value::as_str) {
        return text.to_owned();
    }
    value
        .get("runs")
        .and_then(Value::as_array)
        .map(|runs| {
            runs.iter()
                .take(100)
                .map(|run| {
                    run.get("text")
                        .and_then(Value::as_str)
                        .or_else(|| {
                            run.get("emoji")
                                .and_then(|emoji| emoji.get("shortcuts"))
                                .and_then(Value::as_array)
                                .and_then(|shortcuts| shortcuts.first())
                                .and_then(Value::as_str)
                        })
                        .unwrap_or_default()
                })
                .collect::<String>()
        })
        .unwrap_or_default()
}

/// The first continuation a `continuations` array hands on,
/// with its poll delay: any `*ContinuationData` entry
/// (`reload`, `timed`, `invalidation`, `playerSeek`) carrying
/// a token that passes the bound. The delay clamps to
/// 1-30 seconds; a missing one polls at 5, youtubei.js's
/// live-chat cadence.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
fn live_chat_continuation(value: Option<&Value>) -> Option<(String, u32)> {
    value?
        .get("continuations")?
        .as_array()?
        .iter()
        .take(10)
        .find_map(|entry| {
            let data = entry.as_object()?.values().next()?;
            let token = data.get("continuation")?.as_str()?;
            valid_live_chat_continuation(token).then(|| {
                let timeout = data
                    .get("timeoutMs")
                    .and_then(Value::as_u64)
                    .unwrap_or(5_000)
                    .clamp(1_000, 30_000) as u32;
                (token.to_owned(), timeout)
            })
        })
}

/// The `liveChatRenderer` of a `/next` answer, searched
/// bounded (depth and nodes) instead of by one exact path:
/// the conversation bar's nesting moves between layouts, and
/// the answer is network input.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
fn live_chat_renderer(doc: &Value) -> Option<&Value> {
    fn search<'a>(value: &'a Value, depth: usize, budget: &mut usize) -> Option<&'a Value> {
        if depth == 0 || *budget == 0 {
            return None;
        }
        *budget -= 1;
        match value {
            Value::Object(map) => {
                if let Some(renderer) = map.get("liveChatRenderer") {
                    return Some(renderer);
                }
                map.values()
                    .find_map(|child| search(child, depth - 1, budget))
            }
            Value::Array(rows) => rows
                .iter()
                .take(200)
                .find_map(|child| search(child, depth - 1, budget)),
            _ => None,
        }
    }
    search(doc, 12, &mut 5_000)
}

/// One chat row from its renderer, plain text throughout: the
/// panel renders text, so the core parser's HTML form would
/// show its entities. Length caps beyond the append helper's
/// (thumbnail, badge) land here, where the network shape is
/// read. `None` without an id, which could neither key nor
/// be removed.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
fn live_chat_comment(
    renderer: &Value,
    channel_id: &str,
    super_chat: bool,
) -> Option<opentubex_core::live_chat_message_text::ParsedLiveChatComment> {
    use opentubex_core::live_chat_message_text::{
        ParsedBadge, ParsedLiveChatAuthor, ParsedLiveChatComment, ParsedSuperChat,
    };
    let id = renderer.get("id").and_then(Value::as_str)?.to_owned();
    if id.is_empty() {
        return None;
    }
    let author_id = renderer
        .get("authorExternalChannelId")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    let badges: Vec<&Value> = renderer
        .get("authorBadges")
        .and_then(Value::as_array)
        .map(|rows| {
            rows.iter()
                .take(10)
                .filter_map(|row| row.get("liveChatAuthorBadgeRenderer"))
                .collect()
        })
        .unwrap_or_default();
    fn icon(badge: &Value) -> Option<&str> {
        badge
            .get("icon")
            .and_then(|icon| icon.get("iconType"))
            .and_then(Value::as_str)
    }
    let member_badge = badges.iter().find(|badge| {
        badge
            .get("customThumbnail")
            .and_then(|thumbnail| thumbnail.get("thumbnails"))
            .and_then(Value::as_array)
            .is_some_and(|rows| !rows.is_empty())
    });
    let capped_url = |value: Option<&Value>| {
        value
            .and_then(Value::as_str)
            .filter(|url| url.starts_with("https://"))
            .map(|url| url.chars().take(2048).collect::<String>())
            .unwrap_or_default()
    };
    let message = live_chat_text(renderer.get("message"));
    Some(ParsedLiveChatComment {
        id,
        timestamp_text: live_chat_text(renderer.get("timestampText")),
        translatable: message.chars().any(|c| c.is_alphabetic()),
        translation_text: message.clone(),
        message,
        author: ParsedLiveChatAuthor {
            is_owner: !channel_id.is_empty() && author_id == channel_id,
            is_moderator: badges.iter().any(|badge| icon(badge) == Some("MODERATOR")),
            is_verified: badges.iter().any(|badge| icon(badge) == Some("VERIFIED")),
            is_member: member_badge.is_some(),
            id: author_id,
            name: live_chat_text(renderer.get("authorName")),
            thumbnail_url: capped_url(
                renderer
                    .get("authorPhoto")
                    .and_then(|photo| photo.get("thumbnails"))
                    .and_then(Value::as_array)
                    .and_then(|rows| rows.last())
                    .and_then(|row| row.get("url")),
            ),
        },
        badge: member_badge.map(|badge| ParsedBadge {
            url: Some(capped_url(
                badge
                    .get("customThumbnail")
                    .and_then(|thumbnail| thumbnail.get("thumbnails"))
                    .and_then(Value::as_array)
                    .and_then(|rows| rows.last())
                    .and_then(|row| row.get("url")),
            ))
            .filter(|url| !url.is_empty()),
            tooltip: live_chat_text(badge.get("tooltip")),
        }),
        super_chat: super_chat.then(|| ParsedSuperChat {
            amount: live_chat_text(renderer.get("purchaseAmountText")),
            color_class: String::new(),
        }),
    })
}

/// One polled live-chat page: its events in order (adds,
/// Super Chats, moderator removals through the core removal
/// rule) and the continuation that polls the next one, `None`
/// when the stream's chat ended. Actions cap at 500, the
/// append helper's batch bound.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
fn live_chat_page(doc: &Value, channel_id: &str) -> (Vec<LiveChatEvent>, Option<(String, u32)>) {
    use opentubex_core::live_chat_removal::{get_live_chat_removal, LiveChatAction};
    let Some(continuation) = doc
        .get("continuationContents")
        .and_then(|contents| contents.get("liveChatContinuation"))
    else {
        return (Vec::new(), None);
    };
    let text_field =
        |action: &Value, key: &str| action.get(key).and_then(Value::as_str).map(str::to_owned);
    let mut events = Vec::new();
    if let Some(actions) = continuation.get("actions").and_then(Value::as_array) {
        for action in actions.iter().take(500) {
            if let Some(item) = action
                .get("addChatItemAction")
                .and_then(|add| add.get("item"))
            {
                let comment = item
                    .get("liveChatTextMessageRenderer")
                    .and_then(|renderer| live_chat_comment(renderer, channel_id, false))
                    .or_else(|| {
                        item.get("liveChatPaidMessageRenderer")
                            .and_then(|renderer| live_chat_comment(renderer, channel_id, true))
                    });
                if let Some(comment) = comment {
                    events.push(LiveChatEvent::Add(Box::new(comment)));
                }
                continue;
            }
            let removal_action = if let Some(mark) = action.get("markChatItemAsDeletedAction") {
                Some(LiveChatAction::MarkChatItemAsDeleted {
                    target_item_id: text_field(mark, "targetItemId"),
                    deleted_message: live_chat_text(mark.get("deletedStateMessage")),
                })
            } else if let Some(mark) = action.get("markChatItemsByAuthorAsDeletedAction") {
                Some(LiveChatAction::MarkChatItemsByAuthorAsDeleted {
                    external_channel_id: text_field(mark, "externalChannelId"),
                    deleted_message: live_chat_text(mark.get("deletedStateMessage")),
                })
            } else if let Some(remove) = action.get("removeChatItemAction") {
                Some(LiveChatAction::RemoveChatItem {
                    target_item_id: text_field(remove, "targetItemId"),
                })
            } else {
                action.get("removeChatItemByAuthorAction").map(|remove| {
                    LiveChatAction::RemoveChatItemByAuthor {
                        external_channel_id: text_field(remove, "externalChannelId"),
                    }
                })
            };
            if let Some(removal) = removal_action.and_then(get_live_chat_removal) {
                events.push(LiveChatEvent::Remove(removal));
            }
        }
    }
    (events, live_chat_continuation(Some(continuation)))
}

/// Folds one page's events into the shown rows in order,
/// through the screen helpers (dedupe, row cap, removal).
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
fn apply_live_chat_events(
    messages: &mut Vec<opentubex_core::live_chat_message_text::ParsedLiveChatComment>,
    events: Vec<LiveChatEvent>,
) {
    for event in events {
        match event {
            LiveChatEvent::Add(comment) => append_youtube_live_chat(messages, vec![*comment]),
            LiveChatEvent::Remove(removal) => apply_youtube_live_chat_removal(messages, &removal),
        }
    }
}

/// Releases the buffered replay events the player has reached
/// into the shown rows, in page order; answers how many landed
/// so the caller only re-renders when something moved.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
fn release_live_chat_replay(
    messages: &mut Vec<opentubex_core::live_chat_message_text::ParsedLiveChatComment>,
    pending: &mut Vec<YoutubeLiveChatReplayEvent>,
    position_secs: f64,
) -> usize {
    let due = opentubex_core::live_chat_replay::take_due_replay_comments(
        pending,
        position_secs,
        |event| event.offset_ms(),
    );
    let count = due.len();
    apply_live_chat_events(
        messages,
        due.into_iter()
            .map(|event| match event {
                YoutubeLiveChatReplayEvent::Add { comment, .. } => LiveChatEvent::Add(comment),
                YoutubeLiveChatReplayEvent::Remove { removal, .. } => {
                    LiveChatEvent::Remove(removal)
                }
            })
            .collect(),
    );
    count
}

/// Whether the player position moved like a seek since the
/// last tick rather than playback: backwards past a jitter
/// allowance, or forwards faster than four times the elapsed
/// wall time (past the fastest playback rate, with slack for
/// a late tick). Only a seek invalidates buffered replay
/// chat; a delayed tick during ordinary playback must not.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
fn live_chat_replay_seek(last: Option<f64>, position_secs: f64, elapsed_secs: f64) -> bool {
    last.is_some_and(|last| {
        position_secs < last - 0.5 || position_secs > last + elapsed_secs.max(0.0) * 4.0 + 1.0
    })
}

/// The player's position for this video, from the bridge-event
/// tap `watch_extras_view` installs; `None` until the player
/// first reports one (a saved-progress start then reads as a
/// seek from zero, which re-anchors the replay there).
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
fn live_chat_player_position(video_id: &str) -> Option<f64> {
    WATCH_TRACKER.with(|slot| {
        let slot = slot.borrow();
        (slot.0 == video_id).then(|| slot.1.position_secs).flatten()
    })
}

/// The live chat for a watch page, starting the poll on first
/// sight of its key. Reading the cache subscribes the caller,
/// so each polled page re-renders the panel; a matching key
/// never restarts the poll. `is_live`/`is_upcoming` come from
/// the watch document; a replay is discovered by the `/next`
/// probe, the only place `isReplay` is said.
fn live_chat_fetch(
    cache: LiveChatCache,
    video_id: &str,
    channel_id: &str,
    snapshot: &AppData,
    is_live: bool,
    is_upcoming: bool,
) -> LiveChatState {
    let key = live_chat_key(video_id, snapshot);
    if let Some(state) = cache.get() {
        if state.key == key {
            return state;
        }
    }
    let expected = is_live || is_upcoming;
    #[cfg(target_arch = "wasm32")]
    let state = LiveChatState {
        key: key.clone(),
        pending: true,
        expected,
        ..Default::default()
    };
    #[cfg(not(target_arch = "wasm32"))]
    let state = LiveChatState {
        key: key.clone(),
        error: expected.then(|| {
            "Fetching needs the browser or the Tauri shell; this host build has neither.".to_owned()
        }),
        expected,
        ..Default::default()
    };
    cache.set(Some(state.clone()));
    #[cfg(target_arch = "wasm32")]
    start_live_chat_fetch(
        cache,
        key,
        video_id.to_owned(),
        channel_id.to_owned(),
        snapshot.clone(),
        is_live,
        is_upcoming,
    );
    #[cfg(not(target_arch = "wasm32"))]
    let _ = (
        cache,
        key,
        video_id,
        channel_id,
        snapshot,
        is_live,
        is_upcoming,
    );
    state
}

/// Lands a live-chat outcome only while its key still owns
/// the cache: a late answer for a video already left (or a
/// setting already changed) is dropped, and `false` tells
/// the poll loop to stop.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
fn update_live_chat(
    cache: LiveChatCache,
    key: &str,
    update: impl FnOnce(&mut LiveChatState),
) -> bool {
    let mut landed = false;
    cache.update(|cached| {
        if let Some(state) = cached {
            if state.key == key {
                update(state);
                landed = true;
            }
        }
    });
    landed
}

#[cfg(target_arch = "wasm32")]
fn fail_live_chat(cache: LiveChatCache, key: &str, message: String) {
    update_live_chat(cache, key, |state| {
        state.pending = false;
        state.error = Some(message.chars().take(300).collect());
    });
}

/// Ends the probe without a panel: a chat the settings hide,
/// or one an ordinary video never had, is silent; only a
/// live/upcoming stream the document promised says why.
#[cfg(target_arch = "wasm32")]
fn unavailable_live_chat(cache: LiveChatCache, key: &str, expected: bool, message: &str) {
    update_live_chat(cache, key, |state| {
        state.pending = false;
        state.available = false;
        state.error = expected.then(|| message.to_owned());
    });
}

/// WASM side of [`live_chat_fetch`]: `/next` for the first
/// continuation (the watch document is `/player` only and
/// carries none) and the renderer's `isReplay`, then the
/// matching poll loop, gated by `youtube_live_chat_available`
/// so a replay answers to `hideLiveChatReplay` alone and a
/// live/upcoming chat to `hideLiveChat`. No renderer or no
/// continuation is a chat that is off or unavailable: said on
/// the panel for a live/upcoming stream, silent for a probe
/// that found an ordinary video.
#[cfg(target_arch = "wasm32")]
fn start_live_chat_fetch(
    cache: LiveChatCache,
    key: String,
    video_id: String,
    channel_id: String,
    snapshot: AppData,
    is_live: bool,
    is_upcoming: bool,
) {
    let expected = is_live || is_upcoming;
    let hide_live_chat = snapshot.setting_bool("hideLiveChat", false);
    let hide_live_chat_replay = snapshot.setting_bool("hideLiveChatReplay", false);
    let Some(context) = innertube_context_from_settings(&snapshot) else {
        unavailable_live_chat(
            cache,
            &key,
            expected,
            "Live chat needs the local API session.",
        );
        return;
    };
    let Some(request) = live_chat_request(
        &context,
        "/next",
        serde_json::json!({ "videoId": video_id.clone() }),
    ) else {
        unavailable_live_chat(cache, &key, expected, "Live chat is unavailable.");
        return;
    };
    fetch_live_chat(
        live_chat_shell_args(&context, "/next", &request),
        request,
        Box::new(move |result| {
            let found = result.and_then(reject_error_document).ok().and_then(|doc| {
                let renderer = live_chat_renderer(&doc)?;
                let (token, _) = live_chat_continuation(Some(renderer))?;
                Some((live_chat_renderer_is_replay(renderer), token))
            });
            let Some((is_replay, token)) = found else {
                unavailable_live_chat(
                    cache,
                    &key,
                    expected,
                    "Live chat is not available for this stream.",
                );
                return;
            };
            if !youtube_live_chat_available(
                is_replay,
                is_live,
                is_upcoming,
                hide_live_chat,
                hide_live_chat_replay,
            ) {
                update_live_chat(cache, &key, |state| {
                    state.pending = false;
                    state.is_replay = is_replay;
                });
                return;
            }
            let landed = update_live_chat(cache, &key, |state| {
                state.pending = true;
                state.is_replay = is_replay;
                state.available = true;
                state.error = None;
            });
            if !landed {
                return;
            }
            if is_replay {
                // A video opened at saved progress starts midway
                // through the replay, like `seekTo` on start in
                // the JavaScript; from zero no offset is sent.
                let position = live_chat_player_position(&video_id).unwrap_or(0.0);
                LiveChatReplayPoll {
                    cache,
                    key,
                    context,
                    channel_id,
                    video_id,
                    initial_token: token.clone(),
                    continuation: Some(token),
                    pending_events: Vec::new(),
                    fetched_until_ms: 0.0,
                    last_position: Some(position),
                    last_tick_ms: now_ms(),
                    seek_offset_ms: (position > 0.0).then(|| position * 1000.0),
                    hide_live_chat_replay,
                    fetches: 0,
                }
                .tick();
            } else {
                poll_live_chat(cache, key, context, channel_id, token);
            }
        }),
    );
}

/// One poll of the continuation, rescheduling itself at the
/// page's own delay while its key still owns the cache. A
/// repeated token waits at least 5 seconds, so a chat that
/// hands the same token back cannot spin; a failure stops
/// the loop and says so, keeping the rows already shown.
#[cfg(target_arch = "wasm32")]
fn poll_live_chat(
    cache: LiveChatCache,
    key: String,
    context: InnertubeContext,
    channel_id: String,
    token: String,
) {
    if cache.get_untracked().is_none_or(|state| state.key != key) {
        return;
    }
    let Some(request) = live_chat_request(
        &context,
        "/live_chat/get_live_chat",
        serde_json::json!({ "continuation": token }),
    ) else {
        fail_live_chat(cache, &key, "Live chat is unavailable.".to_owned());
        return;
    };
    fetch_live_chat(
        live_chat_shell_args(&context, "/live_chat/get_live_chat", &request),
        request,
        Box::new(move |result| match result.and_then(reject_error_document) {
            Ok(doc) => {
                let (events, next) = live_chat_page(&doc, &channel_id);
                let landed = update_live_chat(cache, &key, |state| {
                    apply_live_chat_events(&mut state.messages, events);
                    state.pending = next.is_some();
                });
                if !landed {
                    return;
                }
                if let Some((next_token, timeout_ms)) = next {
                    let delay_ms = if next_token == token {
                        timeout_ms.max(5_000)
                    } else {
                        timeout_ms
                    };
                    after_secs(
                        f64::from(delay_ms) / 1000.0,
                        Box::new(move || {
                            poll_live_chat(cache, key, context, channel_id, next_token);
                        }),
                    );
                }
            }
            Err(message) => {
                fail_live_chat(cache, &key, format!("Live chat failed: {message}"));
            }
        }),
    );
}

/// The replay poll loop, one tick a second while its key owns
/// the cache: release the buffered events the player has
/// reached, prefetch while the fetched stretch does not reach
/// far enough ahead (`should_prefetch_replay`), and reset on
/// a seek. One fetch at a time by construction: the tick that
/// starts a fetch is continued by its answer, so a seek
/// during a fetch is caught when the answer lands and the
/// overtaken page is discarded whole, continuation included.
#[cfg(target_arch = "wasm32")]
struct LiveChatReplayPoll {
    cache: LiveChatCache,
    key: String,
    context: InnertubeContext,
    channel_id: String,
    video_id: String,
    initial_token: String,
    continuation: Option<String>,
    pending_events: Vec<YoutubeLiveChatReplayEvent>,
    fetched_until_ms: f64,
    last_position: Option<f64>,
    last_tick_ms: i64,
    seek_offset_ms: Option<f64>,
    hide_live_chat_replay: bool,
    fetches: usize,
}

#[cfg(target_arch = "wasm32")]
impl LiveChatReplayPoll {
    fn tick(mut self) {
        if self
            .cache
            .get_untracked()
            .is_none_or(|state| state.key != self.key)
        {
            return;
        }
        let position = live_chat_player_position(&self.video_id).unwrap_or(0.0);
        let elapsed = (now_ms() - self.last_tick_ms) as f64 / 1000.0;
        self.last_tick_ms = now_ms();
        if live_chat_replay_seek(self.last_position, position, elapsed) {
            self.reset(position);
        }
        self.last_position = Some(position);
        self.release(position);
        // Fetch only while the replay does not reach far
        // enough ahead of the player; a burst cap keeps a
        // stretch of empty pages from chaining requests
        // without a tick between them.
        if self.continuation.is_some()
            && self.fetches < 10
            && opentubex_core::live_chat_replay::should_prefetch_replay(
                self.fetched_until_ms,
                position,
            )
        {
            self.fetch();
            return;
        }
        self.fetches = 0;
        after_secs(
            1.0,
            Box::new(move || {
                self.tick();
            }),
        );
    }

    /// A seek invalidates everything buffered or shown: the
    /// replay re-anchors at the new position by polling the
    /// initial continuation with `currentPlayerState`, the
    /// offset youtubei.js sends only on that first request
    /// after a seek, never on the pages that follow it.
    fn reset(&mut self, position: f64) {
        self.pending_events.clear();
        self.fetched_until_ms = 0.0;
        self.continuation = Some(self.initial_token.clone());
        self.seek_offset_ms = Some(position * 1000.0);
        self.fetches = 0;
        update_live_chat(self.cache, &self.key, |state| {
            state.messages.clear();
            state.pending = true;
            state.error = None;
        });
    }

    /// Lands due events and the pending flag, touching the
    /// cache only when either actually changed so an idle
    /// tick never re-renders the panel.
    fn release(&mut self, position: f64) {
        // Pending means a fetch is due, not merely that more
        // replay exists: a sparse stretch already fetched past
        // the player shows the empty panel, not a loading note.
        let pending = self.continuation.is_some()
            && opentubex_core::live_chat_replay::should_prefetch_replay(
                self.fetched_until_ms,
                position,
            );
        let due = self
            .pending_events
            .first()
            .is_some_and(|event| event.offset_ms() <= position * 1000.0);
        let shown_pending = self
            .cache
            .get_untracked()
            .is_some_and(|state| state.key == self.key && state.pending);
        if !due && pending == shown_pending {
            return;
        }
        let mut pending_events = std::mem::take(&mut self.pending_events);
        update_live_chat(self.cache, &self.key, |state| {
            release_live_chat_replay(&mut state.messages, &mut pending_events, position);
            state.pending = pending;
        });
        self.pending_events = pending_events;
    }

    fn fetch(mut self) {
        let Some(token) = self.continuation.clone() else {
            return;
        };
        let mut fields = serde_json::json!({ "continuation": token });
        if token == self.initial_token {
            if let Some(offset_ms) = self.seek_offset_ms {
                fields["currentPlayerState"] =
                    serde_json::json!({ "playerOffsetMs": (offset_ms as i64).to_string() });
            }
        }
        let Some(request) =
            live_chat_request(&self.context, "/live_chat/get_live_chat_replay", fields)
        else {
            fail_live_chat(
                self.cache,
                &self.key,
                "Live chat is unavailable.".to_owned(),
            );
            return;
        };
        self.fetches += 1;
        let shell_args =
            live_chat_shell_args(&self.context, "/live_chat/get_live_chat_replay", &request);
        fetch_live_chat(
            shell_args,
            request,
            Box::new(move |result| match result.and_then(reject_error_document) {
                Ok(doc) => {
                    // A seek while this page was in flight
                    // overtakes it: discard it whole and
                    // re-anchor, rather than showing the
                    // position that was left behind.
                    let now_position = live_chat_player_position(&self.video_id).unwrap_or(0.0);
                    let elapsed = (now_ms() - self.last_tick_ms) as f64 / 1000.0;
                    if live_chat_replay_seek(self.last_position, now_position, elapsed) {
                        self.reset(now_position);
                        self.last_position = Some(now_position);
                        self.last_tick_ms = now_ms();
                        self.tick();
                        return;
                    }
                    let page = parse_youtube_live_chat_replay(
                        &doc,
                        &self.channel_id,
                        self.hide_live_chat_replay,
                    );
                    self.fetched_until_ms = self.fetched_until_ms.max(page.fetched_until_ms);
                    // A continuation handed straight back would
                    // refetch the same page forever; treat it as
                    // the end of the replay (a seek still
                    // revives the loop from the initial token).
                    self.continuation = page.continuation.filter(|next| *next != token);
                    if token == self.initial_token {
                        self.seek_offset_ms = None;
                    }
                    self.pending_events.extend(page.events);
                    self.tick();
                }
                Err(message) => {
                    fail_live_chat(
                        self.cache,
                        &self.key,
                        format!("Live chat failed: {message}"),
                    );
                }
            }),
        );
    }
}

/// One Tauri shell command (`window.__TAURI__.core.invoke`, camelCase
/// argument keys per Tauri's command macro). On the plain web there
/// is no shell, so the reply is an honest error, never a fake ok.
#[cfg(target_arch = "wasm32")]
fn invoke_shell(command: &'static str, args: Value, done: Box<dyn FnOnce(Result<Value, String>)>) {
    use wasm_bindgen::JsValue;
    let Some(core) = tauri_core() else {
        done(Err(
            "This needs the Tauri shell; the web build has no native \
             download or cast engine."
                .to_owned(),
        ));
        return;
    };
    let promise = leptos::web_sys::js_sys::JSON::parse(&args.to_string())
        .map_err(|error| promise::error_text(&error))
        .and_then(|args| promise::call(&core, "invoke", &[JsValue::from_str(command), args]));
    match promise {
        Ok(promise) => {
            let done = promise::share(done);
            let done_ok = done.clone();
            promise::then(
                &promise,
                Box::new(move |value| {
                    promise::finish(&done_ok, promise::to_json(&value));
                    JsValue::UNDEFINED
                }),
                Box::new(move |error| {
                    promise::finish(&done, Err(promise::error_text(&error)));
                }),
            );
        }
        Err(message) => done(Err(message)),
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn invoke_shell(
    _command: &'static str,
    _args: Value,
    done: Box<dyn FnOnce(Result<Value, String>)>,
) {
    done(Err(
        "This needs the Tauri shell; the web build has no native \
         download or cast engine."
            .to_owned(),
    ));
}

/// Whether the Tauri shell injected `window.__TAURI__`. The tab
/// session and app-menu wiring check this first so the plain web
/// build is a true no-op, not a stream of failed invokes.
#[cfg(target_arch = "wasm32")]
fn in_tauri_shell() -> bool {
    tauri_core().is_some()
}

#[cfg(not(target_arch = "wasm32"))]
fn in_tauri_shell() -> bool {
    false
}

/// Listens for one shell event (`window.__TAURI__.event.listen`)
/// for the app's lifetime, like the `hashchange` listener,
/// handing the handler the event payload as JSON. No shell,
/// no listener: the plain web build stays a no-op.
fn listen_shell_event(name: &'static str, handler: impl Fn(Value) + 'static) {
    listen_shell_event_then(name, handler, || {});
}

/// `listen_shell_event`, plus `on_registered` once the shell
/// has the listener: registration is a promise, so an event
/// emitted before it resolves reaches nobody. A caller with
/// queued shell state behind the event (the sync-deletion
/// prompt) asks for it only from `on_registered`, so the
/// ask cannot race ahead of the listener it relies on. A
/// refused registration logs and never calls it.
#[cfg(target_arch = "wasm32")]
fn listen_shell_event_then(
    name: &'static str,
    handler: impl Fn(Value) + 'static,
    on_registered: impl FnOnce() + 'static,
) {
    use wasm_bindgen::JsValue;
    let Some(event) = leptos::web_sys::window()
        .map(JsValue::from)
        .and_then(|window| promise::get(&window, "__TAURI__"))
        .and_then(|tauri| promise::get(&tauri, "event"))
        .filter(|event| promise::get(event, "listen").is_some())
    else {
        return;
    };
    let callback = wasm_bindgen::closure::Closure::wrap(Box::new(move |event: JsValue| {
        match promise::get(&event, "payload").map(|payload| promise::to_json(&payload)) {
            Some(Ok(payload)) => handler(payload),
            // A payload that is not JSON is a shell/renderer
            // mismatch, not an event to drop silently.
            _ => log_console_warn(&format!("shell event {name} payload was not JSON")),
        }
    }) as Box<dyn FnMut(JsValue)>);
    // Registration itself can refuse (synchronously or by
    // rejection): the menu, deep link, context menu, sync
    // deletion, or download events would then never arrive,
    // with nothing saying why.
    match promise::call(
        &event,
        "listen",
        &[JsValue::from_str(name), callback.as_ref().clone()],
    ) {
        Ok(registered) => promise::then(
            &registered,
            Box::new(move |_| {
                on_registered();
                JsValue::UNDEFINED
            }),
            Box::new(move |_| {
                log_console_warn(&format!("shell event {name} listen failed"));
            }),
        ),
        Err(_) => log_console_warn(&format!("shell event {name} listen failed")),
    }
    // The listener lives as long as the app.
    callback.forget();
}

#[cfg(not(target_arch = "wasm32"))]
fn listen_shell_event_then(
    _name: &'static str,
    _handler: impl Fn(Value) + 'static,
    _on_registered: impl FnOnce() + 'static,
) {
}

/// The shell's `app-menu` events; the payload is the menu
/// item id.
fn listen_app_menu(handler: impl Fn(String) + 'static) {
    listen_shell_event("app-menu", move |payload| {
        if let Some(id) = payload.as_str() {
            handler(id.to_owned());
        }
    });
}

/// The shell's `deep-link` events; the payload is the
/// normalized link string (or an object carrying it as `url`).
fn listen_deep_link(handler: impl Fn(String) + 'static) {
    listen_shell_event("deep-link", move |payload| {
        let url = payload.as_str().map(str::to_owned).or_else(|| {
            payload
                .get("url")
                .and_then(Value::as_str)
                .map(str::to_owned)
        });
        if let Some(url) = url {
            handler(url);
        }
    });
}

/// The shell's `context-menu` events; the payload is the
/// tab action object `context_menu_action` maps.
fn listen_context_menu(handler: impl Fn(Value) + 'static) {
    listen_shell_event("context-menu", handler);
}

/// Asks before this shell window closes
/// (`window.__TAURI__.window.getCurrentWindow()
/// .onCloseRequested`): `handler` returns whether the close
/// may proceed, showing the confirmation itself. A declined
/// close is prevented and reported to the tray through
/// `tray_cancel_closing`, so a tray Close mark does not leak
/// into the next close; an allowed close falls through to
/// the Tauri wrapper, which destroys the window. Registering
/// the listener makes the shell hold every close for this
/// answer, so it is only registered in the Tauri shell; on
/// the plain web there is no window to intercept and this is
/// a no-op.
#[cfg(target_arch = "wasm32")]
fn listen_close_requested(handler: impl Fn() -> bool + 'static) {
    use wasm_bindgen::JsValue;
    let Some(current) = leptos::web_sys::window()
        .map(JsValue::from)
        .and_then(|window| promise::get(&window, "__TAURI__"))
        .and_then(|tauri| promise::get(&tauri, "window"))
        .and_then(|window| promise::call(&window, "getCurrentWindow", &[]).ok())
        .filter(|current| promise::get(current, "onCloseRequested").is_some())
    else {
        // Only called in the shell, so a missing window API
        // means the confirmation prompt can never arm.
        log_console_warn("onCloseRequested listen failed");
        return;
    };
    let callback = wasm_bindgen::closure::Closure::wrap(Box::new(move |event: JsValue| {
        if !handler() {
            // A refused preventDefault closes the window
            // despite the declined prompt; nothing else here
            // can stop it, so at least record it.
            if promise::call(&event, "preventDefault", &[]).is_err() {
                log_console_warn("close preventDefault failed");
            }
            note_tray_cancel_closing();
        }
        JsValue::UNDEFINED
    })
        as Box<dyn FnMut(JsValue) -> JsValue>);
    // A refused registration means no close is ever held for
    // the confirmation prompt; log it instead of assuming
    // the prompt is armed.
    match promise::call(&current, "onCloseRequested", &[callback.as_ref().clone()]) {
        Ok(registered) => promise::then(
            &registered,
            Box::new(|_| JsValue::UNDEFINED),
            Box::new(|_| log_console_warn("onCloseRequested listen failed")),
        ),
        Err(_) => log_console_warn("onCloseRequested listen failed"),
    }
    // The listener lives as long as the app.
    callback.forget();
}

#[cfg(not(target_arch = "wasm32"))]
fn listen_close_requested(_handler: impl Fn() -> bool + 'static) {}

/// The native confirmation for one close prompt, in the
/// renderer's locale where the context reaches. Off wasm
/// there is no window to ask through, so the close proceeds.
fn confirm_close(prompt: ClosePrompt, tab_count: usize) -> bool {
    let message = match prompt {
        ClosePrompt::App => crate::i18n::tr(
            "Close Confirmation.Message",
            "Are you sure you want to quit OpenTubeX?",
        ),
        ClosePrompt::Window => crate::i18n::tr_format(
            "Close Window Confirmation.Message",
            "This window contains {count} tabs. Are you sure you want to close it?",
            &[("count", &tab_count.to_string())],
        ),
    };
    #[cfg(target_arch = "wasm32")]
    {
        use wasm_bindgen::JsValue;
        let answer = leptos::web_sys::window()
            .map(JsValue::from)
            .and_then(|window| {
                promise::call(&window, "confirm", &[JsValue::from_str(&message)]).ok()
            })
            .and_then(|answer| answer.as_bool());
        // No answer still lets the close proceed (a broken
        // confirm must not trap the window), but not silently:
        // the user enabled this prompt and never saw it.
        if answer.is_none() {
            log_console_warn("close confirmation unavailable");
        }
        answer.unwrap_or(true)
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = message;
        true
    }
}

/// `window.history.back()` / `forward()` / `location.reload()`
/// for the menu actions the renderer owns; no-ops off wasm.
fn history_step(forward: bool) {
    #[cfg(target_arch = "wasm32")]
    {
        use wasm_bindgen::JsValue;
        if let Some(history) = leptos::web_sys::window()
            .map(JsValue::from)
            .and_then(|window| promise::get(&window, "history"))
        {
            if promise::call(&history, if forward { "forward" } else { "back" }, &[]).is_err() {
                log_console_warn("history step failed");
            }
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _ = forward;
}

fn reload_page() {
    #[cfg(target_arch = "wasm32")]
    {
        use wasm_bindgen::JsValue;
        if let Some(location) = leptos::web_sys::window()
            .map(JsValue::from)
            .and_then(|window| promise::get(&window, "location"))
        {
            if promise::call(&location, "reload", &[]).is_err() {
                log_console_warn("page reload failed");
            }
        }
    }
}

/// Mounts the JS player bridge for one watch page: loads
/// `player-bridge.js` beside the page when `window.OpenTubeXBridge`
/// is absent, puts a `<video>` in `#player-bridge`, creates the
/// Shaka player through the bridge, and attaches it so
/// `window.OpenTubeXBridge.send` routes to it. Commands and the
/// event handler registered before the player attaches queue in
/// `bridge_mount` and flush in order, so the load WatchShell
/// dispatches right after this callback is not lost. The Shaka
/// library URL is `window.OpenTubeXShakaUrl` when the shell/dist
/// supplies one, else `./shaka-player.js`; when that file is not
/// bundled yet the container says the player is unavailable with
/// the bridge's error instead of showing a dead black box.
fn mount_player_bridge(video_id: String) {
    #[cfg(target_arch = "wasm32")]
    bridge_mount::mount(video_id);
    #[cfg(not(target_arch = "wasm32"))]
    let _ = video_id;
}

fn player_bridge_callback() -> Callback<String> {
    Callback::new(mount_player_bridge)
}

/// Autoplay-next host settings for the watch countdown, from
/// `playNextVideo` (default off, `settingsDefaults.js`) and
/// `defaultInterval` (default 5 seconds, the Settings range
/// 0..=60). The names match the `Player` fields the countdown
/// host sets (`autoplay_next` / `autoplay_interval_secs`); an
/// absent or unreadable interval keeps the Vue default instead
/// of silently disabling the countdown, and a stored interval
/// outside the Settings range clamps to it. Interval `0` means
/// advance at once with no countdown, as in Watch.js.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AutoplayHostConfig {
    pub autoplay_next: bool,
    pub interval_secs: f64,
}

pub fn autoplay_host_config(data: &AppData) -> AutoplayHostConfig {
    let interval_secs = data
        .setting("defaultInterval")
        .and_then(|value| {
            value
                .as_f64()
                .or_else(|| value.as_str().and_then(|text| text.trim().parse().ok()))
        })
        .filter(|seconds| seconds.is_finite())
        .unwrap_or(5.0)
        .clamp(0.0, 60.0);
    AutoplayHostConfig {
        autoplay_next: data.setting_bool("playNextVideo", false),
        interval_secs,
    }
}

/// Whether a watch document is on the SABR route: its
/// `playbackRoute` says `sabr` (the Innertube classification in
/// `data::innertube_player_document`), or, without that field, it
/// carries a `serverAbrStreamingUrl` or a populated `sabrData`.
fn sabr_active(doc: &Value) -> bool {
    fn text(value: Option<&Value>) -> Option<&str> {
        value
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|text| !text.is_empty())
    }
    match text(doc.get("playbackRoute")) {
        Some(route) => route == "sabr",
        None => {
            text(doc.get("serverAbrStreamingUrl")).is_some()
                || text(
                    doc.get("streamingData")
                        .and_then(|data| data.get("serverAbrStreamingUrl")),
                )
                .is_some()
                || doc
                    .get("sabrData")
                    .is_some_and(|data| data.is_object() && !data.as_object().unwrap().is_empty())
        }
    }
}

/// Attestation the mint can use: an object whose `R` challenge
/// is an object, the same shape `PoTokenMintRequest::new`
/// accepts. Anything else counts as missing.
fn attestation_usable(value: Option<&Value>) -> bool {
    value
        .and_then(|value| value.get("R"))
        .is_some_and(Value::is_object)
}

/// Whether a SABR watch document still lacks mint inputs the
/// shell's attestation producer can supply: usable
/// `initialAttestationData`, or the `ytConfig` a bare `/player`
/// answer also omits. Non-SABR documents never need it.
fn attestation_needed(doc: &Value) -> bool {
    sabr_active(doc)
        && (!attestation_usable(doc.get("initialAttestationData"))
            || !doc.get("ytConfig").is_some_and(Value::is_object))
}

/// The watch document with produced attestation merged in.
/// `produced` is the shell `attestation_produce` reply, the
/// `produce_raw_attestation` output: `initialAttestationData`,
/// `ytConfig`, and `context` (snake_case spellings and a bare
/// `{ R: ... }` attestation object are accepted too). Produced
/// values only fill gaps; usable document values win, and junk
/// produced values change nothing.
fn merge_attestation(doc: &Value, produced: &Value) -> Value {
    let mut merged = doc.clone();
    let Some(object) = merged.as_object_mut() else {
        return merged;
    };
    let produced_attestation = produced
        .get("initialAttestationData")
        .or_else(|| produced.get("initial_attestation_data"))
        .or_else(|| attestation_usable(Some(produced)).then_some(produced));
    if !attestation_usable(object.get("initialAttestationData"))
        && attestation_usable(produced_attestation)
    {
        object.insert(
            "initialAttestationData".into(),
            produced_attestation.unwrap().clone(),
        );
    }
    for (key, snake) in [("ytConfig", "yt_config"), ("context", "context")] {
        if !object.get(key).is_some_and(Value::is_object) {
            if let Some(value) = produced
                .get(key)
                .or_else(|| produced.get(snake))
                .filter(|value| value.is_object())
            {
                object.insert(key.into(), value.clone());
            }
        }
    }
    merged
}

/// Attempts allowed for one video visit: the first ask plus
/// user-pressed retries. Never an automatic loop, so a blocked
/// or failing producer is not hammered; leaving the video
/// clears a failure (see `attestation_failure_expired`), so a
/// later visit starts again from attempt one.
const ATTESTATION_MAX_ATTEMPTS: u8 = 3;

/// Produced attestation for one video. No `Debug`: `Ready`
/// holds session material that must never reach a log line.
/// `Failed` carries only a fixed failure code (see
/// `attestation_failure_code`), never the shell's error text,
/// which could one day name a token or URL. `Retry` is the
/// user pressing the failure notice's retry button; the next
/// render turns it into the next `Pending` attempt.
#[derive(Clone, PartialEq)]
enum AttestationState {
    Pending { attempts: u8 },
    Ready(Value),
    Failed { code: &'static str, attempts: u8 },
    Retry { attempts: u8 },
}

/// The cache key is the video id. The entry is written before
/// invoking, so re-renders never invoke twice for the same
/// attempt, and a reply only lands while its video and attempt
/// are still the cached ones, so a late answer for a video the
/// user left is dropped instead of merging into the next one.
type AttestationCache = RwSignal<Option<(String, AttestationState)>>;

/// The fixed failure code for a shell `attestation_produce`
/// error. The shell's messages are already fixed text naming
/// at most a status or a field, but the renderer maps them to
/// codes instead of echoing them, so nothing the shell or the
/// Tauri bridge puts in an error (a token, a URL, a status)
/// can reach the notice or the console through here.
fn attestation_failure_code(error: &str) -> &'static str {
    let error = error.to_ascii_lowercase();
    if error.contains("unsupported-platform") {
        // Android/iOS: no isolated mint window exists, so the
        // shell refuses to produce attestation at all instead
        // of spending watch-page requests on a mint that can
        // never run. Not a failure to report: the watch page
        // already shows the `play-without-po-token` fallback,
        // so this code renders no notice and offers no retry
        // (see `attestation_failure`).
        "attestation-unsupported"
    } else if error.contains("blocked") {
        "attestation-blocked"
    } else if error.contains("timed out") {
        "attestation-timeout"
    } else if error.contains("network error") {
        "attestation-network"
    } else if error.contains("already in progress") {
        "attestation-busy"
    } else if error.contains("invalid video id") || error.contains("invalid locale") {
        "attestation-invalid-input"
    } else if error.contains("bgchallenge") {
        "attestation-unusable"
    } else if error.contains("exceeds the size limit") {
        "attestation-too-large"
    } else if error.contains("protocol error") {
        "attestation-protocol"
    } else if error.contains("returned http") {
        "attestation-http"
    } else {
        "attestation-failed"
    }
}

/// The state a shell reply lands in. A reply only counts as
/// `Ready` when merging it actually fills what the document
/// lacked; an `Ok` reply that still leaves the document
/// needing attestation is a failure like any other, instead
/// of a cached answer that blocks every later attempt.
fn attestation_reply_state(
    reply: Result<Value, String>,
    doc: &Value,
    attempts: u8,
) -> AttestationState {
    match reply {
        Ok(produced) if !attestation_needed(&merge_attestation(doc, &produced)) => {
            AttestationState::Ready(produced)
        }
        Ok(_) => AttestationState::Failed {
            code: "attestation-unusable",
            attempts,
        },
        Err(error) => AttestationState::Failed {
            code: attestation_failure_code(&error),
            attempts,
        },
    }
}

/// The attempt number a render should start for the cached
/// state of this video, or `None` to start nothing: an answer
/// is already there, one is in flight, or a failure is showing
/// its notice and only the user's retry (or a later visit)
/// asks again.
fn attestation_start_attempt(cached: Option<&AttestationState>) -> Option<u8> {
    match cached {
        None => Some(1),
        Some(AttestationState::Retry { attempts }) if *attempts < ATTESTATION_MAX_ATTEMPTS => {
            Some(attempts + 1)
        }
        _ => None,
    }
}

/// The failure notice for this video: its fixed code and
/// whether the retry button still has attempts left. An
/// unsupported platform (Android/iOS, no mint window) is not
/// a failure and gets no notice or retry: the tokenless
/// fallback beside the player already says so, and retrying
/// could never succeed.
fn attestation_failure(
    cached: Option<&(String, AttestationState)>,
    video_id: &str,
) -> Option<(&'static str, bool)> {
    match cached {
        Some((cached_id, AttestationState::Failed { code, attempts }))
            if cached_id == video_id && *code != "attestation-unsupported" =>
        {
            Some((code, *attempts < ATTESTATION_MAX_ATTEMPTS))
        }
        _ => None,
    }
}

/// Whether leaving the failed video clears its failure, so
/// the next visit asks again instead of inheriting a cached
/// failure forever. Only failures expire: an in-flight ask
/// still lands, and a ready answer stays cached.
fn attestation_failure_expired(
    cached: Option<&(String, AttestationState)>,
    current_video: Option<&str>,
) -> bool {
    matches!(
        cached,
        Some((cached_id, AttestationState::Failed { .. }))
            if current_video != Some(cached_id.as_str())
    )
}

/// One console warning a desktop session can read, for a
/// failure with no user-facing surface of its own (a
/// fire-and-forget shell command, a listener that never
/// registered, a background fetch the JS only logs). Callers
/// pass fixed labels, never reply or error text that could
/// carry paths or secrets.
fn log_console_warn(message: &str) {
    #[cfg(target_arch = "wasm32")]
    {
        use wasm_bindgen::JsValue;
        if let Some(console) = leptos::web_sys::window()
            .map(JsValue::from)
            .and_then(|window| promise::get(&window, "console"))
        {
            let _ = promise::call(&console, "warn", &[JsValue::from_str(message)]);
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _ = message;
}

/// Records one failed fire-and-forget shell command by name
/// only, like [`log_attestation_failure`]'s fixed code: the
/// shell's error text stays out of the console.
fn log_shell_failure(command: &'static str) {
    log_console_warn(&format!("{command} failed"));
}

/// Records one attestation failure in the console a desktop
/// session can read: the fixed code only, never the shell's
/// error text or anything from the reply.
fn log_attestation_failure(code: &'static str) {
    log_console_warn(&format!("attestation_produce failed: {code}"));
}

/// The watch document merged with produced attestation, asking
/// the shell's `attestation_produce` command (videoId, locale)
/// when a SABR document lacks it. `None` while the call is in
/// flight, after it failed (the failure notice names the fixed
/// code; retry is the user's press, bounded by
/// `ATTESTATION_MAX_ATTEMPTS`, or a later visit), and on the
/// plain web, where there is no shell to ask and the caller
/// keeps the document as-is so `sabr_mint_request` stays an
/// honest `None`. Reading the cache subscribes the caller, so
/// the answer re-renders the watch page with the mint request
/// filled in, like the sponsor fetch.
fn attestation_merged_doc(
    cache: AttestationCache,
    doc: &Value,
    video_id: &str,
    locale: &str,
) -> Option<Value> {
    if video_id.trim().is_empty() || !attestation_needed(doc) || !in_tauri_shell() {
        return None;
    }
    let cached = cache.get();
    let same_video = cached
        .as_ref()
        .filter(|(cached_id, _)| cached_id == video_id)
        .map(|(_, state)| state);
    if let Some(AttestationState::Ready(produced)) = same_video {
        return Some(merge_attestation(doc, produced));
    }
    let attempts = attestation_start_attempt(same_video)?;
    cache.set(Some((
        video_id.to_owned(),
        AttestationState::Pending { attempts },
    )));
    let video_id = video_id.to_owned();
    let doc = doc.clone();
    invoke_shell(
        "attestation_produce",
        json!({ "videoId": video_id, "locale": locale }),
        Box::new(move |reply| {
            let state = attestation_reply_state(reply, &doc, attempts);
            // Unsupported (mobile) is the expected tokenless
            // path, not a failure worth a console line per video.
            if let AttestationState::Failed { code, .. } = state {
                if code != "attestation-unsupported" {
                    log_attestation_failure(code);
                }
            }
            let mut state = Some(state);
            cache.update(|cached| {
                if let Some((cached_id, slot)) = cached {
                    if *cached_id == video_id
                        && matches!(
                            slot,
                            AttestationState::Pending { attempts: pending }
                                if *pending == attempts
                        )
                    {
                        *slot = state.take().expect("reply state lands once");
                    }
                }
            });
        }),
    );
    None
}

/// The honest failure surface above the player: what failed,
/// the fixed code a desktop session can quote, and the bounded
/// retry while attempts remain. Nothing renders without a
/// failure for this video, so the plain web (which never asks)
/// and a successful produce stay silent.
fn attestation_failure_view(cache: AttestationCache, video_id: &str) -> AnyView {
    let Some((code, can_retry)) = attestation_failure(cache.get().as_ref(), video_id) else {
        return ().into_any();
    };
    let message = format!(
        "{} {code}.",
        crate::i18n::tr(
            "Player.Attestation Failed",
            "Playback attestation failed, so no PO-token mint is available \
             for this video. Failure code:",
        )
    );
    let action = if can_retry {
        let video_id = video_id.to_owned();
        view! {
            <button
                type="button"
                class="route-retry"
                on:click=move |_| {
                    cache.update(|cached| {
                        if let Some((cached_id, slot)) = cached {
                            if *cached_id == video_id {
                                if let AttestationState::Failed { attempts, .. } = *slot {
                                    if attempts < ATTESTATION_MAX_ATTEMPTS {
                                        *slot = AttestationState::Retry { attempts };
                                    }
                                }
                            }
                        }
                    });
                }
            >
                <svg
                    aria-hidden="true"
                    focusable="false"
                    width="16"
                    height="16"
                    viewBox="0 0 16 16"
                >
                    <path
                        d="M13.5 8a5.5 5.5 0 1 1-1.6-3.9M13.7 1.8v3h-3"
                        fill="none"
                        stroke="currentColor"
                        stroke-width="2"
                        stroke-linecap="round"
                        stroke-linejoin="round"
                    />
                </svg>
                {crate::i18n::tr("Global.Retry", "Retry")}
            </button>
        }
        .into_any()
    } else {
        view! {
            <p class="route-loading" role="status">
                {crate::i18n::tr(
                    "Player.Attestation Retry Later",
                    "Leave and reopen this video to try again.",
                )}
            </p>
        }
        .into_any()
    };
    view! {
        <div>
            <p class="route-error feed-error" role="alert">{message}</p>
            {action}
        </div>
    }
    .into_any()
}

/// The PO-token mint request for one watch page, or `None` when
/// playback is not SABR or the watch document lacks the data a
/// mint needs. SABR is active when the document's
/// `playbackRoute` says `sabr` (the Innertube classification in
/// `data::innertube_player_document`); a document without that
/// field counts as SABR only with a `serverAbrStreamingUrl` or a
/// populated `sabrData`. The mint fields ride on the document
/// under the bridge's names (`context`, `initialAttestationData`,
/// `ytConfig`, `bgutilsUrls`); `context` falls back to the
/// Innertube session the settings carrier holds, and each
/// `bgutilsUrls` key falls back to the settings carrier, then to
/// the host shell's `window.OpenTubeXHost.bgutilsUrls` injection,
/// then, on the plain web only, to the vendored bundle the dist
/// ships (`./bgutils/<key>.js`), like the bridge's own per-key
/// fallback. Without attestation data or a yt config there is
/// nothing honest to mint from, so the request stays `None` and
/// mint decisions stay stored in
/// `WatchShell` while reloads still go out. The reason is a
/// placeholder: the SABR session replaces it with its own when
/// it decides a mint (`PoTokenMintRequest::with_reason`).
pub fn sabr_mint_request(
    data: &AppData,
    doc: Option<&Value>,
    video_id: &str,
) -> Option<crate::player::PoTokenMintRequest> {
    sabr_mint_request_from(data, doc, video_id, host_bgutils_urls().as_ref())
}

/// `window.OpenTubeXHost.bgutilsUrls` as JSON, when the host
/// shell injected it; `None` on the plain web and off wasm.
fn host_bgutils_urls() -> Option<Value> {
    #[cfg(target_arch = "wasm32")]
    {
        use wasm_bindgen::JsValue;
        let window = leptos::web_sys::window().map(JsValue::from)?;
        let host = promise::get(&window, "OpenTubeXHost")?;
        let urls = promise::get(&host, "bgutilsUrls")?;
        promise::to_json(&urls).ok().filter(Value::is_object)
    }
    #[cfg(not(target_arch = "wasm32"))]
    None
}

/// The configured bgutils-js builds, merged per key from the
/// settings carrier (`bgutilsUrls`) over the host shell's
/// `window.OpenTubeXHost.bgutilsUrls` injection, the same order
/// the bridge falls back in. A key neither source configures
/// falls back on the plain web to the vendored bundle the dist
/// ships (`./bgutils/<key>.js`, the relative spelling the
/// bridge's `isLocalBgutilsUrl` accepts), so a plain-web mint
/// has a local source with no configuration. The fallback
/// stays off in the Tauri shell: the shell's mint validation
/// accepts only its app-local spellings and would refuse a
/// relative URL, so an unconfigured shell keeps the key absent
/// instead of building a request that cannot cross. Only the
/// three bridge keys with non-empty string values survive,
/// trimmed; `None` only when no source configures any key and
/// the plain-web fallback is off.
fn bgutils_urls_config(data: &AppData, host_bgutils: Option<&Value>) -> Option<Value> {
    bgutils_urls_config_for(data, host_bgutils, !in_tauri_shell())
}

fn bgutils_urls_config_for(
    data: &AppData,
    host_bgutils: Option<&Value>,
    plain_web: bool,
) -> Option<Value> {
    let sources = [data.setting("bgutilsUrls"), host_bgutils];
    let mut urls = serde_json::Map::new();
    for key in ["botguard", "utils", "webpo"] {
        let configured = sources.iter().find_map(|source| {
            source
                .and_then(|source| source.get(key))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|url| !url.is_empty())
        });
        let url = configured
            .map(str::to_owned)
            .or_else(|| plain_web.then(|| format!("./bgutils/{key}.js")));
        if let Some(url) = url {
            urls.insert(key.into(), Value::String(url));
        }
    }
    (!urls.is_empty()).then_some(Value::Object(urls))
}

fn sabr_mint_request_from(
    data: &AppData,
    doc: Option<&Value>,
    video_id: &str,
    host_bgutils: Option<&Value>,
) -> Option<crate::player::PoTokenMintRequest> {
    use crate::player::{BgutilsUrls, PoTokenMintRequest, SabrMintReason};

    let doc = doc?;
    let text = |value: Option<&Value>| {
        value
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|text| !text.is_empty())
            .map(str::to_owned)
    };
    if !sabr_active(doc) {
        return None;
    }
    let configured = bgutils_urls_config(data, host_bgutils);
    let bgutils_sources = [doc.get("bgutilsUrls"), configured.as_ref()];
    let bgutils_key = |key: &str| {
        bgutils_sources
            .iter()
            .find_map(|source| text(source.and_then(|source| source.get(key))))
    };
    let bgutils_urls = BgutilsUrls::new(
        &bgutils_key("botguard")?,
        &bgutils_key("utils")?,
        &bgutils_key("webpo")?,
    )?;
    let context = doc
        .get("context")
        .filter(|context| context.is_object())
        .cloned()
        .or_else(|| {
            let session = innertube_context_from_settings(data)?;
            let mut client = json!({
                "clientName": session.client_name,
                "clientVersion": session.client_version,
                "hl": session.hl,
                "gl": session.gl,
            });
            if let Some(visitor) = session.visitor_data {
                client["visitorData"] = json!(visitor);
            }
            Some(json!({ "client": client }))
        })?;
    let video_id = if video_id.trim().is_empty() {
        text(doc.get("videoId"))?
    } else {
        video_id.to_owned()
    };
    PoTokenMintRequest::new(
        &video_id,
        bgutils_urls,
        context,
        doc.get("initialAttestationData")?.clone(),
        doc.get("ytConfig")?.clone(),
        SabrMintReason::AttestationPending,
    )
}

/// The ready watch page's `WatchShell`, with the SABR mint
/// request when one was built. The prop is
/// `#[prop(optional)] Option<PoTokenMintRequest>`, whose setter
/// takes the inner request, so a runtime `Option` branches here
/// instead of crossing as a value; omitting the prop is the
/// `None` the loading/error shells rely on.
/// The watch page's note button and playback tap. The tap
/// hears every bridge player event (see `bridge_mount`) and
/// feeds `WatchTimeTracker`; flushed seconds and saved notes
/// gather in `PENDING_WATCH` instead of the data signal, so
/// recording them never remounts the player mid-playback.
/// They persist directly on the plain web and merge into the
/// signal when the viewer leaves the video
/// (`merge_pending_watch`). The note form shows only with
/// timestamp notes enabled and a non-live video, like the
/// player's own note controls; an empty text saves a marker.
fn watch_extras_view(
    data: RwSignal<AppData>,
    info: &WatchInfo,
    incognito: bool,
    persist_enabled: bool,
    persist_status: RwSignal<Option<crate::persist::SaveOutcome>>,
) -> AnyView {
    let video_id = info.video_id.clone();
    let channel_id = info.author_id.clone();
    let channel_name = info.author.clone();
    WATCH_TRACKER.with(|slot| {
        let mut slot = slot.borrow_mut();
        if slot.0 != video_id {
            *slot = (video_id.clone(), WatchTimeTracker::default());
        }
    });
    PENDING_WATCH.with(|slot| {
        let mut pending = slot.borrow_mut();
        if pending.video_id != video_id {
            pending.video_id = video_id.clone();
            pending.notes.clear();
            pending.stats.clear();
        }
        pending.channel_id = channel_id.clone();
        pending.channel_name = channel_name.clone();
        pending.incognito = incognito;
    });
    let tap_video = video_id.clone();
    let tap_channel = channel_id.clone();
    let tap_name = channel_name.clone();
    PLAYBACK_TAP.with(|slot| {
        *slot.borrow_mut() = Some(std::rc::Rc::new(move |kind: &str, current_time| {
            let flushed = WATCH_TRACKER.with(|slot| {
                let mut slot = slot.borrow_mut();
                if slot.0 != tap_video {
                    return None;
                }
                slot.1.on_event(kind, current_time, now_ms())
            });
            let Some((seconds, completed)) = flushed else {
                return;
            };
            if incognito {
                return;
            }
            let date = date_key((now_ms() + utc_offset_minutes() * 60_000).div_euclid(86_400_000));
            let channel = (!tap_channel.is_empty()).then(|| ChannelWatch {
                id: tap_channel.clone(),
                name: tap_name.clone(),
                seconds,
                videos: vec![tap_video.clone()],
                completed: if completed {
                    vec![tap_video.clone()]
                } else {
                    Vec::new()
                },
            });
            PENDING_WATCH.with(|slot| {
                slot.borrow_mut().stats.push((date, seconds, channel));
            });
            persist_pending_watch(data, persist_enabled, persist_status);
        }));
    });

    let enabled = data
        .get_untracked()
        .setting_bool("enableTimestampNotes", true);
    if !enabled || info.is_live || video_id.is_empty() {
        return ().into_any();
    }
    let text = RwSignal::new(String::new());
    let notice = RwSignal::new(String::new());
    let title = info.title.clone();
    let note_video = video_id.clone();
    let note_channel = channel_name.clone();
    let on_add = move |_| {
        let position = WATCH_TRACKER.with(|slot| {
            let slot = slot.borrow();
            (slot.0 == note_video)
                .then(|| slot.1.position_secs)
                .flatten()
        });
        let Some(position) = position else {
            notice.set(crate::i18n::tr(
                "Timestamp Notes.Play First",
                "Play the video first, then add a note at that moment.",
            ));
            return;
        };
        let now = now_ms();
        let draft = TimestampNote {
            id: unique_local_id("note", now),
            video_id: note_video.clone(),
            external_url: String::new(),
            title: title.clone(),
            channel_name: note_channel.clone(),
            thumbnail: String::new(),
            seconds: position.floor() as i64,
            text: text.get_untracked(),
            created_at_ms: now,
            updated_at_ms: now,
        };
        let mut existing = data
            .get_untracked()
            .setting("timestampNotes")
            .map(normalize_timestamp_notes)
            .unwrap_or_default();
        existing.extend(PENDING_WATCH.with(|slot| slot.borrow().notes.clone()));
        match prepare_timestamp_note(&existing, draft) {
            Ok(note) => {
                let marker = note.text.is_empty();
                PENDING_WATCH.with(|slot| slot.borrow_mut().notes.push(note));
                persist_pending_watch(data, persist_enabled, persist_status);
                text.set(String::new());
                notice.set(if marker {
                    crate::i18n::tr("Timestamp Notes.Marker Added", "Marker added.")
                } else {
                    crate::i18n::tr("Timestamp Notes.Note Saved", "Note saved.")
                });
            }
            Err(NoteAdd::MarkerExists(_)) => notice.set(crate::i18n::tr(
                "Timestamp Notes.Marker Exists",
                "This moment is already marked.",
            )),
            Err(NoteAdd::Full) => notice.set(crate::i18n::tr(
                "Timestamp Notes.Full",
                "Too many notes to add another.",
            )),
            Err(_) => notice.set(crate::i18n::tr(
                "Timestamp Notes.Save Failed",
                "The note could not be saved.",
            )),
        }
    };
    view! {
        <div class="timestamp-note-add">
            <label>
                {crate::i18n::tr("Timestamp Notes.Add Note", "Add a note at the current moment")}
                <input
                    type="text"
                    prop:value=move || text.get()
                    on:input=move |event| text.set(event_target_value(&event))
                />
            </label>
            <button type="button" on:click=on_add>
                {crate::i18n::tr("Timestamp Notes.Add Note", "Add note")}
            </button>
            {move || {
                let notice = notice.get();
                (!notice.is_empty()).then(|| view! { <p role="status">{notice}</p> })
            }}
        </div>
    }
    .into_any()
}

fn watch_shell_with_sabr(
    info: WatchInfo,
    queue: Vec<VideoRow>,
    autoplay: AutoplayHostConfig,
    sabr_request: Option<crate::player::PoTokenMintRequest>,
    on_queue_open: Callback<VideoRow>,
) -> impl IntoView {
    match sabr_request {
        Some(request) => view! {
            <WatchShell
                info=info
                queue=queue
                autoplay_next=autoplay.autoplay_next
                autoplay_interval_secs=autoplay.interval_secs
                sabr_mint_request=request
                on_player_bridge=player_bridge_callback()
                on_queue_open=on_queue_open
            />
        }
        .into_any(),
        None => view! {
            <WatchShell
                info=info
                queue=queue
                autoplay_next=autoplay.autoplay_next
                autoplay_interval_secs=autoplay.interval_secs
                on_player_bridge=player_bridge_callback()
                on_queue_open=on_queue_open
            />
        }
        .into_any(),
    }
}

/// The user-visible playback notice for a SABR watch document on
/// a page without a working UMP hook, or `None` when the hook can
/// serve segments or the document is not SABR at all. The plain
/// web has no shell to inject `window.OpenTubeXHost.sabrUmpRequest`,
/// so `WatchShell` falls back to a direct/manifest stream when the
/// document carries one and otherwise lands in its error state;
/// either way the user reads this plain-language line instead of
/// only the player's raw host-callback error. Which case applies
/// comes from the same resolution the player uses
/// (`playback_source_from_innertube`), plus the manifest outside
/// the document `watch_player` falls back to, so the notice never
/// claims a fallback that is not there or hides one that is.
fn plain_web_ump_notice(
    playback_doc: Option<&Value>,
    manifest_src: Option<&str>,
    ump_host: crate::player::SabrUmpHost,
) -> Option<(&'static str, &'static str, &'static str)> {
    use crate::player::{playback_source_from_innertube, PlaybackSource, SabrUmpHost};
    let doc = playback_doc?;
    if matches!(ump_host, SabrUmpHost::Present | SabrUmpHost::Web) {
        return None;
    }
    let fallback = manifest_src.is_some_and(|src| !src.trim().is_empty())
        || matches!(
            playback_source_from_innertube(doc, ump_host),
            Ok(PlaybackSource::Direct { .. } | PlaybackSource::Manifest { .. })
        );
    Some(match (ump_host, fallback) {
        (SabrUmpHost::NotAFunction, true) => (
            "status",
            "Player.Playback Helper Fallback",
            "This build's playback helper is not working, so a fallback stream is playing instead of the main one.",
        ),
        (SabrUmpHost::NotAFunction, false) => (
            "alert",
            "Player.Playback Helper Unavailable",
            "This build's playback helper is not working, and this video has no fallback stream, so it cannot play here. The desktop app can play it.",
        ),
        (_, true) => (
            "status",
            "Player.Plain Web Fallback",
            "The plain web build cannot play this video's main stream, so a fallback stream is playing instead. The desktop app plays the main stream.",
        ),
        (_, false) => (
            "alert",
            "Player.Plain Web Unavailable",
            "The plain web build cannot play this video's main stream, and it has no fallback stream, so it cannot play here. The desktop app can play it.",
        ),
    })
}

/// [`plain_web_ump_notice`] as a view, probing the hook the same
/// way `WatchShell` does (fresh per mount; absent off wasm).
fn plain_web_ump_notice_view(info: &WatchInfo) -> AnyView {
    #[cfg(target_arch = "wasm32")]
    let ump_host = crate::player::bridge::sabr_ump_host();
    #[cfg(not(target_arch = "wasm32"))]
    let ump_host = crate::player::SabrUmpHost::Absent;
    match plain_web_ump_notice(
        info.playback_doc.as_ref(),
        info.manifest_src.as_deref(),
        ump_host,
    ) {
        Some((role, key, message)) => {
            let message = crate::i18n::tr(key, message);
            let class = if role == "alert" {
                "route-error feed-error"
            } else {
                "route-loading"
            };
            view! { <p class=class role=role>{message}</p> }.into_any()
        }
        None => ().into_any(),
    }
}

/// One external-screen bridge command as the bridge host takes
/// it. `loadExternal` becomes `mountExternal` against the
/// screen's own `#player-bridge` container: the bridge host
/// iframes an embed (which `loadExternal` itself rejects, since
/// no Shaka player can drive another player's page) and creates
/// plus attaches a player for a direct stream, so the single
/// external UI plays both kinds. `Stop` (route leave) becomes
/// `unmountExternal`, which also tears an embed down where no
/// player ever attached. Everything else (play/pause toggle for
/// a direct stream) passes through unchanged; for an embed the
/// bridge honestly rejects it as no-player.
pub fn external_host_command(command: &crate::player::BridgeCommand) -> Value {
    use crate::player::BridgeCommand;
    match command {
        BridgeCommand::LoadExternal {
            url,
            embed,
            mime_type,
            start_time,
            autoplay,
            ..
        } => json!({
            "type": "mountExternal",
            "containerId": "player-bridge",
            "url": url,
            "embed": embed,
            "mimeType": mime_type,
            "startTime": start_time,
            "autoplay": autoplay,
        }),
        BridgeCommand::Stop => json!({ "type": "unmountExternal" }),
        other => other.to_json(),
    }
}

/// Whether one queued bridge command JSON is an embed load the
/// dispatch guard in `player::bridge::dispatch` would refuse: an
/// embed renders a page, so its `src` must be a cross-origin
/// `http(s)` URL with a host. Queued commands are raw JSON (the
/// external host's `mountExternal` shape has no `BridgeCommand`),
/// so the flush re-checks them here instead of trusting that
/// every producer went through `dispatch`. Non-embed commands and
/// unparsable JSON pass through unchanged; the bridge itself
/// rejects what it cannot route.
#[cfg(any(target_arch = "wasm32", test))]
fn queued_embed_refused(json: &str, origin: &str) -> bool {
    let Ok(doc) = serde_json::from_str::<Value>(json) else {
        return false;
    };
    if !matches!(
        doc.get("type").and_then(Value::as_str),
        Some("mountExternal" | "loadExternal")
    ) || doc.get("embed").and_then(Value::as_bool) != Some(true)
    {
        return false;
    }
    let Some(url) = doc.get("url").and_then(Value::as_str) else {
        return true;
    };
    let url = url.trim();
    // Same host test as the dispatch guard: lowercase `http(s)://`
    // plus a non-empty host in the authority.
    let host = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
        .map(|rest| rest.split(['/', '?', '#']).next().unwrap_or_default())
        .map(|authority| authority.rsplit('@').next().unwrap_or_default())
        .map(|authority| authority.split(':').next().unwrap_or_default())
        .unwrap_or_default();
    host.is_empty() || crate::player::embed_url_same_origin(url, origin)
}

/// Sends one external command through [`external_host_command`];
/// before the bridge module loads this lands on the stub
/// `bridge_mount` installs and queues for the flush, like watch
/// commands.
fn dispatch_external_command(command: &crate::player::BridgeCommand) {
    #[cfg(target_arch = "wasm32")]
    bridge_mount::send_json(&external_host_command(command).to_string());
    #[cfg(not(target_arch = "wasm32"))]
    let _ = command;
}

/// External route mount: load the bridge module (no watch
/// player; `mountExternal` creates what it needs) so the
/// screen's queued commands flush to the real bridge.
fn mount_external_bridge(_video_id: String) {
    #[cfg(target_arch = "wasm32")]
    bridge_mount::mount_external();
}

fn external_bridge_callback() -> Callback<String> {
    Callback::new(mount_external_bridge)
}

/// External route teardown: unmount the bridge host's embed or
/// direct player. The screen already dispatched `Stop` (the
/// same unmount) before this callback; the bridge's unmount is
/// idempotent, and this also covers a mount the screen never
/// requested play for.
fn unmount_external_bridge(_video_id: String) {
    #[cfg(target_arch = "wasm32")]
    bridge_mount::unmount_external();
}

fn external_unmount_callback() -> Callback<String> {
    Callback::new(unmount_external_bridge)
}

/// WASM side of [`mount_player_bridge`]; see its doc. All DOM and
/// bridge access goes through `Reflect`, like the rest of this file,
/// because the `web-sys` features for `Document` are not enabled.
#[cfg(target_arch = "wasm32")]
mod bridge_mount {
    use super::promise;
    use leptos::web_sys::js_sys::{Function, Object, Reflect};
    use std::cell::{Cell, RefCell};
    use wasm_bindgen::closure::Closure;
    use wasm_bindgen::{JsCast, JsValue};

    thread_local! {
        /// Bridge commands sent before the player attached.
        static QUEUE: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
        /// Event handler registered against the stub bridge.
        static HANDLER: RefCell<Option<JsValue>> = const { RefCell::new(None) };
        /// The attached player handle, destroyed on the next mount.
        static PLAYER: RefCell<Option<JsValue>> = const { RefCell::new(None) };
        /// Mount generation: the loading shell and the ready shell
        /// both mount, and only the latest may attach and flush
        /// the queued load. Without this the first createPlayer
        /// to resolve attaches to a detached video element and
        /// consumes the load, leaving the visible player Loading
        /// forever (fast document fetch) while a slow fetch
        /// never races and plays.
        static GENERATION: Cell<u32> = const { Cell::new(0) };
        /// The bridge's real `send`, captured before the first
        /// queueing mount replaces it. A second mount must not
        /// capture the queue function as the "original" to
        /// restore, or every later command queues forever and
        /// the load never reaches the player.
        static REAL_SEND: RefCell<Option<JsValue>> = const { RefCell::new(None) };
        static MOUNTING: Cell<bool> = const { Cell::new(false) };
    }

    fn window() -> Option<JsValue> {
        leptos::web_sys::window().map(JsValue::from)
    }

    fn container(window: &JsValue) -> Option<JsValue> {
        let document = promise::get(window, "document")?;
        promise::call(
            &document,
            "getElementById",
            &[JsValue::from_str("player-bridge")],
        )
        .ok()
    }

    /// Reports a mount failure to the Rust event sink as
    /// `bridgeFailed`, so the player leaves Loading for Error
    /// instead of spinning forever behind the status text. The
    /// real bridge routes it through `emitEvent`; before the
    /// module loads, the stub handler takes the JSON directly.
    fn notify_failed(window: &JsValue, message: &str) {
        if let Some(bridge) = real_bridge(window) {
            let detail = Object::new();
            let _ = Reflect::set(
                &detail,
                &JsValue::from_str("message"),
                &JsValue::from_str(message),
            );
            let _ = promise::call(
                &bridge,
                "emitEvent",
                &[JsValue::from_str("bridgeFailed"), JsValue::from(detail)],
            );
            return;
        }
        if let Some(handler) = HANDLER.with(|slot| slot.borrow().clone()) {
            if let Ok(handler) = handler.dyn_into::<Function>() {
                let json = serde_json::json!({
                    "type": "bridgeFailed", "message": message,
                })
                .to_string();
                let _ = handler.call1(&JsValue::NULL, &JsValue::from_str(&json));
            }
        }
    }

    fn set_status(window: &JsValue, message: &str) {
        if let Some(container) = container(window) {
            let _ = Reflect::set(
                &container,
                &JsValue::from_str("textContent"),
                &JsValue::from_str(message),
            );
        }
    }

    fn queue_send() -> JsValue {
        let send = Closure::wrap(Box::new(|json: String| {
            QUEUE.with(|queue| queue.borrow_mut().push(json));
        }) as Box<dyn FnMut(String)>)
        .into_js_value();
        let _ = Reflect::set(&send, &JsValue::from_str("__otxQueue"), &JsValue::TRUE);
        send
    }

    fn is_queue_send(send: &JsValue) -> bool {
        promise::get(send, "__otxQueue").is_some_and(|mark| mark.is_truthy())
    }

    /// The real bridge module, when it has replaced the stub.
    fn real_bridge(window: &JsValue) -> Option<JsValue> {
        promise::get(window, "OpenTubeXBridge")
            .filter(|bridge| promise::get(bridge, "createPlayer").is_some())
    }

    /// Sends one command JSON to the real bridge, refusing an
    /// embed load the dispatch guard would refuse (see
    /// [`super::queued_embed_refused`]) with the same `error`
    /// event `player::bridge::dispatch` emits, never a silent
    /// drop. Everything else passes through unchanged.
    fn send_guarded(bridge: &JsValue, json: &str) {
        let origin = window()
            .and_then(|window| promise::get(&window, "location"))
            .and_then(|location| promise::get(&location, "origin"))
            .and_then(|origin| origin.as_string())
            .unwrap_or_default();
        if super::queued_embed_refused(json, &origin) {
            let detail = Object::new();
            let _ = Reflect::set(
                &detail,
                &JsValue::from_str("message"),
                &JsValue::from_str("external embed refused: not a cross-origin page"),
            );
            let _ = promise::call(
                bridge,
                "emitEvent",
                &[JsValue::from_str("error"), JsValue::from(detail)],
            );
            return;
        }
        let _ = promise::call(bridge, "send", &[JsValue::from_str(json)]);
    }

    /// Sends one command JSON to the bridge, or queues it on the
    /// stub until the module loads and the mount flushes it. A
    /// loaded bridge gets the embed guard at once; a queued
    /// command gets it at flush time, so the refusal is reported
    /// against the real bridge either way.
    pub fn send_json(json: &str) {
        match window().and_then(|window| promise::get(&window, "OpenTubeXBridge")) {
            Some(bridge) if promise::get(&bridge, "createPlayer").is_some() => {
                send_guarded(&bridge, json);
            }
            Some(bridge) => {
                let _ = promise::call(&bridge, "send", &[JsValue::from_str(json)]);
            }
            None => QUEUE.with(|queue| queue.borrow_mut().push(json.to_owned())),
        }
    }

    fn flush_queue(bridge: &JsValue) {
        for json in QUEUE.with(|queue| std::mem::take(&mut *queue.borrow_mut())) {
            send_guarded(bridge, &json);
        }
    }

    pub fn mount(video_id: String) {
        ensure_loaded(Box::new(move |window, bridge| {
            start_player(window, bridge, video_id)
        }));
    }

    /// External route: the bridge module only, no watch player.
    /// Queued `mountExternal` commands flush once it loads; the
    /// bridge host then iframes the embed or creates and attaches
    /// its own player for a direct stream.
    pub fn mount_external() {
        ensure_loaded(Box::new(|_window, bridge| flush_queue(&bridge)));
    }

    /// Loads `player-bridge.js` beside the page when absent
    /// (stubbing `send`/`onEvent` so registrations queue), then
    /// hands the real bridge to `ready`. A load already in
    /// flight keeps the first caller's `ready`; its flush still
    /// sends every queued command in order.
    fn ensure_loaded(ready: Box<dyn FnOnce(JsValue, JsValue)>) {
        let Some(window) = window() else { return };
        if let Some(bridge) = real_bridge(&window) {
            ready(window, bridge);
            return;
        }
        if MOUNTING.with(Cell::get) {
            return;
        }
        MOUNTING.with(|mounting| mounting.set(true));
        // Stub so the screens' send/onEvent registrations land
        // somewhere until the real module replaces it.
        let stub = Object::new();
        let _ = Reflect::set(&stub, &JsValue::from_str("send"), &queue_send());
        let on_event = Closure::wrap(Box::new(|handler: JsValue| {
            HANDLER.with(|slot| *slot.borrow_mut() = Some(handler));
        }) as Box<dyn FnMut(JsValue)>)
        .into_js_value();
        let _ = Reflect::set(&stub, &JsValue::from_str("onEvent"), &on_event);
        let _ = Reflect::set(
            &window,
            &JsValue::from_str("OpenTubeXBridge"),
            &JsValue::from(stub),
        );
        // Dynamic import of the bridge module beside the page; the
        // module installs `window.OpenTubeXBridge` itself.
        let importer = promise::get(&window, "Function")
            .and_then(|ctor| ctor.dyn_into::<Function>().ok())
            .and_then(|ctor| {
                ctor.call2(
                    &window,
                    &JsValue::from_str("url"),
                    &JsValue::from_str("return import(url)"),
                )
                .ok()
            })
            .and_then(|importer| importer.dyn_into::<Function>().ok())
            .and_then(|importer| {
                importer
                    .call1(&window, &JsValue::from_str("./player-bridge.js"))
                    .ok()
            });
        let Some(imported) = importer else {
            MOUNTING.with(|mounting| mounting.set(false));
            set_status(&window, "Player bridge could not be loaded.");
            notify_failed(&window, "Player bridge could not be loaded.");
            return;
        };
        let window_ok = window.clone();
        promise::then(
            &imported,
            Box::new(move |_module| {
                MOUNTING.with(|mounting| mounting.set(false));
                match real_bridge(&window_ok) {
                    Some(bridge) => {
                        // A refused handler registration means
                        // no player event ever reaches the
                        // screens; say so in the container
                        // instead of starting a player that
                        // spins in Loading forever.
                        let registered = match HANDLER.with(|slot| slot.borrow_mut().take()) {
                            Some(handler) => promise::call(&bridge, "onEvent", &[handler]).is_ok(),
                            None => true,
                        };
                        if registered {
                            ready(window_ok, bridge);
                        } else {
                            super::log_console_warn("player bridge onEvent failed");
                            set_status(&window_ok, "Player bridge could not be loaded.");
                            notify_failed(&window_ok, "Player bridge could not be loaded.");
                        }
                    }
                    None => {
                        set_status(&window_ok, "Player bridge could not be loaded.");
                        notify_failed(&window_ok, "Player bridge could not be loaded.");
                    }
                }
                JsValue::UNDEFINED
            }),
            Box::new(move |error| {
                MOUNTING.with(|mounting| mounting.set(false));
                QUEUE.with(|queue| queue.borrow_mut().clear());
                let message = format!(
                    "Player bridge could not be loaded: {}",
                    promise::error_text(&error)
                );
                set_status(&window, &message);
                notify_failed(&window, &message);
            }),
        );
    }

    /// External teardown: queued commands and the stub handler
    /// drop, and a loaded bridge unmounts its embed/direct host
    /// (idempotent there, so the screen's `Stop` plus this is
    /// one effective teardown).
    pub fn unmount_external() {
        QUEUE.with(|queue| queue.borrow_mut().clear());
        HANDLER.with(|slot| *slot.borrow_mut() = None);
        if let Some(bridge) = window().and_then(|window| real_bridge(&window)) {
            let _ = promise::call(
                &bridge,
                "send",
                &[JsValue::from_str(r#"{"type":"unmountExternal"}"#)],
            );
        }
    }

    fn start_player(window: JsValue, bridge: JsValue, video_id: String) {
        let generation = GENERATION.with(|generation| {
            let next = generation.get().wrapping_add(1);
            generation.set(next);
            next
        });
        let Some(container) = container(&window) else {
            notify_failed(&window, "Player container is not in the document.");
            return;
        };
        if let Some(previous) = PLAYER.with(|slot| slot.borrow_mut().take()) {
            let _ = promise::call(&previous, "destroy", &[]);
        }
        let Some(document) = promise::get(&window, "document") else {
            notify_failed(&window, "Player document is unavailable.");
            return;
        };
        let Ok(video) = promise::call(&document, "createElement", &[JsValue::from_str("video")])
        else {
            notify_failed(&window, "Player video element could not be created.");
            return;
        };
        let _ = Reflect::set(&video, &JsValue::from_str("controls"), &JsValue::TRUE);
        let _ = Reflect::set(&video, &JsValue::from_str("playsInline"), &JsValue::TRUE);
        let _ = Reflect::set(
            &video,
            &JsValue::from_str("className"),
            &JsValue::from_str("player-video"),
        );
        let _ = promise::call(&container, "replaceChildren", &[video.clone()]);
        let _ = Reflect::set(
            &container,
            &JsValue::from_str("data-video-id"),
            &JsValue::from_str(&video_id),
        );
        // Queue sends until the player attaches, then restore the
        // bridge's own send and flush in order.
        if let Some(send) = promise::get(&bridge, "send") {
            if !is_queue_send(&send) {
                REAL_SEND.with(|slot| *slot.borrow_mut() = Some(send));
            }
        }
        let original_send = REAL_SEND.with(|slot| slot.borrow().clone());
        let _ = Reflect::set(&bridge, &JsValue::from_str("send"), &queue_send());
        let shaka_url = promise::get(&window, "OpenTubeXShakaUrl")
            .and_then(|url| url.as_string())
            .and_then(|url| crate::player::trimmed_shaka_url(&url).map(str::to_owned))
            .unwrap_or_else(|| "./shaka-player.js".to_owned());
        let bridge_events = bridge.clone();
        let on_event = Closure::wrap(Box::new(move |kind: JsValue, detail: JsValue| {
            // The watch page's tap (watch statistics, note
            // position) hears the event beside the player's own
            // sink; the detail's position snapshot rides along.
            if let Some(kind) = kind.as_string() {
                let current_time =
                    promise::get(&detail, "currentTime").and_then(|value| value.as_f64());
                super::PLAYBACK_TAP.with(|slot| {
                    if let Some(tap) = slot.borrow().clone() {
                        tap(&kind, current_time);
                    }
                });
            }
            let _ = promise::call(&bridge_events, "emitEvent", &[kind, detail]);
        }) as Box<dyn FnMut(JsValue, JsValue)>)
        .into_js_value();
        let options = Object::new();
        let _ = Reflect::set(
            &options,
            &JsValue::from_str("shakaUrl"),
            &JsValue::from_str(&shaka_url),
        );
        let _ = Reflect::set(&options, &JsValue::from_str("video"), &video);
        let _ = Reflect::set(&options, &JsValue::from_str("onEvent"), &on_event);
        let created = promise::call(&bridge, "createPlayer", &[JsValue::from(options)]);
        let restore: std::rc::Rc<dyn Fn() -> Option<JsValue>> = {
            let bridge = bridge.clone();
            std::rc::Rc::new(move || {
                if let Some(send) = &original_send {
                    let _ = Reflect::set(&bridge, &JsValue::from_str("send"), send);
                }
                original_send.clone()
            })
        };
        match created {
            Ok(created) => {
                let restore_ok = restore.clone();
                let bridge_ok = bridge.clone();
                let window_ok = window.clone();
                promise::then(
                    &created,
                    Box::new(move |player| {
                        if GENERATION.with(Cell::get) != generation {
                            // A newer mount owns the container and
                            // the queue now; drop this player
                            // without touching either.
                            let _ = promise::call(&player, "destroy", &[]);
                            return JsValue::UNDEFINED;
                        }
                        // A refused attach leaves commands
                        // routing nowhere; fail like a refused
                        // create instead of flushing the queue
                        // into an unattached bridge and spinning
                        // in Loading.
                        if let Err(message) =
                            promise::call(&bridge_ok, "attachPlayer", &[player.clone()])
                        {
                            restore_ok();
                            QUEUE.with(|queue| queue.borrow_mut().clear());
                            let _ = promise::call(&player, "destroy", &[]);
                            let message = format!("Player unavailable: {message}");
                            set_status(&window_ok, &message);
                            notify_failed(&window_ok, &message);
                            return JsValue::UNDEFINED;
                        }
                        PLAYER.with(|slot| *slot.borrow_mut() = Some(player));
                        // `restore_ok` put the bridge's own `send`
                        // back, so flushing through it keeps the
                        // order and adds the embed guard.
                        if restore_ok().is_some() {
                            flush_queue(&bridge_ok);
                        }
                        JsValue::UNDEFINED
                    }),
                    Box::new(move |error| {
                        if GENERATION.with(Cell::get) != generation {
                            return;
                        }
                        restore();
                        QUEUE.with(|queue| queue.borrow_mut().clear());
                        let message =
                            format!("Player unavailable: {}", promise::error_text(&error));
                        set_status(&window, &message);
                        notify_failed(&window, &message);
                    }),
                );
            }
            Err(message) => {
                restore();
                QUEUE.with(|queue| queue.borrow_mut().clear());
                let message = format!("Player unavailable: {message}");
                set_status(&window, &message);
                notify_failed(&window, &message);
            }
        }
    }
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
fn window_hostname() -> String {
    use leptos::web_sys::js_sys::Reflect;
    use wasm_bindgen::JsValue;
    let Some(window) = leptos::web_sys::window() else {
        return String::new();
    };
    Reflect::get(&window, &JsValue::from_str("location"))
        .ok()
        .and_then(|location| Reflect::get(&location, &JsValue::from_str("hostname")).ok())
        .and_then(|hostname| hostname.as_string())
        .unwrap_or_default()
}

#[cfg(not(target_arch = "wasm32"))]
fn window_hostname() -> String {
    String::new()
}

#[cfg(target_arch = "wasm32")]
fn set_hash(hash: &str) {
    use leptos::web_sys::js_sys::Reflect;
    use wasm_bindgen::JsValue;
    // A refused write leaves the URL naming the previous
    // screen while the tab shows the new one; a reload then
    // lands elsewhere. Log it (never the hash itself).
    let written = leptos::web_sys::window().is_some_and(|window| {
        Reflect::get(&window, &JsValue::from_str("location")).is_ok_and(|location| {
            matches!(
                Reflect::set(
                    &location,
                    &JsValue::from_str("hash"),
                    &JsValue::from_str(hash),
                ),
                Ok(true)
            )
        })
    });
    if !written {
        log_console_warn("hash write failed");
    }
}

/// Writes the hash through the History API for the incognito
/// neutral hash. Entering incognito pushes a neutral entry so
/// Back returns to the normal tab's entry instead of that
/// entry being overwritten; moving inside incognito replaces
/// the neutral entry, so no incognito route reaches history.
#[cfg(target_arch = "wasm32")]
fn set_hash_history(hash: &str, push: bool) {
    use leptos::web_sys::js_sys::{Function, Reflect};
    use wasm_bindgen::{JsCast, JsValue};
    // A refused write leaves the previous entry showing;
    // for the incognito neutral hash that entry names a
    // normal route, so log it (never the hash itself).
    let Some(window) = leptos::web_sys::window() else {
        log_console_warn("hash history write failed");
        return;
    };
    let Ok(history) = Reflect::get(&window, &JsValue::from_str("history")) else {
        log_console_warn("hash history write failed");
        return;
    };
    let method = if push { "pushState" } else { "replaceState" };
    let Ok(replace) = Reflect::get(&history, &JsValue::from_str(method))
        .and_then(|f| f.dyn_into::<Function>().map_err(|_| JsValue::NULL))
    else {
        log_console_warn("hash history write failed");
        return;
    };
    if replace
        .call3(
            &history,
            &JsValue::NULL,
            &JsValue::from_str(""),
            &JsValue::from_str(hash),
        )
        .is_err()
    {
        log_console_warn("hash history write failed");
    }
}

/// Shows the incognito neutral hash: pushes a fresh entry
/// when the current one still names a normal route (entering
/// incognito), replaces when already neutral (moving inside
/// it, or forcing Back/forward attempts back to neutral).
#[cfg(target_arch = "wasm32")]
fn set_incognito_hash() {
    set_hash_history("#/", current_hash() != "#/" && !current_hash().is_empty());
}

/// Moves keyboard focus to a tab button after arrow-key
/// navigation activates it (roving tabindex alone would leave
/// focus on the now-unselected tab).
fn focus_tab_button(id: &str) {
    #[cfg(target_arch = "wasm32")]
    {
        use wasm_bindgen::JsValue;
        if let Some(element) = leptos::web_sys::window()
            .map(JsValue::from)
            .and_then(|window| promise::get(&window, "document"))
            .and_then(|document| {
                promise::call(
                    &document,
                    "getElementById",
                    &[JsValue::from_str(&format!("tab-button-{id}"))],
                )
                .ok()
            })
        {
            let _ = promise::call(&element, "focus", &[]);
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _ = id;
}

/// Keeps the active tab visible in the top tab strip, like
/// the original TabBar: a restored session or a new tab at
/// the end of the strip can leave the active tab off-screen
/// to the right, with the hidden scrollbar giving no hint
/// that the strip scrolls at all.
fn reveal_active_tab(id: &str) {
    #[cfg(target_arch = "wasm32")]
    {
        use wasm_bindgen::JsValue;
        // Deferred one frame: the effect that calls this is
        // created before the tab list view, so on a tab
        // change it runs before the new tab button reaches
        // the DOM and the lookup would find nothing.
        let id = id.to_owned();
        let reveal = wasm_bindgen::closure::Closure::once_into_js(move || {
            if let Some(element) = leptos::web_sys::window()
                .map(JsValue::from)
                .and_then(|window| promise::get(&window, "document"))
                .and_then(|document| {
                    promise::call(
                        &document,
                        "getElementById",
                        &[JsValue::from_str(&format!("tab-item-{id}"))],
                    )
                    .ok()
                })
            {
                let options = leptos::web_sys::js_sys::Object::new();
                let _ = leptos::web_sys::js_sys::Reflect::set(
                    &options,
                    &JsValue::from_str("block"),
                    &JsValue::from_str("nearest"),
                );
                let _ = leptos::web_sys::js_sys::Reflect::set(
                    &options,
                    &JsValue::from_str("inline"),
                    &JsValue::from_str("nearest"),
                );
                let _ = promise::call(&element, "scrollIntoView", &[options.into()]);
            }
        });
        if let Some(window) = leptos::web_sys::window().map(JsValue::from) {
            let _ = promise::call(&window, "requestAnimationFrame", &[reveal]);
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _ = id;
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
/// preserved on the merged document; search, playlist, and hashtag
/// page by number, stopping at the playlist's `videoCount` when it
/// says the first page already holds everything. A watch document
/// here is the comments document (the video itself has its own
/// cache entry), paging by its continuation. Channel home and
/// about have no next page here.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
fn initial_page(route: &Route, doc: Value) -> RoutePage {
    let items: Vec<Value> = match route {
        Route::Channel { .. } => doc
            .get("tabItems")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default(),
        Route::Search { .. }
        | Route::Playlist { .. }
        | Route::Hashtag { .. }
        | Route::Watch { .. } => page_items(&doc).to_vec(),
        _ => Vec::new(),
    };
    let next = match route {
        Route::Channel { .. } => continuation_from_document(&doc)
            .filter(|token| next_page_url("", route, token).is_some())
            .map(NextPage::Continuation),
        Route::Watch { .. } => continuation_from_document(&doc).map(NextPage::Continuation),
        // A local (Innertube) search document is an object with
        // `results` and its own continuation; paging it by
        // Invidious page number mixes backends. No token means
        // the local last page, however many rows it held. The
        // Invidious answer is a bare array and pages by number.
        Route::Search { .. } if doc.get("results").is_some() => {
            continuation_from_document(&doc).map(NextPage::Continuation)
        }
        Route::Search { .. } | Route::Hashtag { .. } if !items.is_empty() => {
            Some(NextPage::Page(2))
        }
        // `pageVideoCount` counts rows before unavailable ones
        // dropped out: an all-unavailable first page still has
        // a next page, and completeness counts fetched rows,
        // not the playable ones left.
        Route::Playlist { .. }
            if playlist_fetched_rows(&doc, items.len()) > 0
                && !playlist_complete(&doc, playlist_fetched_rows(&doc, items.len())) =>
        {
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

/// Rows fetched so far for a playlist document, unavailable
/// included: `fetchedRows` once paging wrote it, else the first
/// page's `pageVideoCount`, else the rows still held.
fn playlist_fetched_rows(doc: &Value, held: usize) -> usize {
    doc.get("fetchedRows")
        .or_else(|| doc.get("pageVideoCount"))
        .and_then(Value::as_u64)
        .map(|rows| rows as usize)
        .unwrap_or(held)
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
/// (only an empty page or reaching `videoCount` ends it: an
/// all-duplicate page still advances, like `Hashtag.vue`'s
/// `hasMoreVideos = fetchedVideos.length > 0`, since the page
/// number itself cannot loop). Failure, including an `error`
/// field in the
/// document, records the message and keeps items and marker.
fn apply_next_page(page: &mut RoutePage, route: &Route, result: Result<Value, String>) {
    page.loading_more = false;
    let doc = match result.and_then(reject_error_document) {
        Ok(doc) => doc,
        Err(message) => {
            page.load_error = Some(message);
            return;
        }
    };
    page.load_error = None;
    // Playlist pages normalize like the first (unavailable rows
    // drop, feed rows normalize); `fetched` stays the raw row
    // count so an all-unavailable page still advances instead
    // of looking like the end, and completeness counts every
    // fetched row against `videoCount`.
    let doc = if matches!(route, Route::Playlist { .. }) {
        playlist_document(doc)
    } else {
        doc
    };
    let fetched = playlist_fetched_rows(&doc, page_items(&doc).len());
    let fetched_before = playlist_fetched_rows(&page.doc, page.items.len());
    let added = merge_page_items(&mut page.items, page_items(&doc));
    if matches!(route, Route::Playlist { .. }) {
        let total = fetched_before + fetched;
        if let Some(object) = page.doc.as_object_mut() {
            object.insert("fetchedRows".to_owned(), Value::from(total as u64));
        }
    }
    page.next = match &page.next {
        Some(NextPage::Continuation(previous)) if added > 0 => continuation_from_document(&doc)
            .filter(|token| {
                token != previous
                    && (matches!(route, Route::Search { .. })
                        || next_page_api_url(
                            "",
                            route,
                            &NextPage::Continuation(token.clone()),
                            false,
                        )
                        .is_some())
            })
            .map(NextPage::Continuation),
        Some(NextPage::Page(number)) if fetched > 0 => {
            let held = playlist_fetched_rows(&page.doc, page.items.len());
            let complete = matches!(route, Route::Playlist { .. })
                && (playlist_complete(&doc, held) || playlist_complete(&page.doc, held));
            (!complete).then(|| NextPage::Page(number + 1))
        }
        _ => None,
    };
}

/// The API URL of the next page, from the data layer's builders.
/// Watch pages are its comments; `sort_newest` must match the
/// order the continuation token was issued for, so it is the
/// same toggle the first comments fetch used.
fn next_page_api_url(
    instance: &str,
    route: &Route,
    next: &NextPage,
    sort_newest: bool,
) -> Option<String> {
    match (route, next) {
        (Route::Watch { id }, NextPage::Continuation(token)) => {
            comments_next_page_url(instance, id, token, sort_newest)
        }
        (_, NextPage::Continuation(token)) => next_page_url(instance, route, token),
        (_, NextPage::Page(number)) => paged_route_url(instance, route, *number),
    }
}

/// First-page API URLs for a parameterized route.
#[cfg(any(target_arch = "wasm32", test))]
fn first_page_urls(instance: &str, route: &Route) -> Vec<String> {
    route_api_urls(instance, route)
}

/// First comments page for a video (`invidiousGetComments`
/// with an empty continuation), top first unless the sort
/// toggle asks for newest.
#[cfg(any(target_arch = "wasm32", test))]
fn comments_first_url(instance: &str, video_id: &str, sort_newest: bool) -> String {
    comments_first_page_url(instance, video_id, sort_newest)
}

/// In-channel search page (`searchInvidiousChannel`).
fn channel_search_api_url(
    instance: &str,
    channel_id: &str,
    query: &str,
    page: u32,
) -> Option<String> {
    channel_search_url(instance, channel_id, query, page)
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

/// Every fetch attempt gets a fresh generation stamped onto its
/// cache key. The base key (instance plus route, comments video,
/// or channel search) says what the entry is for; the stamp says
/// which attempt wrote it. Completion callbacks compare the whole
/// stamped key, so a slow earlier attempt (navigating A to B back
/// to A, Retry, re-running the same channel search) finishing
/// after a newer one started is dropped instead of overwriting
/// the newer state with its stale result or error. The separator
/// is a control character no base key carries (route paths are
/// percent-encoded, instances reject whitespace, and the search
/// input is one line), so a query ending in digits cannot alias
/// another attempt's stamp.
static FETCH_GENERATION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

fn stamped_fetch_key(base: &str) -> String {
    let generation = FETCH_GENERATION.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    format!("{base}\u{1}{generation}")
}

/// Whether a stamped cache key belongs to `base`, any generation.
fn fetch_key_matches(cached_key: &str, base: &str) -> bool {
    match cached_key.rsplit_once('\u{1}') {
        Some((cached_base, generation))
            if !generation.is_empty() && generation.bytes().all(|byte| byte.is_ascii_digit()) =>
        {
            cached_base == base
        }
        _ => cached_key == base,
    }
}

/// Cache base key for a route fetch: instance, backend plan,
/// and path, so changing the instance, the backend preference,
/// or the injected Innertube session refetches instead of
/// serving the previous backend's document.
fn route_cache_key(instance: &str, plan: &[Backend], route: &Route) -> String {
    format!("{instance}|{plan:?}|{}", route.to_path())
}

/// Base cache key of one route fetch: [`route_cache_key`] plus
/// the tab (Trending categories) and, for Trending, the region,
/// so changing the region setting refetches instead of serving
/// the previous region's document (`Trending.vue` watches the
/// region and caches per region).
fn route_fetch_base_key(
    instance: &str,
    plan: &[Backend],
    route: &Route,
    tab: Option<&str>,
    region: &str,
) -> String {
    let mut base = route_cache_key(instance, plan, route);
    if let Some(tab) = tab {
        base.push_str("|tab:");
        base.push_str(tab);
    }
    if matches!(route, Route::Trending) {
        base.push_str("|region:");
        base.push_str(region);
    }
    base
}

fn comments_cache_key(instance: &str, video_id: &str, sort_newest: bool) -> String {
    // The sort joins the key: flipping the toggle is a different
    // first page (and a different continuation family), never
    // the other order's rows served from cache.
    let sort = if sort_newest { "new" } else { "top" };
    format!("{instance}|comments:{video_id}|sort:{sort}")
}

/// Base key of the cache entry Load more pages. A watch route's
/// paginated entry is its comments (the video document itself has
/// no next page), so it keys like [`comments_fetch`], not like
/// the watch route fetch.
fn load_more_cache_key(
    instance: &str,
    plan: &[Backend],
    route: &Route,
    sort_newest: bool,
) -> String {
    match route {
        Route::Watch { id } => comments_cache_key(instance, id, sort_newest),
        _ => route_cache_key(instance, plan, route),
    }
}

/// The fetch state for a parameterized route, starting the fetch
/// on first sight of its key. Reading the cache subscribes the
/// caller, so completion re-renders the screen; a matching key
/// (re-render, subscribe toggle, back navigation) never refetches.
fn route_fetch(cache: RouteFetchCache, route: &Route, snapshot: &AppData) -> FetchState {
    route_fetch_tab(cache, route, snapshot, None)
}

/// [`route_fetch`] for a tabbed route (Trending categories): the
/// tab joins the cache key, so switching tabs fetches that
/// category instead of serving the previous tab's document, and
/// switching back refetches rather than reviving a stale entry
/// another tab overwrote.
fn route_fetch_tab(
    cache: RouteFetchCache,
    route: &Route,
    snapshot: &AppData,
    tab: Option<&str>,
) -> FetchState {
    let instance = invidious_instance(snapshot);
    let plan = route_backend_plan(snapshot, route);
    let base = route_fetch_base_key(
        instance.as_deref().unwrap_or_default(),
        &plan,
        route,
        tab,
        &trending_region(snapshot),
    );
    if let Some((cached_key, state)) = cache.get() {
        if fetch_key_matches(&cached_key, &base) {
            return state;
        }
    }
    let key = stamped_fetch_key(&base);
    if instance.is_none() && !plan.contains(&Backend::Local) {
        let state = FetchState::Error(
            "No Invidious instance is configured. Set defaultInvidiousInstance in Settings."
                .to_owned(),
        );
        cache.set(Some((key, state.clone())));
        return state;
    }
    cache.set(Some((key.clone(), FetchState::Loading)));
    start_route_fetch(
        key,
        route.clone(),
        instance,
        plan,
        innertube_context_from_settings(snapshot),
        snapshot.clone(),
        tab.unwrap_or_default().to_owned(),
        cache,
    );
    FetchState::Loading
}

/// Comments fetch state for one video, in its own cache so a
/// comments failure stays under the video. Same keying and
/// no-refetch rule as [`route_fetch`]; Load more reuses
/// [`load_more`] with the watch route, whose next page is the
/// comments continuation.
fn comments_fetch(
    cache: RouteFetchCache,
    video_id: &str,
    snapshot: &AppData,
    sort_newest: bool,
) -> FetchState {
    let instance = invidious_instance(snapshot);
    let base = comments_cache_key(
        instance.as_deref().unwrap_or_default(),
        video_id,
        sort_newest,
    );
    if let Some((cached_key, state)) = cache.get() {
        if fetch_key_matches(&cached_key, &base) {
            return state;
        }
    }
    let key = stamped_fetch_key(&base);
    let Some(instance) = instance else {
        let state = FetchState::Error(
            "No Invidious instance is configured. Set defaultInvidiousInstance in Settings."
                .to_owned(),
        );
        cache.set(Some((key, state.clone())));
        return state;
    };
    cache.set(Some((key.clone(), FetchState::Loading)));
    start_comments_fetch(key, video_id.to_owned(), instance, sort_newest, cache);
    FetchState::Loading
}

#[cfg(target_arch = "wasm32")]
fn start_comments_fetch(
    key: String,
    video_id: String,
    instance: String,
    sort_newest: bool,
    cache: RouteFetchCache,
) {
    fetch_api_url(
        instance.clone(),
        comments_first_url(&instance, &video_id, sort_newest),
        Box::new(move |result| {
            if cache
                .get_untracked()
                .is_some_and(|(cached_key, _)| cached_key == key)
            {
                let route = Route::Watch { id: video_id };
                cache.set(Some((
                    key,
                    match result.and_then(reject_error_document) {
                        Ok(doc) => FetchState::Ready(initial_page(&route, doc)),
                        Err(message) => FetchState::Error(message),
                    },
                )));
            }
        }),
    );
}

#[cfg(not(target_arch = "wasm32"))]
fn start_comments_fetch(
    key: String,
    _video_id: String,
    _instance: String,
    _sort_newest: bool,
    cache: RouteFetchCache,
) {
    cache.set(Some((
        key,
        FetchState::Error(
            "Fetching needs the browser or the Tauri shell; this host build has neither."
                .to_owned(),
        ),
    )));
}

/// One comment's loaded replies, shell-owned like the comments
/// cache so expanding survives the watch screen remounting on
/// every state change. `next` is the token the next replies
/// fetch uses: the comment's `replies.continuation` before the
/// first fetch, then each page's handed-on token
/// ([`comments_next_continuation`]); a failed fetch keeps it,
/// so the button retries the same page. `pending` is the token
/// in flight, so a late answer only lands on its own attempt.
#[derive(Clone, Debug, PartialEq)]
struct CommentReplies {
    key: String,
    items: Vec<Value>,
    next: Option<String>,
    pending: Option<String>,
    expanded: bool,
    error: Option<String>,
}

type CommentRepliesCache = RwSignal<Vec<CommentReplies>>;

/// Expanded threads kept across videos; the oldest goes first
/// so browsing cannot grow the cache without bound. Its late
/// answer, if any, finds no entry and is dropped.
const COMMENT_REPLIES_CACHE_CAP: usize = 50;

fn comment_replies_key(instance: &str, video_id: &str, comment_id: &str) -> String {
    format!("{instance}|replies:{video_id}|{comment_id}")
}

/// Toggle one thread: collapse an expanded one (rows stay),
/// expand a collapsed one, creating it on first sight. Returns
/// the token to fetch when expanding needs rows it does not
/// hold yet (first open, or a retry after a failed first page);
/// a thread already loading or holding rows fetches nothing.
fn begin_comment_replies(
    entries: &mut Vec<CommentReplies>,
    key: &str,
    initial_token: &str,
) -> Option<String> {
    if let Some(entry) = entries.iter_mut().find(|entry| entry.key == key) {
        entry.expanded = !entry.expanded;
        if entry.expanded && entry.items.is_empty() && entry.pending.is_none() {
            if let Some(token) = entry.next.clone() {
                entry.pending = Some(token.clone());
                entry.error = None;
                return Some(token);
            }
        }
        return None;
    }
    if entries.len() >= COMMENT_REPLIES_CACHE_CAP {
        entries.remove(0);
    }
    entries.push(CommentReplies {
        key: key.to_owned(),
        items: Vec::new(),
        next: Some(initial_token.to_owned()),
        pending: Some(initial_token.to_owned()),
        expanded: true,
        error: None,
    });
    Some(initial_token.to_owned())
}

/// Show-more (or retry) on an expanded thread: the token to
/// fetch, or `None` while one is in flight or the list ended.
fn begin_more_comment_replies(entries: &mut [CommentReplies], key: &str) -> Option<String> {
    let entry = entries.iter_mut().find(|entry| entry.key == key)?;
    if entry.pending.is_some() {
        return None;
    }
    let token = entry.next.clone()?;
    entry.pending = Some(token.clone());
    entry.error = None;
    Some(token)
}

/// Folds one fetched replies page in, like [`apply_next_page`]:
/// success merges without duplicates and hands on the next
/// token (a repeated token or a page with nothing new ends the
/// list instead of looping); failure records the message and
/// keeps rows and token, so the button stays as the retry. An
/// answer for a token no longer pending is dropped.
fn apply_comment_replies_page(
    entry: &mut CommentReplies,
    used_token: &str,
    result: Result<Value, String>,
) {
    if entry.pending.as_deref() != Some(used_token) {
        return;
    }
    entry.pending = None;
    match result.and_then(reject_error_document) {
        Ok(doc) => {
            entry.error = None;
            let added = merge_page_items(&mut entry.items, page_items(&doc));
            entry.next = (added > 0)
                .then(|| comments_next_continuation(Some(used_token), &doc))
                .flatten();
        }
        Err(message) => entry.error = Some(message),
    }
}

fn finish_comment_replies(
    cache: CommentRepliesCache,
    key: String,
    token: String,
    result: Result<Value, String>,
) {
    cache.update(|entries| {
        if let Some(entry) = entries.iter_mut().find(|entry| entry.key == key) {
            apply_comment_replies_page(entry, &token, result);
        }
    });
}

/// One replies fetch through the same transport as the comments
/// pages (`invidiousGetCommentReplies`: the reply token on the
/// comments endpoint, no sort order).
fn fetch_comment_replies(
    cache: CommentRepliesCache,
    key: String,
    instance: String,
    video_id: String,
    token: String,
) {
    let Some(url) = comment_replies_url(&instance, &video_id, &token) else {
        finish_comment_replies(
            cache,
            key,
            token,
            Err("This comment's replies have no address.".to_owned()),
        );
        return;
    };
    #[cfg(target_arch = "wasm32")]
    fetch_api_url(
        instance,
        url,
        Box::new(move |result| finish_comment_replies(cache, key, token, result)),
    );
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = url;
        finish_comment_replies(
            cache,
            key,
            token,
            Err(
                "Fetching needs the browser or the Tauri shell; this host build has neither."
                    .to_owned(),
            ),
        );
    }
}

/// The replies toggle plus, while expanded, the loaded replies
/// (each with its own toggle, so replies to replies nest), the
/// loading/error note, and Show more while a token remains.
/// Nothing for a comment with no reply token and no thread yet.
fn comment_replies_view(
    cache: CommentRepliesCache,
    instance: String,
    video_id: String,
    post: &PostInfo,
) -> AnyView {
    let comment_id = if post.post_id.is_empty() {
        post.reply_token.clone().unwrap_or_default()
    } else {
        post.post_id.clone()
    };
    let key = comment_replies_key(&instance, &video_id, &comment_id);
    let entry = cache.get().into_iter().find(|entry| entry.key == key);
    let Some(initial_token) = post.reply_token.clone().or_else(|| {
        entry
            .as_ref()
            .and_then(|entry| entry.next.clone().or_else(|| entry.pending.clone()))
    }) else {
        return view! { <span></span> }.into_any();
    };
    let expanded = entry.as_ref().is_some_and(|entry| entry.expanded);
    let count = post
        .comment_count
        .filter(|count| *count > 0)
        .unwrap_or_else(|| entry.as_ref().map_or(0, |entry| entry.items.len() as i64));
    // The locale templates name {replyCount}; tr_count fills
    // {count}, so substitute both so neither leaks raw.
    let label = if count > 0 {
        let (key, fallback) = if expanded {
            ("Comments.Hide {replyCount} replies", "Hide {count} replies")
        } else {
            ("Comments.View {replyCount} replies", "View {count} replies")
        };
        crate::i18n::tr_count(key, fallback, count, &count.to_string())
            .replace("{replyCount}", &count.to_string())
    } else if expanded {
        crate::i18n::tr("Comments.Hide Replies", "Hide replies")
    } else {
        crate::i18n::tr("Comments.Show More Replies", "Show More Replies")
    };
    let toggle = {
        let key = key.clone();
        let instance = instance.clone();
        let video_id = video_id.clone();
        view! {
            <button
                type="button"
                class="comment-replies-toggle"
                aria-expanded=expanded.then_some("true").or(Some("false"))
                on:click=move |_| {
                    let mut token = None;
                    cache.update(|entries| {
                        token = begin_comment_replies(entries, &key, &initial_token);
                    });
                    if let Some(token) = token {
                        fetch_comment_replies(
                            cache,
                            key.clone(),
                            instance.clone(),
                            video_id.clone(),
                            token,
                        );
                    }
                }
            >
                {label}
            </button>
        }
    };
    let body = entry.filter(|entry| entry.expanded).map(|entry| {
        let replies: Vec<PostInfo> = entry.items.iter().map(PostInfo::from_value).collect();
        let error = entry.error.clone();
        let more = (entry.next.is_some() && entry.pending.is_none()).then(|| {
            let label = if error.is_some() {
                crate::i18n::tr("Global.Retry", "Retry")
            } else {
                crate::i18n::tr("Comments.Show More Replies", "Show More Replies")
            };
            let key = key.clone();
            let instance = instance.clone();
            let video_id = video_id.clone();
            view! {
                <button
                    type="button"
                    class="load-more"
                    on:click=move |_| {
                        let mut token = None;
                        cache.update(|entries| {
                            token = begin_more_comment_replies(entries, &key);
                        });
                        if let Some(token) = token {
                            fetch_comment_replies(
                                cache,
                                key.clone(),
                                instance.clone(),
                                video_id.clone(),
                                token,
                            );
                        }
                    }
                >
                    {label}
                </button>
            }
        });
        view! {
            <div class="comment-replies">
                {replies
                    .into_iter()
                    .map(|reply| {
                        let nested = comment_replies_view(
                            cache,
                            instance.clone(),
                            video_id.clone(),
                            &reply,
                        );
                        view! {
                            <div class="comment-thread">
                                <Post post=reply hide_comments=true/>
                                {nested}
                            </div>
                        }
                    })
                    .collect_view()}
                {entry
                    .pending
                    .is_some()
                    .then(|| {
                        view! {
                            <p role="status">
                                {crate::i18n::tr(
                                    "Comments.Getting comment replies, please wait",
                                    "Getting comment replies, please wait",
                                )}
                            </p>
                        }
                    })}
                {error.map(|message| error_note(&message))}
                {more}
            </div>
        }
    });
    view! {
        <div class="comment-replies-block">
            {toggle}
            {body}
        </div>
    }
    .into_any()
}

/// Fetches the public instance list into the Settings picker
/// state. [`InvidiousInstancesState::start_loading`] guards
/// double clicks and the panel's first-show effect; an error
/// stays until the picker's retry asks again.
fn load_invidious_instances(state: RwSignal<InvidiousInstancesState>) {
    let mut start = false;
    state.update(|state| start = state.start_loading());
    if !start {
        return;
    }
    #[cfg(target_arch = "wasm32")]
    {
        // Plain web fetches the instance directly, so only
        // CORS-enabled instances are usable; the Tauri shell
        // fetches through its allowlist and needs no CORS.
        let require_cors = tauri_core().is_none();
        // The JavaScript store gives the public directory 15
        // seconds, then keeps the bundled list. Do the same: a
        // timeout, failure, or empty usable list fetches
        // `static/invidious-instances.json` before giving up.
        fetch_json_timeout(
            INVIDIOUS_INSTANCES_URL.to_owned(),
            15_000,
            Box::new(move |result| {
                let primary = InvidiousInstancesState::from_fetch_result(result, require_cors);
                if primary.needs_static_fallback() {
                    fetch_json(
                        INVIDIOUS_INSTANCES_STATIC_PATH.to_owned(),
                        Box::new(move |result| {
                            state.set(InvidiousInstancesState::from_static_fetch_result(
                                result,
                                require_cors,
                                primary,
                            ));
                        }),
                    );
                } else {
                    state.set(primary);
                }
            }),
        );
    }
    #[cfg(not(target_arch = "wasm32"))]
    state.set(InvidiousInstancesState::from_fetch_result(
        Err(
            "Fetching needs the browser or the Tauri shell; this host build has neither."
                .to_owned(),
        ),
        true,
    ));
}

type ChannelSearchCache = RwSignal<Option<(String, String, FetchState)>>;

fn channel_search_key(instance: &str, channel_id: &str, query: &str) -> String {
    format!("{instance}|channel-search:{channel_id}|{query}")
}

#[cfg(target_arch = "wasm32")]
fn channel_search_initial_page(doc: Value) -> RoutePage {
    let items = page_items(&doc).to_vec();
    RoutePage {
        next: (!items.is_empty()).then_some(NextPage::Page(2)),
        doc,
        items,
        loading_more: false,
        load_error: None,
    }
}

fn run_channel_search(
    cache: ChannelSearchCache,
    channel_id: String,
    instance: Option<String>,
    query: String,
) {
    let query = query.trim().to_owned();
    if query.is_empty() {
        cache.set(None);
        return;
    }
    let Some(instance) = instance else {
        cache.set(Some((
            stamped_fetch_key(&channel_search_key("", &channel_id, &query)),
            query,
            FetchState::Error(
                "No Invidious instance is configured. Set defaultInvidiousInstance in Settings."
                    .to_owned(),
            ),
        )));
        return;
    };
    let key = stamped_fetch_key(&channel_search_key(&instance, &channel_id, &query));
    cache.set(Some((key.clone(), query.clone(), FetchState::Loading)));
    let Some(url) = channel_search_api_url(&instance, &channel_id, &query, 1) else {
        // Never leave the Loading above standing with no
        // fetch behind it, like `load_more`'s no-address
        // error.
        cache.set(Some((
            key,
            query,
            FetchState::Error("This channel search has no address.".to_owned()),
        )));
        return;
    };
    #[cfg(target_arch = "wasm32")]
    fetch_api_url(
        instance,
        url,
        Box::new(move |result| {
            if cache
                .get_untracked()
                .is_some_and(|(cached_key, _, _)| cached_key == key)
            {
                cache.set(Some((
                    key,
                    query,
                    match result.and_then(reject_error_document) {
                        Ok(doc) => FetchState::Ready(channel_search_initial_page(doc)),
                        Err(message) => FetchState::Error(message),
                    },
                )));
            }
        }),
    );
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = url;
        cache.set(Some((
            key,
            query,
            FetchState::Error(
                "Fetching needs the browser or the Tauri shell; this host build has neither."
                    .to_owned(),
            ),
        )));
    }
}

fn load_more_channel_search(
    cache: ChannelSearchCache,
    channel_id: String,
    instance: Option<String>,
) {
    let Some(instance) = instance else {
        return;
    };
    let mut request = None;
    cache.update(|cached| {
        if let Some((key, query, FetchState::Ready(page))) = cached {
            if fetch_key_matches(key, &channel_search_key(&instance, &channel_id, query)) {
                if let Some(next) = begin_load_more(page) {
                    request = Some((key.clone(), query.clone(), next));
                }
            }
        }
    });
    let Some((key, query, next)) = request else {
        return;
    };
    // `begin_load_more` already marked the page loading, so
    // every exit from here must settle it: a next page with
    // no address records the error and keeps Load more as
    // the retry, like `load_more`, instead of leaving
    // `loading_more` standing with no fetch behind it.
    let url = match &next {
        NextPage::Page(number) => channel_search_api_url(&instance, &channel_id, &query, *number),
        NextPage::Continuation(_) => None,
    };
    let Some(url) = url else {
        cache.update(|cached| {
            if let Some((cached_key, _, FetchState::Ready(page))) = cached {
                if *cached_key == key && page.loading_more && page.next.as_ref() == Some(&next) {
                    page.loading_more = false;
                    page.load_error = Some("This page has no next-page address.".to_owned());
                }
            }
        });
        return;
    };
    let route = Route::Channel {
        id: channel_id,
        tab: Some("search".to_owned()),
    };
    #[cfg(target_arch = "wasm32")]
    fetch_api_url(
        instance,
        url,
        Box::new(move |result| {
            cache.update(|cached| {
                if let Some((cached_key, _, FetchState::Ready(page))) = cached {
                    if *cached_key == key && page.loading_more && page.next.as_ref() == Some(&next)
                    {
                        apply_next_page(page, &route, result);
                    }
                }
            });
        }),
    );
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = (url, route);
        cache.update(|cached| {
            if let Some((cached_key, _, FetchState::Ready(page))) = cached {
                if *cached_key == key {
                    page.loading_more = false;
                    page.load_error = Some(
                        "Fetching needs the browser or the Tauri shell; this host build has neither."
                            .to_owned(),
                    );
                }
            }
        });
    }
}

/// Whether a target pages by continuation here: an external
/// Home (home/search) page and the Twitch page (live streams
/// or search VODs, like `loadMoreStreams` and the search
/// continuation in the JavaScript); no other target does.
fn external_pages_by_continuation(target: &ExternalTarget) -> bool {
    matches!(
        target,
        ExternalTarget::Home { .. } | ExternalTarget::Twitch { .. }
    )
}

/// The next page an external fetch starts with: a paging
/// target's document `continuation`; every other target keeps
/// no next page, token or not.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
fn external_initial_next(target: &ExternalTarget, doc: &Value) -> Option<NextPage> {
    external_pages_by_continuation(target)
        .then(|| continuation_from_document(doc))
        .flatten()
        .map(NextPage::Continuation)
}

/// Rows one external paging document holds: home/search
/// `cards`, or Twitch `items` plus `categories`.
fn external_row_count(doc: &Value) -> usize {
    ["cards", "items", "categories"]
        .iter()
        .map(|key| doc.get(key).and_then(Value::as_array).map_or(0, Vec::len))
        .sum()
}

/// Folds one fetched external next page into the state, like
/// [`apply_next_page`]: success merges the rows (home/search
/// `cards`, or Twitch `items`/`categories`) and advances to
/// the new continuation, except a repeated token or a page
/// with no new rows ends the list instead of looping; failure,
/// including an `error` field, records the message and keeps
/// the rows and marker, so Load more stays as the retry.
fn apply_external_next(page: &mut RoutePage, previous: &str, result: Result<Value, String>) {
    page.loading_more = false;
    let doc = match result.and_then(reject_error_document) {
        Ok(doc) => doc,
        Err(message) => {
            page.load_error = Some(message);
            return;
        }
    };
    page.load_error = None;
    let held = external_row_count(&page.doc);
    let next = continuation_from_document(&doc)
        .filter(|token| token != previous)
        .map(NextPage::Continuation);
    page.doc = merge_external_home_documents(&page.doc, &doc);
    page.next = if external_row_count(&page.doc) > held {
        next
    } else {
        None
    };
}

/// Fetch state for one external/Twitch target, same cache and
/// no-refetch rule as [`route_fetch`]: the target path is the
/// key, a plan the data layer cannot serve (unwired platform,
/// playlist-less platform, bad ID) is the error shown, and the
/// answers fold through [`external_document`].
fn external_fetch(cache: RouteFetchCache, target: &ExternalTarget) -> FetchState {
    let base = format!("external|{}", target.to_path());
    if let Some((cached_key, state)) = cache.get() {
        if fetch_key_matches(&cached_key, &base) {
            return state;
        }
    }
    let key = stamped_fetch_key(&base);
    let requests = match external_fetch_requests(target) {
        Ok(requests) => requests,
        Err(message) => {
            let state = FetchState::Error(message);
            cache.set(Some((key, state.clone())));
            return state;
        }
    };
    cache.set(Some((key.clone(), FetchState::Loading)));
    start_external_fetch(key, target.clone(), requests, cache);
    FetchState::Loading
}

/// One round of external requests, in order. SoundCloud api-v2
/// and Bilibili API GETs go through the shell commands when
/// present (client_id scrape, origin strip); everything else is
/// plain web fetch, and plain-web failure for those hosts is
/// reported honestly.
#[cfg(target_arch = "wasm32")]
fn fetch_external_requests(
    requests: Vec<ExternalRequest>,
    done: Box<dyn FnOnce(Result<Vec<Value>, String>)>,
) {
    fetch_all(
        requests,
        std::rc::Rc::new(|request, done| match request {
            ExternalRequest::Get(url) => {
                if shell_fetch_platform(&url).is_some() {
                    fetch_external_shell_get(url, done);
                } else {
                    fetch_json(url, done)
                }
            }
            ExternalRequest::Post(request) => fetch_post_json(request, done),
        }),
        done,
    );
}

#[cfg(target_arch = "wasm32")]
fn start_external_fetch(
    key: String,
    target: ExternalTarget,
    requests: Vec<ExternalRequest>,
    cache: RouteFetchCache,
) {
    fetch_external_requests(
        requests,
        Box::new(move |result| {
            // Dependent second round (SoundCloud permalink resolve,
            // Bilibili series meta): fetch follow-ups, then fold all.
            let finish_target = target.clone();
            let finish = move |result: Result<Vec<Value>, String>| {
                if cache
                    .get_untracked()
                    .is_some_and(|(cached_key, _)| cached_key == key)
                {
                    cache.set(Some((
                        key,
                        match result
                            .and_then(|docs| external_document(&finish_target, &docs, now_ms()))
                        {
                            Ok(doc) => FetchState::Ready(RoutePage {
                                next: external_initial_next(&finish_target, &doc),
                                doc,
                                items: Vec::new(),
                                loading_more: false,
                                load_error: None,
                            }),
                            Err(message) => FetchState::Error(message),
                        },
                    )));
                }
            };
            match result {
                Ok(docs) => match external_followup_requests(&target, &docs) {
                    Ok(followups) if !followups.is_empty() => {
                        fetch_external_requests(
                            followups,
                            Box::new(move |rest| {
                                finish(rest.map(|mut more| {
                                    let mut all = docs;
                                    all.append(&mut more);
                                    all
                                }))
                            }),
                        );
                    }
                    Ok(_) => finish(Ok(docs)),
                    Err(message) => finish(Err(message)),
                },
                Err(message) => finish(Err(message)),
            }
        }),
    );
}

#[cfg(not(target_arch = "wasm32"))]
fn start_external_fetch(
    key: String,
    _target: ExternalTarget,
    _requests: Vec<ExternalRequest>,
    cache: RouteFetchCache,
) {
    cache.set(Some((
        key,
        FetchState::Error(
            "Fetching needs the browser or the Tauri shell; this host build has neither."
                .to_owned(),
        ),
    )));
}

/// Load more click on an external home/search page or the
/// Twitch page: marks the cached page loading and
/// fetches its continuation through the same transport as the
/// first page, follow-up round included. A target that does
/// not page by continuation, a page already loading, or a page
/// with no continuation starts nothing. The outcome folds back
/// only while the cache still holds this target's page awaiting
/// that same token, so a late answer never lands elsewhere.
fn load_more_external(cache: RouteFetchCache, target: ExternalTarget) {
    if !external_pages_by_continuation(&target) {
        return;
    }
    let base = format!("external|{}", target.to_path());
    let mut attempt = None;
    cache.update(|cached| {
        if let Some((cached_key, FetchState::Ready(page))) = cached {
            if fetch_key_matches(cached_key, &base)
                && matches!(page.next, Some(NextPage::Continuation(_)))
            {
                if let Some(NextPage::Continuation(token)) = begin_load_more(page) {
                    attempt = Some((cached_key.clone(), token));
                }
            }
        }
    });
    let Some((key, token)) = attempt else {
        return;
    };
    match external_home_next_requests(&target, &token) {
        Ok(requests) => start_load_more_external(cache, key, target, token, requests),
        Err(message) => finish_load_more_external(cache, key, token, Err(message)),
    }
}

fn finish_load_more_external(
    cache: RouteFetchCache,
    key: String,
    token: String,
    result: Result<Value, String>,
) {
    cache.update(|cached| {
        if let Some((cached_key, FetchState::Ready(page))) = cached {
            if *cached_key == key
                && page.loading_more
                && matches!(&page.next, Some(NextPage::Continuation(current)) if current == &token)
            {
                apply_external_next(page, &token, result);
            }
        }
    });
}

#[cfg(target_arch = "wasm32")]
fn start_load_more_external(
    cache: RouteFetchCache,
    key: String,
    target: ExternalTarget,
    token: String,
    requests: Vec<ExternalRequest>,
) {
    fetch_external_requests(
        requests,
        Box::new(move |result| {
            // Same dependent second round as the first page,
            // then fold every answer into the next document.
            let finish_target = target.clone();
            let finish = move |result: Result<Vec<Value>, String>| {
                let result = result.and_then(|docs| {
                    external_home_next_document(&finish_target, &docs, now_ms(), &token)
                });
                finish_load_more_external(cache, key, token, result);
            };
            match result {
                Ok(docs) => match external_followup_requests(&target, &docs) {
                    Ok(followups) if !followups.is_empty() => {
                        fetch_external_requests(
                            followups,
                            Box::new(move |rest| {
                                finish(rest.map(|mut more| {
                                    let mut all = docs;
                                    all.append(&mut more);
                                    all
                                }))
                            }),
                        );
                    }
                    Ok(_) => finish(Ok(docs)),
                    Err(message) => finish(Err(message)),
                },
                Err(message) => finish(Err(message)),
            }
        }),
    );
}

#[cfg(not(target_arch = "wasm32"))]
fn start_load_more_external(
    cache: RouteFetchCache,
    key: String,
    _target: ExternalTarget,
    token: String,
    _requests: Vec<ExternalRequest>,
) {
    finish_load_more_external(
        cache,
        key,
        token,
        Err(
            "Fetching needs the browser or the Tauri shell; this host build has neither."
                .to_owned(),
        ),
    );
}

/// The three card lists one external channel document carries, for
/// `ExternalChannelScreen`'s `items`/`playlists`/`channels` props.
/// `external_document` folds a playlists tab's rows into `items` in
/// playlist shape, so that tab's rows go to `playlists` (their cards
/// open the playlist page, never the media route a video card
/// would); a document that already names `playlists`/`channels`
/// arrays passes those through as they are.
fn external_channel_lists(
    doc: &Value,
    tab: Option<&str>,
) -> (
    Vec<ExternalItem>,
    Vec<ExternalPlaylist>,
    Vec<ExternalChannel>,
) {
    let channels = channels_from_value(doc.get("channels").unwrap_or(&Value::Null));
    let named = playlists_from_value(doc.get("playlists").unwrap_or(&Value::Null));
    if tab == Some("playlists") && named.is_empty() {
        (
            Vec::new(),
            playlists_from_value(doc.get("items").unwrap_or(&Value::Null)),
            channels,
        )
    } else {
        (
            items_from_value(doc.get("items").unwrap_or(&Value::Null)),
            named,
            channels,
        )
    }
}

/// The Twitch account the settings carrier holds (`twitchAccount`,
/// a JSON string in the Vue store, an object when the shell hands
/// it over parsed), as the identity the screens render. The access
/// token is only checked for shape, like `getTwitchAccount` in
/// `helpers/twitchAccount.js`, and never crosses to a screen: the
/// account type has no token field. Absent, `null`, or malformed
/// is signed out, not an error.
fn twitch_account_from_data(data: &AppData) -> Option<TwitchAccount> {
    let parsed;
    let account = match data.setting("twitchAccount")? {
        Value::Object(_) => data.setting("twitchAccount")?,
        Value::String(text) => {
            parsed = serde_json::from_str::<Value>(text.trim()).ok()?;
            &parsed
        }
        _ => return None,
    };
    let text = |key: &str| {
        account
            .get(key)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
    };
    if !text("accessToken").is_some_and(opentubex_core::twitch_chat::is_twitch_access_token) {
        return None;
    }
    let login = text("login")?.to_owned();
    Some(TwitchAccount {
        id: text("id")?.to_owned(),
        name: text("name").unwrap_or(&login).to_owned(),
        login,
        avatar: text("avatar")
            .filter(|avatar| avatar.starts_with("https://"))
            .map(str::to_owned),
    })
}

/// Whether one `followedChannels` entry names this Twitch
/// login, as `findFollowedChannel` matches it (by id, or by the
/// login its URL names).
fn twitch_follow_entry_matches(channel: &Value, login: &str) -> bool {
    channel.get("platform").and_then(Value::as_str) == Some("twitch")
        && (channel
            .get("id")
            .and_then(Value::as_str)
            .is_some_and(|id| id.eq_ignore_ascii_case(login))
            || channel
                .get("url")
                .and_then(Value::as_str)
                .and_then(twitch_channel_login)
                .is_some_and(|url_login| url_login.eq_ignore_ascii_case(login)))
}

/// Whether the carrier's `followedChannels` list holds this
/// Twitch login. No list in the carrier is unknown, never
/// guessed as not following.
fn twitch_following_from_data(data: &AppData, login: &str) -> Option<bool> {
    let followed = data.setting("followedChannels")?.as_array()?;
    Some(
        followed
            .iter()
            .any(|channel| twitch_follow_entry_matches(channel, login)),
    )
}

/// Plain-web follow toggle: the followed list is a local setting
/// (`followedChannels`, default empty), so following needs no
/// account or shell here; the save effect persists it like every
/// other setting. A follow adds the `toFollowedChannel` shape
/// once; an unfollow drops every entry naming the login, by id
/// or by URL, and leaves other platforms alone.
fn set_twitch_followed(data: &mut AppData, login: &str, follow: bool) {
    let mut followed = data
        .setting("followedChannels")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    if follow {
        if !followed
            .iter()
            .any(|channel| twitch_follow_entry_matches(channel, login))
        {
            followed.push(json!({
                "platform": "twitch",
                "id": login,
                "name": login,
                "url": format!("https://www.twitch.tv/{login}"),
            }));
        }
    } else {
        followed.retain(|channel| !twitch_follow_entry_matches(channel, login));
    }
    data.settings
        .insert("followedChannels".into(), Value::Array(followed));
}

/// Which list is the truth for Twitch follows. A signed-in
/// account in the shell is the source: writes go to Twitch and
/// the local `followedChannels` list only mirrors confirmed
/// answers. The local list is the source only where no account
/// can act: the plain web, or the shell signed out. Watching
/// never needs either.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TwitchFollowSource {
    Local,
    Account,
}

fn twitch_follow_source(in_shell: bool, signed_in: bool) -> TwitchFollowSource {
    if in_shell && signed_in {
        TwitchFollowSource::Account
    } else {
        TwitchFollowSource::Local
    }
}

/// The login one local Twitch entry names: its URL's login, or
/// its id when the id is a login (the plain-web shape), never a
/// numeric channel id on its own.
fn twitch_follow_entry_login(channel: &Value) -> Option<String> {
    if channel.get("platform").and_then(Value::as_str) != Some("twitch") {
        return None;
    }
    if let Some(login) = channel
        .get("url")
        .and_then(Value::as_str)
        .and_then(twitch_channel_login)
    {
        return Some(login);
    }
    channel
        .get("id")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|id| !id.is_empty() && !id.bytes().all(|byte| byte.is_ascii_digit()))
        .map(str::to_owned)
}

/// Local Twitch follow logins in saved order, each once
/// (case-insensitively): the plain-web `id: login` entry and
/// the shell's numeric-id entry for one channel merge to one.
fn twitch_local_follow_logins(data: &AppData) -> Vec<String> {
    let mut logins: Vec<String> = Vec::new();
    if let Some(followed) = data.setting("followedChannels").and_then(Value::as_array) {
        for login in followed.iter().filter_map(twitch_follow_entry_login) {
            if !logins.iter().any(|kept| kept.eq_ignore_ascii_case(&login)) {
                logins.push(login);
            }
        }
    }
    logins
}

/// Setting naming the Twitch accounts the local list has
/// already merged into, once each. After that merge the
/// account is the source, so a later sign-in must not push
/// the local list again: an unfollow made on the account
/// (here, which also drops the local entry, or on Twitch
/// itself) would otherwise be resurrected by a stale entry.
const TWITCH_FOLLOW_MERGED_SETTING: &str = "twitchFollowMergedAccountIds";

/// What one sign-in still has to merge: the local logins to
/// follow on the account, or `None` when this account already
/// merged once and the local list has no say anymore.
fn twitch_follow_merge_plan(data: &AppData, account_id: &str) -> Option<Vec<String>> {
    let merged = data
        .setting(TWITCH_FOLLOW_MERGED_SETTING)
        .and_then(Value::as_array)
        .is_some_and(|ids| ids.iter().any(|id| id.as_str() == Some(account_id)));
    (!merged).then(|| twitch_local_follow_logins(data))
}

/// Records that `account_id` merged, so the merge runs once
/// per account; other accounts keep their own first merge.
fn mark_twitch_follow_merged(data: &mut AppData, account_id: &str) {
    let mut ids: Vec<Value> = data
        .setting(TWITCH_FOLLOW_MERGED_SETTING)
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    if !ids.iter().any(|id| id.as_str() == Some(account_id)) {
        ids.push(json!(account_id));
    }
    data.settings
        .insert(TWITCH_FOLLOW_MERGED_SETTING.into(), Value::Array(ids));
}

/// The shell's `twitch_account_follows` answer: the sign-in it
/// read and every channel that account follows, `(id, login,
/// name)`. Anything malformed is `None`, never a partial list:
/// the merge reads missing channels as unfollows, so a list
/// that cannot be trusted whole must not merge at all.
type TwitchAccountFollows = (String, Vec<(String, String, String)>);

fn twitch_account_follows_from_value(value: &Value) -> Option<TwitchAccountFollows> {
    let sign_in_id = value.get("signInId")?.as_str()?.trim();
    if sign_in_id.is_empty() || sign_in_id.len() > 128 || sign_in_id.chars().any(char::is_control) {
        return None;
    }
    let channels = value.get("channels")?.as_array()?;
    // The shell caps the read at 200 pages of 100.
    if channels.len() > 20_000 {
        return None;
    }
    let mut follows = Vec::with_capacity(channels.len());
    for channel in channels {
        let id = channel.get("id")?.as_str()?;
        let login = channel.get("login")?.as_str()?;
        if !opentubex_core::twitch_urls::is_twitch_id(id)
            || !opentubex_core::twitch_urls::is_twitch_login(login)
        {
            return None;
        }
        let name = channel
            .get("name")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .unwrap_or(login);
        follows.push((
            id.to_owned(),
            login.to_ascii_lowercase(),
            name.chars().take(100).collect(),
        ));
    }
    Some((sign_in_id.to_owned(), follows))
}

/// The numeric Twitch channel ids the local list holds now:
/// the ids the account comparison speaks in. A plain-web
/// login-id entry names no id until a sync upgrades it.
fn twitch_local_follow_ids(data: &AppData) -> std::collections::HashSet<String> {
    data.setting("followedChannels")
        .and_then(Value::as_array)
        .map(|channels| {
            channels
                .iter()
                .filter(|channel| channel.get("platform").and_then(Value::as_str) == Some("twitch"))
                .filter_map(|channel| channel.get("id").and_then(Value::as_str))
                .filter(|id| opentubex_core::twitch_urls::is_twitch_id(id))
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

/// Merges the account's follows into the local mirror
/// (`syncFollows` in `twitchFollowSync.js`, through the core
/// diff): the first sync for a sign-in only adds, later syncs
/// also drop channels unfollowed on Twitch since the last one,
/// and a channel still pending an unfollow here is never added
/// back. Channels followed only here stay. The comparison base
/// lands in `twitchAccountSyncState` under the sign-in id, the
/// same key the shell's `twitch_set_follow` folds into, so a
/// confirmed follow or unfollow between syncs moves the base
/// with it. Returns `(added, removed)`.
fn merge_twitch_account_follows(
    data: &mut AppData,
    sign_in_id: &str,
    remote: &[(String, String, String)],
    local_at_read: &std::collections::HashSet<String>,
    now_ms: i64,
) -> (usize, usize) {
    let state = data
        .setting("twitchAccountSyncState")
        .filter(|state| state.get("key").and_then(Value::as_str) == Some(sign_in_id));
    let previous: Option<Vec<String>> = state
        .and_then(|state| state.get("follows"))
        .and_then(Value::as_array)
        .map(|ids| {
            ids.iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        });
    let pending = twitch_pending_follows(data, sign_in_id);
    let diff = opentubex_core::youtube_sync_merge::diff_account_channels(
        previous.as_deref(),
        remote,
        |(id, _, _)| id,
        &twitch_local_follow_ids(data),
        Some(local_at_read),
        &opentubex_core::youtube_sync_merge::DiffAccountChannelsOptions {
            // Twitch lists every follow, so an empty list means
            // the account follows no one.
            empty_means_none: true,
            pending: pending.clone(),
        },
    );
    let mut followed = data
        .setting("followedChannels")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let removed: std::collections::HashSet<&str> =
        diff.removed_ids.iter().map(String::as_str).collect();
    followed.retain(|channel| {
        !(channel.get("platform").and_then(Value::as_str) == Some("twitch")
            && channel
                .get("id")
                .and_then(Value::as_str)
                .is_some_and(|id| removed.contains(id)))
    });
    // A channel the mirror holds in the plain-web login shape
    // takes its numeric id, so a later account unfollow can
    // drop it by id like every other entry.
    for (id, login, _) in remote {
        if let Some(entry) = followed
            .iter_mut()
            .find(|channel| twitch_follow_entry_matches(channel, login))
        {
            if entry.get("id").and_then(Value::as_str) != Some(id.as_str()) {
                if let Some(entry) = entry.as_object_mut() {
                    entry.insert("id".into(), json!(id));
                }
            }
        }
    }
    let mut added = 0;
    for (id, login, name) in &diff.added {
        if !followed
            .iter()
            .any(|channel| twitch_follow_entry_matches(channel, login))
        {
            followed.push(json!({
                "platform": "twitch",
                "id": id,
                "name": name,
                "url": format!("https://www.twitch.tv/{login}"),
            }));
            added += 1;
        }
    }
    data.settings
        .insert("followedChannels".into(), Value::Array(followed));
    data.settings.insert(
        "twitchAccountSyncState".into(),
        json!({
            "key": sign_in_id,
            "follows": diff.next_ids,
            "pendingFollows": pending
                .iter()
                .map(|(id, follow)| json!([id, follow]))
                .collect::<Vec<_>>(),
            "syncedAt": now_ms,
        }),
    );
    (added, diff.removed_ids.len())
}

/// The pending follow changes saved for one sign-in
/// (`pendingFollows` in `twitchAccountSyncState`): follows and
/// unfollows made here that did not reach Twitch, as
/// `(channel id, follow)`. Another sign-in's state, or none,
/// has none.
fn twitch_pending_follows(data: &AppData, sign_in_id: &str) -> Vec<(String, bool)> {
    data.setting("twitchAccountSyncState")
        .filter(|state| state.get("key").and_then(Value::as_str) == Some(sign_in_id))
        .and_then(|state| state.get("pendingFollows"))
        .and_then(Value::as_array)
        .map(|changes| {
            changes
                .iter()
                .filter_map(|change| {
                    let pair = change.as_array()?;
                    Some((pair.first()?.as_str()?.to_owned(), pair.get(1)?.as_bool()?))
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Writes the pending changes left for one sign-in back into
/// its sync state, leaving the comparison base and sync time
/// for the merge that follows to rewrite. A state belonging to
/// another sign-in is left alone.
fn set_twitch_pending_follows(data: &mut AppData, sign_in_id: &str, pending: &[(String, bool)]) {
    let Some(mut state) = data
        .setting("twitchAccountSyncState")
        .filter(|state| state.get("key").and_then(Value::as_str) == Some(sign_in_id))
        .and_then(Value::as_object)
        .cloned()
    else {
        return;
    };
    state.insert(
        "pendingFollows".into(),
        Value::Array(
            pending
                .iter()
                .map(|(id, follow)| json!([id, follow]))
                .collect(),
        ),
    );
    data.settings
        .insert("twitchAccountSyncState".into(), Value::Object(state));
}

/// What one sync does with the pending changes
/// (`sendPendingFollows` in `twitchFollowSync.js`, read against
/// the account list this sync just fetched, because the shell
/// sends a follow by login, not by channel id): `send` is
/// `(channel id, login, name, follow)` still to reach Twitch,
/// in saved order; `settled` is channel ids needing nothing
/// sent, because the change was undone here since or Twitch
/// already holds the wanted state. A change whose login
/// neither list names is in neither: it stays pending rather
/// than being dropped or guessed.
type TwitchPendingResend = (Vec<(String, String, String, bool)>, Vec<String>);

fn twitch_pending_resend_plan(
    data: &AppData,
    sign_in_id: &str,
    remote: &[(String, String, String)],
) -> TwitchPendingResend {
    let pending = twitch_pending_follows(data, sign_in_id);
    let due = opentubex_core::youtube_sync_merge::pending_account_channel_changes(
        Some(&pending),
        &twitch_local_follow_ids(data),
    );
    let mut send = Vec::new();
    let mut settled: Vec<String> = pending
        .iter()
        .filter(|change| !due.contains(change))
        .map(|(id, _)| id.clone())
        .collect();
    for (id, follow) in due {
        let remote_entry = remote.iter().find(|(remote_id, _, _)| *remote_id == id);
        if remote_entry.is_some() == follow {
            settled.push(id);
            continue;
        }
        // A pending follow's login comes from the local entry;
        // a pending unfollow's entry is already gone here, so
        // its login comes from the account list.
        let local_entry = data
            .setting("followedChannels")
            .and_then(Value::as_array)
            .and_then(|channels| {
                channels.iter().find(|channel| {
                    channel.get("platform").and_then(Value::as_str) == Some("twitch")
                        && channel.get("id").and_then(Value::as_str) == Some(id.as_str())
                })
            });
        let login = remote_entry
            .map(|(_, login, _)| login.clone())
            .or_else(|| local_entry.and_then(twitch_follow_entry_login));
        if let Some(login) = login {
            let name = local_entry
                .and_then(|channel| channel.get("name"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|name| !name.is_empty())
                .map(str::to_owned)
                .or_else(|| remote_entry.map(|(_, _, name)| name.clone()))
                .unwrap_or_else(|| login.clone());
            send.push((id, login, name, follow));
        }
    }
    (send, settled)
}

/// The pending changes left after a resend round: settled and
/// sent ones drop, and a failed one goes last
/// (`updatePendingAccountChannelChanges`), so a change Twitch
/// keeps refusing cannot hold up the ones behind it at the
/// next sync.
fn twitch_pending_remaining(
    pending: &[(String, bool)],
    settled: &[String],
    sent: &[String],
    failed: Option<&(String, bool)>,
) -> Vec<(String, bool)> {
    let done: Vec<String> = settled.iter().chain(sent).cloned().collect();
    let kept: Vec<(String, bool)> = pending
        .iter()
        .filter(|(id, _)| !done.contains(id))
        .cloned()
        .collect();
    match failed {
        Some((id, follow)) => {
            opentubex_core::youtube_sync_merge::update_pending_account_channel_changes(
                Some(&kept),
                &[],
                std::slice::from_ref(id),
                *follow,
            )
        }
        None => kept,
    }
}

/// Whether a panel-open sync may read Twitch again: at most
/// once a minute (`MIN_SYNC_INTERVAL_MS`), so opening panels
/// never turns into polling. A sign-in sync forces past this.
fn twitch_follow_sync_due(data: &AppData, now_ms: i64) -> bool {
    let synced_at = data
        .setting("twitchAccountSyncState")
        .and_then(|state| state.get("syncedAt"))
        .and_then(Value::as_i64)
        .unwrap_or(0);
    now_ms - synced_at >= 60_000
}

/// The account identity a shell answer carries (`account` in
/// `twitch_account_status` and the sign-in poll): id, login,
/// name, avatar, and never a token, which stays in the shell.
fn twitch_account_identity(value: &Value) -> Option<TwitchAccount> {
    let text = |key: &str| {
        value
            .get(key)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
    };
    let login = text("login")?.to_owned();
    Some(TwitchAccount {
        id: text("id")?.to_owned(),
        name: text("name").unwrap_or(&login).to_owned(),
        login,
        avatar: text("avatar")
            .filter(|avatar| avatar.starts_with("https://"))
            .map(str::to_owned),
    })
}

/// The pending device-code sign-in a shell answer carries, as
/// the panel shows it; the device code itself never crosses.
fn twitch_pending_from_value(value: &Value) -> Option<TwitchSignInPending> {
    let user_code = value.get("userCode")?.as_str()?.trim();
    let sign_in_url = value.get("signInUrl")?.as_str()?.trim();
    if user_code.is_empty() || !sign_in_url.starts_with("https://") {
        return None;
    }
    Some(TwitchSignInPending {
        user_code: user_code.to_owned(),
        sign_in_url: sign_in_url.to_owned(),
    })
}

/// Poll interval a pending answer asks for, in seconds.
fn twitch_poll_interval_secs(value: &Value) -> f64 {
    value
        .get("interval")
        .and_then(Value::as_f64)
        .filter(|interval| *interval >= 1.0)
        .unwrap_or(5.0)
}

/// The Twitch panels' signals in one copyable bundle: identity,
/// pending code, rewards, follow state, and one action state
/// per shell command, so every reply lands its busy/error where
/// the panel that offered the action can show it with a Retry.
#[derive(Clone, Copy)]
struct TwitchSignals {
    account: RwSignal<Option<TwitchAccount>>,
    pending: RwSignal<Option<TwitchSignInPending>>,
    rewards: RwSignal<Option<TwitchChannelRewards>>,
    following: RwSignal<Option<bool>>,
    live_verified: RwSignal<bool>,
    account_action: RwSignal<TwitchActionState>,
    send_action: RwSignal<TwitchActionState>,
    rewards_load_action: RwSignal<TwitchActionState>,
    redeem_action: RwSignal<TwitchActionState>,
    follow_action: RwSignal<TwitchActionState>,
    // Which account command failed last, so the panel's Retry
    // reruns that one; `None` retries the status check.
    account_retry: RwSignal<Option<&'static str>>,
}

impl TwitchSignals {
    fn new(account: Option<TwitchAccount>, following: Option<bool>) -> Self {
        Self {
            account: RwSignal::new(account),
            pending: RwSignal::new(None),
            rewards: RwSignal::new(None),
            following: RwSignal::new(following),
            live_verified: RwSignal::new(false),
            account_action: RwSignal::new(TwitchActionState::default()),
            send_action: RwSignal::new(TwitchActionState::default()),
            rewards_load_action: RwSignal::new(TwitchActionState::default()),
            redeem_action: RwSignal::new(TwitchActionState::default()),
            follow_action: RwSignal::new(TwitchActionState::default()),
            account_retry: RwSignal::new(None),
        }
    }
}

/// Asks the shell for one channel's rewards document and folds
/// it into the panel's signal with the screen's own parser; a
/// failed ask leaves the signal as it is (empty on first load,
/// the last balance after a redeem), never a faked balance, and
/// records the error for the panel's Retry.
fn refresh_twitch_rewards(login: String, signals: TwitchSignals) {
    signals.rewards_load_action.update(|action| action.start());
    invoke_shell(
        "twitch_channel_rewards",
        json!({ "login": login }),
        Box::new(move |reply| match reply {
            Ok(doc) => {
                signals
                    .rewards_load_action
                    .update(|action| action.succeed());
                signals.rewards.set(twitch_channel_rewards_from_value(&doc));
            }
            Err(message) => signals
                .rewards_load_action
                .update(|action| action.fail("Loading channel points", &message)),
        }),
    );
}

/// One delayed call, for the sign-in poll; the plain web never
/// schedules one because its callbacks stay `None`.
#[cfg(target_arch = "wasm32")]
fn after_secs(secs: f64, done: Box<dyn FnOnce()>) {
    use wasm_bindgen::JsValue;
    let Some(window) = leptos::web_sys::window().map(JsValue::from) else {
        return;
    };
    let callback = wasm_bindgen::closure::Closure::once_into_js(move || {
        done();
        JsValue::UNDEFINED
    });
    let _ = promise::call(
        &window,
        "setTimeout",
        &[callback, JsValue::from_f64(secs * 1000.0)],
    );
}

#[cfg(not(target_arch = "wasm32"))]
fn after_secs(_secs: f64, _done: Box<dyn FnOnce()>) {}

/// The follow state the local mirror claims for `login`, once
/// the source rule allows reading it: signed out or plain web
/// it is the truth, signed in it is the mirror the merge and
/// confirmed account answers maintain. No list is a known
/// not-following here, unlike the carrier read.
fn twitch_following_mirror(data: &AppData, login: &str) -> bool {
    twitch_following_from_data(data, login).unwrap_or(false)
}

/// Reads the account's follows through the shell, sends the
/// pending follow changes again ([`twitch_pending_resend_plan`]),
/// and merges the account list into the local mirror
/// ([`merge_twitch_account_follows`]), then the panel's follow
/// state reads that mirror. Runs when a panel opens on a
/// verified account and right after sign-in, never on a timer;
/// panel opens are throttled to once a minute, a sign-in
/// forces, so a pending change is resent at sign-in and at
/// every sync after that until it lands. A failed read keeps the
/// mirror as it was and says so on the panel, with the follow
/// state read from that mirror rather than left unknown.
fn sync_twitch_account_follows(
    data: RwSignal<AppData>,
    signals: TwitchSignals,
    login: Option<String>,
    force: bool,
) {
    if !force && !twitch_follow_sync_due(&data.get_untracked(), now_ms()) {
        if let Some(login) = &login {
            signals
                .following
                .set(Some(twitch_following_mirror(&data.get_untracked(), login)));
        }
        return;
    }
    // Changes made here while Twitch answers are not in its
    // list yet; the merge must not undo them.
    let local_at_read = twitch_local_follow_ids(&data.get_untracked());
    signals.follow_action.update(|action| action.start());
    invoke_shell(
        "twitch_account_follows",
        json!({}),
        Box::new(move |reply| {
            let settle = |signals: TwitchSignals| {
                if let Some(login) = &login {
                    signals
                        .following
                        .set(Some(twitch_following_mirror(&data.get_untracked(), login)));
                }
            };
            match reply {
                Ok(reply) => match twitch_account_follows_from_value(&reply) {
                    // Signed out (or into another account) while
                    // the read was on its way: this list is no
                    // longer the source, so it merges nothing.
                    Some(_) if signals.account.get_untracked().is_none() => {
                        signals.follow_action.update(|action| action.succeed());
                        settle(signals);
                    }
                    Some((sign_in_id, remote)) => {
                        send_pending_twitch_follows(
                            data,
                            signals,
                            login,
                            sign_in_id,
                            remote,
                            local_at_read,
                        );
                    }
                    None => {
                        signals.follow_action.update(|action| {
                            action.fail(
                                "Syncing followed channels",
                                "Twitch returned no followed channels",
                            )
                        });
                        settle(signals);
                    }
                },
                Err(message) => {
                    signals
                        .follow_action
                        .update(|action| action.fail("Syncing followed channels", &message));
                    settle(signals);
                }
            }
        }),
    );
}

/// Sends the pending follow changes again, one at a time in
/// saved order, before the merge: otherwise the merge would
/// read a change that never reached Twitch as one made there.
/// The first failure stops the round instead of repeating it;
/// that change and the ones behind it stay pending for the
/// next sync, and the merge still lands what Twitch listed.
/// Signing out mid-round abandons it with nothing merged, like
/// a list read for an account that is no longer signed in.
#[allow(clippy::too_many_arguments)]
fn send_pending_twitch_follows(
    data: RwSignal<AppData>,
    signals: TwitchSignals,
    login: Option<String>,
    sign_in_id: String,
    remote: Vec<(String, String, String)>,
    local_at_read: std::collections::HashSet<String>,
) {
    let pending = twitch_pending_follows(&data.get_untracked(), &sign_in_id);
    let (send, settled) = twitch_pending_resend_plan(&data.get_untracked(), &sign_in_id, &remote);
    push_pending_twitch_follows(
        data,
        signals,
        login,
        sign_in_id,
        remote,
        local_at_read,
        pending,
        settled,
        send,
        Vec::new(),
    );
}

#[allow(clippy::too_many_arguments)]
fn push_pending_twitch_follows(
    data: RwSignal<AppData>,
    signals: TwitchSignals,
    login: Option<String>,
    sign_in_id: String,
    mut remote: Vec<(String, String, String)>,
    local_at_read: std::collections::HashSet<String>,
    pending: Vec<(String, bool)>,
    settled: Vec<String>,
    send: Vec<(String, String, String, bool)>,
    mut sent: Vec<String>,
) {
    let finish_sign_in_id = sign_in_id.clone();
    let finish_local_at_read = local_at_read.clone();
    let finish = move |data: RwSignal<AppData>,
                       signals: TwitchSignals,
                       login: Option<String>,
                       remaining: Vec<(String, bool)>,
                       remote: &[(String, String, String)],
                       error: Option<String>| {
        data.update(|data| {
            set_twitch_pending_follows(data, &finish_sign_in_id, &remaining);
            merge_twitch_account_follows(
                data,
                &finish_sign_in_id,
                remote,
                &finish_local_at_read,
                now_ms(),
            );
        });
        match error {
            Some(message) => signals
                .follow_action
                .update(|action| action.fail("Sending pending follows", &message)),
            None => signals.follow_action.update(|action| action.succeed()),
        }
        if let Some(login) = &login {
            signals
                .following
                .set(Some(twitch_following_mirror(&data.get_untracked(), login)));
        }
    };
    let Some((id, channel_login, name, follow)) = send.get(sent.len()).cloned() else {
        let remaining = twitch_pending_remaining(&pending, &settled, &sent, None);
        finish(data, signals, login, remaining, &remote, None);
        return;
    };
    if signals.account.get_untracked().is_none() {
        signals.follow_action.update(|action| action.succeed());
        if let Some(login) = &login {
            signals
                .following
                .set(Some(twitch_following_mirror(&data.get_untracked(), login)));
        }
        return;
    }
    invoke_shell(
        "twitch_set_follow",
        json!({ "login": channel_login, "follow": follow }),
        Box::new(move |reply| {
            let confirmed = matches!(reply, Ok(ref value) if value.as_bool() == Some(follow));
            if !confirmed {
                let message = match reply {
                    Err(message) => message,
                    Ok(_) => "The follow update was not confirmed.".to_owned(),
                };
                let remaining = twitch_pending_remaining(
                    &pending,
                    &settled,
                    &sent,
                    Some(&(id.clone(), follow)),
                );
                finish(
                    data,
                    signals,
                    login,
                    remaining,
                    &remote,
                    Some(format!(
                        "{message} Pending follows stay saved and are sent again at the next sync."
                    )),
                );
                return;
            }
            // Mirror the confirmed answer, and fold it into the
            // account list the merge is about to read, so a
            // resent unfollow is not added back from the list
            // Twitch gave before it landed.
            data.update(|data| set_twitch_followed(data, &channel_login, follow));
            if follow {
                remote.push((id.clone(), channel_login, name));
            } else {
                remote.retain(|(remote_id, _, _)| *remote_id != id);
            }
            sent.push(id);
            push_pending_twitch_follows(
                data,
                signals,
                login,
                sign_in_id,
                remote,
                local_at_read,
                pending,
                settled,
                send,
                sent,
            );
        }),
    );
}

/// Merges the local Twitch follows into a freshly signed-in
/// account, once per account (see [`twitch_follow_merge_plan`]):
/// each local login is followed on the account through the
/// shell, one at a time, and only a fully confirmed merge is
/// marked done, so a failure retries at the next sign-in
/// instead of silently dropping follows. Once the push settles
/// cleanly, the account's follows sync back into the mirror
/// ([`sync_twitch_account_follows`]), so follows the account
/// already held show too; a failed push keeps its error on the
/// panel and skips the read until the merge lands.
fn merge_twitch_follows_once(
    data: RwSignal<AppData>,
    signals: TwitchSignals,
    account_id: String,
    login: Option<String>,
    force_sync: bool,
) {
    let Some(plan) = twitch_follow_merge_plan(&data.get_untracked(), &account_id) else {
        sync_twitch_account_follows(data, signals, login, force_sync);
        return;
    };
    if plan.is_empty() {
        data.update(|data| mark_twitch_follow_merged(data, &account_id));
        sync_twitch_account_follows(data, signals, login, force_sync);
        return;
    }
    signals.follow_action.update(|action| action.start());
    push_twitch_follow_merge(data, signals, account_id, login, plan, 0, 0, force_sync);
}

#[allow(clippy::too_many_arguments)]
fn push_twitch_follow_merge(
    data: RwSignal<AppData>,
    signals: TwitchSignals,
    account_id: String,
    login: Option<String>,
    plan: Vec<String>,
    index: usize,
    failed: usize,
    force_sync: bool,
) {
    let Some(channel) = plan.get(index).cloned() else {
        if failed == 0 {
            data.update(|data| mark_twitch_follow_merged(data, &account_id));
            sync_twitch_account_follows(data, signals, login, force_sync);
        } else {
            signals.follow_action.update(|action| {
                action.fail(
                    "Merging followed channels",
                    "Some followed channels could not be merged into your Twitch account. They stay in this app's list and merge again at the next sign-in.",
                )
            });
            if let Some(login) = &login {
                signals
                    .following
                    .set(Some(twitch_following_mirror(&data.get_untracked(), login)));
            }
        }
        return;
    };
    invoke_shell(
        "twitch_set_follow",
        json!({ "login": channel, "follow": true }),
        Box::new(move |reply| {
            let confirmed = matches!(reply, Ok(ref value) if value.as_bool() == Some(true));
            if confirmed {
                // Mirror the confirmed answer, deduplicated
                // against the entry that was just pushed.
                data.update(|data| set_twitch_followed(data, &channel, true));
            }
            push_twitch_follow_merge(
                data,
                signals,
                account_id,
                login,
                plan,
                index + 1,
                failed + usize::from(!confirmed),
                force_sync,
            );
        }),
    );
}

/// Polls the shell's pending sign-in until it settles, as the
/// JS settings flow does: `pending`/`slow_down` keep polling at
/// the interval the answer names, `signed_in` lands the account
/// (and the channel's rewards), `denied`/`expired` clear the
/// code and say so. A failed poll keeps polling while a sign-in
/// is still pending in the shell and shows that it is retrying;
/// "no sign-in in progress" stops.
fn poll_twitch_sign_in(data: RwSignal<AppData>, signals: TwitchSignals, login: Option<String>) {
    invoke_shell(
        "twitch_account_sign_in_poll",
        json!({}),
        Box::new(move |reply| match reply {
            Ok(reply) => match reply.get("state").and_then(Value::as_str) {
                Some("signed_in") => {
                    signals.pending.set(None);
                    signals
                        .account
                        .set(reply.get("account").and_then(twitch_account_identity));
                    signals
                        .live_verified
                        .set(signals.account.get_untracked().is_some());
                    signals.account_action.update(|action| action.succeed());
                    if let Some(account) = signals.account.get_untracked() {
                        // The account becomes the follow source:
                        // merge the local list into it once, and
                        // until that settles the local list must
                        // not claim the follow state.
                        signals.following.set(None);
                        merge_twitch_follows_once(data, signals, account.id, login.clone(), true);
                        if let Some(login) = login {
                            refresh_twitch_rewards(login, signals);
                        }
                    }
                }
                Some(state @ ("denied" | "expired")) => {
                    signals.pending.set(None);
                    // Still signed out: the local list stays
                    // the follow source.
                    if let Some(login) = &login {
                        signals
                            .following
                            .set(Some(twitch_following_mirror(&data.get_untracked(), login)));
                    }
                    signals.account_retry.set(Some("sign_in"));
                    signals.account_action.update(|action| {
                        action.fail(
                            "Signing in to Twitch",
                            if state == "denied" {
                                "Twitch sign-in was denied. Try again."
                            } else {
                                "The Twitch sign-in code expired. Try again."
                            },
                        )
                    });
                }
                _ => {
                    if let Some(next) = reply.get("pending").and_then(twitch_pending_from_value) {
                        signals.pending.set(Some(next));
                    }
                    signals.account_action.update(|action| action.succeed());
                    let interval = reply
                        .get("pending")
                        .map(twitch_poll_interval_secs)
                        .unwrap_or(5.0);
                    after_secs(
                        interval,
                        Box::new(move || poll_twitch_sign_in(data, signals, login)),
                    );
                }
            },
            Err(message) if !message.contains("No Twitch sign-in") => {
                signals.account_retry.set(None);
                signals.account_action.update(|action| {
                    action.fail(
                        "Checking the Twitch sign-in",
                        &format!("{message} Still checking automatically."),
                    )
                });
                after_secs(
                    5.0,
                    Box::new(move || poll_twitch_sign_in(data, signals, login)),
                );
            }
            Err(message) => {
                signals.pending.set(None);
                signals.account_retry.set(Some("sign_in"));
                signals
                    .account_action
                    .update(|action| action.fail("Signing in to Twitch", &message));
            }
        }),
    );
}

/// What one `twitch_account_validate` answer means for the
/// panel. The shell answers the same status shape as
/// `twitch_account_status` and drops a refused sign-in itself,
/// so an account the status check just saw and validate no
/// longer names has ended; never having one is plain signed
/// out, and a pending device code is neither.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TwitchValidateOutcome {
    Verified,
    Ended,
    SignedOut,
    Pending,
}

fn twitch_validate_outcome(had_account: bool, reply: &Value) -> TwitchValidateOutcome {
    if reply
        .get("account")
        .and_then(twitch_account_identity)
        .is_some()
    {
        TwitchValidateOutcome::Verified
    } else if reply
        .get("pending")
        .and_then(twitch_pending_from_value)
        .is_some()
    {
        TwitchValidateOutcome::Pending
    } else if had_account {
        TwitchValidateOutcome::Ended
    } else {
        TwitchValidateOutcome::SignedOut
    }
}

/// Shown when validate ends a sign-in; the panel's Retry and
/// its sign-in button both start sign-in again from here.
const TWITCH_SIGN_IN_ENDED: &str =
    "Your Twitch sign-in has ended. Sign in again to send chat messages and use channel points.";

/// What `external_view` hands the Twitch screens. The account
/// identity and the follow state show from the carrier on the
/// plain web too, labeled saved and not verified live;
/// everything that acts goes through the shell's Twitch
/// commands, so on the plain web the callbacks stay `None` and
/// the screens render their honest not-wired states instead of
/// pretending. In the shell the account is the shell's own:
/// on mount `twitch_account_status` names it, then
/// `twitch_account_validate` checks it with Twitch once, so a
/// sign-in Twitch has ended shows as ended with sign-in offered
/// again instead of a stale signed-in row (the token never
/// reaches the renderer). Sign-in is its device-code flow
/// (`twitch_account_sign_in_start`, then polling
/// `twitch_account_sign_in_poll` while the panel shows the
/// code), and sign-out is `twitch_account_sign_out`. The
/// remaining commands (camelCase args, a rejected promise is
/// the error):
///
/// - `twitch_channel_rewards` `{login}` answers the GraphQL
///   rewards document `twitch_channel_rewards_from_value`
///   parses, or `null` when the channel has no channel points
/// - `twitch_send_chat_message` `{login, message}`
/// - `twitch_redeem_reward` `{login, rewardId}`; the shell
///   resolves the reward and spends with the account's token
/// - `twitch_set_follow` `{login, follow}` answers the new
///   follow state; the shell persists `followedChannels` and
///   syncs the account, so the renderer only mirrors the answer
/// - `twitch_account_follows` answers `{signInId, channels}`,
///   every channel the account follows; the renderer merges it
///   into the mirror when a panel opens on a verified account
///   (throttled to once a minute) and right after sign-in
///
/// Follows have one source at a time ([`twitch_follow_source`]):
/// signed in, the account, with the local list merging into it
/// once per account at sign-in and then only mirroring
/// confirmed answers (an account unfollow drops the local
/// entry too, so it cannot resurrect at the next sign-in);
/// signed out or on the plain web, the local list alone, and
/// the panel says so. Until the shell names the account, the
/// follow state is unknown rather than read from the wrong
/// list.
///
/// Rewards load only for a signed-in live channel, and reload
/// after a redeem so the balance the panel shows is the shell's
/// latest, not a local subtraction. Every command records its
/// busy/error in its action signal: nothing claims success
/// before the shell answers, and a failure stays on the panel
/// with a Retry instead of being swallowed.
struct TwitchShellState {
    signals: TwitchSignals,
    on_send: Option<Callback<String>>,
    on_redeem: Option<Callback<String>>,
    on_sign_in: Option<Callback<()>>,
    on_sign_out: Option<Callback<()>>,
    on_account_retry: Option<Callback<()>>,
    on_retry_rewards: Option<Callback<()>>,
    on_follow: Option<Callback<(String, bool)>>,
}

fn twitch_shell_state(data: RwSignal<AppData>, login: Option<&str>) -> TwitchShellState {
    let snapshot = data.get_untracked();
    let carrier_account = twitch_account_from_data(&snapshot);
    // A carrier account in the shell means the account may be
    // the follow source, so the local list must not claim the
    // state until the shell names the account and the merge
    // settles; everywhere else the local list is the source.
    let following = match twitch_follow_source(in_tauri_shell(), carrier_account.is_some()) {
        TwitchFollowSource::Account => None,
        TwitchFollowSource::Local => login.map(|login| twitch_following_mirror(&snapshot, login)),
    };
    let signals = TwitchSignals::new(carrier_account, following);
    if !in_tauri_shell() {
        // Plain web: send/redeem/sign-in need the shell's account,
        // but following is a local setting, so the toggle works
        // here and persists through the save effect. No carrier
        // list is a known empty list on this build, not unknown.
        if login.is_some() && signals.following.get_untracked().is_none() {
            signals.following.set(Some(false));
        }
        let on_follow = login.map(|_| {
            Callback::new(move |(login, follow): (String, bool)| {
                data.update(|data| set_twitch_followed(data, &login, follow));
                signals.following.set(Some(follow));
            })
        });
        return TwitchShellState {
            signals,
            on_send: None,
            on_redeem: None,
            on_sign_in: None,
            on_sign_out: None,
            on_account_retry: None,
            on_retry_rewards: None,
            on_follow,
        };
    }
    let login_owned = login.map(str::to_owned);
    // The shell's account is the truth in the shell; the carrier
    // identity only covers the moment before this answers. The
    // status answer names the account but does not verify it:
    // validate runs once right after, and only its answer (or a
    // finished sign-in) marks the account verified live. A
    // validate failure (offline, Twitch error) keeps the account
    // unverified rather than claiming the sign-in ended; only
    // validate naming no account after status named one is
    // ended, and then Retry offers sign-in again.
    let check_status = {
        let login = login_owned.clone();
        Callback::new(move |()| {
            let login = login.clone();
            signals.account_retry.set(None);
            signals.account_action.update(|action| action.start());
            invoke_shell(
                "twitch_account_status",
                json!({}),
                Box::new(move |reply| match reply {
                    Ok(reply) => {
                        signals
                            .account
                            .set(reply.get("account").and_then(twitch_account_identity));
                        signals.live_verified.set(false);
                        signals
                            .pending
                            .set(reply.get("pending").and_then(twitch_pending_from_value));
                        let had_account = signals.account.get_untracked().is_some();
                        // The follow source follows the account
                        // the shell just named: signed in, the
                        // local list stops claiming the state
                        // until validate and the merge settle;
                        // signed out, the local list is it.
                        match twitch_follow_source(true, had_account) {
                            TwitchFollowSource::Account => signals.following.set(None),
                            TwitchFollowSource::Local => {
                                if let Some(login) = &login {
                                    signals.following.set(Some(twitch_following_mirror(
                                        &data.get_untracked(),
                                        login,
                                    )));
                                }
                            }
                        }
                        invoke_shell(
                            "twitch_account_validate",
                            json!({}),
                            Box::new(move |reply| match reply {
                                Ok(reply) => match twitch_validate_outcome(had_account, &reply) {
                                    TwitchValidateOutcome::Verified => {
                                        signals.account.set(
                                            reply.get("account").and_then(twitch_account_identity),
                                        );
                                        signals.pending.set(None);
                                        signals.live_verified.set(true);
                                        signals.account_action.update(|action| action.succeed());
                                        if let Some(account) = signals.account.get_untracked() {
                                            merge_twitch_follows_once(
                                                data,
                                                signals,
                                                account.id,
                                                login.clone(),
                                                false,
                                            );
                                        }
                                        if let Some(login) = login {
                                            refresh_twitch_rewards(login, signals);
                                        }
                                    }
                                    TwitchValidateOutcome::Pending => {
                                        signals.account.set(None);
                                        signals.live_verified.set(false);
                                        if let Some(next) =
                                            reply.get("pending").and_then(twitch_pending_from_value)
                                        {
                                            signals.pending.set(Some(next));
                                        }
                                        signals.account_action.update(|action| action.succeed());
                                        let interval = reply
                                            .get("pending")
                                            .map(twitch_poll_interval_secs)
                                            .unwrap_or(5.0);
                                        after_secs(
                                            interval,
                                            Box::new(move || {
                                                poll_twitch_sign_in(data, signals, login)
                                            }),
                                        );
                                    }
                                    TwitchValidateOutcome::Ended => {
                                        signals.account.set(None);
                                        signals.pending.set(None);
                                        signals.rewards.set(None);
                                        signals.live_verified.set(false);
                                        // Retry starts sign-in again,
                                        // like a denied or expired code.
                                        signals.account_retry.set(Some("sign_in"));
                                        signals.account_action.update(|action| {
                                            action.fail(
                                                "Checking the Twitch account",
                                                TWITCH_SIGN_IN_ENDED,
                                            )
                                        });
                                        // Drop any legacy carrier
                                        // account too, so the plain
                                        // web does not resurrect it.
                                        data.update(|data| {
                                            data.settings
                                                .insert("twitchAccount".into(), Value::Null);
                                        });
                                        // Signed out again: the
                                        // local list is the source.
                                        if let Some(login) = &login {
                                            signals.following.set(Some(twitch_following_mirror(
                                                &data.get_untracked(),
                                                login,
                                            )));
                                        }
                                    }
                                    TwitchValidateOutcome::SignedOut => {
                                        signals.account.set(None);
                                        signals.pending.set(None);
                                        signals.live_verified.set(false);
                                        signals.account_action.update(|action| action.succeed());
                                        if let Some(login) = &login {
                                            signals.following.set(Some(twitch_following_mirror(
                                                &data.get_untracked(),
                                                login,
                                            )));
                                        }
                                    }
                                },
                                Err(message) => {
                                    signals.live_verified.set(false);
                                    signals.account_retry.set(None);
                                    signals.account_action.update(|action| {
                                        action.fail("Checking the Twitch account", &message)
                                    });
                                    // A pending sign-in still polls;
                                    // validate failing says nothing
                                    // about the code.
                                    if signals.pending.get_untracked().is_some() {
                                        after_secs(
                                            5.0,
                                            Box::new(move || {
                                                poll_twitch_sign_in(data, signals, login)
                                            }),
                                        );
                                    }
                                }
                            }),
                        );
                    }
                    Err(message) => signals
                        .account_action
                        .update(|action| action.fail("Checking the Twitch account", &message)),
                }),
            );
        })
    };
    check_status.run(());
    let on_sign_in = {
        let login = login_owned.clone();
        Callback::new(move |()| {
            let login = login.clone();
            signals.account_retry.set(Some("sign_in"));
            signals.account_action.update(|action| action.start());
            invoke_shell(
                "twitch_account_sign_in_start",
                json!({}),
                Box::new(move |reply| match reply {
                    Ok(reply) => match twitch_pending_from_value(&reply) {
                        Some(next) => {
                            signals.pending.set(Some(next));
                            signals.account_action.update(|action| action.succeed());
                            after_secs(
                                twitch_poll_interval_secs(&reply),
                                Box::new(move || poll_twitch_sign_in(data, signals, login)),
                            );
                        }
                        None => signals.account_action.update(|action| {
                            action.fail(
                                "Signing in to Twitch",
                                "Twitch sign-in did not start: the shell gave no code.",
                            )
                        }),
                    },
                    Err(message) => signals
                        .account_action
                        .update(|action| action.fail("Signing in to Twitch", &message)),
                }),
            );
        })
    };
    let on_sign_out = {
        let login = login_owned.clone();
        Callback::new(move |()| {
            let login = login.clone();
            signals.account_retry.set(Some("sign_out"));
            signals.account_action.update(|action| action.start());
            invoke_shell(
                "twitch_account_sign_out",
                json!({}),
                Box::new(move |reply| match reply {
                    Ok(_) => {
                        signals.account.set(None);
                        signals.pending.set(None);
                        signals.rewards.set(None);
                        signals.live_verified.set(false);
                        signals.account_action.update(|action| action.succeed());
                        // Drop any legacy carrier account too, so the
                        // plain web does not resurrect it.
                        data.update(|data| {
                            data.settings.insert("twitchAccount".into(), Value::Null);
                        });
                        // Signed out, the local list is the
                        // follow source again; it kept mirroring
                        // the account, so the state carries over
                        // without a jump.
                        if let Some(login) = &login {
                            signals
                                .following
                                .set(Some(twitch_following_mirror(&data.get_untracked(), login)));
                        }
                    }
                    Err(message) => signals
                        .account_action
                        .update(|action| action.fail("Signing out of Twitch", &message)),
                }),
            );
        })
    };
    let on_account_retry = Callback::new(move |()| match signals.account_retry.get_untracked() {
        Some("sign_in") => on_sign_in.run(()),
        Some("sign_out") => on_sign_out.run(()),
        _ => check_status.run(()),
    });
    let (on_send, on_redeem, on_retry_rewards, on_follow) = match login {
        Some(login) => {
            if signals.account.get_untracked().is_some() {
                refresh_twitch_rewards(login.to_owned(), signals);
            }
            let send_login = login.to_owned();
            let on_send = Callback::new(move |message: String| {
                signals.send_action.update(|action| action.start());
                invoke_shell(
                    "twitch_send_chat_message",
                    json!({ "login": send_login, "message": message }),
                    Box::new(move |reply| match reply {
                        Ok(_) => signals.send_action.update(|action| action.succeed()),
                        Err(message) => signals
                            .send_action
                            .update(|action| action.fail("Sending the chat message", &message)),
                    }),
                );
            });
            let redeem_login = login.to_owned();
            let on_redeem = Callback::new(move |reward_id: String| {
                let login = redeem_login.clone();
                signals.redeem_action.update(|action| action.start());
                invoke_shell(
                    "twitch_redeem_reward",
                    json!({ "login": login, "rewardId": reward_id }),
                    Box::new(move |reply| match reply {
                        Ok(_) => {
                            signals.redeem_action.update(|action| action.succeed());
                            refresh_twitch_rewards(login, signals);
                        }
                        Err(message) => signals
                            .redeem_action
                            .update(|action| action.fail("Redeeming the reward", &message)),
                    }),
                );
            });
            let retry_login = login.to_owned();
            let on_retry_rewards = Callback::new(move |()| {
                refresh_twitch_rewards(retry_login.clone(), signals);
            });
            let on_follow = Callback::new(move |(login, follow): (String, bool)| {
                // One source at a time: signed out the local
                // list alone (watching and following need no
                // account), signed in the account, with the
                // local list mirroring its confirmed answer.
                if twitch_follow_source(true, signals.account.get_untracked().is_some())
                    == TwitchFollowSource::Local
                {
                    data.update(|data| set_twitch_followed(data, &login, follow));
                    signals.following.set(Some(follow));
                    signals.follow_action.update(|action| action.succeed());
                    return;
                }
                signals.follow_action.update(|action| action.start());
                let mirror_login = login.clone();
                invoke_shell(
                    "twitch_set_follow",
                    json!({ "login": login, "follow": follow }),
                    Box::new(move |reply| match reply {
                        // Only the shell's own answer moves the
                        // toggle; an answer naming no state is a
                        // failure, not a guessed success.
                        Ok(reply) => match reply.as_bool() {
                            Some(state) => {
                                // Mirror it locally by login too:
                                // the shell drops the numeric-id
                                // entry, and a plain-web
                                // login-id entry left behind
                                // would resurrect an account
                                // unfollow at the next merge.
                                data.update(|data| set_twitch_followed(data, &mirror_login, state));
                                signals.following.set(Some(state));
                                signals.follow_action.update(|action| action.succeed());
                            }
                            None => signals.follow_action.update(|action| {
                                action.fail(
                                    "Updating follow",
                                    "The follow update was not confirmed. Try again.",
                                )
                            }),
                        },
                        Err(message) => signals
                            .follow_action
                            .update(|action| action.fail("Updating follow", &message)),
                    }),
                );
            });
            (
                Some(on_send),
                Some(on_redeem),
                Some(on_retry_rewards),
                Some(on_follow),
            )
        }
        None => (None, None, None, None),
    };
    TwitchShellState {
        signals,
        on_send,
        on_redeem,
        on_sign_in: Some(on_sign_in),
        on_sign_out: Some(on_sign_out),
        on_account_retry: Some(on_account_retry),
        on_retry_rewards,
        on_follow,
    }
}

/// The channels followed on one platform, from the carrier's
/// `followedChannels` list: `(id, name)` in saved order, the
/// name falling back to the id. No list is an empty page, not
/// an error; watching never needs an account. For Twitch this
/// list is the signed-out source and the signed-in mirror, so
/// one channel held in both shapes (plain-web login id and
/// shell numeric id) shows once, by login.
fn platform_followed_channels(data: &AppData, platform: &str) -> Vec<(String, String)> {
    let Some(channels) = data.setting("followedChannels").and_then(Value::as_array) else {
        return Vec::new();
    };
    let mut seen: Vec<String> = Vec::new();
    channels
        .iter()
        .filter(|channel| channel.get("platform").and_then(Value::as_str) == Some(platform))
        .filter_map(|channel| {
            let id = channel.get("id").and_then(Value::as_str)?.trim();
            if id.is_empty() {
                return None;
            }
            if platform == "twitch" {
                if let Some(login) = twitch_follow_entry_login(channel) {
                    if seen.iter().any(|kept| kept.eq_ignore_ascii_case(&login)) {
                        return None;
                    }
                    seen.push(login);
                }
            }
            let name = channel
                .get("name")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|name| !name.is_empty())
                .unwrap_or(id);
            Some((id.to_owned(), name.to_owned()))
        })
        .collect()
}

/// One external platform's landing, reached from the
/// "Platform lain" menu: the channels followed there, each
/// opening its channel page, and for Twitch the way into its
/// live page. The note states the account rule plainly:
/// watching needs no account; signing in only adds follow,
/// chat, rewards, and private playlists.
/// The "Platform lain" menu page: every external platform as
/// one button, YouTube staying in front in the navigation.
fn platform_menu_view(navigate: Callback<Destination>) -> AnyView {
    view! {
        <section class="platform-page">
            <h1>{crate::i18n::tr("Platforms.Other Platforms", PLATFORM_MENU_LABEL)}</h1>
            <p class="platform-note">
                "Watching needs no account. An account is optional, for account follows, chat, rewards, and private playlists."
            </p>
            <ul class="platform-channels">
                {platform_nav_items()
                    .into_iter()
                    .map(|(name, destination)| {
                        let platform_id = match &destination {
                            Destination::Platform(id) => id.clone(),
                            _ => String::new(),
                        };
                        view! {
                            <li>
                                <button
                                    type="button"
                                    data-platform=platform_id
                                    on:click=move |_| navigate.run(destination.clone())
                                >
                                    {name}
                                </button>
                            </li>
                        }
                    })
                    .collect_view()}
            </ul>
        </section>
    }
    .into_any()
}

fn platform_view(
    platform: String,
    data: RwSignal<AppData>,
    navigate: Callback<Destination>,
) -> AnyView {
    let snapshot = data.get_untracked();
    let name = external_platforms()
        .iter()
        .find(|meta| meta.id == platform)
        .map_or_else(|| platform.clone(), |meta| meta.name.to_owned());
    let followed = platform_followed_channels(&snapshot, &platform);
    let is_twitch = platform == "twitch";
    // Name the follow source honestly: the account when signed
    // in in the shell, this app's list otherwise.
    let twitch_follow_note = is_twitch.then(|| {
        match twitch_follow_source(
            in_tauri_shell(),
            twitch_account_from_data(&snapshot).is_some(),
        ) {
            TwitchFollowSource::Account => {
                "You are signed in to Twitch, so your Twitch account is the source for follows; the list below mirrors it in this app."
            }
            TwitchFollowSource::Local => {
                "Follows below are saved in this app's list only. Signing in to Twitch merges them into your account once, and the account is the source from then on."
            }
        }
    });
    view! {
        <section class="platform-page" data-platform=platform.clone()>
            <h1>{name.clone()}</h1>
            <p class="platform-note">
                "Watching needs no account. An account is optional, for account follows, chat, rewards, and private playlists."
            </p>
            {twitch_follow_note.map(|note| view! {
                <p class="platform-note">{note}</p>
            })}
            {(!is_twitch).then(|| {
                let platform = platform.clone();
                let name = name.clone();
                view! {
                    <button
                        type="button"
                        class="platform-open"
                        on:click=move |_| {
                            navigate.run(Destination::Route(Route::External(
                                ExternalTarget::Home {
                                    platform: platform.clone(),
                                    query: String::new(),
                                },
                            )))
                        }
                    >
                        {format!("Open {name} home and search")}
                    </button>
                }
            })}
            {is_twitch.then(|| {
                view! {
                    <button
                        type="button"
                        class="platform-open"
                        on:click=move |_| {
                            navigate.run(Destination::Route(Route::External(
                                ExternalTarget::Twitch { tab: None, query: String::new() },
                            )))
                        }
                    >
                        "Open Twitch live, categories, and search"
                    </button>
                }
            })}
            {if followed.is_empty() {
                view! {
                    <p class="platform-empty">
                        {format!("No {name} channels followed yet. Channels you follow will show here.")}
                    </p>
                }
                .into_any()
            } else {
                view! {
                    <ul class="platform-channels">
                        {followed
                            .into_iter()
                            .map(|(id, channel_name)| {
                                let platform = platform.clone();
                                view! {
                                    <li>
                                        <button
                                            type="button"
                                            on:click=move |_| {
                                                navigate.run(Destination::Route(
                                                    Route::External(ExternalTarget::Channel {
                                                        platform: platform.clone(),
                                                        id: id.clone(),
                                                        tab: None,
                                                    }),
                                                ))
                                            }
                                        >
                                            {channel_name}
                                        </button>
                                    </li>
                                }
                            })
                            .collect_view()}
                    </ul>
                }
                .into_any()
            }}
        </section>
    }
    .into_any()
}

/// One external/Twitch route: media renders from its URL in the
/// single `ExternalMediaScreen` UI (its play command mounts the
/// embed/direct host through [`external_host_command`]), the rest
/// fetch through
/// [`external_fetch`] and render Loading, Error with Retry, or
/// the loaded document. Twitch search navigates to the search
/// target, which fetches its own results. The Twitch screens get
/// [`twitch_shell_state`]'s account, rewards, and callbacks.
fn external_view(
    target: ExternalTarget,
    fetch_cache: RouteFetchCache,
    go: Callback<Route>,
    data: RwSignal<AppData>,
) -> AnyView {
    let retry = Callback::new(move |()| fetch_cache.set(None));
    match &target {
        ExternalTarget::Media { url, timestamp_ms } => {
            // PeerTube has no fixed domain, so the URL lookup
            // never names it; a watch/embed address on an
            // instance host is PeerTube by shape.
            let platform = crate::data::external_platform_for_url(url)
                .map(|meta| meta.id.to_owned())
                .unwrap_or_else(|| {
                    if crate::screens::external_home_peertube::peertube_media_target(url).is_some()
                    {
                        "peertube".to_owned()
                    } else {
                        String::new()
                    }
                });
            // A Twitch channel page is its live page (a VOD or
            // clip names no live login), so the chat, rewards,
            // account, and follow panels mount for it.
            let login = (platform == "twitch")
                .then(|| twitch_live_login(url))
                .flatten();
            let twitch = twitch_shell_state(data, login.as_deref());
            let item = ExternalItem {
                platform: platform.clone(),
                id: url.clone(),
                url: url.clone(),
                is_live: login.is_some(),
                ..Default::default()
            };
            let start_seconds = timestamp_ms.map(|ms| ms as f64 / 1000.0).unwrap_or(0.0);
            view! {
                <ExternalMediaScreen
                    item=item
                    plain_web=!in_tauri_shell()
                    start_seconds=start_seconds
                    parent_host=window_hostname()
                    on_player_bridge=external_bridge_callback()
                    on_player_unmount=external_unmount_callback()
                    on_play=Callback::new(|command: crate::player::BridgeCommand| {
                        dispatch_external_command(&command);
                    })
                    twitch_account=twitch.signals.account
                    twitch_sign_in_pending=twitch.signals.pending
                    twitch_rewards=twitch.signals.rewards
                    on_twitch_send=twitch.on_send
                    on_twitch_redeem=twitch.on_redeem
                    on_twitch_sign_in=twitch.on_sign_in
                    twitch_following=twitch.signals.following
                    on_twitch_follow=twitch.on_follow
                    twitch_live_verified=twitch.signals.live_verified
                    twitch_account_action=twitch.signals.account_action
                    on_twitch_account_retry=twitch.on_account_retry
                    on_twitch_sign_out=twitch.on_sign_out
                    twitch_send_action=twitch.signals.send_action
                    twitch_rewards_load_action=twitch.signals.rewards_load_action
                    twitch_redeem_action=twitch.signals.redeem_action
                    on_twitch_retry_rewards=twitch.on_retry_rewards
                    twitch_follow_action=twitch.signals.follow_action
                />
            }
            .into_any()
        }
        ExternalTarget::Channel { platform, id, tab } => {
            let placeholder = ExternalChannel {
                platform: platform.clone(),
                id: id.clone(),
                ..Default::default()
            };
            // The tab bar and its playlist/channel cards only render
            // when the shell hands the screen the active tab, the
            // tab callback, and the lists for that tab, the same
            // pass-through the local channel header gets.
            // Empty names no tab; the screen falls back to its first.
            let active_tab = tab.clone().unwrap_or_default();
            let on_tab = {
                let platform = platform.clone();
                let id = id.clone();
                Callback::new(move |tab: String| {
                    go.run(Route::External(ExternalTarget::Channel {
                        platform: platform.clone(),
                        id: id.clone(),
                        tab: Some(tab),
                    }));
                })
            };
            match external_fetch(fetch_cache, &target) {
                FetchState::Loading => view! {
                    <ExternalChannelScreen
                        channel=placeholder
                        items=Vec::new()
                        status=FeedStatus::Loading
                        active_tab=active_tab
                        on_tab=on_tab
                    />
                }
                .into_any(),
                FetchState::Error(message) => view! {
                    <ExternalChannelScreen
                        channel=placeholder
                        items=Vec::new()
                        status=FeedStatus::Error(message)
                        on_retry=retry
                        active_tab=active_tab
                        on_tab=on_tab
                    />
                }
                .into_any(),
                FetchState::Ready(page) => {
                    let (items, playlists, channels) =
                        external_channel_lists(&page.doc, tab.as_deref());
                    view! {
                        <ExternalChannelScreen
                            channel=ExternalChannel::from_value(
                                page.doc.get("channel").unwrap_or(&Value::Null),
                            )
                            items=items
                            active_tab=active_tab
                            on_tab=on_tab
                            playlists=playlists
                            channels=channels
                        />
                    }
                    .into_any()
                }
            }
        }
        ExternalTarget::Playlist { platform, id } => {
            let placeholder = ExternalPlaylist {
                platform: platform.clone(),
                id: id.clone(),
                ..Default::default()
            };
            match external_fetch(fetch_cache, &target) {
                FetchState::Loading => view! {
                    <ExternalPlaylistScreen
                        playlist=placeholder
                        items=Vec::new()
                        status=FeedStatus::Loading
                    />
                }
                .into_any(),
                FetchState::Error(message) => view! {
                    <ExternalPlaylistScreen
                        playlist=placeholder
                        items=Vec::new()
                        status=FeedStatus::Error(message)
                        on_retry=retry
                    />
                }
                .into_any(),
                FetchState::Ready(page) => view! {
                    <ExternalPlaylistScreen
                        playlist=ExternalPlaylist::from_value(
                            page.doc.get("playlist").unwrap_or(&Value::Null),
                        )
                        items=items_from_value(
                            page.doc.get("items").unwrap_or(&Value::Null),
                        )
                    />
                }
                .into_any(),
            }
        }
        ExternalTarget::Category { platform, id, .. } => {
            let placeholder = ExternalCategory {
                platform: platform.clone(),
                id: id.clone(),
                ..Default::default()
            };
            match external_fetch(fetch_cache, &target) {
                FetchState::Loading => view! {
                    <ExternalCategoryScreen
                        category=placeholder
                        items=Vec::new()
                        status=FeedStatus::Loading
                    />
                }
                .into_any(),
                FetchState::Error(message) => view! {
                    <ExternalCategoryScreen
                        category=placeholder
                        items=Vec::new()
                        status=FeedStatus::Error(message)
                        on_retry=retry
                    />
                }
                .into_any(),
                FetchState::Ready(page) => view! {
                    <ExternalCategoryScreen
                        category=ExternalCategory::from_value(
                            page.doc.get("category").unwrap_or(&Value::Null),
                        )
                        items=items_from_value(
                            page.doc.get("items").unwrap_or(&Value::Null),
                        )
                    />
                }
                .into_any(),
            }
        }
        ExternalTarget::Home { platform, query } => {
            let platform = platform.clone();
            let query = query.clone();
            let on_search = {
                let platform = platform.clone();
                Callback::new(move |query: String| {
                    go.run(Route::External(ExternalTarget::Home {
                        platform: platform.clone(),
                        query: query.trim().to_owned(),
                    }));
                })
            };
            match external_fetch(fetch_cache, &target) {
                FetchState::Loading => view! {
                    <ExternalHomeScreen
                        platform=platform
                        query=query
                        cards=Vec::new()
                        status=FeedStatus::Loading
                        on_search=on_search
                    />
                }
                .into_any(),
                FetchState::Error(message) => view! {
                    <ExternalHomeScreen
                        platform=platform
                        query=query
                        cards=Vec::new()
                        status=FeedStatus::Error(message)
                        on_search=on_search
                        on_retry=retry
                    />
                }
                .into_any(),
                FetchState::Ready(page) => {
                    let has_more = page.next.is_some();
                    // The screen only renders the button when
                    // `has_more`, so the callback can always be
                    // passed; Leptos optional props take the value
                    // itself, not an `Option`.
                    let on_load_more = {
                        let target = target.clone();
                        Callback::new(move |()| {
                            load_more_external(fetch_cache, target.clone());
                        })
                    };
                    view! {
                        <ExternalHomeScreen
                            platform=platform
                            query=query
                            cards=cards_from_value(page.doc.get("cards").unwrap_or(&Value::Null))
                            on_search=on_search
                            has_more=has_more
                            loading_more=page.loading_more
                            load_error=page.load_error.clone().unwrap_or_default()
                            on_load_more=on_load_more
                        />
                    }
                    .into_any()
                }
            }
        }
        ExternalTarget::Twitch { .. } => {
            let twitch = twitch_shell_state(data, None);
            let on_search = Callback::new(move |query: String| {
                go.run(Route::External(ExternalTarget::Twitch {
                    tab: None,
                    query: query.trim().to_owned(),
                }));
            });
            match external_fetch(fetch_cache, &target) {
                FetchState::Loading => view! {
                    <TwitchScreen
                        live=Vec::new()
                        categories=Vec::new()
                        status=FeedStatus::Loading
                        on_search=on_search
                        account=twitch.signals.account
                        sign_in_pending=twitch.signals.pending
                        on_sign_in=twitch.on_sign_in
                        on_sign_out=twitch.on_sign_out
                        account_live_verified=twitch.signals.live_verified
                        account_action=twitch.signals.account_action
                        on_account_retry=twitch.on_account_retry
                    />
                }
                .into_any(),
                FetchState::Error(message) => view! {
                    <TwitchScreen
                        live=Vec::new()
                        categories=Vec::new()
                        status=FeedStatus::Error(message)
                        on_search=on_search
                        on_retry=retry
                        account=twitch.signals.account
                        sign_in_pending=twitch.signals.pending
                        on_sign_in=twitch.on_sign_in
                        on_sign_out=twitch.on_sign_out
                        account_live_verified=twitch.signals.live_verified
                        account_action=twitch.signals.account_action
                        on_account_retry=twitch.on_account_retry
                    />
                }
                .into_any(),
                FetchState::Ready(page) => {
                    let has_more = page.next.is_some();
                    // The screen only renders the button when
                    // `has_more`, so the callback can always be
                    // passed, like the external home screen.
                    let on_load_more = {
                        let target = target.clone();
                        Callback::new(move |()| {
                            load_more_external(fetch_cache, target.clone());
                        })
                    };
                    view! {
                        <TwitchScreen
                            live=items_from_value(page.doc.get("items").unwrap_or(&Value::Null))
                            categories=categories_from_value(
                                page.doc.get("categories").unwrap_or(&Value::Null),
                            )
                            on_search=on_search
                            account=twitch.signals.account
                            sign_in_pending=twitch.signals.pending
                            on_sign_in=twitch.on_sign_in
                            on_sign_out=twitch.on_sign_out
                            account_live_verified=twitch.signals.live_verified
                            account_action=twitch.signals.account_action
                            on_account_retry=twitch.on_account_retry
                            has_more=has_more
                            loading_more=page.loading_more
                            load_error=page.load_error.clone().unwrap_or_default()
                            on_load_more=on_load_more
                        />
                    }
                    .into_any()
                }
            }
        }
    }
}

/// Retry button for a failed first fetch: clearing the cache
/// re-renders the screen, which starts the fetch again.
fn retry_view(cache: RouteFetchCache) -> AnyView {
    view! {
        <button
            type="button"
            class="route-retry"
            on:click=move |_| cache.set(None)
        >
            <svg
                aria-hidden="true"
                focusable="false"
                width="16"
                height="16"
                viewBox="0 0 16 16"
            >
                <path
                    d="M13.5 8a5.5 5.5 0 1 1-1.6-3.9M13.7 1.8v3h-3"
                    fill="none"
                    stroke="currentColor"
                    stroke-width="2"
                    stroke-linecap="round"
                    stroke-linejoin="round"
                />
            </svg>
            {crate::i18n::tr("Global.Retry", "Retry")}
        </button>
    }
    .into_any()
}

/// One API document through the Tauri shell when present and the
/// URL is under the configured instance, otherwise web fetch.
#[cfg(target_arch = "wasm32")]
fn fetch_api_url(instance: String, url: String, done: Box<dyn FnOnce(Result<Value, String>)>) {
    if let Some(core) = tauri_core() {
        if let Some(path) = shell_path_for_api_url(&instance, &url) {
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
    }
    fetch_json(url, done);
}

/// One Innertube browse POST: shell command in Tauri (CORS-free),
/// web POST otherwise (needs the extension, error names it).
#[cfg(target_arch = "wasm32")]
fn fetch_innertube_browse(
    context: &InnertubeContext,
    request: crate::data::InnertubeRequest,
    done: Box<dyn FnOnce(Result<Value, String>)>,
) {
    if in_tauri_shell() {
        invoke_shell(
            "innertube_fetch",
            json!({"endpoint": "browse", "body": request.body, "apiKey": context.api_key}),
            done,
        );
    } else {
        fetch_post_json(request, done);
    }
}

/// Sequential per-channel feed fetch collecting every answer;
/// one channel failing never drops the rest.
#[cfg(target_arch = "wasm32")]
fn fetch_feed_answers<T: 'static>(
    mut items: Vec<(FeedChannel, T)>,
    fetch_one: std::rc::Rc<dyn Fn(T, Box<dyn FnOnce(Result<Value, String>)>)>,
    done: Box<dyn FnOnce(Vec<(FeedChannel, Result<Value, String>)>)>,
) {
    if items.is_empty() {
        done(Vec::new());
        return;
    }
    let (channel, item) = items.remove(0);
    let next = fetch_one.clone();
    fetch_one(
        item,
        Box::new(move |result| {
            fetch_feed_answers(
                items,
                next,
                Box::new(move |mut answers| {
                    answers.insert(0, (channel, result));
                    done(answers);
                }),
            );
        }),
    );
}

/// Runs the fetch and stores its outcome under `key`, unless the
/// user has already moved to another route (its key wins).
#[cfg(target_arch = "wasm32")]
#[allow(clippy::too_many_arguments)]
fn start_route_fetch(
    key: String,
    route: Route,
    instance: Option<String>,
    plan: Vec<Backend>,
    context: Option<InnertubeContext>,
    snapshot: AppData,
    trending_tab: String,
    cache: RouteFetchCache,
) {
    // A subscription refresh keeps the tray while it runs,
    // even if every window hides meanwhile; the settle below
    // releases it, whether or not this attempt still owns the
    // cache entry (navigating away does not cancel the fetch).
    let tray_refresh = refreshes_subscriptions(&route);
    if tray_refresh {
        note_tray_background_refresh(true);
    }
    let done_route = route.clone();
    let done: Box<dyn FnOnce(Result<Value, String>)> = Box::new(move |result| {
        if tray_refresh {
            note_tray_background_refresh(false);
        }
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
    attempt_route_fetch(
        route,
        instance,
        plan,
        context,
        snapshot,
        trending_tab,
        promise::share(done),
        None,
    );
}

/// Arguments for the shell's `innertube_fetch` command for a
/// watch/search route: the allowlisted endpoint name, the
/// body [`innertube_request_for_route`] built, and the session
/// API key (camelCase per Tauri's command macro). `None` for
/// routes the local API does not answer, so the caller falls
/// back to the rest of the plan instead of invoking blindly.
#[cfg(any(target_arch = "wasm32", test))]
fn innertube_shell_args(route: &Route, context: &InnertubeContext) -> Option<Value> {
    let endpoint = match route {
        Route::Watch { .. } => "player",
        Route::Search { .. } => "search",
        _ => return None,
    };
    let request = innertube_request_for_route(context, route)?;
    Some(json!({
        "endpoint": endpoint,
        "body": request.body,
        "apiKey": context.api_key,
    }))
}

/// One backend attempt from the plan, retrying once on the next
/// backend when this one fails and the plan has one
/// (`requestWithFallback`; the plan already encodes whether
/// fallback is allowed). The last failure is the error shown,
/// with the first backend's failure kept in front of it when
/// both were tried. Home/Subscriptions retry only the channels
/// that failed (`feed_retry` carries those channel IDs plus
/// the first attempt's document to merge over); that second
/// attempt's plan holds the one remaining backend, so the
/// retry cannot loop.
#[cfg(target_arch = "wasm32")]
#[allow(clippy::too_many_arguments)]
fn attempt_route_fetch(
    route: Route,
    instance: Option<String>,
    mut plan: Vec<Backend>,
    context: Option<InnertubeContext>,
    snapshot: AppData,
    trending_tab: String,
    done: promise::SharedDone<Result<Value, String>>,
    feed_retry: Option<(Vec<String>, Value)>,
) {
    if plan.is_empty() {
        promise::finish(&done, Err("no data backend is available".to_owned()));
        return;
    }
    let backend = plan.remove(0);
    // Channels this attempt reads: all of them, or only the
    // first attempt's failures on the retry.
    let only_channels: Option<Vec<String>> = feed_retry
        .as_ref()
        .map(|(channel_ids, _)| channel_ids.clone());
    let retry: std::rc::Rc<dyn Fn(String)> = {
        let route = route.clone();
        let instance = instance.clone();
        let plan = plan.clone();
        let context = context.clone();
        let snapshot = snapshot.clone();
        let trending_tab = trending_tab.clone();
        let done = done.clone();
        let feed_retry = feed_retry.clone();
        std::rc::Rc::new(move |message: String| {
            if plan.is_empty() {
                // A feed retry that cannot even start keeps the
                // first attempt's rows when it has any; an
                // all-failed first attempt names both failures.
                let result = match &feed_retry {
                    Some((_, primary)) => feed_document_outcome(primary.clone())
                        .map_err(|first| format!("{first} Fallback also failed: {message}")),
                    None => Err(message),
                };
                promise::finish(&done, result);
            } else {
                let done = done.clone();
                attempt_route_fetch(
                    route.clone(),
                    instance.clone(),
                    plan.clone(),
                    context.clone(),
                    snapshot.clone(),
                    trending_tab.clone(),
                    promise::share(Box::new(move |result| {
                        promise::finish(
                            &done,
                            result
                                .map_err(|next| format!("{message} Fallback also failed: {next}")),
                        );
                    })),
                    feed_retry.clone(),
                );
            }
        })
    };
    // A finished Home/Subscriptions document from this backend:
    // merge over the first attempt on the retry, retry the
    // failed channels on the next backend when the plan has
    // one, else settle through the all-failed check so a feed
    // every channel failed on is an error, not an empty feed.
    let finish_feed: std::rc::Rc<dyn Fn(Value)> = {
        let route = route.clone();
        let instance = instance.clone();
        let plan = plan.clone();
        let context = context.clone();
        let snapshot = snapshot.clone();
        let trending_tab = trending_tab.clone();
        let done = done.clone();
        let feed_retry = feed_retry.clone();
        std::rc::Rc::new(move |doc: Value| {
            if let Some((_, primary)) = &feed_retry {
                promise::finish(
                    &done,
                    feed_document_outcome(merge_feed_documents(primary, &doc)),
                );
                return;
            }
            let full_plan: Vec<Backend> = std::iter::once(backend)
                .chain(plan.iter().copied())
                .collect();
            match feed_retry_plan(&full_plan, backend, &doc, false) {
                Some(next) => attempt_route_fetch(
                    route.clone(),
                    instance.clone(),
                    vec![next.backend],
                    context.clone(),
                    snapshot.clone(),
                    trending_tab.clone(),
                    done.clone(),
                    Some((next.channel_ids, doc)),
                ),
                None => promise::finish(&done, feed_document_outcome(doc)),
            }
        })
    };
    let use_rss = snapshot.setting_bool("useRssFeeds", false);
    match backend {
        Backend::Local => {
            // RSS needs no Innertube session: each channel's
            // YouTube feed refreshes through the shell command
            // in Tauri, or a plain text GET on the web
            // (CORS-bound there, where the failure retries on
            // the next backend like any channel failure).
            if use_rss && matches!(route, Route::Home | Route::Subscriptions) {
                let items: Vec<(FeedChannel, (String, String))> =
                    subscription_channels(&snapshot, "videos")
                        .into_iter()
                        .filter(|channel| {
                            only_channels
                                .as_ref()
                                .is_none_or(|ids| ids.contains(&channel.id))
                        })
                        .filter_map(|channel| {
                            rss_feed_url(Backend::Local, None, &channel.id)
                                .map(|url| (channel.clone(), (channel.id.clone(), url)))
                        })
                        .collect();
                let finish_feed = finish_feed.clone();
                fetch_feed_answers(
                    items,
                    std::rc::Rc::new(move |(channel_id, url), done| {
                        fetch_rss_feed(channel_id, url, None, done);
                    }),
                    Box::new(move |answers| {
                        finish_feed(subscription_feed_document(answers, "videos", now_ms()));
                    }),
                );
                return;
            }
            let Some(context) = context.as_ref() else {
                retry("the local API has no session for this route".to_owned());
                return;
            };
            if matches!(route, Route::Trending) {
                let request = match innertube_trending_request(
                    context,
                    &trending_region(&snapshot),
                    normalize_trending_tab(&trending_tab),
                ) {
                    Ok(request) => request,
                    Err(message) => {
                        retry(message);
                        return;
                    }
                };
                let done2 = done.clone();
                let retry2 = retry.clone();
                fetch_innertube_browse(
                    context,
                    request,
                    Box::new(move |result| {
                        match result.and_then(|raw| innertube_trending_document(&raw)) {
                            Ok(doc) => promise::finish(&done2, Ok(doc)),
                            Err(message) => {
                                retry2(format!("Local API (Innertube) failed: {message}"))
                            }
                        }
                    }),
                );
                return;
            }
            if matches!(route, Route::Home | Route::Subscriptions) {
                let channels = subscription_channels(&snapshot, "videos");
                let requests: std::collections::HashMap<String, _> =
                    innertube_subscription_requests(context, &snapshot, "videos")
                        .into_iter()
                        .collect();
                let items: Vec<(FeedChannel, crate::data::InnertubeRequest)> = channels
                    .into_iter()
                    .filter(|channel| {
                        only_channels
                            .as_ref()
                            .is_none_or(|ids| ids.contains(&channel.id))
                    })
                    .filter_map(|channel| {
                        requests
                            .get(&channel.id)
                            .cloned()
                            .map(|request| (channel, request))
                    })
                    .collect();
                let context = context.clone();
                let finish_feed = finish_feed.clone();
                fetch_feed_answers(
                    items,
                    std::rc::Rc::new(move |request, done| {
                        fetch_innertube_browse(&context, request, done);
                    }),
                    Box::new(move |answers| {
                        finish_feed(subscription_feed_document(answers, "videos", now_ms()));
                    }),
                );
                return;
            }
            // In the Tauri shell the CORS-free `innertube_fetch`
            // command answers; without a shell, the web POST is
            // the only local path, and a plain browser origin
            // cannot read youtube.com answers (CORS) without the
            // browser extension, which the error below names
            // instead of a bare network error. Either failure
            // still retries on the next backend in the plan.
            let shell_args = in_tauri_shell()
                .then(|| innertube_shell_args(&route, context))
                .flatten();
            let request = (!in_tauri_shell())
                .then(|| innertube_request_for_route(context, &route))
                .flatten();
            if shell_args.is_none() && request.is_none() {
                retry("the local API has no session for this route".to_owned());
                return;
            }
            // The watch document carries the configured bgutils
            // builds, so the SABR mint reads them off the
            // document like the rest of its mint data.
            let bgutils_urls = bgutils_urls_config(&snapshot, host_bgutils_urls().as_ref());
            let finish: Box<dyn FnOnce(Result<Value, String>)> =
                Box::new(move |result| {
                    match result.and_then(|raw| {
                        innertube_document_for_route(&route, &raw, bgutils_urls.as_ref())
                    }) {
                        Ok(doc) => promise::finish(&done, Ok(doc)),
                        Err(message) => retry(format!(
                            "Local API (Innertube) failed: {message}. \
                         On the web this needs the browser extension \
                         that lets the page read YouTube responses."
                        )),
                    }
                });
            match (shell_args, request) {
                (Some(args), _) => invoke_shell("innertube_fetch", args, finish),
                (None, Some(request)) => fetch_post_json(request, finish),
                (None, None) => unreachable!("checked above"),
            }
        }
        Backend::Invidious => {
            let Some(instance) = instance.clone() else {
                retry(
                    "No Invidious instance is configured. \
                     Set defaultInvidiousInstance in Settings."
                        .to_owned(),
                );
                return;
            };
            let retry = retry.clone();
            let done_finish = done.clone();
            let finish = Box::new(move |result: Result<Value, String>| match result {
                Ok(doc) => promise::finish(&done_finish, Ok(doc)),
                Err(message) => retry(message),
            });
            if matches!(route, Route::Home | Route::Subscriptions) {
                let channels: std::collections::HashMap<String, FeedChannel> =
                    subscription_channels(&snapshot, "videos")
                        .into_iter()
                        .filter(|channel| {
                            only_channels
                                .as_ref()
                                .is_none_or(|ids| ids.contains(&channel.id))
                        })
                        .map(|channel| (channel.id.clone(), channel))
                        .collect();
                // Yattee has no RSS feeds (`hasInvidiousRssFeeds`);
                // it keeps the API tab documents.
                if use_rss && snapshot.setting_str("backendPreference", "local") != "yattee" {
                    let items: Vec<(FeedChannel, (String, String))> = channels
                        .into_values()
                        .filter_map(|channel| {
                            rss_feed_url(Backend::Invidious, Some(&instance), &channel.id)
                                .map(|url| (channel.clone(), (channel.id.clone(), url)))
                        })
                        .collect();
                    let finish_feed = finish_feed.clone();
                    let rss_instance = instance.clone();
                    fetch_feed_answers(
                        items,
                        std::rc::Rc::new(move |(channel_id, url), done| {
                            fetch_rss_feed(channel_id, url, Some(rss_instance.clone()), done);
                        }),
                        Box::new(move |answers| {
                            finish_feed(subscription_feed_document(answers, "videos", now_ms()));
                        }),
                    );
                    return;
                }
                let items: Vec<(FeedChannel, String)> =
                    subscription_feed_urls(&instance, &snapshot, "videos")
                        .into_iter()
                        .filter_map(|(id, url)| channels.get(&id).cloned().map(|c| (c, url)))
                        .collect();
                let instance2 = instance.clone();
                let finish_feed = finish_feed.clone();
                fetch_feed_answers(
                    items,
                    std::rc::Rc::new(move |url, done| {
                        fetch_api_url(instance2.clone(), url, done);
                    }),
                    Box::new(move |answers| {
                        finish_feed(subscription_feed_document(answers, "videos", now_ms()));
                    }),
                );
                return;
            }
            // In Tauri allowlisted routes go through the shell
            // command; every route fetches the instance directly
            // on the plain web.
            let paths = invidious_shell_paths(&route);
            if !paths.is_empty() {
                if let Some(core) = tauri_core() {
                    let merge_route = route.clone();
                    tauri_invidious_all(
                        core,
                        instance,
                        paths,
                        Box::new(move |result| {
                            finish(
                                result.and_then(|docs| merge_route_documents(&merge_route, docs)),
                            );
                        }),
                    );
                    return;
                }
            }
            let urls = first_page_urls(&instance, &route);
            fetch_urls(
                urls,
                Box::new(move |result| {
                    finish(result.and_then(|docs| merge_route_documents(&route, docs)));
                }),
            );
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[allow(clippy::too_many_arguments)]
fn start_route_fetch(
    key: String,
    _route: Route,
    _instance: Option<String>,
    _plan: Vec<Backend>,
    _context: Option<InnertubeContext>,
    _snapshot: AppData,
    _trending_tab: String,
    cache: RouteFetchCache,
) {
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
fn load_more(
    cache: RouteFetchCache,
    route: Route,
    instance: String,
    plan: Vec<Backend>,
    context: Option<InnertubeContext>,
    sort_newest: bool,
) {
    let base = load_more_cache_key(&instance, &plan, &route, sort_newest);
    let mut attempt = None;
    cache.update(|cached| {
        if let Some((cached_key, FetchState::Ready(page))) = cached {
            if fetch_key_matches(cached_key, &base) {
                if let Some(next) = begin_load_more(page) {
                    attempt = Some((cached_key.clone(), next));
                }
            }
        }
    });
    let Some((key, next)) = attempt else {
        return;
    };
    // Local search pages by its Innertube continuation, never
    // by an Invidious page number (mixed plans included).
    if let (Route::Search { .. }, NextPage::Continuation(token)) = (&route, &next) {
        start_search_continuation(cache, key, route, next.clone(), token.clone(), context);
        return;
    }
    if instance.is_empty() {
        finish_load_more(
            cache,
            key,
            route,
            next,
            Err("No Invidious instance is configured.".to_owned()),
        );
        return;
    }
    let Some(url) = next_page_api_url(&instance, &route, &next, sort_newest) else {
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
    fetch_api_url(
        instance,
        url,
        Box::new(move |result| finish_load_more(cache, key, route, next, result)),
    );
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

#[cfg(target_arch = "wasm32")]
fn start_search_continuation(
    cache: RouteFetchCache,
    key: String,
    route: Route,
    next: NextPage,
    token: String,
    context: Option<InnertubeContext>,
) {
    let Some(context) = context else {
        finish_load_more(
            cache,
            key,
            route,
            next,
            Err("the local API has no session for this route".to_owned()),
        );
        return;
    };
    let Some(request) = innertube_search_request(&context, "", None, Some(&token)) else {
        finish_load_more(
            cache,
            key,
            route,
            next,
            Err("the local API has no session for this route".to_owned()),
        );
        return;
    };
    let finish: Box<dyn FnOnce(Result<Value, String>)> = Box::new(move |result| {
        finish_load_more(
            cache,
            key,
            route,
            next,
            result.and_then(|raw| innertube_search_document(&raw)),
        )
    });
    if in_tauri_shell() {
        invoke_shell(
            "innertube_fetch",
            json!({
                "endpoint": "search",
                "body": request.body,
                "apiKey": context.api_key,
            }),
            finish,
        );
    } else {
        fetch_post_json(request, finish);
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn start_search_continuation(
    cache: RouteFetchCache,
    key: String,
    route: Route,
    next: NextPage,
    _token: String,
    _context: Option<InnertubeContext>,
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
    sort_newest: bool,
) -> AnyView {
    let instance = invidious_instance(snapshot).unwrap_or_default();
    let plan = route_backend_plan(snapshot, &route);
    let context = innertube_context_from_settings(snapshot);
    // A local search continuation needs no instance; every
    // other next page does.
    let local_search = matches!(route, Route::Search { .. })
        && matches!(page.next, Some(NextPage::Continuation(_)));
    if instance.is_empty() && !local_search {
        return view! { <span></span> }.into_any();
    }
    let error = page.load_error.clone();
    let button = page.next.as_ref().map(|_| {
        let label = if page.loading_more {
            crate::i18n::tr("Global.Loading More", "Loading more")
        } else if matches!(&route, Route::Channel { tab: Some(tab), .. } if tab == "playlists") {
            crate::i18n::tr("User Playlists.Load More Playlists", "Load more playlists")
        } else if matches!(route, Route::Search { .. }) {
            crate::i18n::tr("Theme Discovery.Load More", "Load more")
        } else if matches!(route, Route::Watch { .. }) {
            crate::i18n::tr("Comments.Load More Comments", "Load more comments")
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
                on:click=move |_| {
                    load_more(
                        cache,
                        route.clone(),
                        instance.clone(),
                        plan.clone(),
                        context.clone(),
                        sort_newest,
                    )
                }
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
    /// promise, which the chain then waits on. Attaching the
    /// handlers can itself throw (a revoked proxy, a `then`
    /// that is not callable as a method): that lands in
    /// `on_err` too, so no caller waits forever on a callback
    /// that was never registered.
    pub fn then(
        promise: &JsValue,
        on_ok: Box<dyn FnOnce(JsValue) -> JsValue>,
        on_err: Box<dyn FnOnce(JsValue)>,
    ) {
        let Some(then) = function(promise, "then") else {
            on_err(JsValue::from_str("request did not return a promise"));
            return;
        };
        let on_err = share(on_err);
        let err_slot = on_err.clone();
        let ok = wasm_bindgen::closure::Closure::once_into_js(move |value: JsValue| on_ok(value));
        let err = wasm_bindgen::closure::Closure::once_into_js(move |value: JsValue| {
            finish(&err_slot, value);
            JsValue::UNDEFINED
        });
        if let Err(error) = then.call2(promise, &ok, &err) {
            finish(&on_err, error);
        }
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

/// Largest JSON body one fetch may hand its parser: the 8 MiB
/// response cap the shell and net crate already apply to JSON
/// answers (Innertube, Bilibili, SoundCloud resolve). Invidious
/// and SponsorBlock/DeArrow answers are paginated or
/// prefix-filtered and sit far under it; without it a hostile
/// or broken instance's body materializes whole (and is then
/// stringified again by `promise::to_json`) before any parser
/// cap can refuse it.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
const MAX_JSON_BODY_BYTES: usize = 8 * 1024 * 1024;

/// Largest RSS body one fetch may hand its parser: the shell's
/// `MAX_FEED_BODY_BYTES` for the same feed, so the plain-web
/// fetch refuses exactly what the shell path refuses. A real
/// channel feed carries about 15 entries.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
const MAX_RSS_BODY_BYTES: usize = 2 * 1024 * 1024;

/// GETs `url` and reads the body (`json` or `text`) as a stream
/// capped at `cap` bytes (see [`read_capped_body`]), handing
/// back the HTTP status and the raw body value. A body over
/// the cap is refused whole with an error naming the cap,
/// never truncated: a cut JSON document or feed would parse
/// as a different, silently wrong answer. Error statuses are
/// still read, as before: Invidious and SponsorBlock report
/// their errors in the body.
#[cfg(target_arch = "wasm32")]
type BodyDone = Box<dyn FnOnce(Result<(i64, wasm_bindgen::JsValue), String>)>;

#[cfg(target_arch = "wasm32")]
fn fetch_body(
    url: String,
    method: &'static str,
    cap: usize,
    timeout_ms: Option<u32>,
    done: BodyDone,
) {
    fetch_body_with_headers(
        url,
        method,
        cap,
        timeout_ms,
        Vec::new(),
        Box::new(move |result| done(result.map(|(status, body, _)| (status, body)))),
    );
}

/// [`fetch_body`] with request headers (a conditional RSS
/// refresh's `If-None-Match`/`If-Modified-Since`), also handing
/// back the response's `ETag`/`Last-Modified` validators when
/// it sent them, lowercased names, for the feed cache.
#[cfg(target_arch = "wasm32")]
type HeadedBodyDone =
    Box<dyn FnOnce(Result<(i64, wasm_bindgen::JsValue, Vec<(String, String)>), String>)>;

#[cfg(target_arch = "wasm32")]
fn fetch_body_with_headers(
    url: String,
    method: &'static str,
    cap: usize,
    timeout_ms: Option<u32>,
    headers: Vec<(String, String)>,
    done: HeadedBodyDone,
) {
    use leptos::web_sys::js_sys::{Object, Reflect};
    use wasm_bindgen::JsValue;
    let done = promise::share(done);
    let Some(window) = leptos::web_sys::window() else {
        promise::finish(&done, Err("no browser window".to_owned()));
        return;
    };
    let window: JsValue = window.into();
    // `AbortSignal.timeout` where the browser has it (the
    // JavaScript `fetchWithTimeout`); older WebViews without it
    // simply fetch without a deadline instead of failing.
    let signal = timeout_ms.and_then(|ms| {
        let abort_signal = promise::get(&window, "AbortSignal")?;
        promise::call(
            &abort_signal,
            "timeout",
            &[JsValue::from_f64(f64::from(ms))],
        )
        .ok()
    });
    let init = if signal.is_some() || !headers.is_empty() {
        let init = Object::new();
        if let Some(signal) = signal {
            let _ = Reflect::set(&init, &JsValue::from_str("signal"), &signal);
        }
        if !headers.is_empty() {
            let header_object = Object::new();
            for (name, value) in &headers {
                let _ = Reflect::set(
                    &header_object,
                    &JsValue::from_str(name),
                    &JsValue::from_str(value),
                );
            }
            let _ = Reflect::set(
                &init,
                &JsValue::from_str("headers"),
                &JsValue::from(header_object),
            );
        }
        Some(JsValue::from(init))
    } else {
        None
    };
    let fetch_args: Vec<JsValue> = match init {
        Some(init) => vec![JsValue::from_str(&url), init],
        None => vec![JsValue::from_str(&url)],
    };
    let fetch_promise = match promise::call(&window, "fetch", &fetch_args) {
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
            // The validators a conditional refresh caches; a
            // response without readable headers simply has none.
            let mut validators = Vec::new();
            if let Some(response_headers) = promise::get(&response, "headers") {
                for name in ["etag", "last-modified"] {
                    if let Ok(value) =
                        promise::call(&response_headers, "get", &[JsValue::from_str(name)])
                    {
                        if let Some(value) = value.as_string() {
                            validators.push((name.to_owned(), value));
                        }
                    }
                }
            }
            let done_body = done_ok.clone();
            read_capped_body(
                response,
                status,
                cap,
                Box::new(move |result| {
                    promise::finish(
                        &done_body,
                        result.and_then(|text| {
                            body_value(method, &text)
                                .map(|body| (status, body, validators))
                                .map_err(|message| {
                                    format!("HTTP {status} without a readable body: {message}")
                                })
                        }),
                    );
                }),
            );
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
    // A deadline, so a slow or unreachable instance surfaces as a
    // visible error with retry instead of Loading forever.
    fetch_json_timeout(url, 15_000, done);
}

/// [`fetch_json`] with an `AbortSignal.timeout` deadline;
/// `timeout_ms` of 0 means no deadline.
#[cfg(target_arch = "wasm32")]
fn fetch_json_timeout(url: String, timeout_ms: u32, done: promise::Done) {
    fetch_body(
        url,
        "json",
        MAX_JSON_BODY_BYTES,
        (timeout_ms > 0).then_some(timeout_ms),
        Box::new(move |result| {
            done(result.and_then(|(status, json)| {
                promise::to_json(&json).and_then(|doc| {
                    if (200..300).contains(&status) || document_error(&doc).is_some() {
                        Ok(doc)
                    } else {
                        Err(format!("Invidious instance answered HTTP {status}"))
                    }
                })
            }));
        }),
    );
}

/// POSTs one Innertube request spec as JSON and reads the JSON
/// answer as a stream capped at [`MAX_JSON_BODY_BYTES`] (the
/// shell's 8 MiB Innertube cap; see [`read_capped_body`]),
/// credentials omitted like `localApiFetch`'s web branch
/// (the browser extension only lets credential-free requests
/// read YouTube's responses, and YouTube cookies stay out). A
/// non-OK status still parses the body: Innertube reports its
/// `{error}` there, which the document folder turns into the
/// message; a body over the cap is refused whole instead,
/// never truncated into a silently wrong document. Without
/// the extension a plain web origin is stopped
/// by CORS before any of this, which the caller names.
#[cfg(target_arch = "wasm32")]
fn fetch_post_json(request: crate::data::InnertubeRequest, done: promise::Done) {
    use leptos::web_sys::js_sys::{Object, Reflect};
    use wasm_bindgen::JsValue;
    let done = promise::share(done);
    let fail = |done: &promise::SharedDone<Result<Value, String>>, message: String| {
        promise::finish(done, Err(message));
    };
    let Some(window) = leptos::web_sys::window() else {
        fail(&done, "no browser window".to_owned());
        return;
    };
    let window: JsValue = window.into();
    let headers = Object::new();
    for (name, value) in &request.headers {
        if Reflect::set(
            &headers,
            &JsValue::from_str(name),
            &JsValue::from_str(value),
        )
        .is_err()
        {
            fail(&done, format!("could not set the {name} header"));
            return;
        }
    }
    let init = Object::new();
    for (name, value) in [
        ("method", JsValue::from_str("POST")),
        ("headers", JsValue::from(headers)),
        ("body", JsValue::from_str(&request.body.to_string())),
        ("credentials", JsValue::from_str("omit")),
    ] {
        if Reflect::set(&init, &JsValue::from_str(name), &value).is_err() {
            fail(&done, "could not build the fetch options".to_owned());
            return;
        }
    }
    // The Odysee proxy's preflight answer carries no
    // Access-Control-Allow-Origin, so on the plain web its
    // anonymous JSON-RPC POSTs go through the same-origin relay
    // (`odysee_relay_url`); the shell posts directly.
    let url = if in_tauri_shell() {
        request.url.clone()
    } else {
        odysee_relay_url(&request.url).unwrap_or_else(|| request.url.clone())
    };
    let fetch_promise = match promise::call(
        &window,
        "fetch",
        &[JsValue::from_str(&url), JsValue::from(init)],
    ) {
        Ok(promise) => promise,
        Err(message) => {
            fail(&done, message);
            return;
        }
    };
    let odysee_relay = url.starts_with("/odysee-api/");
    let done_ok = done.clone();
    promise::then(
        &fetch_promise,
        Box::new(move |response| {
            let status = promise::get(&response, "status")
                .and_then(|status| status.as_f64())
                .unwrap_or(0.0) as i64;
            let done_body = done_ok.clone();
            read_capped_body(
                response,
                status,
                MAX_JSON_BODY_BYTES,
                Box::new(move |result| {
                    promise::finish(
                        &done_body,
                        result.and_then(|text| {
                            body_value("json", &text)
                                .map_err(|message| {
                                    // A static host's HTML 404 means
                                    // no relay is deployed here, not
                                    // an Odysee answer.
                                    if odysee_relay && status == 404 {
                                        "Odysee is not reachable from this web \
                                         deployment: its same-origin relay is \
                                         not deployed here."
                                            .to_owned()
                                    } else {
                                        format!("HTTP {status} without a readable body: {message}")
                                    }
                                })
                                .and_then(|body| {
                                    promise::to_json(&body).and_then(|doc| {
                                        if (200..300).contains(&status)
                                            || document_error(&doc).is_some()
                                        {
                                            Ok(doc)
                                        } else {
                                            Err(format!("Innertube answered HTTP {status}"))
                                        }
                                    })
                                })
                        }),
                    );
                }),
            );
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

/// Whether `chunk_len` more body bytes fit under `cap` on top of
/// the `have` bytes already read. Saturating, so a `have` past
/// the cap (never stored, but cheap to be safe) fits nothing.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
fn body_chunk_fits(have: usize, chunk_len: usize, cap: usize) -> bool {
    chunk_len <= cap.saturating_sub(have)
}

/// A body already materialized by the no-stream `text()`
/// fallback, refused whole when it is over `cap` instead of
/// truncated, with the same error the streamed read gives.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
fn capped_text_body(text: String, cap: usize) -> Result<String, String> {
    if text.len() <= cap {
        Ok(text)
    } else {
        Err(format!("response body exceeds {cap} bytes"))
    }
}

/// Cancels a response body stream or its reader, swallowing the
/// cancel promise's rejection so it never surfaces as an
/// unhandled rejection for a body nobody will read.
#[cfg(target_arch = "wasm32")]
fn cancel_body_stream(stream: &wasm_bindgen::JsValue) {
    if let Ok(cancelled) = promise::call(stream, "cancel", &[]) {
        promise::then(
            &cancelled,
            Box::new(|_| wasm_bindgen::JsValue::UNDEFINED),
            Box::new(|_| {}),
        );
    }
}

/// One capped body as the raw value `fetch_body`'s callers
/// read: the parsed JSON value for `json` (what
/// `response.json()` handed back, parse failure included), the
/// text itself otherwise.
#[cfg(target_arch = "wasm32")]
fn body_value(method: &str, text: &str) -> Result<wasm_bindgen::JsValue, String> {
    if method == "json" {
        leptos::web_sys::js_sys::JSON::parse(text).map_err(|error| promise::error_text(&error))
    } else {
        Ok(wasm_bindgen::JsValue::from_str(text))
    }
}

/// Reads one response body as a stream capped at `cap` bytes
/// and hands back its text: the reader is cancelled and the
/// body refused whole past the cap, so a body far larger than
/// any parser accepts -- absent or lying `Content-Length`
/// included -- never materializes whole in the tab before the
/// parser can refuse it. A WebView without a readable body
/// stream falls back to `response.text()` with the same cap
/// checked on the result ([`capped_text_body`]). `status` only
/// names the fallback's unreadable-body error, as the
/// `text()`/`json()` rejection did before.
#[cfg(target_arch = "wasm32")]
fn read_capped_body(
    response: wasm_bindgen::JsValue,
    status: i64,
    cap: usize,
    done: Box<dyn FnOnce(Result<String, String>)>,
) {
    use std::cell::RefCell;
    use std::rc::Rc;
    use wasm_bindgen::JsValue;

    let done = promise::share(done);
    let reader = promise::get(&response, "body")
        .and_then(|body| promise::call(&body, "getReader", &[]).ok());
    let Some(reader) = reader else {
        match promise::call(&response, "text", &[]) {
            Ok(body_promise) => {
                let done_body = done.clone();
                promise::then(
                    &body_promise,
                    Box::new(move |body| {
                        promise::finish(
                            &done_body,
                            body.as_string()
                                .ok_or_else(|| "response was not text".to_owned())
                                .and_then(|text| capped_text_body(text, cap)),
                        );
                        JsValue::UNDEFINED
                    }),
                    Box::new(move |error| {
                        promise::finish(
                            &done,
                            Err(format!(
                                "HTTP {status} without a readable body: {}",
                                promise::error_text(&error)
                            )),
                        );
                    }),
                );
            }
            Err(message) => promise::finish(&done, Err(message)),
        }
        return;
    };
    read_capped_chunk(reader, Rc::new(RefCell::new(Vec::new())), cap, done);
}

/// GETs one URL as text (locale YAML); a non-OK status is an error,
/// so a missing locale file never parses as messages. The body is
/// read as a stream capped at [`crate::i18n::MAX_LOCALE_YAML_BYTES`]
/// (the parser's own cap) and the reader is cancelled past it, so
/// a body far larger than any catalog -- absent or lying
/// `Content-Length` included -- never materializes whole in the
/// tab before the parser can refuse it. A WebView without a
/// readable body stream falls back to `response.text()` with the
/// same cap checked on the result.
#[cfg(target_arch = "wasm32")]
fn fetch_text(url: String, done: Box<dyn FnOnce(Result<String, String>)>) {
    use wasm_bindgen::JsValue;

    const CAP: usize = crate::i18n::MAX_LOCALE_YAML_BYTES;
    let done = promise::share(done);
    let Some(window) = leptos::web_sys::window().map(JsValue::from) else {
        promise::finish(&done, Err("no browser window".to_owned()));
        return;
    };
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
            if !(200..300).contains(&status) {
                // Best effort: stop the download we will not read.
                if let Some(body) = promise::get(&response, "body") {
                    cancel_body_stream(&body);
                }
                promise::finish(&done_ok, Err(format!("HTTP {status}")));
                return JsValue::UNDEFINED;
            }
            let done_body = done_ok.clone();
            read_capped_body(
                response,
                status,
                CAP,
                Box::new(move |result| promise::finish(&done_body, result)),
            );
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

/// One `reader.read()` step of [`read_capped_body`]'s capped
/// stream: appends the chunk when it fits under the cap,
/// cancels the reader and errors when it does not, and
/// decodes the whole body as UTF-8 (lossy, like
/// `response.text()` on a UTF-8 body; the locale parser
/// strips a BOM) once the stream ends.
#[cfg(target_arch = "wasm32")]
fn read_capped_chunk(
    reader: wasm_bindgen::JsValue,
    bytes: std::rc::Rc<std::cell::RefCell<Vec<u8>>>,
    cap: usize,
    done: promise::SharedDone<Result<String, String>>,
) {
    use leptos::web_sys::js_sys::Uint8Array;
    use wasm_bindgen::{JsCast, JsValue};

    let read_promise = match promise::call(&reader, "read", &[]) {
        Ok(promise) => promise,
        Err(message) => {
            promise::finish(&done, Err(message));
            return;
        }
    };
    let done_ok = done.clone();
    promise::then(
        &read_promise,
        Box::new(move |chunk| {
            if promise::get(&chunk, "done")
                .and_then(|done| done.as_bool())
                .unwrap_or(false)
            {
                let text = String::from_utf8_lossy(&bytes.borrow()).into_owned();
                promise::finish(&done_ok, Ok(text));
                return JsValue::UNDEFINED;
            }
            let value =
                promise::get(&chunk, "value").and_then(|value| value.dyn_into::<Uint8Array>().ok());
            let Some(value) = value else {
                cancel_body_stream(&reader);
                promise::finish(&done_ok, Err("response body was not bytes".to_owned()));
                return JsValue::UNDEFINED;
            };
            // The length is checked before the chunk is copied
            // into Rust memory, so an oversized chunk is refused
            // without allocating for it here.
            if !body_chunk_fits(bytes.borrow().len(), value.length() as usize, cap) {
                cancel_body_stream(&reader);
                promise::finish(&done_ok, Err(format!("response body exceeds {cap} bytes")));
                return JsValue::UNDEFINED;
            }
            bytes.borrow_mut().extend_from_slice(&value.to_vec());
            read_capped_chunk(reader, bytes, cap, done_ok);
            JsValue::UNDEFINED
        }),
        Box::new(move |error| {
            promise::finish(
                &done,
                Err(format!(
                    "could not read the response body: {}",
                    promise::error_text(&error)
                )),
            );
        }),
    );
}

/// One channel's RSS feed, conditional on the persisted feed
/// cache: stored validators go out as `If-None-Match`/
/// `If-Modified-Since`, a 304 serves the cached rows, and a
/// fresh body replaces the cached rows and validators. In the
/// Tauri shell the shell's `rss_refresh_feed` command makes
/// the conditional request outside the webview's CORS limits
/// (`instance` is the Invidious instance an instance feed must
/// sit under, `None` for YouTube's feed) and its reply folds
/// through [`rss_shell_outcome`]; on the plain web the
/// conditional fetch below does the same through
/// [`rss_feed_outcome`]. A shell failure (its HTTP status,
/// parse, or network line) is the channel's error as it
/// stands, never a silent web retry that would mask it and
/// hit CORS anyway. Any failure keeps the cache as it was, so
/// the backend retry and the next refresh still see it.
#[cfg(target_arch = "wasm32")]
fn fetch_rss_feed(
    channel_id: String,
    url: String,
    instance: Option<String>,
    done: Box<dyn FnOnce(Result<Value, String>)>,
) {
    // The persisted feed cache is the validator store: the
    // entry for this feed URL, fetch time included.
    let cached = crate::persist::feed_cache()
        .into_iter()
        .find(|entry| entry.id == rss_cache_id(&url))
        .map(FeedCache::from_persist_entry);
    if in_tauri_shell() {
        let args = rss_shell_args(&url, instance.as_deref(), &channel_id, cached.as_ref());
        invoke_shell(
            "rss_refresh_feed",
            args,
            Box::new(move |result| {
                done(result.and_then(|reply| {
                    let (doc, entry) = rss_shell_outcome(&reply, &url, cached.as_ref())?;
                    store_rss_feed_cache(entry);
                    Ok(doc)
                }));
            }),
        );
        return;
    }
    let headers = rss_conditional_headers(cached.as_ref());
    fetch_body_with_headers(
        url.clone(),
        "text",
        MAX_RSS_BODY_BYTES,
        None,
        headers,
        Box::new(move |result| {
            done(result.and_then(|(status, body, response_headers)| {
                // A 304 body is empty by definition; a 2xx body
                // that is not text parses as no feed and errors.
                // The outcome folds the response validators
                // into the cache entry, which the save effect
                // persists when the route fetch settles.
                let body = body.as_string().unwrap_or_default();
                let (doc, entry) = rss_feed_outcome(
                    status,
                    &response_headers,
                    &body,
                    &channel_id,
                    &url,
                    cached.as_ref(),
                )?;
                store_rss_feed_cache(entry);
                Ok(doc)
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
/// `query` argument, the live tab is `streams`, and hashtag uses
/// its page-numbered endpoint. Empty for routes that need no fetch.
#[cfg(any(target_arch = "wasm32", test))]
fn invidious_shell_paths(route: &Route) -> Vec<(String, Option<String>)> {
    match route {
        Route::Popular => vec![("popular".to_owned(), None)],
        Route::Search { query } => vec![("search".to_owned(), Some(query.clone()))],
        Route::Watch { id } => vec![(format!("videos/{id}"), None)],
        Route::Playlist { id } => vec![(format!("playlists/{id}"), None)],
        Route::Hashtag { tag } => vec![(format!("hashtag/{}?page=1", tag.to_lowercase()), None)],
        Route::Channel { id, tab } => {
            let channel = format!("channels/{id}");
            let tab_endpoint = match tab.as_deref() {
                Some("videos") => Some("videos"),
                Some("shorts") => Some("shorts"),
                Some("live") => Some("streams"),
                Some("playlists") => Some("playlists"),
                Some("community") => Some("community"),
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

/// Move keyboard focus to the main region (skip link target).
fn focus_main_content() {
    #[cfg(target_arch = "wasm32")]
    {
        use wasm_bindgen::JsValue;
        if let Some(element) = leptos::web_sys::window()
            .map(JsValue::from)
            .and_then(|window| promise::get(&window, "document"))
            .and_then(|document| {
                promise::call(
                    &document,
                    "getElementById",
                    &[JsValue::from_str("main-content")],
                )
                .ok()
            })
        {
            let _ = promise::call(&element, "focus", &[]);
        }
    }
}

/// Resolved locale code plus the YAML URLs to fetch for it:
/// `en-US.yaml` first, then the base-language file when the
/// fallback chain has an active one (`es` for `es-AR`), then the
/// chosen locale's file when it is not English. Resolution runs
/// against the active-locale codes baked into
/// [`crate::i18n::ACTIVE_LOCALES`], so `id-ID` loads `id.yaml`
/// and unknown/`system` codes load plain English.
/// Browser/OS preferred languages (`navigator.languages`), most
/// preferred first; empty off wasm.
fn system_locale_candidates() -> Vec<String> {
    #[cfg(target_arch = "wasm32")]
    {
        use leptos::web_sys::js_sys::Reflect;
        use wasm_bindgen::JsValue;
        let Some(window) = leptos::web_sys::window() else {
            return Vec::new();
        };
        let Ok(languages) = Reflect::get(&window, &JsValue::from_str("navigator"))
            .and_then(|nav| Reflect::get(&nav, &JsValue::from_str("languages")))
        else {
            return Vec::new();
        };
        let length = Reflect::get(&languages, &JsValue::from_str("length"))
            .ok()
            .and_then(|n| n.as_f64())
            .unwrap_or(0.0) as usize;
        (0..length.min(8))
            .filter_map(|i| {
                Reflect::get(&languages, &JsValue::from_f64(i as f64))
                    .ok()
                    .and_then(|v| v.as_string())
            })
            .collect()
    }
    #[cfg(not(target_arch = "wasm32"))]
    Vec::new()
}

/// YAML files to fetch for one resolved locale: English always,
/// then the base-language and chosen human catalogs, then the
/// AI-completion catalogs (`static/locales/ai/`) when the setting
/// is on and a catalog exists for that code.
#[derive(Debug, PartialEq, Eq)]
struct LocaleYamlUrls {
    resolved: String,
    english: String,
    base: Option<String>,
    chosen: Option<String>,
    ai_base: Option<String>,
    ai_chosen: Option<String>,
}

fn locale_yaml_urls(code: &str, ai_completions: bool) -> LocaleYamlUrls {
    use crate::i18n::locale_load::{
        fallback_chain, locale_file_name, resolve_locale_code, resolve_system_locale,
    };
    let available: Vec<String> = crate::i18n::ACTIVE_LOCALES
        .iter()
        .map(|code| (*code).to_owned())
        .collect();
    // The default setting is `system`: follow the OS/browser
    // languages instead of always landing on English.
    let resolved = if code.trim().is_empty() || code.trim().eq_ignore_ascii_case("system") {
        resolve_system_locale(&system_locale_candidates(), &available)
    } else {
        resolve_locale_code(code, &available)
    };
    let human = |code: &str| format!("static/locales/{}", locale_file_name(code));
    let ai = |code: &str| {
        (ai_completions && crate::i18n::AI_LOCALES.contains(&code))
            .then(|| format!("static/locales/ai/{}", locale_file_name(code)))
    };
    let mut urls = LocaleYamlUrls {
        english: human(crate::i18n::DEFAULT_LOCALE),
        base: None,
        chosen: None,
        ai_base: None,
        ai_chosen: None,
        resolved,
    };
    if urls.resolved != crate::i18n::DEFAULT_LOCALE {
        if let Some(base) = fallback_chain(&urls.resolved).into_iter().next() {
            if base != crate::i18n::DEFAULT_LOCALE && available.contains(&base) {
                urls.ai_base = ai(&base);
                urls.base = Some(human(&base));
            }
        }
        urls.ai_chosen = ai(&urls.resolved);
        urls.chosen = Some(human(&urls.resolved));
    }
    urls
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

/// The `useAITranslationCompletions` setting. It defaults to on
/// (`src/settingsDefaults.js`), and a profile that never stored it
/// still gets the AI catalogs; only an explicit `false` turns
/// them off.
fn ai_completions_enabled(data: &AppData) -> bool {
    !matches!(
        data.settings.get("useAITranslationCompletions"),
        Some(Value::Bool(false))
    )
}

/// Built-in table for a code, English when the code has none;
/// renders while the real YAML loads and after a failed fetch.
fn builtin_locale(code: &str) -> crate::i18n::Locale {
    crate::i18n::Locale::builtin(code).unwrap_or_else(|| {
        crate::i18n::Locale::builtin(crate::i18n::DEFAULT_LOCALE).expect("en builtin")
    })
}

/// Fetches the real locale YAML in the background and swaps it in
/// with [`crate::i18n::set_locale`], recording the request key in
/// `requested` so a fetch that finishes after the user picked
/// another locale (or toggled AI completions) is dropped. The
/// key carries a generation that increases every round, so
/// switching `id` -> `es` -> `id` cannot let the slow first `id`
/// fetch overwrite the newer one. A failed chosen/AI fetch still
/// applies what arrived; a failed English fetch applies built-in
/// `en-US`. Never blocks the first paint.
#[cfg(target_arch = "wasm32")]
fn load_locale_yaml(
    code: String,
    ai_completions: bool,
    requested: RwSignal<Option<String>>,
    generation: RwSignal<u64>,
) {
    use crate::i18n::locale_load::{
        locale_after_fetch_composed, locale_fetch_is_current, locale_request_key,
    };
    let urls = locale_yaml_urls(&code, ai_completions);
    let round = generation.get_untracked().wrapping_add(1);
    generation.set(round);
    let request_key = locale_request_key(&urls.resolved, ai_completions, round);
    requested.set(Some(request_key.clone()));
    // Promise callbacks run outside the reactive owner tree, so
    // capture it here for `set_locale`'s context lookup.
    let owner = Owner::current();
    let slots = [
        urls.english,
        urls.base.unwrap_or_default(),
        urls.chosen.unwrap_or_default(),
        urls.ai_base.unwrap_or_default(),
        urls.ai_chosen.unwrap_or_default(),
    ];
    fetch_locale_texts(
        slots.to_vec(),
        Box::new(move |texts| {
            if !locale_fetch_is_current(requested.get_untracked().as_deref(), &request_key) {
                return;
            }
            let [english, base, chosen, ai_base, ai_chosen] = texts
                .try_into()
                .unwrap_or_else(|_| [None, None, None, None, None]);
            let locale = locale_after_fetch_composed(
                &urls.resolved,
                english.as_deref(),
                base.as_deref(),
                chosen.as_deref(),
                ai_base.as_deref(),
                ai_chosen.as_deref(),
            );
            apply_locale_document(&locale.code);
            match &owner {
                Some(owner) => owner.with(|| crate::i18n::set_locale(locale)),
                None => crate::i18n::set_locale(locale),
            };
        }),
    );
}

/// Fetches every non-empty URL as text in parallel; an empty
/// slot or a failed fetch yields `None` in its place, and the
/// results keep slot order however the fetches settle.
#[cfg(target_arch = "wasm32")]
fn fetch_locale_texts(urls: Vec<String>, done: Box<dyn FnOnce(Vec<Option<String>>)>) {
    use std::cell::RefCell;
    use std::rc::Rc;
    struct Pending {
        texts: Vec<Option<String>>,
        remaining: usize,
        done: Option<Box<dyn FnOnce(Vec<Option<String>>)>>,
    }
    let remaining = urls.iter().filter(|url| !url.is_empty()).count();
    if remaining == 0 {
        done(vec![None; urls.len()]);
        return;
    }
    let pending = Rc::new(RefCell::new(Pending {
        texts: vec![None; urls.len()],
        remaining,
        done: Some(done),
    }));
    for (index, url) in urls.into_iter().enumerate() {
        if url.is_empty() {
            continue;
        }
        let pending = pending.clone();
        fetch_text(
            url,
            Box::new(move |result| {
                let finished = {
                    let mut pending = pending.borrow_mut();
                    pending.texts[index] = result.ok();
                    pending.remaining -= 1;
                    (pending.remaining == 0)
                        .then(|| (std::mem::take(&mut pending.texts), pending.done.take()))
                };
                if let Some((texts, Some(done))) = finished {
                    done(texts);
                }
            }),
        );
    }
}

/// One local channel-playlist row's card props: id and title to open
/// it, plus the author, thumbnail, and video count the row carries
/// (Invidious names a thumbnail string, Innertube a thumbnail list),
/// like a video card shows its author and thumbnail. `None` without
/// a playlist id, which no card can open.
type ChannelPlaylistCard = (String, String, String, Option<String>, Option<i64>);

fn channel_playlist_card(item: &Value) -> Option<ChannelPlaylistCard> {
    let text = |key: &str| {
        item.get(key)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .trim()
            .to_owned()
    };
    let id = text("playlistId");
    if id.is_empty() {
        return None;
    }
    let title = {
        let title = text("title");
        if title.is_empty() {
            id.clone()
        } else {
            title
        }
    };
    let thumbnail = match item.get("playlistThumbnail") {
        Some(Value::String(url)) => Some(url.trim().to_owned()),
        Some(Value::Array(thumbs)) => thumbs
            .iter()
            .rev()
            .find_map(|thumb| thumb.get("url").and_then(Value::as_str))
            .map(|url| url.trim().to_owned()),
        _ => None,
    }
    .filter(|url| url.starts_with("https://") || url.starts_with("http://"));
    let count = item.get("videoCount").and_then(|count| {
        count
            .as_i64()
            .or_else(|| count.as_str().and_then(|text| text.trim().parse().ok()))
    });
    Some((
        id,
        title,
        text("author"),
        thumbnail,
        count.filter(|n| *n >= 0),
    ))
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
        Some("playlists" | "releases" | "shows" | "podcasts" | "courses") => {
            if items.is_empty() {
                return view! { <p class="empty">"No playlists"</p> }.into_any();
            }
            view! {
                <ul class="channel-playlists">
                    {items
                        .into_iter()
                        .filter_map(|item| {
                            let (id, title, author, thumbnail, count) =
                                channel_playlist_card(&item)?;
                            let meta = [
                                (!author.is_empty()).then_some(author),
                                count.map(|count| {
                                    crate::i18n::tr_count(
                                        "Global.Counts.Video Count",
                                        "{count} videos",
                                        count,
                                        &count.to_string(),
                                    )
                                }),
                            ]
                            .into_iter()
                            .flatten()
                            .collect::<Vec<_>>()
                            .join(" \u{b7} ");
                            Some(view! {
                                <li>
                                    <button
                                        class="search-result"
                                        data-kind="playlist"
                                        on:click=move |_| {
                                            go.run(Route::Playlist { id: id.clone() });
                                        }
                                    >
                                        {thumbnail.map(|src| view! {
                                            <img
                                                class="thumbnailImage"
                                                src=src
                                                alt=""
                                                loading="lazy"
                                                decoding="async"
                                            />
                                        })}
                                        <span class="result-title">{title}</span>
                                        {(!meta.is_empty()).then(|| view! {
                                            <span class="result-subtitle">{meta}</span>
                                        })}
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

/// Newest history entries the web build keeps. The desktop store
/// is unbounded, but this history lives in `localStorage` next to
/// settings and subscriptions, so the oldest entries fall off.
const HISTORY_CAP: usize = 1_000;

/// Records a watch in history, newest first, like Watch.vue's
/// `addToHistory` gated on the `rememberHistory` setting (default
/// on, `src/settingsDefaults.js`). Rewatching moves the entry to
/// the front instead of duplicating it and keeps its watched mark.
/// Returns whether anything changed: the watch screen renders from
/// the same signal it would update, so an unchanged re-render
/// (same video, same metadata, moments later) must not write, or
/// rendering would retrigger itself forever.
fn record_watch_history(data: &mut AppData, info: &WatchInfo, now_ms: i64) -> bool {
    if info.video_id.is_empty() || !data.setting_bool("rememberHistory", true) {
        return false;
    }
    if let Some(existing) = data
        .history
        .iter()
        .find(|entry| entry.video_id == info.video_id)
    {
        let same_metadata = existing.title == info.title
            && existing.author == info.author
            && existing.author_id == info.author_id;
        if same_metadata && (0..60_000).contains(&(now_ms - existing.time_watched_ms)) {
            return false;
        }
    }
    let was_watched = data
        .history
        .iter()
        .find(|entry| entry.video_id == info.video_id)
        .is_some_and(|entry| entry.is_watched);
    data.history.retain(|entry| entry.video_id != info.video_id);
    data.history.insert(
        0,
        HistoryEntry {
            video_id: info.video_id.clone(),
            title: info.title.clone(),
            author: info.author.clone(),
            author_id: info.author_id.clone(),
            time_watched_ms: now_ms,
            is_watched: was_watched,
        },
    );
    data.history.truncate(HISTORY_CAP);
    true
}

/// The newest issued sequence per shell-action kind. Replies
/// can land out of order (a tray toggle flipped twice fast),
/// so only the newest issued action of a kind may move the
/// banner; per kind, so a tray reply still cannot hide or
/// clear a sync deletion outcome (or the reverse).
type ShellActionSeqs = Vec<(&'static str, u64)>;

/// Issues the next sequence for `kind` and returns it for the
/// reply to carry back.
fn shell_action_next_seq(seqs: &mut ShellActionSeqs, kind: &'static str) -> u64 {
    match seqs.iter_mut().find(|(held, _)| *held == kind) {
        Some((_, seq)) => {
            *seq += 1;
            *seq
        }
        None => {
            seqs.push((kind, 1));
            1
        }
    }
}

/// The newest sequence issued for `kind`, 0 when none was.
fn shell_action_latest_seq(seqs: &ShellActionSeqs, kind: &'static str) -> u64 {
    seqs.iter()
        .find(|(held, _)| *held == kind)
        .map_or(0, |(_, seq)| *seq)
}

/// The shell-action banner kind after one reply: a failure
/// raises its own kind, a success clears only its own, so a
/// tray setting landing never hides a lost sync deletion
/// choice (or the reverse). A reply older than the newest
/// issued action of its kind (`seq` below `latest_seq`)
/// changes nothing: its outcome was already superseded, so
/// a slow failure must not banner over a later success, nor
/// a slow success clear a later failure's banner.
fn shell_action_failed_after(
    current: Option<&'static str>,
    kind: &'static str,
    success: bool,
    seq: u64,
    latest_seq: u64,
) -> Option<&'static str> {
    if seq < latest_seq {
        return current;
    }
    match (success, current) {
        (true, Some(current)) if current == kind => None,
        (true, current) => current,
        (false, _) => Some(kind),
    }
}

#[allow(clippy::too_many_arguments)]
fn render_destination(
    destination: Destination,
    data: RwSignal<AppData>,
    navigate: Callback<Destination>,
    fetch_cache: RouteFetchCache,
    comments_cache: RouteFetchCache,
    comments_sort_newest: RwSignal<bool>,
    comment_replies_cache: CommentRepliesCache,
    sponsor_cache: SponsorCache,
    live_chat_cache: LiveChatCache,
    attestation_cache: AttestationCache,
    channel_search_cache: ChannelSearchCache,
    invidious_instances: RwSignal<InvidiousInstancesState>,
    applied_theme: RwSignal<Option<ThemeChange>>,
    pairing_state: RwSignal<PairingState>,
    sync_deletion: RwSignal<Option<SyncDeletionPrompt>>,
    trending_tab: RwSignal<String>,
    incognito: bool,
    persist_enabled: bool,
    persist_status: RwSignal<Option<crate::persist::SaveOutcome>>,
    shell_action_failed: RwSignal<Option<&'static str>>,
    shell_action_seqs: RwSignal<ShellActionSeqs>,
) -> AnyView {
    // Notes and played seconds from the video just left merge
    // before the snapshot, so this screen already sees them.
    let watch_video_id = match &destination {
        Destination::Route(Route::Watch { id }) => Some(id.as_str()),
        _ => None,
    };
    merge_pending_watch(data, watch_video_id);
    if watch_video_id.is_none() {
        QUEUE_OPENED.with(|slot| *slot.borrow_mut() = (String::new(), false));
    }
    let snapshot = data.get();
    let go = Callback::new(move |route: Route| navigate.run(Destination::Route(route)));
    match destination {
        Destination::About => view! {
            <About info=AboutInfo {
                version: env!("OPENTUBEX_VERSION").to_owned(),
                ..Default::default()
            }/>
        }
        .into_any(),
        Destination::Downloads => {
            let downloads = downloads_from_data(&snapshot);
            let notice = RwSignal::new(String::new());
            let rows = downloads.clone();
            let on_action = Callback::new(move |(id, action): (i64, String)| {
                match action.as_str() {
                    // Playing a finished download is just its watch
                    // page; the file itself stays the shell's.
                    "play" => match rows
                        .iter()
                        .find(|download| download.id == id)
                        .map(|download| download.video_id.clone())
                        .filter(|video_id| !video_id.is_empty())
                    {
                        Some(video_id) => go.run(Route::Watch { id: video_id }),
                        None => notice.set("This download has no video to open.".to_owned()),
                    },
                    "clear" => {
                        let mut changed = false;
                        data.update(|data| {
                            changed = apply_download_list_action(data, id, "clear");
                        });
                        notice.set(if changed {
                            "Removed from the list.".to_owned()
                        } else {
                            "That download is no longer in the list.".to_owned()
                        });
                    }
                    "move-earlier" | "move-later" => {
                        if !in_tauri_shell() {
                            let mut changed = false;
                            data.update(|data| {
                                changed = apply_download_list_action(data, id, &action);
                            });
                            notice.set(if changed {
                                "Queue order updated.".to_owned()
                            } else {
                                "That download cannot move further.".to_owned()
                            });
                        } else if let Some((command, args)) =
                            download_shell_command(&action, id)
                        {
                            let action = action.clone();
                            notice.set("Asking the shell…".to_owned());
                            invoke_shell(
                                command,
                                args,
                                Box::new(move |reply| match reply {
                                    Ok(Value::Bool(true)) => {
                                        let mut changed = false;
                                        data.update(|data| {
                                            changed =
                                                apply_download_list_action(data, id, &action);
                                        });
                                        notice.set(if changed {
                                            "Queue order updated.".to_owned()
                                        } else {
                                            "Queue order updated in the shell.".to_owned()
                                        });
                                    }
                                    Ok(Value::Bool(false)) => notice.set(
                                        "That download cannot move further in the shell queue."
                                            .to_owned(),
                                    ),
                                    Ok(_) => notice
                                        .set("The shell did not confirm the move.".to_owned()),
                                    Err(message) => notice.set(message),
                                }),
                            );
                        } else {
                            notice.set("That download cannot move further.".to_owned());
                        }
                    }
                    // Add to queue is a watch-queue write, not a
                    // shell command: the download's playable
                    // files join the `watchQueue` carrier.
                    "queue" => {
                        let queue_item_id = unique_local_id("queue", now_ms());
                        let mut result = Err(String::new());
                        data.update(|data| {
                            result = queue_download(data, id, &queue_item_id);
                        });
                        notice.set(match result {
                            Ok(_) => crate::i18n::tr(
                                "Video.Added to Queue",
                                "Video added to queue",
                            ),
                            Err(message) => message,
                        });
                    }
                    "retry" => start_download_retry(data, notice, id),
                    _ => match download_shell_command(&action, id) {
                        Some((command, args)) => {
                            notice.set("Asking the shell…".to_owned());
                            invoke_shell(
                                command,
                                args,
                                Box::new(move |reply| match reply {
                                    // The ytdlp_download_* controls reply
                                    // whether a running download matched.
                                    Ok(Value::Bool(false)) => notice.set(
                                        "The shell has no running download with \
                                         that id."
                                            .to_owned(),
                                    ),
                                    Ok(Value::Bool(true)) => {
                                        let status = match action.as_str() {
                                            "pause" => "paused",
                                            "resume" => "downloading",
                                            _ => "cancelled",
                                        };
                                        data.update(|data| {
                                            apply_download_list_action(data, id, status);
                                        });
                                        notice.set("Done.".to_owned());
                                    }
                                    // A non-bool reply confirmed
                                    // nothing; do not write the
                                    // carrier status or claim
                                    // Done, like the move reply.
                                    Ok(_) => notice
                                        .set("The shell did not confirm the action.".to_owned()),
                                    Err(message) => notice.set(message),
                                }),
                            );
                        }
                        // Log/open/remove-file are intercepted in
                        // the downloads row.
                        None => {
                            notice.set(format!("\"{action}\" is not available in this shell yet."))
                        }
                    },
                }
            });
            let bulk_rows = downloads.clone();
            let on_bulk = Callback::new(move |action: String| match action.as_str() {
                "clear-failed" => {
                    let mut changed = false;
                    data.update(|data| {
                        changed = apply_download_list_action(data, 0, "clear-failed");
                    });
                    notice.set(if changed {
                        "Cleared failed, canceled, skipped, and missing \
                             downloads."
                            .to_owned()
                    } else {
                        "Nothing to clear.".to_owned()
                    });
                }
                "pause-all" | "resume-all" => {
                    let targets = download_bulk_targets(&bulk_rows, &action);
                    run_download_bulk(data, notice, &action, targets);
                }
                "retry-all" => {
                    let targets = download_bulk_targets(&bulk_rows, &action);
                    if targets.is_empty() {
                        notice.set("Nothing to retry.".to_owned());
                    } else {
                        notice.set(format!("Retrying {} downloads…", targets.len()));
                        for id in targets {
                            start_download_retry(data, notice, id);
                        }
                    }
                }
                _ => {
                    notice.set(format!("\"{action}\" is not available in this shell yet."));
                }
            });
            view! {
                <div>
                    {move || {
                        let notice = notice.get();
                        (!notice.is_empty())
                            .then(|| view! { <p role="status">{notice}</p> })
                    }}
                    <Downloads
                        downloads=downloads
                        now_ms=now_ms()
                        on_bulk=on_bulk
                        on_action=on_action
                    />
                </div>
            }
            .into_any()
        }
        Destination::Platform(platform) => platform_view(platform, data, navigate),
        Destination::PlatformMenu => platform_menu_view(navigate),
        Destination::Unknown(hash) => view! {
            <section class="unsupported">
                <h2>"Unsupported page"</h2>
                <p role="status">{format!("No screen matches {hash} yet.")}</p>
            </section>
        }
        .into_any(),
        Destination::Route(route) => match route {
            Route::Default | Route::Home => {
                let carrier = feed_videos(&snapshot, "homeVideos");
                let (videos, status) = if carrier.is_empty() {
                    feed_state(route_fetch(fetch_cache, &Route::Home, &snapshot))
                } else {
                    (carrier, FeedStatus::Ready)
                };
                // Enable/hide write the same settings Home.vue
                // writes. Refresh drops the supplied carriers
                // and clears the fetch cache, so the feed (and
                // the recommendations ranked from it) reloads
                // from the backend plan with its loading and
                // error states showing.
                let recommendations = home_recommendations(&snapshot, &videos, &status);
                let watch_queue = watch_queue_view(data, &snapshot, go);
                view! {
                    <div>
                    {watch_queue}
                    <Home
                        videos=videos
                        status=status
                        on_retry=Some(Callback::new(move |()| fetch_cache.set(None)))
                        recommendations=recommendations
                        on_refresh_recommendations=Callback::new(move |()| {
                            fetch_cache.set(None);
                            data.update(|data| {
                                data.settings.remove("homeRecommendationVideos");
                                data.settings.remove("homeVideos");
                            });
                        })
                        on_enable_recommendations=Callback::new(move |()| {
                            data.update(|data| {
                                data.settings
                                    .insert("enableHomeRecommendations".into(), json!(true));
                            });
                        })
                        on_hide_recommendations=Callback::new(move |()| {
                            data.update(|data| {
                                let layout = home_section_layout_with_visibility(
                                    data,
                                    "recommendations",
                                    false,
                                );
                                data.settings.insert("homeSectionLayout".into(), layout);
                            });
                        })
                    />
                    </div>
                }
                .into_any()
            }
            Route::Subscriptions => {
                let carrier = feed_videos(&snapshot, "subscriptionVideos");
                let has_subscriptions = !snapshot.subscriptions().is_empty();
                if !carrier.is_empty() {
                    view! {
                        <Subscriptions
                            videos=carrier
                            now_ms=now_ms()
                            utc_offset_minutes=utc_offset_minutes() as i32
                            has_subscriptions=has_subscriptions
                        />
                    }
                    .into_any()
                } else {
                    let (videos, status) =
                        feed_state(route_fetch(fetch_cache, &Route::Subscriptions, &snapshot));
                    view! {
                        <Subscriptions
                            videos=videos
                            status=status
                            on_retry=Some(Callback::new(move |()| fetch_cache.set(None)))
                            now_ms=now_ms()
                            utc_offset_minutes=utc_offset_minutes() as i32
                            has_subscriptions=has_subscriptions
                        />
                    }
                    .into_any()
                }
            }
            Route::SubscribedChannels => {
                view! { <SubscribedChannels channels=snapshot.subscriptions()/> }.into_any()
            }
            Route::Trending => {
                let tab = normalize_trending_tab(&trending_tab.get()).to_owned();
                let on_tab = Callback::new(move |next: String| {
                    trending_tab.set(normalize_trending_tab(&next).to_owned());
                });
                // The carrier holds one category only, the
                // default; any other tab fetches its own.
                let carrier = feed_videos(&snapshot, "trendingVideos");
                if tab == "gaming" && !carrier.is_empty() {
                    view! { <Trending videos=carrier tab=tab on_tab=on_tab/> }.into_any()
                } else {
                    let (videos, status) = feed_state(route_fetch_tab(
                        fetch_cache,
                        &Route::Trending,
                        &snapshot,
                        Some(&tab),
                    ));
                    view! {
                        <Trending videos=videos status=status tab=tab on_tab=on_tab on_retry=Some(Callback::new(move |()| fetch_cache.set(None)))/>
                    }
                    .into_any()
                }
            }
            Route::Popular => {
                let carrier = feed_videos(&snapshot, "popularVideos");
                if !carrier.is_empty() {
                    view! { <Popular videos=carrier/> }.into_any()
                } else {
                    let (videos, status) =
                        feed_state(route_fetch(fetch_cache, &Route::Popular, &snapshot));
                    view! { <Popular videos=videos status=status on_retry=Some(Callback::new(move |()| fetch_cache.set(None)))/> }.into_any()
                }
            }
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
                    today=date_key((now_ms() + utc_offset_minutes() * 60_000).div_euclid(86_400_000))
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
                    invidious_instances=invidious_instances
                    on_load_invidious_instances=Callback::new(move |()| {
                        load_invidious_instances(invidious_instances);
                    })
                    on_change=Callback::new(move |(key, value): (String, Value)| {
                        // Tray preferences also write through the
                        // shell, which applies them at once; on
                        // the plain web there is no tray, so the
                        // forward is skipped, not faked.
                        if in_tauri_shell() {
                            if let Some((command, args)) = tray_shell_command(&key, &value) {
                                // The setting still saves locally
                                // below, so a refused shell write
                                // would leave the toggle showing a
                                // tray state the shell never took;
                                // banner it instead of dropping
                                // the reply.
                                let shell_action_failed = shell_action_failed;
                                let mut seq = 0;
                                shell_action_seqs.update(|seqs| {
                                    seq = shell_action_next_seq(seqs, "tray-setting");
                                });
                                invoke_shell(
                                    command,
                                    args,
                                    Box::new(move |reply| {
                                        if reply.is_err() {
                                            log_shell_failure(command);
                                        }
                                        let latest_seq = shell_action_latest_seq(
                                            &shell_action_seqs.get_untracked(),
                                            "tray-setting",
                                        );
                                        shell_action_failed.update(|current| {
                                            *current = shell_action_failed_after(
                                                *current,
                                                "tray-setting",
                                                reply.is_ok(),
                                                seq,
                                                latest_seq,
                                            );
                                        });
                                    }),
                                );
                            }
                        }
                        data.update(|data| {
                            data.settings.insert(key, value);
                        });
                    })
                    on_theme_change=Callback::new(move |_change: ThemeChange| {
                        // Persistence already landed through
                        // `on_change`; repaint from the stored
                        // settings so system light/dark picks
                        // resolve against the whole set.
                        apply_theme(&data.get_untracked());
                    })
                    applied_theme=applied_theme
                    on_pairing=Callback::new(move |action: PairingAction| {
                        start_pairing(action, data, pairing_state);
                    })
                    pairing_state=pairing_state
                    sync_deletion=sync_deletion
                    on_sync_deletion=Callback::new(move |choice: SyncDeletionChoice| {
                        // The merge stays with the shell, which
                        // records the decision; on the plain web
                        // no prompt is ever raised, so this only
                        // fires in the shell that raised it.
                        // Settings already cleared the prompt
                        // before this callback, so a refused
                        // resolve would lose the choice with no
                        // trace; banner it instead.
                        if in_tauri_shell() {
                            let shell_action_failed = shell_action_failed;
                            let mut seq = 0;
                            shell_action_seqs.update(|seqs| {
                                seq = shell_action_next_seq(seqs, "sync-deletion");
                            });
                            invoke_shell(
                                "sync_deletion_resolve",
                                json!({ "choice": sync_deletion_choice_name(choice) }),
                                Box::new(move |reply| {
                                    if reply.is_err() {
                                        log_shell_failure("sync_deletion_resolve");
                                    }
                                    let latest_seq = shell_action_latest_seq(
                                        &shell_action_seqs.get_untracked(),
                                        "sync-deletion",
                                    );
                                    shell_action_failed.update(|current| {
                                        *current = shell_action_failed_after(
                                            *current,
                                            "sync-deletion",
                                            reply.is_ok(),
                                            seq,
                                            latest_seq,
                                        );
                                    });
                                }),
                            );
                        }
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
                    FetchState::Error(message) => view! {
                        <div>
                            {error_note(&message)}
                            {retry_view(fetch_cache)}
                        </div>
                    }
                    .into_any(),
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
                                        SearchKind::Hashtag => {
                                            Route::Hashtag { tag: item.id }
                                        }
                                    });
                                },
                            )
                        />
                        {load_more_view(fetch_cache, route.clone(), &snapshot, &page, false)}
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
                        // Only tabs this shell fetches.
                        let supported = [
                            "home",
                            "videos",
                            "shorts",
                            "live",
                            "playlists",
                            "releases",
                            "shows",
                            "podcasts",
                            "courses",
                            "community",
                            "search",
                            "about",
                        ];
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
                        if !tabs.iter().any(|tab| tab == "search") {
                            tabs.push("search".to_owned());
                        }
                        if !tabs.iter().any(|tab| tab == "about") {
                            tabs.push("about".to_owned());
                        }
                        let community = tab.as_deref() == Some("community");
                        let searching = tab.as_deref() == Some("search");
                        let content = if community {
                            let posts = community_page_from_value(
                                &json!({ "tabItems": page.items.clone() }),
                            )
                            .posts;
                            let status = match &page.load_error {
                                Some(message) => FeedStatus::Error(message.clone()),
                                None if page.loading_more => FeedStatus::Loading,
                                None => FeedStatus::Ready,
                            };
                            let instance = invidious_instance(&snapshot);
                            let plan = route_backend_plan(&snapshot, &route);
                            let retry_plan = plan.clone();
                            let fetch_route = route.clone();
                            let retry_route = route.clone();
                            let retry_instance = instance.clone();
                            view! {
                                <ChannelCommunity
                                    posts=posts
                                    status=status
                                    has_more=page.next.is_some()
                                    on_open=Callback::new(move |post_id: String| {
                                        go.run(Route::Post { id: post_id });
                                    })
                                    on_fetch_more=Callback::new(move |()| {
                                        if let Some(instance) = instance.clone() {
                                            load_more(
                                                fetch_cache,
                                                fetch_route.clone(),
                                                instance,
                                                plan.clone(),
                                                None,
                                                false,
                                            );
                                        }
                                    })
                                    on_retry=Callback::new(move |()| {
                                        if let Some(instance) = retry_instance.clone() {
                                            load_more(
                                                fetch_cache,
                                                retry_route.clone(),
                                                instance,
                                                retry_plan.clone(),
                                                None,
                                                false,
                                            );
                                        }
                                    })
                                />
                            }
                            .into_any()
                        } else if searching {
                            let instance = invidious_instance(&snapshot);
                            let cached = channel_search_cache.get().filter(|(key, query, _)| {
                                fetch_key_matches(
                                    key,
                                    &channel_search_key(
                                        instance.as_deref().unwrap_or_default(),
                                        &id,
                                        query,
                                    ),
                                )
                            });
                            let (query, results, loading, error, has_more) = match &cached {
                                Some((_, query, FetchState::Loading)) => {
                                    (query.clone(), Vec::new(), true, None, false)
                                }
                                Some((_, query, FetchState::Error(message))) => (
                                    query.clone(),
                                    Vec::new(),
                                    false,
                                    Some(message.clone()),
                                    false,
                                ),
                                Some((_, query, FetchState::Ready(search_page))) => (
                                    query.clone(),
                                    channel_search_results_from_value(&Value::Array(
                                        search_page.items.clone(),
                                    )),
                                    search_page.loading_more,
                                    search_page.load_error.clone(),
                                    search_page.next.is_some(),
                                ),
                                None => (String::new(), Vec::new(), false, None, false),
                            };
                            let search_channel = id.clone();
                            let search_instance = instance.clone();
                            let more_channel = id.clone();
                            let more_instance = instance.clone();
                            let retry_channel = id.clone();
                            let retry_instance = instance.clone();
                            let retry_query = query.clone();
                            let retry_has_more = has_more;
                            view! {
                                <ChannelSearchPanel
                                    query=query
                                    results=results
                                    loading=loading
                                    error=error
                                    on_search=Callback::new(move |query: String| {
                                        run_channel_search(
                                            channel_search_cache,
                                            search_channel.clone(),
                                            search_instance.clone(),
                                            query,
                                        );
                                    })
                                    on_load_more=has_more.then(|| {
                                        Callback::new(move |()| {
                                            load_more_channel_search(
                                                channel_search_cache,
                                                more_channel.clone(),
                                                more_instance.clone(),
                                            );
                                        })
                                    })
                                    on_open=Callback::new(
                                        move |row: ChannelSearchResult| {
                                            go.run(if row.kind == "playlists" {
                                                Route::Playlist { id: row.id }
                                            } else {
                                                Route::Watch { id: row.id }
                                            });
                                        },
                                    )
                                    on_retry=Callback::new(move |()| {
                                        if retry_has_more {
                                            load_more_channel_search(
                                                channel_search_cache,
                                                retry_channel.clone(),
                                                retry_instance.clone(),
                                            );
                                        } else {
                                            run_channel_search(
                                                channel_search_cache,
                                                retry_channel.clone(),
                                                retry_instance.clone(),
                                                retry_query.clone(),
                                            );
                                        }
                                    })
                                />
                            }
                            .into_any()
                        } else {
                            channel_tab_content(doc, &page.items, tab.as_deref(), go)
                        };
                        (
                            info,
                            tabs,
                            content,
                            // Community and channel search carry
                            // their own fetch-more button and retry.
                            if community || searching {
                                view! { <span></span> }.into_any()
                            } else {
                                load_more_view(fetch_cache, route.clone(), &snapshot, page, false)
                            },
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
                        view! {
                            <div>
                                {error_note(message)}
                                {retry_view(fetch_cache)}
                            </div>
                        }
                        .into_any(),
                        view! { <span></span> }.into_any(),
                    ),
                };
                let channel_id = id.clone();
                let subscribe_record = json!({
                    "id": info.id,
                    "name": info.name,
                    "handle": info.handle,
                    "thumbnail": info.thumbnail_url,
                });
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
                                        let mut record = subscribe_record.clone();
                                        record["id"] = json!(channel_id);
                                        data.add_subscription(record);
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
                    FetchState::Error(message) => view! {
                        <div>
                            {error_note(&message)}
                            {retry_view(fetch_cache)}
                        </div>
                    }
                    .into_any(),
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
                                {load_more_view(fetch_cache, route.clone(), &snapshot, &page, false)}
                            </div>
                        }
                        .into_any()
                    }
                }
            }
            Route::Watch { id } => {
                let route = Route::Watch { id: id.clone() };
                let sponsor = sponsor_fetch(sponsor_cache, &id, &snapshot);
                match route_fetch(fetch_cache, &route, &snapshot) {
                    FetchState::Loading => view! {
                        <div>
                            {loading_note("video")}
                            <WatchShell
                                info=WatchInfo {
                                    video_id: id,
                                    segments: sponsor.segments.clone(),
                                    sponsor_skip_policy: Some(sponsor.policy.clone()),
                                    correction: sponsor.correction.clone(),
                                    ..Default::default()
                                }
                                queue=Vec::new()
                                on_player_bridge=player_bridge_callback()
                            />
                        </div>
                    }
                    .into_any(),
                    FetchState::Error(message) => view! {
                        <div>
                            {error_note(&message)}
                            {retry_view(fetch_cache)}
                        </div>
                    }
                    .into_any(),
                    FetchState::Ready(page) => {
                        let mut info = WatchInfo::from_value(&page.doc);
                        // Embedded SponsorBlock/DeArrow data is
                        // instance-controlled: keep it only with
                        // the matching setting on. The fetched
                        // sponsor data merged below is already
                        // settings-gated.
                        info.gate_embedded_sponsor(
                            snapshot.setting_bool("useSponsorBlock", false),
                            snapshot.setting_bool("useDeArrowTitles", false)
                                || snapshot.setting_bool("useDeArrowThumbnails", false),
                        );
                        if info.video_id.is_empty() {
                            info.video_id = id.clone();
                        }
                        // An Invidious document carries no dashUrl:
                        // the manifest is the instance's own, like
                        // `createInvidiousDashManifest` in the
                        // JavaScript web build, proxied when
                        // `proxyVideos` is on (the web default).
                        // A relative hlsUrl resolves against the
                        // instance for the same reason.
                        if let Some(instance) = invidious_instance(&snapshot) {
                            info.resolve_downloads(&instance);
                            info.resolve_captions(&instance);
                            // Plain web cannot read direct googlevideo
                            // segments cross-origin, so the instance
                            // relay is mandatory there whatever an old
                            // stored proxyVideos value says.
                            let proxy_videos =
                                !in_tauri_shell() || snapshot.setting_bool("proxyVideos", true);
                            info.manifest_src = match info.manifest_src.take() {
                                Some(src) => {
                                    Some(resolve_manifest_src(&instance, &src, proxy_videos))
                                }
                                None if info.playback_doc.is_none()
                                    && !info.formats.is_empty()
                                    && snapshot.setting_str("backendPreference", "local")
                                        != "yattee" =>
                                {
                                    invidious_manifest_src(&instance, &info.video_id, proxy_videos)
                                }
                                None => None,
                            };
                        }
                        if info.correction.is_none() {
                            info.correction = sponsor.correction.clone();
                        }
                        if info.segments.is_empty() {
                            info.segments = sponsor.segments.clone();
                        }
                        info.sponsor_skip_policy = Some(sponsor.policy.clone());
                        info.hide_chapters = snapshot.setting_bool("hideChapters", false);
                        // Community chapters only now, with the
                        // document Ready: its own chapters, live
                        // state, and length gate the fetch, and
                        // the merge re-checks them.
                        let fetched_chapters =
                            sponsor_chapters_fetch(sponsor_cache, &id, &snapshot, &info);
                        info.apply_fetched_chapters(fetched_chapters);
                        // Watching records history (persisted by
                        // the save effect). Probe a clone first so
                        // a no-op re-render never touches the
                        // signal it renders from.
                        let mut probe = snapshot.clone();
                        if !incognito && record_watch_history(&mut probe, &info, now_ms()) {
                            data.set(probe);
                        }
                        // Queued videos are the Up Next queue
                        // while any wait (Watch.js
                        // `nextQueuedVideo`): they show in the
                        // queue panel and autoplay through
                        // after `ended` whatever the
                        // recommended-autoplay setting says,
                        // because the viewer chose them.
                        // Nothing queued keeps the recommended
                        // rows and the setting as they were.
                        let queued = watch_queue_for_watch(data, &snapshot, &id);
                        let queue: Vec<VideoRow> = if queued.is_empty() {
                            page.doc
                                .get("recommendedVideos")
                                .and_then(Value::as_array)
                                .map(|videos| {
                                    videos.iter().take(50).map(VideoRow::from_value).collect()
                                })
                                .unwrap_or_default()
                        } else {
                            queued.iter().map(|(_, row)| row.clone()).collect()
                        };
                        let hide_comments = snapshot.setting_bool("hideComments", false);
                        let sort_newest = comments_sort_newest.get();
                        let comments = if hide_comments {
                            ().into_any()
                        } else {
                            let sort_toggle = view! {
                                <div class="chip-row" role="group" aria-label=crate::i18n::tr(
                                    "Comments.Comments",
                                    "Comments",
                                )>
                                    <button
                                        type="button"
                                        class:selectedTab=move || !comments_sort_newest.get()
                                        aria-pressed=move || {
                                            (!comments_sort_newest.get()).to_string()
                                        }
                                        on:click=move |_| comments_sort_newest.set(false)
                                    >
                                        {crate::i18n::tr("Comments.Top comments", "Top comments")}
                                    </button>
                                    <button
                                        type="button"
                                        class:selectedTab=move || comments_sort_newest.get()
                                        aria-pressed=move || {
                                            comments_sort_newest.get().to_string()
                                        }
                                        on:click=move |_| comments_sort_newest.set(true)
                                    >
                                        {crate::i18n::tr("Comments.Newest first", "Newest First")}
                                    </button>
                                </div>
                            };
                            let body = match comments_fetch(
                                comments_cache,
                                &id,
                                &snapshot,
                                sort_newest,
                            ) {
                            FetchState::Loading => loading_note("comments").into_any(),
                            FetchState::Error(message) => view! {
                                <div>
                                    {error_note(&message)}
                                    {retry_view(comments_cache)}
                                </div>
                            }
                            .into_any(),
                            FetchState::Ready(comments) => {
                                let posts: Vec<PostInfo> =
                                    comments.items.iter().map(PostInfo::from_value).collect();
                                let empty = posts.is_empty();
                                view! {
                                    <div class="watch-comments">
                                        {if empty {
                                            view! {
                                                <p class="empty">
                                                    {crate::i18n::tr(
                                                        "Comments.There are no comments available for this video",
                                                        "There are no comments available for this video",
                                                    )}
                                                </p>
                                            }
                                            .into_any()
                                        } else {
                                            view! {
                                                <div>
                                                    {posts
                                                        .into_iter()
                                                        .map(|post| {
                                                            let replies = comment_replies_view(
                                                                comment_replies_cache,
                                                                invidious_instance(&snapshot)
                                                                    .unwrap_or_default(),
                                                                id.clone(),
                                                                &post,
                                                            );
                                                            view! {
                                                                <div class="comment-thread">
                                                                    <Post post=post hide_comments=true/>
                                                                    {replies}
                                                                </div>
                                                            }
                                                        })
                                                        .collect_view()}
                                                </div>
                                            }
                                            .into_any()
                                        }}
                                        {load_more_view(
                                            comments_cache,
                                            route.clone(),
                                            &snapshot,
                                            &comments,
                                            sort_newest,
                                        )}
                                    </div>
                                }
                                .into_any()
                            }
                            };
                            view! {
                                <div>
                                    {sort_toggle}
                                    {body}
                                </div>
                            }
                            .into_any()
                        };
                        let cast_states = RwSignal::new(cast_states_from_data(&snapshot));
                        let cast_error = RwSignal::new(String::new());
                        // Hold the shell power-save blocker while
                        // a cast session is live; released on
                        // stop, disconnect, and unmount.
                        watch_cast_power_save(cast_states, cast_error);
                        // Session ids of running Google Cast/FCast
                        // casts by protocol id, for their stop
                        // command; DLNA's slot needs none.
                        let cast_ids = RwSignal::new(Vec::<(String, String)>::new());
                        // Media state of the remote cast the
                        // controls drive, by protocol id; DLNA
                        // has no shell control command, so it
                        // never lands here.
                        let cast_media = RwSignal::new(None::<(String, CastMediaState)>);
                        let cast_control_busy = RwSignal::new(false);
                        let cast_doc = page.doc.clone();
                        let cast_title = info.title.clone();
                        // DLNA runs through the shell's
                        // `cast_discover`/`cast_start`/`cast_stop`;
                        // Google Cast and FCast discover in the
                        // picker and run through
                        // `remote_cast_start`/`remote_cast_stop`.
                        // Choosing the active device again stops it.
                        let on_cast_choose =
                            Callback::new(move |(protocol, value): (String, String)| {
                                let set_state =
                                    |protocol: &str, update: &dyn Fn(&mut CastProtocolState)| {
                                        cast_states.update(|states| {
                                            if let Some(state) = states
                                                .iter_mut()
                                                .find(|state| state.protocol.id() == protocol)
                                            {
                                                update(state);
                                            }
                                        });
                                    };
                                let active = cast_states.with_untracked(|states| {
                                    states.iter().any(|state| {
                                        state.protocol.id() == protocol
                                            && state.casting
                                            && state.options.iter().any(|option| {
                                                option.active && option.value == value
                                            })
                                    })
                                });
                                if protocol != "dlna" {
                                    // Remote refresh is the picker's
                                    // own discovery; it never reports
                                    // here, and a stray one is not a
                                    // device choice.
                                    if value == "refresh" {
                                        return;
                                    }
                                    if active {
                                        let cast_id = cast_ids.with_untracked(|ids| {
                                            ids.iter()
                                                .find(|(id_protocol, _)| id_protocol == &protocol)
                                                .map(|(_, id)| id.clone())
                                        });
                                        let Some(cast_id) = cast_id else {
                                            cast_error
                                                .set("Cast session is unavailable.".to_owned());
                                            return;
                                        };
                                        set_state(&protocol, &|state| state.busy = true);
                                        invoke_shell(
                                            "remote_cast_stop",
                                            json!({
                                                "protocol": protocol.clone(),
                                                "castId": cast_id,
                                            }),
                                            Box::new(move |reply| {
                                                let stopped = remote_cast_reply(reply);
                                                if stopped.is_ok() {
                                                    clear_remote_cast_session(
                                                        cast_states,
                                                        cast_ids,
                                                        cast_media,
                                                        &protocol,
                                                    );
                                                } else {
                                                    cast_states.update(|states| {
                                                        if let Some(state) =
                                                            states.iter_mut().find(|state| {
                                                                state.protocol.id() == protocol
                                                            })
                                                        {
                                                            state.busy = false;
                                                        }
                                                    });
                                                }
                                                cast_error.set(match stopped {
                                                    Ok(_) => String::new(),
                                                    Err(message) => message,
                                                });
                                            }),
                                        );
                                        return;
                                    }
                                    let Some(media_url) = cast_media_url(&cast_doc) else {
                                        cast_error.set(
                                            "No complete MP4 stream to cast for \
                                             this video."
                                                .to_owned(),
                                        );
                                        return;
                                    };
                                    let Some(args) = remote_cast_start_args(
                                        &protocol,
                                        &value,
                                        &media_url,
                                        &cast_title,
                                    ) else {
                                        cast_error.set(format!(
                                            "{protocol} casting is not available in \
                                             this shell yet."
                                        ));
                                        return;
                                    };
                                    set_state(&protocol, &|state| state.busy = true);
                                    cast_error.set(String::new());
                                    invoke_shell(
                                        "remote_cast_start",
                                        args,
                                        Box::new(move |reply| {
                                            let started =
                                                remote_cast_reply(reply).and_then(|cast_id| {
                                                    cast_id.ok_or_else(|| {
                                                        "Cast session is unavailable.".to_owned()
                                                    })
                                                });
                                            cast_states.update(|states| {
                                                if let Some(state) = states
                                                    .iter_mut()
                                                    .find(|state| state.protocol.id() == protocol)
                                                {
                                                    state.busy = false;
                                                    if started.is_ok() {
                                                        state.casting = true;
                                                        // The picker merges
                                                        // its discovered rows
                                                        // over these, keeping
                                                        // this one active so
                                                        // it can stop the
                                                        // session.
                                                        state.options = vec![CastOption {
                                                            label: value.clone(),
                                                            value: value.clone(),
                                                            disabled: false,
                                                            active: true,
                                                            divider: false,
                                                        }];
                                                    }
                                                }
                                            });
                                            match started {
                                                Ok(cast_id) => {
                                                    cast_ids.update(|ids| {
                                                        ids.retain(|(id_protocol, _)| {
                                                            id_protocol != &protocol
                                                        });
                                                        ids.push((
                                                            protocol.clone(),
                                                            cast_id.clone(),
                                                        ));
                                                    });
                                                    cast_error.set(String::new());
                                                    // Fill the media
                                                    // controls once;
                                                    // refresh is the
                                                    // user's from there.
                                                    request_cast_media(
                                                        "remote_cast_status",
                                                        json!({
                                                            "protocol": protocol.clone(),
                                                            "castId": cast_id,
                                                        }),
                                                        protocol.clone(),
                                                        cast_states,
                                                        cast_ids,
                                                        cast_media,
                                                        cast_error,
                                                        cast_control_busy,
                                                    );
                                                }
                                                Err(message) => cast_error.set(message),
                                            }
                                        }),
                                    );
                                    return;
                                }
                                if value == "refresh" {
                                    set_state("dlna", &|state| state.loading = true);
                                    cast_error.set(String::new());
                                    invoke_shell(
                                        "cast_discover",
                                        json!({}),
                                        Box::new(move |reply| {
                                            let options = match &reply {
                                                Ok(reply) => cast_options_from_discover(reply),
                                                Err(_) => Vec::new(),
                                            };
                                            let empty = options.is_empty();
                                            cast_states.update(|states| {
                                                if let Some(state) = states
                                                    .iter_mut()
                                                    .find(|state| state.protocol.id() == "dlna")
                                                {
                                                    state.loading = false;
                                                    if reply.is_ok() {
                                                        state.options = options;
                                                    }
                                                }
                                            });
                                            cast_error.set(match reply {
                                                Ok(_) if empty => {
                                                    "No DLNA devices found.".to_owned()
                                                }
                                                Ok(_) => String::new(),
                                                Err(message) => message,
                                            });
                                        }),
                                    );
                                    return;
                                }
                                if active {
                                    invoke_shell(
                                        "cast_stop",
                                        json!({}),
                                        Box::new(move |reply| match reply {
                                            Ok(_) => {
                                                cast_states.update(|states| {
                                                    if let Some(state) = states
                                                        .iter_mut()
                                                        .find(|state| state.protocol.id() == "dlna")
                                                    {
                                                        state.casting = false;
                                                        state.busy = false;
                                                        for option in &mut state.options {
                                                            option.active = false;
                                                        }
                                                    }
                                                });
                                                cast_error.set(String::new());
                                            }
                                            Err(message) => cast_error.set(message),
                                        }),
                                    );
                                    return;
                                }
                                let Some(media_url) = cast_media_url(&cast_doc) else {
                                    cast_error.set(
                                        "No complete MP4 stream to cast for \
                                         this video."
                                            .to_owned(),
                                    );
                                    return;
                                };
                                set_state("dlna", &|state| state.busy = true);
                                cast_error.set(String::new());
                                invoke_shell(
                                    "cast_start",
                                    json!({
                                        "deviceId": value.clone(),
                                        "mediaUrl": media_url,
                                        "title": cast_title.clone(),
                                    }),
                                    Box::new(move |reply| {
                                        cast_states.update(|states| {
                                            if let Some(state) = states
                                                .iter_mut()
                                                .find(|state| state.protocol.id() == "dlna")
                                            {
                                                state.busy = false;
                                                if reply.is_ok() {
                                                    state.casting = true;
                                                    for option in &mut state.options {
                                                        option.active = option.value == value;
                                                    }
                                                }
                                            }
                                        });
                                        cast_error.set(match reply {
                                            Ok(_) => String::new(),
                                            Err(message) => message,
                                        });
                                    }),
                                );
                            });
                        // The session the media controls drive:
                        // protocol from the shown state, session
                        // id from the registry.
                        let active_cast_session = move || -> Option<(String, String)> {
                            let protocol = cast_media.with_untracked(|media| {
                                media.as_ref().map(|(protocol, _)| protocol.clone())
                            })?;
                            cast_ids.with_untracked(|ids| {
                                ids.iter()
                                    .find(|(id_protocol, _)| id_protocol == &protocol)
                                    .map(|(_, id)| (protocol.clone(), id.clone()))
                            })
                        };
                        let on_cast_control =
                            Callback::new(move |(action, value): (String, Option<Value>)| {
                                if cast_control_busy.get_untracked() {
                                    return;
                                }
                                let Some((protocol, cast_id)) = active_cast_session() else {
                                    cast_error.set("Cast session is unavailable.".to_owned());
                                    return;
                                };
                                let Some(args) =
                                    cast_control_args(&protocol, &cast_id, &action, value)
                                else {
                                    cast_error.set(format!(
                                        "Cast control \"{action}\" is not available \
                                         for {protocol}."
                                    ));
                                    return;
                                };
                                request_cast_media(
                                    "remote_cast_control",
                                    args,
                                    protocol,
                                    cast_states,
                                    cast_ids,
                                    cast_media,
                                    cast_error,
                                    cast_control_busy,
                                );
                            });
                        let on_cast_refresh = Callback::new(move |()| {
                            if cast_control_busy.get_untracked() {
                                return;
                            }
                            let Some((protocol, cast_id)) = active_cast_session() else {
                                cast_error.set("Cast session is unavailable.".to_owned());
                                return;
                            };
                            request_cast_media(
                                "remote_cast_status",
                                json!({
                                    "protocol": protocol.clone(),
                                    "castId": cast_id,
                                }),
                                protocol,
                                cast_states,
                                cast_ids,
                                cast_media,
                                cast_error,
                                cast_control_busy,
                            );
                        });
                        let mut autoplay = autoplay_host_config(&snapshot);
                        if !queued.is_empty() {
                            autoplay.autoplay_next = true;
                        }
                        // A SABR document without attestation asks
                        // the shell to produce it (bounded attempts
                        // per visit); until it lands, after a
                        // failure, and on the plain web, the
                        // document stands as fetched.
                        let attestation_doc = attestation_merged_doc(
                            attestation_cache,
                            &page.doc,
                            &info.video_id,
                            &current_locale_code(&snapshot),
                        );
                        let sabr_request = sabr_mint_request(
                            &snapshot,
                            Some(attestation_doc.as_ref().unwrap_or(&page.doc)),
                            &info.video_id,
                        );
                        // Plain web without the UMP hook: say so in
                        // plain language above the player, whether a
                        // fallback stream plays or none can.
                        let ump_notice = plain_web_ump_notice_view(&info);
                        // Note button plus the playback tap that
                        // records watch statistics; both gather
                        // into pending state instead of the data
                        // signal, so neither remounts the player.
                        let watch_extras = watch_extras_view(
                            data,
                            &info,
                            incognito,
                            persist_enabled,
                            persist_status,
                        );
                        // A failed attestation produce says so too,
                        // with its fixed code and bounded retry,
                        // instead of failing silently per video.
                        let attestation_notice = if attestation_needed(&page.doc) {
                            attestation_failure_view(attestation_cache, &info.video_id)
                        } else {
                            ().into_any()
                        };
                        // Live chat under the player. A live or
                        // upcoming stream is known from the
                        // document; a replay is not (the watch
                        // document carries no such flag), so
                        // unless both hide settings are on, the
                        // `/next` probe in `start_live_chat_fetch`
                        // decides, and a probe that finds an
                        // ordinary video or a hidden chat renders
                        // nothing. The JavaScript fetches `/next`
                        // for every watch page either way.
                        let live_chat = if !snapshot.setting_bool("hideLiveChat", false)
                            || !snapshot.setting_bool("hideLiveChatReplay", false)
                        {
                            let state = live_chat_fetch(
                                live_chat_cache,
                                &id,
                                &info.author_id.clone(),
                                &snapshot,
                                info.is_live,
                                live_chat_doc_upcoming(&page.doc),
                            );
                            if state.messages.is_empty()
                                && state.error.is_none()
                                && !state.available
                                && !(state.pending && state.expected)
                            {
                                ().into_any()
                            } else if state.messages.is_empty() && state.pending {
                                loading_note("live chat").into_any()
                            } else if state.messages.is_empty() {
                                match state.error {
                                    Some(message) => error_note(&message).into_any(),
                                    None => view! {
                                        <YoutubeLiveChat messages=state.messages/>
                                    }
                                    .into_any(),
                                }
                            } else {
                                view! {
                                    <div>
                                        <YoutubeLiveChat messages=state.messages/>
                                        {state.error.map(|message| error_note(&message))}
                                    </div>
                                }
                                .into_any()
                            }
                        } else {
                            ().into_any()
                        };
                        view! {
                            <div>
                                {ump_notice}
                                {attestation_notice}
                                {watch_shell_with_sabr(
                                    info,
                                    queue,
                                    autoplay,
                                    sabr_request,
                                    Callback::new(move |item: VideoRow| {
                                        // A queued row leaves the
                                        // carrier as it opens, by
                                        // click or by autoplay
                                        // advancement alike; a
                                        // recommended row is not
                                        // in the carrier and just
                                        // opens.
                                        match queued
                                            .iter()
                                            .find(|(_, row)| row.video_id == item.video_id)
                                        {
                                            Some((queue_item_id, _)) => {
                                                open_watch_queue_item(
                                                    data,
                                                    go,
                                                    queue_item_id.clone(),
                                                    item.video_id,
                                                );
                                            }
                                            None => {
                                                go.run(Route::Watch { id: item.video_id });
                                            }
                                        }
                                    }),
                                )}
                                {watch_extras}
                                // Mounted once with the signals
                                // themselves: remounting on every
                                // state/error change would wipe the
                                // picker's own discovery rounds.
                                // The enabled protocols are fixed
                                // for this page, so the empty check
                                // only needs the initial states.
                                {(!cast_states.get_untracked().is_empty()).then(|| {
                                    view! {
                                        <CastMenu
                                            states=cast_states
                                            error=cast_error
                                            on_choose=on_cast_choose
                                        />
                                    }
                                })}
                                {move || {
                                    cast_media.get().map(|(_, state)| {
                                        view! {
                                            <CastControls
                                                state=Some(state)
                                                busy=cast_control_busy.get()
                                                on_control=on_cast_control
                                                on_refresh=on_cast_refresh
                                            />
                                        }
                                    })
                                }}
                                {live_chat}
                                {(!hide_comments).then(|| view! {
                                    <section class="comments">
                                        <h3>
                                            {crate::i18n::tr("Comments.Comments", "Comments")}
                                        </h3>
                                        {comments}
                                    </section>
                                })}
                            </div>
                        }
                        .into_any()
                    }
                }
            }
            Route::Hashtag { tag } => {
                let route = Route::Hashtag { tag: tag.clone() };
                match route_fetch(fetch_cache, &route, &snapshot) {
                    FetchState::Loading => view! {
                        <Hashtag
                            info=HashtagInfo { tag: normalize_hashtag(&tag), ..Default::default() }
                            status=FeedStatus::Loading
                        />
                    }
                    .into_any(),
                    FetchState::Error(message) => view! {
                        <div>
                            <Hashtag
                                info=HashtagInfo {
                                    tag: normalize_hashtag(&tag),
                                    ..Default::default()
                                }
                                status=FeedStatus::Error(message)
                            />
                            {retry_view(fetch_cache)}
                        </div>
                    }
                    .into_any(),
                    FetchState::Ready(page) => {
                        let instance = invidious_instance(&snapshot);
                        let plan = route_backend_plan(&snapshot, &route);
                        let fetch_route = route.clone();
                        view! {
                            <div>
                                <Hashtag
                                    info=HashtagInfo {
                                        tag: normalize_hashtag(&tag),
                                        videos: videos_from_value(&Value::Array(
                                            page.items.clone(),
                                        )),
                                        has_more: page.next.is_some(),
                                        ..Default::default()
                                    }
                                    status=if page.loading_more {
                                        FeedStatus::Loading
                                    } else {
                                        FeedStatus::Ready
                                    }
                                    on_fetch_more=Callback::new(move |_tab: String| {
                                        if let Some(instance) = instance.clone() {
                                            load_more(
                                                fetch_cache,
                                                fetch_route.clone(),
                                                instance,
                                                plan.clone(),
                                                None,
                                                false,
                                            );
                                        }
                                    })
                                />
                                {page
                                    .load_error
                                    .as_deref()
                                    .map(|message| error_note(message).into_any())}
                                {page.loading_more.then(|| loading_note("more videos").into_any())}
                            </div>
                        }
                        .into_any()
                    }
                }
            }
            Route::Post { id } => {
                // The route used to render Loading forever without
                // ever fetching. `route_api_urls` already builds
                // `post/{id}`; the doc is `{comments: [post]}` raw
                // or the post itself, and an id-less answer is the
                // deleted/nonexistent post.
                let route = Route::Post { id: id.clone() };
                match route_fetch(fetch_cache, &route, &snapshot) {
                    FetchState::Loading => {
                        view! { <Post status=PostStatus::Loading/> }.into_any()
                    }
                    FetchState::Error(_) => view! {
                        <Post
                            status=PostStatus::Failed
                            on_retry=Callback::new(move |()| fetch_cache.set(None))
                        />
                    }
                    .into_any(),
                    FetchState::Ready(page) => {
                        let post_doc = page
                            .doc
                            .get("comments")
                            .and_then(Value::as_array)
                            .and_then(|posts| posts.first())
                            .cloned()
                            .unwrap_or(page.doc);
                        let post = PostInfo::from_value(&post_doc);
                        if post.post_id.is_empty() {
                            view! { <Post status=PostStatus::NotFound/> }.into_any()
                        } else {
                            view! {
                                <Post
                                    post=post
                                    hide_comments=snapshot.setting_bool("hideComments", false)
                                />
                            }
                            .into_any()
                        }
                    }
                }
            }
            Route::External(target) => external_view(target, fetch_cache, go, data),
        },
    }
}

impl Destination {
    /// The route behind a destination, for callbacks that hand
    /// back a path (timestamp notes open `/watch/…` routes).
    fn into_route(self) -> Route {
        match self {
            Destination::Route(route) => route,
            Destination::About
            | Destination::Downloads
            | Destination::Platform(_)
            | Destination::PlatformMenu => Route::RedirectRoot,
            Destination::Unknown(_) => Route::Default,
        }
    }
}

/// Stroke icon for a navigation destination (24px grid, drawn
/// beside the label; the phone bar stacks icon over label).
fn nav_icon(label: &str) -> impl IntoView {
    let path = match label {
        // YouTube in front: play triangle in a rounded frame.
        "Home" => "M3 6a3 3 0 0 1 3-3h12a3 3 0 0 1 3 3v12a3 3 0 0 1-3 3H6a3 3 0 0 1-3-3z M10 8.5l6 3.5-6 3.5z",
        "Subscriptions" => "M4 6h16v12H4z M4 6l3-3h13 M10 9.5l5 2.5-5 2.5z",
        "Channels" => "M9 11a3.5 3.5 0 1 0 0-7 3.5 3.5 0 0 0 0 7z M2.5 20c.8-3.2 3.4-5 6.5-5s5.7 1.8 6.5 5 M16 5.5a3.5 3.5 0 0 1 0 6 M18.5 15.3c1.6.7 2.7 2.2 3.1 4.2",
        "Trending" => "M12 3c1 3-2 4.5-2 7a4.5 4.5 0 0 0 9 0c0-1.5-.5-2.8-1.3-4C17 8 15.5 9 15 10c-.3-2.5-1.2-5-3-7z M7.6 8.6C6.4 10 5.5 11.8 5.5 14a6.5 6.5 0 0 0 13 0",
        "Popular" => "M4 20V10 M10 20V4 M16 20v-8 M21 20H3",
        "History" => "M4 5v5h5 M4.5 10a8 8 0 1 1-.6 5 M12 8v4l3 2",
        "Playlists" => "M4 6h11 M4 11h11 M4 16h7 M15 14l6 3.5-6 3.5z",
        "Stats" => "M5 20v-6 M12 20V6 M19 20v-9",
        "Notes" => "M6 3h9l4 4v14H6z M15 3v4h4 M9 12h6 M9 16h6",
        "Downloads" => "M12 4v11 M6.5 10.5L12 16l5.5-5.5 M4 20h16",
        "Settings" => "M12 15a3 3 0 1 0 0-6 3 3 0 0 0 0 6z M12 2.8v3 M12 18.2v3 M2.8 12h3 M18.2 12h3 M5.5 5.5l2.1 2.1 M16.4 16.4l2.1 2.1 M18.5 5.5l-2.1 2.1 M7.6 16.4l-2.1 2.1",
        "About" => "M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18z M12 11v6 M12 7.5v.5",
        "Platforms" => "M4 5h7v7H4z M13 5h7v7h-7z M4 14h7v7H4z M13 14h7v7h-7z",
        _ => "M5 12h.5 M12 12h.5 M19 12h.5",
    };
    view! {
        <svg
            class="nav-icon"
            aria-hidden="true"
            focusable="false"
            width="22"
            height="22"
            viewBox="0 0 24 24"
        >
            <path
                d=path
                fill="none"
                stroke="currentColor"
                stroke-width="1.8"
                stroke-linecap="round"
                stroke-linejoin="round"
            />
        </svg>
    }
}

/// Navigation label in the active locale; the English label is
/// the fallback before any locale file loads.
fn nav_label_text(label: &str) -> String {
    match crate::i18n::nav_locale_key(label) {
        Some(key) => crate::i18n::tr(key, label),
        None => label.to_owned(),
    }
}

/// One side-navigation button: active on its screen, current
/// page announced, navigating on click.
fn nav_button(
    label: &'static str,
    target: Destination,
    destination: RwSignal<Destination>,
    navigate: Callback<Destination>,
) -> impl IntoView {
    let screen = screen_for_destination(&target);
    // Phone bar primaries, like the original mobile nav: Home,
    // Subscriptions, Trending, then "Platform lain" and More.
    // Everything else hides into the More panel on phones.
    let primary = matches!(label, "Home" | "Subscriptions" | "Trending");
    let icon = nav_icon(label);
    // Phone bar names YouTube itself on the Home button, so the
    // front section is explicit beside "Platform lain".
    // Labels are closures, not strings read once here: the
    // shell chrome is built once, so a string would keep the
    // startup locale (built-in English for most codes) after
    // the YAML arrives or Settings changes the locale.
    let short = matches!(label, "Home" | "Subscriptions").then_some(move || match label {
        "Home" => YOUTUBE_SECTION_LABEL.to_owned(),
        _ => crate::i18n::tr("Subscriptions.Short", "Subs"),
    });
    view! {
        <button
            type="button"
            class:nav-overflow-item=!primary
            class:active=move || screen_for_destination(&destination.get()) == screen
            aria-current=move || {
                (screen_for_destination(&destination.get()) == screen).then_some("page")
            }
            on:click=move |_| navigate.run(target.clone())
        >
            {icon}
            <span class="nav-label nav-label-full">{move || nav_label_text(label)}</span>
            {short.map(|short| view! { <span class="nav-label nav-label-short">{short}</span> })}
        </button>
    }
}

/// The "Platform lain" disclosure: one button in the navigation
/// that opens the eight external platforms under it (a panel
/// above the phone bottom bar, an indented list in the desktop
/// column; see styles.css). Collapsed it costs one row, so
/// YouTube keeps the front and the platforms stay one tap
/// away, never hidden and never filling the screen. Choosing a
/// platform closes it again.
fn platform_menu(
    destination: RwSignal<Destination>,
    navigate: Callback<Destination>,
    open_menu: RwSignal<Option<&'static str>>,
) -> impl IntoView {
    let open = Memo::new(move |_| open_menu.get() == Some("platforms"));
    view! {
        <div class="platform-menu">
            <button
                type="button"
                class="platform-menu-button"
                class:active=move || is_platform_destination(&destination.get())
                aria-expanded=move || open.get().to_string()
                aria-controls="platform-menu-list"
                on:click=move |_| open_menu.update(|m| *m = if *m == Some("platforms") { None } else { Some("platforms") })
            >
                {nav_icon("Platforms")}
                <span class="nav-label nav-label-full">
                    {move || crate::i18n::tr("Platforms.Other Platforms", PLATFORM_MENU_LABEL)}
                </span>
                <span class="nav-label nav-label-short">
                    {move || crate::i18n::tr("Platforms.Short", "Platforms")}
                </span>
                <span aria-hidden="true" class="platform-menu-caret">
                    {move || if open.get() { "▾" } else { "▸" }}
                </span>
            </button>
            {move || {
                open.get().then(|| {
                    view! {
                        <div class="platform-menu-list" id="platform-menu-list">
                            {platform_nav_items()
                                .into_iter()
                                .map(|(label, target)| {
                                    let active_target = target.clone();
                                    let current_target = target.clone();
                                    view! {
                                        <button
                                            type="button"
                                            class:active=move || {
                                                destination.get() == active_target
                                            }
                                            aria-current=move || {
                                                (destination.get() == current_target)
                                                    .then_some("page")
                                            }
                                            on:click=move |_| {
                                                open_menu.set(None);
                                                navigate.run(target.clone());
                                            }
                                        >
                                            {label}
                                        </button>
                                    }
                                })
                                .collect_view()}
                        </div>
                    }
                })
            }}
        </div>
    }
}

/// The phone bar's "More" overflow: every destination that is
/// not a phone primary, in one panel above the bar. Hidden on
/// desktop, where the side column shows them all (styles.css).
fn nav_more_menu(
    destination: RwSignal<Destination>,
    navigate: Callback<Destination>,
    open_menu: RwSignal<Option<&'static str>>,
) -> impl IntoView {
    let open = Memo::new(move |_| open_menu.get() == Some("more"));
    let items: Vec<(&str, Destination)> = NAV_ITEMS
        .iter()
        .filter(|(label, _)| !matches!(*label, "Home" | "Subscriptions" | "Trending"))
        .map(|(label, target)| (*label, target.clone()))
        .collect();
    view! {
        <div class="nav-more">
            <button
                type="button"
                class="nav-more-button"
                aria-expanded=move || open.get().to_string()
                aria-controls="nav-more-list"
                on:click=move |_| open_menu.update(|m| *m = if *m == Some("more") { None } else { Some("more") })
            >
                {nav_icon("More")}
                <span class="nav-label">{move || crate::i18n::tr("Global.More", "More")}</span>
            </button>
            {move || {
                let items = items.clone();
                open.get().then(|| {
                    view! {
                        <div class="nav-more-list" id="nav-more-list">
                            {items
                                .into_iter()
                                .map(|(label, target)| {
                                    let screen = screen_for_destination(&target);
                                    view! {
                                        <button
                                            type="button"
                                            class:active=move || {
                                                screen_for_destination(&destination.get())
                                                    == screen
                                            }
                                            on:click=move |_| {
                                                open_menu.set(None);
                                                navigate.run(target.clone());
                                            }
                                        >
                                            {move || nav_label_text(label)}
                                        </button>
                                    }
                                })
                                .collect_view()}
                        </div>
                    }
                })
            }}
        </div>
    }
}

/// Where the header search box goes: a pasted YouTube URL
/// opens that video/channel/playlist, anything else searches.
/// Blank input goes nowhere. The search fallback carries the
/// deep-link search cap (512 bytes, no control characters):
/// past it the query would bloat the tab title, the hash, and
/// the saved session, whose sanitizer drops the tab silently.
/// A pasted URL keeps the deep link's own 4096-byte allowance,
/// so the cap applies only once the input is a plain query.
fn header_search_destination(input: &str) -> Option<Destination> {
    let input = input.trim();
    if input.is_empty() {
        return None;
    }
    destination_from_deep_link(input).or_else(|| {
        let mut query = String::new();
        for character in input.chars().map(|c| if c.is_control() { ' ' } else { c }) {
            if query.len() + character.len_utf8() > 512 {
                break;
            }
            query.push(character);
        }
        let query = query.trim();
        (!query.is_empty()).then(|| {
            Destination::Route(Route::Search {
                query: query.to_owned(),
            })
        })
    })
}

/// The top header, like the original: Nazuaf logo (linking to
/// nazuaf.com) on the left, the "Search / Go to URL" pill in
/// the middle, and the profile circle on the right. Visible on
/// phones and desktop alike; styles.css lays it out.
fn top_header(navigate: Callback<Destination>) -> impl IntoView {
    let query = RwSignal::new(String::new());
    view! {
        <header class="top-header">
            <a
                class="logo-box"
                href="https://nazuaf.com/"
                aria-label="Nazuaf"
            >
                <span class="logo-mark" aria-hidden="true">
                    "N"
                </span>
                <span class="logo-text">"Nazuaf"</span>
            </a>
            <form
                class="header-search"
                role="search"
                on:submit=move |event: leptos::ev::SubmitEvent| {
                    event.prevent_default();
                    if let Some(target) = header_search_destination(&query.get_untracked()) {
                        navigate.run(target);
                    }
                }
            >
                <input
                    type="search"
                    placeholder=move || crate::i18n::tr("Search / Go to URL", "Search / Go to URL")
                    aria-label=move || crate::i18n::tr("Search / Go to URL", "Search / Go to URL")
                    prop:value=move || query.get()
                    on:input=move |event| query.set(event_target_value(&event))
                />
                <button type="submit" aria-label=move || crate::i18n::tr("Search", "Search")>
                    <svg
                        aria-hidden="true"
                        focusable="false"
                        width="20"
                        height="20"
                        viewBox="0 0 24 24"
                    >
                        <path
                            d="M11 4a7 7 0 1 0 0 14 7 7 0 0 0 0-14z M16.5 16.5L21 21"
                            fill="none"
                            stroke="currentColor"
                            stroke-width="2"
                            stroke-linecap="round"
                        />
                    </svg>
                </button>
            </form>
            <button
                type="button"
                class="header-profile"
                aria-label=move || crate::i18n::tr("Profile.Profile Settings", "Profile")
                on:click=move |_| navigate.run(Destination::Route(Route::RedirectRoot))
            >
                <svg
                    aria-hidden="true"
                    focusable="false"
                    width="22"
                    height="22"
                    viewBox="0 0 24 24"
                >
                    <path
                        d="M12 11a4 4 0 1 0 0-8 4 4 0 0 0 0 8z M4.5 21c1.2-3.6 4-5.4 7.5-5.4s6.3 1.8 7.5 5.4"
                        fill="none"
                        stroke="currentColor"
                        stroke-width="2"
                        stroke-linecap="round"
                    />
                </svg>
            </button>
        </header>
    }
}

/// Mount entry point with default state, for `mount_to_body(App)`
/// in `main.rs`; a shell holding state mounts [`AppShell`] instead.
#[allow(non_snake_case)]
pub fn App() -> impl IntoView {
    view! { <AppShell/> }
}

/// The application: side navigation plus the routed screen.
/// `data` is the shell-supplied state, and the shell then owns
/// persistence. Without it the web build loads settings,
/// subscriptions, history, playlists, and the open-tab session
/// from `localStorage` (see [`crate::persist`]) and saves them
/// back on every change, so a reload keeps the user's state; a
/// newer-schema document disables saving instead of being
/// overwritten.
#[component]
pub fn AppShell(#[prop(optional)] data: Option<AppData>) -> impl IntoView {
    let (initial, persist_enabled, load_notice) = match data {
        Some(data) => (data, false, None),
        None => {
            let (loaded, save_allowed) = crate::persist::load();
            // Taken right after load, shown as a banner in
            // `main` below: a corrupt document whose copy
            // could not be preserved must not be replaced by
            // the defaults silently.
            let load_notice = crate::persist::take_load_notice();
            (loaded.unwrap_or_default(), save_allowed, load_notice)
        }
    };
    let data = RwSignal::new(initial);
    // The save effect sits below the tab restore, so its first
    // document already holds the restored (or cleared) tabs
    // instead of rewriting the loaded session once first.
    // Screen labels read through i18n. The built-in en/id tables
    // render first; the effect below loads the real locale YAML
    // in the background at startup and reloads it whenever
    // `currentLocale` or `useAITranslationCompletions` changes in
    // Settings, swapping the built-in table in at once and the
    // YAML in when it arrives. Deduping on the resolved code plus
    // the AI flag keeps unrelated data updates and same-locale
    // edits (`id` to `id-ID`) from refetching.
    crate::i18n::provide_locale(builtin_locale(
        &locale_yaml_urls(&current_locale_code(&data.get_untracked()), true).resolved,
    ));
    // The SoundCloud player's state lives at the shell root, so
    // its bottom bar keeps playing across route changes.
    crate::screens::soundcloud_player::provide_sc_player();
    let requested_locale = RwSignal::new(None::<String>);
    // Fetch-round generation for `load_locale_yaml`'s request
    // key; the effect's own dedupe key below stays generation-free
    // so same-locale edits still do not refetch.
    let locale_generation = RwSignal::new(0_u64);
    // Bumped on `languagechange` so a `system` locale re-resolves
    // against the browser's new preferred languages; a fixed
    // locale resolves to the same key and does not refetch.
    let language_epoch = RwSignal::new(0_u32);
    #[cfg(target_arch = "wasm32")]
    {
        use wasm_bindgen::{JsCast, JsValue};
        if let Some(window) = leptos::web_sys::window().map(JsValue::from) {
            let on_language_change =
                wasm_bindgen::closure::Closure::<dyn FnMut()>::new(move || {
                    language_epoch.update(|epoch| *epoch = epoch.wrapping_add(1));
                });
            if promise::call(
                &window,
                "addEventListener",
                &[
                    JsValue::from_str("languagechange"),
                    on_language_change
                        .as_ref()
                        .unchecked_ref::<JsValue>()
                        .clone(),
                ],
            )
            .is_err()
            {
                log_console_warn("languagechange listen failed");
            }
            on_language_change.forget();
        }
    }
    // The effect runs under its own owner; capture this one so
    // `set_locale` finds the locale context provided above.
    let owner = Owner::current();
    Effect::new(move |previous: Option<String>| {
        let _ = language_epoch.get();
        let (code, ai_completions) =
            data.with(|data| (current_locale_code(data), ai_completions_enabled(data)));
        let resolved = locale_yaml_urls(&code, ai_completions).resolved;
        let request_key = format!("{resolved}\0{ai_completions}");
        if crate::i18n::locale_load::locale_reload_needed(previous.as_deref(), &request_key) {
            let locale = builtin_locale(&resolved);
            apply_locale_document(&locale.code);
            match &owner {
                Some(owner) => owner.with(|| crate::i18n::set_locale(locale)),
                None => crate::i18n::set_locale(locale),
            };
            #[cfg(target_arch = "wasm32")]
            load_locale_yaml(code, ai_completions, requested_locale, locale_generation);
            #[cfg(not(target_arch = "wasm32"))]
            let _ = (code, ai_completions, requested_locale, locale_generation);
        }
        request_key
    });
    #[cfg(target_arch = "wasm32")]
    let initial = destination_from_hash(&current_hash());
    #[cfg(not(target_arch = "wasm32"))]
    let initial = Destination::Route(Route::Home);
    let destination = RwSignal::new(initial.clone());
    // Open tabs, the active one, and the closed stack. The
    // active tab mirrors `destination`; switching tabs swaps
    // both, and navigating rewrites the active tab in place.
    let tabs = RwSignal::new(vec![TabState::new("main".to_owned(), initial, false)]);
    let active_tab = RwSignal::new("main".to_owned());
    let closed_tabs = RwSignal::new(Vec::<TabState>::new());
    let fetch_cache: RouteFetchCache = RwSignal::new(None);
    let comments_cache: RouteFetchCache = RwSignal::new(None);
    // The comments sort toggle (Top by default, the JS
    // sortOrder) and expanded reply threads, shell-owned so
    // both survive the watch screen remounting.
    let comments_sort_newest = RwSignal::new(false);
    let comment_replies_cache: CommentRepliesCache = RwSignal::new(Vec::new());
    let sponsor_cache: SponsorCache = RwSignal::new(None);
    let live_chat_cache: LiveChatCache = RwSignal::new(None);
    let attestation_cache: AttestationCache = RwSignal::new(None);
    // A failed attestation produce belongs to the visit that
    // asked: leaving that video clears the failure, so the
    // next visit asks again instead of inheriting it forever.
    Effect::new(move |_| {
        let current_video = match destination.get() {
            Destination::Route(Route::Watch { id }) => Some(id),
            _ => None,
        };
        if attestation_failure_expired(
            attestation_cache.get_untracked().as_ref(),
            current_video.as_deref(),
        ) {
            attestation_cache.set(None);
        }
        // Leaving the live video ends its chat poll: clearing
        // the cache is what the loop checks before each poll
        // and each answer, so no timer outlives the page.
        let chat_video = live_chat_cache
            .get_untracked()
            .map(|state| state.key.split('|').next().unwrap_or_default().to_owned());
        if chat_video.is_some() && chat_video != current_video {
            live_chat_cache.set(None);
        }
    });
    let channel_search_cache: ChannelSearchCache = RwSignal::new(None);
    let invidious_instances = RwSignal::new(InvidiousInstancesState::Idle);
    // Shell-owned Settings state: the last applied theme
    // change and the pairing outcome, so both survive the
    // Settings screen remounting.
    let applied_theme = RwSignal::new(None::<ThemeChange>);
    let pairing_state = RwSignal::new(PairingState::Idle);
    // A pending sync deletion review the shell raised, owned
    // here so it survives the Settings screen remounting;
    // Settings renders it and reports the choice back.
    let sync_deletion = RwSignal::new(None::<SyncDeletionPrompt>);
    // Which shell action the user asked for last failed, by
    // fixed kind, shown as a banner in `main` like the
    // session banners below: a tray setting the shell refused
    // to apply, a sync deletion choice it never recorded, or
    // the startup download list it could not hand over must
    // not read as done. A later success of the same kind
    // clears it; another kind's success does not. Replies
    // carry the per-kind sequence issued with the action
    // (`shell_action_seqs`), so an out-of-order reply from a
    // superseded toggle cannot raise or clear the banner.
    let shell_action_failed = RwSignal::new(None::<&'static str>);
    let shell_action_seqs = RwSignal::new(ShellActionSeqs::new());
    // The selected Trending category, shell-owned so it survives
    // the screen remounting on navigation and tab switches.
    let trending_tab = RwSignal::new("gaming".to_owned());
    // Apply the stored theme at startup and whenever a theme
    // setting changes, however it changed (Settings select,
    // import, or a shell-supplied document).
    Effect::new(move |_| {
        data.with(apply_theme);
    });
    // `baseTheme=system` must repaint when the OS flips dark/light
    // while the app is open; apply_theme decides, so this is a
    // cheap no-op repaint for fixed themes.
    #[cfg(target_arch = "wasm32")]
    {
        use wasm_bindgen::{JsCast, JsValue};
        if let Some(window) = leptos::web_sys::window().map(JsValue::from) {
            if let Ok(query) = promise::call(
                &window,
                "matchMedia",
                &[JsValue::from_str("(prefers-color-scheme: dark)")],
            ) {
                let on_change = wasm_bindgen::closure::Closure::<dyn FnMut()>::new(move || {
                    data.with_untracked(apply_theme);
                });
                if promise::call(
                    &query,
                    "addEventListener",
                    &[
                        JsValue::from_str("change"),
                        on_change.as_ref().unchecked_ref::<JsValue>().clone(),
                    ],
                )
                .is_err()
                {
                    log_console_warn("color scheme listen failed");
                }
                on_change.forget();
            }
        }
    }

    // Clicking updates the hash in the browser (the hashchange
    // listener then sets the signal) and the signal directly on
    // the host, where there is no hash. The active tab follows.
    let open_menu = RwSignal::new(None::<&'static str>);
    Effect::new(move |_| {
        let _ = destination.get();
        open_menu.set(None);
    });
    let navigate = Callback::new(move |target: Destination| {
        open_menu.set(None);
        tabs.update(|tabs| {
            if let Some(tab) = tabs
                .iter_mut()
                .find(|tab| tab.id == active_tab.get_untracked())
            {
                tab.navigate_to(target.clone());
            }
        });
        #[cfg(target_arch = "wasm32")]
        {
            let incognito = tabs
                .get_untracked()
                .iter()
                .find(|tab| tab.id == active_tab.get_untracked())
                .is_some_and(|tab| tab.incognito);
            if incognito {
                set_incognito_hash();
            } else {
                set_hash(&hash_for_tab(&target, false));
            }
        }
        destination.set(target);
    });

    // Shows an already-open tab: active id, hash, destination.
    // `write_hash` is false when browser history already shows
    // the destination (Back out of an incognito tab), so no
    // duplicate entry is pushed.
    let show_tab = Callback::new(move |(id, write_hash): (String, bool)| {
        let Some((target, _incognito)) = tabs
            .get_untracked()
            .into_iter()
            .find(|tab| tab.id == id)
            .map(|tab| (tab.destination, tab.incognito))
        else {
            return;
        };
        active_tab.set(id);
        #[cfg(target_arch = "wasm32")]
        if write_hash {
            if _incognito {
                set_incognito_hash();
            } else {
                set_hash(&hash_for_tab(&target, false));
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        let _ = write_hash;
        destination.set(target);
    });
    let activate_tab = Callback::new(move |id: String| show_tab.run((id, true)));

    // Whether the last new-tab or reopen click hit
    // `MAX_SESSION_TABS`, shown as a banner in `main` like
    // the session banners below: at the cap nothing opens,
    // and without the banner the click reads as broken. A
    // flag, not a message, so the banner re-renders through
    // `tr` when the locale changes. Closing a tab (room
    // again) or a tab actually opening clears it.
    let tab_limit_reached = RwSignal::new(false);

    let open_tab_at = Callback::new(move |(target, incognito): (Destination, bool)| {
        let mut open = tabs.get_untracked();
        // At the cap nothing opens and the current tab stays
        // shown, instead of a tab the session cannot save;
        // the banner says why.
        match open_tab(&mut open, &closed_tabs.get_untracked(), target, incognito) {
            Some(id) => {
                tab_limit_reached.set(false);
                tabs.set(open);
                activate_tab.run(id);
            }
            None => tab_limit_reached.set(true),
        }
    });

    let open_new_tab = Callback::new(move |target: Destination| {
        open_tab_at.run((target, false));
    });

    let open_incognito_tab = Callback::new(move |()| {
        open_tab_at.run((Destination::Route(Route::Home), true));
    });

    let close_one_tab = Callback::new(move |id: String| {
        let mut open = tabs.get_untracked();
        let mut closed = closed_tabs.get_untracked();
        let show = close_tab(&mut open, &mut closed, &active_tab.get_untracked(), &id);
        if open.len() < MAX_SESSION_TABS {
            tab_limit_reached.set(false);
        }
        tabs.set(open);
        closed_tabs.set(closed);
        if let Some((next_id, _)) = show {
            activate_tab.run(next_id);
        }
    });

    let cycle_one_tab = Callback::new(move |forward: bool| {
        if let Some(tab) = cycle_tab(&tabs.get_untracked(), &active_tab.get_untracked(), forward) {
            activate_tab.run(tab.id.clone());
        }
    });

    // Whether a shell `tab_session_load` invoke failed,
    // shown as a banner in `main` instead of silently
    // starting empty. Defined here because
    // `reopen_closed_tab` below is its first user; the
    // startup and RestoreSession loads further down share
    // it. Separate from the clear and save banners so none
    // clears another's. A flag, not a message, so the banner
    // re-renders through `tr` when the locale changes. A
    // load reply of `null` (no session, corrupt, or read
    // error alike; see `session_load_reply`) does not set it.
    let shell_session_load_failed = RwSignal::new(false);

    // Reopens the most recently closed tab as the active
    // tab, pin and title kept. With an empty local stack
    // (fresh start) the saved session's closed stack is
    // asked first, and a session with no closed tabs merges
    // in instead of replacing the strip.
    let reopen_closed_tab = Callback::new(move |()| {
        let mut open = tabs.get_untracked();
        let mut closed = closed_tabs.get_untracked();
        if !closed.is_empty() {
            // At the cap reopen_tab leaves the stack alone,
            // so nothing is popped and lost; the banner says
            // why nothing reopened.
            if open.len() >= MAX_SESSION_TABS {
                tab_limit_reached.set(true);
                return;
            }
            match reopen_tab(&mut open, &mut closed) {
                Some(id) => {
                    tab_limit_reached.set(false);
                    tabs.set(open);
                    closed_tabs.set(closed);
                    activate_tab.run(id);
                }
                // Nothing reopenable: reopen_tab popped the
                // incognito/unknown-hash entries, and storing
                // the pruned stack keeps the next click from
                // silently repeating this one instead of
                // falling through to the saved session below.
                None => closed_tabs.set(closed),
            }
            return;
        }
        if !in_tauri_shell() {
            return;
        }
        invoke_shell(
            "tab_session_load",
            json!({}),
            Box::new(move |reply| {
                let loaded = session_load_reply(reply);
                if loaded.is_err() {
                    // Only a rejected invoke banners; a
                    // successful load (session or none) leaves
                    // the flag alone, so it cannot clear a
                    // banner another load path raised.
                    shell_session_load_failed.set(true);
                    return;
                }
                let Some((saved, _active, mut saved_closed)) = loaded.ok().flatten() else {
                    return;
                };
                if saved_closed.is_empty() {
                    // Nothing closed to reopen: merge the saved
                    // session in like RestoreSession instead of
                    // replacing the strip, which would drop
                    // every open tab (incognito included).
                    let open = tabs.get_untracked();
                    let total = saved.len() + open.len();
                    let (merged, merged_active) = merge_open_tabs(
                        saved,
                        &saved_closed,
                        open,
                        &active_tab.get_untracked(),
                        false,
                        None,
                    );
                    // No duplicate reuse here, so a shorter
                    // merge only means the cap trimmed saved
                    // tabs; the banner says so instead of the
                    // trim passing silently.
                    tab_limit_reached.set(merged.len() < total);
                    tabs.set(merged);
                    closed_tabs.set(saved_closed);
                    activate_tab.run(merged_active);
                    return;
                }
                let mut open = tabs.get_untracked();
                let at_cap = open.len() >= MAX_SESSION_TABS;
                let reopened = reopen_tab(&mut open, &mut saved_closed);
                // Adopt the saved stack either way (the local
                // one was empty): at the cap the entry stays
                // on it for a later reopen, and the banner
                // says why nothing reopened.
                closed_tabs.set(saved_closed);
                match reopened {
                    Some(id) => {
                        tab_limit_reached.set(false);
                        tabs.set(open);
                        activate_tab.run(id);
                    }
                    None if at_cap => tab_limit_reached.set(true),
                    None => {}
                }
            }),
        );
    });

    // Plain web tab session: restore the persisted tabs
    // synchronously, before the hashchange listener exists, so
    // activating the restored tab sets hash and destination
    // without an event round trip. The Tauri shell restores
    // through `tab_session_load` below instead, and a
    // shell-supplied `data` or a newer-schema document
    // (`persist_enabled` false) restores nothing. An explicit
    // startup hash appends after the restored tabs and stays
    // active, like the shell restore.
    let web_tabs = persist_enabled && !in_tauri_shell();
    // The `landingPage` destination for this start, read once
    // from the loaded settings (shell and web alike).
    let landing = landing_destination(
        data.get_untracked()
            .settings
            .get("landingPage")
            .and_then(Value::as_str),
    );
    if web_tabs {
        let behavior = data
            .get_untracked()
            .settings
            .get("startupBehavior")
            .and_then(Value::as_str)
            .map(str::to_owned);
        match startup_tab_action(behavior.as_deref()) {
            StartupTabAction::Clear => {
                crate::persist::set_tab_state(crate::persist::PersistedTabState::default());
                crate::persist::set_closed_tab_state(Vec::new());
                if restore_replaces(&destination.get_untracked()) {
                    navigate.run(landing.clone());
                }
            }
            StartupTabAction::Landing => {
                // Keep the saved tabs, show the landing page:
                // replacing the strip here would let the save
                // effect overwrite the persisted session with
                // a lone landing tab. The closed stack restores
                // either way, so reopen works after a reload.
                let saved = tabs_from_persisted(&crate::persist::tab_state());
                let open = saved
                    .as_ref()
                    .map(|(saved, _)| saved.clone())
                    .unwrap_or_else(|| tabs.get_untracked());
                let closed = closed_tabs_from_persisted(&crate::persist::closed_tab_state(), &open);
                closed_tabs.set(closed.clone());
                if let Some((saved, active)) = saved {
                    let (saved, active) = if restore_replaces(&destination.get_untracked()) {
                        (saved, active)
                    } else {
                        merge_open_tabs(
                            saved,
                            &closed,
                            tabs.get_untracked(),
                            &active_tab.get_untracked(),
                            true,
                            Some(&active),
                        )
                    };
                    let (landed, landed_active) =
                        landing_tabs(saved, &closed, &active, landing.clone());
                    tabs.set(landed);
                    activate_tab.run(landed_active);
                } else if restore_replaces(&destination.get_untracked()) {
                    navigate.run(landing.clone());
                } else {
                    activate_tab.run("main".to_owned());
                }
            }
            StartupTabAction::Restore => {
                let saved = tabs_from_persisted(&crate::persist::tab_state());
                let open = saved
                    .as_ref()
                    .map(|(saved, _)| saved.clone())
                    .unwrap_or_else(|| tabs.get_untracked());
                closed_tabs.set(closed_tabs_from_persisted(
                    &crate::persist::closed_tab_state(),
                    &open,
                ));
                if let Some((saved, active)) = saved {
                    if restore_replaces(&destination.get_untracked()) {
                        tabs.set(saved);
                        activate_tab.run(active);
                    } else {
                        let (merged, merged_active) = merge_open_tabs(
                            saved,
                            &closed_tabs.get_untracked(),
                            tabs.get_untracked(),
                            &active_tab.get_untracked(),
                            true,
                            Some(&active),
                        );
                        tabs.set(merged);
                        activate_tab.run(merged_active);
                    }
                } else if restore_replaces(&destination.get_untracked()) {
                    // No saved session: the empty-hash landing
                    // placeholder opens the landing page, like
                    // the original's `/` route.
                    navigate.run(landing.clone());
                }
            }
        }
    } else if !in_tauri_shell() && restore_replaces(&destination.get_untracked()) {
        // No persisted session to restore (shell-supplied data
        // or a newer-schema document): the landing placeholder
        // still opens the landing page.
        navigate.run(landing.clone());
    }

    #[cfg(target_arch = "wasm32")]
    {
        use wasm_bindgen::JsCast;
        let on_hash_change = wasm_bindgen::closure::Closure::<dyn FnMut()>::new(move || {
            // Back/forward or a hand-edited hash must not rewrite
            // an incognito tab or resurrect its route into
            // history. A real hash here means history moved out
            // of the neutral incognito entry: land on the normal
            // tab for it (hash already correct, write nothing)
            // instead of overwriting that entry with "#/".
            if tabs
                .get_untracked()
                .iter()
                .find(|tab| tab.id == active_tab.get_untracked())
                .is_some_and(|tab| tab.incognito)
            {
                let target = destination_from_hash(&current_hash());
                match history_return_tab(&tabs.get_untracked(), &target) {
                    Some(id) if current_hash() != "#/" && !current_hash().is_empty() => {
                        tabs.update(|tabs| {
                            if let Some(tab) = tabs.iter_mut().find(|tab| tab.id == id) {
                                tab.navigate_to(target);
                            }
                        });
                        show_tab.run((id, false));
                    }
                    _ => set_hash_history("#/", false),
                }
                return;
            }
            let target = destination_from_hash(&current_hash());
            tabs.update(|tabs| {
                if let Some(tab) = tabs
                    .iter_mut()
                    .find(|tab| tab.id == active_tab.get_untracked())
                {
                    tab.navigate_to(target.clone());
                }
            });
            destination.set(target);
        });
        if let Some(window) = leptos::web_sys::window() {
            // Without this listener Back/forward and
            // hand-edited hashes never reach the tabs.
            if window
                .add_event_listener_with_callback(
                    "hashchange",
                    on_hash_change.as_ref().unchecked_ref(),
                )
                .is_err()
            {
                log_console_warn("hashchange listen failed");
            }
        }
        // The listener lives as long as the app.
        on_hash_change.forget();
    }

    // Tab session + application menu, shell only: on the plain
    // web `in_tauri_shell` is false, the `localStorage` session
    // above already restored, and none of this runs. Startup
    // loads the saved session and restores every tab (or
    // clears it / opens one Home tab
    // per `startupBehavior`); saving waits for that load so
    // the placeholder route cannot overwrite the saved
    // session first. After that, every tab change saves the
    // whole session. A hash the window was explicitly opened
    // with, or a tab opened while loading, appends after the
    // restored tabs and stays active instead of being lost.
    // Whether the startup `tab_session_clear` (`emptySession`)
    // invoke failed, shown as a banner in `main` like the
    // load banner (`shell_session_load_failed`, defined
    // above `reopen_closed_tab`) and the save banner below
    // instead of silently starting empty. Separate flags so
    // no path clears another's; a later successful startup
    // or RestoreSession load clears the load one, while a
    // reopen load only ever raises it. A flag, not a
    // message, so the banner re-renders through `tr` when
    // the locale changes.
    let shell_session_clear_failed = RwSignal::new(false);
    let session_ready = RwSignal::new(false);
    if in_tauri_shell() {
        let behavior = data
            .get_untracked()
            .settings
            .get("startupBehavior")
            .and_then(Value::as_str)
            .map(str::to_owned);
        match startup_tab_action(behavior.as_deref()) {
            StartupTabAction::Clear => invoke_shell(
                "tab_session_clear",
                json!({}),
                Box::new(move |reply| {
                    // `Ok(false)` (nothing was saved) is not a
                    // failure; only a rejected clear banners,
                    // and startup still proceeds either way.
                    shell_session_clear_failed.set(reply.is_err());
                    closed_tabs.set(Vec::new());
                    session_ready.set(true);
                    if restore_replaces(&destination.get_untracked()) {
                        navigate.run(landing.clone());
                    }
                }),
            ),
            StartupTabAction::Landing => {
                // Like the web path: restore the saved tabs and
                // show the landing page, so the save effect
                // cannot overwrite the shell session with a
                // lone landing tab.
                let initial = destination.get_untracked();
                invoke_shell(
                    "tab_session_load",
                    json!({}),
                    Box::new(move |reply| {
                        session_ready.set(true);
                        let loaded = session_load_reply(reply);
                        shell_session_load_failed.set(loaded.is_err());
                        match loaded.ok().flatten() {
                            Some((saved, active, saved_closed)) => {
                                let (saved, active) = if restore_replaces(&initial)
                                    && destination.get_untracked() == initial
                                    && tabs.get_untracked().len() == 1
                                    && active_tab.get_untracked() == "main"
                                {
                                    (saved, active)
                                } else {
                                    merge_open_tabs(
                                        saved,
                                        &saved_closed,
                                        tabs.get_untracked(),
                                        &active_tab.get_untracked(),
                                        true,
                                        Some(&active),
                                    )
                                };
                                let (landed, landed_active) =
                                    landing_tabs(saved, &saved_closed, &active, landing.clone());
                                tabs.set(landed);
                                closed_tabs.set(saved_closed);
                                activate_tab.run(landed_active);
                            }
                            None => {
                                if restore_replaces(&destination.get_untracked()) {
                                    navigate.run(landing.clone());
                                } else {
                                    activate_tab.run(active_tab.get_untracked());
                                }
                            }
                        }
                    }),
                );
            }
            StartupTabAction::Restore => {
                let initial = destination.get_untracked();
                invoke_shell(
                    "tab_session_load",
                    json!({}),
                    Box::new(move |reply| {
                        let loaded = session_load_reply(reply);
                        shell_session_load_failed.set(loaded.is_err());
                        if let Some((saved, active, saved_closed)) = loaded.ok().flatten() {
                            // A deep link (or any navigation) that
                            // landed while the session loaded
                            // keeps its tab through the merge path
                            // instead of being replaced.
                            if restore_replaces(&initial)
                                && destination.get_untracked() == initial
                                && tabs.get_untracked().len() == 1
                                && active_tab.get_untracked() == "main"
                            {
                                tabs.set(saved);
                                closed_tabs.set(saved_closed);
                                session_ready.set(true);
                                activate_tab.run(active);
                            } else {
                                let (merged, merged_active) = merge_open_tabs(
                                    saved,
                                    &saved_closed,
                                    tabs.get_untracked(),
                                    &active_tab.get_untracked(),
                                    true,
                                    Some(&active),
                                );
                                tabs.set(merged);
                                closed_tabs.set(saved_closed);
                                session_ready.set(true);
                                activate_tab.run(merged_active);
                            }
                        } else {
                            session_ready.set(true);
                            if restore_replaces(&destination.get_untracked())
                                && destination.get_untracked() == initial
                            {
                                navigate.run(landing.clone());
                            }
                        }
                    }),
                );
            }
        }
        // Sync deletion reviews the shell raises when a merge
        // hits the data-loss guard: parse through the same
        // capped sanitizer Settings renders, and never swap
        // the prompt while the user is deciding. A prompt
        // delivered before this listener registered (first
        // launch, or a reload while one waits) emitted to
        // nobody and stays pending in the shell, blocking
        // later reviews for this window; once the listener
        // is registered, ask the shell to re-emit this
        // window's waiting prompt, like `deep_link_take`
        // covers the queued link. The re-emit lands through
        // this same handler, so a prompt already shown is
        // refused by `accept_sync_deletion`, and the prompt
        // stays pending in the shell until a resolve.
        listen_shell_event_then(
            "sync-deletion",
            move |payload| {
                if let Some(prompt) = sync_deletion_prompt_from_value(&payload) {
                    if let Some(prompt) =
                        accept_sync_deletion(&sync_deletion.get_untracked(), prompt)
                    {
                        sync_deletion.set(Some(prompt));
                    }
                }
            },
            move || {
                invoke_shell(
                    "sync_deletion_reemit",
                    json!({}),
                    Box::new(move |reply| {
                        // A refused re-emit leaves any waiting
                        // prompt unseen until the next reload;
                        // log instead of dropping the failure.
                        if reply.is_err() {
                            log_shell_failure("sync_deletion_reemit");
                        }
                    }),
                );
            },
        );
        listen_app_menu(move |id| match menu_action(&id) {
            Some(MenuAction::Navigate(target)) => navigate.run(target),
            Some(MenuAction::NewTab) => open_new_tab.run(Destination::Route(Route::Home)),
            Some(MenuAction::NewIncognitoTab) => open_incognito_tab.run(()),
            Some(MenuAction::CloseTab) => close_one_tab.run(active_tab.get_untracked()),
            Some(MenuAction::NextTab) => cycle_one_tab.run(true),
            Some(MenuAction::PreviousTab) => cycle_one_tab.run(false),
            Some(MenuAction::ReopenClosedTab) => reopen_closed_tab.run(()),
            Some(MenuAction::HistoryBack) => history_step(false),
            Some(MenuAction::HistoryForward) => history_step(true),
            Some(MenuAction::Reload) => reload_page(),
            Some(MenuAction::RestoreSession) => invoke_shell(
                "tab_session_load",
                json!({}),
                Box::new(move |reply| {
                    let loaded = session_load_reply(reply);
                    shell_session_load_failed.set(loaded.is_err());
                    if let Some((saved, active, saved_closed)) = loaded.ok().flatten() {
                        // Merge, never replace: restoring must not
                        // drop open tabs (incognito included,
                        // duplicates included).
                        let open = tabs.get_untracked();
                        let total = saved.len() + open.len();
                        let (merged, merged_active) = merge_open_tabs(
                            saved,
                            &saved_closed,
                            open,
                            &active_tab.get_untracked(),
                            false,
                            None,
                        );
                        // No duplicate reuse here, so a shorter
                        // merge only means the cap trimmed saved
                        // tabs; the banner says so instead of
                        // the trim passing silently.
                        tab_limit_reached.set(merged.len() < total);
                        let _ = active;
                        tabs.set(merged);
                        closed_tabs.set(saved_closed);
                        activate_tab.run(merged_active);
                    }
                }),
            ),
            None => {}
        });
        // Deep links: listen first so a link arriving during
        // startup is not lost, then take the one queued before
        // this renderer existed. Both navigate the active tab
        // through the hash route; an unmappable link is ignored
        // and the current screen stays. This whole block is
        // shell-only, so the plain web never invokes or listens.
        listen_deep_link(move |url| {
            if let Some(target) = destination_from_deep_link(&url) {
                navigate.run(target);
            }
            // Ack either way: clear the queued copy, or the
            // next reload's deep_link_take replays this link
            // over the session. An unmappable link left queued
            // would replay (and be ignored) on every reload.
            // The taken value is not discarded blindly: a
            // second link queued since this event is in it,
            // and `deep_link_ack_destination` navigates it
            // instead of dropping it.
            invoke_shell(
                "deep_link_take",
                json!({}),
                Box::new(move |reply| {
                    // A refused ack leaves the link queued, so
                    // the next reload replays it; log instead
                    // of dropping the failure with the reply.
                    if reply.is_err() {
                        log_shell_failure("deep_link_take");
                    }
                    let taken = reply
                        .ok()
                        .and_then(|value| value.as_str().map(str::to_owned));
                    if let Some(target) = deep_link_ack_destination(&url, taken.as_deref()) {
                        navigate.run(target);
                    }
                }),
            );
        });
        invoke_shell(
            "deep_link_take",
            json!({}),
            Box::new(move |reply| {
                // A refused take leaves the queued link for
                // the next reload instead of opening it now;
                // log instead of dropping the failure.
                if reply.is_err() {
                    log_shell_failure("deep_link_take");
                }
                if let Some(target) = reply
                    .ok()
                    .and_then(|value| value.as_str().map(str::to_owned))
                    .and_then(|url| destination_from_deep_link(&url))
                {
                    navigate.run(target);
                }
            }),
        );
        // Context-menu tab actions open their route in a new
        // tab (incognito when the menu item said so, which
        // keeps it out of the session and history like the
        // menu's incognito tab). Anything unmappable is
        // ignored and the current screen stays.
        listen_context_menu(move |payload| {
            if let Some(ContextMenuAction::OpenTab {
                destination,
                incognito,
            }) = context_menu_action(&payload)
            {
                open_tab_at.run((destination, incognito));
            }
        });
        // Live yt-dlp progress: listen first, then take the
        // shell's current list, so a restored queue shows and no
        // snapshot between the two is lost. Both merge into the
        // carrier the downloads screen reads.
        listen_shell_event("yt-dlp-download", move |snapshot| {
            data.update(|data| {
                apply_download_snapshot(data, &snapshot);
            });
        });
        let mut download_list_seq = 0;
        shell_action_seqs.update(|seqs| {
            download_list_seq = shell_action_next_seq(seqs, "download-list");
        });
        invoke_shell(
            "ytdlp_download_list",
            json!({}),
            Box::new(move |reply| {
                // A refused or malformed list would leave the
                // downloads screen showing only the carrier
                // as if the shell queue were empty; banner it
                // like the other shell actions.
                let snapshots = match reply {
                    Ok(Value::Array(snapshots)) => Some(snapshots),
                    _ => None,
                };
                if snapshots.is_none() {
                    log_shell_failure("ytdlp_download_list");
                }
                let latest_seq =
                    shell_action_latest_seq(&shell_action_seqs.get_untracked(), "download-list");
                shell_action_failed.update(|current| {
                    *current = shell_action_failed_after(
                        *current,
                        "download-list",
                        snapshots.is_some(),
                        download_list_seq,
                        latest_seq,
                    );
                });
                if let Some(snapshots) = snapshots {
                    data.update(|data| {
                        for snapshot in &snapshots {
                            apply_download_snapshot(data, snapshot);
                        }
                    });
                }
            }),
        );
        // Closing this window asks first when the confirmation
        // settings say so, like Electron's close handler;
        // declining prevents the close and cancels any tray
        // Close mark through `tray_cancel_closing`. Settings
        // and tab count are read at close time, not captured
        // at startup. Shell-only, like the listeners above:
        // the plain web never intercepts a close.
        listen_close_requested(move || {
            let tab_count = tabs.get_untracked().len();
            let prompt = data.with_untracked(|data| {
                close_prompt(
                    tab_count,
                    data.setting_bool("confirmCloseApp", true),
                    data.setting_bool("confirmCloseWindowWithMultipleTabs", true),
                    data.setting_bool("useTrayIcon", true),
                    data.setting_bool("hideToTrayOnClose", false),
                )
            });
            match prompt {
                Some(prompt) => confirm_close(prompt, tab_count),
                None => true,
            }
        });
    }
    // Whether the last shell tab-session save (or clear)
    // failed, shown as a banner in `main` like the web
    // persist outcome below instead of losing the session
    // silently. Separate from that outcome so neither save
    // path clears the other's banner; a later successful
    // save clears this one. The flag (not a message) is
    // stored, so the banner re-renders through `tr` when
    // the locale changes.
    let shell_session_save_failed = RwSignal::new(false);
    // Saves are issued without waiting for the last reply, so
    // only the newest save's outcome may set the banner: a
    // slow failure must not overwrite a later success.
    let shell_session_save_seq = RwSignal::new(0u64);
    Effect::new(move |previous: Option<String>| {
        let session = tabs_session_value(&tabs.get(), &active_tab.get(), &closed_tabs.get());
        let encoded = session.as_ref().map(Value::to_string).unwrap_or_default();
        if !session_ready.get() {
            // Do not record the placeholder as saved: once the
            // startup load finishes, the unchanged session must
            // still be written once (the Android smoke gate and
            // a first launch with no navigation depend on it).
            return String::new();
        }
        if previous.as_deref() != Some(encoded.as_str()) {
            let seq = shell_session_save_seq.get_untracked() + 1;
            shell_session_save_seq.set(seq);
            let report = move |reply: Result<Value, String>| {
                if shell_session_save_seq.get_untracked() == seq {
                    shell_session_save_failed.set(reply.is_err());
                }
            };
            match session {
                Some(session) => invoke_shell(
                    "tab_session_save",
                    json!({ "session": session }),
                    Box::new(report),
                ),
                // Only incognito or unknown tabs are open:
                // clear the saved session instead of leaving
                // a stale one to restore next startup.
                None => invoke_shell("tab_session_clear", json!({}), Box::new(report)),
            }
        }
        encoded
    });
    // Last save outcome that did not fully persist, shown as a
    // banner in `main` instead of losing state silently. The
    // outcome (not a message) is stored, so the banner text
    // re-renders through `tr` when the locale changes.
    let persist_status = RwSignal::new(None::<crate::persist::SaveOutcome>);
    if persist_enabled {
        // Save on change, skipping rewrites of the same
        // document; the first run also migrates a legacy
        // document forward. On the plain web the effect also
        // tracks the tab strip, so opening, closing, switching,
        // or navigating a tab saves the whole document with the
        // new session; in the Tauri shell tabs persist through
        // `tab_session_save` above and the loaded web session
        // rides along unchanged. It also tracks the route fetch
        // cache: a settled Home/Subscriptions fetch has just
        // refreshed the feed cache's rows and validators, which
        // only this save writes to `localStorage`.
        Effect::new(move |_| {
            let _ = fetch_cache.get();
            if web_tabs {
                crate::persist::set_tab_state(persisted_tab_state(&tabs.get(), &active_tab.get()));
                // Track the closed stack too: closing or
                // reopening a tab saves the new stack, so
                // reopen survives a reload on the plain web.
                crate::persist::set_closed_tab_state(persisted_closed_tabs(&closed_tabs.get()));
            }
            // Track data changes without cloning/encoding per
            // change; queue_save debounces bursts into one
            // encode + write and flushes on page hide. The
            // read folds in the still-unmerged pending watch
            // extras, so this save replacing a queued
            // pending-watch save (or flushing after one) never
            // writes a document without their notes/stats.
            data.with(|_| ());
            crate::persist::queue_save(
                move || document_with_pending(data.get_untracked(), &current_pending_watch()),
                move |outcome| {
                    persist_status.set(match outcome {
                        crate::persist::SaveOutcome::Saved => None,
                        other => Some(other),
                    });
                },
            );
        });
    }
    // Reveal the active tab in the strip whenever it changes
    // or the strip grows: session restore and a new tab at
    // the end can otherwise leave it off-screen to the right.
    Effect::new(move |_| {
        let _ = tabs.with(|open| open.len());
        reveal_active_tab(&active_tab.get());
    });

    view! {
        <div class="app">
            <a
                class="skip-link"
                href="#main-content"
                on:click=move |event: leptos::ev::MouseEvent| {
                    // The hash router would eat #main-content as a
                    // destination; focus the main region instead.
                    event.prevent_default();
                    focus_main_content();
                }
            >
                {move || {
                    crate::i18n::tr("Global.Skip to main content", "Skip to main content")
                }}
            </a>
            {top_header(navigate)}
            <nav
                class="side-nav"
                aria-label=move || crate::i18n::tr("Global.Main navigation", "Main")
            >
                <div class="nav-section" aria-hidden="true">{YOUTUBE_SECTION_LABEL}</div>
                {NAV_ITEMS[..=PLATFORM_MENU_AFTER]
                    .iter()
                    .map(|(label, target)| {
                        nav_button(label, target.clone(), destination, navigate)
                    })
                    .collect_view()}
                {platform_menu(destination, navigate, open_menu)}
                {NAV_ITEMS[PLATFORM_MENU_AFTER + 1..]
                    .iter()
                    .map(|(label, target)| {
                        nav_button(label, target.clone(), destination, navigate)
                    })
                    .collect_view()}
                {nav_more_menu(destination, navigate, open_menu)}
            </nav>
            <main id="main-content" tabindex="-1">
                {move || {
                    load_notice.map(|notice| {
                        let message = match notice {
                            crate::persist::LoadNotice::CorruptPreserveFailed => {
                                crate::i18n::tr(
                                    "Global.Storage Corrupt State Not Preserved",
                                    "Your saved state was corrupt and could not be preserved (storage full or blocked), so it will be replaced with defaults.",
                                )
                            }
                        };
                        view! {
                            <p class="persist-banner" role="alert">{message}</p>
                        }
                    })
                }}
                {move || {
                    use crate::persist::SaveOutcome;
                    persist_status.get().map(|outcome| {
                        // Keys follow the skip-link pattern: the
                        // English fallback renders until the
                        // locale files carry these strings.
                        let message = match outcome {
                            SaveOutcome::SavedTrimmed => crate::i18n::tr(
                                "Global.Storage Full Trimmed",
                                "Storage is full: older history was trimmed to save your settings.",
                            ),
                            SaveOutcome::SavedMinimal => crate::i18n::tr(
                                "Global.Storage Full Minimal",
                                "Storage is full: history and feed cache were dropped to save your settings.",
                            ),
                            SaveOutcome::Conflict => crate::i18n::tr(
                                "Global.Storage Changed In Another Tab",
                                "This app changed in another tab. Reload to keep that state; changes here are not being saved.",
                            ),
                            SaveOutcome::Failed => crate::i18n::tr(
                                "Global.Storage Save Failed",
                                "Your changes could not be saved (storage full or blocked).",
                            ),
                            SaveOutcome::Saved => String::new(),
                        };
                        view! {
                            <p class="persist-banner" role="alert">{message}</p>
                        }
                    })
                }}
                {move || {
                    shell_session_save_failed.get().then(|| {
                        // Same key pattern as the persist
                        // banner above: the English fallback
                        // renders until the locale files carry
                        // this string.
                        let message = crate::i18n::tr(
                            "Global.Tab Session Save Failed",
                            "Your open tabs could not be saved, so they may not be restored next time.",
                        );
                        view! {
                            <p class="persist-banner" role="alert">{message}</p>
                        }
                    })
                }}
                {move || {
                    shell_session_load_failed.get().then(|| {
                        // Same key pattern as the banners above.
                        let message = crate::i18n::tr(
                            "Global.Tab Session Load Failed",
                            "Your saved tabs could not be loaded, so they were not restored.",
                        );
                        view! {
                            <p class="persist-banner" role="alert">{message}</p>
                        }
                    })
                }}
                {move || {
                    shell_session_clear_failed.get().then(|| {
                        let message = crate::i18n::tr(
                            "Global.Tab Session Clear Failed",
                            "Your saved tabs could not be cleared, so they may come back next time.",
                        );
                        view! {
                            <p class="persist-banner" role="alert">{message}</p>
                        }
                    })
                }}
                {move || {
                    // Same key pattern as the banners above:
                    // the kind (not a message) is stored, so
                    // the text re-renders through `tr` when
                    // the locale changes.
                    shell_action_failed.get().map(|kind| {
                        let message = match kind {
                            "tray-setting" => crate::i18n::tr(
                                "Global.Tray Setting Failed",
                                "That tray setting could not be applied by the shell, so the tray may not follow it yet.",
                            ),
                            "sync-deletion" => crate::i18n::tr(
                                "Global.Sync Deletion Choice Failed",
                                "Your sync deletion choice could not be sent to the shell, so it was not applied and may be asked again.",
                            ),
                            "download-list" => crate::i18n::tr(
                                "Global.Download List Failed",
                                "Your downloads could not be loaded from the shell, so the downloads list may be incomplete.",
                            ),
                            _ => crate::i18n::tr(
                                "Global.Shell Action Failed",
                                "That action could not be completed by the shell.",
                            ),
                        };
                        view! {
                            <p class="persist-banner" role="alert">{message}</p>
                        }
                    })
                }}
                {move || {
                    // Same key pattern as the banners above:
                    // the English fallback renders until the
                    // locale files carry this string. Hidden
                    // again as soon as a tab closes, even if
                    // the flag was never cleared.
                    (tab_limit_reached.get() && tabs.get().len() >= MAX_SESSION_TABS).then(|| {
                        let message = crate::i18n::tr_format(
                            "Global.Tab Limit Reached",
                            "Tab limit reached ({count} tabs). Close a tab to open another.",
                            &[("count", &MAX_SESSION_TABS.to_string())],
                        );
                        view! {
                            <p class="persist-banner" role="alert">{message}</p>
                        }
                    })
                }}
                <div
                    class="tab-bar"
                    class:single-tab=move || tabs.get().len() <= 1
                    role="tablist"
                    aria-label=move || crate::i18n::tr("CommandPalette.Groups.Tabs", "Tabs")
                    style="display:flex;gap:4px;align-items:center;overflow-x:auto;margin-bottom:12px"
                >
                    {move || {
                        tabs.get()
                            .into_iter()
                            .map(|tab| {
                                let title = if tab.incognito {
                                    format!(
                                        "{} ({})",
                                        tab.display_title(),
                                        crate::i18n::tr("Incognito Tab", "incognito")
                                    )
                                } else {
                                    tab.display_title()
                                };
                                let close_label = crate::i18n::tr_format(
                                    "Global.Close Tab",
                                    "Close tab {title}",
                                    &[("title", &title)],
                                );
                                let pin_label = if tab.pinned {
                                    crate::i18n::tr_format(
                                        "Global.Unpin Tab",
                                        "Unpin tab {title}",
                                        &[("title", &title)],
                                    )
                                } else {
                                    crate::i18n::tr_format(
                                        "Global.Pin Tab",
                                        "Pin tab {title}",
                                        &[("title", &title)],
                                    )
                                };
                                let pinned = tab.pinned;
                                let pin_id = tab.id.clone();
                                let id = tab.id.clone();
                                let selected_id = tab.id.clone();
                                let style_id = tab.id.clone();
                                let close_id = tab.id.clone();
                                let key_id = tab.id.clone();
                                let button_id = format!("tab-button-{}", tab.id);
                                let item_id = format!("tab-item-{}", tab.id);
                                view! {
                                    <span id=item_id style="display:inline-flex;align-items:center;gap:2px;white-space:nowrap">
                                        <button
                                            type="button"
                                            id=button_id
                                            role="tab"
                                            aria-selected=move || {
                                                (active_tab.get() == selected_id).to_string()
                                            }
                                            tabindex=move || {
                                                if active_tab.get() == key_id { "0" } else { "-1" }
                                            }
                                            style=move || {
                                                if active_tab.get() == style_id {
                                                    "font-weight:700"
                                                } else {
                                                    "font-weight:400"
                                                }
                                            }
                                            on:click=move |_| activate_tab.run(id.clone())
                                            on:keydown=move |event: leptos::ev::KeyboardEvent| {
                                                // APG tab pattern: arrows move
                                                // and activate, Home/End jump.
                                                let open = tabs.get_untracked();
                                                let Some(index) = open
                                                    .iter()
                                                    .position(|tab| tab.id == active_tab.get_untracked())
                                                else {
                                                    return;
                                                };
                                                let next = match event.key().as_str() {
                                                    "ArrowRight" => (index + 1) % open.len(),
                                                    "ArrowLeft" => {
                                                        (index + open.len() - 1) % open.len()
                                                    }
                                                    "Home" => 0,
                                                    "End" => open.len() - 1,
                                                    _ => return,
                                                };
                                                event.prevent_default();
                                                let next_id = open[next].id.clone();
                                                activate_tab.run(next_id.clone());
                                                focus_tab_button(&next_id);
                                            }
                                        >
                                            {title}
                                        </button>
                                        <button
                                            type="button"
                                            aria-label=pin_label
                                            aria-pressed=pinned.to_string()
                                            on:click=move |_| {
                                                let pin_id = pin_id.clone();
                                                tabs.update(|open| {
                                                    toggle_tab_pinned(open, &pin_id);
                                                });
                                            }
                                        >
                                            {if pinned { "\u{1f4cc}" } else { "\u{1f4cd}" }}
                                        </button>
                                        <button
                                            type="button"
                                            aria-label=close_label
                                            on:click=move |_| close_one_tab.run(close_id.clone())
                                        >
                                            "×"
                                        </button>
                                    </span>
                                }
                            })
                            .collect_view()
                    }}
                    <button
                        type="button"
                        aria-label=move || crate::i18n::tr("New Tab", "New tab")
                        on:click=move |_| open_new_tab.run(Destination::Route(Route::Home))
                    >
                        "+"
                    </button>
                </div>
                {move || {
                    render_destination(
                        destination.get(),
                        data,
                        navigate,
                        fetch_cache,
                        comments_cache,
                        comments_sort_newest,
                        comment_replies_cache,
                        sponsor_cache,
                        live_chat_cache,
                        attestation_cache,
                        channel_search_cache,
                        invidious_instances,
                        applied_theme,
                        pairing_state,
                        sync_deletion,
                        trending_tab,
                        tabs.get()
                            .iter()
                            .find(|tab| tab.id == active_tab.get())
                            .is_some_and(|tab| tab.incognito),
                        persist_enabled,
                        persist_status,
                        shell_action_failed,
                        shell_action_seqs,
                    )
                }}
            </main>
            <crate::screens::soundcloud_player::ScBottomBar/>
        </div>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn autoplay_host_config_defaults_clamps_and_reads_settings() {
        // Vue defaults: playNextVideo off, defaultInterval 5.
        assert_eq!(
            autoplay_host_config(&AppData::default()),
            AutoplayHostConfig {
                autoplay_next: false,
                interval_secs: 5.0,
            }
        );
        let mut data = AppData::default();
        data.settings.insert("playNextVideo".into(), json!(true));
        data.settings.insert("defaultInterval".into(), json!(0));
        assert_eq!(
            autoplay_host_config(&data),
            AutoplayHostConfig {
                autoplay_next: true,
                interval_secs: 0.0,
            }
        );
        // Numeric text reads; out-of-range clamps to the Settings
        // range; junk keeps the default instead of disabling.
        data.settings
            .insert("defaultInterval".into(), json!(" 12.5 "));
        assert_eq!(autoplay_host_config(&data).interval_secs, 12.5);
        data.settings.insert("defaultInterval".into(), json!(999));
        assert_eq!(autoplay_host_config(&data).interval_secs, 60.0);
        data.settings.insert("defaultInterval".into(), json!(-3));
        assert_eq!(autoplay_host_config(&data).interval_secs, 0.0);
        data.settings
            .insert("defaultInterval".into(), json!("soon"));
        assert_eq!(autoplay_host_config(&data).interval_secs, 5.0);
    }

    #[test]
    fn sabr_mint_request_only_for_sabr_with_mint_data() {
        // App-local spellings: a mint request only forms with
        // the vendored bgutils asset, never a remote URL.
        let urls = json!({
            "botguard": "./bgutils/botguard.js",
            "utils": "./bgutils/utils.js",
            "webpo": "./bgutils/webpo.js",
        });
        let doc = json!({
            "videoId": "v1",
            "playbackRoute": "sabr",
            "serverAbrStreamingUrl": "https://example.invalid/sabr",
            "initialAttestationData": { "R": { "bgChallenge": {} } },
            "ytConfig": { "EVENT_ID": "e1" },
        });
        // bgutilsUrls split across the settings carrier and the
        // host injection fill in per key; context falls back to
        // the settings Innertube session.
        let mut data = AppData::default();
        data.settings.insert(
            "bgutilsUrls".into(),
            json!({ "botguard": "./bgutils/botguard.js" }),
        );
        let host = json!({
            "utils": "./bgutils/utils.js",
            "webpo": "./bgutils/webpo.js",
        });
        let request = sabr_mint_request_from(&data, Some(&doc), "v1", Some(&host))
            .expect("SABR doc with mint data builds a request");
        assert_eq!(request.video_id, "v1");
        assert_eq!(request.bgutils_urls.botguard, urls["botguard"]);
        assert_eq!(request.bgutils_urls.utils, urls["utils"]);
        assert_eq!(request.bgutils_urls.webpo, urls["webpo"]);
        assert_eq!(request.context["client"]["clientName"], "WEB");
        assert_eq!(request.yt_config["EVENT_ID"], "e1");

        // The config merge the player path stamps onto the watch
        // document: settings win per key over the host injection,
        // values trim, and junk drops. This native build is not
        // the Tauri shell, so keys no source configures fall
        // back to the vendored dist bundle instead of staying
        // absent; a configured key still wins over the bundle.
        assert_eq!(bgutils_urls_config(&data, Some(&host)), Some(urls.clone()));
        let local = json!({
            "botguard": "./bgutils/botguard.js",
            "utils": "./bgutils/utils.js",
            "webpo": "./bgutils/webpo.js",
        });
        let mut junk = AppData::default();
        junk.settings.insert(
            "bgutilsUrls".into(),
            json!({ "botguard": "  ", "extra": "https://example.invalid/x.js" }),
        );
        assert_eq!(bgutils_urls_config(&junk, None), Some(local.clone()));
        assert_eq!(bgutils_urls_config(&AppData::default(), None), Some(local));
        assert_eq!(
            bgutils_urls_config(&data, None),
            Some(json!({
                "botguard": "./bgutils/botguard.js",
                "utils": "./bgutils/utils.js",
                "webpo": "./bgutils/webpo.js",
            }))
        );
        // In the Tauri shell (`plain_web` off) there is no
        // relative fallback: unconfigured keys stay absent and
        // no source at all stays `None`, because the shell's
        // mint validation would refuse `./bgutils/<key>.js`.
        assert_eq!(
            bgutils_urls_config_for(&AppData::default(), None, false),
            None
        );
        assert_eq!(
            bgutils_urls_config_for(&data, None, false),
            Some(json!({ "botguard": "./bgutils/botguard.js" }))
        );

        // Not SABR, no document, and missing mint data all stay
        // None, however complete the rest is.
        let mut direct = doc.clone();
        direct["playbackRoute"] = json!("direct");
        direct["bgutilsUrls"] = urls.clone();
        assert!(sabr_mint_request_from(&data, Some(&direct), "v1", Some(&host)).is_none());
        assert!(sabr_mint_request_from(&data, None, "v1", Some(&host)).is_none());
        let mut bare = doc.clone();
        bare.as_object_mut()
            .unwrap()
            .remove("initialAttestationData");
        bare["bgutilsUrls"] = urls.clone();
        assert!(sabr_mint_request_from(&data, Some(&bare), "v1", None).is_none());
        // No settings or host source at all still mints on the
        // plain web: every key takes the vendored dist bundle.
        let request = sabr_mint_request_from(&AppData::default(), Some(&doc), "v1", None)
            .expect("plain-web bundle fallback builds a request");
        assert_eq!(request.bgutils_urls.botguard, "./bgutils/botguard.js");
        assert_eq!(request.bgutils_urls.utils, "./bgutils/utils.js");
        assert_eq!(request.bgutils_urls.webpo, "./bgutils/webpo.js");

        // Without a playbackRoute, a SABR URL alone marks the
        // session active; an empty sabrData does not.
        let mut unrouted = doc.clone();
        unrouted.as_object_mut().unwrap().remove("playbackRoute");
        unrouted["bgutilsUrls"] = urls;
        assert!(sabr_mint_request_from(&data, Some(&unrouted), "", None).is_some());
        unrouted
            .as_object_mut()
            .unwrap()
            .remove("serverAbrStreamingUrl");
        unrouted["sabrData"] = json!({});
        assert!(sabr_mint_request_from(&data, Some(&unrouted), "v1", None).is_none());

        // A document carrying every mint field itself needs no
        // settings/host fallback. Its session values reach the
        // mint call, but never `Debug` output; a stray top-level
        // PO token is not carried into the request at all.
        let mut full = doc.clone();
        // App-local spellings, so the Tauri invoke args below
        // pass the shell-rule validation a remote URL fails.
        full["bgutilsUrls"] = json!({
            "botguard": "tauri://localhost/bgutils/botguard.js",
            "utils": "tauri://localhost/bgutils/utils.js",
            "webpo": "tauri://localhost/bgutils/webpo.js",
        });
        full["initialAttestationData"] =
            json!({ "R": { "bgChallenge": {} }, "T": "attestation-secret" });
        full["context"] = json!({ "client": { "visitorData": "visitor-secret" } });
        full["ytConfig"] = json!({ "EVENT_ID": "event-secret" });
        full["poToken"] = json!("token-secret");
        let request = sabr_mint_request_from(&AppData::default(), Some(&full), "v1", None)
            .expect("full SABR doc builds a request without fallbacks");
        for printed in [format!("{request:?}"), format!("{request:#?}")] {
            for secret in [
                "attestation-secret",
                "visitor-secret",
                "event-secret",
                "token-secret",
            ] {
                assert!(!printed.contains(secret), "{printed}");
            }
            assert!(printed.contains("<redacted>"), "{printed}");
        }
        assert!(!request
            .bridge_options()
            .to_string()
            .contains("token-secret"));
        assert!(!request
            .tauri_invoke_args(None)
            .unwrap()
            .to_string()
            .contains("token-secret"));

        // Empty or shapeless attestation is no attestation,
        // however complete the bgutils URLs are.
        for attestation in [
            json!({}),
            json!({ "R": null }),
            json!({ "R": "challenge" }),
            json!(null),
            json!("challenge"),
        ] {
            let mut empty = full.clone();
            empty["initialAttestationData"] = attestation;
            assert!(
                sabr_mint_request_from(&AppData::default(), Some(&empty), "v1", None).is_none(),
                "attestation {} must not mint",
                empty["initialAttestationData"]
            );
        }

        // Empty bgutils values in every source configure
        // nothing (missing keys, blank/whitespace text, and
        // non-strings), so on the plain web each key falls
        // through to the vendored dist bundle.
        for bgutils in [
            json!({}),
            json!({ "botguard": "", "utils": " ", "webpo": null }),
            json!({ "botguard": 1, "utils": true, "webpo": [] }),
        ] {
            let mut empty = full.clone();
            empty["bgutilsUrls"] = bgutils;
            let request =
                sabr_mint_request_from(&AppData::default(), Some(&empty), "v1", Some(&json!({})))
                    .unwrap_or_else(|| {
                        panic!(
                            "bgutilsUrls {} must fall back to the bundle",
                            empty["bgutilsUrls"]
                        )
                    });
            assert_eq!(request.bgutils_urls.botguard, "./bgutils/botguard.js");
            assert_eq!(request.bgutils_urls.utils, "./bgutils/utils.js");
            assert_eq!(request.bgutils_urls.webpo, "./bgutils/webpo.js");
        }

        // Blank document keys fall through per key to settings,
        // then host; a filled document key wins over both.
        let mut split = full.clone();
        split["bgutilsUrls"] = json!({
            "botguard": " ./bgutils/botguard.js ",
            "utils": " ",
            "webpo": "",
        });
        let mut settings = AppData::default();
        settings.settings.insert(
            "bgutilsUrls".into(),
            json!({
                "botguard": "bgutils/botguard.js",
                "utils": "bgutils/utils.js",
            }),
        );
        let host = json!({ "webpo": "/bgutils/webpo.js" });
        let request = sabr_mint_request_from(&settings, Some(&split), "v1", Some(&host))
            .expect("blank keys fall back per key");
        assert_eq!(request.bgutils_urls.botguard, "./bgutils/botguard.js");
        assert_eq!(request.bgutils_urls.utils, "bgutils/utils.js");
        assert_eq!(request.bgutils_urls.webpo, "/bgutils/webpo.js");
    }

    #[test]
    fn attestation_produce_merge_fills_sabr_mint_request() {
        // A bare SABR /player document: no attestation, no
        // ytConfig, so no mint request until produced data lands.
        let bare = json!({
            "videoId": "v1",
            "playbackRoute": "sabr",
            "serverAbrStreamingUrl": "https://example.invalid/sabr",
            "bgutilsUrls": {
                "botguard": "./bgutils/botguard.js",
                "utils": "./bgutils/utils.js",
                "webpo": "./bgutils/webpo.js",
            },
        });
        assert!(attestation_needed(&bare));
        assert!(sabr_mint_request_from(&AppData::default(), Some(&bare), "v1", None).is_none());

        // The shell reply merges in and the mint request fills.
        let produced = json!({
            "initialAttestationData": { "R": { "bgChallenge": {} }, "T": "token" },
            "ytConfig": { "EVENT_ID": "e1" },
            "context": { "client": { "visitorData": "visitor" } },
        });
        let merged = merge_attestation(&bare, &produced);
        assert!(!attestation_needed(&merged));
        let request = sabr_mint_request_from(&AppData::default(), Some(&merged), "v1", None)
            .expect("merged attestation builds a mint request");
        assert_eq!(request.yt_config["EVENT_ID"], "e1");
        assert_eq!(request.context["client"]["visitorData"], "visitor");

        // Snake_case reply keys and a bare attestation object
        // merge the same way.
        let snake = merge_attestation(
            &bare,
            &json!({
                "initial_attestation_data": { "R": {} },
                "yt_config": { "EVENT_ID": "e2" },
            }),
        );
        assert_eq!(snake["ytConfig"]["EVENT_ID"], "e2");
        assert!(attestation_usable(snake.get("initialAttestationData")));
        let raw = merge_attestation(&bare, &json!({ "R": { "bgChallenge": {} } }));
        assert!(attestation_usable(raw.get("initialAttestationData")));

        // Usable document values win; junk produced values and
        // non-SABR documents change nothing.
        let mut full = merged.clone();
        full["ytConfig"] = json!({ "EVENT_ID": "doc" });
        assert_eq!(
            merge_attestation(&full, &produced)["ytConfig"]["EVENT_ID"],
            "doc"
        );
        assert_eq!(
            merge_attestation(&bare, &json!({ "ytConfig": "junk" })),
            bare
        );
        let mut direct = bare.clone();
        direct["playbackRoute"] = json!("direct");
        assert!(!attestation_needed(&direct));
        // Shapeless attestation counts as missing; attestation
        // without ytConfig still needs the producer.
        let mut shapeless = bare.clone();
        shapeless["initialAttestationData"] = json!({ "R": null });
        shapeless["ytConfig"] = json!({});
        assert!(attestation_needed(&shapeless));
        shapeless["initialAttestationData"] = json!({ "R": {} });
        assert!(!attestation_needed(&shapeless));
        shapeless.as_object_mut().unwrap().remove("ytConfig");
        assert!(attestation_needed(&shapeless));

        // No shell in this native build (the plain-web case):
        // no invoke, no cache entry, the document stands and
        // the mint request stays None without an error.
        let cache: AttestationCache = RwSignal::new(None);
        assert_eq!(attestation_merged_doc(cache, &bare, "v1", "en-US"), None);
        assert!(cache.get_untracked().is_none());
    }

    #[test]
    fn attestation_failure_codes_retry_and_expiry() {
        // Every shell message maps to a fixed code; error text
        // carrying session material or a URL never survives
        // into the code, whatever else it says.
        for (error, code) in [
            (
                "po-token/unsupported-platform: Android WebView has no incognito mode, \
                 so no isolated mint session exists; play without a PO token",
                "attestation-unsupported",
            ),
            (
                "YouTube blocked the watch page request (HTTP 403)",
                "attestation-blocked",
            ),
            ("attestation request timed out", "attestation-timeout"),
            (
                "attestation request failed (network error)",
                "attestation-network",
            ),
            ("attestation fetch already in progress", "attestation-busy"),
            ("invalid video id", "attestation-invalid-input"),
            ("invalid locale", "attestation-invalid-input"),
            (
                "attestation data has no bgChallenge object",
                "attestation-unusable",
            ),
            (
                "attestation result exceeds the size limit",
                "attestation-too-large",
            ),
            ("attestation protocol error", "attestation-protocol"),
            (
                "YouTube returned HTTP 500 for the watch page",
                "attestation-http",
            ),
            ("attestation fetch failed", "attestation-failed"),
            (
                "boom token-secret https://example.invalid/att?x=1",
                "attestation-failed",
            ),
        ] {
            assert_eq!(attestation_failure_code(error), code, "{error}");
            assert!(!code.contains("token-secret") && !code.contains("example.invalid"));
        }

        // A reply is Ready only when merging it fills the gap;
        // junk and partial replies are failures with the attempt
        // count kept, so they cannot block later attempts.
        let bare = json!({
            "playbackRoute": "sabr",
            "serverAbrStreamingUrl": "https://example.invalid/sabr",
        });
        let ready = attestation_reply_state(
            Ok(json!({
                "initialAttestationData": { "R": {} },
                "ytConfig": {},
            })),
            &bare,
            1,
        );
        assert!(matches!(ready, AttestationState::Ready(_)));
        for reply in [
            Ok(json!({ "ytConfig": {} })),
            Ok(json!({ "initialAttestationData": { "R": {} } })),
            Ok(json!("junk")),
            Err("blocked token-secret".to_owned()),
        ] {
            let expected = if reply.is_err() {
                "attestation-blocked"
            } else {
                "attestation-unusable"
            };
            assert!(matches!(
                attestation_reply_state(reply, &bare, 2),
                AttestationState::Failed { code, attempts: 2 } if code == expected
            ));
        }
        // The gap decides: attestation already present, a
        // ytConfig-only reply fills the rest and is Ready.
        let mut needs_config = bare.clone();
        needs_config["initialAttestationData"] = json!({ "R": {} });
        assert!(matches!(
            attestation_reply_state(Ok(json!({ "ytConfig": {} })), &needs_config, 1),
            AttestationState::Ready(_)
        ));

        // Starting is bounded and never automatic after a
        // failure: only a fresh entry or the user's retry
        // within the attempt cap starts an ask.
        assert_eq!(attestation_start_attempt(None), Some(1));
        assert_eq!(
            attestation_start_attempt(Some(&AttestationState::Retry { attempts: 2 })),
            Some(3)
        );
        for state in [
            AttestationState::Retry {
                attempts: ATTESTATION_MAX_ATTEMPTS,
            },
            AttestationState::Pending { attempts: 1 },
            AttestationState::Ready(json!({})),
            AttestationState::Failed {
                code: "attestation-blocked",
                attempts: 1,
            },
        ] {
            assert_eq!(attestation_start_attempt(Some(&state)), None);
        }

        // The notice names the code for its own video only,
        // with retry offered until the cap.
        let failed = |attempts| {
            Some((
                "v1".to_owned(),
                AttestationState::Failed {
                    code: "attestation-blocked",
                    attempts,
                },
            ))
        };
        assert_eq!(
            attestation_failure(failed(1).as_ref(), "v1"),
            Some(("attestation-blocked", true))
        );
        assert_eq!(
            attestation_failure(failed(ATTESTATION_MAX_ATTEMPTS).as_ref(), "v1"),
            Some(("attestation-blocked", false))
        );
        assert_eq!(attestation_failure(failed(1).as_ref(), "v2"), None);
        assert_eq!(attestation_failure(None, "v1"), None);

        // Unsupported platform (mobile, no mint window): the
        // reply lands as a coded state that blocks re-asking
        // this visit, but renders no failure notice and no
        // retry; the tokenless fallback notice covers it.
        let unsupported = attestation_reply_state(
            Err("po-token/unsupported-platform: play without a PO token".to_owned()),
            &bare,
            1,
        );
        assert!(matches!(
            unsupported,
            AttestationState::Failed {
                code: "attestation-unsupported",
                attempts: 1
            }
        ));
        assert_eq!(attestation_start_attempt(Some(&unsupported)), None);
        let cached = Some(("v1".to_owned(), unsupported));
        assert_eq!(attestation_failure(cached.as_ref(), "v1"), None);

        // Leaving the failed video expires the failure so the
        // next visit retries; staying, an in-flight ask, and a
        // ready answer never expire.
        assert!(attestation_failure_expired(failed(1).as_ref(), None));
        assert!(attestation_failure_expired(failed(1).as_ref(), Some("v2")));
        assert!(!attestation_failure_expired(failed(1).as_ref(), Some("v1")));
        for state in [
            AttestationState::Pending { attempts: 1 },
            AttestationState::Ready(json!({})),
            AttestationState::Retry { attempts: 1 },
        ] {
            let cached = Some(("v1".to_owned(), state));
            assert!(!attestation_failure_expired(cached.as_ref(), None));
        }
        assert!(!attestation_failure_expired(None, None));
    }

    #[test]
    fn external_commands_mount_single_host_and_unmount_on_stop() {
        use crate::player::BridgeCommand;
        let embed = BridgeCommand::LoadExternal {
            video_id: "ext1".into(),
            url: "https://player.example.test/embed/ext1".into(),
            embed: true,
            mime_type: None,
            start_time: 30.0,
            autoplay: true,
        };
        assert_eq!(
            external_host_command(&embed),
            json!({
                "type": "mountExternal",
                "containerId": "player-bridge",
                "url": "https://player.example.test/embed/ext1",
                "embed": true,
                "mimeType": null,
                "startTime": 30.0,
                "autoplay": true,
            })
        );
        let direct = BridgeCommand::LoadExternal {
            video_id: "ext2".into(),
            url: "https://cdn.example.test/movie.mp4".into(),
            embed: false,
            mime_type: Some("video/mp4".into()),
            start_time: 0.0,
            autoplay: true,
        };
        let mounted = external_host_command(&direct);
        assert_eq!(mounted["type"], "mountExternal");
        assert_eq!(mounted["embed"], false);
        assert_eq!(mounted["mimeType"], "video/mp4");
        assert_eq!(
            external_host_command(&BridgeCommand::Stop),
            json!({ "type": "unmountExternal" })
        );
        // Direct-stream toggles pass through to the attached player.
        assert_eq!(
            external_host_command(&BridgeCommand::Pause),
            json!({ "type": "pause" })
        );
    }

    #[test]
    fn queued_embed_flush_passes_the_dispatch_guard() {
        let origin = "https://app.example.test";
        let mount = |url: &str, embed: bool| {
            json!({ "type": "mountExternal", "url": url, "embed": embed }).to_string()
        };
        // A cross-origin embed page flushes; same-origin,
        // non-http(s), and host-less embeds are refused, in both
        // the host shape and the raw command shape.
        assert!(!queued_embed_refused(
            &mount("https://player.example.test/embed/ext1", true),
            origin
        ));
        assert!(queued_embed_refused(
            &mount("https://app.example.test/embed/ext1", true),
            origin
        ));
        assert!(queued_embed_refused(
            &mount("javascript:alert(1)", true),
            origin
        ));
        assert!(queued_embed_refused(&mount("https:///embed", true), origin));
        assert!(queued_embed_refused(
            &json!({ "type": "loadExternal", "embed": true }).to_string(),
            origin
        ));
        // Direct streams (including the inline DASH manifest) and
        // non-load commands are not the guard's business.
        assert!(!queued_embed_refused(
            &mount("data:application/dash+xml,%3CMPD%2F%3E", false),
            origin
        ));
        assert!(!queued_embed_refused(
            &json!({ "type": "pause" }).to_string(),
            origin
        ));
        assert!(!queued_embed_refused("not json", origin));
    }

    #[test]
    fn twitch_shell_state_reads_carrier_account_without_token() {
        // Signed out by default, and off the shell (this host
        // build, like the plain web) the account callbacks stay
        // `None`: the screens show their not-wired states.
        // Following is a local setting, so its toggle is wired
        // and no carrier list is a known not-following.
        let data = RwSignal::new(AppData::default());
        let state = twitch_shell_state(data, Some("someone"));
        assert!(state.signals.account.get_untracked().is_none());
        assert!(state.signals.pending.get_untracked().is_none());
        assert!(state.signals.rewards.get_untracked().is_none());
        assert!(state.on_send.is_none() && state.on_redeem.is_none());
        assert!(state.on_sign_in.is_none() && state.on_sign_out.is_none());
        // Nothing is verified live or in flight on the plain web,
        // and no retry pretends a shell command can rerun here.
        assert!(!state.signals.live_verified.get_untracked());
        assert_eq!(
            state.signals.account_action.get_untracked(),
            TwitchActionState::default()
        );
        assert!(state.on_account_retry.is_none());
        assert!(state.on_retry_rewards.is_none());
        assert_eq!(state.signals.following.get_untracked(), Some(false));
        let on_follow = state.on_follow.expect("plain-web follow toggle");
        on_follow.run(("someone".to_owned(), true));
        assert_eq!(state.signals.following.get_untracked(), Some(true));
        assert_eq!(
            twitch_following_from_data(&data.get_untracked(), "someone"),
            Some(true)
        );
        on_follow.run(("someone".to_owned(), false));
        assert_eq!(state.signals.following.get_untracked(), Some(false));
        assert_eq!(
            twitch_following_from_data(&data.get_untracked(), "someone"),
            Some(false)
        );

        // The Vue store shape: a JSON string. Identity crosses,
        // the token does not (the account type has no field for
        // it), and a non-https avatar drops.
        let mut data = AppData::default();
        data.settings.insert(
            "twitchAccount".into(),
            json!(json!({
                "accessToken": "abcdefghijklmnopqrstuvwxyz0123456789",
                "id": "12345",
                "login": "someone",
                "name": "Some One",
                "avatar": "http://example.invalid/avatar.png",
                "signInId": "sign-in-1",
            })
            .to_string()),
        );
        let account = twitch_account_from_data(&data).expect("signed in");
        assert_eq!(account.id, "12345");
        assert_eq!(account.login, "someone");
        assert_eq!(account.name, "Some One");
        assert_eq!(account.avatar, None);

        // Object shape from the shell, name falling back to login.
        data.settings.insert(
            "twitchAccount".into(),
            json!({
                "accessToken": "abcdefghijklmnopqrstuvwxyz0123456789",
                "id": "12345",
                "login": "someone",
                "avatar": "https://example.invalid/avatar.png",
            }),
        );
        let account = twitch_account_from_data(&data).expect("signed in");
        assert_eq!(account.name, "someone");
        assert_eq!(
            account.avatar.as_deref(),
            Some("https://example.invalid/avatar.png")
        );

        // `null`, a malformed token, and a missing login are all
        // signed out, never a half account.
        for value in [
            json!("null"),
            json!({ "accessToken": "short", "id": "1", "login": "someone" }),
            json!({
                "accessToken": "abcdefghijklmnopqrstuvwxyz0123456789",
                "id": "12345",
            }),
            json!("not json"),
        ] {
            data.settings.insert("twitchAccount".into(), value);
            assert!(twitch_account_from_data(&data).is_none());
        }

        // A shell status answer carries identity without a token,
        // and a pending sign-in carries the code to show, never
        // the device code.
        let mut data = AppData::default();
        let identity = twitch_account_identity(&json!({
            "id": "12345",
            "login": "someone",
            "avatar": "https://example.invalid/avatar.png",
        }))
        .expect("identity");
        assert_eq!(identity.login, "someone");
        assert_eq!(identity.name, "someone");
        assert!(twitch_account_identity(&Value::Null).is_none());
        assert!(twitch_account_identity(&json!({ "login": "someone" })).is_none());
        let pending = twitch_pending_from_value(&json!({
            "userCode": "ABCD-EFGH",
            "signInUrl": "https://www.twitch.tv/activate",
            "interval": 5,
        }))
        .expect("pending");
        assert_eq!(pending.user_code, "ABCD-EFGH");
        assert!(twitch_pending_from_value(&json!({
            "userCode": "ABCD-EFGH",
            "signInUrl": "http://example.invalid/activate",
        }))
        .is_none());
        assert_eq!(twitch_poll_interval_secs(&json!({ "interval": 7 })), 7.0);
        assert_eq!(twitch_poll_interval_secs(&Value::Null), 5.0);

        // Validate on panel open: an account in the answer is
        // verified, an account status saw and validate no longer
        // names has ended (and says sign-in is offered again),
        // never having one is plain signed out, and a pending
        // code is neither ended nor signed out.
        let verified = json!({
            "signedIn": true,
            "account": { "id": "12345", "login": "someone", "name": "Some One" },
            "pending": null,
        });
        assert_eq!(
            twitch_validate_outcome(true, &verified),
            TwitchValidateOutcome::Verified
        );
        assert_eq!(
            twitch_validate_outcome(false, &verified),
            TwitchValidateOutcome::Verified
        );
        let signed_out = json!({ "signedIn": false, "account": null, "pending": null });
        assert_eq!(
            twitch_validate_outcome(true, &signed_out),
            TwitchValidateOutcome::Ended
        );
        assert_eq!(
            twitch_validate_outcome(false, &signed_out),
            TwitchValidateOutcome::SignedOut
        );
        assert!(TWITCH_SIGN_IN_ENDED.contains("sign-in has ended"));
        assert!(TWITCH_SIGN_IN_ENDED.contains("Sign in again"));
        let pending_reply = json!({
            "signedIn": false,
            "account": null,
            "pending": {
                "userCode": "ABCD-EFGH",
                "signInUrl": "https://www.twitch.tv/activate",
                "interval": 5,
            },
        });
        assert_eq!(
            twitch_validate_outcome(true, &pending_reply),
            TwitchValidateOutcome::Pending
        );

        // Follow state reads the carrier list by id or URL login,
        // other platforms never match, and an empty list is a
        // known not-following.
        data.settings.insert(
            "followedChannels".into(),
            json!([
                { "platform": "twitch", "id": "Other", "name": "Other", "url": "" },
                {
                    "platform": "rumble",
                    "id": "someone",
                    "name": "Someone",
                    "url": "https://rumble.com/c/someone",
                },
                {
                    "platform": "twitch",
                    "id": "999",
                    "name": "Someone",
                    "url": "https://www.twitch.tv/SomeOne",
                },
            ]),
        );
        assert_eq!(twitch_following_from_data(&data, "someone"), Some(true));
        assert_eq!(twitch_following_from_data(&data, "other"), Some(true));
        assert_eq!(twitch_following_from_data(&data, "nobody"), Some(false));
        data.settings.insert("followedChannels".into(), json!([]));
        assert_eq!(twitch_following_from_data(&data, "someone"), Some(false));

        // The plain-web toggle adds the followed shape once and
        // removes by id or URL login, other platforms untouched.
        set_twitch_followed(&mut data, "someone", true);
        set_twitch_followed(&mut data, "someone", true);
        assert_eq!(
            data.setting("followedChannels"),
            Some(&json!([{
                "platform": "twitch",
                "id": "someone",
                "name": "someone",
                "url": "https://www.twitch.tv/someone",
            }]))
        );
        data.settings.insert(
            "followedChannels".into(),
            json!([
                {
                    "platform": "rumble",
                    "id": "someone",
                    "name": "Someone",
                    "url": "https://rumble.com/c/someone",
                },
                {
                    "platform": "twitch",
                    "id": "999",
                    "name": "Someone",
                    "url": "https://www.twitch.tv/SomeOne",
                },
            ]),
        );
        set_twitch_followed(&mut data, "someone", false);
        assert_eq!(
            data.setting("followedChannels"),
            Some(&json!([{
                "platform": "rumble",
                "id": "someone",
                "name": "Someone",
                "url": "https://rumble.com/c/someone",
            }]))
        );
    }

    #[test]
    fn twitch_account_follows_sync_merges_without_resurrecting_unfollows() {
        // The shell answer parses whole or not at all.
        let answer = json!({
            "signInId": "sign-in-1",
            "channels": [
                { "id": "7", "login": "Streamer", "name": "Streamer" },
                { "id": "9", "login": "other", "name": "" },
            ],
        });
        let (sign_in_id, remote) = twitch_account_follows_from_value(&answer).unwrap();
        assert_eq!(sign_in_id, "sign-in-1");
        assert_eq!(remote[0].1, "streamer");
        assert_eq!(remote[1].2, "other");
        for broken in [
            json!({ "channels": [] }),
            json!({ "signInId": "s", "channels": [{ "id": "x", "login": "ok", "name": "Ok" }] }),
            json!({ "signInId": "s", "channels": [{ "id": "7", "login": "not a login", "name": "Ok" }] }),
        ] {
            assert!(
                twitch_account_follows_from_value(&broken).is_none(),
                "{broken}"
            );
        }

        // First sync only adds: a local-only channel and another
        // platform stay, a login-shape entry takes its numeric
        // id instead of duplicating, and the base is written.
        let mut data = AppData::default();
        data.settings.insert(
            "followedChannels".into(),
            json!([
                { "platform": "twitch", "id": "streamer", "name": "streamer",
                  "url": "https://www.twitch.tv/streamer" },
                { "platform": "twitch", "id": "5", "name": "Local Only",
                  "url": "https://www.twitch.tv/localonly" },
                { "platform": "rumble", "id": "other", "name": "Other",
                  "url": "https://rumble.com/c/other" },
            ]),
        );
        let at_read = twitch_local_follow_ids(&data);
        assert_eq!(
            merge_twitch_account_follows(&mut data, "sign-in-1", &remote, &at_read, 1_000),
            (1, 0)
        );
        assert!(twitch_following_mirror(&data, "streamer"));
        assert!(twitch_following_mirror(&data, "other"));
        assert!(twitch_following_mirror(&data, "localonly"));
        assert_eq!(
            data.setting("followedChannels")
                .unwrap()
                .as_array()
                .unwrap()[0]["id"],
            json!("7")
        );
        assert_eq!(
            data.setting("twitchAccountSyncState"),
            Some(&json!({
                "key": "sign-in-1", "follows": ["7", "9"],
                "pendingFollows": [], "syncedAt": 1_000,
            }))
        );
        // Panel opens sync at most once a minute.
        assert!(!twitch_follow_sync_due(&data, 60_999));
        assert!(twitch_follow_sync_due(&data, 61_000));

        // Unfollowed on Twitch since the last sync: dropped
        // locally. The local-only channel still stays.
        let at_read = twitch_local_follow_ids(&data);
        assert_eq!(
            merge_twitch_account_follows(&mut data, "sign-in-1", &remote[1..], &at_read, 62_000,),
            (0, 1)
        );
        assert!(!twitch_following_mirror(&data, "streamer"));
        assert!(twitch_following_mirror(&data, "localonly"));

        // A pending unfollow made here is not added back even
        // though Twitch still lists the channel, and a new
        // sign-in starts from an adding-only first sync.
        data.settings.insert(
            "twitchAccountSyncState".into(),
            json!({
                "key": "sign-in-1", "follows": ["9"],
                "pendingFollows": [["7", false]], "syncedAt": 62_000,
            }),
        );
        let at_read = twitch_local_follow_ids(&data);
        assert_eq!(
            merge_twitch_account_follows(&mut data, "sign-in-1", &remote, &at_read, 63_000),
            (0, 0)
        );
        assert!(!twitch_following_mirror(&data, "streamer"));
        let at_read = twitch_local_follow_ids(&data);
        assert_eq!(
            merge_twitch_account_follows(&mut data, "sign-in-2", &remote, &at_read, 64_000),
            (1, 0)
        );
        assert!(twitch_following_mirror(&data, "streamer"));
    }

    #[test]
    fn twitch_pending_follows_resend_plan_and_remaining() {
        // Local list: 7 followed here, 9 unfollowed here, 11
        // followed here. Account list: 9 and 13 followed there.
        let mut data = AppData::default();
        data.settings.insert(
            "followedChannels".into(),
            json!([
                { "platform": "twitch", "id": "7", "name": "Seven",
                  "url": "https://www.twitch.tv/seven" },
                { "platform": "twitch", "id": "11", "name": "Eleven",
                  "url": "https://www.twitch.tv/eleven" },
            ]),
        );
        data.settings.insert(
            "twitchAccountSyncState".into(),
            json!({
                "key": "sign-in-1", "follows": ["9", "13"],
                "pendingFollows": [
                    ["7", true], ["9", false], ["11", true],
                    ["13", false], ["15", true], ["17", false],
                ],
                "syncedAt": 1_000,
            }),
        );
        let remote = vec![
            ("9".to_owned(), "nine".to_owned(), "Nine".to_owned()),
            (
                "13".to_owned(),
                "thirteen".to_owned(),
                "Thirteen".to_owned(),
            ),
        ];
        let pending = twitch_pending_follows(&data, "sign-in-1");
        assert_eq!(pending.len(), 6);
        assert!(twitch_pending_follows(&data, "sign-in-2").is_empty());

        // 7, 9, 11, and 13 still need sending: a follow's login
        // from the local entry, an unfollow's from the account
        // list. Settled without sending: 15 (its follow was
        // undone here) and 17 (already unfollowed on Twitch).
        let (send, settled) = twitch_pending_resend_plan(&data, "sign-in-1", &remote);
        assert_eq!(
            send,
            vec![
                ("7".to_owned(), "seven".to_owned(), "Seven".to_owned(), true),
                ("9".to_owned(), "nine".to_owned(), "Nine".to_owned(), false),
                (
                    "11".to_owned(),
                    "eleven".to_owned(),
                    "Eleven".to_owned(),
                    true
                ),
                (
                    "13".to_owned(),
                    "thirteen".to_owned(),
                    "Thirteen".to_owned(),
                    false
                ),
            ]
        );
        assert_eq!(settled, vec!["15".to_owned(), "17".to_owned()]);

        // Already in the wanted state on Twitch settles too:
        // 7 followed there, 9 no longer followed there.
        let remote_after = vec![("7".to_owned(), "seven".to_owned(), "Seven".to_owned())];
        let (send, settled) = twitch_pending_resend_plan(&data, "sign-in-1", &remote_after);
        assert!(send.iter().all(|(id, _, _, _)| id != "7" && id != "9"));
        assert!(settled.contains(&"7".to_owned()));
        assert!(settled.contains(&"9".to_owned()));

        // A failed resend goes last, settled and sent drop, the
        // rest keeps its order for the next sync.
        let remaining = twitch_pending_remaining(
            &pending,
            &["15".to_owned()],
            &["7".to_owned()],
            Some(&("9".to_owned(), false)),
        );
        assert_eq!(
            remaining,
            vec![
                ("11".to_owned(), true),
                ("13".to_owned(), false),
                ("17".to_owned(), false),
                ("9".to_owned(), false),
            ]
        );

        // Writing the remainder back keeps the base and sync
        // time, and another sign-in's state is untouched.
        set_twitch_pending_follows(&mut data, "sign-in-2", &[]);
        assert_eq!(twitch_pending_follows(&data, "sign-in-1"), pending);
        set_twitch_pending_follows(&mut data, "sign-in-1", &remaining);
        assert_eq!(
            data.setting("twitchAccountSyncState"),
            Some(&json!({
                "key": "sign-in-1", "follows": ["9", "13"],
                "pendingFollows": [["11", true], ["13", false], ["17", false], ["9", false]],
                "syncedAt": 1_000,
            }))
        );

        // After a resent unfollow lands and leaves the account
        // list, the merge does not add the channel back; while
        // it is still pending, the merge keeps it out too.
        let mut data = AppData::default();
        data.settings.insert("followedChannels".into(), json!([]));
        data.settings.insert(
            "twitchAccountSyncState".into(),
            json!({
                "key": "sign-in-1", "follows": ["9"],
                "pendingFollows": [["9", false]], "syncedAt": 1_000,
            }),
        );
        let at_read = twitch_local_follow_ids(&data);
        merge_twitch_account_follows(&mut data, "sign-in-1", &remote[..1], &at_read, 2_000);
        assert!(!twitch_following_mirror(&data, "nine"));
        assert_eq!(
            twitch_pending_follows(&data, "sign-in-1"),
            vec![("9".to_owned(), false)]
        );
        set_twitch_pending_follows(&mut data, "sign-in-1", &[]);
        let at_read = twitch_local_follow_ids(&data);
        merge_twitch_account_follows(&mut data, "sign-in-1", &[], &at_read, 3_000);
        assert!(!twitch_following_mirror(&data, "nine"));
        assert!(twitch_pending_follows(&data, "sign-in-1").is_empty());
    }

    #[test]
    fn twitch_follow_source_and_merge_once_per_account() {
        // One source at a time: the account only signed in in
        // the shell; the local list on the plain web (even with
        // a carrier account) and signed out.
        assert_eq!(
            twitch_follow_source(true, true),
            TwitchFollowSource::Account
        );
        assert_eq!(twitch_follow_source(true, false), TwitchFollowSource::Local);
        assert_eq!(twitch_follow_source(false, true), TwitchFollowSource::Local);
        assert_eq!(
            twitch_follow_source(false, false),
            TwitchFollowSource::Local
        );

        // Both entry shapes for one channel merge to one login;
        // other platforms and a bare numeric id name no login.
        let mut data = AppData::default();
        data.settings.insert(
            "followedChannels".into(),
            json!([
                { "platform": "twitch", "id": "Someone", "name": "Someone",
                  "url": "https://www.twitch.tv/Someone" },
                { "platform": "twitch", "id": "999", "name": "Someone",
                  "url": "https://www.twitch.tv/someone" },
                { "platform": "twitch", "id": "888", "name": "No Url", "url": "" },
                { "platform": "rumble", "id": "other", "name": "Other",
                  "url": "https://rumble.com/c/other" },
                { "platform": "twitch", "id": "another", "name": "Another", "url": "" },
            ]),
        );
        assert_eq!(
            twitch_local_follow_logins(&data),
            vec!["someone".to_owned(), "another".to_owned()]
        );
        // The platform page shows the duplicated channel once.
        assert_eq!(
            platform_followed_channels(&data, "twitch"),
            vec![
                ("Someone".to_owned(), "Someone".to_owned()),
                ("888".to_owned(), "No Url".to_owned()),
                ("another".to_owned(), "Another".to_owned()),
            ]
        );

        // First sign-in merges the local logins; after marking,
        // the same account never merges again, so a stale local
        // entry cannot resurrect an account unfollow, while a
        // different account still gets its own first merge.
        assert_eq!(
            twitch_follow_merge_plan(&data, "12345"),
            Some(vec!["someone".to_owned(), "another".to_owned()])
        );
        mark_twitch_follow_merged(&mut data, "12345");
        mark_twitch_follow_merged(&mut data, "12345");
        assert_eq!(twitch_follow_merge_plan(&data, "12345"), None);
        assert_eq!(
            data.setting(TWITCH_FOLLOW_MERGED_SETTING),
            Some(&json!(["12345"]))
        );
        assert!(twitch_follow_merge_plan(&data, "67890").is_some());

        // An account unfollow mirrors by login, dropping both
        // shapes, and the merge stays done afterwards.
        set_twitch_followed(&mut data, "someone", false);
        assert!(!twitch_following_mirror(&data, "someone"));
        assert_eq!(twitch_follow_merge_plan(&data, "12345"), None);
        // No local list is a known not-following mirror.
        assert!(!twitch_following_mirror(&AppData::default(), "someone"));
    }

    #[test]
    fn plain_web_ump_notice_names_fallback_or_unavailable() {
        use crate::player::SabrUmpHost;
        let sabr_doc = json!({
            "videoId": "v1",
            "serverAbrStreamingUrl": "https://rr.example/videoplayback?sabr=1",
            "adaptiveFormats": [
                { "itag": 137, "mimeType": "video/mp4", "bitrate": 4000000,
                  "height": 1080, "approxDurationMs": 100500,
                  "lastModified": "1700000000000",
                  "initRange": { "start": "0", "end": "740" },
                  "indexRange": { "start": "741", "end": "2000" } },
                { "itag": 140, "mimeType": "audio/mp4", "bitrate": 128000,
                  "approxDurationMs": 100000, "lastModified": "1700000000000",
                  "initRange": { "start": "0", "end": "600" },
                  "indexRange": { "start": "601", "end": "1500" } }
            ]
        });

        // Hook present, or no SABR document: no notice.
        assert_eq!(
            plain_web_ump_notice(Some(&sabr_doc), None, SabrUmpHost::Present),
            None
        );
        assert_eq!(plain_web_ump_notice(None, None, SabrUmpHost::Absent), None);

        // Plain web, no fallback anywhere: honest alert, no raw
        // host-callback wording.
        let (role, _key, message) =
            plain_web_ump_notice(Some(&sabr_doc), None, SabrUmpHost::Absent).expect("notice");
        assert_eq!(role, "alert");
        assert!(message.contains("cannot play here"), "{message}");
        assert!(!message.contains("sabrUmpRequest"), "{message}");

        // A fallback manifest, in the document or outside it,
        // downgrades the notice to the fallback-is-playing line.
        let mut with_dash = sabr_doc.clone();
        with_dash["dashUrl"] = json!("https://example.invalid/manifest.mpd");
        for (doc, manifest) in [
            (&with_dash, None),
            (&sabr_doc, Some("https://example.invalid/manifest.mpd")),
        ] {
            let (role, _key, message) =
                plain_web_ump_notice(Some(doc), manifest, SabrUmpHost::Absent).expect("notice");
            assert_eq!(role, "status");
            assert!(message.contains("fallback stream is playing"), "{message}");
        }

        // A broken injection is named as such, not as the plain web.
        let (role, _key, message) =
            plain_web_ump_notice(Some(&sabr_doc), None, SabrUmpHost::NotAFunction).expect("notice");
        assert_eq!(role, "alert");
        assert!(message.contains("not working"), "{message}");
    }

    #[test]
    fn watching_records_history_once_newest_first_capped() {
        let watch = |id: &str| WatchInfo {
            video_id: id.to_owned(),
            title: format!("Title {id}"),
            author: "Chan".to_owned(),
            author_id: "UC1".to_owned(),
            ..Default::default()
        };
        let mut data = AppData::default();
        assert!(record_watch_history(&mut data, &watch("a"), 1_000));
        assert!(record_watch_history(&mut data, &watch("b"), 2_000));
        // A re-render moments later writes nothing.
        assert!(!record_watch_history(&mut data, &watch("b"), 3_000));
        assert_eq!(data.history.len(), 2);
        // Rewatching later dedupes, moves to the front, and keeps
        // the watched mark.
        data.history[1].is_watched = true;
        assert!(record_watch_history(&mut data, &watch("a"), 1_000_000));
        assert_eq!(data.history.len(), 2);
        assert_eq!(data.history[0].video_id, "a");
        assert_eq!(data.history[0].time_watched_ms, 1_000_000);
        assert!(data.history[0].is_watched);
        // rememberHistory off records nothing.
        data.settings.insert("rememberHistory".into(), json!(false));
        assert!(!record_watch_history(&mut data, &watch("c"), 2_000_000));
        assert_eq!(data.history.len(), 2);
        // The cap drops the oldest entries.
        data.settings.insert("rememberHistory".into(), json!(true));
        data.history = (0..HISTORY_CAP)
            .map(|index| HistoryEntry {
                video_id: format!("old{index}"),
                time_watched_ms: index as i64,
                ..Default::default()
            })
            .collect();
        assert!(record_watch_history(&mut data, &watch("new"), 3_000_000));
        assert_eq!(data.history.len(), HISTORY_CAP);
        assert_eq!(data.history[0].video_id, "new");
        assert!(!data
            .history
            .iter()
            .any(|entry| entry.video_id == format!("old{}", HISTORY_CAP - 1)));
    }

    #[test]
    fn deep_links_map_to_hash_routes() {
        let watch = |id: &str| Some(Destination::Route(Route::Watch { id: id.into() }));
        for (url, expected) in [
            (
                "https://www.youtube.com/watch?v=abc123_-X&t=42",
                watch("abc123_-X"),
            ),
            // Watch wins over the playlist the link also names.
            ("https://www.youtube.com/watch?list=PL9&v=abc", watch("abc")),
            ("https://youtu.be/abc123?si=share", watch("abc123")),
            ("https://www.youtube.com/shorts/abc123", watch("abc123")),
            ("https://m.youtube.com/live/abc123", watch("abc123")),
            (
                "https://www.youtube-nocookie.com/embed/abc123",
                watch("abc123"),
            ),
            (
                "opentubex://https://www.youtube.com/watch?v=abc",
                watch("abc"),
            ),
            (
                "https://www.youtube.com/playlist?list=PLabc_-1",
                Some(Destination::Route(Route::Playlist {
                    id: "PLabc_-1".into(),
                })),
            ),
            (
                "https://www.youtube.com/watch?list=PLabc",
                Some(Destination::Route(Route::Playlist { id: "PLabc".into() })),
            ),
            (
                "https://www.youtube.com/channel/UCabc/videos",
                Some(Destination::Route(Route::Channel {
                    id: "UCabc".into(),
                    tab: Some("videos".into()),
                })),
            ),
            (
                "https://www.youtube.com/@Some.Handle/shorts",
                Some(Destination::Route(Route::Channel {
                    id: "@Some.Handle".into(),
                    tab: Some("shorts".into()),
                })),
            ),
            (
                "https://www.youtube.com/results?search_query=rust+lang%20tutorial",
                Some(Destination::Route(Route::Search {
                    query: "rust lang tutorial".into(),
                })),
            ),
            // A trailing-dot host is the same host.
            ("https://www.youtube.com./watch?v=abc", watch("abc")),
            (
                "https://www.youtube.com/feed/subscriptions",
                Some(Destination::Route(Route::Subscriptions)),
            ),
            (
                "https://www.youtube.com/",
                Some(Destination::Route(Route::Home)),
            ),
            ("#/watch/abc", watch("abc")),
        ] {
            assert_eq!(destination_from_deep_link(url), expected, "{url}");
            // Every mapped link lands on a real hash route.
            if let Some(target) = expected {
                assert_eq!(
                    destination_from_hash(&hash_for_destination(&target)),
                    target
                );
            }
        }
    }

    #[test]
    fn deep_links_reject_junk_and_other_hosts() {
        for url in [
            "",
            "not a link",
            "javascript:alert(1)",
            "file:///etc/passwd",
            "https://example.com/watch?v=abc",
            "https://youtube.com.evil.example/watch?v=abc",
            "https://www.youtube.com/watch",
            "https://www.youtube.com/watch?v=",
            "https://www.youtube.com/playlist",
            "https://www.youtube.com/results?search_query=",
            "https://www.youtube.com/unknown/path",
            "#/nope",
        ] {
            assert_eq!(destination_from_deep_link(url), None, "{url}");
        }
        // Overlong search/hashtag/link payloads are junk, not
        // tabs with multi-kilobyte titles and hashes.
        for url in [
            format!(
                "https://www.youtube.com/results?search_query={}",
                "a".repeat(513)
            ),
            format!("https://www.youtube.com/hashtag/{}", "a".repeat(129)),
            format!("https://www.youtube.com/watch?v={}", "a".repeat(5000)),
            // Multibyte payloads count by bytes: percent-
            // encoding would push the hash route past the
            // session url cap and the tab would drop on save.
            format!(
                "https://www.youtube.com/results?search_query={}",
                "%C3%A9".repeat(300)
            ),
            format!("https://www.youtube.com/hashtag/{}", "%C3%A9".repeat(100)),
            // Control characters spoof the tab label.
            "https://www.youtube.com/results?search_query=a%0Ab".to_owned(),
            "https://www.youtube.com/hashtag/a%1Bb".to_owned(),
        ] {
            assert_eq!(destination_from_deep_link(&url), None);
        }
    }

    #[test]
    fn deep_link_ack_keeps_a_second_queued_link() {
        let first = "https://www.youtube.com/watch?v=dQw4w9WgXcQ";
        // The ack took a different link than the event's: a
        // second link queued in between, kept, not dropped.
        assert_eq!(
            deep_link_ack_destination(first, Some("https://www.youtube.com/watch?v=aqz-KE-bpKQ"),),
            Some(Destination::Route(Route::Watch {
                id: "aqz-KE-bpKQ".to_owned(),
            }))
        );
        // The event's own queued copy, an empty queue, and an
        // unmappable taken link owe no navigation.
        assert_eq!(deep_link_ack_destination(first, Some(first)), None);
        assert_eq!(deep_link_ack_destination(first, None), None);
        assert_eq!(
            deep_link_ack_destination(first, Some("https://example.com/watch?v=abc")),
            None
        );
    }

    #[test]
    fn feed_state_banners_partial_channel_errors_above_the_rows() {
        let page = |doc| {
            FetchState::Ready(RoutePage {
                doc,
                items: Vec::new(),
                next: None,
                loading_more: false,
                load_error: None,
            })
        };
        let (videos, status) = feed_state(page(json!({
            "videos": [{"videoId": "v1"}],
            "errors": [
                {"channelId": "UC1", "error": "boom"},
                {"channelId": "UC2", "error": "gone"},
            ],
        })));
        assert_eq!(videos.len(), 1);
        assert_eq!(status, FeedStatus::Error("UC1: boom\nUC2: gone".to_owned()));
        let (videos, status) = feed_state(page(json!({
            "videos": [],
            "errors": [{"channelId": "UC1", "error": "boom"}],
        })));
        assert!(videos.is_empty());
        assert_eq!(status, FeedStatus::Error("UC1: boom".to_owned()));
        let (_, status) = feed_state(page(json!({"videos": [{"videoId": "v1"}]})));
        assert_eq!(status, FeedStatus::Ready);
    }

    #[test]
    fn feed_carriers_reach_the_screens() {
        let mut data = AppData::default();
        assert!(feed_videos(&data, "homeVideos").is_empty());
        data.settings.insert(
            "homeVideos".into(),
            json!([{"videoId": "a", "title": "A"}, {"videoId": "a"}, {"title": "no id"}]),
        );
        data.settings.insert(
            "trendingVideos".into(),
            json!({"videos": [{"videoId": "t1"}]}),
        );
        let home = feed_videos(&data, "homeVideos");
        assert_eq!(home.len(), 1);
        assert_eq!(home[0].video_id, "a");
        assert_eq!(feed_videos(&data, "trendingVideos")[0].video_id, "t1");
        assert!(feed_videos(&data, "popularVideos").is_empty());
    }

    #[test]
    fn home_recommendations_prop_follows_layout_setting_and_history() {
        // No layout saved: section shown, disabled, no history.
        let mut data = AppData::default();
        let prop = home_recommendations(&data, &[], &FeedStatus::Ready).expect("shown by default");
        assert!(!prop.enabled);
        assert!(!prop.have_history);
        assert!(prop.videos.is_empty());

        // Enabled with history and carrier cards.
        data.settings
            .insert("enableHomeRecommendations".into(), json!(true));
        data.settings.insert(
            "homeRecommendationVideos".into(),
            json!([{ "videoId": "r1", "title": "Ranked" }]),
        );
        data.history.push(HistoryEntry {
            video_id: "h1".into(),
            ..Default::default()
        });
        let prop = home_recommendations(&data, &[], &FeedStatus::Ready).expect("still shown");
        assert!(prop.enabled);
        assert!(prop.have_history);
        assert_eq!(prop.videos[0].video_id, "r1");

        // Hiding writes the layout (JSON text, the stored shape)
        // and the prop disappears; other sections stay visible.
        let layout = home_section_layout_with_visibility(&data, "recommendations", false);
        data.settings.insert("homeSectionLayout".into(), layout);
        assert!(home_recommendations(&data, &[], &FeedStatus::Ready).is_none());
        assert!(home_section_visible(&data, "playlists"));

        // An array-shaped layout keeps its shape when rewritten.
        data.settings.insert(
            "homeSectionLayout".into(),
            json!([{ "id": "recommendations", "visible": true }]),
        );
        let layout = home_section_layout_with_visibility(&data, "recommendations", false);
        assert_eq!(layout[0]["visible"], json!(false));
    }

    #[test]
    fn home_recommendations_follow_the_feed_without_a_carrier() {
        // Refresh dropped the carriers: candidates and status
        // are the feed fetch's, so loading and error show.
        let data = AppData::default();
        let feed = feed_videos(
            &{
                let mut data = AppData::default();
                data.settings.insert(
                    "homeVideos".into(),
                    json!([{ "videoId": "f1", "title": "Feed" }]),
                );
                data
            },
            "homeVideos",
        );
        let prop =
            home_recommendations(&data, &feed, &FeedStatus::Loading).expect("shown by default");
        assert_eq!(prop.videos[0].video_id, "f1");
        assert_eq!(prop.status, FeedStatus::Loading);
        let prop = home_recommendations(&data, &[], &FeedStatus::Error("feed failed".to_owned()))
            .expect("shown by default");
        assert!(prop.videos.is_empty());
        assert_eq!(prop.status, FeedStatus::Error("feed failed".to_owned()));
    }

    #[test]
    fn tray_settings_forward_to_the_shell_datastore() {
        for key in ["useTrayIcon", "hideToTrayOnClose", "hideToTrayOnMinimize"] {
            assert_eq!(
                tray_shell_command(key, &json!(false)),
                Some((
                    "datastore_upsert",
                    json!({
                        "name": "settings",
                        "doc": { "_id": key, "value": false },
                    }),
                )),
                "{key}"
            );
        }
        // Other settings and non-boolean tray values forward
        // nothing; the plain web skips the invoke in the caller.
        assert_eq!(tray_shell_command("useRssFeeds", &json!(true)), None);
        assert_eq!(tray_shell_command("useTrayIcon", &json!("yes")), None);
    }

    #[test]
    fn tray_background_refresh_invokes_only_on_transitions() {
        // First start and last finish invoke; overlaps and a
        // stray finish invoke nothing.
        assert_eq!(tray_refresh_transition(0, true), (1, Some(true)));
        assert_eq!(tray_refresh_transition(1, true), (2, None));
        assert_eq!(tray_refresh_transition(2, false), (1, None));
        assert_eq!(tray_refresh_transition(1, false), (0, Some(false)));
        assert_eq!(tray_refresh_transition(0, false), (0, None));
        // Only the feed routes count as subscription refreshes.
        assert!(refreshes_subscriptions(&Route::Home));
        assert!(refreshes_subscriptions(&Route::Subscriptions));
        assert!(!refreshes_subscriptions(&Route::Trending));
        assert!(!refreshes_subscriptions(&Route::Popular));
    }

    #[test]
    fn close_prompt_follows_the_confirmation_settings() {
        // One tab is the quit prompt, several tabs the window
        // prompt, each gated by its own setting (Electron's
        // confirmCloseApp / confirmCloseWindowWithMultipleTabs).
        assert_eq!(
            close_prompt(1, true, true, true, false),
            Some(ClosePrompt::App)
        );
        assert_eq!(close_prompt(1, false, true, true, false), None);
        assert_eq!(
            close_prompt(3, true, true, true, false),
            Some(ClosePrompt::Window)
        );
        assert_eq!(close_prompt(3, true, false, true, false), None);
        // Hide-to-tray hides instead of closing, so no prompt;
        // without the tray icon the hide setting does nothing.
        assert_eq!(close_prompt(3, true, true, true, true), None);
        assert_eq!(close_prompt(1, true, true, true, true), None);
        assert_eq!(
            close_prompt(1, true, true, false, true),
            Some(ClosePrompt::App)
        );
        // No tabs cannot hide, so the quit prompt still asks.
        assert_eq!(
            close_prompt(0, true, true, true, true),
            Some(ClosePrompt::App)
        );
    }

    #[test]
    fn rss_feed_urls_and_documents_match_the_js_sources() {
        assert_eq!(
            rss_feed_url(Backend::Local, None, "UCabc").as_deref(),
            Some("https://www.youtube.com/feeds/videos.xml?channel_id=UCabc")
        );
        assert_eq!(
            rss_feed_url(Backend::Invidious, Some("https://inv.example"), "UCabc").as_deref(),
            Some("https://inv.example/feed/playlist/UULFabc")
        );
        assert_eq!(rss_feed_url(Backend::Invidious, None, "UCabc"), None);

        let xml = "<feed xmlns=\"http://www.w3.org/2005/Atom\" \
                   xmlns:yt=\"http://www.youtube.com/xml/schemas/2015\">\
                   <author><name>Channel</name></author>\
                   <entry><yt:videoId>v1</yt:videoId><title>Upload</title>\
                   <link rel=\"alternate\" href=\"https://www.youtube.com/watch?v=v1\"/>\
                   <published>2026-01-09T23:30:00Z</published></entry></feed>";
        let doc = rss_feed_document(xml, "UCabc").expect("feed parses");
        assert_eq!(doc["videos"][0]["videoId"], json!("v1"));
        assert_eq!(doc["videos"][0]["authorId"], json!("UCabc"));
        assert_eq!(doc["videos"][0]["isRSS"], json!(true));
        // A non-feed body is the channel's error, for the retry.
        assert!(rss_feed_document("<html>nope</html>", "UCabc").is_err());
    }

    #[test]
    fn rss_feed_cache_sends_validators_and_serves_304() {
        let url = "https://www.youtube.com/feeds/videos.xml?channel_id=UCabc";
        let xml = "<feed xmlns=\"http://www.w3.org/2005/Atom\" \
                   xmlns:yt=\"http://www.youtube.com/xml/schemas/2015\">\
                   <author><name>Channel</name></author>\
                   <entry><yt:videoId>v1</yt:videoId><title>Upload</title>\
                   <link rel=\"alternate\" href=\"https://www.youtube.com/watch?v=v1\"/>\
                   <published>2026-01-09T23:30:00Z</published></entry></feed>";

        // A fresh body stores its rows, seen IDs, and validators.
        let (doc, entry) = rss_feed_outcome(
            200,
            &[
                ("etag".to_owned(), " \"v1\" ".to_owned()),
                (
                    "last-modified".to_owned(),
                    "Wed, 23 Dec 2026 00:00:00 GMT".to_owned(),
                ),
            ],
            xml,
            "UCabc",
            url,
            None,
        )
        .expect("fresh feed parses");
        assert_eq!(doc["videos"][0]["videoId"], json!("v1"));
        assert_eq!(entry.id, format!("rss:{url}"));
        assert_eq!(entry.items, doc["videos"].as_array().unwrap().clone());
        assert_eq!(entry.seen, ["v1"]);
        assert_eq!(entry.etag.as_deref(), Some("\"v1\""));

        // The next refresh sends both validators back.
        let cached = FeedCache::from_persist_entry(entry.clone());
        assert_eq!(
            rss_conditional_headers(Some(&cached)),
            [
                ("If-None-Match".to_owned(), "\"v1\"".to_owned()),
                (
                    "If-Modified-Since".to_owned(),
                    "Wed, 23 Dec 2026 00:00:00 GMT".to_owned()
                ),
            ]
        );
        assert!(rss_conditional_headers(None).is_empty());
        // Validators without cached rows (a quota trim) are not
        // sent: a 304 would have nothing to serve.
        let mut trimmed = cached.clone();
        trimmed.items.clear();
        assert!(rss_conditional_headers(Some(&trimmed)).is_empty());
        // A poisoned validator (control character, overlong)
        // drops instead of failing every refresh, like
        // `FeedValidators` in opentubex-net.
        let mut poisoned = cached.clone();
        poisoned.etag = Some("bad\u{7}etag".to_owned());
        poisoned.last_modified = Some("x".repeat(513));
        assert!(rss_conditional_headers(Some(&poisoned)).is_empty());

        // A 304 serves the cached rows; a repeated validator
        // replaces, an omitted one keeps the sent value.
        let (doc, folded) = rss_feed_outcome(
            304,
            &[("ETag".to_owned(), "\"v2\"".to_owned())],
            "",
            "UCabc",
            url,
            Some(&cached),
        )
        .expect("304 serves the cache");
        assert_eq!(doc["videos"][0]["videoId"], json!("v1"));
        assert_eq!(folded.items, entry.items);
        assert_eq!(folded.etag.as_deref(), Some("\"v2\""));
        assert_eq!(folded.last_modified, entry.last_modified);

        // A 304 with nothing cached and any other status are
        // the channel's error, never an empty feed.
        assert_eq!(
            rss_feed_outcome(304, &[], "", "UCabc", url, None),
            Err("HTTP 304".to_owned())
        );
        assert_eq!(
            rss_feed_outcome(500, &[], "nope", "UCabc", url, Some(&cached)),
            Err("HTTP 500".to_owned())
        );

        // Storing replaces the same feed and keeps the others.
        crate::persist::set_feed_cache(vec![crate::persist::FeedCacheEntry {
            id: "rss:https://inv.example/feed/playlist/UULFxyz".to_owned(),
            ..Default::default()
        }]);
        store_rss_feed_cache(entry.clone());
        store_rss_feed_cache(folded);
        let cache = crate::persist::feed_cache();
        assert_eq!(cache.len(), 2);
        let stored = cache.iter().find(|kept| kept.id == entry.id).unwrap();
        assert_eq!(stored.etag.as_deref(), Some("\"v2\""));
        assert_eq!(stored.items.len(), 1);
    }

    #[test]
    fn rss_shell_refresh_args_and_outcome_match_the_command() {
        let url = "https://inv.example/feed/playlist/UULFabc";
        let cached = FeedCache::from_persist_entry(crate::persist::FeedCacheEntry {
            id: format!("rss:{url}"),
            items: vec![json!({"videoId": "v1", "title": "Old"})],
            seen: vec!["v1".to_owned()],
            etag: Some("\"v1\"".to_owned()),
            last_modified: Some("Wed, 23 Dec 2026 00:00:00 GMT".to_owned()),
            fetched_at_ms: 0,
        });

        // Invoke arguments are camelCase, name the instance the
        // feed must sit under, and carry the cached validators.
        assert_eq!(
            rss_shell_args(url, Some("https://inv.example"), "UCabc", Some(&cached)),
            json!({
                "url": url,
                "instance": "https://inv.example",
                "channelId": "UCabc",
                "feedType": "videos",
                "etag": "\"v1\"",
                "lastModified": "Wed, 23 Dec 2026 00:00:00 GMT",
            })
        );
        // No cache, and validators without cached rows (a quota
        // trim), send no validators: a 304 would have nothing
        // to serve, so the shell fetches in full.
        let bare = rss_shell_args(
            "https://www.youtube.com/feeds/videos.xml?channel_id=UCabc",
            None,
            "UCabc",
            None,
        );
        assert_eq!(bare["instance"], Value::Null);
        assert_eq!(bare["etag"], Value::Null);
        assert_eq!(bare["lastModified"], Value::Null);
        let mut trimmed = cached.clone();
        trimmed.items.clear();
        let trimmed_args =
            rss_shell_args(url, Some("https://inv.example"), "UCabc", Some(&trimmed));
        assert_eq!(trimmed_args["etag"], Value::Null);
        assert_eq!(trimmed_args["lastModified"], Value::Null);

        // `updated` replaces rows, seen IDs, and validators.
        let (doc, entry) = rss_shell_outcome(
            &json!({
                "status": "updated",
                "videos": [{"videoId": "v2", "title": "New", "isRSS": true}],
                "etag": "\"v2\"",
                "lastModified": "Thu, 24 Dec 2026 00:00:00 GMT",
            }),
            url,
            Some(&cached),
        )
        .expect("updated reply folds");
        assert_eq!(doc["videos"][0]["videoId"], json!("v2"));
        assert_eq!(entry.id, format!("rss:{url}"));
        assert_eq!(entry.items, doc["videos"].as_array().unwrap().clone());
        assert_eq!(entry.seen, ["v2"]);
        assert_eq!(entry.etag.as_deref(), Some("\"v2\""));
        assert_eq!(
            entry.last_modified.as_deref(),
            Some("Thu, 24 Dec 2026 00:00:00 GMT")
        );

        // An updated reply without validators clears the stored
        // pair, like a 2xx that stops sending them.
        let (_, cleared) = rss_shell_outcome(
            &json!({
                "status": "updated",
                "videos": [{"videoId": "v3"}],
                "etag": null,
                "lastModified": null,
            }),
            url,
            Some(&cached),
        )
        .expect("validator-free update folds");
        assert_eq!(cleared.etag, None);
        assert_eq!(cleared.last_modified, None);

        // `notModified` serves the cached rows; a repeated
        // validator replaces, an omitted one keeps the sent
        // value, so the next refresh stays conditional.
        let (doc, folded) = rss_shell_outcome(
            &json!({
                "status": "notModified",
                "videos": null,
                "etag": "\"v2\"",
                "lastModified": null,
            }),
            url,
            Some(&cached),
        )
        .expect("notModified serves the cache");
        assert_eq!(doc["videos"][0]["videoId"], json!("v1"));
        assert_eq!(folded.items, cached.items);
        assert_eq!(folded.seen, ["v1"]);
        assert_eq!(folded.etag.as_deref(), Some("\"v2\""));
        assert_eq!(folded.last_modified, cached.last_modified);

        // A 304 with nothing cached, an unknown status, a
        // missing video list, and a malformed validator are
        // the channel's error, never an empty feed.
        assert_eq!(
            rss_shell_outcome(
                &json!({"status": "notModified", "videos": null, "etag": null, "lastModified": null}),
                url,
                None,
            ),
            Err("HTTP 304".to_owned())
        );
        for reply in [
            json!({"status": "surprise", "videos": [], "etag": null, "lastModified": null}),
            json!({"status": "updated", "videos": null, "etag": null, "lastModified": null}),
            json!({"status": "updated", "videos": [], "etag": 7, "lastModified": null}),
            json!({"status": "notModified", "videos": [], "etag": null, "lastModified": null}),
        ] {
            assert!(
                rss_shell_outcome(&reply, url, Some(&cached)).is_err(),
                "{reply}"
            );
        }
    }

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
                "Downloads",
                "Settings",
                "About",
            ]
        );
        // Settings reaches its screen through RedirectRoot.
        assert_eq!(NAV_ITEMS[9].1, Destination::Downloads);
        assert_eq!(screen_for_destination(&NAV_ITEMS[9].1), Screen::Downloads);
        assert_eq!(NAV_ITEMS[10].1, Destination::Route(Route::RedirectRoot));
        assert_eq!(screen_for_destination(&NAV_ITEMS[10].1), Screen::Settings);
        assert_eq!(screen_for_destination(&NAV_ITEMS[11].1), Screen::About);
    }

    #[test]
    fn platform_menu_holds_the_eight_external_platforms() {
        // YouTube in front: the menu sits after Playlists, and
        // no platform is a row of its own in the main list.
        assert_eq!(NAV_ITEMS[PLATFORM_MENU_AFTER].0, "Playlists");
        assert_eq!(PLATFORM_MENU_LABEL, "Platform lain");
        // YouTube is named in front, not implied by Home.
        assert_eq!(YOUTUBE_SECTION_LABEL, "YouTube");
        assert_eq!(NAV_ITEMS[0].0, "Home");
        let items = platform_nav_items();
        let labels: Vec<&str> = items.iter().map(|(label, _)| *label).collect();
        assert_eq!(
            labels,
            [
                "Twitch",
                "SoundCloud",
                "Odysee",
                "Rumble",
                "Dailymotion",
                "Bilibili",
                "media.ccc.de",
                "PeerTube",
            ]
        );
        for (_, target) in &items {
            assert!(is_platform_destination(target));
            assert_eq!(screen_for_destination(target), Screen::External);
            // The landing hash round-trips.
            assert_eq!(
                destination_from_hash(&hash_for_destination(target)),
                *target
            );
        }
        assert_eq!(
            destination_from_hash("#/platform/twitch"),
            Destination::Platform("twitch".to_owned())
        );
        // An unknown platform is not invented into a page.
        assert!(matches!(
            destination_from_hash("#/platform/nope"),
            Destination::Unknown(_)
        ));
        assert!(!is_platform_destination(&NAV_ITEMS[0].1));
        assert_eq!(tab_title(&items[0].1), "Twitch");
    }

    #[test]
    fn platform_page_lists_only_that_platforms_followed_channels() {
        let mut data = AppData::default();
        assert!(platform_followed_channels(&data, "twitch").is_empty());
        data.settings.insert(
            "followedChannels".into(),
            json!([
                { "platform": "twitch", "id": "7", "name": "Streamer",
                  "url": "https://www.twitch.tv/streamer" },
                { "platform": "odysee", "id": "chan", "name": "Chan" },
                { "platform": "twitch", "id": "9" },
                { "platform": "twitch", "id": " " }
            ]),
        );
        assert_eq!(
            platform_followed_channels(&data, "twitch"),
            [
                ("7".to_owned(), "Streamer".to_owned()),
                ("9".to_owned(), "9".to_owned()),
            ]
        );
        assert_eq!(
            platform_followed_channels(&data, "odysee"),
            [("chan".to_owned(), "Chan".to_owned())]
        );
    }

    #[test]
    fn external_channel_playlists_tab_rows_become_playlist_cards() {
        let doc = json!({
            "items": [{
                "platform": "peertube", "id": "pl1@host", "title": "List",
                "author": "Chan", "channelId": "c1@host",
                "thumbnail": "https://host/t.jpg", "itemCount": 3,
                "url": "https://host/w/p/pl1"
            }]
        });
        let (items, playlists, channels) = external_channel_lists(&doc, Some("playlists"));
        assert!(items.is_empty());
        assert!(channels.is_empty());
        assert_eq!(playlists.len(), 1);
        assert_eq!(playlists[0].id, "pl1@host");
        assert_eq!(playlists[0].item_count, Some(3));
        // The same rows on a videos tab stay video items.
        let (items, playlists, _) = external_channel_lists(&doc, Some("videos"));
        assert_eq!(items.len(), 1);
        assert!(playlists.is_empty());
        // Named arrays pass through on any tab.
        let doc = json!({
            "items": [],
            "playlists": [{ "platform": "odysee", "id": "p2", "title": "Named" }],
            "channels": [{ "platform": "odysee", "id": "c2", "name": "Other" }]
        });
        let (_, playlists, channels) = external_channel_lists(&doc, None);
        assert_eq!(playlists[0].id, "p2");
        assert_eq!(channels[0].id, "c2");
    }

    #[test]
    fn channel_playlist_card_carries_author_thumbnail_and_count() {
        let card = channel_playlist_card(&json!({
            "playlistId": "PL1", "title": "List", "author": "Chan",
            "playlistThumbnail": "https://img/t.jpg", "videoCount": 4
        }))
        .unwrap();
        assert_eq!(
            card,
            (
                "PL1".to_owned(),
                "List".to_owned(),
                "Chan".to_owned(),
                Some("https://img/t.jpg".to_owned()),
                Some(4)
            )
        );
        // Innertube thumbnail list: the largest (last) entry wins,
        // a string count parses, a missing title falls back to id.
        let card = channel_playlist_card(&json!({
            "playlistId": "PL2",
            "playlistThumbnail": [
                { "url": "https://img/s.jpg" }, { "url": "https://img/l.jpg" }
            ],
            "videoCount": "12"
        }))
        .unwrap();
        assert_eq!(card.1, "PL2");
        assert_eq!(card.3.as_deref(), Some("https://img/l.jpg"));
        assert_eq!(card.4, Some(12));
        assert!(channel_playlist_card(&json!({ "title": "No id" })).is_none());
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
        assert_eq!(
            screen_for_route(&Route::External(ExternalTarget::Twitch {
                tab: None,
                query: String::new()
            })),
            Screen::External
        );
        assert_eq!(
            destination_from_hash("#/external-channel?platform=mediaccc&id=38c3"),
            Destination::Route(Route::External(ExternalTarget::Channel {
                platform: "mediaccc".into(),
                id: "38c3".into(),
                tab: None
            }))
        );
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
        // A bare external-home link opens the platform menu.
        assert_eq!(
            destination_from_hash("#/external-home"),
            Destination::PlatformMenu
        );
        assert_eq!(
            hash_for_destination(&Destination::PlatformMenu),
            "#/external-home"
        );
        assert_eq!(destination_from_hash("#/about"), Destination::About);
        assert_eq!(destination_from_hash("#/downloads"), Destination::Downloads);
        assert_eq!(hash_for_destination(&Destination::Downloads), "#/downloads");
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
    fn tab_session_round_trips_and_rejects_unrestorable_tabs() {
        let watch_tab = TabState::new(
            "main".into(),
            Destination::Route(Route::Watch { id: "abc".into() }),
            false,
        );
        let session =
            tabs_session_value(std::slice::from_ref(&watch_tab), "main", &[]).expect("session");
        assert_eq!(session["activeTabId"], "main");
        assert_eq!(session["tabs"][0]["url"], "#/watch/abc");
        assert_eq!(
            tabs_from_session(&session).map(|(tabs, _, _)| tabs[0].destination.clone()),
            Some(Destination::Route(Route::Watch { id: "abc".into() }))
        );
        // Nav destinations carry their label as the tab title.
        let downloads_tab = TabState::new("main".into(), Destination::Downloads, false);
        let session = tabs_session_value(&[downloads_tab], "main", &[]).expect("session");
        assert_eq!(session["tabs"][0]["title"], "Downloads");
        assert_eq!(
            tabs_from_session(&session).map(|(tabs, _, _)| tabs[0].destination.clone()),
            Some(Destination::Downloads)
        );
        // An unknown hash is never saved.
        let unknown_tab =
            TabState::new("main".into(), Destination::Unknown("#/nope".into()), false);
        assert_eq!(tabs_session_value(&[unknown_tab], "main", &[]), None);
        // Bare route paths restore; a stale active id falls back
        // to the first restorable tab, skipping incognito and
        // external urls.
        let session = json!({
            "tabs": [
                { "id": "secret", "url": "#/history", "isIncognito": true },
                { "id": "ext", "url": "https://example.com/watch" },
                { "id": "a", "url": "/subscriptions" },
            ],
            "activeTabId": "gone",
            "closedTabs": [],
        });
        let (tabs, active, _) = tabs_from_session(&session).expect("restored");
        assert_eq!(active, "a");
        assert_eq!(
            tabs[0].destination,
            Destination::Route(Route::Subscriptions)
        );
        // The active tab wins when it is restorable.
        let session = json!({
            "tabs": [
                { "id": "a", "url": "#/trending" },
                { "id": "b", "url": "#/popular" },
            ],
            "activeTabId": "b",
        });
        let (tabs, active, _) = tabs_from_session(&session).expect("restored");
        assert_eq!(active, "b");
        assert_eq!(tabs.len(), 2);
        for bad in [
            json!(null),
            json!({}),
            json!({ "tabs": [] }),
            json!({ "tabs": [{ "id": "x", "url": "#/nope" }] }),
            json!({ "tabs": [{ "id": "x" }] }),
        ] {
            assert_eq!(tabs_from_session(&bad), None, "{bad}");
        }
    }

    #[test]
    fn session_load_reply_separates_failed_invoke_from_no_session() {
        // No saved session: the shell replies `null`, which is
        // not a failure and must not banner.
        assert_eq!(session_load_reply(Ok(json!(null))), Ok(None));
        // Nothing restorable is likewise `Ok(None)`: the shell
        // returns `null` for corrupt and unreadable files too,
        // so the renderer cannot call this a read failure.
        assert_eq!(session_load_reply(Ok(json!({ "tabs": [] }))), Ok(None));
        // Only a rejected invoke is a visible failure.
        assert!(session_load_reply(Err("invoke failed".into())).is_err());
        let session = json!({
            "tabs": [{ "id": "a", "url": "#/trending" }],
            "activeTabId": "a",
        });
        assert_eq!(
            session_load_reply(Ok(session)).map(|loaded| loaded.map(|(_, active, _)| active)),
            Ok(Some("a".to_owned()))
        );
    }

    #[test]
    fn web_persisted_tabs_round_trip_through_renderer_state() {
        let tabs = vec![
            TabState::new("main".into(), Destination::Route(Route::Home), false),
            TabState::new(
                "tab-2".into(),
                Destination::Route(Route::Watch { id: "abc".into() }),
                false,
            ),
            TabState::new("tab-3".into(), Destination::Unknown("#/nope".into()), false),
        ];
        // Unknown-hash tabs never persist; the active tab and
        // each route survive the round trip.
        let persisted = persisted_tab_state(&tabs, "tab-2");
        assert_eq!(persisted.tabs.len(), 2);
        assert_eq!(persisted.tabs[1].url, "#/watch/abc");
        assert_eq!(persisted.tabs[1].title, "Watch abc");
        assert_eq!(persisted.active_tab_id.as_deref(), Some("tab-2"));
        // The incognito route never reaches the URL hash.
        assert_eq!(hash_for_tab(&tabs[1].destination, true), "#/");
        assert_eq!(hash_for_tab(&tabs[1].destination, false), "#/watch/abc");
        let (restored, active) = tabs_from_persisted(&persisted).expect("restored");
        assert_eq!(restored, tabs[..2]);
        assert_eq!(active, "tab-2");
        // An active id that dropped out falls back to the
        // first saved tab, on save and on restore alike.
        assert_eq!(
            persisted_tab_state(&tabs, "tab-3").active_tab_id.as_deref(),
            Some("main")
        );
        // Incognito and unroutable persisted tabs never
        // restore, and an empty session restores nothing.
        let mut secret = persisted.clone();
        secret.tabs[1].is_incognito = true;
        secret.tabs.push(crate::persist::PersistedTab {
            id: "ext".into(),
            url: "https://example.com/watch".into(),
            ..Default::default()
        });
        let (restored, active) = tabs_from_persisted(&secret).expect("restored");
        assert_eq!(restored.len(), 1);
        assert_eq!(active, "main");
        assert_eq!(
            tabs_from_persisted(&crate::persist::PersistedTabState::default()),
            None
        );
        assert_eq!(
            persisted_tab_state(&[], "main"),
            crate::persist::PersistedTabState::default()
        );
    }

    #[test]
    fn multi_tab_open_close_cycle_and_session_round_trip() {
        let home = Destination::Route(Route::Home);
        let search = Destination::Route(Route::Search {
            query: "lofi".into(),
        });
        let watch = Destination::Route(Route::Watch { id: "abc".into() });
        let mut tabs = vec![TabState::new("main".into(), home.clone(), false)];
        let mut closed = Vec::new();
        let search_id = open_tab(&mut tabs, &closed, search.clone(), false).expect("tab opens");
        let watch_id = open_tab(&mut tabs, &closed, watch.clone(), false).expect("tab opens");
        assert_ne!(search_id, watch_id);
        assert_eq!(tab_title(&search), "Search: lofi");
        assert_eq!(tab_title(&watch), "Watch abc");

        // Pinning moves the tab to the pinned block's edge
        // and survives the session round-trip below;
        // unpinning drops it before the first unpinned tab.
        assert!(toggle_tab_pinned(&mut tabs, &watch_id));
        assert_eq!(
            tabs.iter().map(|tab| tab.id.as_str()).collect::<Vec<_>>(),
            [watch_id.as_str(), "main", search_id.as_str()]
        );
        assert!(tabs[0].pinned);
        assert!(!toggle_tab_pinned(&mut tabs, "missing"));
        assert!(toggle_tab_pinned(&mut tabs, &watch_id));
        assert_eq!(
            tabs.iter().map(|tab| tab.id.as_str()).collect::<Vec<_>>(),
            [watch_id.as_str(), "main", search_id.as_str()]
        );
        assert!(!tabs[0].pinned);
        assert!(toggle_tab_pinned(&mut tabs, &search_id));
        assert_eq!(
            tabs.iter().map(|tab| tab.id.as_str()).collect::<Vec<_>>(),
            [search_id.as_str(), watch_id.as_str(), "main"]
        );

        // Cycling wraps both ways and needs two tabs.
        assert_eq!(
            cycle_tab(&tabs, &watch_id, true).map(|tab| tab.id.as_str()),
            Some("main")
        );
        assert_eq!(
            cycle_tab(&tabs, "main", false).map(|tab| tab.id.as_str()),
            Some(watch_id.as_str())
        );
        assert_eq!(cycle_tab(&tabs[..1], "main", true), None);

        // The whole strip plus closed stack round-trips.
        let session = tabs_session_value(&tabs, &search_id, &closed).expect("session");
        let (restored, active, restored_closed) = tabs_from_session(&session).expect("restored");
        assert_eq!(restored, tabs);
        assert_eq!(active, search_id);
        assert!(restored_closed.is_empty());

        // Closing an inactive tab keeps the active one shown;
        // closing the active tab shows its neighbor; the
        // closed stack records both for reopen.
        assert_eq!(close_tab(&mut tabs, &mut closed, &search_id, "main"), None);
        assert_eq!(
            close_tab(&mut tabs, &mut closed, &search_id, &search_id),
            Some((watch_id.clone(), watch.clone()))
        );
        assert_eq!(closed.len(), 2);
        assert_eq!(closed[1].destination, search);

        // Closing the last tab replaces it with Home.
        let show =
            close_tab(&mut tabs, &mut closed, &watch_id, &watch_id).expect("replacement tab");
        assert_eq!(show.1, home);
        assert_eq!(tabs.len(), 1);
        assert_eq!(tabs[0].destination, home);

        // An explicit startup tab appends after restored tabs
        // and stays active, even on an id collision.
        let (merged, merged_active) = merge_open_tabs(
            vec![TabState::new("main".into(), home.clone(), false)],
            &[],
            vec![TabState::new("main".into(), watch.clone(), false)],
            "main",
            true,
            None,
        );
        assert_eq!(merged.len(), 2);
        assert_ne!(merged[0].id, merged[1].id);
        assert_eq!(merged_active, merged[1].id);
        assert_eq!(merged[1].destination, watch);

        // A startup tab naming a restored destination reuses it
        // instead of duplicating the tab.
        let (merged, merged_active) = merge_open_tabs(
            vec![TabState::new("saved".into(), watch.clone(), false)],
            &[],
            vec![TabState::new("main".into(), watch.clone(), false)],
            "main",
            true,
            Some("saved"),
        );
        assert_eq!(merged.len(), 1);
        assert_eq!(merged_active, "saved");

        // Reloading with several restored tabs on the same
        // destination (every new tab opens Home) reuses the
        // saved active tab, not the first duplicate: the tab
        // active last stays active after the reload.
        let (merged, merged_active) = merge_open_tabs(
            vec![
                TabState::new("first".into(), home.clone(), false),
                TabState::new("last".into(), home.clone(), false),
            ],
            &[],
            vec![TabState::new("main".into(), home.clone(), false)],
            "main",
            true,
            Some("last"),
        );
        assert_eq!(merged.len(), 2);
        assert_eq!(merged_active, "last");

        // A startup hash naming another destination than the
        // saved active tab's still wins: the saved active
        // preference only breaks ties among duplicates of
        // the destination the hash names.
        let (merged, merged_active) = merge_open_tabs(
            vec![
                TabState::new("first".into(), watch.clone(), false),
                TabState::new("last".into(), home.clone(), false),
            ],
            &[],
            vec![TabState::new("main".into(), watch.clone(), false)],
            "main",
            true,
            Some("last"),
        );
        assert_eq!(merged.len(), 2);
        assert_eq!(merged_active, "first");

        // A session restore (no reuse) keeps duplicate open
        // tabs instead of collapsing them into the restored one.
        let (merged, _) = merge_open_tabs(
            vec![TabState::new("saved".into(), watch.clone(), false)],
            &[],
            vec![
                TabState::new("a".into(), watch.clone(), false),
                TabState::new("b".into(), watch.clone(), false),
            ],
            "a",
            false,
            None,
        );
        assert_eq!(merged.len(), 3);

        // Reopening keeps the pinned flag and stored title
        // and lands at the pinned block's edge; an incognito
        // entry on the stack drops instead of reopening as a
        // normal tab.
        let mut strip = vec![
            TabState::new("main".into(), home.clone(), false),
            TabState::new("b".into(), search.clone(), false),
        ];
        strip[0].pinned = true;
        let mut pinned_closed = TabState::new("gone".into(), watch.clone(), false);
        pinned_closed.pinned = true;
        pinned_closed.title = "Kept title".into();
        let mut stack = vec![
            pinned_closed,
            TabState::new("secret".into(), watch.clone(), true),
        ];
        let reopened = reopen_tab(&mut strip, &mut stack).expect("reopens");
        assert!(stack.is_empty());
        assert_eq!(strip[1].id, reopened);
        assert!(strip[1].pinned);
        assert_eq!(strip[1].title, "Kept title");
        assert_eq!(strip[1].destination, watch);
        assert_eq!(reopen_tab(&mut strip, &mut stack), None);

        // Toggling pin on a scattered strip restores the
        // pinned block instead of only moving the one tab.
        let mut scattered = vec![
            TabState::new("a".into(), home.clone(), false),
            TabState::new("b".into(), search.clone(), false),
            TabState::new("c".into(), watch.clone(), false),
        ];
        scattered[2].pinned = true;
        assert!(toggle_tab_pinned(&mut scattered, "a"));
        assert_eq!(
            scattered
                .iter()
                .map(|tab| tab.id.as_str())
                .collect::<Vec<_>>(),
            ["a", "c", "b"]
        );

        // A merge puts pinned tabs first again, and an open
        // tab whose id a closed tab holds gets a fresh id.
        let mut pinned_open = TabState::new("main".into(), watch.clone(), false);
        pinned_open.pinned = true;
        let (merged, merged_active) = merge_open_tabs(
            vec![TabState::new("saved".into(), home.clone(), false)],
            &[TabState::new("main".into(), search.clone(), false)],
            vec![pinned_open],
            "main",
            false,
            None,
        );
        assert_eq!(merged.len(), 2);
        assert!(merged[0].pinned);
        assert_ne!(merged[0].id, "main");
        assert_eq!(merged_active, merged[0].id);
    }

    #[test]
    fn tab_caps_landing_and_history_return() {
        let home = Destination::Route(Route::Home);
        let watch = Destination::Route(Route::Watch { id: "abc".into() });
        let tab = |id: String, destination: Destination, incognito: bool| {
            TabState::new(id, destination, incognito)
        };
        // Opening stops at the cap instead of growing past what
        // the session can save.
        let mut tabs: Vec<TabState> = (0..MAX_SESSION_TABS)
            .map(|n| tab(format!("t{n}"), home.clone(), false))
            .collect();
        assert_eq!(open_tab(&mut tabs, &[], watch.clone(), false), None);
        assert_eq!(tabs.len(), MAX_SESSION_TABS);
        // Reopening at the cap leaves the closed stack
        // untouched instead of popping and losing the tab.
        let mut stack = vec![tab("gone".into(), watch.clone(), false)];
        assert_eq!(reopen_tab(&mut tabs, &mut stack), None);
        assert_eq!(stack.len(), 1);
        // A stack of only incognito/unknown-hash entries
        // pops to empty and reopens nothing; the caller
        // stores that pruned stack so the next click falls
        // through instead of repeating this one.
        let mut strip = vec![tab("main".into(), home.clone(), false)];
        let mut stack = vec![
            tab("secret".into(), watch.clone(), true),
            tab("junk".into(), Destination::Unknown("#/nope".into()), false),
        ];
        assert_eq!(reopen_tab(&mut strip, &mut stack), None);
        assert!(stack.is_empty());
        assert_eq!(strip.len(), 1);
        // Merging a full saved strip with an open tab trims
        // to the cap and keeps the active tab; the reopen
        // and RestoreSession callers compare lengths to
        // banner that trim.
        let (merged, merged_active) = merge_open_tabs(
            tabs.clone(),
            &[],
            vec![tab("open".into(), watch.clone(), false)],
            "open",
            false,
            None,
        );
        assert_eq!(merged.len(), MAX_SESSION_TABS);
        assert_eq!(merged_active, "open");
        // Saving caps at the same bound and keeps the active
        // tab even when it sits past the tail cut.
        let last = format!("t{}", MAX_SESSION_TABS - 1);
        let mut over = tabs.clone();
        over.push(tab("extra".into(), watch.clone(), false));
        let session = tabs_session_value(&over, "extra", &[]).expect("session");
        assert_eq!(
            session["tabs"].as_array().map(Vec::len),
            Some(MAX_SESSION_TABS)
        );
        assert_eq!(session["activeTabId"], "extra");
        assert!(session["tabs"]
            .as_array()
            .expect("tabs")
            .iter()
            .any(|entry| entry["id"] == "extra"));
        let persisted = persisted_tab_state(&over, "extra");
        assert_eq!(persisted.tabs.len(), MAX_SESSION_TABS);
        assert_eq!(persisted.active_tab_id.as_deref(), Some("extra"));
        // Saving caps the closed stack at its newest entries,
        // still oldest first.
        let closed_over: Vec<TabState> = (0..MAX_CLOSED_TABS + 5)
            .map(|n| tab(format!("c{n}"), watch.clone(), false))
            .collect();
        let session = tabs_session_value(&over, "extra", &closed_over).expect("session");
        let closed_saved = session["closedTabs"].as_array().expect("closed tabs");
        assert_eq!(closed_saved.len(), MAX_CLOSED_TABS);
        assert_eq!(closed_saved[0]["id"], "c5");
        assert_eq!(
            closed_saved[MAX_CLOSED_TABS - 1]["id"],
            format!("c{}", MAX_CLOSED_TABS + 4)
        );
        // Restoring caps open and closed lists through the
        // core sanitizer: the active tab past the cap is
        // kept, the closed stack keeps its newest entries
        // (stored oldest first), and overlong ids drop.
        let session = json!({
            "tabs": (0..MAX_SESSION_TABS + 5)
                .map(|n| json!({ "id": format!("t{n}"), "url": "#/trending" }))
                .collect::<Vec<_>>(),
            "activeTabId": format!("t{}", MAX_SESSION_TABS + 4),
            "closedTabs": (0..MAX_CLOSED_TABS + 5)
                .map(|n| json!({ "id": format!("c{n}"), "url": "#/popular" }))
                .collect::<Vec<_>>(),
        });
        let (restored, active, restored_closed) = tabs_from_session(&session).expect("restored");
        assert_eq!(restored.len(), MAX_SESSION_TABS);
        assert_eq!(active, format!("t{}", MAX_SESSION_TABS + 4));
        assert_eq!(restored_closed.len(), MAX_CLOSED_TABS);
        assert_eq!(restored_closed[0].id, "c5");
        assert_eq!(
            restored_closed[MAX_CLOSED_TABS - 1].id,
            format!("c{}", MAX_CLOSED_TABS + 4)
        );
        let session = json!({
            "tabs": [
                { "id": "x".repeat(129), "url": "#/trending" },
                { "id": "ok", "url": "#/trending" },
            ],
            "activeTabId": "ok",
        });
        let (restored, active, _) = tabs_from_session(&session).expect("restored");
        assert_eq!(restored.len(), 1);
        assert_eq!(active, "ok");
        // Landing keeps the saved tabs and shows Home, reusing
        // an existing Home tab; a full strip keeps its active.
        let (landed, active) = landing_tabs(
            vec![tab("a".into(), watch.clone(), false)],
            &[],
            "a",
            home.clone(),
        );
        assert_eq!(landed.len(), 2);
        assert_eq!(landed[1].destination, home);
        assert_eq!(active, landed[1].id);
        let (landed, active) = landing_tabs(
            vec![
                tab("a".into(), watch.clone(), false),
                tab("b".into(), home.clone(), false),
            ],
            &[],
            "a",
            home.clone(),
        );
        assert_eq!(landed.len(), 2);
        assert_eq!(active, "b");
        let full: Vec<TabState> = (0..MAX_SESSION_TABS)
            .map(|n| tab(format!("t{n}"), watch.clone(), false))
            .collect();
        let (landed, active) = landing_tabs(full, &[], &last, home.clone());
        assert_eq!(landed.len(), MAX_SESSION_TABS);
        assert_eq!(active, last);
        // History out of incognito lands on the matching normal
        // tab, else the first normal one, else nowhere.
        let strip = vec![
            tab("secret".into(), watch.clone(), true),
            tab("a".into(), Destination::Route(Route::Trending), false),
            tab("b".into(), watch.clone(), false),
        ];
        assert_eq!(history_return_tab(&strip, &watch).as_deref(), Some("b"));
        assert_eq!(history_return_tab(&strip, &home).as_deref(), Some("a"));
        assert_eq!(history_return_tab(&strip[..1], &watch), None);
    }

    #[test]
    fn innertube_shell_args_pick_endpoint_body_and_key() {
        let context = InnertubeContext {
            client_name: "WEB".into(),
            client_version: "2.20260623.01.00".into(),
            hl: "en".into(),
            gl: "US".into(),
            visitor_data: None,
            api_key: Some("key-1".into()),
            client_name_id: None,
        };
        let watch =
            innertube_shell_args(&Route::Watch { id: "abc".into() }, &context).expect("watch args");
        assert_eq!(watch["endpoint"], "player");
        assert_eq!(watch["body"]["videoId"], "abc");
        assert_eq!(watch["apiKey"], "key-1");
        let search = innertube_shell_args(
            &Route::Search {
                query: "lofi".into(),
            },
            &context,
        )
        .expect("search args");
        assert_eq!(search["endpoint"], "search");
        assert_eq!(search["body"]["query"], "lofi");
        // Routes the local API does not answer, and an empty
        // search, get no invoke; the plan fallback decides.
        assert_eq!(innertube_shell_args(&Route::History, &context), None);
        assert_eq!(
            innertube_shell_args(&Route::Search { query: "  ".into() }, &context),
            None
        );
    }

    #[test]
    fn startup_behavior_and_restore_gate() {
        for behavior in [
            None,
            Some("loadAllTabs"),
            Some("restoreTabLoadState"),
            Some("loadLastActiveTab"),
            Some("bogus"),
        ] {
            assert_eq!(startup_tab_action(behavior), StartupTabAction::Restore);
        }
        assert_eq!(
            startup_tab_action(Some("loadLandingPage")),
            StartupTabAction::Landing
        );
        assert_eq!(
            startup_tab_action(Some("emptySession")),
            StartupTabAction::Clear
        );
        // Only the empty-hash placeholder is replaced by a restore.
        assert!(restore_replaces(&Destination::Route(Route::Default)));
        assert!(!restore_replaces(&Destination::Route(Route::Home)));
        assert!(!restore_replaces(&Destination::Route(Route::Watch {
            id: "abc".into()
        })));
    }

    #[test]
    fn menu_ids_map_to_renderer_actions() {
        let nav = |route: Route| Some(MenuAction::Navigate(Destination::Route(route)));
        assert_eq!(menu_action("navigate-home"), nav(Route::Home));
        assert_eq!(menu_action("new-tab"), Some(MenuAction::NewTab));
        assert_eq!(menu_action("close-tab"), Some(MenuAction::CloseTab));
        assert_eq!(menu_action("next-tab"), Some(MenuAction::NextTab));
        assert_eq!(menu_action("previous-tab"), Some(MenuAction::PreviousTab));
        assert_eq!(
            menu_action("navigate-subscriptions"),
            nav(Route::Subscriptions)
        );
        assert_eq!(
            menu_action("navigate-channels"),
            nav(Route::SubscribedChannels)
        );
        assert_eq!(menu_action("navigate-trending"), nav(Route::Trending));
        assert_eq!(menu_action("navigate-popular"), nav(Route::Popular));
        assert_eq!(menu_action("navigate-playlists"), nav(Route::UserPlaylists));
        assert_eq!(menu_action("navigate-history"), nav(Route::History));
        assert_eq!(
            menu_action("navigate-downloads"),
            Some(MenuAction::Navigate(Destination::Downloads))
        );
        assert_eq!(menu_action("preferences"), nav(Route::RedirectRoot));
        assert_eq!(menu_action("profile-manager"), nav(Route::RedirectRoot));
        assert_eq!(menu_action("history-back"), Some(MenuAction::HistoryBack));
        assert_eq!(
            menu_action("history-forward"),
            Some(MenuAction::HistoryForward)
        );
        assert_eq!(menu_action("reload-tab"), Some(MenuAction::Reload));
        assert_eq!(
            menu_action("new-incognito-tab"),
            Some(MenuAction::NewIncognitoTab)
        );
        assert_eq!(
            menu_action("reopen-closed-tab"),
            Some(MenuAction::ReopenClosedTab)
        );
        assert_eq!(
            menu_action("reopen-closed-window"),
            Some(MenuAction::RestoreSession)
        );
        // Shell-handled and not-yet-renderable ids are ignored.
        for id in [
            "new-window",
            "minimize",
            "close-window",
            "toggle-fullscreen",
            "toggle-devtools",
            "zoom-in",
            "zoom-out",
            "zoom-reset",
            "inspect-element",
            "gpu-internals",
            "bogus",
            "",
        ] {
            assert_eq!(menu_action(id), None, "{id}");
        }
    }

    #[test]
    fn context_menu_payloads_open_tabs_or_are_ignored() {
        let open = |route: &str, incognito: bool| {
            Some(ContextMenuAction::OpenTab {
                destination: destination_from_hash(route),
                incognito,
            })
        };
        // Link items: plain and incognito, title not carried.
        assert_eq!(
            context_menu_action(&json!({
                "action": "open-in-new-tab",
                "route": "#/watch/abc123",
                "title": "Some video",
                "incognito": false,
            })),
            open("#/watch/abc123", false)
        );
        assert_eq!(
            context_menu_action(&json!({
                "action": "open-in-new-tab",
                "route": "#/channel/UC1/videos",
                "title": "",
                "incognito": true,
            })),
            open("#/channel/UC1/videos", true)
        );
        // Search-selection items carry the percent-encoded
        // selection as the search route.
        assert_eq!(
            context_menu_action(&json!({
                "action": "open-in-new-tab",
                "route": "#/search/hello%20world",
                "incognito": false,
            })),
            Some(ContextMenuAction::OpenTab {
                destination: Destination::Route(Route::Search {
                    query: "hello world".into(),
                }),
                incognito: false,
            })
        );
        // About/downloads keep their own destinations.
        assert_eq!(
            context_menu_action(&json!({
                "action": "open-in-new-tab",
                "route": "#/downloads",
            })),
            Some(ContextMenuAction::OpenTab {
                destination: Destination::Downloads,
                incognito: false,
            })
        );
        // A missing or non-boolean incognito flag is a plain tab.
        assert_eq!(
            context_menu_action(&json!({
                "action": "open-in-new-tab",
                "route": "#/home",
                "incognito": "yes",
            })),
            open("#/home", false)
        );
        // Everything else is ignored, not faked: other actions,
        // external or unknown routes, malformed payloads.
        for payload in [
            json!({ "action": "open-in-new-window", "route": "#/watch/abc" }),
            json!({ "action": "open-in-new-tab", "route": "https://example.com/" }),
            json!({ "action": "open-in-new-tab", "route": "/watch/abc" }),
            json!({ "action": "open-in-new-tab", "route": "#/nope" }),
            json!({ "action": "open-in-new-tab" }),
            json!({ "route": "#/watch/abc" }),
            json!("open-in-new-tab"),
            json!(null),
        ] {
            assert_eq!(context_menu_action(&payload), None, "{payload}");
        }
    }

    #[test]
    fn incognito_tabs_never_reach_sessions_or_the_closed_stack() {
        let mut tabs = vec![TabState::new(
            "main".into(),
            Destination::Route(Route::Home),
            false,
        )];
        let mut closed = Vec::new();
        let secret_id = open_tab(
            &mut tabs,
            &closed,
            Destination::Route(Route::Watch { id: "abc".into() }),
            true,
        )
        .expect("tab opens");
        // The shell session holds only the normal tab, with
        // the active id repaired off the incognito tab.
        let session = tabs_session_value(&tabs, &secret_id, &closed).expect("session");
        assert_eq!(session["tabs"].as_array().map(Vec::len), Some(1));
        assert_eq!(session["activeTabId"], "main");
        // The web session drops it at save time too, with
        // the active id repaired off it.
        let persisted = persisted_tab_state(&tabs, &secret_id);
        assert_eq!(persisted.tabs.len(), 1);
        assert_eq!(persisted.active_tab_id.as_deref(), Some("main"));
        let (restored, active) = tabs_from_persisted(&persisted).expect("restored");
        assert_eq!(restored.len(), 1);
        assert_eq!(active, "main");
        // Closing it records nothing to reopen, and a strip of
        // only incognito tabs saves no session at all.
        assert!(close_tab(&mut tabs, &mut closed, &secret_id, &secret_id).is_some());
        assert!(closed.is_empty());
        tabs[0].incognito = true;
        assert_eq!(tabs_session_value(&tabs, "main", &closed), None);
    }

    #[test]
    fn closed_tabs_and_pin_title_survive_the_web_session() {
        let mut pinned = TabState::new(
            "tab-2".into(),
            Destination::Route(Route::Watch { id: "abc".into() }),
            false,
        );
        pinned.pinned = true;
        pinned.title = "Real video title".into();
        let open = vec![TabState::new(
            "main".into(),
            Destination::Route(Route::Home),
            false,
        )];
        // Pin and stored title round-trip through both the
        // shell session and the persisted web session.
        let session = tabs_session_value(&[pinned.clone()], "tab-2", &[]).expect("session");
        assert_eq!(session["tabs"][0]["isPinned"], true);
        assert_eq!(session["tabs"][0]["title"], "Real video title");
        let (restored, _, _) = tabs_from_session(&session).expect("restored");
        assert_eq!(restored, vec![pinned.clone()]);
        let persisted = persisted_tab_state(std::slice::from_ref(&pinned), "tab-2");
        assert!(persisted.tabs[0].is_pinned);
        let (restored, _) = tabs_from_persisted(&persisted).expect("restored");
        assert_eq!(restored, vec![pinned.clone()]);
        // Navigating drops the stored title, not the pin.
        let mut moved = pinned.clone();
        moved.navigate_to(Destination::Route(Route::Trending));
        assert!(moved.title.is_empty());
        assert!(moved.pinned);
        assert_eq!(moved.display_title(), tab_title(&moved.destination));

        // The closed stack persists and restores for reopen,
        // minus incognito, unknown, and already-open entries.
        let closed = vec![
            pinned.clone(),
            TabState::new("secret".into(), Destination::Route(Route::History), true),
            TabState::new("junk".into(), Destination::Unknown("#/nope".into()), false),
            TabState::new("main".into(), Destination::Route(Route::Popular), false),
        ];
        let persisted_closed = persisted_closed_tabs(&closed);
        assert_eq!(persisted_closed.len(), 3);
        let restored_closed = closed_tabs_from_persisted(&persisted_closed, &open);
        assert_eq!(restored_closed, vec![pinned]);
    }

    #[test]
    fn landing_page_setting_and_sync_deletion_prompt_wiring() {
        // The landing setting opens its page; anything outside
        // the allowlist falls back to Home.
        assert_eq!(
            landing_destination(Some("subscriptions")),
            Destination::Route(Route::Subscriptions)
        );
        assert_eq!(
            landing_destination(Some("notes")),
            Destination::Route(Route::Notes)
        );
        for bad in [Some("watch/abc"), Some("../../etc"), Some(""), None] {
            assert_eq!(
                landing_destination(bad),
                Destination::Route(Route::Home),
                "{bad:?}"
            );
        }
        // loadLandingPage shows the landing page, reusing its
        // tab when one is already open.
        let watch = Destination::Route(Route::Watch { id: "abc".into() });
        let subs = Destination::Route(Route::Subscriptions);
        let (landed, active) = landing_tabs(
            vec![TabState::new("a".into(), watch.clone(), false)],
            &[],
            "a",
            subs.clone(),
        );
        assert_eq!(landed.len(), 2);
        assert_eq!(landed[1].destination, subs);
        assert_eq!(active, landed[1].id);
        let (landed, active) = landing_tabs(
            vec![
                TabState::new("a".into(), watch, false),
                TabState::new("b".into(), subs.clone(), false),
            ],
            &[],
            "a",
            subs,
        );
        assert_eq!(landed.len(), 2);
        assert_eq!(active, "b");

        // A pending deletion review is never swapped while
        // the user decides; choices keep the shell spelling.
        let prompt = sync_deletion_prompt_from_value(&json!({
            "collection": "history",
            "deleted": 3,
            "previous": 10,
            "items": [{ "id": "v1", "name": "Video" }],
        }))
        .expect("prompt");
        assert_eq!(
            accept_sync_deletion(&None, prompt.clone()),
            Some(prompt.clone())
        );
        // The shell's re-emit of the prompt already shown
        // (asked for when the listener registered) is
        // refused, while the same prompt re-emitted into a
        // reloaded renderer, whose signal starts empty, is
        // the waiting review surfacing at last.
        assert_eq!(
            accept_sync_deletion(&Some(prompt.clone()), prompt.clone()),
            None
        );
        assert_eq!(
            accept_sync_deletion(&None, prompt.clone()),
            Some(prompt.clone())
        );
        assert_eq!(sync_deletion_choice_name(SyncDeletionChoice::Keep), "keep");
        assert_eq!(
            sync_deletion_choice_name(SyncDeletionChoice::Delete),
            "delete"
        );
        assert_eq!(
            sync_deletion_choice_name(SyncDeletionChoice::Dismiss),
            "dismiss"
        );
    }

    #[test]
    fn header_search_searches_text_and_opens_youtube_urls() {
        assert_eq!(header_search_destination("  "), None);
        assert_eq!(
            header_search_destination("  lofi beats "),
            Some(Destination::Route(Route::Search {
                query: "lofi beats".to_owned(),
            }))
        );
        assert_eq!(
            header_search_destination("https://www.youtube.com/watch?v=dQw4w9WgXcQ"),
            Some(Destination::Route(Route::Watch {
                id: "dQw4w9WgXcQ".to_owned(),
            }))
        );
        // The plain-query fallback caps at the deep-link
        // search bound, by bytes: a multibyte query stops at
        // a character boundary inside 512 bytes, and control
        // characters never reach the tab title.
        assert_eq!(
            header_search_destination(&"a".repeat(600)),
            Some(Destination::Route(Route::Search {
                query: "a".repeat(512),
            }))
        );
        assert_eq!(
            header_search_destination(&"é".repeat(300)),
            Some(Destination::Route(Route::Search {
                query: "é".repeat(256),
            }))
        );
        assert_eq!(
            header_search_destination("lofi\nbeats"),
            Some(Destination::Route(Route::Search {
                query: "lofi beats".to_owned(),
            }))
        );
    }

    #[test]
    fn theme_resolution_and_pairing_outcome_are_honest() {
        let mut data = AppData::default();
        // Unset defaults to `system`, like the original: the OS
        // scheme picks Tally Light or Tally Dark. A stored
        // explicit choice (even `openTubeXDark`) is never
        // rewritten by this default.
        assert_eq!(
            resolved_theme(&data, false),
            ("openTubeXLight".to_owned(), true)
        );
        assert_eq!(
            resolved_theme(&data, true),
            ("openTubeXDark".to_owned(), false)
        );
        data.settings.insert("baseTheme".into(), json!("system"));
        assert_eq!(
            resolved_theme(&data, true),
            ("openTubeXDark".to_owned(), false)
        );
        assert_eq!(
            resolved_theme(&data, false),
            ("openTubeXLight".to_owned(), true)
        );
        data.settings
            .insert("systemDarkTheme".into(), json!("dracula"));
        assert_eq!(resolved_theme(&data, true), ("dracula".to_owned(), false));
        // A named light theme wins over a dark OS scheme, and
        // an unknown/custom name follows the scheme.
        data.settings
            .insert("baseTheme".into(), json!("catppuccinLatte"));
        assert_eq!(
            resolved_theme(&data, true),
            ("catppuccinLatte".to_owned(), true)
        );
        // A saved Hot Pink selection falls back to dark.
        data.settings.insert("baseTheme".into(), json!("hotPink"));
        assert_eq!(resolved_theme(&data, false), ("dark".to_owned(), false));
        data.settings.insert("baseTheme".into(), json!("myTheme"));
        assert_eq!(resolved_theme(&data, true), ("myTheme".to_owned(), false));
        assert_eq!(resolved_theme(&data, false), ("myTheme".to_owned(), true));
        // Pairing on the plain web ends in a named error,
        // never pending.
        let state = pairing_unavailable(&PairingAction::Create {
            device_name: "desk".into(),
            origin: "https://sync.example".into(),
            account_id: "acct".into(),
            device_id: "dev-1".into(),
        });
        assert!(!state.is_pending());
        assert!(matches!(state, PairingState::Error(_)));
    }

    #[test]
    fn pairing_replies_map_to_state_and_sync_settings() {
        // The invoke arguments carry the whole contract shape,
        // null on the side the request does not have.
        assert_eq!(
            pairing_action_args(&PairingAction::Create {
                device_name: "desk".into(),
                origin: "https://sync.example".into(),
                account_id: "acct".into(),
                device_id: "dev-1".into(),
            }),
            json!({
                "action": "createPairingCode",
                "deviceName": "desk",
                "code": Value::Null,
                "origin": "https://sync.example",
                "invite": false,
                "accountId": "acct",
                "deviceId": "dev-1",
                "accountToken": Value::Null,
                "privacyKey": Value::Null,
                "privacySalt": Value::Null,
                "username": Value::Null,
            })
        );
        let use_action = |invite: bool| PairingAction::Use {
            code: "opentubex-pairing-invite:abc".into(),
            origin: "https://sync.example".into(),
            invite,
            device_name: "phone".into(),
            device_id: "dev-2".into(),
            account_id: None,
            account_token: None,
            privacy_key: None,
            privacy_salt: None,
            username: None,
        };
        assert_eq!(
            pairing_action_args(&use_action(true)),
            json!({
                "action": "usePairingCode",
                "deviceName": "phone",
                "code": "opentubex-pairing-invite:abc",
                "origin": "https://sync.example",
                "invite": true,
                "accountId": Value::Null,
                "deviceId": "dev-2",
                "accountToken": Value::Null,
                "privacyKey": Value::Null,
                "privacySalt": Value::Null,
                "username": Value::Null,
            })
        );
        // Approving another device's code is the one request
        // that carries this device's sync account, filled
        // from the sync settings; an empty setting stays null.
        let mut data = AppData::default();
        for (key, value) in [
            ("syncServerTokenAccountId", "acct"),
            ("syncServerUsername", "zan"),
            ("syncServerToken", "tok"),
            ("syncServerPrivacyKey", "privacy-key"),
            ("syncServerPrivacySalt", ""),
        ] {
            data.settings.insert(key.into(), json!(value));
        }
        let mut approving = use_action(false);
        fill_pairing_approver(&data, &mut approving);
        assert_eq!(
            pairing_action_args(&approving),
            json!({
                "action": "usePairingCode",
                "deviceName": "phone",
                "code": "opentubex-pairing-invite:abc",
                "origin": "https://sync.example",
                "invite": false,
                "accountId": "acct",
                "deviceId": "dev-2",
                "accountToken": "tok",
                "privacyKey": "privacy-key",
                "privacySalt": Value::Null,
                "username": "zan",
            })
        );
        // An invite never carries the approver: filling
        // clears stray values and the args builder drops
        // them too, so the secrets cannot ride along.
        let mut invite = approving.clone();
        if let PairingAction::Use { invite, .. } = &mut invite {
            *invite = true;
        }
        let stray = pairing_action_args(&invite);
        assert_eq!(stray["accountToken"], Value::Null);
        assert_eq!(stray["accountId"], Value::Null);
        fill_pairing_approver(&data, &mut invite);
        assert_eq!(invite, use_action(true));
        // A created reply is the code Settings shows; the
        // comparison code is optional, anything else errors
        // without echoing the reply.
        assert_eq!(
            pairing_action_state(
                &json!({
                    "state": "created",
                    "code": "opentubex-pairing-invite:xyz",
                    "comparisonCode": "123456",
                }),
                false,
            ),
            Ok(PairingState::Created {
                code: "opentubex-pairing-invite:xyz".into(),
                comparison_code: Some("123456".into()),
            })
        );
        assert_eq!(
            pairing_action_state(&json!({ "state": "created", "code": "abc" }), false),
            Ok(PairingState::Created {
                code: "abc".into(),
                comparison_code: None,
            })
        );
        assert!(pairing_action_state(&json!({ "state": "waiting" }), false).is_err());
        // Receiver actions carry no approver secret, a
        // cancelled receiver lands at idle, and a verify
        // poll reply keeps its comparison code without
        // saving anything.
        for (action, name) in [
            (
                PairingAction::Receive {
                    device_name: "phone".into(),
                    origin: "https://sync.example".into(),
                    device_id: "dev-2".into(),
                },
                "createReceiverPairingCode",
            ),
            (
                PairingAction::ConfirmReceiver {
                    origin: "https://sync.example".into(),
                },
                "confirmReceiverPairing",
            ),
            (
                PairingAction::CancelReceiver {
                    origin: "https://sync.example".into(),
                },
                "cancelReceiverPairing",
            ),
        ] {
            let args = pairing_action_args(&action);
            assert_eq!(args["action"], name);
            assert_eq!(args["accountToken"], Value::Null);
            assert_eq!(args["privacyKey"], Value::Null);
            assert_eq!(args["accountId"], Value::Null);
        }
        assert_eq!(
            pairing_action_state(
                &json!({ "state": "cancelled", "origin": "https://sync.example" }),
                false,
            ),
            Ok(PairingState::Idle)
        );
        assert_eq!(
            pairing_status_outcome(
                &json!({
                    "state": "verify",
                    "origin": "https://sync.example",
                    "comparisonCode": "042731",
                }),
                "https://sync.example",
            ),
            Ok(PairingStatus::Verify {
                comparison_code: "042731".into(),
                origin: "https://sync.example".into(),
            })
        );
        assert!(pairing_status_outcome(
            &json!({
                "state": "verify",
                "origin": "https://sync.example",
                "comparisonCode": "42731",
            }),
            "https://sync.example",
        )
        .is_err());
        // Paired from `pairing_action` carries no transfer to
        // save, so it is never shown as a finished pairing.
        assert!(pairing_action_state(
            &json!({
                "state": "paired",
                "origin": "https://sync.example",
            }),
            true,
        )
        .is_err());
        assert!(pairing_action_state(&json!({ "state": "created", "code": "" }), false).is_err());
        // An approved reply answers only an approving `Use`
        // and lands as approved with its comparison code;
        // a malformed code errors without echoing it.
        assert_eq!(
            pairing_action_state(
                &json!({ "state": "approved", "comparisonCode": "123456" }),
                true,
            ),
            Ok(PairingState::Approved {
                comparison_code: Some("123456".into()),
            })
        );
        assert_eq!(
            pairing_action_state(&json!({ "state": "approved" }), true),
            Ok(PairingState::Approved {
                comparison_code: None,
            })
        );
        assert!(pairing_action_state(
            &json!({ "state": "approved", "comparisonCode": "123456" }),
            false,
        )
        .is_err());
        let error = pairing_action_state(
            &json!({ "state": "approved", "comparisonCode": "secret!" }),
            true,
        )
        .unwrap_err();
        assert!(!error.contains("secret"));
        // Waiting keeps polling; paired maps the transfer onto
        // the sync settings, verification code excluded.
        assert_eq!(
            pairing_status_outcome(
                &json!({
                    "state": "waiting",
                    "origin": "https://sync.example",
                }),
                "https://sync.example",
            ),
            Ok(PairingStatus::Waiting)
        );
        assert_eq!(
            pairing_status_outcome(
                &json!({
                "state": "paired",
                "origin": "https://sync.example",
                "recipientDeviceId": "dev-2",
                "recipientDeviceName": "phone",
                "transfer": {
                    "username": "zan",
                    "token": "tok",
                    "key": "privacykey",
                    "salt": "privacysalt",
                    "verificationCode": "123456",
                },
                }),
                "https://sync.example",
            ),
            Ok(PairingStatus::Paired {
                origin: "https://sync.example".into(),
                settings: vec![
                    ("syncServerUrl", "https://sync.example".into()),
                    ("syncServerUsername", "zan".into()),
                    ("syncServerToken", "tok".into()),
                    ("syncServerPrivacyKey", "privacykey".into()),
                    ("syncServerPrivacySalt", "privacysalt".into()),
                    ("syncServerDeviceId", "dev-2".into()),
                    ("syncServerDeviceName", "phone".into()),
                ],
            })
        );
        // The invite poll's confirm reply: validated, and
        // its secret-bearing code redacted in Debug.
        let confirm = pairing_status_outcome(
            &json!({
                "state": "confirm",
                "code": "opentubex-pairing:secretcode",
                "comparisonCode": "042731",
                "recipientDeviceName": "Vector laptop",
                "origin": "https://sync.example",
            }),
            "https://sync.example",
        )
        .expect("confirm");
        assert_eq!(
            confirm,
            PairingStatus::Confirm {
                code: "opentubex-pairing:secretcode".into(),
                comparison_code: "042731".into(),
                recipient_device_name: "Vector laptop".into(),
                origin: "https://sync.example".into(),
            }
        );
        assert!(!format!("{confirm:?}").contains("secretcode"));
        for reply in [
            json!({
                "state": "confirm",
                "code": "has space",
                "comparisonCode": "042731",
                "recipientDeviceName": "Phone",
                "origin": "https://sync.example",
            }),
            json!({
                "state": "confirm",
                "code": "opentubex-pairing:abc",
                "comparisonCode": "42731",
                "recipientDeviceName": "Phone",
                "origin": "https://sync.example",
            }),
            json!({
                "state": "confirm",
                "code": "opentubex-pairing:abc",
                "comparisonCode": "042731",
                "recipientDeviceName": "",
                "origin": "https://sync.example",
            }),
        ] {
            assert!(pairing_status_outcome(&reply, "https://sync.example").is_err());
        }
        // A paired reply missing a secret is an error, and the
        // error carries none of the values it did carry.
        let error = pairing_status_outcome(
            &json!({
            "state": "paired",
            "origin": "https://sync.example",
            "recipientDeviceId": "dev-2",
            "recipientDeviceName": "phone",
            "transfer": {
                "username": "zan",
                "key": "privacykey",
                "salt": "privacysalt",
                "verificationCode": "123456",
            },
            }),
            "https://sync.example",
        )
        .unwrap_err();
        assert!(!error.contains("privacykey"));
        assert!(pairing_status_outcome(
            &json!({ "state": "mystery", "origin": "https://sync.example" }),
            "https://sync.example",
        )
        .is_err());
        // An unnamed recipient device still pairs; only the
        // name setting lands empty.
        let unnamed = pairing_status_outcome(
            &json!({
            "state": "paired",
            "origin": "https://sync.example",
            "recipientDeviceId": "dev-2",
            "recipientDeviceName": "",
            "transfer": {
                "username": "zan",
                "token": "tok",
                "key": "privacykey",
                "salt": "privacysalt",
                "verificationCode": "123456",
            },
            }),
            "https://sync.example",
        )
        .expect("paired");
        assert!(matches!(
            unnamed,
            PairingStatus::Paired { settings, .. }
                if settings.contains(&("syncServerDeviceName", String::new()))
        ));
        // A created reply never answers an approving `Use`:
        // the approver seals, it does not mint a code.
        assert!(
            pairing_action_state(&json!({ "state": "created", "code": "abc" }), true,).is_err()
        );
        // Poll replies for another origin are not this
        // invite's outcome, waiting or paired, and save
        // nothing.
        for state in ["waiting", "paired"] {
            assert!(pairing_status_outcome(
                &json!({ "state": state, "origin": "https://other.example" }),
                "https://sync.example",
            )
            .is_err());
        }
        // Malformed transfer fields never reach the settings
        // store: a non-six-digit verification code, a
        // whitespace-bearing token, an oversized key, and a
        // control-bearing device name all error.
        let paired_with = |transfer: Value, name: &str| {
            pairing_status_outcome(
                &json!({
                    "state": "paired",
                    "origin": "https://sync.example",
                    "recipientDeviceId": "dev-2",
                    "recipientDeviceName": name,
                    "transfer": transfer,
                }),
                "https://sync.example",
            )
        };
        let good = json!({
            "username": "zan",
            "token": "tok",
            "key": "privacykey",
            "salt": "privacysalt",
            "verificationCode": "123456",
        });
        for (field, value) in [
            ("verificationCode", json!("12345")),
            ("verificationCode", json!("12345a")),
            ("token", json!("tok en")),
            ("key", json!("k".repeat(65))),
            ("username", json!(" zan")),
        ] {
            let mut transfer = good.clone();
            transfer[field] = value;
            assert!(paired_with(transfer, "phone").is_err(), "{field}");
        }
        assert!(paired_with(good, "ph\u{7}one").is_err());
        // Transient shell errors retry within the attempt
        // budget; exhausted retries or attempts surface.
        assert_eq!(pairing_poll_after_error(60, 3), Some((59, 2)));
        assert_eq!(pairing_poll_after_error(60, 0), None);
        assert_eq!(pairing_poll_after_error(1, 3), None);
    }

    #[test]
    fn custom_theme_palette_validates_hex_and_falls_back() {
        // Valid dark theme in the web shell's JSON spelling;
        // `#rgb` expands and the accent softens from its RGB.
        let stored =
            json!(r##"[{"id":"mine","colors":{"background":"#101418","accent":"#F80"}}]"##);
        let (light, properties) =
            custom_theme_palette(Some(&stored), "custom:mine").expect("valid");
        assert!(!light, "dark background reads as dark");
        assert!(properties.contains(&("--bg", "#101418".to_owned())));
        assert!(properties.contains(&("--accent", "#ff8800".to_owned())));
        assert!(properties.contains(&("--accent-soft", "rgba(255, 136, 0, 0.16)".to_owned())));
        assert!(properties.contains(&("color-scheme", "dark".to_owned())));
        // Valid light theme as a stored array; a missing accent
        // falls back to primary like the editor seed.
        let stored = json!([{
            "id": "paper",
            "colors": { "background": "#FAFAFA", "primary": "#0055ff" }
        }]);
        let (light, properties) =
            custom_theme_palette(Some(&stored), "custom:paper").expect("valid");
        assert!(light, "light background reads as light");
        assert!(properties.contains(&("--bg", "#fafafa".to_owned())));
        assert!(properties.contains(&("--accent", "#0055ff".to_owned())));
        // No hover field stored: the hover token repeats the
        // accent, and no optional token is emitted at all, so
        // the built-in palette shows through for those.
        assert!(properties.contains(&("--accent-hover", "#0055ff".to_owned())));
        assert!(!properties.iter().any(|(name, _)| *name == "--text"));
        // A full stored theme maps every renderer token from
        // its `src/customTheme.js` field, rewritten from the
        // parsed channels.
        let stored = json!([{
            "id": "full",
            "colors": {
                "background": "#101418",
                "accent": "#2196F3",
                "accentHover": "#1e88e5",
                "primaryText": "#EEEEEE",
                "secondaryText": "#dddddd",
                "border": "#444",
                "cardBackground": "#242424",
                "sideNavHover": "#2c2c2c",
                "searchBar": "#262626",
                "error": "#f44336",
                "primaryShadow": "#102030"
            }
        }]);
        let (_, properties) = custom_theme_palette(Some(&stored), "custom:full").expect("valid");
        for expected in [
            ("--accent-hover", "#1e88e5"),
            ("--text", "#eeeeee"),
            ("--text-muted", "#dddddd"),
            ("--border", "#444444"),
            ("--bg-raised", "#242424"),
            ("--bg-hover", "#2c2c2c"),
            ("--bg-input", "#262626"),
            ("--error", "#f44336"),
            ("--shadow", "0 8px 24px rgba(16, 32, 48, 0.45)"),
        ] {
            assert!(
                properties.contains(&(expected.0, expected.1.to_owned())),
                "{expected:?} in {properties:?}"
            );
        }
        // Broken optional fields are dropped one by one, not
        // whole-theme: an injecting text color and an
        // alpha-suffixed card color keep the built-in tokens,
        // while `border` falls back to `tertiaryText` like
        // `normalizeCustomTheme`, and a primary-sourced accent
        // takes its hover from `primaryHover`.
        let stored = json!([{
            "id": "partial",
            "colors": {
                "background": "#fafafa",
                "primary": "#f44336",
                "primaryHover": "#e53935",
                "primaryText": "#fff; } body { display: none",
                "tertiaryText": "#999999",
                "cardBackground": "#242424d9",
                "primaryShadow": "black"
            }
        }]);
        let (light, properties) =
            custom_theme_palette(Some(&stored), "custom:partial").expect("valid");
        assert!(light, "light background reads as light");
        assert!(properties.contains(&("--accent-hover", "#e53935".to_owned())));
        assert!(properties.contains(&("--border", "#999999".to_owned())));
        for absent in ["--text", "--bg-raised", "--shadow"] {
            assert!(
                !properties.iter().any(|(name, _)| *name == absent),
                "{absent} in {properties:?}"
            );
        }
        // The remaining original fields apply under their
        // `CUSTOM_THEME_COLORS` property names: alpha hex
        // rewrites to `rgba()`, a broken field takes its
        // legacy fallback, missing watched/badge/scrollbar
        // colors derive like `normalizeCustomTheme`, and
        // blurs only show over translucent colors with the
        // strength clamped to 40.
        let stored = json!([{
            "id": "orig",
            "blurs": { "cardBackground": 99, "searchBar": 12 },
            "colors": {
                "background": "#101418",
                "accent": "#2196f3",
                "primary": "#f44336",
                "textWithPrimary": "#ffffff",
                "cardBackground": "#242424d9",
                "searchBar": "#262626",
                "tertiaryText": "#999999",
                "subtleSurface": "red; } body { display: none",
                "scrollbarHover": "#757575",
                "link": "#90CAF9",
                "destructive": "#12345",
                "favoriteIcon": "#6eaa73ff"
            }
        }]);
        let (_, properties) = custom_theme_palette(Some(&stored), "custom:orig").expect("valid");
        for expected in [
            ("--bg-color", "#101418"),
            ("--accent-color", "#2196f3"),
            ("--accent-color-rgb", "33 150 243"),
            ("--card-bg-color", "rgba(36, 36, 36, 0.851)"),
            ("--selection-background-color", "#f44336"),
            ("--selection-text-color", "#ffffff"),
            ("--subtle-surface-color", "#999999"),
            (
                "--watched-thumbnail-overlay-color",
                "rgba(16, 20, 24, 0.702)",
            ),
            ("--thumbnail-badge-bg-color", "rgba(36, 36, 36, 0.722)"),
            ("--scrollbar-color-active", "#919191"),
            ("--link-color", "#90caf9"),
            ("--favorite-icon-color", "#6eaa73"),
            ("--card-bg-blur", "blur(40px)"),
            ("--thumbnail-badge-blur", "blur(40px)"),
            ("--search-bar-blur", "none"),
            ("--secondary-card-blur", "none"),
        ] {
            assert!(
                properties.contains(&(expected.0, expected.1.to_owned())),
                "{expected:?} in {properties:?}"
            );
        }
        // A broken field with no fallback emits nothing.
        assert!(
            !properties
                .iter()
                .any(|(name, _)| *name == "--destructive-color"),
            "{properties:?}"
        );
        // Luminance decides at the midpoint.
        for (background, light) in [("#7f7f7f", false), ("#808080", true)] {
            let stored = json!([{
                "id": "mid",
                "colors": { "background": background, "accent": "#000000" }
            }]);
            assert_eq!(
                custom_theme_palette(Some(&stored), "custom:mid").map(|(light, _)| light),
                Some(light),
                "{background}"
            );
        }
        // A stored `isDark` wins over the background
        // luminance, both ways: it is the editor's Dark Theme
        // toggle, and a synced theme keeps the author's
        // light/dark base palette and `color-scheme`.
        for (background, is_dark, light, scheme) in [
            ("#101418", false, true, "light"),
            ("#fafafa", true, false, "dark"),
        ] {
            let stored = json!([{
                "id": "toggled",
                "isDark": is_dark,
                "colors": { "background": background, "accent": "#ff8800" }
            }]);
            let (actual_light, properties) =
                custom_theme_palette(Some(&stored), "custom:toggled").expect("valid");
            assert_eq!(actual_light, light, "{background} isDark={is_dark}");
            assert!(
                properties.contains(&("color-scheme", scheme.to_owned())),
                "{properties:?}"
            );
        }
        // Broken or injecting colors are rejected whole, so
        // apply_theme keeps the built-in palette.
        for colors in [
            json!({ "background": "red", "accent": "#ff8800" }),
            json!({ "background": "#101418", "accent": "#12345" }),
            json!({ "background": "#101418", "accent": "#ff8800ff" }),
            json!({ "background": "#fff; } body { display: none", "accent": "#ff8800" }),
            json!({ "background": "#101418" }),
            json!({ "accent": "#ff8800" }),
        ] {
            let stored = json!([{ "id": "mine", "colors": colors }]);
            assert_eq!(
                custom_theme_palette(Some(&stored), "custom:mine"),
                None,
                "{stored}"
            );
        }
        // A missing id, a missing setting, malformed JSON, and
        // a built-in theme all fall back the same way.
        let stored = json!([{
            "id": "mine",
            "colors": { "background": "#101418", "accent": "#ff8800" }
        }]);
        assert_eq!(custom_theme_palette(Some(&stored), "custom:gone"), None);
        assert_eq!(custom_theme_palette(None, "custom:mine"), None);
        assert_eq!(
            custom_theme_palette(Some(&json!("[not json")), "custom:mine"),
            None
        );
        assert_eq!(custom_theme_palette(Some(&stored), "dracula"), None);
        assert_eq!(custom_theme_palette(Some(&stored), "custom:"), None);
    }

    #[test]
    fn downloads_and_cast_read_the_shell_carrier() {
        let mut data = AppData::default();
        assert!(downloads_from_data(&data).is_empty());
        assert!(cast_states_from_data(&data).is_empty());
        data.settings.insert(
            "ytDlpDownloads".to_owned(),
            json!({
                "2": { "title": "Newer", "status": "completed" },
                "1": { "title": "Older", "status": "downloading" }
            }),
        );
        data.settings.insert(
            "castProtocols".to_owned(),
            json!(["dlna", "googleCast", "bogus"]),
        );
        let downloads = downloads_from_data(&data);
        assert_eq!(
            downloads.iter().map(|d| d.id).collect::<Vec<_>>(),
            [2, 1],
            "store map, newest id first, key as id"
        );
        let states = cast_states_from_data(&data);
        assert_eq!(
            states
                .iter()
                .map(|state| state.protocol.id())
                .collect::<Vec<_>>(),
            ["google", "dlna"],
            "WatchCast order, unknown protocol ignored"
        );
        assert!(states
            .iter()
            .all(|state| !state.is_active() && !state.loading && state.options.is_empty()));
    }

    #[test]
    fn queue_download_adds_playable_files_to_watch_queue() {
        let mut data = AppData::default();
        data.settings.insert(
            "ytDlpDownloads".to_owned(),
            json!({
                "3": {
                    "title": "Kept", "status": "completed", "mode": "video",
                    "author": "Chan", "authorId": "chan1",
                    "files": [
                        { "videoId": "v1", "title": "One", "available": true },
                        { "videoId": "gone", "available": false },
                        { "videoId": "", "available": true }
                    ]
                },
                "4": { "title": "No files", "status": "completed", "mode": "video", "files": [] },
                "5": {
                    "title": "External", "status": "completed", "mode": "video",
                    "externalMedia": true,
                    "files": [{ "videoId": "extractor-id", "available": true }]
                }
            }),
        );
        assert_eq!(queue_download(&mut data, 3, "queue-1"), Ok(1));
        let queue = data.setting("watchQueue").unwrap().as_array().unwrap();
        assert_eq!(queue.len(), 1);
        assert_eq!(queue[0]["videoId"], "v1");
        assert_eq!(queue[0]["title"], "One");
        assert_eq!(queue[0]["author"], "Chan");
        assert_eq!(queue[0]["route"]["query"]["downloadId"], "3");
        assert_eq!(queue[0]["queueItemId"], "queue-1-0");
        // Nothing playable, and a row that is gone, queue nothing.
        assert!(queue_download(&mut data, 4, "queue-2").is_err());
        assert!(queue_download(&mut data, 5, "queue-3").is_err());
        assert!(queue_download(&mut data, 99, "queue-4").is_err());
        assert_eq!(
            data.setting("watchQueue")
                .unwrap()
                .as_array()
                .unwrap()
                .len(),
            1
        );
    }

    #[test]
    fn watch_queue_rows_parse_and_remove_by_identity() {
        let mut data = AppData::default();
        assert!(watch_queue_rows(&data).is_empty());
        data.settings.insert(
            "watchQueue".to_owned(),
            json!([
                { "videoId": "v1", "title": "One", "author": "Chan",
                  "thumbnail": "https://img.example/1.jpg", "queueItemId": "q1" },
                { "videoId": "", "title": "No id", "queueItemId": "q2" },
                { "videoId": "v 2", "title": "Bad id", "queueItemId": "q3" },
                { "videoId": "v1", "title": "One again",
                  "thumbnail": "javascript:alert(1)", "queueItemId": "q4" },
                { "videoId": "v3", "title": "Three" }
            ]),
        );
        let rows = watch_queue_rows(&data);
        assert_eq!(
            rows.iter()
                .map(|(id, row)| (id.as_str(), row.video_id.as_str()))
                .collect::<Vec<_>>(),
            [("q1", "v1"), ("q4", "v1"), ("", "v3")],
            "id-less and whitespace-id rows drop, duplicates stay distinct"
        );
        assert_eq!(rows[0].1.thumbnail, "https://img.example/1.jpg");
        assert_eq!(rows[1].1.thumbnail, "", "non-https thumbnail drops");
        // Removal by queueItemId takes that duplicate only;
        // by video id takes the first match; a miss changes
        // nothing.
        assert!(remove_watch_queue_item(&mut data, "q4", "v1"));
        assert!(!remove_watch_queue_item(&mut data, "missing", "v1"));
        assert!(remove_watch_queue_item(&mut data, "", "v3"));
        let rows = watch_queue_rows(&data);
        assert_eq!(
            rows.iter()
                .map(|(id, row)| (id.as_str(), row.video_id.as_str()))
                .collect::<Vec<_>>(),
            [("q1", "v1")]
        );
        // Reorder steps by identity and stops at both ends;
        // a miss changes nothing. Clear empties once.
        data.settings.insert(
            "watchQueue".to_owned(),
            json!([
                { "videoId": "v1", "queueItemId": "q1" },
                { "videoId": "v2", "queueItemId": "q2" },
                { "videoId": "v1", "queueItemId": "q3" }
            ]),
        );
        assert!(!move_watch_queue_item(&mut data, "q1", "v1", -1));
        assert!(move_watch_queue_item(&mut data, "q1", "v1", 1));
        assert!(move_watch_queue_item(&mut data, "", "v1", 1));
        assert!(!move_watch_queue_item(&mut data, "q1", "v1", 1));
        assert!(!move_watch_queue_item(&mut data, "missing", "v9", 1));
        assert_eq!(
            watch_queue_rows(&data)
                .iter()
                .map(|(id, _)| id.as_str())
                .collect::<Vec<_>>(),
            ["q2", "q3", "q1"]
        );
        assert!(clear_watch_queue(&mut data));
        assert!(watch_queue_rows(&data).is_empty());
        assert!(!clear_watch_queue(&mut data));
    }

    #[test]
    fn watch_time_tracker_flushes_played_seconds_and_completion() {
        let mut tracker = WatchTimeTracker::default();
        // Paused ticks record nothing.
        assert_eq!(tracker.on_event("video:timeupdate", Some(1.0), 0), None);
        assert_eq!(tracker.on_event("video:playing", None, 0), None);
        // Ten one-second ticks flush ten seconds.
        let mut flushed = None;
        for tick in 0..=10 {
            flushed = tracker.on_event("video:timeupdate", Some(tick as f64), tick * 1_000);
        }
        assert_eq!(flushed, Some((10, false)));
        assert_eq!(tracker.position_secs, Some(10.0));
        // A suspended timer's gap is not playback.
        assert_eq!(
            tracker.on_event("video:timeupdate", Some(11.0), 60_000),
            None
        );
        assert_eq!(
            tracker.on_event("video:timeupdate", Some(12.0), 61_000),
            None
        );
        // Pause flushes the rest; ended marks completion once.
        assert_eq!(
            tracker.on_event("video:pause", Some(12.0), 61_500),
            Some((1, false))
        );
        assert_eq!(
            tracker.on_event("video:ended", Some(12.0), 62_000),
            Some((0, true))
        );
        assert_eq!(tracker.on_event("video:ended", Some(12.0), 63_000), None);
    }

    #[test]
    fn pending_watch_applies_notes_and_stats_to_carriers() {
        let mut data = AppData::default();
        let draft = TimestampNote {
            id: "note-1".to_owned(),
            video_id: "v1".to_owned(),
            external_url: String::new(),
            title: "Title".to_owned(),
            channel_name: "Chan".to_owned(),
            thumbnail: String::new(),
            seconds: 42,
            text: "  here  ".to_owned(),
            created_at_ms: 1_000,
            updated_at_ms: 1_000,
        };
        let note = prepare_timestamp_note(&[], draft).unwrap();
        assert_eq!(note.text, "here");
        // A marker beside an existing note is refused.
        let marker = TimestampNote {
            id: "note-2".to_owned(),
            text: String::new(),
            seconds: 43,
            ..note.clone()
        };
        assert_eq!(
            prepare_timestamp_note(std::slice::from_ref(&note), marker),
            Err(NoteAdd::MarkerExists(42))
        );
        let pending = PendingWatch {
            video_id: "v1".to_owned(),
            channel_id: "chan1".to_owned(),
            channel_name: "Chan".to_owned(),
            incognito: false,
            notes: vec![note],
            stats: vec![(
                "2026-12-26".to_owned(),
                30,
                Some(ChannelWatch {
                    id: "chan1".to_owned(),
                    name: "Chan".to_owned(),
                    seconds: 30,
                    videos: vec!["v1".to_owned()],
                    completed: vec!["v1".to_owned()],
                }),
            )],
        };
        assert!(apply_pending_watch(&mut data, &pending));
        // Applying again adds neither a duplicate note nor is
        // it needed for the note to read back.
        let notes = normalize_timestamp_notes(data.setting("timestampNotes").unwrap());
        assert_eq!(notes.len(), 1);
        assert_eq!(notes[0].seconds, 42);
        let days = stats_days(&data);
        assert_eq!(days.len(), 1);
        assert_eq!(days[0].seconds, 30);
        assert_eq!(days[0].channels[0].completed, ["v1"]);
        // Statistics off records nothing.
        data.settings
            .insert("enableWatchStats".to_owned(), json!(false));
        assert!(!record_watch_stats(&mut data, "2026-12-26", 5, None));
        assert_eq!(stats_days(&data)[0].seconds, 30);
    }

    #[test]
    fn document_with_pending_keeps_latest_base_and_pending_extras() {
        // The one-slot save queue keeps only the last queued
        // read, so that read must carry both the newest base
        // change and the still-unmerged pending note/stats,
        // whichever caller queued it.
        let mut base = AppData::default();
        base.settings.insert("volume".to_owned(), json!(0.5));
        let pending = PendingWatch {
            video_id: "v1".to_owned(),
            channel_id: "chan1".to_owned(),
            channel_name: "Chan".to_owned(),
            incognito: false,
            notes: vec![TimestampNote {
                id: "note-1".to_owned(),
                video_id: "v1".to_owned(),
                external_url: String::new(),
                title: "Title".to_owned(),
                channel_name: "Chan".to_owned(),
                thumbnail: String::new(),
                seconds: 42,
                text: "here".to_owned(),
                created_at_ms: 1_000,
                updated_at_ms: 1_000,
            }],
            stats: vec![("2026-12-26".to_owned(), 30, None)],
        };
        let document = document_with_pending(base, &pending);
        assert_eq!(document.setting("volume"), Some(&json!(0.5)));
        let notes = normalize_timestamp_notes(document.setting("timestampNotes").unwrap());
        assert_eq!(notes.len(), 1);
        assert_eq!(notes[0].id, "note-1");
        assert_eq!(stats_days(&document)[0].seconds, 30);
        // After the merge the pending slot is empty and the
        // base carries the extras, so the next queued read
        // counts the stats once, not twice.
        let merged = document_with_pending(document, &PendingWatch::default());
        assert_eq!(stats_days(&merged)[0].seconds, 30);
        assert_eq!(
            normalize_timestamp_notes(merged.setting("timestampNotes").unwrap()).len(),
            1
        );
    }

    #[test]
    fn download_snapshot_merges_live_fields_and_adds_restored_rows() {
        let mut data = AppData::default();
        data.settings.insert(
            "ytDlpDownloads".to_owned(),
            json!({
                "1": {
                    "title": "Kept", "status": "queued",
                    "errorMessage": "stale",
                    "retryPayload": { "videoId": "abc" }
                }
            }),
        );
        let snapshot = json!({
            "id": 1, "status": "downloading", "started": true,
            "queuePosition": 1, "percent": 42.0, "speed": "1MiB/s",
            "eta": "00:10", "errorMessage": null, "hasLog": true,
            "mode": "video", "videoId": "abc", "playlistId": null,
            "destinations": []
        });
        assert!(apply_download_snapshot(&mut data, &snapshot));
        assert!(!apply_download_snapshot(&mut data, &snapshot));
        // A restored job the carrier never knew gets its own row.
        assert!(apply_download_snapshot(
            &mut data,
            &json!({ "id": 2, "status": "paused", "started": false,
                     "errorMessage": "interrupted", "hasLog": false })
        ));
        assert!(!apply_download_snapshot(
            &mut data,
            &json!({ "id": 0, "status": "downloading" })
        ));
        let downloads = downloads_from_data(&data);
        let first = downloads.iter().find(|d| d.id == 1).unwrap();
        assert_eq!(first.title, "Kept");
        assert_eq!(first.status, "downloading");
        assert_eq!(first.percent, 42.0);
        assert_eq!(first.speed, "1MiB/s");
        assert_eq!(first.error_message, "");
        assert!(first.has_log && first.has_retry_payload);
        let restored = downloads.iter().find(|d| d.id == 2).unwrap();
        assert_eq!(restored.status, "paused");
        assert_eq!(restored.error_message, "interrupted");
    }

    #[test]
    fn download_actions_map_to_shell_or_list_only() {
        // Rows are yt-dlp records: their ids go to the ytdlp
        // commands, never the native download registry.
        assert_eq!(
            download_shell_command("cancel", 7),
            Some(("ytdlp_download_cancel", json!({ "id": 7 })))
        );
        assert_eq!(
            download_shell_command("stop", 7).map(|(command, _)| command),
            Some("ytdlp_download_cancel")
        );
        assert_eq!(
            download_shell_command("pause", 7).map(|(command, _)| command),
            Some("ytdlp_download_pause")
        );
        assert_eq!(
            download_shell_command("resume", 7).map(|(command, _)| command),
            Some("ytdlp_download_resume")
        );
        assert_eq!(
            download_shell_command("move-earlier", 7),
            Some(("ytdlp_download_move", json!({ "id": 7, "delta": -1 })))
        );
        assert_eq!(
            download_shell_command("move-later", 7),
            Some(("ytdlp_download_move", json!({ "id": 7, "delta": 1 })))
        );
        for action in ["retry", "clear", "log", "remove-file"] {
            assert_eq!(download_shell_command(action, 7), None, "{action}");
        }
        assert_eq!(download_shell_command("cancel", 0), None);

        let mut data = AppData::default();
        data.settings.insert(
            "ytDlpDownloads".to_owned(),
            json!({
                "1": { "title": "Live", "status": "downloading" },
                "2": { "title": "Done", "status": "completed" },
                "3": { "title": "Bad", "status": "failed" }
            }),
        );
        assert!(apply_download_list_action(&mut data, 1, "cancelled"));
        assert_eq!(
            downloads_from_data(&data)
                .iter()
                .find(|download| download.id == 1)
                .map(|download| download.status.as_str()),
            Some("cancelled")
        );
        assert!(apply_download_list_action(&mut data, 0, "clear-failed"));
        assert_eq!(
            downloads_from_data(&data)
                .iter()
                .map(|download| download.id)
                .collect::<Vec<_>>(),
            [2]
        );
        assert!(apply_download_list_action(&mut data, 2, "clear"));
        assert!(downloads_from_data(&data).is_empty());
        assert!(!apply_download_list_action(&mut data, 2, "clear"));
        assert!(!apply_download_list_action(&mut data, 2, "pause"));

        // Move swaps queuePosition with the neighboring waiting
        // row; a started pause and a running row are not peers,
        // and the edge rows stay put. Missing positions fall
        // back to the row id.
        data.settings.insert(
            "ytDlpDownloads".to_owned(),
            json!({
                "1": { "status": "queued", "queuePosition": 10 },
                "2": { "status": "downloading", "queuePosition": 5 },
                "3": { "status": "paused", "started": true, "queuePosition": 6 },
                "4": { "status": "paused" },
                "5": { "status": "queued", "queuePosition": 20 }
            }),
        );
        let queued_order = |data: &AppData| {
            let mut rows: Vec<(i64, i64)> = downloads_from_data(data)
                .iter()
                .filter(|download| {
                    matches!(download.status.as_str(), "queued" | "paused") && !download.started
                })
                .map(|download| (download.id, download.queue_position.unwrap_or(download.id)))
                .collect();
            rows.sort_by_key(|&(_, position)| position);
            rows.iter().map(|&(id, _)| id).collect::<Vec<_>>()
        };
        assert_eq!(queued_order(&data), [4, 1, 5]);
        assert!(!apply_download_list_action(&mut data, 4, "move-earlier"));
        assert!(!apply_download_list_action(&mut data, 2, "move-later"));
        assert!(apply_download_list_action(&mut data, 5, "move-earlier"));
        assert_eq!(queued_order(&data), [4, 5, 1]);
        assert!(apply_download_list_action(&mut data, 5, "move-earlier"));
        assert_eq!(queued_order(&data), [5, 4, 1]);
        assert!(apply_download_list_action(&mut data, 5, "move-later"));
        assert_eq!(queued_order(&data), [4, 5, 1]);
        assert!(!apply_download_list_action(&mut data, 1, "move-later"));
    }

    #[test]
    fn download_retry_args_restart_from_the_retry_payload() {
        let mut data = AppData::default();
        data.settings.insert(
            "ytDlpDownloads".to_owned(),
            json!({
                "1": {
                    "title": "Song", "status": "failed", "videoId": "dQw4w9WgXcQ",
                    "retryPayload": {
                        "videoId": "dQw4w9WgXcQ", "mode": "audio",
                        "audioFormat": "mp3", "quality": "1080",
                        "customArgs": "--limit-rate 1M --format=\"ba/b\""
                    }
                },
                "2": {
                    "title": "Clip", "status": "cancelled",
                    "retryPayload": {
                        "externalUrl": "https://example.com/clip",
                        "videoId": "dQw4w9WgXcQ", "mode": "video",
                        "videoFormat": "avi", "quality": "best"
                    }
                },
                "3": {
                    "title": "List", "status": "failed", "mode": "video",
                    "videoId": "dQw4w9WgXcQ", "playlistId": "PL123"
                },
                "4": {
                    "title": "Picked", "status": "failed",
                    "retryPayload": {
                        "isPlaylist": true, "title": "Picked list",
                        "videoIds": ["aaaaaaaaaaa", "bbbbbbbbbbb"],
                        "playlistIndexes": [3, 5], "mode": "video"
                    }
                },
                "5": { "title": "Empty", "status": "failed" }
            }),
        );
        let args = download_retry_args(&data, 1).expect("audio retry");
        assert_eq!(args["videoId"], json!("dQw4w9WgXcQ"));
        assert_eq!(args["mode"], json!("audio"));
        assert_eq!(args["format"], json!("mp3"));
        assert_eq!(
            args["customArgs"],
            json!(["--limit-rate", "1M", "--format=ba/b"]),
            "quoted custom arguments stay one argument"
        );
        // An external URL is the only target the shell accepts, and
        // quality/format it would reject are dropped, not fatal.
        let args = download_retry_args(&data, 2).expect("external retry");
        assert_eq!(args["externalUrl"], json!("https://example.com/clip"));
        assert_eq!(args["videoId"], Value::Null);
        assert_eq!(args["quality"], Value::Null);
        assert_eq!(args["format"], Value::Null);
        // No payload: Downloads.vue's fallback treats a row with a
        // playlist id as a playlist retry.
        let args = download_retry_args(&data, 3).expect("playlist retry");
        assert_eq!(args["playlistId"], json!("PL123"));
        assert_eq!(args["videoId"], Value::Null);
        let args = download_retry_args(&data, 4).expect("local playlist retry");
        assert_eq!(args["videoIds"], json!(["aaaaaaaaaaa", "bbbbbbbbbbb"]));
        assert_eq!(args["playlistIndexes"], json!([3, 5]));
        assert_eq!(args["playlistTitle"], json!("Picked list"));
        assert_eq!(download_retry_args(&data, 5), None);
        assert_eq!(download_retry_args(&data, 99), None);

        // A started retry repoints the row at the new job id.
        assert!(apply_download_retry_started(&mut data, 1, 42));
        let downloads = downloads_from_data(&data);
        let retried = downloads
            .iter()
            .find(|download| download.id == 42)
            .expect("row under the new id");
        assert_eq!(retried.status, "downloading");
        assert_eq!(retried.title, "Song");
        assert!(!apply_download_retry_started(&mut data, 1, 43));
    }

    #[test]
    fn download_bulk_targets_match_the_queue_actions() {
        let row = |id: i64, status: &str, live: bool| Download {
            id,
            status: status.to_owned(),
            live,
            ..Default::default()
        };
        let downloads = vec![
            row(1, "downloading", false),
            row(2, "downloading", true),
            row(3, "queued", false),
            row(4, "paused", false),
            row(5, "failed", false),
            row(6, "cancelled", false),
            row(0, "failed", false),
        ];
        assert_eq!(download_bulk_targets(&downloads, "pause-all"), [1, 3]);
        assert_eq!(download_bulk_targets(&downloads, "resume-all"), [4]);
        assert_eq!(download_bulk_targets(&downloads, "retry-all"), [5]);
        assert!(download_bulk_targets(&downloads, "clear-failed").is_empty());
    }

    #[test]
    fn download_reply_only_bool_true_confirms() {
        assert!(download_reply_confirmed(&Ok(json!(true))));
        assert!(!download_reply_confirmed(&Ok(json!(false))));
        // A non-bool Ok is a shell mismatch, never Done.
        assert!(!download_reply_confirmed(&Ok(Value::Null)));
        assert!(!download_reply_confirmed(&Ok(json!({ "paused": true }))));
        assert!(!download_reply_confirmed(&Err("refused".to_owned())));
    }

    #[test]
    fn shell_action_banner_clears_only_its_own_kind() {
        assert_eq!(
            shell_action_failed_after(None, "tray-setting", false, 1, 1),
            Some("tray-setting")
        );
        assert_eq!(
            shell_action_failed_after(Some("tray-setting"), "tray-setting", true, 1, 1),
            None
        );
        // Another kind landing must not hide a lost choice.
        assert_eq!(
            shell_action_failed_after(Some("sync-deletion"), "tray-setting", true, 1, 1),
            Some("sync-deletion")
        );
        assert_eq!(
            shell_action_failed_after(Some("tray-setting"), "sync-deletion", false, 1, 1),
            Some("sync-deletion")
        );
        assert_eq!(
            shell_action_failed_after(None, "download-list", true, 1, 1),
            None
        );
    }

    #[test]
    fn shell_action_banner_ignores_superseded_replies() {
        // Sequences count per kind, independently.
        let mut seqs = ShellActionSeqs::new();
        assert_eq!(shell_action_latest_seq(&seqs, "tray-setting"), 0);
        assert_eq!(shell_action_next_seq(&mut seqs, "tray-setting"), 1);
        assert_eq!(shell_action_next_seq(&mut seqs, "tray-setting"), 2);
        assert_eq!(shell_action_next_seq(&mut seqs, "sync-deletion"), 1);
        assert_eq!(shell_action_latest_seq(&seqs, "tray-setting"), 2);
        assert_eq!(shell_action_latest_seq(&seqs, "sync-deletion"), 1);
        assert_eq!(shell_action_latest_seq(&seqs, "download-list"), 0);

        // Toggle flipped twice fast: the newest reply lands
        // first and clears, the slow failure of the superseded
        // toggle must not banner over it.
        let latest = shell_action_latest_seq(&seqs, "tray-setting");
        let banner =
            shell_action_failed_after(Some("tray-setting"), "tray-setting", true, 2, latest);
        assert_eq!(banner, None);
        assert_eq!(
            shell_action_failed_after(banner, "tray-setting", false, 1, latest),
            None
        );
        // The reverse: the newest toggle failed, a slow
        // success of the superseded one must not clear it.
        let banner = shell_action_failed_after(None, "tray-setting", false, 2, latest);
        assert_eq!(banner, Some("tray-setting"));
        assert_eq!(
            shell_action_failed_after(banner, "tray-setting", true, 1, latest),
            Some("tray-setting")
        );
        // A stale reply of one kind still cannot touch
        // another kind's banner, and the other kind's newest
        // reply moves it as before.
        assert_eq!(
            shell_action_failed_after(Some("sync-deletion"), "tray-setting", false, 1, latest),
            Some("sync-deletion")
        );
        assert_eq!(
            shell_action_failed_after(
                Some("sync-deletion"),
                "sync-deletion",
                true,
                1,
                shell_action_latest_seq(&seqs, "sync-deletion"),
            ),
            None
        );
    }

    #[test]
    fn cast_discover_and_media_url_parse() {
        let options = cast_options_from_discover(&json!([
            { "id": "tv-1", "name": "Living Room", "address": "192.0.2.1" },
            { "id": "tv-2" },
            { "name": "No id" },
            { "id": "", "name": "Empty" }
        ]));
        assert_eq!(
            options
                .iter()
                .map(|option| (option.label.as_str(), option.value.as_str()))
                .collect::<Vec<_>>(),
            [("Living Room", "tv-1"), ("tv-2", "tv-2")]
        );
        assert!(cast_options_from_discover(&json!({})).is_empty());

        let doc = json!({
            "formatStreams": [
                { "url": "https://example.com/360.mp4", "type": "video/mp4",
                  "qualityLabel": "360p" },
                { "url": "https://example.com/720.webm", "type": "video/webm",
                  "qualityLabel": "720p" },
                { "url": "https://example.com/720.mp4", "type": "video/mp4; codecs=\"avc1\"",
                  "qualityLabel": "720p" }
            ],
            "adaptiveFormats": [
                { "url": "https://example.com/1080.mp4", "type": "video/mp4",
                  "qualityLabel": "1080p" }
            ]
        });
        assert_eq!(
            cast_media_url(&doc).as_deref(),
            Some("https://example.com/720.mp4"),
            "tallest complete MP4, adaptive excluded"
        );
        assert_eq!(cast_media_url(&json!({})), None);

        // Remote start carries the protocol beside the DLNA
        // fields; DLNA itself gets no remote arguments.
        assert_eq!(
            remote_cast_start_args("fcast", "tv-1", "https://e.com/v.mp4", "Title"),
            Some(json!({
                "protocol": "fcast",
                "deviceId": "tv-1",
                "mediaUrl": "https://e.com/v.mp4",
                "title": "Title",
            }))
        );
        assert_eq!(
            remote_cast_start_args("dlna", "tv-1", "https://e.com/v.mp4", "Title"),
            None
        );
        // In-band session errors are failures, a start reply
        // yields its cast id, and a stop reply yields none.
        assert_eq!(
            remote_cast_reply(Ok(json!({"castId": "cast-1", "deviceName": "TV"}))),
            Ok(Some("cast-1".to_owned()))
        );
        assert_eq!(remote_cast_reply(Ok(json!({"connected": false}))), Ok(None));
        assert_eq!(
            remote_cast_reply(Ok(json!({
                "error": "Another window is already casting",
                "errorCode": "CAST_BUSY",
            }))),
            Err("Another window is already casting".to_owned())
        );
        assert_eq!(
            remote_cast_reply(Err("unknown window".to_owned())),
            Err("unknown window".to_owned())
        );
        // Status/control replies share the in-band error rule;
        // transport failures pass through untouched.
        assert_eq!(
            cast_media_reply(Ok(json!({
                "error": "Receiver went away",
                "errorCode": "CAST_GONE",
            }))),
            Err("Receiver went away".to_owned())
        );
        assert_eq!(
            cast_media_reply(Err("unknown window".to_owned())),
            Err("unknown window".to_owned())
        );
    }

    #[test]
    fn sponsor_categories_skip_do_nothing() {
        let mut data = AppData::default();
        assert_eq!(sponsor_categories(&data).len(), 10);
        data.settings.insert(
            "sponsorBlockIntro".to_owned(),
            json!({ "color": "Cyan", "skip": "doNothing" }),
        );
        data.settings.insert(
            "sponsorBlockSponsor".to_owned(),
            json!({ "color": "Green", "skip": "autoSkip" }),
        );
        let categories = sponsor_categories(&data);
        assert_eq!(categories.len(), 9);
        assert!(categories.contains(&"sponsor"));
        assert!(!categories.contains(&"intro"));
        assert!(categories.contains(&"poi_highlight"));
    }

    #[test]
    fn sponsor_skip_policy_reads_category_settings() {
        // No settings merged: the JS defaults.
        let mut data = AppData::default();
        let policy = sponsor_skip_policy(&data);
        assert_eq!(policy.auto, ["sponsor"]);
        assert_eq!(policy.prompt.len(), 9);
        assert!(policy.prompt.contains(&"intro".to_owned()));

        // Explicit choices invert sponsor/intro and silence outro.
        data.settings.insert(
            "sponsorBlockSponsor".to_owned(),
            json!({ "color": "Green", "skip": "promptToSkip" }),
        );
        data.settings.insert(
            "sponsorBlockIntro".to_owned(),
            json!({ "color": "Cyan", "skip": "autoSkip" }),
        );
        data.settings.insert(
            "sponsorBlockOutro".to_owned(),
            json!({ "color": "Blue", "skip": "doNothing" }),
        );
        let policy = sponsor_skip_policy(&data);
        assert_eq!(policy.auto, ["intro"]);
        assert!(policy.prompt.contains(&"sponsor".to_owned()));
        assert!(!policy.prompt.contains(&"outro".to_owned()));
        assert!(!policy.auto.contains(&"outro".to_owned()));
    }

    #[test]
    fn sponsor_chapters_stamp_gates_stale_answers() {
        let mut data = AppData::default();
        data.settings
            .insert("useSponsorBlock".to_owned(), json!(true));
        let key = sponsor_chapters_key("v1", &data);
        // Another video, or a setting that changes the answer,
        // stamps differently.
        assert_ne!(key, sponsor_chapters_key("v2", &data));
        data.settings.insert("hideChapters".to_owned(), json!(true));
        assert_ne!(key, sponsor_chapters_key("v1", &data));

        let chapter = crate::player::Chapter {
            title: "Intro".to_owned(),
            start: 0.0,
            end: 10.0,
        };
        let mut entry = SponsorData::default();
        assert!(begin_sponsor_chapters(&mut entry, &key));
        assert!(!begin_sponsor_chapters(&mut entry, &key), "no refetch");
        assert!(finish_sponsor_chapters(
            &mut entry,
            &key,
            vec![chapter.clone()]
        ));
        assert_eq!(entry.chapters, [chapter]);
        // A new stamp clears the old answer, and the old
        // stamp's late answer is dropped whole.
        assert!(begin_sponsor_chapters(&mut entry, "v2|chapters"));
        assert!(entry.chapters.is_empty());
        assert!(!finish_sponsor_chapters(
            &mut entry,
            &key,
            vec![crate::player::Chapter::default()]
        ));
        assert!(entry.chapters.is_empty());
    }

    #[test]
    fn live_chat_page_parses_adds_super_chats_and_removals_in_order() {
        let doc = json!({
            "continuationContents": { "liveChatContinuation": {
                "continuations": [{ "invalidationContinuationData": {
                    "continuation": "next-token", "timeoutMs": 2500
                }}],
                "actions": [
                    { "addChatItemAction": { "item": { "liveChatTextMessageRenderer": {
                        "id": "m1",
                        "message": { "runs": [{ "text": "hi " }, { "text": "<all>" }] },
                        "authorName": { "simpleText": "@ann" },
                        "authorExternalChannelId": "chan1",
                        "timestampText": { "simpleText": "1:02" },
                        "authorBadges": [{ "liveChatAuthorBadgeRenderer": {
                            "icon": { "iconType": "VERIFIED" }
                        }}]
                    }}}},
                    { "addChatItemAction": { "item": { "liveChatPaidMessageRenderer": {
                        "id": "m2",
                        "message": { "simpleText": "thanks" },
                        "authorName": { "simpleText": "@bob" },
                        "authorExternalChannelId": "chan2",
                        "purchaseAmountText": { "simpleText": "$5.00" }
                    }}}},
                    { "markChatItemAsDeletedAction": {
                        "targetItemId": "m1",
                        "deletedStateMessage": { "simpleText": "[message deleted]" }
                    }},
                    { "removeChatItemByAuthorAction": { "externalChannelId": "chan2" } },
                    { "addChatItemAction": { "item": { "liveChatTextMessageRenderer": {
                        "message": { "simpleText": "no id, dropped" }
                    }}}}
                ]
            }}
        });
        let (events, next) = live_chat_page(&doc, "chan1");
        assert_eq!(next, Some(("next-token".to_owned(), 2500)));
        let mut messages = Vec::new();
        apply_live_chat_events(&mut messages, events);
        // m1 stays with its deleted text, m2 was removed by
        // author, the id-less row never landed.
        assert_eq!(messages.len(), 1);
        assert_eq!(messages[0].id, "m1");
        assert_eq!(messages[0].message, "[message deleted]");
        assert!(messages[0].author.is_owner);
        assert!(messages[0].author.is_verified);

        // A page without the continuation shape ended the chat.
        let (events, next) = live_chat_page(&json!({}), "chan1");
        assert!(events.is_empty());
        assert_eq!(next, None);
    }

    #[test]
    fn live_chat_continuation_and_request_are_bounded() {
        // The first continuation rides the /next renderer.
        let doc = json!({ "contents": { "conversationBar": { "liveChatRenderer": {
            "continuations": [{ "reloadContinuationData": { "continuation": "tok" } }]
        }}}});
        let renderer = live_chat_renderer(&doc).expect("renderer found");
        assert_eq!(
            live_chat_continuation(Some(renderer)),
            Some(("tok".to_owned(), 5_000))
        );
        // Oversized or whitespace tokens never poll.
        for token in ["", "a b", &"x".repeat(16 * 1024 + 1)] {
            assert!(!valid_live_chat_continuation(token));
        }
        assert!(valid_live_chat_continuation("abc-DEF_123"));

        let context = InnertubeContext {
            client_name: "WEB".to_owned(),
            client_version: "2.20260623.01.00".to_owned(),
            hl: "en".to_owned(),
            gl: "US".to_owned(),
            visitor_data: None,
            api_key: Some("key_1".to_owned()),
            client_name_id: None,
        };
        let request = live_chat_request(
            &context,
            "/live_chat/get_live_chat",
            json!({ "continuation": "tok" }),
        )
        .expect("chat endpoint allowed");
        assert!(request
            .url
            .contains("/youtubei/v1/live_chat/get_live_chat?"));
        assert!(request.url.ends_with("&key=key_1"));
        assert_eq!(request.body["continuation"], json!("tok"));
        assert_eq!(
            request.body["context"]["client"]["clientVersion"],
            json!("2.20260623.01.00")
        );
        // No other endpoint is built here.
        assert!(live_chat_request(&context, "/player", json!({})).is_none());

        // The shell transport names the same three endpoints
        // without the leading slash, body and key riding
        // along; anything else never invokes.
        let args = live_chat_shell_args(&context, "/live_chat/get_live_chat", &request)
            .expect("poll endpoint allowlisted");
        assert_eq!(args["endpoint"], json!("live_chat/get_live_chat"));
        assert_eq!(args["body"]["continuation"], json!("tok"));
        assert_eq!(args["apiKey"], json!("key_1"));
        let next = live_chat_request(&context, "/next", json!({ "videoId": "v1" }))
            .expect("next endpoint allowed");
        assert_eq!(
            live_chat_shell_args(&context, "/next", &next).expect("next allowlisted")["endpoint"],
            json!("next")
        );
        // A replay polls its own endpoint, seek offset riding
        // in `currentPlayerState` on the re-anchoring request.
        let replay = live_chat_request(
            &context,
            "/live_chat/get_live_chat_replay",
            json!({
                "continuation": "tok",
                "currentPlayerState": { "playerOffsetMs": "90000" },
            }),
        )
        .expect("replay endpoint allowed");
        assert!(replay
            .url
            .contains("/youtubei/v1/live_chat/get_live_chat_replay?"));
        assert_eq!(
            replay.body["currentPlayerState"]["playerOffsetMs"],
            json!("90000")
        );
        assert_eq!(
            live_chat_shell_args(&context, "/live_chat/get_live_chat_replay", &replay)
                .expect("replay endpoint allowlisted")["endpoint"],
            json!("live_chat/get_live_chat_replay")
        );
        assert!(live_chat_shell_args(&context, "/player", &next).is_none());
        // A key outside the charset is left off, not forwarded.
        let bad_key = InnertubeContext {
            api_key: Some("key with spaces".to_owned()),
            ..context.clone()
        };
        assert_eq!(
            live_chat_shell_args(&bad_key, "/next", &next).expect("next allowlisted")["apiKey"],
            Value::Null
        );
    }

    #[test]
    fn live_chat_replay_detection_key_release_and_seek() {
        // Replay is the renderer's `isReplay`; upcoming is the
        // watch document's flag in either backend's shape.
        assert!(live_chat_renderer_is_replay(&json!({ "isReplay": true })));
        assert!(!live_chat_renderer_is_replay(&json!({ "isReplay": false })));
        assert!(!live_chat_renderer_is_replay(&json!({})));
        assert!(live_chat_doc_upcoming(&json!({ "isUpcoming": true })));
        assert!(live_chat_doc_upcoming(
            &json!({ "videoDetails": { "isUpcoming": true } })
        ));
        assert!(!live_chat_doc_upcoming(&json!({ "isUpcoming": false })));
        assert!(!live_chat_doc_upcoming(&json!({})));

        // Either hide setting rekeys the cache, so toggling one
        // never leaves the other's poll running.
        let mut data = AppData::default();
        let shown = live_chat_key("v1", &data);
        data.settings
            .insert("hideLiveChatReplay".into(), json!(true));
        assert_ne!(live_chat_key("v1", &data), shown);
        data.settings.insert("hideLiveChat".into(), json!(true));
        assert_ne!(live_chat_key("v1", &data), shown);

        // Buffered replay events land only once the player
        // reaches them, removals in page order after their add.
        let doc = json!({
            "continuationContents": { "liveChatContinuation": {
                "actions": [
                    { "replayChatItemAction": {
                        "videoOffsetTimeMsec": "1500",
                        "actions": [{ "addChatItemAction": { "item": {
                            "liveChatTextMessageRenderer": {
                                "id": "m1",
                                "authorName": { "simpleText": "@ann" },
                                "message": { "simpleText": "hi" }
                            }
                        }}}]
                    }},
                    { "replayChatItemAction": {
                        "videoOffsetTimeMsec": "9000",
                        "actions": [
                            { "addChatItemAction": { "item": {
                                "liveChatTextMessageRenderer": {
                                    "id": "m2",
                                    "authorName": { "simpleText": "@bob" },
                                    "message": { "simpleText": "later" }
                                }
                            }}},
                            { "removeChatItemAction": { "targetItemId": "m1" } }
                        ]
                    }}
                ]
            }}
        });
        let mut pending = parse_youtube_live_chat_replay(&doc, "chan1", false).events;
        let mut messages = Vec::new();
        assert_eq!(
            release_live_chat_replay(&mut messages, &mut pending, 1.0),
            0
        );
        assert!(messages.is_empty());
        assert_eq!(
            release_live_chat_replay(&mut messages, &mut pending, 2.0),
            1
        );
        assert_eq!(messages[0].id, "m1");
        assert_eq!(
            release_live_chat_replay(&mut messages, &mut pending, 30.0),
            2
        );
        assert_eq!(messages.len(), 1);
        assert_eq!(messages[0].id, "m2");
        assert!(pending.is_empty());

        // Playback at any rate and a late tick are not seeks;
        // jumping either way is.
        assert!(!live_chat_replay_seek(None, 90.0, 1.0));
        assert!(!live_chat_replay_seek(Some(10.0), 10.0, 1.0));
        assert!(!live_chat_replay_seek(Some(10.0), 13.0, 1.0));
        assert!(!live_chat_replay_seek(Some(10.0), 9.6, 1.0));
        assert!(live_chat_replay_seek(Some(10.0), 9.0, 1.0));
        assert!(live_chat_replay_seek(Some(10.0), 90.0, 1.0));
        assert!(!live_chat_replay_seek(Some(10.0), 90.0, 30.0));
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
        assert_eq!(
            invidious_shell_paths(&Route::Hashtag { tag: "Rust".into() }),
            [("hashtag/rust?page=1".to_owned(), None)]
        );
        assert_eq!(
            invidious_shell_paths(&Route::Channel {
                id: "c1".into(),
                tab: Some("community".into())
            }),
            [
                ("channels/c1".to_owned(), None),
                ("channels/c1/community".to_owned(), None)
            ]
        );
        assert!(invidious_shell_paths(&Route::Home).is_empty());
    }

    #[test]
    fn first_page_urls_cover_hashtag_and_community() {
        let instance = "https://inv.example";
        assert_eq!(
            first_page_urls(instance, &Route::Hashtag { tag: "a b".into() }),
            ["https://inv.example/api/v1/hashtag/a%20b?page=1"]
        );
        assert_eq!(
            first_page_urls(
                instance,
                &Route::Channel {
                    id: "c1".into(),
                    tab: Some("community".into())
                }
            ),
            [
                "https://inv.example/api/v1/channels/c1",
                "https://inv.example/api/v1/channels/c1/community"
            ]
        );
        assert_eq!(
            comments_first_url(instance, "v 1", false),
            "https://inv.example/api/v1/comments/v%201?continuation=&sort_by=top"
        );
        assert_eq!(
            comments_first_url(instance, "v 1", true),
            "https://inv.example/api/v1/comments/v%201?continuation=&sort_by=new"
        );
        // Channel search encodes both segments.
        assert_eq!(
            channel_search_api_url(instance, "c1", "a&b", 2).as_deref(),
            Some("https://inv.example/api/v1/channels/c1/search?q=a%26b&page=2")
        );
        assert_eq!(channel_search_api_url(instance, "c1", "  ", 1), None);
        assert_eq!(channel_search_api_url(instance, "c1", "x", 0), None);
    }

    #[test]
    fn builtin_palettes_name_the_same_tokens() {
        // A token missing from one palette falls back to the
        // OS-scheme value in styles.css, whatever theme the
        // user picked (black on a light OS was unreadable).
        fn keys(palette: &'static [(&'static str, &'static str)]) -> Vec<&'static str> {
            palette.iter().map(|(name, _)| *name).collect()
        }
        let light = keys(builtin_palette(true, false));
        assert_eq!(keys(builtin_palette(false, true)), light);
        assert_eq!(keys(builtin_palette(false, false)), light);
        assert!(builtin_palette(false, true).contains(&("--text", "#f2f2f2")));
    }

    #[test]
    fn locale_yaml_urls_resolve_against_active_locales() {
        let some = |url: &str| Some(url.to_owned());
        assert_eq!(
            locale_yaml_urls("id-ID", true),
            LocaleYamlUrls {
                resolved: "id".to_owned(),
                english: "static/locales/en-US.yaml".to_owned(),
                base: None,
                chosen: some("static/locales/id.yaml"),
                ai_base: None,
                ai_chosen: some("static/locales/ai/id.yaml"),
            }
        );
        // Regional locales fetch their active base language and
        // both AI catalogs too.
        let es_ar = locale_yaml_urls("es-AR", true);
        assert_eq!(es_ar.base, some("static/locales/es.yaml"));
        assert_eq!(es_ar.chosen, some("static/locales/es-AR.yaml"));
        assert_eq!(es_ar.ai_base, some("static/locales/ai/es.yaml"));
        assert_eq!(es_ar.ai_chosen, some("static/locales/ai/es-AR.yaml"));
        // AI completions off: human catalogs only.
        let pt_br = locale_yaml_urls("pt-BR", false);
        assert_eq!(pt_br.base, some("static/locales/pt.yaml"));
        assert_eq!(pt_br.chosen, some("static/locales/pt-BR.yaml"));
        assert_eq!(pt_br.ai_base, None);
        assert_eq!(pt_br.ai_chosen, None);
        // No active `fr` catalog, so fr-FR fetches no base file;
        // de-DE has no AI catalog (its human catalog is complete).
        let fr = locale_yaml_urls("fr-FR", true);
        assert_eq!(fr.base, None);
        assert_eq!(fr.ai_chosen, some("static/locales/ai/fr-FR.yaml"));
        assert_eq!(locale_yaml_urls("de-DE", true).ai_chosen, None);
        // system/unknown/English load the English file only.
        for code in ["system", "xx-YY", "en", "en-US", ""] {
            let urls = locale_yaml_urls(code, true);
            assert_eq!(urls.resolved, "en-US", "{code:?}");
            assert_eq!(urls.chosen, None, "{code:?}");
            assert_eq!(urls.ai_chosen, None, "{code:?}");
        }
        // The AI setting defaults on; only explicit false is off.
        let mut data = AppData::default();
        assert!(ai_completions_enabled(&data));
        data.settings
            .insert("useAITranslationCompletions".into(), json!(false));
        assert!(!ai_completions_enabled(&data));
        data.settings
            .insert("useAITranslationCompletions".into(), json!(true));
        assert!(ai_completions_enabled(&data));
    }

    #[test]
    fn body_chunk_fits_caps_the_streamed_locale_fetch() {
        let cap = crate::i18n::MAX_LOCALE_YAML_BYTES;
        // Exactly the cap fits (the parser accepts that much);
        // one byte past it, in one chunk or accumulated, does not.
        assert!(body_chunk_fits(0, cap, cap));
        assert!(!body_chunk_fits(0, cap + 1, cap));
        assert!(body_chunk_fits(cap - 1, 1, cap));
        assert!(!body_chunk_fits(cap - 1, 2, cap));
        assert!(body_chunk_fits(cap, 0, cap));
        assert!(!body_chunk_fits(cap, 1, cap));
        // A have past the cap fits nothing, without underflow.
        assert!(!body_chunk_fits(cap + 1, 1, cap));
    }

    #[test]
    fn capped_text_body_refuses_over_cap_whole() {
        // The no-stream fallback: exactly the cap passes, one
        // byte past it is refused whole with the cap named,
        // never truncated into a silently wrong document.
        assert_eq!(capped_text_body("abc".to_owned(), 3), Ok("abc".to_owned()));
        assert_eq!(
            capped_text_body("abcd".to_owned(), 3),
            Err("response body exceeds 3 bytes".to_owned())
        );
        assert_eq!(capped_text_body(String::new(), 0), Ok(String::new()));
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
        // Local search pages by its own continuation, and a
        // local document without one is the last page even
        // with rows held (never an Invidious page 2).
        let local = initial_page(
            &search,
            json!({"results": [{"videoId": "v1"}], "continuation": "tok"}),
        );
        assert_eq!(local.next, Some(NextPage::Continuation("tok".into())));
        assert_eq!(
            initial_page(&search, json!({"results": [{"videoId": "v1"}]})).next,
            None
        );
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
        // An all-unavailable first page still pages on.
        assert_eq!(
            initial_page(
                &playlist,
                json!({"videoCount": 3, "pageVideoCount": 2, "videos": []})
            )
            .next,
            Some(NextPage::Page(2))
        );
        // Hashtag pages by number over its `results` rows.
        let hashtag = Route::Hashtag { tag: "x".into() };
        let page = initial_page(&hashtag, json!({"results": [{"videoId": "v1"}]}));
        assert_eq!(page.items.len(), 1);
        assert_eq!(page.next, Some(NextPage::Page(2)));
        assert_eq!(initial_page(&hashtag, json!({"results": []})).next, None);
        // A watch page here is its comments document, paging by
        // continuation; no token is the last page.
        let watch = Route::Watch { id: "v1".into() };
        let page = initial_page(
            &watch,
            json!({"comments": [{"commentId": "k1"}], "continuation": "tok"}),
        );
        assert_eq!(page.items.len(), 1);
        assert_eq!(page.next, Some(NextPage::Continuation("tok".into())));
        assert_eq!(
            initial_page(&watch, json!({"comments": [{"commentId": "k1"}]})).next,
            None
        );
        // Community posts arrive as tabItems with the token the
        // merge preserved.
        let community = Route::Channel {
            id: "c1".into(),
            tab: Some("community".into()),
        };
        let page = initial_page(
            &community,
            json!({"tabItems": [{"commentId": "p1"}], "continuation": "tok1"}),
        );
        assert_eq!(page.next, Some(NextPage::Continuation("tok1".into())));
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
    fn hashtag_duplicate_page_still_advances() {
        // New uploads shift hashtag pages, so a whole page can
        // repeat; the JS view pages while a page is non-empty.
        let hashtag = Route::Hashtag { tag: "x".into() };
        let mut page = initial_page(&hashtag, json!({"results": [{"videoId": "v1"}]}));
        assert_eq!(begin_load_more(&mut page), Some(NextPage::Page(2)));
        apply_next_page(
            &mut page,
            &hashtag,
            Ok(json!({"results": [{"videoId": "v1"}]})),
        );
        assert_eq!(page.items.len(), 1);
        assert_eq!(page.next, Some(NextPage::Page(3)));
        begin_load_more(&mut page);
        apply_next_page(&mut page, &hashtag, Ok(json!({"results": []})));
        assert_eq!(page.next, None);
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
        let url = next_page_api_url(
            instance,
            &channel,
            &NextPage::Continuation("tok/1".into()),
            false,
        )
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
        let url =
            next_page_api_url(instance, &search, &NextPage::Page(2), false).expect("search url");
        assert_eq!(
            shell_path_for_api_url(instance, &url).as_deref(),
            Some("search/?q=a%20b&page=2")
        );
        let playlist = Route::Playlist { id: "p1".into() };
        let url = next_page_api_url(instance, &playlist, &NextPage::Page(3), false)
            .expect("playlist url");
        assert_eq!(
            shell_path_for_api_url(instance, &url).as_deref(),
            Some("playlists/p1?page=3")
        );
        assert_eq!(
            shell_path_for_api_url(instance, "https://other.example/api/v1/search"),
            None
        );
        // Hashtag next page, community continuation, and watch
        // comments continuation (newest first, like page one).
        let hashtag = Route::Hashtag { tag: "a b".into() };
        assert_eq!(
            next_page_api_url(instance, &hashtag, &NextPage::Page(2), false).as_deref(),
            Some("https://inv.example/api/v1/hashtag/a%20b?page=2")
        );
        let community = Route::Channel {
            id: "c1".into(),
            tab: Some("community".into()),
        };
        assert_eq!(
            next_page_api_url(
                instance,
                &community,
                &NextPage::Continuation("tok/1".into()),
                false
            )
            .as_deref(),
            Some("https://inv.example/api/v1/channels/c1/community?continuation=tok%2F1")
        );
        let watch = Route::Watch { id: "v1".into() };
        assert_eq!(
            next_page_api_url(
                instance,
                &watch,
                &NextPage::Continuation("tok/1".into()),
                false
            )
            .as_deref(),
            Some("https://inv.example/api/v1/comments/v1?continuation=tok%2F1&sort_by=top")
        );
        // The continuation pages in the sort it was issued for.
        assert_eq!(
            next_page_api_url(
                instance,
                &watch,
                &NextPage::Continuation("tok/1".into()),
                true
            )
            .as_deref(),
            Some("https://inv.example/api/v1/comments/v1?continuation=tok%2F1&sort_by=new")
        );
    }

    #[test]
    fn comments_next_page_merges_and_ends_without_a_token() {
        let watch = Route::Watch { id: "v1".into() };
        let mut page = initial_page(
            &watch,
            json!({"comments": [{"commentId": "k1"}], "continuation": "tok1"}),
        );
        assert_eq!(
            begin_load_more(&mut page),
            Some(NextPage::Continuation("tok1".into()))
        );
        apply_next_page(
            &mut page,
            &watch,
            Ok(json!({"comments": [{"commentId": "k1"}, {"commentId": "k2"}]})),
        );
        assert_eq!(page.items.len(), 2);
        assert_eq!(page.next, None);
        assert_eq!(page.load_error, None);
    }

    #[test]
    fn external_next_starts_only_from_paging_continuation() {
        let home = ExternalTarget::Home {
            platform: "peertube".into(),
            query: String::new(),
        };
        assert_eq!(
            external_initial_next(&home, &json!({"cards": [], "continuation": "tok1"})),
            Some(NextPage::Continuation("tok1".into()))
        );
        assert_eq!(
            external_initial_next(&home, &json!({"cards": [], "continuation": ""})),
            None
        );
        assert_eq!(external_initial_next(&home, &json!({"cards": []})), None);
        // Other targets never page from here, token or not.
        let channel = ExternalTarget::Channel {
            platform: "peertube".into(),
            id: "c1".into(),
            tab: None,
        };
        assert_eq!(
            external_initial_next(&channel, &json!({"continuation": "tok1"})),
            None
        );
        // The Twitch page pages by its continuation, live
        // browse and search alike.
        let live = ExternalTarget::Twitch {
            tab: None,
            query: String::new(),
        };
        assert_eq!(
            external_initial_next(&live, &json!({"items": [], "continuation": "tok1"})),
            Some(NextPage::Continuation("tok1".into()))
        );
        assert_eq!(
            external_initial_next(&live, &json!({"items": [], "categories": []})),
            None
        );
        let search = ExternalTarget::Twitch {
            tab: None,
            query: "chess".into(),
        };
        assert_eq!(
            external_initial_next(&search, &json!({"continuation": "tok1"})),
            Some(NextPage::Continuation("tok1".into()))
        );
    }

    #[test]
    fn apply_external_next_merges_and_ends_on_repeat_or_no_new_cards() {
        let card = |id: &str| {
            json!({"kind": "item", "item": {
                "platform": "peertube",
                "id": id,
                "url": format!("https://example.com/{id}"),
            }})
        };
        let page_with = |cards: Value, token: &str| RoutePage {
            doc: json!({"cards": cards, "continuation": token}),
            items: Vec::new(),
            next: Some(NextPage::Continuation(token.into())),
            loading_more: false,
            load_error: None,
        };
        let mut page = page_with(json!([card("v1")]), "tok1");
        assert_eq!(
            begin_load_more(&mut page),
            Some(NextPage::Continuation("tok1".into()))
        );
        // A second click while loading starts nothing.
        assert_eq!(begin_load_more(&mut page), None);
        apply_external_next(
            &mut page,
            "tok1",
            Ok(json!({"cards": [card("v1"), card("v2")], "continuation": "tok2"})),
        );
        assert_eq!(external_row_count(&page.doc), 2);
        assert_eq!(page.next, Some(NextPage::Continuation("tok2".into())));
        assert!(!page.loading_more);
        assert_eq!(page.load_error, None);
        // A repeated token ends the list, new cards or not.
        begin_load_more(&mut page);
        apply_external_next(
            &mut page,
            "tok2",
            Ok(json!({"cards": [card("v3")], "continuation": "tok2"})),
        );
        assert_eq!(external_row_count(&page.doc), 3);
        assert_eq!(page.next, None);
        // A page with no new cards ends it, fresh token or not.
        let mut page = page_with(json!([card("v1")]), "tok1");
        begin_load_more(&mut page);
        apply_external_next(
            &mut page,
            "tok1",
            Ok(json!({"cards": [card("v1")], "continuation": "tok2"})),
        );
        assert_eq!(external_row_count(&page.doc), 1);
        assert_eq!(page.next, None);
        assert!(!page.loading_more);
    }

    #[test]
    fn apply_external_next_failure_keeps_cards_and_marker() {
        let mut page = RoutePage {
            doc: json!({"cards": [{"kind": "item", "item": {"id": "v1"}}],
                        "continuation": "tok1"}),
            items: Vec::new(),
            next: Some(NextPage::Continuation("tok1".into())),
            loading_more: false,
            load_error: None,
        };
        begin_load_more(&mut page);
        apply_external_next(&mut page, "tok1", Err("HTTP 500".into()));
        assert_eq!(external_row_count(&page.doc), 1);
        assert_eq!(page.next, Some(NextPage::Continuation("tok1".into())));
        assert_eq!(page.load_error.as_deref(), Some("HTTP 500"));
        assert!(!page.loading_more);
        // An error document is a failure too, and the retry works.
        begin_load_more(&mut page);
        assert_eq!(page.load_error, None);
        apply_external_next(&mut page, "tok1", Ok(json!({"error": "quota"})));
        assert_eq!(external_row_count(&page.doc), 1);
        assert_eq!(page.next, Some(NextPage::Continuation("tok1".into())));
        assert_eq!(page.load_error.as_deref(), Some("quota"));
        assert!(!page.loading_more);
    }

    #[test]
    fn apply_external_next_merges_twitch_rows_without_duplicates() {
        let row = |id: &str| {
            json!({"platform": "twitch", "id": id,
                   "url": format!("https://www.twitch.tv/{id}")})
        };
        let page_with = |items: Value, token: &str| RoutePage {
            doc: json!({"items": items, "categories": [row("chess")],
                        "continuation": token}),
            items: Vec::new(),
            next: Some(NextPage::Continuation(token.into())),
            loading_more: false,
            load_error: None,
        };
        let mut page = page_with(json!([row("a"), row("b")]), "tok1");
        begin_load_more(&mut page);
        // A second click while loading starts nothing.
        assert_eq!(begin_load_more(&mut page), None);
        apply_external_next(
            &mut page,
            "tok1",
            Ok(json!({"items": [row("b"), row("c")],
                      "categories": [row("chess")],
                      "continuation": "tok2"})),
        );
        assert_eq!(external_row_count(&page.doc), 4);
        assert_eq!(page.doc["continuation"], json!("tok2"));
        assert_eq!(page.next, Some(NextPage::Continuation("tok2".into())));
        assert!(!page.loading_more);
        assert_eq!(page.load_error, None);
        // A repeated token ends the list, new rows or not.
        begin_load_more(&mut page);
        apply_external_next(
            &mut page,
            "tok2",
            Ok(json!({"items": [row("d")], "continuation": "tok2"})),
        );
        assert_eq!(external_row_count(&page.doc), 5);
        assert_eq!(page.next, None);
        // A page with no new rows ends it, fresh token or not.
        let mut page = page_with(json!([row("a")]), "tok1");
        begin_load_more(&mut page);
        apply_external_next(
            &mut page,
            "tok1",
            Ok(json!({"items": [row("a")], "continuation": "tok2"})),
        );
        assert_eq!(external_row_count(&page.doc), 2);
        assert_eq!(page.next, None);
        // Failure keeps the rows and the marker for the retry.
        let mut page = page_with(json!([row("a")]), "tok1");
        begin_load_more(&mut page);
        apply_external_next(&mut page, "tok1", Err("HTTP 500".into()));
        assert_eq!(external_row_count(&page.doc), 2);
        assert_eq!(page.next, Some(NextPage::Continuation("tok1".into())));
        assert_eq!(page.load_error.as_deref(), Some("HTTP 500"));
        assert!(!page.loading_more);
    }

    #[test]
    fn twitch_load_more_stale_answer_never_lands_and_failure_keeps_rows() {
        let target = ExternalTarget::Twitch {
            tab: None,
            query: String::new(),
        };
        let page = RoutePage {
            doc: json!({"items": [{"platform": "twitch", "id": "a",
                                   "url": "https://www.twitch.tv/a"}],
                        "categories": [], "continuation": "tok1"}),
            items: Vec::new(),
            next: Some(NextPage::Continuation("tok1".into())),
            loading_more: true,
            load_error: None,
        };
        let cache: RouteFetchCache =
            RwSignal::new(Some(("key-a".to_owned(), FetchState::Ready(page))));
        // A late answer for another attempt (or another token)
        // is dropped, rows and loading state untouched.
        finish_load_more_external(
            cache,
            "key-b".to_owned(),
            "tok1".to_owned(),
            Ok(json!({"items": [{"platform": "twitch", "id": "b"}],
                      "continuation": "tok2"})),
        );
        finish_load_more_external(
            cache,
            "key-a".to_owned(),
            "tok0".to_owned(),
            Ok(json!({"items": [{"platform": "twitch", "id": "b"}],
                      "continuation": "tok2"})),
        );
        let Some((_, FetchState::Ready(page))) = cache.get_untracked() else {
            panic!("page kept");
        };
        assert_eq!(external_row_count(&page.doc), 1);
        assert!(page.loading_more);
        // The click itself: this host cannot fetch, so the
        // attempt ends as a load error with rows and marker
        // kept for the retry, never a wiped list.
        cache.update(|cached| {
            if let Some((_, FetchState::Ready(page))) = cached {
                page.loading_more = false;
            }
        });
        // The cache key must name this target for the click to
        // start; restamp it the way `external_fetch` does.
        let base = format!("external|{}", target.to_path());
        cache.update(|cached| {
            if let Some((key, _)) = cached {
                *key = stamped_fetch_key(&base);
            }
        });
        load_more_external(cache, target);
        let Some((_, FetchState::Ready(page))) = cache.get_untracked() else {
            panic!("page kept");
        };
        assert_eq!(external_row_count(&page.doc), 1);
        assert_eq!(page.next, Some(NextPage::Continuation("tok1".into())));
        assert!(!page.loading_more);
        assert!(page.load_error.is_some());
    }

    #[test]
    fn error_null_or_false_is_not_an_error_anywhere() {
        // The no-error spelling beside rows: null/false pass,
        // an empty message fails with words, a long one caps.
        assert_eq!(document_error(&json!({"error": null})), None);
        assert_eq!(document_error(&json!({"error": false})), None);
        assert_eq!(document_error(&json!({"comments": []})), None);
        assert!(document_error(&json!({"error": ""})).is_some_and(|m| !m.is_empty()));
        assert!(document_error(&json!({"error": "  "})).is_some_and(|m| !m.is_empty()));
        let huge = "x".repeat(5000);
        assert_eq!(
            document_error(&json!({"error": huge})).map(|m| m.chars().count()),
            Some(1024)
        );
        // apply_next_page / apply_external_next merge an
        // error:null page instead of failing it as "null".
        let search = Route::Search { query: "q".into() };
        let mut page = initial_page(&search, json!([{"videoId": "v1"}]));
        begin_load_more(&mut page);
        apply_next_page(
            &mut page,
            &search,
            Ok(json!({"error": null, "results": [{"videoId": "v2"}]})),
        );
        assert_eq!(page.load_error, None);
        assert_eq!(page.items.len(), 2);
        let mut external = RoutePage {
            doc: json!({"cards": [{"id": "a"}], "continuation": "tok1"}),
            items: Vec::new(),
            next: Some(NextPage::Continuation("tok1".into())),
            loading_more: true,
            load_error: None,
        };
        apply_external_next(
            &mut external,
            "tok1",
            Ok(json!({"error": false, "cards": [{"id": "b"}]})),
        );
        assert_eq!(external.load_error, None);
        assert_eq!(external_row_count(&external.doc), 2);
        // An empty error still fails, with words, in both.
        let mut page = initial_page(&search, json!([{"videoId": "v1"}]));
        begin_load_more(&mut page);
        apply_next_page(&mut page, &search, Ok(json!({"error": ""})));
        assert!(page.load_error.is_some_and(|m| !m.is_empty()));
        assert_eq!(page.items.len(), 1);
    }

    #[test]
    fn comment_replies_toggle_fetch_merge_and_end() {
        let key = comment_replies_key("https://inv.example", "v1", "k1");
        let mut entries: Vec<CommentReplies> = Vec::new();
        // First open fetches the comment's reply token; a second
        // toggle while loading collapses without a new fetch,
        // and reopening still fetches nothing.
        assert_eq!(
            begin_comment_replies(&mut entries, &key, "rtok1"),
            Some("rtok1".to_owned())
        );
        assert_eq!(begin_comment_replies(&mut entries, &key, "rtok1"), None);
        assert!(!entries[0].expanded);
        assert_eq!(begin_comment_replies(&mut entries, &key, "rtok1"), None);
        assert!(entries[0].expanded);
        // A stale answer for another token is dropped.
        apply_comment_replies_page(
            &mut entries[0],
            "other",
            Ok(json!({"comments": [{"commentId": "r0"}]})),
        );
        assert!(entries[0].items.is_empty());
        // The page merges and hands on its token; error:null is
        // not an error.
        apply_comment_replies_page(
            &mut entries[0],
            "rtok1",
            Ok(json!({
                "error": null,
                "comments": [{"commentId": "r1"}, {"commentId": "r2"}],
                "continuation": "rtok2"
            })),
        );
        assert_eq!(entries[0].items.len(), 2);
        assert_eq!(entries[0].next.as_deref(), Some("rtok2"));
        assert_eq!(entries[0].error, None);
        // Show more fetches the handed-on token once; a repeated
        // token in the answer ends the list.
        assert_eq!(
            begin_more_comment_replies(&mut entries, &key),
            Some("rtok2".to_owned())
        );
        assert_eq!(begin_more_comment_replies(&mut entries, &key), None);
        apply_comment_replies_page(
            &mut entries[0],
            "rtok2",
            Ok(json!({
                "comments": [{"commentId": "r2"}, {"commentId": "r3"}],
                "continuation": "rtok2"
            })),
        );
        assert_eq!(entries[0].items.len(), 3);
        assert_eq!(entries[0].next, None);
        assert_eq!(begin_more_comment_replies(&mut entries, &key), None);
        // Collapse/reopen keeps rows and fetches nothing.
        assert_eq!(begin_comment_replies(&mut entries, &key, "rtok1"), None);
        assert_eq!(begin_comment_replies(&mut entries, &key, "rtok1"), None);
        assert_eq!(entries[0].items.len(), 3);
    }

    #[test]
    fn comment_replies_failure_keeps_token_for_retry() {
        let key = comment_replies_key("https://inv.example", "v1", "k1");
        let mut entries: Vec<CommentReplies> = Vec::new();
        assert_eq!(
            begin_comment_replies(&mut entries, &key, "rtok1"),
            Some("rtok1".to_owned())
        );
        apply_comment_replies_page(&mut entries[0], "rtok1", Ok(json!({"error": "quota"})));
        assert_eq!(entries[0].error.as_deref(), Some("quota"));
        assert_eq!(entries[0].next.as_deref(), Some("rtok1"));
        // Retry fetches the same token; success clears the error.
        assert_eq!(
            begin_more_comment_replies(&mut entries, &key),
            Some("rtok1".to_owned())
        );
        apply_comment_replies_page(
            &mut entries[0],
            "rtok1",
            Ok(json!({"comments": [{"commentId": "r1"}]})),
        );
        assert_eq!(entries[0].error, None);
        assert_eq!(entries[0].items.len(), 1);
        assert_eq!(entries[0].next, None);
    }

    #[test]
    fn stamped_fetch_keys_drop_stale_attempts_and_page_comments() {
        // A re-fetch of the same route (Retry, A to B back to A,
        // the same channel search again) stamps a new key, so the
        // earlier attempt's completion no longer matches the cache
        // entry and cannot overwrite the newer state; both stamps
        // still belong to the same base for the no-refetch check.
        let base = route_cache_key(
            "https://inv.example",
            &[Backend::Invidious],
            &Route::Search {
                query: "x#5".into(),
            },
        );
        let first = stamped_fetch_key(&base);
        let second = stamped_fetch_key(&base);
        assert_ne!(first, second);
        assert!(fetch_key_matches(&first, &base));
        assert!(fetch_key_matches(&second, &base));
        // A different base never matches, digits in the query or not.
        let other = route_cache_key(
            "https://inv.example",
            &[Backend::Invidious],
            &Route::Search { query: "x".into() },
        );
        assert!(!fetch_key_matches(&first, &other));
        assert!(!fetch_key_matches(&stamped_fetch_key(&other), &base));
        // Comments Load more must look up the comments entry, not
        // the watch route entry, or the button pages nothing.
        let watch = Route::Watch { id: "v1".into() };
        assert_eq!(
            load_more_cache_key("https://inv.example", &[Backend::Local], &watch, false),
            comments_cache_key("https://inv.example", "v1", false)
        );
        assert_ne!(
            load_more_cache_key("https://inv.example", &[Backend::Local], &watch, false),
            route_cache_key("https://inv.example", &[Backend::Local], &watch)
        );
        // Flipping the sort toggle is a different comments entry,
        // so it refetches instead of serving the other order.
        assert_ne!(
            comments_cache_key("https://inv.example", "v1", false),
            comments_cache_key("https://inv.example", "v1", true)
        );
        assert_eq!(
            load_more_cache_key("https://inv.example", &[Backend::Local], &watch, true),
            comments_cache_key("https://inv.example", "v1", true)
        );
        let search = Route::Search { query: "q".into() };
        assert_eq!(
            load_more_cache_key("https://inv.example", &[Backend::Invidious], &search, false),
            route_cache_key("https://inv.example", &[Backend::Invidious], &search)
        );
        // A different backend plan is a different entry, so
        // flipping the preference refetches instead of serving
        // the other backend's document.
        assert_ne!(
            route_cache_key("https://inv.example", &[Backend::Local], &search),
            route_cache_key("https://inv.example", &[Backend::Invidious], &search)
        );
        // Trending documents are per region: a region change is
        // a different entry, other routes ignore the region.
        let my = route_fetch_base_key(
            "https://inv.example",
            &[Backend::Local],
            &Route::Trending,
            Some("gaming"),
            "MY",
        );
        let us = route_fetch_base_key(
            "https://inv.example",
            &[Backend::Local],
            &Route::Trending,
            Some("gaming"),
            "US",
        );
        assert_ne!(my, us);
        assert!(!fetch_key_matches(&stamped_fetch_key(&my), &us));
        assert_eq!(
            route_fetch_base_key(
                "https://inv.example",
                &[Backend::Local],
                &Route::Popular,
                None,
                "MY"
            ),
            route_fetch_base_key(
                "https://inv.example",
                &[Backend::Local],
                &Route::Popular,
                None,
                "US"
            )
        );
    }
}

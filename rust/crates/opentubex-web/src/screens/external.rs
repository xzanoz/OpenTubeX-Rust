//! External platform and Twitch screens, parity gap 5 of
//! `.batch/audit-paritas-20261223.md`.
//!
//! Sources: `src/platforms/routes.js` (platform metadata and the
//! channel/playlist/category route shapes), `src/platforms/types.js`
//! (the `PlatformItem`/`PlatformChannel`/`PlatformPlaylist`/
//! `PlatformCategory` document shapes), `src/platforms/mediaccc.js`
//! (the one platform carried end to end here: a conference document
//! from `api.media.ccc.de` becomes a channel plus its talks, newest
//! first, each talk linking to the external-media route and playing
//! there through voctoweb's `/v/<slug>/oembed` iframe player), and the
//! views `ExternalMedia`, `ExternalChannel`, `ExternalPlaylist`,
//! `ExternalCategory`, `TwitchPage` under `src/renderer/views`.
//!
//! Caller boundary, same as the other screens: these components never
//! fetch. The one fetch below, [`fetch_external_shell_get`], is not a
//! component: the caller hands it each planned SoundCloud,
//! Bilibili or Rumble GET (a challenged Rumble answer opens the
//! shell challenge window and retries once) and keeps the
//! loading/error/retry state the screens render
//! through `FeedStatus`. The shell supplies documents and callbacks;
//! the play link is
//! the `#/external-media?url=...` hash route `ExternalMedia.vue` reads,
//! and the original page stays one anchor away. On that route the
//! screen owns the player bridge host the way `WatchShell` does: it
//! renders the `#player-bridge` container, and on play it asks the
//! shell to mount the JS player into it (`on_player_bridge`, once),
//! registers the bridge event handler into its Rust [`Player`] state,
//! and dispatches the `loadExternal` command (see
//! [`external_load_command`]) through the shell's `on_play` when given,
//! else straight to the bridge. Unmount stops playback and reports
//! through `on_player_unmount`. With neither callback the button
//! reports playback as not wired instead of dispatching into a bridge
//! that cannot accept the command. Loading the bridge module itself
//! stays the shell's, as on the watch route.
//!
//! Below the screens' models sit the pure parsers the shell routes
//! with: channel URLs for every platform in `src/platforms/index.js`
//! order (Twitch, SoundCloud, Odysee, Rumble, Dailymotion, Bilibili,
//! media.ccc.de, PeerTube last because it matches channel paths on
//! any host), Twitch embed/clip/video addresses, one Twitch chat
//! message assembled from its IRC line, and the channel-points
//! rewards document of `src/twitchAccount.js`. Per-platform rules
//! already ported in `opentubex-core` are called, not copied; this
//! file adds the dispatch, the Odysee/PeerTube page shapes core
//! leaves to its caller, and the reward document. A live Twitch
//! stream also mounts its chat panel (read anonymously over the
//! IRC WebSocket, as signed-out `TwitchChat.vue` does), its
//! channel-points rewards panel, the account row and the channel
//! follow toggle; the Twitch page mounts the account row too.
//! Sending, redeeming and sign-in itself are the account's, and
//! following is the shell's list (synced to the account there):
//! without the shell's callbacks those controls name the missing
//! account, state or wiring instead of pretending. Filters,
//! following lists and every fetch stay with the shell. Wiring
//! (module registration, route parameters, fetching) is the
//! coordinator's, not this file's.

use leptos::prelude::*;
use serde_json::{json, Value};

use crate::i18n::{tr, tr_format};
use crate::player::{BridgeCommand, Player, PlayerState};
use crate::screens::external_home_peertube::{
    peertube_media_target, peertube_stream_url, peertube_video_api_url,
};
use crate::screens::extra::{external_playback, ExternalPlayback};
use crate::screens::home::FeedStatus;
use crate::screens::misc::{format_count, format_duration};

// ---------------------------------------------------------------- metadata

/// One platform as `PLATFORM_METADATA` in `src/platforms/routes.js`
/// knows it without loading its scraper module, in the usual order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlatformMeta {
    pub id: &'static str,
    pub name: &'static str,
    pub live_streams: bool,
    pub channel_tabs: &'static [&'static str],
}

pub const PLATFORMS: &[PlatformMeta] = &[
    PlatformMeta {
        id: "twitch",
        name: "Twitch",
        live_streams: true,
        channel_tabs: &["videos", "clips"],
    },
    PlatformMeta {
        id: "soundcloud",
        name: "SoundCloud",
        live_streams: false,
        channel_tabs: &["tracks", "playlists"],
    },
    PlatformMeta {
        id: "odysee",
        name: "Odysee",
        live_streams: false,
        channel_tabs: &["videos", "playlists"],
    },
    PlatformMeta {
        id: "rumble",
        name: "Rumble",
        live_streams: true,
        channel_tabs: &["videos"],
    },
    PlatformMeta {
        id: "dailymotion",
        name: "Dailymotion",
        live_streams: true,
        channel_tabs: &["videos", "playlists"],
    },
    PlatformMeta {
        id: "bilibili",
        name: "Bilibili",
        live_streams: true,
        channel_tabs: &["videos", "playlists"],
    },
    PlatformMeta {
        id: "mediaccc",
        name: "media.ccc.de",
        live_streams: false,
        channel_tabs: &["videos"],
    },
    PlatformMeta {
        id: "peertube",
        name: "PeerTube",
        live_streams: true,
        channel_tabs: &["videos", "playlists"],
    },
];

/// `getPlatformMetadata` without the throw: unknown ids stay unknown.
pub fn platform_meta(id: &str) -> Option<&'static PlatformMeta> {
    PLATFORMS.iter().find(|platform| platform.id == id)
}

/// Display name for a platform id, the id itself when unknown, so a
/// document from a newer build still names its source.
pub fn platform_name(id: &str) -> &str {
    platform_meta(id).map_or(id, |platform| platform.name)
}

// ---------------------------------------------------------------- models

fn text(doc: &Value, key: &str) -> String {
    doc.get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or_default()
        .to_owned()
}

/// Bidi and invisible format characters that can disguise the
/// text around them wherever untrusted text is shown.
fn is_hidden_format(c: char) -> bool {
    matches!(
        c,
        '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'
            | '\u{feff}'
    )
}

/// Untrusted display text, bounded, as `clean_post_text` in
/// `extra`: control and bidi-override characters drop (a U+202E
/// in a title or author name can disguise the text around it),
/// newlines and tabs survive for descriptions, and the length
/// caps at `max` chars so one hostile document cannot mount a
/// huge text node.
fn clean_display(value: &str, max: usize) -> String {
    value
        .chars()
        .filter(|c| (!c.is_control() || matches!(c, '\n' | '\t')) && !is_hidden_format(*c))
        .take(max)
        .collect()
}

/// One line of shell-supplied text (an account name, a sign-in
/// code or address): cleaned and capped like display text, with
/// the line breaks `clean_display` keeps for descriptions gone.
fn clean_shell_line(value: &str, max: usize) -> String {
    clean_display(value.trim(), max).replace(['\n', '\t'], "")
}

/// Longest platform id a document may name; the known ids are
/// a dozen characters, and a longer one is not a platform.
const MAX_PLATFORM_ID_CHARS: usize = 64;

/// Longest item/channel/playlist/category id a document may
/// carry (a PeerTube handle with its host is the longest real
/// shape). Over it the id is dropped whole, never truncated
/// into a different channel's id, so no giant id reaches a
/// hash route, a seen key, or a follow list.
const MAX_EXTERNAL_ID_CHARS: usize = 512;

fn capped_id(value: String, max: usize) -> String {
    if value.chars().take(max + 1).count() > max {
        String::new()
    } else {
        value
    }
}

fn id_text(doc: &Value, key: &str) -> String {
    capped_id(text(doc, key), MAX_EXTERNAL_ID_CHARS)
}

fn platform_text(doc: &Value) -> String {
    capped_id(text(doc, "platform"), MAX_PLATFORM_ID_CHARS)
}

/// One display field of a platform document: trimmed, cleaned
/// and capped like the text the other screens render.
fn display_text(doc: &Value, key: &str, max: usize) -> String {
    clean_display(&text(doc, key), max)
}

/// `count` in `src/platforms/normalize.js`: a finite, non-negative
/// number, nothing else.
fn count(doc: &Value, key: &str) -> Option<i64> {
    doc.get(key)
        .and_then(Value::as_f64)
        // Past the JS safe-integer range the value is not a count
        // this build can name; casting it would saturate to
        // `i64::MAX` and render as a real duration or date.
        .filter(|value| value.is_finite() && (0.0..=9_007_199_254_740_991.0).contains(value))
        .map(|value| value as i64)
}

/// `httpsUrl` in `src/platforms/normalize.js`, reduced to what the
/// screens need: an https address without credentials, else empty.
fn https_url(value: &str) -> String {
    opentubex_core::platform_normalize::https_url(Some(value))
}

/// A video, track, clip or live stream (`PlatformItem`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ExternalItem {
    pub platform: String,
    pub id: String,
    /// The page playback opens; empty means nothing to play.
    pub url: String,
    pub title: String,
    pub author: String,
    pub channel_id: String,
    pub thumbnail: String,
    /// Milliseconds since 1970.
    pub published: Option<i64>,
    /// Seconds.
    pub duration: Option<i64>,
    pub view_count: Option<i64>,
    pub is_live: bool,
    pub category: String,
    pub category_id: String,
}

impl ExternalItem {
    pub fn from_value(doc: &Value) -> Self {
        let platform = platform_text(doc);
        let url = https_url(&text(doc, "url"));
        // A live Twitch item is its channel page (or the embed
        // player naming that channel); a VOD or clip names its
        // own page instead. Documents that round-tripped through
        // a video row carry `liveNow`, and some carry no flag at
        // all, so the address itself still names the stream.
        // No account is involved: the stream page and its chat
        // read signed out.
        // An explicit flag wins, including `false` from a
        // round-tripped document; the address only names the
        // stream when no flag is present at all.
        // First present flag wins: the platform's `isLive`
        // ahead of a stale round-tripped `liveNow`.
        let flagged = ["isLive", "liveNow"]
            .iter()
            .find_map(|key| doc.get(key).and_then(Value::as_bool));
        let is_live =
            flagged.unwrap_or_else(|| platform == "twitch" && twitch_live_login(&url).is_some());
        Self {
            platform,
            id: id_text(doc, "id"),
            url,
            title: display_text(doc, "title", 500),
            author: display_text(doc, "author", 500),
            channel_id: id_text(doc, "channelId"),
            thumbnail: https_url(&text(doc, "thumbnail")),
            published: count(doc, "published"),
            duration: count(doc, "duration"),
            view_count: count(doc, "viewCount"),
            is_live,
            category: display_text(doc, "category", 500),
            category_id: id_text(doc, "categoryId"),
        }
    }

    /// Hash route that plays this item, or `None` without a URL.
    pub fn play_href(&self) -> Option<String> {
        external_media_href(&self.url)
    }
}

/// A channel on an external platform (`PlatformChannel`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ExternalChannel {
    pub platform: String,
    pub id: String,
    pub name: String,
    pub url: String,
    pub avatar: String,
    pub description: String,
    pub follower_count: Option<i64>,
}

impl ExternalChannel {
    pub fn from_value(doc: &Value) -> Self {
        Self {
            platform: platform_text(doc),
            id: id_text(doc, "id"),
            name: display_text(doc, "name", 500),
            url: https_url(&text(doc, "url")),
            avatar: https_url(&text(doc, "avatar")),
            description: display_text(doc, "description", 5000),
            follower_count: count(doc, "followerCount"),
        }
    }
}

/// A playlist on an external platform (`PlatformPlaylist`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ExternalPlaylist {
    pub platform: String,
    pub id: String,
    pub url: String,
    pub title: String,
    pub author: String,
    pub channel_id: String,
    pub thumbnail: String,
    pub item_count: Option<i64>,
}

impl ExternalPlaylist {
    pub fn from_value(doc: &Value) -> Self {
        Self {
            platform: platform_text(doc),
            id: id_text(doc, "id"),
            url: https_url(&text(doc, "url")),
            title: display_text(doc, "title", 500),
            author: display_text(doc, "author", 500),
            channel_id: id_text(doc, "channelId"),
            thumbnail: https_url(&text(doc, "thumbnail")),
            item_count: count(doc, "itemCount"),
        }
    }
}

/// A game or topic live streams belong to (`PlatformCategory`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ExternalCategory {
    pub platform: String,
    pub id: String,
    pub name: String,
    pub url: String,
    pub thumbnail: String,
    pub viewer_count: Option<i64>,
    pub description: String,
}

impl ExternalCategory {
    pub fn from_value(doc: &Value) -> Self {
        Self {
            platform: platform_text(doc),
            id: id_text(doc, "id"),
            name: display_text(doc, "name", 500),
            url: https_url(&text(doc, "url")),
            thumbnail: https_url(&text(doc, "thumbnail")),
            viewer_count: count(doc, "viewerCount"),
            description: display_text(doc, "description", 5000),
        }
    }
}

/// Most entries one external list document may mount, the feed
/// cap: a fetch body is byte-capped, but millions of empty
/// objects still fit it, and each would mount a card.
const MAX_EXTERNAL_LIST: usize = 10_000;

pub fn items_from_value(doc: &Value) -> Vec<ExternalItem> {
    doc.as_array()
        .map(|items| {
            items
                .iter()
                .take(MAX_EXTERNAL_LIST)
                .map(ExternalItem::from_value)
                .collect()
        })
        .unwrap_or_default()
}

pub fn categories_from_value(doc: &Value) -> Vec<ExternalCategory> {
    doc.as_array()
        .map(|items| {
            items
                .iter()
                .take(MAX_EXTERNAL_LIST)
                .map(ExternalCategory::from_value)
                .collect()
        })
        .unwrap_or_default()
}

pub fn channels_from_value(doc: &Value) -> Vec<ExternalChannel> {
    doc.as_array()
        .map(|items| {
            items
                .iter()
                .take(MAX_EXTERNAL_LIST)
                .map(ExternalChannel::from_value)
                .collect()
        })
        .unwrap_or_default()
}

pub fn playlists_from_value(doc: &Value) -> Vec<ExternalPlaylist> {
    doc.as_array()
        .map(|items| {
            items
                .iter()
                .take(MAX_EXTERNAL_LIST)
                .map(ExternalPlaylist::from_value)
                .collect()
        })
        .unwrap_or_default()
}

// ---------------------------------------------------------------- hrefs

/// Percent-encode one query value; everything outside the unreserved
/// set goes, so a URL survives as a single `url=` value.
fn encode_query(value: &str) -> String {
    let mut encoded = String::with_capacity(value.len());
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                encoded.push(byte as char)
            }
            _ => encoded.push_str(&format!("%{byte:02X}")),
        }
    }
    encoded
}

/// `#/external-media?url=...`, the route `ExternalMedia.vue` plays.
/// Only an http(s) page without credentials becomes a route: the
/// model fields are public, and a `javascript:` address or one
/// carrying a password must not ride into the hash route (and
/// from there into history) unchecked, as in `video_card`.
pub fn external_media_href(url: &str) -> Option<String> {
    let url = url.trim();
    let rest = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))?;
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    if url.len() > 8192
        || authority.is_empty()
        || authority.contains(['@', '\\'])
        || url.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        return None;
    }
    Some(format!("#/external-media?url={}", encode_query(url)))
}

fn external_id_href(route: &str, platform: &str, id: &str) -> Option<String> {
    let (platform, id) = (platform.trim(), id.trim());
    // The model fields are public, so the route re-checks the
    // caps the parsers apply instead of encoding a giant id
    // into the hash (and from there into history).
    let fits = platform.chars().take(MAX_PLATFORM_ID_CHARS + 1).count() <= MAX_PLATFORM_ID_CHARS
        && id.chars().take(MAX_EXTERNAL_ID_CHARS + 1).count() <= MAX_EXTERNAL_ID_CHARS;
    (fits && !platform.is_empty() && !id.is_empty()).then(|| {
        format!(
            "#/{route}?platform={}&id={}",
            encode_query(platform),
            encode_query(id)
        )
    })
}

/// `#/external-channel?platform=...&id=...` (`getPlatformChannelRoute`).
pub fn external_channel_href(platform: &str, id: &str) -> Option<String> {
    external_id_href("external-channel", platform, id)
}

/// `#/external-playlist?platform=...&id=...` (`getPlatformPlaylistRoute`).
pub fn external_playlist_href(platform: &str, id: &str) -> Option<String> {
    external_id_href("external-playlist", platform, id)
}

/// `#/external-category?platform=...&id=...` (`getPlatformCategoryRoute`).
pub fn external_category_href(platform: &str, id: &str) -> Option<String> {
    external_id_href("external-category", platform, id)
}

// ---------------------------------------------------------------- media.ccc.de

const MEDIACCC_API: &str = "https://api.media.ccc.de/public";

/// The document the shell fetches for one conference (channel).
pub fn mediaccc_conference_url(acronym: &str) -> Option<String> {
    is_mediaccc_acronym(acronym)
        .then(|| format!("{MEDIACCC_API}/conferences/{}", encode_query(acronym)))
}

/// `ACRONYM_PATTERN` in mediaccc.js: word characters, dots, spaces
/// and dashes, 1 to 100 long, never dots only.
fn is_mediaccc_acronym(value: &str) -> bool {
    let len = value.chars().count();
    (1..=100).contains(&len)
        && !value.chars().all(|c| c == '.')
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | ' ' | '-'))
}

/// Only talk pages on the site qualify; playback opens this page.
fn mediaccc_talk_url(value: &str) -> String {
    let url = https_url(value);
    let Some(rest) = url.strip_prefix("https://") else {
        return String::new();
    };
    let (authority, path) = match rest.split_once('/') {
        Some((authority, path)) => (authority, path),
        None => return String::new(),
    };
    if matches!(authority, "media.ccc.de" | "www.media.ccc.de") && path.starts_with("v/") {
        url
    } else {
        String::new()
    }
}

/// The embed player a media.ccc.de talk page names for itself:
/// voctoweb serves its iframe player at `/v/<slug>/oembed` (the
/// address its own embed code frames; verified live 24 Dec 2026,
/// no framing denial header). A talk page, its trailing-slash
/// form and the embed address itself all resolve to it; a
/// conference page, another host, plain http, credentials, a port
/// or a slug outside the characters voctoweb mints resolve to
/// `None`, never a framed address the page merely mentioned.
/// The route timestamp is not carried: voctoweb's embed start
/// parameter is unverified, so playback starts at the beginning
/// instead of guessing one.
pub fn mediaccc_embed_url(url: &str) -> Option<String> {
    if !url
        .trim()
        .get(..8)
        .is_some_and(|scheme| scheme.eq_ignore_ascii_case("https://"))
    {
        return None;
    }
    let page = site_page(url, false, |host| {
        matches!(host, "media.ccc.de" | "www.media.ccc.de")
    })?;
    let segments: Vec<&str> = page
        .pathname
        .split('/')
        .filter(|part| !part.is_empty())
        .collect();
    let slug = match segments.as_slice() {
        ["v", slug] | ["v", slug, "oembed"] => *slug,
        _ => return None,
    };
    let slug_ok = slug.len() <= 200
        && !matches!(slug, "." | "..")
        && slug
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~'));
    slug_ok.then(|| format!("https://media.ccc.de/v/{slug}/oembed"))
}

/// The acronym at the end of a conference's API URL.
pub fn mediaccc_conference_acronym(value: &str) -> String {
    let prefix = format!("{MEDIACCC_API}/conferences/");
    let Some(rest) = https_url(value).strip_prefix(&prefix).map(str::to_owned) else {
        return String::new();
    };
    let decoded = percent_decode(&rest);
    if is_mediaccc_acronym(&decoded) {
        decoded
    } else {
        String::new()
    }
}

fn percent_decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        let hex = |at: usize| (bytes.get(at).copied().unwrap_or(0) as char).to_digit(16);
        if bytes[index] == b'%' {
            if let (Some(high), Some(low)) = (hex(index + 1), hex(index + 2)) {
                decoded.push((high * 16 + low) as u8);
                index += 3;
                continue;
            }
        }
        decoded.push(bytes[index]);
        index += 1;
    }
    String::from_utf8_lossy(&decoded).into_owned()
}

/// `dateTimestamp` for the ISO dates the API returns
/// (`2024-12-27`, `2024-12-27T10:00:00.000+01:00`): milliseconds
/// since 1970, `None` for anything else.
fn iso_timestamp_ms(value: &str) -> Option<i64> {
    opentubex_core::platform_normalize::date_timestamp(Some(value))
}

/// `getConference` in mediaccc.js over an already-fetched document:
/// the conference as a channel and its talks newest first. `None`
/// when the document is not a conference.
pub fn mediaccc_conference_from_value(doc: &Value) -> Option<(ExternalChannel, Vec<ExternalItem>)> {
    let acronym = text(doc, "acronym");
    if !is_mediaccc_acronym(&acronym) {
        return None;
    }
    let channel = ExternalChannel {
        platform: "mediaccc".to_owned(),
        name: {
            let title = display_text(doc, "title", 500);
            if title.is_empty() {
                acronym.clone()
            } else {
                title
            }
        },
        url: format!("https://media.ccc.de/c/{}", encode_query(&acronym)),
        avatar: https_url(&text(doc, "logo_url")),
        description: display_text(doc, "description", 5000),
        id: acronym,
        follower_count: None,
    };
    let mut items: Vec<ExternalItem> = doc
        .get("events")
        .and_then(Value::as_array)
        .map(|events| {
            events
                .iter()
                .take(MAX_EXTERNAL_LIST)
                .filter_map(|event| mediaccc_event(event, &channel))
                .collect()
        })
        .unwrap_or_default();
    // `Reverse(Option)` keeps undated talks last, even behind a
    // talk dated just before the epoch by its UTC offset.
    items.sort_by_key(|item| std::cmp::Reverse(item.published));
    Some((channel, items))
}

/// `parseEvent` in mediaccc.js for a talk its conference lists.
fn mediaccc_event(event: &Value, channel: &ExternalChannel) -> Option<ExternalItem> {
    let guid = capped_id(text(event, "guid"), MAX_EXTERNAL_ID_CHARS);
    let url = mediaccc_talk_url(&text(event, "frontend_link"));
    if guid.is_empty() || url.is_empty() {
        return None;
    }
    let author = if channel.name.is_empty() {
        display_text(event, "conference_title", 500)
    } else {
        channel.name.clone()
    };
    let title = display_text(event, "title", 500);
    Some(ExternalItem {
        platform: "mediaccc".to_owned(),
        id: guid,
        url,
        title: if title.is_empty() {
            author.clone()
        } else {
            title
        },
        author,
        channel_id: channel.id.clone(),
        thumbnail: {
            let thumb = https_url(&text(event, "thumb_url"));
            if thumb.is_empty() {
                https_url(&text(event, "poster_url"))
            } else {
                thumb
            }
        },
        published: iso_timestamp_ms(&text(event, "release_date"))
            .or_else(|| iso_timestamp_ms(&text(event, "date"))),
        duration: count(event, "length")
            .filter(|value| *value > 0)
            .or_else(|| count(event, "duration")),
        view_count: count(event, "view_count"),
        is_live: false,
        category: String::new(),
        category_id: String::new(),
    })
}

// ---------------------------------------------------------------- routes and keys

use opentubex_core::find_platform_by_host as core_routes;

/// The domains a platform's site lives on (`domains` in routes.js);
/// PeerTube has none, any instance host can serve it.
pub fn platform_domains(id: &str) -> &'static [&'static str] {
    core_routes::find_platform_metadata(id).map_or(&[], |meta| meta.domains)
}

/// The Font Awesome icon of a platform (`PLATFORM_ICONS` in routes.js).
pub fn platform_icon(id: &str) -> Option<[&'static str; 2]> {
    core_routes::PLATFORM_ICONS
        .iter()
        .find(|(platform, _)| *platform == id)
        .map(|(_, icon)| *icon)
}

/// Whether an id names a known platform (`isKnownPlatform`).
pub fn is_known_platform(id: &str) -> bool {
    core_routes::is_known_platform(Some(id))
}

/// The platform whose domains a host belongs to, such as
/// `www.twitch.tv` (`findPlatformByHost`); the host is lowercased
/// here, where the JavaScript caller does it.
pub fn platform_by_host(hostname: &str) -> Option<&'static PlatformMeta> {
    core_routes::find_platform_by_host(&hostname.to_ascii_lowercase())
        .and_then(|meta| platform_meta(meta.id))
}

/// Identifies a followed channel across platforms
/// (`getPlatformChannelKey`).
pub fn platform_channel_key(platform: &str, id: &str) -> String {
    core_routes::platform_channel_key(platform, id)
}

/// Identifies an item for its seen mark (`getPlatformItemKey`).
pub fn platform_item_key(platform: &str, channel_id: &str, id: &str) -> String {
    core_routes::platform_item_key(platform, channel_id, id)
}

// ---------------------------------------------------------------- channel URLs

/// One page address split the way `siteUrl` in
/// `src/platforms/normalize.js` reads it: http(s), no port, no
/// credentials, a host the caller accepts. The path stays
/// percent-encoded, as a URL parser leaves it.
struct SitePage {
    host: String,
    pathname: String,
    query: String,
    hash: String,
}

fn site_page(input: &str, bare_host: bool, accept_host: impl Fn(&str) -> bool) -> Option<SitePage> {
    let value = input.trim();
    let has_scheme = value.split_once("://").is_some_and(|(scheme, _)| {
        scheme
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic())
            && scheme
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '.' | '-'))
    });
    let url = if bare_host && !has_scheme {
        format!("https://{value}")
    } else {
        value.to_owned()
    };
    let (scheme, rest) = url.split_once("://")?;
    if !scheme.eq_ignore_ascii_case("https") && !scheme.eq_ignore_ascii_case("http") {
        return None;
    }
    let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (authority, tail) = rest.split_at(authority_end);
    if authority.is_empty() || authority.contains('@') || authority.contains(':') {
        return None;
    }
    let host = authority.to_ascii_lowercase();
    if !accept_host(&host) {
        return None;
    }
    let (before_hash, hash) = match tail.split_once('#') {
        Some((before, hash)) => (before, format!("#{hash}")),
        None => (tail, String::new()),
    };
    let (pathname, query) = match before_hash.split_once('?') {
        Some((path, query)) => (path, query.to_owned()),
        None => (before_hash, String::new()),
    };
    Some(SitePage {
        host,
        pathname: if pathname.is_empty() {
            "/".to_owned()
        } else {
            pathname.to_owned()
        },
        query,
        hash,
    })
}

/// `decodeURIComponent`: a stray `%` or invalid UTF-8 fails the
/// whole segment, where [`percent_decode`] above is lenient.
fn percent_decode_strict(value: &str) -> Option<String> {
    let bytes = value.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' {
            let hex = |at: usize| (bytes.get(at).copied()? as char).to_digit(16);
            decoded.push((hex(index + 1)? * 16 + hex(index + 2)?) as u8);
            index += 3;
        } else {
            decoded.push(bytes[index]);
            index += 1;
        }
    }
    String::from_utf8(decoded).ok()
}

/// Odysee's `parseChannelUrl`: a bare `@Name[:prefix]` reference, a
/// `lbry://` one, or the one-segment channel page. Video pages have
/// a second segment and are not channels.
fn odysee_channel_id(input: &str) -> Option<String> {
    use opentubex_core::odysee;
    let value = input.trim();
    let lower = value.to_ascii_lowercase();
    if lower.starts_with('@') || lower.starts_with("lbry://@") {
        return odysee::parse_reference_input(value);
    }
    let page = site_page(value, false, |host| odysee::WEB_HOSTS.contains(&host))?;
    // pathname.replace(/\/$/, '').split('/').slice(1)
    let path = page.pathname.strip_suffix('/').unwrap_or(&page.pathname);
    let segments: Vec<&str> = path.split('/').skip(1).collect();
    if segments.len() != 1 {
        return None;
    }
    let segment = percent_decode_strict(segments[0])?;
    // `@Name#prefix` arrives with the prefix as the fragment.
    odysee::parse_channel_reference(&odysee::segment_with_fragment(&segment, &page.hash))
}

/// Hosts that are not PeerTube instances: YouTube's and every other
/// platform's domains (`OTHER_PLATFORM_HOSTS` in peertube.js).
fn other_platform_hosts() -> Vec<&'static str> {
    let mut hosts = vec!["youtube.com", "youtu.be"];
    for meta in core_routes::PLATFORM_METADATA {
        hosts.extend_from_slice(meta.domains);
    }
    hosts
}

/// A page on a PeerTube instance: host and decoded path segments,
/// as `parsePage` in peertube.js reads them.
fn peertube_page(input: &str) -> Option<(String, Vec<String>)> {
    let others = other_platform_hosts();
    let page = site_page(input, false, |host| {
        opentubex_core::peertube::peer_tube_host(host, &others).is_some()
    })?;
    let segments = page
        .pathname
        .split('/')
        .skip(1)
        .map(percent_decode_strict)
        .collect::<Option<Vec<_>>>()?;
    Some((page.host, segments))
}

/// PeerTube's `parseChannelUrl`: `c/<handle>` or
/// `video-channels/<handle>` on any instance host; a remote handle
/// already carries its own host.
fn peertube_channel_id(input: &str) -> Option<String> {
    let (host, segments) = peertube_page(input)?;
    let refs: Vec<&str> = segments.iter().map(String::as_str).collect();
    opentubex_core::peertube::channel_id_from_segments(&host, &refs, &other_platform_hosts())
}

/// The `peertube:<host>:<id>` form yt-dlp loads a video page of any
/// instance through (`peerTubeYtDlpUrl` in peertube.js).
pub fn peertube_yt_dlp_url(url: &str) -> Option<String> {
    let (host, segments) = peertube_page(url)?;
    opentubex_core::peertube::yt_dlp_url(&host, &segments.join("/"))
}

/// The host of the PeerTube search server the user entered, as a
/// host or the address of one of its pages (`peerTubeSearchServer`).
pub fn peertube_search_server(value: &str) -> Option<String> {
    let input = value.trim();
    let candidate = if opentubex_core::peertube::has_scheme(input) {
        input.to_owned()
    } else {
        format!("https://{input}")
    };
    peertube_page(&candidate).map(|(host, _)| host)
}

/// The ID of the channel a page belongs to, for one platform: each
/// platform module's `parseChannelUrl`. Only addresses identify the
/// platform, except Odysee's bare `@Name` references; SoundCloud,
/// Dailymotion and Bilibili also take their bare hosts. Unknown
/// platforms and pages that are not a channel's answer `None`.
pub fn parse_external_channel_url(platform: &str, url: &str) -> Option<String> {
    use opentubex_core as core;
    match platform {
        "twitch" => {
            let login = core::twitch_urls::parse_twitch_channel_login(url);
            let login_is_id = login
                .as_deref()
                .is_some_and(core::twitch_urls::is_twitch_id);
            core::twitch_platform::parse_channel_url(url, login.as_deref(), login_is_id)
        }
        "soundcloud" => core::soundcloud_path::parse_channel_url(url),
        "odysee" => odysee_channel_id(url),
        "rumble" => core::rumble_parse_helpers::parse_channel_url(url),
        "dailymotion" => core::dailymotion::parse_channel_url(url),
        "bilibili" => core::bilibili::parse_channel_url(url),
        "mediaccc" => core::mediaccc::parse_channel_url(url),
        "peertube" => peertube_channel_id(url),
        _ => None,
    }
}

/// The platform and ID of the channel a web page belongs to
/// (`findPlatformChannel` in `src/platforms/index.js`), in the
/// usual order with PeerTube last. `any_host: false` skips
/// PeerTube, whose channel paths also appear on other sites, such
/// as Lemmy communities.
pub fn find_external_channel(url: &str, any_host: bool) -> Option<(&'static str, String)> {
    for platform in PLATFORMS {
        if !any_host && platform.id == "peertube" {
            continue;
        }
        if let Some(id) = parse_external_channel_url(platform.id, url) {
            return Some((platform.id, id));
        }
    }
    None
}

// ---------------------------------------------------------------- Twitch addresses

/// The login of a Twitch channel from its name or the address of
/// one of its pages (`parseTwitchChannelLogin`).
pub fn twitch_channel_login(input: &str) -> Option<String> {
    opentubex_core::twitch_urls::parse_twitch_channel_login(input)
}

/// The ID of the video a Twitch video page shows
/// (`parseTwitchVodId`).
pub fn twitch_vod_id(url: &str) -> Option<String> {
    opentubex_core::twitch_urls::parse_twitch_vod_id(url)
}

/// The continuation of a Twitch connection list (a channel tab, a
/// category tab): the last edge's cursor while `pageInfo` says a
/// next page exists, as `nextCursor` in twitch.js reads it, with
/// the cursor pattern `opentubex_core::twitch_platform` already
/// ports. A short page can still have a next page, so the edge
/// count never decides; a missing list, a `hasNextPage` that is
/// not exactly `true`, and a cursor outside the pattern are the
/// last page. The caller still has to ask for `pageInfo` and the
/// edge cursors (`PAGE_FIELDS` there) and to send the cursor back
/// as `after: $cursor`; no document here emits one yet.
pub fn twitch_connection_continuation(connection: &Value) -> Option<String> {
    let has_next_page = connection
        .get("pageInfo")
        .and_then(|page_info| page_info.get("hasNextPage"))
        .and_then(Value::as_bool)
        == Some(true);
    let last_cursor = connection
        .get("edges")
        .and_then(Value::as_array)
        .and_then(|edges| edges.last())
        .and_then(|edge| edge.get("cursor"))
        .and_then(Value::as_str);
    opentubex_core::twitch_platform::next_cursor(has_next_page, last_cursor).map(str::to_owned)
}

/// The continuation of a Twitch search section (`searchFor`'s
/// `videos`/`channels`/`games`): its cursor while the page came
/// back full, since the cursor keeps coming at the end, as
/// `search` in twitch.js reads it through the core port. The
/// source keeps any string cursor there, but the next search
/// refuses one outside the cursor pattern, so an empty or foreign
/// cursor is the last page here instead of a dead continuation.
/// A section without an items list is likewise no continuation;
/// naming that failure stays with the caller, as in the source.
pub fn twitch_search_continuation(section: &Value) -> Option<String> {
    let item_count = section
        .get("items")
        .and_then(Value::as_array)
        .map_or(0, Vec::len);
    let cursor = section
        .get("cursor")
        .and_then(Value::as_str)
        .filter(|cursor| opentubex_core::twitch_platform::is_valid_cursor(cursor));
    opentubex_core::twitch_platform::search_continuation(cursor, item_count).map(str::to_owned)
}

/// Which chat a Twitch page has: a video's replay, or a live
/// channel's (`getTwitchChatTarget`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TwitchChatTarget {
    Replay(String),
    Live(String),
}

pub fn twitch_chat_target(url: &str, is_live: bool) -> Option<TwitchChatTarget> {
    use opentubex_core::twitch_urls::TwitchChatTarget as Core;
    match opentubex_core::twitch_urls::get_twitch_chat_target(url, is_live)? {
        Core::Replay(id) => Some(TwitchChatTarget::Replay(id)),
        Core::Live(login) => Some(TwitchChatTarget::Live(login)),
    }
}

/// The login whose live stream an address plays: a channel page
/// (`twitch.tv/<login>`) or the embed player naming the channel
/// (`player.twitch.tv/?channel=<login>`). A VOD, a clip, and the
/// directory name no live login.
pub fn twitch_live_login(url: &str) -> Option<String> {
    match twitch_chat_target(url, true) {
        Some(TwitchChatTarget::Live(login)) => Some(login),
        _ => match parse_twitch_embed_url(url) {
            Some(TwitchEmbed::Channel(login)) => Some(login),
            _ => None,
        },
    }
}

/// What a Twitch embed or clip address names: the embedded player
/// (`player.twitch.tv/?channel=`, `?video=`), a clip page
/// (`clips.twitch.tv/<slug>` or `twitch.tv/<login>/clip/<slug>`).
/// The shapes are the ones `src/twitchUrls.js` and
/// `src/main/ytDlpCreatorAvatar.js` read; building an embed address
/// needs a `parent` the repository never builds, so only parsing
/// lives here.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TwitchEmbed {
    Channel(String),
    Video(String),
    Clip { slug: String, login: Option<String> },
}

pub fn parse_twitch_embed_url(url: &str) -> Option<TwitchEmbed> {
    use opentubex_core::twitch_urls as urls;
    let page = site_page(url, false, |host| {
        urls::TWITCH_HOSTS.contains(&host) || urls::TWITCH_EMBED_HOSTS.contains(&host)
    })?;
    let segments: Vec<&str> = page
        .pathname
        .split('/')
        .filter(|part| !part.is_empty())
        .collect();
    let is_slug = |value: &str| {
        (1..=100).contains(&value.len())
            && value
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
    };
    match page.host.as_str() {
        "player.twitch.tv" => {
            let param = |name: &str| {
                page.query.split('&').find_map(|pair| {
                    let (key, value) = pair.split_once('=')?;
                    (key == name)
                        .then(|| percent_decode_strict(value))
                        .flatten()
                })
            };
            if let Some(channel) = param("channel") {
                return urls::is_twitch_login(&channel)
                    .then(|| TwitchEmbed::Channel(channel.to_ascii_lowercase()));
            }
            param("video")
                .filter(|video| urls::is_twitch_id(video))
                .map(TwitchEmbed::Video)
        }
        "clips.twitch.tv" => match segments.as_slice() {
            [slug] if is_slug(slug) => Some(TwitchEmbed::Clip {
                slug: (*slug).to_owned(),
                login: None,
            }),
            _ => None,
        },
        _ => match segments.as_slice() {
            [login, "clip", slug] if urls::is_twitch_login(login) && is_slug(slug) => {
                Some(TwitchEmbed::Clip {
                    slug: (*slug).to_owned(),
                    login: Some(login.to_ascii_lowercase()),
                })
            }
            _ => None,
        },
    }
}

// ---------------------------------------------------------------- Twitch chat

/// One chat message as `parseTwitchIrcMessage` in
/// `src/renderer/views/ExternalMedia/twitchChat.js` reads it from
/// its IRC line. Optional fields stay `None` where the JavaScript
/// leaves the key out.
#[derive(Clone, Debug, PartialEq)]
pub struct TwitchChatMessage {
    pub id: String,
    pub login: String,
    pub name: String,
    pub text: String,
    pub action: bool,
    pub reply: Option<opentubex_core::external_media_twitch_chat::ChatReply>,
    pub color: String,
    pub timestamp: i64,
    pub emotes: Vec<opentubex_core::twitch_emotes::TwitchEmoteRange>,
    pub badges: Vec<String>,
    pub subscriber_months: Option<u64>,
    pub source_room_id: Option<String>,
    pub source_id: Option<String>,
    pub first: bool,
    pub highlighted: bool,
    pub gigantified: bool,
    pub reward_id: Option<String>,
    pub bits: u64,
}

/// Parses one tagged IRC `PRIVMSG` line; anything else, `PING`
/// included, answers `None`. `now_ms` stands in for `Date.now()`
/// when the line carries no timestamp.
pub fn parse_twitch_chat_message(line: &str, now_ms: i64) -> Option<TwitchChatMessage> {
    use opentubex_core::external_media_twitch_chat as chat;
    // One IRC line, tags included, is a few KiB from Twitch; a
    // frame-sized line is not a message, and parsing it would
    // copy it into every field below.
    if line.len() > TWITCH_CHAT_MAX_LINE_BYTES {
        return None;
    }
    let (tags, login, text, action) = chat::parse_irc_message(line)?;
    let cap = |value: String, max: usize| value.chars().take(max).collect::<String>();
    let text = clean_display(&text, 2000);
    let login = cap(login, 64);
    let tag = |key: &str| chat::tag_value(&tags, key);
    let name = {
        let display = chat::unescape_tag(tag("display-name"));
        if display.is_empty() {
            login.clone()
        } else {
            display
        }
    };
    let (source_room_id, foreign) = chat::is_foreign(&tags);
    let badge_info = if foreign {
        tag("source-badge-info")
    } else {
        tag("badge-info")
    };
    let color = tag("color").unwrap_or_default();
    Some(TwitchChatMessage {
        id: cap(chat::sender_id(&tags, &name, &text), 512),
        login,
        name: clean_display(&name, 200),
        text,
        action,
        reply: chat::parse_reply(&tags).map(|mut reply| {
            reply.id = cap(reply.id, 512);
            reply.login = cap(reply.login, 64);
            reply.name = clean_display(&reply.name, 200);
            reply.text = clean_display(&reply.text, 2000);
            reply.thread_id = cap(reply.thread_id, 512);
            reply
        }),
        color: if chat::is_chat_color(color) {
            color.to_owned()
        } else {
            String::new()
        },
        // A stamp outside the calendar stats accept (before the
        // epoch, past 2200) is a broken tag, not a date.
        timestamp: chat::sender_timestamp(&tags, now_ms).clamp(0, 7_258_118_400_000),
        emotes: opentubex_core::twitch_emotes::parse_twitch_emotes_tag(tag("emotes"))
            .into_iter()
            .take(100)
            .collect(),
        badges: opentubex_core::twitch_badges::parse_twitch_badges_tag(if foreign {
            tag("source-badges")
        } else {
            tag("badges")
        })
        .into_iter()
        .take(20)
        .map(|badge| cap(badge, 128))
        .collect(),
        subscriber_months: badge_info.and_then(chat::subscriber_months),
        source_id: foreign
            .then(|| tag("source-id").filter(|id| !id.is_empty()))
            .flatten()
            .map(|id| cap(id.to_owned(), 512)),
        source_room_id,
        first: tag("first-msg") == Some("1"),
        highlighted: tag("msg-id") == Some("highlighted-message"),
        gigantified: tag("msg-id") == Some("gigantified-emote-message"),
        reward_id: chat::parse_reward_id(&tags).map(|id| cap(id, 512)),
        bits: chat::parse_bits(&tags),
    })
}

// ---------------------------------------------------------------- Twitch rewards

/// One reward channel points can buy (`TwitchReward` in
/// `src/twitchAccount.js`): a channel's own (`custom`) or one of
/// Twitch's automatic ones, whose id is its type.
#[derive(Clone, Debug, PartialEq)]
pub struct TwitchReward {
    pub kind: String,
    pub id: String,
    pub title: String,
    pub prompt: String,
    pub cost: i64,
    pub needs_text: bool,
    pub needs_emote: bool,
    pub image: Option<String>,
    pub color: Option<String>,
    pub paused: bool,
    pub sold_out: bool,
    pub cooldown_until: Option<i64>,
    pub sub_only: bool,
}

/// An emote a reward can unlock, with its modifications.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TwitchUnlockableEmote {
    pub id: String,
    pub name: String,
    pub modifications: Vec<(String, String, String)>,
}

/// The account's channel points on a channel and what they buy
/// (`TwitchChannelRewards`).
#[derive(Clone, Debug, PartialEq)]
pub struct TwitchChannelRewards {
    pub channel_id: String,
    pub balance: i64,
    pub points_name: String,
    pub points_image: Option<String>,
    pub rewards: Vec<TwitchReward>,
    pub emotes: Vec<TwitchUnlockableEmote>,
}

fn reward_image(image: Option<&Value>) -> Option<String> {
    let image = image?;
    ["url2x", "url"].iter().find_map(|key| {
        let url = https_url(image.get(key).and_then(Value::as_str)?);
        (!url.is_empty()).then_some(url)
    })
}

fn positive_integer(value: Option<&Value>) -> Option<i64> {
    value.and_then(Value::as_i64).filter(|value| *value > 0)
}

fn reward_color(value: Option<&Value>) -> Option<String> {
    let color = value.and_then(Value::as_str)?;
    (color.len() == 7
        && color.starts_with('#')
        && color[1..].bytes().all(|byte| byte.is_ascii_hexdigit()))
    .then(|| color.to_owned())
}

fn emote_choice(emote: Option<&Value>) -> Option<(String, String)> {
    let id = emote
        .and_then(|emote| emote.get("id"))
        .and_then(Value::as_str)?;
    let name = emote
        .and_then(|emote| emote.get("token"))
        .and_then(Value::as_str)?;
    let id_ok = (1..=80).contains(&id.len())
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'));
    let name_ok = (1..=100).contains(&name.chars().count())
        && !name
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || c == '\\' || is_hidden_format(c));
    (id_ok && name_ok).then(|| (id.to_owned(), name.to_owned()))
}

/// `parseUnlockableEmotes`: unlockable variants, first of each id,
/// with the modifications that name a modifier.
fn unlockable_emotes(variants: Option<&Value>) -> Vec<TwitchUnlockableEmote> {
    let mut emotes: Vec<TwitchUnlockableEmote> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for variant in variants.and_then(Value::as_array).into_iter().flatten() {
        if emotes.len() >= 500 {
            break;
        }
        if variant.get("isUnlockable").and_then(Value::as_bool) != Some(true) {
            continue;
        }
        let Some((id, name)) = emote_choice(variant.get("emote")) else {
            continue;
        };
        if !seen.insert(id.clone()) {
            continue;
        }
        let modifications = variant
            .get("modifications")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .take(100)
            .filter_map(|modification| {
                let (id, name) = emote_choice(modification.get("emote"))?;
                let modifier = modification
                    .get("modifier")
                    .and_then(|modifier| modifier.get("id"))
                    .and_then(Value::as_str)?;
                let modifier_ok = (1..=40).contains(&modifier.len())
                    && modifier
                        .bytes()
                        .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_');
                modifier_ok.then(|| (id, name, modifier.to_owned()))
            })
            .collect();
        emotes.push(TwitchUnlockableEmote {
            id,
            name,
            modifications,
        });
    }
    emotes
}

/// Twitch's automatic rewards and the mutation that redeems each
/// (`AUTOMATIC_REWARD_MUTATIONS`); others, such as gigantified
/// emotes, cost Bits and are not channel-points rewards.
const AUTOMATIC_REWARD_MUTATIONS: &[(&str, &str)] = &[
    ("SEND_HIGHLIGHTED_MESSAGE", "sendHighlightedChatMessage"),
    (
        "SINGLE_MESSAGE_BYPASS_SUB_MODE",
        "sendChatMessageThroughSubscriberMode",
    ),
    ("RANDOM_SUB_EMOTE_UNLOCK", "unlockRandomSubscriberEmote"),
    ("CHOSEN_SUB_EMOTE_UNLOCK", "unlockChosenSubscriberEmote"),
    (
        "CHOSEN_MODIFIED_SUB_EMOTE_UNLOCK",
        "unlockChosenModifiedSubscriberEmote",
    ),
];

/// The rewards half of `fetchTwitchChannelRewards` over an
/// already-fetched document: `None` when the channel has no
/// channel points. Rewards sort by cost, cheapest first.
pub fn twitch_channel_rewards_from_value(doc: &Value) -> Option<TwitchChannelRewards> {
    let user = doc.get("data")?.get("user")?;
    let settings = user.get("channel")?.get("communityPointsSettings")?;
    let channel_id = user.get("id").and_then(Value::as_str)?;
    if !opentubex_core::twitch_urls::is_twitch_id(channel_id)
        || settings.get("isEnabled").and_then(Value::as_bool) != Some(true)
    {
        return None;
    }
    let subscribed = user
        .get("self")
        .and_then(|self_| self_.get("subscriptionBenefit"))
        .is_some_and(|benefit| !benefit.is_null());
    let emotes = unlockable_emotes(settings.get("emoteVariants"));
    let flag = |reward: &Value, key: &str| reward.get(key).and_then(Value::as_bool) == Some(true);
    let mut rewards = Vec::new();
    // A repeated id (or automatic type) would render two buttons
    // spending on the same reward; first wins, as with emotes.
    let mut seen_rewards = std::collections::HashSet::new();
    for reward in settings
        .get("customRewards")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let Some(cost) = positive_integer(reward.get("cost")) else {
            continue;
        };
        let (Some(id), Some(title)) = (
            reward.get("id").and_then(Value::as_str),
            reward.get("title").and_then(Value::as_str),
        ) else {
            continue;
        };
        if rewards.len() >= 500
            || !flag(reward, "isEnabled")
            || reward.get("pricingType").and_then(Value::as_str) != Some("POINTS")
            || !seen_rewards.insert(format!("custom\u{1}{id}"))
        {
            continue;
        }
        rewards.push(TwitchReward {
            kind: "custom".to_owned(),
            id: id.to_owned(),
            title: clean_display(title, 500),
            prompt: clean_display(
                reward
                    .get("prompt")
                    .and_then(Value::as_str)
                    .unwrap_or_default(),
                1000,
            ),
            cost,
            needs_text: flag(reward, "isUserInputRequired"),
            needs_emote: false,
            image: reward_image(reward.get("image"))
                .or_else(|| reward_image(reward.get("defaultImage"))),
            color: reward_color(reward.get("backgroundColor")),
            paused: flag(reward, "isPaused"),
            sold_out: reward.get("isInStock").and_then(Value::as_bool) == Some(false),
            cooldown_until: reward
                .get("cooldownExpiresAt")
                .and_then(Value::as_str)
                .and_then(iso_timestamp_ms),
            sub_only: flag(reward, "isSubOnly") && !subscribed,
        });
    }
    for reward in settings
        .get("automaticRewards")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let Some(cost) = positive_integer(reward.get("cost")) else {
            continue;
        };
        let Some(kind) = reward.get("type").and_then(Value::as_str) else {
            continue;
        };
        if rewards.len() >= 500
            || !flag(reward, "isEnabled")
            || !AUTOMATIC_REWARD_MUTATIONS
                .iter()
                .any(|(automatic, _)| *automatic == kind)
            || (subscribed && flag(reward, "isHiddenForSubs"))
        {
            continue;
        }
        // Without emotes to choose from, there is nothing to redeem.
        if kind == "CHOSEN_SUB_EMOTE_UNLOCK" && emotes.is_empty() {
            continue;
        }
        if kind == "CHOSEN_MODIFIED_SUB_EMOTE_UNLOCK"
            && !emotes.iter().any(|emote| !emote.modifications.is_empty())
        {
            continue;
        }
        if !seen_rewards.insert(kind.to_owned()) {
            continue;
        }
        rewards.push(TwitchReward {
            kind: kind.to_owned(),
            id: kind.to_owned(),
            title: String::new(),
            prompt: String::new(),
            cost,
            needs_text: matches!(
                kind,
                "SEND_HIGHLIGHTED_MESSAGE" | "SINGLE_MESSAGE_BYPASS_SUB_MODE"
            ),
            needs_emote: matches!(
                kind,
                "CHOSEN_SUB_EMOTE_UNLOCK" | "CHOSEN_MODIFIED_SUB_EMOTE_UNLOCK"
            ),
            image: reward_image(reward.get("image"))
                .or_else(|| reward_image(reward.get("defaultImage"))),
            color: reward_color(reward.get("backgroundColor")),
            paused: false,
            sold_out: false,
            cooldown_until: None,
            sub_only: false,
        });
    }
    rewards.sort_by_key(|reward| reward.cost);
    let balance = user
        .get("channel")
        .and_then(|channel| channel.get("self"))
        .and_then(|self_| self_.get("communityPoints"))
        .and_then(|points| points.get("balance"))
        .and_then(Value::as_i64)
        .filter(|balance| *balance > 0)
        .unwrap_or(0);
    Some(TwitchChannelRewards {
        channel_id: channel_id.to_owned(),
        balance,
        points_name: clean_display(
            settings
                .get("name")
                .and_then(Value::as_str)
                .map(str::trim)
                .unwrap_or_default(),
            500,
        ),
        points_image: reward_image(settings.get("image")),
        rewards,
        emotes,
    })
}

/// What redeeming a reward sends, short of the request itself: the
/// GraphQL field and its input, as `redeemTwitchReward` builds
/// them. The caller supplies the transaction ID (Twitch's website
/// sends a UUID without hyphens; it keeps a retry from spending
/// twice) and sends the mutation with the account's token.
#[derive(Clone, Debug, PartialEq)]
pub struct TwitchRedeemPlan {
    pub field: &'static str,
    pub input: Value,
}

pub fn twitch_redeem_plan(
    channel_id: &str,
    reward: &TwitchReward,
    text: &str,
    emote_id: &str,
    transaction_id: &str,
) -> Result<TwitchRedeemPlan, &'static str> {
    // The plan spends points: a malformed channel, cost, or
    // transaction id (the retry guard) must not reach the
    // mutation, whatever document the reward came from.
    if !opentubex_core::twitch_urls::is_twitch_id(channel_id)
        || reward.cost <= 0
        || transaction_id.is_empty()
        || transaction_id.len() > 128
        || !transaction_id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
    {
        return Err("Unknown reward");
    }
    let text_input = if reward.needs_text { text.trim() } else { "" };
    if reward.needs_text && text_input.is_empty() {
        return Err("The reward needs a message");
    }
    if text_input.chars().count() > 500 {
        return Err("The reward message is too long");
    }
    if reward.needs_emote && emote_id.is_empty() {
        return Err("The reward needs an emote");
    }
    if reward.needs_emote
        && !((1..=80).contains(&emote_id.len())
            && emote_id
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-')))
    {
        return Err("The reward needs an emote");
    }
    if reward.kind == "custom"
        && (reward.id.is_empty()
            || reward.id.len() > 128
            || reward
                .id
                .chars()
                .any(|c| c.is_whitespace() || c.is_control()))
    {
        return Err("Unknown reward");
    }
    if reward.kind == "custom" {
        return Ok(TwitchRedeemPlan {
            field: "redeemCommunityPointsCustomReward",
            input: serde_json::json!({
                "channelID": channel_id,
                "rewardID": reward.id,
                "cost": reward.cost,
                "title": reward.title,
                "prompt": if reward.prompt.is_empty() { Value::Null } else { Value::String(reward.prompt.clone()) },
                "textInput": if text_input.is_empty() { Value::Null } else { Value::String(text_input.to_owned()) },
                "transactionID": transaction_id,
            }),
        });
    }
    let field = AUTOMATIC_REWARD_MUTATIONS
        .iter()
        .find(|(kind, _)| *kind == reward.kind)
        .map(|(_, field)| *field)
        .ok_or("Unknown reward")?;
    let mut input = serde_json::json!({
        "channelID": channel_id,
        "cost": reward.cost,
        "transactionID": transaction_id,
    });
    if reward.needs_text {
        input["message"] = Value::String(text_input.to_owned());
    }
    if reward.needs_emote {
        input["emoteID"] = Value::String(emote_id.to_owned());
    }
    Ok(TwitchRedeemPlan { field, input })
}

// ---------------------------------------------------------------- shell fetch

/// Answer callback for one external GET, the shape the caller's
/// parallel fetch round already hands each request.
pub type ExternalFetchDone = Box<dyn FnOnce(Result<Value, String>)>;

/// Largest body one plain external GET may hand its parser: the
/// Rumble page cap (`MAX_PAGE_BYTES` in
/// `external_home_rumble`, the net crate's `MAX_HTML_BYTES`),
/// which also covers the Bilibili and SoundCloud JSON answers
/// (the shell caps those at 8 MiB). Without it a hostile or
/// broken answer is copied whole into the JSON parser or the
/// page text before any parser cap can refuse it.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
const MAX_EXTERNAL_FETCH_BYTES: usize = 16 * 1024 * 1024;

/// Whether a declared `Content-Length` already proves the body
/// over [`MAX_EXTERNAL_FETCH_BYTES`], so the fetch can refuse
/// before reading it. An absent or unreadable declaration
/// proves nothing; the read body is checked again either way,
/// since a declaration can lie and compression hides the
/// decoded size.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
fn external_fetch_declared_too_large(declared: Option<&str>) -> bool {
    declared
        .and_then(|value| value.trim().parse::<u64>().ok())
        .is_some_and(|length| length > MAX_EXTERNAL_FETCH_BYTES as u64)
}

/// One plain GET's status and body, refused whole when the body
/// is over [`MAX_EXTERNAL_FETCH_BYTES`] instead of truncated:
/// a cut JSON document or page would parse as a different,
/// silently wrong answer.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
fn external_fetch_body(status: u16, body: String) -> Result<(u16, String), String> {
    if body.len() > MAX_EXTERNAL_FETCH_BYTES {
        return Err(format!("response over {MAX_EXTERNAL_FETCH_BYTES} bytes"));
    }
    Ok((status, body))
}

/// One streamed chunk of a plain GET body, refused before it
/// is appended when it would cross [`MAX_EXTERNAL_FETCH_BYTES`],
/// so a body with no (or a lying) `Content-Length` is stopped
/// at the cap instead of materialized whole by `text()` first.
/// The buffer never grows past the cap.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
fn external_fetch_chunk(body: &mut Vec<u8>, chunk: &[u8]) -> Result<(), String> {
    if chunk.len() > MAX_EXTERNAL_FETCH_BYTES - body.len() {
        return Err(format!("response over {MAX_EXTERNAL_FETCH_BYTES} bytes"));
    }
    body.extend_from_slice(chunk);
    Ok(())
}

/// A streamed body as text. The platforms read here answer
/// UTF-8; invalid sequences become U+FFFD, as `text()` leaves
/// them, instead of failing the whole document.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
fn external_fetch_body_bytes(status: u16, body: Vec<u8>) -> Result<(u16, String), String> {
    Ok((status, String::from_utf8_lossy(&body).into_owned()))
}

/// The platforms whose planned GETs cannot run as a plain
/// webview fetch: SoundCloud's api-v2 needs the web app's
/// `client_id` and sends no CORS headers at all, so the shell
/// scrapes the ID (`soundcloud_client_id` in
/// `rust/shell/src/soundcloud.rs`) and the plain web build goes
/// through the same-origin relay in
/// `rust/crates/opentubex-web/relay/external-relay.js`;
/// Bilibili's APIs reject a foreign origin, which the shell
/// proxy (`bilibili_fetch` in
/// `rust/shell/src/bilibili_proxy.rs`) and the nazuaf.com
/// hosting proxy avoid by sending no origin at all.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShellFetchPlatform {
    SoundCloud,
    Bilibili,
    Rumble,
}

impl ShellFetchPlatform {
    pub fn id(self) -> &'static str {
        match self {
            Self::SoundCloud => "soundcloud",
            Self::Bilibili => "bilibili",
            Self::Rumble => "rumble",
        }
    }

    pub fn name(self) -> &'static str {
        platform_name(self.id())
    }
}

/// Which shell path one planned GET takes, by exact https host:
/// SoundCloud's api-v2, or one of the three Bilibili API hosts the
/// shell proxy allowlists. Page hosts, lookalike suffixes, ports
/// and credentials answer `None`, so the caller keeps its plain
/// fetch for everything else.
pub fn shell_fetch_platform(url: &str) -> Option<ShellFetchPlatform> {
    if !url
        .get(..8)
        .is_some_and(|scheme| scheme.eq_ignore_ascii_case("https://"))
    {
        return None;
    }
    let page = site_page(url, false, |_| true)?;
    match page.host.as_str() {
        "api-v2.soundcloud.com" => Some(ShellFetchPlatform::SoundCloud),
        "api.bilibili.com" | "api.live.bilibili.com" | "app.bilibili.com" => {
            Some(ShellFetchPlatform::Bilibili)
        }
        "rumble.com" | "www.rumble.com" => Some(ShellFetchPlatform::Rumble),
        _ => None,
    }
}

/// `url` with its `client_id` query parameter set to `client_id`,
/// replacing any earlier one, as `searchParams.set` in
/// soundcloud.js does. The ID is the public web-app identifier;
/// it still never appears in an error this file builds.
pub fn soundcloud_url_with_client_id(url: &str, client_id: &str) -> String {
    // The fragment never reaches api-v2; dropping it keeps a
    // `client_id` parked there out of the planned address.
    let before_fragment = url.split('#').next().unwrap_or_default();
    let (base, query) = match before_fragment.split_once('?') {
        Some((base, query)) => (base, query),
        None => (before_fragment, ""),
    };
    let mut pairs: Vec<String> = query
        .split('&')
        .filter(|pair| {
            !pair.is_empty()
                && !percent_decode_strict(pair.split('=').next().unwrap_or_default())
                    .is_some_and(|key| key.eq_ignore_ascii_case("client_id"))
        })
        .map(str::to_owned)
        .collect();
    pairs.push(format!("client_id={}", encode_query(client_id)));
    format!("{base}?{}", pairs.join("&"))
}

/// One Bilibili answer body as the document the data layer folds.
/// A JSON body passes through whatever the status: Bilibili names
/// its failures in the body's `code` (412 risk control included),
/// and the folder turns that into the message. A body that is not
/// JSON is the HTTP status, or invalid JSON on a success status.
fn bilibili_body_document(status: u16, body: &str) -> Result<Value, String> {
    match serde_json::from_str(body) {
        Ok(doc) => Ok(doc),
        Err(_) if (200..300).contains(&status) => Err("Bilibili returned invalid JSON".to_owned()),
        Err(_) => Err(format!("Bilibili returned HTTP {status}")),
    }
}

/// The `{status, body}` answer of the shell's `bilibili_fetch`
/// command as a document; a malformed answer is an error, never
/// an empty document pretending the platform answered.
pub fn bilibili_shell_document(answer: &Value) -> Result<Value, String> {
    let status = answer
        .get("status")
        .and_then(Value::as_u64)
        .filter(|status| *status <= u64::from(u16::MAX))
        .ok_or_else(|| "Bilibili shell answer carried no status".to_owned())?
        as u16;
    let body = answer
        .get("body")
        .and_then(Value::as_str)
        .ok_or_else(|| "Bilibili shell answer carried no body".to_owned())?;
    if body.len() > MAX_EXTERNAL_FETCH_BYTES {
        return Err(format!("response over {MAX_EXTERNAL_FETCH_BYTES} bytes"));
    }
    bilibili_body_document(status, body)
}

/// One SoundCloud api-v2 answer as a document, mirroring `api()`
/// in soundcloud.js: 404 is `null` (the folder names the missing
/// channel or playlist), another failure status is the HTTP
/// error, a success body must be JSON.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
fn soundcloud_document(status: u16, body: &str) -> Result<Value, String> {
    match status {
        404 => Ok(Value::Null),
        _ if (200..300).contains(&status) => {
            serde_json::from_str(body).map_err(|_| "SoundCloud returned invalid JSON".to_owned())
        }
        _ => Err(format!("SoundCloud returned HTTP {status}")),
    }
}

/// The same-origin relay address for one planned SoundCloud
/// api-v2 GET, or `None` for anything else. api-v2 sends no CORS
/// headers, so a browser fetch to it is rejected before the
/// status is even readable; the relay
/// (`relay/external-relay.js`, deployed on the web host)
/// scrapes the client ID and forwards the GET server-side. Any
/// baked-in `client_id` and the fragment stay behind: the relay
/// supplies its own ID.
pub fn soundcloud_relay_url(url: &str) -> Option<String> {
    if shell_fetch_platform(url) != Some(ShellFetchPlatform::SoundCloud) {
        return None;
    }
    let page = site_page(url, false, |_| true)?;
    let pairs: Vec<&str> = page
        .query
        .split('&')
        .filter(|pair| {
            !pair.is_empty()
                && !percent_decode_strict(pair.split('=').next().unwrap_or_default())
                    .is_some_and(|key| key.eq_ignore_ascii_case("client_id"))
        })
        .collect();
    let query = if pairs.is_empty() {
        String::new()
    } else {
        format!("?{}", pairs.join("&"))
    };
    Some(format!("/soundcloud-api{}{query}", page.pathname))
}

/// One relay answer as a document. The relay passes api-v2's
/// JSON through, so a non-JSON body means the relay itself is
/// not deployed on this host (the static host answered its own
/// 404 page) and must not read as SoundCloud's `null`. A
/// 401/403 through the relay means its client-ID scrape failed,
/// which a browser retry cannot fix either.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
fn soundcloud_relay_document(status: u16, body: &str) -> Result<Value, String> {
    let trimmed = body.trim_start();
    if !trimmed.starts_with('{') && !trimmed.starts_with('[') {
        return Err("SoundCloud is not reachable from this web deployment: \
             its hosting proxy is not deployed there."
            .to_owned());
    }
    match status {
        401 | 403 => Err(format!(
            "SoundCloud returned HTTP {status} through this site's relay."
        )),
        _ => soundcloud_document(status, body),
    }
}

/// The hosting proxy address for one planned Bilibili API GET,
/// or `None` for anything else. Bilibili answers a foreign
/// `Origin` with 403 and no CORS headers, so the browser fetch
/// is rejected, and it bans Cloudflare Worker egress with 412
/// risk control (verified 27 Dec 2026), so the same-origin
/// relay cannot carry it either. A small PHP proxy on the
/// nazuaf.com hosting (snippet `yt-uji Bilibili proxy`, source
/// in the repo at `rust/crates/opentubex-web/relay/
/// bilibili-proxy-snippet.php`) forwards the GET server-side
/// with no origin, like the shell proxy, and only for this
/// site's origin. The API host rides in the path because three
/// hosts share the proxy; it re-checks host and path against
/// its allowlist.
pub fn bilibili_relay_url(url: &str) -> Option<String> {
    if shell_fetch_platform(url) != Some(ShellFetchPlatform::Bilibili) {
        return None;
    }
    let page = site_page(url, false, |_| true)?;
    let query = if page.query.is_empty() {
        String::new()
    } else {
        format!("?{}", page.query)
    };
    Some(format!(
        "https://nazuaf.com/wp-json/yt-uji/v1/bilibili/{}{}{query}",
        page.host, page.pathname
    ))
}

/// One Bilibili proxy answer as a document. A non-JSON 404 is
/// the hosting answering for a proxy that is not deployed
/// there, not Bilibili; everything else folds as the shell
/// answer does.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
fn bilibili_relay_document(status: u16, body: &str) -> Result<Value, String> {
    let trimmed = body.trim_start();
    if status == 404 && !trimmed.starts_with('{') && !trimmed.starts_with('[') {
        return Err("Bilibili is not reachable from this web deployment: \
             its hosting proxy is not deployed there."
            .to_owned());
    }
    bilibili_body_document(status, body)
}

/// The BV id a Bilibili video page names, or `None` for live
/// rooms and anything else. The external player iframe is not
/// used on the plain web: it answers many videos with a
/// Chinese warning screen instead of the video (verified
/// 27 Dec 2026), so the media page plays the progressive MP4
/// the playurl API names, through the stream relay below.
pub fn bilibili_bvid(url: &str) -> Option<String> {
    let page = site_page(url, false, |host| {
        matches!(host, "bilibili.com" | "www.bilibili.com")
    })?;
    let id = page.pathname.strip_prefix("/video/")?.trim_end_matches('/');
    (id.starts_with("BV") && id.len() <= 32 && id.bytes().all(|byte| byte.is_ascii_alphanumeric()))
        .then(|| id.to_owned())
}

/// One planned Bilibili GET for the web player's two calls:
/// pagelist names the cid, part title, duration, and first
/// frame; playurl names the progressive MP4. Both ride the
/// same proxy/shell path as every other Bilibili GET.
pub fn bilibili_pagelist_url(bvid: &str) -> String {
    format!("https://api.bilibili.com/x/player/pagelist?bvid={bvid}")
}

pub fn bilibili_playurl_url(bvid: &str, cid: u64) -> String {
    format!(
        "https://api.bilibili.com/x/player/playurl?bvid={bvid}&cid={cid}\
         &qn=64&platform=html5&high_quality=1"
    )
}

/// What pagelist says about the first part.
#[derive(Clone, Debug, PartialEq)]
pub struct BilibiliPart {
    pub cid: u64,
    pub title: String,
    pub duration_seconds: Option<i64>,
    pub poster: String,
}

pub fn bilibili_part(doc: &Value) -> Result<BilibiliPart, String> {
    if doc.get("code").and_then(Value::as_i64) != Some(0) {
        return Err("Bilibili returned no such video.".to_owned());
    }
    let part = doc
        .get("data")
        .and_then(Value::as_array)
        .and_then(|parts| parts.first())
        .ok_or_else(|| "Bilibili returned no such video.".to_owned())?;
    let cid = part
        .get("cid")
        .and_then(Value::as_u64)
        .filter(|cid| *cid > 0)
        .ok_or_else(|| "Bilibili returned no such video.".to_owned())?;
    Ok(BilibiliPart {
        cid,
        title: clean_display(part.get("part").and_then(Value::as_str).unwrap_or(""), 500),
        duration_seconds: part
            .get("duration")
            .and_then(Value::as_i64)
            .filter(|duration| *duration > 0),
        poster: opentubex_core::bilibili::image_url(
            part.get("first_frame").and_then(Value::as_str),
            opentubex_core::bilibili::THUMBNAIL_SIZE,
        ),
    })
}

/// The progressive MP4 a playurl answer names. Only the
/// Bilibili CDN hosts the stream relay forwards are accepted,
/// so a doctored answer cannot point the relay elsewhere.
pub fn bilibili_stream_url(doc: &Value) -> Result<String, String> {
    if doc.get("code").and_then(Value::as_i64) != Some(0) {
        return Err("Bilibili would not name a stream for this video.".to_owned());
    }
    let url = doc
        .get("data")
        .and_then(|data| data.get("durl"))
        .and_then(Value::as_array)
        .and_then(|durl| durl.first())
        .and_then(|first| first.get("url"))
        .and_then(Value::as_str)
        .unwrap_or("");
    let page = site_page(url, false, |host| {
        host.ends_with(".bilivideo.com")
            || (host.starts_with("upos-") && host.ends_with(".akamaized.net"))
    })
    .filter(|page| page.pathname.ends_with(".mp4"));
    match page {
        Some(_) => Ok(url.to_owned()),
        None => Err("Bilibili would not name a stream for this video.".to_owned()),
    }
}

/// The same-origin stream relay address for one Bilibili CDN
/// MP4. The CDN answers 403 unless the request carries a
/// bilibili.com referer, which a browser cannot forge, so the
/// relay forwards server-side with that referer and passes
/// Range through for seeking. The poster's hdslb image rides
/// the same route for the same reason: a `<video poster>`
/// fetch carries this page's referer, which hdslb answers
/// 403 (verified 27 Dec 2026), and the element takes no
/// referrer policy of its own.
pub fn bilibili_stream_relay_url(url: &str) -> String {
    format!("/bilibili-stream?url={}", encode_query(url))
}

/// One format after Bilibili mirror assignment, from the core.
pub use opentubex_core::bilibili_stream_mirrors::MirroredFormat;

/// Most dash streams one mirror answer may name (video plus
/// audio variants); the rest of a doctored answer is dropped.
pub const MAX_BILIBILI_MIRROR_STREAMS: usize = 64;
/// Most server URLs kept per dash stream: its `baseUrl` plus
/// backups. Bilibili assigns two servers; four leaves room for
/// an extra backup without trusting the answer's length.
pub const MAX_BILIBILI_MIRROR_URLS_PER_STREAM: usize = 4;

/// A mirror candidate the player may be sent to: https only, no
/// userinfo, within the core length cap, no whitespace or
/// control characters. The core re-checks on assignment; this
/// keeps untrusted URLs out of caller state in the first place.
/// The signed path and query stay byte for byte.
fn bilibili_mirror_url_acceptable(url: &str) -> bool {
    if url.len() > opentubex_core::bilibili_stream_mirrors::MAX_MIRROR_URL_LEN
        || url.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        return false;
    }
    let Some(rest) = url.strip_prefix("https://") else {
        return false;
    };
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    !host.is_empty() && !host.contains('@')
}

/// Every dash stream's server URLs from a playurl answer, as
/// `[baseUrl, ...backupUrl]` lists in answer order, capped and
/// filtered to acceptable mirrors. A refused or malformed
/// answer names no streams, so assignment falls back to the
/// assigned servers.
pub fn bilibili_dash_streams(doc: &Value) -> Vec<Vec<Option<String>>> {
    if doc.get("code").and_then(Value::as_i64) != Some(0) {
        return Vec::new();
    }
    let Some(dash) = doc.get("data").and_then(|data| data.get("dash")) else {
        return Vec::new();
    };
    let mut streams = Vec::new();
    for kind in ["video", "audio"] {
        let Some(entries) = dash.get(kind).and_then(Value::as_array) else {
            continue;
        };
        for entry in entries {
            if streams.len() >= MAX_BILIBILI_MIRROR_STREAMS {
                return streams;
            }
            let mut urls: Vec<Option<String>> = Vec::new();
            let mut push = |value: Option<&Value>| {
                if urls.len() >= MAX_BILIBILI_MIRROR_URLS_PER_STREAM {
                    return;
                }
                if let Some(url) = value.and_then(Value::as_str) {
                    if bilibili_mirror_url_acceptable(url)
                        && !urls.iter().any(|known| known.as_deref() == Some(url))
                    {
                        urls.push(Some(url.to_owned()));
                    }
                }
            };
            push(entry.get("baseUrl").or_else(|| entry.get("base_url")));
            if let Some(backups) = entry
                .get("backupUrl")
                .or_else(|| entry.get("backup_url"))
                .and_then(Value::as_array)
            {
                for backup in backups {
                    push(Some(backup));
                }
            }
            if !urls.is_empty() {
                streams.push(urls);
            }
        }
    }
    streams
}

/// Formats with their mirror server assigned from a playurl
/// answer, or unchanged when there is no answer. Audio and
/// video start on the same server; the two URLs keep their
/// full signed queries, ready to become the two `BaseURL`s of
/// a dash manifest or the player's alternative URIs.
pub fn bilibili_mirrored_formats(
    format_urls: &[Option<&str>],
    doc: Option<&Value>,
) -> Vec<MirroredFormat> {
    let owned = doc.map(bilibili_dash_streams).unwrap_or_default();
    let streams: Vec<Vec<Option<&str>>> = owned
        .iter()
        .map(|urls| urls.iter().map(|url| url.as_deref()).collect())
        .collect();
    opentubex_core::bilibili_stream_mirrors::assign_mirrors(format_urls, &streams)
}

/// Ask Bilibili's playurl API for both servers of each format
/// and hand back the formats with mirrors assigned
/// (`addBilibiliStreamMirrors` upstream). The request rides the
/// same shell/hosting-proxy path as every Bilibili GET and
/// gives up after the core's 3 s timeout; any failure, a page
/// that is not a Bilibili video, or formats naming no part
/// hands the original formats back unchanged, so playback
/// never waits on or breaks from the mirror lookup.
///
/// Helper only for now: this screen's real Bilibili path is
/// the single progressive MP4 from `bilibili_stream_url`
/// (html5 playurl, one `durl`), with no DASH format list,
/// manifest, or alternative-URI slot for a mirror to fill.
/// Mount this only when such a format path exists here;
/// calling it for the MP4 would fetch mirrors nothing plays.
pub fn fetch_bilibili_stream_mirrors(
    webpage_url: String,
    format_urls: Vec<Option<String>>,
    done: Box<dyn FnOnce(Vec<MirroredFormat>)>,
) {
    let refs: Vec<Option<&str>> = format_urls.iter().map(|url| url.as_deref()).collect();
    let Some(query) =
        opentubex_core::bilibili_stream_mirrors::mirror_request_query(&webpage_url, &refs)
    else {
        done(bilibili_mirrored_formats(&refs, None));
        return;
    };
    let url = format!("https://api.bilibili.com/x/player/playurl?{query}");
    fetch_external_shell_get_timeout(
        url,
        opentubex_core::bilibili_stream_mirrors::MIRROR_REQUEST_TIMEOUT_MS,
        Box::new(move |result| {
            let refs: Vec<Option<&str>> = format_urls.iter().map(|url| url.as_deref()).collect();
            done(bilibili_mirrored_formats(&refs, result.ok().as_ref()));
        }),
    );
}

/// The same-origin relay address for one planned Odysee
/// JSON-RPC POST, or `None` for anything else. The public
/// proxy's preflight answer carries no
/// `Access-Control-Allow-Origin`, so the browser blocks the
/// `application/json` POST before it is sent; the relay
/// forwards it server-side. Only the two anonymous methods the
/// app plans are relayed.
pub fn odysee_relay_url(url: &str) -> Option<String> {
    if !url
        .get(..8)
        .is_some_and(|scheme| scheme.eq_ignore_ascii_case("https://"))
    {
        return None;
    }
    let page = site_page(url, false, |host| host == "api.na-backend.odysee.com")?;
    if page.pathname != "/api/v1/proxy" {
        return None;
    }
    match page.query.as_str() {
        "m=claim_search" | "m=resolve" => Some(format!("/odysee-api/proxy?{}", page.query)),
        _ => None,
    }
}

/// The same-origin relay address for one Rumble watch page's
/// oEmbed document, or `None` for anything else. Rumble pages
/// answer cross-origin fetches with a bot challenge and no CORS
/// headers, so home/search/channel cannot run on the plain web;
/// the oEmbed endpoint answers server-side and names the embed
/// ID the watch slug does not carry, which is all playback
/// needs.
pub fn rumble_oembed_relay_url(url: &str) -> Option<String> {
    if shell_fetch_platform(url) != Some(ShellFetchPlatform::Rumble) {
        return None;
    }
    let page = site_page(url, false, |_| true)?;
    let slug = page.pathname.strip_prefix('/')?;
    if !slug.starts_with('v') || !slug.ends_with(".html") || slug.contains('/') {
        return None;
    }
    Some(format!(
        "/rumble-api/oembed?url={}",
        encode_query(&format!("https://rumble.com{}", page.pathname))
    ))
}

/// One relayed oEmbed answer as the document the playback
/// caller reads: the `html` field as a string, which
/// `rumble_embed_url_from_page` scans for the embed address
/// exactly as it scans the watch page. A non-JSON 404 is the
/// static host answering for a relay that is not deployed here.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
fn rumble_oembed_document(status: u16, body: &str) -> Result<Value, String> {
    let trimmed = body.trim_start();
    if status == 404 && !trimmed.starts_with('{') {
        return Err(
            "Rumble playback is not reachable from this web deployment: \
             its hosting proxy is not deployed there."
                .to_owned(),
        );
    }
    if !(200..300).contains(&status) {
        return Err(format!("Rumble returned HTTP {status}"));
    }
    let doc: Value =
        serde_json::from_str(body).map_err(|_| "Rumble returned invalid JSON".to_owned())?;
    doc.get("html")
        .and_then(Value::as_str)
        .map(|html| Value::String(html.to_owned()))
        .ok_or_else(|| "Rumble oEmbed named no embed".to_owned())
}

/// Rumble shell answer `{status, text, challenge}` as document:
/// success is the page text, 404 is `null` (the folder names the
/// missing channel, as `request` in rumble.js returns null), a
/// challenge or another failure status is an honest error.
pub fn rumble_shell_document(answer: &Value) -> Result<Value, String> {
    match answer.get("challenge") {
        Some(Value::Bool(true)) => {
            return Err(
                "Rumble presented a challenge the shell session has not passed yet".to_owned(),
            );
        }
        // A flag that is not a boolean is a malformed answer, not
        // a passed challenge; reading it as one would also lose
        // the challenge retry in `rumble_fetch_step`.
        Some(Value::Bool(false)) | None => {}
        Some(_) => {
            return Err("Rumble shell answer carried a malformed challenge flag".to_owned());
        }
    }
    // As the Bilibili shell answer above: a missing, non-integer,
    // or out-of-range status is a malformed answer, not HTTP 0.
    let status = answer
        .get("status")
        .and_then(Value::as_u64)
        .filter(|status| *status <= u64::from(u16::MAX))
        .ok_or_else(|| "Rumble shell answer carried no status".to_owned())?;
    if status == 404 {
        return Ok(Value::Null);
    }
    if !(200..300).contains(&status) {
        return Err(format!("Rumble returned HTTP {status}"));
    }
    let text = answer
        .get("text")
        .and_then(Value::as_str)
        .ok_or_else(|| "Rumble shell answer carried no text".to_owned())?;
    if text.len() > MAX_EXTERNAL_FETCH_BYTES {
        return Err(format!("response over {MAX_EXTERNAL_FETCH_BYTES} bytes"));
    }
    Ok(Value::String(text.to_owned()))
}

/// What one Rumble shell answer asks for next. A first challenge
/// opens the shell's challenge window (`passRumbleChallenge` in
/// the source, `pass_rumble_challenge` in the shell) and retries
/// the fetch once it settles; a challenge on that retry is the
/// honest error, never a second window or a loop.
#[derive(Clone, Debug, PartialEq)]
pub enum RumbleFetchStep {
    Document(Value),
    PassChallenge,
    Failed(String),
}

pub fn rumble_fetch_step(answer: &Value, challenge_retried: bool) -> RumbleFetchStep {
    if answer.get("challenge").and_then(Value::as_bool) == Some(true) && !challenge_retried {
        return RumbleFetchStep::PassChallenge;
    }
    match rumble_shell_document(answer) {
        Ok(document) => RumbleFetchStep::Document(document),
        Err(message) => RumbleFetchStep::Failed(message),
    }
}

/// Runs one planned external GET through the shell when it is a
/// SoundCloud api-v2, Bilibili API or Rumble page address,
/// answering `true`; any other address answers `false` untouched,
/// so the caller runs its plain fetch. The caller owns the state
/// around this: loading until `done` fires, the error text under
/// the screen's retry button after it.
///
/// In the Tauri shell, Bilibili goes through `bilibili_fetch`,
/// SoundCloud first asks `soundcloud_client_id` (no rejected ID),
/// appends the ID, and on a 401/403 asks once more with that ID
/// as `rejected` and retries, like `api()` in soundcloud.js, and
/// Rumble goes through `rumble_fetch`, opening the challenge
/// window and retrying once when the answer is challenged. On
/// the plain web there is no shell to ask: SoundCloud goes
/// through the same-origin relay (api-v2 sends no CORS
/// headers), Bilibili through the nazuaf.com hosting proxy
/// (it rejects a foreign origin and bans Cloudflare egress),
/// and a
/// Rumble watch page resolves its embed through the relayed
/// oEmbed while browsing stays shell-only; nothing reports
/// success the platform did not give.
pub fn fetch_external_shell_get(url: String, done: ExternalFetchDone) -> bool {
    let Some(platform) = shell_fetch_platform(&url) else {
        return false;
    };
    #[cfg(target_arch = "wasm32")]
    shell_fetch::start(platform, url, done);
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = &url;
        done(Err(format!(
            "{} needs the browser or the Tauri shell; this host \
             build has neither.",
            platform.name()
        )));
    }
    true
}

/// [`fetch_external_shell_get`] with a deadline: whichever of
/// the answer and the timeout lands first decides, and the
/// loser is ignored. For lookups playback must not wait on,
/// like the Bilibili mirror request; the underlying fetch is
/// not aborted, only its answer stops mattering.
pub fn fetch_external_shell_get_timeout(
    url: String,
    timeout_ms: u64,
    done: ExternalFetchDone,
) -> bool {
    let Some(platform) = shell_fetch_platform(&url) else {
        return false;
    };
    #[cfg(target_arch = "wasm32")]
    shell_fetch::start_timeout(platform, url, timeout_ms, done);
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = (url, timeout_ms);
        done(Err(format!(
            "{} needs the browser or the Tauri shell; this host \
             build has neither.",
            platform.name()
        )));
    }
    true
}

/// One plain browser GET of a JSON document, for platform APIs
/// that send CORS headers (PeerTube instance APIs answer
/// `Access-Control-Allow-Origin: *`). Same body cap as the
/// shell/relay fetches.
pub fn fetch_external_plain_get(url: String, done: ExternalFetchDone) {
    #[cfg(target_arch = "wasm32")]
    shell_fetch::fetch_text(
        url,
        Box::new(move |result| {
            done(match result {
                Ok((status, body)) if (200..300).contains(&status) => serde_json::from_str(&body)
                    .map_err(|_| "the platform returned invalid JSON".to_owned()),
                Ok((status, _)) => Err(format!("the platform returned HTTP {status}")),
                Err(message) => Err(message),
            })
        }),
    );
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = &url;
        done(Err("this needs the browser or the Tauri shell; this host \
             build has neither."
            .to_owned()));
    }
}

/// The wasm half: `window.__TAURI__.core.invoke` for the shell
/// commands and `window.fetch` for the SoundCloud api-v2 call
/// (and the plain-web attempts), through `Reflect` like the
/// caller's promise plumbing, so no new dependency enters.
#[cfg(target_arch = "wasm32")]
mod shell_fetch {
    use super::{
        bilibili_relay_document, bilibili_relay_url, bilibili_shell_document, external_fetch_body,
        external_fetch_body_bytes, external_fetch_chunk, external_fetch_declared_too_large,
        rumble_fetch_step, rumble_oembed_document, rumble_oembed_relay_url, soundcloud_document,
        soundcloud_relay_document, soundcloud_relay_url, soundcloud_url_with_client_id,
        ExternalFetchDone, RumbleFetchStep, ShellFetchPlatform, MAX_EXTERNAL_FETCH_BYTES,
    };
    use leptos::web_sys::js_sys::{Function, Reflect, Uint8Array, JSON};
    use serde_json::{json, Value};
    use wasm_bindgen::{JsCast, JsValue};

    pub(super) fn get(object: &JsValue, name: &str) -> Option<JsValue> {
        Reflect::get(object, &JsValue::from_str(name))
            .ok()
            .filter(|value| !value.is_undefined() && !value.is_null())
    }

    fn error_text(value: &JsValue) -> String {
        if let Some(text) = value.as_string() {
            return text;
        }
        if let Some(text) = get(value, "message").and_then(|message| message.as_string()) {
            if !text.is_empty() {
                return text;
            }
        }
        JSON::stringify(value)
            .ok()
            .and_then(|text| JsValue::from(text).as_string())
            .unwrap_or_else(|| "request failed".to_owned())
    }

    pub(super) fn call(object: &JsValue, name: &str, args: &[JsValue]) -> Result<JsValue, String> {
        let function = get(object, name)
            .and_then(|value| value.dyn_into::<Function>().ok())
            .ok_or_else(|| format!("{name} is not available"))?;
        match args {
            [] => function.call0(object),
            [one] => function.call1(object, one),
            [one, two] => function.call2(object, one, two),
            _ => return Err(format!("too many arguments for {name}")),
        }
        .map_err(|error| error_text(&error))
    }

    /// A callback both promise branches can hold; whichever fires
    /// first takes it, the other finds nothing.
    type SharedDone<T> = std::rc::Rc<std::cell::RefCell<Option<Box<dyn FnOnce(T)>>>>;

    fn share<T>(done: Box<dyn FnOnce(T)>) -> SharedDone<T> {
        std::rc::Rc::new(std::cell::RefCell::new(Some(done)))
    }

    fn finish<T>(done: &SharedDone<T>, result: T) {
        if let Some(done) = done.borrow_mut().take() {
            done(result);
        }
    }

    fn then(promise: &JsValue, on_ok: Box<dyn FnOnce(JsValue)>, on_err: Box<dyn FnOnce(JsValue)>) {
        let Some(then) = get(promise, "then").and_then(|value| value.dyn_into::<Function>().ok())
        else {
            on_err(JsValue::from_str("request did not return a promise"));
            return;
        };
        // Shared so a `then` that throws synchronously (firing
        // neither branch) still answers the caller once instead
        // of leaving it waiting forever.
        let on_err = share(on_err);
        let err_done = on_err.clone();
        let ok = wasm_bindgen::closure::Closure::once_into_js(move |value: JsValue| {
            on_ok(value);
            JsValue::UNDEFINED
        });
        let err = wasm_bindgen::closure::Closure::once_into_js(move |value: JsValue| {
            finish(&err_done, value);
            JsValue::UNDEFINED
        });
        if let Err(error) = then.call2(promise, &ok, &err) {
            finish(&on_err, error);
        }
    }

    fn to_json(value: &JsValue) -> Result<Value, String> {
        let text = JSON::stringify(value)
            .map_err(|error| error_text(&error))?
            .as_string()
            .ok_or_else(|| "response was not JSON".to_owned())?;
        serde_json::from_str(&text).map_err(|error| error.to_string())
    }

    /// `window.__TAURI__.core` when the shell injected it; its
    /// absence is the plain web build.
    fn tauri_core() -> Option<JsValue> {
        let window: JsValue = leptos::web_sys::window()?.into();
        get(&window, "__TAURI__").and_then(|tauri| get(&tauri, "core"))
    }

    /// One shell command with camelCase argument keys; a rejected
    /// promise is the command's error text, unchanged.
    fn invoke(command: &'static str, args: Value, done: ExternalFetchDone) {
        let Some(core) = tauri_core() else {
            done(Err(format!(
                "The {command} shell command is not available in \
                 this build."
            )));
            return;
        };
        let promise = JSON::parse(&args.to_string())
            .map_err(|error| error_text(&error))
            .and_then(|args| call(&core, "invoke", &[JsValue::from_str(command), args]));
        match promise {
            Ok(promise) => {
                let done = share(done);
                let done_ok = done.clone();
                then(
                    &promise,
                    Box::new(move |value| finish(&done_ok, to_json(&value))),
                    Box::new(move |error| finish(&done, Err(error_text(&error)))),
                );
            }
            Err(message) => done(Err(message)),
        }
    }

    /// One plain GET as status plus body text. Transport errors
    /// come back as text; the caller decides whether naming them
    /// could leak anything (the SoundCloud caller does not).
    pub(super) fn fetch_text(url: String, done: Box<dyn FnOnce(Result<(u16, String), String>)>) {
        let Some(window) = leptos::web_sys::window() else {
            done(Err("no browser window".to_owned()));
            return;
        };
        let window: JsValue = window.into();
        let promise = match call(&window, "fetch", &[JsValue::from_str(&url)]) {
            Ok(promise) => promise,
            Err(message) => {
                done(Err(message));
                return;
            }
        };
        let done = share(done);
        let done_ok = done.clone();
        then(
            &promise,
            Box::new(move |response| {
                let status = get(&response, "status")
                    .and_then(|status| status.as_f64())
                    .unwrap_or(0.0) as u16;
                // A declared length over the cap refuses before
                // `text()` materializes the whole body; the read
                // body is checked again below either way.
                let declared = get(&response, "headers")
                    .and_then(|headers| {
                        call(&headers, "get", &[JsValue::from_str("content-length")]).ok()
                    })
                    .and_then(|value| value.as_string());
                if external_fetch_declared_too_large(declared.as_deref()) {
                    finish(
                        &done_ok,
                        Err(format!("response over {MAX_EXTERNAL_FETCH_BYTES} bytes")),
                    );
                    return;
                }
                // Stream the body through a reader so the cap
                // stops it mid-flight; `text()` below is only
                // the fallback for a response with no readable
                // stream (no body, or an older webview).
                let reader =
                    get(&response, "body").and_then(|body| call(&body, "getReader", &[]).ok());
                if let Some(reader) = reader {
                    read_fetch_body(
                        reader,
                        status,
                        done_ok,
                        std::rc::Rc::new(std::cell::RefCell::new(Vec::new())),
                    );
                    return;
                }
                match call(&response, "text", &[]) {
                    Ok(body_promise) => {
                        let done_body = done_ok.clone();
                        then(
                            &body_promise,
                            Box::new(move |body| {
                                finish(
                                    &done_body,
                                    external_fetch_body(
                                        status,
                                        body.as_string().unwrap_or_default(),
                                    ),
                                )
                            }),
                            Box::new(move |error| {
                                finish(
                                    &done_ok,
                                    Err(format!(
                                        "HTTP {status} without a readable body: {}",
                                        error_text(&error)
                                    )),
                                )
                            }),
                        );
                    }
                    Err(message) => finish(&done_ok, Err(message)),
                }
            }),
            Box::new(move |error| finish(&done, Err(error_text(&error)))),
        );
    }

    /// Reads one response body chunk by chunk under the fetch
    /// cap; crossing it cancels the reader and refuses whole,
    /// like [`super::external_fetch_body`] does after the fact.
    fn read_fetch_body(
        reader: JsValue,
        status: u16,
        done: SharedDone<Result<(u16, String), String>>,
        body: std::rc::Rc<std::cell::RefCell<Vec<u8>>>,
    ) {
        let promise = match call(&reader, "read", &[]) {
            Ok(promise) => promise,
            Err(message) => {
                finish(&done, Err(message));
                return;
            }
        };
        let done_err = done.clone();
        then(
            &promise,
            Box::new(move |result| {
                if get(&result, "done").and_then(|done| done.as_bool()) == Some(true) {
                    let body = std::mem::take(&mut *body.borrow_mut());
                    finish(&done, external_fetch_body_bytes(status, body));
                    return;
                }
                let chunk = get(&result, "value")
                    .and_then(|value| value.dyn_into::<Uint8Array>().ok())
                    .map(|chunk| chunk.to_vec());
                let Some(chunk) = chunk else {
                    finish(&done, Err(format!("HTTP {status} without a readable body")));
                    return;
                };
                let step = external_fetch_chunk(&mut body.borrow_mut(), &chunk);
                match step {
                    Ok(()) => read_fetch_body(reader, status, done, body),
                    Err(message) => {
                        if let Ok(cancelled) = call(&reader, "cancel", &[]) {
                            then(&cancelled, Box::new(|_| {}), Box::new(|_| {}));
                        }
                        finish(&done, Err(message));
                    }
                }
            }),
            Box::new(move |error| {
                finish(
                    &done_err,
                    Err(format!(
                        "HTTP {status} without a readable body: {}",
                        error_text(&error)
                    )),
                )
            }),
        );
    }

    /// [`start`] raced against a timer; the first result wins
    /// and the other finds the callback taken.
    pub fn start_timeout(
        platform: ShellFetchPlatform,
        url: String,
        timeout_ms: u64,
        done: ExternalFetchDone,
    ) {
        let done = share(done);
        if let Some(window) = leptos::web_sys::window() {
            let window: JsValue = window.into();
            let timed_out = done.clone();
            let callback = wasm_bindgen::closure::Closure::once_into_js(move || {
                finish(
                    &timed_out,
                    Err(format!("request timed out after {timeout_ms} ms")),
                );
            });
            let _ = call(
                &window,
                "setTimeout",
                &[callback, JsValue::from_f64(timeout_ms as f64)],
            );
        }
        let answered = done.clone();
        start(
            platform,
            url,
            Box::new(move |result| finish(&answered, result)),
        );
    }

    pub fn start(platform: ShellFetchPlatform, url: String, done: ExternalFetchDone) {
        let in_shell = tauri_core().is_some();
        match (platform, in_shell) {
            (ShellFetchPlatform::Bilibili, true) => {
                invoke(
                    "bilibili_fetch",
                    json!({ "url": url }),
                    Box::new(move |result| {
                        done(result.and_then(|answer| bilibili_shell_document(&answer)))
                    }),
                );
            }
            (ShellFetchPlatform::Bilibili, false) => {
                // Bilibili rejects a foreign Origin and bans
                // Cloudflare egress, so the nazuaf.com hosting
                // proxy forwards the GET with no origin, like
                // the shell proxy.
                let Some(relay) = bilibili_relay_url(&url) else {
                    done(Err("Bilibili request is not relayable".to_owned()));
                    return;
                };
                fetch_text(
                    relay,
                    Box::new(move |result| {
                        done(match result {
                            Ok((status, body)) => bilibili_relay_document(status, &body),
                            Err(_) => Err("Bilibili could not be reached through \
                                 the nazuaf.com hosting proxy."
                                .to_owned()),
                        })
                    }),
                );
            }
            (ShellFetchPlatform::Rumble, true) => rumble_attempt(url, false, done),
            (ShellFetchPlatform::Rumble, false) => {
                // Rumble pages challenge cross-origin fetches and
                // send no CORS headers, so home/search/channel
                // need the shell session; a watch page's embed
                // ID still resolves through the relayed oEmbed.
                let Some(relay) = rumble_oembed_relay_url(&url) else {
                    done(Err("Rumble blocks plain-web requests with a browser \
                         challenge; browsing it needs the Tauri shell."
                        .to_owned()));
                    return;
                };
                fetch_text(
                    relay,
                    Box::new(move |result| {
                        done(match result {
                            Ok((status, body)) => rumble_oembed_document(status, &body),
                            Err(_) => Err("Rumble could not be reached through \
                                 this site's relay."
                                .to_owned()),
                        })
                    }),
                );
            }
            (ShellFetchPlatform::SoundCloud, true) => soundcloud_attempt(url, None, done),
            (ShellFetchPlatform::SoundCloud, false) => {
                // api-v2 sends no CORS headers, so the browser
                // cannot call it directly even with a client ID;
                // the same-origin relay scrapes the ID and
                // forwards the GET server-side.
                let Some(relay) = soundcloud_relay_url(&url) else {
                    done(Err("SoundCloud request is not relayable".to_owned()));
                    return;
                };
                fetch_text(
                    relay,
                    Box::new(move |result| {
                        done(match result {
                            Ok((status, body)) => soundcloud_relay_document(status, &body),
                            Err(_) => Err("SoundCloud could not be reached through \
                                 this site's relay."
                                .to_owned()),
                        })
                    }),
                );
            }
        }
    }

    /// One Rumble attempt through the shell session. A challenged
    /// answer opens the challenge window for the same page and
    /// retries the fetch once that settles, passed or closed, as
    /// `PlatformRetryButton` retries after `passBrowserCheck`;
    /// the retry's own answer is final.
    fn rumble_attempt(url: String, challenge_retried: bool, done: ExternalFetchDone) {
        let retry_url = url.clone();
        invoke(
            "rumble_fetch",
            json!({ "url": url }),
            Box::new(move |result| match result {
                Ok(answer) => match rumble_fetch_step(&answer, challenge_retried) {
                    RumbleFetchStep::Document(document) => done(Ok(document)),
                    RumbleFetchStep::Failed(message) => done(Err(message)),
                    RumbleFetchStep::PassChallenge => {
                        invoke(
                            "pass_rumble_challenge",
                            json!({ "url": retry_url.clone() }),
                            Box::new(move |_| rumble_attempt(retry_url, true, done)),
                        );
                    }
                },
                Err(message) => done(Err(message)),
            }),
        );
    }

    /// One SoundCloud attempt: ask the shell for the client ID
    /// (naming the rejected one on the retry), call api-v2 with
    /// it, and on a 401/403 retry once with a fresh ID. The ID
    /// itself reaches no error text.
    fn soundcloud_attempt(url: String, rejected: Option<String>, done: ExternalFetchDone) {
        let retried = rejected.is_some();
        invoke(
            "soundcloud_client_id",
            json!({ "rejected": rejected }),
            Box::new(move |result| {
                let client_id = match result {
                    Ok(Value::String(id))
                        if id.len() == 32
                            && id.bytes().all(|byte| byte.is_ascii_alphanumeric()) =>
                    {
                        id
                    }
                    Ok(_) => {
                        done(Err("SoundCloud client ID not found".to_owned()));
                        return;
                    }
                    Err(message) => {
                        done(Err(message));
                        return;
                    }
                };
                let request = soundcloud_url_with_client_id(&url, &client_id);
                fetch_text(
                    request,
                    Box::new(move |result| match result {
                        Ok((401 | 403, _)) if !retried => {
                            soundcloud_attempt(url, Some(client_id), done)
                        }
                        Ok((status, body)) => done(soundcloud_document(status, &body)),
                        Err(_) => done(Err("SoundCloud request failed".to_owned())),
                    }),
                );
            }),
        );
    }
}

// ---------------------------------------------------------------- components

/// The permalink a SoundCloud channel resolved to, once the
/// channel document names both its numeric user ID and its
/// permalink page. A placeholder carrying only the requested
/// permalink (loading, or an error before resolve) answers
/// `None`, so the screen never claims a resolve that has not
/// happened. An all-digit permalink keeps its `@`, as
/// `parseChannelUrl` in soundcloud.js marks it apart from an ID.
pub fn soundcloud_resolved_permalink(channel: &ExternalChannel) -> Option<String> {
    if channel.platform != "soundcloud" || !opentubex_core::soundcloud_path::is_id(&channel.id) {
        return None;
    }
    parse_external_channel_url("soundcloud", &channel.url)
}

/// Episode number of one entry in a Bilibili series list. Series
/// load newest first (`loadSeries` in bilibili.js), so the first
/// entry shown is the last episode: numbering needs the series
/// total, and without a total that covers the entries shown the
/// number stays unknown rather than counting up from the newest.
pub fn bilibili_episode_number(total: Option<i64>, index: usize, shown: usize) -> Option<i64> {
    let total = total.filter(|total| *total >= shown as i64 && *total > 0)?;
    (index < shown).then(|| total - index as i64)
}

fn is_bilibili_series(playlist: &ExternalPlaylist) -> bool {
    playlist.platform == "bilibili"
        && matches!(
            opentubex_core::bilibili::parse_playlist_id(&playlist.id),
            Some((opentubex_core::bilibili::PlaylistKind::Series, _))
        )
}

/// What the Rumble session state says on screen. Rumble pages
/// load through a cookie session the renderer cannot inspect
/// (`useSessionCookies` in the source), so loading and failure
/// name the session request, and ready claims only that the page
/// loaded, never that a cookie was kept or sent.
pub fn rumble_session_label(status: &FeedStatus) -> String {
    match status {
        FeedStatus::Loading => tr(
            "Platforms.Rumble Session Loading",
            "Loading Rumble through its session…",
        ),
        FeedStatus::Error(_) => tr(
            "Platforms.Rumble Session Error",
            "The Rumble session request failed.",
        ),
        FeedStatus::Ready => tr("Platforms.Rumble Session Ready", "Rumble page loaded."),
    }
}

/// The error line for a failed external load: the shell's own
/// message when it gave one, else a sentence naming the platform.
/// A blank message or a blank platform (the card list's default,
/// which names none) must not render as a blank alert or as
/// "could not be loaded from .", so both fall back honestly.
pub fn external_load_error_text(platform: &str, message: &str) -> String {
    let message = message.trim();
    if !message.is_empty() {
        // A server or shell error body is not a screenful.
        return clean_display(message, 500);
    }
    let platform = platform.trim();
    if platform.is_empty() {
        tr(
            "Platforms.Load Error Generic",
            "This page could not be loaded.",
        )
    } else {
        tr_format(
            "Platforms.Load Error",
            "This page could not be loaded from {platform}.",
            &[("platform", platform_name(platform))],
        )
    }
}

fn status_view(
    status: &FeedStatus,
    platform: &str,
    on_retry: Option<Callback<()>>,
) -> Option<impl IntoView> {
    match status {
        FeedStatus::Loading => Some(
            view! {
                <p class="externalStatus" role="status">
                    {if platform == "rumble" {
                        rumble_session_label(status)
                    } else {
                        tr("Global.Loading", "Loading…")
                    }}
                </p>
            }
            .into_any(),
        ),
        FeedStatus::Error(message) => {
            let message = external_load_error_text(platform, message);
            let session = (platform == "rumble").then(|| rumble_session_label(status));
            Some(
                view! {
                    <div class="externalStatus" role="alert">
                        {session.map(|label| view! { <p>{label}</p> })}
                        <p>{message}</p>
                        {on_retry.map(|retry| view! {
                            <button type="button" on:click=move |_| retry.run(())>
                                <svg aria-hidden="true" focusable="false" width="16" height="16" viewBox="0 0 16 16">
                                    <path d="M13.5 8a5.5 5.5 0 1 1-1.6-3.9M13.7 1.8v3h-3" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" />
                                </svg>
                                {tr("User Playlists.SinglePlaylistView.Retry", "Retry")}
                            </button>
                        })}
                    </div>
                }
                .into_any(),
            )
        }
        FeedStatus::Ready => None,
    }
}

/// Whether the Load more button renders under a list: only when
/// the shell can load another page, entries are already shown,
/// and either another page exists or the last page load failed,
/// so there is never a dead button, never a pager under an
/// empty, loading, or error body, and a failed page load always
/// keeps its error and retry even if the shell dropped
/// `has_more` while recording the error. Same rule as
/// `external_home_load_more_visible` on the home/search screen.
pub fn external_load_more_visible(
    has_more: bool,
    has_load_error: bool,
    has_callback: bool,
    shown: usize,
) -> bool {
    (has_more || has_load_error) && has_callback && shown > 0
}

/// The Load more button's label: Loading while a page loads and
/// the button is disabled, Retry after a failed page load so
/// the same button plainly retries it, and Load more otherwise.
/// Same rule as `external_home_load_more_label`.
pub fn external_load_more_label(loading_more: bool, load_error: &str) -> String {
    if loading_more {
        tr("Global.Loading", "Loading…")
    } else if !load_error.trim().is_empty() {
        tr("User Playlists.SinglePlaylistView.Retry", "Retry")
    } else {
        tr("Theme Discovery.Load More", "Load more")
    }
}

/// The Load more button under a list whose next page the shell
/// loads (a Twitch live, channel-tab, or category continuation,
/// say): disabled and named Loading while that page loads, so
/// pagination cannot double-fire, and a failed page load shows
/// its error above the button with the loaded entries kept, and
/// the button becomes its Retry even if the shell dropped
/// `has_more` while recording the failure.
fn load_more_view(
    has_more: bool,
    loading_more: bool,
    load_error: &str,
    on_load_more: Option<Callback<()>>,
    shown: usize,
) -> Option<impl IntoView> {
    let load_error = clean_display(load_error.trim(), 500);
    let load_more = external_load_more_visible(
        has_more,
        !load_error.is_empty(),
        on_load_more.is_some(),
        shown,
    )
    .then_some(on_load_more)
    .flatten()?;
    let label = external_load_more_label(loading_more, &load_error);
    Some(view! {
        {(!load_error.is_empty()).then(|| view! {
            <p class="externalLoadMoreError" role="alert">{load_error}</p>
        })}
        <button
            type="button"
            class="externalLoadMore"
            disabled=loading_more
            aria-busy=loading_more.then_some("true")
            on:click=move |_| load_more.run(())
        >
            <svg aria-hidden="true" focusable="false" width="16" height="16" viewBox="0 0 16 16">
                <path d="M3.5 6 8 10.5 12.5 6" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" />
            </svg>
            {label}
        </button>
    })
}

/// One item card: thumbnail and title play it, the author opens its
/// channel, the category opens its category page. An item without a
/// URL renders inert, like the video card without an id.
#[component]
pub fn ExternalItemCard(item: ExternalItem) -> impl IntoView {
    let play = item.play_href();
    let channel = external_channel_href(&item.platform, &item.channel_id);
    let category = external_category_href(&item.platform, &item.category_id);
    let meta = {
        let mut parts = Vec::new();
        if item.is_live {
            parts.push(tr("Global.Live", "Live"));
        }
        if let Some(views) = item.view_count {
            parts.push(format!(
                "{} {}",
                format_count(views),
                tr("Global.Views", "views")
            ));
        }
        if let Some(duration) = item.duration.filter(|_| !item.is_live) {
            parts.push(format_duration(duration));
        }
        parts.join(" · ")
    };
    let title = if item.title.is_empty() {
        tr("Global.Untitled", "Untitled")
    } else {
        item.title.clone()
    };
    let thumb_label = title.clone();
    let thumbnail = https_url(&item.thumbnail);
    // SoundCloud cards carry the site's own play button on the
    // artwork; it starts the persistent bottom bar in place.
    let sc_play = (item.platform == "soundcloud" && !item.url.is_empty())
        .then(|| (item.url.clone(), title.clone()));
    view! {
        <article class="externalItemCard">
            {(!thumbnail.is_empty() || sc_play.is_some()).then(|| {
                let thumb = if thumbnail.is_empty() {
                    ().into_any()
                } else {
                    view! {
                        <img class="externalThumb" src=thumbnail.clone() alt="" loading="lazy" referrerpolicy="no-referrer" />
                    }.into_any()
                };
                let linked = match play.clone() {
                    Some(href) => view! {
                        <a href=href aria-label=thumb_label.clone()>{thumb}</a>
                    }.into_any(),
                    None => thumb,
                };
                match sc_play.clone() {
                    Some((url, title)) => view! {
                        <span class="scCardThumbWrap">
                            {linked}
                            <super::soundcloud_player::ScCardPlayButton url=url title=title/>
                        </span>
                    }.into_any(),
                    None => linked,
                }
            })}
            <h3 class="externalItemTitle">
                {match play {
                    Some(href) => view! { <a href=href>{title}</a> }.into_any(),
                    None => view! { <span>{title}</span> }.into_any(),
                }}
            </h3>
            {(!item.author.is_empty()).then(|| {
                let author = item.author.clone();
                match channel {
                    Some(href) => view! {
                        <p class="externalItemAuthor"><a href=href>{author}</a></p>
                    }.into_any(),
                    None => view! { <p class="externalItemAuthor">{author}</p> }.into_any(),
                }
            })}
            {(!meta.is_empty()).then(|| view! { <p class="externalItemMeta">{meta}</p> })}
            {(!item.category.is_empty()).then(|| {
                let name = item.category.clone();
                match category {
                    Some(href) => view! {
                        <p class="externalItemCategory"><a href=href>{name}</a></p>
                    }.into_any(),
                    None => view! { <p class="externalItemCategory">{name}</p> }.into_any(),
                }
            })}
        </article>
    }
}

/// The list, or the empty state once settled. While loading or
/// after an error with nothing loaded, `status_view` alone speaks:
/// "nothing here yet" would claim an answer nobody gave. Entries
/// already loaded stay visible under either status, as in Vue.
fn item_list(items: Vec<ExternalItem>, empty: String, status: &FeedStatus) -> AnyView {
    if items.is_empty() {
        if *status == FeedStatus::Ready {
            view! { <p class="externalEmpty" role="status">{empty}</p> }.into_any()
        } else {
            ().into_any()
        }
    } else {
        view! {
            <ul class="externalItemList">
                {items.into_iter().map(|item| view! {
                    <li><ExternalItemCard item=item /></li>
                }).collect_view()}
            </ul>
        }
        .into_any()
    }
}

/// A Bilibili series' episodes, newest first as loaded, each
/// numbered from the series total when it is known. A partial
/// page says how much of the series it shows; while loading or
/// after an error with nothing loaded, the status above speaks
/// and no empty claim is made here.
fn series_episode_list(
    items: Vec<ExternalItem>,
    total: Option<i64>,
    status: &FeedStatus,
) -> AnyView {
    let shown = items.len();
    let partial = total.filter(|total| *total > shown as i64).map(|total| {
        tr_format(
            "Platforms.Episodes Shown",
            "Showing {shown} of {total} episodes.",
            &[("shown", &shown.to_string()), ("total", &total.to_string())],
        )
    });
    view! {
        <section class="externalEpisodes">
            <h3>{tr("Platforms.Episodes", "Episodes")}</h3>
            {partial.map(|text| view! { <p class="externalItemMeta">{text}</p> })}
            {if items.is_empty() {
                if *status == FeedStatus::Ready {
                    view! { <p class="externalEmpty" role="status">{empty_text()}</p> }.into_any()
                } else {
                    ().into_any()
                }
            } else {
                view! {
                    <ol class="externalEpisodeList">
                        {items.into_iter().enumerate().map(|(index, item)| {
                            let label = bilibili_episode_number(total, index, shown).map(|number| {
                                tr_format(
                                    "Platforms.Episode Number",
                                    "Episode {number}",
                                    &[("number", &number.to_string())],
                                )
                            });
                            view! {
                                <li class="externalEpisode">
                                    {label.map(|label| view! {
                                        <p class="externalEpisodeNumber">{label}</p>
                                    })}
                                    <ExternalItemCard item=item />
                                </li>
                            }
                        }).collect_view()}
                    </ol>
                }
                .into_any()
            }}
        </section>
    }
    .into_any()
}

/// One card in a mixed external list: a video/track/clip, a
/// channel, or a playlist. Each kind navigates to its own route;
/// a card that cannot name its target (no URL, no platform/id)
/// renders inert instead of linking somewhere wrong. In
/// particular a playlist card never falls back to the media
/// route, which would try to play the playlist page.
#[derive(Clone, Debug, PartialEq)]
pub enum ExternalCard {
    Item(ExternalItem),
    Channel(ExternalChannel),
    Playlist(ExternalPlaylist),
}

impl ExternalCard {
    /// The route a click on this card opens.
    pub fn href(&self) -> Option<String> {
        match self {
            Self::Item(item) => item.play_href(),
            Self::Channel(channel) => external_channel_href(&channel.platform, &channel.id),
            Self::Playlist(playlist) => external_playlist_href(&playlist.platform, &playlist.id),
        }
    }

    /// One `{kind, item|channel|playlist}` result, the shape the
    /// platform search answers use; an unknown kind or a missing
    /// member drops the card.
    pub fn from_value(doc: &Value) -> Option<Self> {
        match doc.get("kind").and_then(Value::as_str)? {
            "item" => doc
                .get("item")
                .map(|item| Self::Item(ExternalItem::from_value(item))),
            "channel" => doc
                .get("channel")
                .map(|channel| Self::Channel(ExternalChannel::from_value(channel))),
            "playlist" => doc
                .get("playlist")
                .map(|playlist| Self::Playlist(ExternalPlaylist::from_value(playlist))),
            _ => None,
        }
    }
}

pub fn cards_from_value(doc: &Value) -> Vec<ExternalCard> {
    doc.as_array()
        .map(|items| {
            items
                .iter()
                .take(MAX_EXTERNAL_LIST)
                .filter_map(ExternalCard::from_value)
                .collect()
        })
        .unwrap_or_default()
}

fn card_thumb(href: &Option<String>, src: &str, label: &str, class: &'static str) -> AnyView {
    // Model fields are public; only an https image without
    // credentials is contacted, whatever a caller put there.
    let src = https_url(src);
    if src.is_empty() {
        return ().into_any();
    }
    let thumb =
        view! { <img class=class src=src alt="" loading="lazy" referrerpolicy="no-referrer" /> };
    match href {
        Some(href) => view! {
            <a href=href.clone() aria-label=label.to_owned()>{thumb}</a>
        }
        .into_any(),
        None => thumb.into_any(),
    }
}

fn card_heading(href: Option<String>, title: String) -> AnyView {
    view! {
        <h3 class="externalItemTitle">
            {match href {
                Some(href) => view! { <a href=href>{title}</a> }.into_any(),
                None => view! { <span>{title}</span> }.into_any(),
            }}
        </h3>
    }
    .into_any()
}

/// One channel card: avatar and name open the channel page.
#[component]
pub fn ExternalChannelCard(channel: ExternalChannel) -> impl IntoView {
    let href = external_channel_href(&channel.platform, &channel.id);
    let title = if channel.name.is_empty() {
        platform_name(&channel.platform).to_owned()
    } else {
        channel.name.clone()
    };
    view! {
        <article class="externalItemCard externalChannelCard">
            {card_thumb(&href, &channel.avatar, &title, "externalAvatar")}
            {card_heading(href, title)}
            <p class="externalPlatform">{platform_name(&channel.platform).to_owned()}</p>
            {channel.follower_count.map(|followers| view! {
                <p class="externalItemMeta">
                    {format!("{} {}", format_count(followers), tr("Channel.Followers", "followers"))}
                </p>
            })}
        </article>
    }
}

/// One playlist card: thumbnail and title open the playlist page,
/// the author opens its channel.
#[component]
pub fn ExternalPlaylistCard(playlist: ExternalPlaylist) -> impl IntoView {
    let href = external_playlist_href(&playlist.platform, &playlist.id);
    let channel = external_channel_href(&playlist.platform, &playlist.channel_id);
    let title = if playlist.title.is_empty() {
        tr("Global.Untitled", "Untitled")
    } else {
        playlist.title.clone()
    };
    view! {
        <article class="externalItemCard externalPlaylistCard">
            {card_thumb(&href, &playlist.thumbnail, &title, "externalThumb")}
            {card_heading(href, title)}
            {(!playlist.author.is_empty()).then(|| {
                let author = playlist.author.clone();
                match channel {
                    Some(href) => view! {
                        <p class="externalItemAuthor"><a href=href>{author}</a></p>
                    }.into_any(),
                    None => view! { <p class="externalItemAuthor">{author}</p> }.into_any(),
                }
            })}
            {playlist.item_count.map(|count| view! {
                <p class="externalItemMeta">
                    {format!("{} {}", format_count(count), tr("Global.Videos", "videos"))}
                </p>
            })}
        </article>
    }
}

/// The card for one mixed-list entry, whichever kind it is.
#[component]
pub fn ExternalCardView(card: ExternalCard) -> impl IntoView {
    match card {
        ExternalCard::Item(item) => view! { <ExternalItemCard item=item /> }.into_any(),
        ExternalCard::Channel(channel) => {
            view! { <ExternalChannelCard channel=channel /> }.into_any()
        }
        ExternalCard::Playlist(playlist) => {
            view! { <ExternalPlaylistCard playlist=playlist /> }.into_any()
        }
    }
}

/// Mixed cards, or the empty state once settled; same honesty
/// rule as [`item_list`]: while loading or after an error with
/// nothing loaded the status alone speaks, and cards already
/// loaded stay visible under either status.
fn card_list(cards: Vec<ExternalCard>, empty: String, status: &FeedStatus) -> AnyView {
    if cards.is_empty() {
        if *status == FeedStatus::Ready {
            view! { <p class="externalEmpty" role="status">{empty}</p> }.into_any()
        } else {
            ().into_any()
        }
    } else {
        view! {
            <ul class="externalItemList">
                {cards.into_iter().map(|card| view! {
                    <li><ExternalCardView card=card /></li>
                }).collect_view()}
            </ul>
        }
        .into_any()
    }
}

/// A standalone mixed external list (search or browse results)
/// with its loading/error/empty states. Screens that already
/// render their own status use the same cards through
/// `card_list` instead, so the status never speaks twice.
#[component]
pub fn ExternalCardList(
    cards: Vec<ExternalCard>,
    #[prop(default = FeedStatus::Ready)] status: FeedStatus,
    #[prop(optional)] on_retry: Option<Callback<()>>,
    // Platform named in the load-error text; empty names none.
    #[prop(default = String::new())] platform: String,
) -> impl IntoView {
    let busy = (status == FeedStatus::Loading).to_string();
    view! {
        <section class="externalCardList" aria-busy=busy>
            {status_view(&status, &platform, on_retry)}
            {card_list(cards, empty_text(), &status)}
        </section>
    }
}

/// "Open on {platform}" (`Platforms.Open Website`), the original
/// page one anchor away; nothing without a URL.
fn original_link(url: &str, platform: &str) -> Option<impl IntoView> {
    let url = https_url(url);
    (!url.is_empty()).then(|| {
        let label = tr_format(
            "Platforms.Open Website",
            "Open on {platform}",
            &[("platform", platform_name(platform))],
        );
        view! {
            <p><a href=url target="_blank" rel="noreferrer">{label}</a></p>
        }
    })
}

fn empty_text() -> String {
    tr("Platforms.Empty Tab", "There is nothing here yet.")
}

/// External channel page: header, description, its items. Tabs and
/// following stay with the shell until their data is wired.
#[component]
pub fn ExternalChannelScreen(
    channel: ExternalChannel,
    items: Vec<ExternalItem>,
    #[prop(default = FeedStatus::Ready)] status: FeedStatus,
    #[prop(optional)] on_retry: Option<Callback<()>>,
    // Tab the shell loaded `items` for; None means the first tab.
    #[prop(optional)] active_tab: Option<String>,
    // Present only when the shell can load another tab; without it
    // no tab bar renders, rather than tabs that do nothing.
    #[prop(optional)] on_tab: Option<Callback<String>>,
    // Playlists/channels for tabs that list those instead of
    // videos (the playlists tab); empty when the shell only
    // loaded items, which keeps the old rendering unchanged.
    #[prop(default = Vec::new())] playlists: Vec<ExternalPlaylist>,
    #[prop(default = Vec::new())] channels: Vec<ExternalChannel>,
    // Next page of the active tab, when the shell holds a
    // continuation for it (a Twitch channel tab, say); without
    // `on_load_more` no button renders. See `load_more_view`.
    #[prop(default = false)] has_more: bool,
    #[prop(default = false)] loading_more: bool,
    #[prop(default = String::new())] load_error: String,
    #[prop(optional)] on_load_more: Option<Callback<()>>,
) -> impl IntoView {
    let heading = if channel.name.is_empty() {
        platform_name(&channel.platform).to_owned()
    } else {
        channel.name.clone()
    };
    let tabs: Vec<&'static str> = platform_meta(&channel.platform)
        .map_or(&[][..], |meta| meta.channel_tabs)
        .to_vec();
    let active = active_tab
        .filter(|tab| tabs.contains(&tab.as_str()))
        .unwrap_or_else(|| tabs.first().copied().unwrap_or_default().to_owned());
    let busy = (status == FeedStatus::Loading).to_string();
    let shown = items.len() + playlists.len() + channels.len();
    let resolved_permalink = soundcloud_resolved_permalink(&channel);
    let rumble_ready = channel.platform == "rumble" && status == FeedStatus::Ready;
    view! {
        <section class="externalChannelPage" aria-busy=busy data-platform=channel.platform.clone()>
            <h2>{heading.clone()}</h2>
            <p class="externalPlatform">{platform_name(&channel.platform).to_owned()}</p>
            {resolved_permalink.map(|permalink| {
                let page = format!(
                    "soundcloud.com/{}",
                    permalink.strip_prefix('@').unwrap_or(&permalink)
                );
                let label = tr_format(
                    "Platforms.Resolved Permalink",
                    "Resolved permalink: {page} (ID {id})",
                    &[("page", &page), ("id", &channel.id)],
                );
                view! {
                    <p class="externalResolvedPermalink">
                        <a href=https_url(&channel.url) target="_blank" rel="noreferrer">{label}</a>
                    </p>
                }
            })}
            {rumble_ready.then(|| view! {
                <p class="externalStatus" role="status">
                    {rumble_session_label(&FeedStatus::Ready)}
                </p>
            })}
            {(!https_url(&channel.avatar).is_empty()).then(|| view! {
                <img class="externalAvatar" src=https_url(&channel.avatar) alt="" loading="lazy" referrerpolicy="no-referrer" />
            })}
            {channel.follower_count.map(|followers| view! {
                <p class="externalFollowers">
                    {format!("{} {}", format_count(followers), tr("Channel.Followers", "followers"))}
                </p>
            })}
            {(!channel.description.is_empty()).then(|| view! {
                <p class="externalDescription">{channel.description.clone()}</p>
            })}
            {original_link(&channel.url, &channel.platform)}
            {(tabs.len() > 1 && on_tab.is_some()).then(|| {
                let on_tab = on_tab.unwrap();
                view! {
                    <div role="tablist" aria-label=heading.clone()>
                        {tabs.iter().map(|tab| {
                            let label = match *tab {
                                "videos" => tr("Global.Videos", "Videos"),
                                "tracks" => tr("Platforms.Tracks", "Tracks"),
                                "clips" => tr("Subscriptions.Platforms.Clips", "Clips"),
                                "playlists" => tr("Platforms.Playlists", "Playlists"),
                                other => other.to_owned(),
                            };
                            let tab = (*tab).to_owned();
                            let selected = (tab == active).to_string();
                            view! {
                                <button
                                    role="tab"
                                    aria-selected=selected
                                    on:click=move |_| on_tab.run(tab.clone())
                                >
                                    {label}
                                </button>
                            }
                        }).collect_view()}
                    </div>
                }
            })}
            {status_view(&status, &channel.platform, on_retry)}
            {card_list(
                items
                    .into_iter()
                    .map(ExternalCard::Item)
                    .chain(playlists.into_iter().map(ExternalCard::Playlist))
                    .chain(channels.into_iter().map(ExternalCard::Channel))
                    .collect(),
                empty_text(),
                &status,
            )}
            {load_more_view(has_more, loading_more, &load_error, on_load_more, shown)}
        </section>
    }
}

/// External playlist page: header and its items in playlist order.
#[component]
pub fn ExternalPlaylistScreen(
    playlist: ExternalPlaylist,
    items: Vec<ExternalItem>,
    #[prop(default = FeedStatus::Ready)] status: FeedStatus,
    #[prop(optional)] on_retry: Option<Callback<()>>,
) -> impl IntoView {
    let heading = if playlist.title.is_empty() {
        platform_name(&playlist.platform).to_owned()
    } else {
        playlist.title.clone()
    };
    let busy = (status == FeedStatus::Loading).to_string();
    view! {
        <section class="externalPlaylistPage" aria-busy=busy data-platform=playlist.platform.clone()>
            <h2>{heading.clone()}</h2>
            <p class="externalPlatform">{platform_name(&playlist.platform).to_owned()}</p>
            {(!https_url(&playlist.thumbnail).is_empty()).then(|| view! {
                <img class="externalThumb" src=https_url(&playlist.thumbnail) alt="" loading="lazy" referrerpolicy="no-referrer" />
            })}
            {(!playlist.author.is_empty()).then(|| {
                let author = playlist.author.clone();
                match external_channel_href(&playlist.platform, &playlist.channel_id) {
                    Some(href) => view! {
                        <p class="externalItemAuthor"><a href=href>{author}</a></p>
                    }.into_any(),
                    None => view! { <p class="externalItemAuthor">{author}</p> }.into_any(),
                }
            })}
            {playlist.item_count.map(|count| view! {
                <p class="externalItemMeta">
                    {format!("{} {}", format_count(count), tr("Global.Videos", "videos"))}
                </p>
            })}
            {original_link(&playlist.url, &playlist.platform)}
            {status_view(&status, &playlist.platform, on_retry)}
            {if is_bilibili_series(&playlist) {
                series_episode_list(items, playlist.item_count, &status)
            } else {
                item_list(items, empty_text(), &status)
            }}
        </section>
    }
}

/// External category page: header and the streams or videos in it.
#[component]
pub fn ExternalCategoryScreen(
    category: ExternalCategory,
    items: Vec<ExternalItem>,
    #[prop(default = FeedStatus::Ready)] status: FeedStatus,
    #[prop(optional)] on_retry: Option<Callback<()>>,
    // Next page of the category, when the shell holds a
    // continuation for it (a Twitch category, say); without
    // `on_load_more` no button renders. See `load_more_view`.
    #[prop(default = false)] has_more: bool,
    #[prop(default = false)] loading_more: bool,
    #[prop(default = String::new())] load_error: String,
    #[prop(optional)] on_load_more: Option<Callback<()>>,
) -> impl IntoView {
    let heading = if category.name.is_empty() {
        platform_name(&category.platform).to_owned()
    } else {
        category.name.clone()
    };
    let busy = (status == FeedStatus::Loading).to_string();
    let shown = items.len();
    view! {
        <section class="externalCategoryPage" aria-busy=busy data-platform=category.platform.clone()>
            <h2>{heading.clone()}</h2>
            <p class="externalPlatform">{platform_name(&category.platform).to_owned()}</p>
            {(!https_url(&category.thumbnail).is_empty()).then(|| view! {
                <img class="externalThumb" src=https_url(&category.thumbnail) alt="" loading="lazy" referrerpolicy="no-referrer" />
            })}
            {category.viewer_count.map(|viewers| view! {
                <p class="externalItemMeta">
                    {format!("{} {}", format_count(viewers), tr("Twitch Page.Viewers", "viewers"))}
                </p>
            })}
            {(!category.description.is_empty()).then(|| view! {
                <p class="externalDescription">{category.description.clone()}</p>
            })}
            {original_link(&category.url, &category.platform)}
            {status_view(&status, &category.platform, on_retry)}
            {item_list(items, empty_text(), &status)}
            {load_more_view(has_more, loading_more, &load_error, on_load_more, shown)}
        </section>
    }
}

/// Play-button state on the external media page. `Requested` means
/// the shell's `on_play` took the command; nothing here claims the
/// bridge accepted it or that anything is playing, because no host
/// acknowledgement reaches this screen.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum ExternalPlayState {
    #[default]
    Idle,
    Requested,
    Error(String),
}

/// Why one item cannot play here, named plainly instead of a
/// generic failure: a Bilibili live room has no embed this build
/// can frame (its videos do) and its stream only resolves
/// through the live API at play time, a media.ccc.de page that
/// is not a talk has no player, and anything else names its
/// platform. The original page stays linked under the error
/// either way.
pub fn external_unsupported_message(item: &ExternalItem) -> String {
    let host = site_page(&item.url, false, |_| true).map(|page| page.host);
    match host.as_deref() {
        Some("live.bilibili.com") => "Bilibili live rooms resolve their stream through \
             the live API when playback starts; open the original page to watch."
            .to_owned(),
        Some("media.ccc.de" | "www.media.ccc.de") => {
            "Only media.ccc.de talk pages can be played here; \
             open the original page instead."
                .to_owned()
        }
        _ if item.platform.is_empty() => "This media cannot be played in this build yet; \
             open the original page instead."
            .to_owned(),
        _ => format!(
            "This {} media cannot be played in this build yet; \
             open the original page instead.",
            platform_name(&item.platform)
        ),
    }
}

/// The `loadExternal` command for one item, built through the Rust
/// player so its URL checks and state stay the single source: the
/// page address first resolves the way the external player screen
/// resolves it (platform embed, direct media file, or honestly
/// unsupported), then [`Player::load_from_external`] turns that
/// source into the command. `parent_host` is this build's hostname,
/// which Twitch embeds require; `start_seconds` is the route
/// timestamp. An item page that names no playable source is an
/// error, never a guessed load of the page itself as a stream.
pub fn external_load_command(
    item: &ExternalItem,
    parent_host: &str,
    start_seconds: f64,
) -> Result<BridgeCommand, String> {
    external_player_load(item, parent_host, start_seconds).map(|(_, command)| command)
}

/// [`external_load_command`] keeping the loaded [`Player`], so the
/// screen's bridge events drive the state that issued the load.
fn external_player_load(
    item: &ExternalItem,
    parent_host: &str,
    start_seconds: f64,
) -> Result<(Player, BridgeCommand), String> {
    if item.url.trim().is_empty() {
        return Err("external media has no URL to play".to_owned());
    }
    // The embed plan, not the raw derivation: the bridge load
    // gets the same allowlist check and the same media.ccc.de
    // embed the iframe UI renders.
    let doc = match external_embed_plan(&item.platform, &item.url, parent_host, start_seconds) {
        ExternalPlayback::Embed { src } => json!({ "embedUrl": src }),
        ExternalPlayback::Native { src, .. } => {
            // The native source carries the start as a `#t=` media
            // fragment for a plain element; the command carries it
            // as `startTime`, so the fragment comes back off.
            let fragment = format!("#t={}", start_seconds.max(0.0) as u64);
            json!({ "directUrl": src.strip_suffix(&fragment).unwrap_or(&src) })
        }
        ExternalPlayback::Unsupported => {
            return Err(external_unsupported_message(item));
        }
    };
    let video_id = if item.id.trim().is_empty() {
        item.url.as_str()
    } else {
        item.id.as_str()
    };
    let mut player = Player::new();
    let command = player
        .load_from_external(video_id, &doc, start_seconds, true)?
        .into_iter()
        .next()
        .ok_or_else(|| "external media produced no load command".to_owned())?;
    Ok((player, command))
}

/// Whether this item is a Rumble watch page, whose embed ID the
/// page address does not carry: the embed lives only in the page
/// itself, so playback resolves it through the session fetch
/// (challenge included) instead of guessing from the slug.
pub fn rumble_watch_page(item: &ExternalItem) -> bool {
    (item.platform == "rumble" || item.platform.is_empty())
        && opentubex_core::rumble_parse_helpers::parse_video_link(Some(&item.url)).is_some()
}

/// The embed address a Rumble watch page names for itself: the
/// `embedUrl` of its structured data first, then the
/// `Rumble("play", { video: "..." })` script the page player
/// boots from. Only a Rumble embed ID made of the characters
/// Rumble mints is rebuilt; anything else is `None`, never a
/// framed address the page merely mentioned.
pub fn rumble_embed_url_from_page(html: &str) -> Option<String> {
    // An embed ID may carry a channel prefix (`u4ab.v9xyz8`);
    // the tail is the video, as yt-dlp's Rumble extractor reads it.
    let embed = |id: &str| {
        let (prefix, tail) = match id.split_once('.') {
            Some((prefix, tail)) => (Some(prefix), tail),
            None => (None, id),
        };
        let token = |part: &str| {
            !part.is_empty()
                && part.len() <= 32
                && part.bytes().all(|byte| byte.is_ascii_alphanumeric())
        };
        (token(tail) && prefix.is_none_or(token))
            .then(|| format!("https://rumble.com/embed/{tail}/"))
    };
    // `"embedUrl": "https://rumble.com/embed/<id>"`, slashes
    // possibly JSON-escaped.
    let mut rest = html;
    while let Some(at) = rest.find("embedUrl") {
        rest = &rest[at + "embedUrl".len()..];
        // The colon and the quoted address sit right after the
        // key in structured data; searching the whole rest for
        // each mention is quadratic on a crafted page.
        let mut window = rest.len().min(32);
        while !rest.is_char_boundary(window) {
            window -= 1;
        }
        let Some(colon) = rest[..window].find(':') else {
            continue;
        };
        let value = rest[colon + 1..].trim_start();
        let Some(quoted) = value.strip_prefix('"').or_else(|| value.strip_prefix('\'')) else {
            continue;
        };
        let quote = value.chars().next().unwrap_or('"');
        let mut window = quoted.len().min(200);
        while !quoted.is_char_boundary(window) {
            window -= 1;
        }
        let Some(end) = quoted[..window].find(quote) else {
            continue;
        };
        let url = quoted[..end].replace("\\/", "/");
        for host in ["https://rumble.com/embed/", "https://www.rumble.com/embed/"] {
            if let Some(id) = url.strip_prefix(host) {
                let id = id.split(['/', '?', '#']).next().unwrap_or_default();
                if let Some(embed) = embed(id) {
                    return Some(embed);
                }
            }
        }
    }
    // `Rumble("play", { video: "<id>" })` in the page's scripts.
    let mut rest = html;
    while let Some(at) = rest.find("Rumble(") {
        rest = &rest[at + "Rumble(".len()..];
        let mut end = rest.len().min(300);
        while !rest.is_char_boundary(end) {
            end -= 1;
        }
        let window = &rest[..end];
        if !window.contains("\"play\"") && !window.contains("'play'") {
            continue;
        }
        let Some(video) = window.find("video") else {
            continue;
        };
        let after = &window[video + "video".len()..];
        let Some(colon) = after.find(':') else {
            continue;
        };
        let value = after[colon + 1..].trim_start();
        let Some(quoted) = value.strip_prefix('"').or_else(|| value.strip_prefix('\'')) else {
            continue;
        };
        let quote = value.chars().next().unwrap_or('"');
        let Some(end) = quoted.find(quote) else {
            continue;
        };
        if let Some(embed) = embed(&quoted[..end]) {
            return Some(embed);
        }
    }
    None
}

/// Playback load for a Rumble watch page once its HTML arrived:
/// the page's own embed through the same load path as every
/// other embed. A page naming no embed is an honest error.
pub fn rumble_embed_load(
    item: &ExternalItem,
    html: &str,
    start_seconds: f64,
) -> Result<(Player, BridgeCommand), String> {
    let embed = rumble_embed_url_from_page(html)
        .ok_or_else(|| "this Rumble page names no embed this build can play".to_owned())?;
    if !embed_src_allowed("rumble", &item.url, &embed) {
        return Err("this Rumble page names no embed this build can play".to_owned());
    }
    let mut resolved = item.clone();
    resolved.platform = "rumble".to_owned();
    resolved.url = embed;
    external_player_load(&resolved, "", start_seconds)
}

/// The room ID of a Bilibili live page (`live.bilibili.com/<id>`,
/// or the `/blanc/<id>` form), the one external page with no
/// embed to derive: its stream address comes from the live API
/// at play time, like a Rumble watch page's embed comes from
/// the page. Anything else is `None`, never a guessed room.
pub fn bilibili_live_room_id(item: &ExternalItem) -> Option<String> {
    if item.platform != "bilibili" && !item.platform.is_empty() {
        return None;
    }
    let page = site_page(&item.url, false, |host| host == "live.bilibili.com")?;
    let id = page
        .pathname
        .strip_prefix("/blanc/")
        .unwrap_or(page.pathname.trim_start_matches('/'));
    let id = id.trim_end_matches('/');
    (!id.is_empty()
        && id.len() <= 20
        && id.bytes().all(|byte| byte.is_ascii_digit())
        && !id.starts_with('0'))
    .then(|| id.to_owned())
}

/// The unsigned live play-info request for one room, on the
/// `api.live.bilibili.com` host the shell proxy already
/// allowlists: every protocol/format/codec the API offers, at
/// source quality (`qn=10000`), so the parser below can pick
/// the HLS rendition. The shape is yt-dlp's BiliLive extractor
/// (`xlive/web-room/v2/index/getRoomPlayInfo`); no account,
/// cookie or signature is involved.
pub fn bilibili_live_play_info_url(room_id: &str) -> String {
    format!(
        "https://api.live.bilibili.com/xlive/web-room/v2/index/getRoomPlayInfo\
         ?room_id={room_id}&protocol=0,1&format=0,1,2&codec=0,1&qn=10000\
         &platform=web&ptype=8&mask=0&no_playurl=0"
    )
}

/// The HLS stream address in one `getRoomPlayInfo` answer:
/// `data.playurl_info.playurl.stream[].format[]` where
/// `format_name` is `ts` (the HLS rendition; `flv`/`fmp4`
/// cannot play as a direct source here), each codec's address
/// being `url_info[].host + base_url + url_info[].extra`.
/// AVC wins over HEVC (browser support), then the highest
/// quality up to source (`qn=10000`). A refused, offline or
/// HLS-less answer is an honest error naming why, never a
/// guessed stream. Pure: the caller fetches through
/// [`fetch_external_shell_get`], so the shell proxy carries
/// the request and the plain web gets its real failure.
pub fn bilibili_live_hls_url(doc: &Value) -> Result<String, String> {
    let code = doc
        .get("code")
        .and_then(Value::as_i64)
        .ok_or_else(|| "Bilibili live answer carried no code".to_owned())?;
    if code != 0 {
        let message = doc
            .get("message")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|message| !message.is_empty())
            .map(|message| clean_display(message, 200));
        return Err(match message {
            Some(message) => format!("Bilibili live API refused the stream: {message}"),
            None => format!("Bilibili live API refused the stream (code {code})"),
        });
    }
    let data = doc
        .get("data")
        .filter(|data| data.is_object())
        .ok_or_else(|| "Bilibili live answer carried no data".to_owned())?;
    if data.get("live_status").and_then(Value::as_i64) == Some(0) {
        return Err("This Bilibili room is not live right now.".to_owned());
    }
    let streams = data
        .pointer("/playurl_info/playurl/stream")
        .and_then(Value::as_array)
        .ok_or_else(|| "This Bilibili room names no playable stream right now.".to_owned())?;
    let mut best: Option<((bool, bool, i64), String)> = None;
    for format in streams
        .iter()
        .filter_map(|stream| stream.get("format").and_then(Value::as_array))
        .flatten()
        .filter(|format| format.get("format_name").and_then(Value::as_str) == Some("ts"))
    {
        for codec in format
            .get("codec")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let Some(base_url) = codec.get("base_url").and_then(Value::as_str) else {
                continue;
            };
            if !base_url.starts_with('/') || base_url.starts_with("//") {
                continue;
            }
            let qn = codec.get("current_qn").and_then(Value::as_i64).unwrap_or(0);
            let rank = (
                codec.get("codec_name").and_then(Value::as_str) == Some("avc"),
                qn <= 10_000,
                qn.min(10_000),
            );
            for url_info in codec
                .get("url_info")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                let (Some(host), Some(extra)) = (
                    url_info.get("host").and_then(Value::as_str),
                    url_info.get("extra").and_then(Value::as_str),
                ) else {
                    continue;
                };
                if !host.starts_with("https://")
                    || !(extra.is_empty() || extra.starts_with('?'))
                    || [host, base_url, extra].iter().any(|part| {
                        part.chars()
                            .any(|c| c.is_whitespace() || c.is_control() || c == '\\')
                    })
                {
                    continue;
                }
                let url = format!("{host}{base_url}{extra}");
                // No credentials or port smuggled in the host
                // part, as at every other URL boundary here, and
                // the stream host is a public name: an IP literal,
                // `localhost`, or a single label would point the
                // player at the local network, not a CDN.
                // Strict DNS labels: a trailing dot, a percent
                // escape, or a non-ASCII dot would let the URL
                // parser read `127.0.0.1.` / `%31%32%37.0.0.1`
                // as loopback past the checks below, and a
                // numeric last label is an IP form, not a CDN.
                let public_host = site_page(&url, false, |_| true).is_some_and(|page| {
                    let labels: Vec<&str> = page.host.split('.').collect();
                    labels.len() >= 2
                        && labels.iter().all(|label| {
                            !label.is_empty()
                                && label.len() <= 63
                                && !label.starts_with('-')
                                && !label.ends_with('-')
                                && label
                                    .bytes()
                                    .all(|b| b.is_ascii_alphanumeric() || b == b'-')
                        })
                        && !labels
                            .last()
                            .is_some_and(|last| last.bytes().all(|b| b.is_ascii_digit()))
                        && page.host != "localhost"
                        && !page.host.ends_with(".local")
                        && !page.host.ends_with(".localhost")
                        && page.host.parse::<std::net::IpAddr>().is_err()
                });
                if !public_host {
                    continue;
                }
                if best.as_ref().is_none_or(|(held, _)| rank > *held) {
                    best = Some((rank, url));
                }
            }
        }
    }
    best.map(|(_, url)| url)
        .ok_or_else(|| "This Bilibili room names no HLS stream this build can play.".to_owned())
}

/// Playback load for a Bilibili live room once its play-info
/// answer arrived: the HLS address as a direct source through
/// the Rust player (`playback_source_from_external`), marked
/// live. Start time is meaningless for a live edge and the
/// player command still carries the route's, as for embeds.
pub fn bilibili_live_load(
    item: &ExternalItem,
    doc: &Value,
    start_seconds: f64,
) -> Result<(Player, BridgeCommand), String> {
    if bilibili_live_room_id(item).is_none() {
        return Err(external_unsupported_message(item));
    }
    let url = bilibili_live_hls_url(doc)?;
    let video_id = if item.id.trim().is_empty() {
        item.url.as_str()
    } else {
        item.id.as_str()
    };
    let doc = json!({
        "directUrl": url,
        "mimeType": "application/x-mpegURL",
        "isLive": true,
    });
    let mut player = Player::new();
    let command = player
        .load_from_external(video_id, &doc, start_seconds, true)?
        .into_iter()
        .next()
        .ok_or_else(|| "Bilibili live stream produced no load command".to_owned())?;
    Ok((player, command))
}

/// Playback load for a PeerTube video from its instance API
/// document: the HLS playlist (or largest MP4) as a direct
/// source, which plays even on instances that frame-block
/// their embed. No stream in the document is an honest error;
/// the caller falls back to the embed.
pub fn peertube_load(
    item: &ExternalItem,
    doc: &Value,
    start_seconds: f64,
) -> Result<(Player, BridgeCommand), String> {
    if peertube_media_target(&item.url).is_none() {
        return Err(external_unsupported_message(item));
    }
    let url = peertube_stream_url(doc)
        .ok_or_else(|| "this PeerTube video names no stream this build can play".to_owned())?;
    let mime = if url.contains(".m3u8") {
        "application/x-mpegURL"
    } else {
        "video/mp4"
    };
    let video_id = if item.id.trim().is_empty() {
        item.url.as_str()
    } else {
        item.id.as_str()
    };
    let doc = json!({
        "directUrl": url,
        "mimeType": mime,
        "isLive": false,
    });
    let mut player = Player::new();
    let command = player
        .load_from_external(video_id, &doc, start_seconds, true)?
        .into_iter()
        .next()
        .ok_or_else(|| "PeerTube stream produced no load command".to_owned())?;
    Ok((player, command))
}

/// The video id a Dailymotion page names, or `None` for
/// anything else. The embed needs the site owner's Player ID
/// and answers 403 without one (verified 28 Dec 2026), so the
/// plain web plays the HLS master a small proxy on the
/// nazuaf.com hosting fetches from the public player metadata
/// (`relay/dailymotion-proxy-snippet.php`); the manifest
/// director refuses this site's own egress, and dmcdn variant
/// playlists ride the same-origin stream relay.
pub fn dailymotion_video_id(url: &str) -> Option<String> {
    let page = site_page(url, false, |host| {
        matches!(host, "dailymotion.com" | "www.dailymotion.com" | "dai.ly")
    })?;
    let id = if page.host == "dai.ly" {
        page.pathname.strip_prefix('/')?.trim_end_matches('/')
    } else {
        page.pathname
            .strip_prefix("/video/")?
            .trim_end_matches('/')
            .split('_')
            .next()?
    };
    opentubex_core::dailymotion::is_xid(Some(id)).then(|| id.to_ascii_lowercase())
}

/// Playback load for a Dailymotion video on the plain web: the
/// hosting proxy's master playlist as a direct HLS source
/// through the Rust player, like PeerTube's.
pub fn dailymotion_load(
    item: &ExternalItem,
    start_seconds: f64,
) -> Result<(Player, BridgeCommand), String> {
    let id = dailymotion_video_id(&item.url).ok_or_else(|| external_unsupported_message(item))?;
    let video_id = if item.id.trim().is_empty() {
        item.url.as_str()
    } else {
        item.id.as_str()
    };
    let doc = json!({
        "directUrl": format!("https://nazuaf.com/wp-json/yt-uji/v1/dailymotion/{id}"),
        "mimeType": "application/x-mpegURL",
        "isLive": item.is_live,
    });
    let mut player = Player::new();
    let command = player
        .load_from_external(video_id, &doc, start_seconds, true)?
        .into_iter()
        .next()
        .ok_or_else(|| "Dailymotion stream produced no load command".to_owned())?;
    Ok((player, command))
}

/// Where the external screen's bridge commands go. The shell's
/// `on_play` wins when given (it may queue or route them itself);
/// with only the mount callback the screen dispatches to the bridge
/// directly, like `WatchShell`; with neither, nothing can accept a
/// command and play must say so.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExternalDispatch {
    Shell,
    Bridge,
    NotWired,
}

pub fn external_dispatch(on_play: bool, on_player_bridge: bool) -> ExternalDispatch {
    match (on_play, on_player_bridge) {
        (true, _) => ExternalDispatch::Shell,
        (false, true) => ExternalDispatch::Bridge,
        (false, false) => ExternalDispatch::NotWired,
    }
}

/// Unmount cleanup: a screen that asked the bridge to play stops it,
/// so leaving the route does not leave audio running behind the next
/// page. A screen that never played sends nothing, so it cannot stop
/// another route's player.
pub fn external_cleanup_commands(requested: bool) -> Vec<BridgeCommand> {
    if requested {
        vec![BridgeCommand::Stop]
    } else {
        Vec::new()
    }
}

/// Embed hosts each platform's player may load from. PeerTube is
/// absent: its embed must stay on the item page's own instance host.
const EMBED_HOSTS: &[(&str, &[&str])] = &[
    ("twitch", &["player.twitch.tv", "clips.twitch.tv"]),
    ("soundcloud", &["w.soundcloud.com"]),
    ("odysee", &["odysee.com"]),
    ("rumble", &["rumble.com"]),
    ("dailymotion", &["www.dailymotion.com"]),
    ("bilibili", &["player.bilibili.com"]),
    ("mediaccc", &["media.ccc.de"]),
];

/// Whether an embed address may load in an iframe for this item:
/// https, no credentials or port, and a host on the platform's
/// allowlist (the union of platform hosts when the platform is
/// unknown, the item's own host for PeerTube). The derivation in
/// `extra` already builds only such addresses; this is the check
/// at the iframe boundary, so a future derivation change cannot
/// quietly frame an arbitrary host.
pub fn embed_src_allowed(platform: &str, item_url: &str, src: &str) -> bool {
    if !src.starts_with("https://") {
        return false;
    }
    let Some(page) = site_page(src, false, |_| true) else {
        return false;
    };
    if platform == "peertube" {
        return site_page(item_url, false, |_| true).is_some_and(|item| item.host == page.host);
    }
    EMBED_HOSTS
        .iter()
        .filter(|(id, _)| platform.is_empty() || !is_known_platform(platform) || *id == platform)
        .any(|(_, hosts)| hosts.contains(&page.host.as_str()))
}

/// How one item plays in the embed UI: the derived embed or native
/// source, with an embed that fails [`embed_src_allowed`] demoted
/// to unsupported rather than framed.
pub fn external_embed_plan(
    platform: &str,
    url: &str,
    parent_host: &str,
    start_seconds: f64,
) -> ExternalPlayback {
    // media.ccc.de talks play through voctoweb's own embed
    // player, which `extra` does not derive; the host decides,
    // as there, and the allowlist check still applies.
    if let Some(src) = mediaccc_embed_url(url) {
        return if embed_src_allowed("mediaccc", url, &src) {
            ExternalPlayback::Embed { src }
        } else {
            ExternalPlayback::Unsupported
        };
    }
    match external_playback(platform, url, "", parent_host, false, start_seconds) {
        ExternalPlayback::Embed { src } if !embed_src_allowed(platform, url, &src) => {
            ExternalPlayback::Unsupported
        }
        playback => playback,
    }
}

/// The single external embed/player: the platform's embed iframe
/// or a native media element, whichever the item data names, with
/// the original page linked under every outcome. Unsupported items
/// say so and link out instead of showing an empty player. The
/// iframe is sandboxed without top navigation, so an embed cannot
/// navigate the app away.
#[component]
pub fn ExternalEmbed(
    item: ExternalItem,
    // This build's hostname, which Twitch embeds require.
    #[prop(default = String::new())] parent_host: String,
    #[prop(default = 0.0)] start_seconds: f64,
) -> impl IntoView {
    let playback = external_embed_plan(&item.platform, &item.url, &parent_host, start_seconds);
    let (failed, set_failed) = signal(false);
    let label = if item.title.trim().is_empty() {
        tr_format(
            "External.Media player on platform",
            "Media player on {platform}",
            &[("platform", platform_name(&item.platform))],
        )
    } else {
        item.title.clone()
    };
    let poster = https_url(&item.thumbnail);
    view! {
        <div class="externalEmbed">
            {match playback {
                ExternalPlayback::Embed { src } => view! {
                    <iframe
                        class="externalEmbedFrame"
                        src=src
                        title=label.clone()
                        aria-label=label
                        style="aspect-ratio:16/9;width:100%;border:0"
                        referrerpolicy="strict-origin-when-cross-origin"
                        sandbox="allow-scripts allow-same-origin allow-popups allow-presentation"
                        allow="autoplay; fullscreen; picture-in-picture; encrypted-media"
                        allowfullscreen=true
                    ></iframe>
                }
                    .into_any(),
                ExternalPlayback::Native { src, audio } => view! {
                    <div>
                        {move || {
                            failed.get().then(|| view! {
                                <p class="externalEmbedError" role="alert">
                                    {tr(
                                        "External.Stream could not be loaded",
                                        "The stream could not be loaded here.",
                                    )}
                                </p>
                            })
                        }}
                        {if audio {
                            view! {
                                <audio
                                    class="externalEmbedAudio"
                                    src=src
                                    aria-label=label.clone()
                                    style="width:100%"
                                    controls=true
                                    preload="metadata"
                                    on:error=move |_| set_failed.set(true)
                                ></audio>
                            }
                                .into_any()
                        } else {
                            view! {
                                <video
                                    class="externalEmbedVideo"
                                    src=src
                                    poster=(!poster.trim().is_empty()).then(|| poster.clone())
                                    aria-label=label.clone()
                                    style="aspect-ratio:16/9;width:100%;background:#000"
                                    controls=true
                                    playsinline=true
                                    preload="metadata"
                                    on:error=move |_| set_failed.set(true)
                                ></video>
                            }
                                .into_any()
                        }}
                    </div>
                }
                    .into_any(),
                ExternalPlayback::Unsupported => view! {
                    <p class="externalEmbedUnavailable" role="status">
                        {tr(
                            "External.Playback unavailable",
                            "This media cannot be played in this build yet.",
                        )}
                    </p>
                }
                    .into_any(),
            }}
            {original_link(&item.url, &item.platform)}
        </div>
    }
}

/// Whether a SoundCloud page is a track or set the custom
/// player takes over: the same segment shape the embed
/// derivation in `extra` accepts (two segments, or three with
/// `sets` in the middle, first segment not a reserved page).
fn soundcloud_playable_url(url: &str) -> bool {
    const RESERVED: &[&str] = &[
        "charts",
        "creators",
        "discover",
        "groups",
        "messages",
        "notifications",
        "people",
        "premium",
        "pro",
        "search",
        "settings",
        "stream",
        "tags",
        "terms",
        "upload",
        "you",
    ];
    let Some(page) = site_page(url, false, |host| {
        matches!(host, "soundcloud.com" | "www.soundcloud.com")
    }) else {
        return false;
    };
    let segments: Vec<&str> = page
        .pathname
        .trim_matches('/')
        .split('/')
        .filter(|part| !part.is_empty())
        .collect();
    (segments.len() == 2 || (segments.len() == 3 && segments[1] == "sets"))
        && !RESERVED.contains(&segments[0])
        && segments.iter().all(|part| {
            part.chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        })
}

/// External media page shell: what is about to play, the embed it
/// plays in when the item data names one (the bridge host below
/// otherwise), and the original page. Like `WatchShell`, the screen
/// renders the `#player-bridge` container and owns the Rust player
/// state; the shell only mounts the JS player into the container
/// (`on_player_bridge`, called once on the first play, with the video
/// id) and tears it down on `on_player_unmount`. Play registers the
/// bridge event handler before dispatching `loadExternal`, so events
/// drive the status and play/pause toggle below; dispatch goes
/// through `on_play` when the shell gave one, else straight to
/// `window.OpenTubeXBridge`. With neither callback the button says
/// playback is not wired instead of pretending to play. Unmount
/// stops a requested playback and reports the unmount, so leaving
/// the route leaves nothing playing behind it.
#[component]
pub fn ExternalMediaScreen(
    item: ExternalItem,
    #[prop(default = FeedStatus::Ready)] status: FeedStatus,
    #[prop(optional)] on_retry: Option<Callback<()>>,
    // Plain web build (no Tauri shell): Bilibili videos play
    // natively through the stream relay there, because the
    // external player iframe shows a warning screen instead
    // of the video for many of them.
    #[prop(default = false)] plain_web: bool,
    // Route timestamp the load starts at, as the shell parsed it.
    #[prop(default = 0.0)] start_seconds: f64,
    // This build's hostname, which Twitch embeds require.
    #[prop(default = String::new())] parent_host: String,
    // Shell dispatch for bridge commands; absent means the screen
    // dispatches to the bridge itself once the host is mounted.
    #[prop(optional)] on_play: Option<Callback<BridgeCommand>>,
    // Shell mount for the JS player into `#player-bridge`, as
    // `WatchShell` signals it: once, with the video id, before the
    // first command is dispatched.
    #[prop(optional)] on_player_bridge: Option<Callback<String>>,
    // Shell teardown for that mount, once on unmount after the stop
    // command, with the same video id.
    #[prop(optional)] on_player_unmount: Option<Callback<String>>,
    // Twitch account state for a live stream's chat and rewards;
    // absent is signed out, which reads chat anonymously and
    // names the account the rest needs.
    // A signal: the shell status answer and a finished sign-in
    // land after the screen mounts.
    #[prop(default = RwSignal::new(None))] twitch_account: RwSignal<Option<TwitchAccount>>,
    #[prop(default = RwSignal::new(None))] twitch_sign_in_pending: RwSignal<
        Option<TwitchSignInPending>,
    >,
    // Rewards arrive after the screen mounts (the shell fetch)
    // and change after a redeem, so they ride a signal instead
    // of remounting the player and chat with each balance.
    #[prop(default = RwSignal::new(None))] twitch_rewards: RwSignal<Option<TwitchChannelRewards>>,
    #[prop(default = None)] on_twitch_send: Option<Callback<String>>,
    #[prop(default = None)] on_twitch_redeem: Option<Callback<String>>,
    // Sign-in for the signed-out account row beside a live
    // stream; absent leaves that button disabled and named
    // unwired, as on the Twitch page.
    #[prop(default = None)] on_twitch_sign_in: Option<Callback<()>>,
    // Whether the shell's follow list holds this channel; `None`
    // is unknown, never guessed as not following. A signal, so
    // toggling follow does not remount the player and chat.
    #[prop(default = RwSignal::new(None))] twitch_following: RwSignal<Option<bool>>,
    // Follow toggle for the stream's channel: (login, follow).
    // The shell owns the list and any account sync, so following
    // works signed out, as `PlatformFollowButton` does.
    #[prop(default = None)] on_twitch_follow: Option<Callback<(String, bool)>>,
    // The account actions as the shell last left them, so a
    // failed sign-in, send, redeem, rewards load or follow shows
    // its error with a Retry instead of vanishing, and each
    // control stays busy until the shell answers.
    #[prop(default = RwSignal::new(false))] twitch_live_verified: RwSignal<bool>,
    #[prop(default = RwSignal::new(TwitchActionState::default()))] twitch_account_action: RwSignal<
        TwitchActionState,
    >,
    #[prop(default = None)] on_twitch_account_retry: Option<Callback<()>>,
    #[prop(default = None)] on_twitch_sign_out: Option<Callback<()>>,
    #[prop(default = RwSignal::new(TwitchActionState::default()))] twitch_send_action: RwSignal<
        TwitchActionState,
    >,
    #[prop(default = RwSignal::new(TwitchActionState::default()))]
    twitch_rewards_load_action: RwSignal<TwitchActionState>,
    #[prop(default = RwSignal::new(TwitchActionState::default()))] twitch_redeem_action: RwSignal<
        TwitchActionState,
    >,
    #[prop(default = None)] on_twitch_retry_rewards: Option<Callback<()>>,
    #[prop(default = RwSignal::new(TwitchActionState::default()))] twitch_follow_action: RwSignal<
        TwitchActionState,
    >,
) -> impl IntoView {
    // A SoundCloud track or set gets the custom player page,
    // shaped like soundcloud.com itself, instead of the embed.
    if item.platform == "soundcloud" && soundcloud_playable_url(&item.url) {
        return view! {
            <super::soundcloud_player::ScTrackPage
                url=item.url.clone()
                start_seconds=start_seconds
            />
        }
        .into_any();
    }
    let (play_state, set_play_state) = signal(ExternalPlayState::Idle);
    let player = RwSignal::new(Player::new());
    let video_id = if item.id.trim().is_empty() {
        item.url.clone()
    } else {
        item.id.clone()
    };
    let route = external_dispatch(on_play.is_some(), on_player_bridge.is_some());
    // One dispatch path for the load, toggle, event reactions and
    // the unmount stop alike.
    let dispatch = Callback::new(move |command: BridgeCommand| match route {
        ExternalDispatch::Shell => {
            if let Some(on_play) = on_play {
                on_play.run(command);
            }
        }
        ExternalDispatch::Bridge => {
            #[cfg(target_arch = "wasm32")]
            crate::player::bridge::dispatch(&command);
            #[cfg(not(target_arch = "wasm32"))]
            let _ = &command;
        }
        ExternalDispatch::NotWired => {}
    });
    let mounted = StoredValue::new(false);
    let requested = StoredValue::new(false);
    let handler_registered = StoredValue::new(false);
    // The bridge keeps one event handler for the page and offers no
    // unregister, so a handler left behind by an unmounted screen
    // must ignore events instead of dispatching reactions for a
    // player it no longer owns.
    let alive = StoredValue::new(true);
    let play_item = item.clone();
    // The embed replaces the thumbnail placeholder and play button
    // whenever the item data names a playable source; the bridge
    // below stays for pages no embed can be derived from.
    let embed_playable =
        external_embed_plan(&item.platform, &item.url, &parent_host, start_seconds)
            != ExternalPlayback::Unsupported;
    // Plain-web Bilibili: resolve pagelist then playurl once,
    // and play the MP4 natively. The state carries the part
    // title, duration, and poster the route URL alone cannot
    // name, so the page shows them from the first load.
    let bilibili_web = plain_web.then(|| bilibili_bvid(&item.url)).flatten();
    let (bilibili_state, set_bilibili_state) =
        signal::<Option<Result<(BilibiliPart, String), String>>>(None);
    if let Some(bvid) = bilibili_web.clone() {
        let started = StoredValue::new(false);
        Effect::new(move |_| {
            if started.get_value() {
                return;
            }
            started.set_value(true);
            let bvid = bvid.clone();
            fetch_external_shell_get(
                bilibili_pagelist_url(&bvid),
                Box::new(move |result| {
                    let part = match result.and_then(|doc| bilibili_part(&doc)) {
                        Ok(part) => part,
                        Err(message) => {
                            set_bilibili_state.set(Some(Err(message)));
                            return;
                        }
                    };
                    let cid = part.cid;
                    fetch_external_shell_get(
                        bilibili_playurl_url(&bvid, cid),
                        Box::new(move |result| {
                            set_bilibili_state.set(Some(
                                result
                                    .and_then(|doc| bilibili_stream_url(&doc))
                                    .map(|url| (part, bilibili_stream_relay_url(&url))),
                            ));
                        }),
                    );
                }),
            );
        });
    }
    let embed_item = item.clone();
    let embed_parent_host = parent_host.clone();
    let mount_video_id = video_id.clone();
    let resolving = StoredValue::new(false);
    // Mount, register, dispatch: the one start every load takes,
    // the synchronous embed/direct load and the Rumble page
    // resolve alike.
    let start_playback = Callback::new(move |(loaded, command): (Player, BridgeCommand)| {
        if route == ExternalDispatch::NotWired {
            set_play_state.set(ExternalPlayState::Error(tr(
                "External.Playback not wired",
                "Playback is not wired up in this build yet.",
            )));
            return;
        }
        // Mount before dispatch, like WatchShell: the shell's
        // stub queues the command and captures the handler until
        // the real bridge attaches.
        if !mounted.get_value() {
            mounted.set_value(true);
            if let Some(on_player_bridge) = on_player_bridge {
                on_player_bridge.run(mount_video_id.clone());
            }
        }
        if !handler_registered.get_value() {
            #[cfg(target_arch = "wasm32")]
            handler_registered.set_value(crate::player::bridge::register_event_handler(
                move |event| {
                    if !alive.get_value() {
                        return;
                    }
                    let mut commands = Vec::new();
                    player.update(|player| commands = player.apply_event(event));
                    for command in commands {
                        dispatch.run(command);
                    }
                },
            ));
        }
        player.set(loaded);
        requested.set_value(true);
        dispatch.run(command);
        set_play_state.set(ExternalPlayState::Requested);
    });
    let play = move |_| {
        // Dailymotion on the plain web: no embed without the
        // site owner's Player ID, so the hosting proxy's HLS
        // master plays natively through the bridge.
        if plain_web && dailymotion_video_id(&play_item.url).is_some() {
            match dailymotion_load(&play_item, start_seconds) {
                Ok(loaded) => start_playback.run(loaded),
                Err(message) => set_play_state.set(ExternalPlayState::Error(message)),
            }
            return;
        }
        // PeerTube: the instance API names an HLS stream that
        // plays even where the embed is frame-blocked; the
        // embed load below is the fallback when the API fails.
        if let Some(api_url) = peertube_video_api_url(&play_item.url) {
            if route == ExternalDispatch::NotWired {
                set_play_state.set(ExternalPlayState::Error(tr(
                    "External.Playback not wired",
                    "Playback is not wired up in this build yet.",
                )));
                return;
            }
            if resolving.get_value() {
                return;
            }
            resolving.set_value(true);
            set_play_state.set(ExternalPlayState::Requested);
            let item = play_item.clone();
            let parent = parent_host.clone();
            fetch_external_plain_get(
                api_url,
                Box::new(move |result| {
                    resolving.set_value(false);
                    if !alive.get_value() {
                        return;
                    }
                    let loaded = result
                        .and_then(|doc| peertube_load(&item, &doc, start_seconds))
                        .or_else(|_| external_player_load(&item, &parent, start_seconds));
                    match loaded {
                        Ok(loaded) => start_playback.run(loaded),
                        Err(message) => set_play_state.set(ExternalPlayState::Error(message)),
                    }
                }),
            );
            return;
        }
        match external_player_load(&play_item, &parent_host, start_seconds) {
            Ok(loaded) => start_playback.run(loaded),
            Err(message) if rumble_watch_page(&play_item) => {
                // The watch slug names no embed; the page itself does.
                // Fetch it through the session (challenge window and
                // one retry included), then dispatch its embed like
                // any other. Nothing to dispatch into means no fetch
                // and no challenge window either.
                if route == ExternalDispatch::NotWired {
                    set_play_state.set(ExternalPlayState::Error(tr(
                        "External.Playback not wired",
                        "Playback is not wired up in this build yet.",
                    )));
                    return;
                }
                if resolving.get_value() {
                    return;
                }
                resolving.set_value(true);
                set_play_state.set(ExternalPlayState::Requested);
                let item = play_item.clone();
                let started = fetch_external_shell_get(
                    play_item.url.clone(),
                    Box::new(move |result| {
                        resolving.set_value(false);
                        if !alive.get_value() {
                            return;
                        }
                        match result {
                            Ok(Value::String(html)) => {
                                match rumble_embed_load(&item, &html, start_seconds) {
                                    Ok(loaded) => start_playback.run(loaded),
                                    Err(message) => {
                                        set_play_state.set(ExternalPlayState::Error(message))
                                    }
                                }
                            }
                            Ok(_) => set_play_state.set(ExternalPlayState::Error(
                                "Rumble returned no such video page.".to_owned(),
                            )),
                            Err(message) => set_play_state.set(ExternalPlayState::Error(message)),
                        }
                    }),
                );
                if !started {
                    resolving.set_value(false);
                    set_play_state.set(ExternalPlayState::Error(message));
                }
            }
            Err(message) if bilibili_live_room_id(&play_item).is_some() => {
                // The room page names no embed; the live API names
                // the HLS stream. Fetch its play-info through the
                // shell proxy or the plain-web relay, then dispatch
                // the stream as a direct source.
                if route == ExternalDispatch::NotWired {
                    set_play_state.set(ExternalPlayState::Error(tr(
                        "External.Playback not wired",
                        "Playback is not wired up in this build yet.",
                    )));
                    return;
                }
                if resolving.get_value() {
                    return;
                }
                let room_id = bilibili_live_room_id(&play_item).unwrap_or_default();
                resolving.set_value(true);
                set_play_state.set(ExternalPlayState::Requested);
                let item = play_item.clone();
                let started = fetch_external_shell_get(
                    bilibili_live_play_info_url(&room_id),
                    Box::new(move |result| {
                        resolving.set_value(false);
                        if !alive.get_value() {
                            return;
                        }
                        match result {
                            Ok(doc) => match bilibili_live_load(&item, &doc, start_seconds) {
                                Ok(loaded) => start_playback.run(loaded),
                                Err(message) => {
                                    set_play_state.set(ExternalPlayState::Error(message))
                                }
                            },
                            Err(message) => set_play_state.set(ExternalPlayState::Error(message)),
                        }
                    }),
                );
                if !started {
                    resolving.set_value(false);
                    set_play_state.set(ExternalPlayState::Error(message));
                }
            }
            Err(message) => set_play_state.set(ExternalPlayState::Error(message)),
        }
    };
    let unmount_video_id = video_id.clone();
    on_cleanup(move || {
        alive.set_value(false);
        for command in external_cleanup_commands(requested.get_value()) {
            dispatch.run(command);
        }
        if mounted.get_value() {
            if let Some(on_player_unmount) = on_player_unmount {
                on_player_unmount.run(unmount_video_id);
            }
        }
    });
    let heading = if item.title.is_empty() {
        platform_name(&item.platform).to_owned()
    } else {
        item.title.clone()
    };
    let busy = (status == FeedStatus::Loading).to_string();
    let meta = {
        let mut parts = Vec::new();
        if item.is_live {
            parts.push(tr("Global.Live", "Live"));
        }
        if let Some(views) = item.view_count {
            parts.push(format!(
                "{} {}",
                format_count(views),
                tr("Global.Views", "views")
            ));
        }
        if let Some(duration) = item.duration.filter(|_| !item.is_live) {
            parts.push(format_duration(duration));
        }
        parts.join(" · ")
    };
    // The embed carries its own original-page link.
    let bottom_link = if embed_playable {
        None
    } else {
        original_link(&item.url, &item.platform)
    };
    view! {
        <section class="externalMediaPage" aria-busy=busy data-platform=item.platform.clone()>
            <h2>{move || match bilibili_state.get() {
                Some(Ok((part, _))) if !part.title.is_empty() => part.title.clone(),
                _ => heading.clone(),
            }}</h2>
            <p class="externalPlatform">{platform_name(&item.platform).to_owned()}</p>
            {(!embed_playable && !https_url(&item.thumbnail).is_empty()).then(|| view! {
                <img class="externalThumb" src=https_url(&item.thumbnail) alt="" loading="lazy" referrerpolicy="no-referrer" />
            })}
            {(!item.author.is_empty()).then(|| {
                let author = item.author.clone();
                match external_channel_href(&item.platform, &item.channel_id) {
                    Some(href) => view! {
                        <p class="externalItemAuthor"><a href=href>{author}</a></p>
                    }.into_any(),
                    None => view! { <p class="externalItemAuthor">{author}</p> }.into_any(),
                }
            })}
            {(!meta.is_empty()).then(|| view! { <p class="externalItemMeta">{meta}</p> })}
            {(!item.category.is_empty()).then(|| {
                let name = item.category.clone();
                match external_category_href(&item.platform, &item.category_id) {
                    Some(href) => view! {
                        <p class="externalItemCategory"><a href=href>{name}</a></p>
                    }.into_any(),
                    None => view! { <p class="externalItemCategory">{name}</p> }.into_any(),
                }
            })}
            {status_view(&status, &item.platform, on_retry)}
            {(status == FeedStatus::Ready && item.url.is_empty()).then(|| view! {
                <p class="externalEmpty" role="status">{empty_text()}</p>
            })}
            {(status == FeedStatus::Ready && bilibili_web.is_some()).then(|| view! {
                <div class="externalEmbed">
                    {move || match bilibili_state.get() {
                        None => view! {
                            <p class="externalStatus" role="status">
                                {tr("Global.Loading", "Loading…")}
                            </p>
                        }
                        .into_any(),
                        Some(Err(message)) => view! {
                            <p class="externalEmbedError" role="alert">{message}</p>
                        }
                        .into_any(),
                        Some(Ok((part, src))) => view! {
                            <video
                                class="externalEmbedVideo"
                                src=src
                                poster=(!part.poster.is_empty())
                                    .then(|| bilibili_stream_relay_url(&part.poster))
                                style="aspect-ratio:16/9;width:100%;background:#000"
                                controls=true
                                playsinline=true
                                preload="metadata"
                            ></video>
                            {part.duration_seconds.map(|duration| view! {
                                <p class="externalItemMeta">{format_duration(duration)}</p>
                            })}
                        }
                        .into_any(),
                    }}
                    {original_link(&item.url, &item.platform)}
                </div>
            })}
            {(status == FeedStatus::Ready && !item.url.is_empty() && embed_playable && bilibili_web.is_none()).then(|| view! {
                <ExternalEmbed
                    item=embed_item.clone()
                    parent_host=embed_parent_host.clone()
                    start_seconds=start_seconds
                />
            })}
            {(status == FeedStatus::Ready && !item.url.is_empty() && !embed_playable).then(|| view! {
                <div class="externalPlay">
                    // The bridge host, the same container WatchShell
                    // renders; the shell mounts the JS player here.
                    <div
                        id="player-bridge"
                        class="player-bridge externalPlayerBridge"
                        data-video-id=video_id.clone()
                    ></div>
                    <button type="button" class="externalPlayButton" on:click=play>
                        {tr("Player.Play", "Play")}
                    </button>
                    {move || match play_state.get() {
                        ExternalPlayState::Idle => ().into_any(),
                        ExternalPlayState::Requested => {
                            // Bridge events, not the click, say what
                            // is playing; until one arrives the load
                            // is only requested.
                            let state = player.get();
                            let status = match &state.state {
                                PlayerState::Idle | PlayerState::Loading => {
                                    tr("External.Playback requested", "Playback requested.")
                                }
                                PlayerState::Playing => tr("Player.Playing", "Playing"),
                                PlayerState::Paused => tr("Player.Paused", "Paused"),
                                PlayerState::Buffering => {
                                    tr("Player.Buffering", "Buffering")
                                }
                                PlayerState::Ended => tr("Player.Ended", "Ended"),
                                PlayerState::Error(message) => message.clone(),
                            };
                            let playing = matches!(
                                state.state,
                                PlayerState::Playing | PlayerState::Buffering
                            );
                            let toggle = (state.controls().play_pause
                                && matches!(
                                    state.state,
                                    PlayerState::Playing
                                        | PlayerState::Paused
                                        | PlayerState::Buffering
                                ))
                            .then(|| {
                                view! {
                                    <button
                                        type="button"
                                        class="externalPlayToggle"
                                        on:click=move |_| {
                                            let mut commands = Vec::new();
                                            player.update(|player| {
                                                commands = player.toggle()
                                            });
                                            for command in commands {
                                                dispatch.run(command);
                                            }
                                        }
                                    >
                                        {if playing {
                                            tr("Player.Pause", "Pause")
                                        } else {
                                            tr("Player.Play", "Play")
                                        }}
                                    </button>
                                }
                            });
                            view! {
                                <p class="externalPlayStatus" role="status">{status}</p>
                                {toggle}
                            }
                            .into_any()
                        }
                        ExternalPlayState::Error(message) => view! {
                            <p class="externalPlayError" role="alert">
                                {clean_display(&message, 500)}
                            </p>
                        }
                        .into_any(),
                    }}
                </div>
            })}
            {bottom_link}
            {twitch_live_chat_login(&item).map(|login| {
                let follow_login = login.clone();
                view! {
                    <TwitchAccountPanel
                        account=twitch_account
                        sign_in_pending=twitch_sign_in_pending
                        on_sign_in=on_twitch_sign_in
                        on_sign_out=on_twitch_sign_out
                        live_verified=twitch_live_verified
                        action=twitch_account_action
                        on_retry=on_twitch_account_retry
                    />
                    <div class="twitchFollow">
                        {move || {
                            let following = twitch_following.get();
                            let follow_block = twitch_follow_block(
                                following,
                                on_twitch_follow.is_some(),
                                twitch_follow_action.get().busy,
                            );
                            let retry_login = follow_login.clone();
                            let retry_follow = on_twitch_follow.map(|on_follow| {
                                Callback::new(move |()| {
                                    if let Some(following) =
                                        twitch_following.get_untracked()
                                    {
                                        on_follow.run((retry_login.clone(), !following));
                                    }
                                })
                            });
                            let follow_login = follow_login.clone();
                            view! {
                                <button
                                    type="button"
                                    aria-pressed=following.unwrap_or(false).to_string()
                                    aria-busy=twitch_follow_action
                                        .get_untracked()
                                        .busy
                                        .then_some("true")
                                    disabled=follow_block.is_some()
                                    on:click=move |_| {
                                        if let (Some(on_follow), Some(following)) =
                                            (on_twitch_follow, twitch_following.get_untracked())
                                        {
                                            on_follow.run((follow_login.clone(), !following));
                                        }
                                    }
                                >
                                    {if following == Some(true) {
                                        tr("Subscriptions.Platforms.Following", "Following")
                                    } else {
                                        tr("Subscriptions.Platforms.Follow", "Follow")
                                    }}
                                </button>
                                {follow_block.map(|block| view! {
                                    <p class="twitchFollowNote" role="status">
                                        {match block {
                                            TwitchFollowBlock::UnknownState => tr(
                                                "Twitch Account.Follow State Unknown",
                                                "Whether you follow this channel is not known yet.",
                                            ),
                                            TwitchFollowBlock::NotWired => tr(
                                                "Twitch Account.Follow Not Wired",
                                                "Following channels is not wired up in this build yet.",
                                            ),
                                            TwitchFollowBlock::Busy => tr(
                                                "Twitch Account.Follow Working",
                                                "Updating follow…",
                                            ),
                                        }}
                                    </p>
                                })}
                                {(twitch_account.get().is_none()
                                    && follow_block.is_none())
                                .then(|| view! {
                                    <p class="twitchFollowNote" role="status">
                                        {tr(
                                            "Twitch Account.Follow Local Note",
                                            "Signed out, following is saved in this app's list only.",
                                        )}
                                    </p>
                                })}
                                {twitch_action_error_view(twitch_follow_action, retry_follow)}
                            }
                        }}
                    </div>
                    <TwitchChatPanel
                        login=login
                        account=twitch_account
                        on_send=on_twitch_send
                        send_action=twitch_send_action
                    />
                    <TwitchRewardsPanel
                        rewards=twitch_rewards
                        account=twitch_account
                        on_redeem=on_twitch_redeem
                        load_action=twitch_rewards_load_action
                        redeem_action=twitch_redeem_action
                        on_retry_load=on_twitch_retry_rewards
                    />
                }
            })}
        </section>
    }
    .into_any()
}

/// Twitch browse page: the account row, search hand-off, live
/// streams and top categories in two tabs, each entry linking
/// onward (stream to the external-media route, where its live
/// chat and rewards panels mount, category to its category page).
/// Following and filters wait for their data wiring.
#[component]
pub fn TwitchScreen(
    live: Vec<ExternalItem>,
    categories: Vec<ExternalCategory>,
    #[prop(default = FeedStatus::Ready)] status: FeedStatus,
    #[prop(optional)] on_search: Option<Callback<String>>,
    #[prop(optional)] on_retry: Option<Callback<()>>,
    // Twitch account row; absent callbacks leave sign-in honestly
    // unwired instead of opening a login this build cannot finish.
    #[prop(default = RwSignal::new(None))] account: RwSignal<Option<TwitchAccount>>,
    #[prop(default = RwSignal::new(None))] sign_in_pending: RwSignal<Option<TwitchSignInPending>>,
    #[prop(default = None)] on_sign_in: Option<Callback<()>>,
    #[prop(default = None)] on_sign_out: Option<Callback<()>>,
    #[prop(default = RwSignal::new(false))] account_live_verified: RwSignal<bool>,
    #[prop(default = RwSignal::new(TwitchActionState::default()))] account_action: RwSignal<
        TwitchActionState,
    >,
    #[prop(default = None)] on_account_retry: Option<Callback<()>>,
    // Next page of the live streams, when the shell holds their
    // continuation; the categories tab has none, as in
    // `TwitchPage.vue`, so the button renders under the live
    // list only. Without `on_load_more` no button renders.
    // See `load_more_view`.
    #[prop(default = false)] has_more: bool,
    #[prop(default = false)] loading_more: bool,
    #[prop(default = String::new())] load_error: String,
    #[prop(optional)] on_load_more: Option<Callback<()>>,
) -> impl IntoView {
    let (tab, set_tab) = signal("live".to_owned());
    let (query, set_query) = signal(String::new());
    let submit_search = move |_| {
        // Same rule as the external home box: a blank submit
        // starts no search, and the query is capped.
        let query: String = query.get().trim().chars().take(200).collect();
        if let (Some(search), false) = (on_search, query.is_empty()) {
            search.run(query);
        }
    };
    let busy = (status == FeedStatus::Loading).to_string();
    let settled = status == FeedStatus::Ready;
    view! {
        <section class="twitchPage" aria-busy=busy data-platform="twitch">
            <h2>{tr("Twitch Page.Title", "Twitch")}</h2>
            <TwitchAccountPanel
                account=account
                sign_in_pending=sign_in_pending
                on_sign_in=on_sign_in
                on_sign_out=on_sign_out
                live_verified=account_live_verified
                action=account_action
                on_retry=on_account_retry
            />
            {on_search.is_some().then(|| view! {
                <div class="twitchSearch">
                    <input
                        type="search"
                        maxlength="200"
                        placeholder=tr("Twitch Page.Search Placeholder", "Search Twitch")
                        aria-label=tr("Twitch Page.Search", "Search")
                        prop:value=move || query.get()
                        on:input=move |event| set_query.set(event_target_value(&event))
                        on:keydown=move |event: leptos::ev::KeyboardEvent| {
                            if event.key() == "Enter" {
                                submit_search(());
                            }
                        }
                    />
                    <button type="button" on:click=move |_| submit_search(())>
                        <svg aria-hidden="true" focusable="false" width="16" height="16" viewBox="0 0 16 16">
                            <circle cx="7" cy="7" r="4.5" fill="none" stroke="currentColor" stroke-width="1.6" />
                            <path d="M10.5 10.5 14 14" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" />
                        </svg>
                        {tr("Twitch Page.Search", "Search")}
                    </button>
                </div>
            })}
            <div role="tablist" aria-label=tr("Twitch Page.Title", "Twitch")>
                <button
                    role="tab"
                    aria-selected=move || (tab.get() == "live").to_string()
                    on:click=move |_| set_tab.set("live".to_owned())
                >
                    {tr("Global.Live", "Live")}
                </button>
                <button
                    role="tab"
                    aria-selected=move || (tab.get() == "categories").to_string()
                    on:click=move |_| set_tab.set("categories".to_owned())
                >
                    {tr("Twitch Page.Categories", "Categories")}
                </button>
            </div>
            {status_view(&status, "twitch", on_retry)}
            {move || {
                if tab.get() == "categories" {
                    if categories.is_empty() {
                        if settled {
                            view! {
                                <p class="externalEmpty" role="status">{empty_text()}</p>
                            }.into_any()
                        } else {
                            ().into_any()
                        }
                    } else {
                        view! {
                            <ul class="externalItemList">
                                {categories.clone().into_iter().map(|category| {
                                    let name = category.name.clone();
                                    let href = external_category_href(
                                        &category.platform,
                                        &category.id,
                                    );
                                    view! {
                                        <li><article class="externalItemCard externalCategoryCard">
                                            {(!https_url(&category.thumbnail).is_empty()).then(|| view! {
                                                <img
                                                    class="externalThumb"
                                                    src=https_url(&category.thumbnail)
                                                    alt=""
                                                    loading="lazy"
                                                />
                                            })}
                                            <h3 class="externalItemTitle">
                                                {match href {
                                                    Some(href) => view! {
                                                        <a href=href>{name}</a>
                                                    }.into_any(),
                                                    None => view! {
                                                        <span>{name}</span>
                                                    }.into_any(),
                                                }}
                                            </h3>
                                            {category.viewer_count.map(|viewers| view! {
                                                <p class="externalItemMeta">
                                                    {format!(
                                                        "{} {}",
                                                        format_count(viewers),
                                                        tr("Twitch Page.Viewers", "viewers"),
                                                    )}
                                                </p>
                                            })}
                                        </article></li>
                                    }
                                }).collect_view()}
                            </ul>
                        }.into_any()
                    }
                } else {
                    view! {
                        {item_list(
                            live.clone(),
                            tr("Twitch Page.No Live Streams", "No live streams right now."),
                            &status,
                        )}
                        {load_more_view(
                            has_more,
                            loading_more,
                            &load_error,
                            on_load_more,
                            live.len(),
                        )}
                    }
                    .into_any()
                }
            }}
        </section>
    }
}

// ---------------------------------------------------------------- Twitch panels

/// The signed-in Twitch account, as the core account models name
/// it. The shell owns the token and hands this over; `None` is
/// signed out, which still reads live chat anonymously.
pub type TwitchAccount = opentubex_core::external_twitch_models::TwitchChannel;

/// A device-code sign-in waiting for approval, as the shell
/// hands it over: the code to show and where to enter it. The
/// device code itself stays in the shell.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TwitchSignInPending {
    pub user_code: String,
    pub sign_in_url: String,
}

/// What the pending sign-in shows: the shell's code and address
/// cleaned and capped like other untrusted text, the address
/// only when it is a bounded https one. The shown address is
/// the link target itself, so a bidi character in the shell's
/// text cannot make the row read as a different site.
fn twitch_sign_in_pending_display(pending: &TwitchSignInPending) -> (String, String) {
    let code = clean_shell_line(&pending.user_code, 64);
    // Overlong is refused, not truncated into a different page.
    let url = if pending.sign_in_url.trim().chars().take(2049).count() > 2048 {
        String::new()
    } else {
        https_url(&clean_shell_line(&pending.sign_in_url, 2048))
    };
    (code, url)
}

/// One Twitch account action as the shell last left it: busy
/// while its command is still unanswered, then either settled
/// clean or carrying the shell's error for the panel to show
/// with a Retry. A click never claims success before the reply.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TwitchActionState {
    pub busy: bool,
    pub error: Option<String>,
}

impl TwitchActionState {
    pub fn start(&mut self) {
        self.busy = true;
        self.error = None;
    }

    pub fn succeed(&mut self) {
        self.busy = false;
        self.error = None;
    }

    /// `action` names what failed ("Signing in to Twitch") for
    /// the fallback when the shell's message is blank.
    pub fn fail(&mut self, action: &str, message: &str) {
        self.busy = false;
        let message = message.trim();
        self.error = Some(if message.is_empty() {
            tr_format(
                "Twitch Account.Action Failed",
                "{action} failed. Try again.",
                &[("action", action)],
            )
        } else {
            clean_display(message, 500)
        });
    }
}

/// The account row's headline: only a shell-confirmed identity
/// reads as signed in; an identity restored from local settings
/// (plain web, or before the shell answers) is named saved and
/// not yet verified live, never dressed up as a live session.
pub fn twitch_account_status_text(name: &str, live_verified: bool) -> String {
    // The shell hands the name over; it is shown cleaned and
    // capped, never raw.
    let name = clean_shell_line(name, 200);
    if live_verified {
        tr_format(
            "Settings.Twitch Account Settings.Signed In As",
            "Signed in to Twitch as {name}",
            &[("name", &name)],
        )
    } else {
        tr_format(
            "Twitch Account.Saved Not Verified",
            "Twitch account saved in this build: {name}. It has not been verified live yet.",
            &[("name", &name)],
        )
    }
}

/// The shared error line for a failed Twitch action: the
/// shell's message in an alert, plus a Retry button whenever
/// the caller can run the action again.
fn twitch_action_error_view(
    action: RwSignal<TwitchActionState>,
    on_retry: Option<Callback<()>>,
) -> impl IntoView {
    move || {
        action.get().error.map(|message| {
            view! {
                <div class="twitchActionError" role="alert">
                    <p>{message}</p>
                    {on_retry.map(|retry| view! {
                        <button type="button" on:click=move |_| retry.run(())>
                            {tr("User Playlists.SinglePlaylistView.Retry", "Retry")}
                        </button>
                    })}
                </div>
            }
        })
    }
}

/// Rows a live chat keeps; older ones drop off the top, as the
/// replay buffer keeps its last 500.
pub const TWITCH_CHAT_MAX_ROWS: usize = 500;

/// Longest IRC line read as chat, tags included; the socket
/// skips a longer line whole instead of handing it to the
/// removal, join-ack, and PING readers (a giant `PING` rest
/// would otherwise be echoed back as the `PONG`).
pub const TWITCH_CHAT_MAX_LINE_BYTES: usize = 16_384;

/// Longest WebSocket frame the chat socket splits into lines.
/// The line cap above bounds one line, not the frame: without
/// this a single frame is copied and scanned whole however
/// large it arrives. A real frame is a burst of a few lines.
pub const TWITCH_CHAT_MAX_FRAME_BYTES: usize = 256 * 1024;

/// The part of one chat frame the socket reads: the frame
/// whole while it fits [`TWITCH_CHAT_MAX_FRAME_BYTES`], else
/// up to the last complete line inside the cap, so a cut line
/// is never read as a whole message, removal, or join ack. A
/// frame with no complete line inside the cap reads as
/// nothing: its one line is over the line cap anyway.
pub fn twitch_chat_frame_prefix(frame: &str) -> &str {
    if frame.len() <= TWITCH_CHAT_MAX_FRAME_BYTES {
        return frame;
    }
    let mut end = TWITCH_CHAT_MAX_FRAME_BYTES;
    while !frame.is_char_boundary(end) {
        end -= 1;
    }
    match frame[..end].rfind('\n') {
        Some(newline) => &frame[..=newline],
        None => "",
    }
}

/// The login whose live chat an item carries, or `None` when the
/// item is not a live Twitch stream page.
pub fn twitch_live_chat_login(item: &ExternalItem) -> Option<String> {
    if item.platform != "twitch" || !item.is_live {
        return None;
    }
    twitch_live_login(&item.url)
}

/// Appends one message, dropping the oldest past the row cap and
/// a repeat of a message already shown (a reconnect replays).
pub fn append_twitch_chat_message(
    messages: &mut Vec<TwitchChatMessage>,
    message: TwitchChatMessage,
) {
    if message.id.is_empty() || messages.iter().any(|shown| shown.id == message.id) {
        return;
    }
    messages.push(message);
    if messages.len() > TWITCH_CHAT_MAX_ROWS {
        messages.drain(..messages.len() - TWITCH_CHAT_MAX_ROWS);
    }
}

/// Applies a moderator removal (`CLEARMSG`/`CLEARCHAT`, which the
/// `twitch.tv/commands` capability asks for): one message by id
/// (a shared-chat copy carries the original as `source_id`), every
/// message of a timed-out or banned login, or the whole chat.
/// Without this a deleted message stays on screen until it falls
/// off the row cap.
pub fn apply_twitch_chat_removal(
    messages: &mut Vec<TwitchChatMessage>,
    removal: &opentubex_core::external_media_twitch_chat::ChatRemoval,
) {
    use opentubex_core::external_media_twitch_chat::ChatRemoval;
    match removal {
        ChatRemoval::Message(id) => messages
            .retain(|shown| shown.id != *id && shown.source_id.as_deref() != Some(id.as_str())),
        ChatRemoval::User { login, .. } => {
            messages.retain(|shown| !shown.login.eq_ignore_ascii_case(login))
        }
        ChatRemoval::All => messages.clear(),
    }
}

/// Whether an IRC line proves the join landed: our own `JOIN`, the
/// `ROOMSTATE` Twitch sends right after it, or the end of the
/// names list (`366`). A `PRIVMSG` whose text mentions a join is
/// not proof; the command must sit in command position, for this
/// channel. The socket is not `Live` before this line.
pub fn twitch_chat_join_ack(line: &str, login: &str) -> bool {
    let rest = match line.strip_prefix('@') {
        Some(tagged) => match tagged.split_once(' ') {
            Some((_, rest)) => rest,
            None => return false,
        },
        None => line,
    };
    let mut parts = rest.split_whitespace();
    if !parts.next().is_some_and(|prefix| prefix.starts_with(':')) {
        return false;
    }
    let channel = format!("#{}", login.to_ascii_lowercase());
    match parts.next() {
        Some("JOIN" | "ROOMSTATE") => parts
            .next()
            .is_some_and(|target| target.eq_ignore_ascii_case(&channel)),
        // `:tmi.twitch.tv 366 justinfan12345 #chan :End of /NAMES list`
        Some("366") => {
            parts.next().is_some()
                && parts
                    .next()
                    .is_some_and(|target| target.eq_ignore_ascii_case(&channel))
        }
        _ => false,
    }
}

/// Wait before reconnect attempt `attempt` (0-based): five seconds
/// doubling to a one-minute ceiling, so a Twitch outage or a dead
/// network is not retried at full rate forever. A landed join
/// resets the attempt count.
pub fn twitch_reconnect_delay_ms(attempt: u32) -> u64 {
    (5_000u64 << attempt.min(4)).min(60_000)
}

/// A typed chat message as IRC can carry it (`toChatMessage`):
/// line breaks and other controls become spaces, 500
/// characters at most, `None` when nothing is left.
pub fn twitch_chat_draft(text: &str) -> Option<String> {
    let mut flattened = String::with_capacity(text.len());
    let mut in_break = false;
    for c in text.chars() {
        // Line breaks and every other control (NUL, CTCP's
        // \x01, bidi overrides) become one space: none of them
        // may ride into the IRC line the shell sends.
        if c.is_control() || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}') {
            if !in_break {
                flattened.push(' ');
            }
            in_break = true;
        } else {
            flattened.push(c);
            in_break = false;
        }
    }
    let draft: String = flattened.trim().chars().take(500).collect();
    (!draft.is_empty()).then_some(draft)
}

/// Why a reward cannot be redeemed right now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TwitchRewardBlock {
    SignedOut,
    Paused,
    SoldOut,
    Cooldown,
    SubscribersOnly,
    NotEnoughPoints,
}

/// The first reason a reward is out of reach, in the order the
/// rewards list names them; `None` means it can be redeemed.
pub fn twitch_reward_block(
    reward: &TwitchReward,
    balance: i64,
    now_ms: i64,
    signed_in: bool,
) -> Option<TwitchRewardBlock> {
    if !signed_in {
        return Some(TwitchRewardBlock::SignedOut);
    }
    if reward.paused {
        return Some(TwitchRewardBlock::Paused);
    }
    if reward.sold_out {
        return Some(TwitchRewardBlock::SoldOut);
    }
    if reward.cooldown_until.is_some_and(|until| until > now_ms) {
        return Some(TwitchRewardBlock::Cooldown);
    }
    if reward.sub_only {
        return Some(TwitchRewardBlock::SubscribersOnly);
    }
    if balance < reward.cost {
        return Some(TwitchRewardBlock::NotEnoughPoints);
    }
    None
}

/// Why the follow toggle cannot run right now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TwitchFollowBlock {
    UnknownState,
    NotWired,
    Busy,
}

/// The first reason following is out of reach; `None` means the
/// toggle can run. An unknown state blocks first: the button
/// must not claim "Follow" for a channel already followed.
/// Signed out does not block, as `PlatformFollowButton` follows
/// into the shell's own list and syncs to the account there.
pub fn twitch_follow_block(
    following: Option<bool>,
    wired: bool,
    busy: bool,
) -> Option<TwitchFollowBlock> {
    if following.is_none() {
        return Some(TwitchFollowBlock::UnknownState);
    }
    if !wired {
        return Some(TwitchFollowBlock::NotWired);
    }
    if busy {
        return Some(TwitchFollowBlock::Busy);
    }
    None
}

fn now_ms() -> i64 {
    #[cfg(target_arch = "wasm32")]
    {
        leptos::web_sys::js_sys::Date::now() as i64
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        0
    }
}

/// Where the anonymous chat connection stands.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TwitchChatStatus {
    Connecting,
    Live,
    Reconnecting,
    Unavailable(String),
}

/// Why the chat composer cannot send right now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TwitchChatSendBlock {
    SignedOut,
    NotWired,
    Busy,
}

/// Signed out blocks first, then missing wiring, then a send
/// already in flight: the composer must not offer a send the
/// account, this build, or the pending reply cannot carry.
pub fn twitch_chat_send_block(
    signed_in: bool,
    wired: bool,
    busy: bool,
) -> Option<TwitchChatSendBlock> {
    if !signed_in {
        return Some(TwitchChatSendBlock::SignedOut);
    }
    if !wired {
        return Some(TwitchChatSendBlock::NotWired);
    }
    if busy {
        return Some(TwitchChatSendBlock::Busy);
    }
    None
}

/// Live chat for one channel, read anonymously over Twitch's IRC
/// WebSocket the way `TwitchChat.vue` reads it signed out: no
/// account, messages as they arrive, moderator removals applied,
/// reconnect with backoff while the panel stays mounted, and
/// `Live` only once the join is acknowledged. Sending is the
/// account's: signed out, without `on_send`, or while a send is
/// unanswered the composer says so and stays disabled instead of
/// pretending an anonymous nick can write. The draft survives a
/// failed send, whose error shows with a Retry that resends it;
/// it clears only once the shell confirms the send.
#[component]
pub fn TwitchChatPanel(
    login: String,
    #[prop(default = RwSignal::new(None))] account: RwSignal<Option<TwitchAccount>>,
    #[prop(default = None)] on_send: Option<Callback<String>>,
    #[prop(default = RwSignal::new(TwitchActionState::default()))] send_action: RwSignal<
        TwitchActionState,
    >,
) -> impl IntoView {
    let messages = RwSignal::new(Vec::<TwitchChatMessage>::new());
    let (status, set_status) = signal(TwitchChatStatus::Connecting);
    // The live socket, replaceable so a failed connection can be
    // retried by hand; `None` off wasm, where there is no socket
    // to retry and the panel says so instead of offering one.
    #[cfg(target_arch = "wasm32")]
    let session = StoredValue::new_local(Some(twitch_chat_socket::connect(
        login.clone(),
        messages,
        set_status,
    )));
    #[cfg(target_arch = "wasm32")]
    on_cleanup(move || {
        session.with_value(|session| {
            if let Some(session) = session {
                session.close();
            }
        })
    });
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = &login;
        set_status.set(TwitchChatStatus::Unavailable(
            "Live chat needs the browser or the Tauri shell; this host build has neither."
                .to_owned(),
        ));
    }
    let reconnect = Callback::new(move |()| {
        #[cfg(target_arch = "wasm32")]
        {
            set_status.set(TwitchChatStatus::Connecting);
            session.update_value(|session| {
                if let Some(old) = session.take() {
                    old.close();
                }
                *session = Some(twitch_chat_socket::connect(
                    login.clone(),
                    messages,
                    set_status,
                ));
            });
        }
    });
    let (draft, set_draft) = signal(String::new());
    let awaiting = RwSignal::new(false);
    // Clear the draft only when the shell confirms the send;
    // a failed send keeps it for the Retry button.
    Effect::new(move |previous: Option<bool>| {
        let busy = send_action.get().busy;
        if previous == Some(true)
            && !busy
            && awaiting.get_untracked()
            && send_action.get_untracked().error.is_none()
        {
            awaiting.set(false);
            set_draft.set(String::new());
        }
        busy
    });
    let send = Callback::new(move |()| {
        let block = twitch_chat_send_block(
            account.get_untracked().is_some(),
            on_send.is_some(),
            send_action.get_untracked().busy,
        );
        if block.is_none() {
            if let (Some(on_send), Some(text)) = (on_send, twitch_chat_draft(&draft.get())) {
                awaiting.set(true);
                on_send.run(text);
            }
        }
    });
    let placeholder = move || match (account.get(), on_send.is_some()) {
        (Some(account), true) => {
            let name = clean_shell_line(&account.name, 200);
            tr_format(
                "Twitch Account.Send a Message",
                "Send a message as {name}",
                &[("name", &name)],
            )
        }
        _ => opentubex_core::external_twitch_models::account_gate(
            opentubex_core::external_twitch_models::TwitchAccountAction::SendChatMessage,
            false,
        )
        .unwrap_err()
        .to_owned(),
    };
    let send_block = move || {
        twitch_chat_send_block(
            account.get().is_some(),
            on_send.is_some(),
            send_action.get().busy,
        )
    };
    view! {
        <section
            class="twitchChat"
            aria-label=tr("Video.Live Chat", "Live chat")
            aria-busy=move || {
                (matches!(
                    status.get(),
                    TwitchChatStatus::Connecting | TwitchChatStatus::Reconnecting
                ) || send_action.get().busy)
                    .then_some("true")
            }
        >
            <h3>{tr("Video.Live Chat", "Live chat")}</h3>
            {move || match status.get() {
                TwitchChatStatus::Connecting => view! {
                    <p class="twitchChatStatus" role="status">
                        {tr("Twitch Chat.Connecting", "Connecting to chat…")}
                    </p>
                }.into_any(),
                TwitchChatStatus::Reconnecting => view! {
                    <p class="twitchChatStatus" role="status">
                        {tr("Twitch Chat.Reconnecting", "Chat disconnected. Reconnecting…")}
                    </p>
                }.into_any(),
                TwitchChatStatus::Unavailable(message) => view! {
                    <div class="twitchChatError" role="alert">
                        <p>{message}</p>
                        {cfg!(target_arch = "wasm32").then(|| view! {
                            <button type="button" on:click=move |_| reconnect.run(())>
                                {tr("User Playlists.SinglePlaylistView.Retry", "Retry")}
                            </button>
                        })}
                    </div>
                }.into_any(),
                TwitchChatStatus::Live => view! {
                    <p class="twitchChatStatus" role="status">
                        {tr("Twitch Chat.Connected", "Connected to live chat.")}
                    </p>
                }.into_any(),
            }}
            <ul class="twitchChatMessages">
                // Keyed by message id (the append dedupes ids), so a
                // new message mounts one row instead of rebuilding
                // all 500 rows on every arrival.
                <For
                    each=move || messages.get()
                    key=|message| message.id.clone()
                    children=move |message: TwitchChatMessage| {
                        let name_style = if message.color.is_empty() {
                            String::new()
                        } else {
                            format!("color:{}", message.color)
                        };
                        view! {
                            <li class="twitchChatMessage">
                                <span class="twitchChatName" style=name_style>{message.name}</span>
                                {": "}
                                <span class="twitchChatText">{message.text}</span>
                            </li>
                        }
                    }
                />
            </ul>
            {twitch_action_error_view(send_action, Some(send))}
            {move || send_block().map(|block| view! {
                <p class="twitchChatSendNote" role="status">
                    {match block {
                        TwitchChatSendBlock::SignedOut => opentubex_core::external_twitch_models::account_gate(
                            opentubex_core::external_twitch_models::TwitchAccountAction::SendChatMessage,
                            false,
                        ).unwrap_err().to_owned(),
                        TwitchChatSendBlock::NotWired => tr(
                            "Twitch Account.Send Not Wired",
                            "Sending chat messages is not wired up in this build yet.",
                        ),
                        TwitchChatSendBlock::Busy => tr(
                            "Twitch Account.Sending",
                            "Sending…",
                        ),
                    }}
                </p>
            })}
            <div class="twitchChatComposer">
                <input
                    type="text"
                    maxlength="500"
                    placeholder=placeholder
                    aria-label=tr("Twitch Account.Send a Message", "Send a message")
                    prop:value=move || draft.get()
                    disabled=move || send_block().is_some()
                    on:input=move |event| set_draft.set(event_target_value(&event))
                    on:keydown=move |event: leptos::ev::KeyboardEvent| {
                        if event.key() == "Enter" {
                            send.run(());
                        }
                    }
                />
                <button
                    type="button"
                    disabled=move || send_block().is_some()
                    aria-busy=move || send_action.get().busy.then_some("true")
                    on:click=move |_| send.run(())
                >
                    {tr("Twitch Account.Send", "Send")}
                </button>
            </div>
        </section>
    }
}

/// The anonymous IRC connection: `window.WebSocket` through
/// `Reflect` like the shell fetch, so no new dependency enters.
/// Handlers live in the session and drop with it on unmount.
#[cfg(target_arch = "wasm32")]
mod twitch_chat_socket {
    use super::shell_fetch::{call, get};
    use super::{
        append_twitch_chat_message, apply_twitch_chat_removal, parse_twitch_chat_message,
        twitch_chat_frame_prefix, twitch_chat_join_ack, twitch_reconnect_delay_ms,
        TwitchChatMessage, TwitchChatStatus, TWITCH_CHAT_MAX_LINE_BYTES,
    };
    use leptos::prelude::*;
    use opentubex_core::external_twitch_models::{
        anonymous_chat_join_lines, chat_pong_line, TWITCH_IRC_WS_URL,
    };
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;
    use wasm_bindgen::closure::Closure;
    use wasm_bindgen::{JsCast, JsValue};

    /// One line's effect on the message list, applied in wire
    /// order within a single signal update per frame.
    enum ChatChange {
        Removal(opentubex_core::external_media_twitch_chat::ChatRemoval),
        Message(TwitchChatMessage),
    }

    pub struct Session {
        login: String,
        messages: RwSignal<Vec<TwitchChatMessage>>,
        set_status: WriteSignal<TwitchChatStatus>,
        socket: RefCell<Option<JsValue>>,
        handlers: RefCell<Vec<Closure<dyn FnMut(JsValue)>>>,
        timer: Cell<Option<f64>>,
        alive: Cell<bool>,
        /// Bumped on every `open` and on `close`; handlers and the
        /// reconnect timer carry the generation they were made
        /// for and ignore themselves once it is stale, so a late
        /// event from a replaced socket cannot append messages,
        /// flip the status, or schedule a second reconnect.
        generation: Cell<u64>,
        /// Consecutive failed connections since the last landed
        /// join; drives the reconnect backoff.
        attempts: Cell<u32>,
        /// Whether this socket's join was acknowledged; the
        /// connect timer closes a socket that never joins.
        joined: Cell<bool>,
    }

    pub fn connect(
        login: String,
        messages: RwSignal<Vec<TwitchChatMessage>>,
        set_status: WriteSignal<TwitchChatStatus>,
    ) -> Rc<Session> {
        let session = Rc::new(Session {
            login,
            messages,
            set_status,
            socket: RefCell::new(None),
            handlers: RefCell::new(Vec::new()),
            timer: Cell::new(None),
            alive: Cell::new(true),
            generation: Cell::new(0),
            attempts: Cell::new(0),
            joined: Cell::new(false),
        });
        session.open();
        session
    }

    impl Session {
        pub fn close(&self) {
            self.alive.set(false);
            self.generation.set(self.generation.get() + 1);
            if let (Some(window), Some(timer)) = (leptos::web_sys::window(), self.timer.take()) {
                let window: JsValue = window.into();
                let _ = call(&window, "clearTimeout", &[JsValue::from_f64(timer)]);
            }
            if let Some(socket) = self.socket.borrow_mut().take() {
                let _ = call(&socket, "close", &[]);
            }
            self.handlers.borrow_mut().clear();
        }

        fn current(&self, generation: u64) -> bool {
            self.alive.get() && self.generation.get() == generation
        }

        fn open(self: &Rc<Self>) {
            let generation = self.generation.get() + 1;
            self.generation.set(generation);
            self.joined.set(false);
            let Some(window) = leptos::web_sys::window() else {
                self.set_status.set(TwitchChatStatus::Unavailable(
                    "Live chat is unavailable: no browser window.".to_owned(),
                ));
                return;
            };
            let window: JsValue = window.into();
            let socket = get(&window, "WebSocket")
                .and_then(|ctor| ctor.dyn_into::<leptos::web_sys::js_sys::Function>().ok())
                .and_then(|ctor| {
                    let args =
                        leptos::web_sys::js_sys::Array::of1(&JsValue::from_str(TWITCH_IRC_WS_URL));
                    leptos::web_sys::js_sys::Reflect::construct(&ctor, &args).ok()
                });
            let Some(socket) = socket else {
                self.set_status.set(TwitchChatStatus::Unavailable(
                    "Live chat is unavailable in this build.".to_owned(),
                ));
                return;
            };
            let mut handlers: Vec<Closure<dyn FnMut(JsValue)>> = Vec::new();
            let on_open = {
                let session = self.clone();
                let socket = socket.clone();
                Closure::wrap(Box::new(move |_: JsValue| {
                    if !session.current(generation) {
                        return;
                    }
                    let suffix =
                        10_000 + (leptos::web_sys::js_sys::Math::random() * 90_000.0) as u32;
                    match anonymous_chat_join_lines(&session.login, suffix) {
                        Some(lines) => {
                            for line in lines {
                                let _ = call(&socket, "send", &[JsValue::from_str(&line)]);
                            }
                            // Not Live yet: the join lines are only
                            // sent. `on_message` flips to Live when
                            // Twitch acknowledges the join.
                        }
                        None => {
                            // An invalid login can never join; say
                            // so instead of sitting on Connecting
                            // with an open, silent socket. Closing
                            // must not schedule a reconnect.
                            session.alive.set(false);
                            session.set_status.set(TwitchChatStatus::Unavailable(
                                "Live chat is unavailable for this channel.".to_owned(),
                            ));
                            let _ = call(&socket, "close", &[]);
                        }
                    }
                }) as Box<dyn FnMut(JsValue)>)
            };
            let on_message = {
                let session = self.clone();
                let socket = socket.clone();
                Closure::wrap(Box::new(move |event: JsValue| {
                    if !session.current(generation) {
                        return;
                    }
                    let Some(data) = get(&event, "data").and_then(|data| data.as_string()) else {
                        return;
                    };
                    // One signal update per frame, however many
                    // lines it carried: removals and appends apply
                    // in wire order inside a single update.
                    let mut joined = false;
                    let mut changes: Vec<ChatChange> = Vec::new();
                    // One frame is a burst, not a backlog: past
                    // these caps the rest waits for no one and
                    // drops, instead of one frame building an
                    // unbounded change list (each append and
                    // removal rescans the shown rows).
                    for line in twitch_chat_frame_prefix(&data)
                        .split('\n')
                        .map(|line| line.strip_suffix('\r').unwrap_or(line))
                        .take(500)
                    {
                        if changes.len() >= 500 {
                            break;
                        }
                        if line.len() > TWITCH_CHAT_MAX_LINE_BYTES {
                            continue;
                        }
                        if let Some(pong) = chat_pong_line(line) {
                            let _ = call(&socket, "send", &[JsValue::from_str(&pong)]);
                            continue;
                        }
                        if twitch_chat_join_ack(line, &session.login) {
                            joined = true;
                            continue;
                        }
                        if let Some(removal) =
                            opentubex_core::external_media_twitch_chat::parse_chat_removal(
                                line,
                                leptos::web_sys::js_sys::Date::now() as i64,
                            )
                        {
                            changes.push(ChatChange::Removal(removal));
                            continue;
                        }
                        if let Some(message) = parse_twitch_chat_message(
                            line,
                            leptos::web_sys::js_sys::Date::now() as i64,
                        ) {
                            changes.push(ChatChange::Message(message));
                        }
                    }
                    if joined {
                        session.joined.set(true);
                        session.attempts.set(0);
                        session.set_status.set(TwitchChatStatus::Live);
                        if let (Some(window), Some(timer)) =
                            (leptos::web_sys::window(), session.timer.take())
                        {
                            let window: JsValue = window.into();
                            let _ = call(&window, "clearTimeout", &[JsValue::from_f64(timer)]);
                        }
                    }
                    if !changes.is_empty() {
                        session.messages.update(|messages| {
                            for change in changes {
                                match change {
                                    ChatChange::Removal(removal) => {
                                        apply_twitch_chat_removal(messages, &removal)
                                    }
                                    ChatChange::Message(message) => {
                                        append_twitch_chat_message(messages, message)
                                    }
                                }
                            }
                        });
                    }
                }) as Box<dyn FnMut(JsValue)>)
            };
            let on_close = {
                let session = self.clone();
                Closure::wrap(Box::new(move |_: JsValue| {
                    // A stale socket closing must not schedule a
                    // reconnect over its replacement. A second
                    // close of the same socket replaces the pending
                    // timer below instead of stacking a second one.
                    if !session.current(generation) {
                        return;
                    }
                    session.set_status.set(TwitchChatStatus::Reconnecting);
                    let Some(window) = leptos::web_sys::window() else {
                        return;
                    };
                    let window: JsValue = window.into();
                    if let Some(timer) = session.timer.take() {
                        let _ = call(&window, "clearTimeout", &[JsValue::from_f64(timer)]);
                    }
                    let delay = twitch_reconnect_delay_ms(session.attempts.get());
                    session.attempts.set(session.attempts.get() + 1);
                    let retry = session.clone();
                    let callback = Closure::once_into_js(move || {
                        if retry.current(generation) {
                            retry.open();
                        }
                    });
                    if let Ok(timer) = call(
                        &window,
                        "setTimeout",
                        &[callback, JsValue::from_f64(delay as f64)],
                    ) {
                        session.timer.set(timer.as_f64());
                    }
                }) as Box<dyn FnMut(JsValue)>)
            };
            let mut handlers_set = true;
            for (name, handler) in [
                ("onopen", on_open),
                ("onmessage", on_message),
                ("onclose", on_close),
            ] {
                // A handler that does not stick leaves a socket
                // that can never join, message, or reconnect.
                handlers_set &= leptos::web_sys::js_sys::Reflect::set(
                    &socket,
                    &JsValue::from_str(name),
                    handler.as_ref(),
                )
                .is_ok();
                handlers.push(handler);
            }
            *self.handlers.borrow_mut() = handlers;
            *self.socket.borrow_mut() = Some(socket.clone());
            if !handlers_set {
                self.alive.set(false);
                self.set_status.set(TwitchChatStatus::Unavailable(
                    "Live chat is unavailable in this build.".to_owned(),
                ));
                let _ = call(&socket, "close", &[]);
                return;
            }
            // A socket that opens but never acknowledges the
            // join (or never opens) would sit on Connecting
            // forever; closing it lets onclose reconnect with
            // backoff, and a landed join clears this timer.
            let retry = self.clone();
            let callback = Closure::once_into_js(move || {
                if retry.current(generation) && !retry.joined.get() {
                    let _ = call(&socket, "close", &[]);
                }
            });
            if let Ok(timer) = call(
                &window,
                "setTimeout",
                &[callback, JsValue::from_f64(30_000.0)],
            ) {
                self.timer.set(timer.as_f64());
            }
        }
    }
}

/// Why the rewards panel holds no document yet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TwitchRewardsEmpty {
    SignedOut,
    NotWired,
    Loading,
    Failed,
    NoRewards,
}

/// Only a settled fetch may claim a channel offers no rewards:
/// signed out, unwired, still loading, and failed each outrank
/// that claim, in that order.
pub fn twitch_rewards_empty(
    signed_in: bool,
    wired: bool,
    busy: bool,
    failed: bool,
) -> TwitchRewardsEmpty {
    if !signed_in {
        return TwitchRewardsEmpty::SignedOut;
    }
    if !wired {
        return TwitchRewardsEmpty::NotWired;
    }
    if busy {
        return TwitchRewardsEmpty::Loading;
    }
    if failed {
        return TwitchRewardsEmpty::Failed;
    }
    TwitchRewardsEmpty::NoRewards
}

/// Channel-points rewards for the stream being watched. Balance
/// and redeeming are the account's: signed out, or without a
/// redeem callback, the panel names that instead of offering a
/// button that cannot spend anything.
#[component]
pub fn TwitchRewardsPanel(
    #[prop(default = RwSignal::new(None))] rewards: RwSignal<Option<TwitchChannelRewards>>,
    #[prop(default = RwSignal::new(None))] account: RwSignal<Option<TwitchAccount>>,
    #[prop(default = None)] on_redeem: Option<Callback<String>>,
    // The rewards fetch and the redeem spend, as the shell last
    // left them; absent callbacks leave both honestly unwired.
    #[prop(default = RwSignal::new(TwitchActionState::default()))] load_action: RwSignal<
        TwitchActionState,
    >,
    #[prop(default = RwSignal::new(TwitchActionState::default()))] redeem_action: RwSignal<
        TwitchActionState,
    >,
    #[prop(default = None)] on_retry_load: Option<Callback<()>>,
) -> impl IntoView {
    // The last reward a redeem was attempted for, so its Retry
    // respends the same reward, never a guessed one.
    let last_redeem = RwSignal::new(None::<String>);
    let retry_redeem = Callback::new(move |()| {
        if let (Some(on_redeem), Some(reward_id)) = (on_redeem, last_redeem.get_untracked()) {
            on_redeem.run(reward_id);
        }
    });
    move || {
        let signed_in = account.get().is_some();
        let Some(rewards) = rewards.get() else {
            // No document yet is not "no rewards": loading, a
            // failed fetch, and missing wiring each say so, and
            // only a settled fetch may claim the channel offers
            // none.
            let empty = twitch_rewards_empty(
                signed_in,
                on_redeem.is_some(),
                load_action.get().busy,
                load_action.get().error.is_some(),
            );
            let message = match empty {
                TwitchRewardsEmpty::SignedOut => {
                    opentubex_core::external_twitch_models::account_gate(
                        opentubex_core::external_twitch_models::TwitchAccountAction::RedeemReward,
                        false,
                    )
                    .unwrap_err()
                    .to_owned()
                }
                TwitchRewardsEmpty::NotWired => tr(
                    "Twitch Account.Rewards Not Wired",
                    "Channel points are not wired up in this build yet.",
                ),
                TwitchRewardsEmpty::Loading => {
                    tr("Twitch Account.Loading Rewards", "Loading channel points…")
                }
                TwitchRewardsEmpty::Failed => String::new(),
                TwitchRewardsEmpty::NoRewards => tr(
                    "Twitch Account.No Rewards",
                    "This channel offers no rewards for channel points right now.",
                ),
            };
            return view! {
                <section
                    class="twitchRewards"
                    aria-label=tr("Twitch Account.Channel Points", "Channel points")
                    aria-busy=(empty == TwitchRewardsEmpty::Loading).then_some("true")
                >
                    <h3>{tr("Twitch Account.Channel Points", "Channel points")}</h3>
                    {(!message.is_empty()).then(|| view! {
                        <p class="twitchRewardsEmpty" role="status">{message}</p>
                    })}
                    {twitch_action_error_view(load_action, on_retry_load)}
                </section>
            }
            .into_any();
        };
        let balance = rewards.balance;
        let points_name = if rewards.points_name.is_empty() {
            tr("Twitch Account.Channel Points", "Channel points")
        } else {
            rewards.points_name.clone()
        };
        let balance_line = tr_format(
            "Twitch Account.Points Balance",
            "{name}: {points}",
            &[("name", &points_name), ("points", &format_count(balance))],
        );
        let now = now_ms();
        view! {
        <section
            class="twitchRewards"
            aria-label=tr("Twitch Account.Channel Points", "Channel points")
            aria-busy=(load_action.get().busy || redeem_action.get().busy).then_some("true")
        >
            <h3>{tr("Twitch Account.Channel Points", "Channel points")}</h3>
            <p class="twitchRewardsBalance">{balance_line}</p>
            {twitch_action_error_view(load_action, on_retry_load)}
            {twitch_action_error_view(redeem_action, Some(retry_redeem))}
            {(redeem_action.get().busy).then(|| view! {
                <p class="twitchRewardsBusy" role="status">
                    {tr("Twitch Account.Redeeming", "Redeeming…")}
                </p>
            })}
            {if rewards.rewards.is_empty() {
                view! {
                    <p class="twitchRewardsEmpty" role="status">
                        {tr("Twitch Account.No Rewards", "This channel offers no rewards for channel points right now.")}
                    </p>
                }.into_any()
            } else {
                view! {
                    <ul class="twitchRewardsList">
                        {rewards.rewards.into_iter().map(|reward| {
                            let title = if reward.title.is_empty() {
                                match reward.kind.as_str() {
                                    "SEND_HIGHLIGHTED_MESSAGE" => tr("Twitch Account.Highlight My Message", "Highlight my message"),
                                    "SINGLE_MESSAGE_BYPASS_SUB_MODE" => tr("Twitch Account.Send a Message in Sub-Only Mode", "Send a message in sub-only mode"),
                                    "RANDOM_SUB_EMOTE_UNLOCK" => tr("Twitch Account.Unlock a Random Sub Emote", "Unlock a random sub emote"),
                                    "CHOSEN_SUB_EMOTE_UNLOCK" => tr("Twitch Account.Choose an Emote to Unlock", "Choose an emote to unlock"),
                                    _ => tr("Twitch Account.Modify a Single Emote", "Modify a single emote"),
                                }
                            } else {
                                reward.title.clone()
                            };
                            let block = twitch_reward_block(&reward, balance, now, signed_in);
                            let reason = block.map(|block| match block {
                                TwitchRewardBlock::SignedOut => opentubex_core::external_twitch_models::account_gate(
                                    opentubex_core::external_twitch_models::TwitchAccountAction::RedeemReward,
                                    false,
                                ).unwrap_err().to_owned(),
                                TwitchRewardBlock::Paused => tr("Twitch Account.Reward Paused", "Paused"),
                                TwitchRewardBlock::SoldOut => tr("Twitch Account.Reward Sold Out", "Sold out for this stream"),
                                TwitchRewardBlock::Cooldown => tr("Twitch Account.Reward Cooldown", "On cooldown"),
                                TwitchRewardBlock::SubscribersOnly => tr("Twitch Account.Reward Subscribers Only", "Subscribers only"),
                                TwitchRewardBlock::NotEnoughPoints => tr("Twitch Account.Not Enough Points", "You don't have enough points for this reward."),
                            });
                            let redeem_label = tr_format(
                                "Twitch Account.Redeem for",
                                "Redeem for {points}",
                                &[("points", &format_count(reward.cost))],
                            );
                            let reward_id = reward.id.clone();
                            view! {
                                <li class="twitchReward">
                                    {reward.image.as_deref().map(https_url).filter(|src| !src.is_empty()).map(|src| view! {
                                        <img class="twitchRewardImage" src=src alt="" loading="lazy" referrerpolicy="no-referrer" />
                                    })}
                                    <span class="twitchRewardTitle">{title}</span>
                                    {(!reward.prompt.is_empty()).then(|| view! {
                                        <span class="twitchRewardPrompt">{reward.prompt.clone()}</span>
                                    })}
                                    <button
                                        type="button"
                                        disabled=block.is_some()
                                            || on_redeem.is_none()
                                            || redeem_action.get_untracked().busy
                                        aria-busy=redeem_action.get_untracked().busy.then_some("true")
                                        on:click=move |_| {
                                            if let Some(on_redeem) = on_redeem {
                                                last_redeem.set(Some(reward_id.clone()));
                                                on_redeem.run(reward_id.clone());
                                            }
                                        }
                                    >
                                        {redeem_label}
                                    </button>
                                    {reason.map(|reason| view! {
                                        <span class="twitchRewardReason">{reason}</span>
                                    })}
                                    {(block.is_none() && on_redeem.is_none()).then(|| view! {
                                        <span class="twitchRewardReason">
                                            {tr(
                                                "Twitch Account.Rewards Not Wired",
                                                "Channel points are not wired up in this build yet.",
                                            )}
                                        </span>
                                    })}
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any()
            }}
        </section>
    }
    .into_any()
    }
}

/// The Twitch account row: who is signed in, the device code
/// while a sign-in waits for approval, or the sign-in the shell
/// has not wired yet. Without `on_sign_in` the button is
/// disabled and says so; it never opens a login this build
/// cannot finish. An identity the shell has not confirmed live
/// (`live_verified` false: restored from local settings, or the
/// status answer still out) is labeled saved, not signed in.
/// The last account command's state rides `action`: busy while
/// unanswered, its error shown with `on_retry` rerunning
/// whichever command failed.
#[component]
pub fn TwitchAccountPanel(
    #[prop(default = RwSignal::new(None))] account: RwSignal<Option<TwitchAccount>>,
    #[prop(default = RwSignal::new(None))] sign_in_pending: RwSignal<Option<TwitchSignInPending>>,
    #[prop(default = None)] on_sign_in: Option<Callback<()>>,
    #[prop(default = None)] on_sign_out: Option<Callback<()>>,
    #[prop(default = RwSignal::new(false))] live_verified: RwSignal<bool>,
    #[prop(default = RwSignal::new(TwitchActionState::default()))] action: RwSignal<
        TwitchActionState,
    >,
    #[prop(default = None)] on_retry: Option<Callback<()>>,
) -> impl IntoView {
    view! {
        <section
            class="twitchAccount"
            aria-label=tr("Settings.Twitch Account Settings.Twitch Account Settings", "Twitch account")
            aria-busy=move || {
                (action.get().busy || sign_in_pending.get().is_some()).then_some("true")
            }
        >
            <h3>{tr("Settings.Twitch Account Settings.Twitch Account Settings", "Twitch account")}</h3>
            {move || match account.get() {
                Some(account) => view! {
                    <p class="twitchAccountName" role="status">
                        {twitch_account_status_text(&account.name, live_verified.get())}
                    </p>
                    {on_sign_out.map(|on_sign_out| view! {
                        <button
                            type="button"
                            disabled=move || action.get().busy
                            aria-busy=move || action.get().busy.then_some("true")
                            on:click=move |_| on_sign_out.run(())
                        >
                            {tr("Settings.Twitch Account Settings.Sign Out", "Sign out")}
                        </button>
                    })}
                }.into_any(),
                None => {
                    let pending = sign_in_pending.get();
                    let busy = action.get().busy;
                    view! {
                        <p class="twitchAccountSignedOut" role="status">
                            {tr("Settings.Twitch Account Settings.Signed Out", "Signed out of Twitch")}
                            {". "}
                            {tr(
                                "Twitch Account.Signed Out Note",
                                "Watching and live chat reading need no account. Sending messages and channel points need a Twitch account.",
                            )}
                        </p>
                        {pending.map(|pending| {
                            let (code, url) = twitch_sign_in_pending_display(&pending);
                            let link = url.clone();
                            view! {
                            <p class="twitchAccountPending" role="status">
                                {tr_format(
                                    "Twitch Account.Sign In Code",
                                    "Enter this code at {url} to finish signing in: {code}",
                                    &[("url", &url), ("code", &code)],
                                )}
                            </p>
                            {(!link.is_empty()).then(|| view! {
                                <p>
                                    <a href=link.clone() target="_blank" rel="noreferrer">
                                        {link.clone()}
                                    </a>
                                </p>
                            })}
                            <p class="twitchAccountWaiting" role="status">
                                {tr(
                                    "Twitch Account.Waiting For Approval",
                                    "Waiting for approval…",
                                )}
                            </p>
                            }
                        })}
                        {(busy && sign_in_pending.get_untracked().is_none()).then(|| view! {
                            <p class="twitchAccountBusy" role="status">
                                {tr("Twitch Account.Working", "Working…")}
                            </p>
                        })}
                        <button
                            type="button"
                            disabled=on_sign_in.is_none()
                                || sign_in_pending.get_untracked().is_some()
                                || busy
                            aria-busy=busy.then_some("true")
                            on:click=move |_| {
                                if let Some(on_sign_in) = on_sign_in {
                                    on_sign_in.run(());
                                }
                            }
                        >
                            {tr("Settings.Twitch Account Settings.Sign In", "Sign in")}
                        </button>
                        {on_sign_in.is_none().then(|| view! {
                            <p class="twitchAccountNotWired" role="status">
                                {tr(
                                    "Twitch Account.Sign In Not Wired",
                                    "Twitch sign-in is not wired up in this build yet.",
                                )}
                            </p>
                        })}
                    }.into_any()
                }
            }}
            {twitch_action_error_view(action, on_retry)}
        </section>
    }
}

// ---------------------------------------------------------------- tests

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn platform_metadata_matches_routes_js_order_and_names() {
        let ids: Vec<_> = PLATFORMS.iter().map(|platform| platform.id).collect();
        assert_eq!(
            ids,
            [
                "twitch",
                "soundcloud",
                "odysee",
                "rumble",
                "dailymotion",
                "bilibili",
                "mediaccc",
                "peertube"
            ]
        );
        assert_eq!(platform_name("mediaccc"), "media.ccc.de");
        assert_eq!(platform_name("unknown"), "unknown");
        assert!(platform_meta("twitch").unwrap().live_streams);
    }

    #[test]
    fn hrefs_encode_query_values() {
        assert_eq!(
            external_media_href("https://media.ccc.de/v/talk-1").as_deref(),
            Some("#/external-media?url=https%3A%2F%2Fmedia.ccc.de%2Fv%2Ftalk-1")
        );
        assert_eq!(
            external_channel_href("mediaccc", "38c3").as_deref(),
            Some("#/external-channel?platform=mediaccc&id=38c3")
        );
        assert_eq!(external_category_href("twitch", ""), None);
        assert_eq!(external_media_href("  "), None);
        // A credentialed or script address never becomes a route,
        // and id hrefs trim like the video card's do.
        for url in [
            "javascript:alert(1)",
            "https://user:pw@example.test/v",
            "https:///v",
            "https://example.test\\@evil.example/v",
            "https://example.test/a b",
        ] {
            assert_eq!(external_media_href(url), None, "{url}");
        }
        assert_eq!(
            external_channel_href(" mediaccc ", " 38c3 ").as_deref(),
            Some("#/external-channel?platform=mediaccc&id=38c3")
        );
        // At the caps a route still forms; past them the id,
        // platform, or page address is refused whole instead of
        // encoding a giant hash.
        assert!(external_channel_href(
            &"p".repeat(MAX_PLATFORM_ID_CHARS),
            &"i".repeat(MAX_EXTERNAL_ID_CHARS)
        )
        .is_some());
        assert_eq!(
            external_channel_href(&"p".repeat(MAX_PLATFORM_ID_CHARS + 1), "id"),
            None
        );
        assert_eq!(
            external_playlist_href("twitch", &"i".repeat(MAX_EXTERNAL_ID_CHARS + 1)),
            None
        );
        assert_eq!(
            external_media_href(&format!("https://example.test/{}", "a".repeat(8192))),
            None
        );
        assert!(original_link("javascript:alert(1)", "twitch").is_none());
        assert!(original_link("https://user:pw@example.test/", "twitch").is_none());
        assert!(original_link("https://www.twitch.tv/example", "twitch").is_some());
    }

    #[test]
    fn load_command_resolves_embed_direct_and_unsupported_pages() {
        let item = |platform: &str, id: &str, url: &str| ExternalItem {
            platform: platform.to_owned(),
            id: id.to_owned(),
            url: url.to_owned(),
            ..Default::default()
        };
        // A platform page becomes its embed, start carried as
        // the command's start time.
        let command = external_load_command(
            &item(
                "soundcloud",
                "123",
                "https://soundcloud.com/artist-name/track-name",
            ),
            "example.org",
            30.0,
        )
        .unwrap();
        assert_eq!(
            command,
            BridgeCommand::LoadExternal {
                video_id: "123".to_owned(),
                url: "https://w.soundcloud.com/player/?url=https%3A%2F%2Fsoundcloud.com%2Fartist-name%2Ftrack-name&auto_play=false"
                    .to_owned(),
                embed: true,
                mime_type: None,
                start_time: 30.0,
                autoplay: true,
            }
        );
        assert_eq!(command.to_json()["type"], "loadExternal");
        // A direct media file loads as a stream; the `#t=` fragment
        // the native element would take is not duplicated in the URL.
        let command =
            external_load_command(&item("", "", "https://example.com/movie.mp4"), "", 12.0)
                .unwrap();
        assert_eq!(
            command,
            BridgeCommand::LoadExternal {
                video_id: "https://example.com/movie.mp4".to_owned(),
                url: "https://example.com/movie.mp4".to_owned(),
                embed: false,
                mime_type: None,
                start_time: 12.0,
                autoplay: true,
            }
        );
        // A page naming no embed or stream, and an item with no
        // URL at all, error instead of loading the page as media.
        assert!(external_load_command(
            &item("rumble", "v1", "https://rumble.com/v1-some-slug.html"),
            "example.org",
            0.0,
        )
        .is_err());
        assert!(external_load_command(&item("twitch", "1", ""), "example.org", 0.0).is_err());
        assert_eq!(ExternalPlayState::default(), ExternalPlayState::Idle);
    }

    #[test]
    fn embed_plan_frames_only_allowlisted_platform_hosts() {
        // A derivable platform embed and a direct file play; a page
        // naming neither stays unsupported with its fallback link.
        // Dailymotion's legacy embed was sunset in Feb 2026 and
        // needs the owner's Player ID, so it stays unsupported.
        assert_eq!(
            external_embed_plan(
                "dailymotion",
                "https://www.dailymotion.com/video/x123abc",
                "example.org",
                0.0,
            ),
            ExternalPlayback::Unsupported
        );
        assert!(matches!(
            external_embed_plan("", "https://example.com/movie.mp4", "", 0.0),
            ExternalPlayback::Native { audio: false, .. }
        ));
        // A media.ccc.de talk plays through voctoweb's embed
        // player; its conference page has no player to frame.
        assert_eq!(
            external_embed_plan("mediaccc", "https://media.ccc.de/v/talk-1", "", 0.0),
            ExternalPlayback::Embed {
                src: "https://media.ccc.de/v/talk-1/oembed".to_owned()
            }
        );
        assert_eq!(
            external_embed_plan("mediaccc", "https://media.ccc.de/c/38c3", "", 0.0),
            ExternalPlayback::Unsupported
        );
        assert!(embed_src_allowed(
            "mediaccc",
            "https://media.ccc.de/v/talk-1",
            "https://media.ccc.de/v/talk-1/oembed"
        ));
        assert!(!embed_src_allowed(
            "mediaccc",
            "https://media.ccc.de/v/talk-1",
            "https://www.dailymotion.com/embed/video/x123abc"
        ));
        // The iframe boundary itself: only the platform's own embed
        // hosts over https, PeerTube only on the item's instance.
        assert!(embed_src_allowed(
            "twitch",
            "https://www.twitch.tv/streamer",
            "https://player.twitch.tv/?channel=streamer&parent=example.org"
        ));
        assert!(!embed_src_allowed(
            "twitch",
            "https://www.twitch.tv/streamer",
            "https://www.dailymotion.com/embed/video/x123abc"
        ));
        assert!(!embed_src_allowed(
            "",
            "https://example.com/watch",
            "https://evil.example/embed"
        ));
        assert!(!embed_src_allowed(
            "dailymotion",
            "https://www.dailymotion.com/video/x123abc",
            "http://www.dailymotion.com/embed/video/x123abc"
        ));
        assert!(!embed_src_allowed(
            "dailymotion",
            "https://www.dailymotion.com/video/x123abc",
            "https://user@www.dailymotion.com/embed/video/x123abc"
        ));
        assert!(embed_src_allowed(
            "peertube",
            "https://videos.example.org/w/12345678-1234-1234-1234-123456789abc",
            "https://videos.example.org/videos/embed/12345678-1234-1234-1234-123456789abc"
        ));
        assert!(!embed_src_allowed(
            "peertube",
            "https://videos.example.org/w/12345678-1234-1234-1234-123456789abc",
            "https://other.example.org/videos/embed/12345678-1234-1234-1234-123456789abc"
        ));
    }

    #[test]
    fn mediaccc_talk_embeds_end_to_end_and_the_rest_errors_honestly() {
        let embed = Some("https://media.ccc.de/v/38c3-1-talk/oembed".to_owned());
        for url in [
            "https://media.ccc.de/v/38c3-1-talk",
            "https://media.ccc.de/v/38c3-1-talk/",
            "https://www.media.ccc.de/v/38c3-1-talk#video&t=60",
            "https://media.ccc.de/v/38c3-1-talk/oembed",
        ] {
            assert_eq!(mediaccc_embed_url(url), embed, "{url}");
        }
        for url in [
            "http://media.ccc.de/v/38c3-1-talk",
            "https://media.ccc.de/c/38c3",
            "https://media.ccc.de/v/",
            "https://media.ccc.de/v/a/b",
            "https://media.ccc.de/v/..",
            "https://media.ccc.de/v/talk%2f..",
            "https://user@media.ccc.de/v/talk-1",
            "https://media.ccc.de:8443/v/talk-1",
            "https://evil.example/v/talk-1",
        ] {
            assert_eq!(mediaccc_embed_url(url), None, "{url}");
        }
        // The bridge load carries the same embed the iframe
        // renders, so a talk plays on both paths.
        let talk = ExternalItem {
            platform: "mediaccc".to_owned(),
            id: "guid-1".to_owned(),
            url: "https://media.ccc.de/v/38c3-1-talk".to_owned(),
            ..Default::default()
        };
        assert_eq!(
            external_load_command(&talk, "", 0.0).unwrap(),
            BridgeCommand::LoadExternal {
                video_id: "guid-1".to_owned(),
                url: "https://media.ccc.de/v/38c3-1-talk/oembed".to_owned(),
                embed: true,
                mime_type: None,
                start_time: 0.0,
                autoplay: true,
            }
        );
        // What still cannot play says which platform and why,
        // instead of one generic failure for everything.
        let live = ExternalItem {
            platform: "bilibili".to_owned(),
            id: "live123_0".to_owned(),
            url: "https://live.bilibili.com/123".to_owned(),
            ..Default::default()
        };
        let error = external_load_command(&live, "", 0.0).unwrap_err();
        assert!(error.starts_with("Bilibili live rooms"), "{error}");
        let conference = ExternalItem {
            url: "https://media.ccc.de/c/38c3".to_owned(),
            ..talk
        };
        assert!(external_load_command(&conference, "", 0.0)
            .unwrap_err()
            .starts_with("Only media.ccc.de talk pages"));
    }

    #[test]
    fn external_host_dispatch_and_cleanup_follow_the_wiring() {
        // The shell's dispatch wins, the mount callback alone means
        // the screen dispatches itself, neither means not wired.
        assert_eq!(external_dispatch(true, true), ExternalDispatch::Shell);
        assert_eq!(external_dispatch(true, false), ExternalDispatch::Shell);
        assert_eq!(external_dispatch(false, true), ExternalDispatch::Bridge);
        assert_eq!(external_dispatch(false, false), ExternalDispatch::NotWired);
        // Unmount stops only a playback this screen requested.
        assert_eq!(external_cleanup_commands(true), [BridgeCommand::Stop]);
        assert!(external_cleanup_commands(false).is_empty());
    }

    #[test]
    fn external_player_load_keeps_the_state_events_drive() {
        let item = ExternalItem {
            url: "https://example.com/movie.mp4".to_owned(),
            ..Default::default()
        };
        let (mut player, command) = external_player_load(&item, "", 0.0).unwrap();
        assert!(matches!(command, BridgeCommand::LoadExternal { .. }));
        assert_eq!(player.state, PlayerState::Loading);
        // The bridge confirming playback is what moves the status,
        // and the toggle then pauses through the same player.
        player.apply_event(crate::player::BridgeEvent::Playing);
        assert_eq!(player.state, PlayerState::Playing);
        assert_eq!(player.toggle(), [BridgeCommand::Pause]);
        assert_eq!(player.stop(), [BridgeCommand::Stop]);
        assert_eq!(player.state, PlayerState::Idle);
    }

    #[test]
    fn item_from_value_drops_unsafe_urls_and_counts() {
        let item = ExternalItem::from_value(&json!({
            "platform": "twitch", "id": "1", "url": "http://twitch.tv/x",
            "title": " Stream ", "viewCount": -5, "isLive": true
        }));
        assert_eq!(item.url, "");
        assert_eq!(item.title, "Stream");
        assert_eq!(item.view_count, None);
        assert!(item.is_live);
        assert_eq!(item.play_href(), None);
    }

    #[test]
    fn external_lists_and_display_text_are_capped_and_clean() {
        // A byte-capped fetch body still fits millions of empty
        // objects; the list parsers mount at most the feed cap.
        let many = Value::Array(vec![json!({}); MAX_EXTERNAL_LIST + 5]);
        assert_eq!(items_from_value(&many).len(), MAX_EXTERNAL_LIST);
        assert_eq!(categories_from_value(&many).len(), MAX_EXTERNAL_LIST);
        assert_eq!(channels_from_value(&many).len(), MAX_EXTERNAL_LIST);
        assert_eq!(playlists_from_value(&many).len(), MAX_EXTERNAL_LIST);
        let cards = Value::Array(vec![
            json!({ "kind": "item", "item": {} });
            MAX_EXTERNAL_LIST + 5
        ]);
        assert_eq!(cards_from_value(&cards).len(), MAX_EXTERNAL_LIST);

        // Display fields drop bidi/control characters (a U+202E
        // in a title disguises the text around it) and cap,
        // while description newlines survive.
        let long = format!("\u{202e}{}", "x".repeat(600));
        let item = ExternalItem::from_value(&json!({
            "title": long, "author": "A\u{2066}B\u{7}C", "category": "Games\u{202e}"
        }));
        assert_eq!(item.title, "x".repeat(500));
        assert_eq!(item.author, "ABC");
        assert_eq!(item.category, "Games");
        let channel = ExternalChannel::from_value(&json!({
            "name": "Chan\u{202e}", "description": "a\nb\u{202e}c\u{7}d"
        }));
        assert_eq!(channel.name, "Chan");
        assert_eq!(channel.description, "a\nbcd");
        assert_eq!(
            external_load_error_text("twitch", "down\u{202e}stream"),
            "downstream"
        );

        // Id fields cap by dropping whole, never truncating
        // into another channel's id; at the cap they survive.
        let giant = "i".repeat(MAX_EXTERNAL_ID_CHARS + 1);
        let item = ExternalItem::from_value(&json!({
            "platform": "p".repeat(MAX_PLATFORM_ID_CHARS + 1),
            "id": giant, "channelId": giant, "categoryId": giant
        }));
        assert_eq!(item.platform, "");
        assert_eq!(item.id, "");
        assert_eq!(item.channel_id, "");
        assert_eq!(item.category_id, "");
        let channel = ExternalChannel::from_value(&json!({
            "platform": "peertube", "id": "i".repeat(MAX_EXTERNAL_ID_CHARS)
        }));
        assert_eq!(channel.id.len(), MAX_EXTERNAL_ID_CHARS);
        assert_eq!(ExternalPlaylist::from_value(&json!({ "id": giant })).id, "");
        assert_eq!(ExternalCategory::from_value(&json!({ "id": giant })).id, "");

        // Chat name/text and reward title/prompt take the same
        // cleaning at their existing caps.
        let message = parse_twitch_chat_message(
            "@display-name=View\u{202e}er;id=abc :viewer!viewer@viewer.tmi.twitch.tv PRIVMSG #example :hi\u{2066}there",
            99,
        )
        .unwrap();
        assert_eq!(message.name, "Viewer");
        assert_eq!(message.text, "hithere");
        let rewards = twitch_channel_rewards_from_value(&json!({
            "data": { "user": {
                "id": "7",
                "channel": {
                    "communityPointsSettings": {
                        "isEnabled": true,
                        "name": "Coins\u{202e}",
                        "customRewards": [{
                            "id": "reward-1", "title": "Hydrate\u{202e}",
                            "prompt": "Drink\u{7} water", "cost": 500,
                            "isEnabled": true, "pricingType": "POINTS"
                        }]
                    }
                }
            } }
        }))
        .unwrap();
        assert_eq!(rewards.points_name, "Coins");
        assert_eq!(rewards.rewards[0].title, "Hydrate");
        assert_eq!(rewards.rewards[0].prompt, "Drink water");
    }

    #[test]
    fn twitch_live_item_without_a_flag_is_still_live() {
        // The route document of a running stream: its address
        // is the channel page, and a round-tripped row may
        // carry `liveNow` or no flag at all. Watching and chat
        // need no account for either shape.
        for doc in [
            json!({"platform": "twitch", "id": "s1",
                   "url": "https://www.twitch.tv/chan"}),
            json!({"platform": "twitch", "id": "s1", "liveNow": true,
                   "url": "https://www.twitch.tv/chan"}),
            json!({"platform": "twitch", "id": "s1",
                   "url": "https://player.twitch.tv/?channel=chan&parent=example.org"}),
        ] {
            let item = ExternalItem::from_value(&doc);
            assert!(item.is_live, "{doc}");
            assert_eq!(twitch_live_chat_login(&item).as_deref(), Some("chan"));
        }
        // An explicit false wins over the channel address and
        // over a stale round-tripped `liveNow`.
        for doc in [
            json!({"platform": "twitch", "id": "s1", "isLive": false,
                   "url": "https://www.twitch.tv/chan"}),
            json!({"platform": "twitch", "id": "s1", "isLive": false,
                   "liveNow": true, "url": "https://www.twitch.tv/chan"}),
        ] {
            assert!(!ExternalItem::from_value(&doc).is_live, "{doc}");
        }
        // A VOD, a clip, and the directory are not the stream.
        for url in [
            "https://www.twitch.tv/videos/123",
            "https://www.twitch.tv/chan/clip/Slug",
            "https://www.twitch.tv/directory",
            "https://player.twitch.tv/?video=123",
        ] {
            let item = ExternalItem::from_value(&json!({
                "platform": "twitch", "id": "v1", "url": url
            }));
            assert!(!item.is_live, "{url}");
            assert_eq!(twitch_live_login(url), None);
        }
    }

    #[test]
    fn mediaccc_conference_becomes_channel_and_talks_newest_first() {
        let doc = json!({
            "acronym": "38c3", "title": "38th Chaos Communication Congress",
            "logo_url": "https://static.media.ccc.de/logo.png",
            "events": [
                { "guid": "old", "title": "Old talk",
                  "frontend_link": "https://media.ccc.de/v/old",
                  "release_date": "2024-12-27T10:00:00.000+01:00", "length": 1800 },
                { "guid": "new", "title": "New talk",
                  "frontend_link": "https://media.ccc.de/v/new",
                  "thumb_url": "https://static.media.ccc.de/new.jpg",
                  "release_date": "2024-12-28", "view_count": 42 },
                { "guid": "offsite", "title": "Offsite",
                  "frontend_link": "https://example.com/v/offsite" },
                { "title": "No guid", "frontend_link": "https://media.ccc.de/v/x" }
            ]
        });
        let (channel, items) = mediaccc_conference_from_value(&doc).unwrap();
        assert_eq!(channel.platform, "mediaccc");
        assert_eq!(channel.url, "https://media.ccc.de/c/38c3");
        let ids: Vec<_> = items.iter().map(|item| item.id.as_str()).collect();
        assert_eq!(ids, ["new", "old"]);
        assert_eq!(items[0].author, channel.name);
        assert_eq!(items[0].view_count, Some(42));
        assert_eq!(items[1].duration, Some(1800));
        assert_eq!(
            items[0].play_href().as_deref(),
            Some("#/external-media?url=https%3A%2F%2Fmedia.ccc.de%2Fv%2Fnew")
        );
        assert_eq!(
            mediaccc_conference_from_value(&json!({ "acronym": ".." })),
            None
        );
        assert_eq!(
            mediaccc_conference_url("38c3").as_deref(),
            Some("https://api.media.ccc.de/public/conferences/38c3")
        );
        assert_eq!(mediaccc_conference_url("../etc"), None);
    }

    #[test]
    fn iso_timestamps_parse_dates_offsets_and_reject_garbage() {
        assert_eq!(iso_timestamp_ms("1970-01-01"), Some(0));
        assert_eq!(iso_timestamp_ms("1970-01-01T01:00:00+01:00"), Some(0));
        assert_eq!(iso_timestamp_ms("1970-01-02T00:00:00Z"), Some(86_400_000));
        assert_eq!(iso_timestamp_ms("not a date"), None);
        assert_eq!(iso_timestamp_ms("2024-13-01"), None);
        assert_eq!(iso_timestamp_ms("2024-02-31"), None);
        assert_eq!(iso_timestamp_ms("2024-01-01T10:-5:00Z"), None);
        assert_eq!(iso_timestamp_ms("2024-01-01T10:00:00+99:99"), None);
        assert_eq!(iso_timestamp_ms("999999999999-01-01"), None);
    }
    #[test]
    fn channel_urls_match_each_platforms_js_cases() {
        let parse = parse_external_channel_url;
        // Twitch: only addresses, clip/video pages are not channels,
        // an all-digit login keeps apart from user IDs with an @.
        assert_eq!(
            parse("twitch", "https://www.twitch.tv/Streamer_1").as_deref(),
            Some("streamer_1")
        );
        assert_eq!(
            parse("twitch", "https://www.twitch.tv/streamer/videos").as_deref(),
            Some("streamer")
        );
        assert_eq!(
            parse("twitch", "https://www.twitch.tv/12345").as_deref(),
            Some("@12345")
        );
        assert_eq!(parse("twitch", "streamer"), None);
        assert_eq!(
            parse("twitch", "https://www.twitch.tv/streamer/clip/SomeClip"),
            None
        );
        assert_eq!(parse("twitch", "https://www.twitch.tv/videos/12345"), None);
        assert_eq!(parse("twitch", "https://www.twitch.tv/directory"), None);
        // SoundCloud: bare host, user subpages, all-digit permalinks.
        assert_eq!(
            parse("soundcloud", "https://soundcloud.com/Artist").as_deref(),
            Some("artist")
        );
        assert_eq!(
            parse("soundcloud", "soundcloud.com/artist/sets/").as_deref(),
            Some("artist")
        );
        assert_eq!(
            parse("soundcloud", "https://soundcloud.com/123").as_deref(),
            Some("@123")
        );
        assert_eq!(
            parse("soundcloud", "https://soundcloud.com/artist/track-1"),
            None
        );
        assert_eq!(parse("soundcloud", "https://soundcloud.com/discover"), None);
        assert_eq!(parse("soundcloud", "artist"), None);
        // Odysee: references, lbry://, fragment prefix, decoded names.
        assert_eq!(
            parse("odysee", "https://odysee.com/@Creator:a1?view=content").as_deref(),
            Some("@Creator:a1")
        );
        assert_eq!(
            parse("odysee", "https://odysee.com/@Creator#A1").as_deref(),
            Some("@Creator:a1")
        );
        assert_eq!(
            parse("odysee", "https://www.odysee.com/@Creator/").as_deref(),
            Some("@Creator")
        );
        assert_eq!(
            parse("odysee", "lbry://@Creator#a1").as_deref(),
            Some("@Creator:a1")
        );
        assert_eq!(
            parse("odysee", "@Creator:a1").as_deref(),
            Some("@Creator:a1")
        );
        assert_eq!(
            parse("odysee", "https://odysee.com/@Creator:a1/video:b2"),
            None
        );
        assert_eq!(parse("odysee", "https://odysee.com/video:b2"), None);
        assert_eq!(parse("odysee", "https://odysee.com/@Creator:xyz"), None);
        assert_eq!(parse("odysee", "https://odysee.com:8443/@Creator"), None);
        assert_eq!(
            parse("odysee", "https://user:pass@odysee.com/@Creator"),
            None
        );
        // Rumble: c/ and user/ channels, video pages are not.
        assert_eq!(
            parse("rumble", "https://rumble.com/c/ExampleChannel/videos?e9s=x").as_deref(),
            Some("c/ExampleChannel")
        );
        assert_eq!(
            parse("rumble", " https://rumble.com/user/Example_User.2 ").as_deref(),
            Some("user/Example_User.2")
        );
        assert_eq!(
            parse("rumble", "https://rumble.com/v1abc11-example-video.html"),
            None
        );
        assert_eq!(
            parse("rumble", "https://rumble.com/c/Example%20Channel"),
            None
        );
        assert_eq!(parse("rumble", "ftp://rumble.com/c/ExampleChannel"), None);
        // Dailymotion: user pages, older /user/ ones, bare host.
        assert_eq!(
            parse("dailymotion", "https://www.dailymotion.com/example-user").as_deref(),
            Some("example-user")
        );
        assert_eq!(
            parse("dailymotion", "dailymotion.com/example-user/videos").as_deref(),
            Some("example-user")
        );
        assert_eq!(
            parse(
                "dailymotion",
                "https://www.dailymotion.com/user/example-user"
            )
            .as_deref(),
            Some("example-user")
        );
        assert_eq!(
            parse("dailymotion", "https://www.dailymotion.com/video/xvideo1"),
            None
        );
        assert_eq!(parse("dailymotion", "https://www.dailymotion.com/.."), None);
        assert_eq!(
            parse(
                "dailymotion",
                "https://user@www.dailymotion.com/example-user"
            ),
            None
        );
        // Bilibili: space pages and the mobile site's, not collections.
        assert_eq!(
            parse("bilibili", "https://space.bilibili.com/123456").as_deref(),
            Some("123456")
        );
        assert_eq!(
            parse("bilibili", "space.bilibili.com/123456/video?spm_id_from=1").as_deref(),
            Some("123456")
        );
        assert_eq!(
            parse("bilibili", "https://space.bilibili.com/123456/upload/video").as_deref(),
            Some("123456")
        );
        assert_eq!(
            parse("bilibili", "https://m.bilibili.com/space/123456").as_deref(),
            Some("123456")
        );
        assert_eq!(
            parse(
                "bilibili",
                "https://space.bilibili.com/123456/lists/789?type=season"
            ),
            None
        );
        assert_eq!(parse("bilibili", "https://space.bilibili.com/0123"), None);
        assert_eq!(
            parse("bilibili", "https://www.bilibili.com/video/BV1xx411c7mD"),
            None
        );
        // media.ccc.de: conference pages, tracks below them included.
        assert_eq!(
            parse("mediaccc", "https://media.ccc.de/c/ExC24/Some%20Track").as_deref(),
            Some("ExC24")
        );
        assert_eq!(
            parse("mediaccc", "https://media.ccc.de/v/exc24-1-talk"),
            None
        );
        // PeerTube: any instance host, remote handles keep their host.
        assert_eq!(
            parse("peertube", "https://video.example.org/c/my_channel").as_deref(),
            Some("my_channel@video.example.org")
        );
        assert_eq!(
            parse(
                "peertube",
                "https://Video.Example.org/video-channels/my_channel/videos?sort=-views"
            )
            .as_deref(),
            Some("my_channel@video.example.org")
        );
        assert_eq!(
            parse(
                "peertube",
                "https://tube.example.net/c/my_channel@Video.Example.org/videos"
            )
            .as_deref(),
            Some("my_channel@video.example.org")
        );
        assert_eq!(
            parse(
                "peertube",
                "https://tube.example.net/video-channels/my_channel%40video.example.org"
            )
            .as_deref(),
            Some("my_channel@video.example.org")
        );
        for url in [
            "https://www.youtube.com/c/my_channel",
            "https://twitch.tv/c/my_channel",
            "https://192.0.2.1/c/my_channel",
            "https://localhost/c/my_channel",
            "https://tube.local/c/my_channel",
            "https://video.example.org:8443/c/my_channel",
            "https://user:pass@video.example.org/c/my_channel",
            "https://video.example.org/c/my_channel@youtube.com",
            "https://video.example.org/c/..",
            "https://video.example.org/a/my_account",
            "ftp://video.example.org/c/my_channel",
            "not a url",
        ] {
            assert_eq!(parse("peertube", url), None, "{url}");
        }
        assert_eq!(parse("unknown", "https://twitch.tv/streamer"), None);
    }

    #[test]
    fn find_external_channel_walks_the_usual_order() {
        assert_eq!(
            find_external_channel("https://space.bilibili.com/123456", true),
            Some(("bilibili", "123456".to_owned()))
        );
        assert_eq!(
            find_external_channel("https://www.dailymotion.com/example-user", true),
            Some(("dailymotion", "example-user".to_owned()))
        );
        // PeerTube matches channel paths on any host, so it comes
        // last and any_host: false skips it entirely.
        assert_eq!(
            find_external_channel("https://video.example.org/c/my_channel", true),
            Some(("peertube", "my_channel@video.example.org".to_owned()))
        );
        assert_eq!(
            find_external_channel("https://video.example.org/c/my_channel", false),
            None
        );
        assert_eq!(
            find_external_channel("https://example.org/about", true),
            None
        );
        assert_eq!(
            platform_by_host("www.twitch.tv").map(|meta| meta.id),
            Some("twitch")
        );
        assert_eq!(platform_by_host("twitch.tv.example.test"), None);
        assert_eq!(platform_domains("bilibili"), ["bilibili.com", "b23.tv"]);
        assert_eq!(platform_icon("mediaccc"), Some(["fab", "ccc"]));
        assert!(is_known_platform("peertube") && !is_known_platform("vimeo"));
        assert_eq!(platform_channel_key("twitch", "123"), "twitch:123");
        assert_eq!(platform_item_key("twitch", "123", "v1"), "twitch:123\nv1");
    }

    #[test]
    fn peertube_video_pages_and_search_servers() {
        let uuid = "123e4567-e89b-12d3-a456-426614174000";
        assert_eq!(
            peertube_yt_dlp_url(&format!("https://Video.Example.org/videos/watch/{uuid}"))
                .as_deref(),
            Some(format!("peertube:video.example.org:{uuid}").as_str())
        );
        assert_eq!(
            peertube_yt_dlp_url(&format!(
                "https://video.example.org/videos/embed/{uuid}?start=30s"
            ))
            .as_deref(),
            Some(format!("peertube:video.example.org:{uuid}").as_str())
        );
        assert_eq!(peertube_yt_dlp_url("https://vimeo.com/123456789"), None);
        assert_eq!(
            peertube_yt_dlp_url(&format!("https://www.youtube.com/w/{uuid}")),
            None
        );
        assert_eq!(
            peertube_search_server("sepiasearch.org").as_deref(),
            Some("sepiasearch.org")
        );
        assert_eq!(
            peertube_search_server("https://video.example.org/search").as_deref(),
            Some("video.example.org")
        );
        assert_eq!(peertube_search_server("localhost"), None);
        assert_eq!(peertube_search_server(""), None);
    }

    #[test]
    fn twitch_addresses_chat_targets_and_embeds() {
        assert_eq!(
            twitch_channel_login(" @Streamer_1 ").as_deref(),
            Some("streamer_1")
        );
        assert_eq!(
            twitch_vod_id("https://www.twitch.tv/videos/12345?t=1h").as_deref(),
            Some("12345")
        );
        assert_eq!(
            twitch_chat_target("https://www.twitch.tv/Example_1", true),
            Some(TwitchChatTarget::Live("example_1".to_owned()))
        );
        assert_eq!(
            twitch_chat_target("https://www.twitch.tv/videos/12345", false),
            Some(TwitchChatTarget::Replay("12345".to_owned()))
        );
        assert_eq!(
            twitch_chat_target("https://www.twitch.tv/directory", true),
            None
        );
        assert_eq!(
            parse_twitch_embed_url(
                "https://player.twitch.tv/?channel=Example_Streamer&parent=example.org"
            ),
            Some(TwitchEmbed::Channel("example_streamer".to_owned()))
        );
        assert_eq!(
            parse_twitch_embed_url("https://player.twitch.tv/?video=12345"),
            Some(TwitchEmbed::Video("12345".to_owned()))
        );
        assert_eq!(
            parse_twitch_embed_url("https://clips.twitch.tv/SomeClip-123"),
            Some(TwitchEmbed::Clip {
                slug: "SomeClip-123".to_owned(),
                login: None
            })
        );
        assert_eq!(
            parse_twitch_embed_url("https://www.twitch.tv/Streamer/clip/SomeClip"),
            Some(TwitchEmbed::Clip {
                slug: "SomeClip".to_owned(),
                login: Some("streamer".to_owned())
            })
        );
        assert_eq!(
            parse_twitch_embed_url("https://player.twitch.tv/?channel=bad name"),
            None
        );
        assert_eq!(
            parse_twitch_embed_url("https://clips.twitch.tv.example.test/SomeClip"),
            None
        );
        assert_eq!(
            parse_twitch_embed_url("https://www.twitch.tv/streamer"),
            None
        );
    }

    #[test]
    fn twitch_chat_message_reads_its_irc_line() {
        let message = parse_twitch_chat_message(
            "@badge-info=subscriber/14;badges=moderator/1,subscriber/12;display-name=Viewer;color=#123ABC;emotes=25:0-4;id=abc;tmi-sent-ts=1234 :viewer!viewer@viewer.tmi.twitch.tv PRIVMSG #example :Kappa <b>hello</b>",
            99,
        )
        .unwrap();
        assert_eq!(message.id, "abc");
        assert_eq!(message.login, "viewer");
        assert_eq!(message.name, "Viewer");
        assert_eq!(message.text, "Kappa <b>hello</b>");
        assert_eq!(message.color, "#123ABC");
        assert_eq!(message.timestamp, 1234);
        assert_eq!(message.badges, ["moderator/1", "subscriber/12"]);
        assert_eq!(message.subscriber_months, Some(14));
        assert_eq!(message.emotes.len(), 1);
        assert_eq!(message.emotes[0].id, "25");
        assert!(!message.action && !message.first && message.reward_id.is_none());
        assert_eq!(parse_twitch_chat_message("PING :tmi.twitch.tv", 99), None);

        let special = parse_twitch_chat_message(
            "@bits=100;custom-reward-id=0f3a-reward;first-msg=1;id=a3;msg-id=highlighted-message :viewer!viewer@viewer.tmi.twitch.tv PRIVMSG #example :hi",
            99,
        )
        .unwrap();
        assert!(special.first && special.highlighted);
        assert_eq!(special.reward_id.as_deref(), Some("0f3a-reward"));
        assert_eq!(special.bits, 100);
        assert_eq!(special.timestamp, 99);

        // Shared-chat copies carry the source channel's badges and ID.
        let foreign = parse_twitch_chat_message(
            "@badges=bits/100;display-name=Viewer;id=copy-1;room-id=111;source-badges=moderator/1;source-id=original-1;source-room-id=222;tmi-sent-ts=5 :viewer!viewer@viewer.tmi.twitch.tv PRIVMSG #example :hi",
            99,
        )
        .unwrap();
        assert_eq!(foreign.source_room_id.as_deref(), Some("222"));
        assert_eq!(foreign.source_id.as_deref(), Some("original-1"));
        assert_eq!(foreign.badges, ["moderator/1"]);
    }

    #[test]
    fn twitch_rewards_document_and_redeem_plan() {
        let doc = json!({
            "data": { "user": {
                "id": "7",
                "self": { "subscriptionBenefit": null },
                "channel": {
                    "self": { "communityPoints": { "balance": 1200 } },
                    "communityPointsSettings": {
                        "isEnabled": true,
                        "name": " Coins ",
                        "image": { "url": "https://static-cdn.jtvnw.net/coins.png" },
                        "emoteVariants": [{
                            "isUnlockable": true,
                            "emote": { "id": "25", "token": "Kappa" },
                            "modifications": [{
                                "emote": { "id": "25_h", "token": "KappaH" },
                                "modifier": { "id": "H" }
                            }, {
                                "emote": { "id": "25_b", "token": "Kappa\u{202e}H" },
                                "modifier": { "id": "B" }
                            }]
                        }, {
                            "isUnlockable": true,
                            "emote": { "id": "26", "token": "Kap\u{2066}pa" },
                            "modifications": []
                        }],
                        "customRewards": [
                            { "id": "reward-1", "title": "Hydrate", "prompt": "", "cost": 500,
                              "isEnabled": true, "isPaused": false, "isInStock": true,
                              "isSubOnly": true, "isUserInputRequired": false,
                              "pricingType": "POINTS", "cooldownExpiresAt": null,
                              "backgroundColor": "#123ABC",
                              "image": null,
                              "defaultImage": { "url2x": "https://static-cdn.jtvnw.net/reward-1.png" } },
                            { "id": "reward-2", "title": "Song request", "prompt": "Which song?",
                              "cost": 100, "isEnabled": true, "isInStock": false,
                              "isUserInputRequired": true, "pricingType": "POINTS" },
                            { "id": "off", "title": "Off", "cost": 1, "isEnabled": false,
                              "pricingType": "POINTS" },
                            { "id": "bits", "title": "Bits", "cost": 1, "isEnabled": true,
                              "pricingType": "BITS" }
                        ],
                        "automaticRewards": [
                            { "type": "SEND_HIGHLIGHTED_MESSAGE", "cost": 300, "isEnabled": true },
                            { "type": "CHOSEN_SUB_EMOTE_UNLOCK", "cost": 200, "isEnabled": true },
                            { "type": "GIGANTIFY_AN_EMOTE", "cost": 1, "isEnabled": true }
                        ]
                    }
                }
            } }
        });
        let rewards = twitch_channel_rewards_from_value(&doc).unwrap();
        assert_eq!(rewards.channel_id, "7");
        assert_eq!(rewards.balance, 1200);
        assert_eq!(rewards.points_name, "Coins");
        assert_eq!(rewards.emotes.len(), 1);
        assert_eq!(rewards.emotes[0].modifications.len(), 1);
        let listed: Vec<_> = rewards
            .rewards
            .iter()
            .map(|reward| (reward.kind.as_str(), reward.id.as_str(), reward.cost))
            .collect();
        assert_eq!(
            listed,
            [
                ("custom", "reward-2", 100),
                ("CHOSEN_SUB_EMOTE_UNLOCK", "CHOSEN_SUB_EMOTE_UNLOCK", 200),
                ("SEND_HIGHLIGHTED_MESSAGE", "SEND_HIGHLIGHTED_MESSAGE", 300),
                ("custom", "reward-1", 500),
            ]
        );
        let hydrate = &rewards.rewards[3];
        assert!(hydrate.sub_only);
        assert_eq!(hydrate.color.as_deref(), Some("#123ABC"));
        assert_eq!(
            hydrate.image.as_deref(),
            Some("https://static-cdn.jtvnw.net/reward-1.png")
        );
        assert!(rewards.rewards[0].sold_out && rewards.rewards[0].needs_text);
        assert!(rewards.rewards[1].needs_emote);

        // No channel points, no rewards.
        assert_eq!(
            twitch_channel_rewards_from_value(&json!({ "data": { "user": null } })),
            None
        );

        let song = &rewards.rewards[0];
        assert_eq!(
            twitch_redeem_plan("7", song, "  ", "", "tx1"),
            Err("The reward needs a message")
        );
        let plan = twitch_redeem_plan("7", song, "  a song  ", "", "tx1").unwrap();
        assert_eq!(plan.field, "redeemCommunityPointsCustomReward");
        assert_eq!(plan.input["textInput"], "a song");
        assert_eq!(plan.input["prompt"], "Which song?");
        assert_eq!(plan.input["transactionID"], "tx1");
        let highlight = &rewards.rewards[2];
        let plan = twitch_redeem_plan("7", highlight, "look", "", "tx2").unwrap();
        assert_eq!(plan.field, "sendHighlightedChatMessage");
        assert_eq!(plan.input["message"], "look");
        let unlock = &rewards.rewards[1];
        assert_eq!(
            twitch_redeem_plan("7", unlock, "", "", "tx3"),
            Err("The reward needs an emote")
        );
        // A spend plan refuses a malformed channel, transaction
        // id, emote, or message instead of sending it.
        assert!(twitch_redeem_plan("", song, "a song", "", "tx1").is_err());
        assert!(twitch_redeem_plan("7", song, "a song", "", "").is_err());
        assert!(twitch_redeem_plan("7", song, "a song", "", "tx 1").is_err());
        assert!(twitch_redeem_plan("7", unlock, "", "../x", "tx3").is_err());
        assert!(twitch_redeem_plan("7", song, &"x".repeat(501), "", "tx1").is_err());
    }

    #[test]
    fn card_mapping_routes_each_kind_to_its_own_page() {
        let cards = cards_from_value(&json!([
            { "kind": "item", "item": {
                "platform": "dailymotion", "id": "x1",
                "url": "https://www.dailymotion.com/video/x1", "title": "Clip",
            } },
            { "kind": "channel", "channel": {
                "platform": "twitch", "id": "some one", "name": "Some One",
            } },
            { "kind": "playlist", "playlist": {
                "platform": "peertube", "id": "pl@host.example", "title": "List",
                "url": "https://host.example/w/p/pl",
            } },
            { "kind": "category", "category": { "platform": "twitch", "id": "g1" } },
            { "kind": "item" },
            { "item": { "platform": "twitch", "id": "v1" } },
        ]));
        let hrefs: Vec<_> = cards.iter().map(ExternalCard::href).collect();
        assert_eq!(
            hrefs,
            [
                Some(
                    "#/external-media?url=https%3A%2F%2Fwww.dailymotion.com%2Fvideo%2Fx1"
                        .to_owned()
                ),
                Some("#/external-channel?platform=twitch&id=some%20one".to_owned()),
                // A playlist opens its playlist page, never the
                // media route for its page URL.
                Some("#/external-playlist?platform=peertube&id=pl%40host.example".to_owned()),
            ]
        );
        assert!(matches!(cards[0], ExternalCard::Item(_)));
        assert!(matches!(cards[1], ExternalCard::Channel(_)));
        assert!(matches!(cards[2], ExternalCard::Playlist(_)));
    }

    #[test]
    fn card_without_a_target_renders_inert() {
        // No URL to play, no platform/id to open: no link at all
        // rather than a guessed route.
        assert_eq!(ExternalCard::Item(ExternalItem::default()).href(), None);
        assert_eq!(
            ExternalCard::Channel(ExternalChannel {
                platform: "twitch".to_owned(),
                ..Default::default()
            })
            .href(),
            None
        );
        assert_eq!(
            ExternalCard::Playlist(ExternalPlaylist {
                id: "pl1".to_owned(),
                url: "https://example.org/playlist/pl1".to_owned(),
                ..Default::default()
            })
            .href(),
            None
        );
        assert_eq!(cards_from_value(&json!({ "kind": "item" })), []);
        assert_eq!(playlists_from_value(&json!(null)), []);
        assert_eq!(channels_from_value(&json!("nope")), []);
    }

    #[test]
    fn shell_fetch_takes_only_the_api_hosts() {
        assert_eq!(
            shell_fetch_platform("https://api-v2.soundcloud.com/users/1/tracks?limit=20"),
            Some(ShellFetchPlatform::SoundCloud)
        );
        for url in [
            "https://api.bilibili.com/x/web-interface/card?mid=1",
            "https://api.live.bilibili.com/room/v1/Room/get_status_info_by_uids?uids%5B%5D=1",
            "https://app.bilibili.com/x/v2/space?mid=1",
        ] {
            assert_eq!(
                shell_fetch_platform(url),
                Some(ShellFetchPlatform::Bilibili),
                "{url}"
            );
        }
        // Page hosts, lookalikes and non-https stay on the
        // caller's plain fetch.
        for url in [
            "https://soundcloud.com/artist",
            "https://www.bilibili.com/video/BV1xx411c7mD",
            "https://api.bilibili.com.evil.example/x",
            "https://evilapi.bilibili.com/x",
            "http://api.bilibili.com/x",
            "https://api.bilibili.com:8443/x",
            "https://user@api-v2.soundcloud.com/users/1",
            "https://api.media.ccc.de/public/conferences/38c3",
        ] {
            assert_eq!(shell_fetch_platform(url), None, "{url}");
        }
    }

    #[test]
    fn client_id_is_set_not_duplicated() {
        assert_eq!(
            soundcloud_url_with_client_id(
                "https://api-v2.soundcloud.com/users/1/tracks?limit=20&linked_partitioning=1",
                "abc"
            ),
            "https://api-v2.soundcloud.com/users/1/tracks?limit=20&linked_partitioning=1&client_id=abc"
        );
        // A rejected ID is replaced, other parameters keep order.
        assert_eq!(
            soundcloud_url_with_client_id(
                "https://api-v2.soundcloud.com/users/1?client_id=old&x=1",
                "new"
            ),
            "https://api-v2.soundcloud.com/users/1?x=1&client_id=new"
        );
        assert_eq!(
            soundcloud_url_with_client_id("https://api-v2.soundcloud.com/playlists/9", "abc"),
            "https://api-v2.soundcloud.com/playlists/9?client_id=abc"
        );
        // An encoded key is the same parameter to URLSearchParams.
        assert_eq!(
            soundcloud_url_with_client_id(
                "https://api-v2.soundcloud.com/users/1?client%5Fid=old&x=1",
                "new"
            ),
            "https://api-v2.soundcloud.com/users/1?x=1&client_id=new"
        );
        // A differently cased key is replaced too, and a fragment
        // (with any ID parked in it) does not survive planning.
        assert_eq!(
            soundcloud_url_with_client_id(
                "https://api-v2.soundcloud.com/users/1?Client_Id=old&x=1#client_id=older",
                "new"
            ),
            "https://api-v2.soundcloud.com/users/1?x=1&client_id=new"
        );
    }

    #[test]
    fn bilibili_shell_answer_becomes_a_document_or_an_error() {
        assert_eq!(
            bilibili_shell_document(&json!({
                "status": 200,
                "body": "{\"code\":0,\"data\":{\"mid\":1}}"
            })),
            Ok(json!({ "code": 0, "data": { "mid": 1 } }))
        );
        // Risk control keeps its JSON body for the folder to name.
        assert_eq!(
            bilibili_shell_document(&json!({
                "status": 412,
                "body": "{\"code\":-412,\"message\":\"risk\"}"
            })),
            Ok(json!({ "code": -412, "message": "risk" }))
        );
        assert_eq!(
            bilibili_shell_document(&json!({ "status": 500, "body": "<html>" })),
            Err("Bilibili returned HTTP 500".to_owned())
        );
        assert!(bilibili_shell_document(&json!({
            "status": 200,
            "body": "x".repeat(MAX_EXTERNAL_FETCH_BYTES + 1),
        }))
        .is_err());
        assert!(bilibili_shell_document(&json!({ "body": "{}" })).is_err());
        assert!(bilibili_shell_document(&json!({ "status": 200 })).is_err());
        assert!(bilibili_shell_document(&json!(null)).is_err());
    }

    #[test]
    fn soundcloud_answer_mirrors_the_js_api_helper() {
        assert_eq!(
            soundcloud_document(200, "{\"id\":1}"),
            Ok(json!({ "id": 1 }))
        );
        assert_eq!(soundcloud_document(404, ""), Ok(Value::Null));
        assert_eq!(
            soundcloud_document(500, ""),
            Err("SoundCloud returned HTTP 500".to_owned())
        );
        assert!(soundcloud_document(200, "not json").is_err());
        assert_eq!(
            soundcloud_document(403, ""),
            Err("SoundCloud returned HTTP 403".to_owned())
        );
    }

    #[test]
    fn soundcloud_plain_web_goes_through_the_same_origin_relay() {
        assert_eq!(
            soundcloud_relay_url(
                "https://api-v2.soundcloud.com/mixed-selections?limit=20&linked_partitioning=1"
            )
            .as_deref(),
            Some("/soundcloud-api/mixed-selections?limit=20&linked_partitioning=1")
        );
        // A baked-in client ID and the fragment stay behind; the
        // relay supplies its own ID.
        assert_eq!(
            soundcloud_relay_url(
                "https://api-v2.soundcloud.com/search/tracks?q=lofi&client_id=old#frag"
            )
            .as_deref(),
            Some("/soundcloud-api/search/tracks?q=lofi")
        );
        assert_eq!(
            soundcloud_relay_url("https://api-v2.soundcloud.com/playlists/9").as_deref(),
            Some("/soundcloud-api/playlists/9")
        );
        // Anything that is not an api-v2 address is not relayed.
        for url in [
            "https://soundcloud.com/artist",
            "https://api-v2.soundcloud.com.evil.example/charts",
            "http://api-v2.soundcloud.com/charts",
        ] {
            assert_eq!(soundcloud_relay_url(url), None, "{url}");
        }
        // Relay JSON passes through, including api-v2's 404.
        assert_eq!(
            soundcloud_relay_document(200, "{\"collection\":[]}"),
            Ok(json!({ "collection": [] }))
        );
        assert_eq!(
            soundcloud_relay_document(404, "{\"errors\":[]}"),
            Ok(Value::Null)
        );
        // A static host's HTML 404 means no relay is deployed
        // here; it must not read as SoundCloud's null.
        let missing = soundcloud_relay_document(404, "<!DOCTYPE html>").unwrap_err();
        assert!(missing.contains("proxy is not deployed"), "{missing}");
        // A relayed 401 names the relay, whose scrape failed.
        let rejected = soundcloud_relay_document(401, "{\"errors\":[]}").unwrap_err();
        assert!(
            rejected.contains("HTTP 401") && rejected.contains("relay"),
            "{rejected}"
        );
    }

    #[test]
    fn bilibili_mirror_caller_extracts_assigns_and_falls_back() {
        let akamai = "https://upos-hz-mirrorakam.akamaized.net/upgcxcode/89/45/123";
        let mirror = "https://upos-sz-mirrorcosov.bilivideo.com/upgcxcode/89/45/123";
        let video = format!("{akamai}/123-30080.m4s?upsig=a");
        let audio = format!("{mirror}/123-30280.m4s?upsig=b");
        let formats = [Some(video.as_str()), Some(audio.as_str()), None];
        let doc = json!({
            "code": 0,
            "data": { "dash": {
                "video": [{
                    "baseUrl": format!("{mirror}/123-30080.m4s?upsig=d"),
                    "backupUrl": [
                        format!("{akamai}/123-30080.m4s?upsig=e"),
                        "http://mirror.example/upgcxcode/89/45/123/123-30080.m4s",
                        "https://user@mirror.example/upgcxcode/89/45/123/123-30080.m4s",
                    ],
                }],
                "audio": [{
                    "base_url": format!("{mirror}/123-30280.m4s?upsig=f"),
                    "backup_url": [format!("{akamai}/123-30280.m4s?upsig=g")],
                }],
            } },
        });
        // Extraction keeps both servers with full signed queries
        // and drops http and userinfo candidates.
        let streams = bilibili_dash_streams(&doc);
        assert_eq!(streams.len(), 2);
        assert_eq!(streams[0].len(), 2);
        assert_eq!(
            streams[0][0].as_deref(),
            Some(format!("{mirror}/123-30080.m4s?upsig=d").as_str())
        );
        // Assignment starts audio and video on the same server.
        let assigned = bilibili_mirrored_formats(&formats, Some(&doc));
        assert_eq!(assigned[0].url.as_deref(), Some(video.as_str()));
        assert_eq!(
            assigned[0].mirror_url.as_deref(),
            Some(format!("{mirror}/123-30080.m4s?upsig=d").as_str())
        );
        assert_eq!(
            assigned[1].url.as_deref(),
            Some(format!("{akamai}/123-30280.m4s?upsig=g").as_str())
        );
        assert_eq!(assigned[1].mirror_url.as_deref(), Some(audio.as_str()));
        assert_eq!(assigned[2].url, None);
        // No answer, or a refused one, keeps the assigned
        // servers exactly as they were.
        for doc in [None, Some(&json!({ "code": -412, "data": {} }))] {
            let assigned = bilibili_mirrored_formats(&formats, doc);
            assert_eq!(assigned[0].url.as_deref(), Some(video.as_str()));
            assert!(assigned.iter().all(|format| format.mirror_url.is_none()));
        }
        // Caps: a doctored answer cannot name unbounded streams
        // or server URLs.
        let many = json!({
            "code": 0,
            "data": { "dash": { "video": (0..200).map(|i| json!({
                "baseUrl": format!("https://cdn.example/upgcxcode/1/2/3/{i}.m4s"),
                "backupUrl": (0..20)
                    .map(|j| format!("https://cdn{j}.example/upgcxcode/1/2/3/{i}.m4s"))
                    .collect::<Vec<_>>(),
            })).collect::<Vec<_>>() } },
        });
        let streams = bilibili_dash_streams(&many);
        assert_eq!(streams.len(), MAX_BILIBILI_MIRROR_STREAMS);
        assert!(streams
            .iter()
            .all(|urls| urls.len() <= MAX_BILIBILI_MIRROR_URLS_PER_STREAM));
    }

    #[test]
    fn bilibili_plain_web_goes_through_the_hosting_proxy_and_odysee_the_relay() {
        // The API host rides in the relay path; the signed query
        // passes through untouched.
        assert_eq!(
            bilibili_relay_url("https://api.bilibili.com/x/web-interface/popular?pn=1&ps=20")
                .as_deref(),
            Some(
                "https://nazuaf.com/wp-json/yt-uji/v1/bilibili/api.bilibili.com/x/web-interface/popular?pn=1&ps=20"
            )
        );
        assert_eq!(
            bilibili_relay_url(
                "https://api.live.bilibili.com/xlive/web-room/v2/index/getRoomPlayInfo?room_id=1"
            )
            .as_deref(),
            Some(
                "https://nazuaf.com/wp-json/yt-uji/v1/bilibili/api.live.bilibili.com/xlive/web-room/v2/index/getRoomPlayInfo?room_id=1"
            )
        );
        for url in [
            "https://www.bilibili.com/video/BV1xx411c7mD",
            "https://api.bilibili.com.evil.example/x",
            "http://api.bilibili.com/x",
        ] {
            assert_eq!(bilibili_relay_url(url), None, "{url}");
        }
        // Proxy JSON folds like the shell answer, risk control
        // included; an HTML 404 means no proxy there.
        assert_eq!(
            bilibili_relay_document(200, "{\"code\":0,\"data\":{}}"),
            Ok(json!({ "code": 0, "data": {} }))
        );
        assert_eq!(
            bilibili_relay_document(412, "{\"code\":-412,\"message\":\"risk\"}"),
            Ok(json!({ "code": -412, "message": "risk" }))
        );
        let missing = bilibili_relay_document(404, "<!DOCTYPE html>").unwrap_err();
        assert!(missing.contains("proxy is not deployed"), "{missing}");
        // Web playback: BV id, pagelist part, playurl MP4 on a
        // CDN host the stream relay forwards, nothing else.
        assert_eq!(
            bilibili_bvid("https://www.bilibili.com/video/BV1xx411c7mD").as_deref(),
            Some("BV1xx411c7mD")
        );
        assert_eq!(bilibili_bvid("https://live.bilibili.com/12345"), None);
        let part = bilibili_part(&json!({
            "code": 0,
            "data": [{ "cid": 42, "part": "Title", "duration": 129,
                       "first_frame": "http://i2.hdslb.com/bfs/x.jpg" }]
        }))
        .unwrap();
        assert_eq!(part.cid, 42);
        assert_eq!(part.duration_seconds, Some(129));
        assert!(part.poster.starts_with("https://i2.hdslb.com/"));
        assert_eq!(
            bilibili_stream_url(&json!({
                "code": 0,
                "data": { "durl": [{ "url": "https://upos-hz-mirrorakam.akamaized.net/upgcxcode/x.mp4?e=1" }] }
            }))
            .unwrap(),
            "https://upos-hz-mirrorakam.akamaized.net/upgcxcode/x.mp4?e=1"
        );
        assert!(bilibili_stream_url(&json!({
            "code": 0,
            "data": { "durl": [{ "url": "https://evil.example/x.mp4" }] }
        }))
        .is_err());
        assert!(
            bilibili_stream_relay_url("https://a.bilivideo.com/x.mp4?e=1")
                .starts_with("/bilibili-stream?url=https%3A%2F%2F")
        );
        // Dailymotion web playback: video pages and short links
        // name the xid, channel and foreign pages do not.
        assert_eq!(
            dailymotion_video_id("https://www.dailymotion.com/video/x8abcde_some-title").as_deref(),
            Some("x8abcde")
        );
        assert_eq!(
            dailymotion_video_id("https://dai.ly/x8abcde").as_deref(),
            Some("x8abcde")
        );
        for url in [
            "https://www.dailymotion.com/example-user",
            "https://www.dailymotion.com/video/not-an-xid",
            "https://dailymotion.com.evil.example/video/x8abcde",
        ] {
            assert_eq!(dailymotion_video_id(url), None, "{url}");
        }
        // Only the two anonymous Odysee methods are relayed.
        assert_eq!(
            odysee_relay_url("https://api.na-backend.odysee.com/api/v1/proxy?m=claim_search")
                .as_deref(),
            Some("/odysee-api/proxy?m=claim_search")
        );
        assert_eq!(
            odysee_relay_url("https://api.na-backend.odysee.com/api/v1/proxy?m=resolve").as_deref(),
            Some("/odysee-api/proxy?m=resolve")
        );
        for url in [
            "https://api.na-backend.odysee.com/api/v1/proxy?m=wallet_send",
            "https://api.na-backend.odysee.com/api/v1/proxy",
            "http://api.na-backend.odysee.com/api/v1/proxy?m=resolve",
            "https://lighthouse.odysee.tv/search?s=lofi",
        ] {
            assert_eq!(odysee_relay_url(url), None, "{url}");
        }
        // Only a Rumble watch page resolves through oEmbed;
        // home/search/channel stay shell-only.
        assert_eq!(
            rumble_oembed_relay_url("https://rumble.com/v46rii8-some-title.html").as_deref(),
            Some("/rumble-api/oembed?url=https%3A%2F%2Frumble.com%2Fv46rii8-some-title.html")
        );
        for url in [
            "https://rumble.com/",
            "https://rumble.com/videos",
            "https://rumble.com/search/video?q=test",
            "https://rumble.com/c/c-2199152",
            "https://rumble.com/embed/v4466ow/",
        ] {
            assert_eq!(rumble_oembed_relay_url(url), None, "{url}");
        }
        assert_eq!(
            rumble_oembed_document(
                200,
                "{\"html\":\"<iframe src=\\\"https://rumble.com/embed/v4466ow/\\\"></iframe>\"}"
            ),
            Ok(Value::String(
                "<iframe src=\"https://rumble.com/embed/v4466ow/\"></iframe>".to_owned()
            ))
        );
        let missing = rumble_oembed_document(404, "<!DOCTYPE html>").unwrap_err();
        assert!(missing.contains("proxy is not deployed"), "{missing}");
        assert!(rumble_oembed_document(200, "{}").is_err());
    }

    #[test]
    fn external_fetch_body_is_capped_whole() {
        assert_eq!(
            external_fetch_body(200, "{}".to_owned()),
            Ok((200, "{}".to_owned()))
        );
        // At the cap passes, one byte over refuses whole rather
        // than truncating into a different document.
        assert!(external_fetch_body(200, "x".repeat(MAX_EXTERNAL_FETCH_BYTES)).is_ok());
        assert!(external_fetch_body(200, "x".repeat(MAX_EXTERNAL_FETCH_BYTES + 1)).is_err());
        // A declared length over the cap refuses before the
        // read; absent, unreadable, and at-cap declarations
        // prove nothing and fall through to the body check.
        assert!(external_fetch_declared_too_large(Some(
            &(MAX_EXTERNAL_FETCH_BYTES + 1).to_string()
        )));
        assert!(!external_fetch_declared_too_large(Some(
            &MAX_EXTERNAL_FETCH_BYTES.to_string()
        )));
        assert!(!external_fetch_declared_too_large(None));
        assert!(!external_fetch_declared_too_large(Some("chunked")));
        // Streamed chunks stop at the cap before appending, so
        // the buffer never holds the whole over-cap body.
        let mut body = vec![b'x'; MAX_EXTERNAL_FETCH_BYTES - 1];
        assert!(external_fetch_chunk(&mut body, b"y").is_ok());
        assert_eq!(body.len(), MAX_EXTERNAL_FETCH_BYTES);
        assert!(external_fetch_chunk(&mut body, b"z").is_err());
        assert_eq!(body.len(), MAX_EXTERNAL_FETCH_BYTES);
        assert_eq!(
            external_fetch_body_bytes(200, b"{\"ok\":true}".to_vec()),
            Ok((200, "{\"ok\":true}".to_owned()))
        );
    }

    #[test]
    fn shell_sign_in_and_account_text_is_cleaned_and_capped() {
        let pending = TwitchSignInPending {
            user_code: " AB\u{202e}CD\nEF ".to_owned(),
            sign_in_url: "https://www.twitch.tv/activate".to_owned(),
        };
        assert_eq!(
            twitch_sign_in_pending_display(&pending),
            (
                "ABCDEF".to_owned(),
                "https://www.twitch.tv/activate".to_owned()
            )
        );
        // A script or giant shell address shows no link at all,
        // and an overlong code caps instead of mounting whole.
        let pending = TwitchSignInPending {
            user_code: "c".repeat(500),
            sign_in_url: format!("https://example.test/{}", "a".repeat(4096)),
        };
        let (code, url) = twitch_sign_in_pending_display(&pending);
        assert_eq!(code.len(), 64);
        assert_eq!(url, "");
        let pending = TwitchSignInPending {
            user_code: "ABCD".to_owned(),
            sign_in_url: "javascript:alert(1)".to_owned(),
        };
        assert_eq!(twitch_sign_in_pending_display(&pending).1, "");
        // The account name rides the same cleaning.
        let status =
            twitch_account_status_text(&format!("Na\u{202e}me\n{}", "x".repeat(500)), true);
        assert!(!status.contains('\u{202e}'), "{status}");
        assert!(status.contains("Name"), "{status}");
        assert!(status.chars().count() < 300, "{status}");
    }

    #[test]
    fn twitch_chat_frame_prefix_caps_at_a_line_boundary() {
        assert_eq!(twitch_chat_frame_prefix("PING :tmi\r\n"), "PING :tmi\r\n");
        // Over the cap: only complete lines inside it are read,
        // the cut line never poses as a whole one.
        let frame = format!("PING :tmi\r\n{}", "x".repeat(TWITCH_CHAT_MAX_FRAME_BYTES));
        assert_eq!(twitch_chat_frame_prefix(&frame), "PING :tmi\r\n");
        // One giant line has no complete line inside the cap.
        let giant = "x".repeat(TWITCH_CHAT_MAX_FRAME_BYTES + 1);
        assert_eq!(twitch_chat_frame_prefix(&giant), "");
        // A multi-byte character straddling the cap does not
        // split the prefix inside it.
        let frame = format!(
            "ok\n{}é{}",
            "x".repeat(TWITCH_CHAT_MAX_FRAME_BYTES - 4),
            "y".repeat(64)
        );
        assert_eq!(twitch_chat_frame_prefix(&frame), "ok\n");
    }

    #[test]
    fn shell_get_leaves_other_hosts_to_the_caller() {
        use std::cell::Cell;
        use std::rc::Rc;
        let called = Rc::new(Cell::new(false));
        let flag = Rc::clone(&called);
        assert!(!fetch_external_shell_get(
            "https://api.media.ccc.de/public/conferences/38c3".to_owned(),
            Box::new(move |_| flag.set(true)),
        ));
        assert!(!called.get());
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn shell_get_on_the_host_build_answers_an_honest_error() {
        use std::cell::RefCell;
        use std::rc::Rc;
        let answer = Rc::new(RefCell::new(None));
        let slot = Rc::clone(&answer);
        assert!(fetch_external_shell_get(
            "https://api.bilibili.com/x/web-interface/card?mid=1".to_owned(),
            Box::new(move |result| *slot.borrow_mut() = Some(result)),
        ));
        let binding = answer.borrow();
        let message = binding.as_ref().expect("done fired").as_ref().unwrap_err();
        assert!(message.contains("Bilibili"), "{message}");
    }

    #[test]
    fn resolved_permalink_series_episodes_and_rumble_session_stay_honest() {
        // Resolved only once the document names the numeric ID
        // and the permalink page; the requested-permalink
        // placeholder and offsite pages claim nothing.
        let channel = |id: &str, url: &str| ExternalChannel {
            platform: "soundcloud".to_owned(),
            id: id.to_owned(),
            url: url.to_owned(),
            ..Default::default()
        };
        assert_eq!(
            soundcloud_resolved_permalink(&channel("183", "https://soundcloud.com/artist"))
                .as_deref(),
            Some("artist")
        );
        assert_eq!(
            soundcloud_resolved_permalink(&channel("183", "https://soundcloud.com/123")).as_deref(),
            Some("@123")
        );
        assert_eq!(soundcloud_resolved_permalink(&channel("artist", "")), None);
        assert_eq!(
            soundcloud_resolved_permalink(&channel("183", "https://example.com/artist")),
            None
        );

        // Series episodes load newest first: with the total
        // known the first shown is the last episode, and without
        // a covering total no number is invented.
        assert_eq!(bilibili_episode_number(Some(12), 0, 5), Some(12));
        assert_eq!(bilibili_episode_number(Some(12), 4, 5), Some(8));
        assert_eq!(bilibili_episode_number(None, 0, 5), None);
        assert_eq!(bilibili_episode_number(Some(3), 0, 5), None);
        assert!(is_bilibili_series(&ExternalPlaylist {
            platform: "bilibili".to_owned(),
            id: "series:22".to_owned(),
            ..Default::default()
        }));
        assert!(!is_bilibili_series(&ExternalPlaylist {
            platform: "bilibili".to_owned(),
            id: "season:22".to_owned(),
            ..Default::default()
        }));

        // The Rumble label names the session while loading and
        // on failure, and claims only a loaded page when ready.
        assert!(rumble_session_label(&FeedStatus::Loading).contains("session"));
        assert!(rumble_session_label(&FeedStatus::Error("boom".to_owned())).contains("session"));
        assert_eq!(
            rumble_session_label(&FeedStatus::Ready),
            "Rumble page loaded."
        );
    }

    #[test]
    fn load_error_text_never_renders_blank_or_nameless() {
        // The shell's message wins, trimmed.
        assert_eq!(
            external_load_error_text("soundcloud", "  HTTP 503  "),
            "HTTP 503"
        );
        assert_eq!(
            external_load_error_text("soundcloud", &"x".repeat(600)).len(),
            500
        );
        // A blank message names the platform; a blank platform
        // (the card list default) names none instead of trailing
        // off after "from".
        assert_eq!(
            external_load_error_text("soundcloud", ""),
            "This page could not be loaded from SoundCloud."
        );
        assert_eq!(
            external_load_error_text("", "   "),
            "This page could not be loaded."
        );
        assert_eq!(
            external_load_error_text("  ", ""),
            "This page could not be loaded."
        );
    }

    #[test]
    fn rumble_fetch_challenge_retries_once_and_404_is_null() {
        // Channel and watch pages take the session fetch, www too.
        for url in [
            "https://rumble.com/c/ExampleChannel",
            "https://www.rumble.com/v1abc2-some-slug.html",
        ] {
            assert_eq!(shell_fetch_platform(url), Some(ShellFetchPlatform::Rumble));
        }
        // First challenge: open the window and retry. The retry's
        // challenge is final, and a passed retry is the page.
        let challenged = json!({ "status": 403, "text": "", "challenge": true });
        assert_eq!(
            rumble_fetch_step(&challenged, false),
            RumbleFetchStep::PassChallenge
        );
        assert!(matches!(
            rumble_fetch_step(&challenged, true),
            RumbleFetchStep::Failed(message) if message.contains("challenge")
        ));
        assert_eq!(
            rumble_fetch_step(
                &json!({ "status": 200, "text": "<html>page</html>", "challenge": false }),
                true
            ),
            RumbleFetchStep::Document(json!("<html>page</html>"))
        );
        // 404 is null, as rumble.js returns; other failures name
        // the status, and a textless success is not a page.
        assert_eq!(
            rumble_shell_document(&json!({ "status": 404, "text": "", "challenge": false })),
            Ok(Value::Null)
        );
        assert_eq!(
            rumble_shell_document(&json!({ "status": 500, "text": "", "challenge": false })),
            Err("Rumble returned HTTP 500".to_owned())
        );
        assert!(rumble_shell_document(&json!({ "status": 200, "challenge": false })).is_err());
        assert!(rumble_shell_document(&json!({
            "status": 200,
            "text": "x".repeat(MAX_EXTERNAL_FETCH_BYTES + 1),
            "challenge": false,
        }))
        .is_err());
        // A malformed answer names itself, never HTTP 0, and a
        // challenge flag that is not a boolean is not a pass.
        for answer in [
            json!({ "text": "", "challenge": false }),
            json!({ "status": "200", "text": "", "challenge": false }),
            json!({ "status": 200.5, "text": "", "challenge": false }),
            json!({ "status": 70000, "text": "", "challenge": false }),
        ] {
            assert_eq!(
                rumble_shell_document(&answer),
                Err("Rumble shell answer carried no status".to_owned())
            );
        }
        assert_eq!(
            rumble_shell_document(&json!({ "status": 200, "text": "page", "challenge": "true" })),
            Err("Rumble shell answer carried a malformed challenge flag".to_owned())
        );
        assert!(matches!(
            rumble_fetch_step(&json!({ "status": 403, "text": "", "challenge": 1 }), false),
            RumbleFetchStep::Failed(_)
        ));
    }

    #[test]
    fn twitch_cursor_continuations_follow_the_source_rules() {
        let connection = json!({
            "pageInfo": { "hasNextPage": true },
            "edges": [{ "cursor": "first" }, { "cursor": "last|:=+/.-_1" }],
        });
        assert_eq!(
            twitch_connection_continuation(&connection).as_deref(),
            Some("last|:=+/.-_1")
        );
        // A short page still continues; only pageInfo decides.
        for last_page in [
            json!({ "pageInfo": { "hasNextPage": false }, "edges": [{ "cursor": "x" }] }),
            json!({ "pageInfo": { "hasNextPage": "true" }, "edges": [{ "cursor": "x" }] }),
            json!({ "pageInfo": { "hasNextPage": true }, "edges": [] }),
            json!({ "pageInfo": { "hasNextPage": true }, "edges": [{ "cursor": "has space" }] }),
            json!({ "pageInfo": { "hasNextPage": true }, "edges": [{ "node": {} }] }),
            json!({ "edges": [{ "cursor": "x" }] }),
            json!(null),
        ] {
            assert_eq!(twitch_connection_continuation(&last_page), None);
        }

        let full = |cursor: Value| {
            let items = vec![json!({}); opentubex_core::twitch_platform::PAGE_SIZE];
            json!({ "cursor": cursor, "items": items })
        };
        assert_eq!(
            twitch_search_continuation(&full(json!("next"))).as_deref(),
            Some("next")
        );
        // A short page is the last, however long its cursor runs.
        assert_eq!(
            twitch_search_continuation(&json!({ "cursor": "next", "items": [{}] })),
            None
        );
        // An empty or foreign cursor would only dead-end the
        // next search, which refuses it, so it ends the list.
        for cursor in [json!(""), json!("has space"), json!(null), json!(7)] {
            assert_eq!(twitch_search_continuation(&full(cursor)), None);
        }
        assert_eq!(
            twitch_search_continuation(&json!({ "cursor": "next" })),
            None
        );
    }

    #[test]
    fn load_more_needs_another_page_a_callback_and_entries() {
        assert!(external_load_more_visible(true, false, true, 1));
        assert!(external_load_more_visible(true, false, true, 24));
        // A failed page load keeps its error and retry button
        // even when the shell no longer reports another page,
        // like the home/search screen.
        assert!(external_load_more_visible(false, true, true, 24));
        // No next page and no error, no callback, or nothing
        // shown yet (where the status or the empty state
        // speaks) all hide the button instead of leaving a
        // dead one.
        assert!(!external_load_more_visible(false, false, true, 24));
        assert!(!external_load_more_visible(true, false, false, 24));
        assert!(!external_load_more_visible(false, true, false, 24));
        assert!(!external_load_more_visible(true, false, true, 0));
        assert!(!external_load_more_visible(false, true, true, 0));
        assert!(!external_load_more_visible(false, false, false, 0));
    }

    #[test]
    fn load_more_label_is_loading_then_retry_then_load_more() {
        assert_eq!(external_load_more_label(true, ""), "Loading…");
        // Loading wins over a stale error: the button is
        // disabled, so it must not invite a retry click.
        assert_eq!(external_load_more_label(true, "down"), "Loading…");
        assert_eq!(external_load_more_label(false, "down"), "Retry");
        assert_eq!(external_load_more_label(false, ""), "Load more");
        assert_eq!(external_load_more_label(false, "  "), "Load more");
    }

    #[test]
    fn rumble_watch_page_resolves_its_own_embed_to_a_load() {
        let item = ExternalItem {
            platform: "rumble".to_owned(),
            id: "v1abc2".to_owned(),
            url: "https://rumble.com/v1abc2-some-slug.html".to_owned(),
            ..Default::default()
        };
        assert!(rumble_watch_page(&item));
        // The slug alone still loads nothing; the page names the
        // embed, in structured data or in its player script.
        assert!(external_load_command(&item, "", 0.0).is_err());
        for html in [
            r#"<script type="application/ld+json">{"embedUrl":"https://rumble.com/embed/v9xyz8/"}</script>"#,
            r#"<script>{"embedUrl":"https:\/\/www.rumble.com\/embed\/u4ab.v9xyz8"}</script>"#,
            r#"<script>Rumble("play", { video: "v9xyz8", div: "player" })</script>"#,
        ] {
            let (_, command) = rumble_embed_load(&item, html, 15.0).unwrap();
            assert!(
                matches!(
                    &command,
                    BridgeCommand::LoadExternal { url, embed: true, start_time, .. }
                        if url.starts_with("https://rumble.com/embed/")
                            && url.contains("v9xyz8")
                            && *start_time == 15.0
                ),
                "{command:?}"
            );
        }
        // Offsite, malformed and absent embeds stay honest errors,
        // and a channel page is not a watch page.
        for html in [
            r#"<script>{"embedUrl":"https://evil.example/embed/v9xyz8"}</script>"#,
            r#"<script>Rumble("play", { video: "../etc" })</script>"#,
            "<html>no player here</html>",
        ] {
            assert!(rumble_embed_load(&item, html, 0.0).is_err(), "{html}");
        }
        assert!(!rumble_watch_page(&ExternalItem {
            platform: "rumble".to_owned(),
            url: "https://rumble.com/c/ExampleChannel".to_owned(),
            ..Default::default()
        }));
    }

    #[test]
    fn bilibili_live_room_resolves_its_hls_stream_to_a_load() {
        let item = ExternalItem {
            platform: "bilibili".to_owned(),
            id: "live12345_1700000000".to_owned(),
            url: "https://live.bilibili.com/12345".to_owned(),
            is_live: true,
            ..Default::default()
        };
        assert_eq!(bilibili_live_room_id(&item).as_deref(), Some("12345"));
        assert_eq!(
            bilibili_live_room_id(&ExternalItem {
                url: "https://live.bilibili.com/blanc/12345?spm_id_from=333".to_owned(),
                ..item.clone()
            })
            .as_deref(),
            Some("12345")
        );
        for url in [
            "https://live.bilibili.com/",
            "https://live.bilibili.com/abc",
            "https://live.bilibili.com/12345/extra",
            "https://www.bilibili.com/video/BV1xx411c7mD",
            "https://live.bilibili.com.evil.example/12345",
        ] {
            assert_eq!(
                bilibili_live_room_id(&ExternalItem {
                    url: url.to_owned(),
                    ..item.clone()
                }),
                None,
                "{url}"
            );
        }
        assert!(bilibili_live_play_info_url("12345").starts_with(
            "https://api.live.bilibili.com/xlive/web-room/v2/index/getRoomPlayInfo?room_id=12345&"
        ));
        // The room page alone still loads nothing synchronously.
        assert!(external_load_command(&item, "", 0.0).is_err());
        // A play-info answer in the API's shape: FLV and fmp4
        // renditions beside the HLS one, HEVC beside AVC. The
        // load is the AVC HLS address, host + base + extra.
        let codec = |name: &str, qn: i64, base: &str| {
            json!({
                "codec_name": name,
                "current_qn": qn,
                "base_url": base,
                "url_info": [{
                    "host": "https://d1--cn-gotcha204.bilivideo.com",
                    "extra": "?expires=1700003600&len=0&oi=1&trid=abc",
                }],
            })
        };
        let doc = json!({
            "code": 0,
            "message": "0",
            "data": {
                "room_id": 12345,
                "live_status": 1,
                "playurl_info": { "playurl": { "stream": [
                    { "protocol_name": "http_stream", "format": [
                        { "format_name": "flv", "codec": [codec("avc", 10000, "/live-bvc/1/live_2.flv")] },
                        { "format_name": "fmp4", "codec": [codec("avc", 10000, "/live-bvc/1/live_2.m4s")] },
                    ]},
                    { "protocol_name": "http_hls", "format": [
                        { "format_name": "ts", "codec": [
                            codec("hevc", 10000, "/live-bvc/1/live_2_hevc/index.m3u8"),
                            codec("avc", 400, "/live-bvc/1/live_2_400/index.m3u8"),
                            codec("avc", 10000, "/live-bvc/1/live_2/index.m3u8"),
                        ]},
                    ]},
                ]}},
            },
        });
        let (player, command) = bilibili_live_load(&item, &doc, 0.0).unwrap();
        assert!(player.is_live);
        assert_eq!(
            command,
            BridgeCommand::LoadExternal {
                video_id: "live12345_1700000000".to_owned(),
                url: "https://d1--cn-gotcha204.bilivideo.com/live-bvc/1/live_2/index.m3u8\
                      ?expires=1700003600&len=0&oi=1&trid=abc"
                    .to_owned(),
                embed: false,
                mime_type: Some("application/x-mpegURL".to_owned()),
                start_time: 0.0,
                autoplay: true,
            }
        );
        // Refused, offline, HLS-less and hostile answers stay
        // honest errors, never a guessed stream.
        for doc in [
            json!({ "code": -412, "message": "risk control", "data": null }),
            json!({ "code": 0, "data": { "live_status": 0, "playurl_info": null } }),
            json!({ "code": 0, "data": { "live_status": 1, "playurl_info": { "playurl": {
                "stream": [{ "protocol_name": "http_stream", "format": [
                    { "format_name": "flv", "codec": [codec("avc", 10000, "/live.flv")] },
                ]}],
            }}}}),
            json!({ "code": 0, "data": { "live_status": 1, "playurl_info": { "playurl": {
                "stream": [{ "protocol_name": "http_hls", "format": [
                    { "format_name": "ts", "codec": [{
                        "codec_name": "avc", "current_qn": 10000,
                        "base_url": "/live/index.m3u8",
                        "url_info": [{ "host": "https://user@evil.example", "extra": "" }],
                    }]},
                ]}],
            }}}}),
            // A local-network stream host is not a CDN.
            json!({ "code": 0, "data": { "live_status": 1, "playurl_info": { "playurl": {
                "stream": [{ "protocol_name": "http_hls", "format": [{
                    "format_name": "ts", "codec": [{
                        "codec_name": "avc", "current_qn": 10000,
                        "base_url": "/live/index.m3u8",
                        "url_info": [{ "host": "https://127.0.0.1", "extra": "" }],
                    }]},
                ]}],
            }}}}),
            // Trailing-dot and percent-encoded loopback read as
            // loopback to the URL parser, not as public names.
            json!({ "code": 0, "data": { "live_status": 1, "playurl_info": { "playurl": {
                "stream": [{ "format_name": "ts", "codec": [{
                    "codec_name": "avc", "current_qn": 10000,
                    "base_url": "/live/index.m3u8",
                    "url_info": [{ "host": "https://127.0.0.1.", "extra": "" }],
                }] }],
            }}} }),
            json!({ "code": 0, "data": { "live_status": 1, "playurl_info": { "playurl": {
                "stream": [{ "format_name": "ts", "codec": [{
                    "codec_name": "avc", "current_qn": 10000,
                    "base_url": "/live/index.m3u8",
                    "url_info": [{ "host": "https://%31%32%37.0.0.1", "extra": "" }],
                }] }],
            }}} }),
            json!({ "code": 0, "data": { "live_status": 1, "playurl_info": { "playurl": {
                "stream": [{ "format_name": "ts", "codec": [{
                    "codec_name": "avc", "current_qn": 10000,
                    "base_url": "/live/index.m3u8",
                    "url_info": [{ "host": "https://printer.local.", "extra": "" }],
                }] }],
            }}} }),
            json!({ "data": {} }),
        ] {
            assert!(bilibili_live_load(&item, &doc, 0.0).is_err(), "{doc}");
        }
    }

    #[test]
    fn twitch_panels_gate_on_live_and_account() {
        let live = ExternalItem {
            platform: "twitch".to_owned(),
            url: "https://www.twitch.tv/Example_1".to_owned(),
            is_live: true,
            ..Default::default()
        };
        assert_eq!(twitch_live_chat_login(&live).as_deref(), Some("example_1"));
        let vod = ExternalItem {
            is_live: false,
            ..live.clone()
        };
        assert_eq!(twitch_live_chat_login(&vod), None);
        let other = ExternalItem {
            platform: "rumble".to_owned(),
            ..live
        };
        assert_eq!(twitch_live_chat_login(&other), None);

        assert_eq!(
            twitch_chat_draft("  hi\r\nthere  ").as_deref(),
            Some("hi there")
        );
        assert_eq!(twitch_chat_draft(" \r\n "), None);
        assert_eq!(twitch_chat_draft(&"x".repeat(600)).unwrap().len(), 500);

        let mut messages = Vec::new();
        let message = parse_twitch_chat_message(
            "@display-name=Ann;id=m1 :ann!ann@ann.tmi.twitch.tv PRIVMSG #example_1 :hello",
            99,
        )
        .unwrap();
        append_twitch_chat_message(&mut messages, message.clone());
        append_twitch_chat_message(&mut messages, message);
        assert_eq!(messages.len(), 1);

        // Moderator removals reach the shown rows: by message id,
        // by login, and all at once.
        use opentubex_core::external_media_twitch_chat::{parse_chat_removal, ChatRemoval};
        let bob = parse_twitch_chat_message(
            "@display-name=Bob;id=m2 :bob!bob@bob.tmi.twitch.tv PRIVMSG #example_1 :spam",
            99,
        )
        .unwrap();
        append_twitch_chat_message(&mut messages, bob);
        apply_twitch_chat_removal(
            &mut messages,
            &parse_chat_removal(
                "@target-msg-id=m1 :tmi.twitch.tv CLEARMSG #example_1 :hello",
                99,
            )
            .unwrap(),
        );
        assert_eq!(messages.len(), 1);
        assert_eq!(messages[0].login, "bob");
        apply_twitch_chat_removal(
            &mut messages,
            &parse_chat_removal(
                "@ban-duration=60 :tmi.twitch.tv CLEARCHAT #example_1 :Bob",
                99,
            )
            .unwrap(),
        );
        assert!(messages.is_empty());
        apply_twitch_chat_removal(&mut messages, &ChatRemoval::All);
        assert!(messages.is_empty());

        // Live only on a real join acknowledgement for this
        // channel, never on chat text that mentions one.
        assert!(twitch_chat_join_ack(
            ":justinfan12345!justinfan12345@justinfan12345.tmi.twitch.tv JOIN #example_1",
            "example_1"
        ));
        assert!(twitch_chat_join_ack(
            "@emote-only=0 :tmi.twitch.tv ROOMSTATE #Example_1",
            "example_1"
        ));
        assert!(twitch_chat_join_ack(
            ":tmi.twitch.tv 366 justinfan12345 #example_1 :End of /NAMES list",
            "example_1"
        ));
        assert!(!twitch_chat_join_ack(
            ":ann!ann@ann.tmi.twitch.tv PRIVMSG #example_1 :JOIN #example_1",
            "example_1"
        ));
        assert!(!twitch_chat_join_ack(
            ":justinfan12345!justinfan12345@justinfan12345.tmi.twitch.tv JOIN #other",
            "example_1"
        ));

        // Controls never ride into a sent line, an oversized
        // line is not a message, and a broken stamp clamps into
        // the calendar instead of landing before the epoch.
        assert_eq!(
            twitch_chat_draft("hi\u{0}\u{1}there\u{202e}").as_deref(),
            Some("hi there")
        );
        let huge = format!(
            ":ann!ann@ann.tmi.twitch.tv PRIVMSG #example_1 :{}",
            "x".repeat(20_000)
        );
        assert_eq!(parse_twitch_chat_message(&huge, 99), None);
        let broken = parse_twitch_chat_message(
            "@id=m9;tmi-sent-ts=-5000 :ann!ann@ann.tmi.twitch.tv PRIVMSG #example_1 :hi",
            99,
        )
        .unwrap();
        assert_eq!(broken.timestamp, 0);
        assert!(twitch_chat_join_ack(
            ":tmi.twitch.tv  ROOMSTATE  #example_1",
            "example_1"
        ));

        // Reconnect waits double to a one-minute ceiling.
        assert_eq!(twitch_reconnect_delay_ms(0), 5_000);
        assert_eq!(twitch_reconnect_delay_ms(1), 10_000);
        assert_eq!(twitch_reconnect_delay_ms(4), 60_000);
        assert_eq!(twitch_reconnect_delay_ms(99), 60_000);

        let reward = TwitchReward {
            kind: "custom".to_owned(),
            id: "r1".to_owned(),
            title: "Hydrate".to_owned(),
            prompt: String::new(),
            cost: 100,
            needs_text: false,
            needs_emote: false,
            image: None,
            color: None,
            paused: false,
            sold_out: false,
            cooldown_until: None,
            sub_only: false,
        };
        assert_eq!(
            twitch_reward_block(&reward, 500, 0, false),
            Some(TwitchRewardBlock::SignedOut)
        );
        assert_eq!(
            twitch_reward_block(&reward, 50, 0, true),
            Some(TwitchRewardBlock::NotEnoughPoints)
        );
        assert_eq!(twitch_reward_block(&reward, 500, 0, true), None);
        let cooling = TwitchReward {
            cooldown_until: Some(1_000),
            ..reward
        };
        assert_eq!(
            twitch_reward_block(&cooling, 500, 500, true),
            Some(TwitchRewardBlock::Cooldown)
        );
        assert_eq!(twitch_reward_block(&cooling, 500, 1_500, true), None);

        // Follow never guesses: unknown state blocks even wired,
        // a known state still needs the shell's callback, and an
        // unanswered toggle blocks a second one.
        assert_eq!(
            twitch_follow_block(None, true, false),
            Some(TwitchFollowBlock::UnknownState)
        );
        assert_eq!(
            twitch_follow_block(None, false, false),
            Some(TwitchFollowBlock::UnknownState)
        );
        assert_eq!(
            twitch_follow_block(Some(false), false, false),
            Some(TwitchFollowBlock::NotWired)
        );
        assert_eq!(
            twitch_follow_block(Some(false), true, true),
            Some(TwitchFollowBlock::Busy)
        );
        assert_eq!(twitch_follow_block(Some(false), true, false), None);
        assert_eq!(twitch_follow_block(Some(true), true, false), None);

        // Chat sending gates in order: signed out, unwired, busy.
        assert_eq!(
            twitch_chat_send_block(false, true, false),
            Some(TwitchChatSendBlock::SignedOut)
        );
        assert_eq!(
            twitch_chat_send_block(true, false, false),
            Some(TwitchChatSendBlock::NotWired)
        );
        assert_eq!(
            twitch_chat_send_block(true, true, true),
            Some(TwitchChatSendBlock::Busy)
        );
        assert_eq!(twitch_chat_send_block(true, true, false), None);

        // No rewards document is only "no rewards" once a wired
        // fetch settled clean; loading and failure say so.
        assert_eq!(
            twitch_rewards_empty(false, true, false, false),
            TwitchRewardsEmpty::SignedOut
        );
        assert_eq!(
            twitch_rewards_empty(true, false, false, false),
            TwitchRewardsEmpty::NotWired
        );
        assert_eq!(
            twitch_rewards_empty(true, true, true, false),
            TwitchRewardsEmpty::Loading
        );
        assert_eq!(
            twitch_rewards_empty(true, true, false, true),
            TwitchRewardsEmpty::Failed
        );
        assert_eq!(
            twitch_rewards_empty(true, true, false, false),
            TwitchRewardsEmpty::NoRewards
        );

        // An action is busy until the shell answers, then keeps
        // its error for the Retry; a blank error still names the
        // action, and starting again clears the old failure.
        let mut action = TwitchActionState::default();
        action.start();
        assert!(action.busy && action.error.is_none());
        action.fail("Signing in to Twitch", "  ");
        assert!(!action.busy);
        assert!(action.error.as_deref().unwrap().contains("Signing in"));
        action.start();
        assert!(action.busy && action.error.is_none());
        action.fail("Sending the chat message", "Slow down");
        assert_eq!(action.error.as_deref(), Some("Slow down"));
        action.succeed();
        assert_eq!(action, TwitchActionState::default());

        // Only a shell-confirmed identity reads as signed in; a
        // locally restored one is saved, not verified live.
        assert!(twitch_account_status_text("Ann", true).contains("Signed in"));
        let saved = twitch_account_status_text("Ann", false);
        assert!(saved.contains("saved") && saved.contains("not been verified live"));
    }
}

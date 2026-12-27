//! PeerTube home/search data for the generic external home screen
//! ([`super::external_home::ExternalHomeScreen`]), anonymous: no
//! account, no token, only public GETs the shell plans from here.
//!
//! Sources: `src/platforms/peertube.js` (`search`, `parseVideo`,
//! `parseChannel`, `parsePlaylist`, `listPage`, `peerTubeSearchServer`)
//! and the PeerTube REST API's public video list
//! (`GET /api/v1/videos`, whose common query takes `start`, `count`,
//! `sort`, and `nsfw`; `-trending` is a `VideoSortField` of that
//! list, as `-views` is). The JS module has no home list: home here
//! is that list sorted `-trending` on the chosen instance, and
//! search is the JS module's `GET /api/v1/search/<endpoint>` on the
//! chosen search server (SepiaSearch by default, `sepiasearch.org`).
//! SepiaSearch is a search index across instances, not an instance,
//! so it has no instance video list to trend from: with no instance
//! chosen (or SepiaSearch itself entered) trending falls back to
//! [`DEFAULT_TRENDING_INSTANCE`], while search still falls back to
//! SepiaSearch. An invalid entered server falls back the same way
//! the JS search does, never to a guessed host.
//!
//! Caller boundary, same as the other screens: nothing here fetches.
//! The shell GETs [`peertube_trending_url`] or
//! [`peertube_search_url`], hands the document to
//! [`peertube_trending_page`] or [`peertube_search_page`], and renders
//! the cards through [`PeerTubeHomeScreen`]; `continuation` is the
//! next page's offset string, `None` at the end. Cards are the
//! existing external card types, so play/channel/playlist routes and
//! rendering stay shared. Wiring (module registration, fetching,
//! route parameters) is the coordinator's, not this file's.

use leptos::prelude::*;
use opentubex_core::peertube as core;
use serde_json::Value;

use crate::screens::external::{
    peertube_search_server, platform_domains, ExternalCard, ExternalChannel, ExternalItem,
    ExternalPlaylist, PLATFORMS,
};
use crate::screens::external_home::ExternalHomeScreen;
use crate::screens::home::FeedStatus;

/// One planned page: the cards that parsed, the offset string for
/// the next page (`listPage` in peertube.js), and the server's
/// total when it reported one.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PeerTubePage {
    pub cards: Vec<ExternalCard>,
    pub continuation: Option<String>,
    pub total: Option<i64>,
}

/// The public instance trending talks to when the user chose no
/// instance. It is the instance this codebase already exercises
/// anonymously: `rust/bridge/external-platforms-harness.mjs` reads
/// its default PeerTube channel from `tilvids.com`, and
/// `rust/bridge/README.md` records that channel and its videos
/// page answering HTTP 200 with no account on 2026-12-24.
pub const DEFAULT_TRENDING_INSTANCE: &str = "tilvids.com";

/// The entered instance/search server as a host or page address
/// (`peerTubeSearchServer` in peertube.js, via `external.rs`).
fn entered_host(server: Option<&str>) -> Option<String> {
    server.and_then(peertube_search_server)
}

/// The host search talks to: the entered server, else SepiaSearch,
/// parity with `search` in peertube.js.
pub fn peertube_search_host(server: Option<&str>) -> String {
    entered_host(server).unwrap_or_else(|| core::DEFAULT_SEARCH_SERVER.to_owned())
}

/// The host home (trending) talks to: the entered instance, else
/// [`DEFAULT_TRENDING_INSTANCE`]. SepiaSearch entered by name is a
/// search index, not an instance, so it falls back the same way.
pub fn peertube_home_host(server: Option<&str>) -> String {
    entered_host(server)
        .filter(|host| host != core::DEFAULT_SEARCH_SERVER)
        .unwrap_or_else(|| DEFAULT_TRENDING_INSTANCE.to_owned())
}

/// `URLSearchParams` encoding, as `withParams` in peertube.js sets
/// each parameter: space is `+`, the rest outside its unreserved
/// set is percent-encoded.
fn encode_param(value: &str) -> String {
    let mut encoded = String::with_capacity(value.len());
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'*' | b'-' | b'.' | b'_' => {
                encoded.push(byte as char)
            }
            b' ' => encoded.push('+'),
            _ => encoded.push_str(&format!("%{byte:02X}")),
        }
    }
    encoded
}

/// Trending videos on the chosen instance (the default instance
/// when none was chosen), one anonymous page:
/// `GET /api/v1/videos?sort=-trending`, NSFW excluded like search.
pub fn peertube_trending_url(server: Option<&str>, continuation: Option<&str>) -> String {
    format!(
        "https://{}/api/v1/videos?start={}&count={}&sort=-trending&nsfw=false",
        peertube_home_host(server),
        core::offset(continuation),
        core::PAGE_SIZE
    )
}

/// Search on the chosen server, parity with `search` in
/// peertube.js: `videos`, `channels`, or `playlists`, terms
/// trimmed, NSFW excluded. `None` for an unknown type or blank
/// terms, where the JS answers an empty page without fetching.
pub fn peertube_search_url(
    server: Option<&str>,
    query: &str,
    search_type: &str,
    continuation: Option<&str>,
) -> Option<String> {
    let endpoint = core::search_endpoint(search_type)?;
    let terms = query.trim();
    // The search box caps at 200 characters; a longer query only
    // bloats the planned URL, so it plans nothing here too.
    if terms.is_empty() || terms.chars().count() > 200 {
        return None;
    }
    Some(format!(
        "https://{}/api/v1/search/{endpoint}?search={}&start={}&count={}&nsfw=false",
        peertube_search_host(server),
        encode_param(terms),
        core::offset(continuation),
        core::PAGE_SIZE
    ))
}

// ---------------------------------------------------------------- parsing

/// Hosts that are not PeerTube instances, as in `external.rs`:
/// YouTube's plus every other platform's domains.
fn other_platform_hosts() -> Vec<&'static str> {
    let mut hosts = vec!["youtube.com", "youtu.be"];
    for platform in PLATFORMS {
        hosts.extend_from_slice(platform_domains(platform.id));
    }
    hosts
}

fn text(doc: &Value, key: &str) -> String {
    opentubex_core::platform_normalize::text(doc.get(key).and_then(Value::as_str))
}

fn count(doc: &Value, key: &str) -> Option<i64> {
    opentubex_core::platform_normalize::count(doc.get(key).and_then(Value::as_f64))
        .map(|value| value as i64)
}

/// `peerTubeUrl` in peertube.js: https, no port, no credentials,
/// on an instance host; anything else is empty.
fn peertube_url(value: &str) -> String {
    let Some(rest) = value.strip_prefix("https://") else {
        return String::new();
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    if authority.contains('@') || authority.contains(':') {
        return String::new();
    }
    if core::peer_tube_host(authority, &other_platform_hosts()).is_some() {
        value.to_owned()
    } else {
        String::new()
    }
}

/// `pickImage` over an API image list: each entry's file URL, URL,
/// or path on the answering instance, smallest at least `min_width`
/// wide, else the largest.
fn pick_image(images: Option<&Value>, min_width: u32, host: &str) -> String {
    let candidates: Vec<(String, u32)> = images
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|image| {
            let url = [
                peertube_url(&text(image, "fileUrl")),
                peertube_url(&text(image, "url")),
                core::path_url(host, image.get("path").and_then(Value::as_str)),
            ]
            .into_iter()
            .find(|url| !url.is_empty())?;
            // Clamp, not cast: a width past `u32::MAX` would wrap
            // to a small one and win the smallest-fit pick.
            Some((
                url,
                count(image, "width")
                    .unwrap_or(0)
                    .clamp(0, i64::from(u32::MAX)) as u32,
            ))
        })
        .collect();
    core::pick_image(&candidates, min_width)
}

/// `imageList` + `pickImage`: the list when present, else the
/// single image older instances send.
fn image_field(doc: &Value, list: &str, single: &str, min_width: u32, host: &str) -> String {
    match core::image_source(
        doc.get(list)
            .and_then(Value::as_array)
            .map_or(0, |images| images.len()),
        doc.get(single).is_some_and(|image| !image.is_null()),
    ) {
        core::ImageSource::List => pick_image(doc.get(list), min_width, host),
        core::ImageSource::Single => {
            let single = doc.get(single).cloned().unwrap_or(Value::Null);
            pick_image(Some(&Value::Array(vec![single])), min_width, host)
        }
        core::ImageSource::None => String::new(),
    }
}

/// `thumbnail` in peertube.js: picked thumbnail, then the preview
/// and thumbnail URL/path fallbacks in source order.
fn thumbnail(doc: &Value, host: &str) -> String {
    let picked = pick_image(doc.get("thumbnails"), core::THUMBNAIL_WIDTH, host);
    let preview_url = peertube_url(&text(doc, "previewUrl"));
    let preview_path = core::path_url(host, doc.get("previewPath").and_then(Value::as_str));
    let thumbnail_url = peertube_url(&text(doc, "thumbnailUrl"));
    let thumbnail_path = core::path_url(host, doc.get("thumbnailPath").and_then(Value::as_str));
    core::first_thumbnail([
        &picked,
        &preview_url,
        &preview_path,
        &thumbnail_url,
        &thumbnail_path,
    ])
    .to_owned()
}

fn is_public(doc: &Value) -> bool {
    core::is_public(
        doc.get("privacy")
            .and_then(|privacy| privacy.get("id"))
            .and_then(Value::as_i64),
    )
}

fn channel_id(channel: Option<&Value>) -> String {
    let Some(channel) = channel else {
        return String::new();
    };
    core::api_channel_id(
        channel.get("name").and_then(Value::as_str),
        channel.get("host").and_then(Value::as_str),
        &other_platform_hosts(),
    )
    .unwrap_or_default()
}

/// `parseVideo` in peertube.js into the shared item card. `host` is
/// the instance that answered; relative images and the page URL
/// fallback resolve against it. Private or ID-less videos drop.
pub fn peertube_video_card(doc: &Value, host: &str) -> Option<ExternalItem> {
    if !doc.is_object() || !is_public(doc) {
        return None;
    }
    let uuid = text(doc, "uuid");
    let short = text(doc, "shortUUID");
    let id = core::media_key(Some(&uuid), Some(&short))?;
    let author = {
        let channel = doc
            .get("channel")
            .map(|channel| text(channel, "displayName"));
        match channel {
            Some(name) if !name.is_empty() => name,
            _ => doc
                .get("account")
                .map(|account| text(account, "displayName"))
                .unwrap_or_default(),
        }
    };
    let url = {
        let url = peertube_url(&text(doc, "url"));
        if url.is_empty() {
            core::video_url(
                host,
                core::is_short_uuid(&short).then_some(short.as_str()),
                Some(&uuid),
            )
        } else {
            url
        }
    };
    let title = text(doc, "name");
    let is_live = doc.get("isLive").and_then(Value::as_bool) == Some(true);
    Some(ExternalItem {
        platform: core::PLATFORM.to_owned(),
        id,
        url,
        title: if title.is_empty() {
            author.clone()
        } else {
            title
        },
        author,
        channel_id: channel_id(doc.get("channel")),
        thumbnail: thumbnail(doc, host),
        published: opentubex_core::platform_normalize::date_timestamp(
            doc.get("originallyPublishedAt").and_then(Value::as_str),
        )
        .or_else(|| {
            opentubex_core::platform_normalize::date_timestamp(
                doc.get("publishedAt").and_then(Value::as_str),
            )
        }),
        duration: (!is_live).then(|| count(doc, "duration")).flatten(),
        view_count: count(doc, "views"),
        is_live,
        category: String::new(),
        category_id: String::new(),
    })
}

/// `parseChannel` in peertube.js into the shared channel card; the
/// ID is the channel's own `name@host`, so search results from any
/// instance keep pointing home.
pub fn peertube_channel_card(doc: &Value) -> Option<ExternalChannel> {
    if !doc.is_object() {
        return None;
    }
    let id = channel_id(Some(doc));
    if id.is_empty() {
        return None;
    }
    let (name, host) = core::split_id(&id, core::is_name, &other_platform_hosts())?;
    let display = text(doc, "displayName");
    let url = {
        let url = peertube_url(&text(doc, "url"));
        if url.is_empty() {
            core::channel_url(&host, &encode_param(&name).replace('+', "%20"))
        } else {
            url
        }
    };
    Some(ExternalChannel {
        platform: core::PLATFORM.to_owned(),
        id,
        name: if display.is_empty() { name } else { display },
        url,
        avatar: image_field(doc, "avatars", "avatar", core::AVATAR_WIDTH, &host),
        description: text(doc, "description"),
        follower_count: count(doc, "followersCount"),
    })
}

/// `parsePlaylist` in peertube.js into the shared playlist card.
/// `host` is the instance the playlist ID points to.
pub fn peertube_playlist_card(doc: &Value, host: &str) -> Option<ExternalPlaylist> {
    if !doc.is_object() {
        return None;
    }
    let uuid = text(doc, "uuid");
    let short = text(doc, "shortUUID");
    let key = core::media_key(Some(&uuid), Some(&short))?;
    let author = {
        let channel = doc
            .get("videoChannel")
            .map(|channel| text(channel, "displayName"));
        match channel {
            Some(name) if !name.is_empty() => name,
            _ => doc
                .get("ownerAccount")
                .map(|account| text(account, "displayName"))
                .unwrap_or_default(),
        }
    };
    let url = {
        let url = peertube_url(&text(doc, "url"));
        if url.is_empty() {
            core::playlist_url(
                host,
                core::is_short_uuid(&short).then_some(short.as_str()),
                Some(&uuid),
            )
        } else {
            url
        }
    };
    Some(ExternalPlaylist {
        platform: core::PLATFORM.to_owned(),
        id: format!("{key}@{host}"),
        url,
        title: text(doc, "displayName"),
        author,
        channel_id: channel_id(doc.get("videoChannel")),
        thumbnail: thumbnail(doc, host),
        item_count: count(doc, "videosLength"),
    })
}

/// `listPage` in peertube.js: entries in `data`, their number in
/// `total`; the continuation follows the entries that came back,
/// not the cards that survived parsing.
fn page(
    doc: &Value,
    continuation: Option<&str>,
    mut to_card: impl FnMut(&Value) -> Option<ExternalCard>,
) -> PeerTubePage {
    // One planned page asks for PAGE_SIZE entries and the next
    // offset advances by that much: entries past it in one
    // answer belong to the next page, and showing them now
    // would duplicate them there (and render without bound).
    let entries: Vec<&Value> = doc
        .get("data")
        .and_then(Value::as_array)
        .map(|entries| entries.iter().take(core::PAGE_SIZE as usize).collect())
        .unwrap_or_default();
    let total = count(doc, "total");
    PeerTubePage {
        // Clamp instead of casting: a malformed total past
        // `u32::MAX` would wrap to a small number and end paging
        // early. A next offset past seven digits is dropped for
        // the mirror reason: `core::offset` (the planner's side)
        // only accepts 1-7 digits, so emitting one would restart
        // load-more at the first page instead of advancing.
        continuation: core::list_continuation(
            entries.len(),
            total.map(|total| total.clamp(0, i64::from(u32::MAX)) as u32),
            core::offset(continuation),
        )
        .filter(|next| next.len() <= 7),
        cards: entries.into_iter().filter_map(&mut to_card).collect(),
        total,
    }
}

/// One trending page from the instance that answered. An answering
/// host that is not an instance host drops every card, as a null
/// host does in the JS `videoResult`.
pub fn peertube_trending_page(
    doc: &Value,
    server: Option<&str>,
    continuation: Option<&str>,
) -> PeerTubePage {
    let host = peertube_home_host(server);
    let valid = core::peer_tube_host(&host, &other_platform_hosts()).is_some();
    page(doc, continuation, |entry| {
        valid
            .then(|| peertube_video_card(entry, &host))
            .flatten()
            .map(ExternalCard::Item)
    })
}

/// One search page, parity with the result mapping in `search`:
/// each entry resolves against its own instance host, so results
/// link home and serve their own images. Unknown types answer an
/// empty page, as the JS does without fetching.
pub fn peertube_search_page(
    doc: &Value,
    search_type: &str,
    continuation: Option<&str>,
) -> PeerTubePage {
    if core::search_endpoint(search_type).is_none() {
        return PeerTubePage::default();
    }
    let entry_host = |entry: &Value, keys: &[&str]| {
        keys.iter().find_map(|key| {
            entry
                .get(key)
                .and_then(|owner| owner.get("host"))
                .and_then(Value::as_str)
                .and_then(|host| core::peer_tube_host(host, &other_platform_hosts()))
        })
    };
    page(doc, continuation, |entry| match search_type {
        "channels" => peertube_channel_card(entry).map(ExternalCard::Channel),
        "playlists" => {
            let host = entry_host(entry, &["ownerAccount", "videoChannel"])?;
            is_public(entry)
                .then(|| peertube_playlist_card(entry, &host))
                .flatten()
                .map(ExternalCard::Playlist)
        }
        _ => {
            let host = entry_host(entry, &["channel", "account"])?;
            peertube_video_card(entry, &host).map(ExternalCard::Item)
        }
    })
}

/// The instance host and video ID one PeerTube watch page names
/// (`/w/<id>`, `/videos/watch/<id>`, `/videos/embed/<id>` on an
/// instance host), or `None` for anything else. The media route
/// carries only the page address, and PeerTube has no fixed
/// domain for the shell to classify it by, so this is how a
/// PeerTube item is recognized there at all.
pub fn peertube_media_target(url: &str) -> Option<(String, String)> {
    let rest = url.trim().strip_prefix("https://")?;
    let (authority, path) = rest.split_once('/')?;
    if authority.contains('@') || authority.contains(':') {
        return None;
    }
    let host = core::peer_tube_host(authority, &other_platform_hosts())?;
    let path = path.split(['?', '#']).next().unwrap_or_default();
    let id = core::video_path_id(path)?;
    Some((host, id.to_owned()))
}

/// The instance API address that answers one watch page's
/// streaming playlists: `GET /api/v1/videos/<id>`. Instances
/// answer it anonymously with `Access-Control-Allow-Origin: *`
/// (verified live 27 Dec 2026 on tilvids.com, spectra.video,
/// peertube.dynlinux.io, bolha.tube, video.macver.org), so the
/// plain web can fetch it directly, no relay.
pub fn peertube_video_api_url(url: &str) -> Option<String> {
    let (host, id) = peertube_media_target(url)?;
    Some(format!("https://{host}/api/v1/videos/{id}"))
}

/// A stream address from an instance answer, kept only as a
/// credential-free https URL on a public host with the expected
/// extension. The playlist often lives on the instance's object
/// storage, not the instance host (verified live 27 Dec 2026:
/// spectra.video serves from a linodeobjects.com bucket,
/// bolha.tube from wasabisys.com, both `ACAO: *`), so the host
/// is any public one, never a local or other-platform name.
fn stream_url(value: &str, extension: &str) -> Option<String> {
    let rest = value.strip_prefix("https://")?;
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    if authority.contains('@') || authority.contains(':') {
        return None;
    }
    core::peer_tube_host(authority, &other_platform_hosts())?;
    let path = rest.split(['?', '#']).next().unwrap_or_default();
    path.ends_with(extension).then(|| value.to_owned())
}

/// The playable stream one `GET /api/v1/videos/<id>` answer
/// names: its HLS master playlist (`streamingPlaylists[].`
/// `playlistUrl`), else its largest direct file (`files[].`
/// `fileUrl`). Native HLS is the playback path that works on
/// every instance: the embed iframe is blocked wherever the
/// instance's reverse proxy sends `X-Frame-Options: SAMEORIGIN`
/// or `frame-ancestors 'self'` (verified live 27 Dec 2026 on
/// bolha.tube, whose HLS playlist answers `ACAO: *`).
pub fn peertube_stream_url(doc: &Value) -> Option<String> {
    if let Some(url) = doc
        .get("streamingPlaylists")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .find_map(|playlist| stream_url(&text(playlist, "playlistUrl"), ".m3u8"))
    {
        return Some(url);
    }
    doc.get("files")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|file| {
            let url = stream_url(&text(file, "fileUrl"), ".mp4")?;
            let height = file
                .get("resolution")
                .map(|resolution| count(resolution, "id").unwrap_or(0))
                .unwrap_or(0);
            Some((height, url))
        })
        .max_by_key(|(height, _)| *height)
        .map(|(_, url)| url)
}

/// PeerTube home/search on the generic external home screen: the
/// heading names the server in use (the trending instance at home,
/// the search server for a query), so neither fallback is mistaken
/// for the other. Fetching stays with the shell, which plans URLs
/// and parses pages with the functions above.
#[component]
pub fn PeerTubeHomeScreen(
    // Entered instance/search server, host or page address; empty
    // or invalid means the default instance at home and SepiaSearch
    // for a query.
    #[prop(default = String::new())] server: String,
    #[prop(default = String::new())] query: String,
    #[prop(default = Vec::new())] cards: Vec<ExternalCard>,
    #[prop(default = FeedStatus::Ready)] status: FeedStatus,
    #[prop(optional)] on_search: Option<Callback<String>>,
    #[prop(optional)] on_retry: Option<Callback<()>>,
) -> impl IntoView {
    let server = (!server.trim().is_empty()).then_some(server.as_str());
    let host = if query.trim().is_empty() {
        peertube_home_host(server)
    } else {
        peertube_search_host(server)
    };
    let title = format!("PeerTube · {host}");
    // Optional Leptos props take the callback itself, so each is
    // only passed when one was given.
    match (on_search, on_retry) {
        (Some(search), Some(retry)) => view! {
            <ExternalHomeScreen
                platform="peertube".to_owned()
                title=title
                query=query
                cards=cards
                status=status
                on_search=search
                on_retry=retry
            />
        }
        .into_any(),
        (Some(search), None) => view! {
            <ExternalHomeScreen
                platform="peertube".to_owned()
                title=title
                query=query
                cards=cards
                status=status
                on_search=search
            />
        }
        .into_any(),
        (None, Some(retry)) => view! {
            <ExternalHomeScreen
                platform="peertube".to_owned()
                title=title
                query=query
                cards=cards
                status=status
                on_retry=retry
            />
        }
        .into_any(),
        (None, None) => view! {
            <ExternalHomeScreen
                platform="peertube".to_owned()
                title=title
                query=query
                cards=cards
                status=status
            />
        }
        .into_any(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const UUID: &str = "123e4567-e89b-12d3-a456-426614174000";

    fn video() -> Value {
        json!({
            "uuid": UUID,
            "shortUUID": "aB3dEf7HiJkLmNoPqRsTuV",
            "name": "  Morning ride  ",
            "url": "https://videos.example.org/w/aB3dEf7HiJkLmNoPqRsTuV",
            "duration": 372,
            "views": 1204,
            "isLive": false,
            "privacy": { "id": 1 },
            "originallyPublishedAt": "2026-01-10T02:00:00+02:00",
            "publishedAt": "2026-01-11T00:00:00Z",
            "channel": {
                "name": "rider",
                "host": "videos.example.org",
                "displayName": "Rider"
            },
            "account": { "displayName": "Rider Account" },
            "thumbnails": [
                { "path": "/lazy-static/thumbnails/small.jpg", "width": 200 },
                { "path": "/lazy-static/thumbnails/large.jpg", "width": 854 }
            ],
            "previewPath": "/lazy-static/previews/preview.jpg"
        })
    }

    #[test]
    fn search_host_falls_back_to_sepiasearch_home_to_the_default_instance() {
        // Search parity with peertube.js: SepiaSearch by default.
        assert_eq!(peertube_search_host(None), "sepiasearch.org");
        assert_eq!(peertube_search_host(Some("  ")), "sepiasearch.org");
        assert_eq!(peertube_search_host(Some("not a host")), "sepiasearch.org");
        // Home is an instance list, so its fallback is an instance,
        // never the SepiaSearch index, even entered by name.
        assert_eq!(peertube_home_host(None), DEFAULT_TRENDING_INSTANCE);
        assert_eq!(peertube_home_host(Some("  ")), DEFAULT_TRENDING_INSTANCE);
        assert_eq!(
            peertube_home_host(Some("not a host")),
            DEFAULT_TRENDING_INSTANCE
        );
        assert_eq!(
            peertube_home_host(Some("sepiasearch.org")),
            DEFAULT_TRENDING_INSTANCE
        );
        assert_eq!(
            peertube_search_host(Some("sepiasearch.org")),
            "sepiasearch.org"
        );
        // A chosen instance drives both.
        assert_eq!(
            peertube_home_host(Some("https://videos.example.org/about")),
            "videos.example.org"
        );
        assert_eq!(
            peertube_search_host(Some("Videos.Example.org")),
            "videos.example.org"
        );
    }

    #[test]
    fn trending_url_plans_one_anonymous_page() {
        assert_eq!(
            peertube_trending_url(None, None),
            format!(
                "https://{DEFAULT_TRENDING_INSTANCE}/api/v1/videos?start=0&count=20&sort=-trending&nsfw=false"
            )
        );
        assert_eq!(
            peertube_trending_url(Some("videos.example.org"), Some("40")),
            "https://videos.example.org/api/v1/videos?start=40&count=20&sort=-trending&nsfw=false"
        );
        // SepiaSearch has no instance list to trend from.
        assert!(!peertube_trending_url(Some("sepiasearch.org"), None).contains("sepiasearch.org"));
        // A malformed continuation restarts, as `offset` in the JS.
        assert!(peertube_trending_url(None, Some("next")).contains("start=0"));
    }

    #[test]
    fn search_url_matches_the_js_search() {
        assert_eq!(
            peertube_search_url(None, "  lofi beats  ", "videos", None).as_deref(),
            Some(
                "https://sepiasearch.org/api/v1/search/videos?search=lofi+beats&start=0&count=20&nsfw=false"
            )
        );
        assert_eq!(
            peertube_search_url(Some("videos.example.org"), "cats/dogs", "channels", Some("20"))
                .as_deref(),
            Some(
                "https://videos.example.org/api/v1/search/video-channels?search=cats%2Fdogs&start=20&count=20&nsfw=false"
            )
        );
        assert!(peertube_search_url(None, "cats", "playlists", None)
            .is_some_and(|url| url.contains("/search/video-playlists?")));
        assert_eq!(peertube_search_url(None, "   ", "videos", None), None);
        assert_eq!(
            peertube_search_url(None, &"x".repeat(201), "videos", None),
            None
        );
        assert_eq!(peertube_search_url(None, "cats", "users", None), None);
    }

    #[test]
    fn video_card_parses_the_fixture() {
        let card = peertube_video_card(&video(), "videos.example.org").unwrap();
        assert_eq!(card.platform, "peertube");
        assert_eq!(card.id, UUID);
        assert_eq!(card.title, "Morning ride");
        assert_eq!(card.author, "Rider");
        assert_eq!(card.channel_id, "rider@videos.example.org");
        // Smallest thumbnail at least 480 wide, on the answering host.
        assert_eq!(
            card.thumbnail,
            "https://videos.example.org/lazy-static/thumbnails/large.jpg"
        );
        assert_eq!(card.duration, Some(372));
        assert_eq!(card.view_count, Some(1204));
        assert!(!card.is_live);
        // originallyPublishedAt wins over publishedAt.
        assert_eq!(
            card.published,
            opentubex_core::platform_normalize::date_timestamp(Some("2026-01-10T00:00:00Z"))
        );
        // A width past u32::MAX clamps instead of wrapping to a
        // small width that would win the thumbnail pick.
        let mut huge = video();
        huge["thumbnails"] = json!([
            { "width": 4_294_967_396u64, "path": "/lazy-static/thumbnails/huge.jpg" },
            { "width": 480, "path": "/lazy-static/thumbnails/fit.jpg" }
        ]);
        assert_eq!(
            peertube_video_card(&huge, "videos.example.org")
                .unwrap()
                .thumbnail,
            "https://videos.example.org/lazy-static/thumbnails/fit.jpg"
        );
        assert!(card
            .play_href()
            .is_some_and(|href| href
                .starts_with("#/external-media?url=https%3A%2F%2Fvideos.example.org%2Fw%2F")));
    }

    #[test]
    fn video_card_drops_private_and_id_less_and_marks_live() {
        let mut private = video();
        private["privacy"] = json!({ "id": 2 });
        assert_eq!(peertube_video_card(&private, "videos.example.org"), None);

        let mut id_less = video();
        id_less["uuid"] = json!("not-a-uuid");
        id_less["shortUUID"] = json!("0OIl");
        assert_eq!(peertube_video_card(&id_less, "videos.example.org"), None);

        let mut live = video();
        live["isLive"] = json!(true);
        live["url"] = json!("http://videos.example.org/w/x");
        let card = peertube_video_card(&live, "videos.example.org").unwrap();
        assert!(card.is_live);
        // A live keeps no duration, and a non-instance URL falls
        // back to the answering host's watch page.
        assert_eq!(card.duration, None);
        assert_eq!(
            card.url,
            "https://videos.example.org/w/aB3dEf7HiJkLmNoPqRsTuV"
        );
    }

    #[test]
    fn trending_page_continues_by_entries_not_cards() {
        let mut private = video();
        private["privacy"] = json!({ "id": 3 });
        let doc = json!({ "total": 45, "data": [video(), private] });
        let page = peertube_trending_page(&doc, Some("videos.example.org"), Some("20"));
        assert_eq!(page.cards.len(), 1);
        assert_eq!(page.total, Some(45));
        assert_eq!(page.continuation.as_deref(), Some("40"));

        let last = peertube_trending_page(&doc, Some("videos.example.org"), Some("40"));
        assert_eq!(last.continuation, None);

        // No total: only a full page continues. With no instance
        // chosen the page resolves against the default instance,
        // the host the trending URL planned.
        let short = json!({ "data": [video()] });
        let page = peertube_trending_page(&short, None, None);
        assert_eq!(page.continuation, None);
        match &page.cards[0] {
            ExternalCard::Item(item) => assert_eq!(
                item.thumbnail,
                format!("https://{DEFAULT_TRENDING_INSTANCE}/lazy-static/thumbnails/large.jpg")
            ),
            other => panic!("expected item card, got {other:?}"),
        }
    }

    #[test]
    fn search_page_resolves_each_entry_home() {
        let doc = json!({ "total": 1, "data": [video()] });
        let page = peertube_search_page(&doc, "videos", None);
        assert_eq!(page.cards.len(), 1);
        match &page.cards[0] {
            ExternalCard::Item(item) => {
                assert_eq!(item.channel_id, "rider@videos.example.org")
            }
            other => panic!("expected item card, got {other:?}"),
        }

        // An entry naming no instance host drops, as in the JS.
        let mut homeless = video();
        homeless["channel"] = json!({ "displayName": "Rider" });
        homeless["account"] = json!({ "displayName": "Rider" });
        let doc = json!({ "total": 1, "data": [homeless] });
        assert!(peertube_search_page(&doc, "videos", None).cards.is_empty());

        assert_eq!(
            peertube_search_page(&doc, "users", None),
            PeerTubePage::default()
        );
    }

    #[test]
    fn search_page_parses_channels_and_playlists() {
        let channels = json!({ "total": 1, "data": [{
            "name": "rider",
            "host": "videos.example.org",
            "displayName": "Rider",
            "description": "Rides",
            "followersCount": 42,
            "avatars": [{ "path": "/lazy-static/avatars/rider.png", "width": 300 }]
        }]});
        let page = peertube_search_page(&channels, "channels", None);
        match &page.cards[0] {
            ExternalCard::Channel(channel) => {
                assert_eq!(channel.id, "rider@videos.example.org");
                assert_eq!(channel.url, "https://videos.example.org/c/rider");
                assert_eq!(
                    channel.avatar,
                    "https://videos.example.org/lazy-static/avatars/rider.png"
                );
                assert_eq!(channel.follower_count, Some(42));
            }
            other => panic!("expected channel card, got {other:?}"),
        }

        let playlists = json!({ "total": 1, "data": [{
            "uuid": UUID,
            "displayName": "Best rides",
            "videosLength": 7,
            "privacy": { "id": 1 },
            "videoChannel": {
                "name": "rider",
                "host": "videos.example.org",
                "displayName": "Rider"
            },
            "ownerAccount": { "host": "videos.example.org", "displayName": "Rider" }
        }]});
        let page = peertube_search_page(&playlists, "playlists", None);
        match &page.cards[0] {
            ExternalCard::Playlist(playlist) => {
                assert_eq!(playlist.id, format!("{UUID}@videos.example.org"));
                assert_eq!(
                    playlist.url,
                    format!("https://videos.example.org/w/p/{UUID}")
                );
                assert_eq!(playlist.item_count, Some(7));
                assert_eq!(playlist.channel_id, "rider@videos.example.org");
            }
            other => panic!("expected playlist card, got {other:?}"),
        }
    }

    #[test]
    fn search_continuation_round_trips_and_ends_at_the_total() {
        // A full first page of a longer list continues at 20,
        // and the planner plans exactly that offset.
        let mut full = json!({ "total": 45 });
        // Entries past one page belong to the next offset.
        full["data"] = Value::Array(vec![video(); 30]);
        let page = peertube_search_page(&full, "videos", None);
        assert_eq!(page.cards.len(), 20);
        assert_eq!(page.continuation.as_deref(), Some("20"));
        assert_eq!(page.total, Some(45));
        assert!(
            peertube_search_url(None, "lofi", "videos", page.continuation.as_deref())
                .is_some_and(|url| url.contains("start=20&count=20"))
        );

        // Last page, exact boundary: start 20 + a full page
        // reaches total 40, so nothing follows.
        let mut last = json!({ "total": 40 });
        last["data"] = Value::Array(vec![video(); 20]);
        let page = peertube_search_page(&last, "videos", Some("20"));
        assert_eq!(page.continuation, None);
        // A total below the next offset ends paging even on a
        // full page, and trending agrees.
        let mut shrunk = json!({ "total": 10 });
        shrunk["data"] = Value::Array(vec![video(); 20]);
        assert_eq!(
            peertube_trending_page(&shrunk, None, None).continuation,
            None
        );
    }

    #[test]
    fn empty_and_malformed_pages_have_no_continuation() {
        // Empty page: no continuation even when the total claims
        // more remain, on both lists.
        let empty = json!({ "total": 100, "data": [] });
        let page = peertube_trending_page(&empty, None, Some("20"));
        assert!(page.cards.is_empty());
        assert_eq!(page.continuation, None);
        assert_eq!(page.total, Some(100));
        assert_eq!(
            peertube_search_page(&empty, "videos", None).continuation,
            None
        );
        // Missing or malformed `data`/`total` answer an empty
        // page; a negative or non-numeric total counts as none,
        // so only a full page could continue.
        for doc in [json!({}), Value::Null] {
            assert_eq!(
                peertube_search_page(&doc, "videos", None),
                PeerTubePage::default(),
                "{doc}"
            );
        }
        // Malformed `data` still reports the server's total.
        let page = peertube_search_page(&json!({ "data": "videos", "total": 100 }), "videos", None);
        assert!(page.cards.is_empty());
        assert_eq!(page.continuation, None);
        assert_eq!(page.total, Some(100));
        let bad_total = json!({ "total": -5, "data": [video()] });
        let page = peertube_search_page(&bad_total, "videos", None);
        assert_eq!(page.total, None);
        assert_eq!(page.continuation, None);
    }

    #[test]
    fn foreign_continuation_restarts_and_huge_totals_do_not_wrap() {
        // Anything that is not a 1-7 digit offset restarts at 0,
        // in the planner and in the parser's arithmetic alike.
        for next in ["", "-20", "+20", "20.0", " 20", "12345678", "next"] {
            assert!(
                peertube_trending_url(None, Some(next)).contains("start=0&"),
                "{next}"
            );
            assert!(
                peertube_search_url(None, "lofi", "videos", Some(next))
                    .is_some_and(|url| url.contains("start=0&")),
                "{next}"
            );
        }
        // A total past u32::MAX must not wrap to a small number
        // and end paging on a full page.
        let mut huge = json!({ "total": 4_294_967_316_u64 });
        huge["data"] = Value::Array(vec![video(); 20]);
        let page = peertube_search_page(&huge, "videos", None);
        assert_eq!(page.continuation.as_deref(), Some("20"));
        // But the parser never emits an offset its own planner
        // would reject and restart from: past seven digits,
        // paging ends instead of looping to the first page.
        let mut far = json!({ "total": 99_999_999 });
        far["data"] = Value::Array(vec![video(); 20]);
        let page = peertube_search_page(&far, "videos", Some("9999999"));
        assert_eq!(page.continuation, None);
    }

    #[test]
    fn media_target_recognizes_watch_pages_on_any_instance() {
        // The shapes instances actually mint: /videos/watch/<uuid>
        // (tilvids.com, spectra.video) and /w/<shortUUID>.
        assert_eq!(
            peertube_media_target(&format!("https://tilvids.com/videos/watch/{UUID}")),
            Some(("tilvids.com".to_owned(), UUID.to_owned()))
        );
        assert_eq!(
            peertube_video_api_url("https://bolha.tube/w/aB3dEf7HiJkLmNoPqRsTuV?t=30").as_deref(),
            Some("https://bolha.tube/api/v1/videos/aB3dEf7HiJkLmNoPqRsTuV")
        );
        // Other platforms, local hosts, credentials, ports, and
        // non-video pages name no PeerTube target.
        for url in [
            "https://www.youtube.com/watch?v=abcdefghijk",
            "https://localhost/w/aB3dEf7HiJkLmNoPqRsTuV",
            "https://user@videos.example.org/w/aB3dEf7HiJkLmNoPqRsTuV",
            "https://videos.example.org:8443/w/aB3dEf7HiJkLmNoPqRsTuV",
            "https://videos.example.org/c/rider",
            "http://videos.example.org/w/aB3dEf7HiJkLmNoPqRsTuV",
        ] {
            assert_eq!(peertube_media_target(url), None, "{url}");
        }
    }

    #[test]
    fn stream_url_prefers_hls_on_object_storage_then_largest_file() {
        // The playlist may live on object storage, not the
        // instance host; a local or credentialed one never plays.
        let doc = json!({
            "streamingPlaylists": [
                { "playlistUrl": "https://127.0.0.1/master.m3u8" },
                { "playlistUrl": "https://bucket.example.net/hls/master.m3u8" }
            ],
            "files": [
                { "fileUrl": "https://videos.example.org/static/360.mp4",
                  "resolution": { "id": 360 } }
            ]
        });
        assert_eq!(
            peertube_stream_url(&doc).as_deref(),
            Some("https://bucket.example.net/hls/master.m3u8")
        );
        let files_only = json!({ "files": [
            { "fileUrl": "https://videos.example.org/static/360.mp4",
              "resolution": { "id": 360 } },
            { "fileUrl": "https://videos.example.org/static/720.mp4",
              "resolution": { "id": 720 } },
            { "fileUrl": "https://user@videos.example.org/static/1080.mp4",
              "resolution": { "id": 1080 } }
        ]});
        assert_eq!(
            peertube_stream_url(&files_only).as_deref(),
            Some("https://videos.example.org/static/720.mp4")
        );
        assert_eq!(peertube_stream_url(&json!({})), None);
    }
}

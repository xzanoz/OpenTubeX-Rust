//! Anonymous SoundCloud home (trending) and search, for the
//! "other platforms" menu: YouTube stays in front, and watching
//! or listening here needs no account.
//!
//! This file only plans requests and parses answers; it never
//! fetches. A plan's URL deliberately carries no `client_id`:
//! api-v2 requires the web app's public client ID, which only
//! the shell scrapes (`soundcloud_client_id` in
//! `rust/shell/src/soundcloud.rs`), so the coordinator hands the
//! URL to `fetch_external_shell_get` in `super::external` and
//! the shell fills the ID in (`soundcloud_url_with_client_id`).
//! No OAuth token, cookie, or account is involved at any step.
//! A `next_href` continuation may arrive with a client ID baked
//! in; it is stripped here so plans and logs never carry one,
//! and the shell re-adds the current ID on the next fetch.
//!
//! Search paths and the track/user/playlist parsing mirror
//! `search`, `listPage`, `parseTrack`, `parseUser`, and
//! `parsePlaylist` in `src/platforms/soundcloud.js`, producing
//! the existing `ExternalCard` types instead of new ones. The
//! trending home has no JS counterpart. It used to plan
//! api-v2's `/charts` list (top, all music), but that endpoint
//! is dead: the anonymous live check recorded in
//! `RUST-MIGRATION.md` got HTTP 404 on 2026-12-24, and a
//! recheck the same day, with the shell's scraped client ID,
//! got 404 again. The home now plans `/mixed-selections`,
//! the list soundcloud.com renders on its own home page,
//! verified live the same day: HTTP 200 anonymously, three
//! `selection` rows ("Artists to watch out for", "Curated by
//! SoundCloud", "Trending by genre"), each holding its cards
//! under `items.collection`. The parser flattens those rows
//! in order. The "Trending by genre" row's `system-playlist`
//! entries drop out: their IDs are URNs the playlist flow
//! cannot open and their tracks arrive as stubs without
//! permalinks, so the first two rows' 20 playlists are the
//! home cards. Context7's SoundCloud docs cover only the
//! public OAuth API, not api-v2, so this endpoint rests on
//! the live check, not on documentation.

use serde_json::Value;

use opentubex_core::{platform_normalize as norm, soundcloud_path as sc};

use super::external::{ExternalCard, ExternalChannel, ExternalItem, ExternalPlaylist};

const API_ORIGIN: &str = "https://api-v2.soundcloud.com";
/// `PAGE_SIZE` in soundcloud.js.
const PAGE_SIZE: u32 = 20;
const TRENDING_PATH: &str = "/mixed-selections";

/// One planned anonymous api-v2 GET. `url` has no `client_id`;
/// `needs_shell_client_id` tells the coordinator to route it
/// through the shell fetch, which supplies the ID, instead of
/// a plain web fetch. `pathname` is the list the answer's
/// `next_href` must stay on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SoundCloudRequestPlan {
    pub url: String,
    pub pathname: &'static str,
    pub needs_shell_client_id: bool,
}

/// One parsed page: cards in answer order, plus the validated
/// continuation for the next page (`None` at the end, or when
/// `next_href` leaves this list, as `listPage` treats it).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SoundCloudCardsPage {
    pub cards: Vec<ExternalCard>,
    pub continuation: Option<String>,
}

/// Percent-encode one query value; everything outside the
/// unreserved set goes, so a query survives as a single value.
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

/// Characters a planned URL never carries: the JS `URL` parser
/// would encode or reinterpret them (a fragment would swallow
/// the parameters appended after it), so a continuation holding
/// one is not the server-issued address it claims to be. Same
/// rule as `has_url_hazard` in core's `platform_fetch`.
fn has_url_hazard(url: &str) -> bool {
    url.bytes().any(|byte| {
        byte <= b' ' || byte == 0x7f || matches!(byte, b'#' | b'\\' | b'"' | b'<' | b'>' | b'`')
    })
}

/// One query pair's key, percent-decoded, so an encoded or
/// differently cased spelling (`client%5Fid`, `Client_Id`) is
/// still recognized as the parameter the server decodes it to.
fn pair_key(pair: &str) -> String {
    percent_decode(pair.split('=').next().unwrap_or_default())
}

/// `raw` with each `%XX` read as the byte it names, the way
/// the server decodes a query key or value before acting on
/// it; a malformed escape stays as written.
fn percent_decode(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut key = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        let decoded = (bytes[index] == b'%' && index + 2 < bytes.len())
            .then(|| {
                let hex = |byte: u8| (byte as char).to_digit(16);
                Some((hex(bytes[index + 1])? * 16 + hex(bytes[index + 2])?) as u8)
            })
            .flatten();
        match decoded {
            Some(byte) => {
                key.push(byte);
                index += 3;
            }
            None => {
                key.push(bytes[index]);
                index += 1;
            }
        }
    }
    String::from_utf8_lossy(&key).into_owned()
}

fn pair_is(pair: &str, key: &str) -> bool {
    pair_key(pair).eq_ignore_ascii_case(key)
}

/// Whether `next` can be this list's next page: on the list (as
/// `nextPageUrl` in soundcloud.js checks), free of URL hazards,
/// and carrying a progress parameter. A `next_href` holding only
/// the first page's own parameters (`q`, `limit`,
/// `linked_partitioning`, `client_id`) would plan the first page
/// again, so load-more would loop instead of advancing. The
/// same holds for an `offset` of zero, however spelled
/// (`offset=00`, `offset=%30`), and for a progress parameter
/// named twice: which value the server reads is its choice,
/// and one of them can be the page already shown.
fn is_valid_continuation(next: &str, pathname: &str) -> bool {
    // A continuation is stored and handed back as the next
    // request address; the shell refuses addresses over
    // 8192 bytes, so a longer one can never be planned.
    if next.len() > 8192 || has_url_hazard(next) || !sc::is_next_page_url(next, pathname) {
        return false;
    }
    let Some((_, query)) = next.split_once('?') else {
        return false;
    };
    let mut progress_keys: Vec<String> = Vec::new();
    for pair in query.split('&') {
        // A progress parameter with no value (`offset=`, a bare
        // `offset`) plans the first page again, not the next.
        let Some((_, value)) = pair.split_once('=') else {
            continue;
        };
        let key = pair_key(pair).to_ascii_lowercase();
        if value.is_empty()
            || key.is_empty()
            || ["q", "limit", "linked_partitioning", "client_id"].contains(&key.as_str())
        {
            continue;
        }
        // An offset that is not a positive number (`0`, `00`,
        // `%30`, `abc`) starts the list over, whatever other
        // progress parameter rides beside it.
        if key == "offset"
            && !percent_decode(value)
                .trim()
                .parse::<u64>()
                .is_ok_and(|offset| offset > 0)
        {
            return false;
        }
        if progress_keys.contains(&key) {
            return false;
        }
        progress_keys.push(key);
    }
    !progress_keys.is_empty()
}

/// `url` with one query parameter set, replacing any earlier
/// value, as `searchParams.set` in soundcloud.js does.
fn set_query_param(url: &str, key: &str, value: &str) -> String {
    let (base, query) = match url.split_once('?') {
        Some((base, query)) => (base, query),
        None => (url, ""),
    };
    let mut pairs: Vec<String> = query
        .split('&')
        .filter(|pair| !pair.is_empty() && !pair_is(pair, key))
        .map(str::to_owned)
        .collect();
    pairs.push(format!("{key}={}", encode_query(value)));
    format!("{base}?{}", pairs.join("&"))
}

/// `url` without any `client_id` parameter; the shell adds the
/// current one at fetch time.
fn strip_client_id(url: &str) -> String {
    let Some((base, query)) = url.split_once('?') else {
        return url.to_owned();
    };
    let pairs: Vec<&str> = query
        .split('&')
        .filter(|pair| !pair.is_empty() && !pair_is(pair, "client_id"))
        .collect();
    if pairs.is_empty() {
        base.to_owned()
    } else {
        format!("{base}?{}", pairs.join("&"))
    }
}

/// The plan for one list page: the first page's URL, or a
/// validated continuation with the page size re-applied, as
/// `listPage` does on every request.
fn list_plan(
    pathname: &'static str,
    first_url: String,
    continuation: Option<&str>,
) -> Result<SoundCloudRequestPlan, String> {
    let url = match continuation {
        None => first_url,
        Some(next) if is_valid_continuation(next, pathname) => {
            let url = strip_client_id(next);
            let url = set_query_param(&url, "limit", &PAGE_SIZE.to_string());
            set_query_param(&url, "linked_partitioning", "1")
        }
        Some(_) => return Err("Invalid SoundCloud continuation".to_owned()),
    };
    Ok(SoundCloudRequestPlan {
        url,
        pathname,
        needs_shell_client_id: true,
    })
}

/// The trending home: api-v2's mixed selections, the rows
/// soundcloud.com's own home page renders, anonymous.
/// `continuation` is the previous page's
/// `SoundCloudCardsPage::continuation`; the live answer's
/// `next_href` was null, so paging normally ends here.
pub fn soundcloud_trending_plan(
    continuation: Option<&str>,
) -> Result<SoundCloudRequestPlan, String> {
    let first = format!("{API_ORIGIN}{TRENDING_PATH}?limit={PAGE_SIZE}&linked_partitioning=1");
    list_plan(TRENDING_PATH, first, continuation)
}

/// One search page. `search_type` is `"tracks"`, `"channels"`,
/// or `"playlists"` (`searchTypes` in soundcloud.js); anything
/// else is its `SoundCloud can't search for ...` error. An
/// empty query plans nothing, like its empty page.
pub fn soundcloud_search_plan(
    query: &str,
    search_type: &str,
    continuation: Option<&str>,
) -> Result<Option<SoundCloudRequestPlan>, String> {
    let pathname = sc::search_path(search_type)
        .ok_or_else(|| format!("SoundCloud can't search for {search_type}"))?;
    let query = query.trim();
    // The search box caps at 200 characters; a longer query only
    // bloats the planned URL, so it plans nothing here too.
    if query.is_empty() || query.chars().count() > 200 {
        return Ok(None);
    }
    let first = format!(
        "{API_ORIGIN}{pathname}?q={}&limit={PAGE_SIZE}&linked_partitioning=1",
        encode_query(query)
    );
    list_plan(pathname, first, continuation).map(Some)
}

fn text(doc: &Value, key: &str) -> String {
    norm::text(doc.get(key).and_then(Value::as_str))
}

fn count(doc: &Value, key: &str) -> Option<i64> {
    norm::count(doc.get(key).and_then(Value::as_f64)).map(|value| value as i64)
}

/// SoundCloud IDs are numbers in its JSON (`idString`).
fn id(doc: &Value, key: &str) -> String {
    match doc.get(key) {
        Some(Value::Number(number)) => number
            .as_f64()
            .map_or_else(String::new, sc::id_string_number),
        Some(Value::String(text)) => sc::id_string(text).to_owned(),
        _ => String::new(),
    }
}

/// Page addresses playback opens must be SoundCloud's own.
fn page_url(doc: &Value) -> String {
    let url = norm::https_url(doc.get("permalink_url").and_then(Value::as_str));
    if url == "https://soundcloud.com" || url.starts_with("https://soundcloud.com/") {
        url
    } else {
        String::new()
    }
}

fn image(doc: &Value, key: &str) -> String {
    sc::image(&norm::https_url(doc.get(key).and_then(Value::as_str)))
}

fn is_private(doc: &Value) -> bool {
    sc::is_private(
        doc.get("public").and_then(Value::as_bool),
        doc.get("sharing").and_then(Value::as_str),
    )
}

fn channel_id(doc: &Value, user: &Value) -> String {
    let channel = id(user, "id");
    if channel.is_empty() {
        id(doc, "user_id")
    } else {
        channel
    }
}

/// `parseTrack` in soundcloud.js, as an item card.
fn track_card(doc: &Value) -> Option<ExternalCard> {
    let track_id = id(doc, "id");
    let url = page_url(doc);
    if text(doc, "kind") != "track" || track_id.is_empty() || url.is_empty() || is_private(doc) {
        return None;
    }
    let user = doc.get("user").cloned().unwrap_or(Value::Null);
    let author = text(&user, "username");
    let avatar = image(&user, "avatar_url");
    let artwork = image(doc, "artwork_url");
    let title = text(doc, "title");
    Some(ExternalCard::Item(ExternalItem {
        platform: "soundcloud".to_owned(),
        id: track_id,
        url,
        title: if title.is_empty() {
            author.clone()
        } else {
            title
        },
        author,
        channel_id: channel_id(doc, &user),
        thumbnail: if artwork.is_empty() { avatar } else { artwork },
        published: ["display_date", "created_at"]
            .iter()
            .find_map(|key| norm::date_timestamp(doc.get(key).and_then(Value::as_str))),
        duration: norm::count(doc.get("duration").and_then(Value::as_f64))
            .map(|ms| (ms / 1000.0).round() as i64),
        view_count: count(doc, "playback_count"),
        ..ExternalItem::default()
    }))
}

/// `parseUser` in soundcloud.js, as a channel card.
fn user_card(doc: &Value) -> Option<ExternalCard> {
    let user_id = id(doc, "id");
    let url = page_url(doc);
    if text(doc, "kind") != "user" || user_id.is_empty() || url.is_empty() {
        return None;
    }
    let name = text(doc, "username");
    let name = if name.is_empty() {
        text(doc, "permalink")
    } else {
        name
    };
    Some(ExternalCard::Channel(ExternalChannel {
        platform: "soundcloud".to_owned(),
        id: user_id.clone(),
        name: if name.is_empty() { user_id } else { name },
        url,
        avatar: image(doc, "avatar_url"),
        description: text(doc, "description"),
        follower_count: count(doc, "followers_count"),
    }))
}

/// `parsePlaylist` in soundcloud.js, as a playlist card.
fn playlist_card(doc: &Value) -> Option<ExternalCard> {
    let playlist_id = id(doc, "id");
    let url = page_url(doc);
    if text(doc, "kind") != "playlist"
        || playlist_id.is_empty()
        || url.is_empty()
        || is_private(doc)
    {
        return None;
    }
    let user = doc.get("user").cloned().unwrap_or(Value::Null);
    let avatar = image(&user, "avatar_url");
    let artwork = image(doc, "artwork_url");
    // Like SoundCloud, sets without artwork show the artwork of
    // their first track that has one.
    let thumbnail = if !artwork.is_empty() {
        artwork
    } else {
        let track_artwork = doc
            .get("tracks")
            .and_then(Value::as_array)
            .and_then(|tracks| {
                tracks
                    .iter()
                    .take(100)
                    .map(|track| image(track, "artwork_url"))
                    .find(|artwork| !artwork.is_empty())
            })
            .unwrap_or_default();
        if track_artwork.is_empty() {
            avatar
        } else {
            track_artwork
        }
    };
    let title = text(doc, "title");
    let title = if title.is_empty() {
        text(doc, "permalink")
    } else {
        title
    };
    Some(ExternalCard::Playlist(ExternalPlaylist {
        platform: "soundcloud".to_owned(),
        id: playlist_id.clone(),
        url,
        title: if title.is_empty() { playlist_id } else { title },
        author: text(&user, "username"),
        channel_id: channel_id(doc, &user),
        thumbnail,
        item_count: count(doc, "track_count"),
    }))
}

/// One collection entry as a card (`parseResult`).
fn entry_card(entry: &Value) -> Option<ExternalCard> {
    match text(entry, "kind").as_str() {
        "track" => track_card(entry),
        "user" => user_card(entry),
        "playlist" => playlist_card(entry),
        _ => None,
    }
}

/// The cards one collection entry stands for: a mixed
/// selection row expands to its `items.collection`, anything
/// else is itself. `system-playlist` rows expand to entries
/// `entry_card` drops, as the module note explains.
fn entry_cards(entry: &Value) -> Vec<ExternalCard> {
    if text(entry, "kind") == "selection" {
        if let Some(items) = entry
            .get("items")
            .and_then(|items| items.get("collection"))
            .and_then(Value::as_array)
        {
            return items.iter().take(200).filter_map(entry_card).collect();
        }
    }
    entry_card(entry).into_iter().collect()
}

/// One api-v2 list answer (`listPage`'s collection) as cards.
/// `pathname` is the plan's, so a `next_href` that leaves the
/// list ends paging instead of wandering; entries that cannot
/// name a public SoundCloud page drop out, as in the JS.
pub fn soundcloud_cards_page(doc: &Value, pathname: &str) -> SoundCloudCardsPage {
    let cards = doc
        .get("collection")
        .and_then(Value::as_array)
        .map(|collection| collection.iter().flat_map(entry_cards).take(200).collect())
        .unwrap_or_default();
    let continuation = doc
        .get("next_href")
        .and_then(Value::as_str)
        .filter(|next| is_valid_continuation(next, pathname))
        .map(strip_client_id);
    SoundCloudCardsPage {
        cards,
        continuation,
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn track() -> Value {
        json!({
            "kind": "track",
            "id": 123456789,
            "permalink_url": "https://soundcloud.com/artist-one/first-track",
            "title": " First Track ",
            "artwork_url": "https://i1.sndcdn.com/artworks-0001-large.jpg",
            "display_date": "2026-12-20T00:00:00Z",
            "duration": 213_499,
            "playback_count": 4200,
            "public": true,
            "sharing": "public",
            "user": {
                "id": 98765,
                "username": "Artist One",
                "avatar_url": "https://i1.sndcdn.com/avatars-0001-large.jpg"
            }
        })
    }

    #[test]
    fn trending_plan_is_anonymous_and_shell_filled() {
        let plan = soundcloud_trending_plan(None).unwrap();
        assert_eq!(
            plan.url,
            "https://api-v2.soundcloud.com/mixed-selections?limit=20&linked_partitioning=1"
        );
        assert_eq!(plan.pathname, "/mixed-selections");
        assert!(plan.needs_shell_client_id);
        assert!(!plan.url.contains("client_id"));
    }

    #[test]
    fn search_plans_match_soundcloud_js_paths() {
        for (search_type, path) in [
            ("tracks", "/search/tracks"),
            ("channels", "/search/users"),
            ("playlists", "/search/playlists"),
        ] {
            let plan = soundcloud_search_plan(" lofi beats ", search_type, None)
                .unwrap()
                .unwrap();
            assert_eq!(
                plan.url,
                format!(
                    "https://api-v2.soundcloud.com{path}?q=lofi%20beats\
                     &limit=20&linked_partitioning=1"
                )
            );
            assert_eq!(plan.pathname, path);
        }
        assert_eq!(soundcloud_search_plan("  ", "tracks", None), Ok(None));
        assert_eq!(
            soundcloud_search_plan(&"x".repeat(201), "tracks", None),
            Ok(None)
        );
        assert_eq!(
            soundcloud_search_plan("lofi", "albums", None),
            Err("SoundCloud can't search for albums".to_owned())
        );
    }

    #[test]
    fn continuation_must_stay_on_the_list_and_loses_its_client_id() {
        let next = "https://api-v2.soundcloud.com/search/tracks?q=lofi\
                    &client_id=secret-id&offset=20";
        let plan = soundcloud_search_plan("lofi", "tracks", Some(next))
            .unwrap()
            .unwrap();
        assert_eq!(
            plan.url,
            "https://api-v2.soundcloud.com/search/tracks?q=lofi&offset=20\
             &limit=20&linked_partitioning=1"
        );
        assert_eq!(
            soundcloud_trending_plan(Some("https://api-v2.soundcloud.com/search/tracks?q=x")),
            Err("Invalid SoundCloud continuation".to_owned())
        );
        assert_eq!(
            soundcloud_trending_plan(Some("https://evil.example/mixed-selections?offset=20")),
            Err("Invalid SoundCloud continuation".to_owned())
        );
        // A progress parameter without a value is the first page
        // again, not a continuation.
        for next in [
            "https://api-v2.soundcloud.com/mixed-selections?offset=",
            "https://api-v2.soundcloud.com/mixed-selections?offset",
        ] {
            assert_eq!(
                soundcloud_trending_plan(Some(next)),
                Err("Invalid SoundCloud continuation".to_owned()),
                "{next}"
            );
        }
    }

    #[test]
    fn trending_page_flattens_selection_rows_and_drops_unopenable_entries() {
        let mut private = track();
        private["id"] = json!(222);
        private["sharing"] = json!("private");
        // The live mixed-selections shape: selection rows whose
        // items.collection holds playlists, plus a "Trending by
        // genre" row of system-playlists with URN IDs and stub
        // tracks, which cannot become cards.
        let doc = json!({
            "collection": [
                {
                    "kind": "selection",
                    "id": "soundcloud:selections:curated",
                    "title": "Curated by SoundCloud",
                    "items": { "collection": [
                        {
                            "kind": "playlist",
                            "id": 555001,
                            "permalink_url": "https://soundcloud.com/curator-one/sets/dream-set",
                            "permalink": "dream-set",
                            "title": "Dream Set",
                            "artwork_url": "https://i1.sndcdn.com/artworks-0003-large.jpg",
                            "track_count": 42,
                            "public": true,
                            "sharing": "public",
                            "user": { "id": 777, "username": "Curator One" }
                        },
                        track(),
                        private
                    ]}
                },
                {
                    "kind": "selection",
                    "id": "soundcloud:selections:trending-by-genre",
                    "title": "Trending by genre",
                    "items": { "collection": [
                        {
                            "kind": "system-playlist",
                            "id": "soundcloud:system-playlists:trending-by-genre:trap",
                            "permalink_url":
                                "https://soundcloud.com/discover/sets/trending-by-genre:trap",
                            "title": "Trap",
                            "tracks": [{ "kind": "track", "id": 333 }]
                        }
                    ]}
                },
                { "kind": "selection", "id": "soundcloud:selections:empty" }
            ],
            "next_href": null
        });
        let page = soundcloud_cards_page(&doc, "/mixed-selections");
        assert_eq!(
            page.cards,
            vec![
                ExternalCard::Playlist(ExternalPlaylist {
                    platform: "soundcloud".to_owned(),
                    id: "555001".to_owned(),
                    url: "https://soundcloud.com/curator-one/sets/dream-set".to_owned(),
                    title: "Dream Set".to_owned(),
                    author: "Curator One".to_owned(),
                    channel_id: "777".to_owned(),
                    thumbnail: "https://i1.sndcdn.com/artworks-0003-t500x500.jpg".to_owned(),
                    item_count: Some(42),
                }),
                ExternalCard::Item(ExternalItem {
                    platform: "soundcloud".to_owned(),
                    id: "123456789".to_owned(),
                    url: "https://soundcloud.com/artist-one/first-track".to_owned(),
                    title: "First Track".to_owned(),
                    author: "Artist One".to_owned(),
                    channel_id: "98765".to_owned(),
                    thumbnail: "https://i1.sndcdn.com/artworks-0001-t500x500.jpg".to_owned(),
                    published: Some(1_797_724_800_000),
                    duration: Some(213),
                    view_count: Some(4200),
                    ..ExternalItem::default()
                }),
            ]
        );
        assert_eq!(page.continuation, None);
    }

    #[test]
    fn search_page_parses_users_and_playlists_like_the_js() {
        let doc = json!({
            "collection": [
                {
                    "kind": "user",
                    "id": 98765,
                    "permalink_url": "https://soundcloud.com/artist-one",
                    "permalink": "artist-one",
                    "username": "",
                    "avatar_url": "https://i1.sndcdn.com/avatars-0001-large.jpg",
                    "description": " Beats ",
                    "followers_count": 1500
                },
                {
                    "kind": "playlist",
                    "id": "555",
                    "permalink_url": "https://soundcloud.com/artist-one/sets/first-set",
                    "permalink": "first-set",
                    "title": "",
                    "artwork_url": null,
                    "track_count": 12,
                    "user_id": 98765,
                    "user": { "username": "Artist One" },
                    "tracks": [
                        { "artwork_url": null },
                        { "artwork_url": "https://i1.sndcdn.com/artworks-0002-large.jpg" }
                    ]
                },
                {
                    "kind": "track",
                    "id": 333,
                    "permalink_url": "https://evil.example/artist-one/first-track",
                    "title": "Foreign page",
                    "user": { "username": "Artist One" }
                }
            ],
            "next_href": "https://api-v2.soundcloud.com/search/users?q=artist&offset=20"
        });
        // A next page for another list ends paging.
        let page = soundcloud_cards_page(&doc, "/search/tracks");
        assert_eq!(page.continuation, None);
        assert_eq!(
            page.cards,
            vec![
                ExternalCard::Channel(ExternalChannel {
                    platform: "soundcloud".to_owned(),
                    id: "98765".to_owned(),
                    name: "artist-one".to_owned(),
                    url: "https://soundcloud.com/artist-one".to_owned(),
                    avatar: "https://i1.sndcdn.com/avatars-0001-t500x500.jpg".to_owned(),
                    description: "Beats".to_owned(),
                    follower_count: Some(1500),
                }),
                ExternalCard::Playlist(ExternalPlaylist {
                    platform: "soundcloud".to_owned(),
                    id: "555".to_owned(),
                    url: "https://soundcloud.com/artist-one/sets/first-set".to_owned(),
                    title: "first-set".to_owned(),
                    author: "Artist One".to_owned(),
                    channel_id: "98765".to_owned(),
                    thumbnail: "https://i1.sndcdn.com/artworks-0002-t500x500.jpg".to_owned(),
                    item_count: Some(12),
                }),
            ]
        );
    }

    #[test]
    fn parser_continuation_round_trips_through_both_planners() {
        // Trending: the parser strips every client ID spelling,
        // the planner re-applies the page size.
        let doc = json!({
            "collection": [],
            "next_href": "https://api-v2.soundcloud.com/mixed-selections\
                          ?offset=20&client_id=secret&Client_Id=secret2\
                          &client%5Fid=secret3&limit=100"
        });
        let page = soundcloud_cards_page(&doc, "/mixed-selections");
        assert_eq!(
            page.continuation.as_deref(),
            Some("https://api-v2.soundcloud.com/mixed-selections?offset=20&limit=100")
        );
        let plan = soundcloud_trending_plan(page.continuation.as_deref()).unwrap();
        assert_eq!(
            plan.url,
            "https://api-v2.soundcloud.com/mixed-selections?offset=20\
             &limit=20&linked_partitioning=1"
        );
        assert!(!plan.url.contains("secret"));

        // Search: same round trip on its own list.
        let doc = json!({
            "collection": [track()],
            "next_href": "https://api-v2.soundcloud.com/search/tracks\
                          ?q=lofi&offset=20&client_id=secret"
        });
        let page = soundcloud_cards_page(&doc, "/search/tracks");
        let plan = soundcloud_search_plan("lofi", "tracks", page.continuation.as_deref())
            .unwrap()
            .unwrap();
        assert_eq!(
            plan.url,
            "https://api-v2.soundcloud.com/search/tracks?q=lofi&offset=20\
             &limit=20&linked_partitioning=1"
        );
    }

    #[test]
    fn broken_or_foreign_next_href_ends_paging_and_plans_nothing() {
        // Last page and broken answers: no continuation at all.
        for doc in [
            json!({ "collection": [track()], "next_href": null }),
            json!({ "collection": [track()] }),
            json!({ "collection": [track()], "next_href": "" }),
            json!({ "collection": [track()], "next_href": 20 }),
            // Foreign list, host, scheme, and credentials.
            json!({ "collection": [], "next_href":
                "https://api-v2.soundcloud.com/search/users?q=x&offset=20" }),
            json!({ "collection": [], "next_href":
                "https://evil.example/search/tracks?q=x&offset=20" }),
            json!({ "collection": [], "next_href":
                "http://api-v2.soundcloud.com/search/tracks?q=x&offset=20" }),
            // A fragment would swallow the appended page size,
            // and raw spaces are not a server-issued address.
            json!({ "collection": [], "next_href":
                "https://api-v2.soundcloud.com/search/tracks?q=x&offset=20#frag" }),
            json!({ "collection": [], "next_href":
                "https://api-v2.soundcloud.com/search/tracks?q=x y&offset=20" }),
            // No progress parameter: planning this would fetch
            // the first page again and loop load-more.
            json!({ "collection": [], "next_href":
                "https://api-v2.soundcloud.com/search/tracks" }),
            json!({ "collection": [], "next_href":
                "https://api-v2.soundcloud.com/search/tracks?q=lofi&limit=20" }),
            // An offset of zero, however spelled, is the first
            // page again; a repeated progress parameter leaves
            // which page loads to the server's choice.
            json!({ "collection": [], "next_href":
                "https://api-v2.soundcloud.com/search/tracks?q=lofi&offset=0" }),
            json!({ "collection": [], "next_href":
                "https://api-v2.soundcloud.com/search/tracks?q=lofi&offset=%30%30" }),
            json!({ "collection": [], "next_href":
                "https://api-v2.soundcloud.com/search/tracks?q=lofi&offset=abc" }),
            json!({ "collection": [], "next_href":
                "https://api-v2.soundcloud.com/search/tracks?q=lofi&offset=20&Offset=0" }),
            json!({ "collection": [], "next_href":
                "https://api-v2.soundcloud.com/search/tracks?q=lofi&offset=20&offset=20" }),
        ] {
            assert_eq!(
                soundcloud_cards_page(&doc, "/search/tracks").continuation,
                None,
                "{doc}"
            );
        }
        // The planner rejects the same shapes handed to it
        // directly, including an empty continuation.
        for next in [
            "",
            "https://api-v2.soundcloud.com/mixed-selections?offset=20#client_id=secret",
            "https://api-v2.soundcloud.com/mixed-selections?offset=2 0",
            "https://api-v2.soundcloud.com/mixed-selections",
            "https://api-v2.soundcloud.com/search/tracks?q=lofi&offset=20",
            "https://api-v2.soundcloud.com/mixed-selections?offset=0",
        ] {
            assert_eq!(
                soundcloud_trending_plan(Some(next)),
                Err("Invalid SoundCloud continuation".to_owned()),
                "{next}"
            );
        }
        // Over the shell's address cap a continuation can
        // never be planned, however valid its progress is.
        let long = format!(
            "https://api-v2.soundcloud.com/mixed-selections?offset=20&pad={}",
            "x".repeat(8192)
        );
        assert!(soundcloud_trending_plan(Some(&long)).is_err());
    }

    #[test]
    fn empty_page_still_offers_its_continuation() {
        // SoundCloud pages can be empty in the middle of a list
        // (private entries filtered out); the continuation, not
        // the card count, says whether more pages exist.
        let doc = json!({
            "collection": [],
            "next_href": "https://api-v2.soundcloud.com/search/tracks?q=lofi&offset=20"
        });
        let page = soundcloud_cards_page(&doc, "/search/tracks");
        assert!(page.cards.is_empty());
        assert_eq!(
            page.continuation.as_deref(),
            Some("https://api-v2.soundcloud.com/search/tracks?q=lofi&offset=20")
        );
    }

    #[test]
    fn empty_and_malformed_answers_are_empty_pages() {
        assert_eq!(
            soundcloud_cards_page(&json!({ "collection": [] }), "/mixed-selections"),
            SoundCloudCardsPage::default()
        );
        assert_eq!(
            soundcloud_cards_page(&Value::Null, "/mixed-selections"),
            SoundCloudCardsPage::default()
        );
    }
}

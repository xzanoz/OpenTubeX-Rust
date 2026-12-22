//! Port of `src/platforms/dailymotion.js`: Dailymotion through its
//! public REST API. Users are the channels, identified by their xid,
//! which stays the same when they change their username; their pages
//! have the username, which the API also takes.
//!
//! Caller boundary: fetching, JSON parsing, and abort signals stay with
//! the caller. It hands this module the response fields as typed inputs
//! (`None` for a missing or wrongly typed value, as the platform
//! normalization helpers in `platform_normalize` read them) and performs
//! the requests this module plans. `Date.now()` is a parameter.

pub const PLATFORM: &str = "dailymotion";
pub const API_URL: &str = "https://api.dailymotion.com";
pub const WEB_URL: &str = "https://www.dailymotion.com";
pub const WEB_HOSTS: [&str; 2] = ["dailymotion.com", "www.dailymotion.com"];
pub const PAGE_SIZE: u32 = 20;
pub const SEARCH_TYPES: [&str; 2] = ["videos", "channels"];

pub const USER_FIELDS: &str =
    "id,username,screenname,url,avatar_360_url,cover_url,description,followers_total,status";
pub const OWNER_FIELDS: &str = "owner,owner.screenname,owner.username,owner.avatar_80_url";
pub const VIDEO_FIELDS: &str = "id,title,owner,owner.screenname,owner.username,owner.avatar_80_url,thumbnail_360_url,created_time,start_time,duration,views_total,mode,onair,private,published";
pub const PLAYLIST_FIELDS: &str =
    "id,name,owner,owner.screenname,owner.username,owner.avatar_80_url,thumbnail_360_url,videos_total,private";

/// First path segments of Dailymotion pages that aren't users.
const RESERVED_PATHS: [&str; 17] = [
    "account",
    "crawler",
    "embed",
    "explore",
    "following",
    "hashtag",
    "library",
    "player",
    "playlist",
    "search",
    "settings",
    "signin",
    "signup",
    "swf",
    "tag",
    "upload",
    "video",
];

/// Pages below a user's page that still show the user.
const USER_SUBPAGES: [&str; 2] = ["videos", "playlists"];

/// The IDs of users, videos and playlists: `x` and 1 to 19 word
/// characters, any case.
pub fn is_xid(value: Option<&str>) -> bool {
    let Some(value) = value else { return false };
    let mut chars = value.chars();
    matches!(chars.next(), Some('x' | 'X'))
        && (1..=19).contains(&chars.clone().count())
        && chars.all(|c| c.is_ascii_alphanumeric())
}

/// Usernames, without dot-only ones that would climb API paths, and
/// without the reserved first path segments.
pub fn is_username(value: Option<&str>) -> bool {
    let Some(value) = value else { return false };
    !value.is_empty()
        && value.chars().count() <= 100
        && !value.chars().all(|c| c == '.')
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-'))
        && !RESERVED_PATHS.contains(&value.to_lowercase().as_str())
}

/// A list continuation: the number of the next page, 1 to 99999 without
/// a leading zero.
pub fn is_page(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 5
        && !value.starts_with('0')
        && value.bytes().all(|b| b.is_ascii_digit())
}

fn text(value: Option<&str>) -> String {
    value.map_or_else(String::new, |v| v.trim().to_string())
}

fn count(value: Option<f64>) -> Option<f64> {
    value.filter(|v| v.is_finite() && *v >= 0.0)
}

fn unix_timestamp(value: Option<f64>) -> Option<f64> {
    value
        .filter(|v| v.is_finite() && *v > 0.0)
        .map(|v| v * 1000.0)
}

/// Images and pages that platforms link to. Credentials in them would
/// reach other sites, so such addresses are left out like other invalid
/// ones. Returns the normalized address, or empty.
fn https_url(value: Option<&str>) -> String {
    let Some(value) = value else {
        return String::new();
    };
    let Some((scheme, rest)) = value.split_once("://") else {
        return String::new();
    };
    if !scheme.eq_ignore_ascii_case("https") {
        return String::new();
    }
    let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (authority, tail) = rest.split_at(authority_end);
    if authority.is_empty() || authority.contains('@') {
        return String::new();
    }
    let (host, port) = match authority.rsplit_once(':') {
        Some((host, port)) if !port.is_empty() && port.bytes().all(|b| b.is_ascii_digit()) => {
            (host, port.parse::<u16>().ok())
        }
        _ => (authority, None),
    };
    if host.is_empty()
        || !host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '.'))
        || (authority.contains(':') && port.is_none() && !authority.ends_with(':'))
    {
        return String::new();
    }
    let port = port.filter(|port| *port != 443);
    let path = if tail.is_empty() { "/" } else { tail };
    format!(
        "https://{}{}{}",
        host.to_lowercase(),
        port.map_or_else(String::new, |port| format!(":{port}")),
        path.replace(' ', "%20")
    )
}

/// Descriptions are HTML with line breaks. Text that only looks like an
/// entity, such as a lone `&`, stays as it is.
pub fn html_text(value: Option<&str>) -> String {
    let mut content = replace_br(&text(value));
    // Removing a tag can join the parts of another, as with
    // `<scr<script>ipt>`, so removal repeats until none is left.
    loop {
        let next = remove_tags(&content);
        if next == content {
            break;
        }
        content = next;
    }
    decode_entities(&content).trim().to_string()
}

fn replace_br(value: &str) -> String {
    let lower = value.to_lowercase();
    let mut out = String::with_capacity(value.len());
    let mut rest = value;
    let mut rest_lower = lower.as_str();
    while let Some(at) = rest_lower.find("<br") {
        let after = &rest[at + 3..];
        let trimmed = after.trim_start();
        let tag_len = if let Some(tag) = trimmed.strip_prefix("/>") {
            Some(rest.len() - tag.len() - at)
        } else {
            trimmed
                .strip_prefix('>')
                .map(|tag| rest.len() - tag.len() - at)
        };
        match tag_len {
            Some(tag_len) => {
                out.push_str(&rest[..at]);
                out.push('\n');
                rest = &rest[at + tag_len..];
                rest_lower = &rest_lower[at + tag_len..];
            }
            None => {
                out.push_str(&rest[..at + 3]);
                rest = &rest[at + 3..];
                rest_lower = &rest_lower[at + 3..];
            }
        }
    }
    out.push_str(rest);
    out
}

fn remove_tags(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut rest = value;
    while let Some(at) = rest.find('<') {
        out.push_str(&rest[..at]);
        match rest[at..].find('>') {
            Some(end) => rest = &rest[at + end + 1..],
            None => {
                out.push_str(&rest[at..]);
                return out;
            }
        }
    }
    out.push_str(rest);
    out
}

fn decode_entities(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut rest = value;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        let entity = &rest[at..];
        match decode_entity(entity) {
            Some((decoded, len)) => {
                out.push_str(&decoded);
                rest = &entity[len..];
            }
            None => {
                out.push('&');
                rest = &entity[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

fn decode_entity(entity: &str) -> Option<(String, usize)> {
    let semi = entity.find(';')?;
    let body = &entity[1..semi];
    let whole = || entity[..=semi].to_string();
    if let Some(hex) = body.strip_prefix("#x").or_else(|| body.strip_prefix("#X")) {
        if hex.is_empty() || hex.len() > 6 || !hex.chars().all(|c| c.is_ascii_hexdigit()) {
            return None;
        }
        let code = u32::from_str_radix(hex, 16).ok()?;
        return Some((
            char::from_u32(code)
                .filter(|_| code > 0)
                .map_or_else(whole, |c| c.to_string()),
            semi + 1,
        ));
    }
    if let Some(decimal) = body.strip_prefix('#') {
        if decimal.is_empty() || decimal.len() > 7 || !decimal.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let code: u32 = decimal.parse().ok()?;
        return Some((
            char::from_u32(code)
                .filter(|_| code > 0)
                .map_or_else(whole, |c| c.to_string()),
            semi + 1,
        ));
    }
    if !(2..=6).contains(&body.len()) || !body.chars().all(|c| c.is_ascii_alphabetic()) {
        return None;
    }
    let named = match body {
        "amp" => "&",
        "lt" => "<",
        "gt" => ">",
        "quot" => "\"",
        "apos" => "'",
        "nbsp" => "\u{a0}",
        _ => return Some((whole(), semi + 1)),
    };
    Some((named.to_string(), semi + 1))
}

fn encode_uri_component(value: &str) -> String {
    let mut out = String::new();
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&byte) {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Channel {
    pub platform: &'static str,
    pub id: String,
    pub name: String,
    pub url: String,
    pub avatar: Option<String>,
    pub banner: Option<String>,
    pub description: Option<String>,
    pub follower_count: Option<f64>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Item {
    pub platform: &'static str,
    pub id: String,
    pub url: String,
    pub title: String,
    pub author: String,
    pub channel_id: String,
    pub author_avatar: Option<String>,
    pub thumbnail: String,
    pub published: Option<f64>,
    pub duration: Option<f64>,
    pub view_count: Option<f64>,
    pub is_live: bool,
    pub is_upcoming: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Playlist {
    pub platform: &'static str,
    pub id: String,
    pub url: String,
    pub title: String,
    pub author: String,
    pub channel_id: String,
    pub author_avatar: Option<String>,
    pub thumbnail: String,
    pub item_count: Option<f64>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum PlatformResult {
    Item(Item),
    Playlist(Playlist),
    Channel(Channel),
}

/// A user in an API response. `status` is `None` when the field is
/// absent; any present value other than `"active"` rejects the user,
/// so the caller maps a present non-string to some other string.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UserData<'a> {
    pub id: Option<&'a str>,
    pub username: Option<&'a str>,
    pub screenname: Option<&'a str>,
    pub avatar_360_url: Option<&'a str>,
    pub cover_url: Option<&'a str>,
    pub description: Option<&'a str>,
    pub followers_total: Option<f64>,
    pub status: Option<&'a str>,
}

pub fn parse_user(data: Option<&UserData>) -> Option<Channel> {
    let data = data?;
    if !is_xid(data.id) || data.status.is_some_and(|status| status != "active") {
        return None;
    }
    let id = data.id.unwrap();
    let username = if is_username(data.username) {
        data.username.unwrap()
    } else {
        ""
    };
    let name = {
        let screenname = text(data.screenname);
        if !screenname.is_empty() {
            screenname
        } else if !username.is_empty() {
            username.to_string()
        } else {
            id.to_string()
        }
    };
    let avatar = https_url(data.avatar_360_url);
    let banner = https_url(data.cover_url);
    let description = html_text(data.description);
    Some(Channel {
        platform: PLATFORM,
        id: id.to_string(),
        name,
        url: format!(
            "{WEB_URL}/{}",
            encode_uri_component(if username.is_empty() { id } else { username })
        ),
        avatar: (!avatar.is_empty()).then_some(avatar),
        banner: (!banner.is_empty()).then_some(banner),
        description: (!description.is_empty()).then_some(description),
        follower_count: count(data.followers_total),
    })
}

/// The owner fields of a video or playlist.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct OwnerData<'a> {
    pub owner: Option<&'a str>,
    pub screenname: Option<&'a str>,
    pub username: Option<&'a str>,
    pub avatar_80_url: Option<&'a str>,
}

fn owner(data: &OwnerData) -> (String, String, String) {
    let author = {
        let screenname = text(data.screenname);
        if screenname.is_empty() {
            text(data.username)
        } else {
            screenname
        }
    };
    (
        author,
        if is_xid(data.owner) {
            data.owner.unwrap().to_string()
        } else {
            String::new()
        },
        https_url(data.avatar_80_url),
    )
}

/// A video in an API response. `private` and `published` are the raw
/// booleans: only `Some(true)` is private, only `Some(false)` is
/// unpublished, as in the original's strict comparisons.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct VideoData<'a> {
    pub id: Option<&'a str>,
    pub title: Option<&'a str>,
    pub owner: OwnerData<'a>,
    pub thumbnail_360_url: Option<&'a str>,
    pub created_time: Option<f64>,
    pub start_time: Option<f64>,
    pub duration: Option<f64>,
    pub views_total: Option<f64>,
    pub mode: Option<&'a str>,
    pub onair: Option<bool>,
    pub private: Option<bool>,
    pub published: Option<bool>,
}

pub fn parse_video(video: Option<&VideoData>, now_ms: f64) -> Option<Item> {
    let video = video?;
    if !is_xid(video.id) || video.private == Some(true) || video.published == Some(false) {
        return None;
    }
    let id = video.id.unwrap();
    let (author, channel_id, author_avatar) = owner(&video.owner);
    let is_live_mode = video.mode == Some("live");
    let start = unix_timestamp(video.start_time);
    let title = {
        let title = text(video.title);
        if title.is_empty() {
            author.clone()
        } else {
            title
        }
    };
    let mut item = Item {
        platform: PLATFORM,
        id: id.to_string(),
        url: format!("{WEB_URL}/video/{id}"),
        title,
        author,
        channel_id,
        author_avatar: (!author_avatar.is_empty()).then_some(author_avatar),
        thumbnail: https_url(video.thumbnail_360_url),
        published: unix_timestamp(video.created_time),
        duration: None,
        view_count: count(video.views_total),
        is_live: false,
        is_upcoming: false,
    };
    if is_live_mode && video.onair == Some(true) {
        item.is_live = true;
    } else if is_live_mode && start.is_some_and(|start| start > now_ms) {
        item.is_upcoming = true;
        item.published = start;
    } else if !is_live_mode {
        item.duration = count(video.duration);
    }
    Some(item)
}

/// A playlist in an API response.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PlaylistData<'a> {
    pub id: Option<&'a str>,
    pub name: Option<&'a str>,
    pub owner: OwnerData<'a>,
    pub thumbnail_360_url: Option<&'a str>,
    pub videos_total: Option<f64>,
    pub private: Option<bool>,
}

pub fn parse_playlist(data: Option<&PlaylistData>) -> Option<Playlist> {
    let data = data?;
    if !is_xid(data.id) || data.private == Some(true) {
        return None;
    }
    let id = data.id.unwrap();
    let (author, channel_id, author_avatar) = owner(&data.owner);
    Some(Playlist {
        platform: PLATFORM,
        id: id.to_string(),
        url: format!("{WEB_URL}/playlist/{id}"),
        title: text(data.name),
        author,
        channel_id,
        author_avatar: (!author_avatar.is_empty()).then_some(author_avatar),
        thumbnail: https_url(data.thumbnail_360_url),
        item_count: count(data.videos_total),
    })
}

pub fn video_result(video: Option<&VideoData>, now_ms: f64) -> Option<PlatformResult> {
    parse_video(video, now_ms).map(PlatformResult::Item)
}

pub fn playlist_result(data: Option<&PlaylistData>) -> Option<PlatformResult> {
    parse_playlist(data).map(PlatformResult::Playlist)
}

pub fn user_result(data: Option<&UserData>) -> Option<PlatformResult> {
    parse_user(data).map(PlatformResult::Channel)
}

/// One API request for the caller to perform.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ApiRequest {
    pub path: String,
    pub params: Vec<(String, String)>,
}

impl ApiRequest {
    /// The full URL, with parameters in the order the original sets
    /// them.
    pub fn url(&self) -> String {
        let query: Vec<String> = self
            .params
            .iter()
            .map(|(key, value)| {
                format!(
                    "{}={}",
                    encode_form_component(key),
                    encode_form_component(value)
                )
            })
            .collect();
        if query.is_empty() {
            format!("{API_URL}{}", self.path)
        } else {
            format!("{API_URL}{}?{}", self.path, query.join("&"))
        }
    }
}

/// `URLSearchParams` serialization.
fn encode_form_component(value: &str) -> String {
    let mut out = String::new();
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'*' | b'-' | b'.' | b'_' => {
                out.push(byte as char)
            }
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

fn request(path: String, params: &[(&str, &str)]) -> ApiRequest {
    ApiRequest {
        path,
        params: params
            .iter()
            .map(|(key, value)| (key.to_string(), value.to_string()))
            .collect(),
    }
}

/// The page a list continuation asks for, or `None` for an invalid
/// continuation, which answers an empty page without a request.
/// Continuations are the number of the next page.
pub fn list_page_number(continuation: Option<&str>) -> Option<u32> {
    match continuation {
        None => Some(1),
        Some(continuation) if is_page(continuation) => continuation.parse().ok(),
        Some(_) => None,
    }
}

/// The continuation after a list page: the next page number when the
/// page had entries and the API says there are more.
pub fn next_continuation(entries: usize, has_more: bool, page: u32) -> Option<String> {
    (entries > 0 && has_more).then(|| (page + 1).to_string())
}

fn list_request(
    path: String,
    params: &[(&str, &str)],
    continuation: Option<&str>,
) -> Option<ApiRequest> {
    let page = list_page_number(continuation)?;
    let mut params: Vec<(&str, &str)> = params.to_vec();
    let limit = PAGE_SIZE.to_string();
    let page = page.to_string();
    params.push(("limit", &limit));
    params.push(("page", &page));
    Some(request(path, &params))
}

/// A channel tab page. The API takes usernames as well as xids, so the
/// id only has to be a username shape; other tabs answer empty.
pub fn user_page_request(id: &str, tab: &str, continuation: Option<&str>) -> Option<ApiRequest> {
    if !is_username(Some(id)) {
        return None;
    }
    let base = format!("/user/{}", encode_uri_component(id));
    match tab {
        "videos" => list_request(
            format!("{base}/videos"),
            &[("fields", VIDEO_FIELDS), ("sort", "recent")],
            continuation,
        ),
        "playlists" => list_request(
            format!("{base}/playlists"),
            &[("fields", PLAYLIST_FIELDS)],
            continuation,
        ),
        _ => None,
    }
}

/// The channel request, or `None` when the id cannot be a username and
/// no request is made.
pub fn channel_request(id: &str) -> Option<ApiRequest> {
    is_username(Some(id)).then(|| {
        request(
            format!("/user/{}", encode_uri_component(id)),
            &[("fields", USER_FIELDS)],
        )
    })
}

/// Whether a channel and its first page can load together, as the API
/// takes usernames as well as xids.
pub fn can_load_channel_with_page(id: &str) -> bool {
    is_username(Some(id))
}

/// The two requests behind the latest items: lives on air, and the
/// newest uploads. A live that started before the newest uploads isn't
/// on their first page.
pub fn latest_items_requests(id: &str) -> Option<(ApiRequest, ApiRequest)> {
    if !is_username(Some(id)) {
        return None;
    }
    let lives = list_request(
        format!("/user/{}/videos", encode_uri_component(id)),
        &[("fields", VIDEO_FIELDS), ("flags", "live_onair")],
        None,
    )?;
    let uploads = user_page_request(id, "videos", None)?;
    Some((lives, uploads))
}

/// Merges the lives and uploads of the latest items: a live that ended
/// between both requests is listed by the uploads as it is now (the
/// later copy wins, at the first copy's place), and lives on air stay
/// first when only the uploads loaded.
pub fn merge_latest_items(lives: Vec<Item>, uploads: Vec<Item>) -> Vec<Item> {
    let mut items: Vec<Item> = Vec::new();
    for item in lives.into_iter().chain(uploads) {
        if let Some(existing) = items.iter_mut().find(|existing| existing.id == item.id) {
            *existing = item;
        } else {
            items.push(item);
        }
    }
    items.sort_by_key(|item| !item.is_live);
    items
}

/// A search request. Searching playlists needs an account, and longer
/// terms are rejected; both answer an empty page without a request.
/// The length limit counts UTF-16 code units, as JS string length does.
pub fn search_request(
    query: Option<&str>,
    type_: &str,
    continuation: Option<&str>,
) -> Option<ApiRequest> {
    let terms = query.map_or("", str::trim);
    if terms.is_empty() || terms.encode_utf16().count() > 150 {
        return None;
    }
    match type_ {
        "videos" => list_request(
            "/videos".to_string(),
            &[("search", terms), ("fields", VIDEO_FIELDS)],
            continuation,
        ),
        "channels" => list_request(
            "/users".to_string(),
            &[("search", terms), ("fields", USER_FIELDS)],
            continuation,
        ),
        _ => None,
    }
}

/// A playlist and a page of its videos. The page request is `None` for
/// an invalid continuation, which answers an empty page; an unknown
/// playlist also empties the page, which the caller applies.
pub fn playlist_requests(
    id: &str,
    continuation: Option<&str>,
) -> Option<(ApiRequest, Option<ApiRequest>)> {
    if !is_xid(Some(id)) {
        return None;
    }
    let path = format!("/playlist/{}", encode_uri_component(id));
    let page = list_request(
        format!("{path}/videos"),
        &[("fields", VIDEO_FIELDS)],
        continuation,
    );
    Some((request(path, &[("fields", PLAYLIST_FIELDS)]), page))
}

/// User pages, also older ones below `/user/`. Reads the username from
/// a Dailymotion page address, with or without a scheme; other hosts,
/// ports, credentials, and pages answer `None`.
pub fn parse_channel_url(input: &str) -> Option<String> {
    let segments = dailymotion_path(input)?;
    let segments: &[String] = if segments.first().is_some_and(|first| first == "user") {
        &segments[1..]
    } else {
        &segments
    };
    if segments.is_empty() || segments.len() > 2 {
        return None;
    }
    let username = &segments[0];
    let subpage_ok = segments
        .get(1)
        .is_none_or(|subpage| USER_SUBPAGES.contains(&subpage.to_lowercase().as_str()));
    (is_username(Some(username)) && subpage_ok).then(|| username.clone())
}

/// The decoded path segments of a Dailymotion page.
fn dailymotion_path(input: &str) -> Option<Vec<String>> {
    let value = input.trim();
    let has_scheme = value.split_once("://").is_some_and(|(scheme, _)| {
        scheme
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic())
            && scheme
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c))
    });
    let candidate = if has_scheme {
        value.to_string()
    } else {
        format!("https://{value}")
    };
    let (scheme, rest) = candidate.split_once("://")?;
    if !scheme.eq_ignore_ascii_case("https") && !scheme.eq_ignore_ascii_case("http") {
        return None;
    }
    let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (authority, tail) = rest.split_at(authority_end);
    if authority.is_empty() || authority.contains('@') || authority.contains(':') {
        return None;
    }
    if !WEB_HOSTS.contains(&authority.to_lowercase().as_str()) {
        return None;
    }
    let pathname = tail.split(['?', '#']).next().unwrap_or("");
    // The URL parser resolves dot segments before the path is read.
    let mut raw_segments: Vec<&str> = Vec::new();
    for segment in pathname.split('/').filter(|segment| !segment.is_empty()) {
        match segment.to_lowercase().as_str() {
            "." | "%2e" => {}
            ".." | ".%2e" | "%2e." | "%2e%2e" => {
                raw_segments.pop();
            }
            _ => raw_segments.push(segment),
        }
    }
    raw_segments
        .iter()
        .map(|segment| decode_uri_component(segment))
        .collect()
}

fn decode_uri_component(value: &str) -> Option<String> {
    let mut bytes = Vec::with_capacity(value.len());
    let mut chars = value.bytes();
    while let Some(byte) = chars.next() {
        if byte == b'%' {
            let high = chars.next()?;
            let low = chars.next()?;
            let hex = [high, low];
            bytes.push(u8::from_str_radix(std::str::from_utf8(&hex).ok()?, 16).ok()?);
        } else {
            bytes.push(byte);
        }
    }
    String::from_utf8(bytes).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn user() -> UserData<'static> {
        UserData {
            id: Some("xuser1"),
            username: Some("example-user"),
            screenname: Some("Example User"),
            avatar_360_url: Some("https://images.example.test/avatar.jpg"),
            cover_url: Some("https://images.example.test/cover.jpg"),
            description: Some("First line<br /><br />Tom &amp; Jerry &#38; <b>friends</b>"),
            followers_total: Some(42.0),
            status: Some("active"),
        }
    }

    fn video(index: u32) -> VideoData<'static> {
        VideoData {
            id: Some(match index {
                1 => "xvideo1",
                2 => "xvideo2",
                3 => "xvideo3",
                8 => "xvideo8",
                _ => "xvideo9",
            }),
            title: Some(" Video "),
            owner: OwnerData {
                owner: Some("xuser1"),
                screenname: Some("Example User"),
                username: Some("example-user"),
                avatar_80_url: Some("https://images.example.test/avatar-80.jpg"),
            },
            thumbnail_360_url: Some("https://images.example.test/thumb.jpg"),
            created_time: Some(1_700_000_000.0 + index as f64),
            start_time: None,
            duration: Some(60.0 + index as f64),
            views_total: Some(10.0 * index as f64),
            mode: Some("vod"),
            onair: Some(false),
            private: Some(false),
            published: Some(true),
        }
    }

    #[test]
    fn reads_usernames_from_user_pages_only() {
        assert_eq!(
            parse_channel_url("https://www.dailymotion.com/example-user").as_deref(),
            Some("example-user")
        );
        assert_eq!(
            parse_channel_url("dailymotion.com/example-user/videos").as_deref(),
            Some("example-user")
        );
        assert_eq!(
            parse_channel_url("https://www.dailymotion.com/user/example-user").as_deref(),
            Some("example-user")
        );
        assert_eq!(
            parse_channel_url("https://www.dailymotion.com/video/xvideo1"),
            None
        );
        assert_eq!(
            parse_channel_url("https://www.dailymotion.com/playlist/xlist1"),
            None
        );
        assert_eq!(
            parse_channel_url("https://www.dailymotion.com/example-user/other"),
            None
        );
        assert_eq!(parse_channel_url("https://www.dailymotion.com/.."), None);
        assert_eq!(parse_channel_url("https://www.dailymotion.com/a%2Fb"), None);
        assert_eq!(
            parse_channel_url("https://www.dailymotion.com.example.test/example-user"),
            None
        );
        assert_eq!(
            parse_channel_url("https://user@www.dailymotion.com/example-user"),
            None
        );
    }

    #[test]
    fn loads_users_by_username_with_their_xid() {
        let channel = parse_user(Some(&user())).unwrap();
        assert_eq!(channel.platform, "dailymotion");
        assert_eq!(channel.id, "xuser1");
        assert_eq!(channel.name, "Example User");
        assert_eq!(channel.url, "https://www.dailymotion.com/example-user");
        assert_eq!(
            channel.avatar.as_deref(),
            Some("https://images.example.test/avatar.jpg")
        );
        assert_eq!(
            channel.description.as_deref(),
            Some("First line\n\nTom & Jerry & friends")
        );
        assert_eq!(channel.follower_count, Some(42.0));

        let mut deleted = user();
        deleted.status = Some("deleted");
        assert!(parse_user(Some(&deleted)).is_none());
        assert!(parse_user(None).is_none());
        let request = channel_request("example-user").unwrap();
        assert_eq!(request.path, "/user/example-user");
        assert!(channel_request("..").is_none());
        assert!(channel_request("video").is_none());
    }

    #[test]
    fn lists_uploads_with_lives_and_without_private_videos() {
        let now = 1_700_000_100_000.0;
        let item = parse_video(Some(&video(3)), now).unwrap();
        assert_eq!(item.id, "xvideo3");
        assert_eq!(item.title, "Video");
        assert_eq!(item.published, Some(1_700_000_003_000.0));
        assert_eq!(item.duration, Some(63.0));
        assert_eq!(item.view_count, Some(30.0));

        let mut private = video(2);
        private.private = Some(true);
        assert!(parse_video(Some(&private), now).is_none());

        let mut upcoming = video(1);
        upcoming.mode = Some("live");
        upcoming.start_time = Some(4_000_000_000.0);
        upcoming.duration = Some(0.0);
        let upcoming = parse_video(Some(&upcoming), now).unwrap();
        assert!(upcoming.is_upcoming);
        assert_eq!(upcoming.published, Some(4_000_000_000_000.0));
        assert_eq!(upcoming.duration, None);

        let page = user_page_request("xuser1", "videos", None).unwrap();
        assert_eq!(page.path, "/user/xuser1/videos");
        assert!(page
            .params
            .contains(&("sort".to_string(), "recent".to_string())));
        assert_eq!(next_continuation(3, true, 1).as_deref(), Some("2"));
        assert_eq!(next_continuation(0, true, 1), None);
        assert_eq!(list_page_number(Some("2")), Some(2));
        assert_eq!(list_page_number(Some("0")), None);
    }

    #[test]
    fn latest_items_keep_lives_first_and_the_newest_copy() {
        let now = 1_700_000_100_000.0;
        let mut live = video(9);
        live.mode = Some("live");
        live.onair = Some(true);
        let lives = vec![parse_video(Some(&live), now).unwrap()];
        let uploads = vec![
            parse_video(Some(&video(3)), now).unwrap(),
            parse_video(Some(&video(9)), now).unwrap(),
        ];
        let latest = merge_latest_items(lives, uploads);
        assert_eq!(
            latest
                .iter()
                .map(|item| item.id.as_str())
                .collect::<Vec<_>>(),
            ["xvideo9", "xvideo3"]
        );
        // The stream ended between both requests: the uploads copy wins.
        assert!(!latest[0].is_live);

        let (lives_request, _) = latest_items_requests("xuser1").unwrap();
        assert!(lives_request
            .params
            .contains(&("flags".to_string(), "live_onair".to_string())));
        assert!(latest_items_requests("..").is_none());
    }

    #[test]
    fn searches_videos_and_users_page_by_page_but_not_playlists() {
        let videos = search_request(Some(" news "), "videos", None).unwrap();
        assert_eq!(videos.path, "/videos");
        assert!(videos
            .params
            .contains(&("search".to_string(), "news".to_string())));
        let page_two = search_request(Some("news"), "videos", Some("2")).unwrap();
        assert!(page_two
            .params
            .contains(&("page".to_string(), "2".to_string())));
        assert_eq!(
            search_request(Some("news"), "channels", None).unwrap().path,
            "/users"
        );
        assert!(search_request(Some("news"), "playlists", None).is_none());
        assert!(search_request(Some("news"), "videos", Some("0")).is_none());
        assert!(search_request(Some(&"n".repeat(151)), "videos", None).is_none());
        assert!(search_request(Some("  "), "videos", None).is_none());
    }

    #[test]
    fn loads_a_playlist_with_a_page_of_its_videos() {
        let data = PlaylistData {
            id: Some("xlist1"),
            name: Some("Example Playlist"),
            owner: OwnerData {
                owner: Some("xuser1"),
                screenname: Some("Example User"),
                username: None,
                avatar_80_url: None,
            },
            thumbnail_360_url: Some("https://images.example.test/list.jpg"),
            videos_total: Some(2.0),
            private: Some(false),
        };
        let playlist = parse_playlist(Some(&data)).unwrap();
        assert_eq!(playlist.title, "Example Playlist");
        assert_eq!(playlist.item_count, Some(2.0));
        let (request, page) = playlist_requests("xlist1", None).unwrap();
        assert_eq!(request.path, "/playlist/xlist1");
        assert_eq!(page.unwrap().path, "/playlist/xlist1/videos");
        assert!(playlist_requests("../user", None).is_none());
    }

    #[test]
    fn xid_and_username_shapes() {
        assert!(is_xid(Some("x123abc")));
        assert!(is_xid(Some("X123")));
        assert!(!is_xid(Some("x")));
        assert!(!is_xid(Some("y123")));
        assert!(!is_xid(Some(&format!("x{}", "a".repeat(20)))));
        assert!(is_username(Some("example-user_1.2")));
        assert!(!is_username(Some("..")));
        assert!(!is_username(Some("VIDEO")));
        assert!(!is_username(Some("a/b")));
        assert!(!is_username(None));
        assert!(is_page("99999"));
        assert!(!is_page("100000"));
        assert!(!is_page("01"));
    }

    #[test]
    fn html_text_keeps_lone_entities() {
        assert_eq!(html_text(Some("Tom & Jerry")), "Tom & Jerry");
        assert_eq!(html_text(Some("<scr<script>ipt>alert")), "ipt>alert");
        assert_eq!(html_text(Some("a<br>b<BR/>c")), "a\nb\nc");
        assert_eq!(html_text(None), "");
    }
}

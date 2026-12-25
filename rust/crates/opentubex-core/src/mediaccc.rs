//! media.ccc.de conferences and talks, ported from
//! `src/platforms/mediaccc.js`. Conferences are the channels, identified by
//! their acronym, and their talks are the items. The tests below mirror
//! `tests/unit/platform-mediaccc.test.mjs`, plus branches it does not reach.
//!
//! Caller boundary: fetching stays with the caller, which requests the URLs
//! this module builds and feeds the parsed JSON fields in. A field that is
//! not of the expected JavaScript type is `None`, as are missing fields and
//! a non-object conference or event. URL handling covers the `http`/`https`
//! addresses this module accepts, with the normalization `new URL` applies
//! to scheme and host case, default ports, spaces, and dot path segments;
//! date parsing covers the ISO 8601 forms the API returns instead of the
//! whole of `Date.parse`, reading a date-time without an offset as UTC.

pub const PLATFORM: &str = "mediaccc";
pub const API_URL: &str = "https://api.media.ccc.de/public";
pub const WEB_URL: &str = "https://media.ccc.de";
pub const WEB_HOSTS: [&str; 2] = ["media.ccc.de", "www.media.ccc.de"];
/// The talks of a conference the subscription feed gets.
pub const LATEST_COUNT: usize = 20;
/// The talks per page of search results.
pub const SEARCH_PAGE_SIZE: i64 = 25;
pub const SEARCH_TYPES: [&str; 2] = ["videos", "channels"];

/// A conference in an API response, before validation.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ConferenceInput {
    pub acronym: Option<String>,
    pub title: Option<String>,
    pub slug: Option<String>,
    pub description: Option<String>,
    pub logo_url: Option<String>,
    pub event_last_released_at: Option<String>,
}

/// A talk in an API response, before validation.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EventInput {
    pub guid: Option<String>,
    pub title: Option<String>,
    pub frontend_link: Option<String>,
    pub thumb_url: Option<String>,
    pub poster_url: Option<String>,
    pub date: Option<String>,
    pub release_date: Option<String>,
    pub length: Option<f64>,
    pub duration: Option<f64>,
    pub view_count: Option<f64>,
    pub conference_title: Option<String>,
    pub conference_url: Option<String>,
}

/// The conference that lists a talk, when it is known.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConferenceRef {
    pub id: String,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Channel {
    pub platform: &'static str,
    pub id: String,
    pub name: String,
    pub url: String,
    pub avatar: Option<String>,
    pub description: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub platform: &'static str,
    pub id: String,
    pub url: String,
    pub title: String,
    pub author: String,
    pub channel_id: String,
    pub thumbnail: String,
    /// Milliseconds since 1970.
    pub published: Option<i64>,
    pub duration: Option<f64>,
    pub view_count: Option<f64>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum SearchResult {
    Item(Item),
    Channel(Channel),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Page {
    pub results: Vec<SearchResult>,
    pub continuation: Option<String>,
}

fn empty_page() -> Page {
    Page {
        results: Vec::new(),
        continuation: None,
    }
}

/// Acronyms are case-sensitive, and some have spaces. Dot-only ones would
/// climb API paths.
pub fn is_acronym(value: Option<&str>) -> bool {
    let Some(value) = value else { return false };
    let length = value.chars().count();
    (1..=100).contains(&length)
        && !value.chars().all(|character| character == '.')
        && value.chars().all(|character| {
            character.is_ascii_alphanumeric() || matches!(character, '_' | '.' | ' ' | '-')
        })
}

/// yt-dlp plays this page, so only talk pages on the site qualify.
fn talk_url(value: Option<&str>) -> String {
    let url = https_url(value);
    if url.is_empty() {
        return String::new();
    }
    match parse_url(&url) {
        Some(parsed)
            if WEB_HOSTS.contains(&parsed.hostname.as_str())
                && parsed.port.is_empty()
                && parsed.pathname.starts_with("/v/") =>
        {
            url
        }
        _ => String::new(),
    }
}

/// The acronym at the end of a conference's API URL.
pub fn conference_acronym(value: Option<&str>) -> String {
    let url = https_url(value);
    let prefix = format!("{API_URL}/conferences/");
    let Some(rest) = url.strip_prefix(&prefix) else {
        return String::new();
    };
    match decode_uri_component(rest) {
        Some(acronym) if is_acronym(Some(&acronym)) => acronym,
        _ => String::new(),
    }
}

pub fn conference_page(acronym: &str) -> String {
    format!("{WEB_URL}/c/{}", encode_uri_component(acronym))
}

/// The API URL for a conference, or `None` when the acronym is invalid and
/// no request should be made.
pub fn conference_api_url(acronym: &str) -> Option<String> {
    is_acronym(Some(acronym))
        .then(|| format!("{API_URL}/conferences/{}", encode_uri_component(acronym)))
}

pub fn conferences_api_url() -> String {
    format!("{API_URL}/conferences")
}

pub fn parse_conference(data: Option<&ConferenceInput>) -> Option<Channel> {
    let data = data?;
    let acronym = data
        .acronym
        .as_deref()
        .filter(|acronym| is_acronym(Some(acronym)))?;
    let avatar = https_url(data.logo_url.as_deref());
    let description = text(data.description.as_deref());
    Some(Channel {
        platform: PLATFORM,
        id: acronym.to_string(),
        name: {
            let title = text(data.title.as_deref());
            if title.is_empty() {
                acronym.to_string()
            } else {
                title.to_string()
            }
        },
        url: conference_page(acronym),
        avatar: (!avatar.is_empty()).then_some(avatar),
        description: (!description.is_empty()).then(|| description.to_string()),
    })
}

pub fn parse_event(event: Option<&EventInput>, conference: Option<&ConferenceRef>) -> Option<Item> {
    let event = event?;
    let guid = event.guid.as_deref().filter(|guid| !guid.is_empty())?;
    let url = talk_url(event.frontend_link.as_deref());
    if url.is_empty() {
        return None;
    }
    let author = match conference {
        Some(conference) if !conference.name.is_empty() => conference.name.clone(),
        _ => text(event.conference_title.as_deref()).to_string(),
    };
    let duration = count(event.length)
        .filter(|duration| *duration != 0.0)
        .or_else(|| count(event.duration).filter(|duration| *duration != 0.0));
    Some(Item {
        platform: PLATFORM,
        id: guid.to_string(),
        url,
        title: {
            let title = text(event.title.as_deref());
            if title.is_empty() {
                author.clone()
            } else {
                title.to_string()
            }
        },
        author,
        channel_id: match conference {
            Some(conference) => conference.id.clone(),
            None => conference_acronym(event.conference_url.as_deref()),
        },
        thumbnail: {
            let thumbnail = https_url(event.thumb_url.as_deref());
            if thumbnail.is_empty() {
                https_url(event.poster_url.as_deref())
            } else {
                thumbnail
            }
        },
        // Recordings come out after the talk, and may come out again later.
        published: date_timestamp(event.release_date.as_deref())
            .or_else(|| date_timestamp(event.date.as_deref())),
        duration,
        view_count: count(event.view_count),
    })
}

/// A conference's talks newest first. The caller fetches the conference and
/// passes its events; unknown conferences have no channel and no items.
pub fn conference_items(channel: &Channel, events: &[Option<EventInput>]) -> Vec<Item> {
    let conference = ConferenceRef {
        id: channel.id.clone(),
        name: channel.name.clone(),
    };
    let mut items: Vec<Item> = events
        .iter()
        .filter_map(|event| parse_event(event.as_ref(), Some(&conference)))
        .collect();
    items.sort_by_key(|item| std::cmp::Reverse(item.published.unwrap_or(0)));
    items
}

/// Conferences list all their talks at once, on the videos tab only.
pub fn channel_page(items: Option<Vec<Item>>, tab: &str, continuation: Option<&str>) -> Page {
    if tab != "videos" || continuation.is_some() {
        return empty_page();
    }
    Page {
        results: items
            .unwrap_or_default()
            .into_iter()
            .map(SearchResult::Item)
            .collect(),
        continuation: None,
    }
}

/// The page that comes with a channel: its talks on the videos tab, empty
/// on any other tab.
pub fn channel_with_page(items: Vec<Item>, tab: &str) -> Page {
    if tab == "videos" {
        Page {
            results: items.into_iter().map(SearchResult::Item).collect(),
            continuation: None,
        }
    } else {
        empty_page()
    }
}

pub fn latest_items(items: Vec<Item>) -> Vec<Item> {
    items.into_iter().take(LATEST_COUNT).collect()
}

/// Playlists do not exist on media.ccc.de.
pub fn playlist_page() -> Page {
    empty_page()
}

/// Conference pages, also when they show the talks of one of its tracks.
pub fn parse_channel_url(url: &str) -> Option<String> {
    let page = site_url(url)?;
    let mut segments = page.pathname.split('/').skip(1);
    let section = decode_uri_component(segments.next()?)?;
    let acronym = decode_uri_component(segments.next()?)?;
    (section == "c" && is_acronym(Some(&acronym))).then_some(acronym)
}

/// Conferences whose title, acronym, or path has every word of the query.
/// The API only searches talks, so this filters the list of all
/// conferences, newest first.
pub fn search_conferences(conferences: &[Option<ConferenceInput>], query: &str) -> Page {
    let words: Vec<String> = query
        .to_lowercase()
        .split_whitespace()
        .map(str::to_string)
        .collect();
    let mut matches: Vec<&ConferenceInput> = conferences
        .iter()
        .filter_map(Option::as_ref)
        .filter(|data| {
            // Paths like congress/2024 find conferences of a series.
            let name = format!(
                "{} {} {}",
                text(data.title.as_deref()),
                text(data.acronym.as_deref()),
                text(data.slug.as_deref())
            )
            .to_lowercase();
            words.iter().all(|word| name.contains(word.as_str()))
        })
        .collect();
    // A missing conference matches no words check in the original either:
    // its name is blank, and an empty query has no words, but parsing it
    // still yields nothing, so dropping it here changes nothing.
    matches.sort_by_key(|data| {
        std::cmp::Reverse(date_timestamp(data.event_last_released_at.as_deref()).unwrap_or(0))
    });
    Page {
        results: matches
            .into_iter()
            .filter_map(|data| parse_conference(Some(data)))
            .map(SearchResult::Channel)
            .collect(),
        continuation: None,
    }
}

/// What a search should do before any request is made.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SearchPlan {
    /// No request; an empty page.
    Empty,
    /// Fetch all conferences and filter them with `search_conferences`.
    Conferences { query: String },
    /// Fetch this talk search URL for this page.
    Talks { url: String, page: i64 },
}

pub fn plan_search(
    query: Option<&str>,
    search_type: &str,
    continuation: Option<&str>,
) -> SearchPlan {
    let terms = query.map_or("", str::trim);
    if terms.is_empty() || terms.encode_utf16().count() > 200 {
        return SearchPlan::Empty;
    }
    if search_type == "channels" {
        return if continuation.is_none() {
            SearchPlan::Conferences {
                query: terms.to_string(),
            }
        } else {
            SearchPlan::Empty
        };
    }
    if search_type != "videos"
        || continuation.is_some_and(|continuation| !is_page_continuation(continuation))
    {
        return SearchPlan::Empty;
    }
    let page = continuation.map_or(1, |continuation| continuation.parse::<i64>().unwrap_or(1));
    SearchPlan::Talks {
        url: format!(
            "{API_URL}/events/search?q={}&page={page}",
            encode_form_component(terms)
        ),
        page,
    }
}

fn is_page_continuation(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 6
        && value
            .bytes()
            .next()
            .is_some_and(|byte| (b'1'..=b'9').contains(&byte))
        && value.bytes().all(|byte| byte.is_ascii_digit())
}

/// One page of talk search results, from the response's events and its
/// `total` and `per-page` headers.
pub fn talk_search_page(
    events: &[Option<EventInput>],
    total_header: Option<&str>,
    per_page_header: Option<&str>,
    page: i64,
) -> Page {
    let total = parse_int(total_header);
    let per_page = parse_int(per_page_header)
        .filter(|per_page| *per_page > 0)
        .unwrap_or(SEARCH_PAGE_SIZE);
    let has_more = !events.is_empty()
        && match total {
            None => events.len() as i64 >= per_page,
            Some(total) => page.saturating_mul(per_page) < total,
        };
    Page {
        results: events
            .iter()
            .filter_map(|event| parse_event(event.as_ref(), None))
            .map(SearchResult::Item)
            .collect(),
        continuation: has_more.then(|| (page + 1).to_string()),
    }
}

/// `Number.parseInt(value, 10)`, with `NaN` as `None`.
fn parse_int(value: Option<&str>) -> Option<i64> {
    let value = value?.trim_start();
    let (sign, digits) = match value.strip_prefix('-') {
        Some(rest) => (-1, rest),
        None => (1, value.strip_prefix('+').unwrap_or(value)),
    };
    let digits: String = digits.chars().take_while(char::is_ascii_digit).collect();
    if digits.is_empty() {
        return None;
    }
    digits.parse::<i64>().ok().map(|number| sign * number)
}

fn text(value: Option<&str>) -> &str {
    value.map_or("", str::trim)
}

fn count(value: Option<f64>) -> Option<f64> {
    value.filter(|value| value.is_finite() && *value >= 0.0)
}

/// Milliseconds since 1970 for an ISO 8601 date string.
fn date_timestamp(value: Option<&str>) -> Option<i64> {
    let value = value?.trim();
    let (date, time) = match value.split_once(['T', ' ']) {
        Some((date, time)) => (date, Some(time)),
        None => (value, None),
    };
    let mut parts = date.split('-');
    let year: i64 = parts.next()?.parse().ok()?;
    let month: i64 = parts.next()?.parse().ok()?;
    let day: i64 = parts.next()?.parse().ok()?;
    if parts.next().is_some() || !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let mut ms = days_from_civil(year, month, day) * 86_400_000;
    if let Some(time) = time {
        let (time, offset_ms) = split_offset(time)?;
        let mut parts = time.split(':');
        let hour: i64 = parts.next()?.parse().ok()?;
        let minute: i64 = parts.next()?.parse().ok()?;
        let (second, fraction_ms) = match parts.next() {
            Some(second) => match second.split_once('.') {
                Some((second, fraction)) => {
                    let fraction: String = fraction.chars().chain("000".chars()).take(3).collect();
                    (second.parse().ok()?, fraction.parse::<i64>().ok()?)
                }
                None => (second.parse().ok()?, 0),
            },
            None => (0, 0),
        };
        if parts.next().is_some() || hour > 23 || minute > 59 || second > 59 {
            return None;
        }
        ms += ((hour * 60 + minute) * 60 + second) * 1000 + fraction_ms - offset_ms;
    }
    Some(ms)
}

fn split_offset(time: &str) -> Option<(&str, i64)> {
    if let Some(time) = time.strip_suffix(['Z', 'z']) {
        return Some((time, 0));
    }
    let sign_at = time.rfind(['+', '-'])?;
    let (time, offset) = time.split_at(sign_at);
    let sign = if offset.starts_with('-') { -1 } else { 1 };
    let digits: String = offset[1..].chars().filter(|c| *c != ':').collect();
    if digits.is_empty() || digits.len() > 4 || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let padded = format!("{digits:0<4}");
    let hours: i64 = padded[..2].parse().ok()?;
    let minutes: i64 = padded[2..].parse().ok()?;
    Some((time, sign * (hours * 60 + minutes) * 60_000))
}

fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = if year >= 0 { year } else { year - 399 } / 400;
    let year_of_era = year - era * 400;
    let month_prime = (month + 9) % 12;
    let day_of_year = (153 * month_prime + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

struct ParsedUrl {
    href: String,
    protocol: String,
    hostname: String,
    pathname: String,
    port: String,
    username: String,
    password: String,
}

fn parse_url(value: &str) -> Option<ParsedUrl> {
    // WHATWG URL parsing trims leading and trailing C0 controls and spaces
    // and removes every tab and newline.
    let cleaned: String = value
        .trim_matches(|c: char| c <= ' ')
        .chars()
        .filter(|c| !matches!(c, '\t' | '\n' | '\r'))
        .collect();
    let (scheme, rest) = cleaned.split_once("://")?;
    let protocol = format!("{}:", scheme.to_ascii_lowercase());
    if protocol != "https:" && protocol != "http:" {
        return None;
    }
    let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (authority, tail) = rest.split_at(authority_end);
    let (userinfo, host_port) = match authority.rsplit_once('@') {
        Some((userinfo, host_port)) => (userinfo, host_port),
        None => ("", authority),
    };
    let (username, password) = match userinfo.split_once(':') {
        Some((username, password)) => (username, password),
        None => (userinfo, ""),
    };
    let (host, port) = match host_port.rsplit_once(':') {
        Some((host, port)) if !port.is_empty() && port.bytes().all(|b| b.is_ascii_digit()) => {
            (host, port)
        }
        _ => (host_port, ""),
    };
    let hostname = host.to_ascii_lowercase();
    if hostname.is_empty() || hostname.contains([' ', '#', '/', '?', '@', '[', ']']) {
        return None;
    }
    let default_port = if protocol == "https:" { "443" } else { "80" };
    let port = if port == default_port { "" } else { port };
    let (path, suffix) = match tail.find(['?', '#']) {
        Some(at) => tail.split_at(at),
        None => (tail, ""),
    };
    let pathname = resolve_dot_segments(if path.is_empty() { "/" } else { path });
    let encode = |part: &str| part.replace(' ', "%20");
    let userinfo_part = if userinfo.is_empty() {
        String::new()
    } else {
        format!("{userinfo}@")
    };
    let port_part = if port.is_empty() {
        String::new()
    } else {
        format!(":{port}")
    };
    let href = format!(
        "{protocol}//{userinfo_part}{hostname}{port_part}{}{}",
        encode(&pathname),
        encode(suffix)
    );
    Some(ParsedUrl {
        href,
        protocol,
        hostname,
        pathname: encode(&pathname),
        port: port.to_string(),
        username: username.to_string(),
        password: password.to_string(),
    })
}

/// Resolves `.` and `..` path segments the way `new URL` does, keeping a
/// trailing slash when the last segment was one of them.
fn resolve_dot_segments(path: &str) -> String {
    let mut segments: Vec<&str> = Vec::new();
    let mut trailing_slash = path.ends_with('/');
    for segment in path.split('/') {
        match segment {
            "" | "." => {}
            ".." => {
                segments.pop();
                trailing_slash = true;
            }
            segment => {
                segments.push(segment);
                trailing_slash = false;
            }
        }
    }
    let mut resolved = format!("/{}", segments.join("/"));
    if trailing_slash && !resolved.ends_with('/') {
        resolved.push('/');
    }
    resolved
}

/// Images and pages that platforms link to. Credentials in them would reach
/// other sites, so such addresses are left out like other invalid ones.
fn https_url(value: Option<&str>) -> String {
    match value.and_then(parse_url) {
        Some(url)
            if url.protocol == "https:" && url.username.is_empty() && url.password.is_empty() =>
        {
            url.href
        }
        _ => String::new(),
    }
}

/// A page of the site that a user entered. Other ports and addresses with
/// credentials are not the site's pages.
fn site_url(input: &str) -> Option<ParsedUrl> {
    let url = parse_url(input.trim())?;
    (matches!(url.protocol.as_str(), "https:" | "http:")
        && url.port.is_empty()
        && url.username.is_empty()
        && url.password.is_empty()
        && WEB_HOSTS.contains(&url.hostname.as_str()))
    .then_some(url)
}

/// `encodeURIComponent`.
fn encode_uri_component(value: &str) -> String {
    let mut encoded = String::new();
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z'
            | b'a'..=b'z'
            | b'0'..=b'9'
            | b'-'
            | b'_'
            | b'.'
            | b'!'
            | b'~'
            | b'*'
            | b'\''
            | b'('
            | b')' => encoded.push(byte as char),
            _ => encoded.push_str(&format!("%{byte:02X}")),
        }
    }
    encoded
}

/// `decodeURIComponent`, with malformed escapes or invalid UTF-8 as `None`.
fn decode_uri_component(value: &str) -> Option<String> {
    let bytes = value.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' {
            let hex = value.get(index + 1..index + 3)?;
            decoded.push(u8::from_str_radix(hex, 16).ok()?);
            index += 3;
        } else {
            decoded.push(bytes[index]);
            index += 1;
        }
    }
    String::from_utf8(decoded).ok()
}

/// How `URLSearchParams` encodes a value.
fn encode_form_component(value: &str) -> String {
    let mut encoded = String::new();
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

#[cfg(test)]
mod tests {
    use super::*;

    fn conference(overrides: impl Fn(&mut ConferenceInput)) -> ConferenceInput {
        let mut conference = ConferenceInput {
            acronym: Some("exc24".to_string()),
            title: Some("Example Conference 2024".to_string()),
            slug: Some("conferences/exc/2024".to_string()),
            description: Some(" About the conference ".to_string()),
            logo_url: Some("https://static.example.test/media/exc/2024/../logo.svg".to_string()),
            event_last_released_at: Some("2024-06-01T00:00:00.000+02:00".to_string()),
        };
        overrides(&mut conference);
        conference
    }

    fn event(index: i64, overrides: impl Fn(&mut EventInput)) -> EventInput {
        let mut event = EventInput {
            guid: Some(format!("guid-{index}")),
            title: Some(format!(" Talk {index} ")),
            frontend_link: Some(format!("https://media.ccc.de/v/exc24-{index}-talk")),
            thumb_url: Some(format!(
                "https://static.example.test/media/exc/2024/{index}.jpg"
            )),
            poster_url: Some(format!(
                "https://static.example.test/media/exc/2024/{index}_preview.jpg"
            )),
            date: Some("2024-05-01T10:00:00.000+02:00".to_string()),
            release_date: Some(format!("2024-05-0{index}T00:00:00.000+02:00")),
            length: Some((1800 + index) as f64),
            view_count: Some((10 * index) as f64),
            conference_title: Some("Example Conference 2024".to_string()),
            conference_url: Some(format!("{API_URL}/conferences/exc24")),
            ..EventInput::default()
        };
        overrides(&mut event);
        event
    }

    fn item_ids(page: &Page) -> Vec<&str> {
        page.results
            .iter()
            .map(|result| match result {
                SearchResult::Item(item) => item.id.as_str(),
                SearchResult::Channel(channel) => channel.id.as_str(),
            })
            .collect()
    }

    #[test]
    fn reads_conference_acronyms_from_conference_pages_only() {
        assert_eq!(
            parse_channel_url("https://media.ccc.de/c/exc24").as_deref(),
            Some("exc24")
        );
        assert_eq!(
            parse_channel_url("https://media.ccc.de/c/ExC24/Some%20Track").as_deref(),
            Some("ExC24")
        );
        assert_eq!(
            parse_channel_url("https://media.ccc.de/c/Two%20_Words").as_deref(),
            Some("Two _Words")
        );
        assert_eq!(
            parse_channel_url("https://media.ccc.de/v/exc24-1-talk"),
            None
        );
        assert_eq!(parse_channel_url("https://media.ccc.de/c/.."), None);
        assert_eq!(parse_channel_url("https://media.ccc.de/c/a%2Fb"), None);
        assert_eq!(
            parse_channel_url("https://media.ccc.de.example.test/c/exc24"),
            None
        );
        assert_eq!(parse_channel_url("https://user@media.ccc.de/c/exc24"), None);
    }

    #[test]
    fn loads_a_conference_with_its_talks_newest_first() {
        let channel = parse_conference(Some(&conference(|_| {}))).expect("channel");
        assert_eq!(
            channel,
            Channel {
                platform: "mediaccc",
                id: "exc24".to_string(),
                name: "Example Conference 2024".to_string(),
                url: "https://media.ccc.de/c/exc24".to_string(),
                avatar: Some("https://static.example.test/media/exc/logo.svg".to_string()),
                description: Some("About the conference".to_string()),
            }
        );
        assert_eq!(
            conference_api_url("exc24").as_deref(),
            Some("https://api.media.ccc.de/public/conferences/exc24")
        );

        let events = vec![
            Some(event(1, |_| {})),
            Some(event(3, |_| {})),
            Some(EventInput {
                guid: Some("no-link".to_string()),
                ..EventInput::default()
            }),
            Some(event(4, |event| {
                event.frontend_link = Some("https://example.test/v/talk".to_string());
            })),
            Some(event(2, |event| {
                event.thumb_url = None;
                event.length = Some(0.0);
                event.duration = Some(95.0);
            })),
        ];
        let items = conference_items(&channel, &events);
        let page = channel_page(Some(items.clone()), "videos", None);
        assert_eq!(page.continuation, None);
        assert_eq!(item_ids(&page), ["guid-3", "guid-2", "guid-1"]);
        assert_eq!(
            page.results[0],
            SearchResult::Item(Item {
                platform: "mediaccc",
                id: "guid-3".to_string(),
                url: "https://media.ccc.de/v/exc24-3-talk".to_string(),
                title: "Talk 3".to_string(),
                author: "Example Conference 2024".to_string(),
                channel_id: "exc24".to_string(),
                thumbnail: "https://static.example.test/media/exc/2024/3.jpg".to_string(),
                // Date.parse('2024-05-03T00:00:00.000+02:00')
                published: Some(1_714_687_200_000),
                duration: Some(1803.0),
                view_count: Some(30.0),
            })
        );
        let SearchResult::Item(second) = &page.results[1] else {
            panic!("item");
        };
        assert_eq!(
            second.thumbnail,
            "https://static.example.test/media/exc/2024/2_preview.jpg"
        );
        assert_eq!(second.duration, Some(95.0));

        assert_eq!(
            latest_items(items.clone())
                .iter()
                .map(|item| item.id.as_str())
                .collect::<Vec<_>>(),
            ["guid-3", "guid-2", "guid-1"]
        );
        assert_eq!(parse_conference(None), None);
        assert_eq!(channel_with_page(items.clone(), "videos"), page);
        assert_eq!(
            channel_with_page(items, "playlists"),
            Page {
                results: Vec::new(),
                continuation: None
            }
        );
        // An invalid acronym makes no request.
        assert_eq!(conference_api_url("../events"), None);
    }

    #[test]
    fn pages_through_talk_search_results() {
        assert_eq!(
            plan_search(Some(" security talk "), "videos", None),
            SearchPlan::Talks {
                url: format!("{API_URL}/events/search?q=security+talk&page=1"),
                page: 1,
            }
        );
        let first = talk_search_page(
            &[
                Some(event(1, |_| {})),
                Some(event(2, |event| {
                    event.conference_url = Some("https://example.test/x".to_string());
                })),
            ],
            Some("3"),
            Some("2"),
            1,
        );
        assert_eq!(first.continuation.as_deref(), Some("2"));
        let linked: Vec<(&str, &str)> = first
            .results
            .iter()
            .map(|result| match result {
                SearchResult::Item(item) => (item.channel_id.as_str(), item.author.as_str()),
                SearchResult::Channel(_) => panic!("item"),
            })
            .collect();
        assert_eq!(
            linked,
            [
                ("exc24", "Example Conference 2024"),
                ("", "Example Conference 2024")
            ]
        );

        assert_eq!(
            plan_search(
                Some("security talk"),
                "videos",
                first.continuation.as_deref()
            ),
            SearchPlan::Talks {
                url: format!("{API_URL}/events/search?q=security+talk&page=2"),
                page: 2,
            }
        );
        let second = talk_search_page(&[Some(event(3, |_| {}))], Some("3"), Some("2"), 2);
        assert_eq!(second.continuation, None);
        assert_eq!(second.results.len(), 1);

        assert_eq!(
            plan_search(Some("security"), "videos", Some("0")),
            SearchPlan::Empty
        );
    }

    #[test]
    fn searches_conferences_by_title_acronym_and_path_newest_first() {
        let conferences = vec![
            Some(conference(|conference| {
                conference.acronym = Some("exc23".to_string());
                conference.title = Some("Example Conference 2023".to_string());
                conference.event_last_released_at =
                    Some("2023-06-01T00:00:00.000+02:00".to_string());
            })),
            Some(conference(|_| {})),
            Some(conference(|conference| {
                conference.acronym = Some("other".to_string());
                conference.title = Some("Other Meetup".to_string());
                conference.slug = Some("meetups/other".to_string());
            })),
            Some(conference(|conference| {
                conference.acronym = Some("../x".to_string());
                conference.title = Some("Example Conference Broken".to_string());
            })),
        ];
        assert_eq!(
            plan_search(Some("EXAMPLE conference"), "channels", None),
            SearchPlan::Conferences {
                query: "EXAMPLE conference".to_string()
            }
        );
        assert_eq!(
            conferences_api_url(),
            "https://api.media.ccc.de/public/conferences"
        );
        let page = search_conferences(&conferences, "EXAMPLE conference");
        assert_eq!(page.continuation, None);
        assert_eq!(item_ids(&page), ["exc24", "exc23"]);
        assert_eq!(
            item_ids(&search_conferences(&conferences, "exc23")),
            ["exc23"]
        );
        assert_eq!(
            item_ids(&search_conferences(&conferences, "meetups")),
            ["other"]
        );
    }

    #[test]
    fn acronym_and_search_guards() {
        assert!(is_acronym(Some("a b-c_d.e")));
        assert!(!is_acronym(Some("")));
        assert!(!is_acronym(Some("...")));
        assert!(!is_acronym(Some("a/b")));
        assert!(!is_acronym(None));
        assert!(!is_acronym(Some(&"a".repeat(101))));

        assert_eq!(plan_search(None, "videos", None), SearchPlan::Empty);
        assert_eq!(plan_search(Some("  "), "videos", None), SearchPlan::Empty);
        assert_eq!(
            plan_search(Some(&"a".repeat(201)), "videos", None),
            SearchPlan::Empty
        );
        assert_eq!(
            plan_search(Some("talk"), "channels", Some("2")),
            SearchPlan::Empty
        );
        assert_eq!(
            plan_search(Some("talk"), "playlists", None),
            SearchPlan::Empty
        );
        assert_eq!(
            plan_search(Some("talk"), "videos", Some("1234567")),
            SearchPlan::Empty
        );
        assert_eq!(playlist_page().results.len(), 0);
        assert_eq!(channel_page(None, "videos", None).results.len(), 0);
        assert_eq!(
            channel_page(Some(Vec::new()), "videos", Some("2"))
                .results
                .len(),
            0
        );
    }

    #[test]
    fn event_and_conference_fallbacks() {
        // No title, author, thumbnail, dates, or counts.
        let item = parse_event(
            Some(&event(1, |event| {
                event.title = None;
                event.conference_title = None;
                event.thumb_url = None;
                event.poster_url = None;
                event.date = None;
                event.release_date = Some("not a date".to_string());
                event.length = Some(-1.0);
                event.view_count = Some(0.0);
            })),
            None,
        )
        .expect("item");
        assert_eq!(item.title, "");
        assert_eq!(item.author, "");
        assert_eq!(item.thumbnail, "");
        assert_eq!(item.published, None);
        assert_eq!(item.duration, None);
        // A view count of zero is kept, unlike a zero duration.
        assert_eq!(item.view_count, Some(0.0));

        // The talk date stands in when the release date does not parse.
        let item = parse_event(
            Some(&event(1, |event| {
                event.release_date = None;
            })),
            None,
        )
        .expect("item");
        assert!(item.published.is_some());

        assert_eq!(parse_event(None, None), None);
        assert_eq!(
            parse_event(
                Some(&event(1, |event| event.guid = Some(String::new()))),
                None
            ),
            None
        );
        // Talk pages must be https on the site itself, without a port.
        for link in [
            "http://media.ccc.de/v/talk",
            "https://media.ccc.de:8443/v/talk",
            "https://media.ccc.de/c/exc24",
            "https://user@media.ccc.de/v/talk",
        ] {
            assert_eq!(
                parse_event(
                    Some(&event(1, |event| {
                        event.frontend_link = Some(link.to_string())
                    })),
                    None
                ),
                None,
                "{link}"
            );
        }
        assert!(parse_event(
            Some(&event(1, |event| {
                event.frontend_link = Some("https://www.media.ccc.de/v/talk".to_string())
            })),
            None
        )
        .is_some());

        // A conference without a title is named by its acronym, and an
        // acronym with a space is encoded in its page address.
        let channel = parse_conference(Some(&conference(|conference| {
            conference.acronym = Some("Two Words".to_string());
            conference.title = None;
            conference.logo_url = None;
            conference.description = None;
        })))
        .expect("channel");
        assert_eq!(channel.name, "Two Words");
        assert_eq!(channel.url, "https://media.ccc.de/c/Two%20Words");
        assert_eq!(channel.avatar, None);
        assert_eq!(channel.description, None);
        assert_eq!(
            conference_acronym(Some(&format!("{API_URL}/conferences/Two%20Words"))),
            "Two Words"
        );
        assert_eq!(conference_acronym(Some("https://example.test/x")), "");
        assert_eq!(conference_acronym(None), "");
    }

    #[test]
    fn talk_search_continuation_without_headers() {
        // Without a total, a full page means there may be more.
        let full: Vec<Option<EventInput>> = (0..25)
            .map(|index| Some(event(index % 9 + 1, |_| {})))
            .collect();
        assert_eq!(
            talk_search_page(&full, None, None, 1)
                .continuation
                .as_deref(),
            Some("2")
        );
        assert_eq!(
            talk_search_page(&full[..24], None, None, 1).continuation,
            None
        );
        assert_eq!(
            talk_search_page(&[], Some("3"), Some("2"), 1).continuation,
            None
        );
        // A per-page of zero falls back to the default size.
        assert_eq!(
            talk_search_page(&full, None, Some("0"), 1)
                .continuation
                .as_deref(),
            Some("2")
        );
    }
}

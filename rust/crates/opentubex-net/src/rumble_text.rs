//! Rumble channel, search, and trending pages, ported from
//! `src/platforms/rumble.js` (trending is new: the source has none)
//! with the shared helpers of `src/platforms/normalize.js`,
//! `src/platforms/request.js`, and `src/platforms/browserCheck.js`.
//!
//! Rumble has no public API, so the source reads its web pages: channel
//! pages embed their video lists as JSON for a web component, search
//! pages are plain HTML, and both are read with regular expressions
//! because there is no DOMParser in Node. This module does the same
//! with small scanners, no HTML or regex dependency, and skips results
//! that do not parse, as the source does.
//!
//! Caller boundary: the fetch itself is [`crate::http::Transport`].
//! The source sends `credentials: 'include'` because Rumble's
//! Cloudflare front redirects requests without its cookie to the
//! same page, and the session fetch of `platformFetch.js` keeps that
//! cookie outside the renderer (`useSessionCookies` in
//! `src/main/rumblePages.js`). [`SessionTransport`] is that session
//! here: it wraps a transport, keeps the anonymous cookies Rumble
//! sets in memory, sends them back on later requests, and follows
//! redirects itself, only to other Rumble pages. The wrapped
//! transport must return redirect responses instead of following
//! them, or the cookie on the redirect is lost before this module
//! sees it; the ureq transport follows redirects by default, so it
//! needs a no-redirect setting before it can sit under a session.
//! One session has to be shared across requests for the cookie to
//! survive between them. The source's abort signal is the
//! transport's per-request timeout here, set to the source's 15
//! seconds, spent across the whole redirect chain.
//!
//! Safety narrowings against the source, deliberate: every request URL
//! is built here from a validated channel ID or an encoded search
//! query and checked against the `rumble.com` allowlist before it is
//! sent, response bodies over [`MAX_HTML_BYTES`] are refused, and
//! errors carry no URL or body, where the source's browser-check error
//! carries the page URL (which holds the search query) and its HTTP
//! error is plain text. The caller knows which request it made.
//! `published` accepts the ISO 8601 forms Rumble emits, where
//! `Date.parse` accepts more. Every returned object in the source
//! also carries `platform: 'rumble'`, which is not repeated as a
//! field.

use std::collections::{HashMap, HashSet};
use std::fmt;
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde_json::Value;

use crate::http::{self, Request, Transport};

/// The only origin requests are built for, the source's `ORIGIN`.
pub const ORIGIN: &str = "https://rumble.com";
/// Hosts a Rumble page address may use, the source's `RUMBLE_HOSTS`.
pub const RUMBLE_HOSTS: [&str; 2] = ["rumble.com", "www.rumble.com"];
/// Largest page body read. The source reads text unbounded; Rumble
/// pages are far below this, and a hostile or broken endpoint should
/// not grow memory without bound. The cap is checked on the body the
/// transport returned, so it bounds what this module parses, not what
/// the transport already read.
pub const MAX_HTML_BYTES: usize = 16 * 1024 * 1024;
/// How much of a failed page shows whether it is a challenge, whose
/// markers are in its head (`CHALLENGE_PREFIX_BYTES` in the source).
const CHALLENGE_PREFIX_BYTES: usize = 64_000;
/// The source's `PLATFORM_REQUEST_TIMEOUT_MS`.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(15);
const MAX_PAGE: u32 = 10_000;
/// The `livestream_status` values, which match the `live` values that
/// yt-dlp reads from Rumble.
const LIVE_STATUS_UPCOMING: f64 = 1.0;
const LIVE_STATUS_LIVE: f64 = 2.0;

/// Why a Rumble request or page failed. No variant echoes a URL or a
/// response body: a search URL holds the user's query.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    /// Cloudflare wants a browser to pass its check first, the
    /// source's `PlatformBrowserCheckError` without its URL.
    BrowserCheck,
    /// A non-OK status other than 404, which reads as "not there".
    Http {
        status: u16,
    },
    /// The body is over [`MAX_HTML_BYTES`].
    TooLarge,
    /// A request URL outside the Rumble allowlist was refused before
    /// anything was sent.
    DisallowedHost,
    /// A channel page with no video grid this module can read and no
    /// empty-channel notice, so a changed page does not count as a
    /// channel without videos.
    NoReadableVideos,
    Timeout,
    /// Connection, DNS, TLS, or protocol failure; the transport's
    /// message is dropped because it can echo the request URL.
    Network,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::BrowserCheck => f.write_str("rumble asked for a browser check"),
            Error::Http { status } => write!(f, "Rumble returned HTTP {status}"),
            Error::TooLarge => f.write_str("The response is too large"),
            Error::DisallowedHost => f.write_str("refused a non-Rumble request URL"),
            Error::NoReadableVideos => {
                f.write_str("The Rumble channel page has no videos it can read")
            }
            Error::Timeout => f.write_str("request timed out"),
            Error::Network => f.write_str("network error"),
        }
    }
}

impl std::error::Error for Error {}

type Result<T> = std::result::Result<T, Error>;

/// The source's `PlatformChannel`, minus the constant platform.
/// Counts are `f64`, the source's JavaScript numbers.
#[derive(Clone, Debug, PartialEq)]
pub struct Channel {
    /// `c/Name` or `user/Name`.
    pub id: String,
    pub name: String,
    pub url: String,
    pub avatar: Option<String>,
    pub banner: Option<String>,
    pub description: Option<String>,
    pub follower_count: Option<f64>,
}

/// The source's `PlatformItem` for a Rumble video. `published` is
/// epoch milliseconds, `duration` seconds; `is_live` and
/// `is_upcoming` are present only when true in the source.
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub id: String,
    /// The page yt-dlp plays, without tracking parameters.
    pub url: String,
    pub title: String,
    pub author: String,
    /// Empty when unknown.
    pub channel_id: String,
    /// Empty when the page gave no usable Rumble image.
    pub thumbnail: String,
    pub published: Option<i64>,
    pub duration: Option<f64>,
    pub view_count: Option<f64>,
    pub is_live: bool,
    pub is_upcoming: bool,
}

/// The source's `PlatformResult` for the kinds Rumble returns.
#[derive(Clone, Debug, PartialEq)]
pub enum SearchResult {
    Item(Item),
    Channel(Channel),
}

/// The source's `PlatformPage`: `continuation` loads the next page,
/// `None` at the end.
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

/// The source's `PlatformChannelTab`; Rumble serves only `Videos`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChannelTab {
    Videos,
    Tracks,
    Clips,
    Playlists,
}

/// The source's `PlatformSearchType`; Rumble searches only videos and
/// channels, the rest read as an empty page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SearchType {
    Videos,
    Channels,
    Tracks,
    Playlists,
    Categories,
}

// ---------------------------------------------------------------------
// Addresses
// ---------------------------------------------------------------------

/// The parts of an address this module reads. Hand-rolled because the
/// crate takes no URL dependency; it covers the absolute and relative
/// forms Rumble pages link to, not the whole URL standard (no
/// backslash-as-slash, no IDNA, no percent-decoding of the path,
/// matching how the source's patterns see `url.pathname`).
struct Address {
    scheme: String,
    host: String,
    /// A non-default port, which the source rejects for site pages.
    port: Option<u16>,
    has_credentials: bool,
    path: String,
    query: Option<String>,
}

fn parse_address(value: &str, base: Option<&Address>) -> Option<Address> {
    let value = value.trim();
    let (scheme, rest) = match value.split_once("://") {
        Some((scheme, rest))
            if !scheme.is_empty()
                && scheme
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c))
                && scheme
                    .chars()
                    .next()
                    .is_some_and(|c| c.is_ascii_alphabetic()) =>
        {
            (scheme.to_ascii_lowercase(), rest)
        }
        _ => {
            // Relative to the base, or protocol-relative `//host/...`.
            let base = base?;
            if let Some(rest) = value.strip_prefix("//") {
                (base.scheme.clone(), rest)
            } else {
                let (path, query) = split_query(value);
                let path = if path.is_empty() {
                    base.path.clone()
                } else if path.starts_with('/') {
                    path.to_owned()
                } else {
                    // Beside the base's last segment, as `new URL` does.
                    let dir = base.path.rsplit_once('/').map_or("/", |(dir, _)| dir);
                    format!("{dir}/{path}")
                };
                return Some(Address {
                    scheme: base.scheme.clone(),
                    host: base.host.clone(),
                    port: base.port,
                    has_credentials: base.has_credentials,
                    path,
                    query: query.map(str::to_owned),
                });
            }
        }
    };
    let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (authority, tail) = rest.split_at(authority_end);
    let (has_credentials, host_port) = match authority.rsplit_once('@') {
        Some((_, host_port)) => (true, host_port),
        None => (false, authority),
    };
    let (host, port) = match host_port.rsplit_once(':') {
        Some((host, port)) if !port.is_empty() && port.bytes().all(|b| b.is_ascii_digit()) => {
            let port: u16 = port.parse().ok()?;
            let is_default = (scheme == "https" && port == 443) || (scheme == "http" && port == 80);
            (host, if is_default { None } else { Some(port) })
        }
        _ => (host_port, None),
    };
    if host.is_empty() || host.contains(char::is_whitespace) {
        return None;
    }
    let (path, query) = split_query(tail);
    Some(Address {
        scheme,
        host: host.to_ascii_lowercase(),
        port,
        has_credentials,
        path: if path.is_empty() {
            "/".to_owned()
        } else {
            path.to_owned()
        },
        query: query.map(str::to_owned),
    })
}

fn split_query(value: &str) -> (&str, Option<&str>) {
    let value = value.split('#').next().unwrap_or(value);
    match value.split_once('?') {
        Some((path, query)) => (path, Some(query)),
        None => (value, None),
    }
}

fn origin_address() -> Address {
    Address {
        scheme: "https".to_owned(),
        host: "rumble.com".to_owned(),
        port: None,
        has_credentials: false,
        path: "/".to_owned(),
        query: None,
    }
}

/// The source's `siteUrl` for Rumble: an http(s) page of the site,
/// without a port or credentials.
fn site_address(value: &str) -> Option<Address> {
    let address = parse_address(value, None)?;
    (matches!(address.scheme.as_str(), "https" | "http")
        && address.port.is_none()
        && !address.has_credentials
        && RUMBLE_HOSTS.contains(&address.host.as_str()))
    .then_some(address)
}

/// `c/Name` or `user/Name`, the source's `CHANNEL_ID_PATTERN`.
fn is_channel_id(id: &str) -> bool {
    let Some((kind, name)) = id.split_once('/') else {
        return false;
    };
    matches!(kind, "c" | "user")
        && (1..=100).contains(&name.len())
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-'))
}

/// The ID of the channel a page belongs to, the source's
/// `parseChannelUrl`.
pub fn parse_channel_url(url: &str) -> Option<String> {
    let address = site_address(url)?;
    let mut segments = address.path.split('/');
    let _ = segments.next(); // before the leading slash
    let id = format!("{}/{}", segments.next()?, segments.next()?);
    is_channel_id(&id).then_some(id)
}

/// A channel ID from a link on a Rumble page, which can be relative.
fn channel_id_from_link(href: Option<&str>) -> Option<String> {
    let href = href?;
    let address = parse_address(href, Some(&origin_address()))?;
    // Rebuild so the same site rules apply as for a typed address.
    let mut url = format!("{}://{}", address.scheme, address.host);
    if let Some(port) = address.port {
        url.push_str(&format!(":{port}"));
    }
    if address.has_credentials {
        url = format!(
            "{}://user@{}",
            address.scheme,
            &url[address.scheme.len() + 3..]
        );
    }
    url.push_str(&address.path);
    parse_channel_url(&url)
}

/// The page yt-dlp plays, without tracking parameters such as `e9s`.
fn parse_video_link(href: Option<&Value>) -> Option<(String, String)> {
    parse_video_href(href.and_then(Value::as_str)?)
}

fn parse_video_href(href: &str) -> Option<(String, String)> {
    if href.is_empty() {
        return None;
    }
    let address = parse_address(href, Some(&origin_address()))?;
    if !matches!(address.scheme.as_str(), "https" | "http")
        || !RUMBLE_HOSTS.contains(&address.host.as_str())
    {
        return None;
    }
    let stem = address
        .path
        .strip_suffix(".html")
        .or_else(|| address.path.strip_suffix(".HTML"))?;
    let rest = stem.strip_prefix("/v")?;
    let id_len = rest.bytes().take_while(u8::is_ascii_alphanumeric).count();
    if !(1..=20).contains(&id_len) {
        return None;
    }
    let (id_tail, slug) = rest.split_at(id_len);
    if !slug.is_empty() && (!slug.starts_with('-') || slug.contains('/')) {
        return None;
    }
    Some((format!("v{id_tail}"), format!("{ORIGIN}{}", address.path)))
}

/// Whether a request URL may be sent: https on a Rumble host, no port
/// or credentials. Request URLs are built in this module, so this is
/// a guard against a future caller-supplied one, checked before any
/// send.
fn is_allowed_url(url: &str) -> bool {
    parse_address(url, None).is_some_and(|address| {
        address.scheme == "https"
            && address.port.is_none()
            && !address.has_credentials
            && RUMBLE_HOSTS.contains(&address.host.as_str())
    })
}

/// Images Rumble links to. Credentials in them would reach other
/// sites, and some avatars link to other sites, such as Facebook,
/// which the app shouldn't contact: only https on Rumble's own image
/// hosts (`*.rumble.com`, `*.rumble.cloud`) is kept.
fn image_url(value: Option<&str>) -> String {
    let Some(address) = value.and_then(|value| parse_address(value, None)) else {
        return String::new();
    };
    let host = address.host.as_str();
    let own_host = ["rumble.com", "rumble.cloud"]
        .iter()
        .any(|domain| host == *domain || host.ends_with(&format!(".{domain}")));
    if address.scheme != "https" || address.has_credentials || !own_host {
        return String::new();
    }
    let mut url = format!("https://{host}");
    if let Some(port) = address.port {
        url.push_str(&format!(":{port}"));
    }
    url.push_str(&address.path);
    if let Some(query) = &address.query {
        url.push('?');
        url.push_str(query);
    }
    url
}

// ---------------------------------------------------------------------
// HTML fragments, read the way the source's expressions read them
// ---------------------------------------------------------------------

/// Opening tags of one kind: byte offset and the tag text, `<name ...>`
/// up to the first `>`, as the source's `<name\b[^>]*>` matches.
fn opening_tags<'a>(html: &'a str, name: &str) -> Vec<(usize, &'a str)> {
    let lower = html.to_ascii_lowercase();
    let needle = format!("<{name}");
    let mut tags = Vec::new();
    let mut from = 0;
    while let Some(found) = lower[from..].find(&needle) {
        let start = from + found;
        let after = start + needle.len();
        // `\b` after the name: not a longer tag name.
        if lower[after..]
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            from = after;
            continue;
        }
        match html[start..].find('>') {
            Some(end) => {
                tags.push((start, &html[start..start + end + 1]));
                from = start + end + 1;
            }
            None => break,
        }
    }
    tags
}

/// An attribute of an opening tag. Rumble mixes quoted and unquoted
/// attributes; the value is entity-decoded, as in the source.
fn attribute(tag: &str, name: &str) -> Option<String> {
    let lower = tag.to_ascii_lowercase();
    let mut from = 0;
    while let Some(found) = lower[from..].find(name) {
        let start = from + found;
        from = start + name.len();
        // The source anchors on whitespace before the name, so
        // `data-href` is not `href`.
        if start == 0 || !tag.as_bytes()[start - 1].is_ascii_whitespace() {
            continue;
        }
        let rest = tag[from..].trim_start();
        let Some(rest) = rest.strip_prefix('=') else {
            continue;
        };
        let rest = rest.trim_start();
        let value = if let Some(quoted) = rest.strip_prefix('"') {
            quoted.split('"').next().unwrap_or("")
        } else if let Some(quoted) = rest.strip_prefix('\'') {
            quoted.split('\'').next().unwrap_or("")
        } else {
            let end = rest
                .find(|c: char| c.is_whitespace() || "\"'=<>`".contains(c))
                .unwrap_or(rest.len());
            &rest[..end]
        };
        return Some(decode_entities(value));
    }
    None
}

fn has_class(tag: &str, class_name: &str) -> bool {
    attribute(tag, "class").is_some_and(|class| class.split_whitespace().any(|c| c == class_name))
}

/// All class names used in an HTML fragment.
fn class_names(html: &str) -> HashSet<String> {
    let mut names = HashSet::new();
    let mut from = 0;
    while let Some(found) = html[from..].find('<') {
        let start = from + found;
        let Some(end) = html[start..].find('>') else {
            break;
        };
        if let Some(class) = attribute(&html[start..start + end + 1], "class") {
            names.extend(class.split_whitespace().map(str::to_owned));
        }
        from = start + end + 1;
    }
    names
}

/// The first element with the class: its opening tag and its content
/// up to the first closing tag of its kind, which suits elements
/// without nested ones of the same kind.
fn element<'a>(html: &'a str, tag_name: &str, class_name: &str) -> Option<(&'a str, &'a str)> {
    for (start, tag) in opening_tags(html, tag_name) {
        if !has_class(tag, class_name) {
            continue;
        }
        let content_start = start + tag.len();
        let close = format!("</{tag_name}");
        let content_end = html[content_start..]
            .to_ascii_lowercase()
            .find(&close)
            .map_or(html.len(), |found| content_start + found);
        return Some((tag, &html[content_start..content_end]));
    }
    None
}

/// Decodes the character references of HTML text, the source's
/// `decodeEntities`: the named few it knows, and numeric ones.
/// Text that only looks like one, such as a lone `&`, stays as it is.
fn decode_entities(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut rest = value;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        let tail = &rest[amp..];
        let Some(semi) = tail.find(';').filter(|semi| *semi <= 12) else {
            out.push('&');
            rest = &tail[1..];
            continue;
        };
        let entity = &tail[1..semi];
        let decoded = if let Some(hex) = entity.strip_prefix("#x").or(entity.strip_prefix("#X")) {
            u32::from_str_radix(hex, 16)
                .ok()
                .filter(|_| (1..=6).contains(&hex.len()))
        } else if let Some(decimal) = entity.strip_prefix('#') {
            decimal.parse::<u32>().ok().filter(|_| {
                (1..=7).contains(&decimal.len()) && decimal.bytes().all(|b| b.is_ascii_digit())
            })
        } else {
            match entity {
                "amp" => Some('&' as u32),
                "lt" => Some('<' as u32),
                "gt" => Some('>' as u32),
                "quot" => Some('"' as u32),
                "apos" => Some('\'' as u32),
                "nbsp" => Some(0xa0),
                _ => None,
            }
        }
        .filter(|code| *code > 0 && *code <= 0x10ffff && !(0xd800..=0xdfff).contains(code))
        .and_then(char::from_u32);
        match decoded {
            Some(c) => {
                out.push(c);
                rest = &tail[semi + 1..];
            }
            None => {
                out.push('&');
                rest = &tail[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// Removes `svg`, `script`, and `style` blocks until none is left,
/// since removing one can join the parts of another, as with
/// `<scr<script>ipt>`.
fn remove_icon_blocks(html: &str) -> String {
    let mut content = html.to_owned();
    loop {
        let lower = content.to_ascii_lowercase();
        let mut removed = None;
        for name in ["svg", "script", "style"] {
            for (start, tag) in opening_tags(&content, name) {
                let close = format!("</{name}");
                if let Some(found) = lower[start + tag.len()..].find(&close) {
                    let close_start = start + tag.len() + found;
                    if let Some(end) = content[close_start..].find('>') {
                        removed = Some((start, close_start + end + 1));
                        break;
                    }
                }
            }
            if removed.is_some() {
                break;
            }
        }
        match removed {
            Some((start, end)) => content.replace_range(start..end, ""),
            None => return content,
        }
    }
}

/// The text of an HTML fragment. Icons go first, since their titles,
/// such as "Verified", aren't part of names.
fn text(html: &str) -> String {
    let content = remove_icon_blocks(html);
    let mut plain = String::with_capacity(content.len());
    let mut rest = content.as_str();
    while let Some(open) = rest.find('<') {
        plain.push_str(&rest[..open]);
        match rest[open..].find('>') {
            Some(end) => {
                plain.push(' ');
                rest = &rest[open + end + 1..];
            }
            None => {
                rest = "";
                break;
            }
        }
    }
    plain.push_str(rest);
    decode_entities(&plain)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

// ---------------------------------------------------------------------
// Numbers and dates
// ---------------------------------------------------------------------

fn non_empty(value: Option<&Value>) -> Option<String> {
    let value = value.and_then(Value::as_str)?;
    let trimmed = value.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}

/// The source's `count`: a finite, non-negative number.
fn count(value: Option<&Value>) -> Option<f64> {
    value
        .and_then(Value::as_f64)
        .filter(|value| value.is_finite() && *value >= 0.0)
}

/// Reads counts like "1,234", "1.2K" and "3M".
fn parse_count(value: &str) -> Option<f64> {
    let bytes = value.as_bytes();
    for start in 0..bytes.len() {
        if !bytes[start].is_ascii_digit() {
            continue;
        }
        let mut end = start;
        while end < bytes.len() && (bytes[end].is_ascii_digit() || bytes[end] == b',') {
            end += 1;
        }
        if end < bytes.len() && bytes[end] == b'.' {
            let mut frac = end + 1;
            while frac < bytes.len() && bytes[frac].is_ascii_digit() {
                frac += 1;
            }
            if frac > end + 1 {
                end = frac;
            }
        }
        let number: f64 = value[start..end].replace(',', "").parse().ok()?;
        let mut after = end;
        while after < bytes.len() && bytes[after].is_ascii_whitespace() {
            after += 1;
        }
        // The optional suffix, then the source's `(?![a-z])`. Without
        // a suffix the expression backtracks its `\s*`, so "21
        // watching" counts and a count glued to a word does not.
        let multiplier = match bytes.get(after) {
            Some(b'k' | b'K') => Some(1e3),
            Some(b'm' | b'M') => Some(1e6),
            Some(b'b' | b'B') => Some(1e9),
            _ => None,
        };
        let counted = match multiplier {
            Some(multiplier) if !bytes.get(after + 1).is_some_and(u8::is_ascii_alphabetic) => {
                number * multiplier
            }
            _ if !bytes.get(end).is_some_and(u8::is_ascii_alphabetic) => number,
            _ => continue,
        };
        return counted.is_finite().then(|| counted.round());
    }
    None
}

/// The follower count in a header or search block: a count, then
/// "follower" or "followers", as the source reads it.
fn follower_count(text: &str) -> Option<f64> {
    let lower = text.to_ascii_lowercase();
    let mut from = 0;
    while let Some(found) = lower[from..].find("follower") {
        let word = from + found;
        // The count right before the word: digits, separators, a
        // decimal point, a suffix letter, and spaces.
        let before = text[..word].trim_end();
        let start = before
            .rfind(|c: char| !(c.is_ascii_digit() || ".,kmbKMB".contains(c)))
            .map_or(0, |index| {
                index + before[index..].chars().next().map_or(1, char::len_utf8)
            });
        if let Some(counted) = parse_count(&before[start..]) {
            return Some(counted);
        }
        from = word + "follower".len();
    }
    None
}

/// Reads durations like "1:09:51" and "4:05".
fn parse_duration(value: Option<&str>) -> Option<f64> {
    let value = value?.trim();
    let parts: Vec<&str> = value.split(':').collect();
    let digits = |part: &str, max: usize| -> Option<f64> {
        ((1..=max).contains(&part.len()) && part.bytes().all(|b| b.is_ascii_digit()))
            .then(|| part.parse().ok())?
    };
    match parts.as_slice() {
        [minutes, seconds] if seconds.len() == 2 => {
            Some(digits(minutes, 2)? * 60.0 + digits(seconds, 2)?)
        }
        [hours, minutes, seconds] if seconds.len() == 2 => {
            Some(digits(hours, 3)? * 3600.0 + digits(minutes, 2)? * 60.0 + digits(seconds, 2)?)
        }
        _ => None,
    }
}

/// Epoch milliseconds for the ISO 8601 forms Rumble emits, such as
/// `2026-11-12T00:30:00+00:00` and `2026-11-10T22:34:42-04:00`.
/// A missing offset reads as UTC, where `Date.parse` would use the
/// local zone for a date-time and UTC for a bare date.
fn date_timestamp(value: Option<&str>) -> Option<i64> {
    let value = value?;
    let (date, time) = match value.split_once(['T', ' ']) {
        Some((date, time)) => (date, Some(time)),
        None => (value, None),
    };
    let mut fields = date.split('-');
    let year: i64 = fields.next()?.parse().ok()?;
    let month: u32 = fields.next()?.parse().ok()?;
    let day: u32 = fields.next()?.parse().ok()?;
    if fields.next().is_some() || !(1..=12).contains(&month) || day == 0 || day > 31 {
        return None;
    }
    let days = days_from_civil(year, month, day);
    let Some(time) = time else {
        return Some(days * 86_400_000);
    };
    let (time, offset_seconds) = split_offset(time)?;
    let mut fields = time.split(':');
    let hour: i64 = fields.next()?.parse().ok()?;
    let minute: i64 = fields.next()?.parse().ok()?;
    let second_field = fields.next().unwrap_or("0");
    if fields.next().is_some() || hour > 24 || minute > 59 {
        return None;
    }
    let (second, millis) = match second_field.split_once('.') {
        Some((second, fraction)) => {
            let digits: String = fraction.chars().take(3).collect();
            let millis: i64 = format!("{digits:0<3}").parse().ok()?;
            (second.parse::<i64>().ok()?, millis)
        }
        None => (second_field.parse::<i64>().ok()?, 0),
    };
    if second > 60 {
        return None;
    }
    let seconds = days * 86_400 + hour * 3600 + minute * 60 + second - offset_seconds;
    Some(seconds * 1000 + millis)
}

fn split_offset(time: &str) -> Option<(&str, i64)> {
    if let Some(time) = time.strip_suffix(['Z', 'z']) {
        return Some((time, 0));
    }
    // The offset sign is the last + or - after the time itself.
    let sign_at = time.rfind(['+', '-']).filter(|at| *at >= 5)?;
    let (time, offset) = time.split_at(sign_at);
    let sign = if offset.starts_with('-') { -1 } else { 1 };
    let offset = offset[1..].replace(':', "");
    if offset.len() != 4 || !offset.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let hours: i64 = offset[..2].parse().ok()?;
    let minutes: i64 = offset[2..].parse().ok()?;
    Some((time, sign * (hours * 3600 + minutes * 60)))
}

/// Days since 1970-01-01 for a civil date (Howard Hinnant's
/// algorithm), so no date dependency is needed.
fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = if year >= 0 { year } else { year - 399 } / 400;
    let year_of_era = year - era * 400;
    let month = i64::from(month);
    let day_of_year =
        (153 * (if month > 2 { month - 3 } else { month + 9 }) + 2) / 5 + i64::from(day) - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

// ---------------------------------------------------------------------
// Page parsing
// ---------------------------------------------------------------------

/// Whether the page links to another page of the same listing, as its
/// pagination does.
fn links_to_page(html: &str, path: &str, page: u32) -> bool {
    for tag_name in ["a", "link"] {
        for (_, tag) in opening_tags(html, tag_name) {
            if !tag.contains("page=") {
                continue;
            }
            let Some(href) = attribute(tag, "href") else {
                continue;
            };
            let Some(address) = parse_address(&href, Some(&origin_address())) else {
                continue;
            };
            if !RUMBLE_HOSTS.contains(&address.host.as_str())
                || !address.path.eq_ignore_ascii_case(path)
            {
                continue;
            }
            let linked = address.query.as_deref().and_then(|query| {
                query.split('&').find_map(|pair| {
                    pair.split_once('=')
                        .filter(|(name, _)| *name == "page")
                        .map(|(_, value)| value.to_owned())
                })
            });
            if linked.as_deref() == Some(page.to_string().as_str()) {
                return true;
            }
        }
    }
    false
}

/// A channel page's header, the source's `parseChannelPage`.
pub fn parse_channel_page(html: &str, id: &str) -> Channel {
    // Rumble redirects channel addresses in other letter case to the
    // canonical one, so the ID takes its case and matches the IDs in
    // search results.
    let canonical = opening_tags(html, "link")
        .into_iter()
        .find(|(_, tag)| {
            attribute(tag, "rel").is_some_and(|rel| {
                rel.strip_prefix("canonical").is_some_and(|rest| {
                    !rest.starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_')
                })
            })
        })
        .and_then(|(_, tag)| channel_id_from_link(attribute(tag, "href").as_deref()));
    let channel_id = match canonical {
        Some(canonical) if canonical.eq_ignore_ascii_case(id) => canonical,
        _ => id.to_owned(),
    };

    let header_start = opening_tags(html, "div")
        .into_iter()
        .find_map(|(start, tag)| {
            attribute(tag, "class")
                .is_some_and(|class| {
                    class
                        .strip_prefix("channel-header--container")
                        .is_some_and(|rest| {
                            !rest.starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_')
                        })
                })
                .then_some(start)
        });
    let header = match header_start {
        Some(start) => {
            let end = html[start..]
                .find("<section")
                .map_or_else(|| (start + 30_000).min(html.len()), |found| start + found);
            let mut end = end.min(html.len());
            while !html.is_char_boundary(end) {
                end -= 1;
            }
            &html[start..end]
        }
        None => "",
    };
    let heading = opening_tags(header, "h1").first().map(|(start, tag)| {
        let content_start = start + tag.len();
        let content_end = header[content_start..]
            .to_ascii_lowercase()
            .find("</h1")
            .map_or(header.len(), |found| content_start + found);
        text(&header[content_start..content_end])
    });
    let avatar = image_url(
        element(header, "img", "channel-header--img")
            .and_then(|(tag, _)| attribute(tag, "src"))
            .as_deref(),
    );
    let banner = image_url(
        element(header, "img", "channel-header--backsplash-img")
            .and_then(|(tag, _)| attribute(tag, "src"))
            .as_deref(),
    );
    Channel {
        name: heading
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| channel_id.split('/').nth(1).unwrap_or("").to_owned()),
        url: format!("{ORIGIN}/{channel_id}"),
        id: channel_id,
        avatar: (!avatar.is_empty()).then_some(avatar),
        banner: (!banner.is_empty()).then_some(banner),
        description: None,
        follower_count: follower_count(&text(header)),
    }
}

/// One entry of a channel page's video list, the source's
/// `parseListedVideo`.
fn parse_listed_video(video: &Value, channel: &Channel, now_ms: i64) -> Option<Item> {
    if !video.is_object() {
        return None;
    }
    if let Some(object_type) = video.get("object_type") {
        if object_type.as_str() != Some("video") {
            return None;
        }
    }
    let (id, url) = parse_video_link(video.get("url"))
        .or_else(|| parse_video_link(video.get("relative_url")))?;
    // Channel pages can list videos of other channels, such as reposts.
    let by = video.get("by");
    let by_link = non_empty(by.and_then(|by| by.get("url")))
        .or_else(|| non_empty(by.and_then(|by| by.get("relative_url"))));
    let by_id = channel_id_from_link(by_link.as_deref());
    let own = by_id
        .as_deref()
        .is_none_or(|by_id| by_id.eq_ignore_ascii_case(&channel.id));
    let status = video.get("livestream_status").and_then(Value::as_f64);
    let is_live = status == Some(LIVE_STATUS_LIVE);
    let scheduled = date_timestamp(video.get("live_datetime").and_then(Value::as_str))
        .or_else(|| date_timestamp(video.get("upload_date").and_then(Value::as_str)));
    let is_upcoming = !is_live
        && status == Some(LIVE_STATUS_UPCOMING)
        && scheduled.is_some_and(|scheduled| scheduled > now_ms);
    let by_name = non_empty(by.and_then(|by| by.get("name")));
    Some(Item {
        title: non_empty(video.get("title")).unwrap_or_else(|| id.clone()),
        author: if own && !channel.name.is_empty() {
            channel.name.clone()
        } else {
            by_name.unwrap_or_default()
        },
        channel_id: if own {
            channel.id.clone()
        } else {
            by_id.unwrap_or_default()
        },
        thumbnail: image_url(video.get("thumb").and_then(Value::as_str)),
        published: if is_upcoming {
            scheduled
        } else {
            date_timestamp(video.get("upload_date").and_then(Value::as_str))
        },
        // A zero duration is left out, as the source's truthiness does.
        duration: if is_live || is_upcoming {
            None
        } else {
            count(video.get("duration")).filter(|duration| *duration != 0.0)
        },
        view_count: count(video.get(if is_live { "watching_now" } else { "views" })),
        is_live,
        is_upcoming,
        id,
        url,
    })
}

/// Rumble's notice for a channel without videos, in each language its
/// pages come in. Other languages get the English one. If Rumble
/// changes the notice, empty channels fail until this is updated,
/// which keeps their items, rather than a changed page emptying
/// channels that have videos.
const EMPTY_CHANNEL_NOTICES: [&str; 5] = [
    "No videos found",
    "Keine Videos gefunden",
    "No se han encontrado vídeos",
    "Aucune vidéo trouvée",
    "Nenhum vídeo encontrado",
];

/// The videos of a channel page. They're in JSON for the page's video
/// grids, which the page renders in the browser. A page without a
/// grid that can be read is an error, unless it shows an empty
/// channel, so a changed page doesn't count as a channel without
/// videos.
pub fn parse_channel_videos(html: &str, channel: &Channel, now_ms: i64) -> Result<Vec<Item>> {
    let mut items: Vec<Item> = Vec::new();
    let mut grids = 0;
    let mut read_grids = 0;
    for (start, tag) in opening_tags(html, "rum-videos-grid") {
        let after = &html[start + tag.len()..];
        let after = after.trim_start();
        let Some(script) = opening_tags(after, "script").first().copied() else {
            continue;
        };
        if script.0 != 0 {
            continue;
        }
        grids += 1;
        let json_start = script.1.len();
        let Some(json_end) = after[json_start..].to_ascii_lowercase().find("</script") else {
            continue;
        };
        let Ok(parsed) = serde_json::from_str::<Value>(&after[json_start..json_start + json_end])
        else {
            continue;
        };
        let Some(videos) = parsed.get("items").and_then(Value::as_array) else {
            continue;
        };
        read_grids += 1;
        for video in videos {
            if let Some(item) = parse_listed_video(video, channel, now_ms) {
                if !items.iter().any(|seen| seen.id == item.id) {
                    items.push(item);
                }
            }
        }
    }
    // Empty channels have only Rumble's notice in their listing.
    let listing = opening_tags(html, "section")
        .into_iter()
        .find_map(|(start, tag)| {
            let class = attribute(tag, "class")?;
            let at = class.find("channel-listing__container")?;
            let boundary =
                |c: Option<char>| c.is_none_or(|c| !(c.is_ascii_alphanumeric() || c == '_'));
            (boundary(class[..at].chars().next_back())
                && boundary(
                    class[at + "channel-listing__container".len()..]
                        .chars()
                        .next(),
                ))
            .then(|| {
                let content_start = start + tag.len();
                let content_end = html[content_start..]
                    .to_ascii_lowercase()
                    .find("</section")
                    .map_or(html.len(), |found| content_start + found);
                &html[content_start..content_end]
            })
        });
    let is_empty_channel = grids == 0
        && listing.is_some_and(|listing| {
            !listing.contains('<') && EMPTY_CHANNEL_NOTICES.contains(&text(listing).as_str())
        });
    if read_grids == 0 && !is_empty_channel {
        return Err(Error::NoReadableVideos);
    }
    Ok(items)
}

fn parse_channel_video_page(html: &str, channel: &Channel, page: u32, now_ms: i64) -> Result<Page> {
    Ok(Page {
        results: parse_channel_videos(html, channel, now_ms)?
            .into_iter()
            .map(SearchResult::Item)
            .collect(),
        continuation: links_to_page(html, &format!("/{}", channel.id), page + 1)
            .then(|| (page + 1).to_string()),
    })
}

/// One video search result block.
fn parse_video_result(block: &str) -> Option<Item> {
    let (id, url) = opening_tags(block, "a")
        .into_iter()
        .find_map(|(_, tag)| parse_video_href(attribute(tag, "href").as_deref()?))?;
    let classes = class_names(block);
    let is_live =
        classes.contains("video-item--live") || classes.contains("video-item--img-wrapper--live");
    let is_upcoming = !is_live
        && (classes.contains("video-item--upcoming")
            || classes.contains("video-item--img-wrapper--upcoming"));
    let image = element(block, "img", "video-item--img").map(|(tag, _)| tag);
    let heading = element(block, "h3", "video-item--title");
    let by_link = element(block, "a", "video-item--by-a");
    let views = element(block, "div", "video-item--views");
    let watching = element(block, "span", "video-item--watching");
    let counted = if is_live && watching.is_some() {
        watching
    } else {
        views
    };
    Some(Item {
        title: heading
            .map(|(_, content)| text(content))
            .filter(|title| !title.is_empty())
            .or_else(|| {
                image
                    .and_then(|tag| attribute(tag, "alt"))
                    .filter(|alt| !alt.trim().is_empty())
                    .map(|alt| alt.trim().to_owned())
            })
            .unwrap_or_else(|| id.clone()),
        author: by_link.map_or_else(String::new, |(_, content)| text(content)),
        channel_id: channel_id_from_link(
            by_link
                .and_then(|(tag, _)| attribute(tag, "href"))
                .as_deref(),
        )
        .unwrap_or_default(),
        thumbnail: image_url(image.and_then(|tag| attribute(tag, "src")).as_deref()),
        published: date_timestamp(
            opening_tags(block, "time")
                .first()
                .and_then(|(_, tag)| attribute(tag, "datetime"))
                .as_deref(),
        ),
        duration: if is_live || is_upcoming {
            None
        } else {
            parse_duration(
                element(block, "span", "video-item--duration")
                    .and_then(|(tag, _)| attribute(tag, "data-value"))
                    .as_deref(),
            )
            .filter(|duration| *duration != 0.0)
        },
        view_count: parse_count(&text(counted.map_or("", |(_, content)| content))),
        is_live,
        is_upcoming,
        id,
        url,
    })
}

/// Video search results, the source's `parseVideoResults`.
pub fn parse_video_results(html: &str) -> Vec<SearchResult> {
    let mut results: Vec<SearchResult> = Vec::new();
    for (start, tag) in opening_tags(html, "article") {
        if !has_class(tag, "video-item") {
            continue;
        }
        let content_start = start + tag.len();
        let content_end = html[content_start..]
            .to_ascii_lowercase()
            .find("</article")
            .map_or(html.len(), |found| content_start + found);
        if let Some(item) = parse_video_result(&html[content_start..content_end]) {
            let seen = results
                .iter()
                .any(|result| matches!(result, SearchResult::Item(seen) if seen.id == item.id));
            if !seen {
                results.push(SearchResult::Item(item));
            }
        }
    }
    results
}

/// Channel search results. Avatars are background images of classes
/// like `user-image--img--id-0`, defined in the page's styles.
pub fn parse_channel_results(html: &str) -> Vec<SearchResult> {
    let mut avatars: HashMap<String, String> = HashMap::new();
    let mut from = 0;
    while let Some(found) = html[from..].find(".user-image--img--id-") {
        let key_start = from + found + ".user-image--img--id-".len();
        let key_end = html[key_start..]
            .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '-'))
            .map_or(html.len(), |end| key_start + end);
        let key = &html[key_start..key_end];
        let rest = html[key_end..].trim_start();
        let url = rest
            .strip_prefix('{')
            .map(str::trim_start)
            .and_then(|rest| rest.strip_prefix("background-image:"))
            .map(str::trim_start)
            .and_then(|rest| rest.strip_prefix("url("))
            .map(str::trim_start)
            .map(|rest| rest.trim_start_matches(['"', '\'']))
            .and_then(|rest| {
                let end = rest
                    .find(['"', '\'', ')'])
                    .or_else(|| rest.find(char::is_whitespace))?;
                Some(&rest[..end])
            });
        if let Some(url) = url {
            avatars.insert(key.to_owned(), image_url(Some(url)));
        }
        from = key_end.max(from + found + 1);
    }

    let mut results: Vec<SearchResult> = Vec::new();
    for (start, tag) in opening_tags(html, "article") {
        let content_start = start + tag.len();
        let content_end = html[content_start..]
            .to_ascii_lowercase()
            .find("</article")
            .map_or(html.len(), |found| content_start + found);
        let block = &html[start..content_end];
        let Some(id) = opening_tags(block, "a")
            .into_iter()
            .find_map(|(_, tag)| channel_id_from_link(attribute(tag, "href").as_deref()))
        else {
            continue;
        };
        let seen = results
            .iter()
            .any(|result| matches!(result, SearchResult::Channel(seen) if seen.id == id));
        if seen {
            continue;
        }
        let heading = opening_tags(block, "h3").first().map(|(start, tag)| {
            let content_start = start + tag.len();
            let content_end = block[content_start..]
                .to_ascii_lowercase()
                .find("</h3")
                .map_or(block.len(), |found| content_start + found);
            text(&block[content_start..content_end])
        });
        let paragraph = opening_tags(block, "p").first().map(|(start, tag)| {
            let content_start = start + tag.len();
            let content_end = block[content_start..]
                .to_ascii_lowercase()
                .find("</p")
                .map_or(block.len(), |found| content_start + found);
            text(&block[content_start..content_end])
        });
        let avatar = block
            .find("user-image--img--id-")
            .map(|at| &block[at + "user-image--img--id-".len()..])
            .and_then(|rest| {
                let end = rest
                    .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '-'))
                    .unwrap_or(rest.len());
                avatars.get(&rest[..end]).cloned()
            })
            .filter(|avatar| !avatar.is_empty());
        results.push(SearchResult::Channel(Channel {
            name: heading
                .filter(|name| !name.is_empty())
                .unwrap_or_else(|| id.split('/').nth(1).unwrap_or("").to_owned()),
            url: format!("{ORIGIN}/{id}"),
            id,
            avatar,
            banner: None,
            description: paragraph.filter(|description| !description.is_empty()),
            follower_count: follower_count(&text(block)),
        }));
    }
    results
}

// ---------------------------------------------------------------------
// Requests
// ---------------------------------------------------------------------

/// `None` for continuations this module didn't make.
fn page_number(continuation: Option<&str>) -> Option<u32> {
    let Some(continuation) = continuation else {
        return Some(1);
    };
    if continuation.is_empty()
        || continuation.len() > 5
        || !continuation.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    let page: u32 = continuation.parse().ok()?;
    (2..=MAX_PAGE).contains(&page).then_some(page)
}

/// `URLSearchParams` encoding, as the source's search URL is built:
/// space as `+`, everything outside `[A-Za-z0-9*-._]` percent-encoded.
fn encode_query(value: &str) -> String {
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

/// Whether a response asks for a browser check: Cloudflare marks its
/// challenges with a header, and its challenge pages name it in their
/// head. Only the start of a failed page is read for that. Public for
/// the shell session, whose `challenge` flag must name the same
/// answers this module would refuse, or a challenged home page
/// without the header never opens the challenge window.
pub fn is_browser_check(status: u16, headers: &[(String, String)], body: &str) -> bool {
    let header = |name: &str| {
        headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    };
    if header("cf-mitigated") == Some("challenge") {
        return true;
    }
    if (200..300).contains(&status)
        || !header("content-type").is_some_and(|content_type| content_type.contains("text/html"))
    {
        return false;
    }
    has_challenge_markers(body)
}

/// Cloudflare challenge markers in a page head, wherever the page
/// arrived with a success status or not.
fn has_challenge_markers(body: &str) -> bool {
    let mut prefix_end = CHALLENGE_PREFIX_BYTES.min(body.len());
    while !body.is_char_boundary(prefix_end) {
        prefix_end -= 1;
    }
    let prefix = body[..prefix_end].to_ascii_lowercase();
    prefix.contains("challenges.cloudflare.com")
        || prefix.contains("_cf_chl_opt")
        || prefix.contains("<title>just a moment...</title>")
}

/// Loads a page, or `None` when Rumble doesn't know it.
fn request_page(transport: &dyn Transport, url: &str) -> Result<Option<String>> {
    if !is_allowed_url(url) {
        return Err(Error::DisallowedHost);
    }
    // Manual redirects: the wrapper below re-checks every hop
    // against the Rumble allowlist, which only works if the
    // transport hands the 3xx back instead of following it.
    let request = Request::get(url)
        .header("Accept", "text/html")
        .timeout(REQUEST_TIMEOUT)
        .manual_redirects();
    let headed = transport
        .send_with_headers(&request)
        .map_err(|error| match error {
            http::Error::Timeout => Error::Timeout,
            http::Error::Http { status, .. } | http::Error::InvalidJson { status, .. } => {
                Error::Http { status }
            }
            http::Error::Network(_) | http::Error::TooLarge => Error::Network,
        })?;
    let declared_too_large = headed
        .header("content-length")
        .and_then(|length| length.trim().parse::<usize>().ok())
        .is_some_and(|length| length > MAX_HTML_BYTES);
    let response = headed.response;
    if is_browser_check(response.status, &headed.headers, &response.body) {
        return Err(Error::BrowserCheck);
    }
    if declared_too_large || response.body.len() > MAX_HTML_BYTES {
        return Err(Error::TooLarge);
    }
    if response.status == 404 {
        return Ok(None);
    }
    if !response.ok() {
        return Err(Error::Http {
            status: response.status,
        });
    }
    Ok(Some(response.body))
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_millis() as i64)
}

// ---------------------------------------------------------------------
// The anonymous cookie session
// ---------------------------------------------------------------------

/// Redirects followed per request, the source's `MAX_REDIRECTS`.
pub const MAX_REDIRECTS: u32 = 10;
/// Cookies kept at once. The source's Electron session bounds its
/// store itself; a Rumble session needs a handful, and the cap keeps
/// a hostile or broken endpoint from growing it without bound. The
/// oldest cookie goes first when a new one needs the room.
pub const MAX_SESSION_COOKIES: usize = 50;
/// Largest cookie kept, name and value together, the size RFC 6265
/// asks user agents to support. Cloudflare's cookies are far below
/// it. A larger one is dropped, not truncated.
pub const MAX_COOKIE_BYTES: usize = 4096;
/// Largest total of kept cookie names and values.
pub const MAX_SESSION_COOKIE_BYTES: usize = 32 * 1024;
/// Longest `Set-Cookie` header read, and most read per response, so
/// parsing stays bounded whatever the endpoint sends.
const MAX_SET_COOKIE_BYTES: usize = 8192;
const MAX_SET_COOKIES_PER_RESPONSE: usize = 64;
/// Longest lifetime kept, whatever `Max-Age` or `Expires` asks for.
const MAX_COOKIE_LIFETIME_MS: i64 = 400 * 24 * 60 * 60 * 1000;

/// One kept cookie. No `Debug`: values never reach a log, an error,
/// or a debug print.
struct Cookie {
    name: String,
    value: String,
    /// Lowercase host the cookie belongs to.
    domain: String,
    /// Set without a `Domain` attribute: only that exact host.
    host_only: bool,
    path: String,
    secure: bool,
    /// Epoch milliseconds; `None` is a session cookie, kept while
    /// the session lives and never written to disk.
    expires: Option<i64>,
    /// Insertion order, for eviction and send order.
    seq: u64,
}

#[derive(Default)]
struct CookieJar {
    cookies: Vec<Cookie>,
    next_seq: u64,
}

/// The Rumble session of `fetchRumblePage`: wraps a transport, keeps
/// the cookies Rumble sets, sends them on later requests, and
/// follows redirects manually so a redirect can set the cookie the
/// next hop needs, as Cloudflare's redirect back to the same page
/// does. Redirects may only lead to other Rumble pages.
///
/// The wrapped transport must surface redirect responses and
/// `Set-Cookie` headers instead of following redirects itself (for
/// ureq, `max_redirects(0)`). Cookies live in memory only, are sent
/// only to Rumble hosts, and are stripped from the headers handed
/// back, so they cannot leak into a caller's logs. A `Cookie`
/// header on the caller's request is replaced, never forwarded: the
/// session owns it, as the source's session fetch ignores renderer
/// headers.
pub struct SessionTransport<T> {
    inner: T,
    jar: Mutex<CookieJar>,
}

impl<T> SessionTransport<T> {
    pub fn new(inner: T) -> Self {
        Self {
            inner,
            jar: Mutex::new(CookieJar::default()),
        }
    }

    pub fn inner(&self) -> &T {
        &self.inner
    }

    /// Seeds the jar from the shell webview's session store: the
    /// cookies that store holds for `url`, each in `Set-Cookie`
    /// form, as the challenge window earned them passing
    /// Cloudflare's check in the shared app session. They go
    /// through the same store path as a response's `Set-Cookie`
    /// headers, so the domain scope, caps, and expiry rules are
    /// identical and a cookie scoped outside Rumble is dropped,
    /// never sent. Returns whether `url` is a Rumble page at
    /// all; anything else imports nothing. Values are never
    /// logged or echoed, here or in the headers handed back.
    pub fn import_session_cookies(&self, url: &str, set_cookie_headers: &[String]) -> bool {
        let Some(address) = parse_address(url, None).filter(is_rumble_page) else {
            return false;
        };
        let headers: Vec<(String, String)> = set_cookie_headers
            .iter()
            .map(|value| ("Set-Cookie".to_owned(), value.clone()))
            .collect();
        self.lock_jar().store(&address, &headers, now_ms());
        true
    }

    fn lock_jar(&self) -> std::sync::MutexGuard<'_, CookieJar> {
        // A poisoned lock still holds a usable jar; refusing every
        // later request over one panicked holder helps nobody.
        self.jar.lock().unwrap_or_else(|error| error.into_inner())
    }
}

impl<T> fmt::Debug for SessionTransport<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SessionTransport")
            .field("cookies", &self.lock_jar().cookies.len())
            .finish_non_exhaustive()
    }
}

/// A page the session may load, the source's `rumblePageUrl`: https
/// on `rumble.com` or one subdomain label of it, no port, no
/// credentials.
fn is_rumble_page(address: &Address) -> bool {
    if address.scheme != "https" || address.port.is_some() || address.has_credentials {
        return false;
    }
    match address.host.strip_suffix(".rumble.com") {
        Some(label) => {
            !label.is_empty()
                && label
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        }
        None => address.host == "rumble.com",
    }
}

fn domain_matches(host: &str, domain: &str) -> bool {
    host == domain
        || host
            .strip_suffix(domain)
            .is_some_and(|prefix| prefix.ends_with('.'))
}

fn path_matches(request_path: &str, cookie_path: &str) -> bool {
    request_path == cookie_path
        || (request_path.starts_with(cookie_path)
            && (cookie_path.ends_with('/')
                || request_path.as_bytes().get(cookie_path.len()) == Some(&b'/')))
}

/// The path a cookie without a `Path` attribute belongs to, RFC 6265
/// section 5.1.4.
fn default_cookie_path(request_path: &str) -> String {
    match request_path.rfind('/') {
        Some(0) | None => "/".to_owned(),
        Some(at) => request_path[..at].to_owned(),
    }
}

/// Epoch milliseconds for an `Expires` date in IMF-fixdate form, the
/// form Cloudflare sends. Other date forms read as no expiry.
fn expires_timestamp(value: &str) -> Option<i64> {
    let value = value.trim();
    let value = value.split_once(", ").map_or(value, |(_, rest)| rest);
    let mut fields = value.split_whitespace();
    let day: u32 = fields.next()?.parse().ok()?;
    let month = match fields.next()? {
        "Jan" => 1,
        "Feb" => 2,
        "Mar" => 3,
        "Apr" => 4,
        "May" => 5,
        "Jun" => 6,
        "Jul" => 7,
        "Aug" => 8,
        "Sep" => 9,
        "Oct" => 10,
        "Nov" => 11,
        "Dec" => 12,
        _ => return None,
    };
    let year: i64 = fields.next()?.parse().ok()?;
    let mut time = fields.next()?.split(':');
    let hour: i64 = time.next()?.parse().ok()?;
    let minute: i64 = time.next()?.parse().ok()?;
    let second: i64 = time.next()?.parse().ok()?;
    if !(1..=31).contains(&day) || hour > 23 || minute > 59 || second > 60 {
        return None;
    }
    let days = days_from_civil(year, month, day);
    Some(((days * 24 + hour) * 60 + minute) * 60_000 + second * 1000)
}

impl CookieJar {
    /// The `Cookie` header for a request, longest path first, then
    /// oldest first. Expired cookies are dropped on the way.
    fn header_for(&mut self, address: &Address, now: i64) -> Option<String> {
        self.cookies
            .retain(|cookie| cookie.expires.is_none_or(|expires| expires > now));
        let mut sending: Vec<&Cookie> = self
            .cookies
            .iter()
            .filter(|cookie| {
                let domain = if cookie.host_only {
                    address.host == cookie.domain
                } else {
                    domain_matches(&address.host, &cookie.domain)
                };
                domain
                    && path_matches(&address.path, &cookie.path)
                    && (!cookie.secure || address.scheme == "https")
            })
            .collect();
        sending.sort_by(|a, b| b.path.len().cmp(&a.path.len()).then(a.seq.cmp(&b.seq)));
        if sending.is_empty() {
            return None;
        }
        Some(
            sending
                .iter()
                .map(|cookie| format!("{}={}", cookie.name, cookie.value))
                .collect::<Vec<_>>()
                .join("; "),
        )
    }

    /// Keeps what a response set, under the caps. Anything malformed,
    /// oversized, or scoped outside Rumble is dropped, as a browser
    /// drops it; an expired cookie deletes the one it names.
    fn store(&mut self, address: &Address, headers: &[(String, String)], now: i64) {
        for (_, header) in headers
            .iter()
            .filter(|(name, _)| name.eq_ignore_ascii_case("set-cookie"))
            .take(MAX_SET_COOKIES_PER_RESPONSE)
        {
            if header.len() > MAX_SET_COOKIE_BYTES {
                continue;
            }
            let mut segments = header.split(';');
            let Some((name, value)) = segments.next().and_then(|pair| pair.split_once('=')) else {
                continue;
            };
            let name = name.trim();
            let value = value.trim();
            let value = value
                .strip_prefix('"')
                .and_then(|value| value.strip_suffix('"'))
                .unwrap_or(value);
            let name_ok = !name.is_empty()
                && name.bytes().all(|b| {
                    b.is_ascii_alphanumeric()
                        || matches!(
                            b,
                            b'!' | b'#'
                                | b'$'
                                | b'%'
                                | b'&'
                                | b'\''
                                | b'*'
                                | b'+'
                                | b'-'
                                | b'.'
                                | b'^'
                                | b'_'
                                | b'`'
                                | b'|'
                                | b'~'
                        )
                });
            // No controls, spaces, or separators: the value goes back
            // out in a header exactly as stored.
            let value_ok = value
                .bytes()
                .all(|b| (0x21..=0x7e).contains(&b) && !matches!(b, b'"' | b';' | b'\\'));
            if !name_ok || !value_ok {
                continue;
            }

            let mut domain = None;
            let mut path = None;
            let mut max_age = None;
            let mut expires = None;
            let mut secure = false;
            for attribute in segments {
                let (key, attribute_value) = match attribute.split_once('=') {
                    Some((key, value)) => (key.trim(), value.trim()),
                    None => (attribute.trim(), ""),
                };
                match key.to_ascii_lowercase().as_str() {
                    "domain" => domain = Some(attribute_value),
                    "path" => path = Some(attribute_value),
                    "max-age" => max_age = attribute_value.parse::<i64>().ok(),
                    "expires" => expires = expires_timestamp(attribute_value),
                    "secure" => secure = true,
                    _ => {}
                }
            }

            let (domain, host_only) = match domain {
                Some(domain) => {
                    let domain = domain
                        .strip_prefix('.')
                        .unwrap_or(domain)
                        .to_ascii_lowercase();
                    // Only Rumble's own domain: `Domain=com` matches
                    // the request host too, and this session must
                    // never carry a cookie scoped wider than Rumble.
                    let own = domain == "rumble.com" || domain.ends_with(".rumble.com");
                    if !own || !domain_matches(&address.host, &domain) {
                        continue;
                    }
                    (domain, false)
                }
                None => (address.host.clone(), true),
            };
            let path = match path {
                Some(path) if path.starts_with('/') => path.to_owned(),
                _ => default_cookie_path(&address.path),
            };
            // The name prefixes a browser enforces.
            let lower_name = name.to_ascii_lowercase();
            if lower_name.starts_with("__secure-") && !secure {
                continue;
            }
            if lower_name.starts_with("__host-") && (!secure || path != "/" || !host_only) {
                continue;
            }

            let expires = match max_age {
                Some(max_age) => Some(
                    now.saturating_add(
                        max_age
                            .saturating_mul(1000)
                            .clamp(-MAX_COOKIE_LIFETIME_MS, MAX_COOKIE_LIFETIME_MS),
                    ),
                ),
                None => expires.map(|expires| expires.min(now + MAX_COOKIE_LIFETIME_MS)),
            };
            self.cookies.retain(|cookie| {
                !(cookie.name == name && cookie.domain == domain && cookie.path == path)
            });
            if expires.is_some_and(|expires| expires <= now)
                || name.len() + value.len() > MAX_COOKIE_BYTES
            {
                continue;
            }
            let size = name.len() + value.len();
            loop {
                let total: usize = self
                    .cookies
                    .iter()
                    .map(|cookie| cookie.name.len() + cookie.value.len())
                    .sum();
                if self.cookies.len() < MAX_SESSION_COOKIES
                    && total + size <= MAX_SESSION_COOKIE_BYTES
                {
                    break;
                }
                let oldest = self
                    .cookies
                    .iter()
                    .enumerate()
                    .min_by_key(|(_, cookie)| cookie.seq)
                    .map(|(index, _)| index);
                match oldest {
                    Some(index) => {
                        self.cookies.remove(index);
                    }
                    None => break,
                }
            }
            let seq = self.next_seq;
            self.next_seq += 1;
            self.cookies.push(Cookie {
                name: name.to_owned(),
                value: value.to_owned(),
                domain,
                host_only,
                path,
                secure,
                expires,
                seq,
            });
        }
    }
}

impl<T: Transport> SessionTransport<T> {
    fn exchange(
        &self,
        request: &Request,
    ) -> std::result::Result<http::ResponseWithHeaders, http::Error> {
        let mut current = request.clone();
        // The whole chain shares the caller's budget, as the source's
        // one timer covers its redirects.
        let deadline = request.timeout.map(|timeout| Instant::now() + timeout);
        let mut redirects = 0;
        loop {
            let address = parse_address(&current.url, None)
                .filter(is_rumble_page)
                .ok_or_else(|| http::Error::Network("not a Rumble page".to_owned()))?;
            let mut hop = current.clone();
            hop.headers
                .retain(|(name, _)| !name.eq_ignore_ascii_case("cookie"));
            if let Some(cookie) = self.lock_jar().header_for(&address, now_ms()) {
                hop.headers.push(("Cookie".to_owned(), cookie));
            }
            if let Some(deadline) = deadline {
                let remaining = deadline.saturating_duration_since(Instant::now());
                if remaining.is_zero() {
                    return Err(http::Error::Timeout);
                }
                hop.timeout = Some(remaining);
            }
            let mut headed = self.inner.send_with_headers(&hop)?;
            self.lock_jar().store(&address, &headed.headers, now_ms());

            let location = headed.header("location").map(str::to_owned);
            let is_redirect = matches!(headed.response.status, 301 | 302 | 303 | 307 | 308);
            let Some(location) = location.filter(|_| is_redirect) else {
                // Kept cookies are the session's, not the caller's:
                // they stay out of headers a caller might log.
                headed
                    .headers
                    .retain(|(name, _)| !name.eq_ignore_ascii_case("set-cookie"));
                return Ok(headed);
            };
            redirects += 1;
            if redirects > MAX_REDIRECTS {
                return Err(http::Error::Network("too many redirects".to_owned()));
            }
            let target = parse_address(&location, Some(&address))
                .filter(is_rumble_page)
                .ok_or_else(|| http::Error::Network("redirect left Rumble".to_owned()))?;
            let mut url = format!("https://{}{}", target.host, target.path);
            if let Some(query) = &target.query {
                url.push('?');
                url.push_str(query);
            }
            current.url = url;
            // A 303, and a 301 or 302 answering a POST, continue as
            // a GET without the body, as `fetch` follows them.
            if headed.response.status == 303
                || (matches!(headed.response.status, 301 | 302)
                    && current.method == http::Method::Post)
            {
                current.method = http::Method::Get;
                current.body = None;
                current.headers.retain(|(name, _)| {
                    !name.eq_ignore_ascii_case("content-type")
                        && !name.eq_ignore_ascii_case("content-length")
                });
            }
        }
    }
}

impl<T: Transport> Transport for SessionTransport<T> {
    fn send(&self, request: &Request) -> std::result::Result<http::Response, http::Error> {
        Ok(self.exchange(request)?.response)
    }

    fn send_with_headers(
        &self,
        request: &Request,
    ) -> std::result::Result<http::ResponseWithHeaders, http::Error> {
        self.exchange(request)
    }
}

/// The source's `getChannel`: `None` for an ID that is not a channel
/// ID or a channel Rumble doesn't know.
pub fn get_channel(transport: &dyn Transport, id: &str) -> Result<Option<Channel>> {
    if !is_channel_id(id) {
        return Ok(None);
    }
    let html = request_page(transport, &format!("{ORIGIN}/{id}"))?;
    Ok(html.map(|html| parse_channel_page(&html, id)))
}

/// The channel's main page, since its videos tab leaves out live
/// streams and recorded broadcasts.
pub fn get_channel_page(
    transport: &dyn Transport,
    channel: &Channel,
    tab: ChannelTab,
    continuation: Option<&str>,
) -> Result<Page> {
    let Some(page) = page_number(continuation) else {
        return Ok(empty_page());
    };
    if tab != ChannelTab::Videos || !is_channel_id(&channel.id) {
        return Ok(empty_page());
    }
    // Pages after the last one are missing.
    let url = if page > 1 {
        format!("{ORIGIN}/{}?page={page}", channel.id)
    } else {
        format!("{ORIGIN}/{}", channel.id)
    };
    match request_page(transport, &url)? {
        Some(html) => parse_channel_video_page(&html, channel, page, now_ms()),
        None => Ok(empty_page()),
    }
}

/// The channel's page also lists its first videos, so one response
/// gives both. Videos that fail to parse leave the channel shown,
/// with the page result carrying the error to retry, as the source's
/// separate page promise does.
pub fn get_channel_with_page(
    transport: &dyn Transport,
    id: &str,
    tab: ChannelTab,
) -> Result<Option<(Channel, Result<Page>)>> {
    if !is_channel_id(id) {
        return Ok(None);
    }
    let Some(html) = request_page(transport, &format!("{ORIGIN}/{id}"))? else {
        return Ok(None);
    };
    let channel = parse_channel_page(&html, id);
    let page = if tab == ChannelTab::Videos {
        parse_channel_video_page(&html, &channel, 1, now_ms())
    } else {
        Ok(empty_page())
    };
    Ok(Some((channel, page)))
}

/// The newest items for the subscription feed, the live stream first.
pub fn get_latest_items(transport: &dyn Transport, channel: &Channel) -> Result<Vec<Item>> {
    let page = get_channel_page(transport, channel, ChannelTab::Videos, None)?;
    let mut items: Vec<Item> = page
        .results
        .into_iter()
        .filter_map(|result| match result {
            SearchResult::Item(item) => Some(item),
            SearchResult::Channel(_) => None,
        })
        .collect();
    // Live streams keep the date they were created, which can be
    // years ago.
    items.sort_by(|a, b| {
        b.is_live
            .cmp(&a.is_live)
            .then_with(|| b.published.unwrap_or(0).cmp(&a.published.unwrap_or(0)))
    });
    Ok(items)
}

/// Video or channel search, the source's `search`.
pub fn search(
    transport: &dyn Transport,
    query: &str,
    search_type: SearchType,
    continuation: Option<&str>,
) -> Result<Page> {
    let path = match search_type {
        SearchType::Videos => "/search/video",
        SearchType::Channels => "/search/channel",
        _ => return Ok(empty_page()),
    };
    let Some(page) = page_number(continuation) else {
        return Ok(empty_page());
    };
    let terms = query.trim();
    if terms.is_empty() {
        return Ok(empty_page());
    }
    let mut url = format!("{ORIGIN}{path}?q={}", encode_query(terms));
    if page > 1 {
        url.push_str(&format!("&page={page}"));
    }
    let Some(html) = request_page(transport, &url)? else {
        return Ok(empty_page());
    };
    Ok(Page {
        results: if search_type == SearchType::Videos {
            parse_video_results(&html)
        } else {
            parse_channel_results(&html)
        },
        continuation: links_to_page(&html, path, page + 1).then(|| (page + 1).to_string()),
    })
}

/// One trending page body, read with the same `video-item` blocks as
/// video search. A challenge page served with a success status is
/// [`Error::BrowserCheck`], never an empty list; a readable page
/// with no blocks is an empty list. `page` is the 1-based page the
/// body came from, for its continuation.
pub fn parse_trending_page(html: &str, page: u32) -> Result<Page> {
    if html.len() > MAX_HTML_BYTES {
        return Err(Error::TooLarge);
    }
    let results = parse_video_results(html);
    if results.is_empty() && has_challenge_markers(html) {
        return Err(Error::BrowserCheck);
    }
    let continuation = page
        .checked_add(1)
        .filter(|next| *next <= MAX_PAGE)
        .filter(|next| links_to_page(html, "/videos", *next))
        .map(|next| next.to_string());
    Ok(Page {
        results,
        continuation,
    })
}

/// Trending videos, Rumble's own public Trending list: most viewed
/// today, at `/videos?sort=views&date=today`. The source has no
/// trending list, so this is a new surface on the same machinery:
/// the URL is built here and allowlist-checked, the body is capped,
/// and a challenge is [`Error::BrowserCheck`]. Pass a
/// [`SessionTransport`] as `transport` to carry the anonymous
/// session cookie, exactly as for search; a foreign continuation
/// sends nothing and reads as an empty page.
pub fn get_trending(transport: &dyn Transport, continuation: Option<&str>) -> Result<Page> {
    let Some(page) = page_number(continuation) else {
        return Ok(empty_page());
    };
    let mut url = format!("{ORIGIN}/videos?sort=views&date=today");
    if page > 1 {
        url.push_str(&format!("&page={page}"));
    }
    match request_page(transport, &url)? {
        Some(html) => parse_trending_page(&html, page),
        None => Ok(empty_page()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;
    use std::sync::Mutex;

    use crate::http::{Response, ResponseWithHeaders};

    const CDN: &str = "https://cdn.rumble.cloud";

    // Trimmed from a channel's main page, which lists live streams
    // first; mirrors `tests/unit/platform-rumble.test.mjs`.
    fn channel_page() -> String {
        let listed = |id: &str, title: &str, extra: &str| {
            format!(
                r#"{{"object_type":"video","url":"https://rumble.com/{id}-example.html","by":{{"url":"https://rumble.com/c/ExampleChannel","name":"Example Channel"}},"title":"{title}","duration":486,"thumb":"{CDN}/video.jpg","upload_date":"2026-11-12T00:30:00+00:00","livestream_status":null,"views":2997{extra}}}"#
            )
        };
        format!(
            r#"<!DOCTYPE html><html><head><title>Example Channel</title>
<link rel=canonical href=https://rumble.com/c/ExampleChannel><link rel=next href="https://rumble.com/c/ExampleChannel?page=2">
</head><body>
<div class="channel-header--container"><div><img class="channel-header--backsplash-img" src="{CDN}/banner.jpeg"></div>
<div><img class="channel-header--img" src="{CDN}/avatar.jpeg" alt="Example Channel">
<h1>Example &amp; Friends</h1><svg><title>Verified</title></svg><span>1.2K Followers</span></div></div>
<section class="channel-listing__container border-box">
<rum-videos-grid><script type="application/json">{{"items":[
{},
{},
{},
{{"object_type":"ad","url":"https://ads.example.test/"}}
]}}</script></rum-videos-grid>
<rum-videos-grid><script type="application/json">{{"items":[</script></rum-videos-grid>
<rum-videos-grid><script type="application/json">{{"items":[
{{"object_type":"video","url":"https://rumble.com/v1repo1-example-repost.html","by":{{"url":"https://rumble.com/user/OtherUser","name":"Other User"}},"title":"Example repost","duration":486,"thumb":"{CDN}/video.jpg","upload_date":"2026-11-10T10:00:00+00:00","views":10}},
{{"object_type":"video","url":"https://evil.example.test/v1abc22-example.html","relative_url":null,"title":"Elsewhere"}},
{{"object_type":"video","url":"javascript:alert(1)","relative_url":"/v1abc33-relative.html","title":"Relative","thumb":"http://cdn.example.test/insecure.jpg","upload_date":"2026-11-09T10:00:00+00:00"}}
]}}</script></rum-videos-grid>
<a href="/c/ExampleChannel?page=2&amp;e9s=src">2</a>
</section></body></html>"#,
            listed(
                "v1live1",
                "Example radio",
                r#","duration":0,"upload_date":"2022-08-26T13:09:59+00:00","livestream_status":2,"watching_now":40,"views":23494073"#
            )
            .replace(r#""duration":486,"#, ""),
            listed(
                "v1next1",
                "Example premiere",
                r#","live_datetime":"2099-01-01T18:00:00+00:00","livestream_status":1,"views":0"#
            ),
            listed("v1abc11", "Example video", ""),
        )
    }

    const VIDEO_SEARCH_PAGE: &str = r#"<html><head><link rel=next href="https://rumble.com/search/video?page=2&q=example"></head><body><ol>
<li><article class="video-item "><a class="video-item--a" href="/v1srch1-example-video.html?e9s=src"><div><img class="video-item--img" src="https://cdn.rumble.cloud/search.jpg" alt="Example &amp; video"></div><span class="video-item--duration" data-value="1:09:51"></span></a><div><time datetime=2026-11-10T22:34:42-04:00>1 day ago</time><h3 class=video-item--title>Example &amp; video &#39;one&#39; &#x2014; part &#8470;2 & more</h3><address><a rel=author class="video-item--by-a" href="/user/ExampleUser?e9s=src"><div>Example User<svg><title>Verified</title></svg></div></a></address><footer><div class="video-counters--item video-item--views"><svg></svg>1.32K</div></footer></div></article></li>
<li><article class="video-item "><a href="/v1srch2-example-live.html"><div class="video-item--img-wrapper video-item--img-wrapper--live"><img class="video-item--img" src="https://cdn.rumble.cloud/live.jpg" alt="Example live"><span class="video-item--watching">21 watching</span></div></a><div><time datetime=2026-11-11T22:40:50-04:00>9 hours ago</time><h3 class=video-item--title>Example live</h3><address><a class="video-item--by-a" href="/c/ExampleChannel"><div>Example Channel</div></a></address><footer><div class="video-item--views">267</div></footer></div></article></li>
<li><article class="video-item "><div><h3 class=video-item--title>Removed video</h3></div></article></li>
</ol></body></html>"#;

    const CHANNEL_SEARCH_PAGE: &str = r#"<html><head><style>.user-image--img--id-0 {
	background-image: url(https://cdn.rumble.cloud/channel-avatar.jpeg);
}
.user-image--img--id-1 {
	background-image: url(https://social.example.test/picture?type=small);
}</style></head><body>
<article><a href="/c/ExampleChannel?e9s=src"><i class='user-image user-image--img user-image--img--id-0'></i></a>
<a href="/c/ExampleChannel"><h3><span>Example O&#39;Channel</span><svg><title>Verified</title></svg></h3>
<span>1,308,083&nbsp; Follower</span><p>Example description.

Second line</p></a></article>
<article><a href="/user/example_user.2"><i class='user-image--img--id-1'></i></a>
<a href="/user/example_user.2"><h3>example_user.2</h3><span>15&nbsp; Follower </span></a></article>
<article><a href="/category/example-news"><h3>Example News</h3><span>20,330&nbsp; Follower</span></a></article>
<a href="/search/channel?page=2&q=example">2</a>
</body></html>"#;

    #[derive(Default)]
    struct FakeTransport {
        responses: Mutex<VecDeque<std::result::Result<ResponseWithHeaders, http::Error>>>,
        requests: Mutex<Vec<Request>>,
    }

    impl FakeTransport {
        fn pages(pages: Vec<(u16, &str)>) -> Self {
            Self {
                responses: Mutex::new(
                    pages
                        .into_iter()
                        .map(|(status, body)| {
                            Ok(ResponseWithHeaders {
                                response: Response {
                                    status,
                                    body: body.to_owned(),
                                },
                                headers: vec![("Content-Type".to_owned(), "text/html".to_owned())],
                            })
                        })
                        .collect(),
                ),
                requests: Mutex::new(Vec::new()),
            }
        }

        fn urls(&self) -> Vec<String> {
            self.requests
                .lock()
                .unwrap()
                .iter()
                .map(|request| request.url.clone())
                .collect()
        }
    }

    impl Transport for FakeTransport {
        fn send(&self, request: &Request) -> std::result::Result<Response, http::Error> {
            Ok(self.send_with_headers(request)?.response)
        }

        fn send_with_headers(
            &self,
            request: &Request,
        ) -> std::result::Result<ResponseWithHeaders, http::Error> {
            self.requests.lock().unwrap().push(request.clone());
            self.responses
                .lock()
                .unwrap()
                .pop_front()
                .expect("fake ran out of canned responses")
        }
    }

    fn example_channel() -> Channel {
        Channel {
            id: "c/ExampleChannel".to_owned(),
            name: "Example Channel".to_owned(),
            url: "https://rumble.com/c/ExampleChannel".to_owned(),
            avatar: None,
            banner: None,
            description: None,
            follower_count: None,
        }
    }

    #[test]
    fn reads_channel_ids_from_channel_addresses_only() {
        assert_eq!(
            parse_channel_url("https://rumble.com/c/ExampleChannel").as_deref(),
            Some("c/ExampleChannel")
        );
        assert_eq!(
            parse_channel_url("https://www.rumble.com/c/ExampleChannel/videos?e9s=src").as_deref(),
            Some("c/ExampleChannel")
        );
        assert_eq!(
            parse_channel_url(" https://rumble.com/user/Example_User.2 ").as_deref(),
            Some("user/Example_User.2")
        );
        for rejected in [
            "https://rumble.com/v1abc11-example-video.html",
            "https://rumble.com/category/example-news",
            "https://rumble.com/c/",
            "https://rumble.com/c/Example%20Channel",
            "https://rumble.com.example.test/c/ExampleChannel",
            "https://user:pass@rumble.com/c/ExampleChannel",
            "https://rumble.com:8443/c/ExampleChannel",
            "ftp://rumble.com/c/ExampleChannel",
            "not a channel",
        ] {
            assert_eq!(parse_channel_url(rejected), None, "{rejected}");
        }
    }

    #[test]
    fn reads_the_channel_header_with_the_canonical_case_of_its_id() {
        let fake = FakeTransport::pages(vec![(200, &channel_page())]);
        let channel = get_channel(&fake, "c/examplechannel").unwrap().unwrap();
        assert_eq!(channel.id, "c/ExampleChannel");
        assert_eq!(channel.name, "Example & Friends");
        assert_eq!(channel.url, "https://rumble.com/c/ExampleChannel");
        assert_eq!(
            channel.avatar.as_deref(),
            Some(format!("{CDN}/avatar.jpeg").as_str())
        );
        assert_eq!(
            channel.banner.as_deref(),
            Some(format!("{CDN}/banner.jpeg").as_str())
        );
        assert_eq!(channel.follower_count, Some(1200.0));
        let requests = fake.requests.lock().unwrap();
        assert_eq!(requests[0].url, "https://rumble.com/c/examplechannel");
        assert_eq!(
            requests[0].headers,
            vec![("Accept".to_owned(), "text/html".to_owned())]
        );
        assert_eq!(requests[0].timeout, Some(REQUEST_TIMEOUT));
    }

    #[test]
    fn lists_channel_videos_live_first_in_the_feed() {
        let page_html = channel_page();
        let fake = FakeTransport::pages(vec![(200, &page_html), (200, &page_html)]);
        let channel = example_channel();

        let page = get_channel_page(&fake, &channel, ChannelTab::Videos, None).unwrap();
        assert_eq!(page.continuation.as_deref(), Some("2"));
        let items: Vec<&Item> = page
            .results
            .iter()
            .map(|result| match result {
                SearchResult::Item(item) => item,
                SearchResult::Channel(_) => panic!("channel in a video page"),
            })
            .collect();
        assert_eq!(
            items
                .iter()
                .map(|item| item.id.as_str())
                .collect::<Vec<_>>(),
            ["v1live1", "v1next1", "v1abc11", "v1repo1", "v1abc33"]
        );
        assert!(items[0].is_live);
        assert_eq!(items[0].view_count, Some(40.0));
        assert_eq!(items[0].duration, None);
        assert_eq!(
            items[0].published,
            date_timestamp(Some("2022-08-26T13:09:59+00:00"))
        );
        assert!(items[1].is_upcoming);
        assert_eq!(
            items[1].published,
            date_timestamp(Some("2099-01-01T18:00:00+00:00"))
        );
        assert_eq!(items[1].duration, None);
        assert_eq!(items[2].duration, Some(486.0));
        assert_eq!(items[2].view_count, Some(2997.0));
        assert_eq!(items[3].channel_id, "user/OtherUser");
        assert_eq!(items[3].author, "Other User");
        assert_eq!(items[4].thumbnail, "");

        let latest = get_latest_items(&fake, &channel).unwrap();
        assert_eq!(latest[0].id, "v1live1");
        assert_eq!(latest[1].id, "v1next1");
    }

    #[test]
    fn empty_channels_read_empty_and_changed_pages_fail() {
        let channel = example_channel();
        let empty = r#"<main><section class="channel-listing__container border-box">
			Keine Videos gefunden		</section></main>"#;
        assert_eq!(parse_channel_videos(empty, &channel, 0).unwrap(), vec![]);
        for changed in [
            r#"<section class="channel-listing__container">Loading videos...</section>"#,
            r#"<section class="channel-listing__container"><div><a href="/v1abc11-example.html">Video</a></div></section>"#,
        ] {
            assert_eq!(
                parse_channel_videos(changed, &channel, 0),
                Err(Error::NoReadableVideos)
            );
        }
    }

    #[test]
    fn searches_videos_and_channels() {
        let fake = FakeTransport::pages(vec![(200, VIDEO_SEARCH_PAGE), (200, CHANNEL_SEARCH_PAGE)]);
        let page = search(&fake, " example query ", SearchType::Videos, None).unwrap();
        assert_eq!(
            fake.urls(),
            ["https://rumble.com/search/video?q=example+query"]
        );
        assert_eq!(page.continuation.as_deref(), Some("2"));
        let SearchResult::Item(first) = &page.results[0] else {
            panic!("first result is not a video")
        };
        assert_eq!(first.id, "v1srch1");
        assert_eq!(first.title, "Example & video 'one' — part №2 & more");
        assert_eq!(first.author, "Example User");
        assert_eq!(first.channel_id, "user/ExampleUser");
        assert_eq!(first.duration, Some(4191.0));
        assert_eq!(first.view_count, Some(1320.0));
        assert_eq!(
            first.published,
            date_timestamp(Some("2026-11-10T22:34:42-04:00"))
        );
        let SearchResult::Item(live) = &page.results[1] else {
            panic!("second result is not a video")
        };
        assert!(live.is_live);
        assert_eq!(live.view_count, Some(21.0));
        assert_eq!(page.results.len(), 2);

        let page = search(&fake, "example", SearchType::Channels, None).unwrap();
        assert_eq!(page.continuation.as_deref(), Some("2"));
        let SearchResult::Channel(first) = &page.results[0] else {
            panic!("first result is not a channel")
        };
        assert_eq!(first.id, "c/ExampleChannel");
        assert_eq!(first.name, "Example O'Channel");
        assert_eq!(
            first.avatar.as_deref(),
            Some(format!("{CDN}/channel-avatar.jpeg").as_str())
        );
        assert_eq!(
            first.description.as_deref(),
            Some("Example description. Second line")
        );
        assert_eq!(first.follower_count, Some(1_308_083.0));
        let SearchResult::Channel(second) = &page.results[1] else {
            panic!("second result is not a channel")
        };
        // An avatar on another site is not contacted.
        assert_eq!(second.avatar, None);
        assert_eq!(second.follower_count, Some(15.0));
        assert_eq!(page.results.len(), 2);
    }

    #[test]
    fn trending_reads_the_public_list_through_the_session() {
        // The session cookie Cloudflare sets on its redirect rides
        // the trending fetch, as it does for search, and the page's
        // own pagination link is the continuation.
        let trending = r#"<html><head><link rel=next href="https://rumble.com/videos?sort=views&date=today&page=2"></head><body>
<article class="video-item "><a href="/v1trend-example.html?e9s=src"><img class="video-item--img" src="https://cdn.rumble.cloud/trend.jpg" alt="Trending example"><span class="video-item--duration" data-value="4:05"></span></a><time datetime=2026-12-24T01:02:03+00:00>1 hour ago</time><h3 class=video-item--title>Trending example</h3><a class="video-item--by-a" href="/c/ExampleChannel">Example Channel</a><div class="video-item--views">3M</div></article>
<article class="video-item "><a href="/v1trend-example.html"><h3 class=video-item--title>Same video again</h3></a></article>
<article class="video-item "><a href="https://evil.example.test/v1evil1-example.html"><h3 class=video-item--title>Elsewhere</h3></a></article>
</body></html>"#;
        let session = session_with(vec![
            headed(
                302,
                &[
                    ("Location", "/videos?sort=views&date=today"),
                    (
                        "Set-Cookie",
                        "__cf_bm=bm-secret; Domain=.rumble.com; Path=/; Secure; HttpOnly",
                    ),
                ],
                "",
            ),
            headed(200, &[("Content-Type", "text/html")], trending),
            headed(200, &[("Content-Type", "text/html")], "<html></html>"),
        ]);
        let page = get_trending(&session, None).unwrap();
        assert_eq!(page.continuation.as_deref(), Some("2"));
        assert_eq!(page.results.len(), 1);
        let SearchResult::Item(first) = &page.results[0] else {
            panic!("first result is not a video")
        };
        assert_eq!(first.id, "v1trend");
        assert_eq!(first.channel_id, "c/ExampleChannel");
        assert_eq!(first.view_count, Some(3_000_000.0));
        assert_eq!(first.duration, Some(245.0));

        let next = get_trending(&session, page.continuation.as_deref()).unwrap();
        assert_eq!(next, empty_page());
        assert_eq!(
            session.inner().urls(),
            [
                "https://rumble.com/videos?sort=views&date=today",
                "https://rumble.com/videos?sort=views&date=today",
                "https://rumble.com/videos?sort=views&date=today&page=2",
            ]
        );
        assert_eq!(
            sent_cookies(&session),
            [
                None,
                Some("__cf_bm=bm-secret".to_owned()),
                Some("__cf_bm=bm-secret".to_owned()),
            ]
        );

        // A continuation this module didn't make sends nothing.
        let fake = FakeTransport::pages(vec![]);
        assert_eq!(get_trending(&fake, Some("invalid")).unwrap(), empty_page());
        assert!(fake.urls().is_empty());
    }

    #[test]
    fn trending_challenges_and_oversized_pages_are_errors_not_empty() {
        // A challenge is reported as one, by status or by page head,
        // so it never reads as "nothing is trending".
        let fake = FakeTransport::pages(vec![(
            403,
            "<html><head><title>Just a moment...</title></head></html>",
        )]);
        assert_eq!(get_trending(&fake, None), Err(Error::BrowserCheck));

        let challenge = "<html><head><title>Just a moment...</title></head><body></body></html>";
        assert_eq!(parse_trending_page(challenge, 1), Err(Error::BrowserCheck));
        assert_eq!(
            parse_trending_page(&"x".repeat(MAX_HTML_BYTES + 1), 1),
            Err(Error::TooLarge)
        );
        // A readable page with no blocks, and a missing page, are
        // honestly empty.
        assert_eq!(parse_trending_page("<html></html>", 1), Ok(empty_page()));
        let fake = FakeTransport::pages(vec![(404, "Not found")]);
        assert_eq!(get_trending(&fake, None).unwrap(), empty_page());
    }

    #[test]
    fn unsupported_or_invalid_requests_send_nothing() {
        let fake = FakeTransport::pages(vec![]);
        let channel = example_channel();
        assert_eq!(get_channel(&fake, "../search").unwrap(), None);
        assert_eq!(
            get_channel_page(&fake, &channel, ChannelTab::Playlists, None).unwrap(),
            empty_page()
        );
        assert_eq!(
            get_channel_page(&fake, &channel, ChannelTab::Videos, Some("invalid")).unwrap(),
            empty_page()
        );
        assert_eq!(
            search(&fake, "  ", SearchType::Videos, None).unwrap(),
            empty_page()
        );
        assert_eq!(
            search(&fake, "example", SearchType::Playlists, None).unwrap(),
            empty_page()
        );
        assert!(fake.urls().is_empty());
    }

    #[test]
    fn missing_pages_and_http_errors() {
        let fake = FakeTransport::pages(vec![(404, "Not found"), (404, "Not found"), (503, "")]);
        assert_eq!(get_channel(&fake, "c/Missing").unwrap(), None);
        assert_eq!(
            search(&fake, "example", SearchType::Videos, None).unwrap(),
            empty_page()
        );
        assert_eq!(
            get_channel(&fake, "c/ExampleChannel"),
            Err(Error::Http { status: 503 })
        );
    }

    #[test]
    fn reports_a_browser_check_by_header_and_by_page_head() {
        let fake = FakeTransport::pages(vec![]);
        fake.responses
            .lock()
            .unwrap()
            .push_back(Ok(ResponseWithHeaders {
                response: Response {
                    status: 403,
                    body: "Just a moment...".to_owned(),
                },
                headers: vec![
                    ("Content-Type".to_owned(), "text/html".to_owned()),
                    ("cf-mitigated".to_owned(), "challenge".to_owned()),
                ],
            }));
        let error = search(&fake, "secret query", SearchType::Videos, None).unwrap_err();
        assert_eq!(error, Error::BrowserCheck);
        assert!(!error.to_string().contains("secret"));

        let challenge = format!(
            "<!DOCTYPE html><html><head><title>Just a moment...</title></head><body>{}</body></html>",
            "x".repeat(200_000)
        );
        assert!(is_browser_check(
            403,
            &[("Content-Type".to_owned(), "text/html".to_owned())],
            &challenge
        ));
        assert!(!is_browser_check(
            500,
            &[("Content-Type".to_owned(), "text/html".to_owned())],
            "<p>Server error</p>"
        ));
        assert!(!is_browser_check(
            200,
            &[("Content-Type".to_owned(), "text/html".to_owned())],
            &challenge
        ));
    }

    #[test]
    fn oversized_and_off_allowlist_requests_are_refused() {
        let big = "x".repeat(MAX_HTML_BYTES + 1);
        let fake = FakeTransport::pages(vec![(200, &big)]);
        assert_eq!(get_channel(&fake, "c/ExampleChannel"), Err(Error::TooLarge));

        for rejected in [
            "https://evil.example.test/c/ExampleChannel",
            "https://rumble.com.example.test/c/ExampleChannel",
            "http://rumble.com/c/ExampleChannel",
            "https://user:pass@rumble.com/c/ExampleChannel",
            "https://rumble.com:8443/c/ExampleChannel",
        ] {
            assert!(!is_allowed_url(rejected), "{rejected}");
            let fake = FakeTransport::pages(vec![]);
            assert_eq!(request_page(&fake, rejected), Err(Error::DisallowedHost));
            assert!(fake.urls().is_empty());
        }
        assert!(is_allowed_url("https://rumble.com/search/video?q=example"));
        // A query cannot break out of the allowlisted origin.
        let fake = FakeTransport::pages(vec![(200, "<html></html>")]);
        search(&fake, "a&b=c#d e", SearchType::Videos, Some("2")).unwrap();
        assert_eq!(
            fake.urls(),
            ["https://rumble.com/search/video?q=a%26b%3Dc%23d+e&page=2"]
        );
    }

    #[test]
    fn transport_failures_do_not_echo_the_url() {
        let fake = FakeTransport::pages(vec![]);
        fake.responses
            .lock()
            .unwrap()
            .push_back(Err(http::Error::Network(
                "failed for https://rumble.com/search/video?q=secret".to_owned(),
            )));
        fake.responses
            .lock()
            .unwrap()
            .push_back(Err(http::Error::Timeout));
        let error = search(&fake, "secret", SearchType::Videos, None).unwrap_err();
        assert_eq!(error, Error::Network);
        assert!(!format!("{error} {error:?}").contains("secret"));
        assert_eq!(
            search(&fake, "secret", SearchType::Videos, None),
            Err(Error::Timeout)
        );
    }

    #[test]
    fn channel_with_page_shares_one_response() {
        let page_html = channel_page();
        let fake = FakeTransport::pages(vec![(200, &page_html)]);
        let (channel, page) = get_channel_with_page(&fake, "c/examplechannel", ChannelTab::Videos)
            .unwrap()
            .unwrap();
        assert_eq!(channel.id, "c/ExampleChannel");
        let page = page.unwrap();
        assert_eq!(page.continuation.as_deref(), Some("2"));
        assert_eq!(page.results.len(), 5);
        assert_eq!(fake.urls().len(), 1);
    }

    #[test]
    fn counts_durations_and_dates() {
        assert_eq!(parse_count("1,234"), Some(1234.0));
        assert_eq!(parse_count("1.32K"), Some(1320.0));
        assert_eq!(parse_count("3M"), Some(3_000_000.0));
        assert_eq!(parse_count("21 watching"), Some(21.0));
        assert_eq!(parse_count("no count"), None);
        assert_eq!(parse_duration(Some("1:09:51")), Some(4191.0));
        assert_eq!(parse_duration(Some("4:05")), Some(245.0));
        assert_eq!(parse_duration(Some("LIVE")), None);
        // 2026-11-12T00:30:00+00:00 and the same instant at -04:00.
        assert_eq!(
            date_timestamp(Some("2026-11-12T00:30:00+00:00")),
            date_timestamp(Some("2026-11-11T20:30:00-04:00"))
        );
        assert_eq!(date_timestamp(Some("1970-01-01T00:00:00Z")), Some(0));
        assert_eq!(date_timestamp(Some("not a date")), None);
    }

    fn headed(
        status: u16,
        headers: &[(&str, &str)],
        body: &str,
    ) -> std::result::Result<ResponseWithHeaders, http::Error> {
        Ok(ResponseWithHeaders {
            response: Response {
                status,
                body: body.to_owned(),
            },
            headers: headers
                .iter()
                .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
                .collect(),
        })
    }

    fn session_with(
        responses: Vec<std::result::Result<ResponseWithHeaders, http::Error>>,
    ) -> SessionTransport<FakeTransport> {
        SessionTransport::new(FakeTransport {
            responses: Mutex::new(responses.into()),
            requests: Mutex::new(Vec::new()),
        })
    }

    fn sent_cookies(session: &SessionTransport<FakeTransport>) -> Vec<Option<String>> {
        session
            .inner()
            .requests
            .lock()
            .unwrap()
            .iter()
            .map(|request| {
                request
                    .headers
                    .iter()
                    .find(|(name, _)| name.eq_ignore_ascii_case("cookie"))
                    .map(|(_, value)| value.clone())
            })
            .collect()
    }

    #[test]
    fn session_keeps_the_cookie_cloudflare_sets_on_its_redirect() {
        // The source's flow: no cookie, a redirect back to the same
        // page that sets one, then the page. The cookie is still
        // there for the next request, and never shows in a debug
        // print or the headers handed back.
        let session = session_with(vec![
            headed(
                302,
                &[
                    ("Location", "/search/video?q=example"),
                    (
                        "Set-Cookie",
                        "__cf_bm=bm-secret; Domain=.rumble.com; Path=/; Secure; HttpOnly",
                    ),
                ],
                "",
            ),
            headed(200, &[("Content-Type", "text/html")], VIDEO_SEARCH_PAGE),
            headed(200, &[("Content-Type", "text/html")], VIDEO_SEARCH_PAGE),
        ]);
        let page = search(&session, "example", SearchType::Videos, None).unwrap();
        assert_eq!(page.results.len(), 2);
        search(&session, "example", SearchType::Videos, None).unwrap();
        assert_eq!(
            session.inner().urls(),
            [
                "https://rumble.com/search/video?q=example",
                "https://rumble.com/search/video?q=example",
                "https://rumble.com/search/video?q=example",
            ]
        );
        assert_eq!(
            sent_cookies(&session),
            [
                None,
                Some("__cf_bm=bm-secret".to_owned()),
                Some("__cf_bm=bm-secret".to_owned()),
            ]
        );
        assert!(!format!("{session:?}").contains("bm-secret"));

        let session = session_with(vec![headed(
            200,
            &[("Set-Cookie", "session=kept-secret; Path=/; Secure")],
            "<html></html>",
        )]);
        let response = session
            .send_with_headers(&Request::get("https://rumble.com/c/ExampleChannel"))
            .unwrap();
        assert!(response.headers.is_empty());
    }

    #[test]
    fn session_redirects_stay_on_rumble_and_stop_at_the_cap() {
        // A redirect off Rumble is refused before it is followed,
        // and the error echoes neither the target nor the cookie.
        let session = session_with(vec![headed(
            302,
            &[
                ("Location", "https://evil.example.test/steal"),
                ("Set-Cookie", "session=kept-secret; Path=/"),
            ],
            "",
        )]);
        let error = session
            .send(&Request::get("https://rumble.com/c/ExampleChannel"))
            .unwrap_err();
        assert_eq!(session.inner().urls().len(), 1);
        assert!(!format!("{error} {error:?}").contains("evil"));
        assert!(!format!("{error} {error:?}").contains("kept-secret"));

        // A page that is not Rumble's is never sent at all, and a
        // caller's own Cookie header is not forwarded.
        let session = session_with(vec![headed(200, &[], "<html></html>")]);
        assert!(session
            .send(&Request::get("https://evil.example.test/"))
            .is_err());
        assert!(session.inner().urls().is_empty());
        let request =
            Request::get("https://rumble.com/c/ExampleChannel").header("Cookie", "caller=1");
        session.send(&request).unwrap();
        assert_eq!(sent_cookies(&session), [None]);

        // The source follows ten redirects and fails on the next.
        let session = session_with(
            (0..=MAX_REDIRECTS)
                .map(|_| headed(302, &[("Location", "/c/ExampleChannel")], ""))
                .collect(),
        );
        assert!(session
            .send(&Request::get("https://rumble.com/c/ExampleChannel"))
            .is_err());
        assert_eq!(
            session.inner().urls().len(),
            usize::try_from(MAX_REDIRECTS).unwrap() + 1
        );
    }

    #[test]
    fn session_cookies_keep_their_domain_and_path_scope() {
        let session = session_with(vec![
            headed(
                200,
                &[
                    ("Set-Cookie", "wide=1; Domain=.rumble.com; Path=/"),
                    ("Set-Cookie", "host=1; Path=/"),
                    ("Set-Cookie", "scoped=1; Path=/search"),
                    (
                        "Set-Cookie",
                        "elsewhere=1; Domain=evil.example.test; Path=/",
                    ),
                    ("Set-Cookie", "suffix=1; Domain=com; Path=/"),
                ],
                "",
            ),
            headed(200, &[], ""),
            headed(200, &[], ""),
        ]);
        session
            .send(&Request::get("https://rumble.com/search/video?q=example"))
            .unwrap();
        // www gets the domain cookie only: the host cookie belongs
        // to rumble.com itself, the scoped one to /search.
        session
            .send(&Request::get("https://www.rumble.com/c/ExampleChannel"))
            .unwrap();
        session
            .send(&Request::get("https://rumble.com/search/video?q=example"))
            .unwrap();
        let sent = sent_cookies(&session);
        assert_eq!(sent[1].as_deref(), Some("wide=1"));
        // Longest path first.
        assert_eq!(sent[2].as_deref(), Some("scoped=1; wide=1; host=1"));
    }

    #[test]
    fn session_cookie_caps_expiry_and_replacement() {
        let mut headers: Vec<(String, String)> = (0..MAX_SESSION_COOKIES + 5)
            .map(|index| ("Set-Cookie".to_owned(), format!("c{index}=v; Path=/")))
            .collect();
        headers.push((
            "Set-Cookie".to_owned(),
            format!("big={}; Path=/", "x".repeat(MAX_COOKIE_BYTES)),
        ));
        let session = session_with(vec![
            Ok(ResponseWithHeaders {
                response: Response {
                    status: 200,
                    body: String::new(),
                },
                headers,
            }),
            headed(200, &[], ""),
            // Max-Age wins over a past Expires, then Max-Age=0
            // deletes; a past Expires alone stores nothing.
            headed(
                200,
                &[
                    (
                        "Set-Cookie",
                        "kept=1; Path=/; Max-Age=3600; Expires=Thu, 01 Jan 1970 00:00:00 GMT",
                    ),
                    (
                        "Set-Cookie",
                        "gone=1; Path=/; Expires=Thu, 01 Jan 1970 00:00:00 GMT",
                    ),
                ],
                "",
            ),
            headed(200, &[], ""),
            headed(200, &[("Set-Cookie", "kept=; Path=/; Max-Age=0")], ""),
            headed(200, &[], ""),
        ]);
        for _ in 0..6 {
            session
                .send(&Request::get("https://rumble.com/c/ExampleChannel"))
                .unwrap();
        }
        let sent = sent_cookies(&session);
        // Capped at the count, oldest evicted, oversized dropped.
        let capped = sent[1].clone().unwrap();
        assert_eq!(capped.matches('=').count(), MAX_SESSION_COOKIES);
        assert!(!capped.contains("c0="));
        assert!(!capped.contains("big="));
        assert!(sent[3].clone().unwrap().contains("kept=1"));
        assert!(!sent[3].clone().unwrap().contains("gone="));
        assert!(!sent[5].clone().unwrap().contains("kept="));
    }

    #[test]
    fn imported_session_cookies_stay_on_rumble_and_out_of_sight() {
        let session = session_with(vec![headed(200, &[], ""), headed(200, &[], "")]);
        // The challenge window's clearance, in the `Set-Cookie`
        // form the webview store hands back, plus cookies scoped
        // outside Rumble that must never be carried.
        let stored = [
            "cf_clearance=clearance-secret; Domain=.rumble.com; Path=/; Secure; HttpOnly",
            "elsewhere=1; Domain=evil.example.test; Path=/",
            "suffix=1; Domain=com; Path=/",
        ]
        .map(str::to_owned);
        assert!(session.import_session_cookies("https://rumble.com/c/ExampleChannel", &stored));
        // A non-Rumble page imports nothing, whatever it claims.
        for url in [
            "https://evil.example.test/c/ExampleChannel",
            "https://rumble.com.evil.example.test/",
            "https://a.b.rumble.com/",
            "http://rumble.com/c/ExampleChannel",
        ] {
            assert!(!session.import_session_cookies(url, &stored), "{url}");
        }
        // The clearance answers the fetch and its www redirect
        // target; the foreign cookies never travel.
        session
            .send(&Request::get("https://rumble.com/c/ExampleChannel"))
            .unwrap();
        session
            .send(&Request::get(
                "https://www.rumble.com/search/video?q=example",
            ))
            .unwrap();
        assert_eq!(
            sent_cookies(&session),
            [
                Some("cf_clearance=clearance-secret".to_owned()),
                Some("cf_clearance=clearance-secret".to_owned()),
            ]
        );
        // Redacted everywhere a caller could log it.
        assert!(!format!("{session:?}").contains("clearance-secret"));
    }
}

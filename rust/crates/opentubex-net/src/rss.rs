//! Port of `src/renderer/helpers/api/feed-rss.js`, plus the RSS slice of
//! `src/renderer/helpers/api/background-feed-parser.js` (the `rss`
//! branch of `parseBackgroundFeed` and its Shorts marking).
//!
//! Caller boundary: fetching the feed and watch pages, abort signals,
//! the concurrency-limited enrichment map, and applying the premiere
//! verdict stay with the caller; which entries get enriched is decided
//! by the `background_feed_parser` port in opentubex-core. The local
//! and Invidious parsers are separate ports. This module only parses
//! text the caller already has, with no XML dependency: a small strict
//! tokenizer stands in for the `sax` parser (strict, `xmlns: true`)
//! the source uses, matching elements and attributes by local name the
//! way the source does, so `yt:videoId` and `media:statistics` work
//! under any prefix bound to any namespace.
//!
//! The source reads no thumbnail or description from the feed, so
//! neither is parsed here. Two deliberate narrowings against
//! JavaScript: `published` accepts the ISO 8601 forms YouTube emits
//! (a missing offset is read as UTC, where `Date.parse` would use the
//! local zone), and a second root element or non-whitespace text
//! outside the root is an error.
//!
//! Tests mirror the RSS cases in
//! `tests/unit/subscription-background.test.mjs`,
//! `tests/unit/subscription-rss-parse-failure.test.mjs`, and
//! `tests/unit/subscription-upload-check.test.mjs`, plus the watch-page
//! shapes the background enrichment test feeds `parseRssUpcomingInfo`.

use std::fmt;

/// Why a feed did not parse. The first three carry the source's error
/// messages; `Xml` is the strict tokenizer rejecting malformed XML,
/// where the source surfaces the `sax` error instead.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RssError {
    InvalidRoot,
    InvalidEntry,
    InvalidFeed,
    Xml(String),
}

impl fmt::Display for RssError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RssError::InvalidRoot => f.write_str("Invalid subscription RSS root"),
            RssError::InvalidEntry => f.write_str("Invalid subscription RSS entry"),
            RssError::InvalidFeed => f.write_str("Invalid subscription RSS feed"),
            RssError::Xml(message) => f.write_str(message),
        }
    }
}

impl std::error::Error for RssError {}

fn xml_error(message: &str) -> RssError {
    RssError::Xml(message.to_string())
}

/// One feed entry. `published` is epoch milliseconds, the source's
/// `Date.parse` number. `is_short` is the source's `isShort`, present
/// only when true there. Every entry also carries the source's
/// constants `type: 'video'`, `lengthSeconds: '0:00'`, and
/// `isRSS: true`, which are not repeated as fields.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RssVideo {
    pub video_id: String,
    pub title: String,
    pub published: i64,
    pub view_count: Option<i64>,
    pub is_short: bool,
    pub author_id: String,
    pub author: String,
}

/// A parsed channel feed: the author name and its entries, in feed
/// order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RssFeed {
    pub name: String,
    pub videos: Vec<RssVideo>,
}

#[derive(Default)]
struct Entry {
    video_id: Option<String>,
    title: Option<String>,
    published: Option<i64>,
    view_count: Option<i64>,
    is_short: bool,
}

struct Node {
    qualified: String,
    local: String,
    text: String,
    declared_prefixes: Vec<String>,
}

/// Bounds for untrusted feed XML, mirroring the core feed
/// parser: a real channel feed nests about six elements and
/// carries 15 entries, so these only stop abuse. The shell
/// already caps the body at 2 MiB; without these that body
/// still buys unbounded stack depth (a quadratic
/// namespace-prefix scan per level), unbounded entries and
/// attribute lists (a quadratic duplicate check), and text
/// retained for elements nobody reads, cloned into every
/// entry's author.
const MAX_RSS_DEPTH: usize = 32;
const MAX_RSS_ENTRIES: usize = 1000;
const MAX_RSS_ATTRIBUTES: usize = 64;
const MAX_RSS_ATTRIBUTE_LENGTH: usize = 64 * 1024;
const MAX_RSS_TEXT_LENGTH: usize = 16 * 1024;

/// The only elements whose text is read; other text
/// (descriptions and the like) is validated, then dropped
/// instead of accumulated.
fn keeps_text(local: &str) -> bool {
    matches!(local, "videoId" | "title" | "published" | "name")
}

fn too_large() -> RssError {
    xml_error("Feed exceeds size limits")
}

/// Parse feed entries without DOM access or network enrichment.
pub fn parse_subscription_rss(rss: &str, channel_id: &str) -> Result<RssFeed, RssError> {
    let mut parser = Parser {
        stack: Vec::new(),
        entry: None,
        name: None,
        videos: Vec::new(),
        root_seen: false,
    };
    parser.run(rss)?;
    let Some(name) = parser.name else {
        return Err(RssError::InvalidFeed);
    };
    let videos = parser
        .videos
        .into_iter()
        .map(|mut video| {
            video.author_id = channel_id.to_string();
            video.author = name.clone();
            video
        })
        .collect();
    Ok(RssFeed { name, videos })
}

/// The RSS branch of `parseBackgroundFeed`: parse, then mark every
/// entry a Short when the feed type is `shorts`, as the source does
/// for every parser's entries.
pub fn parse_background_rss_feed(
    text: &str,
    channel_id: &str,
    feed_type: &str,
) -> Result<Vec<RssVideo>, RssError> {
    let mut videos = parse_subscription_rss(text, channel_id)?.videos;
    if feed_type == "shorts" {
        for video in &mut videos {
            video.is_short = true;
        }
    }
    Ok(videos)
}

/// Validators a caller kept from a feed response, for a conditional
/// refresh. The JS source sends none (it refetches in full and pauses
/// on 429/outage instead); this is the Rust-side addition, carried
/// end to end by [`refresh_rss_feed`]: `ETag`/`Last-Modified` in
/// from [`crate::http::Transport::send_with_headers`],
/// `If-None-Match`/`If-Modified-Since` out on the next request, and
/// the updated pair handed back to the caller to cache. Blank,
/// control-character, or overlong values are dropped rather than
/// sent; nothing is invented.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FeedValidators {
    pub etag: Option<String>,
    pub last_modified: Option<String>,
}

/// A validator worth caching or sending: non-blank, no control
/// characters, and short. A control character (CRLF above all)
/// makes the transport reject the whole request, so a poisoned
/// cached value would fail every refresh instead of degrading to
/// an unconditional fetch; the cap matches the feed-cache
/// sanitizer in opentubex-web's persist layer.
fn usable_validator(value: &str) -> Option<&str> {
    let value = value.trim();
    (!value.is_empty() && value.len() <= 512 && !value.chars().any(char::is_control))
        .then_some(value)
}

impl FeedValidators {
    /// Pick `ETag`/`Last-Modified` out of response headers, name
    /// case-insensitively; the first usable value of each wins.
    pub fn from_response_headers(headers: &[(String, String)]) -> Self {
        let pick = |name: &str| {
            headers
                .iter()
                .filter(|(key, _)| key.eq_ignore_ascii_case(name))
                .filter_map(|(_, value)| usable_validator(value))
                .next()
                .map(str::to_owned)
        };
        Self {
            etag: pick("etag"),
            last_modified: pick("last-modified"),
        }
    }

    /// Validators from a headed response, replacing any older pair:
    /// they describe the body that response carried.
    pub fn from_response(response: &crate::http::ResponseWithHeaders) -> Self {
        Self::from_response_headers(&response.headers)
    }

    /// Fold a 304's headers into the pair that was sent: a field
    /// the 304 repeats replaces the sent one, a field it omits
    /// keeps the sent value, since the cached body is unchanged.
    pub fn updated_from_headers(&self, headers: &[(String, String)]) -> Self {
        let fresh = Self::from_response_headers(headers);
        Self {
            etag: fresh.etag.or_else(|| self.etag.clone()),
            last_modified: fresh.last_modified.or_else(|| self.last_modified.clone()),
        }
    }

    /// `If-None-Match`/`If-Modified-Since` request headers for the
    /// validators present, in `crate::http::Request` header shape.
    pub fn conditional_headers(&self) -> Vec<(String, String)> {
        let mut headers = Vec::new();
        if let Some(etag) = self.etag.as_deref().and_then(usable_validator) {
            headers.push(("If-None-Match".to_string(), etag.to_string()));
        }
        if let Some(modified) = self.last_modified.as_deref().and_then(usable_validator) {
            headers.push(("If-Modified-Since".to_string(), modified.to_string()));
        }
        headers
    }
}

/// Outcome of one feed refresh response.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RssRefresh {
    /// 304: the caller's cached entries stand; there is no body to
    /// parse, and parsing one would report a bogus invalid feed.
    NotModified,
    Updated(Vec<RssVideo>),
}

/// Why a refresh produced nothing. An HTTP failure stays an HTTP
/// failure (the caller decides 404-playlist vs 404-channel vs 429
/// pause, as `fetchYouTubeFeed` does); it is never an empty feed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RssRefreshError {
    Http(u16),
    Parse(RssError),
    /// No usable response at all; distinct from an HTTP status,
    /// as in `crate::http`.
    Transport(crate::http::Error),
}

impl fmt::Display for RssRefreshError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RssRefreshError::Http(status) => write!(f, "RSS feed answered HTTP {status}"),
            RssRefreshError::Parse(error) => write!(f, "{error}"),
            RssRefreshError::Transport(error) => write!(f, "{error}"),
        }
    }
}

impl std::error::Error for RssRefreshError {}

/// Classify one refresh response: 304 is [`RssRefresh::NotModified`],
/// a 2xx body is parsed (a malformed 2xx body is a parse error, not
/// an empty channel), anything else is its status.
pub fn classify_rss_refresh(
    status: u16,
    body: &str,
    channel_id: &str,
    feed_type: &str,
) -> Result<RssRefresh, RssRefreshError> {
    match status {
        304 => Ok(RssRefresh::NotModified),
        200..=299 => parse_background_rss_feed(body, channel_id, feed_type)
            .map(RssRefresh::Updated)
            .map_err(RssRefreshError::Parse),
        status => Err(RssRefreshError::Http(status)),
    }
}

/// One conditional refresh and the validators to cache for the
/// next one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RssRefreshOutcome {
    pub refresh: RssRefresh,
    pub validators: FeedValidators,
}

/// Refresh one feed end to end: send `validators` as
/// `If-None-Match`/`If-Modified-Since`, classify the response, and
/// hand back the validators describing the body now held. A 2xx
/// replaces the pair wholesale (a server that stops sending them
/// clears them, rather than leaving a stale `ETag` on a new body);
/// a 304 folds its headers into the sent pair. On error nothing is
/// handed back and the caller keeps the pair it already has, as it
/// keeps its cached entries.
pub fn refresh_rss_feed(
    transport: &dyn crate::http::Transport,
    url: &str,
    validators: &FeedValidators,
    channel_id: &str,
    feed_type: &str,
    timeout: Option<std::time::Duration>,
) -> Result<RssRefreshOutcome, RssRefreshError> {
    let mut request = crate::http::Request::get(url);
    request.headers = validators.conditional_headers();
    request.timeout = timeout;
    let headed = transport
        .send_with_headers(&request)
        .map_err(RssRefreshError::Transport)?;
    let refresh = classify_rss_refresh(
        headed.response.status,
        &headed.response.body,
        channel_id,
        feed_type,
    )?;
    let validators = match refresh {
        RssRefresh::NotModified => validators.updated_from_headers(&headed.headers),
        RssRefresh::Updated(_) => FeedValidators::from_response(&headed),
    };
    Ok(RssRefreshOutcome {
        refresh,
        validators,
    })
}

/// Merge a refreshed feed into the entries already held: one entry
/// per `video_id`, the fresh copy winning (new title, view count,
/// Shorts marking), held entries the feed no longer lists kept, and
/// the result newest first. Duplicates inside either side collapse
/// to their first copy. Ties keep fresh-before-held order.
pub fn merge_rss_videos(existing: Vec<RssVideo>, fresh: Vec<RssVideo>) -> Vec<RssVideo> {
    let mut seen = std::collections::HashSet::new();
    let mut merged: Vec<RssVideo> = fresh
        .into_iter()
        .chain(existing)
        .filter(|video| seen.insert(video.video_id.clone()))
        .collect();
    merged.sort_by_key(|video| std::cmp::Reverse(video.published));
    merged
}

/// Whether an RSS feed entry can be an upcoming premiere, which RSS
/// shows with at most one view. The source re-exports this from
/// `premiere.js`; the general text/number form lives in the
/// opentubex-core `premiere` port.
pub fn is_rss_upcoming_premiere_candidate(view_count: Option<i64>) -> bool {
    matches!(view_count, Some(count) if count <= 1)
}

/// What a watch page says about an RSS entry. `None` mirrors a field
/// the source leaves `undefined` or absent: `is_live` is only set
/// when the video is not upcoming, `is_premiere` and
/// `premiere_date_ms` only when it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RssUpcomingInfo {
    pub is_upcoming: bool,
    pub is_live: Option<bool>,
    pub is_premiere: Option<bool>,
    pub premiere_date_ms: Option<i64>,
}

/// RSS does not identify upcoming videos; inspect the same watch-page
/// fields in either process.
pub fn parse_rss_upcoming_info(html: &str) -> RssUpcomingInfo {
    // The video's own broadcast details, unlike the `isLive` of
    // recommended videos.
    if !json_flag(html, "isUpcoming") {
        return RssUpcomingInfo {
            is_upcoming: false,
            is_live: Some(json_flag(html, "isLiveNow")),
            is_premiere: None,
            premiere_date_ms: None,
        };
    }
    let premiere_date_ms = scheduled_start_seconds(html).and_then(|s| s.checked_mul(1000));
    // The upcoming flag remains useful when the embedded player data
    // is missing or malformed; both leave `is_premiere` undefined.
    let is_premiere = extract_assigned_json_object(html, "ytInitialPlayerResponse")
        .and_then(premiere_state)
        .flatten();
    RssUpcomingInfo {
        is_upcoming: true,
        is_live: None,
        is_premiere,
        premiere_date_ms,
    }
}

/// The source's `/"key"\s*:\s*true/` test, with no word boundary after
/// `true`, as in the regular expression.
fn json_flag(html: &str, key: &str) -> bool {
    let needle = format!("\"{key}\"");
    let mut from = 0;
    while let Some(found) = html[from..].find(&needle) {
        let rest = html[from + found + needle.len()..].trim_start();
        if let Some(rest) = rest.strip_prefix(':') {
            if rest.trim_start().starts_with("true") {
                return true;
            }
        }
        from += found + needle.len();
    }
    false
}

/// The source's `/"scheduledStartTime"\s*:\s*"(\d+)"/` capture.
fn scheduled_start_seconds(html: &str) -> Option<i64> {
    let needle = "\"scheduledStartTime\"";
    let mut from = 0;
    while let Some(found) = html[from..].find(needle) {
        let rest = html[from + found + needle.len()..].trim_start();
        if let Some(rest) = rest.strip_prefix(':') {
            if let Some(rest) = rest.trim_start().strip_prefix('"') {
                let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
                if !digits.is_empty() && rest[digits.len()..].starts_with('"') {
                    // Saturate like the source's float seconds rather
                    // than failing on an absurd digit run.
                    let mut seconds: i64 = 0;
                    for digit in digits.bytes() {
                        seconds = seconds
                            .saturating_mul(10)
                            .saturating_add(i64::from(digit - b'0'));
                    }
                    return Some(seconds);
                }
            }
        }
        from += found + needle.len();
    }
    None
}

/// Extracts the JSON object assigned to a named JavaScript variable,
/// as `assigned-json.js` does.
fn extract_assigned_json_object<'a>(source: &'a str, variable_name: &str) -> Option<&'a str> {
    let mut search_from = 0;
    let object_start = loop {
        let assignment_start = search_from + source[search_from..].find(variable_name)?;
        let mut cursor = assignment_start + variable_name.len();
        let rest = &source[cursor..];
        cursor += rest.len() - rest.trim_start().len();
        if source[cursor..].starts_with('=') {
            cursor += 1;
            let rest = &source[cursor..];
            cursor += rest.len() - rest.trim_start().len();
            if source[cursor..].starts_with('{') {
                break cursor;
            }
        }
        search_from = assignment_start + variable_name.len();
    };

    let mut depth = 0usize;
    let mut escaped = false;
    let mut in_string = false;
    for (offset, character) in source[object_start..].char_indices() {
        if in_string {
            if escaped {
                escaped = false;
            } else if character == '\\' {
                escaped = true;
            } else if character == '"' {
                in_string = false;
            }
            continue;
        }
        match character {
            '"' => in_string = true,
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(&source[object_start..object_start + offset + 1]);
                }
            }
            _ => {}
        }
    }
    None
}

/// `getLocalPremiereState(JSON.parse(json).videoDetails)` from
/// `premiere.js`, without a JSON dependency: the outer `None` is the
/// source's caught `JSON.parse` failure, the inner one its
/// `undefined`.
fn premiere_state(json: &str) -> Option<Option<bool>> {
    let members = json_object_members(json)?;
    let Some(details) = members.iter().rev().find(|(key, _)| key == "videoDetails") else {
        // `videoDetails` is undefined, so `isLive` is not true.
        return Some(Some(false));
    };
    let Some(details) = json_object_members(details.1) else {
        // A non-object `videoDetails` has no `isLive` either; only a
        // malformed one is indistinguishable here, and the enclosing
        // object already validated its structure while skipping.
        return Some(Some(false));
    };
    let flag = |key: &str| {
        details
            .iter()
            .rev()
            .find(|(name, _)| name == key)
            .and_then(|(_, value)| match value.trim() {
                "true" => Some(true),
                "false" => Some(false),
                _ => None,
            })
    };
    if flag("isLive") != Some(true) {
        return Some(Some(false));
    }
    Some(flag("isLiveContent").map(|live_content| !live_content))
}

/// The members of a JSON object as decoded keys and raw value text,
/// or `None` when the text is not exactly one well-formed object.
/// Duplicate keys are kept; callers take the last, as `JSON.parse`
/// does.
fn json_object_members(json: &str) -> Option<Vec<(String, &str)>> {
    let bytes = json.as_bytes();
    let mut pos = skip_json_ws(bytes, 0);
    if bytes.get(pos) != Some(&b'{') {
        return None;
    }
    pos += 1;
    let mut members = Vec::new();
    pos = skip_json_ws(bytes, pos);
    if bytes.get(pos) == Some(&b'}') {
        pos += 1;
    } else {
        loop {
            pos = skip_json_ws(bytes, pos);
            let (key, next) = json_string(json, pos)?;
            pos = skip_json_ws(bytes, next);
            if bytes.get(pos) != Some(&b':') {
                return None;
            }
            pos = skip_json_ws(bytes, pos + 1);
            let value_start = pos;
            pos = skip_json_value(json, pos, 0)?;
            members.push((key, json[value_start..pos].trim()));
            pos = skip_json_ws(bytes, pos);
            match bytes.get(pos) {
                Some(b',') => pos += 1,
                Some(b'}') => {
                    pos += 1;
                    break;
                }
                _ => return None,
            }
        }
    }
    if skip_json_ws(bytes, pos) != bytes.len() {
        return None;
    }
    Some(members)
}

fn skip_json_ws(bytes: &[u8], mut pos: usize) -> usize {
    while matches!(bytes.get(pos), Some(b' ' | b'\t' | b'\n' | b'\r')) {
        pos += 1;
    }
    pos
}

/// End position of the JSON value at `pos`, validating its structure.
/// Nesting past the cap counts as malformed, where `JSON.parse` would
/// throw and the source catches it the same way.
fn skip_json_value(json: &str, pos: usize, depth: usize) -> Option<usize> {
    if depth > 256 {
        return None;
    }
    let bytes = json.as_bytes();
    match bytes.get(pos)? {
        b'"' => json_string(json, pos).map(|(_, next)| next),
        b'{' | b'[' => {
            let close = if bytes[pos] == b'{' { b'}' } else { b']' };
            let mut pos = skip_json_ws(bytes, pos + 1);
            if bytes.get(pos) == Some(&close) {
                return Some(pos + 1);
            }
            loop {
                if close == b'}' {
                    let (_, next) = json_string(json, pos)?;
                    pos = skip_json_ws(bytes, next);
                    if bytes.get(pos) != Some(&b':') {
                        return None;
                    }
                    pos = skip_json_ws(bytes, pos + 1);
                }
                pos = skip_json_value(json, pos, depth + 1)?;
                pos = skip_json_ws(bytes, pos);
                match bytes.get(pos) {
                    Some(b',') => pos = skip_json_ws(bytes, pos + 1),
                    Some(&byte) if byte == close => return Some(pos + 1),
                    _ => return None,
                }
            }
        }
        b't' => json_literal(json, pos, "true"),
        b'f' => json_literal(json, pos, "false"),
        b'n' => json_literal(json, pos, "null"),
        _ => {
            // A JSON number: -?(0|[1-9]\d*)(\.\d+)?([eE][+-]?\d+)?
            let start = pos;
            let mut pos = pos + usize::from(bytes[pos] == b'-');
            match bytes.get(pos) {
                Some(b'0') => pos += 1,
                Some(b'1'..=b'9') => {
                    while bytes.get(pos).is_some_and(u8::is_ascii_digit) {
                        pos += 1;
                    }
                }
                _ => return None,
            }
            if bytes.get(pos) == Some(&b'.') {
                pos += 1;
                if !bytes.get(pos).is_some_and(u8::is_ascii_digit) {
                    return None;
                }
                while bytes.get(pos).is_some_and(u8::is_ascii_digit) {
                    pos += 1;
                }
            }
            if matches!(bytes.get(pos), Some(b'e' | b'E')) {
                pos += 1;
                if matches!(bytes.get(pos), Some(b'+' | b'-')) {
                    pos += 1;
                }
                if !bytes.get(pos).is_some_and(u8::is_ascii_digit) {
                    return None;
                }
                while bytes.get(pos).is_some_and(u8::is_ascii_digit) {
                    pos += 1;
                }
            }
            (pos > start).then_some(pos)
        }
    }
}

fn json_literal(json: &str, pos: usize, literal: &str) -> Option<usize> {
    json[pos..]
        .starts_with(literal)
        .then_some(pos + literal.len())
}

/// Decode the JSON string at `pos`, returning it and the position
/// after the closing quote.
fn json_string(json: &str, pos: usize) -> Option<(String, usize)> {
    let bytes = json.as_bytes();
    if bytes.get(pos) != Some(&b'"') {
        return None;
    }
    let mut decoded = String::new();
    let mut pos = pos + 1;
    loop {
        match bytes.get(pos)? {
            b'"' => return Some((decoded, pos + 1)),
            b'\\' => {
                let escape = *bytes.get(pos + 1)?;
                pos += 2;
                match escape {
                    b'"' => decoded.push('"'),
                    b'\\' => decoded.push('\\'),
                    b'/' => decoded.push('/'),
                    b'b' => decoded.push('\u{8}'),
                    b'f' => decoded.push('\u{c}'),
                    b'n' => decoded.push('\n'),
                    b'r' => decoded.push('\r'),
                    b't' => decoded.push('\t'),
                    b'u' => {
                        let (unit, next) = json_hex4(json, pos)?;
                        pos = next;
                        if (0xD800..0xDC00).contains(&unit) {
                            // A high surrogate pairs with a following
                            // \uDC00-\uDFFF; alone it decodes to the
                            // replacement character for key comparison.
                            if json[pos..].starts_with("\\u") {
                                if let Some((low, next)) = json_hex4(json, pos + 2) {
                                    if (0xDC00..0xE000).contains(&low) {
                                        let code =
                                            0x10000 + ((unit - 0xD800) << 10) + (low - 0xDC00);
                                        decoded.push(char::from_u32(code)?);
                                        pos = next;
                                        continue;
                                    }
                                }
                            }
                            decoded.push('\u{FFFD}');
                        } else {
                            decoded.push(char::from_u32(unit).unwrap_or('\u{FFFD}'));
                        }
                    }
                    _ => return None,
                }
            }
            byte if *byte < 0x20 => return None,
            _ => {
                let character = json[pos..].chars().next()?;
                decoded.push(character);
                pos += character.len_utf8();
            }
        }
    }
}

fn json_hex4(json: &str, pos: usize) -> Option<(u32, usize)> {
    let digits = json.get(pos..pos + 4)?;
    u32::from_str_radix(digits, 16).ok().map(|v| (v, pos + 4))
}

struct Parser {
    stack: Vec<Node>,
    entry: Option<Entry>,
    name: Option<String>,
    videos: Vec<RssVideo>,
    root_seen: bool,
}

impl Parser {
    fn run(&mut self, rss: &str) -> Result<(), RssError> {
        let rss = rss.strip_prefix('\u{FEFF}').unwrap_or(rss);
        let mut rest = rss;
        while !rest.is_empty() {
            if let Some(markup) = rest.strip_prefix('<') {
                rest = self.markup(markup)?;
            } else {
                let end = rest.find('<').unwrap_or(rest.len());
                self.text(&rest[..end])?;
                rest = &rest[end..];
            }
        }
        if !self.stack.is_empty() {
            return Err(xml_error("Unclosed tag"));
        }
        if !self.root_seen {
            return Err(RssError::InvalidFeed);
        }
        Ok(())
    }

    fn text(&mut self, raw: &str) -> Result<(), RssError> {
        if raw.contains("]]>") {
            return Err(xml_error("Unexpected CDATA close"));
        }
        let decoded = decode_entities(raw)?;
        match self.stack.last_mut() {
            // Text belongs to the innermost open element only, as in
            // the source's stack of node text.
            Some(node) => {
                if keeps_text(&node.local) {
                    if node.text.len() + decoded.len() > MAX_RSS_TEXT_LENGTH {
                        return Err(too_large());
                    }
                    node.text.push_str(&decoded);
                }
            }
            None if decoded.trim().is_empty() => {}
            None => return Err(xml_error("Text outside of root element")),
        }
        Ok(())
    }

    /// Handle markup after the `<`, returning what follows it.
    fn markup<'a>(&mut self, markup: &'a str) -> Result<&'a str, RssError> {
        if let Some(comment) = markup.strip_prefix("!--") {
            let end = comment
                .find("-->")
                .ok_or_else(|| xml_error("Unclosed comment"))?;
            return Ok(&comment[end + 3..]);
        }
        if let Some(cdata) = markup.strip_prefix("![CDATA[") {
            let end = cdata
                .find("]]>")
                .ok_or_else(|| xml_error("Unclosed CDATA section"))?;
            match self.stack.last_mut() {
                Some(node) => {
                    if keeps_text(&node.local) {
                        if node.text.len() + end > MAX_RSS_TEXT_LENGTH {
                            return Err(too_large());
                        }
                        node.text.push_str(&cdata[..end]);
                    }
                }
                None => return Err(xml_error("CDATA outside of root element")),
            }
            return Ok(&cdata[end + 3..]);
        }
        if markup.starts_with('!') {
            // A doctype or other declaration: skip to its `>`, past
            // any internal subset in brackets.
            let mut depth = 0usize;
            for (index, byte) in markup.bytes().enumerate() {
                match byte {
                    b'[' => depth += 1,
                    b']' => depth = depth.saturating_sub(1),
                    b'>' if depth == 0 => return Ok(&markup[index + 1..]),
                    _ => {}
                }
            }
            return Err(xml_error("Unclosed declaration"));
        }
        if let Some(pi) = markup.strip_prefix('?') {
            let end = pi
                .find("?>")
                .ok_or_else(|| xml_error("Unclosed processing instruction"))?;
            return Ok(&pi[end + 2..]);
        }
        if let Some(close) = markup.strip_prefix('/') {
            let end = close
                .find('>')
                .ok_or_else(|| xml_error("Unclosed closing tag"))?;
            let qualified = close[..end].trim();
            self.close_tag(qualified)?;
            return Ok(&close[end + 1..]);
        }
        self.open_tag(markup)
    }

    fn open_tag<'a>(&mut self, markup: &'a str) -> Result<&'a str, RssError> {
        let name_end = markup
            .find(|c: char| c.is_whitespace() || c == '/' || c == '>')
            .unwrap_or(markup.len());
        let qualified = &markup[..name_end];
        if qualified.is_empty() {
            return Err(xml_error("Invalid tag"));
        }
        let (prefix, local) = split_qualified(qualified)?;
        let mut rest = &markup[name_end..];
        let mut attributes: Vec<(String, String, String)> = Vec::new();
        let self_closing = loop {
            rest = rest.trim_start();
            if let Some(after) = rest.strip_prefix("/>") {
                rest = after;
                break true;
            }
            if let Some(after) = rest.strip_prefix('>') {
                rest = after;
                break false;
            }
            if attributes.len() >= MAX_RSS_ATTRIBUTES {
                return Err(too_large());
            }
            let attr_end = rest
                .find(|c: char| c.is_whitespace() || c == '=' || c == '/' || c == '>')
                .unwrap_or(rest.len());
            let attr_name = &rest[..attr_end];
            if attr_name.is_empty() {
                return Err(xml_error("Invalid attribute"));
            }
            rest = rest[attr_end..].trim_start();
            let Some(after_eq) = rest.strip_prefix('=') else {
                return Err(xml_error("Attribute without value"));
            };
            rest = after_eq.trim_start();
            let Some(quote) = rest.chars().next().filter(|c| *c == '"' || *c == '\'') else {
                return Err(xml_error("Unquoted attribute value"));
            };
            let value = &rest[quote.len_utf8()..];
            let value_end = value
                .find(quote)
                .ok_or_else(|| xml_error("Unclosed attribute value"))?;
            let raw_value = &value[..value_end];
            if raw_value.len() > MAX_RSS_ATTRIBUTE_LENGTH {
                return Err(too_large());
            }
            if raw_value.contains('<') {
                return Err(xml_error("Invalid character in attribute value"));
            }
            // Literal whitespace in an attribute value normalizes to
            // spaces; character references survive decoding after.
            let normalized: String = raw_value
                .chars()
                .map(|c| {
                    if matches!(c, '\t' | '\n' | '\r') {
                        ' '
                    } else {
                        c
                    }
                })
                .collect();
            let decoded = decode_entities(&normalized)?;
            if attributes.iter().any(|(name, _, _)| name == attr_name) {
                return Err(xml_error("Duplicate attribute"));
            }
            let (_, attr_local) = split_qualified(attr_name)?;
            attributes.push((attr_name.to_string(), attr_local.to_string(), decoded));
            rest = &value[value_end + quote.len_utf8()..];
        };

        let declared_prefixes: Vec<String> = attributes
            .iter()
            .filter_map(|(name, _, _)| name.strip_prefix("xmlns:").map(str::to_string))
            .collect();
        let bound = |prefix: &str| {
            prefix == "xml"
                || declared_prefixes.iter().any(|p| p == prefix)
                || self
                    .stack
                    .iter()
                    .any(|node| node.declared_prefixes.iter().any(|p| p == prefix))
        };
        if let Some(prefix) = prefix {
            if !bound(prefix) {
                return Err(xml_error("Unbound namespace prefix"));
            }
        }
        for (name, _, _) in &attributes {
            if let Some((attr_prefix, _)) = name.split_once(':') {
                if attr_prefix != "xmlns" && !bound(attr_prefix) {
                    return Err(xml_error("Unbound namespace prefix"));
                }
            }
        }

        if self.stack.is_empty() {
            if self.root_seen {
                return Err(xml_error("Multiple root elements"));
            }
            if local != "feed" {
                return Err(RssError::InvalidRoot);
            }
            self.root_seen = true;
        }
        if self.stack.len() >= MAX_RSS_DEPTH {
            return Err(too_large());
        }
        self.stack.push(Node {
            qualified: qualified.to_string(),
            local: local.to_string(),
            text: String::new(),
            declared_prefixes,
        });
        let depth = self.stack.len();
        if local == "entry" && depth == 2 {
            if self.videos.len() >= MAX_RSS_ENTRIES {
                return Err(too_large());
            }
            self.entry = Some(Entry::default());
        }
        if let Some(entry) = &mut self.entry {
            if local == "statistics" {
                if let Some(views) = attribute(&attributes, "views").and_then(parse_int) {
                    entry.view_count = Some(views);
                }
            }
            // Channel upload feeds link Shorts to /shorts/ instead of
            // the watch page.
            if local == "link" && depth == 3 {
                if let Some(href) = attribute(&attributes, "href") {
                    if href.starts_with("https://www.youtube.com/shorts/") {
                        entry.is_short = true;
                    }
                }
            }
        }
        if self_closing {
            self.close_tag(qualified)?;
        }
        Ok(rest)
    }

    fn close_tag(&mut self, qualified: &str) -> Result<(), RssError> {
        let Some(node) = self.stack.pop() else {
            return Err(xml_error("Closing tag without opening tag"));
        };
        if node.qualified != qualified {
            return Err(xml_error("Mismatched closing tag"));
        }
        let parent_local = self.stack.last().map(|parent| parent.local.as_str());
        if self.entry.is_some() {
            match node.local.as_str() {
                "videoId" => {
                    if let Some(entry) = &mut self.entry {
                        entry.video_id = Some(node.text.trim().to_string());
                    }
                }
                "title" if parent_local == Some("entry") => {
                    if let Some(entry) = &mut self.entry {
                        entry.title = Some(node.text);
                    }
                }
                "published" => {
                    if let Some(entry) = &mut self.entry {
                        entry.published = parse_published(&node.text);
                    }
                }
                "entry" if self.stack.len() == 1 => {
                    let entry = self.entry.take().expect("entry checked above");
                    let (Some(video_id), Some(title), Some(published)) =
                        (entry.video_id, entry.title, entry.published)
                    else {
                        return Err(RssError::InvalidEntry);
                    };
                    if video_id.is_empty() {
                        return Err(RssError::InvalidEntry);
                    }
                    self.videos.push(RssVideo {
                        video_id,
                        title,
                        published,
                        view_count: entry.view_count,
                        is_short: entry.is_short,
                        // Filled from the feed author once parsing
                        // ends, as the source maps them afterwards.
                        author_id: String::new(),
                        author: String::new(),
                    });
                }
                _ => {}
            }
        } else if node.local == "name" && parent_local == Some("author") {
            self.name = Some(node.text);
        }
        Ok(())
    }
}

fn attribute<'a>(attributes: &'a [(String, String, String)], local: &str) -> Option<&'a str> {
    attributes
        .iter()
        .find(|(_, attr_local, _)| attr_local == local)
        .map(|(_, _, value)| value.as_str())
}

/// Split a qualified name into prefix and local name. More than one
/// colon, or an empty side, is malformed under namespace processing.
fn split_qualified(qualified: &str) -> Result<(Option<&str>, &str), RssError> {
    match qualified.split_once(':') {
        None => Ok((None, qualified)),
        Some((prefix, local))
            if !prefix.is_empty() && !local.is_empty() && !local.contains(':') =>
        {
            Ok((Some(prefix), local))
        }
        Some(_) => Err(xml_error("Invalid qualified name")),
    }
}

/// Decode the five predefined entities and numeric character
/// references. Anything else after `&` is malformed, as strict XML
/// requires.
fn decode_entities(raw: &str) -> Result<String, RssError> {
    if !raw.contains('&') {
        return Ok(raw.to_string());
    }
    let mut decoded = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(at) = rest.find('&') {
        decoded.push_str(&rest[..at]);
        let entity = &rest[at + 1..];
        let end = entity
            .find(';')
            .ok_or_else(|| xml_error("Unterminated entity"))?;
        let name = &entity[..end];
        let character = match name {
            "amp" => '&',
            "lt" => '<',
            "gt" => '>',
            "quot" => '"',
            "apos" => '\'',
            _ => {
                let code = if let Some(hex) = name.strip_prefix("#x").or(name.strip_prefix("#X")) {
                    u32::from_str_radix(hex, 16)
                } else if let Some(decimal) = name.strip_prefix('#') {
                    decimal.parse::<u32>()
                } else {
                    return Err(xml_error("Unknown entity"));
                }
                .map_err(|_| xml_error("Invalid character reference"))?;
                // XML 1.0 characters only.
                if code == 0 || code == 0xFFFE || code == 0xFFFF {
                    return Err(xml_error("Invalid character reference"));
                }
                char::from_u32(code).ok_or_else(|| xml_error("Invalid character reference"))?
            }
        };
        decoded.push(character);
        rest = &entity[end + 1..];
    }
    decoded.push_str(rest);
    Ok(decoded)
}

/// JavaScript `Number.parseInt(text, 10)`, saturating where the
/// source's float would outgrow an integer.
fn parse_int(text: &str) -> Option<i64> {
    let text = text.trim_start();
    let (sign, digits) = match text.strip_prefix('-') {
        Some(rest) => (-1i64, rest),
        None => (1, text.strip_prefix('+').unwrap_or(text)),
    };
    let mut value: i64 = 0;
    let mut any = false;
    for digit in digits.bytes().take_while(u8::is_ascii_digit) {
        any = true;
        value = value
            .saturating_mul(10)
            .saturating_add(i64::from(digit - b'0'));
    }
    any.then_some(sign.saturating_mul(value))
}

/// `Date.parse` for the ISO 8601 forms YouTube emits, as epoch
/// milliseconds.
fn parse_published(text: &str) -> Option<i64> {
    let bytes = text.trim().as_bytes();
    let number = |range: std::ops::Range<usize>| -> Option<i64> {
        let digits = bytes.get(range)?;
        if digits.is_empty() || !digits.iter().all(u8::is_ascii_digit) {
            return None;
        }
        digits.iter().try_fold(0i64, |value, digit| {
            Some(value * 10 + i64::from(digit - b'0'))
        })
    };
    if bytes.len() < 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return None;
    }
    let year = number(0..4)?;
    let month = number(5..7)?;
    let day = number(8..10)?;
    if !(1..=12).contains(&month) || day < 1 || day > days_in_month(year, month) {
        return None;
    }
    let mut millis = days_from_civil(year, month, day) * 86_400_000;
    if bytes.len() == 10 {
        return Some(millis);
    }
    if !matches!(bytes[10], b'T' | b't' | b' ') || bytes.len() < 16 || bytes[13] != b':' {
        return None;
    }
    let hour = number(11..13)?;
    let minute = number(14..16)?;
    if hour > 23 || minute > 59 {
        return None;
    }
    millis += (hour * 60 + minute) * 60_000;
    let mut pos = 16;
    if bytes.get(pos) == Some(&b':') {
        let second = number(pos + 1..pos + 3)?;
        if second > 59 {
            return None;
        }
        millis += second * 1000;
        pos += 3;
        if matches!(bytes.get(pos), Some(b'.' | b',')) {
            let start = pos + 1;
            let mut end = start;
            while bytes.get(end).is_some_and(u8::is_ascii_digit) {
                end += 1;
            }
            if end == start {
                return None;
            }
            // Truncate past milliseconds, as `Date.parse` does.
            let fraction = &bytes[start..end.min(start + 3)];
            let mut scale = 100;
            for digit in fraction {
                millis += i64::from(digit - b'0') * scale;
                scale /= 10;
            }
            pos = end;
        }
    }
    match bytes.get(pos) {
        None => Some(millis),
        Some(b'Z' | b'z') if pos + 1 == bytes.len() => Some(millis),
        Some(sign @ (b'+' | b'-')) => {
            let offset = &bytes[pos + 1..];
            let (hours, minutes) = match offset.len() {
                2 => (number(pos + 1..pos + 3)?, 0),
                4 => (number(pos + 1..pos + 3)?, number(pos + 3..pos + 5)?),
                5 if offset[2] == b':' => (number(pos + 1..pos + 3)?, number(pos + 4..pos + 6)?),
                _ => return None,
            };
            if hours > 23 || minutes > 59 {
                return None;
            }
            let offset_ms = (hours * 60 + minutes) * 60_000;
            Some(if *sign == b'+' {
                millis - offset_ms
            } else {
                millis + offset_ms
            })
        }
        _ => None,
    }
}

fn days_in_month(year: i64, month: i64) -> i64 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        _ if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) => 29,
        _ => 28,
    }
}

/// Days since 1970-01-01 for a civil date (Howard Hinnant's
/// algorithm).
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year_of_era = year.rem_euclid(400);
    let month_prime = (month + 9) % 12;
    let day_of_year = (153 * month_prime + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

#[cfg(test)]
mod tests {
    use super::*;

    // The subscription-background test's feed, verbatim in shape.
    const FEED: &str = "<feed xmlns=\"http://www.w3.org/2005/Atom\" \
        xmlns:yt=\"http://www.youtube.com/xml/schemas/2015\" \
        xmlns:media=\"http://search.yahoo.com/mrss/\">\
        <author><name>Channel &amp; friends</name></author>\
        <entry><yt:videoId>test</yt:videoId>\
        <title><![CDATA[A < B]]></title>\
        <published>2026-09-14T08:00:00Z</published>\
        <media:statistics views=\"42\"/></entry></feed>";

    #[test]
    fn parses_namespaces_escaped_titles_and_cdata() {
        let feed = parse_subscription_rss(FEED, "UCtest").unwrap();
        assert_eq!(feed.name, "Channel & friends");
        let [video] = feed.videos.as_slice() else {
            panic!("expected one video");
        };
        assert_eq!(video.video_id, "test");
        assert_eq!(video.title, "A < B");
        assert_eq!(video.author, "Channel & friends");
        assert_eq!(video.author_id, "UCtest");
        assert_eq!(video.view_count, Some(42));
        assert!(!video.is_short);
        assert_eq!(video.published, 1_789_372_800_000);
    }

    #[test]
    fn background_rss_branch_marks_shorts_entries() {
        let videos = parse_background_rss_feed(FEED, "UCtest", "shorts").unwrap();
        assert!(videos[0].is_short);
        let videos = parse_background_rss_feed(FEED, "UCtest", "videos").unwrap();
        assert!(!videos[0].is_short);
    }

    #[test]
    fn rejects_malformed_and_non_feed_bodies() {
        // The background test's malformed feed.
        assert!(parse_subscription_rss("<feed><entry></feed>", "UCtest").is_err());
        // A successful 200 body that is not a feed is a failure, not
        // a channel without videos.
        assert_eq!(
            parse_subscription_rss(
                "<!DOCTYPE html><html><body>Please verify</body></html>",
                "UCtest"
            ),
            Err(RssError::InvalidRoot)
        );
        assert_eq!(
            parse_subscription_rss("", "UCtest"),
            Err(RssError::InvalidFeed)
        );
        assert_eq!(
            parse_subscription_rss("  \n ", "UCtest"),
            Err(RssError::InvalidFeed)
        );
    }

    #[test]
    fn shorts_links_mark_entries_and_watch_links_do_not() {
        // The subscription-upload-check test's channel feed.
        let entry = |video_id: &str, path: &str, published: &str| {
            format!(
                "<entry><yt:videoId>{video_id}</yt:videoId><title>Upload</title>\
                 <link rel=\"alternate\" href=\"https://www.youtube.com/{path}{video_id}\"/>\
                 <published>{published}</published></entry>"
            )
        };
        let feed = format!(
            "<feed xmlns=\"http://www.w3.org/2005/Atom\" \
             xmlns:yt=\"http://www.youtube.com/xml/schemas/2015\">\
             <author><name>Channel</name></author>{}{}{}</feed>",
            entry("newShort", "shorts/", "2026-01-11T00:00:00Z"),
            entry("knownVideo", "watch?v=", "2026-01-09T23:30:00Z"),
            entry("liveRecording", "watch?v=", "2026-01-08T00:00:00Z"),
        );
        let videos = parse_subscription_rss(&feed, "UC0").unwrap().videos;
        assert_eq!(
            videos.iter().map(|v| v.is_short).collect::<Vec<_>>(),
            [true, false, false]
        );
        assert_eq!(videos[0].published, 1_768_089_600_000);
        assert_eq!(videos[1].published, 1_768_001_400_000);
        // No statistics element: the source's `viewCount: null`.
        assert_eq!(videos[0].view_count, None);
    }

    #[test]
    fn entry_fields_follow_the_source_stack_rules() {
        // media:title is not the entry title, a name inside an entry
        // is not the channel name, and the author element may follow
        // the entries because the source maps it on afterwards.
        let feed = "<feed xmlns:yt=\"urn:yt\" xmlns:media=\"urn:media\">\
            <entry><yt:videoId>  abc  </yt:videoId><title>Real &lt;title&gt; &#8212; &#x263A;</title>\
            <author><name>Inner</name></author>\
            <published>2026-09-14T10:00:00.1239+02:00</published>\
            <media:group><media:title>Grouped</media:title>\
            <media:statistics views=\"7\"/></media:group></entry>\
            <author><name>Late Channel</name></author></feed>";
        let feed = parse_subscription_rss(feed, "UCx").unwrap();
        assert_eq!(feed.name, "Late Channel");
        let video = &feed.videos[0];
        assert_eq!(video.video_id, "abc");
        assert_eq!(video.title, "Real <title> \u{2014} \u{263A}");
        assert_eq!(video.author, "Late Channel");
        assert_eq!(video.view_count, Some(7));
        // 10:00 at +02:00 is 08:00 UTC; the fraction truncates.
        assert_eq!(video.published, 1_789_372_800_123);
    }

    #[test]
    fn invalid_entries_and_missing_author_fail() {
        let wrap = |entry: &str| {
            format!("<feed xmlns:yt=\"urn:yt\"><author><name>C</name></author>{entry}</feed>")
        };
        let good = "<entry><yt:videoId>v</yt:videoId><title>T</title>\
                    <published>2026-09-14T08:00:00Z</published></entry>";
        assert!(parse_subscription_rss(&wrap(good), "UC").is_ok());
        // Missing or empty videoId, missing title, unparseable date.
        for entry in [
            "<entry><title>T</title><published>2026-09-14T08:00:00Z</published></entry>",
            "<entry><yt:videoId> </yt:videoId><title>T</title><published>2026-09-14T08:00:00Z</published></entry>",
            "<entry><yt:videoId>v</yt:videoId><published>2026-09-14T08:00:00Z</published></entry>",
            "<entry><yt:videoId>v</yt:videoId><title>T</title><published>soon</published></entry>",
            "<entry><yt:videoId>v</yt:videoId><title>T</title><published>2026-02-30T08:00:00Z</published></entry>",
        ] {
            assert_eq!(
                parse_subscription_rss(&wrap(entry), "UC"),
                Err(RssError::InvalidEntry),
                "{entry}"
            );
        }
        // An empty title is a string, so the source accepts it.
        let empty_title = "<entry><yt:videoId>v</yt:videoId><title/>\
                           <published>2026-09-14</published></entry>";
        let videos = parse_subscription_rss(&wrap(empty_title), "UC")
            .unwrap()
            .videos;
        assert_eq!(videos[0].title, "");
        assert_eq!(videos[0].published, 1_789_344_000_000);
        // No author name anywhere: not a usable feed.
        assert_eq!(
            parse_subscription_rss(&format!("<feed xmlns:yt=\"urn:yt\">{good}</feed>"), "UC"),
            Err(RssError::InvalidFeed)
        );
        // A feed with an author and no entries is valid and empty.
        let empty =
            parse_subscription_rss("<feed><author><name>C</name></author></feed>", "UC").unwrap();
        assert!(empty.videos.is_empty());
    }

    #[test]
    fn statistics_views_parse_like_parse_int() {
        let feed = |views: &str| {
            format!(
                "<feed xmlns:yt=\"urn:yt\" xmlns:media=\"urn:media\">\
                 <author><name>C</name></author><entry><yt:videoId>v</yt:videoId>\
                 <title>T</title><published>2026-09-14T08:00:00Z</published>\
                 <media:statistics views=\"{views}\"/></entry></feed>"
            )
        };
        let views =
            |text: &str| parse_subscription_rss(&feed(text), "UC").unwrap().videos[0].view_count;
        assert_eq!(views("0"), Some(0));
        assert_eq!(views(" 42 views"), Some(42));
        assert_eq!(views("-5"), Some(-5));
        assert_eq!(views("many"), None);
        assert_eq!(views(""), None);
    }

    #[test]
    fn strict_xml_rejections() {
        for feed in [
            // Unbound prefix.
            "<feed><author><name>C</name></author><entry><yt:videoId>v</yt:videoId></entry></feed>",
            // Unknown entity and a bare ampersand.
            "<feed><author><name>C &nbsp; D</name></author></feed>",
            "<feed><author><name>C & D</name></author></feed>",
            // Unclosed root, mismatched close, duplicate attribute.
            "<feed><author><name>C</name></author>",
            "<feed><author><name>C</name></authr></feed>",
            "<feed><author><name a=\"1\" a=\"2\">C</name></author></feed>",
        ] {
            assert!(parse_subscription_rss(feed, "UC").is_err(), "{feed}");
        }
    }

    #[test]
    fn oversized_feeds_are_rejected_but_long_descriptions_are_not() {
        let deep = format!("<feed>{}</feed>", "<x>".repeat(64));
        assert_eq!(
            parse_subscription_rss(&deep, "UC"),
            Err(xml_error("Feed exceeds size limits"))
        );
        let entry = "<entry><yt:videoId>v</yt:videoId><title>T</title>\
                     <published>2026-01-01T00:00:00Z</published></entry>";
        let many = format!(
            "<feed xmlns:yt=\"urn:yt\"><author><name>C</name></author>{}</feed>",
            entry.repeat(MAX_RSS_ENTRIES + 1)
        );
        assert!(parse_subscription_rss(&many, "UC").is_err());
        let mut attributes = String::new();
        for i in 0..=MAX_RSS_ATTRIBUTES {
            attributes.push_str(&format!(" a{i}=\"1\""));
        }
        let wide = format!("<feed{attributes}><author><name>C</name></author></feed>");
        assert!(parse_subscription_rss(&wide, "UC").is_err());
        let long_title = format!(
            "<feed xmlns:yt=\"urn:yt\"><author><name>C</name></author><entry>\
             <yt:videoId>v</yt:videoId><title>{}</title>\
             <published>2026-01-01T00:00:00Z</published></entry></feed>",
            "x".repeat(MAX_RSS_TEXT_LENGTH + 1)
        );
        assert!(parse_subscription_rss(&long_title, "UC").is_err());
        let long_description = format!(
            "<feed xmlns:yt=\"urn:yt\"><author><name>C</name></author><entry>\
             <yt:videoId>v</yt:videoId><title>T</title>\
             <published>2026-01-01T00:00:00Z</published>\
             <description>{}</description></entry></feed>",
            "x".repeat(1024 * 1024)
        );
        assert_eq!(
            parse_subscription_rss(&long_description, "UC")
                .unwrap()
                .videos
                .len(),
            1
        );
    }

    #[test]
    fn premiere_candidate_is_at_most_one_view() {
        assert!(is_rss_upcoming_premiere_candidate(Some(0)));
        assert!(is_rss_upcoming_premiere_candidate(Some(1)));
        assert!(!is_rss_upcoming_premiere_candidate(Some(2)));
        assert!(!is_rss_upcoming_premiere_candidate(None));
    }

    #[test]
    fn upcoming_info_distinguishes_uploads_premieres_and_live() {
        // The watch-page shapes from the background enrichment test.
        let ordinary = parse_rss_upcoming_info(
            "var ytInitialPlayerResponse = {\"videoDetails\":{\"isLive\":false}};",
        );
        assert_eq!(
            ordinary,
            RssUpcomingInfo {
                is_upcoming: false,
                is_live: Some(false),
                is_premiere: None,
                premiere_date_ms: None,
            }
        );
        let live = parse_rss_upcoming_info(
            "var ytInitialPlayerResponse = {\"videoDetails\":{\"isLive\":true},\
             \"microformat\":{\"playerMicroformatRenderer\":\
             {\"liveBroadcastDetails\":{\"isLiveNow\":true}}}};",
        );
        assert!(!live.is_upcoming);
        assert_eq!(live.is_live, Some(true));
        let premiere = parse_rss_upcoming_info(
            "var ytInitialPlayerResponse = {\"videoDetails\":{\"isLive\":true,\
             \"isLiveContent\":false},\"isUpcoming\":true,\
             \"scheduledStartTime\":\"1800000000\"};",
        );
        assert_eq!(
            premiere,
            RssUpcomingInfo {
                is_upcoming: true,
                is_live: None,
                is_premiere: Some(true),
                premiere_date_ms: Some(1_800_000_000_000),
            }
        );
    }

    #[test]
    fn upcoming_info_tolerates_missing_or_malformed_player_data() {
        // No player response at all: premiere stays undefined.
        let info = parse_rss_upcoming_info("\"isUpcoming\":true");
        assert!(info.is_upcoming);
        assert_eq!(info.is_premiere, None);
        assert_eq!(info.premiere_date_ms, None);
        // Malformed embedded JSON: the flag remains useful.
        let info = parse_rss_upcoming_info(
            "\"isUpcoming\" : true, var ytInitialPlayerResponse = {\"videoDetails\":};",
        );
        assert!(info.is_upcoming);
        assert_eq!(info.is_premiere, None);
        // Live with no explicit content marker: undefined, not false.
        let info = parse_rss_upcoming_info(
            "\"isUpcoming\":true var ytInitialPlayerResponse = \
             {\"videoDetails\":{\"isLive\":true}};",
        );
        assert_eq!(info.is_premiere, None);
        // Live content is a stream, not a premiere; a missing
        // videoDetails is not live at all.
        let info = parse_rss_upcoming_info(
            "\"isUpcoming\":true var ytInitialPlayerResponse = \
             {\"videoDetails\":{\"isLive\":true,\"isLiveContent\":true}};",
        );
        assert_eq!(info.is_premiere, Some(false));
        let info = parse_rss_upcoming_info(
            "\"isUpcoming\":true var ytInitialPlayerResponse = {\"playabilityStatus\":{}};",
        );
        assert_eq!(info.is_premiere, Some(false));
    }

    #[test]
    fn validators_round_trip_and_drop_blanks() {
        let validators = FeedValidators::from_response_headers(&[
            ("ETag".into(), " \"abc\" ".into()),
            (
                "last-modified".into(),
                "Wed, 23 Dec 2026 00:00:00 GMT".into(),
            ),
            ("etag".into(), "\"later\"".into()),
        ]);
        assert_eq!(
            validators.conditional_headers(),
            [
                ("If-None-Match".to_string(), "\"abc\"".to_string()),
                (
                    "If-Modified-Since".to_string(),
                    "Wed, 23 Dec 2026 00:00:00 GMT".to_string()
                ),
            ]
        );
        // Nothing kept, nothing sent: no invented validators.
        assert!(FeedValidators::default().conditional_headers().is_empty());
        let blank = FeedValidators {
            etag: Some("  ".into()),
            last_modified: None,
        };
        assert!(blank.conditional_headers().is_empty());
        // A poisoned cached value degrades to an unconditional
        // fetch instead of a request the transport rejects whole.
        let poisoned = FeedValidators {
            etag: Some("\"abc\"\r\nInjected: yes".into()),
            last_modified: Some("x".repeat(513)),
        };
        assert!(poisoned.conditional_headers().is_empty());
        // Same on the way in: an unusable first ETag does not hide
        // a usable second one, and a weak validator passes verbatim.
        let picked = FeedValidators::from_response_headers(&[
            ("ETag".into(), "\"a\"\nInjected: yes".into()),
            ("ETag".into(), "W/\"weak\"".into()),
        ]);
        assert_eq!(picked.etag.as_deref(), Some("W/\"weak\""));
    }

    #[test]
    fn refresh_classification_is_honest_about_status() {
        // 304 has no body; it is not an invalid or empty feed.
        assert_eq!(
            classify_rss_refresh(304, "", "UCtest", "videos"),
            Ok(RssRefresh::NotModified)
        );
        // HTTP failures keep their status for the caller's
        // 404/429/outage decision; the body is never parsed.
        for status in [404, 429, 500] {
            assert_eq!(
                classify_rss_refresh(status, FEED, "UCtest", "videos"),
                Err(RssRefreshError::Http(status))
            );
        }
        // A malformed 2xx body is a parse error, not zero videos.
        assert!(matches!(
            classify_rss_refresh(200, "<html>verify</html>", "UCtest", "videos"),
            Err(RssRefreshError::Parse(_))
        ));
        let Ok(RssRefresh::Updated(videos)) = classify_rss_refresh(200, FEED, "UCtest", "shorts")
        else {
            panic!("expected updated videos");
        };
        assert!(videos[0].is_short);
    }

    #[test]
    fn merge_dedupes_fresh_wins_and_sorts_newest_first() {
        let video = |id: &str, published: i64, views: i64| RssVideo {
            video_id: id.into(),
            title: id.into(),
            published,
            view_count: Some(views),
            is_short: false,
            author_id: "UC".into(),
            author: "C".into(),
        };
        let merged = merge_rss_videos(
            vec![video("old", 100, 1), video("kept", 300, 1)],
            vec![
                video("new", 200, 5),
                video("old", 100, 9),
                video("new", 200, 6),
            ],
        );
        let ids: Vec<_> = merged.iter().map(|v| v.video_id.as_str()).collect();
        assert_eq!(ids, ["kept", "new", "old"]);
        // Fresh copies win, including the first of an in-feed dupe.
        assert_eq!(merged[1].view_count, Some(5));
        assert_eq!(merged[2].view_count, Some(9));
        assert!(merge_rss_videos(Vec::new(), Vec::new()).is_empty());
    }

    #[test]
    fn conditional_refresh_carries_validators_end_to_end() {
        use crate::http::{Error, Request, Response, ResponseWithHeaders, Transport};
        use std::collections::VecDeque;
        use std::sync::Mutex;

        struct FakeFeed {
            responses: Mutex<VecDeque<Result<ResponseWithHeaders, Error>>>,
            requests: Mutex<Vec<Request>>,
        }
        impl Transport for FakeFeed {
            fn send(&self, _request: &Request) -> Result<Response, Error> {
                panic!("refresh must ask for headers")
            }
            fn send_with_headers(&self, request: &Request) -> Result<ResponseWithHeaders, Error> {
                self.requests.lock().unwrap().push(request.clone());
                self.responses.lock().unwrap().pop_front().unwrap()
            }
        }
        let headed = |status: u16, headers: &[(&str, &str)], body: &str| {
            Ok(ResponseWithHeaders {
                response: Response {
                    status,
                    body: body.to_owned(),
                },
                headers: headers
                    .iter()
                    .map(|(k, v)| (k.to_string(), v.to_string()))
                    .collect(),
            })
        };
        let fake = FakeFeed {
            responses: Mutex::new(
                vec![
                    headed(
                        200,
                        &[
                            ("ETag", "\"v1\""),
                            ("Last-Modified", "Wed, 23 Dec 2026 00:00:00 GMT"),
                        ],
                        FEED,
                    ),
                    // 304 repeats only Last-Modified, with a new value.
                    headed(
                        304,
                        &[("Last-Modified", "Thu, 24 Dec 2026 00:00:00 GMT")],
                        "",
                    ),
                    // A later 200 without validators clears the pair.
                    headed(200, &[], FEED),
                    headed(429, &[], "slow down"),
                    Err(Error::Network("connection refused".into())),
                ]
                .into(),
            ),
            requests: Mutex::new(Vec::new()),
        };
        let url = "https://www.youtube.com/feeds/videos.xml?channel_id=UCtest";

        // First refresh: nothing to send, validators come back.
        let outcome = refresh_rss_feed(
            &fake,
            url,
            &FeedValidators::default(),
            "UCtest",
            "videos",
            None,
        )
        .unwrap();
        assert!(matches!(outcome.refresh, RssRefresh::Updated(ref v) if v.len() == 1));
        assert_eq!(outcome.validators.etag.as_deref(), Some("\"v1\""));
        assert_eq!(
            outcome.validators.last_modified.as_deref(),
            Some("Wed, 23 Dec 2026 00:00:00 GMT")
        );

        // Second: both validators go out, 304 keeps the cached
        // entries, the repeated field updates, the omitted one stays.
        let outcome =
            refresh_rss_feed(&fake, url, &outcome.validators, "UCtest", "videos", None).unwrap();
        assert_eq!(outcome.refresh, RssRefresh::NotModified);
        assert_eq!(outcome.validators.etag.as_deref(), Some("\"v1\""));
        assert_eq!(
            outcome.validators.last_modified.as_deref(),
            Some("Thu, 24 Dec 2026 00:00:00 GMT")
        );

        // Third: a 200 with no validators clears the cached pair.
        let outcome =
            refresh_rss_feed(&fake, url, &outcome.validators, "UCtest", "videos", None).unwrap();
        assert_eq!(outcome.validators, FeedValidators::default());

        // Errors hand nothing back; the caller keeps its pair.
        assert_eq!(
            refresh_rss_feed(
                &fake,
                url,
                &FeedValidators::default(),
                "UCtest",
                "videos",
                None
            ),
            Err(RssRefreshError::Http(429))
        );
        assert_eq!(
            refresh_rss_feed(
                &fake,
                url,
                &FeedValidators::default(),
                "UCtest",
                "videos",
                None
            ),
            Err(RssRefreshError::Transport(Error::Network(
                "connection refused".into()
            )))
        );

        let requests = fake.requests.lock().unwrap();
        assert!(requests[0].headers.is_empty());
        assert_eq!(
            requests[1].headers,
            [
                ("If-None-Match".to_string(), "\"v1\"".to_string()),
                (
                    "If-Modified-Since".to_string(),
                    "Wed, 23 Dec 2026 00:00:00 GMT".to_string()
                ),
            ]
        );
        assert!(requests.iter().all(|r| r.url == url));
    }
}

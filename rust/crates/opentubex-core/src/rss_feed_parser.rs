//! Port of the pure decisions in `src/renderer/helpers/rssFeedParser.js`.
//!
//! Caller boundary: the XML/HTML parsing (`DOMParser`), reading element
//! text and attributes, and decoding charsets beyond UTF-8, UTF-16, and
//! Latin-1 stay with the caller, as do the podcast helpers from
//! `podcasts.js`. It hands in the extracted strings; this module owns
//! which of them are accepted and in what order. Feeds come from any
//! server, so everything read from them is untrusted: links must be web
//! URLs, and HTML is only ever read as text.

/// The longest description an item keeps, in characters.
pub const MAX_RSS_DESCRIPTION_LENGTH: usize = 1500;
/// Only the newest items of each feed keep their description and
/// chapters, which keeps the cached items of feeds with long back
/// catalogs small.
pub const MAX_DETAILED_RSS_ITEMS: usize = 100;
/// Feeds use a handful of HTML entities; this bounds the work for
/// malformed ones.
pub const MAX_REPAIRED_ENTITY_NAMES: usize = 256;

/// Whether the item at `index` (newest first) keeps its description and
/// chapters.
pub fn keeps_detailed_content(index: usize) -> bool {
    index < MAX_DETAILED_RSS_ITEMS
}

/// Newest first, undated items last. Returns the subtraction the
/// original sorts by, so two undated items compare as `NaN` there too.
pub fn compare_feed_items(a_published: Option<f64>, b_published: Option<f64>) -> f64 {
    b_published.unwrap_or(f64::NEG_INFINITY) - a_published.unwrap_or(f64::NEG_INFINITY)
}

/// Time zone names that feeds use although `Date.parse` only knows the
/// North American ones, without those that name several zones, such as
/// BST and IST. Offsets are minutes east of UTC.
const TIME_ZONE_OFFSETS: [(&str, i64); 20] = [
    ("WET", 0),
    ("WEST", 60),
    ("CET", 60),
    ("MET", 60),
    ("CEST", 120),
    ("MEST", 120),
    ("EET", 120),
    ("SAST", 120),
    ("EEST", 180),
    ("MSK", 180),
    ("HKT", 480),
    ("AWST", 480),
    ("JST", 540),
    ("KST", 540),
    ("ACST", 570),
    ("AEST", 600),
    ("ACDT", 630),
    ("AEDT", 660),
    ("NZST", 720),
    ("NZDT", 780),
];

/// The zone names `Date.parse` itself knows, which the original reaches
/// before it ever consults the table above.
const DATE_PARSE_ZONE_OFFSETS: [(&str, i64); 11] = [
    ("EST", -300),
    ("EDT", -240),
    ("CST", -360),
    ("CDT", -300),
    ("MST", -420),
    ("MDT", -360),
    ("PST", -480),
    ("PDT", -420),
    ("GMT", 0),
    ("UTC", 0),
    ("UT", 0),
];

fn zone_offset_minutes(name: &str) -> Option<i64> {
    TIME_ZONE_OFFSETS
        .iter()
        .chain(&DATE_PARSE_ZONE_OFFSETS)
        .find(|(zone, _)| zone.eq_ignore_ascii_case(name))
        .map(|(_, offset)| *offset)
}

/// A numeric zone offset such as `+0100`, `+01:00`, or `+01`, in
/// minutes east of UTC.
fn numeric_offset_minutes(text: &str) -> Option<i64> {
    let (sign, digits) = match text.strip_prefix('+') {
        Some(digits) => (1, digits),
        None => (-1, text.strip_prefix('-')?),
    };
    let digits: String = digits.chars().filter(|c| *c != ':').collect();
    if digits.is_empty() || digits.len() > 4 || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let padded = format!("{digits:0<4}");
    let hours: i64 = padded[..2].parse().ok()?;
    let minutes: i64 = padded[2..].parse().ok()?;
    if hours > 14 || minutes > 59 || (hours == 14 && minutes != 0) {
        return None;
    }
    Some(sign * (hours * 60 + minutes))
}

/// Splits the zone off the end of a feed date, returning the rest and
/// the offset in minutes east of UTC. A trailing name that no table
/// knows, such as BST or IST, leaves the item undated, as upstream.
/// A date without a zone is read as UTC, as elsewhere in this crate,
/// where JavaScript would read it as local time.
fn split_zone(text: &str) -> Option<(&str, i64)> {
    if let Some(body) = text.strip_suffix(['Z', 'z']) {
        if body.chars().next_back().is_some_and(|c| c.is_ascii_digit()) {
            return Some((body, 0));
        }
    }
    let (body, last) = match text.rsplit_once(char::is_whitespace) {
        Some((body, last)) => (body.trim_end(), last),
        None => ("", text),
    };
    if !body.is_empty() {
        if last.bytes().all(|b| b.is_ascii_alphabetic())
            && (2..=4).contains(&last.len())
            && !last.eq_ignore_ascii_case("am")
            && !last.eq_ignore_ascii_case("pm")
        {
            return zone_offset_minutes(last).map(|offset| (body, offset));
        }
        if let Some(offset) = numeric_offset_minutes(last) {
            return Some((body, offset));
        }
    }
    // An offset written against the time, as ISO dates write it.
    if let Some(at) = text.rfind(['+', '-']) {
        let (body, offset) = text.split_at(at);
        if body.contains(':') {
            if let Some(offset) = numeric_offset_minutes(offset) {
                return Some((body, offset));
            }
        }
    }
    Some((text, 0))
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

fn month_days(year: i64, month: i64) -> i64 {
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    [
        31,
        if leap { 29 } else { 28 },
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ][(month - 1) as usize]
}

/// `hh:mm`, `hh:mm:ss`, or with a fraction, as milliseconds into the
/// day. `meridiem` is `Some(true)` for PM, `Some(false)` for AM.
fn time_of_day_ms(text: &str, meridiem: Option<bool>) -> Option<i64> {
    let mut parts = text.split(':');
    let hour: i64 = parts.next()?.parse().ok()?;
    let minute: i64 = parts.next()?.parse().ok()?;
    let (second, fraction_ms) = match parts.next() {
        Some(second) => match second.split_once('.') {
            Some((second, fraction))
                if !fraction.is_empty() && fraction.bytes().all(|b| b.is_ascii_digit()) =>
            {
                let fraction: String = fraction.chars().chain("000".chars()).take(3).collect();
                (second.parse().ok()?, fraction.parse::<i64>().ok()?)
            }
            Some(_) => return None,
            None => (second.parse().ok()?, 0),
        },
        None => (0, 0),
    };
    if parts.next().is_some() || minute > 59 || second > 60 {
        return None;
    }
    let hour = match meridiem {
        Some(pm) if (1..=12).contains(&hour) => hour % 12 + if pm { 12 } else { 0 },
        Some(_) => return None,
        None if hour <= 23 => hour,
        None => return None,
    };
    Some(((hour * 60 + minute) * 60 + second) * 1000 + fraction_ms)
}

const MONTH_NAMES: [&str; 12] = [
    "january",
    "february",
    "march",
    "april",
    "may",
    "june",
    "july",
    "august",
    "september",
    "october",
    "november",
    "december",
];

const WEEKDAY_NAMES: [&str; 7] = [
    "monday",
    "tuesday",
    "wednesday",
    "thursday",
    "friday",
    "saturday",
    "sunday",
];

/// A month or weekday name as feeds write it: the full name or an
/// abbreviation of at least three letters, in any case.
fn name_index(names: &[&str], token: &str) -> Option<usize> {
    let token = token.to_ascii_lowercase();
    if token.len() < 3 || !token.bytes().all(|b| b.is_ascii_alphabetic()) {
        return None;
    }
    names.iter().position(|name| name.starts_with(&token))
}

/// Milliseconds since 1970 for a feed date, or `None` when it does not
/// parse, which leaves the item undated. The shapes feeds use are the
/// RFC 822 one (`Wed, 30 Dec 2026 10:00:00 CET`) and ISO 8601
/// (`2026-12-30T10:00:00+01:00`), with a numeric offset, a zone name
/// from the tables above in any case, or no zone at all. Impossible
/// dates such as 30 February are rejected rather than rolled over.
pub fn parse_feed_date(text: &str) -> Option<i64> {
    let text = text.trim();
    if text.is_empty() || text.chars().any(char::is_control) {
        return None;
    }
    let (body, offset_minutes) = split_zone(text)?;
    let (year, month, day, time_ms) = if body.len() > 4
        && body.as_bytes()[..4].iter().all(|b| b.is_ascii_digit())
        && body.as_bytes()[4] == b'-'
    {
        let (date, time) = match body.split_once(['T', 't', ' ']) {
            Some((date, time)) => (date, Some(time.trim())),
            None => (body, None),
        };
        let mut parts = date.split('-');
        let year: i64 = parts.next()?.parse().ok()?;
        let month: i64 = parts.next()?.parse().ok()?;
        let day: i64 = parts.next()?.parse().ok()?;
        if parts.next().is_some() {
            return None;
        }
        let time_ms = match time {
            Some(time) if !time.is_empty() => time_of_day_ms(time, None)?,
            _ => 0,
        };
        (year, month, day, time_ms)
    } else {
        let mut year = None;
        let mut month = None;
        let mut day = None;
        let mut time = None;
        let mut meridiem = None;
        for token in body.split_whitespace() {
            let token = token.trim_matches(',');
            if token.is_empty() || name_index(&WEEKDAY_NAMES, token).is_some() {
                continue;
            }
            if let Some(index) = name_index(&MONTH_NAMES, token) {
                if month.replace(index as i64 + 1).is_some() {
                    return None;
                }
            } else if token.contains(':') {
                if time.replace(token).is_some() {
                    return None;
                }
            } else if token.eq_ignore_ascii_case("am") || token.eq_ignore_ascii_case("pm") {
                if meridiem.replace(token.eq_ignore_ascii_case("pm")).is_some() {
                    return None;
                }
            } else if token.bytes().all(|b| b.is_ascii_digit()) {
                let value: i64 = token.parse().ok()?;
                if token.len() == 4 || value > 31 {
                    if year.replace(value).is_some() {
                        return None;
                    }
                } else if day.is_none() {
                    day = Some(value);
                } else if year.replace(value).is_some() {
                    return None;
                }
            } else {
                return None;
            }
        }
        let year = year?;
        // Two-digit years follow RFC 2822: 00-49 are 2000s, 50-99 1900s.
        let year = if year < 100 {
            year + if year < 50 { 2000 } else { 1900 }
        } else {
            year
        };
        let time_ms = match time {
            Some(time) => time_of_day_ms(time, meridiem)?,
            None if meridiem.is_some() => return None,
            None => 0,
        };
        (year, month?, day?, time_ms)
    };
    if !(1..=12).contains(&month) || day < 1 || day > month_days(year, month) {
        return None;
    }
    days_from_civil(year, month, day)
        .checked_mul(86_400_000)?
        .checked_add(time_ms)?
        .checked_sub(offset_minutes * 60_000)
}

/// An item's publication date from its date elements, in upstream
/// order: publication dates win over update dates, whatever their
/// order in the feed, and an element that does not parse falls
/// through to the next one.
pub fn item_published(
    published: Option<&str>,
    pub_date: Option<&str>,
    issued: Option<&str>,
    date: Option<&str>,
    updated: Option<&str>,
) -> Option<i64> {
    [published, pub_date, issued, date, updated]
        .into_iter()
        .flatten()
        .find_map(parse_feed_date)
}

/// A parsed web URL, as far as normalization needs it.
struct WebUrl {
    scheme: String,
    host: String,
    port: Option<u16>,
    path: String,
    query: Option<String>,
    fragment: Option<String>,
}

impl WebUrl {
    fn href(&self) -> String {
        let mut href = format!("{}://{}", self.scheme, self.host);
        if let Some(port) = self.port {
            href.push_str(&format!(":{port}"));
        }
        href.push_str(if self.path.is_empty() {
            "/"
        } else {
            &self.path
        });
        if let Some(query) = &self.query {
            href.push('?');
            href.push_str(query);
        }
        if let Some(fragment) = &self.fragment {
            href.push('#');
            href.push_str(fragment);
        }
        href
    }
}

fn split_query_fragment(rest: &str) -> (&str, Option<String>, Option<String>) {
    let (before_fragment, fragment) = match rest.split_once('#') {
        Some((before, fragment)) => (before, Some(fragment.to_string())),
        None => (rest, None),
    };
    match before_fragment.split_once('?') {
        Some((path, query)) => (path, Some(query.to_string()), fragment),
        None => (before_fragment, None, fragment),
    }
}

/// Dot-segment removal, as URL resolution does for `.` and `..` parts.
fn normalize_path(path: &str) -> String {
    let mut segments: Vec<&str> = Vec::new();
    for segment in path.split('/') {
        match segment {
            "" | "." => {}
            ".." => {
                segments.pop();
            }
            segment => segments.push(segment),
        }
    }
    let mut normalized = format!("/{}", segments.join("/"));
    if (path.ends_with('/') || path.ends_with("/.") || path.ends_with("/.."))
        && !normalized.ends_with('/')
    {
        normalized.push('/');
    }
    normalized
}

/// Parses `scheme://authority/path` for the two web schemes. Embedded
/// credentials are rejected, as is anything the URL parser would refuse
/// outright here: spaces, controls, a missing host, a bad port.
fn parse_absolute_web_url(value: &str) -> Option<WebUrl> {
    let (scheme, rest) = value.split_once("://")?;
    let scheme = scheme.to_ascii_lowercase();
    if scheme != "http" && scheme != "https" {
        return None;
    }
    let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (authority, tail) = rest.split_at(authority_end);
    if authority.is_empty() || authority.contains('@') {
        return None;
    }
    let (host, port) = match authority.rsplit_once(':') {
        Some((host, port)) if !host.ends_with(']') => {
            let port: u16 = port.parse().ok()?;
            (host, Some(port))
        }
        _ => (authority, None),
    };
    if host.is_empty()
        || host.chars().any(|c| {
            c.is_whitespace() || c.is_control() || "#/:<>?@[\\]^|".contains(c) && host != "[::1]"
        })
    {
        // Bracketed IPv6 hosts keep their brackets and colons.
        if !(host.starts_with('[') && host.ends_with(']') && host.len() > 2) {
            return None;
        }
    }
    let default_port = if scheme == "https" { 443 } else { 80 };
    let (path, query, fragment) = split_query_fragment(tail);
    Some(WebUrl {
        scheme,
        host: host.to_ascii_lowercase(),
        port: port.filter(|port| *port != default_port),
        path: normalize_path(path),
        query,
        fragment,
    })
}

fn has_scheme(value: &str) -> bool {
    let mut chars = value.chars();
    match chars.next() {
        Some(first) if first.is_ascii_alphabetic() => {}
        _ => return false,
    }
    for c in chars {
        if c == ':' {
            return true;
        }
        if !(c.is_ascii_alphanumeric() || "+-.".contains(c)) {
            return false;
        }
    }
    false
}

/// Feed items and images load from the user's own servers. Only plain
/// web URLs without embedded credentials are accepted. Relative values
/// resolve against `base`; the result is the normalized `href`.
pub fn normalize_http_url(value: Option<&str>, base: Option<&str>) -> Option<String> {
    let value = value?.trim();
    if value.is_empty() || value.chars().any(|c| c.is_control()) {
        return None;
    }
    if has_scheme(value) {
        return parse_absolute_web_url(value).map(|url| url.href());
    }
    let base = parse_absolute_web_url(base?.trim())?;
    if let Some(rest) = value.strip_prefix("//") {
        return parse_absolute_web_url(&format!("{}://{rest}", base.scheme)).map(|url| url.href());
    }
    let (path, query, fragment) = split_query_fragment(value);
    let resolved = if path.is_empty() {
        WebUrl {
            path: base.path.clone(),
            query: query.or(base.query.clone()),
            fragment,
            ..base
        }
    } else if path.starts_with('/') {
        WebUrl {
            path: normalize_path(path),
            query,
            fragment,
            ..base
        }
    } else {
        let directory = match base.path.rfind('/') {
            Some(index) => &base.path[..=index],
            None => "/",
        };
        WebUrl {
            path: normalize_path(&format!("{directory}{path}")),
            query,
            fragment,
            ..base
        }
    };
    Some(resolved.href())
}

/// The first candidate that is an accepted web URL, in candidate order.
pub fn first_http_url(candidates: &[Option<&str>], base: Option<&str>) -> Option<String> {
    candidates
        .iter()
        .find_map(|candidate| normalize_http_url(*candidate, base))
}

/// Audio and video files, and the HLS and DASH playlists of streams.
/// Types can carry parameters, such as the profiles of a DASH playlist.
pub fn is_media_type(media_type: Option<&str>) -> bool {
    let media_type = media_type
        .unwrap_or("")
        .split(';')
        .next()
        .unwrap_or("")
        .trim();
    let lower = media_type.to_ascii_lowercase();
    lower.starts_with("audio/")
        || lower.starts_with("video/")
        || matches!(
            lower.as_str(),
            "application/x-mpegurl" | "application/vnd.apple.mpegurl" | "application/dash+xml"
        )
}

/// Podcast episodes link their audio as an enclosure. The original
/// checks the raw type, so this stays case-sensitive and parameterful.
pub fn is_podcast_enclosure_type(media_type: Option<&str>) -> bool {
    media_type.is_some_and(|media_type| media_type.starts_with("audio/"))
}

/// The page of an item: the Atom alternate link, else the plain link
/// text, else a permalink GUID.
pub fn item_link(
    atom_alternate_href: Option<&str>,
    plain_link_text: Option<&str>,
    guid_text: Option<&str>,
    guid_is_permalink: Option<&str>,
    base: Option<&str>,
) -> Option<String> {
    if let Some(link) = normalize_http_url(atom_alternate_href.or(plain_link_text), base) {
        return Some(link);
    }
    if guid_is_permalink != Some("false") {
        return normalize_http_url(guid_text, base);
    }
    None
}

/// RSS 2.0 authors are email addresses, usually followed by the name in
/// parentheses; the name is what shows.
pub fn item_author_name(author: &str) -> &str {
    // `^\S+@\S+\s+\((.+)\)$`: a whitespace-free address, whitespace, then
    // a parenthesized name that runs to the last `)`.
    if let Some(inner) = author.strip_suffix(')') {
        let mut search_from = 0;
        while let Some(open) = inner[search_from..].find('(') {
            let open = search_from + open;
            let before = &inner[..open];
            let address = before.trim_end();
            let separated = address.len() < before.len();
            let name = &inner[open + 1..];
            if separated
                && !name.is_empty()
                && !address.chars().any(char::is_whitespace)
                && address
                    .split_once('@')
                    .is_some_and(|(local, domain)| !local.is_empty() && !domain.is_empty())
            {
                return name;
            }
            search_from = open + 1;
        }
    }
    author
}

/// How an item description element's text is read, or `None` when the
/// element is skipped: Atom content can link to its text elsewhere,
/// Media RSS content is media, and other Atom types are Base64.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DescriptionKind {
    Html,
    Xhtml,
    PlainText,
}

pub fn description_kind(
    atom: bool,
    type_attribute: Option<&str>,
    has_src: bool,
    has_url: bool,
) -> Option<DescriptionKind> {
    if has_src || has_url {
        return None;
    }
    // Without the parameters of MIME types, such as the charset. Atom
    // marks HTML; other feeds use HTML in all of them.
    let media_type = if atom {
        let declared = type_attribute
            .unwrap_or("")
            .split(';')
            .next()
            .unwrap_or("")
            .trim()
            .to_ascii_lowercase();
        if declared.is_empty() {
            "text".to_string()
        } else {
            declared
        }
    } else {
        "html".to_string()
    };
    let xml_type = [
        "/xml",
        "+xml",
        "/xml-dtd",
        "+xml-dtd",
        "/xml-external-parsed-entity",
        "+xml-external-parsed-entity",
    ]
    .iter()
    .any(|suffix| media_type.ends_with(suffix));
    if !matches!(media_type.as_str(), "text" | "html" | "xhtml")
        && !media_type.starts_with("text/")
        && !xml_type
    {
        return None;
    }
    Some(match media_type.as_str() {
        "xhtml" | "application/xhtml+xml" => DescriptionKind::Xhtml,
        "html" | "text/html" => DescriptionKind::Html,
        _ => DescriptionKind::PlainText,
    })
}

/// Whether a chapters element's type names the JSON chapters file of the
/// Podcasting 2.0 namespace. A missing type counts as that file.
pub fn is_chapters_json_type(type_attribute: Option<&str>) -> bool {
    let media_type = type_attribute
        .unwrap_or("application/json+chapters")
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    media_type == "application/json" || media_type == "application/json+chapters"
}

/// The feed's title, or its host when it names none.
pub fn feed_title(plain_title: &str, hostname: &str) -> String {
    if plain_title.is_empty() {
        hostname.to_string()
    } else {
        plain_title.to_string()
    }
}

/// An item's ID and title fall back to its URL; its author to the feed's.
pub fn item_id(id_text: &str, url: &str) -> String {
    if id_text.is_empty() {
        url.to_string()
    } else {
        id_text.to_string()
    }
}

pub fn item_title(title_text: &str, url: &str) -> String {
    item_id(title_text, url)
}

pub fn item_author(author: &str, feed_title: &str) -> String {
    if author.is_empty() {
        feed_title.to_string()
    } else {
        author.to_string()
    }
}

pub fn is_rss_hub(generator_text: &str) -> bool {
    generator_text.starts_with("RSSHub")
}

/// The charset labels a feed's bytes name, in the order they are tried:
/// byte order mark, `Content-Type` charset, XML declaration, as RFC 7303
/// describes. Unknown labels fall through to the next source.
pub fn rss_feed_charset_candidates(bytes: &[u8], content_type: Option<&str>) -> Vec<String> {
    let mut candidates = Vec::new();
    let bom = if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        Some("utf-8")
    } else if bytes.starts_with(&[0xFE, 0xFF]) {
        Some("utf-16be")
    } else if bytes.starts_with(&[0xFF, 0xFE]) {
        Some("utf-16le")
    } else {
        None
    };
    if let Some(bom) = bom {
        candidates.push(bom.to_string());
    }
    if let Some(charset) = content_type.and_then(charset_parameter) {
        candidates.push(charset);
    }
    if let Some(declared) = declared_encoding(bytes) {
        candidates.push(declared);
    }
    candidates
}

/// `;\s*charset\s*=\s*"?([^";\s]+)`, case-insensitively.
fn charset_parameter(content_type: &str) -> Option<String> {
    let lower = content_type.to_ascii_lowercase();
    let mut search_from = 0;
    while let Some(found) = lower[search_from..].find("charset") {
        let start = search_from + found;
        let before_ok = lower[..start].trim_end().ends_with(';');
        let mut rest = content_type[start + "charset".len()..].trim_start();
        if before_ok && rest.starts_with('=') {
            rest = rest[1..].trim_start().trim_start_matches('"');
            let end = rest
                .find(|c: char| c == '"' || c == ';' || c.is_whitespace())
                .unwrap_or(rest.len());
            if end > 0 {
                return Some(rest[..end].to_string());
            }
        }
        search_from = start + "charset".len();
    }
    None
}

/// The XML declaration is ASCII in every encoding that it can name, and
/// ends at its first `>`.
fn declared_encoding(bytes: &[u8]) -> Option<String> {
    if bytes.first() != Some(&b'<') {
        return None;
    }
    let end = bytes.iter().position(|byte| *byte == b'>')?;
    let declaration: String = bytes[..=end].iter().map(|byte| *byte as char).collect();
    let rest = declaration.strip_prefix("<?xml")?;
    if !rest.starts_with(char::is_whitespace) {
        return None;
    }
    let encoding_at = rest.find("encoding")?;
    // `\bencoding`: the name must not be part of a longer word.
    if encoding_at > 0
        && rest[..encoding_at]
            .chars()
            .next_back()
            .is_some_and(|c| c.is_alphanumeric() || c == '_')
    {
        return None;
    }
    let after = rest[encoding_at + "encoding".len()..].trim_start();
    let after = after.strip_prefix('=')?.trim_start();
    let quote = after.chars().next().filter(|c| *c == '"' || *c == '\'')?;
    let value = after[quote.len_utf8()..].split(quote).next()?;
    let mut chars = value.chars();
    if !chars.next().is_some_and(|c| c.is_ascii_alphabetic())
        || !chars.all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
    {
        return None;
    }
    Some(value.to_string())
}

fn decode_utf16(bytes: &[u8], big_endian: bool) -> String {
    let units: Vec<u16> = bytes
        .chunks_exact(2)
        .map(|pair| {
            if big_endian {
                u16::from_be_bytes([pair[0], pair[1]])
            } else {
                u16::from_le_bytes([pair[0], pair[1]])
            }
        })
        .collect();
    // A trailing odd byte and lone surrogates become replacement
    // characters, as `TextDecoder` does.
    let mut text = String::from_utf16_lossy(&units);
    if bytes.len() % 2 == 1 {
        text.push('\u{FFFD}');
    }
    text
}

/// Decodes a feed's bytes in the encoding its candidates name, and as
/// UTF-8 otherwise. Returns `None` when the winning label names an
/// encoding beyond UTF-8, UTF-16, and Latin-1, which the caller then
/// decodes itself; unknown labels fall through like the original's.
pub fn decode_rss_feed(bytes: &[u8], content_type: Option<&str>) -> Option<String> {
    for label in rss_feed_charset_candidates(bytes, content_type) {
        match label.to_ascii_lowercase().as_str() {
            "utf-8" | "utf8" | "unicode-1-1-utf-8" | "unicode11utf8" | "unicode20utf8"
            | "x-unicode20utf8" => {
                let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
                return Some(String::from_utf8_lossy(bytes).into_owned());
            }
            "utf-16le" | "utf-16" => {
                let bytes = bytes.strip_prefix(&[0xFF, 0xFE]).unwrap_or(bytes);
                return Some(decode_utf16(bytes, false));
            }
            "utf-16be" => {
                let bytes = bytes.strip_prefix(&[0xFE, 0xFF]).unwrap_or(bytes);
                return Some(decode_utf16(bytes, true));
            }
            "latin1" | "iso-8859-1" | "windows-1252" | "ascii" | "us-ascii" => {
                return Some(bytes.iter().map(|byte| *byte as char).collect());
            }
            // A label `TextDecoder` knows but this module does not decode.
            "shift_jis" | "euc-jp" | "iso-2022-jp" | "euc-kr" | "gbk" | "gb18030" | "big5"
            | "iso-8859-2" | "windows-1250" | "windows-1251" | "koi8-r" | "koi8-u" => {
                return None;
            }
            _ => {}
        }
    }
    Some(String::from_utf8_lossy(bytes).into_owned())
}

const XML_ENTITIES: [&str; 5] = ["amp", "lt", "gt", "quot", "apos"];

/// Splits a feed into text and CDATA parts; CDATA sections stay
/// unchanged through entity repair.
fn cdata_parts(source: &str) -> Vec<(&str, bool)> {
    let mut parts = Vec::new();
    let mut position = 0;
    while position < source.len() {
        let Some(start) = source[position..].find("<![CDATA[") else {
            break;
        };
        let start = position + start;
        let Some(end) = source[start + 9..].find("]]>") else {
            break;
        };
        let end = start + 9 + end + 3;
        parts.push((&source[position..start], false));
        parts.push((&source[start..end], true));
        position = end;
    }
    parts.push((&source[position..], false));
    parts
}

/// The HTML entity names a feed uses outside CDATA, in first-seen order,
/// bounded as the original bounds them. The caller decodes each name
/// (one inert HTML document there) into character references.
pub fn repair_entity_names(source: &str) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for (text, cdata) in cdata_parts(source) {
        if cdata {
            continue;
        }
        let mut rest = text;
        while let Some(at) = rest.find('&') {
            rest = &rest[at + 1..];
            let name_len = rest
                .char_indices()
                .take_while(|(index, c)| {
                    if *index == 0 {
                        c.is_ascii_alphabetic()
                    } else {
                        c.is_ascii_alphanumeric()
                    }
                })
                .map(|(index, c)| index + c.len_utf8())
                .last()
                .unwrap_or(0);
            if name_len > 0 && rest[name_len..].starts_with(';') {
                if names.len() == MAX_REPAIRED_ENTITY_NAMES {
                    break;
                }
                let name = &rest[..name_len];
                if !XML_ENTITIES.contains(&name) && !names.iter().any(|known| known == name) {
                    names.push(name.to_string());
                }
            }
        }
    }
    names
}

/// Replaces HTML named entities, which XML doesn't define, with the
/// character references `decoded` gives for them, and escapes
/// ampersands that start no reference. Names past the caller's map stay
/// as written, escaped. CDATA sections stay unchanged.
pub fn repair_entities(source: &str, decoded: &[(&str, &str)]) -> String {
    let mut repaired = String::new();
    for (text, cdata) in cdata_parts(source) {
        if cdata {
            repaired.push_str(text);
            continue;
        }
        let mut rest = text;
        while let Some(at) = rest.find('&') {
            repaired.push_str(&rest[..at]);
            rest = &rest[at + 1..];
            // Numeric references stay as written.
            let numeric_len = if let Some(digits) = rest.strip_prefix('#') {
                let (radix_digits, hex) = match digits.strip_prefix(['x', 'X']) {
                    Some(hex_digits) => (hex_digits, true),
                    None => (digits, false),
                };
                let count = radix_digits
                    .chars()
                    .take_while(|c| {
                        if hex {
                            c.is_ascii_hexdigit()
                        } else {
                            c.is_ascii_digit()
                        }
                    })
                    .count();
                if count > 0 && radix_digits[count..].starts_with(';') {
                    Some(rest.len() - radix_digits.len() + count + 1)
                } else {
                    None
                }
            } else {
                None
            };
            if let Some(len) = numeric_len {
                repaired.push('&');
                repaired.push_str(&rest[..len]);
                rest = &rest[len..];
                continue;
            }
            let name_len = rest
                .char_indices()
                .take_while(|(index, c)| {
                    if *index == 0 {
                        c.is_ascii_alphabetic()
                    } else {
                        c.is_ascii_alphanumeric()
                    }
                })
                .map(|(index, c)| index + c.len_utf8())
                .last()
                .unwrap_or(0);
            if name_len > 0 && rest[name_len..].starts_with(';') {
                let name = &rest[..name_len];
                if XML_ENTITIES.contains(&name) {
                    repaired.push_str(&format!("&{name};"));
                } else if let Some((_, replacement)) =
                    decoded.iter().find(|(known, _)| *known == name)
                {
                    repaired.push_str(replacement);
                } else {
                    repaired.push_str(&format!("&amp;{name};"));
                }
                rest = &rest[name_len + 1..];
            } else {
                repaired.push_str("&amp;");
            }
        }
        repaired.push_str(rest);
    }
    repaired
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn feed_dates_read_named_time_zones() {
        // The upstream case: CET is an hour ahead of UTC, EST five
        // behind, and IST names several zones, so it stays undated.
        assert_eq!(
            parse_feed_date("Wed, 30 Dec 2026 10:00:00 CET"),
            Some(1_798_621_200_000)
        );
        assert_eq!(
            parse_feed_date("Wed, 30 Dec 2026 10:00:00 EST"),
            Some(1_798_642_800_000)
        );
        assert_eq!(parse_feed_date("Wed, 30 Dec 2026 10:00:00 IST"), None);
        assert_eq!(parse_feed_date("Wed, 30 Dec 2026 10:00:00 BST"), None);
        assert_eq!(parse_feed_date("Wed, 30 Dec 2026 10:00:00 bst"), None);
        // Lowercase names read as `Date.parse` reads them.
        assert_eq!(
            parse_feed_date("Wed, 30 Dec 2026 10:00:00 cet"),
            Some(1_798_621_200_000)
        );
        assert_eq!(
            parse_feed_date("Wed, 30 Dec 2026 10:00:00 CEST"),
            Some(1_798_621_200_000 - 3_600_000)
        );
        assert_eq!(
            parse_feed_date("Wed, 30 Dec 2026 10:00:00 JST"),
            Some(1_798_624_800_000 - 9 * 3_600_000)
        );
        // Every name in the upstream table, written lowercase.
        for (name, offset) in TIME_ZONE_OFFSETS {
            assert_eq!(
                parse_feed_date(&format!(
                    "Wed, 30 Dec 2026 10:00:00 {}",
                    name.to_ascii_lowercase()
                )),
                Some(1_798_624_800_000 - offset * 60_000),
                "{name}"
            );
        }
    }

    #[test]
    fn feed_dates_read_numeric_and_iso_forms() {
        assert_eq!(
            parse_feed_date("Wed, 30 Dec 2026 10:00:00 +0100"),
            Some(1_798_621_200_000)
        );
        assert_eq!(
            parse_feed_date("2026-12-30T10:00:00+01:00"),
            Some(1_798_621_200_000)
        );
        assert_eq!(
            parse_feed_date("2026-12-30T10:00:00Z"),
            Some(1_798_624_800_000)
        );
        assert_eq!(
            parse_feed_date("2026-12-30T10:00:00 CET"),
            Some(1_798_621_200_000)
        );
        assert_eq!(parse_feed_date("2026-12-30"), Some(1_798_588_800_000));
        assert_eq!(parse_feed_date("not a date"), None);
        assert_eq!(parse_feed_date(""), None);
        assert_eq!(parse_feed_date("Wed, 30 Feb 2026 10:00:00 CET"), None);
        assert_eq!(parse_feed_date("Wed, 30 Dec 2026 10:00:00 XYZ"), None);
    }

    #[test]
    fn normalize_accepts_only_plain_web_urls() {
        assert_eq!(
            normalize_http_url(Some("https://Example.com/path"), None).as_deref(),
            Some("https://example.com/path")
        );
        assert_eq!(
            normalize_http_url(Some("https://example.com"), None).as_deref(),
            Some("https://example.com/")
        );
        assert_eq!(
            normalize_http_url(Some("http://example.com:80/a"), None).as_deref(),
            Some("http://example.com/a")
        );
        assert_eq!(
            normalize_http_url(Some("https://example.com:8443/a"), None).as_deref(),
            Some("https://example.com:8443/a")
        );
        assert_eq!(
            normalize_http_url(Some("https://user:pw@example.com/"), None),
            None
        );
        assert_eq!(normalize_http_url(Some("javascript:alert(1)"), None), None);
        assert_eq!(normalize_http_url(Some("ftp://example.com/"), None), None);
        assert_eq!(normalize_http_url(Some("  "), None), None);
        assert_eq!(normalize_http_url(None, None), None);
        assert_eq!(normalize_http_url(Some("not a url"), None), None);
    }

    #[test]
    fn normalize_resolves_against_base() {
        let base = Some("https://example.com/feeds/main.xml?x=1");
        assert_eq!(
            normalize_http_url(Some("/item/1"), base).as_deref(),
            Some("https://example.com/item/1")
        );
        assert_eq!(
            normalize_http_url(Some("item/1"), base).as_deref(),
            Some("https://example.com/feeds/item/1")
        );
        assert_eq!(
            normalize_http_url(Some("../item"), base).as_deref(),
            Some("https://example.com/item")
        );
        assert_eq!(
            normalize_http_url(Some("//cdn.example.com/a.mp3"), base).as_deref(),
            Some("https://cdn.example.com/a.mp3")
        );
        assert_eq!(
            normalize_http_url(Some("?page=2"), base).as_deref(),
            Some("https://example.com/feeds/main.xml?page=2")
        );
        assert_eq!(
            normalize_http_url(Some("#part"), base).as_deref(),
            Some("https://example.com/feeds/main.xml?x=1#part")
        );
        assert_eq!(normalize_http_url(Some("/item"), None), None);
        assert_eq!(normalize_http_url(Some("/item"), Some("not a base")), None);
    }

    #[test]
    fn media_types_match_the_original_rules() {
        assert!(is_media_type(Some("audio/mpeg")));
        assert!(is_media_type(Some("Video/MP4; codecs=avc1")));
        assert!(is_media_type(Some("application/dash+xml; profiles=x")));
        assert!(is_media_type(Some("application/vnd.apple.mpegurl")));
        assert!(!is_media_type(Some("image/png")));
        assert!(!is_media_type(Some("application/json")));
        assert!(!is_media_type(None));
        assert!(is_podcast_enclosure_type(Some("audio/mpeg")));
        assert!(!is_podcast_enclosure_type(Some("Audio/mpeg")));
        assert!(!is_podcast_enclosure_type(None));
    }

    #[test]
    fn item_link_prefers_atom_then_text_then_guid() {
        let base = Some("https://example.com/feed");
        assert_eq!(
            item_link(Some("/a"), Some("/b"), Some("/c"), None, base).as_deref(),
            Some("https://example.com/a")
        );
        assert_eq!(
            item_link(None, Some("/b"), Some("/c"), None, base).as_deref(),
            Some("https://example.com/b")
        );
        assert_eq!(
            item_link(None, None, Some("/c"), None, base).as_deref(),
            Some("https://example.com/c")
        );
        assert_eq!(item_link(None, None, Some("/c"), Some("false"), base), None);
        assert_eq!(
            item_link(Some("javascript:x"), None, Some("/c"), Some("true"), base).as_deref(),
            Some("https://example.com/c")
        );
    }

    #[test]
    fn author_name_unwraps_email_form() {
        assert_eq!(item_author_name("host@example.com (The Host)"), "The Host");
        assert_eq!(item_author_name("The Host"), "The Host");
        assert_eq!(item_author_name("host@example.com"), "host@example.com");
        assert_eq!(item_author_name("(The Host)"), "(The Host)");
        assert_eq!(
            item_author_name("a b@example.com (Host)"),
            "a b@example.com (Host)"
        );
    }

    #[test]
    fn description_kinds_follow_atom_types() {
        assert_eq!(
            description_kind(false, None, false, false),
            Some(DescriptionKind::Html)
        );
        assert_eq!(
            description_kind(true, None, false, false),
            Some(DescriptionKind::PlainText)
        );
        assert_eq!(
            description_kind(true, Some("html"), false, false),
            Some(DescriptionKind::Html)
        );
        assert_eq!(
            description_kind(true, Some("application/xhtml+xml"), false, false),
            Some(DescriptionKind::Xhtml)
        );
        assert_eq!(
            description_kind(true, Some("text/plain; charset=utf-8"), false, false),
            Some(DescriptionKind::PlainText)
        );
        assert_eq!(
            description_kind(true, Some("image/png"), false, false),
            None
        );
        assert_eq!(description_kind(true, Some("html"), true, false), None);
        assert_eq!(description_kind(false, None, false, true), None);
        assert!(is_chapters_json_type(None));
        assert!(is_chapters_json_type(Some(
            "application/json; charset=utf-8"
        )));
        assert!(!is_chapters_json_type(Some("text/json")));
    }

    #[test]
    fn fallbacks_and_ordering() {
        assert_eq!(feed_title("", "example.com"), "example.com");
        assert_eq!(feed_title("Feed", "example.com"), "Feed");
        assert_eq!(item_id("", "https://x/"), "https://x/");
        assert_eq!(item_title("T", "https://x/"), "T");
        assert_eq!(item_author("", "Feed"), "Feed");
        assert!(is_rss_hub("RSSHub/1.0"));
        assert!(!is_rss_hub("rsshub"));
        assert!(compare_feed_items(Some(1.0), Some(2.0)) > 0.0);
        assert!(compare_feed_items(Some(2.0), Some(1.0)) < 0.0);
        assert!(compare_feed_items(None, Some(1.0)) > 0.0);
        assert!(compare_feed_items(None, None).is_nan());
        assert!(keeps_detailed_content(99));
        assert!(!keeps_detailed_content(100));
        assert_eq!(
            first_http_url(
                &[None, Some("javascript:x"), Some("/ok")],
                Some("https://e.com/f")
            )
            .as_deref(),
            Some("https://e.com/ok")
        );
    }

    #[test]
    fn charset_candidates_follow_rfc_order() {
        let bom = [0xEF, 0xBB, 0xBF, b'<'];
        assert_eq!(
            rss_feed_charset_candidates(&bom, Some("text/xml; charset=iso-8859-1")),
            ["utf-8", "iso-8859-1"]
        );
        let declared = br#"<?xml version="1.0" encoding="Shift_JIS"?><rss/>"#;
        assert_eq!(
            rss_feed_charset_candidates(declared, Some("application/rss+xml")),
            ["Shift_JIS"]
        );
        assert_eq!(
            rss_feed_charset_candidates(b"<rss/>", Some("text/xml;charset=\"utf-16\"")),
            ["utf-16"]
        );
        assert!(rss_feed_charset_candidates(b"<rss/>", None).is_empty());
    }

    #[test]
    fn decode_handles_boms_and_fallthrough() {
        assert_eq!(
            decode_rss_feed(&[0xEF, 0xBB, 0xBF, b'a'], None).as_deref(),
            Some("a")
        );
        assert_eq!(
            decode_rss_feed(&[0xFF, 0xFE, b'a', 0], None).as_deref(),
            Some("a")
        );
        assert_eq!(
            decode_rss_feed(&[0xFE, 0xFF, 0, b'a'], None).as_deref(),
            Some("a")
        );
        // Unknown labels fall through to UTF-8.
        assert_eq!(
            decode_rss_feed(b"abc", Some("text/xml; charset=bogus-label")).as_deref(),
            Some("abc")
        );
        assert_eq!(
            decode_rss_feed(&[0xE9], Some("text/xml; charset=iso-8859-1")).as_deref(),
            Some("é")
        );
        // A known encoding this module does not decode goes to the caller.
        assert_eq!(
            decode_rss_feed(b"abc", Some("text/xml; charset=shift_jis")),
            None
        );
        // Invalid UTF-8 is replaced, not rejected.
        assert_eq!(
            decode_rss_feed(&[b'a', 0xFF], None).as_deref(),
            Some("a\u{FFFD}")
        );
    }

    #[test]
    fn entity_repair_leaves_cdata_and_xml_entities() {
        let source = "<t>a &nbsp; b &amp; c &#65; &#x42; d & e</t><![CDATA[&nbsp; &]]>";
        assert_eq!(repair_entity_names(source), ["nbsp"]);
        assert_eq!(
            repair_entities(source, &[("nbsp", "&#160;")]),
            "<t>a &#160; b &amp; c &#65; &#x42; d &amp; e</t><![CDATA[&nbsp; &]]>"
        );
        // Names the caller did not decode stay escaped.
        assert_eq!(repair_entities("&copy;", &[]), "&amp;copy;");
        assert_eq!(repair_entity_names("&amp;&lt;&copy;&copy;"), ["copy"]);
    }
}

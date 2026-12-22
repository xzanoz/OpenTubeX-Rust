//! Rumble page-parsing helpers, ported from `src/platforms/rumble.js`
//! (with `httpsUrl`/`siteUrl` rules from `src/platforms/normalize.js`).
//!
//! Caller boundary: fetching pages, browser-check detection, JSON
//! embedded in channel pages, entity decoding, and date parsing
//! stay with the caller. This module owns the small pure readers:
//! counts, durations, pagination continuations, channel/video link
//! validation, image-host checks, and class-attribute reading.
//! Preserved quirks: counts take the first number-like run anywhere
//! in the text, a continuation of page 1 is invalid (only `None`
//! means first page), and video URLs drop tracking parameters.

pub const PLATFORM: &str = "rumble";
pub const ORIGIN: &str = "https://rumble.com";
pub const MAX_PAGE: u32 = 10_000;
pub const HOSTS: [&str; 2] = ["rumble.com", "www.rumble.com"];
pub const LIVE_STATUS_UPCOMING: i64 = 1;
pub const LIVE_STATUS_LIVE: i64 = 2;

/// Search path per search type; other types have none.
pub fn search_path(search_type: &str) -> Option<&'static str> {
    match search_type {
        "videos" => Some("/search/video"),
        "channels" => Some("/search/channel"),
        _ => None,
    }
}

/// Trimmed non-empty string, else `None`.
pub fn non_empty(value: Option<&str>) -> Option<&str> {
    value.map(str::trim).filter(|v| !v.is_empty())
}

/// Reads counts like "1,234", "1.2K" and "3M": the first
/// number-like run, with an optional k/m/b suffix not followed by
/// another letter.
pub fn parse_count(value: Option<&str>) -> Option<i64> {
    let text = value?;
    let bytes = text.as_bytes();
    let start = bytes.iter().position(|b| b.is_ascii_digit())?;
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
    let mut cursor = end;
    while cursor < bytes.len() && bytes[cursor].is_ascii_whitespace() {
        cursor += 1;
    }
    let mut multiplier = 1.0;
    if cursor < bytes.len() {
        let suffix = (bytes[cursor] as char).to_ascii_lowercase();
        let factor = match suffix {
            'k' => Some(1e3),
            'm' => Some(1e6),
            'b' => Some(1e9),
            _ => None,
        };
        if let Some(factor) = factor {
            let after = bytes.get(cursor + 1);
            if after.is_none_or(|b| !b.is_ascii_alphabetic()) {
                multiplier = factor;
            }
        }
    }
    let number: f64 = text[start..end].replace(',', "").parse().ok()?;
    let result = number * multiplier;
    result.is_finite().then(|| result.round() as i64)
}

/// Reads durations like "1:09:51" and "4:05".
pub fn parse_duration(value: Option<&str>) -> Option<u64> {
    let text = value?.trim();
    let parts: Vec<&str> = text.split(':').collect();
    let (hours, minutes, seconds) = match parts.as_slice() {
        [m, s] => (0, *m, *s),
        [h, m, s] if (1..=3).contains(&h.len()) => (h.parse().ok()?, *m, *s),
        _ => return None,
    };
    if !(1..=2).contains(&minutes.len()) || seconds.len() != 2 {
        return None;
    }
    let minutes: u64 = minutes.parse().ok()?;
    let seconds: u64 = seconds.parse().ok()?;
    Some(hours * 3600 + minutes * 60 + seconds)
}

/// Page for a continuation: `None` is page 1, pages 2..=MAX_PAGE
/// pass, anything else is a foreign continuation.
pub fn page_number(continuation: Option<&str>) -> Option<u32> {
    match continuation {
        None => Some(1),
        Some(text) => {
            if text.is_empty() || text.len() > 5 || !text.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            let page: u32 = text.parse().ok()?;
            (2..=MAX_PAGE).contains(&page).then_some(page)
        }
    }
}

fn is_word_char(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || ch == '_'
}

/// `^(c|user)/[\w.-]{1,100}$`
pub fn is_channel_id(id: &str) -> bool {
    let Some((kind, name)) = id.split_once('/') else {
        return false;
    };
    matches!(kind, "c" | "user")
        && (1..=100).contains(&name.chars().count())
        && name
            .chars()
            .all(|ch| is_word_char(ch) || ch == '.' || ch == '-')
}

/// Split an absolute or origin-relative URL into
/// `(scheme, host, pathname)`; credentials and ports are reported
/// via the host check failing in callers that require bare hosts.
fn split_url(url: &str) -> Option<(String, String, String)> {
    let (scheme, rest) = match url.split_once("://") {
        Some((scheme, rest)) => (scheme.to_ascii_lowercase(), rest.to_string()),
        None if url.starts_with('/') => ("https".to_string(), format!("rumble.com{url}")),
        None => return None,
    };
    let (authority, path) = match rest.find(['/', '?', '#']) {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (&rest[..], "/"),
    };
    if authority.contains('@') || authority.contains(':') {
        return None;
    }
    let pathname = path.split(['?', '#']).next().unwrap_or("/");
    Some((
        scheme,
        authority.to_ascii_lowercase(),
        if pathname.is_empty() {
            "/".to_string()
        } else {
            pathname.to_string()
        },
    ))
}

/// The channel ID a Rumble page URL belongs to.
pub fn parse_channel_url(url: &str) -> Option<String> {
    let (scheme, host, pathname) = split_url(url.trim())?;
    if !matches!(scheme.as_str(), "https" | "http") || !HOSTS.contains(&host.as_str()) {
        return None;
    }
    let mut segments = pathname.split('/');
    let _empty = segments.next()?;
    let kind = segments.next()?;
    let name = segments.next()?;
    let id = format!("{kind}/{name}");
    is_channel_id(&id).then_some(id)
}

/// Channel ID from a link on a Rumble page, possibly relative.
pub fn channel_id_from_link(href: Option<&str>) -> Option<String> {
    parse_channel_url(href?)
}

/// The page yt-dlp plays, without tracking parameters:
/// `(id, url)` for `/v<id>[-slug].html` on a Rumble host.
pub fn parse_video_link(href: Option<&str>) -> Option<(String, String)> {
    let href = href.filter(|h| !h.is_empty())?;
    let (scheme, host, pathname) = split_url(href)?;
    if !matches!(scheme.as_str(), "https" | "http") || !HOSTS.contains(&host.as_str()) {
        return None;
    }
    let stem = pathname.strip_prefix('/')?.strip_suffix(".html")?;
    let id = stem.split('-').next()?;
    let mut chars = id.chars();
    if chars.next()? != 'v'
        || !(1..=20).contains(&id.len().saturating_sub(1))
        || !id[1..]
            .chars()
            .all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit())
    {
        return None;
    }
    Some((id.to_string(), format!("{ORIGIN}{pathname}")))
}

/// Rumble's own image hosts: `rumble.com`/`rumble.cloud` or a
/// subdomain of either. The caller has already required https and
/// no credentials (`httpsUrl`).
pub fn is_image_host(hostname: &str) -> bool {
    ["rumble.com", "rumble.cloud"].iter().any(|domain| {
        hostname == *domain
            || hostname
                .strip_suffix(domain)
                .is_some_and(|prefix| prefix.ends_with('.'))
    })
}

/// Whether an opening tag's class list contains `class_name`.
/// The caller passes the already entity-decoded class attribute.
pub fn has_class(class_attribute: Option<&str>, class_name: &str) -> bool {
    class_attribute
        .unwrap_or("")
        .split_whitespace()
        .any(|name| name == class_name)
}

/// All class names in a fragment's class attributes, in first-seen
/// order. Attributes may be double-quoted, single-quoted, or bare.
pub fn class_names(html: &str) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    let lower = html.to_ascii_lowercase();
    let mut search_from = 0;
    while let Some(found) = lower[search_from..].find("class") {
        let at = search_from + found;
        // Attribute name must follow whitespace, as in the source regex.
        if at == 0 || !html.as_bytes()[at - 1].is_ascii_whitespace() {
            search_from = at + 5;
            continue;
        }
        let rest = html[at + 5..].trim_start();
        let Some(rest) = rest.strip_prefix('=') else {
            search_from = at + 5;
            continue;
        };
        let rest = rest.trim_start();
        let value = if let Some(stripped) = rest.strip_prefix('"') {
            stripped.split('"').next().unwrap_or("")
        } else if let Some(stripped) = rest.strip_prefix('\'') {
            stripped.split('\'').next().unwrap_or("")
        } else {
            rest.split(|ch: char| ch.is_whitespace() || "\"'=<>`".contains(ch))
                .next()
                .unwrap_or("")
        };
        for name in value.split_whitespace() {
            if !names.iter().any(|n| n == name) {
                names.push(name.to_string());
            }
        }
        search_from = at + 5;
    }
    names
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_and_durations() {
        assert_eq!(parse_count(Some("1,234 views")), Some(1234));
        assert_eq!(parse_count(Some("1.2K")), Some(1200));
        assert_eq!(parse_count(Some("3M subscribers")), Some(3_000_000));
        assert_eq!(parse_count(Some("5kb")), Some(5));
        assert_eq!(parse_count(Some("none")), None);
        assert_eq!(parse_duration(Some("1:09:51")), Some(4191));
        assert_eq!(parse_duration(Some(" 4:05 ")), Some(245));
        assert_eq!(parse_duration(Some("4:5")), None);
    }

    #[test]
    fn continuations() {
        assert_eq!(page_number(None), Some(1));
        assert_eq!(page_number(Some("2")), Some(2));
        assert_eq!(page_number(Some("1")), None);
        assert_eq!(page_number(Some("10001")), None);
        assert_eq!(page_number(Some("x")), None);
    }

    #[test]
    fn channel_and_video_links() {
        assert_eq!(
            parse_channel_url("https://rumble.com/c/Some-Channel").as_deref(),
            Some("c/Some-Channel")
        );
        assert_eq!(
            channel_id_from_link(Some("/user/name.1")).as_deref(),
            Some("user/name.1")
        );
        assert_eq!(parse_channel_url("https://example.com/c/Name"), None);
        assert_eq!(
            parse_video_link(Some("/vabc123-some-title.html?e9s=src")),
            Some((
                "vabc123".to_string(),
                "https://rumble.com/vabc123-some-title.html".to_string()
            ))
        );
        assert_eq!(parse_video_link(Some("https://rumble.com/c/Name")), None);
    }

    #[test]
    fn image_hosts_and_classes() {
        assert!(is_image_host("rumble.com"));
        assert!(is_image_host("images.rumble.cloud"));
        assert!(!is_image_host("notrumble.com"));
        assert!(!is_image_host("rumble.com.evil.example"));
        assert!(has_class(Some("a  b c"), "b"));
        assert!(!has_class(None, "b"));
        assert_eq!(
            class_names("<div class=\"a b\"><span class='b c'></span><i class=d></i></div>"),
            vec!["a".to_string(), "b".into(), "c".into(), "d".into()]
        );
    }
}

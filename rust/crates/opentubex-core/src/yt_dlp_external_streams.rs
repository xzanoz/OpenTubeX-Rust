//! The pure registry and cookie rules of `ytDlpExternalStreams.js`
//! (`src/main/ytDlpExternalStreams.js`): the headers and cookies
//! acquired while extracting external media, kept in memory per
//! window and added to the player's requests.
//!
//! Caller boundary: the `WeakMap`s keyed by web contents, reading
//! yt-dlp's format objects, and the current time stay with the
//! caller, which passes header pairs, candidate URLs and `now` in.
//! There is no JavaScript unit test for this file, so the tests
//! below follow its rules. Preserved quirks: storyboard fragments
//! register even with no headers, manifest scopes match by origin
//! plus directory with the most recently registered scope winning,
//! and cookies never outlive an hour past registration.

/// Header names an external stream may carry over, lowercased.
pub const EXTERNAL_STREAM_HEADER_NAMES: [&str; 6] = [
    "accept",
    "accept-language",
    "origin",
    "referer",
    "sec-fetch-mode",
    "user-agent",
];

/// Exact stream and manifest-scope entries kept per window.
pub const MAX_STREAM_HEADER_URLS: usize = 256;
/// Storyboard fragments are whole sprite sheets, so even a long
/// video has a few thousand at most across its formats; the
/// registry keeps the most recent ones.
pub const MAX_STORYBOARD_HEADER_URLS: usize = 10_000;
/// Cookies are capped to an hour past registration, in seconds.
pub const MAX_COOKIE_LIFETIME_SECONDS: f64 = 3600.0;

/// Protocols whose manifest directory scopes its segment requests.
pub const MANIFEST_PROTOCOLS: [&str; 4] = ["m3u8", "m3u8_native", "dash", "http_dash_segments"];

pub type Headers = Vec<(String, String)>;

/// Keeps only allowlisted headers with values free of line breaks.
pub fn filter_headers(headers: &[(&str, &str)]) -> Headers {
    headers
        .iter()
        .filter(|(name, value)| {
            EXTERNAL_STREAM_HEADER_NAMES.contains(&name.to_ascii_lowercase().as_str())
                && !value.contains(['\r', '\n'])
        })
        .map(|(name, value)| (name.to_string(), value.to_string()))
        .collect()
}

/// A format registers when it carries headers, or always for
/// storyboards (`mhtml`), whose URLs alone mark them.
pub fn format_registers(protocol: &str, header_count: usize) -> bool {
    header_count > 0 || protocol == "mhtml"
}

/// Only http(s) candidate URLs register.
pub fn is_stream_url(candidate: &str) -> bool {
    candidate.starts_with("http://") || candidate.starts_with("https://")
}

/// The manifest scope of a URL: its origin plus its directory, so
/// segment requests under the same directory match as strings.
pub fn manifest_scope(url: &str) -> Option<String> {
    let (scheme, rest) = url.split_once("://")?;
    let (host, path) = match rest.find('/') {
        Some(index) => (&rest[..index], &rest[index..]),
        None => (rest, "/"),
    };
    let directory = match path.rfind('/') {
        Some(index) => &path[..=index],
        None => "/",
    };
    Some(format!("{scheme}://{host}{directory}"))
}

/// The origin-plus-path a request is matched against scopes by.
pub fn request_location(url: &str) -> Option<String> {
    let (scheme, rest) = url.split_once("://")?;
    let (host, path) = match rest.find('/') {
        Some(index) => (&rest[..index], &rest[index..]),
        None => (rest, "/"),
    };
    let path = path.split(['?', '#']).next().unwrap_or(path);
    Some(format!("{scheme}://{host}{path}"))
}

/// The hostname of an http(s) URL, lowercased as `URL` reports it.
pub fn url_hostname(url: &str) -> Option<String> {
    let rest = url
        .strip_prefix("http://")
        .or_else(|| url.strip_prefix("https://"))?;
    let host = rest.split(['/', '?', '#']).next()?;
    let host = host.rsplit('@').next().unwrap_or(host);
    let host = host.split(':').next().unwrap_or(host);
    (!host.is_empty()).then(|| host.to_ascii_lowercase())
}

/// One ordered registry map: re-registering a key moves it to the
/// end, and overflow evicts the oldest entry.
#[derive(Clone, Debug, Default)]
pub struct HeaderRegistry {
    entries: Vec<(String, Headers)>,
    cap: usize,
}

impl HeaderRegistry {
    pub fn new(cap: usize) -> Self {
        Self {
            entries: Vec::new(),
            cap,
        }
    }

    pub fn register(&mut self, key: &str, headers: Headers) {
        self.entries.retain(|(existing, _)| existing != key);
        self.entries.push((key.to_string(), headers));
        if self.entries.len() > self.cap {
            self.entries.remove(0);
        }
    }

    pub fn get(&self, key: &str) -> Option<&Headers> {
        self.entries
            .iter()
            .find(|(existing, _)| existing == key)
            .map(|(_, headers)| headers)
    }

    pub fn contains(&self, key: &str) -> bool {
        self.get(key).is_some()
    }

    /// The most recently registered scope that prefixes `location`.
    pub fn scope_match(&self, location: &str) -> Option<&Headers> {
        self.entries
            .iter()
            .rev()
            .find(|(scope, _)| location.starts_with(scope.as_str()))
            .map(|(_, headers)| headers)
    }
}

/// Whether a request URL is a registered storyboard, and whether
/// it is a plain-http one, which never receives cookies.
pub fn is_http_storyboard_url(request_url: &str, is_storyboard: bool) -> bool {
    request_url.starts_with("http:") && is_storyboard
}

/// One cookie kept for external streams.
#[derive(Clone, Debug, PartialEq)]
pub struct StreamCookie {
    pub domain: String,
    pub include_subdomains: bool,
    pub path: String,
    pub secure: bool,
    /// Unix seconds.
    pub expires: f64,
    pub name: String,
    pub value: String,
}

fn is_cookie_name(name: &str) -> bool {
    !name.is_empty()
        && name.bytes().all(|byte| {
            byte.is_ascii_alphanumeric()
                || matches!(
                    byte,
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
        })
}

fn is_cookie_value(value: &str) -> bool {
    !value.is_empty()
        && value.bytes().all(|byte| (0x20..=0x7e).contains(&byte))
        && !value.contains(';')
}

/// Whether a cookie domain covers a stream host.
pub fn cookie_domain_matches(host: &str, domain: &str, include_subdomains: bool) -> bool {
    host == domain
        || (include_subdomains
            && host
                .strip_suffix(domain)
                .is_some_and(|prefix| prefix.ends_with('.')))
}

/// The expiry a registered cookie gets: its own, capped to an hour
/// from now; an unparseable or zero expiry counts as no expiry.
pub fn capped_expiry(expires: Option<f64>, now: f64) -> f64 {
    expires
        .filter(|value| *value != 0.0)
        .unwrap_or(f64::INFINITY)
        .min(now + MAX_COOKIE_LIFETIME_SECONDS)
}

/// Parses one Netscape cookie-file line for the stream hosts, or
/// `None` when the line is a comment, malformed, for another host,
/// or carries an invalid name or value.
pub fn parse_cookie_file_line(line: &str, hosts: &[&str], now: f64) -> Option<StreamCookie> {
    let line = line.strip_prefix("#HttpOnly_").unwrap_or(line);
    let fields: Vec<&str> = line.split('\t').collect();
    if fields.len() != 7 || fields[0].starts_with('#') {
        return None;
    }
    let (domain, include_subdomains, path, secure, expires, name, value) = (
        fields[0], fields[1], fields[2], fields[3], fields[4], fields[5], fields[6],
    );
    let domain = domain
        .strip_prefix('.')
        .unwrap_or(domain)
        .to_ascii_lowercase();
    if include_subdomains != "TRUE" && include_subdomains != "FALSE" {
        return None;
    }
    let include_subdomains = include_subdomains == "TRUE";
    if !hosts
        .iter()
        .any(|host| cookie_domain_matches(host, &domain, include_subdomains))
    {
        return None;
    }
    if !is_cookie_name(name) || !is_cookie_value(value) {
        return None;
    }
    Some(StreamCookie {
        domain,
        include_subdomains,
        path: path.to_string(),
        secure: secure == "TRUE",
        expires: capped_expiry(expires.parse().ok(), now),
        name: name.to_string(),
        value: value.to_string(),
    })
}

/// Unquotes a Python-serialized cookie value: three-digit octal
/// escapes and escaped characters resolve inside the quotes.
fn unquote_cookie_value(raw: &str) -> String {
    let Some(inner) = raw
        .strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'))
    else {
        return raw.to_string();
    };
    let bytes = inner.as_bytes();
    let mut value = String::new();
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'\\' && index + 1 < bytes.len() {
            let octal = &inner[index + 1..];
            let digits: String = octal.chars().take(3).collect();
            if digits.len() == 3
                && digits.starts_with(|c: char| ('0'..='3').contains(&c))
                && digits.chars().all(|c| ('0'..='7').contains(&c))
            {
                if let Ok(code) = u8::from_str_radix(&digits, 8) {
                    value.push(code as char);
                    index += 4;
                    continue;
                }
            }
            let escaped = inner[index + 1..].chars().next().unwrap_or_default();
            value.push(escaped);
            index += 1 + escaped.len_utf8();
        } else {
            let character = inner[index..].chars().next().unwrap_or_default();
            value.push(character);
            index += character.len_utf8();
        }
    }
    value
}

/// Whether a value is made only of RFC 6265 cookie octets, so it
/// needs no quoting on the wire.
fn is_cookie_octets(value: &str) -> bool {
    !value.is_empty()
        && value.bytes().all(
            |byte| matches!(byte, 0x21 | 0x23..=0x2b | 0x2d..=0x3a | 0x3c..=0x5b | 0x5d..=0x7e),
        )
}

/// Parses a format's own cookie string, scoped to its URL host, so
/// the browser's entire cookie jar never needs to be written to
/// disk. `Domain`, `Path`, `Expires`, `Secure` and `Version` parts
/// adjust the cookie before them; a foreign `Domain` drops it.
pub fn parse_format_cookies(cookies: &str, host: &str, now: f64) -> Vec<StreamCookie> {
    let mut entries: Vec<StreamCookie> = Vec::new();
    for part in cookies.split("; ") {
        let (name, raw_value) = match part.split_once('=') {
            Some((name, value)) => (name, value),
            None => (part, ""),
        };
        let value = unquote_cookie_value(raw_value);
        // Retain Python's wire encoding when the value needs quotes
        // or escapes to be parsed correctly.
        let cookie_value = if is_cookie_octets(&value) {
            value.as_str()
        } else {
            raw_value
        };
        match name {
            "Domain" | "Path" | "Expires" | "Secure" | "Version" => {
                let Some(cookie) = entries.last_mut() else {
                    continue;
                };
                match name {
                    "Domain" => {
                        let domain = value
                            .strip_prefix('.')
                            .unwrap_or(&value)
                            .to_ascii_lowercase();
                        if !cookie_domain_matches(host, &domain, true) {
                            entries.pop();
                        }
                    }
                    "Path" if value.starts_with('/') => cookie.path = value.clone(),
                    "Expires" => cookie.expires = capped_expiry(value.parse().ok(), now),
                    "Secure" => cookie.secure = true,
                    _ => {}
                }
            }
            _ if is_cookie_name(name) && is_cookie_value(cookie_value) => {
                entries.push(StreamCookie {
                    domain: host.to_string(),
                    include_subdomains: false,
                    path: "/".to_string(),
                    secure: false,
                    expires: now + MAX_COOKIE_LIFETIME_SECONDS,
                    name: name.to_string(),
                    value: cookie_value.to_string(),
                });
            }
            _ => {}
        }
    }
    entries
}

/// The cookies one host keeps: filtered to the host before
/// deduplicating by domain, path and name, so a host-only cookie
/// cannot replace a subdomain-inclusive one another host needs.
/// The last of each key wins, in first-seen key order.
pub fn cookies_for_host(host: &str, entries: &[StreamCookie]) -> Vec<StreamCookie> {
    let mut kept: Vec<StreamCookie> = Vec::new();
    for cookie in entries
        .iter()
        .filter(|cookie| cookie_domain_matches(host, &cookie.domain, cookie.include_subdomains))
    {
        match kept.iter_mut().find(|existing| {
            existing.domain == cookie.domain
                && existing.path == cookie.path
                && existing.name == cookie.name
        }) {
            Some(existing) => *existing = cookie.clone(),
            None => kept.push(cookie.clone()),
        }
    }
    kept
}

/// The `Cookie` header for a request, or `None` when no unexpired
/// cookie matches its host, path and scheme. Plain-http
/// storyboards never receive cookies.
pub fn cookie_header(
    cookies: &[StreamCookie],
    host: &str,
    path: &str,
    is_https: bool,
    now: f64,
    http_storyboard: bool,
) -> Option<String> {
    if http_storyboard {
        return None;
    }
    let matching: Vec<String> = cookies
        .iter()
        .filter(|cookie| {
            now < cookie.expires
                && cookie_domain_matches(host, &cookie.domain, cookie.include_subdomains)
                && (path == cookie.path
                    || path.starts_with(&format!(
                        "{}{}",
                        cookie.path,
                        if cookie.path.ends_with('/') { "" } else { "/" }
                    )))
                && (!cookie.secure || is_https)
        })
        .map(|cookie| format!("{}={}", cookie.name, cookie.value))
        .collect();
    (!matching.is_empty()).then(|| matching.join("; "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn headers_are_allowlisted_and_single_line() {
        let filtered = filter_headers(&[
            ("Referer", "https://example.com/"),
            ("Cookie", "secret"),
            ("User-Agent", "agent\r\nInjected: x"),
            ("accept", "*/*"),
        ]);
        assert_eq!(
            filtered,
            [
                ("Referer".to_string(), "https://example.com/".to_string()),
                ("accept".to_string(), "*/*".to_string())
            ]
        );
        assert!(format_registers("mhtml", 0));
        assert!(!format_registers("https", 0));
        assert!(is_stream_url("https://example.com/v"));
        assert!(!is_stream_url("file:///v"));
    }

    #[test]
    fn manifest_scopes_match_the_most_recent_directory() {
        assert_eq!(
            manifest_scope("https://cdn.example.com/a/b/manifest.m3u8?x=1").as_deref(),
            Some("https://cdn.example.com/a/b/")
        );
        let mut scopes = HeaderRegistry::new(MAX_STREAM_HEADER_URLS);
        scopes.register(
            "https://cdn.example.com/a/",
            vec![("referer".into(), "old".into())],
        );
        scopes.register(
            "https://cdn.example.com/a/b/",
            vec![("referer".into(), "new".into())],
        );
        let location = request_location("https://cdn.example.com/a/b/seg.ts?y=2").unwrap();
        assert_eq!(scopes.scope_match(&location).unwrap()[0].1, "new");
    }

    #[test]
    fn registries_evict_the_oldest_and_refresh_on_register() {
        let mut registry = HeaderRegistry::new(2);
        registry.register("a", vec![]);
        registry.register("b", vec![]);
        registry.register("a", vec![("accept".into(), "*/*".into())]);
        registry.register("c", vec![]);
        assert!(!registry.contains("b"));
        assert!(registry.contains("a"));
        assert!(registry.contains("c"));
    }

    #[test]
    fn cookie_file_lines_are_scoped_and_capped() {
        let now = 1_000.0;
        let line = ".example.com\tTRUE\t/\tTRUE\t9999999999\tsession\tabc";
        let cookie = parse_cookie_file_line(line, &["cdn.example.com"], now).unwrap();
        assert_eq!(cookie.domain, "example.com");
        assert!(cookie.include_subdomains);
        assert!(cookie.secure);
        assert_eq!(cookie.expires, now + 3600.0);
        assert!(parse_cookie_file_line("# comment", &["example.com"], now).is_none());
        assert!(parse_cookie_file_line(line, &["other.test"], now).is_none());
        let http_only = "#HttpOnly_example.com\tFALSE\t/\tFALSE\t0\ta\tb";
        assert!(parse_cookie_file_line(http_only, &["example.com"], now).is_some());
    }

    #[test]
    fn format_cookies_follow_their_attributes() {
        let cookies = parse_format_cookies(
            "a=1; Path=/watch; Secure; b=\"x\\075y\"; c=2; Domain=other.test",
            "example.com",
            0.0,
        );
        assert_eq!(cookies.len(), 2);
        assert_eq!(cookies[0].path, "/watch");
        assert!(cookies[0].secure);
        assert_eq!(cookies[1].value, "x=y");
    }

    #[test]
    fn cookie_headers_match_host_path_and_scheme() {
        let cookies = cookies_for_host(
            "cdn.example.com",
            &[
                StreamCookie {
                    domain: "example.com".into(),
                    include_subdomains: true,
                    path: "/watch".into(),
                    secure: true,
                    expires: 100.0,
                    name: "a".into(),
                    value: "1".into(),
                },
                StreamCookie {
                    domain: "other.test".into(),
                    include_subdomains: true,
                    path: "/".into(),
                    secure: false,
                    expires: 100.0,
                    name: "b".into(),
                    value: "2".into(),
                },
            ],
        );
        assert_eq!(cookies.len(), 1);
        assert_eq!(
            cookie_header(&cookies, "cdn.example.com", "/watch/v", true, 0.0, false).as_deref(),
            Some("a=1")
        );
        assert!(
            cookie_header(&cookies, "cdn.example.com", "/watch/v", false, 0.0, false).is_none()
        );
        assert!(cookie_header(&cookies, "cdn.example.com", "/other", true, 0.0, false).is_none());
        assert!(cookie_header(&cookies, "cdn.example.com", "/watch", true, 200.0, false).is_none());
        assert!(cookie_header(&cookies, "cdn.example.com", "/watch", true, 0.0, true).is_none());
        assert!(is_http_storyboard_url("http://example.com/s", true));
        assert!(!is_http_storyboard_url("https://example.com/s", true));
    }
}

//! Search-engine favicons, ported from `src/main/favicon.js` (with the
//! `getFaviconUrl` / `isNonPublicNetworkAddress` / `readAtMost` helpers
//! it uses).
//! The unit tests below mirror `tests/unit/favicon.test.mjs`.
//!
//! There is no Electron or network here: the caller supplies the fetches
//! and the engine network, and this module keeps a public engine from
//! making the app request the local network, checks every redirect
//! target before requesting it, and turns icons into renderer-safe data
//! URLs.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

const MAX_ICON_BYTES: usize = 262_144;
// Icons are declared in <head>, so the start of a page is enough to find them.
const MAX_HTML_BYTES: usize = 524_288;
const MAX_REDIRECTS: usize = 5;

/// A fetch response as this module reads it. `body` is the response's
/// chunks, or `None` for no body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FaviconResponse {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Option<Vec<Vec<u8>>>,
    pub url: String,
}

impl FaviconResponse {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(existing, _)| existing.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }

    fn ok(&self) -> bool {
        (200..300).contains(&self.status)
    }
}

/// The request options this module sets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FetchInit {
    pub headers: Vec<(String, String)>,
    pub timeout_ms: Option<u64>,
}

fn accept_init(accept: &str) -> FetchInit {
    FetchInit {
        headers: vec![("Accept".to_owned(), accept.to_owned())],
        timeout_ms: Some(5000),
    }
}

/// Read at most `limit` bytes of a response body. Beyond the limit the
/// read is cancelled and the data truncated, with `complete` false.
pub fn read_at_most(body: Option<&[Vec<u8>]>, limit: usize) -> (Vec<u8>, bool, bool) {
    let Some(chunks) = body else {
        return (Vec::new(), true, false);
    };
    let mut data = Vec::new();
    for chunk in chunks {
        data.extend_from_slice(chunk);
        if data.len() > limit {
            data.truncate(limit);
            return (data, false, true);
        }
    }
    (data, true, false)
}

// --- URL handling (the parts of `new URL(...)` this module needs) ---

struct ParsedUrl {
    protocol: String,
    hostname: String,
    pathname: String,
    search: String,
    origin: String,
    href: String,
}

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
    let mut normalized = String::from("/");
    normalized.push_str(&segments.join("/"));
    if (path.ends_with('/') || path.ends_with("/.") || path.ends_with("/.."))
        && !normalized.ends_with('/')
    {
        normalized.push('/');
    }
    normalized
}

fn parse_url(url: &str) -> Option<ParsedUrl> {
    let url = url.trim();
    let (scheme, rest) = url.split_once("://")?;
    if scheme.is_empty()
        || !scheme
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'+' | b'-' | b'.'))
    {
        return None;
    }
    let protocol = format!("{}:", scheme.to_ascii_lowercase());
    let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (authority, tail) = rest.split_at(authority_end);
    if authority.is_empty() {
        return None;
    }
    let hostport = authority.rsplit('@').next().unwrap_or(authority);
    let (hostname, port) = if let Some(after_bracket) = hostport.strip_prefix('[') {
        let (host, after) = after_bracket.split_once(']')?;
        let port = match after.strip_prefix(':') {
            Some(port) => port,
            None if after.is_empty() => "",
            None => return None,
        };
        (format!("[{}]", host.to_ascii_lowercase()), port)
    } else {
        match hostport.rsplit_once(':') {
            Some((host, port)) => (host.to_ascii_lowercase(), port),
            None => (hostport.to_ascii_lowercase(), ""),
        }
    };
    if hostname.is_empty() || !port.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let default_port = match protocol.as_str() {
        "https:" => "443",
        "http:" => "80",
        _ => "",
    };
    let port = if port == default_port { "" } else { port };
    let (path, suffix) = match tail.find(['?', '#']) {
        Some(index) => tail.split_at(index),
        None => (tail, ""),
    };
    let pathname = normalize_path(path);
    let search = if let Some(query) = suffix.strip_prefix('?') {
        format!("?{}", query.split('#').next().unwrap_or(""))
    } else {
        String::new()
    };
    let host = if port.is_empty() {
        hostname.clone()
    } else {
        format!("{hostname}:{port}")
    };
    let origin = format!("{protocol}//{host}");
    Some(ParsedUrl {
        href: format!("{origin}{pathname}{suffix}"),
        protocol,
        hostname,
        pathname,
        search,
        origin,
    })
}

/// `new URL(href, base)`: the resolved protocol and href, or `None`
/// where the JavaScript would throw.
fn resolve_url(base: &str, href: &str) -> Option<(String, String)> {
    let href = href.trim();
    // An absolute URL with its own scheme.
    if let Some(colon) = href.find(':') {
        let scheme = &href[..colon];
        if !scheme.is_empty()
            && scheme
                .bytes()
                .next()
                .is_some_and(|byte| byte.is_ascii_alphabetic())
            && scheme
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'+' | b'-' | b'.'))
        {
            return match parse_url(href) {
                Some(parsed) => Some((parsed.protocol, parsed.href)),
                // A non-special scheme such as `data:` still parses.
                None => Some((format!("{}:", scheme.to_ascii_lowercase()), href.to_owned())),
            };
        }
    }
    let base = parse_url(base)?;
    if let Some(rest) = href.strip_prefix("//") {
        let parsed = parse_url(&format!("{}//{rest}", base.protocol))?;
        return Some((parsed.protocol, parsed.href));
    }
    let (path, suffix) = match href.find(['?', '#']) {
        Some(index) => href.split_at(index),
        None => (href, ""),
    };
    let resolved = if path.starts_with('/') {
        format!("{}{}{}", base.origin, normalize_path(path), suffix)
    } else if path.is_empty() {
        // Only a query or fragment: keep the base path, and the base
        // query unless the reference brings its own.
        let search = if suffix.starts_with('?') {
            ""
        } else {
            &base.search
        };
        format!("{}{}{}{}", base.origin, base.pathname, search, suffix)
    } else {
        let directory = &base.pathname[..base.pathname.rfind('/').unwrap_or(0) + 1];
        format!(
            "{}{}{}",
            base.origin,
            normalize_path(&format!("{directory}{path}")),
            suffix
        )
    };
    Some((base.protocol, resolved))
}

/// The `/favicon.ico` of a search URL's origin, or empty when the search
/// URL does not parse.
pub fn get_favicon_url(search_url: &str) -> String {
    let Some(parsed) = parse_url(&search_url.replace("%s", "query")) else {
        return String::new();
    };
    if parsed.protocol != "https:" && parsed.protocol != "http:" {
        return String::new();
    }
    format!("{}/favicon.ico", parsed.origin)
}

// --- Declared icons ---

fn decode_html_attribute(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut rest = value;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        rest = &rest[amp..];
        let Some(end) = rest.find(';').filter(|end| *end <= 12) else {
            out.push('&');
            rest = &rest[1..];
            continue;
        };
        let entity = &rest[1..end];
        let decoded = match entity {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            "nbsp" => Some('\u{a0}'),
            _ => entity
                .strip_prefix("#x")
                .or_else(|| entity.strip_prefix("#X"))
                .and_then(|hex| u32::from_str_radix(hex, 16).ok())
                .or_else(|| {
                    entity
                        .strip_prefix('#')
                        .and_then(|decimal| decimal.parse().ok())
                })
                .and_then(char::from_u32),
        };
        match decoded {
            Some(ch) => {
                out.push(ch);
                rest = &rest[end + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// The attributes of one tag: the JavaScript
/// `/([^\s=]+)\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s"'=<>`]+))/g`, names
/// lowercased, values entity-decoded, later duplicates winning.
fn parse_attributes(tag: &str) -> Vec<(String, String)> {
    let bytes = tag.as_bytes();
    let mut attributes: Vec<(String, String)> = Vec::new();
    let mut pos = 0;
    while pos < bytes.len() {
        while pos < bytes.len() && bytes[pos].is_ascii_whitespace() {
            pos += 1;
        }
        let name_start = pos;
        while pos < bytes.len() && !bytes[pos].is_ascii_whitespace() && bytes[pos] != b'=' {
            pos += 1;
        }
        if pos == name_start {
            pos += 1;
            continue;
        }
        let name = &tag[name_start..pos];
        let mut probe = pos;
        while probe < bytes.len() && bytes[probe].is_ascii_whitespace() {
            probe += 1;
        }
        if bytes.get(probe) != Some(&b'=') {
            continue;
        }
        probe += 1;
        while probe < bytes.len() && bytes[probe].is_ascii_whitespace() {
            probe += 1;
        }
        let value = match bytes.get(probe) {
            Some(quote @ (b'"' | b'\'')) => {
                let start = probe + 1;
                let end = tag[start..]
                    .find(*quote as char)
                    .map_or(tag.len(), |offset| start + offset);
                pos = (end + 1).min(tag.len());
                &tag[start..end]
            }
            Some(_) => {
                let start = probe;
                while probe < bytes.len()
                    && !bytes[probe].is_ascii_whitespace()
                    && !matches!(bytes[probe], b'"' | b'\'' | b'=' | b'<' | b'>' | b'`')
                {
                    probe += 1;
                }
                pos = probe;
                &tag[start..probe]
            }
            None => break,
        };
        let name = name.to_ascii_lowercase();
        let value = decode_html_attribute(value);
        match attributes
            .iter_mut()
            .find(|(existing, _)| *existing == name)
        {
            Some(entry) => entry.1 = value,
            None => attributes.push((name, value)),
        }
    }
    attributes
}

fn attribute<'a>(attributes: &'a [(String, String)], name: &str) -> Option<&'a str> {
    attributes
        .iter()
        .find(|(existing, _)| existing == name)
        .map(|(_, value)| value.as_str())
}

fn favicon_score(attributes: &[(String, String)]) -> i32 {
    let kind = attribute(attributes, "type")
        .unwrap_or("")
        .to_ascii_lowercase();
    let sizes = attribute(attributes, "sizes")
        .unwrap_or("")
        .to_ascii_lowercase();
    // Prefer the exact menu target size. Some sites serve SVG favicons
    // with response policies that prevent Electron image elements from
    // displaying them even though a browser-declared PNG is available
    // alongside them.
    if sizes.split_whitespace().any(|size| size == "32x32") {
        return 100;
    }
    if kind == "image/svg+xml" {
        return 90;
    }
    if sizes.split_whitespace().any(|size| size == "16x16") {
        return 80;
    }
    if kind == "image/png" {
        return 70;
    }
    50
}

/// Find the favicon that a browser would use, preferring scalable or
/// small raster icons over legacy ICO files.
pub fn extract_favicon_url(html: &str, page_url: &str) -> Option<String> {
    let lower = html.to_ascii_lowercase();
    let mut best: Option<(String, i32)> = None;
    let mut search_from = 0;
    while let Some(offset) = lower[search_from..].find("<link") {
        let start = search_from + offset;
        let after = start + "<link".len();
        // The `\b` after `link`.
        if lower[after..]
            .chars()
            .next()
            .is_some_and(|ch| ch.is_ascii_alphanumeric() || ch == '_')
        {
            search_from = after;
            continue;
        }
        let Some(end_offset) = html[after..].find('>') else {
            break;
        };
        let tag = &html[start..after + end_offset + 1];
        search_from = after + end_offset + 1;
        let attributes = parse_attributes(tag);
        let rel = attribute(&attributes, "rel")
            .unwrap_or("")
            .to_ascii_lowercase();
        if !rel.split_whitespace().any(|token| token == "icon") {
            continue;
        }
        let Some(href) = attribute(&attributes, "href").filter(|href| !href.is_empty()) else {
            continue;
        };
        // Malformed icon declarations are ignored.
        let Some((protocol, url)) = resolve_url(page_url, href) else {
            continue;
        };
        if protocol != "https:" && protocol != "http:" {
            continue;
        }
        let score = favicon_score(&attributes);
        // The JavaScript sort is stable, so the first of a tied score wins.
        if best
            .as_ref()
            .is_none_or(|(_, best_score)| score > *best_score)
        {
            best = Some((url, score));
        }
    }
    best.map(|(url, _)| url)
}

// --- Local-network guard ---

const NON_PUBLIC_IPV4: &[(u32, u32)] = &[
    (0x0000_0000, 8),  // 0.0.0.0/8
    (0x0a00_0000, 8),  // 10.0.0.0/8
    (0x6440_0000, 10), // 100.64.0.0/10
    (0x7f00_0000, 8),  // 127.0.0.0/8
    (0xa9fe_0000, 16), // 169.254.0.0/16
    (0xac10_0000, 12), // 172.16.0.0/12
    (0xc000_0000, 24), // 192.0.0.0/24
    (0xc000_0200, 24), // 192.0.2.0/24
    (0xc0a8_0000, 16), // 192.168.0.0/16
    (0xc612_0000, 15), // 198.18.0.0/15
    (0xc633_6400, 24), // 198.51.100.0/24
    (0xcb00_7100, 24), // 203.0.113.0/24
    (0xe000_0000, 4),  // 224.0.0.0/4
    (0xf000_0000, 4),  // 240.0.0.0/4
];

const NON_PUBLIC_IPV6: &[(&str, u32)] = &[
    ("::", 128),
    ("::1", 128),
    ("64:ff9b::", 96),
    ("64:ff9b:1::", 48),
    ("100::", 64),
    ("2001:2::", 48),
    ("2001:10::", 28),
    ("2001:db8::", 32),
    ("2002::", 16),
    ("fc00::", 7),
    ("fe80::", 10),
    ("fec0::", 10),
    ("ff00::", 8),
];

fn in_subnet(address: u128, base: u128, prefix: u32, bits: u32) -> bool {
    if prefix == 0 {
        return true;
    }
    let shift = bits - prefix;
    (address >> shift) == (base >> shift)
}

fn is_non_public_ipv4(address: Ipv4Addr) -> bool {
    let value = u32::from(address) as u128;
    NON_PUBLIC_IPV4
        .iter()
        .any(|(base, prefix)| in_subnet(value, *base as u128, *prefix, 32))
}

/// Rejects addresses which must not be reachable through an untrusted
/// URL. Unknown address formats are rejected as well.
pub fn is_non_public_network_address(address: &str) -> bool {
    let normalized = address
        .strip_prefix('[')
        .and_then(|rest| rest.strip_suffix(']'))
        .unwrap_or(address);
    match normalized.parse::<IpAddr>() {
        Ok(IpAddr::V4(address)) => is_non_public_ipv4(address),
        Ok(IpAddr::V6(address)) => {
            // An IPv4-mapped address is judged by its IPv4 part.
            if let Some(mapped) = address.to_ipv4_mapped() {
                return is_non_public_ipv4(mapped);
            }
            let value = u128::from(address);
            NON_PUBLIC_IPV6.iter().any(|(base, prefix)| {
                let base = base.parse::<Ipv6Addr>().expect("subnet base parses");
                in_subnet(value, u128::from(base), *prefix, 128)
            })
        }
        Err(_) => true,
    }
}

/// The network an engine's icon is fetched through. Errors are the
/// JavaScript rejections, which the callers turn into the fallback icon
/// or no icon.
#[allow(clippy::result_unit_err)]
pub trait EngineNetwork {
    /// Resolves a host name to its IP addresses.
    fn resolve_addresses(&mut self, hostname: &str) -> Result<Vec<String>, ()>;
    /// The proxy for `url`, `DIRECT` for none.
    fn resolve_proxy(&mut self, url: &str) -> Result<String, ()>;
    /// Connects only to `addresses` and does not follow redirects.
    fn fetch_pinned(
        &mut self,
        url: &str,
        init: &FetchInit,
        addresses: &[String],
    ) -> Result<FaviconResponse, ()>;
    /// Does not follow redirects.
    fn fetch_proxied(&mut self, url: &str, init: &FetchInit) -> Result<FaviconResponse, ()>;
}

/// No addresses for hosts that cannot be resolved.
fn lookup_host(hostname: &str, network: &mut impl EngineNetwork) -> Vec<String> {
    let host = hostname
        .strip_prefix('[')
        .unwrap_or(hostname)
        .strip_suffix(']')
        .unwrap_or(hostname.strip_prefix('[').unwrap_or(hostname));
    if host.parse::<IpAddr>().is_ok() {
        return vec![host.to_owned()];
    }
    match network.resolve_addresses(host) {
        Ok(addresses) => addresses
            .into_iter()
            .filter(|address| address.parse::<IpAddr>().is_ok())
            .collect(),
        Err(()) => Vec::new(),
    }
}

struct Engine {
    host: String,
    /// Whether the engine is on the local network, from one lookup, so a
    /// later lookup cannot rebind it there.
    is_local: Option<bool>,
}

fn is_local_engine(engine: &mut Engine, network: &mut impl EngineNetwork) -> bool {
    // A failed lookup must not grant the exception.
    if engine.is_local.is_none() {
        let addresses = lookup_host(&engine.host.clone(), network);
        engine.is_local = Some(
            addresses
                .iter()
                .any(|address| is_non_public_network_address(address)),
        );
    }
    engine.is_local.unwrap_or(false)
}

/// Requests `url` once for `engine`, or returns `None` when the request
/// would reach the local network. A public engine must not make the app
/// request addresses there. Self-hosted engines, such as SearXNG, keep
/// their icons on their network.
fn fetch_engine_hop(
    url: &str,
    init: &FetchInit,
    engine: &mut Engine,
    network: &mut impl EngineNetwork,
) -> Result<Option<FaviconResponse>, ()> {
    let Some(parsed) = parse_url(url) else {
        return Err(());
    };
    if parsed.protocol != "https:" && parsed.protocol != "http:" {
        return Ok(None);
    }
    let proxied = network.resolve_proxy(url)? != "DIRECT";
    // A proxy resolves the host name itself, so its connection cannot be
    // pinned to the checked addresses, and the engine's own host needs
    // no lookup through it.
    if proxied && parsed.hostname == engine.host {
        return network.fetch_proxied(url, init).map(Some);
    }
    let addresses = lookup_host(&parsed.hostname, network);
    // The first direct request, for the engine's homepage, decides
    // without another lookup.
    if parsed.hostname == engine.host && engine.is_local.is_none() {
        engine.is_local = Some(
            addresses
                .iter()
                .any(|address| is_non_public_network_address(address)),
        );
    }
    if addresses.is_empty()
        || (addresses
            .iter()
            .any(|address| is_non_public_network_address(address))
            && !is_local_engine(engine, network))
    {
        return Ok(None);
    }
    // Connect only to the checked addresses, as a second lookup could
    // rebind to the local network.
    if proxied {
        network.fetch_proxied(url, init).map(Some)
    } else {
        network.fetch_pinned(url, init, &addresses).map(Some)
    }
}

/// Fetches `url` for `engine`, checking each redirect target before
/// requesting it. The returned response's `url` is the final one.
fn fetch_from_engine(
    url: &str,
    init: &FetchInit,
    engine: &mut Engine,
    network: &mut impl EngineNetwork,
) -> Result<FaviconResponse, ()> {
    let mut url = url.to_owned();
    for _ in 0..=MAX_REDIRECTS {
        let Some(mut response) = fetch_engine_hop(&url, init, engine, network)? else {
            // Refused a search engine request to the local network.
            return Err(());
        };
        let location = response.header("location").map(str::to_owned);
        if !(300..400).contains(&response.status) || location.is_none() {
            response.url = url;
            return Ok(response);
        }
        url = resolve_url(&url, &location.expect("checked above"))
            .map(|(_, href)| href)
            .ok_or(())?;
    }
    // Too many search engine redirects.
    Err(())
}

// --- Resolving and fetching the icon ---

/// The icon the engine's homepage declares, or its `/favicon.ico`.
pub fn resolve_favicon_url(
    search_url: &str,
    mut fetch_page: impl FnMut(&str, &FetchInit) -> Result<FaviconResponse, ()>,
) -> String {
    let fallback = get_favicon_url(search_url);
    if fallback.is_empty() {
        return String::new();
    }
    let Some(homepage) = parse_url(&search_url.replace("%s", "query")).map(|url| url.origin) else {
        return fallback;
    };
    let Ok(response) = fetch_page(&homepage, &accept_init("text/html")) else {
        return fallback;
    };
    let content_type = response.header("content-type").unwrap_or("");
    if !content_type.contains("text/html") {
        return fallback;
    }
    let (data, _, _) = read_at_most(response.body.as_deref(), MAX_HTML_BYTES);
    let html = String::from_utf8_lossy(&data);
    let page_url = if response.url.is_empty() {
        &homepage
    } else {
        &response.url
    };
    extract_favicon_url(&html, page_url).unwrap_or(fallback)
}

fn base64_encode(data: &[u8]) -> String {
    const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in data.chunks(3) {
        let bytes = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let value = u32::from_be_bytes([0, bytes[0], bytes[1], bytes[2]]);
        for index in 0..4 {
            if index <= chunk.len() {
                out.push(ALPHABET[(value >> (18 - 6 * index)) as usize & 63] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// Fetch an icon in the main process so renderer image policies and
/// cross-origin response headers cannot prevent it from displaying. The
/// data URL, or an empty string when there is no usable icon.
pub fn fetch_favicon_data_url(
    icon_url: &str,
    mut fetch_icon: impl FnMut(&str, &FetchInit) -> Result<FaviconResponse, ()>,
) -> String {
    let Ok(response) = fetch_icon(icon_url, &accept_init("image/*")) else {
        return String::new();
    };
    let content_type = response
        .header("content-type")
        .unwrap_or("")
        .split(';')
        .next()
        .unwrap_or("");
    if !response.ok() || !content_type.starts_with("image/") {
        return String::new();
    }
    let (data, complete, _) = read_at_most(response.body.as_deref(), MAX_ICON_BYTES);
    if data.is_empty() || !complete {
        return String::new();
    }
    format!("data:{content_type};base64,{}", base64_encode(&data))
}

/// Resolves a search engine's icon as a data URL, so the renderer never
/// requests the engine's addresses itself and every request passes the
/// local network check. An empty string when the engine has no usable
/// icon.
pub fn resolve_search_engine_icon(search_url: &str, network: &mut impl EngineNetwork) -> String {
    let fallback = get_favicon_url(search_url);
    if fallback.is_empty() {
        return String::new();
    }
    let Some(host) = parse_url(&fallback).map(|url| url.hostname) else {
        return String::new();
    };
    let mut engine = Engine {
        host,
        is_local: None,
    };
    let mut fetch_icon =
        |url: &str, init: &FetchInit| fetch_from_engine(url, init, &mut engine, network);
    let resolved = resolve_favicon_url(search_url, &mut fetch_icon);
    let mut candidates = vec![resolved];
    if !candidates.contains(&fallback) {
        candidates.push(fallback);
    }
    for icon_url in candidates {
        let icon = fetch_favicon_data_url(&icon_url, &mut fetch_icon);
        if !icon.is_empty() {
            return icon;
        }
    }
    String::new()
}

// --- Electron `net.request` without redirects ---

/// One event of a manual-redirect request, as `requestWithoutRedirects`
/// reads it. Response headers arrive as name to values, as Electron
/// reports them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ManualRequestEvent {
    Redirect {
        status: u16,
        url: String,
    },
    Response {
        status: u16,
        headers: Vec<(String, Vec<String>)>,
        body: Option<Vec<Vec<u8>>>,
    },
    Error,
}

/// The response a manual-redirect request settles with: a redirect as
/// its status and `Location` header, never followed. An already-aborted
/// signal rejects with its reason before any event.
pub fn manual_request_outcome(
    signal_aborted: bool,
    abort_reason: Option<String>,
    event: ManualRequestEvent,
) -> Result<FaviconResponse, String> {
    if signal_aborted {
        return Err(abort_reason.unwrap_or_default());
    }
    match event {
        ManualRequestEvent::Redirect { status, url } => Ok(FaviconResponse {
            status,
            headers: vec![("location".to_owned(), url)],
            body: None,
            url: String::new(),
        }),
        ManualRequestEvent::Response {
            status,
            headers,
            body,
        } => Ok(FaviconResponse {
            status,
            headers: headers
                .into_iter()
                .flat_map(|(name, values)| {
                    values.into_iter().map(move |value| (name.clone(), value))
                })
                .collect(),
            body: if [204, 205, 304].contains(&status) {
                None
            } else {
                body
            },
            url: String::new(),
        }),
        ManualRequestEvent::Error => Err(String::new()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    const ICON: &str = "data:image/png;base64,iVBORw==";

    fn icon_response() -> FaviconResponse {
        FaviconResponse {
            status: 200,
            headers: vec![("content-type".to_owned(), "image/png".to_owned())],
            body: Some(vec![vec![137, 80, 78, 71]]),
            url: String::new(),
        }
    }

    fn html_response(html: &str) -> FaviconResponse {
        FaviconResponse {
            status: 200,
            headers: vec![("content-type".to_owned(), "text/html".to_owned())],
            body: Some(vec![html.as_bytes().to_vec()]),
            url: String::new(),
        }
    }

    #[test]
    fn resolves_a_declared_favicon_from_the_engine_homepage() {
        // Electron net.fetch can omit Response.url even for successful
        // requests, as constructed responses do.
        let icon = resolve_favicon_url("https://search.example.com/find?q=%s", |_, _| {
            Ok(FaviconResponse {
                status: 429,
                ..html_response(
                    "<link rel=\"icon\" sizes=\"32x32\" href=\"/favicon-32.png\" type=\"image/png\">",
                )
            })
        });
        assert_eq!(icon, "https://search.example.com/favicon-32.png");
    }

    #[test]
    fn fetches_discovered_icons_as_renderer_safe_data_urls() {
        let icon = fetch_favicon_data_url("https://cdn.example.com/favicon.png", |_, _| {
            Ok(icon_response())
        });
        assert_eq!(icon, ICON);
    }

    /// A 2 MiB body in 64 KiB chunks, the first chunk replaced by
    /// `prefix`.
    fn large_body(prefix: Vec<u8>) -> Vec<Vec<u8>> {
        (0..32)
            .map(|chunk| {
                if chunk == 0 {
                    prefix.clone()
                } else {
                    vec![0; 65_536]
                }
            })
            .collect()
    }

    #[test]
    fn stops_reading_icons_beyond_the_size_limit() {
        let body = large_body(Vec::new());
        let (_, complete, cancelled) = read_at_most(Some(&body), MAX_ICON_BYTES);
        assert!(!complete);
        assert!(cancelled, "the oversized icon was not cancelled");
        let icon = fetch_favicon_data_url("https://cdn.example.com/favicon.png", |_, _| {
            Ok(FaviconResponse {
                body: Some(large_body(Vec::new())),
                ..icon_response()
            })
        });
        assert_eq!(icon, "");
    }

    #[test]
    fn discovers_favicons_from_the_start_of_an_oversized_homepage() {
        let prefix =
            b"<head><link rel=\"icon\" sizes=\"32x32\" href=\"/favicon-32.png\"></head>".to_vec();
        let body = large_body(prefix.clone());
        let (_, _, cancelled) = read_at_most(Some(&body), MAX_HTML_BYTES);
        assert!(cancelled, "the oversized homepage was not cancelled");
        let icon = resolve_favicon_url("https://search.example.com/find?q=%s", |_, _| {
            Ok(FaviconResponse {
                body: Some(large_body(prefix.clone())),
                ..html_response("")
            })
        });
        assert_eq!(icon, "https://search.example.com/favicon-32.png");
    }

    #[derive(Clone)]
    enum Route {
        Redirect(&'static str),
        Html(String),
        Icon,
    }

    /// Serves routes and records each request with the addresses it was
    /// pinned to.
    struct StubNetwork {
        routes: HashMap<&'static str, Route>,
        proxy: &'static str,
        requests: Vec<String>,
        lookups: Vec<String>,
        rebinding: bool,
        lookup_count: usize,
    }

    impl StubNetwork {
        fn new(routes: Vec<(&'static str, Route)>) -> Self {
            Self {
                routes: routes.into_iter().collect(),
                proxy: "DIRECT",
                requests: Vec::new(),
                lookups: Vec::new(),
                rebinding: false,
                lookup_count: 0,
            }
        }

        fn respond(&self, url: &str) -> FaviconResponse {
            match self.routes.get(url) {
                Some(Route::Icon) => icon_response(),
                Some(Route::Html(html)) => html_response(html),
                Some(Route::Redirect(location)) => FaviconResponse {
                    status: 302,
                    headers: vec![("location".to_owned(), (*location).to_owned())],
                    body: None,
                    url: String::new(),
                },
                None => FaviconResponse {
                    status: 404,
                    headers: Vec::new(),
                    body: None,
                    url: String::new(),
                },
            }
        }
    }

    impl EngineNetwork for StubNetwork {
        fn resolve_addresses(&mut self, hostname: &str) -> Result<Vec<String>, ()> {
            self.lookups.push(hostname.to_owned());
            if self.rebinding {
                self.lookup_count += 1;
                return Ok(vec![if self.lookup_count == 1 {
                    "93.184.216.34".to_owned()
                } else {
                    "127.0.0.1".to_owned()
                }]);
            }
            if self.proxy != "DIRECT" {
                return Ok(Vec::new());
            }
            let addresses: HashMap<&str, &str> = [
                ("search.example.com", "93.184.216.34"),
                ("cdn.example.net", "93.184.216.35"),
                ("router.lan", "192.168.1.1"),
                ("searx.lan", "192.168.1.20"),
            ]
            .into_iter()
            .collect();
            Ok(addresses
                .get(hostname)
                .map(|address| vec![(*address).to_owned()])
                .unwrap_or_default())
        }

        fn resolve_proxy(&mut self, _url: &str) -> Result<String, ()> {
            Ok(self.proxy.to_owned())
        }

        fn fetch_pinned(
            &mut self,
            url: &str,
            _init: &FetchInit,
            addresses: &[String],
        ) -> Result<FaviconResponse, ()> {
            self.requests.push(format!("{url} {}", addresses.join(",")));
            Ok(self.respond(url))
        }

        fn fetch_proxied(&mut self, url: &str, _init: &FetchInit) -> Result<FaviconResponse, ()> {
            self.requests.push(format!("{url} proxy"));
            Ok(self.respond(url))
        }
    }

    fn page(href: &str) -> Route {
        Route::Html(format!("<link rel=\"icon\" href=\"{href}\">"))
    }

    #[test]
    fn public_engines_cannot_make_the_app_request_the_local_network() {
        for declared in ["http://192.168.1.1/icon.png", "http://router.lan/icon.png"] {
            let mut network = StubNetwork::new(vec![
                ("https://search.example.com", page(declared)),
                ("https://search.example.com/favicon.ico", Route::Icon),
            ]);
            assert_eq!(
                resolve_search_engine_icon("https://search.example.com/?q=%s", &mut network),
                ICON
            );
            assert_eq!(
                network.requests,
                [
                    "https://search.example.com 93.184.216.34",
                    "https://search.example.com/favicon.ico 93.184.216.34"
                ]
            );
        }

        // Redirects of the homepage and of the icon are checked before
        // they are requested.
        let mut network = StubNetwork::new(vec![
            (
                "https://search.example.com",
                Route::Redirect("https://cdn.example.net/home"),
            ),
            ("https://cdn.example.net/home", page("/icon.png")),
            (
                "https://cdn.example.net/icon.png",
                Route::Redirect("http://192.168.1.1/icon.png"),
            ),
            (
                "https://search.example.com/favicon.ico",
                Route::Redirect("http://searx.lan/"),
            ),
        ]);
        assert_eq!(
            resolve_search_engine_icon("https://search.example.com/?q=%s", &mut network),
            ""
        );
        assert_eq!(
            network.requests,
            [
                "https://search.example.com 93.184.216.34",
                "https://cdn.example.net/home 93.184.216.35",
                "https://cdn.example.net/icon.png 93.184.216.35",
                "https://search.example.com/favicon.ico 93.184.216.34"
            ]
        );

        // A lookup after the first cannot rebind the engine to the local
        // network.
        let mut network = StubNetwork::new(vec![(
            "https://search.example.com",
            page("http://127.0.0.1/icon.png"),
        )]);
        network.rebinding = true;
        assert_eq!(
            resolve_search_engine_icon("https://search.example.com/?q=%s", &mut network),
            ""
        );
        assert_eq!(
            network.requests,
            ["https://search.example.com 93.184.216.34"]
        );

        // An engine whose address cannot be looked up gets no exception.
        let mut network = StubNetwork::new(vec![(
            "https://unknown.example",
            page("http://192.168.1.1/icon.png"),
        )]);
        assert_eq!(
            resolve_search_engine_icon("https://unknown.example/?q=%s", &mut network),
            ""
        );
        assert!(network.requests.is_empty());
    }

    #[test]
    fn self_hosted_engines_keep_their_icons_on_the_local_network() {
        let mut network = StubNetwork::new(vec![
            ("http://searx.lan", page("http://192.168.1.1/icon.png")),
            ("http://192.168.1.1/icon.png", Route::Icon),
        ]);
        assert_eq!(
            resolve_search_engine_icon("http://searx.lan/search?q=%s", &mut network),
            ICON
        );
        assert_eq!(
            network.requests,
            [
                "http://searx.lan 192.168.1.20",
                "http://192.168.1.1/icon.png 192.168.1.1"
            ]
        );
    }

    #[test]
    fn proxied_engine_requests_keep_the_local_network_check() {
        let mut network = StubNetwork::new(vec![
            (
                "https://search.example.com",
                page("http://192.168.1.1/icon.png"),
            ),
            ("https://search.example.com/favicon.ico", Route::Icon),
        ]);
        network.proxy = "PROXY proxy.example:8080";
        // The proxy resolves the engine's host, which may have no local
        // lookup.
        assert_eq!(
            resolve_search_engine_icon("https://search.example.com/?q=%s", &mut network),
            ICON
        );
        assert_eq!(
            network.requests,
            [
                "https://search.example.com proxy",
                "https://search.example.com/favicon.ico proxy"
            ]
        );

        // Nor does the local resolver learn it.
        let mut network = StubNetwork::new(vec![
            ("https://search.example.com", page("/icon.png")),
            ("https://search.example.com/icon.png", Route::Icon),
        ]);
        network.proxy = "PROXY proxy.example:8080";
        assert_eq!(
            resolve_search_engine_icon("https://search.example.com/?q=%s", &mut network),
            ICON
        );
        assert!(network.lookups.is_empty());
    }

    #[test]
    fn proxied_requests_report_redirects_instead_of_following_them() {
        // Electron's net.request emits a redirect event that the request
        // must not follow.
        let response = manual_request_outcome(
            false,
            None,
            ManualRequestEvent::Redirect {
                status: 302,
                url: "http://192.168.1.1/icon.png".to_owned(),
            },
        )
        .unwrap();
        assert_eq!(response.status, 302);
        assert_eq!(
            response.header("location"),
            Some("http://192.168.1.1/icon.png")
        );
    }

    #[test]
    fn extract_prefers_the_menu_target_size_and_skips_non_http_icons() {
        let html = "<link rel=\"icon\" type=\"image/svg+xml\" href=\"/icon.svg\">\
                    <link rel=\"shortcut icon\" sizes=\"32x32\" href=\"icon-32.png\">\
                    <link rel=\"icon\" href=\"data:image/png;base64,AAAA\">";
        assert_eq!(
            extract_favicon_url(html, "https://search.example.com/find?q=query").as_deref(),
            Some("https://search.example.com/icon-32.png")
        );
        assert_eq!(
            extract_favicon_url("<p>none</p>", "https://example.com/"),
            None
        );
    }
}

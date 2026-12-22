//! Port of the pure decisions in `src/main/castMediaServer.js`: the
//! session-scoped endpoint only registered resources are fetchable
//! from, and only by the receiver.
//!
//! Caller boundary: the HTTP server and client, sockets, DNS
//! resolution, timers, abort signals, fetching and streaming bodies,
//! decompression, and manifest rewriting (`castManifestRewrite.js`,
//! ported separately) stay with the caller. It hands this module
//! parsed URLs, resolved addresses, and upstream answers, and performs
//! what these helpers decide. Whether an address is non-public is the
//! caller's `isNonPublicNetworkAddress` answer, passed in per address.

use std::net::IpAddr;

pub const MAX_RESOURCES: usize = 65_536;
pub const MAX_MANIFEST_SIZE: usize = 2_000_000;
pub const MAX_CAST_SUBTITLE_BYTES: usize = 8 * 1024 * 1024;
pub const MIN_RESOURCE_GRACE_MS: f64 = 120_000.0;
pub const UPSTREAM_TIMEOUT_MS: f64 = 15_000.0;
pub const ATTEMPT_TIMEOUT_MS: f64 = 5_000.0;
pub const MAX_REDIRECTS: usize = 5;

pub const CORS_HEADERS: [(&str, &str); 4] = [
    ("access-control-allow-origin", "*"),
    ("access-control-allow-methods", "GET, HEAD, OPTIONS"),
    ("access-control-allow-headers", "Range"),
    (
        "access-control-expose-headers",
        "Content-Length, Content-Range, Accept-Ranges, Date",
    ),
];

/// `net.isIP`: 4, 6, or 0 for not an IP address.
pub fn ip_family(address: &str) -> u8 {
    match address.parse::<IpAddr>() {
        Ok(IpAddr::V4(_)) => 4,
        Ok(IpAddr::V6(_)) => 6,
        Err(_) => 0,
    }
}

/// A hostname without its IPv6 brackets, as
/// `hostname.replaceAll(/^\[|\]$/g, '')` leaves it.
pub fn strip_brackets(hostname: &str) -> &str {
    let hostname = hostname.strip_prefix('[').unwrap_or(hostname);
    hostname.strip_suffix(']').unwrap_or(hostname)
}

/// A parsed URL, as far as this module reads one. `hostname` keeps its
/// IPv6 brackets, like `URL.hostname`; `port` is empty for a default
/// port, like `URL.port`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HttpUrl {
    pub protocol: String,
    pub hostname: String,
    pub port: String,
    pub pathname: String,
    pub search: String,
    pub hash: String,
    pub has_username: bool,
    pub has_password: bool,
}

impl HttpUrl {
    pub fn origin(&self) -> String {
        if self.port.is_empty() {
            format!("{}//{}", self.protocol, self.hostname)
        } else {
            format!("{}//{}:{}", self.protocol, self.hostname, self.port)
        }
    }

    pub fn href(&self) -> String {
        format!(
            "{}{}{}{}",
            self.origin(),
            self.pathname,
            self.search,
            self.hash
        )
    }

    fn is_http(&self) -> bool {
        self.protocol == "http:" || self.protocol == "https:"
    }
}

fn encode_url_part(value: &str, keep: &str) -> String {
    let mut out = String::new();
    for byte in value.bytes() {
        if byte.is_ascii_graphic() && !keep.contains(byte as char) {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// Parses an absolute URL, or one relative to `base`, the way `new URL`
/// does for the shapes cast resources take: scheme and host lowercased,
/// a default port dropped, dot segments resolved, spaces encoded.
/// Credentials are reported, not rejected; [`http_url`] rejects them.
pub fn parse_url(value: &str, base: Option<&HttpUrl>) -> Option<HttpUrl> {
    let value = value.trim_matches(|c: char| c <= ' ');
    if let Some((scheme, rest)) = split_scheme(value) {
        let rest = rest.strip_prefix("//")?;
        return parse_authority_url(&scheme, rest);
    }
    let base = base?;
    if let Some(rest) = value.strip_prefix("//") {
        return parse_authority_url(base.protocol.trim_end_matches(':'), rest);
    }
    let (path_part, hash) = split_once_keep(value, '#');
    let (path_part, search) = split_once_keep(path_part, '?');
    let pathname = if path_part.is_empty() {
        base.pathname.clone()
    } else if path_part.starts_with('/') {
        resolve_dot_segments(path_part)
    } else {
        let directory = &base.pathname[..base.pathname.rfind('/').map_or(0, |at| at + 1)];
        resolve_dot_segments(&format!("{directory}{path_part}"))
    };
    Some(HttpUrl {
        protocol: base.protocol.clone(),
        hostname: base.hostname.clone(),
        port: base.port.clone(),
        pathname: encode_url_part(&pathname, "\"<>`"),
        search: if path_part.is_empty() && !value.contains('?') {
            base.search.clone()
        } else {
            encode_url_part(&search, "\"<>`")
        },
        hash: encode_url_part(&hash, "\"<>`"),
        has_username: false,
        has_password: false,
    })
}

fn split_scheme(value: &str) -> Option<(String, &str)> {
    let colon = value.find(':')?;
    let scheme = &value[..colon];
    let mut chars = scheme.chars();
    if !chars.next().is_some_and(|c| c.is_ascii_alphabetic())
        || !chars.all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c))
    {
        return None;
    }
    Some((scheme.to_lowercase(), &value[colon + 1..]))
}

fn split_once_keep(value: &str, delimiter: char) -> (&str, String) {
    match value.find(delimiter) {
        Some(at) => (&value[..at], value[at..].to_string()),
        None => (value, String::new()),
    }
}

fn parse_authority_url(scheme: &str, rest: &str) -> Option<HttpUrl> {
    let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (authority, tail) = rest.split_at(authority_end);
    let (has_username, has_password, host_port) = match authority.rsplit_once('@') {
        Some((credentials, host_port)) => {
            let (username, password) = match credentials.split_once(':') {
                Some((username, password)) => (username, Some(password)),
                None => (credentials, None),
            };
            (
                !username.is_empty(),
                password.is_some_and(|password| !password.is_empty()),
                host_port,
            )
        }
        None => (false, false, authority),
    };
    let (hostname, port) = split_host_port(host_port)?;
    if hostname.is_empty() {
        return None;
    }
    let port = match port {
        Some(port) if !port.is_empty() => {
            let number: u32 = port.parse().ok()?;
            if number > 65_535 {
                return None;
            }
            if (scheme == "https" && number == 443) || (scheme == "http" && number == 80) {
                String::new()
            } else {
                number.to_string()
            }
        }
        _ => String::new(),
    };
    let (path_part, hash) = split_once_keep(tail, '#');
    let (path_part, search) = split_once_keep(path_part, '?');
    let pathname = if path_part.is_empty() {
        "/".to_string()
    } else {
        resolve_dot_segments(path_part)
    };
    Some(HttpUrl {
        protocol: format!("{scheme}:"),
        hostname: hostname.to_lowercase(),
        port,
        pathname: encode_url_part(&pathname, "\"<>`"),
        search: encode_url_part(&search, "\"<>`"),
        hash: encode_url_part(&hash, "\"<>`"),
        has_username,
        has_password,
    })
}

fn split_host_port(authority: &str) -> Option<(&str, Option<&str>)> {
    if let Some(rest) = authority.strip_prefix('[') {
        let close = rest.find(']')?;
        let hostname = &authority[..close + 2];
        let after = &authority[close + 2..];
        if after.is_empty() {
            return Some((hostname, None));
        }
        return after.strip_prefix(':').map(|port| (hostname, Some(port)));
    }
    match authority.rsplit_once(':') {
        Some((host, port)) => {
            if port.bytes().all(|b| b.is_ascii_digit()) {
                Some((host, Some(port)))
            } else {
                None
            }
        }
        None => Some((authority, None)),
    }
}

fn resolve_dot_segments(pathname: &str) -> String {
    let trailing_slash =
        pathname.ends_with('/') || pathname.ends_with("/.") || pathname.ends_with("/..");
    let mut segments: Vec<&str> = Vec::new();
    for segment in pathname.split('/') {
        match segment.to_lowercase().as_str() {
            "" | "." | "%2e" => {}
            ".." | ".%2e" | "%2e." | "%2e%2e" => {
                segments.pop();
            }
            _ => segments.push(segment),
        }
    }
    let mut resolved = format!("/{}", segments.join("/"));
    if trailing_slash && !resolved.ends_with('/') {
        resolved.push('/');
    }
    resolved
}

/// An http(s) URL without credentials, or the original's error.
pub fn http_url(value: &str, base: Option<&HttpUrl>) -> Result<HttpUrl, &'static str> {
    let url = parse_url(value, base).ok_or("Unsupported Cast resource URL")?;
    if !url.is_http() || url.has_username || url.has_password {
        return Err("Unsupported Cast resource URL");
    }
    Ok(url)
}

/// One resolved address, with whether it is non-public.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResolvedAddress {
    pub address: String,
    pub non_public: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Endpoint {
    pub address: String,
    pub family: u8,
}

/// Resolve once; the transport must connect only to this validated
/// address set. `resolved` is what the caller's resolver answered for a
/// hostname (unused when the hostname is already an IP address, whose
/// non-public flag is `hostname_non_public`), and `authorize_private`
/// is the private-address authorization, when there is one. `None`
/// rejects the destination.
pub fn resolve_cast_media_addresses(
    url: &HttpUrl,
    resolved: Option<&[ResolvedAddress]>,
    hostname_non_public: bool,
    authorize_private: Option<bool>,
) -> Option<Vec<Endpoint>> {
    if !url.is_http() || url.has_username || url.has_password {
        return None;
    }
    let hostname = strip_brackets(&url.hostname);
    let endpoints: Vec<ResolvedAddress> = if ip_family(hostname) != 0 {
        vec![ResolvedAddress {
            address: hostname.to_string(),
            non_public: hostname_non_public,
        }]
    } else {
        resolved?.to_vec()
    };
    if endpoints.is_empty()
        || endpoints
            .iter()
            .any(|endpoint| ip_family(&endpoint.address) == 0)
    {
        return None;
    }
    if endpoints.iter().any(|endpoint| endpoint.non_public) && authorize_private != Some(true) {
        return None;
    }
    Some(
        endpoints
            .into_iter()
            .map(|endpoint| Endpoint {
                family: ip_family(&endpoint.address),
                address: endpoint.address,
            })
            .collect(),
    )
}

/// What the pinned-DNS lookup answers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Lookup {
    All(Vec<Endpoint>),
    One(Endpoint),
}

/// Validates a fetch before it starts: Node cannot enforce the DNS pin
/// through Chromium's proxy transport, so a non-direct route fails
/// closed instead of silently bypassing the configured proxy, and the
/// addresses must be the validated set for this destination.
pub fn validate_cast_fetch(
    proxy: &str,
    url: &HttpUrl,
    addresses: Option<&[Endpoint]>,
) -> Result<Vec<Endpoint>, &'static str> {
    if proxy != "DIRECT" {
        return Err("Cast media requires a direct route for validated DNS");
    }
    let hostname = strip_brackets(&url.hostname);
    let addresses = addresses.filter(|addresses| !addresses.is_empty());
    let valid = addresses.is_some_and(|addresses| {
        addresses
            .iter()
            .all(|endpoint| ip_family(&endpoint.address) == endpoint.family && endpoint.family != 0)
            && (ip_family(hostname) == 0
                || addresses
                    .iter()
                    .any(|endpoint| endpoint.address == hostname))
    });
    if !valid {
        return Err("Missing validated Cast destination");
    }
    Ok(addresses.unwrap().to_vec())
}

/// The lookup the transport performs: only validated destinations, of
/// the requested family when one is asked for.
pub fn lookup_cast_destination(
    destinations: &[Endpoint],
    family: Option<u8>,
    all: bool,
) -> Result<Lookup, &'static str> {
    let candidates: Vec<Endpoint> = destinations
        .iter()
        .filter(|endpoint| family.is_none_or(|family| endpoint.family == family))
        .cloned()
        .collect();
    if candidates.is_empty() {
        Err("No validated Cast destination for this address family")
    } else if all {
        Ok(Lookup::All(candidates))
    } else {
        Ok(Lookup::One(candidates.into_iter().next().unwrap()))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Decoder {
    Gzip,
    Deflate,
    Brotli,
}

/// What an upstream response's body needs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BodyDecision {
    /// HEAD, a no-body status, or a redirect: the body is dropped.
    NoBody,
    /// Stream through these decoders, in order. Fetch's decoded-body
    /// behavior is preserved even when a server ignores identity.
    Stream(Vec<Decoder>),
}

pub fn response_body_decision(
    method: &str,
    status: u16,
    has_location: bool,
    content_encoding: Option<&str>,
) -> Result<BodyDecision, &'static str> {
    if method == "HEAD"
        || [204, 205, 304].contains(&status)
        || ([301, 302, 303, 307, 308].contains(&status) && has_location)
    {
        return Ok(BodyDecision::NoBody);
    }
    let mut decoders = Vec::new();
    let encodings: Vec<&str> = content_encoding
        .unwrap_or("")
        .split(',')
        .map(str::trim)
        .filter(|value| !value.is_empty() && *value != "identity")
        .collect();
    for encoding in encodings.iter().rev() {
        decoders.push(match *encoding {
            "gzip" => Decoder::Gzip,
            "deflate" => Decoder::Deflate,
            "br" => Decoder::Brotli,
            _ => return Err("Unsupported Cast content encoding"),
        });
    }
    Ok(BodyDecision::Stream(decoders))
}

fn decode_form_component(value: &str) -> String {
    let mut bytes = Vec::with_capacity(value.len());
    let mut chars = value.bytes();
    while let Some(byte) = chars.next() {
        match byte {
            b'+' => bytes.push(b' '),
            b'%' => {
                let hex: Vec<u8> = chars.by_ref().take(2).collect();
                match std::str::from_utf8(&hex)
                    .ok()
                    .and_then(|hex| u8::from_str_radix(hex, 16).ok())
                {
                    Some(decoded) if hex.len() == 2 => bytes.push(decoded),
                    _ => {
                        bytes.push(b'%');
                        bytes.extend(hex);
                    }
                }
            }
            byte => bytes.push(byte),
        }
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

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

fn form_pairs(query: &str) -> Vec<(String, String)> {
    if query.is_empty() {
        return Vec::new();
    }
    query
        .split('&')
        .map(|part| {
            let (name, value) = part.split_once('=').unwrap_or((part, ""));
            (decode_form_component(name), decode_form_component(value))
        })
        .collect()
}

fn is_digits(value: &str, max: usize) -> bool {
    !value.is_empty() && value.len() <= max && value.bytes().all(|b| b.is_ascii_digit())
}

/// Applies an HLS blocking-reload query to a playlist URL, returning
/// its new search string. Only the three reload directives are taken,
/// each once; signed query encoding and repeated upstream parameters
/// are preserved exactly.
pub fn apply_hls_reload_query(url: &HttpUrl, query: &str) -> Result<String, &'static str> {
    if query.encode_utf16().count() > 512 {
        return Err("Invalid HLS reload query");
    }
    let directives = form_pairs(query);
    let mut names: Vec<&str> = Vec::new();
    for (name, value) in &directives {
        let valid = if name == "_HLS_skip" {
            ["YES", "v2"].contains(&value.as_str())
        } else {
            ["_HLS_msn", "_HLS_part"].contains(&name.as_str()) && is_digits(value, 20)
        };
        if !valid || names.contains(&name.as_str()) {
            return Err("Invalid HLS reload query");
        }
        names.push(name);
    }
    let original_query = url.search.strip_prefix('?').unwrap_or("");
    let original_has_msn = form_pairs(original_query)
        .iter()
        .any(|(name, _)| name == "_HLS_msn");
    if names.contains(&"_HLS_part") && !names.contains(&"_HLS_msn") && !original_has_msn {
        return Err("Invalid HLS reload query");
    }
    if names.is_empty() {
        return Ok(url.search.clone());
    }
    let mut parts: Vec<String> = if original_query.is_empty() {
        Vec::new()
    } else {
        original_query
            .split('&')
            .filter(|part| {
                let name = form_pairs(part).into_iter().next().map(|(name, _)| name);
                !name.is_some_and(|name| names.contains(&name.as_str()))
            })
            .map(str::to_string)
            .collect()
    };
    let directives: Vec<String> = directives
        .iter()
        .map(|(name, value)| {
            format!(
                "{}={}",
                encode_form_component(name),
                encode_form_component(value)
            )
        })
        .collect();
    parts.push(directives.join("&"));
    Ok(format!("?{}", parts.join("&")))
}

/// The manifest type of an inline `data:` resource, when it is one.
pub fn inline_cast_manifest_type(value: &str) -> Option<&'static str> {
    let lower = value.to_lowercase();
    for manifest_type in [
        "application/dash+xml",
        "application/x-mpegurl",
        "application/vnd.apple.mpegurl",
    ] {
        let prefix = format!("data:{manifest_type}");
        if let Some(rest) = lower.strip_prefix(&prefix) {
            if rest.starts_with(',') || rest.starts_with(";charset=utf-8,") {
                return Some(manifest_type);
            }
        }
    }
    None
}

/// HLS players infer the segment format from the file extension, so a
/// registered resource keeps its URL's extension when variables are in
/// play.
pub fn hls_extension(url: &str, has_hls_variables: bool) -> String {
    if !has_hls_variables || url.to_lowercase().starts_with("data:") {
        return String::new();
    }
    let Some(parsed) = parse_url(url, None) else {
        return String::new();
    };
    let pathname = &parsed.pathname;
    let Some(dot) = pathname.rfind('.') else {
        return String::new();
    };
    let extension = &pathname[dot..];
    let body = &extension[1..];
    if (1..=8).contains(&body.len()) && body.bytes().all(|b| b.is_ascii_alphanumeric()) {
        extension.to_string()
    } else {
        String::new()
    }
}

/// One registered candidate: the URL fetched and the suffix the
/// receiver asks for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Candidate {
    pub url: String,
    pub suffix: String,
}

/// Plans the candidates of a registration: inline manifests and
/// subtitles are size-checked, templates split at their directory so
/// the receiver's relative requests stay under it, and other resources
/// are served as `media` plus any HLS extension.
pub fn plan_candidates(
    values: &[&str],
    content_type: Option<&str>,
    has_hls_variables: bool,
    has_dash_context: bool,
) -> Result<Vec<Candidate>, &'static str> {
    values
        .iter()
        .map(|value| {
            let inline = value.to_lowercase().starts_with("data:");
            if inline {
                let inline_type = inline_cast_manifest_type(value);
                let supported = (inline_type.is_some()
                    && (content_type.is_none() || content_type == inline_type))
                    || (content_type == Some("text/vtt")
                        && value
                            .to_lowercase()
                            .starts_with("data:text/vtt;charset=utf-8,"));
                let limit = if content_type == Some("text/vtt") {
                    MAX_CAST_SUBTITLE_BYTES
                } else {
                    MAX_MANIFEST_SIZE
                };
                if !supported || value.encode_utf16().count() > limit * 3 + 64 {
                    return Err("Unsupported Cast data URL");
                }
            } else {
                http_url(value, None)?;
            }
            let template =
                !has_hls_variables && !has_dash_context && !inline && value.contains('$');
            if template {
                let url = http_url(value, None)?;
                let first_placeholder = url.pathname.find('$');
                let search_from = first_placeholder.unwrap_or(url.pathname.len());
                let directory_end = url.pathname[..=search_from.min(url.pathname.len() - 1)]
                    .rfind('/')
                    .map_or(0, |at| at + 1);
                let directory = http_url(&url.pathname[..directory_end], Some(&url))?;
                Ok(Candidate {
                    url: directory.href(),
                    suffix: format!("{}{}", &url.pathname[directory_end..], url.search),
                })
            } else {
                Ok(Candidate {
                    url: value.to_string(),
                    suffix: if value.ends_with('/') {
                        String::new()
                    } else {
                        format!("media{}", hls_extension(value, has_hls_variables))
                    },
                })
            }
        })
        .collect()
}

#[derive(Clone, Debug, PartialEq)]
pub struct Resource {
    pub id: usize,
    pub key: String,
    pub urls: Vec<String>,
    pub content_type: Option<String>,
    pub suffix: String,
    pub references: Vec<usize>,
    pub grace_ms: f64,
    pub active: usize,
    pub persistent: bool,
    pub expires_at: Option<f64>,
    pub hls_timing_known: bool,
}

/// The session's registered resources. Variable contexts are part of a
/// resource's identity, passed as opaque keys, so retiring a resource
/// also releases its import context.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ResourceRegistry {
    resources: Vec<Resource>,
    resource_ids: Vec<(String, usize)>,
    next_resource_id: usize,
    current_dash_manifest: Option<usize>,
    pub origin: String,
}

impl ResourceRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn resource(&self, id: usize) -> Option<&Resource> {
        self.resources.iter().find(|resource| resource.id == id)
    }

    fn resource_mut(&mut self, id: usize) -> Option<&mut Resource> {
        self.resources.iter_mut().find(|resource| resource.id == id)
    }

    pub fn len(&self) -> usize {
        self.resources.len()
    }

    pub fn is_empty(&self) -> bool {
        self.resources.is_empty()
    }

    /// Registers a resource and returns the URL the receiver fetches.
    /// With a reference set, the id joins it; without one, the resource
    /// is a session root and persists.
    pub fn register(
        &mut self,
        token: &str,
        values: &[&str],
        content_type: Option<&str>,
        hls_variables_key: Option<&str>,
        dash_context_key: Option<&str>,
        references: Option<&mut Vec<usize>>,
    ) -> Result<String, &'static str> {
        let candidates = plan_candidates(
            values,
            content_type,
            hls_variables_key.is_some(),
            dash_context_key.is_some(),
        )?;
        let key =
            format!("{candidates:?}|{content_type:?}|{hls_variables_key:?}|{dash_context_key:?}");
        let id = match self
            .resource_ids
            .iter()
            .find(|(existing, _)| *existing == key)
            .map(|(_, id)| *id)
        {
            Some(id) => id,
            None => {
                if self.resources.len() >= MAX_RESOURCES {
                    return Err("Too many Cast resources");
                }
                let id = self.next_resource_id;
                self.next_resource_id += 1;
                self.resource_ids.push((key.clone(), id));
                self.resources.push(Resource {
                    id,
                    key,
                    urls: candidates
                        .iter()
                        .map(|candidate| candidate.url.clone())
                        .collect(),
                    content_type: content_type.map(str::to_string),
                    suffix: candidates[0].suffix.clone(),
                    references: Vec::new(),
                    grace_ms: MIN_RESOURCE_GRACE_MS,
                    active: 0,
                    persistent: false,
                    expires_at: None,
                    hls_timing_known: false,
                });
                id
            }
        };
        match references {
            Some(references) => {
                if !references.contains(&id) {
                    references.push(id);
                }
            }
            None => {
                if let Some(resource) = self.resource_mut(id) {
                    resource.persistent = true;
                }
            }
        }
        Ok(format!(
            "{}/{token}/{id}/{}",
            self.origin, candidates[0].suffix
        ))
    }

    /// Follows session roots and active requests; rendition-report
    /// cycles also become unreachable when their parent playlist drops
    /// them. Unreachable resources expire after their grace period.
    pub fn collect_expired_resources(&mut self, now_ms: f64) {
        let mut reachable: Vec<usize> = Vec::new();
        let mut pending: Vec<usize> = self
            .resources
            .iter()
            .filter(|resource| {
                resource.persistent
                    || resource.active > 0
                    || Some(resource.id) == self.current_dash_manifest
            })
            .map(|resource| resource.id)
            .collect();
        while let Some(id) = pending.pop() {
            if reachable.contains(&id) {
                continue;
            }
            reachable.push(id);
            if let Some(resource) = self.resource(id) {
                for reference in &resource.references {
                    if !reachable.contains(reference) {
                        pending.push(*reference);
                    }
                }
            }
        }
        let mut expired: Vec<usize> = Vec::new();
        for resource in &mut self.resources {
            if reachable.contains(&resource.id) {
                resource.expires_at = None;
            } else {
                let expires_at = *resource
                    .expires_at
                    .get_or_insert(now_ms + resource.grace_ms);
                if expires_at <= now_ms {
                    expired.push(resource.id);
                }
            }
        }
        self.resources
            .retain(|resource| !expired.contains(&resource.id));
        self.resource_ids.retain(|(_, id)| !expired.contains(id));
    }

    /// Applies a served manifest's grace: the playlist and the
    /// resources it references live at least that long, a full DASH
    /// manifest replaces the previous one as current (clearing its
    /// references), and the manifest's references become the new set.
    pub fn apply_manifest_grace(
        &mut self,
        id: usize,
        dash: bool,
        has_dash_context: bool,
        grace_ms: f64,
        references: Vec<usize>,
    ) {
        if !dash {
            if let Some(resource) = self.resource_mut(id) {
                resource.grace_ms = resource.grace_ms.max(grace_ms);
                resource.hls_timing_known = true;
            }
        }
        for reference in &references {
            if let Some(child) = self.resource_mut(*reference) {
                child.grace_ms = child.grace_ms.max(grace_ms);
            }
        }
        if dash && !has_dash_context {
            if let Some(current) = self.current_dash_manifest {
                if current != id {
                    if let Some(previous) = self.resource_mut(current) {
                        previous.references.clear();
                    }
                }
            }
            self.current_dash_manifest = Some(id);
        }
        if let Some(resource) = self.resource_mut(id) {
            resource.references = references;
        }
    }

    pub fn current_dash_manifest(&self) -> Option<usize> {
        self.current_dash_manifest
    }
}

/// The peers allowed to fetch: a receiver on this computer can fetch
/// from any local address, for example its LAN address after we dialed
/// Docker's.
pub fn choose_peers(local_addresses: &[String], device_address: &str) -> Vec<String> {
    if local_addresses
        .iter()
        .any(|address| address == device_address)
    {
        local_addresses.to_vec()
    } else {
        vec![device_address.to_string()]
    }
}

/// What a request to the media server gets.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RequestGate {
    NotFound,
    Options,
    Serve { id: usize, path: String },
}

/// The request gate: only the receiver peer, only a registered
/// resource path under the session token, only GET, HEAD and OPTIONS.
pub fn request_gate(
    peers: &[String],
    remote_address: Option<&str>,
    token: &str,
    url: Option<&str>,
    method: &str,
) -> RequestGate {
    let remote = remote_address.map(|address| address.strip_prefix("::ffff:").unwrap_or(address));
    let matched = url.and_then(|url| parse_resource_path(token, url));
    if !remote.is_some_and(|remote| peers.iter().any(|peer| peer == remote))
        || matched.is_none()
        || !["GET", "HEAD", "OPTIONS"].contains(&method)
    {
        return RequestGate::NotFound;
    }
    if method == "OPTIONS" {
        return RequestGate::Options;
    }
    let (id, path) = matched.unwrap();
    RequestGate::Serve { id, path }
}

fn parse_resource_path(token: &str, url: &str) -> Option<(usize, String)> {
    let rest = url
        .strip_prefix('/')?
        .strip_prefix(token)?
        .strip_prefix('/')?;
    let (id, path) = rest.split_once('/')?;
    if id.is_empty() || !id.bytes().all(|b| b.is_ascii_digit()) || path.contains('\n') {
        return None;
    }
    Some((id.parse().ok()?, path.to_string()))
}

/// Whether a resource is an HLS playlist, by type or by `.m3u8` path.
pub fn is_hls(content_type: Option<&str>, pathname: &str) -> bool {
    matches!(
        content_type,
        Some("application/x-mpegurl" | "application/vnd.apple.mpegurl")
    ) || (content_type.is_none() && pathname.to_lowercase().ends_with(".m3u8"))
}

/// Splits a receiver path into the resource path and an HLS reload
/// query, when there is one.
pub fn split_reload_query(path: &str, hls: bool) -> (String, Option<String>) {
    match path.find('?') {
        Some(at) if hls => (path[..at].to_string(), Some(path[at + 1..].to_string())),
        _ => (path.to_string(), None),
    }
}

/// A relative request under a directory resource must stay on the same
/// origin, under the directory, and without encoded separators.
pub fn validate_directory_path(base: &HttpUrl, next: &HttpUrl) -> Result<(), &'static str> {
    let lower = next.pathname.to_lowercase();
    if next.origin() != base.origin()
        || !next.pathname.starts_with(&base.pathname)
        || ["%2e", "%2f", "%5c", "%25"]
            .iter()
            .any(|encoded| lower.contains(encoded))
    {
        Err("Invalid Cast resource path")
    } else {
        Ok(())
    }
}

/// Whether this is an HLS blocking reload, whose wait only the
/// receiver can cancel before the first playlist.
pub fn is_blocking_reload(hls: bool, search: &str) -> bool {
    if !hls {
        return false;
    }
    let pairs = form_pairs(search.strip_prefix('?').unwrap_or(search));
    let get = |name: &str| {
        pairs
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    };
    get("_HLS_msn").is_some_and(|msn| is_digits(msn, 20))
        && get("_HLS_part").is_none_or(|part| is_digits(part, 20))
}

/// The body deadline for a blocking reload once its timing is known:
/// the grace period plus the usual timeout, capped like a timer.
pub fn blocking_reload_timeout_ms(grace_ms: f64) -> f64 {
    (grace_ms + UPSTREAM_TIMEOUT_MS).min(2_147_483_647.0)
}

/// Whether an upstream answer is a redirect to follow, done, or too
/// many redirects.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RedirectDecision {
    Follow,
    Done,
    TooMany,
}

pub fn redirect_decision(status: u16, has_location: bool, redirects: usize) -> RedirectDecision {
    if ![301, 302, 303, 307, 308].contains(&status) || !has_location {
        RedirectDecision::Done
    } else if redirects >= MAX_REDIRECTS {
        RedirectDecision::TooMany
    } else {
        RedirectDecision::Follow
    }
}

/// The content type an upstream answer is served as: its own, unless
/// the path names a DASH or HLS manifest.
pub fn resolved_content_type(
    resource_content_type: Option<&str>,
    upstream_content_type: Option<&str>,
    pathname: &str,
) -> Option<String> {
    let mut content_type = resource_content_type.map(str::to_string).or_else(|| {
        upstream_content_type
            .map(|value| value.split(';').next().unwrap_or("").trim().to_lowercase())
    });
    if pathname.ends_with(".mpd") {
        content_type = Some("application/dash+xml".to_string());
    }
    if pathname.to_lowercase().ends_with(".m3u8") {
        content_type = Some("application/x-mpegurl".to_string());
    }
    content_type
}

pub fn is_manifest(content_type: Option<&str>) -> bool {
    matches!(
        content_type,
        Some("application/dash+xml" | "application/x-mpegurl" | "application/vnd.apple.mpegurl")
    )
}

/// The upstream headers a fetch sends: identity encoding always, and
/// the receiver's range when it asked for one. Other headers are the
/// caller's scoped credentials, passed through.
pub fn upstream_headers(
    headers: &[(String, String)],
    range: Option<&str>,
) -> Vec<(String, String)> {
    let mut headers: Vec<(String, String)> = headers
        .iter()
        .filter(|(name, _)| {
            !name.eq_ignore_ascii_case("accept-encoding")
                && (range.is_none() || !name.eq_ignore_ascii_case("range"))
        })
        .cloned()
        .collect();
    headers.push(("Accept-Encoding".to_string(), "identity".to_string()));
    if let Some(range) = range {
        headers.push(("Range".to_string(), range.to_string()));
    }
    headers
}

/// Which upstream response headers pass through to the receiver: an
/// encoded or manifest body is rewritten or decoded, so its length
/// and range headers would lie.
pub fn forwarded_headers(
    encoded: bool,
    manifest: bool,
    upstream: &[(String, String)],
) -> Vec<(String, String)> {
    if encoded || manifest {
        return Vec::new();
    }
    ["content-length", "content-range", "accept-ranges"]
        .iter()
        .filter_map(|name| {
            upstream
                .iter()
                .find(|(key, _)| key.eq_ignore_ascii_case(name))
                .map(|(_, value)| (name.to_string(), value.clone()))
        })
        .collect()
}

/// Whether a response body is encoded, for header forwarding.
pub fn is_encoded(content_encoding: Option<&str>) -> bool {
    content_encoding.is_some_and(|value| !value.is_empty() && value != "identity")
}

/// Serves an inline `data:` resource: the path must be `media`, the
/// payload decodes within its size limit, and its type falls back to
/// the inline manifest type.
pub fn inline_resource_data(
    url: &str,
    path: &str,
    content_type: Option<&str>,
) -> Result<(String, Option<String>), &'static str> {
    if path != "media" {
        return Err("Invalid Cast resource path");
    }
    let payload = url
        .split_once(',')
        .map(|(_, payload)| payload)
        .unwrap_or("");
    let data = decode_uri_component(payload).ok_or("Invalid Cast resource path")?;
    let limit = if content_type == Some("text/vtt") {
        MAX_CAST_SUBTITLE_BYTES
    } else {
        MAX_MANIFEST_SIZE
    };
    if data.len() > limit {
        return Err("Cast data is too large");
    }
    let content_type = content_type
        .map(str::to_string)
        .or_else(|| inline_cast_manifest_type(url).map(str::to_string));
    Ok((data, content_type))
}

fn decode_uri_component(value: &str) -> Option<String> {
    let mut bytes = Vec::with_capacity(value.len());
    let mut chars = value.bytes();
    while let Some(byte) = chars.next() {
        if byte == b'%' {
            let hex: Vec<u8> = chars.by_ref().take(2).collect();
            if hex.len() != 2 {
                return None;
            }
            bytes.push(u8::from_str_radix(std::str::from_utf8(&hex).ok()?, 16).ok()?);
        } else {
            bytes.push(byte);
        }
    }
    String::from_utf8(bytes).ok()
}

/// Listening needs an IPv4 interface; the origin is then
/// `http://<address>:<port>`.
pub fn listen_origin(
    local_address: &str,
    port: u16,
) -> Result<String, (&'static str, &'static str)> {
    if ip_family(local_address) != 4 {
        return Err((
            "Cast requires an IPv4 network interface",
            "CAST_IPV4_REQUIRED",
        ));
    }
    Ok(format!("http://{local_address}:{port}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn endpoint(address: &str, non_public: bool) -> ResolvedAddress {
        ResolvedAddress {
            address: address.to_string(),
            non_public,
        }
    }

    #[test]
    fn destination_resolution_rejects_non_public_without_authorization() {
        let url = http_url("https://example.com/video", None).unwrap();
        let public = [endpoint("93.184.216.34", false)];
        assert_eq!(
            resolve_cast_media_addresses(&url, Some(&public), false, None).unwrap()[0].family,
            4
        );
        let private = [endpoint("192.168.1.2", true)];
        assert!(resolve_cast_media_addresses(&url, Some(&private), false, None).is_none());
        assert!(resolve_cast_media_addresses(&url, Some(&private), false, Some(true)).is_some());
        assert!(resolve_cast_media_addresses(&url, Some(&[]), false, None).is_none());
        let invalid = [endpoint("not-an-ip", false)];
        assert!(resolve_cast_media_addresses(&url, Some(&invalid), false, None).is_none());

        let ip_url = http_url("http://[::1]:8080/video", None).unwrap();
        assert_eq!(ip_url.hostname, "[::1]");
        assert!(resolve_cast_media_addresses(&ip_url, None, true, None).is_none());
        let resolved = resolve_cast_media_addresses(&ip_url, None, true, Some(true)).unwrap();
        assert_eq!(resolved[0].address, "::1");
        assert_eq!(resolved[0].family, 6);

        let credentialed = parse_url("https://user:pass@example.com/", None).unwrap();
        assert!(resolve_cast_media_addresses(&credentialed, Some(&public), false, None).is_none());
        assert!(http_url("ftp://example.com/", None).is_err());
    }

    #[test]
    fn fetch_validation_fails_closed() {
        let url = http_url("https://example.com/video", None).unwrap();
        let addresses = [Endpoint {
            address: "93.184.216.34".to_string(),
            family: 4,
        }];
        assert!(validate_cast_fetch("DIRECT", &url, Some(&addresses)).is_ok());
        assert_eq!(
            validate_cast_fetch("PROXY proxy.example:8080", &url, Some(&addresses)),
            Err("Cast media requires a direct route for validated DNS")
        );
        assert_eq!(
            validate_cast_fetch("DIRECT", &url, None),
            Err("Missing validated Cast destination")
        );
        let wrong_family = [Endpoint {
            address: "93.184.216.34".to_string(),
            family: 6,
        }];
        assert!(validate_cast_fetch("DIRECT", &url, Some(&wrong_family)).is_err());

        let ip_url = http_url("http://192.168.1.2/video", None).unwrap();
        assert!(validate_cast_fetch("DIRECT", &ip_url, Some(&addresses)).is_err());

        assert_eq!(
            lookup_cast_destination(&addresses, Some(6), false),
            Err("No validated Cast destination for this address family")
        );
        assert_eq!(
            lookup_cast_destination(&addresses, None, true),
            Ok(Lookup::All(addresses.to_vec()))
        );
    }

    #[test]
    fn response_bodies_drop_and_decode() {
        assert_eq!(
            response_body_decision("HEAD", 200, false, None),
            Ok(BodyDecision::NoBody)
        );
        assert_eq!(
            response_body_decision("GET", 304, false, None),
            Ok(BodyDecision::NoBody)
        );
        assert_eq!(
            response_body_decision("GET", 302, true, Some("gzip")),
            Ok(BodyDecision::NoBody)
        );
        assert_eq!(
            response_body_decision("GET", 200, false, Some("identity")),
            Ok(BodyDecision::Stream(vec![]))
        );
        assert_eq!(
            response_body_decision("GET", 200, false, Some("gzip, br")),
            Ok(BodyDecision::Stream(vec![Decoder::Brotli, Decoder::Gzip]))
        );
        assert_eq!(
            response_body_decision("GET", 200, false, Some("zstd")),
            Err("Unsupported Cast content encoding")
        );
    }

    #[test]
    fn hls_reload_queries_are_strict_and_preserve_signed_parameters() {
        let url = http_url(
            "https://example.com/live.m3u8?sig=a%2Fb&_HLS_msn=1&x=1&x=2",
            None,
        )
        .unwrap();
        assert_eq!(
            apply_hls_reload_query(&url, "_HLS_msn=42&_HLS_part=3").unwrap(),
            "?sig=a%2Fb&x=1&x=2&_HLS_msn=42&_HLS_part=3"
        );
        assert_eq!(
            apply_hls_reload_query(&url, "_HLS_skip=YES").unwrap(),
            "?sig=a%2Fb&_HLS_msn=1&x=1&x=2&_HLS_skip=YES"
        );
        assert!(apply_hls_reload_query(&url, "_HLS_skip=no").is_err());
        assert!(apply_hls_reload_query(&url, "_HLS_msn=1&_HLS_msn=2").is_err());
        assert!(apply_hls_reload_query(&url, "other=1").is_err());
        let bare = http_url("https://example.com/live.m3u8", None).unwrap();
        assert!(apply_hls_reload_query(&bare, "_HLS_part=1").is_err());
        assert_eq!(apply_hls_reload_query(&bare, "").unwrap(), "");
        assert!(is_blocking_reload(true, "?_HLS_msn=42&_HLS_part=3"));
        assert!(!is_blocking_reload(true, "?_HLS_msn=42&_HLS_part=x"));
        assert!(!is_blocking_reload(false, "?_HLS_msn=42"));
    }

    #[test]
    fn candidates_split_templates_and_check_inline_data() {
        let candidates = plan_candidates(
            &["https://example.com/live/seg-$Number$.ts?sig=1"],
            None,
            false,
            false,
        )
        .unwrap();
        assert_eq!(candidates[0].url, "https://example.com/live/");
        assert_eq!(candidates[0].suffix, "seg-$Number$.ts?sig=1");

        let candidates =
            plan_candidates(&["https://example.com/video.mp4"], None, false, false).unwrap();
        assert_eq!(candidates[0].suffix, "media");
        let candidates = plan_candidates(
            &["https://example.com/seg.ts"],
            Some("application/x-mpegurl"),
            true,
            false,
        )
        .unwrap();
        assert_eq!(candidates[0].suffix, "media.ts");
        let candidates =
            plan_candidates(&["https://example.com/dir/"], None, false, false).unwrap();
        assert_eq!(candidates[0].suffix, "");

        let inline = "data:application/vnd.apple.mpegurl;charset=UTF-8,%23EXTM3U";
        assert_eq!(
            inline_cast_manifest_type(inline),
            Some("application/vnd.apple.mpegurl")
        );
        assert!(plan_candidates(&[inline], None, false, false).is_ok());
        assert!(plan_candidates(&[inline], Some("text/vtt"), false, false).is_err());
        let subtitles = "data:text/vtt;charset=utf-8,WEBVTT";
        assert!(plan_candidates(&[subtitles], Some("text/vtt"), false, false).is_ok());
        assert!(plan_candidates(&["data:text/html,hi"], None, false, false).is_err());
        assert!(plan_candidates(&["ftp://example.com/x"], None, false, false).is_err());
    }

    #[test]
    fn registry_deduplicates_and_expires_unreachable_resources() {
        let mut registry = ResourceRegistry::new();
        registry.origin = "http://192.168.1.5:1234".to_string();
        let manifest = registry
            .register(
                "token",
                &["https://example.com/live.m3u8"],
                None,
                None,
                None,
                None,
            )
            .unwrap();
        assert_eq!(manifest, "http://192.168.1.5:1234/token/0/media");
        let mut references = Vec::new();
        let segment = registry
            .register(
                "token",
                &["https://example.com/seg1.ts"],
                None,
                None,
                None,
                Some(&mut references),
            )
            .unwrap();
        assert_eq!(segment, "http://192.168.1.5:1234/token/1/media");
        assert_eq!(references, [1]);
        // The same registration deduplicates.
        let again = registry
            .register(
                "token",
                &["https://example.com/live.m3u8"],
                None,
                None,
                None,
                None,
            )
            .unwrap();
        assert_eq!(again, manifest);
        assert_eq!(registry.len(), 2);

        registry.apply_manifest_grace(0, false, false, 60_000.0, references);
        registry.collect_expired_resources(1_000.0);
        assert_eq!(registry.len(), 2);
        // Dropping the reference lets the segment expire after its grace.
        registry.apply_manifest_grace(0, false, false, 60_000.0, Vec::new());
        registry.collect_expired_resources(2_000.0);
        assert_eq!(registry.len(), 2);
        registry.collect_expired_resources(2_000.0 + MIN_RESOURCE_GRACE_MS);
        assert_eq!(registry.len(), 1);
        assert!(registry.resource(0).is_some());
    }

    #[test]
    fn request_gate_only_lets_the_receiver_in() {
        let peers = choose_peers(
            &["192.168.1.5".to_string(), "10.0.0.5".to_string()],
            "192.168.1.5",
        );
        assert_eq!(peers.len(), 2);
        assert_eq!(choose_peers(&peers, "172.16.0.9"), ["172.16.0.9"]);
        assert_eq!(
            request_gate(
                &peers,
                Some("::ffff:192.168.1.5"),
                "tok",
                Some("/tok/3/media"),
                "GET"
            ),
            RequestGate::Serve {
                id: 3,
                path: "media".to_string()
            }
        );
        assert_eq!(
            request_gate(
                &peers,
                Some("192.168.1.5"),
                "tok",
                Some("/tok/3/media"),
                "OPTIONS"
            ),
            RequestGate::Options
        );
        assert_eq!(
            request_gate(
                &peers,
                Some("192.168.1.9"),
                "tok",
                Some("/tok/3/media"),
                "GET"
            ),
            RequestGate::NotFound
        );
        assert_eq!(
            request_gate(
                &peers,
                Some("192.168.1.5"),
                "tok",
                Some("/other/3/media"),
                "GET"
            ),
            RequestGate::NotFound
        );
        assert_eq!(
            request_gate(
                &peers,
                Some("192.168.1.5"),
                "tok",
                Some("/tok/3/media"),
                "POST"
            ),
            RequestGate::NotFound
        );
    }

    #[test]
    fn serving_decisions() {
        assert!(is_hls(None, "/live.M3U8"));
        assert!(is_hls(Some("application/x-mpegurl"), "/live"));
        assert!(!is_hls(Some("video/mp4"), "/live.m3u8"));
        assert_eq!(
            split_reload_query("media?_HLS_msn=1", true),
            ("media".to_string(), Some("_HLS_msn=1".to_string()))
        );
        assert_eq!(
            split_reload_query("media?x=1", false),
            ("media?x=1".to_string(), None)
        );

        let base = http_url("https://example.com/live/", None).unwrap();
        let inside = http_url("seg1.ts", Some(&base)).unwrap();
        assert!(validate_directory_path(&base, &inside).is_ok());
        let outside = http_url("../secret", Some(&base)).unwrap();
        assert!(validate_directory_path(&base, &outside).is_err());
        let encoded = http_url("%2e%2e/secret", Some(&base)).unwrap();
        assert!(validate_directory_path(&base, &encoded).is_err());

        assert_eq!(redirect_decision(302, true, 0), RedirectDecision::Follow);
        assert_eq!(redirect_decision(302, true, 5), RedirectDecision::TooMany);
        assert_eq!(redirect_decision(200, true, 0), RedirectDecision::Done);
        assert_eq!(redirect_decision(302, false, 0), RedirectDecision::Done);

        assert_eq!(
            resolved_content_type(None, Some("Video/MP4; codecs=x"), "/v.mp4").as_deref(),
            Some("video/mp4")
        );
        assert_eq!(
            resolved_content_type(Some("text/plain"), None, "/manifest.mpd").as_deref(),
            Some("application/dash+xml")
        );
        assert!(is_manifest(Some("application/x-mpegurl")));
        assert!(!is_manifest(Some("video/mp4")));

        let headers = upstream_headers(
            &[("Authorization".to_string(), "Bearer x".to_string())],
            Some("bytes=0-99"),
        );
        assert!(headers.contains(&("Accept-Encoding".to_string(), "identity".to_string())));
        assert!(headers.contains(&("Range".to_string(), "bytes=0-99".to_string())));

        let upstream = vec![
            ("Content-Length".to_string(), "10".to_string()),
            ("Accept-Ranges".to_string(), "bytes".to_string()),
        ];
        assert_eq!(forwarded_headers(false, false, &upstream).len(), 2);
        assert!(forwarded_headers(true, false, &upstream).is_empty());
        assert!(forwarded_headers(false, true, &upstream).is_empty());
        assert!(is_encoded(Some("gzip")));
        assert!(!is_encoded(Some("identity")));

        let (data, content_type) =
            inline_resource_data("data:application/x-mpegurl,%23EXTM3U", "media", None).unwrap();
        assert_eq!(data, "#EXTM3U");
        assert_eq!(content_type.as_deref(), Some("application/x-mpegurl"));
        assert!(inline_resource_data("data:,x", "other", None).is_err());

        assert_eq!(
            listen_origin("192.168.1.5", 1234).unwrap(),
            "http://192.168.1.5:1234"
        );
        assert_eq!(
            listen_origin("::1", 1234),
            Err((
                "Cast requires an IPv4 network interface",
                "CAST_IPV4_REQUIRED"
            ))
        );
    }
}

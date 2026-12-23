//! Bilibili API proxy for the shell, the counterpart of the
//! Electron main process handling in `src/main/index.js` plus
//! `src/bilibiliApiOrigin.js` for the requests `src/platforms/
//! bilibili.js` makes.
//!
//! The renderer hands over one absolute URL; only the three API
//! hosts the platform code uses (`app`, `api`, `api.live`) over
//! https are fetched, as a plain GET with no cookies, no referrer
//! and no origin, like `platformFetch` (`credentials: 'omit'`,
//! `referrerPolicy: 'no-referrer'`) and the main-process header
//! hook that strips `Origin` for exactly these hosts. Bilibili
//! rejects a foreign origin, so none is sent rather than removed.
//! The 15 second budget is `PLATFORM_REQUEST_TIMEOUT_MS`.
//!
//! Every hop, the first URL and each redirect target alike, is
//! revalidated against the allowlist, resolved once, refused when
//! any answer is a non-public address, and connected pinned to
//! the validated addresses, so a redirect or a DNS answer that
//! changes between check and connect cannot aim the shell at a
//! private address or another host. Error text never echoes the
//! URL: app-API queries carry the request signature.

use std::io::Read;
use std::net::{IpAddr, SocketAddr, ToSocketAddrs};
use std::time::{Duration, Instant};

/// The only hosts a Bilibili proxy request may reach: the bases in
/// `src/platforms/bilibili.js`, the same set `bilibiliApiOrigin.js`
/// strips the origin for. Exact hosts, never suffixes, so
/// `api.bilibili.com.evil.example` and `evilapi.bilibili.com` fail.
const BILIBILI_API_HOSTS: [&str; 3] = [
    "api.bilibili.com",
    "api.live.bilibili.com",
    "app.bilibili.com",
];

/// `PLATFORM_REQUEST_TIMEOUT_MS` from `src/platforms/request.js`,
/// end to end across redirects and the body read.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(15);

/// Redirect hops followed before giving up, each revalidated.
/// The platform APIs answer directly; this only covers a host
/// moving within the allowlist.
const MAX_REDIRECTS: usize = 5;

/// Response body cap. A season listing carries every video of a
/// collection at once, so this matches the Innertube proxy cap in
/// `lib.rs` rather than a small JSON budget.
const MAX_RESPONSE_BYTES: usize = 8 * 1024 * 1024;

/// URL length cap; signed app-API queries are a few hundred bytes.
const MAX_URL_LEN: usize = 8192;

/// A validated Bilibili API URL: allowlisted host, path plus query.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BilibiliUrl {
    pub host: &'static str,
    /// Path plus optional `?query`, always starting with `/`.
    pub path_query: String,
}

impl BilibiliUrl {
    fn render(&self) -> String {
        format!("https://{}{}", self.host, self.path_query)
    }
}

/// Validates one proxy URL: https, exactly an allowlisted host,
/// and no userinfo, explicit port, fragment, backslash, whitespace
/// or control characters. The host match is case-insensitive, as
/// `URL` normalizes it; a trailing dot is a different host here
/// and fails, like the origin strip's exact set lookup.
pub fn validate_bilibili_url(url: &str) -> Result<BilibiliUrl, String> {
    if url.len() > MAX_URL_LEN
        || url.contains(['#', '\\'])
        || url.chars().any(|c| c.is_control() || c.is_whitespace())
    {
        return Err("invalid Bilibili URL".to_string());
    }
    if !url
        .get(..8)
        .is_some_and(|s| s.eq_ignore_ascii_case("https://"))
    {
        return Err("Bilibili URL must be https".to_string());
    }
    let rest = &url[8..];
    let (authority, path_query) = match rest.find('/') {
        Some(index) => (&rest[..index], rest[index..].to_string()),
        None => match rest.find('?') {
            Some(index) => (&rest[..index], format!("/{}", &rest[index..])),
            None => (rest, "/".to_string()),
        },
    };
    // Any `@` is userinfo and any `:` an explicit port (or an IP
    // literal): neither appears in a platform-built URL.
    if authority.contains(['@', ':']) {
        return Err("Bilibili URL authority is not allowed".to_string());
    }
    let host = BILIBILI_API_HOSTS
        .iter()
        .find(|host| authority.eq_ignore_ascii_case(host))
        .ok_or_else(|| "Bilibili host is not allowed".to_string())?;
    Ok(BilibiliUrl { host, path_query })
}

/// The headers sent upstream. No `Origin` (the APIs reject a
/// foreign one; the Electron shell strips it), no `Referer`
/// (`referrerPolicy: 'no-referrer'`), no `Cookie`
/// (`credentials: 'omit'`). The user agent is the shell's plain
/// name, like `native_media`'s HTTPS client; identity encoding
/// keeps the body readable without a gzip decoder and the length
/// exact for the cap.
pub fn request_headers() -> [(&'static str, &'static str); 3] {
    [
        ("User-Agent", "OpenTubeX"),
        ("Accept", "application/json"),
        ("Accept-Encoding", "identity"),
    ]
}

/// Resolves a redirect `Location` against the current URL and
/// validates the result like a first-hop URL, so a redirect can
/// only stay inside the allowlist. Absolute, scheme-relative,
/// absolute-path and relative references are handled; a fragment
/// is dropped, never sent.
pub fn redirect_target(current: &BilibiliUrl, location: &str) -> Result<BilibiliUrl, String> {
    let location = location.trim().split('#').next().unwrap_or_default();
    if location.is_empty() {
        return Err("redirect without a location".to_string());
    }
    if location.contains("://") {
        return validate_bilibili_url(location);
    }
    if let Some(rest) = location.strip_prefix("//") {
        return validate_bilibili_url(&format!("https://{rest}"));
    }
    let base_path = current.path_query.split('?').next().unwrap_or("/");
    // A query-only reference keeps the current path, as `URL` resolves it.
    if location.starts_with('?') {
        return validate_bilibili_url(&format!("https://{}{base_path}{location}", current.host));
    }
    let path_query = if location.starts_with('/') {
        location.to_string()
    } else {
        let dir = &base_path[..base_path.rfind('/').map(|i| i + 1).unwrap_or(1)];
        format!("{dir}{location}")
    };
    let (path, query) = match path_query.split_once('?') {
        Some((path, query)) => (path, Some(query)),
        None => (path_query.as_str(), None),
    };
    let mut target = format!("https://{}{}", current.host, normalize_path(path));
    if let Some(query) = query {
        target.push('?');
        target.push_str(query);
    }
    validate_bilibili_url(&target)
}

/// Resolves `.` and `..` segments (including their `%2e` spellings,
/// which `URL` also treats as dot segments) in an absolute path, so
/// a relative redirect lands where a browser would send it instead
/// of handing the dots to the server. `..` at the root stays there.
fn normalize_path(path: &str) -> String {
    let mut segments: Vec<&str> = Vec::new();
    for segment in path.split('/').skip(1) {
        match segment.to_ascii_lowercase().as_str() {
            "." | "%2e" => {}
            ".." | ".%2e" | "%2e." | "%2e%2e" => {
                segments.pop();
            }
            _ => segments.push(segment),
        }
    }
    let mut normalized = format!("/{}", segments.join("/"));
    // A trailing dot segment leaves a trailing slash, as `URL` does.
    let last = path
        .rsplit('/')
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    if matches!(
        last.as_str(),
        "." | "%2e" | ".." | ".%2e" | "%2e." | "%2e%2e"
    ) && !normalized.ends_with('/')
    {
        normalized.push('/');
    }
    normalized
}

/// Whether an address is not a public unicast address. Mirrors the
/// refusal set in `native_media` for the ranges a DNS answer for
/// these hosts could plausibly be rebound to.
pub fn is_non_public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            let o = v4.octets();
            v4.is_loopback()
                || v4.is_private()
                || v4.is_link_local()
                || v4.is_multicast()
                || v4.is_unspecified()
                || v4.is_broadcast()
                || v4.is_documentation()
                // 0.0.0.0/8 reaches loopback on Linux.
                || o[0] == 0
                // CGNAT 100.64.0.0/10, benchmarking 198.18.0.0/15,
                // reserved 240.0.0.0/4.
                || (o[0] == 100 && (64..128).contains(&o[1]))
                || (o[0] == 198 && (18..20).contains(&o[1]))
                || o[0] >= 240
        }
        IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                return is_non_public(IpAddr::V4(v4));
            }
            let s = v6.segments();
            // NAT64 well-known 64:ff9b::/96 and 6to4 2002::/16
            // embed the IPv4 that decides where the packet goes;
            // a public embedded address stays allowed (DNS64 on
            // IPv6-only networks), a private one is refused.
            let embedded = if s[..6] == [0x64, 0xff9b, 0, 0, 0, 0] {
                Some((s[6], s[7]))
            } else if s[0] == 0x2002 {
                Some((s[1], s[2]))
            } else {
                None
            };
            if let Some((hi, lo)) = embedded {
                let v4 =
                    std::net::Ipv4Addr::new((hi >> 8) as u8, hi as u8, (lo >> 8) as u8, lo as u8);
                return is_non_public(IpAddr::V4(v4));
            }
            v6.is_loopback()
                || v6.is_multicast()
                || v6.is_unspecified()
                // Unique-local fc00::/7, link-local fe80::/10,
                // site-local fec0::/10, documentation 2001:db8::/32,
                // local-use NAT64 64:ff9b:1::/48, Teredo 2001::/32,
                // IPv4-compatible ::/96.
                || (s[0] & 0xfe00) == 0xfc00
                || (s[0] & 0xffc0) == 0xfe80
                || (s[0] & 0xffc0) == 0xfec0
                || (s[0] == 0x2001 && s[1] == 0x0db8)
                || s[..3] == [0x64, 0xff9b, 1]
                || (s[0] == 0x2001 && s[1] == 0)
                || s[..6] == [0; 6]
        }
    }
}

/// Resolves an allowlisted host once, refusing when any answer is
/// non-public, so a mixed answer cannot smuggle a private address
/// past the check. At most 16 addresses are kept, the ureq
/// resolver's cap.
fn resolve_host(host: &str) -> Result<Vec<SocketAddr>, String> {
    let addresses: Vec<SocketAddr> = (host, 443)
        .to_socket_addrs()
        .map_err(|_| "cannot resolve Bilibili host".to_string())?
        .collect();
    if addresses.is_empty() || addresses.iter().any(|a| is_non_public(a.ip())) {
        return Err("Bilibili address is not allowed".to_string());
    }
    Ok(addresses.into_iter().take(16).collect())
}

/// A ureq resolver that only ever returns the addresses already
/// validated, so the TLS connect cannot be rebound to a different
/// address than the one checked. The URI host still drives SNI
/// and certificate verification. Same shape as `native_media`'s.
#[derive(Debug)]
struct PinnedResolver(Vec<SocketAddr>);

impl ureq::unversioned::resolver::Resolver for PinnedResolver {
    fn resolve(
        &self,
        _uri: &ureq::http::Uri,
        _config: &ureq::config::Config,
        _timeout: ureq::unversioned::transport::NextTimeout,
    ) -> Result<ureq::unversioned::resolver::ResolvedSocketAddrs, ureq::Error> {
        let mut result = self.empty();
        for address in self.0.iter().take(16) {
            result.push(*address);
        }
        if result.is_empty() {
            Err(ureq::Error::HostNotFound)
        } else {
            Ok(result)
        }
    }
}

/// Reads a body up to `cap` bytes; one byte more is an error, so
/// an over-cap body is refused instead of truncated into invalid
/// JSON the caller would misread as a platform answer.
pub fn read_capped(reader: impl Read, cap: usize) -> Result<Vec<u8>, String> {
    let mut body = Vec::new();
    reader
        .take(cap as u64 + 1)
        .read_to_end(&mut body)
        .map_err(|_| "cannot read Bilibili response".to_string())?;
    if body.len() > cap {
        return Err(format!("Bilibili response over {cap} bytes"));
    }
    Ok(body)
}

/// One proxied answer: the upstream status (412 risk control and
/// 404 included, which `bilibili.js` handles itself) and the body
/// text, capped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BilibiliResponse {
    pub status: u16,
    pub body: String,
}

/// The budget left at `now` of the end-to-end deadline, or `None`
/// once it has passed. Each hop gets only what is left, so a chain
/// of redirects cannot stretch the 15 seconds per hop.
fn remaining(deadline: Instant, now: Instant) -> Option<Duration> {
    deadline
        .checked_duration_since(now)
        .filter(|left| !left.is_zero())
}

/// Blocking GET of one allowlisted Bilibili API URL, following at
/// most [`MAX_REDIRECTS`] redirects that stay inside the
/// allowlist. Runs on the caller's thread; the Tauri command puts
/// it on `spawn_blocking`.
pub fn fetch_bilibili(url: &str) -> Result<BilibiliResponse, String> {
    let mut current = validate_bilibili_url(url)?;
    let deadline = Instant::now() + REQUEST_TIMEOUT;
    for _ in 0..=MAX_REDIRECTS {
        let addresses = resolve_host(current.host)?;
        // Resolution counts against the budget too; it is the one
        // step that cannot be interrupted once started.
        let budget = remaining(deadline, Instant::now())
            .ok_or_else(|| "Bilibili request timed out".to_string())?;
        let config = ureq::Agent::config_builder()
            // Redirects are followed by hand above, so each target
            // is revalidated and repinned; error statuses come
            // back as responses for the platform code to judge.
            .max_redirects(0)
            .http_status_as_error(false)
            .proxy(None)
            .timeout_global(Some(budget))
            .build();
        let agent = ureq::Agent::with_parts(
            config,
            ureq::unversioned::transport::DefaultConnector::default(),
            PinnedResolver(addresses),
        );
        let mut request = agent.get(current.render());
        for (name, value) in request_headers() {
            request = request.header(name, value);
        }
        let response = request.call().map_err(|error| match error {
            // BadUri echoes the URL, whose query carries the
            // app-API signature; never hand it back.
            ureq::Error::BadUri(_) => "invalid Bilibili URL".to_string(),
            ureq::Error::Timeout(_) => "Bilibili request timed out".to_string(),
            _ => "cannot fetch Bilibili".to_string(),
        })?;
        let status = response.status().as_u16();
        if matches!(status, 301 | 302 | 303 | 307 | 308) {
            let location = response
                .headers()
                .get("location")
                .and_then(|value| value.to_str().ok())
                .ok_or_else(|| format!("Bilibili redirect HTTP {status} without a location"))?;
            current = redirect_target(&current, location)?;
            continue;
        }
        if let Some(length) = response
            .headers()
            .get("content-length")
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.trim().parse::<usize>().ok())
        {
            if length > MAX_RESPONSE_BYTES {
                return Err(format!("Bilibili response over {MAX_RESPONSE_BYTES} bytes"));
            }
        }
        let (_, body) = response.into_parts();
        let bytes = read_capped(body.into_reader(), MAX_RESPONSE_BYTES)?;
        return Ok(BilibiliResponse {
            status,
            body: String::from_utf8_lossy(&bytes).into_owned(),
        });
    }
    Err(format!(
        "too many Bilibili redirects (more than {MAX_REDIRECTS})"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn accepts_the_three_api_hosts() {
        for url in [
            "https://app.bilibili.com/x/v2/search?keyword=test&sign=abc",
            "https://api.bilibili.com/x/web-interface/card?mid=1",
            "https://api.live.bilibili.com/room/v1/Room/get_status_info_by_uids?uids[]=1",
            "https://API.BILIBILI.COM/x/series/series?series_id=1",
            "HTTPS://api.bilibili.com/x/space/fav/season/list?season_id=1",
        ] {
            assert!(validate_bilibili_url(url).is_ok(), "{url}");
        }
        let parsed = validate_bilibili_url("https://api.bilibili.com?mid=1").unwrap();
        assert_eq!(parsed.path_query, "/?mid=1");
    }

    #[test]
    fn rejects_everything_outside_the_allowlist() {
        for url in [
            // Not https, or not the exact hosts.
            "http://api.bilibili.com/x",
            "https://www.bilibili.com/video/BV1xx411c7mD",
            "https://space.bilibili.com/123456",
            "https://live.bilibili.com/123",
            "https://player.bilibili.com/player.html",
            "https://b23.tv/abc",
            "https://api.bilibili.com.evil.example/x",
            "https://evilapi.bilibili.com/x",
            "https://api.bilibili.com./x",
            "https://sub.api.bilibili.com/x",
            // Userinfo, explicit ports, IP literals.
            "https://api.bilibili.com@evil.example/x",
            "https://user:pass@api.bilibili.com/x",
            "https://api.bilibili.com:443/x",
            "https://api.bilibili.com:8443/x",
            "https://127.0.0.1/x",
            "https://[::1]/x",
            "https://2130706433/x",
            // Fragments, backslashes, whitespace, controls.
            "https://api.bilibili.com/x#frag",
            "https://api.bilibili.com\\@evil.example/x",
            "https://api.bilibili.com/x y",
            "https://api.bilibili.com/x\r\nCookie: a=b",
            "",
            "api.bilibili.com/x",
            "//api.bilibili.com/x",
        ] {
            assert!(validate_bilibili_url(url).is_err(), "{url}");
        }
    }

    #[test]
    fn headers_carry_no_origin_referrer_or_cookie() {
        let headers = request_headers();
        for (name, _) in headers {
            assert!(
                !name.eq_ignore_ascii_case("origin")
                    && !name.eq_ignore_ascii_case("referer")
                    && !name.eq_ignore_ascii_case("cookie"),
                "{name}"
            );
        }
        assert!(headers.contains(&("User-Agent", "OpenTubeX")));
    }

    #[test]
    fn redirects_must_stay_inside_the_allowlist() {
        let current =
            validate_bilibili_url("https://api.bilibili.com/x/series/series?a=1").unwrap();
        for (location, host) in [
            ("https://app.bilibili.com/x/v2/search", "app.bilibili.com"),
            (
                "//api.live.bilibili.com/room/v1/Room/x",
                "api.live.bilibili.com",
            ),
            ("/x/web-interface/card?mid=1", "api.bilibili.com"),
            ("archives?pn=2", "api.bilibili.com"),
            ("/x/y#frag", "api.bilibili.com"),
        ] {
            assert_eq!(
                redirect_target(&current, location).unwrap().host,
                host,
                "{location}"
            );
        }
        for location in [
            "https://evil.example/x",
            "https://www.bilibili.com/video/BV1xx411c7mD",
            "//127.0.0.1/admin",
            "http://api.bilibili.com/x",
            "https://api.bilibili.com@evil.example/x",
            "",
        ] {
            assert!(redirect_target(&current, location).is_err(), "{location}");
        }
        let relative = redirect_target(&current, "archives?pn=2").unwrap();
        assert_eq!(relative.path_query, "/x/series/archives?pn=2");
        // Query-only keeps the path; dot segments resolve like `URL`.
        for (location, path_query) in [
            ("?pn=2", "/x/series/series?pn=2"),
            ("./archives?pn=2", "/x/series/archives?pn=2"),
            ("../card?mid=1", "/x/card?mid=1"),
            ("/x/%2e%2e/card", "/card"),
            ("../../card", "/card"),
        ] {
            assert_eq!(
                redirect_target(&current, location).unwrap().path_query,
                path_query,
                "{location}"
            );
        }
    }

    #[test]
    fn redirect_hops_share_one_budget() {
        let start = Instant::now();
        let deadline = start + REQUEST_TIMEOUT;
        assert_eq!(remaining(deadline, start), Some(REQUEST_TIMEOUT));
        assert_eq!(
            remaining(deadline, start + Duration::from_secs(14)),
            Some(Duration::from_secs(1))
        );
        assert_eq!(remaining(deadline, deadline), None);
        assert_eq!(remaining(deadline, deadline + Duration::from_secs(1)), None);
    }

    #[test]
    fn non_public_addresses_are_refused() {
        for ip in [
            "127.0.0.1",
            "10.0.0.1",
            "172.16.0.1",
            "192.168.1.1",
            "169.254.1.1",
            "100.64.0.1",
            "0.0.0.0",
            "0.1.2.3",
            "198.18.0.1",
            "240.0.0.1",
            "255.255.255.255",
            "192.0.2.1",
            "203.0.113.1",
            "::1",
            "::",
            "fe80::1",
            "fc00::1",
            "fd00::1",
            "ff02::1",
            "2001:db8::1",
            "::ffff:127.0.0.1",
            "::ffff:10.0.0.1",
            "64:ff9b::a00:1",
            "2002:7f00:1::1",
        ] {
            assert!(is_non_public(ip.parse().unwrap()), "{ip}");
        }
        for ip in [
            "8.8.8.8",
            "1.1.1.1",
            "2606:4700:4700::1111",
            "::ffff:8.8.8.8",
            "64:ff9b::808:808",
        ] {
            assert!(!is_non_public(ip.parse().unwrap()), "{ip}");
        }
    }

    #[test]
    fn body_cap_refuses_instead_of_truncating() {
        assert_eq!(read_capped(Cursor::new(b"1234"), 4).unwrap(), b"1234");
        assert!(read_capped(Cursor::new(b"12345"), 4).is_err());
        assert_eq!(read_capped(Cursor::new(b""), 4).unwrap(), b"");
    }
}

// --- Tauri command (registration snippet in the batch report) ---

/// CORS-free Bilibili API GET for the renderer: `url` must be an
/// https URL on `app`/`api`/`api.live.bilibili.com`, the hosts
/// `src/platforms/bilibili.js` builds. Returns
/// `{status, body}` with the status unjudged (412 risk control,
/// 404) for the platform code, exactly as `fetch` would hand it
/// over. The blocking fetch runs off the main thread.
#[tauri::command]
pub async fn bilibili_fetch(url: String) -> Result<serde_json::Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        fetch_bilibili(&url)
            .map(|response| serde_json::json!({"status": response.status, "body": response.body}))
    })
    .await
    .map_err(|e| e.to_string())?
}

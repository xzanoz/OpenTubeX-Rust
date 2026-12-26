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

// --- Season/series episode lists (`getPlaylist` in bilibili.js) ---
//
// In bilibili.js a "season" is a channel collection and a
// "series" a channel series; there is no bangumi (anime season)
// route, ID shape, or parser anywhere in the JS platform, so
// none is invented here. A season lists every video in one
// answer. A series names its channel only in its own answer, so
// its episode page and the channel card are a dependent second
// round the one-parallel-round fetch plan in data.rs cannot
// express; that round runs here, over the same validated proxy
// fetch, and the result is the `{playlist, items, continuation}`
// document shape `external_document` already produces for a
// season, plus the JS page continuation. Field extraction and
// validation reuse `opentubex_core::bilibili`, the pure port of
// bilibili.js, so an episode is kept or dropped exactly as
// `videoItem` decides. The JS season cache is not mirrored:
// later season pages refetch the one listing instead of holding
// it in shell state.

use opentubex_core::bilibili as bili;
use serde_json::Value;

/// The season (collection) listing route, `loadSeason`'s only
/// request. `None` for an ID that is not a Bilibili numeric ID,
/// so no caller can aim the proxy with a crafted one.
pub fn season_url(id: &str) -> Option<String> {
    bili::is_mid(id).then(|| {
        bili::api_url(
            bili::WEB_API_URL,
            "/x/space/fav/season/list",
            &[("season_id", id)],
        )
    })
}

/// The series metadata route, `loadSeries`'s first request; its
/// answer names the channel the episode page needs.
pub fn series_url(id: &str) -> Option<String> {
    bili::is_mid(id)
        .then(|| bili::api_url(bili::WEB_API_URL, "/x/series/series", &[("series_id", id)]))
}

/// One page of a series' episodes, newest first, as `loadSeries`
/// asks for it. The page is the JS `PAGE_PATTERN` range.
pub fn series_archives_url(mid: &str, series_id: &str, page: u32) -> Option<String> {
    (bili::is_mid(mid) && bili::is_mid(series_id) && (1..=99_999).contains(&page)).then(|| {
        bili::api_url(
            bili::WEB_API_URL,
            "/x/series/archives",
            &[
                ("mid", mid),
                ("series_id", series_id),
                ("pn", &page.to_string()),
                ("ps", &bili::PAGE_SIZE.to_string()),
                ("sort", "desc"),
                ("only_normal", "true"),
            ],
        )
    })
}

/// The channel card route that names a series' channel.
pub fn channel_card_url(mid: &str) -> Option<String> {
    bili::is_mid(mid)
        .then(|| bili::api_url(bili::WEB_API_URL, "/x/web-interface/card", &[("mid", mid)]))
}

/// A numeric-or-string ID field as the JS `mid` reads it: the ID,
/// or empty for anything else.
fn mid_value(value: Option<&Value>) -> String {
    match value {
        Some(Value::Number(number)) => bili::mid_from_number(number.as_f64()),
        Some(Value::String(text)) => bili::mid_from_str(Some(text)).to_owned(),
        _ => String::new(),
    }
}

fn text_field<'a>(value: Option<&'a Value>, key: &str) -> &'a str {
    bili::text(
        value
            .and_then(|object| object.get(key))
            .and_then(Value::as_str),
    )
}

/// The dependent second round of `loadSeries` from its `meta`
/// object: the episode page and the channel card routes.
/// `None` when the metadata is not an object naming a channel, or
/// names a different series than the one asked for, which the JS
/// would have shown under the requested ID.
pub fn series_followup_urls(series_id: &str, meta: &Value, page: u32) -> Option<(String, String)> {
    if !meta.is_object() {
        return None;
    }
    if let Some(named) = meta.get("series_id") {
        if mid_value(Some(named)) != series_id {
            return None;
        }
    }
    let mid = mid_value(meta.get("mid"));
    Some((
        series_archives_url(&mid, series_id, page)?,
        channel_card_url(&mid)?,
    ))
}

/// One JSON object without its null fields, the shape data.rs
/// folds platform answers into.
fn object(pairs: Vec<(&str, Value)>) -> Value {
    Value::Object(
        pairs
            .into_iter()
            .filter(|(_, value)| !value.is_null())
            .map(|(key, value)| (key.to_owned(), value))
            .collect(),
    )
}

fn opt_count(value: Option<f64>) -> Value {
    value.map_or(Value::Null, |count| serde_json::json!(count))
}

/// One episode in the document shape, as data.rs renders a
/// `videoItem`.
fn episode_value(item: bili::VideoItem) -> Value {
    object(vec![
        ("platform", Value::String(bili::PLATFORM.into())),
        ("id", Value::String(item.id)),
        ("url", Value::String(item.url)),
        ("title", Value::String(item.title)),
        ("author", Value::String(item.author)),
        ("channelId", Value::String(item.channel_id)),
        (
            "authorAvatar",
            item.author_avatar.map_or(Value::Null, Value::String),
        ),
        ("thumbnail", Value::String(item.thumbnail)),
        ("published", opt_count(item.published_ms)),
        ("duration", opt_count(item.duration_seconds)),
        ("viewCount", opt_count(item.view_count)),
    ])
}

fn playlist_document(playlist: Value, items: Vec<Value>, continuation: Option<String>) -> Value {
    serde_json::json!({
        "playlist": playlist,
        "items": items,
        "continuation": continuation,
    })
}

/// The JS `{playlist: null, page: emptyPage()}` in document shape:
/// an ID, page, or answer that names no playlist.
fn no_playlist() -> Value {
    playlist_document(Value::Null, Vec::new(), None)
}

/// `loadSeason` over its answer's `data`, one 50-episode page of
/// the listing the API returns whole. `None` when the answer
/// names no collection owner, as the JS returns null then.
pub fn parse_season(data: &Value, id: &str, page: u32) -> Option<Value> {
    let info = data.get("info").filter(|info| info.is_object())?;
    let upper = info.get("upper");
    let channel_id = mid_value(upper.and_then(|upper| upper.get("mid")));
    if channel_id.is_empty() {
        return None;
    }
    let author = text_field(upper, "name").to_owned();
    let playlist = object(vec![
        ("platform", Value::String(bili::PLATFORM.into())),
        ("id", Value::String(format!("season:{id}"))),
        (
            "url",
            Value::String(format!(
                "{}/{channel_id}/lists/{id}?type=season",
                bili::SPACE_URL
            )),
        ),
        (
            "title",
            Value::String(text_field(Some(info), "title").into()),
        ),
        ("author", Value::String(author.clone())),
        ("channelId", Value::String(channel_id.clone())),
        (
            "thumbnail",
            Value::String(bili::image_url(
                info.get("cover").and_then(Value::as_str),
                bili::THUMBNAIL_SIZE,
            )),
        ),
        (
            "itemCount",
            opt_count(bili::count(info.get("media_count").and_then(Value::as_f64))),
        ),
    ]);
    let items: Vec<Value> = data
        .get("medias")
        .and_then(Value::as_array)
        .map(|medias| {
            medias
                .iter()
                .filter_map(|media| {
                    let media_upper = media.get("upper");
                    let media_author = {
                        let name = text_field(media_upper, "name");
                        if name.is_empty() {
                            author.as_str()
                        } else {
                            name
                        }
                    };
                    let media_channel = {
                        let mid = mid_value(media_upper.and_then(|upper| upper.get("mid")));
                        if mid.is_empty() {
                            channel_id.clone()
                        } else {
                            mid
                        }
                    };
                    bili::video_item(&bili::VideoFields {
                        bvid: media.get("bvid").and_then(Value::as_str),
                        title: media.get("title").and_then(Value::as_str),
                        cover: media.get("cover").and_then(Value::as_str),
                        published: media.get("pubtime").and_then(Value::as_f64),
                        duration_text: media.get("duration").and_then(Value::as_str),
                        duration_number: media.get("duration").and_then(Value::as_f64),
                        views: media
                            .get("cnt_info")
                            .and_then(|cnt| cnt.get("play"))
                            .and_then(Value::as_f64),
                        author: media_author,
                        channel_id: &media_channel,
                        author_avatar: None,
                    })
                    .map(episode_value)
                })
                .collect()
        })
        .unwrap_or_default();
    let (start, end, continuation) = bili::season_page(items.len(), page);
    Some(playlist_document(
        playlist,
        items[start..end].to_vec(),
        continuation,
    ))
}

/// `loadSeries` over its three answers' `data`: the metadata, one
/// episode page, and the channel card. A missing archives or card
/// answer is the JS empty page and unnamed channel, not a failed
/// series; a metadata answer naming no channel, or another
/// series, is no series at all.
pub fn parse_series(
    meta: &Value,
    archives: Option<&Value>,
    card: Option<&Value>,
    id: &str,
    page: u32,
) -> Option<Value> {
    // The follow-up routes validate the metadata the same way;
    // rechecking here keeps this parser safe on its own.
    series_followup_urls(id, meta, page)?;
    let channel_id = mid_value(meta.get("mid"));
    let card = card.and_then(|data| data.get("card"));
    let author = text_field(card, "name").to_owned();
    let author_avatar = bili::image_url(
        card.and_then(|card| card.get("face"))
            .and_then(Value::as_str),
        bili::AVATAR_SIZE,
    );
    let entries: &[Value] = archives
        .and_then(|data| data.get("archives"))
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice);
    let items: Vec<Value> = entries
        .iter()
        .filter_map(|entry| {
            bili::video_item(&bili::VideoFields {
                bvid: entry.get("bvid").and_then(Value::as_str),
                title: entry.get("title").and_then(Value::as_str),
                cover: entry.get("pic").and_then(Value::as_str),
                published: entry.get("pubdate").and_then(Value::as_f64),
                duration_text: entry.get("duration").and_then(Value::as_str),
                duration_number: entry.get("duration").and_then(Value::as_f64),
                views: entry
                    .get("stat")
                    .and_then(|stat| stat.get("view"))
                    .and_then(Value::as_f64),
                author: &author,
                channel_id: &channel_id,
                author_avatar: Some(&author_avatar),
            })
            .map(episode_value)
        })
        .collect();
    let playlist = object(vec![
        ("platform", Value::String(bili::PLATFORM.into())),
        ("id", Value::String(format!("series:{id}"))),
        (
            "url",
            Value::String(format!(
                "{}/{channel_id}/lists/{id}?type=series",
                bili::SPACE_URL
            )),
        ),
        (
            "title",
            Value::String(text_field(Some(meta), "name").into()),
        ),
        ("author", Value::String(author)),
        ("channelId", Value::String(channel_id)),
        (
            "authorAvatar",
            if author_avatar.is_empty() {
                Value::Null
            } else {
                Value::String(author_avatar)
            },
        ),
        (
            "thumbnail",
            Value::String(bili::image_url(
                entries
                    .first()
                    .and_then(|entry| entry.get("pic"))
                    .and_then(Value::as_str),
                bili::THUMBNAIL_SIZE,
            )),
        ),
        (
            "itemCount",
            opt_count(bili::count(meta.get("total").and_then(Value::as_f64))),
        ),
    ]);
    let continuation = bili::numbered_continuation(
        entries.len(),
        page,
        bili::PAGE_SIZE,
        archives
            .and_then(|data| data.get("page"))
            .and_then(|page| page.get("total"))
            .and_then(Value::as_f64),
    );
    Some(playlist_document(playlist, items, continuation))
}

/// What one answer means for `request` in bilibili.js: its
/// `data` (`None` for a thing that does not exist), a risk-control
/// repeat, or the JS error. A body that is not a JSON object
/// carrying an integer `code` is `Bilibili returned no data`,
/// never a not-found.
enum Answer {
    Data(Option<Value>),
    Retry,
}

fn classify_answer(status: u16, body: &str, attempt: u32) -> Result<Answer, String> {
    // `readPlatformResponse`: a 404 is the null answer, any other
    // failure status is the HTTP error, body unread. A 412 is
    // risk control's HTML page, judged before either.
    if status == 404 {
        return Ok(Answer::Data(None));
    }
    if status != 412 && !(200..300).contains(&status) {
        return Err(format!("Bilibili returned HTTP {status}"));
    }
    let doc: Value = if status == 412 {
        Value::Null
    } else {
        serde_json::from_str(body).map_err(|_| "Bilibili returned no data".to_owned())?
    };
    let code = if status == 412 {
        None
    } else {
        Some(
            doc.get("code")
                .and_then(Value::as_i64)
                .ok_or_else(|| "Bilibili returned no data".to_owned())?,
        )
    };
    Ok(match bili::request_outcome(status, code, attempt) {
        bili::RequestOutcome::Retry => Answer::Retry,
        bili::RequestOutcome::RiskControlError => {
            return Err("Bilibili's risk control rejected the request".to_owned())
        }
        bili::RequestOutcome::NotFound => Answer::Data(None),
        bili::RequestOutcome::CodeError(code) => {
            return Err(format!("Bilibili returned code {code}"))
        }
        bili::RequestOutcome::Data => {
            Answer::Data(doc.get("data").filter(|data| !data.is_null()).cloned())
        }
    })
}

/// One `request` in bilibili.js over a fetch: risk control is
/// repeated up to the JS three attempts, a not-found answer is
/// `None`, and every other failure is its error, never an empty
/// page. The fetch is a parameter so tests drive the rounds
/// without the network; production passes [`fetch_bilibili`].
fn request_data(
    url: &str,
    fetch: &impl Fn(&str) -> Result<BilibiliResponse, String>,
) -> Result<Option<Value>, String> {
    for attempt in 1..=bili::RISK_CONTROL_ATTEMPTS {
        let response = fetch(url)?;
        match classify_answer(response.status, &response.body, attempt)? {
            Answer::Data(data) => return Ok(data),
            Answer::Retry => continue,
        }
    }
    Err("Bilibili's risk control rejected the request".to_owned())
}

/// `getPlaylist` in bilibili.js as a document: a `season:<id>` or
/// `series:<id>` playlist and one page of its episodes, the
/// continuation naming the next page. An ID or continuation of
/// the wrong shape, and a playlist that does not exist, answer
/// the null-playlist document without a request or after the one
/// that proved it; transport and API failures are errors. A
/// failed channel-card lookup leaves the series unnamed, as the
/// JS catches it; a failed episode page fails the series.
pub fn playlist_page(
    id: &str,
    continuation: Option<&str>,
    fetch: &impl Fn(&str) -> Result<BilibiliResponse, String>,
) -> Result<Value, String> {
    let Some((kind, playlist_id)) = bili::parse_playlist_id(id) else {
        return Ok(no_playlist());
    };
    let page = match continuation {
        None => 1,
        Some(page) if bili::is_page(page) => page.parse().unwrap_or(1),
        Some(_) => return Ok(no_playlist()),
    };
    match kind {
        bili::PlaylistKind::Season => {
            let url = season_url(playlist_id).expect("a parsed playlist ID is a mid");
            let Some(data) = request_data(&url, fetch)? else {
                return Ok(no_playlist());
            };
            Ok(parse_season(&data, playlist_id, page).unwrap_or_else(no_playlist))
        }
        bili::PlaylistKind::Series => {
            let url = series_url(playlist_id).expect("a parsed playlist ID is a mid");
            let Some(data) = request_data(&url, fetch)? else {
                return Ok(no_playlist());
            };
            // `loadSeries` reads the metadata under `data.meta`.
            let Some(meta) = data.get("meta").cloned() else {
                return Ok(no_playlist());
            };
            let Some((archives_url, card_url)) = series_followup_urls(playlist_id, &meta, page)
            else {
                return Ok(no_playlist());
            };
            let archives = request_data(&archives_url, fetch)?;
            let card = request_data(&card_url, fetch).ok().flatten();
            Ok(
                parse_series(&meta, archives.as_ref(), card.as_ref(), playlist_id, page)
                    .unwrap_or_else(no_playlist),
            )
        }
    }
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

    #[test]
    fn season_and_series_routes_are_validated_and_allowlisted() {
        assert_eq!(
            season_url("11").as_deref(),
            Some("https://api.bilibili.com/x/space/fav/season/list?season_id=11")
        );
        assert_eq!(
            series_url("22").as_deref(),
            Some("https://api.bilibili.com/x/series/series?series_id=22")
        );
        assert_eq!(
            series_archives_url("123456", "22", 2).as_deref(),
            Some(
                "https://api.bilibili.com/x/series/archives?mid=123456&series_id=22&pn=2&ps=20&sort=desc&only_normal=true"
            )
        );
        assert_eq!(
            channel_card_url("123456").as_deref(),
            Some("https://api.bilibili.com/x/web-interface/card?mid=123456")
        );
        for url in [
            season_url("11").unwrap(),
            series_url("22").unwrap(),
            series_archives_url("123456", "22", 1).unwrap(),
            channel_card_url("123456").unwrap(),
        ] {
            assert!(validate_bilibili_url(&url).is_ok(), "{url}");
        }
        // Crafted IDs and pages build no route at all.
        for id in ["", "0", "01", "-1", "11&season_id=12", "11/../card", " 11"] {
            assert_eq!(season_url(id), None, "{id}");
            assert_eq!(series_url(id), None, "{id}");
            assert_eq!(channel_card_url(id), None, "{id}");
        }
        assert_eq!(series_archives_url("123456", "22", 0), None);
        assert_eq!(series_archives_url("123456", "22", 100_000), None);
        assert_eq!(series_archives_url("0", "22", 1), None);
    }

    fn season_data(episodes: usize) -> Value {
        let medias: Vec<Value> = (0..episodes)
            .map(|index| {
                serde_json::json!({
                    "bvid": "BV1xx411c7mD",
                    "title": format!("Video {index}"),
                    "cover": "https://i0.hdslb.com/bfs/archive/0.jpg",
                    "duration": 10,
                    "pubtime": 1_700_000_000,
                    "upper": { "mid": 123456, "name": "Example User" },
                    "cnt_info": { "play": 1 },
                })
            })
            .collect();
        serde_json::json!({
            "info": {
                "title": "Collection",
                "cover": "https://i0.hdslb.com/bfs/archive/s.jpg",
                "media_count": episodes,
                "upper": { "mid": 123456, "name": "Example User" },
            },
            "medias": medias,
        })
    }

    #[test]
    fn season_parser_pages_the_whole_listing() {
        let data = season_data(51);
        let first = parse_season(&data, "11", 1).unwrap();
        assert_eq!(first["playlist"]["id"], "season:11");
        assert_eq!(
            first["playlist"]["url"],
            "https://space.bilibili.com/123456/lists/11?type=season"
        );
        assert_eq!(first["playlist"]["itemCount"], 51.0);
        assert_eq!(
            first["playlist"]["thumbnail"],
            "https://i0.hdslb.com/bfs/archive/s.jpg@480w_270h_1c.webp"
        );
        assert_eq!(first["items"].as_array().unwrap().len(), 50);
        assert_eq!(first["items"][0]["title"], "Video 0");
        assert_eq!(first["items"][0]["viewCount"], 1.0);
        assert_eq!(first["continuation"], "2");
        let second = parse_season(&data, "11", 2).unwrap();
        assert_eq!(second["items"].as_array().unwrap().len(), 1);
        assert_eq!(second["items"][0]["title"], "Video 50");
        assert_eq!(second["continuation"], Value::Null);
        // An episode without a valid BV ID is dropped, and an
        // answer naming no owner is no collection.
        let mut broken = season_data(1);
        broken["medias"][0]["bvid"] = Value::String("not-a-bvid".into());
        assert_eq!(
            parse_season(&broken, "11", 1).unwrap()["items"],
            serde_json::json!([])
        );
        broken["info"]["upper"]["mid"] = Value::from(0);
        assert_eq!(parse_season(&broken, "11", 1), None);
        assert_eq!(parse_season(&serde_json::json!({}), "11", 1), None);
    }

    fn series_meta() -> Value {
        serde_json::json!({ "series_id": 22, "mid": 123456, "name": "Series", "total": 21 })
    }

    #[test]
    fn series_parser_names_the_channel_and_pages_episodes() {
        let archives = serde_json::json!({
            "page": { "num": 1, "size": 20, "total": 21 },
            "archives": [{
                "bvid": "BV1xx411c7mD",
                "title": "Video",
                "pic": "https://i0.hdslb.com/bfs/archive/0.jpg",
                "pubdate": 1_700_000_000,
                "duration": 5,
                "stat": { "view": 3 },
            }],
        });
        let card = serde_json::json!({
            "card": { "name": "Example User", "face": "https://i0.hdslb.com/bfs/face/a.jpg" },
        });
        let document = parse_series(&series_meta(), Some(&archives), Some(&card), "22", 1).unwrap();
        assert_eq!(document["playlist"]["id"], "series:22");
        assert_eq!(
            document["playlist"]["url"],
            "https://space.bilibili.com/123456/lists/22?type=series"
        );
        assert_eq!(document["playlist"]["author"], "Example User");
        assert_eq!(
            document["playlist"]["authorAvatar"],
            "https://i0.hdslb.com/bfs/face/a.jpg@176w_176h_1c.webp"
        );
        assert_eq!(
            document["playlist"]["thumbnail"],
            "https://i0.hdslb.com/bfs/archive/0.jpg@480w_270h_1c.webp"
        );
        assert_eq!(document["playlist"]["itemCount"], 21.0);
        assert_eq!(document["items"][0]["author"], "Example User");
        assert_eq!(document["items"][0]["channelId"], "123456");
        assert_eq!(document["items"][0]["viewCount"], 3.0);
        assert_eq!(document["continuation"], "2");
        // No card and no archives answer: unnamed, empty, still a
        // series, as loadSeries leaves it.
        let bare = parse_series(&series_meta(), None, None, "22", 1).unwrap();
        assert_eq!(bare["playlist"]["author"], "");
        assert_eq!(bare["playlist"].get("authorAvatar"), None);
        assert_eq!(bare["items"], serde_json::json!([]));
        assert_eq!(bare["continuation"], Value::Null);
        // Metadata naming no channel, or another series, is none.
        let mut meta = series_meta();
        meta["mid"] = Value::from(0);
        assert_eq!(
            parse_series(&meta, Some(&archives), Some(&card), "22", 1),
            None
        );
        assert_eq!(
            parse_series(&series_meta(), Some(&archives), Some(&card), "23", 1),
            None
        );
        assert_eq!(
            series_followup_urls("22", &serde_json::json!({ "mid": "123456" }), 1)
                .map(|(archives, _)| archives),
            series_archives_url("123456", "22", 1)
        );
    }

    fn answer(code: i64, data: Value) -> BilibiliResponse {
        BilibiliResponse {
            status: 200,
            body: serde_json::json!({ "code": code, "data": data }).to_string(),
        }
    }

    #[test]
    fn playlist_page_loads_series_and_season_documents() {
        use std::cell::RefCell;
        let requested = RefCell::new(Vec::new());
        let meta_attempts = RefCell::new(0);
        let fetch = |url: &str| {
            requested.borrow_mut().push(url.to_owned());
            if url.contains("/x/series/series") {
                // Risk control answers the first attempt, as the
                // web APIs do at random without cookies.
                *meta_attempts.borrow_mut() += 1;
                if *meta_attempts.borrow() == 1 {
                    return Ok(answer(-352, Value::Null));
                }
                return Ok(answer(0, serde_json::json!({ "meta": series_meta() })));
            }
            if url.contains("/x/series/archives") {
                // The episode page is aimed by the channel the
                // metadata named, never by the caller.
                assert!(url.contains("mid=123456"), "{url}");
                return Ok(answer(
                    0,
                    serde_json::json!({
                        "page": { "total": 1 },
                        "archives": [{ "bvid": "BV1xx411c7mD", "title": "Video" }],
                    }),
                ));
            }
            if url.contains("/x/space/fav/season/list") {
                return Ok(answer(0, season_data(1)));
            }
            assert!(url.contains("/x/web-interface/card?mid=123456"), "{url}");
            Ok(answer(
                0,
                serde_json::json!({ "card": { "name": "Example User" } }),
            ))
        };
        let series = playlist_page("series:22", None, &fetch).unwrap();
        assert_eq!(series["playlist"]["id"], "series:22");
        assert_eq!(series["items"][0]["author"], "Example User");
        // Metadata (twice, past risk control), then the dependent
        // episode page and card.
        assert_eq!(requested.borrow().len(), 4);
        let season = playlist_page("season:11", Some("1"), &fetch).unwrap();
        assert_eq!(season["playlist"]["id"], "season:11");
        assert_eq!(season["items"].as_array().unwrap().len(), 1);
        // Wrong shapes answer the null playlist with no request.
        let before = requested.borrow().len();
        for (id, continuation) in [
            ("other:11", None),
            ("series:0", None),
            ("series:22", Some("0")),
            ("series:22", Some("next")),
        ] {
            let document = playlist_page(id, continuation, &fetch).unwrap();
            assert_eq!(document["playlist"], Value::Null, "{id}");
            assert_eq!(document["items"], serde_json::json!([]));
        }
        assert_eq!(requested.borrow().len(), before);
    }

    #[test]
    fn playlist_page_not_found_and_failures_stay_honest() {
        // The not-found code is the null playlist after one ask.
        let gone = |_: &str| Ok(answer(147002, Value::Null));
        assert_eq!(
            playlist_page("series:23", None, &gone).unwrap()["playlist"],
            Value::Null
        );
        // Other codes, HTTP failures, and non-JSON bodies are
        // errors, never an empty page.
        let coded = |_: &str| Ok(answer(-400, Value::Null));
        assert_eq!(
            playlist_page("season:11", None, &coded).unwrap_err(),
            "Bilibili returned code -400"
        );
        let http = |_: &str| {
            Ok(BilibiliResponse {
                status: 500,
                body: String::new(),
            })
        };
        assert_eq!(
            playlist_page("season:11", None, &http).unwrap_err(),
            "Bilibili returned HTTP 500"
        );
        let garbage = |_: &str| {
            Ok(BilibiliResponse {
                status: 200,
                body: "<html>".into(),
            })
        };
        assert_eq!(
            playlist_page("season:11", None, &garbage).unwrap_err(),
            "Bilibili returned no data"
        );
        // Risk control past the third attempt is its error.
        let rejected = |_: &str| {
            Ok(BilibiliResponse {
                status: 412,
                body: String::new(),
            })
        };
        assert_eq!(
            playlist_page("series:22", None, &rejected).unwrap_err(),
            "Bilibili's risk control rejected the request"
        );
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
pub async fn bilibili_fetch(
    window: tauri::WebviewWindow,
    url: String,
) -> Result<serde_json::Value, String> {
    crate::require_renderer(&window)?;
    tauri::async_runtime::spawn_blocking(move || {
        fetch_bilibili(&url)
            .map(|response| serde_json::json!({"status": response.status, "body": response.body}))
    })
    .await
    .map_err(|e| e.to_string())?
}

/// One season/series playlist page for the renderer: `id` is
/// `season:<id>` or `series:<id>` and `continuation` the page
/// `getPlaylist` in bilibili.js would be handed, or null for the
/// first. Returns the `{playlist, items, continuation}` document
/// [`playlist_page`] builds, running the series' dependent
/// second round in the shell. The blocking fetches run off the
/// main thread.
#[allow(dead_code)] // registered by the coordinator in lib.rs
#[tauri::command]
pub async fn bilibili_playlist(
    window: tauri::WebviewWindow,
    id: String,
    continuation: Option<String>,
) -> Result<serde_json::Value, String> {
    crate::require_renderer(&window)?;
    tauri::async_runtime::spawn_blocking(move || {
        playlist_page(&id, continuation.as_deref(), &fetch_bilibili)
    })
    .await
    .map_err(|e| e.to_string())?
}

//! SoundCloud web-app `client_id` scrape for the shell: the host
//! half of `scrapeClientId`/`getClientId` in
//! `src/platforms/soundcloud.js`. SoundCloud's api-v2 requires the
//! client ID its web app ships in its scripts; the JS module reads
//! the home page, searches its `a-v2.sndcdn.com` scripts last
//! first, and caches the ID until the API rejects it (401/403),
//! then scrapes once more. The web crate's SoundCloud request plan
//! names api-v2 addresses without that ID, so the shell supplies
//! it through this module.
//!
//! Caller boundary: the coordinator registers `mod soundcloud;`,
//! manages one [`SoundCloudState`], and adds
//! `soundcloud_client_id` and `soundcloud_resolve_permalink` to
//! `generate_handler!`. The renderer passes `rejected` (the ID
//! api-v2 just answered 401/403 for, or `null`) and appends the
//! returned ID as the `client_id` query parameter, exactly as the
//! JS `api()` helper does. The ID is the public web-app identifier
//! every visitor's browser receives, not an account credential; it
//! is still never logged or echoed in an error, and
//! [`CachedClientId`]'s `Debug` is redacted.
//!
//! Permalink resolution is the dependent round the web crate's
//! one-round external plan cannot do (`data.rs` answers channel
//! permalinks with a not-wired error): the renderer hands
//! `soundcloud_resolve_permalink` a user permalink (`artist`,
//! `@123`), a track path (`artist/track`), a set path
//! (`artist/sets/name`), or a SoundCloud page URL for any of
//! those, and gets `{kind, id, permalink, url}` back, so it can
//! route to the numeric-ID channel, media, or playlist target.
//! The JS original resolves only users (`getChannel`) and sets
//! (`getPlaylist`) through api-v2 `/resolve`; tracks take the
//! same endpoint, which SoundCloud documents for track, playlist,
//! and user permalinks alike. Errors stay honest and distinct:
//! not a permalink, not found (404), private track/set, a kind
//! mismatch, or the HTTP status api-v2 answered.
//!
//! The renderer's trending home plans api-v2 `/mixed-selections` without
//! an ID and fills it through the same command; the shell-side
//! [`fetch_trending_with`] mirrors that round (allowlisted
//! host/path, cached ID, one rejected-ID refresh, baked-in
//! continuation IDs stripped) for a coordinator fetching in
//! Rust.
//!
//! Safety over the JS original, which trusted `fetch`: only
//! `https` URLs on the SoundCloud page hosts or
//! `a-v2.sndcdn.com` are fetched, with no userinfo or port;
//! redirects are followed manually (at most three) and every hop
//! is revalidated against the same allowlist, so a redirect cannot
//! aim the shell at another host. Bodies are size-capped while
//! reading, the script list is capped, requests carry no cookies
//! and time out after 15 seconds like `platformFetch`, and no
//! proxy is read from the environment (the `native_media`
//! precedent). Unlike the JS cache, which lived until rejection,
//! an entry also expires after [`CLIENT_ID_TTL_MS`]; rejection
//! still forces an immediate re-scrape.
//!
//! The parse, scrape order, and cache decisions are pure and
//! unit-tested below without registration:
//! `rustc --edition 2021 --test --cfg soundcloud_standalone
//! rust/shell/src/soundcloud.rs`. That cfg only removes the ureq
//! fetch and the Tauri command, which need the shell crate; a
//! normal shell build compiles them.

// The standalone test cfg below is not a Cargo feature.
#![allow(unexpected_cfgs)]

use std::sync::{Arc, Mutex};

/// The page whose scripts carry the client ID, as in the JS.
pub const HOME_URL: &str = "https://soundcloud.com/";
/// Hosts the home page (and its redirects) may live on: the JS
/// `HOSTS` list for SoundCloud pages.
const PAGE_HOSTS: [&str; 3] = ["soundcloud.com", "www.soundcloud.com", "m.soundcloud.com"];
/// The only host scripts are read from, as in the JS
/// `SCRIPT_PATTERN`.
const SCRIPT_HOST: &str = "a-v2.sndcdn.com";
/// How long a scraped ID is reused before a fresh scrape, even
/// without a rejection. The JS cache had no expiry; twelve hours
/// bounds how stale an ID from a replaced web-app release can be
/// while keeping scrapes rare.
pub const CLIENT_ID_TTL_MS: u64 = 12 * 60 * 60 * 1000;
/// Home page body cap. The page is markup around script tags; two
/// mebibytes is far past its real size and bounds a hostile or
/// broken answer.
pub const MAX_HOME_BYTES: usize = 2 * 1024 * 1024;
/// One script body cap. Web-app bundles run to a few mebibytes;
/// eight leaves headroom without reading unbounded bodies.
pub const MAX_SCRIPT_BYTES: usize = 8 * 1024 * 1024;
/// Scripts tried per scrape, latest first. The JS tried every
/// script on the page; the ID sits in a late app bundle, so the
/// first handful of reversed scripts is where it is found, and
/// the cap bounds the work a page full of script tags can cause.
pub const MAX_SCRIPTS: usize = 32;
/// Redirect hops followed per request, each revalidated.
#[cfg(not(soundcloud_standalone))]
const MAX_REDIRECTS: usize = 3;
/// Per-request timeout, matching `PLATFORM_REQUEST_TIMEOUT_MS`.
#[cfg(not(soundcloud_standalone))]
const REQUEST_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(15);

/// api-v2 origin, as in the JS `API_ORIGIN`.
pub const API_ORIGIN: &str = "https://api-v2.soundcloud.com";
/// The only host api-v2 requests are read from.
const API_HOST: &str = "api-v2.soundcloud.com";
/// Resolve answer cap. A set answer carries its track stubs, so
/// this matches the script cap rather than a small JSON budget.
pub const MAX_RESOLVE_BYTES: usize = 8 * 1024 * 1024;

/// Which allowlist a fetch must satisfy.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FetchKind {
    Page,
    Script,
    Api,
}

/// Whether `url` may be fetched for `kind`: `https`, exactly an
/// allowlisted host (no userinfo, port, or suffix lookalike), no
/// fragment or whitespace, and for scripts the
/// `/assets/<name>.js` shape the JS pattern required. Errors name
/// no part of the URL.
pub fn validate_fetch_url(url: &str, kind: FetchKind) -> Result<(), String> {
    let rest = url
        .strip_prefix("https://")
        .ok_or_else(|| "SoundCloud URL must be https".to_string())?;
    if rest
        .bytes()
        .any(|b| b <= b' ' || b == b'#' || b == b'\\' || !b.is_ascii())
    {
        return Err("SoundCloud URL is not allowed".to_string());
    }
    let (authority, path) = match rest.split_once('/') {
        Some((authority, path)) => (authority, path),
        None => (rest, ""),
    };
    let host = authority.to_ascii_lowercase();
    let allowed = match kind {
        FetchKind::Page => PAGE_HOSTS.contains(&host.as_str()),
        FetchKind::Script => host == SCRIPT_HOST,
        FetchKind::Api => host == API_HOST,
    };
    if !allowed {
        return Err("SoundCloud URL host is not allowed".to_string());
    }
    if kind == FetchKind::Api {
        // Only the requests this module builds (resolve and the
        // trending chart the renderer plans), plus the numeric
        // resource paths a resolve redirect may land on.
        let path = path.split('?').next().unwrap_or_default();
        let resource = ["users/", "tracks/", "playlists/"].iter().any(|prefix| {
            path.strip_prefix(prefix).is_some_and(|id| {
                (1..=20).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_digit())
            })
        });
        if path != "resolve" && path != "mixed-selections" && !resource {
            return Err("SoundCloud API path is not allowed".to_string());
        }
    }
    if kind == FetchKind::Script {
        let path = path.split('?').next().unwrap_or_default();
        let name = path
            .strip_prefix("assets/")
            .filter(|name| is_script_file_name(name));
        if name.is_none() {
            return Err("SoundCloud script path is not allowed".to_string());
        }
    }
    Ok(())
}

/// The `[\w.-]+\.js` file name of the JS `SCRIPT_PATTERN`.
fn is_script_file_name(name: &str) -> bool {
    match name.strip_suffix(".js") {
        Some(stem) => {
            !stem.is_empty()
                && stem
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-'))
        }
        None => false,
    }
}

/// Script URLs of the home page in scrape order: the JS searched
/// the page's scripts reversed (the later scripts hold the ID),
/// deduplicated. Only double-quoted `src` values on the script
/// host count, as in `SCRIPT_PATTERN`; anything else on the page
/// is ignored, never fetched. At most [`MAX_SCRIPTS`] come back.
pub fn extract_script_urls(html: &str) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    let mut rest = html;
    while let Some(start) = rest.find("<script") {
        let tag = &rest[start..];
        let Some(end) = tag.find('>') else { break };
        let tag = &tag[..end];
        // The `src` attribute itself, not the tail of another
        // attribute name (`data-src=`, say): it follows whitespace
        // inside the tag, as the JS pattern's `[^>]+` intended.
        let src_at = tag[7..].match_indices("src=\"").find_map(|(at, _)| {
            (at > 0 && tag.as_bytes()[7 + at - 1].is_ascii_whitespace()).then_some(at)
        });
        if let Some(src_at) = src_at {
            let value = &tag[7 + src_at + 5..];
            if let Some(value) = value.split('"').next() {
                if !value.contains(['?', '#'])
                    && validate_fetch_url(value, FetchKind::Script).is_ok()
                    && !found.iter().any(|seen| seen == value)
                {
                    found.push(value.to_string());
                }
            }
        }
        rest = &rest[start + end + 1..];
    }
    found.reverse();
    found.truncate(MAX_SCRIPTS);
    found
}

/// The first `client_id: "<32 alphanumerics>"` in a script, as in
/// the JS `CLIENT_ID_PATTERN`. Candidates of another shape (the
/// Google client ID the late script carries, say) are skipped and
/// the search continues past them.
pub fn parse_client_id(script: &str) -> Option<String> {
    let bytes = script.as_bytes();
    let mut from = 0;
    while let Some(at) = script[from..].find("client_id") {
        let mut i = from + at + "client_id".len();
        let skip_ws = |mut i: usize| {
            while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            i
        };
        i = skip_ws(i);
        if bytes.get(i) != Some(&b':') {
            from += at + 1;
            continue;
        }
        i = skip_ws(i + 1);
        if bytes.get(i) != Some(&b'"') {
            from += at + 1;
            continue;
        }
        let start = i + 1;
        let end = start + 32;
        if end < bytes.len()
            && bytes[start..end].iter().all(|b| b.is_ascii_alphanumeric())
            && bytes[end] == b'"'
        {
            return Some(script[start..end].to_string());
        }
        from += at + 1;
    }
    None
}

/// Whether `id` has the scraped shape; a `rejected` value of any
/// other shape simply never matches the cache.
pub fn is_client_id(id: &str) -> bool {
    id.len() == 32 && id.bytes().all(|b| b.is_ascii_alphanumeric())
}

/// One scrape, mirroring `scrapeClientId`: read the home page,
/// then its scripts latest first until one carries the ID. A
/// script that fails to load or is oversized is skipped, as the
/// JS skipped failed script fetches; a home page that fails or
/// answers an error status fails the scrape with the JS wording.
/// `fetch` returns the status and the already size-capped body
/// for one allowlisted URL; caps are rechecked here so the pure
/// core does not trust its fetcher.
pub fn scrape_client_id_with(
    mut fetch: impl FnMut(&str, FetchKind) -> Result<(u16, String), String>,
) -> Result<String, String> {
    let (status, home) = fetch(HOME_URL, FetchKind::Page)?;
    if !(200..300).contains(&status) {
        return Err(format!("SoundCloud returned HTTP {status}"));
    }
    if home.len() > MAX_HOME_BYTES {
        return Err("SoundCloud home page is too large".to_string());
    }
    for script_url in extract_script_urls(&home) {
        let Ok((status, body)) = fetch(&script_url, FetchKind::Script) else {
            continue;
        };
        if !(200..300).contains(&status) || body.len() > MAX_SCRIPT_BYTES {
            continue;
        }
        if let Some(id) = parse_client_id(&body) {
            return Ok(id);
        }
    }
    Err("SoundCloud client ID not found".to_string())
}

/// A cached ID and when it was scraped. `Debug` is redacted: the
/// value must not reach a log through a stray format.
struct CachedClientId {
    id: String,
    fetched_at_ms: u64,
}

impl std::fmt::Debug for CachedClientId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CachedClientId")
            .field("id", &"<redacted>")
            .field("fetched_at_ms", &self.fetched_at_ms)
            .finish()
    }
}

/// Whether an entry scraped at `fetched_at_ms` is still fresh at
/// `now_ms`. A clock that stepped backwards counts as fresh
/// rather than forcing a scrape on every call until it catches
/// up; rejection still forces one.
pub fn is_fresh(fetched_at_ms: u64, now_ms: u64) -> bool {
    now_ms.saturating_sub(fetched_at_ms) < CLIENT_ID_TTL_MS
}

/// The cached ID with its expiry and rejected-ID refresh: the JS
/// `clientId`/`pendingClientId` pair. The lock is held across a
/// scrape, so concurrent callers share one scrape and then read
/// its result, where the JS shared one pending promise.
pub struct ClientIdCache {
    cached: Mutex<Option<CachedClientId>>,
}

impl ClientIdCache {
    pub fn new() -> Self {
        Self {
            cached: Mutex::new(None),
        }
    }

    /// The cached ID when it is fresh and is not `rejected`;
    /// otherwise one scrape, whose result replaces the cache. A
    /// failed scrape keeps the old entry, so a later call can
    /// still be answered by it once it is no longer the rejected
    /// one; the error itself propagates, as in the JS.
    pub fn get_or_scrape(
        &self,
        now_ms: u64,
        rejected: Option<&str>,
        scrape: impl FnOnce() -> Result<String, String>,
    ) -> Result<String, String> {
        let mut cached = self
            .cached
            .lock()
            .map_err(|_| "SoundCloud client ID cache is unavailable".to_string())?;
        if let Some(entry) = cached.as_ref() {
            if Some(entry.id.as_str()) != rejected && is_fresh(entry.fetched_at_ms, now_ms) {
                return Ok(entry.id.clone());
            }
        }
        let id = scrape()?;
        if !is_client_id(&id) {
            return Err("SoundCloud client ID not found".to_string());
        }
        *cached = Some(CachedClientId {
            id: id.clone(),
            fetched_at_ms: now_ms,
        });
        Ok(id)
    }

    /// Forgets the cached ID, like the JS
    /// `resetSoundCloudClientId` the tests used.
    #[allow(dead_code)] // parity API, no caller yet
    pub fn reset(&self) {
        if let Ok(mut cached) = self.cached.lock() {
            *cached = None;
        }
    }
}

impl Default for ClientIdCache {
    fn default() -> Self {
        Self::new()
    }
}

/// Managed state: the one client ID cache for the run.
pub struct SoundCloudState {
    #[cfg_attr(soundcloud_standalone, allow(dead_code))]
    cache: Arc<ClientIdCache>,
}

impl SoundCloudState {
    pub fn new() -> Self {
        Self {
            cache: Arc::new(ClientIdCache::new()),
        }
    }

    /// Blocking form of the command, for a coordinator that wants
    /// the ID in Rust (appending it to an api-v2 request itself)
    /// instead of handing it to the renderer.
    #[cfg(not(soundcloud_standalone))]
    #[allow(dead_code)] // parity API, no caller yet
    pub fn client_id_blocking(&self, rejected: Option<&str>) -> Result<String, String> {
        self.cache
            .get_or_scrape(now_ms(), rejected, || scrape_client_id_with(fetch_text))
    }

    /// Blocking form of the resolve command, for a coordinator
    /// that routes in Rust instead of the renderer.
    #[cfg(not(soundcloud_standalone))]
    #[allow(dead_code)] // parity API, no caller yet
    pub fn resolve_permalink_blocking(&self, input: &str) -> Result<ResolvedPermalink, String> {
        resolve_permalink_with(
            input,
            |rejected| self.client_id_blocking(rejected),
            |url| fetch_text(url, FetchKind::Api),
        )
    }

    /// Blocking trending chart fetch through the same cache and
    /// rejected-ID refresh the renderer drives through
    /// `soundcloud_client_id`, for a coordinator that fetches in
    /// Rust instead of the webview.
    #[cfg(not(soundcloud_standalone))]
    #[allow(dead_code)] // parity API, no caller yet
    pub fn trending_blocking(&self, continuation: Option<&str>) -> Result<(u16, String), String> {
        fetch_trending_with(
            continuation,
            |rejected| self.client_id_blocking(rejected),
            |url| fetch_text(url, FetchKind::Api),
        )
    }
}

impl Default for SoundCloudState {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(not(soundcloud_standalone))]
fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis() as u64)
        .unwrap_or(0)
}

/// One allowlisted GET with manual, revalidated redirects and a
/// capped body. Error statuses come back as responses, like
/// `fetch`; transport errors are generic and echo no URL.
#[cfg(not(soundcloud_standalone))]
fn fetch_text(url: &str, kind: FetchKind) -> Result<(u16, String), String> {
    use std::io::Read;

    let cap = match kind {
        FetchKind::Page => MAX_HOME_BYTES,
        FetchKind::Script => MAX_SCRIPT_BYTES,
        FetchKind::Api => MAX_RESOLVE_BYTES,
    };
    let config = ureq::Agent::config_builder()
        .max_redirects(0)
        .http_status_as_error(false)
        .proxy(None)
        .timeout_global(Some(REQUEST_TIMEOUT))
        .build();
    let agent = ureq::Agent::new_with_config(config);
    let mut url = url.to_string();
    for hop in 0..=MAX_REDIRECTS {
        validate_fetch_url(&url, kind)?;
        let response = agent
            .get(&url)
            .header("User-Agent", "OpenTubeX")
            .header("Accept", "*/*")
            .header("Accept-Encoding", "identity")
            .call()
            .map_err(|error| match error {
                ureq::Error::Timeout(_) => "SoundCloud request timed out".to_string(),
                _ => "SoundCloud request failed".to_string(),
            })?;
        let status = response.status().as_u16();
        if matches!(status, 301 | 302 | 303 | 307 | 308) {
            if hop == MAX_REDIRECTS {
                return Err("SoundCloud redirected too many times".to_string());
            }
            let location = response
                .headers()
                .get("location")
                .and_then(|value| value.to_str().ok())
                .ok_or_else(|| format!("SoundCloud returned HTTP {status}"))?;
            url = resolve_redirect(&url, location)?;
            continue;
        }
        let mut body = Vec::new();
        response
            .into_body()
            .into_reader()
            .take(cap as u64 + 1)
            .read_to_end(&mut body)
            .map_err(|_| "SoundCloud response could not be read".to_string())?;
        if body.len() > cap {
            return Err("SoundCloud response is too large".to_string());
        }
        return Ok((status, String::from_utf8_lossy(&body).into_owned()));
    }
    Err("SoundCloud redirected too many times".to_string())
}

/// A redirect target, resolved as `fetch` would: an absolute URL,
/// a path on the same origin, or a relative reference against the
/// current path. Protocol-relative targets, other schemes, and
/// fragments are refused; the caller revalidates the result
/// against the fetch allowlist before requesting it, so an
/// absolute target on another host still never gets fetched.
#[cfg_attr(soundcloud_standalone, allow(dead_code))]
fn resolve_redirect(current: &str, location: &str) -> Result<String, String> {
    if location.starts_with("https://") {
        return Ok(location.to_string());
    }
    if location.is_empty()
        || location.starts_with("//")
        || location.starts_with('#')
        || location.contains("://")
    {
        return Err("SoundCloud redirect is not allowed".to_string());
    }
    // `current` passed the allowlist, so its authority is the text
    // between the scheme and the first path slash, and what
    // follows is the path (plus any query).
    let rest = &current["https://".len()..];
    let (authority, path) = match rest.split_once('/') {
        Some((authority, path)) => (authority, path),
        None => (rest, ""),
    };
    let path = path.split('?').next().unwrap_or_default();
    if location.starts_with('/') {
        return Ok(format!("https://{authority}{location}"));
    }
    if location.starts_with('?') {
        return Ok(format!("https://{authority}/{path}{location}"));
    }
    // Relative to the current path's directory.
    let directory = match path.rfind('/') {
        Some(at) => &path[..=at],
        None => "",
    };
    Ok(format!("https://{authority}/{directory}{location}"))
}

/// The SoundCloud web-app client ID for api-v2 requests: the
/// cached one, or a fresh scrape when there is none, it expired,
/// or it is the `rejected` ID api-v2 just answered 401/403 for.
/// The scrape runs off the main thread and is shared between
/// concurrent callers through the cache lock.
#[cfg(not(soundcloud_standalone))]
#[tauri::command]
pub async fn soundcloud_client_id(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, SoundCloudState>,
    rejected: Option<String>,
) -> Result<String, String> {
    crate::require_renderer(&window)?;
    let cache = Arc::clone(&state.cache);
    tauri::async_runtime::spawn_blocking(move || {
        cache.get_or_scrape(now_ms(), rejected.as_deref(), || {
            scrape_client_id_with(fetch_text)
        })
    })
    .await
    .map_err(|_| "SoundCloud client ID lookup failed".to_string())?
}

/// Resolves a SoundCloud user, track, or set permalink (bare path
/// or page URL) to `{kind, id, permalink, url}` through api-v2
/// `/resolve`, using the cached web-app client ID and refreshing
/// it once on a 401/403, as the JS `api()` helper did. The
/// renderer routes the numeric `id` to the channel, media, or
/// playlist target for `kind`; a missing, private, or mismatched
/// permalink answers its honest error instead of an empty page.
#[cfg(not(soundcloud_standalone))]
#[tauri::command]
pub async fn soundcloud_resolve_permalink(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, SoundCloudState>,
    permalink: String,
) -> Result<serde_json::Value, String> {
    crate::require_renderer(&window)?;
    let cache = Arc::clone(&state.cache);
    let resolved = tauri::async_runtime::spawn_blocking(move || {
        resolve_permalink_with(
            &permalink,
            |rejected| {
                cache.get_or_scrape(now_ms(), rejected, || scrape_client_id_with(fetch_text))
            },
            |url| fetch_text(url, FetchKind::Api),
        )
    })
    .await
    .map_err(|_| "SoundCloud permalink lookup failed".to_string())??;
    Ok(serde_json::json!({
        "kind": resolved.kind.as_str(),
        "id": resolved.id,
        "permalink": resolved.permalink,
        "url": format!("https://soundcloud.com/{}", resolved.permalink),
    }))
}

/// First path segments of SoundCloud pages that aren't users, as
/// in the JS `RESERVED_PATHS`.
const RESERVED_PATHS: &[&str] = &[
    "apps",
    "artists",
    "mixed-selections",
    "checkout",
    "community-guidelines",
    "connect",
    "creators",
    "discover",
    "embed",
    "feed",
    "for",
    "go",
    "help",
    "imprint",
    "jobs",
    "legal",
    "library",
    "login",
    "logout",
    "messages",
    "mobile",
    "notifications",
    "oauth",
    "pages",
    "people",
    "player",
    "popular",
    "premium",
    "press",
    "pro",
    "search",
    "settings",
    "signin",
    "signup",
    "stations",
    "stream",
    "tags",
    "terms-of-use",
    "upgrade",
    "upload",
    "you",
];
/// Pages below a user's page that still show the user, as in the
/// JS `USER_SUBPAGES`: `artist/tracks` is the user, not a track
/// named `tracks`.
const USER_SUBPAGES: &[&str] = &[
    "albums",
    "comments",
    "followers",
    "following",
    "likes",
    "popular-tracks",
    "reposts",
    "sets",
    "spotlight",
    "tracks",
];

/// What a permalink names, in api-v2's `kind` wording.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PermalinkKind {
    User,
    Track,
    Playlist,
}

impl PermalinkKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::User => "user",
            Self::Track => "track",
            Self::Playlist => "playlist",
        }
    }
}

/// A validated permalink: its kind and canonical lowercase path
/// (`artist`, `artist/track`, `artist/sets/name`).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Permalink {
    pub kind: PermalinkKind,
    pub path: String,
}

impl Permalink {
    /// The page address api-v2 resolves, as the JS built it from
    /// `WEB_URL` plus the encoded segments. The validated path
    /// holds only word characters, `-`, and `/`, so it needs no
    /// encoding of its own.
    pub fn web_url(&self) -> String {
        format!("https://soundcloud.com/{}", self.path)
    }

    /// The api-v2 `/resolve` request for this permalink, with the
    /// web-app client ID appended as the JS `api()` helper did.
    /// A client ID of any other shape is refused rather than sent.
    pub fn resolve_api_url(&self, client_id: &str) -> Result<String, String> {
        if !is_client_id(client_id) {
            return Err("SoundCloud client ID not found".to_string());
        }
        Ok(format!(
            "{API_ORIGIN}/resolve?url={}&client_id={client_id}",
            percent_encode(&self.web_url())
        ))
    }
}

/// `encodeURIComponent` for the one query value built here.
fn percent_encode(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char)
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

/// The JS `PERMALINK_PATTERN`, `^[\w-]{1,100}$`, at a given cap:
/// set names run to 255 in `PLAYLIST_PATH_PATTERN`, and track
/// slugs take the same cap here.
fn is_permalink_segment(segment: &str, max: usize) -> bool {
    (1..=max).contains(&segment.len())
        && segment
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

fn not_a_permalink() -> String {
    "That is not a SoundCloud user, track, or set permalink.".to_string()
}

/// Reads a permalink the external routes can carry: a bare user
/// permalink or `@`-prefixed all-digit one (the form
/// `parseChannelUrl` hands over), `user/track`, `user/sets/name`,
/// or a SoundCloud page URL (scheme optional, `www`/`m` hosts,
/// user subpages) for any of those. Paths are lowercased, as the
/// JS lowercased them. A bare number is already a user ID in the
/// JS, not a permalink, and says so instead of resolving to
/// whoever owns that digit permalink. Reserved first segments
/// (`discover`, `search`, ...) are SoundCloud's own pages, so
/// system playlists under them are refused like the JS refused
/// them as channels. The input is never echoed in an error: a
/// pasted URL may carry credentials.
pub fn parse_permalink(input: &str) -> Result<Permalink, String> {
    let value = input.trim();
    if value.is_empty() || value.bytes().any(|b| b <= b' ' || b == b'\\') {
        return Err(not_a_permalink());
    }
    // Reduce a page URL to its path; anything else stays as the
    // bare path it claims to be and is judged segment by segment.
    let path = if let Some((scheme, rest)) = value.split_once("://") {
        if !scheme.eq_ignore_ascii_case("https") && !scheme.eq_ignore_ascii_case("http") {
            return Err(not_a_permalink());
        }
        let (authority, path) = rest.split_once('/').unwrap_or((rest, ""));
        if !PAGE_HOSTS.contains(&authority.to_ascii_lowercase().as_str()) {
            return Err(not_a_permalink());
        }
        path
    } else if let Some((first, rest)) = value.split_once('/') {
        if PAGE_HOSTS.contains(&first.to_ascii_lowercase().as_str()) {
            rest
        } else {
            value
        }
    } else {
        value
    };
    let path = path.split(['?', '#']).next().unwrap_or_default();
    let segments: Vec<String> = path
        .to_ascii_lowercase()
        .split('/')
        .filter(|segment| !segment.is_empty())
        .map(str::to_string)
        .collect();
    let (user, rest) = match segments.split_first() {
        Some((user, rest)) => (user.strip_prefix('@').unwrap_or(user), rest),
        None => return Err(not_a_permalink()),
    };
    if !is_permalink_segment(user, 100)
        || RESERVED_PATHS.contains(&user)
        || (segments[0].starts_with('@') && !rest.is_empty())
    {
        return Err(not_a_permalink());
    }
    let user = user.to_string();
    match rest {
        [] => {
            if !segments[0].starts_with('@') && user.bytes().all(|b| b.is_ascii_digit()) {
                return Err(
                    "That is already a numeric SoundCloud user ID, not a permalink.".to_string(),
                );
            }
            Ok(Permalink {
                kind: PermalinkKind::User,
                path: user,
            })
        }
        [subpage] if USER_SUBPAGES.contains(&subpage.as_str()) => Ok(Permalink {
            kind: PermalinkKind::User,
            path: user,
        }),
        [track] if is_permalink_segment(track, 255) => Ok(Permalink {
            kind: PermalinkKind::Track,
            path: format!("{user}/{track}"),
        }),
        [sets, name] if sets == "sets" && is_permalink_segment(name, 255) => Ok(Permalink {
            kind: PermalinkKind::Playlist,
            path: format!("{user}/sets/{name}"),
        }),
        _ => Err(not_a_permalink()),
    }
}

/// A permalink resolved to the numeric ID the external routes
/// load by, with the canonical path it came from.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ResolvedPermalink {
    pub kind: PermalinkKind,
    pub id: String,
    pub permalink: String,
}

#[derive(Clone, Copy)]
enum TopField<'a> {
    Text(&'a str),
    Raw(&'a str),
}

/// One top-level field of a JSON object body: the string, number,
/// or boolean written for `key` at depth one, so a track's nested
/// `user.id` never stands in for the track's own. `None` when the
/// body is not an object or the field is absent or another type.
/// This reads only the three shapes `/resolve` answers need, in
/// place of a JSON dependency the standalone tests cannot link.
fn top_level_field<'a>(body: &'a str, key: &str) -> Option<TopField<'a>> {
    use TopField::*;
    let bytes = body.as_bytes();
    let mut i = 0;
    let skip_ws = |mut i: usize| {
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        i
    };
    // One JSON string starting at the quote; returns its raw
    // contents (escapes undecoded: the values read here, kinds
    // and digit IDs, never carry any) and the index past it.
    let read_string = |mut i: usize| -> Option<(&'a str, usize)> {
        if bytes.get(i) != Some(&b'"') {
            return None;
        }
        let start = i + 1;
        i = start;
        while i < bytes.len() {
            match bytes[i] {
                b'\\' => i += 2,
                b'"' => return Some((&body[start..i], i + 1)),
                _ => i += 1,
            }
        }
        None
    };
    // Skips one JSON value of any shape.
    fn skip_value(body: &str, mut i: usize) -> Option<usize> {
        let bytes = body.as_bytes();
        match *bytes.get(i)? {
            b'"' => {
                i += 1;
                while i < bytes.len() {
                    match bytes[i] {
                        b'\\' => i += 2,
                        b'"' => return Some(i + 1),
                        _ => i += 1,
                    }
                }
                None
            }
            b'{' | b'[' => {
                let mut depth = 0usize;
                while i < bytes.len() {
                    match bytes[i] {
                        b'"' => i = skip_value(body, i)?,
                        b'{' | b'[' => {
                            depth += 1;
                            i += 1;
                        }
                        b'}' | b']' => {
                            depth -= 1;
                            i += 1;
                            if depth == 0 {
                                return Some(i);
                            }
                        }
                        _ => i += 1,
                    }
                }
                None
            }
            _ => {
                while i < bytes.len() && !matches!(bytes[i], b',' | b'}' | b']') {
                    i += 1;
                }
                Some(i)
            }
        }
    }
    i = skip_ws(i);
    if bytes.get(i) != Some(&b'{') {
        return None;
    }
    i += 1;
    loop {
        i = skip_ws(i);
        if bytes.get(i) == Some(&b'}') {
            return None;
        }
        let (name, next) = read_string(i)?;
        i = skip_ws(next);
        if bytes.get(i) != Some(&b':') {
            return None;
        }
        i = skip_ws(i + 1);
        let end = skip_value(body, i)?;
        if name == key {
            let raw = body[i..end].trim();
            return Some(match read_string(i) {
                Some((text, _)) => Text(text),
                None => Raw(raw),
            });
        }
        i = skip_ws(end);
        match bytes.get(i) {
            Some(b',') => i += 1,
            _ => return None,
        }
    }
}

/// The resolved ID from one `/resolve` answer, checked against
/// the kind the permalink named. Mirrors the JS parsers: the
/// answer's `kind` must match, its `id` must be a SoundCloud
/// numeric ID (number or digit string, at most 20 digits), and a
/// private track or set is refused as the JS refused to list it.
/// A 404 is the JS `api()` null: the permalink names nothing.
pub fn parse_resolved(permalink: &Permalink, status: u16, body: &str) -> Result<String, String> {
    if status == 404 {
        return Err(format!(
            "SoundCloud has no {} at that permalink.",
            permalink.kind.as_str()
        ));
    }
    if !(200..300).contains(&status) {
        return Err(format!("SoundCloud returned HTTP {status}"));
    }
    if body.len() > MAX_RESOLVE_BYTES {
        return Err("SoundCloud response is too large".to_string());
    }
    let text_field = |key: &str| match top_level_field(body, key) {
        Some(TopField::Text(text)) => Some(text),
        _ => None,
    };
    let kind = text_field("kind").ok_or("SoundCloud returned an unreadable answer.")?;
    if kind != permalink.kind.as_str() {
        return Err(format!(
            "That permalink is a SoundCloud {kind}, not a {}.",
            permalink.kind.as_str()
        ));
    }
    let private = matches!(
        top_level_field(body, "public"),
        Some(TopField::Raw("false"))
    ) || text_field("sharing") == Some("private");
    if private && permalink.kind != PermalinkKind::User {
        return Err(format!(
            "That SoundCloud {} is private.",
            permalink.kind.as_str()
        ));
    }
    let id = match top_level_field(body, "id") {
        Some(TopField::Text(id)) | Some(TopField::Raw(id)) => id,
        None => "",
    };
    if (1..=20).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_digit()) {
        Ok(id.to_string())
    } else {
        Err("SoundCloud returned an unreadable answer.".to_string())
    }
}

/// Resolves one permalink to its numeric ID, mirroring the JS
/// `api()` round: ask with the cached client ID, and once more
/// with a fresh one when api-v2 rejects it (401/403). A second
/// rejection is reported as its HTTP status, not retried again.
/// `client_id` answers the cached or freshly scraped ID, taking
/// the rejected one; `fetch` returns the status and capped body
/// of one allowlisted api-v2 GET.
pub fn resolve_permalink_with(
    input: &str,
    mut client_id: impl FnMut(Option<&str>) -> Result<String, String>,
    mut fetch: impl FnMut(&str) -> Result<(u16, String), String>,
) -> Result<ResolvedPermalink, String> {
    let permalink = parse_permalink(input)?;
    let id = client_id(None)?;
    let (status, body) = fetch(&permalink.resolve_api_url(&id)?)?;
    let (status, body) = if matches!(status, 401 | 403) {
        let fresh = client_id(Some(&id))?;
        fetch(&permalink.resolve_api_url(&fresh)?)?
    } else {
        (status, body)
    };
    Ok(ResolvedPermalink {
        kind: permalink.kind,
        id: parse_resolved(&permalink, status, &body)?,
        permalink: permalink.path,
    })
}

/// The trending chart request the renderer plans
/// (`soundcloud_trending_plan` in the web crate): api-v2
/// `/mixed-selections`, the curated home rows, one linked page.
/// A continuation is the previous page's `next_href`; it must
/// stay on the api-v2 host and `/mixed-selections`, any client ID
/// baked into it is stripped, and the current ID is appended, so
/// a stale or foreign ID never rides along. The ID itself is
/// shape-checked and never echoed in an error.
pub fn trending_api_url(client_id: &str, continuation: Option<&str>) -> Result<String, String> {
    if !is_client_id(client_id) {
        return Err("SoundCloud client ID not found".to_string());
    }
    let base = match continuation {
        None => format!("{API_ORIGIN}/mixed-selections?limit=20&linked_partitioning=1"),
        Some(next) => trending_continuation_base(next)?,
    };
    let separator = if base.contains('?') { '&' } else { '?' };
    Ok(format!("{base}{separator}client_id={client_id}"))
}

/// A continuation `next_href` reduced to its ID-free base: the
/// api-v2 host and `/mixed-selections` only, baked-in client ID
/// stripped.
fn trending_continuation_base(next: &str) -> Result<String, String> {
    validate_fetch_url(next, FetchKind::Api)?;
    let (path, query) = next.split_once('?').unwrap_or((next, ""));
    if path != format!("{API_ORIGIN}/mixed-selections") {
        return Err("SoundCloud API path is not allowed".to_string());
    }
    let pairs: Vec<&str> = query
        .split('&')
        .filter(|pair| !pair.is_empty() && pair.split('=').next() != Some("client_id"))
        .collect();
    Ok(if pairs.is_empty() {
        path.to_string()
    } else {
        format!("{path}?{}", pairs.join("&"))
    })
}

/// Fetches one trending chart page with the cached client ID,
/// refreshing it once on a 401/403 exactly as
/// [`resolve_permalink_with`] and the renderer's `api()` round
/// do; a second rejection comes back as its status for the
/// caller to fold, never a loop. An invalid continuation is
/// refused before any client ID is asked for or fetched.
pub fn fetch_trending_with(
    continuation: Option<&str>,
    mut client_id: impl FnMut(Option<&str>) -> Result<String, String>,
    mut fetch: impl FnMut(&str) -> Result<(u16, String), String>,
) -> Result<(u16, String), String> {
    if let Some(next) = continuation {
        // Validate shape before touching the cache; the URL is
        // rebuilt with the real ID below.
        trending_continuation_base(next)?;
    }
    let id = client_id(None)?;
    let (status, body) = fetch(&trending_api_url(&id, continuation)?)?;
    let (status, body) = if matches!(status, 401 | 403) {
        let fresh = client_id(Some(&id))?;
        fetch(&trending_api_url(&fresh, continuation)?)?
    } else {
        (status, body)
    };
    if body.len() > MAX_RESOLVE_BYTES {
        return Err("SoundCloud response is too large".to_string());
    }
    Ok((status, body))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    const CLIENT_A: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    const CLIENT_B: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
    const HOME: &str = concat!(
        "<script src=\"https://a-v2.sndcdn.com/assets/1-early.js\"></script>",
        "<script crossorigin src=\"https://a-v2.sndcdn.com/assets/2-app.js\"></script>",
        "<script src=\"https://a-v2.sndcdn.com/assets/3-late.js\"></script>",
        "<script src=\"https://a-v2.sndcdn.com/assets/2-app.js\"></script>",
        "<script src='https://a-v2.sndcdn.com/assets/4-single.js'></script>",
        "<script src=\"https://evil.example.test/assets/5.js\"></script>",
        "<script src=\"https://a-v2.sndcdn.com.evil.example.test/assets/6.js\"></script>",
        "<script src=\"http://a-v2.sndcdn.com/assets/7.js\"></script>",
    );

    #[test]
    fn extracts_scripts_latest_first_deduplicated_allowlisted() {
        assert_eq!(
            extract_script_urls(HOME),
            [
                "https://a-v2.sndcdn.com/assets/3-late.js",
                "https://a-v2.sndcdn.com/assets/2-app.js",
                "https://a-v2.sndcdn.com/assets/1-early.js",
            ]
        );
        assert!(extract_script_urls("<p>no scripts</p>").is_empty());
        assert!(
            extract_script_urls("<script src=\"https://a-v2.sndcdn.com/assets/x.css\">").is_empty()
        );
        // A `data-src` (or any attribute ending in `src`) is not the
        // script source and must not shadow the real `src`.
        assert_eq!(
            extract_script_urls(concat!(
                "<script data-src=\"https://a-v2.sndcdn.com/assets/fake.js\"",
                " src=\"https://a-v2.sndcdn.com/assets/real.js\"></script>",
                "<script xsrc=\"https://a-v2.sndcdn.com/assets/fake2.js\"></script>",
            )),
            ["https://a-v2.sndcdn.com/assets/real.js"]
        );
        // Query strings are outside the JS pattern, and the scrape
        // list is capped latest first.
        assert!(extract_script_urls(
            "<script src=\"https://a-v2.sndcdn.com/assets/x.js?v=1\"></script>"
        )
        .is_empty());
        let many: String = (0..MAX_SCRIPTS + 8)
            .map(|n| format!("<script src=\"https://a-v2.sndcdn.com/assets/{n}.js\"></script>"))
            .collect();
        let capped = extract_script_urls(&many);
        assert_eq!(capped.len(), MAX_SCRIPTS);
        assert_eq!(
            capped[0],
            format!("https://a-v2.sndcdn.com/assets/{}.js", MAX_SCRIPTS + 7)
        );
    }

    #[test]
    fn parses_only_the_32_character_client_id() {
        assert_eq!(
            parse_client_id(&format!(
                "e={{client_id:\"{CLIENT_A}\",env:\"production\"}}"
            )),
            Some(CLIENT_A.to_string())
        );
        assert_eq!(
            parse_client_id(&format!("e={{client_id : \"{CLIENT_A}\"}}")),
            Some(CLIENT_A.to_string())
        );
        // The Google client ID shape is skipped, a later real one wins.
        assert_eq!(
            parse_client_id(&format!(
                "g={{client_id:\"984739005367.apps.googleusercontent.com\"}};e={{client_id:\"{CLIENT_B}\"}}"
            )),
            Some(CLIENT_B.to_string())
        );
        assert_eq!(parse_client_id("e={client_id:\"short\"}"), None);
        assert_eq!(
            parse_client_id(&format!("e={{client_id:\"{}a\"}}", "a".repeat(32))),
            None
        );
        assert_eq!(
            parse_client_id(&format!("e={{client_id:'{CLIENT_A}'}}")),
            None
        );
        assert_eq!(parse_client_id("nothing here"), None);
        // Tabs and newlines around the colon, non-ASCII text before
        // the match, and a truncated candidate at the very end.
        assert_eq!(
            parse_client_id(&format!("caf\u{e9} {{client_id\t:\n\"{CLIENT_A}\"}}")),
            Some(CLIENT_A.to_string())
        );
        assert_eq!(
            parse_client_id(&format!("e={{client_id:\"{CLIENT_A}")),
            None
        );
        assert_eq!(
            parse_client_id(&format!("e={{client_id:\"{}\"}}", &CLIENT_A[..31])),
            None
        );
    }

    #[test]
    fn scrape_reads_scripts_latest_first_and_stops_at_the_id() {
        let requested = RefCell::new(Vec::new());
        let id = scrape_client_id_with(|url, _kind| {
            requested.borrow_mut().push(url.to_string());
            Ok(match url {
                HOME_URL => (200, HOME.to_string()),
                "https://a-v2.sndcdn.com/assets/3-late.js" => (
                    200,
                    "g={client_id:\"984739005367.apps.googleusercontent.com\"}".to_string(),
                ),
                "https://a-v2.sndcdn.com/assets/2-app.js" => {
                    (200, format!("e={{client_id:\"{CLIENT_A}\"}}"))
                }
                _ => (404, String::new()),
            })
        })
        .unwrap();
        assert_eq!(id, CLIENT_A);
        // The early script, which also carries an ID shape in the
        // JS fixture, is never read.
        assert_eq!(
            requested.borrow().as_slice(),
            [
                HOME_URL,
                "https://a-v2.sndcdn.com/assets/3-late.js",
                "https://a-v2.sndcdn.com/assets/2-app.js",
            ]
        );
    }

    #[test]
    fn scrape_skips_failed_scripts_and_reports_the_js_errors() {
        let id = scrape_client_id_with(|url, _kind| match url {
            HOME_URL => Ok((200, HOME.to_string())),
            "https://a-v2.sndcdn.com/assets/3-late.js" => {
                Err("SoundCloud request failed".to_string())
            }
            "https://a-v2.sndcdn.com/assets/2-app.js" => Ok((500, String::new())),
            _ => Ok((200, format!("a={{client_id:\"{CLIENT_B}\"}}"))),
        })
        .unwrap();
        assert_eq!(id, CLIENT_B);

        // An oversized script is skipped like a failed one, even
        // when it carries the ID past the cap.
        let id = scrape_client_id_with(|url, _kind| match url {
            HOME_URL => Ok((200, HOME.to_string())),
            "https://a-v2.sndcdn.com/assets/3-late.js" => Ok((
                200,
                format!(
                    "{}a={{client_id:\"{CLIENT_A}\"}}",
                    "x".repeat(MAX_SCRIPT_BYTES)
                ),
            )),
            _ => Ok((200, format!("a={{client_id:\"{CLIENT_B}\"}}"))),
        })
        .unwrap();
        assert_eq!(id, CLIENT_B);

        assert_eq!(
            scrape_client_id_with(|_url, _kind| Ok((503, String::new()))),
            Err("SoundCloud returned HTTP 503".to_string())
        );
        assert_eq!(
            scrape_client_id_with(|url, _kind| Ok((
                200,
                if url == HOME_URL {
                    HOME.to_string()
                } else {
                    "no id".to_string()
                }
            ))),
            Err("SoundCloud client ID not found".to_string())
        );
        assert_eq!(
            scrape_client_id_with(|_url, _kind| Ok((200, "x".repeat(MAX_HOME_BYTES + 1)))),
            Err("SoundCloud home page is too large".to_string())
        );
    }

    #[test]
    fn cache_serves_fresh_rejects_stale_and_expires() {
        let cache = ClientIdCache::new();
        let scrapes = RefCell::new(0);
        let scrape = |id: &'static str| {
            let scrapes = &scrapes;
            move || {
                *scrapes.borrow_mut() += 1;
                Ok(id.to_string())
            }
        };
        assert_eq!(
            cache.get_or_scrape(1_000, None, scrape(CLIENT_A)),
            Ok(CLIENT_A.into())
        );
        // Fresh and not rejected: no new scrape.
        assert_eq!(
            cache.get_or_scrape(2_000, Some(CLIENT_B), scrape(CLIENT_B)),
            Ok(CLIENT_A.into())
        );
        assert_eq!(*scrapes.borrow(), 1);
        // The API rejected the cached ID: scrape again at once.
        assert_eq!(
            cache.get_or_scrape(3_000, Some(CLIENT_A), scrape(CLIENT_B)),
            Ok(CLIENT_B.into())
        );
        // Expired: scrape again even without a rejection.
        let later = 3_000 + CLIENT_ID_TTL_MS;
        assert_eq!(
            cache.get_or_scrape(later, None, scrape(CLIENT_A)),
            Ok(CLIENT_A.into())
        );
        assert_eq!(*scrapes.borrow(), 3);
        assert!(is_fresh(later, later - 1));
        cache.reset();
        assert_eq!(
            cache.get_or_scrape(later, None, scrape(CLIENT_B)),
            Ok(CLIENT_B.into())
        );
    }

    #[test]
    fn failed_scrape_keeps_the_old_entry_and_propagates() {
        let cache = ClientIdCache::new();
        assert_eq!(
            cache.get_or_scrape(0, None, || Ok(CLIENT_A.to_string())),
            Ok(CLIENT_A.into())
        );
        assert_eq!(
            cache.get_or_scrape(1, Some(CLIENT_A), || Err("boom".to_string())),
            Err("boom".to_string())
        );
        // Still cached for a caller that did not see it rejected.
        assert_eq!(
            cache.get_or_scrape(2, None, || Err("must not scrape".to_string())),
            Ok(CLIENT_A.into())
        );
        assert_eq!(
            ClientIdCache::new().get_or_scrape(0, None, || Ok("short".to_string())),
            Err("SoundCloud client ID not found".to_string())
        );
    }

    #[test]
    fn redirects_resolve_like_fetch_and_stay_revalidatable() {
        let current = "https://soundcloud.com/discover/charts?genre=rock";
        for (location, expected) in [
            ("https://www.soundcloud.com/", "https://www.soundcloud.com/"),
            ("/discover", "https://soundcloud.com/discover"),
            ("trending", "https://soundcloud.com/discover/trending"),
            (
                "?genre=pop",
                "https://soundcloud.com/discover/charts?genre=pop",
            ),
        ] {
            assert_eq!(
                resolve_redirect(current, location).as_deref(),
                Ok(expected),
                "{location}"
            );
        }
        assert_eq!(
            resolve_redirect(HOME_URL, "discover").as_deref(),
            Ok("https://soundcloud.com/discover")
        );
        assert_eq!(
            resolve_redirect("https://soundcloud.com", "?x=1").as_deref(),
            Ok("https://soundcloud.com/?x=1")
        );
        for location in [
            "",
            "//evil.example.test/",
            "http://soundcloud.com/",
            "#fragment",
        ] {
            assert!(resolve_redirect(current, location).is_err(), "{location}");
        }
        // An absolute target elsewhere resolves, then the caller's
        // allowlist check is what refuses to fetch it.
        let elsewhere = resolve_redirect(current, "https://evil.example.test/").unwrap();
        assert!(validate_fetch_url(&elsewhere, FetchKind::Page).is_err());
    }

    #[test]
    fn fetch_urls_are_allowlisted() {
        assert!(validate_fetch_url(HOME_URL, FetchKind::Page).is_ok());
        assert!(validate_fetch_url("https://soundcloud.com", FetchKind::Page).is_ok());
        assert!(validate_fetch_url("https://SOUNDCLOUD.COM/", FetchKind::Page).is_ok());
        assert!(validate_fetch_url("https://www.soundcloud.com/", FetchKind::Page).is_ok());
        // A query on a script URL passes validation (redirects may
        // add one); extraction from the page stays stricter.
        assert!(validate_fetch_url(
            "https://a-v2.sndcdn.com/assets/2-app.js?v=1",
            FetchKind::Script
        )
        .is_ok());
        assert!(
            validate_fetch_url("https://a-v2.sndcdn.com/assets/2-app.js", FetchKind::Script)
                .is_ok()
        );
        for (url, kind) in [
            ("http://soundcloud.com/", FetchKind::Page),
            ("https://soundcloud.com.evil.example.test/", FetchKind::Page),
            ("https://user:pass@soundcloud.com/", FetchKind::Page),
            ("https://soundcloud.com:8443/", FetchKind::Page),
            ("https://soundcloud.com./", FetchKind::Page),
            (
                "https://soundcloud.com\\@evil.example.test/",
                FetchKind::Page,
            ),
            ("https://soundcloud.com/#fragment", FetchKind::Page),
            (
                "https://a-v2.sndcdn.com/assets/2-app.js#fragment",
                FetchKind::Script,
            ),
            ("https://a-v2.sndcdn.com/assets/2-app.js", FetchKind::Page),
            ("https://soundcloud.com/assets/2-app.js", FetchKind::Script),
            ("https://a-v2.sndcdn.com/other/2-app.js", FetchKind::Script),
            (
                "https://a-v2.sndcdn.com/assets/../2-app.js",
                FetchKind::Script,
            ),
            (
                "https://a-v2.sndcdn.com/assets/2-app.js/extra",
                FetchKind::Script,
            ),
        ] {
            assert!(validate_fetch_url(url, kind).is_err(), "{url}");
        }
    }

    #[test]
    fn permalinks_parse_user_track_and_set() {
        for (input, kind, path) in [
            ("Artist", PermalinkKind::User, "artist"),
            ("@123", PermalinkKind::User, "123"),
            (
                "https://soundcloud.com/Artist/tracks?x=1",
                PermalinkKind::User,
                "artist",
            ),
            (
                "www.soundcloud.com/artist/sets/",
                PermalinkKind::User,
                "artist",
            ),
            (
                "https://m.soundcloud.com/artist/My-Track",
                PermalinkKind::Track,
                "artist/my-track",
            ),
            ("123/my-track", PermalinkKind::Track, "123/my-track"),
            (
                "https://soundcloud.com/artist/sets/Night-Mix#top",
                PermalinkKind::Playlist,
                "artist/sets/night-mix",
            ),
        ] {
            let parsed = parse_permalink(input).unwrap();
            assert_eq!((parsed.kind, parsed.path.as_str()), (kind, path), "{input}");
            assert_eq!(parsed.web_url(), format!("https://soundcloud.com/{path}"));
        }
        let set = parse_permalink("artist/sets/night-mix").unwrap();
        assert_eq!(
            set.resolve_api_url(CLIENT_A).unwrap(),
            format!(
                "https://api-v2.soundcloud.com/resolve?url=\
                 https%3A%2F%2Fsoundcloud.com%2Fartist%2Fsets%2Fnight-mix\
                 &client_id={CLIENT_A}"
            )
        );
        assert!(set.resolve_api_url("short").is_err());
    }

    #[test]
    fn permalinks_refuse_what_the_js_refused() {
        // A bare number is an ID already, and says so.
        assert!(parse_permalink("123")
            .unwrap_err()
            .contains("numeric SoundCloud user ID"));
        for input in [
            "",
            "discover",
            "https://soundcloud.com/discover/sets/stations",
            "search/artist",
            "https://evil.example.test/artist",
            "https://soundcloud.com.evil.example.test/artist",
            "https://user:pass@soundcloud.com/artist",
            "https://soundcloud.com:8443/artist",
            "ftp://soundcloud.com/artist",
            "artist/track/extra",
            "artist/albums/name",
            "artist/sets/name/extra",
            "artist/../discover",
            "art ist",
            "@@artist",
            "@artist/track-name/extra",
        ] {
            assert!(parse_permalink(input).is_err(), "{input}");
        }
        // The `@` marker belongs to a lone channel permalink;
        // track and set paths never carry it.
        assert!(parse_permalink("@artist/track").is_err());
    }

    #[test]
    fn resolved_answers_check_kind_id_and_privacy() {
        let track = parse_permalink("artist/my-track").unwrap();
        // The nested user ID never stands in for the track's.
        assert_eq!(
            parse_resolved(
                &track,
                200,
                r#"{"user":{"id":7,"kind":"user"},"kind":"track","id":42,"sharing":"public"}"#
            ),
            Ok("42".to_string())
        );
        assert_eq!(
            parse_resolved(&track, 200, r#"{"kind":"track","id":"42"}"#),
            Ok("42".to_string())
        );
        assert!(parse_resolved(&track, 404, "")
            .unwrap_err()
            .contains("no track"));
        assert_eq!(
            parse_resolved(&track, 500, ""),
            Err("SoundCloud returned HTTP 500".to_string())
        );
        assert!(parse_resolved(&track, 200, r#"{"kind":"user","id":42}"#)
            .unwrap_err()
            .contains("is a SoundCloud user, not a track"));
        assert!(parse_resolved(
            &track,
            200,
            r#"{"kind":"track","id":42,"sharing":"private"}"#
        )
        .unwrap_err()
        .contains("private"));
        let set = parse_permalink("artist/sets/night-mix").unwrap();
        assert!(parse_resolved(
            &set,
            200,
            r#"{"kind":"playlist","id":9,"public":false,"tracks":[{"id":1}]}"#
        )
        .unwrap_err()
        .contains("private"));
        // A user's own `public` flag is not the JS privacy check.
        let user = parse_permalink("artist").unwrap();
        assert_eq!(
            parse_resolved(&user, 200, r#"{"kind":"user","id":7,"public":false}"#),
            Ok("7".to_string())
        );
        for body in [
            "not json",
            r#"{"kind":"track"}"#,
            r#"{"kind":"track","id":-1}"#,
            r#"{"kind":"track","id":1.5}"#,
            r#"{"kind":"track","id":123456789012345678901}"#,
            r#"[{"kind":"track","id":42}]"#,
        ] {
            assert!(parse_resolved(&track, 200, body).is_err(), "{body}");
        }
    }

    #[test]
    fn resolve_retries_once_with_a_fresh_client_id() {
        let asked = RefCell::new(Vec::new());
        let fetched = RefCell::new(Vec::new());
        let resolved = resolve_permalink_with(
            "https://soundcloud.com/Artist",
            |rejected| {
                asked.borrow_mut().push(rejected.map(str::to_string));
                Ok(if rejected.is_some() {
                    CLIENT_B.into()
                } else {
                    CLIENT_A.into()
                })
            },
            |url| {
                fetched.borrow_mut().push(url.to_string());
                Ok(if url.contains(CLIENT_A) {
                    (403, String::new())
                } else {
                    (200, r#"{"kind":"user","id":7}"#.to_string())
                })
            },
        )
        .unwrap();
        assert_eq!(
            resolved,
            ResolvedPermalink {
                kind: PermalinkKind::User,
                id: "7".into(),
                permalink: "artist".into(),
            }
        );
        assert_eq!(
            asked.borrow().as_slice(),
            [None, Some(CLIENT_A.to_string())]
        );
        assert_eq!(fetched.borrow().len(), 2);

        // A second rejection is the honest HTTP error, not a loop.
        let attempts = RefCell::new(0);
        assert_eq!(
            resolve_permalink_with(
                "artist",
                |_| Ok(CLIENT_A.into()),
                |_| {
                    *attempts.borrow_mut() += 1;
                    Ok((401, String::new()))
                },
            ),
            Err("SoundCloud returned HTTP 401".to_string())
        );
        assert_eq!(*attempts.borrow(), 2);

        // An invalid permalink never reaches the client ID or API.
        assert!(resolve_permalink_with(
            "discover",
            |_| Err("must not ask".to_string()),
            |_| Err("must not fetch".to_string()),
        )
        .is_err());
    }

    #[test]
    fn api_fetch_urls_are_allowlisted() {
        assert!(validate_fetch_url(
            "https://api-v2.soundcloud.com/resolve?url=x&client_id=y",
            FetchKind::Api
        )
        .is_ok());
        assert!(
            validate_fetch_url("https://api-v2.soundcloud.com/users/123", FetchKind::Api).is_ok()
        );
        // The renderer's trending chart, first page and
        // continuation alike.
        assert!(validate_fetch_url(
            "https://api-v2.soundcloud.com/mixed-selections?limit=20",
            FetchKind::Api
        )
        .is_ok());
        assert!(validate_fetch_url(
            "https://api-v2.soundcloud.com/mixed-selections?offset=20&client_id=y",
            FetchKind::Api
        )
        .is_ok());
        for url in [
            "https://api-v2.soundcloud.com/mixed-selections/top",
            "https://api-v2.soundcloud.com.evil.example.test/mixed-selections",
            "https://user@api-v2.soundcloud.com/mixed-selections",
            "https://api-v2.soundcloud.com:8443/mixed-selections",
            "http://api-v2.soundcloud.com/mixed-selections",
            "https://api-v2.soundcloud.com/search/tracks?q=x",
            "https://api-v2.soundcloud.com/users/abc",
            "https://api-v2.soundcloud.com/users/123/tracks",
            "https://soundcloud.com/resolve?url=x",
            "http://api-v2.soundcloud.com/resolve?url=x",
        ] {
            assert!(validate_fetch_url(url, FetchKind::Api).is_err(), "{url}");
        }
    }

    #[test]
    fn trending_url_matches_the_renderer_plan_and_strips_baked_ids() {
        assert_eq!(
            trending_api_url(CLIENT_A, None).unwrap(),
            format!(
                "https://api-v2.soundcloud.com/mixed-selections?limit=20\
                 &linked_partitioning=1&client_id={CLIENT_A}"
            )
        );
        // A continuation's baked-in ID is replaced, never doubled.
        let next = format!(
            "https://api-v2.soundcloud.com/mixed-selections?offset=20&client_id={CLIENT_B}"
        );
        let url = trending_api_url(CLIENT_A, Some(&next)).unwrap();
        assert_eq!(
            url,
            format!(
                "https://api-v2.soundcloud.com/mixed-selections?offset=20&client_id={CLIENT_A}"
            )
        );
        assert!(!url.contains(CLIENT_B));
        // Off-host, off-path, and malformed IDs are refused
        // without echoing the ID or the continuation.
        for bad in [
            "https://evil.example.test/charts?offset=20",
            "https://api-v2.soundcloud.com/search/tracks?q=x",
            "https://api-v2.soundcloud.com/mixed-selections/top",
        ] {
            let error = trending_api_url(CLIENT_A, Some(bad)).unwrap_err();
            assert!(
                !error.contains(CLIENT_A) && !error.contains("evil"),
                "{error}"
            );
        }
        assert!(trending_api_url("short", None).is_err());
    }

    #[test]
    fn trending_retries_once_through_the_cache_on_rejection() {
        // The real cache: first scrape is cached, the trending
        // 403 forces one re-scrape with the rejected ID, and the
        // fresh ID is then served from cache.
        let cache = ClientIdCache::new();
        let scrapes = RefCell::new(0);
        let fetched = RefCell::new(Vec::new());
        let client_id = |rejected: Option<&str>| {
            cache.get_or_scrape(1_000, rejected, || {
                *scrapes.borrow_mut() += 1;
                Ok(if *scrapes.borrow() == 1 {
                    CLIENT_A.into()
                } else {
                    CLIENT_B.into()
                })
            })
        };
        let (status, body) = fetch_trending_with(None, client_id, |url| {
            fetched.borrow_mut().push(url.to_string());
            Ok(if url.contains(CLIENT_A) {
                (403, String::new())
            } else {
                (200, r#"{"collection":[]}"#.to_string())
            })
        })
        .unwrap();
        assert_eq!((status, body.as_str()), (200, r#"{"collection":[]}"#));
        assert_eq!(*scrapes.borrow(), 2);
        assert_eq!(fetched.borrow().len(), 2);
        assert!(fetched.borrow()[1].contains(CLIENT_B));

        // A second rejection is returned as its status, not a loop.
        let attempts = RefCell::new(0);
        let (status, _) = fetch_trending_with(
            None,
            |_| Ok(CLIENT_A.into()),
            |_| {
                *attempts.borrow_mut() += 1;
                Ok((401, String::new()))
            },
        )
        .unwrap();
        assert_eq!(status, 401);
        assert_eq!(*attempts.borrow(), 2);

        // An invalid continuation never asks for an ID or fetches.
        assert!(fetch_trending_with(
            Some("https://evil.example.test/charts"),
            |_| Err("must not ask".to_string()),
            |_| Err("must not fetch".to_string()),
        )
        .is_err());
    }

    #[test]
    fn client_id_never_reaches_debug_or_errors() {
        let cached = CachedClientId {
            id: CLIENT_A.to_string(),
            fetched_at_ms: 1,
        };
        let debug = format!("{cached:?}");
        assert!(debug.contains("<redacted>") && !debug.contains(CLIENT_A));
    }
}

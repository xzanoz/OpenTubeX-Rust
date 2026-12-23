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
//! `soundcloud_client_id` to `generate_handler!`. The renderer
//! passes `rejected` (the ID api-v2 just answered 401/403 for, or
//! `null`) and appends the returned ID as the `client_id` query
//! parameter, exactly as the JS `api()` helper does. The ID is the
//! public web-app identifier every visitor's browser receives, not
//! an account credential; it is still never logged or echoed in an
//! error, and [`CachedClientId`]'s `Debug` is redacted.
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

/// Which allowlist a fetch must satisfy.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FetchKind {
    Page,
    Script,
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
    };
    if !allowed {
        return Err("SoundCloud URL host is not allowed".to_string());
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
    pub fn client_id_blocking(&self, rejected: Option<&str>) -> Result<String, String> {
        self.cache
            .get_or_scrape(now_ms(), rejected, || scrape_client_id_with(fetch_text))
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
    state: tauri::State<'_, SoundCloudState>,
    rejected: Option<String>,
) -> Result<String, String> {
    let cache = Arc::clone(&state.cache);
    tauri::async_runtime::spawn_blocking(move || {
        cache.get_or_scrape(now_ms(), rejected.as_deref(), || {
            scrape_client_id_with(fetch_text)
        })
    })
    .await
    .map_err(|_| "SoundCloud client ID lookup failed".to_string())?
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
}

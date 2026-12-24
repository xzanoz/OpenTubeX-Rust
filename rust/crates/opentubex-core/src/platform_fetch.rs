//! Port of `src/renderer/helpers/platformFetch.js`: how the app
//! requests the pages and APIs of a platform, and the error state
//! of a failed request.
//!
//! Caller boundary: the actual fetch (`appFetch`, the Electron
//! `fetchRumblePage`, the mobile `fetchMobileRumblePage`), abort
//! signals, `Response` construction, and opening the browser-check
//! browser stay with the caller. It resolves the build-time
//! `process.env.IS_NATIVE` / `IS_ELECTRON` flags and the platform
//! metadata (`findPlatformMetadata`: `sessionFetch`, `browserCheck`)
//! to the booleans below; a missing platform is `None`. The cases
//! in `tests/unit/platform-fetch.test.mjs` are mirrored below.
//!
//! It also plans the anonymous trending/home first pages of
//! SoundCloud, PeerTube, and Rumble as pure, validated URLs: the
//! host and path are allowlisted per platform and nothing here
//! touches the network, so the caller can hand a plan to its
//! fetch route (or re-check a URL with
//! [`is_trending_fetch_url`]) without trusting where a
//! continuation came from. SoundCloud and Rumble have no trending
//! list in their JS modules, so their plans follow the shapes
//! those modules already request (api-v2 lists in
//! `src/platforms/soundcloud.js`, plain pages in
//! `src/platforms/rumble.js`); PeerTube's follows `search` in
//! `src/platforms/peertube.js` on its public video list.

/// Which fetch a platform's pages and APIs go through.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlatformFetchRoute {
    /// `appFetch`, in the renderer.
    AppFetch,
    /// `fetchSessionPage`: outside the renderer, in the session of
    /// the main process or the mobile helpers, which only load
    /// Rumble's pages.
    SessionPage,
}

/// `getPlatformFetch`: session fetch only on native builds, for
/// platforms whose metadata asks for it.
pub fn platform_fetch_route(is_native: bool, session_fetch: Option<bool>) -> PlatformFetchRoute {
    if is_native && session_fetch == Some(true) {
        PlatformFetchRoute::SessionPage
    } else {
        PlatformFetchRoute::AppFetch
    }
}

/// Which bridge loads a session page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionPageLoader {
    /// `window.ftElectron.fetchRumblePage`.
    Electron,
    /// `fetchMobileRumblePage` from `ytDlp.js`, loaded dynamically.
    Mobile,
}

pub fn session_page_loader(is_electron: bool) -> SessionPageLoader {
    if is_electron {
        SessionPageLoader::Electron
    } else {
        SessionPageLoader::Mobile
    }
}

/// Where a session-page load stands when its request aborts. The
/// main process and the mobile helpers can't cancel a page they
/// load, and give up on it after their own time limit; an aborted
/// request stops waiting for it right away.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionFetchPhase {
    /// The mobile bridge module is still loading.
    LoadingBridge,
    /// The page load was handed to the bridge.
    WaitingForPage,
    /// The page arrived.
    Settled,
}

/// What an abort does in each phase: before the bridge loads, the
/// page is never requested; while waiting, waiting stops at once
/// (the load itself runs on); after settling, nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AbortOutcome {
    RejectWithoutRequesting,
    RejectWhileWaiting,
    Ignore,
}

pub fn abort_outcome(phase: SessionFetchPhase) -> AbortOutcome {
    match phase {
        SessionFetchPhase::LoadingBridge => AbortOutcome::RejectWithoutRequesting,
        SessionFetchPhase::WaitingForPage => AbortOutcome::RejectWhileWaiting,
        SessionFetchPhase::Settled => AbortOutcome::Ignore,
    }
}

/// The `Response` a loaded session page becomes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionPageResponse {
    pub status: u16,
    /// `page.text || null`: responses without content, like 204,
    /// can't have a body, and neither can an empty text.
    pub body: Option<String>,
    pub headers: Vec<(&'static str, &'static str)>,
}

pub fn session_page_response(status: u16, text: &str, challenge: bool) -> SessionPageResponse {
    let mut headers = vec![("Content-Type", "text/html")];
    if challenge {
        // Cloudflare's check reaches the platform as the header it
        // answers with.
        headers.push(("cf-mitigated", "challenge"));
    }
    SessionPageResponse {
        status,
        body: if text.is_empty() {
            None
        } else {
            Some(text.to_string())
        },
        headers,
    }
}

/// A `PlatformBrowserCheckError`, reduced to what this module
/// reads: the platform it failed on. Any other error is `None`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BrowserCheckError<'a> {
    pub platform: &'a str,
    pub url: &'a str,
}

/// `canPassBrowserCheck`: only native builds, only a browser-check
/// error, and only platforms whose metadata offers a browser to
/// pass it in.
pub fn can_pass_browser_check(
    is_native: bool,
    error: Option<BrowserCheckError<'_>>,
    browser_check: Option<bool>,
) -> bool {
    is_native && error.is_some() && browser_check == Some(true)
}

/// The tone of a failed platform request's error state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorTone {
    Error,
    Neutral,
}

/// `platformErrorAppearance`: the tone and icon of the error state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ErrorAppearance {
    pub tone: ErrorTone,
    pub icon: [&'static str; 2],
}

pub fn platform_error_appearance(not_found: bool, can_pass: bool) -> ErrorAppearance {
    if not_found {
        ErrorAppearance {
            tone: ErrorTone::Neutral,
            icon: ["fas", "link-slash"],
        }
    } else if can_pass {
        ErrorAppearance {
            tone: ErrorTone::Neutral,
            icon: ["fas", "shield-halved"],
        }
    } else {
        ErrorAppearance {
            tone: ErrorTone::Error,
            icon: ["fas", "circle-exclamation"],
        }
    }
}

/// Which bridge lets the user pass a browser check.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BrowserCheckBridge {
    /// `window.ftElectron.passRumbleChallenge(url)`.
    Electron,
    /// `passMobileRumbleChallenge(url)` from `ytDlp.js`.
    Mobile,
}

/// What `passBrowserCheck` decides.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PassBrowserCheckPlan {
    /// Open the check browser through this bridge; it settles once
    /// the user passed it or closed the browser.
    Start(BrowserCheckBridge),
    /// A check is already open: share its promise. Pages that hit
    /// the check meanwhile share it.
    SharePending,
}

/// The `pendingBrowserCheck` promise, as state.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct BrowserCheckGate {
    pending: bool,
}

impl BrowserCheckGate {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn pass(&mut self, is_electron: bool) -> PassBrowserCheckPlan {
        if self.pending {
            return PassBrowserCheckPlan::SharePending;
        }
        self.pending = true;
        PassBrowserCheckPlan::Start(if is_electron {
            BrowserCheckBridge::Electron
        } else {
            BrowserCheckBridge::Mobile
        })
    }

    /// The `finally`: the next check opens a fresh browser.
    pub fn finish(&mut self) {
        self.pending = false;
    }
}

/// A platform with an anonymous trending/home list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrendingPlatform {
    SoundCloud,
    PeerTube,
    Rumble,
}

/// One planned trending/home page load. `url` is allowlisted for
/// its platform (see [`is_trending_fetch_url`]) and carries no
/// credential: SoundCloud's `client_id` is the shell's to add at
/// fetch time, which `needs_shell_client_id` flags, and a
/// continuation that arrived with one has it stripped.
/// `session_fetch` is the platform metadata flag the caller feeds
/// to [`platform_fetch_route`] with its build's `is_native`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrendingFetchPlan {
    pub platform: TrendingPlatform,
    pub url: String,
    pub session_fetch: bool,
    pub needs_shell_client_id: bool,
}

fn trending_plan(platform: TrendingPlatform, url: String) -> TrendingFetchPlan {
    TrendingFetchPlan {
        platform,
        url,
        session_fetch: platform == TrendingPlatform::Rumble,
        needs_shell_client_id: platform == TrendingPlatform::SoundCloud,
    }
}

/// Characters a planned URL never carries: the JS `URL` parser
/// would encode or reinterpret them, so a continuation holding
/// one is not the server-issued address it claims to be.
fn has_url_hazard(url: &str) -> bool {
    url.bytes().any(|byte| {
        byte <= b' ' || byte == 0x7f || matches!(byte, b'#' | b'\\' | b'"' | b'<' | b'>' | b'`')
    })
}

/// `url` with every `key` query parameter removed.
fn strip_query_param(url: &str, key: &str) -> String {
    let Some((base, query)) = url.split_once('?') else {
        return url.to_owned();
    };
    let pairs: Vec<&str> = query
        .split('&')
        .filter(|pair| !pair.is_empty() && pair.split('=').next() != Some(key))
        .collect();
    if pairs.is_empty() {
        base.to_owned()
    } else {
        format!("{base}?{}", pairs.join("&"))
    }
}

/// `url` with one query parameter set, replacing any earlier
/// value, as `searchParams.set` in soundcloud.js does. Values
/// here are plain digits, so no encoding is needed.
fn set_query_param(url: &str, key: &str, value: &str) -> String {
    let stripped = strip_query_param(url, key);
    let separator = if stripped.contains('?') { '&' } else { '?' };
    format!("{stripped}{separator}{key}={value}")
}

/// SoundCloud's trending home: api-v2 `/mixed-selections`, the
/// curated rows soundcloud.com renders on its own home (the old
/// `/charts` list answers 404 live, 24 Dec 2026), planned the
/// way `listPage` in soundcloud.js plans a list. The first page
/// is fixed; `continuation` is the previous page's `next_href`,
/// which must stay on the API origin and the `/mixed-selections`
/// path (`nextPageUrl`), with the page size re-applied
/// and any baked-in `client_id` stripped. Anything else is its
/// `Invalid SoundCloud continuation` error.
pub fn soundcloud_trending_plan(continuation: Option<&str>) -> Result<TrendingFetchPlan, String> {
    use crate::soundcloud_path as sc;

    let url = match continuation {
        None => format!(
            "{}/mixed-selections?limit={}&linked_partitioning=1",
            sc::API_ORIGIN,
            sc::PAGE_SIZE
        ),
        Some(next) if !has_url_hazard(next) && sc::is_next_page_url(next, "/mixed-selections") => {
            let url = strip_query_param(next, "client_id");
            let url = set_query_param(&url, "limit", &sc::PAGE_SIZE.to_string());
            set_query_param(&url, "linked_partitioning", "1")
        }
        Some(_) => return Err("Invalid SoundCloud continuation".to_owned()),
    };
    Ok(trending_plan(TrendingPlatform::SoundCloud, url))
}

/// PeerTube's trending home: the public video list sorted
/// `-trending`, NSFW excluded and paged by offset, as `search`
/// in peertube.js requests its lists. `server_hostname` is the
/// host the caller resolved from the user's chosen instance or
/// search server; an absent or invalid one (a local name, an IP,
/// another platform's host in `other_platform_hosts`, or the
/// SepiaSearch search index itself, which has no instance video
/// list and answers 400) falls back to the default instance
/// tilvids.com, and a foreign
/// continuation restarts at offset 0, as `offset` does.
pub fn peertube_trending_plan(
    server_hostname: Option<&str>,
    other_platform_hosts: &[&str],
    continuation: Option<&str>,
) -> TrendingFetchPlan {
    use crate::peertube as pt;

    let url = format!(
        "https://{}/api/v1/videos?start={}&count={}&sort=-trending&nsfw=false",
        match pt::effective_search_server(server_hostname, other_platform_hosts).as_str() {
            host if host != pt::DEFAULT_SEARCH_SERVER => host.to_owned(),
            _ => "tilvids.com".to_owned(),
        },
        pt::offset(continuation),
        pt::PAGE_SIZE
    );
    trending_plan(TrendingPlatform::PeerTube, url)
}

/// Rumble's trending home: its front page, loaded through the
/// session route like its other pages in rumble.js.
/// `continuation` is the previous page's page number; `None` is
/// page 1, and a foreign continuation plans nothing, as
/// `pageNumber` decides.
pub fn rumble_trending_plan(continuation: Option<&str>) -> Option<TrendingFetchPlan> {
    use crate::rumble_parse_helpers as rum;

    let page = rum::page_number(continuation)?;
    let url = if page > 1 {
        format!("{}/?page={page}", rum::ORIGIN)
    } else {
        format!("{}/", rum::ORIGIN)
    };
    Some(trending_plan(TrendingPlatform::Rumble, url))
}

/// Whether `url` is exactly a trending/home address this module
/// plans for `platform`: https, the allowlisted host, and the
/// allowlisted path, with no credentials, port, fragment, or
/// `client_id`. PeerTube instances have no fixed host, so theirs
/// must validate as an instance host against
/// `other_platform_hosts`, and its query must be the canonical
/// trending one; SoundCloud's query is server-issued through
/// `next_href`, so only its host, path, and the absence of a
/// `client_id` are pinned.
pub fn is_trending_fetch_url(
    platform: TrendingPlatform,
    url: &str,
    other_platform_hosts: &[&str],
) -> bool {
    if has_url_hazard(url) {
        return false;
    }
    match platform {
        TrendingPlatform::SoundCloud => {
            let Some(rest) = url.strip_prefix(crate::soundcloud_path::API_ORIGIN) else {
                return false;
            };
            let Some(query) = rest
                .strip_prefix("/mixed-selections")
                .and_then(|tail| tail.strip_prefix('?'))
            else {
                return false;
            };
            !query.is_empty()
                && query
                    .split('&')
                    .all(|pair| !pair.is_empty() && pair.split('=').next() != Some("client_id"))
        }
        TrendingPlatform::PeerTube => {
            let Some(rest) = url.strip_prefix("https://") else {
                return false;
            };
            let Some((host, tail)) = rest.split_once('/') else {
                return false;
            };
            if crate::peertube::peer_tube_host(host, other_platform_hosts).as_deref() != Some(host)
            {
                return false;
            }
            let Some(query) = tail.strip_prefix("api/v1/videos?") else {
                return false;
            };
            let mut pairs = query.split('&');
            let start = pairs.next().and_then(|pair| pair.strip_prefix("start="));
            start.is_some_and(|value| {
                !value.is_empty()
                    && value.len() <= 7
                    && value.bytes().all(|byte| byte.is_ascii_digit())
            }) && pairs.next() == Some("count=20")
                && pairs.next() == Some("sort=-trending")
                && pairs.next() == Some("nsfw=false")
                && pairs.next().is_none()
        }
        TrendingPlatform::Rumble => {
            let origin = crate::rumble_parse_helpers::ORIGIN;
            if url == format!("{origin}/") {
                return true;
            }
            let Some(page) = url
                .strip_prefix(origin)
                .and_then(|tail| tail.strip_prefix("/?page="))
            else {
                return false;
            };
            // Canonical page numbers only: no leading zeros.
            crate::rumble_parse_helpers::page_number(Some(page))
                .is_some_and(|number| number.to_string() == page)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Mirrors tests/unit/platform-fetch.test.mjs: Rumble loads pages
    // in a session and offers its browser check; Twitch and RSS do
    // neither, so their metadata flags arrive as false.
    #[test]
    fn only_session_platforms_fetch_outside_the_renderer() {
        assert_eq!(
            platform_fetch_route(true, Some(true)),
            PlatformFetchRoute::SessionPage
        );
        assert_eq!(
            platform_fetch_route(true, Some(false)),
            PlatformFetchRoute::AppFetch
        );
        assert_eq!(
            platform_fetch_route(true, None),
            PlatformFetchRoute::AppFetch
        );
        assert_eq!(
            platform_fetch_route(false, Some(true)),
            PlatformFetchRoute::AppFetch
        );
    }

    #[test]
    fn only_platforms_with_a_browser_offer_to_pass_checks() {
        let rumble = Some(BrowserCheckError {
            platform: "rumble",
            url: "https://rumble.com/c/Example",
        });
        assert!(can_pass_browser_check(true, rumble, Some(true)));
        assert!(!can_pass_browser_check(true, rumble, Some(false)));
        assert!(!can_pass_browser_check(true, rumble, None));
        assert!(!can_pass_browser_check(false, rumble, Some(true)));
        assert!(!can_pass_browser_check(true, None, Some(true)));
    }

    #[test]
    fn aborting_stops_waiting_without_cancelling_the_load() {
        assert_eq!(
            abort_outcome(SessionFetchPhase::LoadingBridge),
            AbortOutcome::RejectWithoutRequesting
        );
        assert_eq!(
            abort_outcome(SessionFetchPhase::WaitingForPage),
            AbortOutcome::RejectWhileWaiting
        );
        assert_eq!(
            abort_outcome(SessionFetchPhase::Settled),
            AbortOutcome::Ignore
        );
    }

    #[test]
    fn session_page_becomes_a_response() {
        let page = session_page_response(200, "<html></html>", false);
        assert_eq!(page.status, 200);
        assert_eq!(page.body.as_deref(), Some("<html></html>"));
        assert_eq!(page.headers, vec![("Content-Type", "text/html")]);

        let check = session_page_response(403, "Just a moment...", true);
        assert_eq!(check.status, 403);
        assert!(check.headers.contains(&("cf-mitigated", "challenge")));

        assert_eq!(session_page_response(204, "", false).body, None);
    }

    #[test]
    fn error_appearance_by_cause() {
        assert_eq!(
            platform_error_appearance(true, true).icon,
            ["fas", "link-slash"]
        );
        assert_eq!(
            platform_error_appearance(false, true),
            ErrorAppearance {
                tone: ErrorTone::Neutral,
                icon: ["fas", "shield-halved"],
            }
        );
        assert_eq!(
            platform_error_appearance(false, false),
            ErrorAppearance {
                tone: ErrorTone::Error,
                icon: ["fas", "circle-exclamation"],
            }
        );
    }

    #[test]
    fn browser_checks_are_shared_while_open() {
        let mut gate = BrowserCheckGate::new();
        assert_eq!(
            gate.pass(true),
            PassBrowserCheckPlan::Start(BrowserCheckBridge::Electron)
        );
        assert_eq!(gate.pass(false), PassBrowserCheckPlan::SharePending);
        gate.finish();
        assert_eq!(
            gate.pass(false),
            PassBrowserCheckPlan::Start(BrowserCheckBridge::Mobile)
        );
    }

    const OTHER_HOSTS: &[&str] = &["youtube.com", "youtu.be", "rumble.com", "soundcloud.com"];

    #[test]
    fn soundcloud_trending_stays_on_the_mixed_selections_list() {
        let first = soundcloud_trending_plan(None).unwrap();
        assert_eq!(
            first.url,
            "https://api-v2.soundcloud.com/mixed-selections?limit=20&linked_partitioning=1"
        );
        assert!(first.needs_shell_client_id);
        assert!(!first.session_fetch);

        // A server-issued next page keeps its offset, loses any
        // baked-in client ID, and gets the page size re-applied.
        let next = soundcloud_trending_plan(Some(
            "https://api-v2.soundcloud.com/mixed-selections?offset=20&client_id=secret&limit=5",
        ))
        .unwrap();
        assert_eq!(
            next.url,
            "https://api-v2.soundcloud.com/mixed-selections?offset=20&limit=20&linked_partitioning=1"
        );

        for foreign in [
            "https://evil.example/charts?offset=20",
            "https://api-v2.soundcloud.com.evil.example/charts?offset=20",
            "https://api-v2.soundcloud.com@evil.example/charts?offset=20",
            "http://api-v2.soundcloud.com/charts?offset=20",
            "https://api-v2.soundcloud.com/search/tracks?q=x",
            "https://api-v2.soundcloud.com/mixed-selections/../search/tracks",
            "https://api-v2.soundcloud.com/mixed-selections?offset=20#frag",
        ] {
            assert_eq!(
                soundcloud_trending_plan(Some(foreign)),
                Err("Invalid SoundCloud continuation".to_owned()),
                "{foreign}"
            );
        }
    }

    #[test]
    fn peertube_trending_falls_back_to_default_instance() {
        let first = peertube_trending_plan(None, OTHER_HOSTS, None);
        assert_eq!(
            first.url,
            "https://tilvids.com/api/v1/videos?start=0&count=20&sort=-trending&nsfw=false"
        );
        assert!(!first.needs_shell_client_id);
        assert!(!first.session_fetch);

        let chosen = peertube_trending_plan(Some("videos.example.org"), OTHER_HOSTS, Some("40"));
        assert_eq!(
            chosen.url,
            "https://videos.example.org/api/v1/videos?start=40&count=20&sort=-trending&nsfw=false"
        );

        // Local names, IPs, ports, and other platforms are not
        // instances; a foreign continuation restarts at 0.
        for host in [
            "localhost",
            "nas.local",
            "127.0.0.1",
            "videos.example.org:8443",
            "youtube.com",
            "www.rumble.com",
        ] {
            let plan = peertube_trending_plan(Some(host), OTHER_HOSTS, Some("next"));
            assert!(plan.url.starts_with("https://tilvids.com/"), "{host}");
            assert!(plan.url.contains("start=0"), "{host}");
        }
    }

    #[test]
    fn rumble_trending_is_the_front_page_by_page_number() {
        let first = rumble_trending_plan(None).unwrap();
        assert_eq!(first.url, "https://rumble.com/");
        assert!(first.session_fetch);
        assert!(!first.needs_shell_client_id);
        assert_eq!(
            rumble_trending_plan(Some("2")).unwrap().url,
            "https://rumble.com/?page=2"
        );
        for foreign in ["1", "0", "10001", "x", "https://evil.example/"] {
            assert_eq!(rumble_trending_plan(Some(foreign)), None, "{foreign}");
        }
    }

    #[test]
    fn trending_urls_are_allowlisted_by_host_and_path() {
        let plans = [
            soundcloud_trending_plan(None).unwrap(),
            peertube_trending_plan(Some("videos.example.org"), OTHER_HOSTS, Some("20")),
            rumble_trending_plan(Some("3")).unwrap(),
        ];
        for plan in &plans {
            assert!(
                is_trending_fetch_url(plan.platform, &plan.url, OTHER_HOSTS),
                "{}",
                plan.url
            );
        }

        for (platform, url) in [
            (
                TrendingPlatform::SoundCloud,
                "https://api-v2.soundcloud.com/mixed-selections?client_id=secret",
            ),
            (
                TrendingPlatform::SoundCloud,
                "https://api-v2.soundcloud.com/mixed-selections",
            ),
            (
                TrendingPlatform::PeerTube,
                "https://youtube.com/api/v1/videos?start=0&count=20&sort=-trending&nsfw=false",
            ),
            (
                TrendingPlatform::PeerTube,
                "https://videos.example.org/api/v1/videos?start=0&count=20&sort=-views&nsfw=false",
            ),
            (
                TrendingPlatform::PeerTube,
                "https://videos.example.org:8443/api/v1/videos?start=0&count=20&sort=-trending&nsfw=false",
            ),
            (TrendingPlatform::Rumble, "https://www.rumble.com/"),
            (TrendingPlatform::Rumble, "https://rumble.com/search/video?q=x"),
            (TrendingPlatform::Rumble, "https://rumble.com/?page=02"),
            (TrendingPlatform::Rumble, "https://rumble.com.evil.example/"),
        ] {
            assert!(!is_trending_fetch_url(platform, url, OTHER_HOSTS), "{url}");
        }
    }
}

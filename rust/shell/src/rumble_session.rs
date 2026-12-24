//! Rumble page fetch for the shell, the counterpart of
//! `fetchRumblePage` in `src/main/rumblePages.js`.
//!
//! Rumble has no public API and its Cloudflare front sets a cookie
//! the renderer's third-party fetch cannot keep, so channel and
//! search pages load here, in the shell, through the one session
//! [`RumbleState`] owns. That session is
//! `opentubex_net::rumble_text::SessionTransport`: an isolated
//! cookie jar that lives as long as the app runs, sends its
//! cookies only to Rumble hosts, follows redirects only to other
//! Rumble pages (so the redirect that sets the cookie is answered
//! with it), and strips `Set-Cookie` from what it hands back.
//! Before each fetch the command also seeds that jar from the
//! calling window's webview session store, the store the
//! challenge window shares, so a clearance cookie earned there
//! is sent as the `Cookie` header here, as Electron's one app
//! session sent it. Cookies stay in memory in this module and
//! are never written to disk, logged, or echoed in an error or
//! the command's answer; that is the net crate's design, and
//! this module keeps it.
//!
//! Caller boundary: the coordinator registers
//! `mod rumble_session;`, manages one [`RumbleState`], and adds
//! `rumble_fetch` to `generate_handler!`. The renderer hands over
//! one absolute page URL (the external plan's
//! `https://rumble.com/c/<name>` channel page, a search page) and
//! receives the Electron shape `{status, text, challenge}`:
//! `status` unjudged, `text` the page HTML the data layer folds,
//! `challenge` true when Cloudflare marked the answer with
//! `cf-mitigated: challenge` or a failed page's head carries its
//! challenge markers (the net crate's `is_browser_check`, the same
//! reading its parser refuses), which is the renderer's cue to ask
//! for the challenge window (`passRumbleChallenge`, not wired
//! here). A plain-web build has no shell session and keeps its
//! honest failure.
//!
//! Safety, mirroring the Bilibili proxy: the first URL and every
//! redirect hop are validated against the Rumble page allowlist
//! (`https`, `rumble.com` or one subdomain label of it, no
//! userinfo, port, or fragment), each hop is resolved once,
//! refused when any answer is a non-public address, and connected
//! pinned to the validated addresses. The inner transport never
//! follows redirects itself (`max_redirects(0)`), or the cookie
//! on a redirect would be lost before the session sees it; it
//! also caps the body while reading. No proxy is read from the
//! environment, no `Origin` or `Referer` is sent, and error text
//! never echoes the URL: a search URL holds the user's query.

use std::io::Read;
use std::net::{SocketAddr, ToSocketAddrs};
use std::sync::Arc;
use std::time::Duration;

use opentubex_net::http::{
    self, Request, Response, ResponseWithHeaders, Transport, CONNECT_TIMEOUT, RESOLVE_TIMEOUT,
};
use opentubex_net::rumble_text::{is_browser_check, SessionTransport, MAX_HTML_BYTES};
use serde_json::Value;

use crate::bilibili_proxy::is_non_public;

/// `PLATFORM_REQUEST_TIMEOUT_MS` / the source's `TIMEOUT_MS`, spent
/// across the whole redirect chain by the session.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(15);

/// URL length cap; channel and search URLs are far below this.
const MAX_URL_LEN: usize = 8192;

/// The one Rumble session for the app run. Managed once at
/// startup; its jar persists between fetches, which is what lets
/// a cookie set by one page's redirect answer the next page.
pub struct RumbleState {
    session: Arc<SessionTransport<PageTransport>>,
}

impl RumbleState {
    pub fn new() -> Self {
        Self {
            session: Arc::new(SessionTransport::new(PageTransport)),
        }
    }
}

impl Default for RumbleState {
    fn default() -> Self {
        Self::new()
    }
}

/// Whether `url` is a Rumble page the session may load, the
/// source's `rumblePageUrl`: `https` on `rumble.com` or one
/// subdomain label of it, no userinfo, explicit port, fragment,
/// backslash, whitespace, or control characters. Returns the
/// lowercased host. The session revalidates every redirect hop
/// the same way; checking here first gives the renderer the
/// source's plain refusal instead of a network error.
pub fn validate_rumble_url(url: &str) -> Result<String, String> {
    if url.len() > MAX_URL_LEN
        || url.contains(['#', '\\'])
        || url.chars().any(|c| c.is_control() || c.is_whitespace())
    {
        return Err("Not a Rumble page".to_string());
    }
    if !url
        .get(..8)
        .is_some_and(|scheme| scheme.eq_ignore_ascii_case("https://"))
    {
        return Err("Not a Rumble page".to_string());
    }
    let authority = url[8..].split(['/', '?']).next().unwrap_or_default();
    // Any `@` is userinfo and any `:` an explicit port (or an IP
    // literal): neither appears in a platform-built URL.
    if authority.contains(['@', ':']) {
        return Err("Not a Rumble page".to_string());
    }
    let host = authority.to_ascii_lowercase();
    let allowed = host == "rumble.com"
        || host.strip_suffix(".rumble.com").is_some_and(|label| {
            !label.is_empty()
                && label
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        });
    if allowed {
        Ok(host)
    } else {
        Err("Not a Rumble page".to_string())
    }
}

/// One page through the session: the Electron
/// `{status, text, challenge}` answer. The status is unjudged
/// (404 and a Cloudflare 403 reach the caller as themselves, as
/// `fetch` would hand them over); transport failures are plain
/// text naming no URL, body, or cookie.
pub fn fetch_rumble_page<T: Transport>(
    session: &SessionTransport<T>,
    url: &str,
    session_cookies: &[String],
    user_agent: Option<&str>,
) -> Result<Value, String> {
    validate_rumble_url(url)?;
    // The webview store's cookies for this page, in `Set-Cookie`
    // form. Seeding after validation, through the jar's own
    // scope rules, keeps a foreign-scoped cookie from ever
    // being sent; the values go no further than the jar.
    session.import_session_cookies(url, session_cookies);
    let request = Request::get(url)
        .header("Accept", "text/html")
        // The calling webview's own user agent when the command
        // could read it: the Cloudflare clearance cookie is tied
        // to the user agent that earned it in the challenge
        // window (which is built with that same agent), so the
        // retry must spend it under the same one, as Electron's
        // one session did. The plain name is only the fallback
        // for a webview that would not answer. Identity encoding
        // keeps the body readable without a gzip decoder and the
        // length exact for the cap.
        .header("User-Agent", user_agent.unwrap_or("OpenTubeX"))
        .header("Accept-Encoding", "identity")
        .timeout(REQUEST_TIMEOUT);
    let headed = session
        .send_with_headers(&request)
        .map_err(|error| match error {
            http::Error::Timeout => "Rumble page timed out".to_string(),
            // The inner message can echo the request URL, whose
            // query holds the search terms; it never travels.
            _ => "Rumble request failed".to_string(),
        })?;
    if headed.response.body.len() > MAX_HTML_BYTES {
        return Err("Rumble page is too large".to_string());
    }
    let challenge = is_browser_check(
        headed.response.status,
        &headed.headers,
        &headed.response.body,
    );
    Ok(serde_json::json!({
        "status": headed.response.status,
        "text": headed.response.body,
        "challenge": challenge,
    }))
}

/// The transport under the session: one blocking GET per hop,
/// redirect answers and `Set-Cookie` headers surfaced untouched
/// for the session to judge. Stateless; the jar lives in the
/// session above it.
struct PageTransport;

/// A ureq resolver that only ever returns the addresses already
/// validated, so the TLS connect cannot be rebound to a different
/// address than the one checked. The URI host still drives SNI
/// and certificate verification. Same shape as the Bilibili
/// proxy's.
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

impl PageTransport {
    fn exchange(&self, request: &Request) -> Result<ResponseWithHeaders, http::Error> {
        // The session already validated this hop; checking again
        // keeps the transport safe under any other caller, and
        // yields the host to resolve and pin.
        let host = validate_rumble_url(&request.url)
            .map_err(|_| http::Error::Network("not a Rumble page".to_string()))?;
        let addresses: Vec<SocketAddr> = (host.as_str(), 443)
            .to_socket_addrs()
            .map_err(|_| http::Error::Network("cannot resolve Rumble host".to_string()))?
            .collect();
        if addresses.is_empty() || addresses.iter().any(|a| is_non_public(a.ip())) {
            return Err(http::Error::Network(
                "Rumble address is not allowed".to_string(),
            ));
        }
        let config = ureq::Agent::config_builder()
            // The session follows redirects by hand, revalidating
            // each hop and keeping its cookies; error statuses
            // come back as responses for the caller to judge.
            .max_redirects(0)
            .http_status_as_error(false)
            .proxy(None)
            .timeout_resolve(Some(RESOLVE_TIMEOUT))
            .timeout_connect(Some(CONNECT_TIMEOUT))
            .timeout_global(request.timeout)
            .build();
        let agent = ureq::Agent::with_parts(
            config,
            ureq::unversioned::transport::DefaultConnector::default(),
            PinnedResolver(addresses.into_iter().take(16).collect()),
        );
        let mut builder = agent.get(&request.url);
        for (name, value) in &request.headers {
            builder = builder.header(name, value);
        }
        let response = builder.call().map_err(|error| match error {
            ureq::Error::Timeout(_) => http::Error::Timeout,
            // BadUri echoes the URL, whose query holds the search
            // terms; never hand it back.
            ureq::Error::BadUri(_) => http::Error::Network("bad URI".to_string()),
            _ => http::Error::Network("cannot fetch Rumble".to_string()),
        })?;
        let status = response.status().as_u16();
        // Header values are bytes on the wire; the ones read here
        // (`location`, `set-cookie`, `cf-mitigated`) are ASCII,
        // and anything else is kept lossily rather than dropped.
        let headers = response
            .headers()
            .iter()
            .map(|(name, value)| {
                (
                    name.as_str().to_owned(),
                    String::from_utf8_lossy(value.as_bytes()).into_owned(),
                )
            })
            .collect();
        if let Some(length) = response
            .headers()
            .get("content-length")
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.trim().parse::<usize>().ok())
        {
            if length > MAX_HTML_BYTES {
                return Err(http::Error::Network("Rumble page is too large".to_string()));
            }
        }
        let (_, body) = response.into_parts();
        let mut bytes = Vec::new();
        body.into_reader()
            .take(MAX_HTML_BYTES as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| http::Error::Network("cannot read Rumble response".to_string()))?;
        if bytes.len() > MAX_HTML_BYTES {
            return Err(http::Error::Network("Rumble page is too large".to_string()));
        }
        Ok(ResponseWithHeaders {
            response: Response {
                status,
                body: String::from_utf8_lossy(&bytes).into_owned(),
            },
            headers,
        })
    }
}

impl Transport for PageTransport {
    fn send(&self, request: &Request) -> Result<Response, http::Error> {
        Ok(self.exchange(request)?.response)
    }

    fn send_with_headers(&self, request: &Request) -> Result<ResponseWithHeaders, http::Error> {
        self.exchange(request)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;
    use std::sync::Mutex;

    /// Canned hop answers plus every request the session sent,
    /// cookie header included, so tests can prove where cookies
    /// travel and where they never appear.
    #[derive(Default)]
    struct FakeTransport {
        answers: Mutex<VecDeque<Result<ResponseWithHeaders, http::Error>>>,
        requests: Mutex<Vec<Request>>,
    }

    impl FakeTransport {
        fn with(answers: Vec<Result<ResponseWithHeaders, http::Error>>) -> Self {
            Self {
                answers: Mutex::new(answers.into()),
                requests: Mutex::new(Vec::new()),
            }
        }

        fn cookie_headers(&self) -> Vec<Option<String>> {
            self.requests
                .lock()
                .unwrap()
                .iter()
                .map(|request| {
                    request
                        .headers
                        .iter()
                        .find(|(name, _)| name.eq_ignore_ascii_case("cookie"))
                        .map(|(_, value)| value.clone())
                })
                .collect()
        }
    }

    impl Transport for FakeTransport {
        fn send(&self, request: &Request) -> Result<Response, http::Error> {
            Ok(self.send_with_headers(request)?.response)
        }

        fn send_with_headers(&self, request: &Request) -> Result<ResponseWithHeaders, http::Error> {
            self.requests.lock().unwrap().push(request.clone());
            self.answers
                .lock()
                .unwrap()
                .pop_front()
                .expect("fake ran out of canned answers")
        }
    }

    fn answer(
        status: u16,
        body: &str,
        headers: &[(&str, &str)],
    ) -> Result<ResponseWithHeaders, http::Error> {
        Ok(ResponseWithHeaders {
            response: Response {
                status,
                body: body.to_owned(),
            },
            headers: headers
                .iter()
                .map(|(name, value)| (name.to_string(), value.to_string()))
                .collect(),
        })
    }

    #[test]
    fn accepts_rumble_pages_and_rejects_everything_else() {
        for url in [
            "https://rumble.com/c/ExampleChannel",
            "https://rumble.com/search/video?q=example+query",
            "https://www.rumble.com/c/ExampleChannel",
            "HTTPS://RUMBLE.COM/c/ExampleChannel",
        ] {
            assert!(validate_rumble_url(url).is_ok(), "{url}");
        }
        assert_eq!(
            validate_rumble_url("https://WWW.Rumble.com/c/X").unwrap(),
            "www.rumble.com"
        );
        for url in [
            "http://rumble.com/c/X",
            "https://rumble.com.evil.example/c/X",
            "https://evilrumble.com/c/X",
            "https://a.b.rumble.com/c/X",
            "https://rumble.com./c/X",
            "https://rumble.com@evil.example/c/X",
            "https://user:pass@rumble.com/c/X",
            "https://rumble.com:443/c/X",
            "https://127.0.0.1/c/X",
            "https://rumble.com/c/X#frag",
            "https://rumble.com\\@evil.example/c/X",
            "https://rumble.com/search/video?q=a b",
            "",
            "//rumble.com/c/X",
        ] {
            assert!(validate_rumble_url(url).is_err(), "{url}");
        }
    }

    #[test]
    fn session_cookie_answers_the_redirect_and_the_next_fetch() {
        let fake = FakeTransport::with(vec![
            // Cloudflare's dance: a redirect back to the page,
            // setting the cookie the next hop must carry.
            answer(
                302,
                "",
                &[
                    ("location", "/c/ExampleChannel"),
                    (
                        "set-cookie",
                        "cf_clearance=s3cr3tvalue; Domain=.rumble.com; Path=/; Secure",
                    ),
                ],
            ),
            answer(200, "<html>channel</html>", &[]),
            answer(200, "<html>search</html>", &[]),
        ]);
        let session = SessionTransport::new(fake);
        let page =
            fetch_rumble_page(&session, "https://rumble.com/c/ExampleChannel", &[], None).unwrap();
        assert_eq!(page["status"], 200);
        assert_eq!(page["text"], "<html>channel</html>");
        assert_eq!(page["challenge"], false);
        // The cookie itself never reaches the caller.
        assert!(!page.to_string().contains("s3cr3tvalue"));

        let search = fetch_rumble_page(
            &session,
            "https://rumble.com/search/video?q=example",
            &[],
            None,
        )
        .unwrap();
        assert_eq!(search["text"], "<html>search</html>");

        // First hop bare, redirect hop and the later fetch carry
        // the session cookie: the jar persists across fetches.
        let cookies = session.inner().cookie_headers();
        assert_eq!(cookies.len(), 3);
        assert_eq!(cookies[0], None);
        assert_eq!(cookies[1].as_deref(), Some("cf_clearance=s3cr3tvalue"));
        assert_eq!(cookies[2].as_deref(), Some("cf_clearance=s3cr3tvalue"));
    }

    #[test]
    fn challenge_and_error_statuses_reach_the_caller_unjudged() {
        let fake = FakeTransport::with(vec![
            answer(
                403,
                "<html>just a moment</html>",
                &[("cf-mitigated", "challenge")],
            ),
            answer(404, "<html>missing</html>", &[]),
        ]);
        let session = SessionTransport::new(fake);
        let challenged = fetch_rumble_page(&session, "https://rumble.com/c/X", &[], None).unwrap();
        assert_eq!(challenged["status"], 403);
        assert_eq!(challenged["challenge"], true);
        let missing = fetch_rumble_page(&session, "https://rumble.com/c/Y", &[], None).unwrap();
        assert_eq!(missing["status"], 404);
        assert_eq!(missing["challenge"], false);
    }

    #[test]
    fn failures_name_no_url_query_or_cookie() {
        let fake = FakeTransport::with(vec![
            Err(http::Error::Network(
                "connect https://rumble.com/search/video?q=private+terms".to_string(),
            )),
            Err(http::Error::Timeout),
        ]);
        let session = SessionTransport::new(fake);
        let failed = fetch_rumble_page(
            &session,
            "https://rumble.com/search/video?q=private+terms",
            &[],
            None,
        )
        .unwrap_err();
        assert_eq!(failed, "Rumble request failed");
        assert!(!failed.contains("private"));
        assert_eq!(
            fetch_rumble_page(&session, "https://rumble.com/c/X", &[], None).unwrap_err(),
            "Rumble page timed out"
        );
        // A refused URL is refused before anything is sent.
        assert_eq!(
            fetch_rumble_page(&session, "https://evil.example/c/X", &[], None).unwrap_err(),
            "Not a Rumble page"
        );
        assert_eq!(session.inner().requests.lock().unwrap().len(), 2);
    }

    #[test]
    fn home_challenge_by_page_head_retries_once_under_the_webview_agent() {
        // The front page the home plan loads, challenged without
        // the `cf-mitigated` header: the page head alone must
        // name it, or the renderer never opens the challenge
        // window. The retry after that window carries the
        // webview agent the clearance was earned under, and a
        // challenge that survives it is named again, so the
        // renderer stops at its honest error instead of looping.
        let challenge_page = "<html><head><title>Just a moment...</title></head></html>";
        let fake = FakeTransport::with(vec![
            answer(
                403,
                challenge_page,
                &[("content-type", "text/html; charset=utf-8")],
            ),
            answer(
                200,
                "<html>front page</html>",
                &[("content-type", "text/html")],
            ),
            answer(
                403,
                challenge_page,
                &[("content-type", "text/html; charset=utf-8")],
            ),
        ]);
        let session = SessionTransport::new(fake);
        let agent = "Mozilla/5.0 (Example) AppleWebKit/605.1.15";
        let challenged =
            fetch_rumble_page(&session, "https://rumble.com/", &[], Some(agent)).unwrap();
        assert_eq!(challenged["status"], 403);
        assert_eq!(challenged["challenge"], true);
        let home = fetch_rumble_page(&session, "https://rumble.com/", &[], Some(agent)).unwrap();
        assert_eq!(home["status"], 200);
        assert_eq!(home["challenge"], false);
        let still = fetch_rumble_page(&session, "https://rumble.com/", &[], Some(agent)).unwrap();
        assert_eq!(still["challenge"], true);
        // Every hop spent the webview agent, never the fallback.
        for request in session.inner().requests.lock().unwrap().iter() {
            assert!(request
                .headers
                .iter()
                .any(|(name, value)| name == "User-Agent" && value == agent));
        }
        // A success body carrying the markers is not a challenge:
        // only a failed page's head is read for them.
        let fake = FakeTransport::with(vec![answer(
            200,
            challenge_page,
            &[("content-type", "text/html")],
        )]);
        let session = SessionTransport::new(fake);
        let page = fetch_rumble_page(&session, "https://rumble.com/", &[], None).unwrap();
        assert_eq!(page["challenge"], false);
    }

    #[test]
    fn user_agent_answers_are_kept_only_as_plain_headers() {
        assert_eq!(
            parse_user_agent("\"Mozilla/5.0 (Example)\"").as_deref(),
            Some("Mozilla/5.0 (Example)")
        );
        for raw in [
            "undefined",
            "null",
            "\"\"",
            "\"bad\\r\\nInjected: 1\"",
            "\"caf\\u00e9\"",
        ] {
            assert_eq!(parse_user_agent(raw), None, "{raw}");
        }
        let long = format!("\"{}\"", "x".repeat(513));
        assert_eq!(parse_user_agent(&long), None);
    }

    #[test]
    fn session_store_cookies_are_forwarded_and_never_echoed() {
        // What the command reads from the webview store for this
        // page after the challenge window passed: the clearance
        // in `Set-Cookie` form, plus a foreign-scoped cookie the
        // jar must drop.
        let stored = [
            "cf_clearance=clearance-secret; Domain=.rumble.com; Path=/; Secure; HttpOnly"
                .to_string(),
            "elsewhere=1; Domain=evil.example; Path=/".to_string(),
        ];
        let fake = FakeTransport::with(vec![
            answer(200, "<html>channel</html>", &[]),
            Err(http::Error::Network(
                "connect failed with cf_clearance=clearance-secret".to_string(),
            )),
        ]);
        let session = SessionTransport::new(fake);
        let page = fetch_rumble_page(
            &session,
            "https://rumble.com/c/ExampleChannel",
            &stored,
            None,
        )
        .unwrap();
        assert_eq!(page["status"], 200);
        assert!(!page.to_string().contains("clearance-secret"));
        // Sent on the first hop already, and only the Rumble one.
        assert_eq!(
            session.inner().cookie_headers(),
            [Some("cf_clearance=clearance-secret".to_string())]
        );
        // A failure naming the cookie still reaches the caller
        // as plain text without it.
        let failed =
            fetch_rumble_page(&session, "https://rumble.com/c/X", &stored, None).unwrap_err();
        assert_eq!(failed, "Rumble request failed");
        assert!(!failed.contains("clearance-secret"));
        // Off-allowlist, nothing is sent and the store's cookies
        // are not seeded for a later page either.
        assert_eq!(
            fetch_rumble_page(&session, "https://evil.example/c/X", &stored, None).unwrap_err(),
            "Not a Rumble page"
        );
        assert_eq!(session.inner().requests.lock().unwrap().len(), 2);
    }
}

/// The user agent a webview reports, from the JSON encoding
/// `eval_with_callback` hands back, kept only when it is a short
/// printable-ASCII header value: it is sent as a header here and
/// set on the challenge window, so a value with controls in it
/// must never travel. `None` is the fallback name in the fetch.
pub(crate) fn parse_user_agent(raw: &str) -> Option<String> {
    let agent: String = serde_json::from_str(raw).ok()?;
    let agent = agent.trim();
    (!agent.is_empty() && agent.len() <= 512 && agent.bytes().all(|b| (0x20..0x7f).contains(&b)))
        .then(|| agent.to_owned())
}

/// Reads `navigator.userAgent` from a shell window, bounded so a
/// wedged webview degrades to the fallback instead of hanging
/// the fetch or the challenge window. Blocking; callers run it
/// off the main thread, as the challenge probe does.
pub(crate) fn window_user_agent(window: &tauri::WebviewWindow) -> Option<String> {
    let (sender, receiver) = std::sync::mpsc::channel::<String>();
    window
        .eval_with_callback("navigator.userAgent", move |result| {
            let _ = sender.send(result);
        })
        .ok()?;
    parse_user_agent(&receiver.recv_timeout(Duration::from_secs(2)).ok()?)
}

// --- Tauri command (registration snippet in the batch report) ---

/// CORS-free Rumble page GET for the renderer through the shell
/// session: `url` must be an https Rumble page, and the answer is
/// `{status, text, challenge}` as `fetchRumblePage` settled it.
/// The calling window's session-store cookies for that page are
/// seeded into the jar first, so the challenge window's
/// clearance is sent; they are never logged or returned. The
/// blocking fetch runs off the main thread; the session (and
/// its cookie jar) is the managed [`RumbleState`], shared by
/// every window.
#[tauri::command]
pub async fn rumble_fetch(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, RumbleState>,
    url: String,
) -> Result<Value, String> {
    // Only shell windows may spend the session store's cookies;
    // the challenge page itself cannot ask for them to be sent.
    if !crate::rumble_challenge::renderer_window(window.label()) {
        return Err(format!("unknown window label {:?}", window.label()));
    }
    // Validate before touching the store, so it is only ever
    // queried for an allowlisted Rumble page.
    validate_rumble_url(&url)?;
    let session = Arc::clone(&state.session);
    tauri::async_runtime::spawn_blocking(move || {
        // Read on this blocking thread, not the main thread:
        // Tauri warns the cookie store deadlocks there on
        // Windows. Android's store answers empty, so the fetch
        // simply goes bare there. A store failure likewise
        // degrades to a bare fetch rather than failing the page;
        // neither the cookies nor the error are logged.
        let session_cookies = tauri::Url::parse(&url)
            .ok()
            .and_then(|parsed| window.cookies_for_url(parsed).ok())
            .map(|cookies| {
                cookies
                    .iter()
                    .map(|cookie| cookie.to_string())
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        // The same agent the challenge window is built with, so
        // a clearance earned there is spent under the agent
        // Cloudflare tied it to.
        let user_agent = window_user_agent(&window);
        fetch_rumble_page(&session, &url, &session_cookies, user_agent.as_deref())
    })
    .await
    .map_err(|_| "Rumble request failed".to_string())?
}

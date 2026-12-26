//! Shell side of the subscription RSS refresh: one Tauri command
//! that runs `opentubex_net::rss::refresh_rss_feed` for the
//! renderer, so the conditional request (`ETag`/`Last-Modified`
//! the renderer cached go out as `If-None-Match`/
//! `If-Modified-Since`, the pair to cache comes back) happens
//! outside the webview and its CORS limits.
//!
//! The renderer names the feed, but only two shapes are fetched:
//! YouTube's `https://www.youtube.com/feeds/videos.xml` with a
//! single `channel_id` or `playlist_id` query (the local
//! backend's feed, `fetchYouTubeFeed` in the source), and
//! `<instance>/feed/playlist/<id>` or `<instance>/feed/channel/<id>`
//! on the Invidious instance the renderer passes (the source's
//! `getChannelVideosInvidiousRSS`, playlist first, channel as
//! its 404 fallback), validated by the same `check_instance`
//! the `invidious_get` command uses. Anything else is rejected
//! before a request is made, redirects are not followed, and
//! the body is capped, so this is not a general-purpose fetch.
//! Errors never echo the URL or a validator: the status, the
//! parse failure, or a plain network/timeout line is all the
//! renderer gets, and it branches on the status (404 playlist
//! vs 404 channel vs 429 pause) as the source does.
//!
//! Registered as `rss_refresh_feed` in `lib.rs`; the renderer
//! invokes it in the Tauri shell (plain web keeps its conditional
//! fetch). Caching the returned validators and entries, the
//! refresh pause/outage bookkeeping, and premiere enrichment
//! stay with the renderer.

use std::io::Read;
use std::time::Duration;

use opentubex_net::http::{
    Error as HttpError, Method, Request, Response, ResponseWithHeaders, Transport, CONNECT_TIMEOUT,
    RESOLVE_TIMEOUT,
};
use opentubex_net::rss::{refresh_rss_feed, FeedValidators, RssRefresh, RssRefreshError};
use serde_json::{json, Value};

use crate::invidious_route::check_instance;

/// A feed URL is a host, a fixed path, and one id; anything
/// longer is not a feed this command fetches.
const MAX_FEED_URL_LEN: usize = 2048;
/// One channel feed lists about fifteen entries and stays well
/// under this; the cap only stops a hostile or broken endpoint
/// from streaming an unbounded body into memory and the parser.
const MAX_FEED_BODY_BYTES: usize = 2 * 1024 * 1024;
/// Whole-operation budget, matching the Innertube and SABR
/// commands; a feed that cannot answer in this window is the
/// renderer's outage case, not a reason to hang the refresh.
const FEED_TIMEOUT: Duration = Duration::from_secs(30);

/// Channel, playlist, and video ids are opaque
/// `[A-Za-z0-9_-]`; anything else would break out of the query
/// parameter or path segment it is placed in.
fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// The URL to fetch for a renderer-supplied feed, or a plain
/// rejection that echoes neither the URL nor the instance.
/// YouTube feeds are rebuilt canonically from the one validated
/// query parameter; Invidious feeds must sit exactly under the
/// validated instance, so a lookalike host, userinfo, a port,
/// an extra query, or a path escape never reaches the wire.
fn validate_feed_url(url: &str, instance: Option<&str>) -> Result<String, String> {
    let url = url.trim();
    if url.len() > MAX_FEED_URL_LEN
        || url.chars().any(|c| c.is_whitespace() || c.is_control())
        || url.contains(['\\', '#'])
    {
        return Err("RSS feed URL is not allowed".to_string());
    }
    if let Some(feed) = youtube_feed_url(url) {
        return Ok(feed);
    }
    if let Some(instance) = instance {
        // `check_instance` echoes the instance in its error;
        // the renderer already knows what it sent, and nothing
        // here repeats it back.
        let instance =
            check_instance(instance).map_err(|_| "invalid Invidious instance".to_string())?;
        for kind in ["playlist", "channel"] {
            if let Some(id) = url
                .strip_prefix(&instance)
                .and_then(|rest| rest.strip_prefix(&format!("/feed/{kind}/")))
            {
                if valid_id(id) {
                    return Ok(url.to_string());
                }
            }
        }
    }
    Err("RSS feed URL is not allowed".to_string())
}

/// `https://www.youtube.com/feeds/videos.xml?channel_id=<id>`
/// (or `playlist_id`), rebuilt from the validated parts, or
/// `None` when the URL is not exactly that shape. Scheme and
/// host compare case-insensitively, as URL parsers read them;
/// the authority must be the bare host, so no userinfo, port,
/// or suffix lookalike passes.
fn youtube_feed_url(url: &str) -> Option<String> {
    let (scheme, rest) = url.split_once("://")?;
    if !scheme.eq_ignore_ascii_case("https") {
        return None;
    }
    let (authority, path_and_query) = rest.split_once('/')?;
    if !authority.eq_ignore_ascii_case("www.youtube.com")
        && !authority.eq_ignore_ascii_case("youtube.com")
    {
        return None;
    }
    let (path, query) = path_and_query.split_once('?')?;
    if path != "feeds/videos.xml" {
        return None;
    }
    let (key, id) = query.split_once('=')?;
    if !matches!(key, "channel_id" | "playlist_id") || !valid_id(id) {
        return None;
    }
    Some(format!(
        "https://www.youtube.com/feeds/videos.xml?{key}={id}"
    ))
}

/// A validator the renderer cached, kept only when it could be
/// sent back: the net crate drops blank, control-character, and
/// overlong values itself, and this cap keeps a renderer from
/// handing the shell an unbounded string to carry around.
fn cached_validator(value: Option<String>) -> Option<String> {
    value.filter(|value| value.len() <= 512)
}

/// Error text safe to hand the renderer: the HTTP status it
/// branches on, the parse failure, or a plain network/timeout
/// line. Transport detail is dropped because it can embed the
/// request URI.
fn refresh_error_text(error: &RssRefreshError) -> String {
    match error {
        RssRefreshError::Http(status) => format!("RSS feed answered HTTP {status}"),
        RssRefreshError::Parse(error) => error.to_string(),
        RssRefreshError::Transport(HttpError::Timeout) => "RSS feed request timed out".to_string(),
        RssRefreshError::Transport(_) => "RSS feed network error".to_string(),
    }
}

/// One refresh on `transport`, returning the document the
/// renderer caches: `status` is `updated` with the parsed
/// `videos` (the source's entry shape, `published` in epoch
/// milliseconds), or `notModified` with `videos: null`, where
/// the renderer's cached entries stand. `etag` and
/// `lastModified` are the validators to cache for the next
/// refresh, `null` when the feed sent none.
fn refresh_blocking(
    transport: &dyn Transport,
    url: &str,
    instance: Option<&str>,
    channel_id: &str,
    feed_type: &str,
    validators: FeedValidators,
) -> Result<Value, String> {
    let url = validate_feed_url(url, instance)?;
    if !valid_id(channel_id) {
        return Err("invalid channel id".to_string());
    }
    if !matches!(feed_type, "videos" | "shorts" | "live") {
        return Err("unsupported RSS feed type".to_string());
    }
    let outcome = refresh_rss_feed(
        transport,
        &url,
        &validators,
        channel_id,
        feed_type,
        Some(FEED_TIMEOUT),
    )
    .map_err(|error| refresh_error_text(&error))?;
    let (status, videos) = match outcome.refresh {
        RssRefresh::NotModified => ("notModified", Value::Null),
        RssRefresh::Updated(videos) => (
            "updated",
            Value::Array(
                videos
                    .into_iter()
                    .map(|video| {
                        json!({
                            "videoId": video.video_id,
                            "title": video.title,
                            "author": video.author,
                            "authorId": video.author_id,
                            "published": video.published,
                            "viewCount": video.view_count,
                            "lengthSeconds": "0:00",
                            "isShort": video.is_short,
                            "isRSS": true,
                            "type": "video",
                        })
                    })
                    .collect(),
            ),
        ),
    };
    Ok(json!({
        "status": status,
        "videos": videos,
        "etag": outcome.validators.etag,
        "lastModified": outcome.validators.last_modified,
    }))
}

/// The feed transport: one anonymous GET, no cookies, no
/// environment proxy, no redirect following (a redirect would
/// leave the validated URL behind, so a 3xx comes back as its
/// HTTP status instead), and a capped body read. The net
/// crate's `UreqTransport` follows redirects and reads the
/// body whole, which is why this command carries its own.
struct FeedTransport {
    agent: ureq::Agent,
}

impl FeedTransport {
    fn new() -> Self {
        let config = ureq::Agent::config_builder()
            // fetch semantics: error statuses are responses, so
            // 304/404/429 reach the classifier as statuses.
            .http_status_as_error(false)
            .proxy(None)
            .timeout_resolve(Some(RESOLVE_TIMEOUT))
            .timeout_connect(Some(CONNECT_TIMEOUT))
            .build();
        Self {
            agent: ureq::Agent::new_with_config(config),
        }
    }
}

impl Transport for FeedTransport {
    fn send(&self, request: &Request) -> Result<Response, HttpError> {
        Ok(self.send_with_headers(request)?.response)
    }

    fn send_with_headers(&self, request: &Request) -> Result<ResponseWithHeaders, HttpError> {
        if !matches!(request.method, Method::Get) {
            return Err(HttpError::Network("feed requests are GET only".to_string()));
        }
        let mut builder = self.agent.get(&request.url);
        for (name, value) in &request.headers {
            builder = builder.header(name, value);
        }
        let mut response = builder
            .config()
            .timeout_global(request.timeout)
            .max_redirects(0)
            .user_agent("OpenTubeX")
            .build()
            .call()
            .map_err(|error| match error {
                ureq::Error::Timeout(_) => HttpError::Timeout,
                // ureq error text can embed the request URI;
                // the feed error carries no such detail.
                _ => HttpError::Network("network error".to_string()),
            })?;
        let status = response.status().as_u16();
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
        let mut bytes = Vec::new();
        response
            .body_mut()
            .as_reader()
            .take((MAX_FEED_BODY_BYTES as u64).saturating_add(1))
            .read_to_end(&mut bytes)
            .map_err(|_| HttpError::Network("network error".to_string()))?;
        if bytes.len() > MAX_FEED_BODY_BYTES {
            return Err(HttpError::Network(format!(
                "RSS feed body over {MAX_FEED_BODY_BYTES} bytes"
            )));
        }
        let body = String::from_utf8(bytes)
            .map_err(|_| HttpError::Network("RSS feed body is not UTF-8".to_string()))?;
        Ok(ResponseWithHeaders {
            response: Response { status, body },
            headers,
        })
    }
}

/// Refresh one subscription RSS feed for the renderer: `url` is
/// the YouTube or Invidious feed URL, `instance` the configured
/// Invidious instance an Invidious feed must sit under (`null`
/// for a YouTube feed), `channel_id` the channel the entries
/// belong to, `feed_type` one of `videos`/`shorts`/`live`, and
/// `etag`/`last_modified` the validators cached from the last
/// refresh (`null` when none). Returns `{status, videos, etag,
/// lastModified}`; see `refresh_blocking`. The blocking GET
/// runs off the main thread.
#[tauri::command]
pub async fn rss_refresh_feed(
    window: tauri::WebviewWindow,
    url: String,
    instance: Option<String>,
    channel_id: String,
    feed_type: String,
    etag: Option<String>,
    last_modified: Option<String>,
) -> Result<Value, String> {
    crate::require_renderer(&window)?;
    let validators = FeedValidators {
        etag: cached_validator(etag),
        last_modified: cached_validator(last_modified),
    };
    tauri::async_runtime::spawn_blocking(move || {
        refresh_blocking(
            &FeedTransport::new(),
            &url,
            instance.as_deref(),
            &channel_id,
            &feed_type,
            validators,
        )
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;
    use std::io::Write;
    use std::net::TcpListener;
    use std::sync::Mutex;

    const FEED: &str = "<feed xmlns=\"http://www.w3.org/2005/Atom\" \
        xmlns:yt=\"http://www.youtube.com/xml/schemas/2015\" \
        xmlns:media=\"http://search.yahoo.com/mrss/\">\
        <author><name>Channel &amp; friends</name></author>\
        <entry><yt:videoId>test</yt:videoId>\
        <title><![CDATA[A < B]]></title>\
        <published>2026-09-14T08:00:00Z</published>\
        <media:statistics views=\"42\"/></entry></feed>";

    #[derive(Default)]
    struct Fake {
        responses: Mutex<VecDeque<Result<ResponseWithHeaders, HttpError>>>,
        requests: Mutex<Vec<Request>>,
    }

    impl Fake {
        fn answering(responses: Vec<Result<ResponseWithHeaders, HttpError>>) -> Self {
            Self {
                responses: Mutex::new(responses.into()),
                requests: Mutex::new(Vec::new()),
            }
        }
    }

    impl Transport for Fake {
        fn send(&self, request: &Request) -> Result<Response, HttpError> {
            Ok(self.send_with_headers(request)?.response)
        }

        fn send_with_headers(&self, request: &Request) -> Result<ResponseWithHeaders, HttpError> {
            self.requests.lock().unwrap().push(request.clone());
            self.responses
                .lock()
                .unwrap()
                .pop_front()
                .expect("a queued response")
        }
    }

    fn headed(
        status: u16,
        headers: &[(&str, &str)],
        body: &str,
    ) -> Result<ResponseWithHeaders, HttpError> {
        Ok(ResponseWithHeaders {
            response: Response {
                status,
                body: body.to_string(),
            },
            headers: headers
                .iter()
                .map(|(name, value)| (name.to_string(), value.to_string()))
                .collect(),
        })
    }

    #[test]
    fn only_youtube_and_configured_instance_feeds_are_fetched() {
        for (url, instance, expected) in [
            (
                "https://www.youtube.com/feeds/videos.xml?channel_id=UCtest-1_2",
                None,
                "https://www.youtube.com/feeds/videos.xml?channel_id=UCtest-1_2",
            ),
            (
                "HTTPS://youtube.com/feeds/videos.xml?playlist_id=UULFtest",
                None,
                "https://www.youtube.com/feeds/videos.xml?playlist_id=UULFtest",
            ),
            (
                "https://inv.example/feed/playlist/UULFtest",
                Some("https://inv.example"),
                "https://inv.example/feed/playlist/UULFtest",
            ),
            (
                "http://localhost:3000/invidious/feed/channel/UCtest",
                Some("http://localhost:3000/invidious/"),
                "http://localhost:3000/invidious/feed/channel/UCtest",
            ),
        ] {
            assert_eq!(
                validate_feed_url(url, instance).as_deref(),
                Ok(expected),
                "{url}"
            );
        }
        for (url, instance) in [
            // Not https, lookalike hosts, userinfo, and a port.
            (
                "http://www.youtube.com/feeds/videos.xml?channel_id=UCtest",
                None,
            ),
            (
                "https://www.youtube.com.evil.example/feeds/videos.xml?channel_id=UCtest",
                None,
            ),
            (
                "https://www.youtube.com@evil.example/feeds/videos.xml?channel_id=UCtest",
                None,
            ),
            (
                "https://www.youtube.com:8443/feeds/videos.xml?channel_id=UCtest",
                None,
            ),
            // Wrong path, extra or missing query, escaping ids.
            ("https://www.youtube.com/feeds/videos.xml", None),
            (
                "https://www.youtube.com/feeds/videos.xml?channel_id=UCtest&x=1",
                None,
            ),
            (
                "https://www.youtube.com/feeds/videos.xml?channel_id=../UCtest",
                None,
            ),
            ("https://www.youtube.com/watch?v=test", None),
            // An Invidious feed needs its configured instance,
            // and must sit exactly under it.
            ("https://inv.example/feed/playlist/UULFtest", None),
            (
                "https://other.example/feed/playlist/UULFtest",
                Some("https://inv.example"),
            ),
            (
                "https://inv.example/feed/playlist/UULFtest?x=1",
                Some("https://inv.example"),
            ),
            (
                "https://inv.example/api/v1/channels/UCtest",
                Some("https://inv.example"),
            ),
            (
                "https://inv.example/feed/playlist/UULFtest",
                Some("not a url"),
            ),
        ] {
            let error = validate_feed_url(url, instance).unwrap_err();
            assert!(
                !error.contains("evil") && !error.contains("inv.example"),
                "{error}"
            );
        }
    }

    #[test]
    fn refresh_sends_validators_and_returns_entries_and_the_next_pair() {
        let fake = Fake::answering(vec![headed(
            200,
            &[
                ("ETag", "\"v2\""),
                ("Last-Modified", "Thu, 24 Dec 2026 00:00:00 GMT"),
            ],
            FEED,
        )]);
        let validators = FeedValidators {
            etag: Some("\"v1\"".to_string()),
            last_modified: Some("Wed, 23 Dec 2026 00:00:00 GMT".to_string()),
        };
        let result = refresh_blocking(
            &fake,
            "https://www.youtube.com/feeds/videos.xml?channel_id=UCtest",
            None,
            "UCtest",
            "shorts",
            validators,
        )
        .unwrap();
        assert_eq!(result["status"], "updated");
        assert_eq!(result["etag"], "\"v2\"");
        assert_eq!(result["lastModified"], "Thu, 24 Dec 2026 00:00:00 GMT");
        let videos = result["videos"].as_array().unwrap();
        assert_eq!(videos.len(), 1);
        assert_eq!(videos[0]["videoId"], "test");
        assert_eq!(videos[0]["authorId"], "UCtest");
        assert_eq!(videos[0]["viewCount"], 42);
        assert_eq!(videos[0]["isShort"], true);
        assert_eq!(videos[0]["isRSS"], true);

        let requests = fake.requests.lock().unwrap();
        assert_eq!(requests.len(), 1);
        assert_eq!(
            requests[0].headers,
            [
                ("If-None-Match".to_string(), "\"v1\"".to_string()),
                (
                    "If-Modified-Since".to_string(),
                    "Wed, 23 Dec 2026 00:00:00 GMT".to_string()
                ),
            ]
        );
        assert_eq!(requests[0].timeout, Some(FEED_TIMEOUT));
    }

    #[test]
    fn not_modified_and_http_errors_keep_their_meaning() {
        let fake = Fake::answering(vec![
            headed(304, &[("ETag", "\"v2\"")], ""),
            headed(404, &[], "no such playlist"),
            Err(HttpError::Network(
                "connect to https://www.youtube.com/feeds/videos.xml?channel_id=UCtest failed"
                    .to_string(),
            )),
        ]);
        let url = "https://www.youtube.com/feeds/videos.xml?playlist_id=UULFtest";
        let validators = FeedValidators {
            etag: Some("\"v1\"".to_string()),
            last_modified: None,
        };
        let result =
            refresh_blocking(&fake, url, None, "UCtest", "videos", validators.clone()).unwrap();
        assert_eq!(result["status"], "notModified");
        assert!(result["videos"].is_null());
        assert_eq!(result["etag"], "\"v2\"");

        // A 404 stays a 404 the renderer can branch on, and a
        // transport failure echoes neither URL nor validator.
        let error =
            refresh_blocking(&fake, url, None, "UCtest", "videos", validators.clone()).unwrap_err();
        assert_eq!(error, "RSS feed answered HTTP 404");
        let error = refresh_blocking(&fake, url, None, "UCtest", "videos", validators).unwrap_err();
        assert_eq!(error, "RSS feed network error");
    }

    /// Serves one raw HTTP response on loopback and returns the
    /// URL to fetch it from.
    fn serve_once(response: Vec<u8>) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!(
            "http://{}/feed/playlist/UULFtest",
            listener.local_addr().unwrap()
        );
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            let mut head = Vec::new();
            let mut byte = [0u8; 1];
            while !head.ends_with(b"\r\n\r\n") && stream.read(&mut byte).unwrap_or(0) == 1 {
                head.push(byte[0]);
            }
            let _ = stream.write_all(&response);
        });
        url
    }

    #[test]
    fn transport_caps_the_body_and_never_follows_a_redirect() {
        let transport = FeedTransport::new();

        let mut response = format!(
            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            MAX_FEED_BODY_BYTES + 1
        )
        .into_bytes();
        response.resize(response.len() + MAX_FEED_BODY_BYTES + 1, b'x');
        let url = serve_once(response);
        let error = transport.send_with_headers(&Request::get(url)).unwrap_err();
        assert!(error.to_string().contains("over"), "{error}");

        // The redirect target is never requested: the 302 comes
        // back as the status, for the classifier's HTTP error.
        let url = serve_once(
            b"HTTP/1.1 302 Found\r\nLocation: http://127.0.0.1:9/evil\r\n\
              Content-Length: 0\r\nConnection: close\r\n\r\n"
                .to_vec(),
        );
        let headed = transport.send_with_headers(&Request::get(url)).unwrap();
        assert_eq!(headed.response.status, 302);
    }
}

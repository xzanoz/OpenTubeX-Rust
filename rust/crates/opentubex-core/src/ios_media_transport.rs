//! iOS native media transport, ported from
//! `src/renderer/helpers/player/iosMediaTransport.js`.
//! The unit tests below mirror `tests/unit/ios-media-transport.test.mjs`.
//!
//! Twitch's live playlists and recordings reject WebKit's origin, so they
//! load natively, like YouTube's streams. There is no Shaka or native
//! bridge here: the caller prepares and aborts native requests and runs
//! the WebView fetch; this module decides which transport a request
//! takes and rewrites the local stream URL back to the remote one. Keep
//! [`is_ios_native_media_url`] in sync with `IOSNetwork.isMediaURL`.

/// The desktop user agent native requests carry, from `capacitor-http.js`.
pub const DESKTOP_USER_AGENT: &str = "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 \
    (KHTML, like Gecko) Chrome/140.0.0.0 Safari/537.36";

/// The parts of a URL this module reads, normalized the way the
/// JavaScript `URL` normalizes them: the host is lowercased, a default
/// port is dropped from `href`, and dot segments are resolved out of
/// the path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MediaUrl {
    pub protocol: String,
    pub username: String,
    pub password: String,
    /// The explicit port, empty when absent or the scheme's default.
    pub port: String,
    pub hostname: String,
    pub pathname: String,
    pub href: String,
}

/// Parse an absolute URL, or `None` where `new URL(...)` would throw.
pub fn parse_media_url(url: &str) -> Option<MediaUrl> {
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
    let (userinfo, hostport) = match authority.rsplit_once('@') {
        Some((userinfo, hostport)) => (userinfo, hostport),
        None => ("", authority),
    };
    let (username, password) = match userinfo.split_once(':') {
        Some((username, password)) => (username, password),
        None => (userinfo, ""),
    };
    let (hostname, port) = parse_hostport(hostport)?;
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
    let mut href = format!("{protocol}//");
    if !username.is_empty() || !password.is_empty() {
        href.push_str(username);
        if !password.is_empty() {
            href.push(':');
            href.push_str(password);
        }
        href.push('@');
    }
    href.push_str(&hostname);
    if !port.is_empty() {
        href.push(':');
        href.push_str(port);
    }
    href.push_str(&pathname);
    href.push_str(suffix);
    Some(MediaUrl {
        protocol,
        username: username.to_owned(),
        password: password.to_owned(),
        port: port.to_owned(),
        hostname,
        pathname,
        href,
    })
}

fn parse_hostport(hostport: &str) -> Option<(String, &str)> {
    if let Some(rest) = hostport.strip_prefix('[') {
        let (host, after) = rest.split_once(']')?;
        let port = match after.strip_prefix(':') {
            Some(port) => port,
            None if after.is_empty() => "",
            None => return None,
        };
        return Some((format!("[{}]", host.to_ascii_lowercase()), port));
    }
    let (host, port) = match hostport.rsplit_once(':') {
        Some((host, port)) => (host, port),
        None => (hostport, ""),
    };
    if host.is_empty() || !port.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    Some((host.to_ascii_lowercase(), port))
}

/// Resolve `.` and `..` segments, as `URL` does; an empty path is `/`.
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

/// The playlists and segments of a Twitch recording, in one of the
/// quality folders of `twitchSubOnlyVod.js`: the JavaScript
/// `TWITCH_RECORDING_HOST` and `TWITCH_RECORDING_PATH` patterns.
fn is_twitch_recording(host: &str, pathname: &str) -> bool {
    let Some(prefix) = ["cloudfront.net", "jtvnw.net", "ttvnw.net", "twitch.tv"]
        .iter()
        .find_map(|suffix| {
            host.strip_suffix(suffix)
                .and_then(|rest| rest.strip_suffix('.'))
        })
    else {
        return false;
    };
    // `(?:[a-z0-9-]+\.)+` before the suffix.
    if prefix.is_empty()
        || !prefix.split('.').all(|label| {
            !label.is_empty()
                && label
                    .bytes()
                    .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
        })
    {
        return false;
    }
    // `/ (?:[a-zA-Z0-9_]+/\d{1,20}/)? [a-zA-Z0-9_-]+ /
    //    (?:chunked|1440p60|1080p60|720p60|480p30|360p30|160p30) /
    //    [a-zA-Z0-9_-]+\.(?:m3u8|mp4|ts)`
    let word = |text: &str| {
        !text.is_empty()
            && text
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
    };
    let segments: Vec<&str> = pathname.split('/').collect();
    let (channel, quality, file) = match segments.as_slice() {
        ["", channel, quality, file] => (*channel, *quality, *file),
        ["", _prefix, digits, channel, quality, file]
            if !segments[1].is_empty()
                && segments[1]
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
                && (1..=20).contains(&digits.len())
                && digits.bytes().all(|byte| byte.is_ascii_digit()) =>
        {
            (*channel, *quality, *file)
        }
        _ => return false,
    };
    let Some((name, extension)) = file.rsplit_once('.') else {
        return false;
    };
    word(channel)
        && matches!(
            quality,
            "chunked" | "1440p60" | "1080p60" | "720p60" | "480p30" | "360p30" | "160p30"
        )
        && word(name)
        && matches!(extension, "m3u8" | "mp4" | "ts")
}

/// Whether iOS playback transports this URL natively. An unparseable URL
/// is not native; the JavaScript throws on it instead.
pub fn is_ios_native_media_url(url: &str) -> bool {
    let Some(url) = parse_media_url(url) else {
        return false;
    };
    if url.protocol != "https:" || !url.username.is_empty() || !url.password.is_empty() {
        return false;
    }
    if !url.port.is_empty() {
        return false;
    }
    let host = url.hostname.as_str();
    host == "googlevideo.com"
        || host.ends_with(".googlevideo.com")
        || ((host == "playlist.ttvnw.net" || host.ends_with(".playlist.ttvnw.net"))
            && url.pathname.starts_with("/v1/playlist/"))
        || is_twitch_recording(host, &url.pathname)
}

/// One format handed to the native media registration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MediaFormat {
    pub url: String,
    pub http_headers: Vec<(String, String)>,
}

/// WebKit's media element rejects googlevideo's progressive streams on
/// iOS (`MEDIA_ERR_SRC_NOT_SUPPORTED`), so legacy formats play from the
/// native media scheme, like yt-dlp's formats, with the identity of the
/// DASH streams. `register_media` is the caller's native registration.
pub fn get_ios_media_element_url(
    url: &str,
    register_media: impl FnOnce(Vec<MediaFormat>) -> Vec<String>,
) -> String {
    if !is_ios_native_media_url(url) {
        return url.to_owned();
    }
    let local_urls = register_media(vec![MediaFormat {
        url: url.to_owned(),
        http_headers: vec![("User-Agent".to_owned(), DESKTOP_USER_AGENT.to_owned())],
    }]);
    local_urls.into_iter().next().unwrap_or_default()
}

/// A Shaka request as the transport reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransportRequest {
    pub method: String,
    pub headers: Vec<(String, String)>,
}

/// The native `prepare` call for one request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrepareRequest {
    /// The parsed URL, which omits the default port the native guard
    /// rejects.
    pub url: String,
    pub method: String,
    pub headers: Vec<(String, String)>,
}

/// Which transport a request takes. Stream HLS manifests/segments
/// through the same native transport as SABR; Shaka invokes the plugin
/// again on retries, so each attempt prepares a fresh native request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TransportDecision {
    /// The standard WebView fetch (`parse`).
    Standard,
    Native(PrepareRequest),
}

pub fn transport_decision(uri: &str, request: &TransportRequest) -> TransportDecision {
    if !is_ios_native_media_url(uri) || !matches!(request.method.as_str(), "GET" | "HEAD") {
        return TransportDecision::Standard;
    }
    let url = parse_media_url(uri).expect("a native media URL parses");
    // `{ 'User-Agent': DESKTOP_USER_AGENT, ...request.headers }`: a
    // request header of the same name replaces the value in place.
    let mut headers = vec![("User-Agent".to_owned(), DESKTOP_USER_AGENT.to_owned())];
    for (name, value) in &request.headers {
        match headers.iter_mut().find(|(existing, _)| existing == name) {
            Some(entry) => entry.1 = value.clone(),
            None => headers.push((name.clone(), value.clone())),
        }
    }
    TransportDecision::Native(PrepareRequest {
        url: url.href,
        method: request.method.clone(),
        headers,
    })
}

fn encode_uri_component(text: &str) -> String {
    let mut out = String::new();
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z'
            | b'a'..=b'z'
            | b'0'..=b'9'
            | b'-'
            | b'_'
            | b'.'
            | b'!'
            | b'~'
            | b'*'
            | b'\''
            | b'('
            | b')' => out.push(byte as char),
            byte => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

/// A response from the WebView fetch, as the transport rewrites it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MediaResponse {
    pub uri: String,
    pub original_uri: Option<String>,
    pub headers: Vec<(String, String)>,
    pub data_len: usize,
}

/// What aborting a native request must still do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AbortActions {
    /// Abort the WebView fetch operation, when one has started.
    pub abort_fetch: bool,
    /// Abort this native request, when one was prepared.
    pub abort_native: Option<String>,
}

/// One native request's life: prepare, fetch the local URI, then either
/// rewrite the response back to the remote URL or report the failure
/// against it. Aborting reaches both transports.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NativeMediaRequest {
    uri: String,
    request_id: Option<String>,
    local_uri: Option<String>,
    aborted: bool,
}

impl NativeMediaRequest {
    pub fn new(uri: &str) -> Self {
        Self {
            uri: uri.to_owned(),
            request_id: None,
            local_uri: None,
            aborted: false,
        }
    }

    /// The native `prepare` resolved. Returns the local URI to fetch, or
    /// `None` when the request was aborted while preparing: the caller
    /// then aborts the native request ([`AbortActions::abort_native`]
    /// via [`NativeMediaRequest::abort`]) and fails with Shaka's
    /// `OPERATION_ABORTED`, without starting the fetch.
    pub fn prepared(&mut self, request_id: &str) -> Option<String> {
        self.request_id = Some(request_id.to_owned());
        if self.aborted {
            return None;
        }
        let local_uri = format!("/_opentubex_sabr/{}", encode_uri_component(request_id));
        self.local_uri = Some(local_uri.clone());
        Some(local_uri)
    }

    /// Abort: both the WebView fetch and the native transport hear it.
    pub fn abort(&mut self) -> AbortActions {
        self.aborted = true;
        AbortActions {
            abort_fetch: self.local_uri.is_some(),
            abort_native: self.request_id.clone(),
        }
    }

    /// The fetch resolved: keep relative playlist URLs based on the
    /// remote URL, including redirects.
    pub fn complete(&self, mut response: MediaResponse) -> MediaResponse {
        let final_url = response
            .headers
            .iter()
            .find(|(name, _)| name == "x-opentubex-media-url")
            .map(|(_, value)| value.clone())
            .filter(|value| !value.is_empty());
        response.uri = final_url.unwrap_or_else(|| self.uri.clone());
        response.original_uri = Some(self.uri.clone());
        response
            .headers
            .retain(|(name, _)| name != "x-opentubex-media-url");
        response
    }

    /// The fetch failed: error handling inspects the stream's URL, not
    /// the local one, so a Shaka error whose first data entry is the
    /// local URI is rewritten. Returns what the caller must still abort
    /// natively, and the rewritten first data entry.
    pub fn fail(&self, error_data_first: Option<&str>) -> (Option<String>, Option<String>) {
        let rewritten = match (error_data_first, &self.local_uri) {
            (Some(first), Some(local_uri)) if first == local_uri => Some(self.uri.clone()),
            (Some(first), _) => Some(first.to_owned()),
            (None, _) => None,
        };
        (self.request_id.clone(), rewritten)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    const MANIFEST: &str =
        "https://manifest.googlevideo.com/api/manifest/hls_variant/file/index.m3u8";

    fn get() -> TransportRequest {
        TransportRequest {
            method: "GET".to_owned(),
            headers: vec![("Range".to_owned(), "bytes=0-99".to_owned())],
        }
    }

    /// The fixture's native stub: fresh request IDs, recorded aborts.
    struct Native {
        prepared: Vec<PrepareRequest>,
    }

    impl Native {
        fn prepare(&mut self, request: PrepareRequest) -> String {
            self.prepared.push(request);
            format!("request-{}", self.prepared.len())
        }
    }

    #[test]
    fn hls_uses_streamed_native_get_with_headers_and_restores_the_final_url() {
        let mut native = Native {
            prepared: Vec::new(),
        };
        let TransportDecision::Native(prepare) = transport_decision(MANIFEST, &get()) else {
            panic!("native transport expected");
        };
        assert_eq!(prepare.method, "GET");
        assert_eq!(prepare.url, MANIFEST);
        assert!(prepare
            .headers
            .contains(&("Range".to_owned(), "bytes=0-99".to_owned())));
        let mut request = NativeMediaRequest::new(MANIFEST);
        let request_id = native.prepare(prepare);
        let local_uri = request.prepared(&request_id).unwrap();
        assert_eq!(local_uri, "/_opentubex_sabr/request-1");
        let response = request.complete(MediaResponse {
            uri: local_uri,
            original_uri: None,
            headers: vec![(
                "x-opentubex-media-url".to_owned(),
                "https://rr2.googlevideo.com/final/index.m3u8".to_owned(),
            )],
            data_len: 2,
        });
        assert_eq!(response.uri, "https://rr2.googlevideo.com/final/index.m3u8");
        assert_eq!(response.original_uri.as_deref(), Some(MANIFEST));
        assert!(response.headers.is_empty());
        assert_eq!(response.data_len, 2);
    }

    #[test]
    fn retries_prepare_fresh_native_requests() {
        let mut native = Native {
            prepared: Vec::new(),
        };
        let mut local_uris = Vec::new();
        for _ in 0..2 {
            let TransportDecision::Native(prepare) = transport_decision(MANIFEST, &get()) else {
                panic!("native transport expected");
            };
            let mut request = NativeMediaRequest::new(MANIFEST);
            let request_id = native.prepare(prepare);
            local_uris.push(request.prepared(&request_id).unwrap());
        }
        assert_eq!(
            local_uris,
            ["/_opentubex_sabr/request-1", "/_opentubex_sabr/request-2"]
        );
    }

    #[test]
    fn aborting_while_prepare_is_pending_releases_the_native_request() {
        let mut request = NativeMediaRequest::new(MANIFEST);
        // No fetch has started and no native request exists yet.
        assert_eq!(
            request.abort(),
            AbortActions {
                abort_fetch: false,
                abort_native: None
            }
        );
        // Prepare resolves afterwards: no fetch starts, and the caller
        // aborts the just-prepared native request.
        assert_eq!(request.prepared("pending"), None);
        assert_eq!(request.abort().abort_native.as_deref(), Some("pending"));
    }

    #[test]
    fn active_stream_abortion_reaches_both_transports() {
        let mut request = NativeMediaRequest::new(MANIFEST);
        assert!(request.prepared("request-1").is_some());
        assert_eq!(
            request.abort(),
            AbortActions {
                abort_fetch: true,
                abort_native: Some("request-1".to_owned())
            }
        );
    }

    #[test]
    fn unrelated_hosts_http_and_non_get_requests_keep_the_standard_transport() {
        for url in [
            "https://example.org/video",
            "https://googlevideo.com.attacker.invalid/video",
            "http://rr1.googlevideo.com/video",
            "https://user:password@rr1.googlevideo.com/video",
            "https://euc1.playlist.ttvnw.net.attacker.invalid/v1/playlist/session.m3u8",
            "https://euc1.playlist.ttvnw.net/v1/segment/session.ts",
            "https://d1example.cloudfront.net.attacker.invalid/key_channel_1/chunked/index-dvr.m3u8",
            "https://d1example.cloudfront.net/key_channel_1/other/index-dvr.m3u8",
            "https://d1example.cloudfront.net/key_channel_1/chunked/../../other.m3u8",
        ] {
            assert_eq!(transport_decision(url, &get()), TransportDecision::Standard, "{url}");
        }
        let post = TransportRequest {
            method: "POST".to_owned(),
            ..get()
        };
        assert_eq!(
            transport_decision(MANIFEST, &post),
            TransportDecision::Standard
        );
    }

    #[test]
    fn twitch_live_playlists_and_recordings_use_the_native_transport() {
        let urls = [
            "https://euc1.playlist.ttvnw.net/v1/playlist/session.m3u8",
            "https://d1example.cloudfront.net/key_channel_1/chunked/index-dvr.m3u8",
            "https://d1example.cloudfront.net/key_channel_1/720p60/12-muted.ts",
            "https://d1example.cloudfront.net/channel/123/key_channel_1/chunked/init-0.mp4",
        ];
        let mut prepared_urls = Vec::new();
        for url in urls
            .iter()
            .chain(["https://euc1.playlist.ttvnw.net:443/v1/playlist/session.m3u8"].iter())
        {
            let TransportDecision::Native(prepare) = transport_decision(url, &get()) else {
                panic!("native transport expected for {url}");
            };
            prepared_urls.push(prepare.url);
        }
        // The default port is omitted from the prepared URL.
        let mut expected: Vec<String> = urls.iter().map(|url| (*url).to_owned()).collect();
        expected.push(urls[0].to_owned());
        assert_eq!(prepared_urls, expected);
    }

    #[test]
    fn failed_native_requests_report_the_stream_url_not_the_local_one() {
        let stream = "https://rr1.googlevideo.com/videoplayback?itag=247&c=VISIONOS";
        let mut request = NativeMediaRequest::new(stream);
        let local_uri = request.prepared("refused").unwrap();
        let (abort_native, data_first) = request.fail(Some(&local_uri));
        assert_eq!(abort_native.as_deref(), Some("refused"));
        assert_eq!(data_first.as_deref(), Some(stream));
    }

    #[test]
    fn legacy_googlevideo_streams_play_from_the_native_media_scheme() {
        let registered = RefCell::new(Vec::new());
        let register_media = |formats: Vec<MediaFormat>| {
            let urls = formats
                .iter()
                .enumerate()
                .map(|(index, _)| format!("capacitor://localhost/_opentubex_media/media-{index}"))
                .collect();
            registered.borrow_mut().extend(formats);
            urls
        };
        let stream = "https://rr1.googlevideo.com/videoplayback?itag=18&c=VISIONOS";
        assert_eq!(
            get_ios_media_element_url(stream, register_media),
            "capacitor://localhost/_opentubex_media/media-0"
        );
        let registered = registered.borrow();
        assert_eq!(registered[0].url, stream);
        assert!(registered[0]
            .http_headers
            .iter()
            .any(|(name, value)| name == "User-Agent" && value.contains("Mozilla")));
        drop(registered);

        let proxied = "https://invidious.example/latest_version?id=abc&itag=18&local=true";
        assert_eq!(
            get_ios_media_element_url(proxied, |_| panic!("must not register")),
            proxied
        );
    }
}

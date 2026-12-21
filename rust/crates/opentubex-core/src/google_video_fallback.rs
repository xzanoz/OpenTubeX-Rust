//! Googlevideo backup-server fallback, ported from
//! `src/renderer/helpers/player/googleVideoFallback.js`.
//!
//! A googlevideo node can stop responding, for example an ISP-hosted
//! cache. Like YouTube's player, switch to the backup server named in the
//! URL. There is no `fetch` or `URL` here: URLs are parsed just far enough
//! to read and replace the hostname (an unparseable URL yields no
//! fallback, where JavaScript throws), and the caller performs each
//! request, arming its connection timer for
//! [`GOOGLEVIDEO_CONNECTION_TIMEOUT_MS`] when told to.

use std::collections::HashSet;

pub const GOOGLEVIDEO_CONNECTION_TIMEOUT_MS: u64 = 5_000;

/// The parsed pieces of a URL this module needs. `host_range` is the byte
/// range of the hostname inside the original string, so replacing it
/// leaves the rest of the URL byte-for-byte intact.
struct UrlParts<'a> {
    protocol: &'a str,
    hostname: String,
    host_range: std::ops::Range<usize>,
    port: Option<&'a str>,
    path: &'a str,
    query: Option<&'a str>,
}

fn parse_url(url: &str) -> Option<UrlParts<'_>> {
    let (protocol, rest) = url.split_once("://")?;
    if protocol.is_empty()
        || !protocol
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c))
    {
        return None;
    }
    let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority = &rest[..authority_end];
    // Drop any userinfo; the hostname follows the last '@'.
    let hostport = authority.rsplit('@').next()?;
    let hostport_start = url.len() - rest.len() + (authority.len() - hostport.len());
    let (host, port) = match hostport.rsplit_once(':') {
        Some((host, port)) if port.chars().all(|c| c.is_ascii_digit()) => {
            (host, (!port.is_empty()).then_some(port))
        }
        _ => (hostport, None),
    };
    if host.is_empty() || host.contains(char::is_whitespace) {
        return None;
    }
    let tail = &rest[authority_end..];
    let (path, query) = match tail.split_once('?') {
        Some((path, query)) => (path, Some(query.split('#').next().unwrap_or(query))),
        None => (tail.split('#').next().unwrap_or(tail), None),
    };
    Some(UrlParts {
        protocol,
        // The URL hostname is lowercased.
        hostname: host.to_ascii_lowercase(),
        host_range: hostport_start..hostport_start + host.len(),
        port,
        path,
        query,
    })
}

/// `URLSearchParams` decoding: `+` is a space, `%XX` a byte.
fn decode_query_value(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'+' => decoded.push(b' '),
            b'%' if index + 2 < bytes.len() => {
                let hex = |byte: u8| (byte as char).to_digit(16);
                match (hex(bytes[index + 1]), hex(bytes[index + 2])) {
                    (Some(high), Some(low)) => {
                        decoded.push((high * 16 + low) as u8);
                        index += 2;
                    }
                    _ => decoded.push(b'%'),
                }
            }
            byte => decoded.push(byte),
        }
        index += 1;
    }
    String::from_utf8_lossy(&decoded).into_owned()
}

fn stream_parameter(parts: &UrlParts, name: &str) -> Option<String> {
    if let Some(query) = parts.query {
        for pair in query.split('&') {
            let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
            if decode_query_value(key) == name {
                return Some(decode_query_value(value));
            }
        }
    }
    // HLS segment URLs carry their parameters as path segments.
    let segments: Vec<&str> = parts.path.split('/').collect();
    let index = segments
        .iter()
        .skip(1)
        .position(|segment| *segment == name)?
        + 1;
    let value = segments.get(index + 1)?;
    // Only the comma escape is undone, in either case.
    let mut unescaped = String::with_capacity(value.len());
    let mut rest = *value;
    while let Some(at) = rest.find("%2") {
        let (head, tail) = rest.split_at(at);
        if tail.len() >= 3 && tail[2..].starts_with(['C', 'c']) {
            unescaped.push_str(head);
            unescaped.push(',');
            rest = &tail[3..];
        } else {
            unescaped.push_str(&rest[..at + 2]);
            rest = &rest[at + 2..];
        }
    }
    unescaped.push_str(rest);
    Some(unescaped)
}

/// The URL on the backup server, or `None` when the URL has none.
pub fn get_google_video_fallback_url(url: &str) -> Option<String> {
    let parts = parse_url(url)?;
    if !parts.hostname.ends_with(".googlevideo.com") {
        return None;
    }
    let mn = stream_parameter(&parts, "mn")?;
    let server = mn.split(',').nth(1)?;
    let fvip = stream_parameter(&parts, "fvip")?;
    let valid_server = server.strip_prefix("sn-").is_some_and(|rest| {
        !rest.is_empty()
            && rest
                .chars()
                .all(|c| c.is_ascii_digit() || c.is_ascii_lowercase() || c == '-')
    });
    if !valid_server || fvip.is_empty() || !fvip.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let hostname = format!("rr{fvip}---{server}.googlevideo.com");
    if parts.hostname == hostname {
        return None;
    }
    let mut fallback = String::with_capacity(url.len());
    fallback.push_str(&url[..parts.host_range.start]);
    fallback.push_str(&hostname);
    fallback.push_str(&url[parts.host_range.end..]);
    Some(fallback)
}

/// Shaka's retry parameters, as far as this module touches them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RetryParameters {
    pub max_attempts: u32,
    pub connection_timeout: u64,
}

/// A Shaka request: its URIs and retry parameters.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GoogleVideoRequest {
    pub uris: Vec<String>,
    pub retry_parameters: RetryParameters,
}

/// Gives up on an unresponsive node as quickly as the other googlevideo
/// requests do, so the retry can use the backup server. Requests without
/// one keep the configured timeout, as high-latency networks can take
/// longer to answer. Shaka retries with the same request, so this runs
/// for every attempt; the parameters are replaced, not mutated in place
/// for anyone sharing the old value.
pub fn set_google_video_connection_timeout(
    request: &mut GoogleVideoRequest,
    configured_timeout: u64,
) {
    let connection_timeout = match request.uris.first() {
        Some(uri) if get_google_video_fallback_url(uri).is_some() => {
            GOOGLEVIDEO_CONNECTION_TIMEOUT_MS
        }
        _ => configured_timeout,
    };
    request.retry_parameters = RetryParameters {
        connection_timeout,
        ..request.retry_parameters
    };
}

/// What one caller-performed request came back as.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FetchOutcome<T, E> {
    Response {
        status: u16,
        value: T,
    },
    /// The request failed outright (a rejected `fetch`).
    Failed(E),
    /// The connection timer fired before any response.
    TimedOut,
}

/// Why [`GoogleVideoFallback::fetch_google_video`] gave up.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FetchError<E> {
    Failed(E),
    TimedOut,
}

/// The session state: nodes that did not respond, and whether the
/// assigned node is always skipped (for example a cache that is often
/// slow but still responds).
#[derive(Debug, Default)]
pub struct GoogleVideoFallback {
    unreachable_hosts: HashSet<String>,
    always_use_backup_server: bool,
}

impl GoogleVideoFallback {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set_always_use_google_video_backup_server(&mut self, value: bool) {
        self.always_use_backup_server = value;
    }

    pub fn mark_google_video_host_unreachable(&mut self, url: &str) {
        let Some(parts) = parse_url(url) else {
            return;
        };
        if self.unreachable_hosts.contains(&parts.hostname)
            || get_google_video_fallback_url(url).is_none()
        {
            return;
        }
        self.unreachable_hosts.insert(parts.hostname);
    }

    /// Gives every node another chance, as they may respond to another
    /// IP address.
    pub fn forget_unreachable_google_video_hosts(&mut self) {
        self.unreachable_hosts.clear();
    }

    /// The URL on the backup server if its node did not respond before or
    /// the user always wants it, otherwise the URL unchanged.
    pub fn avoid_unreachable_google_video_host(&self, url: &str) -> String {
        if !self.always_use_backup_server {
            let known_unreachable = parse_url(url)
                .is_some_and(|parts| self.unreachable_hosts.contains(&parts.hostname));
            if !known_unreachable {
                return url.to_owned();
            }
        }
        get_google_video_fallback_url(url).unwrap_or_else(|| url.to_owned())
    }

    /// Fetches a googlevideo URL through `fetch`, switching to the backup
    /// server when its node does not respond. `fetch` receives the URL,
    /// the caller's `init` unchanged, and whether to arm the connection
    /// timer ([`GOOGLEVIDEO_CONNECTION_TIMEOUT_MS`]) for this attempt;
    /// `caller_aborted` reports the caller's own abort signal, whose
    /// failure stays on its node instead of switching. A 502 is Android's
    /// native proxy answering a connection failure, so it switches too;
    /// the caller cancels that response body.
    pub fn fetch_google_video<T, E, I>(
        &mut self,
        url: &str,
        init: &I,
        caller_aborted: impl Fn() -> bool,
        mut fetch: impl FnMut(&str, &I, bool) -> FetchOutcome<T, E>,
    ) -> Result<T, FetchError<E>> {
        let url = self.avoid_unreachable_google_video_host(url);
        if get_google_video_fallback_url(&url).is_none() {
            return match fetch(&url, init, false) {
                FetchOutcome::Response { value, .. } => Ok(value),
                FetchOutcome::Failed(error) => Err(FetchError::Failed(error)),
                FetchOutcome::TimedOut => Err(FetchError::TimedOut),
            };
        }

        match fetch(&url, init, true) {
            FetchOutcome::Response { status, value } if status != 502 => Ok(value),
            FetchOutcome::Failed(error) if caller_aborted() => Err(FetchError::Failed(error)),
            FetchOutcome::TimedOut if caller_aborted() => Err(FetchError::TimedOut),
            _ => {
                self.mark_google_video_host_unreachable(&url);
                let backup = self.avoid_unreachable_google_video_host(&url);
                match fetch(&backup, init, false) {
                    FetchOutcome::Response { value, .. } => Ok(value),
                    FetchOutcome::Failed(error) => Err(FetchError::Failed(error)),
                    FetchOutcome::TimedOut => Err(FetchError::TimedOut),
                }
            }
        }
    }

    /// An empty-response endpoint on the googlevideo server that streams
    /// `url`, or `None` for other hosts.
    pub fn get_google_video_probe_url(&self, url: &str) -> Option<String> {
        let avoided = self.avoid_unreachable_google_video_host(url);
        let parts = parse_url(&avoided)?;
        if parts.protocol != "https" || !parts.hostname.ends_with(".googlevideo.com") {
            return None;
        }
        match parts.port {
            Some(port) => Some(format!("https://{}:{port}/generate_204", parts.hostname)),
            None => Some(format!("https://{}/generate_204", parts.hostname)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stream_url(host: &str) -> String {
        format!(
            "https://{host}.googlevideo.com/videoplayback?expire=1&mn=sn-dead-1%2Csn-backup-2&fvip=4&itag=251"
        )
    }

    fn hostname(url: &str) -> String {
        parse_url(url).unwrap().hostname
    }

    #[test]
    fn the_backup_server_comes_from_the_mn_and_fvip_parameters() {
        let fallback = get_google_video_fallback_url(&stream_url("rr10---sn-dead-1")).unwrap();
        assert_eq!(hostname(&fallback), "rr4---sn-backup-2.googlevideo.com");
        assert!(fallback.contains("itag=251"));
        assert_eq!(
            get_google_video_fallback_url(&stream_url("rr4---sn-backup-2")),
            None
        );
        assert_eq!(
            get_google_video_fallback_url(
                "https://rr1---sn-a.googlevideo.com/videoplayback?itag=251"
            ),
            None
        );
        assert_eq!(
            get_google_video_fallback_url("https://example.com/videoplayback?mn=sn-a,sn-b&fvip=1"),
            None
        );
    }

    #[test]
    fn hls_segment_urls_carry_the_backup_server_in_their_path() {
        let url = "https://rr3---sn-dead-1.googlevideo.com/videoplayback/id/1/mn/sn-dead-1,sn-backup-2/fvip/3/playlist/index.m3u8/begin/0/file/seg.ts";
        assert_eq!(
            get_google_video_fallback_url(url).unwrap(),
            "https://rr3---sn-backup-2.googlevideo.com/videoplayback/id/1/mn/sn-dead-1,sn-backup-2/fvip/3/playlist/index.m3u8/begin/0/file/seg.ts"
        );
    }

    #[test]
    fn later_requests_skip_a_node_that_did_not_respond() {
        let mut fallback = GoogleVideoFallback::new();
        let url = stream_url("rr5---sn-dead-1");
        assert_eq!(fallback.avoid_unreachable_google_video_host(&url), url);
        fallback.mark_google_video_host_unreachable(&url);
        assert_eq!(
            hostname(&fallback.avoid_unreachable_google_video_host(&url)),
            "rr4---sn-backup-2.googlevideo.com"
        );
        assert_eq!(
            fallback.avoid_unreachable_google_video_host(&stream_url("rr6---sn-dead-1")),
            stream_url("rr6---sn-dead-1")
        );
        fallback.forget_unreachable_google_video_hosts();
        assert_eq!(fallback.avoid_unreachable_google_video_host(&url), url);
    }

    #[test]
    fn a_connection_that_fails_switches_to_the_backup_server() {
        let mut fallback = GoogleVideoFallback::new();
        let mut requested = Vec::new();
        let response = fallback.fetch_google_video(
            &stream_url("rr7---sn-dead-1"),
            &"POST",
            || false,
            |url, init, _armed| {
                requested.push(hostname(url));
                if requested.len() == 1 {
                    FetchOutcome::Failed("Failed to fetch")
                } else {
                    assert_eq!(*init, "POST");
                    FetchOutcome::Response {
                        status: 200,
                        value: "ok",
                    }
                }
            },
        );
        assert_eq!(response, Ok("ok"));
        assert_eq!(
            requested,
            [
                "rr7---sn-dead-1.googlevideo.com",
                "rr4---sn-backup-2.googlevideo.com"
            ]
        );
    }

    #[test]
    fn a_node_without_a_response_in_time_switches_to_the_backup_server() {
        let mut fallback = GoogleVideoFallback::new();
        let mut requested = Vec::new();
        let response: Result<&str, FetchError<&str>> = fallback.fetch_google_video(
            &stream_url("rr8---sn-dead-1"),
            &(),
            || false,
            |url, _init, armed| {
                requested.push(hostname(url));
                if requested.len() > 1 {
                    assert!(!armed, "the retry has no connection timer");
                    FetchOutcome::Response {
                        status: 200,
                        value: "ok",
                    }
                } else {
                    // The caller arms the 5s timer; it fires with no reply.
                    assert!(armed);
                    FetchOutcome::TimedOut
                }
            },
        );
        assert_eq!(response, Ok("ok"));
        assert_eq!(
            requested,
            [
                "rr8---sn-dead-1.googlevideo.com",
                "rr4---sn-backup-2.googlevideo.com"
            ]
        );
    }

    #[test]
    fn a_request_the_caller_aborts_stays_on_its_node() {
        let mut fallback = GoogleVideoFallback::new();
        let mut requests = 0;
        let response: Result<&str, FetchError<&str>> = fallback.fetch_google_video(
            &stream_url("rr9---sn-dead-1"),
            &(),
            || true,
            |_url, _init, _armed| {
                requests += 1;
                FetchOutcome::Failed("AbortError")
            },
        );
        assert_eq!(response, Err(FetchError::Failed("AbortError")));
        assert_eq!(requests, 1);
        assert_eq!(
            fallback.avoid_unreachable_google_video_host(&stream_url("rr9---sn-dead-1")),
            stream_url("rr9---sn-dead-1")
        );
    }

    #[test]
    fn a_502_from_the_native_proxy_switches_to_the_backup_server() {
        let mut fallback = GoogleVideoFallback::new();
        let mut requested = Vec::new();
        let response: Result<&str, FetchError<&str>> = fallback.fetch_google_video(
            &stream_url("rr11---sn-dead-1"),
            &(),
            || false,
            |url, _init, _armed| {
                requested.push(hostname(url));
                FetchOutcome::Response {
                    status: if requested.len() == 1 { 502 } else { 200 },
                    value: if requested.len() == 1 { "" } else { "ok" },
                }
            },
        );
        assert_eq!(response, Ok("ok"));
        assert_eq!(
            requested,
            [
                "rr11---sn-dead-1.googlevideo.com",
                "rr4---sn-backup-2.googlevideo.com"
            ]
        );
    }

    #[test]
    fn a_malformed_escape_in_an_hls_path_keeps_the_original_server() {
        assert_eq!(
            get_google_video_fallback_url(
                "https://rr3---sn-a.googlevideo.com/videoplayback/mn/%E0%A4%A/fvip/3"
            ),
            None
        );
    }

    #[test]
    fn hls_paths_may_encode_the_comma_between_servers_in_lowercase() {
        let fallback = get_google_video_fallback_url(
            "https://rr3---sn-a.googlevideo.com/videoplayback/mn/sn-a%2csn-b/fvip/3",
        )
        .unwrap();
        assert_eq!(hostname(&fallback), "rr3---sn-b.googlevideo.com");
    }

    #[test]
    fn the_backup_server_can_be_used_for_every_request() {
        let mut fallback = GoogleVideoFallback::new();
        fallback.set_always_use_google_video_backup_server(true);
        assert_eq!(
            hostname(
                &fallback.avoid_unreachable_google_video_host(&stream_url("rr12---sn-slow-1"))
            ),
            "rr4---sn-backup-2.googlevideo.com"
        );
        let without_backup = "https://rr1---sn-a.googlevideo.com/videoplayback?itag=251";
        assert_eq!(
            fallback.avoid_unreachable_google_video_host(without_backup),
            without_backup
        );

        let mut requested = Vec::new();
        let response: Result<&str, FetchError<&str>> = fallback.fetch_google_video(
            &stream_url("rr12---sn-slow-1"),
            &(),
            || false,
            |url, _init, armed| {
                requested.push(hostname(url));
                assert!(!armed, "no timer once already on the backup server");
                FetchOutcome::Response {
                    status: 200,
                    value: "ok",
                }
            },
        );
        assert_eq!(response, Ok("ok"));
        assert_eq!(requested, ["rr4---sn-backup-2.googlevideo.com"]);
    }

    #[test]
    fn segment_requests_on_the_backup_server_keep_the_configured_timeout() {
        let configured_timeout = 10_000;
        let retry_parameters = RetryParameters {
            max_attempts: 2,
            connection_timeout: configured_timeout,
        };
        let mut request = GoogleVideoRequest {
            uris: vec![stream_url("rr10---sn-dead-1")],
            retry_parameters,
        };

        set_google_video_connection_timeout(&mut request, configured_timeout);
        assert_eq!(
            request.retry_parameters.connection_timeout,
            GOOGLEVIDEO_CONNECTION_TIMEOUT_MS
        );
        assert_eq!(retry_parameters.connection_timeout, configured_timeout);

        // Shaka retries with the same request after the filter moved it
        // to the backup server.
        request.uris = vec![get_google_video_fallback_url(&request.uris[0]).unwrap()];
        set_google_video_connection_timeout(&mut request, configured_timeout);
        assert_eq!(
            request.retry_parameters.connection_timeout,
            configured_timeout
        );
        assert_eq!(request.retry_parameters.max_attempts, 2);
    }

    #[test]
    fn probe_url_is_the_empty_response_endpoint_on_the_streaming_server() {
        let fallback = GoogleVideoFallback::new();
        assert_eq!(
            fallback
                .get_google_video_probe_url(&stream_url("rr10---sn-dead-1"))
                .unwrap(),
            "https://rr10---sn-dead-1.googlevideo.com/generate_204"
        );
        assert_eq!(
            fallback.get_google_video_probe_url("https://example.com/videoplayback"),
            None
        );
        assert_eq!(fallback.get_google_video_probe_url("not a url"), None);
    }
}

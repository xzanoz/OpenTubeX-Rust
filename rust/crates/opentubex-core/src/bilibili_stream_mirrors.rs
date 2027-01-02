//! Pure parts of upstream `src/bilibiliStreamMirrors.js` and
//! `src/renderer/helpers/player/alternativeServers.js` (f2a5ab4a0c).
//!
//! Bilibili has each stream on two servers and assigns one at random; either
//! can accept a request and then send nothing for many seconds. The caller
//! asks Bilibili's playurl API for both servers (3 s timeout, silent fallback
//! to the assigned servers on any failure) and hands the extracted stream
//! URLs here; fetching and JSON decoding stay with the caller. The player
//! side then offers both URIs to Shaka and switches server when the
//! preferred one stalls.
//!
//! Mirror URLs come from an untrusted response, so only `https://` URLs
//! without userinfo and within the usual length cap are accepted. The signed
//! path and query are kept byte for byte: only the host is ever compared.

/// Timeout for the playurl request that asks for both servers.
pub const MIRROR_REQUEST_TIMEOUT_MS: u64 = 3_000;
/// Same URL length cap as the other external-media checks.
pub const MAX_MIRROR_URL_LEN: usize = 8192;
/// Servers usually send data within a few hundred milliseconds; Bilibili's
/// can then take many seconds for a part they haven't cached.
pub const INITIAL_PATIENCE_MS: u64 = 1_500;
/// Tries both servers twice, and switches without the long delay that an
/// overloaded server would need.
pub const TWO_SERVER_MAX_ATTEMPTS: u32 = 4;
pub const TWO_SERVER_BASE_DELAY_MS: u64 = 50;

/// The playurl query for a Bilibili video page, or `None` when the page is
/// not a Bilibili video or no format names the part (`cid`) it belongs to.
/// Mirrors the guard in `addBilibiliStreamMirrors`: without both, the caller
/// keeps the assigned servers and asks nothing.
pub fn mirror_request_query(webpage_url: &str, format_urls: &[Option<&str>]) -> Option<String> {
    let (bvid, aid) = video_id(webpage_url)?;
    let cid = format_urls.iter().flatten().find_map(|url| part_cid(url))?;
    let id = match (bvid, aid) {
        (Some(bvid), _) => format!("bvid={bvid}"),
        (None, Some(aid)) => format!("avid={aid}"),
        (None, None) => return None,
    };
    Some(format!("{id}&cid={cid}&fnval=4048&fourk=1&try_look=1"))
}

/// `^https?://(?:www|m)\.bilibili\.com/video/(?:(BV[\dA-Za-z]{10})|av(\d+))(?:[/?#]|$)`
fn video_id(url: &str) -> Option<(Option<&str>, Option<&str>)> {
    let rest = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))?;
    let rest = rest
        .strip_prefix("www.bilibili.com/video/")
        .or_else(|| rest.strip_prefix("m.bilibili.com/video/"))?;
    let end = rest
        .find(|c| matches!(c, '/' | '?' | '#'))
        .unwrap_or(rest.len());
    let id = &rest[..end];
    if let Some(bv) = id.strip_prefix("BV") {
        if bv.len() == 10 && bv.bytes().all(|b| b.is_ascii_alphanumeric()) {
            return Some((Some(id), None));
        }
        return None;
    }
    let aid = id.strip_prefix("av")?;
    (!aid.is_empty() && aid.bytes().all(|b| b.is_ascii_digit())).then_some((None, Some(aid)))
}

/// `^/upgcxcode/\d+/\d+/(\d+)/` on the URL's path: the files are named after
/// the part of the video that they belong to.
fn part_cid(url: &str) -> Option<&str> {
    let path = url_path(url)?;
    let mut parts = path.strip_prefix("/upgcxcode/")?.split('/');
    fn digits<'a>(part: Option<&'a str>) -> Option<&'a str> {
        part.filter(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
    }
    digits(parts.next())?;
    digits(parts.next())?;
    digits(parts.next())
}

/// Host (with port, as `URL.host`) of an absolute URL, or `None`.
fn url_host(url: &str) -> Option<&str> {
    let rest = url.split_once("://")?.1;
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let host = &rest[..end];
    (!host.is_empty()).then_some(host)
}

/// Pathname of an absolute URL, or `None`. Query and fragment are dropped;
/// the path itself is returned untouched.
fn url_path(url: &str) -> Option<&str> {
    let rest = url.split_once("://")?.1;
    let start = rest.find('/')?;
    let path = &rest[start..];
    let end = path.find(['?', '#']).unwrap_or(path.len());
    Some(&path[..end])
}

/// A mirror candidate the player may be sent to: https only, no userinfo,
/// within the length cap, no whitespace or control characters.
fn acceptable_mirror(url: &str) -> bool {
    url.len() <= MAX_MIRROR_URL_LEN
        && url.starts_with("https://")
        && !url.chars().any(|c| c.is_whitespace() || c.is_control())
        && url_host(url).is_some_and(|host| !host.contains('@'))
}

/// One format after mirror assignment: `url` may have been swapped with the
/// mirror so every format starts on the same server.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MirroredFormat {
    pub url: Option<String>,
    pub mirror_url: Option<String>,
}

/// Port of the mapping half of `addBilibiliStreamMirrors`.
///
/// `streams` is every dash video+audio stream's `[baseUrl, ...backupUrl]`
/// list from the playurl answer; `format_urls` are the yt-dlp format URLs in
/// order. A format gets the other server's URL for the same path as its
/// mirror. The first mirrored format fixes the preferred host: later formats
/// prefer a mirror on that host, and a format assigned to the other host is
/// swapped so audio and video switch servers together. Formats without a
/// mirror (or with only unacceptable candidates) keep their URL alone, so a
/// bad answer never breaks playback.
pub fn assign_mirrors(
    format_urls: &[Option<&str>],
    streams: &[Vec<Option<&str>>],
) -> Vec<MirroredFormat> {
    // path -> acceptable server URLs for that file, answer order kept.
    let mut servers: Vec<(&str, Vec<&str>)> = Vec::new();
    for stream in streams {
        let urls: Vec<&str> = stream
            .iter()
            .flatten()
            .copied()
            .filter(|url| acceptable_mirror(url))
            .collect();
        if let Some(path) = urls.first().and_then(|url| url_path(url)) {
            match servers.iter_mut().find(|(known, _)| *known == path) {
                Some((_, known)) => *known = urls,
                None => servers.push((path, urls)),
            }
        }
    }

    let mut first_host: Option<&str> = None;
    format_urls
        .iter()
        .map(|format_url| {
            let unchanged = MirroredFormat {
                url: format_url.map(str::to_owned),
                mirror_url: None,
            };
            let Some(url) = format_url else {
                return unchanged;
            };
            let (Some(host), Some(path)) = (url_host(url), url_path(url)) else {
                return unchanged;
            };
            let others: Vec<&str> = servers
                .iter()
                .find(|(known, _)| *known == path)
                .map(|(_, urls)| {
                    urls.iter()
                        .copied()
                        .filter(|candidate| url_host(candidate) != Some(host))
                        .collect()
                })
                .unwrap_or_default();
            let mirror = others
                .iter()
                .copied()
                .find(|candidate| url_host(candidate) == first_host)
                .or_else(|| others.first().copied());
            let Some(mirror) = mirror else {
                return unchanged;
            };
            let preferred = *first_host.get_or_insert(host);
            if host != preferred && url_host(mirror) == Some(preferred) {
                MirroredFormat {
                    url: Some(mirror.to_owned()),
                    mirror_url: Some((*url).to_owned()),
                }
            } else {
                MirroredFormat {
                    url: Some((*url).to_owned()),
                    mirror_url: Some(mirror.to_owned()),
                }
            }
        })
        .collect()
}

/// What one attempt of a two-server segment request should use. The caller
/// (Shaka request filter) reverses the URI list when `reverse_uris`, because
/// Shaka requests the next URI with each attempt, and applies the timeouts
/// over its configured retry parameters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ServerChoice {
    pub reverse_uris: bool,
    pub connection_timeout_ms: u64,
    pub stall_timeout_ms: u64,
}

/// Port of `createServerSelector`: neither server is always faster, so a
/// segment the preferred server doesn't send in time comes from the other
/// one, which is then preferred. Of several requests that fail together,
/// only the first one switches. When even the other server doesn't send the
/// first audio and video in time the connection is slow, so patience doubles
/// instead of switching back and forth.
#[derive(Clone, Debug)]
pub struct ServerSelector {
    preferred_index: usize,
    patience_ms: u64,
    requests_since_switch: u64,
}

impl Default for ServerSelector {
    fn default() -> Self {
        Self::new()
    }
}

impl ServerSelector {
    pub fn new() -> Self {
        Self {
            preferred_index: 0,
            patience_ms: INITIAL_PATIENCE_MS,
            requests_since_switch: u64::MAX,
        }
    }

    /// Runs for every attempt of a segment request. `request_index` is the
    /// preferred index the request's first attempt used (the caller keeps it
    /// per request, upstream's WeakMap); pass the returned
    /// `first_attempt_index` back on retries. Returns `None` for streams on
    /// one server, which keep the configured timeouts.
    pub fn select(
        &mut self,
        uri_count: usize,
        attempt: u32,
        first_attempt_index: Option<usize>,
        configured_connection_timeout_ms: u64,
        configured_stall_timeout_ms: u64,
    ) -> Option<(ServerChoice, usize)> {
        if uri_count != 2 {
            return None;
        }
        let index = if attempt == 0 {
            self.requests_since_switch = self.requests_since_switch.saturating_add(1);
            self.preferred_index
        } else {
            first_attempt_index?
        };
        if attempt > 0 && (index + attempt as usize - 1) % 2 == self.preferred_index {
            if self.requests_since_switch <= 2 {
                self.patience_ms = self.patience_ms.saturating_mul(2);
            }
            self.preferred_index = 1 - self.preferred_index;
            self.requests_since_switch = 0;
        }
        let timeout = self
            .patience_ms
            .saturating_mul(2u64.saturating_pow(attempt));
        Some((
            ServerChoice {
                reverse_uris: attempt == 0 && self.preferred_index == 1,
                connection_timeout_ms: timeout.min(configured_connection_timeout_ms),
                stall_timeout_ms: timeout.min(configured_stall_timeout_ms),
            },
            index,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const AKAMAI: &str = "https://upos-hz-mirrorakam.akamaized.net/upgcxcode/89/45/123";
    const MIRROR: &str = "https://upos-sz-mirrorcosov.bilivideo.com/upgcxcode/89/45/123";

    #[test]
    fn mirror_query_needs_a_bilibili_video_and_a_part() {
        let formats = [Some(
            "https://cdn.example/upgcxcode/89/45/123/123-30080.m4s?upsig=a",
        )];
        assert_eq!(
            mirror_request_query("https://www.bilibili.com/video/BV1aaaaaaaaa?p=2", &formats)
                .as_deref(),
            Some("bvid=BV1aaaaaaaaa&cid=123&fnval=4048&fourk=1&try_look=1")
        );
        assert_eq!(
            mirror_request_query("https://m.bilibili.com/video/av12345/", &formats).as_deref(),
            Some("avid=12345&cid=123&fnval=4048&fourk=1&try_look=1")
        );
        // Not a Bilibili video, a malformed id, and no part named: ask nothing.
        assert_eq!(
            mirror_request_query("https://example.com/video/BV1aaaaaaaaa", &formats),
            None
        );
        assert_eq!(
            mirror_request_query("https://www.bilibili.com/video/BV1short", &formats),
            None
        );
        assert_eq!(
            mirror_request_query(
                "https://www.bilibili.com/video/BV1aaaaaaaaa",
                &[Some("https://cdn.example/other.m4s")]
            ),
            None
        );
    }

    #[test]
    fn audio_and_video_start_on_the_same_server() {
        // Upstream mobile test: video assigned Akamai, audio assigned the
        // mirror, one format only signed-in users get has no stream entry.
        let owned_formats = [
            format!("{AKAMAI}/123-30080.m4s?upsig=a"),
            format!("{MIRROR}/123-30280.m4s?upsig=b"),
            format!("{MIRROR}/123-30120.m4s?upsig=c"),
        ];
        let formats: Vec<Option<&str>> =
            owned_formats.iter().map(|url| Some(url.as_str())).collect();
        let stream = |id: u32| {
            vec![
                Some(format!("{MIRROR}/123-{id}.m4s?upsig=d")),
                Some(format!("{AKAMAI}/123-{id}.m4s?upsig=e")),
            ]
        };
        let owned_streams = [stream(30080), stream(30280)];
        let streams: Vec<Vec<Option<&str>>> = owned_streams
            .iter()
            .map(|urls| urls.iter().map(|url| url.as_deref()).collect())
            .collect();
        let assigned = assign_mirrors(&formats, &streams);
        let urls: Vec<_> = assigned.iter().map(|f| f.url.as_deref()).collect();
        let mirrors: Vec<_> = assigned.iter().map(|f| f.mirror_url.as_deref()).collect();
        assert_eq!(
            urls,
            [
                Some(format!("{AKAMAI}/123-30080.m4s?upsig=a").as_str()),
                // Swapped onto the video's server; its own URL is the mirror.
                Some(format!("{AKAMAI}/123-30280.m4s?upsig=e").as_str()),
                Some(format!("{MIRROR}/123-30120.m4s?upsig=c").as_str()),
            ]
        );
        assert_eq!(
            mirrors,
            [
                Some(format!("{MIRROR}/123-30080.m4s?upsig=d").as_str()),
                Some(format!("{MIRROR}/123-30280.m4s?upsig=b").as_str()),
                None,
            ]
        );
    }

    #[test]
    fn untrusted_mirror_candidates_are_dropped_not_played() {
        let format = format!("{AKAMAI}/123-30080.m4s?upsig=a");
        let long = format!(
            "https://mirror.example/123-30080.m4s?{}",
            "x".repeat(MAX_MIRROR_URL_LEN)
        );
        let assigned_url = format!("{AKAMAI}/123-30080.m4s?upsig=a");
        let streams = vec![vec![
            Some(assigned_url.as_str()),
            Some("http://mirror.example/upgcxcode/89/45/123/123-30080.m4s"),
            Some("https://user@mirror.example/upgcxcode/89/45/123/123-30080.m4s"),
            Some(long.as_str()),
        ]];
        // Only the assigned server itself survives, so there is no mirror and
        // the signed URL is untouched.
        let assigned = assign_mirrors(&[Some(format.as_str())], &streams);
        assert_eq!(assigned[0].url.as_deref(), Some(format.as_str()));
        assert_eq!(assigned[0].mirror_url, None);
        // No answer at all (request failed): assigned servers still play.
        let assigned = assign_mirrors(&[Some(format.as_str()), None], &[]);
        assert_eq!(assigned[0].mirror_url, None);
        assert_eq!(
            assigned[1],
            MirroredFormat {
                url: None,
                mirror_url: None
            }
        );
    }

    /// One request through the selector, returning the URI Shaka would send
    /// this attempt to, as in the upstream test.
    struct Request {
        uris: [&'static str; 2],
        first_index: Option<usize>,
    }

    impl Request {
        fn new() -> Self {
            Self {
                uris: ["first", "second"],
                first_index: None,
            }
        }

        fn send(
            &mut self,
            selector: &mut ServerSelector,
            attempt: u32,
        ) -> (&'static str, ServerChoice) {
            let (choice, index) = selector
                .select(2, attempt, self.first_index, 10_000, 5_000)
                .expect("two servers");
            if attempt == 0 {
                self.first_index = Some(index);
                if choice.reverse_uris {
                    self.uris.reverse();
                }
            }
            (self.uris[attempt as usize % 2], choice)
        }
    }

    #[test]
    fn segments_move_to_the_other_server_when_the_preferred_one_stalls() {
        let mut select = ServerSelector::new();
        // Audio and video requests that fail together switch the server once.
        let (mut audio, mut video) = (Request::new(), Request::new());
        let (uri, first_choice) = audio.send(&mut select, 0);
        assert_eq!(uri, "first");
        assert_eq!(video.send(&mut select, 0).0, "first");
        let patience = first_choice.connection_timeout_ms;
        assert_eq!(first_choice.stall_timeout_ms, patience);
        assert_eq!(patience, INITIAL_PATIENCE_MS);
        assert!(patience < 5_000);
        assert_eq!(audio.send(&mut select, 1).0, "second");
        assert_eq!(video.send(&mut select, 1).0, "second");
        assert!(audio.send(&mut select, 1).1.connection_timeout_ms > patience);

        // Occasional stalls keep switching quickly.
        for _ in 0..5 {
            assert_eq!(Request::new().send(&mut select, 0).0, "second");
        }
        let mut stalled = Request::new();
        stalled.send(&mut select, 0);
        assert_eq!(stalled.send(&mut select, 1).0, "first");
        let mut next = Request::new();
        let (uri, choice) = next.send(&mut select, 0);
        assert_eq!(uri, "first");
        assert_eq!(choice.connection_timeout_ms, patience);

        // On a slow connection the other server doesn't send in time either:
        // patience doubles instead of switching back and forth.
        assert_eq!(next.send(&mut select, 1).0, "second");
        let mut slow = Request::new();
        assert!(slow.send(&mut select, 0).1.connection_timeout_ms > patience);

        // When neither sends in time, both get another try with up to the
        // configured timeouts.
        let mut fresh = ServerSelector::new();
        let mut unlucky = Request::new();
        let attempts: Vec<_> = (0..4)
            .map(|attempt| unlucky.send(&mut fresh, attempt))
            .collect();
        assert_eq!(
            attempts.iter().map(|(uri, _)| *uri).collect::<Vec<_>>(),
            ["first", "second", "first", "second"]
        );
        assert!(attempts
            .windows(2)
            .all(|pair| pair[1].1.connection_timeout_ms >= pair[0].1.connection_timeout_ms));
        assert!(attempts[1].1.connection_timeout_ms > attempts[0].1.connection_timeout_ms);
        assert_eq!(attempts[3].1.connection_timeout_ms, 10_000);
        assert_eq!(attempts[3].1.stall_timeout_ms, 5_000);

        // Streams on one server keep the configured timeouts.
        assert_eq!(select.select(1, 0, None, 10_000, 5_000), None);
        assert_eq!((TWO_SERVER_MAX_ATTEMPTS, TWO_SERVER_BASE_DELAY_MS), (4, 50));
    }
}

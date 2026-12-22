//! Media-prefix stream keys and byte ranges, ported from the pure helpers
//! of `src/renderer/helpers/player/mediaPrefixCache.js`
//! (`getGoogleVideoStreamKey`, `parseByteRange`, `normalizeRedirectBaseUrl`,
//! `getHost`, and `startsWithHttp`).
//!
//! Caller boundary: fetching, the cache itself, and Shaka stay with the
//! caller (the player bridge); these helpers only read URLs, headers, and
//! bytes the caller hands in. URLs are parsed by hand, since the core takes
//! no dependencies: the scheme, host, path, and query are read the way the
//! JavaScript `URL` and `searchParams` read them for the `https` URLs these
//! helpers accept, including percent-decoding of query values. The tests
//! mirror the `getGoogleVideoStreamKey` and `parseByteRange` cases in
//! `tests/unit/media-prefix-cache.test.mjs`; the remaining helpers have no
//! JavaScript test and are covered from the source.

/// A byte range as the original returns it: `end` is `None` for an
/// open-ended range.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MediaByteRange {
    pub start: f64,
    pub end: Option<f64>,
}

/// The parts of a URL these helpers read.
struct ParsedUrl<'a> {
    scheme: String,
    hostname: String,
    pathname: &'a str,
    query: Option<&'a str>,
    fragment: Option<&'a str>,
    /// The authority as written, for rebuilding a URL unchanged apart from
    /// removed query parameters.
    authority: &'a str,
}

/// Parses an absolute URL the way `new URL` does for these helpers: a
/// scheme, an authority, and a path that defaults to `/`. Anything without
/// a scheme and authority is `None`, as `new URL` throws for it.
fn parse_url(input: &str) -> Option<ParsedUrl<'_>> {
    let (scheme, rest) = input.split_once("://")?;
    let mut scheme_chars = scheme.chars();
    if !scheme_chars.next().is_some_and(|c| c.is_ascii_alphabetic())
        || !scheme_chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
    {
        return None;
    }
    let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority = &rest[..authority_end];
    if authority.is_empty() {
        return None;
    }
    let host_port = authority.rsplit('@').next().unwrap_or(authority);
    let hostname = host_port
        .split(':')
        .next()
        .unwrap_or(host_port)
        .to_ascii_lowercase();
    if hostname.is_empty() {
        return None;
    }
    let tail = &rest[authority_end..];
    let (before_fragment, fragment) = match tail.split_once('#') {
        Some((before, fragment)) => (before, Some(fragment)),
        None => (tail, None),
    };
    let (pathname, query) = match before_fragment.split_once('?') {
        Some((pathname, query)) => (pathname, Some(query)),
        None => (before_fragment, None),
    };
    Some(ParsedUrl {
        scheme: scheme.to_ascii_lowercase(),
        hostname,
        pathname: if pathname.is_empty() { "/" } else { pathname },
        query,
        fragment,
        authority,
    })
}

/// Percent-decodes a query component the way `searchParams` does, with `+`
/// as a space. Invalid escapes stay as written.
fn decode_query_component(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'+' => {
                decoded.push(b' ');
                index += 1;
            }
            b'%' if index + 2 < bytes.len() => {
                let hex = std::str::from_utf8(&bytes[index + 1..index + 3]).unwrap_or("");
                match u8::from_str_radix(hex, 16) {
                    Ok(byte) => {
                        decoded.push(byte);
                        index += 3;
                    }
                    Err(_) => {
                        decoded.push(bytes[index]);
                        index += 1;
                    }
                }
            }
            byte => {
                decoded.push(byte);
                index += 1;
            }
        }
    }
    String::from_utf8_lossy(&decoded).into_owned()
}

/// `searchParams.get`: the first value for the name, decoded.
fn query_param(query: Option<&str>, name: &str) -> Option<String> {
    query?.split('&').find_map(|pair| {
        let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
        (decode_query_component(key) == name).then(|| decode_query_component(value))
    })
}

/// `getGoogleVideoStreamKey`: a stable byte-identity key for a googlevideo
/// `/videoplayback` URL. Two URLs with the same `(id, itag, lmt, clen)`
/// serve identical bytes even across CDN mirror redirects or refreshed
/// `expire` parameters.
pub fn get_google_video_stream_key(input: &str) -> Option<String> {
    let url = parse_url(input)?;
    if url.scheme != "https"
        || !url.hostname.ends_with(".googlevideo.com")
        || url.pathname != "/videoplayback"
    {
        return None;
    }
    let id = query_param(url.query, "id").filter(|value| !value.is_empty())?;
    let itag = query_param(url.query, "itag").filter(|value| !value.is_empty())?;
    let lmt = query_param(url.query, "lmt").filter(|value| !value.is_empty())?;
    let clen = query_param(url.query, "clen").unwrap_or_default();
    Some(format!("gv:{id}:{itag}:{lmt}:{clen}"))
}

/// The original's `/^(\d+)-(\d*)$/` on the trimmed text.
fn parse_range_text(text: &str) -> Option<MediaByteRange> {
    let (start, end) = text.trim().split_once('-')?;
    if start.is_empty() || !start.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    if !end.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let start: f64 = start.parse().ok()?;
    let end: Option<f64> = if end.is_empty() {
        None
    } else {
        Some(end.parse().ok()?)
    };
    if !start.is_finite() || start < 0.0 || end.is_some_and(|end| !end.is_finite() || end < start) {
        return None;
    }
    Some(MediaByteRange { start, end })
}

/// `parseByteRange`: a byte range from either YouTube's `range` query
/// parameter or a `Range` HTTP header, which the caller passes as
/// name/value pairs in their original order.
pub fn parse_byte_range(input: &str, headers: Option<&[(&str, &str)]>) -> Option<MediaByteRange> {
    let mut range_text = parse_url(input).and_then(|url| query_param(url.query, "range"));
    if range_text.as_deref().is_none_or(|text| text.is_empty()) {
        if let Some(headers) = headers {
            if let Some((_, value)) = headers
                .iter()
                .find(|(name, _)| name.eq_ignore_ascii_case("range"))
            {
                // The original's /^bytes=(\d+)-(\d*)$/i on the trimmed value.
                let value = value.trim();
                if value
                    .get(..6)
                    .is_some_and(|prefix| prefix.eq_ignore_ascii_case("bytes="))
                {
                    let rest = &value[6..];
                    if let Some((start, end)) = rest.split_once('-') {
                        if !start.is_empty()
                            && start.bytes().all(|byte| byte.is_ascii_digit())
                            && end.bytes().all(|byte| byte.is_ascii_digit())
                        {
                            range_text = Some(format!("{start}-{end}"));
                        }
                    }
                }
            }
        }
    }
    parse_range_text(&range_text?)
}

/// `normalizeRedirectBaseUrl`: strips `range` and `alr` from a redirected
/// googlevideo URL so it can serve as the base URL for subsequent range
/// requests. The remaining parameters keep their written form.
pub fn normalize_redirect_base_url(redirect_url: &str) -> Option<String> {
    let url = parse_url(redirect_url.trim())?;
    if url.scheme != "https" || !url.hostname.ends_with(".googlevideo.com") {
        return None;
    }
    let kept: Vec<&str> = url
        .query
        .map(|query| {
            query
                .split('&')
                .filter(|pair| {
                    let key = pair.split_once('=').map_or(*pair, |(key, _)| key);
                    let key = decode_query_component(key);
                    key != "range" && key != "alr"
                })
                .collect()
        })
        .unwrap_or_default();
    let mut normalized = format!("https://{}{}", url.authority, url.pathname);
    if !kept.is_empty() {
        normalized.push('?');
        normalized.push_str(&kept.join("&"));
    }
    if let Some(fragment) = url.fragment {
        normalized.push('#');
        normalized.push_str(fragment);
    }
    Some(normalized)
}

/// `getHost`: the hostname, or `""` for a URL that does not parse.
pub fn get_host(url: &str) -> String {
    parse_url(url).map_or_else(String::new, |parsed| parsed.hostname)
}

/// `startsWithHttp`: whether the first 4 bytes are ASCII `"http"`, which
/// YouTube's `alr=yes` uses to return an application-level redirect URL.
/// Exactly 4 bytes is not enough, as in the original.
pub fn starts_with_http(bytes: &[u8]) -> bool {
    bytes.len() > 4 && &bytes[..4] == b"http"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stream_key_matches_identical_encodes_across_mirrors_and_expiries() {
        let a = get_google_video_stream_key(
            "https://rr1---sn-a.googlevideo.com/videoplayback?id=abc123&itag=248&lmt=1700&clen=9999&expire=100&range=0-100",
        );
        let b = get_google_video_stream_key(
            "https://rr5---sn-b.googlevideo.com/videoplayback?id=abc123&itag=248&lmt=1700&clen=9999&expire=200&alr=yes",
        );
        assert_eq!(a.as_deref(), Some("gv:abc123:248:1700:9999"));
        assert_eq!(a, b);
        assert_eq!(
            get_google_video_stream_key(
                "https://example.com/videoplayback?id=abc&itag=248&lmt=1700"
            ),
            None
        );
        assert_eq!(
            get_google_video_stream_key(
                "https://rr1---sn-a.googlevideo.com/videoplayback?id=abc&itag=248"
            ),
            None
        );
    }

    #[test]
    fn byte_range_reads_query_parameters_and_range_headers() {
        assert_eq!(
            parse_byte_range(
                "https://rr1---sn-a.googlevideo.com/videoplayback?range=0-699",
                None
            ),
            Some(MediaByteRange {
                start: 0.0,
                end: Some(699.0)
            })
        );
        assert_eq!(
            parse_byte_range(
                "https://rr1---sn-a.googlevideo.com/videoplayback?range=131602-",
                None
            ),
            Some(MediaByteRange {
                start: 131602.0,
                end: None
            })
        );
        assert_eq!(
            parse_byte_range(
                "https://rr1---sn-a.googlevideo.com/videoplayback",
                Some(&[("Range", "bytes=700-2207")])
            ),
            Some(MediaByteRange {
                start: 700.0,
                end: Some(2207.0)
            })
        );
        assert_eq!(
            parse_byte_range("https://rr1---sn-a.googlevideo.com/videoplayback", None),
            None
        );
    }

    #[test]
    fn byte_range_rejects_reversed_and_malformed_ranges() {
        assert_eq!(
            parse_byte_range("https://example.com/videoplayback?range=10-5", None),
            None
        );
        assert_eq!(
            parse_byte_range("https://example.com/videoplayback?range=abc", None),
            None
        );
        assert_eq!(
            parse_byte_range("not a url", Some(&[("range", "bytes=0-")])),
            Some(MediaByteRange {
                start: 0.0,
                end: None
            })
        );
    }

    #[test]
    fn redirect_base_url_strips_range_and_alr() {
        assert_eq!(
            normalize_redirect_base_url(
                " https://rr1---sn-a.googlevideo.com/videoplayback?id=abc&range=0-100&alr=yes&itag=248 "
            )
            .as_deref(),
            Some("https://rr1---sn-a.googlevideo.com/videoplayback?id=abc&itag=248")
        );
        assert_eq!(
            normalize_redirect_base_url("https://example.com/videoplayback?range=0-100"),
            None
        );
        assert_eq!(normalize_redirect_base_url("not a url"), None);
    }

    #[test]
    fn host_and_http_prefix_follow_the_source() {
        assert_eq!(
            get_host("https://RR1---sn-a.GoogleVideo.com/videoplayback"),
            "rr1---sn-a.googlevideo.com"
        );
        assert_eq!(get_host("not a url"), "");
        assert!(starts_with_http(b"https://example.com"));
        assert!(!starts_with_http(b"http"));
        assert!(!starts_with_http(b"HTTP://example.com"));
    }
}

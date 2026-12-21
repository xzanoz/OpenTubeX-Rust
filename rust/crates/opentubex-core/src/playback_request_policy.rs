//! CDN request policy applied before Shaka sends a media segment,
//! ported from `src/renderer/helpers/player/playbackRequestPolicy.js`.
//! The `process.env.IS_CAPACITOR` default becomes an explicit parameter.
//! Where the JavaScript original throws on a missing or unparseable URI,
//! this port leaves the request unchanged. The unit tests below mirror
//! `tests/unit/playback-request-policy.test.mjs`.

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaybackRequest {
    pub uris: Vec<String>,
    pub method: String,
    pub body: Option<Vec<u8>>,
    pub headers: Vec<(String, String)>,
}

/// Hostname (lowercased, without port or credentials) and pathname of
/// an absolute URL, or `None` when it has no `scheme://` authority.
fn host_and_path(url: &str) -> Option<(String, &str)> {
    let authority_start = url.find("://")? + 3;
    let rest = &url[authority_start..];
    let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority = &rest[..authority_end];
    let host_port = authority.rsplit('@').next().unwrap_or(authority);
    let host = host_port.split(':').next().unwrap_or(host_port);
    let path = if rest[authority_end..].starts_with('/') {
        let tail = &rest[authority_end..];
        &tail[..tail.find(['?', '#']).unwrap_or(tail.len())]
    } else {
        "/"
    };
    Some((host.to_ascii_lowercase(), path))
}

/// `URLSearchParams.set`: replaces the first pair with this key in
/// place, drops later ones, and appends when the key is absent. Other
/// pairs keep their raw spelling.
fn set_query_param(url: &str, key: &str, value: &str) -> String {
    let (before_fragment, fragment) = match url.split_once('#') {
        Some((before, fragment)) => (before, Some(fragment)),
        None => (url, None),
    };
    let (base, query) = match before_fragment.split_once('?') {
        Some((base, query)) => (base, Some(query)),
        None => (before_fragment, None),
    };
    let mut pairs: Vec<String> = Vec::new();
    let mut replaced = false;
    for pair in query.into_iter().flat_map(|query| query.split('&')) {
        if pair.is_empty() {
            continue;
        }
        if pair.split('=').next() == Some(key) {
            if !replaced {
                pairs.push(format!("{key}={value}"));
                replaced = true;
            }
        } else {
            pairs.push(pair.to_string());
        }
    }
    if !replaced {
        pairs.push(format!("{key}={value}"));
    }
    let mut result = format!("{base}?{}", pairs.join("&"));
    if let Some(fragment) = fragment {
        result.push('#');
        result.push_str(fragment);
    }
    result
}

pub fn prepare_google_video_request(
    request: &mut PlaybackRequest,
    is_sabr_request: bool,
    is_capacitor: bool,
) {
    let Some(uri) = request.uris.first().cloned() else {
        return;
    };
    let Some((hostname, pathname)) = host_and_path(&uri) else {
        return;
    };
    // Invidious proxies do not support YouTube's range query parameter.
    if is_sabr_request || !hostname.ends_with(".googlevideo.com") || pathname != "/videoplayback" {
        return;
    }

    let mut url = uri;
    if !is_capacitor {
        request.method = "POST".to_string();
        request.body = Some(vec![0x78, 0]); // protobuf: { 15: 0 }, as sent by YouTube
        url = set_query_param(&url, "alr", "yes");
    }

    // Android's WebView applies a Range header again to the intercepted
    // stream. Use the CDN's query parameter so nonzero ranges are not
    // sliced twice.
    if let Some(index) = request
        .headers
        .iter()
        .position(|(name, _)| name.eq_ignore_ascii_case("range"))
    {
        let (_, value) = request.headers.remove(index);
        // `value.split('=')[1]`, which is `undefined` without an `=`.
        let range = value.split('=').nth(1).unwrap_or("undefined");
        url = set_query_param(&url, "range", range);
    }
    request.uris[0] = url;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(uri: &str, headers: &[(&str, &str)]) -> PlaybackRequest {
        PlaybackRequest {
            uris: vec![uri.to_string()],
            method: "GET".to_string(),
            body: None,
            headers: headers
                .iter()
                .map(|(name, value)| (name.to_string(), value.to_string()))
                .collect(),
        }
    }

    fn query_param<'a>(url: &'a str, key: &str) -> Option<&'a str> {
        url.split_once('?')?
            .1
            .split('#')
            .next()?
            .split('&')
            .find_map(|pair| pair.split_once('=').filter(|(name, _)| *name == key))
            .map(|(_, value)| value)
    }

    #[test]
    fn keeps_capacitor_googlevideo_segments_as_get_for_the_native_proxy() {
        for (is_sabr, is_capacitor, expected) in [
            (false, true, "GET"),
            (false, false, "POST"),
            (true, false, "GET"),
        ] {
            let mut request = request("https://example.googlevideo.com/videoplayback", &[]);
            prepare_google_video_request(&mut request, is_sabr, is_capacitor);
            assert_eq!(request.method, expected);
        }
    }

    #[test]
    fn android_sends_nonzero_cdn_byte_ranges_in_the_url_without_changing_get() {
        let mut request = request(
            "https://example.googlevideo.com/videoplayback?token=preserve%2Bthis",
            &[("Range", "bytes=259-292"), ("Accept", "*/*")],
        );
        prepare_google_video_request(&mut request, false, true);
        assert_eq!(request.method, "GET");
        assert_eq!(request.body, None);
        assert_eq!(query_param(&request.uris[0], "range"), Some("259-292"));
        assert_eq!(
            query_param(&request.uris[0], "token"),
            Some("preserve%2Bthis")
        );
        assert_eq!(
            request.headers,
            vec![("Accept".to_string(), "*/*".to_string())]
        );
    }

    #[test]
    fn desktop_keeps_its_post_body_and_cdn_range_conversion() {
        let mut request = request(
            "https://example.googlevideo.com/videoplayback?token=preserve%2Bthis",
            &[("Range", "bytes=700-767")],
        );
        prepare_google_video_request(&mut request, false, false);
        assert_eq!(request.method, "POST");
        assert_eq!(request.body, Some(vec![0x78, 0]));
        assert_eq!(query_param(&request.uris[0], "range"), Some("700-767"));
        assert_eq!(query_param(&request.uris[0], "alr"), Some("yes"));
        assert!(request.headers.is_empty());
    }

    #[test]
    fn invidious_and_sabr_requests_retain_their_original_byte_range_headers() {
        for (uri, sabr) in [
            (
                "https://invidious.example/videoplayback?token=preserve%2Bthis",
                false,
            ),
            (
                "https://example.googlevideo.com/videoplayback?token=preserve%2Bthis",
                true,
            ),
        ] {
            let mut request = request(uri, &[("Range", "bytes=259-292")]);
            let original = request.clone();
            prepare_google_video_request(&mut request, sabr, true);
            assert_eq!(request, original);
        }
    }

    #[test]
    fn android_also_converts_lowercase_range_headers() {
        let mut request = request(
            "https://example.googlevideo.com/videoplayback?range=0-5",
            &[("range", "bytes=700-767")],
        );
        prepare_google_video_request(&mut request, false, true);
        assert_eq!(
            request.uris[0],
            "https://example.googlevideo.com/videoplayback?range=700-767"
        );
        assert!(request.headers.is_empty());
    }
}

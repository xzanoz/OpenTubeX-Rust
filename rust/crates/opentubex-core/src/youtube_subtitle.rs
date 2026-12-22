//! Port of `isYouTubeSubtitleUrl` in `src/youtubeSubtitle.js`. The tests
//! below mirror the URL cases in `tests/unit/subtitle-cookies.test.mjs`,
//! plus branches of the source function.
//!
//! Only YouTube's subtitle endpoint may use the configured playback
//! cookies, so this check fails closed: the caller passes `None` for a
//! non-string value, and URL spellings the JS `new URL` would normalize
//! into acceptance (missing slashes, backslashes, dot segments, trimmed
//! whitespace) are rejected here instead. Nothing the JS rejects is
//! accepted: scheme and hostname are case-insensitive as in `URL`, an
//! explicit default port (`:443`, which `URL.port` reports as empty) is
//! allowed, any userinfo is rejected, and the first `fmt` query parameter
//! decides, percent-decoded as `URLSearchParams.get` returns it.

/// Percent-decode a query component as `URLSearchParams` does: `+` becomes
/// a space and invalid percent sequences stay literal.
fn decode_query_component(component: &str) -> Vec<u8> {
    let bytes = component.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'+' => {
                decoded.push(b' ');
                index += 1;
            }
            b'%' if index + 2 < bytes.len() => {
                let hex = |byte: u8| (byte as char).to_digit(16);
                match (hex(bytes[index + 1]), hex(bytes[index + 2])) {
                    (Some(high), Some(low)) => {
                        decoded.push((high * 16 + low) as u8);
                        index += 3;
                    }
                    _ => {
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
    decoded
}

/// Whether the value is a YouTube WebVTT or SRT subtitle request URL.
pub fn is_youtube_subtitle_url(value: Option<&str>) -> bool {
    let Some(value) = value else {
        return false;
    };
    let Some((scheme, rest)) = value.split_once("://") else {
        return false;
    };
    if !scheme.eq_ignore_ascii_case("https") {
        return false;
    }
    let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (authority, tail) = rest.split_at(authority_end);
    if authority.contains('@') {
        return false;
    }
    let (hostname, port) = match authority.split_once(':') {
        Some((hostname, port)) => (hostname, port),
        None => (authority, ""),
    };
    if !hostname.eq_ignore_ascii_case("www.youtube.com") {
        return false;
    }
    // `URL.port` is empty for an absent, empty or default (443) port.
    if !port.is_empty()
        && (!port.bytes().all(|byte| byte.is_ascii_digit())
            || port.trim_start_matches('0') != "443")
    {
        return false;
    }
    let Some(query) = tail.strip_prefix("/api/timedtext?") else {
        return false;
    };
    let query = query.split('#').next().unwrap_or("");
    for pair in query.split('&') {
        let (name, parameter) = pair.split_once('=').unwrap_or((pair, ""));
        if decode_query_component(name) == b"fmt" {
            let format = decode_query_component(parameter);
            return format == b"vtt" || format == b"srt";
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    const URL: &str =
        "https://www.youtube.com/api/timedtext?v=eeeeeeeeeee&lang=en&tlang=de&fmt=vtt&pot=test-token";

    // Mirrors tests/unit/subtitle-cookies.test.mjs; the JS `null` and `{}`
    // cases are the `None` a caller passes for a non-string value.
    #[test]
    fn accepts_only_https_youtube_webvtt_and_srt_requests() {
        assert!(is_youtube_subtitle_url(Some(URL)));
        assert!(is_youtube_subtitle_url(Some(
            &URL.replace("fmt=vtt", "fmt=srt")
        )));
        for invalid in [
            None,
            Some(""),
            Some("invalid"),
            Some(&URL.replace("https:", "http:")),
            Some(&URL.replace("www.youtube.com", "www.youtube.com.evil.test")),
            Some(&URL.replace("www.youtube.com", "evil.test")),
            Some(&URL.replace("www.youtube.com", "user:password@www.youtube.com")),
            Some(&URL.replace("www.youtube.com", "www.youtube.com:8443")),
            Some(&URL.replace("/api/timedtext", "/watch")),
            Some(&URL.replace("fmt=vtt", "fmt=json3")),
            Some("file:///tmp/cookies.txt"),
        ] {
            assert!(!is_youtube_subtitle_url(invalid), "{invalid:?}");
        }
    }

    #[test]
    fn url_normalization_that_keeps_the_endpoint_is_accepted() {
        // Scheme and hostname are case-insensitive, and `URL.port` is empty
        // for the default port.
        assert!(is_youtube_subtitle_url(Some(
            "HTTPS://WWW.YOUTUBE.COM/api/timedtext?fmt=vtt"
        )));
        assert!(is_youtube_subtitle_url(Some(
            "https://www.youtube.com:443/api/timedtext?fmt=srt"
        )));
        // `URLSearchParams.get` percent-decodes the value.
        assert!(is_youtube_subtitle_url(Some(
            "https://www.youtube.com/api/timedtext?fmt=%76tt"
        )));
    }

    #[test]
    fn the_first_fmt_parameter_decides() {
        assert!(is_youtube_subtitle_url(Some(
            "https://www.youtube.com/api/timedtext?fmt=vtt&fmt=json3"
        )));
        assert!(!is_youtube_subtitle_url(Some(
            "https://www.youtube.com/api/timedtext?fmt=json3&fmt=vtt"
        )));
        assert!(!is_youtube_subtitle_url(Some(
            "https://www.youtube.com/api/timedtext?v=eeeeeeeeeee"
        )));
        assert!(!is_youtube_subtitle_url(Some(
            "https://www.youtube.com/api/timedtext?v=eeeeeeeeeee#fmt=vtt"
        )));
        assert!(!is_youtube_subtitle_url(Some(
            "https://www.youtube.com./api/timedtext?fmt=vtt"
        )));
    }
}

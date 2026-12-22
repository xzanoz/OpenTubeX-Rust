//! Shared YouTube and media links, ported from
//! `src/renderer/helpers/sharedYoutubeLink.js`.
//!
//! Caller boundary: Autolinker stays with the caller. It runs
//! `Autolinker.parse(text, { email: false, phone: false })`, keeps the
//! matches whose type is `url`, and passes their `getUrl()` hrefs here
//! in order; that is also what turns a bare `youtube.com/watch?...`
//! into an `http://` href and strips surrounding punctuation. This
//! module owns the decision logic over those hrefs: which one is a
//! YouTube link worth opening, and which is the first media link the
//! caller's `shouldOpenExternalMediaUrl` predicate accepts (the
//! Invidious instance URL is bound into that predicate by the caller).
//! A non-string share text has no candidates, so it yields `None`
//! through an empty list. URL reading here covers what the JavaScript
//! checks on a parsed `URL` — protocol, hostname, username, password,
//! pathname, and the `v` search parameter — without a URL dependency;
//! exotic normalizations the WHATWG parser performs (dot segments,
//! IDNA, percent-encoding of the path) are not reproduced, and such an
//! href simply fails the host and path checks below. The cases in
//! `tests/unit/android-incoming-share.test.mjs` are mirrored as
//! candidate lists, which is what Autolinker hands over for those
//! texts.

/// Hosts a shared YouTube link may point at, in the JavaScript set's
/// order.
pub const YOUTUBE_HOSTS: [&str; 5] = [
    "youtube.com",
    "www.youtube.com",
    "m.youtube.com",
    "music.youtube.com",
    "youtu.be",
];

/// `isVideoId` from `src/sharedUtils.js`: exactly 11 word or dash
/// characters.
pub fn is_video_id(value: &str) -> bool {
    value.len() == 11
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
}

/// The parts of an href the JavaScript reads off a parsed `URL`.
struct ParsedUrl<'a> {
    protocol: &'a str,
    hostname: String,
    username: &'a str,
    password: &'a str,
    pathname: &'a str,
    query: Option<&'a str>,
}

/// Read an href the way `new URL(href)` would expose it, or `None`
/// where the constructor throws: no scheme, a scheme-relative or
/// hostless `http(s)` URL, or a port outside 0–65535.
fn parse_url(href: &str) -> Option<ParsedUrl<'_>> {
    let (scheme, rest) = href.split_once(':')?;
    if scheme.is_empty()
        || !scheme.bytes().enumerate().all(|(index, byte)| {
            byte.is_ascii_alphanumeric() || (index > 0 && matches!(byte, b'+' | b'-' | b'.'))
        })
        || !scheme.as_bytes()[0].is_ascii_alphabetic()
    {
        return None;
    }
    let Some(authority_and_path) = rest.strip_prefix("//") else {
        // Opaque-path URL such as mailto:test@youtube.com: no hostname,
        // so it can never pass the host check.
        return Some(ParsedUrl {
            protocol: scheme,
            hostname: String::new(),
            username: "",
            password: "",
            pathname: rest,
            query: None,
        });
    };
    let authority_end = authority_and_path
        .find(['/', '?', '#'])
        .unwrap_or(authority_and_path.len());
    let authority = &authority_and_path[..authority_end];
    let tail = &authority_and_path[authority_end..];
    let (userinfo, host_port) = match authority.rsplit_once('@') {
        Some((userinfo, host_port)) => (userinfo, host_port),
        None => ("", authority),
    };
    let (username, password) = match userinfo.split_once(':') {
        Some((username, password)) => (username, password),
        None => (userinfo, ""),
    };
    let (host, port) = match host_port.rsplit_once(':') {
        Some((host, port)) if !host.ends_with(']') => (host, Some(port)),
        _ => (host_port, None),
    };
    if let Some(port) = port.filter(|port| !port.is_empty()) {
        if !port.bytes().all(|byte| byte.is_ascii_digit())
            || port.parse::<u32>().map_or(true, |port| port > 65535)
        {
            return None;
        }
    }
    let hostname = host.to_ascii_lowercase();
    if hostname.is_empty() && matches!(scheme.to_ascii_lowercase().as_str(), "http" | "https") {
        return None;
    }
    let (pathname, query) = match tail.split_once('?') {
        Some((pathname, query)) => (pathname, Some(query.split('#').next().unwrap_or(""))),
        None => (tail.split('#').next().unwrap_or(""), None),
    };
    Some(ParsedUrl {
        protocol: scheme,
        hostname,
        username,
        password,
        pathname: if pathname.is_empty() { "/" } else { pathname },
        query,
    })
}

/// `url.searchParams.get('v')`: the first `v` parameter, percent- and
/// plus-decoded.
fn watch_video_id(query: Option<&str>) -> Option<String> {
    let query = query?;
    for pair in query.split('&') {
        let (name, value) = pair.split_once('=').unwrap_or((pair, ""));
        if name == "v" {
            return Some(percent_decode(value));
        }
    }
    None
}

fn percent_decode(value: &str) -> String {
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
    String::from_utf8_lossy(&decoded).into_owned()
}

/// Extract a YouTube URL from a share that may also contain a video
/// title: the first candidate href that is an `http(s)` URL on a
/// YouTube host without credentials, where a `youtu.be` link carries
/// exactly one video ID segment and a `/watch` link carries an exact
/// video ID in `v`.
pub fn extract_shared_youtube_link<'a>(candidates: &[&'a str]) -> Option<&'a str> {
    for href in candidates {
        let Some(url) = parse_url(href) else {
            continue;
        };
        if url.hostname == "youtu.be" {
            let segment = url.pathname.strip_prefix('/').unwrap_or(url.pathname);
            let segment = segment.strip_suffix('/').unwrap_or(segment);
            if !is_video_id(segment) {
                continue;
            }
        }
        if url.pathname == "/watch" && !watch_video_id(url.query).is_some_and(|id| is_video_id(&id))
        {
            continue;
        }
        let protocol = url.protocol.to_ascii_lowercase();
        if (protocol == "https" || protocol == "http")
            && YOUTUBE_HOSTS.contains(&url.hostname.as_str())
            && url.username.is_empty()
            && url.password.is_empty()
        {
            return Some(href);
        }
    }
    None
}

/// Extract the first non-YouTube web URL for yt-dlp, e.g. an Instagram
/// reel: the first candidate the caller's predicate accepts.
pub fn extract_shared_media_link<'a>(
    candidates: &[&'a str],
    should_open_external_media_url: impl Fn(&str) -> bool,
) -> Option<&'a str> {
    candidates
        .iter()
        .copied()
        .find(|href| should_open_external_media_url(href))
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "abcdefghijk";

    #[test]
    fn finds_youtube_urls_among_unrelated_links() {
        // Mirrors tests/unit/android-incoming-share.test.mjs: Autolinker
        // hands over these hrefs for the titled and punctuated texts.
        let short = format!("https://youtu.be/{ID}?t=42");
        assert_eq!(extract_shared_youtube_link(&[&short]), Some(short.as_str()));
        assert_eq!(
            extract_shared_youtube_link(&["https://example.com", &short]),
            Some(short.as_str())
        );
        for host in [
            "youtube.com",
            "www.youtube.com",
            "m.youtube.com",
            "music.youtube.com",
        ] {
            let href = format!("http://{host}/watch?v={ID}");
            assert_eq!(
                extract_shared_youtube_link(&[&href]),
                Some(href.as_str()),
                "{host}"
            );
        }
        for path in ["shorts", "live"] {
            let href = format!("https://www.youtube.com/{path}/{ID}");
            assert_eq!(extract_shared_youtube_link(&[&href]), Some(href.as_str()));
        }
    }

    #[test]
    fn rejects_unsupported_hosts_credentials_and_missing_links() {
        assert_eq!(extract_shared_youtube_link(&[]), None);
        for href in [
            format!("https://youtube.com.evil.test/watch?v={ID}"),
            format!("https://evil.test/watch?v={ID}"),
            format!("https://user:pass@youtube.com/watch?v={ID}"),
            format!("https://user@youtube.com/watch?v={ID}"),
            format!("https://:pass@youtube.com/watch?v={ID}"),
            "mailto:test@youtube.com".to_string(),
            format!("https://youtube.com:999999/watch?v={ID}"),
            format!("ftp://youtube.com/watch?v={ID}"),
        ] {
            assert_eq!(extract_shared_youtube_link(&[&href]), None, "{href}");
        }
    }

    #[test]
    fn short_links_require_exactly_one_video_id_segment() {
        for path in ["invalid", "", &format!("{ID}extra"), &format!("{ID}/more")] {
            let href = format!("https://youtu.be/{path}");
            assert_eq!(extract_shared_youtube_link(&[&href]), None, "{path}");
        }
        let href = format!("https://youtu.be/{ID}/?t=42");
        assert_eq!(extract_shared_youtube_link(&[&href]), Some(href.as_str()));
        let valid = format!("https://youtu.be/{ID}");
        assert_eq!(
            extract_shared_youtube_link(&["https://youtu.be/invalid", &valid]),
            Some(valid.as_str())
        );
        assert_eq!(
            extract_shared_youtube_link(&["https://youtube.com/@channel"]),
            Some("https://youtube.com/@channel")
        );
    }

    #[test]
    fn watch_links_require_an_exact_video_id() {
        for query in [
            "",
            "?v=",
            "?v=invalid",
            &format!("?v={ID}X"),
            &format!("?v={ID}%20"),
            "?v=abcdefghij%2F",
        ] {
            let href = format!("https://youtube.com/watch{query}");
            assert_eq!(extract_shared_youtube_link(&[&href]), None, "{query}");
        }
        let url = format!("https://youtube.com/watch?v={ID}&t=42&list=PL-test");
        assert_eq!(extract_shared_youtube_link(&[&url]), Some(url.as_str()));
        let truncated = format!("https://youtube.com/watch?v={ID}X");
        assert_eq!(
            extract_shared_youtube_link(&[&truncated, &url]),
            Some(url.as_str())
        );
    }

    #[test]
    fn media_link_is_the_first_candidate_the_predicate_accepts() {
        // The predicate stands in for shouldOpenExternalMediaUrl bound
        // to the Invidious instance; its own cases live in
        // external_media_url.rs.
        let accepts = |href: &str| {
            href.starts_with("https://www.instagram.com/") || href.starts_with("http://vimeo.com/")
        };
        let reel = "https://www.instagram.com/reel/abc123/?igsh=xyz";
        assert_eq!(extract_shared_media_link(&[reel], accepts), Some(reel));
        assert_eq!(
            extract_shared_media_link(&["http://vimeo.com/12345"], accepts),
            Some("http://vimeo.com/12345")
        );
        assert_eq!(extract_shared_media_link(&[], accepts), None);
        assert_eq!(
            extract_shared_media_link(&["https://example.com"], accepts),
            None
        );
    }

    #[test]
    fn video_id_is_exactly_eleven_word_or_dash_characters() {
        assert!(is_video_id(ID));
        assert!(is_video_id("aB3-_xY9zQ0"));
        assert!(!is_video_id("abcdefghij"));
        assert!(!is_video_id("abcdefghijkl"));
        assert!(!is_video_id("abcde ghijk"));
        assert!(!is_video_id(""));
    }
}

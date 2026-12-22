//! Return YouTube Dislike instances and request URLs, ported from
//! `src/renderer/helpers/returnyoutubedislike.js`.
//!
//! Caller boundary: the caller reads the configured instance URL from
//! the settings store, performs the fetch (the native HTTP client on
//! Capacitor, `fetch` elsewhere), parses the JSON, and reads its
//! `dislikes` field. This module only lists the known instances and
//! builds the request URL. URL parsing is approximated for the
//! hierarchical URLs an instance setting holds; a value JavaScript's
//! `new URL` would reject is `None` here. No JS unit test covers this
//! file, so the tests below follow the branches of the source.

/// The well-known Return YouTube Dislike API instances users can pick in
/// the settings instead of remembering or typing the URL.
pub fn get_ryd_instances() -> [&'static str; 2] {
    [
        "https://ryd-proxy.kavin.rocks",
        "https://returnyoutubedislikeapi.com",
    ]
}

/// `encodeURIComponent`: everything but `A-Z a-z 0-9 - _ . ! ~ * ' ( )`
/// is percent-encoded UTF-8.
fn encode_uri_component(text: &str) -> String {
    let mut encoded = String::new();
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
            | b')' => encoded.push(byte as char),
            _ => encoded.push_str(&format!("%{byte:02X}")),
        }
    }
    encoded
}

/// The hostname of a URL the way `new URL(url).hostname` reports it:
/// lowercased, without userinfo or port. `None` when the value has no
/// valid scheme, which is where `new URL` throws. An opaque URL such as
/// `mailto:x` has an empty hostname.
fn hostname(url: &str) -> Option<String> {
    let (scheme, rest) = url.split_once(':')?;
    let mut scheme_chars = scheme.chars();
    if !scheme_chars.next().is_some_and(|c| c.is_ascii_alphabetic())
        || !scheme_chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
    {
        return None;
    }
    let Some(authority) = rest.strip_prefix("//") else {
        return Some(String::new());
    };
    let authority = authority.split(['/', '?', '#']).next().unwrap_or("");
    let host_port = authority.rsplit('@').next().unwrap_or("");
    let host = if let Some(end) = host_port.strip_prefix('[').and_then(|h| h.find(']')) {
        &host_port[..end + 2]
    } else {
        host_port.split(':').next().unwrap_or("")
    };
    if host.is_empty() {
        return None;
    }
    Some(host.to_ascii_lowercase())
}

/// The votes request URL for a video on the configured instance. The
/// official API has a different URL scheme to the proxies: it is always
/// asked at its canonical address, whatever path or port was configured,
/// while a proxy URL is used exactly as configured, trailing slash and
/// all. `None` when the configured value is not a URL.
pub fn get_video_dislikes_request_url(configured_url: &str, video_id: &str) -> Option<String> {
    // Like the original's `replace('www.', '')`, only the first
    // occurrence goes, wherever in the hostname it sits.
    let host = hostname(configured_url)?.replacen("www.", "", 1);
    if host == "returnyoutubedislikeapi.com" {
        Some(format!(
            "https://returnyoutubedislikeapi.com/Votes?videoId={}",
            encode_uri_component(video_id)
        ))
    } else {
        Some(format!(
            "{configured_url}/votes/{}",
            encode_uri_component(video_id)
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_instances_are_listed() {
        assert_eq!(
            get_ryd_instances(),
            [
                "https://ryd-proxy.kavin.rocks",
                "https://returnyoutubedislikeapi.com",
            ]
        );
    }

    #[test]
    fn proxy_instances_get_the_votes_path() {
        assert_eq!(
            get_video_dislikes_request_url("https://ryd-proxy.kavin.rocks", "abc123").as_deref(),
            Some("https://ryd-proxy.kavin.rocks/votes/abc123")
        );
        assert_eq!(
            get_video_dislikes_request_url("http://localhost:3000/ryd", "abc123").as_deref(),
            Some("http://localhost:3000/ryd/votes/abc123")
        );
    }

    #[test]
    fn official_api_gets_its_canonical_votes_query() {
        for configured in [
            "https://returnyoutubedislikeapi.com",
            "https://www.returnyoutubedislikeapi.com/some/path",
            "http://returnyoutubedislikeapi.com:8080",
            "https://RETURNYOUTUBEDISLIKEAPI.COM",
        ] {
            assert_eq!(
                get_video_dislikes_request_url(configured, "abc123").as_deref(),
                Some("https://returnyoutubedislikeapi.com/Votes?videoId=abc123"),
                "{configured}"
            );
        }
    }

    #[test]
    fn only_the_first_www_goes() {
        // `www.www.…` keeps one `www.`, so it is treated as a proxy.
        assert_eq!(
            get_video_dislikes_request_url("https://www.www.returnyoutubedislikeapi.com", "x")
                .as_deref(),
            Some("https://www.www.returnyoutubedislikeapi.com/votes/x")
        );
    }

    #[test]
    fn configured_url_is_used_as_is_including_a_trailing_slash() {
        assert_eq!(
            get_video_dislikes_request_url("https://example.com/", "x").as_deref(),
            Some("https://example.com//votes/x")
        );
    }

    #[test]
    fn video_id_is_uri_component_encoded() {
        assert_eq!(
            get_video_dislikes_request_url("https://example.com", "a/b?c=d e").as_deref(),
            Some("https://example.com/votes/a%2Fb%3Fc%3Dd%20e")
        );
        assert_eq!(
            get_video_dislikes_request_url("https://example.com", "-_.!~*'()").as_deref(),
            Some("https://example.com/votes/-_.!~*'()")
        );
    }

    #[test]
    fn values_that_are_not_urls_have_no_request_url() {
        assert_eq!(get_video_dislikes_request_url("example.com", "x"), None);
        assert_eq!(get_video_dislikes_request_url("", "x"), None);
        assert_eq!(get_video_dislikes_request_url("https://", "x"), None);
    }
}

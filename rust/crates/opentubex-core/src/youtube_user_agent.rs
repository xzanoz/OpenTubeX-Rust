//! Port of `src/youTubeUserAgent.js`.
//!
//! Caller boundary: `src/main/index.js` owns the Electron request hook; this
//! module only rewrites the header list it is handed. JS header objects
//! become an ordered `Vec` of name/value pairs, where a value is one string
//! or the array Electron sometimes supplies. Header names are matched ASCII
//! case-insensitively, as HTTP names are ASCII.
//! The tests mirror the user-agent case in
//! `tests/unit/youtube-account-parsers.test.mjs`, plus the source branches
//! it does not reach.

/// Chromium ignores the User-Agent header of renderer requests, so the
/// Electron renderer names the client in this header and the main process
/// sends that client's user agent instead.
pub const YOUTUBE_USER_AGENT_HEADER: &str = "OpenTubeX-YouTube-User-Agent";

/// youtube.com/tv only links the script with the OAuth client to TVs.
pub const YOUTUBE_TV_USER_AGENT: &str = "Mozilla/5.0 (ChromiumStylePlatform) Cobalt/Version";

/// The signed-in TV player only answers playable to this TV.
pub const YOUTUBE_TIZEN_USER_AGENT: &str = "Mozilla/5.0 (SMART-TV; Linux; Tizen 2.4.0) AppleWebKit/538.1 (KHTML, like Gecko) Version/2.4.0 TV Safari/538.1";

/// A header value as Electron reports it: one string or several.
#[derive(Clone, Debug, PartialEq)]
pub enum HeaderValue {
    Single(String),
    Multiple(Vec<String>),
}

pub type Headers = Vec<(String, HeaderValue)>;

/// The user agent for a named YouTube TV client, if it is a known one.
pub fn youtube_user_agent(client: &str) -> Option<&'static str> {
    match client {
        "tv" => Some(YOUTUBE_TV_USER_AGENT),
        "tizen" => Some(YOUTUBE_TIZEN_USER_AGENT),
        _ => None,
    }
}

/// Move the client marker into the User-Agent of a YouTube request. The
/// marker header is always removed, so it never leaves the app; the
/// User-Agent is only replaced for known clients on `www.youtube.com`.
pub fn apply_youtube_user_agent(url: &str, headers: &mut Headers) {
    let Some(marker_index) = headers
        .iter()
        .position(|(name, _)| name.eq_ignore_ascii_case(YOUTUBE_USER_AGENT_HEADER))
    else {
        return;
    };
    let (_, marker_value) = headers.remove(marker_index);
    let client = match &marker_value {
        HeaderValue::Single(value) => Some(value.as_str()),
        HeaderValue::Multiple(values) => values.first().map(String::as_str),
    };

    if url.starts_with("https://www.youtube.com/") {
        if let Some(user_agent) = client.and_then(youtube_user_agent) {
            match headers
                .iter_mut()
                .find(|(name, _)| name.eq_ignore_ascii_case("user-agent"))
            {
                Some((_, value)) => *value = HeaderValue::Single(user_agent.to_string()),
                None => headers.push((
                    "User-Agent".to_string(),
                    HeaderValue::Single(user_agent.to_string()),
                )),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn headers(pairs: &[(&str, &str)]) -> Headers {
        pairs
            .iter()
            .map(|(name, value)| (name.to_string(), HeaderValue::Single(value.to_string())))
            .collect()
    }

    // Mirrors "only YouTube requests get the TV user agent, and the marker
    // never leaves the app" in youtube-account-parsers.test.mjs.
    #[test]
    fn only_youtube_requests_get_the_tv_user_agent() {
        let mut you_tube = headers(&[
            ("OpenTubeX-YouTube-User-Agent", "tizen"),
            ("User-Agent", "Electron"),
        ]);
        apply_youtube_user_agent("https://www.youtube.com/youtubei/v1/player", &mut you_tube);
        assert_eq!(
            you_tube,
            headers(&[("User-Agent", YOUTUBE_TIZEN_USER_AGENT)])
        );

        for (url, client) in [
            ("https://tracker.example/youtube.com/", "tv"),
            ("https://www.youtube.com/tv", "unknown"),
        ] {
            let mut other = headers(&[
                ("opentubex-youtube-user-agent", client),
                ("User-Agent", "Electron"),
            ]);
            apply_youtube_user_agent(url, &mut other);
            assert_eq!(other, headers(&[("User-Agent", "Electron")]), "{url}");
        }
    }

    #[test]
    fn requests_without_the_marker_are_untouched() {
        let mut plain = headers(&[("User-Agent", "Electron")]);
        apply_youtube_user_agent("https://www.youtube.com/", &mut plain);
        assert_eq!(plain, headers(&[("User-Agent", "Electron")]));
    }

    #[test]
    fn array_marker_uses_its_first_value_and_missing_user_agent_is_added() {
        let mut array_marker = vec![(
            YOUTUBE_USER_AGENT_HEADER.to_string(),
            HeaderValue::Multiple(vec!["tv".to_string(), "tizen".to_string()]),
        )];
        apply_youtube_user_agent("https://www.youtube.com/tv", &mut array_marker);
        assert_eq!(
            array_marker,
            headers(&[("User-Agent", YOUTUBE_TV_USER_AGENT)])
        );

        // An empty array names no client, so only the marker is removed.
        let mut empty_marker = vec![
            (
                YOUTUBE_USER_AGENT_HEADER.to_string(),
                HeaderValue::Multiple(Vec::new()),
            ),
            (
                "User-Agent".to_string(),
                HeaderValue::Single("Electron".to_string()),
            ),
        ];
        apply_youtube_user_agent("https://www.youtube.com/tv", &mut empty_marker);
        assert_eq!(empty_marker, headers(&[("User-Agent", "Electron")]));
    }

    #[test]
    fn existing_user_agent_casing_is_kept() {
        let mut lower = headers(&[
            ("OpenTubeX-YouTube-User-Agent", "tv"),
            ("user-agent", "Electron"),
        ]);
        apply_youtube_user_agent("https://www.youtube.com/", &mut lower);
        assert_eq!(lower, headers(&[("user-agent", YOUTUBE_TV_USER_AGENT)]));
    }
}

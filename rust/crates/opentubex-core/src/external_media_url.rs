//! Port of `src/renderer/helpers/externalMediaUrl.js`.
//! The unit tests below mirror the route cases in
//! `tests/unit/external-media-url.test.mjs`; the URL checks re-exported by
//! that module live in `external_media_url_checks.rs`.
//!
//! The JavaScript module asks `src/platforms/index.js` which platform
//! channel a URL belongs to. Those per-platform URL parsers stay with the
//! caller, which passes the channel they found (or `None`) in; the route
//! decision itself is here. `anyHost: false` in the JavaScript lookup is
//! likewise the caller's: it simply finds no PeerTube channel to pass in.

/// A platform channel a URL belongs to, as `findPlatformChannel` returns.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlatformChannel {
    pub platform: String,
    pub id: String,
}

/// The in-app page for an external URL: a route path and its query, as the
/// JavaScript object `{ path, query }`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExternalUrlRoute {
    pub path: &'static str,
    pub query: Vec<(&'static str, String)>,
}

/// The in-app page of a URL from another site: the channel page for
/// channels of the platforms the user uses, which yt-dlp would play as
/// their live stream or first upload, and yt-dlp playback for everything
/// else. `disabled_platforms` are the platforms the user doesn't use.
pub fn get_external_url_route(
    url: &str,
    channel: Option<&PlatformChannel>,
    disabled_platforms: &[&str],
) -> ExternalUrlRoute {
    match channel {
        Some(channel) if !disabled_platforms.contains(&channel.platform.as_str()) => {
            ExternalUrlRoute {
                path: "/external-channel",
                query: vec![
                    ("platform", channel.platform.clone()),
                    ("id", channel.id.clone()),
                ],
            }
        }
        _ => ExternalUrlRoute {
            path: "/external-media",
            query: vec![("url", url.to_string())],
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn channel(platform: &str, id: &str) -> PlatformChannel {
        PlatformChannel {
            platform: platform.to_string(),
            id: id.to_string(),
        }
    }

    fn route(path: &'static str, query: &[(&'static str, &str)]) -> ExternalUrlRoute {
        ExternalUrlRoute {
            path,
            query: query
                .iter()
                .map(|(key, value)| (*key, value.to_string()))
                .collect(),
        }
    }

    // The channel each URL resolves to is what `findPlatformChannel`
    // returns in the JavaScript test; a video page resolves to none.
    #[test]
    fn opens_channel_pages_of_supported_platforms() {
        for (url, found, expected) in [
            (
                "https://www.twitch.tv/example",
                Some(channel("twitch", "example")),
                route(
                    "/external-channel",
                    &[("platform", "twitch"), ("id", "example")],
                ),
            ),
            (
                "https://peertube.example/c/example/videos",
                Some(channel("peertube", "example@peertube.example")),
                route(
                    "/external-channel",
                    &[("platform", "peertube"), ("id", "example@peertube.example")],
                ),
            ),
            (
                "https://media.ccc.de/c/exc24",
                Some(channel("mediaccc", "exc24")),
                route(
                    "/external-channel",
                    &[("platform", "mediaccc"), ("id", "exc24")],
                ),
            ),
            (
                "https://www.dailymotion.com/example",
                Some(channel("dailymotion", "example")),
                route(
                    "/external-channel",
                    &[("platform", "dailymotion"), ("id", "example")],
                ),
            ),
            (
                "https://www.dailymotion.com/video/x123abc",
                None,
                route(
                    "/external-media",
                    &[("url", "https://www.dailymotion.com/video/x123abc")],
                ),
            ),
            (
                "https://www.twitch.tv/videos/123456789",
                None,
                route(
                    "/external-media",
                    &[("url", "https://www.twitch.tv/videos/123456789")],
                ),
            ),
        ] {
            assert_eq!(get_external_url_route(url, found.as_ref(), &[]), expected);
        }
    }

    #[test]
    fn channels_of_unused_platforms_play_like_other_sites() {
        let found = channel("twitch", "example");
        assert_eq!(
            get_external_url_route("https://www.twitch.tv/example", Some(&found), &["twitch"]),
            route(
                "/external-media",
                &[("url", "https://www.twitch.tv/example")]
            )
        );
        // Disabling another platform leaves the channel page in place.
        assert_eq!(
            get_external_url_route("https://www.twitch.tv/example", Some(&found), &["peertube"])
                .path,
            "/external-channel"
        );
    }
}

//! Port of `src/twitchPlaylistOrigin.js`.
//! The unit tests below mirror `tests/unit/twitch-playlist-origin.test.mjs`.
//!
//! The original takes a parsed `URL` and a headers object; here the caller
//! passes the URL's hostname and pathname (already normalized as `URL`
//! normalizes them, e.g. a lowercased hostname) and the current `Origin`
//! header value, which is replaced in place when the rule applies.

/// Sends Twitch playlist requests with the Twitch origin, leaving the
/// `Origin` header of segments and unrelated hosts untouched.
pub fn apply_twitch_playlist_origin(hostname: &str, pathname: &str, origin: &mut String) {
    if (hostname == "playlist.ttvnw.net" || hostname.ends_with(".playlist.ttvnw.net"))
        && pathname.starts_with("/v1/playlist/")
    {
        *origin = "https://www.twitch.tv".to_string();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Mirrors tests/unit/twitch-playlist-origin.test.mjs.
    #[test]
    fn sends_twitch_playlist_requests_with_the_twitch_origin() {
        let mut origin = "app://bundle".to_string();
        apply_twitch_playlist_origin(
            "euc12.playlist.ttvnw.net",
            "/v1/playlist/token.m3u8",
            &mut origin,
        );
        assert_eq!(origin, "https://www.twitch.tv");
    }

    #[test]
    fn does_not_change_origins_for_twitch_segments_or_unrelated_hosts() {
        for (hostname, pathname) in [
            ("euc12.playlist.ttvnw.net", "/v1/segment/token.ts"),
            ("playlist.ttvnw.net.evil.test", "/v1/playlist/token.m3u8"),
            ("example.test", "/v1/playlist/token.m3u8"),
        ] {
            let mut origin = "app://bundle".to_string();
            apply_twitch_playlist_origin(hostname, pathname, &mut origin);
            assert_eq!(origin, "app://bundle", "{hostname}{pathname}");
        }
    }

    #[test]
    fn applies_to_the_bare_playlist_host() {
        let mut origin = "app://bundle".to_string();
        apply_twitch_playlist_origin("playlist.ttvnw.net", "/v1/playlist/x.m3u8", &mut origin);
        assert_eq!(origin, "https://www.twitch.tv");
    }
}

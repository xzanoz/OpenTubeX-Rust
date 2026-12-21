//! Port of `src/twitchUrls.js` (with the `siteUrl` helper it imports from
//! `src/platforms/normalize.js`, inlined for the Twitch hosts).
//! The unit tests below mirror `tests/unit/twitch-urls.test.mjs`.
//!
//! Without a URL crate, addresses are split by hand: scheme, authority
//! (rejecting credentials and ports) and pathname, matching what the JS
//! checks observe. Percent-escapes in the pathname stay as written.

/// The hosts of Twitch's site, whose pages name channels and videos.
pub const TWITCH_HOSTS: [&str; 4] = ["twitch.tv", "www.twitch.tv", "m.twitch.tv", "go.twitch.tv"];
/// The hosts of Twitch's embedded player and of its clip pages.
pub const TWITCH_EMBED_HOSTS: [&str; 2] = ["player.twitch.tv", "clips.twitch.tv"];

/// Marks the page of a live stream the desktop app opened in a background tab.
pub const TWITCH_LIVE_AUTOPLAY_QUERY: &str = "liveAutoplay";

/// First path segments of Twitch pages that aren't channels.
const RESERVED_PATHS: [&str; 19] = [
    "directory",
    "downloads",
    "drops",
    "friends",
    "inventory",
    "jobs",
    "login",
    "messages",
    "moderator",
    "p",
    "popout",
    "search",
    "settings",
    "signup",
    "subscriptions",
    "turbo",
    "u",
    "videos",
    "wallet",
];

fn matches(value: &str, min: usize, max: usize, ok: impl Fn(char) -> bool) -> bool {
    let len = value.chars().count();
    (min..=max).contains(&len) && value.chars().all(ok)
}

/// `/^[a-zA-Z0-9_]{1,25}$/` — older accounts have shorter logins than the
/// 4 characters Twitch asks for now, and its API returns them like the others.
pub fn is_twitch_login(value: &str) -> bool {
    matches(value, 1, 25, |c| c.is_ascii_alphanumeric() || c == '_')
}

/// `/^\d{1,20}$/` — the IDs of users and videos.
pub fn is_twitch_id(value: &str) -> bool {
    matches(value, 1, 20, |c| c.is_ascii_digit())
}

/// `/^[\w-]{1,40}$/`
pub fn is_twitch_stream_id(value: &str) -> bool {
    matches(value, 1, 40, |c| {
        c.is_ascii_alphanumeric() || c == '_' || c == '-'
    })
}

/// `/^[a-z0-9][a-z0-9-]{0,99}$/` — Twitch's category slugs.
pub fn is_twitch_category(value: &str) -> bool {
    let mut chars = value.chars();
    matches!(chars.next(), Some(c) if c.is_ascii_lowercase() || c.is_ascii_digit())
        && matches(value, 1, 100, |c| {
            c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-'
        })
}

/// The pathname of a Twitch site address, or `None` for other schemes,
/// hosts, ports and credentialed addresses. `bare_host` also takes
/// addresses without a scheme, such as `twitch.tv/name`.
fn twitch_pathname(input: &str, bare_host: bool) -> Option<String> {
    let value = input.trim();
    let has_scheme = value.split_once("://").is_some_and(|(scheme, _)| {
        !scheme.is_empty()
            && scheme.chars().next().unwrap().is_ascii_alphabetic()
            && scheme
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "+.-".contains(c))
    });
    let url = if bare_host && !has_scheme {
        format!("https://{value}")
    } else {
        value.to_string()
    };
    let (scheme, rest) = url.split_once("://")?;
    if !scheme.eq_ignore_ascii_case("https") && !scheme.eq_ignore_ascii_case("http") {
        return None;
    }
    let (authority, path) = match rest.find(['/', '?', '#']) {
        Some(index) => (&rest[..index], &rest[index..]),
        None => (rest, ""),
    };
    // No credentials, no port (a trailing default port is not normalized away here).
    if authority.contains('@') || authority.contains(':') {
        return None;
    }
    if !TWITCH_HOSTS.contains(&authority.to_ascii_lowercase().as_str()) {
        return None;
    }
    let pathname = path.split(['?', '#']).next().unwrap_or("");
    Some(if pathname.is_empty() {
        "/".to_string()
    } else {
        pathname.to_string()
    })
}

/// The login of a channel from its name or the address of one of its pages.
pub fn parse_twitch_channel_login(input: &str) -> Option<String> {
    let text = input
        .trim()
        .strip_prefix('@')
        .unwrap_or_else(|| input.trim());
    if is_twitch_login(text) {
        return Some(text.to_ascii_lowercase());
    }
    let pathname = twitch_pathname(text, true)?;
    let login = pathname.split('/').nth(1).unwrap_or("");
    (is_twitch_login(login) && !RESERVED_PATHS.contains(&login.to_ascii_lowercase().as_str()))
        .then(|| login.to_ascii_lowercase())
}

pub fn get_twitch_channel_url(login: &str) -> String {
    format!("https://www.twitch.tv/{login}")
}

/// The ID of the video a Twitch video page shows.
pub fn parse_twitch_vod_id(value: &str) -> Option<String> {
    let pathname = twitch_pathname(value, false)?;
    let id = pathname.strip_prefix("/videos/")?;
    let id = id.strip_suffix('/').unwrap_or(id);
    is_twitch_id(id).then(|| id.to_string())
}

#[derive(Clone, Debug, PartialEq)]
pub enum TwitchChatTarget {
    Replay(String),
    Live(String),
}

/// The chat of a Twitch page: the replay of a video's, or the chat of a
/// channel that is live.
pub fn get_twitch_chat_target(value: &str, is_live: bool) -> Option<TwitchChatTarget> {
    if let Some(video_id) = parse_twitch_vod_id(value) {
        return Some(TwitchChatTarget::Replay(video_id));
    }
    let pathname = twitch_pathname(value, false)?;
    let parts: Vec<&str> = pathname
        .split('/')
        .filter(|part| !part.is_empty())
        .collect();
    (is_live
        && parts.len() == 1
        && is_twitch_login(parts[0])
        && !RESERVED_PATHS.contains(&parts[0].to_ascii_lowercase().as_str()))
    .then(|| TwitchChatTarget::Live(parts[0].to_ascii_lowercase()))
}

/// Whether a host serves Twitch's recordings and their previews.
pub fn is_twitch_media_host(hostname: &str) -> bool {
    ["cloudfront.net", "jtvnw.net", "ttvnw.net", "twitch.tv"]
        .iter()
        .any(|suffix| hostname == *suffix || hostname.ends_with(&format!(".{suffix}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_channel_logins_from_names_and_channel_addresses_only() {
        assert_eq!(
            parse_twitch_channel_login(" @Streamer_1 ").as_deref(),
            Some("streamer_1")
        );
        assert_eq!(
            parse_twitch_channel_login("twitch.tv/Streamer").as_deref(),
            Some("streamer")
        );
        assert_eq!(
            parse_twitch_channel_login("https://www.twitch.tv/streamer/videos?filter=archives")
                .as_deref(),
            Some("streamer")
        );
        assert_eq!(
            parse_twitch_channel_login("https://m.twitch.tv/streamer").as_deref(),
            Some("streamer")
        );
        assert_eq!(
            parse_twitch_channel_login("https://www.twitch.tv/ab").as_deref(),
            Some("ab")
        );
        assert_eq!(
            parse_twitch_channel_login(&format!("https://www.twitch.tv/{}", "a".repeat(26))),
            None
        );
        assert_eq!(
            parse_twitch_channel_login("https://www.twitch.tv/videos/12345"),
            None
        );
        assert_eq!(
            parse_twitch_channel_login("https://www.twitch.tv/directory"),
            None
        );
        assert_eq!(
            parse_twitch_channel_login("https://twitch.tv.example.test/streamer"),
            None
        );
        assert_eq!(
            parse_twitch_channel_login("https://user:pass@www.twitch.tv/streamer"),
            None
        );
        assert_eq!(parse_twitch_channel_login("twitch.tv:8443/streamer"), None);
        assert_eq!(parse_twitch_channel_login("not a channel"), None);
    }

    #[test]
    fn reads_the_ids_of_video_pages_only() {
        assert_eq!(
            parse_twitch_vod_id("https://www.twitch.tv/videos/12345?t=1h").as_deref(),
            Some("12345")
        );
        assert_eq!(
            parse_twitch_vod_id("https://m.twitch.tv/videos/12345/").as_deref(),
            Some("12345")
        );
        assert_eq!(parse_twitch_vod_id("https://www.twitch.tv/example"), None);
        assert_eq!(
            parse_twitch_vod_id("https://www.twitch.tv/videos/12345/comments"),
            None
        );
        assert_eq!(
            parse_twitch_vod_id(&format!("https://www.twitch.tv/videos/{}", "1".repeat(21))),
            None
        );
        assert_eq!(
            parse_twitch_vod_id("https://twitch.tv.evil.example/videos/12345"),
            None
        );
    }

    #[test]
    fn finds_the_chat_of_followed_channels_and_their_videos() {
        assert_eq!(
            get_twitch_chat_target("https://www.twitch.tv/Example_1", true),
            Some(TwitchChatTarget::Live("example_1".into()))
        );
        assert_eq!(
            get_twitch_chat_target("https://www.twitch.tv/videos/12345", false),
            Some(TwitchChatTarget::Replay("12345".into()))
        );
        let login = parse_twitch_channel_login("https://go.twitch.tv/ab").unwrap();
        assert_eq!(
            get_twitch_chat_target(&format!("https://go.twitch.tv/{login}"), true),
            Some(TwitchChatTarget::Live(login))
        );
        assert_eq!(
            get_twitch_chat_target("https://www.twitch.tv/Example_1", false),
            None
        );
        assert_eq!(
            get_twitch_chat_target("https://twitch.tv.evil.test/Example_1", true),
            None
        );
        assert_eq!(
            get_twitch_chat_target("https://www.twitch.tv/Example_1/clip/Foo", true),
            None
        );
        assert_eq!(
            get_twitch_chat_target("https://www.twitch.tv/directory", true),
            None
        );
    }

    #[test]
    fn patterns_and_media_hosts() {
        assert!(is_twitch_id("123"));
        assert!(!is_twitch_id("12a"));
        assert!(is_twitch_stream_id("abc-123_"));
        assert!(is_twitch_category("just-chatting"));
        assert!(!is_twitch_category("-bad"));
        assert!(is_twitch_media_host("vod-secure.twitch.tv"));
        assert!(is_twitch_media_host("d123.cloudfront.net"));
        assert!(!is_twitch_media_host("twitch.tv.evil.test"));
        assert_eq!(get_twitch_channel_url("ab"), "https://www.twitch.tv/ab");
    }
}

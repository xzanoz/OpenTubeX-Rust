//! Port of `src/renderer/tabs/tabPageIcon.js`. There is no JavaScript
//! unit test for this module; the tests below cover the branches of the
//! source functions.
//!
//! The caller passes the tab fields the source reads (route path, full
//! path, the route query's `url`, and the tab URL) as [`TabPageIconTab`],
//! with `None` for a missing value, and renders the returned Font
//! Awesome `[style, name]` pair. URL parsing here covers the source's
//! uses: an absolute `http:`/`https:` media URL and its hostname, and
//! the `url` query parameter of a route full path. Internationalized
//! hostnames are not punycoded, as `new URL` would, so a platform icon
//! for one is missed rather than wrong.

/// The tab fields the icon lookup reads.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TabPageIconTab<'a> {
    pub route_path: Option<&'a str>,
    pub route_full_path: Option<&'a str>,
    pub route_query_url: Option<&'a str>,
    pub tab_url: Option<&'a str>,
}

/// An external media URL the tab points at.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExternalMediaUrl {
    /// The URL as given, once its scheme and host checked out.
    pub href: String,
    /// `http:` or `https:`, lowercased as the URL parser reports it.
    pub protocol: String,
    /// The hostname, lowercased as the URL parser reports it.
    pub hostname: String,
}

const PAGE_ICONS: &[(&[&str], (&str, &str))] = &[
    (&["home"], ("fas", "house")),
    (&["", "subscriptions"], ("fas", "subscriptions")),
    (&["subscribedchannels"], ("fas", "user-check")),
    (&["trending"], ("fas", "fire")),
    (&["popular"], ("fas", "users")),
    (&["userplaylists", "playlist"], ("far", "bookmark")),
    (&["history"], ("fas", "clock-rotate-left")),
    (&["stats"], ("fas", "chart-line")),
    (&["removed-videos"], ("fas", "link-slash")),
    (&["notes"], ("fas", "note-sticky")),
    (&["search"], ("fas", "magnifying-glass")),
    (&["channel", "external-channel"], ("fas", "circle-user")),
    (&["external-playlist"], ("far", "bookmark")),
    (&["external-category"], ("fas", "gamepad")),
    (&["twitch"], ("fab", "twitch")),
    (&["hashtag"], ("fas", "hashtag")),
    (&["post"], ("fas", "comment")),
    (&["watch"], ("fas", "clapperboard")),
];

const EXTERNAL_MEDIA_PLATFORMS: &[(&str, &str)] = &[
    ("twitch.tv", "twitch"),
    ("vimeo.com", "vimeo"),
    ("dailymotion.com", "dailymotion"),
    ("soundcloud.com", "soundcloud"),
    ("bandcamp.com", "bandcamp"),
    ("bilibili.com", "bilibili"),
    ("odysee.com", "odysee"),
    ("rumble.com", "rumble"),
    ("media.ccc.de", "ccc"),
    ("archive.org", "internetarchive"),
    ("mixcloud.com", "mixcloud"),
    ("kick.com", "kick"),
    ("nicovideo.jp", "niconico"),
    ("nico.ms", "niconico"),
    ("tiktok.com", "tiktok"),
    ("instagram.com", "instagram"),
    ("x.com", "x"),
    ("twitter.com", "twitter"),
    ("facebook.com", "facebook"),
    ("reddit.com", "reddit"),
    ("crunchyroll.com", "crunchyroll"),
];

/// Whether `path` is `/segment` or below it, the source patterns'
/// `^/segment(?:/|$)`. The empty segment matches the root `/` alone.
fn path_matches(path: &str, segment: &str) -> bool {
    if segment.is_empty() {
        return path == "/";
    }
    match path.strip_prefix('/') {
        Some(rest) => {
            rest == segment
                || rest
                    .strip_prefix(segment)
                    .is_some_and(|tail| tail.starts_with('/'))
        }
        None => false,
    }
}

/// Percent-decodes a query value, where `+` is a space, as
/// `URLSearchParams` does. Invalid UTF-8 becomes replacement
/// characters, also as there.
fn decode_query_value(value: &str) -> String {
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
                let hex = |byte: u8| (byte as char).to_digit(16).map(|digit| digit as u8);
                match (hex(bytes[index + 1]), hex(bytes[index + 2])) {
                    (Some(high), Some(low)) => {
                        decoded.push(high * 16 + low);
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

/// The `url` query parameter of a route full path, resolved against the
/// source's dummy base so a relative path parses.
fn query_url(full_path: &str) -> Option<String> {
    let query = full_path.split('#').next()?.split_once('?')?.1;
    for pair in query.split('&') {
        let (name, value) = pair.split_once('=').unwrap_or((pair, ""));
        if decode_query_value(name) == "url" {
            return Some(decode_query_value(value));
        }
    }
    None
}

/// Parses an absolute URL far enough for the source's checks: a scheme,
/// and for `http:`/`https:` a non-empty host. Anything the URL parser
/// would reject (no scheme, spaces, a bad port) is `None`, as is a
/// scheme other than `http:`/`https:`.
fn parse_media_url(value: &str) -> Option<ExternalMediaUrl> {
    // The URL parser strips leading and trailing C0 controls and spaces,
    // and removes tabs and newlines anywhere.
    let cleaned: String = value
        .trim_matches(|c: char| c <= ' ')
        .chars()
        .filter(|c| !matches!(c, '\t' | '\n' | '\r'))
        .collect();
    let (scheme, rest) = cleaned.split_once(':')?;
    if scheme.is_empty()
        || !scheme
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
        || !scheme.chars().next()?.is_ascii_alphabetic()
    {
        return None;
    }
    let protocol = format!("{}:", scheme.to_ascii_lowercase());
    if protocol != "https:" && protocol != "http:" {
        return None;
    }
    // Special schemes treat backslashes as slashes and need no slashes
    // at all before the host.
    let authority_and_path = rest.trim_start_matches(['/', '\\']);
    let authority = authority_and_path
        .split(['/', '\\', '?', '#'])
        .next()
        .unwrap_or("");
    let host_and_port = authority.rsplit('@').next().unwrap_or("");
    let (host, port) = match host_and_port.strip_prefix('[') {
        Some(ipv6) => {
            let (host, tail) = ipv6.split_once(']')?;
            (host, tail.strip_prefix(':'))
        }
        None => match host_and_port.rsplit_once(':') {
            Some((host, port)) => (host, Some(port)),
            None => (host_and_port, None),
        },
    };
    if host.is_empty()
        || host.chars().any(|c| {
            c <= ' '
                || matches!(
                    c,
                    '#' | '/' | ':' | '<' | '>' | '?' | '@' | '[' | '\\' | ']' | '^' | '|'
                )
        })
    {
        return None;
    }
    if let Some(port) = port {
        if !port.is_empty()
            && (!port.bytes().all(|byte| byte.is_ascii_digit())
                || port.parse::<u32>().is_ok_and(|port| port > 65535))
        {
            return None;
        }
    }
    let hostname = host.to_ascii_lowercase();
    Some(ExternalMediaUrl {
        href: cleaned,
        protocol,
        hostname,
    })
}

/// The external media URL a tab points at, from its route query or,
/// failing that, the `url` parameter of its full path (the part of the
/// tab URL after `#` when there is no route).
pub fn get_external_media_url(tab: &TabPageIconTab) -> Option<ExternalMediaUrl> {
    let media_url = match tab.route_query_url {
        Some(url) => url.to_string(),
        None => {
            let full_path = match tab.route_full_path {
                Some(full_path) => full_path,
                None => tab.tab_url?.split('#').nth(1)?,
            };
            query_url(full_path)?
        }
    };
    parse_media_url(&media_url)
}

/// The brand icon of the platform an external media tab points at, by
/// hostname or a subdomain of it.
pub fn get_external_media_platform_icon(
    tab: &TabPageIconTab,
) -> Option<(&'static str, &'static str)> {
    let url = get_external_media_url(tab)?;
    let hostname = url.hostname.strip_suffix('.').unwrap_or(&url.hostname);
    EXTERNAL_MEDIA_PLATFORMS
        .iter()
        .find(|(domain, _)| {
            hostname == *domain
                || hostname
                    .strip_suffix(domain)
                    .is_some_and(|prefix| prefix.ends_with('.'))
        })
        .map(|(_, platform)| ("fab", *platform))
}

/// The icon for a tab's page: a platform icon (or a globe) for external
/// media, the page's own icon otherwise, or `None` when the page has
/// none.
pub fn get_tab_page_icon(tab: &TabPageIconTab) -> Option<(&'static str, &'static str)> {
    let path = tab.route_path.unwrap_or("");
    if path_matches(path, "external-media") {
        return Some(get_external_media_platform_icon(tab).unwrap_or(("fas", "globe")));
    }
    PAGE_ICONS
        .iter()
        .find(|(segments, _)| segments.iter().any(|segment| path_matches(path, segment)))
        .map(|(_, icon)| *icon)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tab(path: &str) -> TabPageIconTab<'_> {
        TabPageIconTab {
            route_path: Some(path),
            ..TabPageIconTab::default()
        }
    }

    #[test]
    fn page_icons_match_whole_segments() {
        assert_eq!(get_tab_page_icon(&tab("/home")), Some(("fas", "house")));
        assert_eq!(
            get_tab_page_icon(&tab("/watch/abc")),
            Some(("fas", "clapperboard"))
        );
        assert_eq!(get_tab_page_icon(&tab("/")), Some(("fas", "subscriptions")));
        assert_eq!(
            get_tab_page_icon(&tab("/subscriptions")),
            Some(("fas", "subscriptions"))
        );
        assert_eq!(
            get_tab_page_icon(&tab("/playlist/PL1")),
            Some(("far", "bookmark"))
        );
        assert_eq!(get_tab_page_icon(&tab("/homework")), None);
        assert_eq!(get_tab_page_icon(&tab("/settings")), None);
        assert_eq!(get_tab_page_icon(&TabPageIconTab::default()), None);
    }

    #[test]
    fn external_media_tabs_get_the_platform_icon() {
        let mut external = tab("/external-media");
        external.route_query_url = Some("https://www.twitch.tv/someone");
        assert_eq!(get_tab_page_icon(&external), Some(("fab", "twitch")));

        external.route_query_url = Some("https://example.com/video");
        assert_eq!(get_tab_page_icon(&external), Some(("fas", "globe")));

        external.route_query_url = None;
        assert_eq!(get_tab_page_icon(&external), Some(("fas", "globe")));
    }

    #[test]
    fn media_url_comes_from_the_full_path_query() {
        let mut external = tab("/external-media");
        external.route_full_path =
            Some("/external-media?url=https%3A%2F%2Fm.youtube.com%2Fwatch%3Fv%3D1");
        let url = get_external_media_url(&external).expect("media URL");
        assert_eq!(url.protocol, "https:");
        assert_eq!(url.hostname, "m.youtube.com");
    }

    #[test]
    fn media_url_comes_from_the_tab_url_hash() {
        let external = TabPageIconTab {
            tab_url: Some("app://opentubex/#/external-media?url=http://nico.ms/sm1"),
            ..TabPageIconTab::default()
        };
        assert_eq!(
            get_external_media_platform_icon(&external),
            Some(("fab", "niconico"))
        );
    }

    #[test]
    fn platform_matches_subdomains_but_not_lookalikes() {
        let mut external = tab("/external-media");
        external.route_query_url = Some("https://clips.twitch.tv./clip");
        assert_eq!(
            get_external_media_platform_icon(&external),
            Some(("fab", "twitch"))
        );
        external.route_query_url = Some("https://nottwitch.tv/clip");
        assert_eq!(get_external_media_platform_icon(&external), None);
        external.route_query_url = Some("https://twitch.tv.evil.example/clip");
        assert_eq!(get_external_media_platform_icon(&external), None);
    }

    #[test]
    fn non_http_and_invalid_media_urls_are_rejected() {
        let mut external = tab("/external-media");
        for value in [
            "file:///etc/passwd",
            "javascript:alert(1)",
            "not a url",
            "/relative/path",
            "https://",
            "https://exa mple.com/",
            "https://example.com:99999/",
        ] {
            external.route_query_url = Some(value);
            assert_eq!(get_external_media_url(&external), None, "{value}");
        }
    }

    #[test]
    fn uppercase_scheme_and_host_are_normalized() {
        let mut external = tab("/external-media");
        external.route_query_url = Some("HTTPS://WWW.VIMEO.COM/1");
        let url = get_external_media_url(&external).expect("media URL");
        assert_eq!(url.protocol, "https:");
        assert_eq!(url.hostname, "www.vimeo.com");
        assert_eq!(
            get_external_media_platform_icon(&external),
            Some(("fab", "vimeo"))
        );
    }
}

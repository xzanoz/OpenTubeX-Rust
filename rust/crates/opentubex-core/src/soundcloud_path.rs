//! SoundCloud path and ID rules, ported from
//! `src/platforms/soundcloud.js` (with `siteUrl` rules from
//! `src/platforms/normalize.js`).
//!
//! Caller boundary: fetching, client-ID scraping, JSON parsing of
//! API responses, and entity/date handling stay with the caller.
//! This module owns the pure address rules: which hosts and paths
//! are users, reserved first segments, user subpages, tab/search
//! API paths, artwork size upgrade, and ID/permalink validation.
//! Preserved quirks: all-digit permalinks get an `@` prefix to keep
//! them apart from user IDs, paths are lowercased, and artwork
//! `-large` becomes `-t500x500` only at the end of the URL.

pub const PLATFORM: &str = "soundcloud";
pub const WEB_URL: &str = "https://soundcloud.com";
pub const API_ORIGIN: &str = "https://api-v2.soundcloud.com";
pub const PAGE_SIZE: u32 = 20;
/// Requests for one page of a list at most, when pages come back empty.
pub const MAX_REQUESTS_PER_PAGE: u32 = 4;
/// Tracks per playlist page, also the most `/tracks?ids=` answers.
pub const PLAYLIST_PAGE_SIZE: u32 = 50;
pub const HOSTS: [&str; 3] = ["soundcloud.com", "www.soundcloud.com", "m.soundcloud.com"];

/// First path segments of SoundCloud pages that aren't users.
pub const RESERVED_PATHS: &[&str] = &[
    "apps",
    "artists",
    "charts",
    "checkout",
    "community-guidelines",
    "connect",
    "creators",
    "discover",
    "embed",
    "feed",
    "for",
    "go",
    "help",
    "imprint",
    "jobs",
    "legal",
    "library",
    "login",
    "logout",
    "messages",
    "mobile",
    "notifications",
    "oauth",
    "pages",
    "people",
    "player",
    "popular",
    "premium",
    "press",
    "pro",
    "search",
    "settings",
    "signin",
    "signup",
    "stations",
    "stream",
    "tags",
    "terms-of-use",
    "upgrade",
    "upload",
    "you",
];

/// Pages below a user's page that still show the user.
pub const USER_SUBPAGES: &[&str] = &[
    "albums",
    "comments",
    "followers",
    "following",
    "likes",
    "popular-tracks",
    "reposts",
    "sets",
    "spotlight",
    "tracks",
];

/// API path for a channel tab; other tabs have none.
pub fn channel_tab_path(tab: &str, user_id: &str) -> Option<String> {
    match tab {
        "tracks" => Some(format!("/users/{user_id}/tracks")),
        // Includes albums, which the single playlists tab also lists.
        "playlists" => Some(format!("/users/{user_id}/playlists")),
        _ => None,
    }
}

/// API search path per search type.
pub fn search_path(search_type: &str) -> Option<&'static str> {
    match search_type {
        "tracks" => Some("/search/tracks"),
        "channels" => Some("/search/users"),
        "playlists" => Some("/search/playlists"),
        _ => None,
    }
}

/// `^\d{1,20}$`
pub fn is_id(value: &str) -> bool {
    (1..=20).contains(&value.len()) && value.bytes().all(|b| b.is_ascii_digit())
}

/// SoundCloud IDs are numbers in its JSON: a safe non-negative
/// integer, or a digit string, becomes the ID string.
pub fn id_string_number(value: f64) -> String {
    if value.is_finite() && value.fract() == 0.0 && (0.0..=9_007_199_254_740_991.0).contains(&value)
    {
        let text = format!("{}", value as u64);
        if is_id(&text) {
            return text;
        }
    }
    String::new()
}

pub fn id_string(value: &str) -> &str {
    if is_id(value) {
        value
    } else {
        ""
    }
}

/// `^[\w-]{1,100}$`
pub fn is_permalink(value: &str) -> bool {
    (1..=100).contains(&value.chars().count())
        && value
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '_' || ch == '-')
}

/// `^[\w-]{1,100}/sets/[\w-]{1,255}$`
pub fn is_playlist_path(value: &str) -> bool {
    let mut parts = value.split('/');
    let (Some(user), Some(sets), Some(name), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return false;
    };
    sets == "sets"
        && is_permalink(user)
        && (1..=255).contains(&name.chars().count())
        && name
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '_' || ch == '-')
}

/// Artwork and avatars come in their small `-large` size of 100px;
/// upgrade to 500px. The caller has already required an https URL
/// without credentials (`httpsUrl`), empty stays empty.
pub fn image(url: &str) -> String {
    if let Some(stem) = url.strip_suffix("-large.jpg") {
        return format!("{stem}-t500x500.jpg");
    }
    // General `-large.<ext>` at the very end.
    if let Some(at) = url.rfind("-large.") {
        let ext = &url[at + 7..];
        if !ext.is_empty()
            && ext
                .chars()
                .all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
        {
            return format!("{}-t500x500.{ext}", &url[..at]);
        }
    }
    url.to_string()
}

pub fn is_private(public: Option<bool>, sharing: Option<&str>) -> bool {
    public == Some(false) || sharing == Some("private")
}

/// The lowercase path segments of a SoundCloud page, or `None` for
/// other hosts, other ports, credentials, or non-http(s) schemes.
/// Bare hosts without a scheme are accepted.
pub fn soundcloud_path(input: &str) -> Option<Vec<String>> {
    let value = input.trim();
    let has_scheme = value.split_once("://").is_some_and(|(scheme, _)| {
        !scheme.is_empty()
            && scheme
                .chars()
                .all(|ch| ch.is_ascii_alphanumeric() || "+.-".contains(ch))
            && scheme
                .chars()
                .next()
                .is_some_and(|ch| ch.is_ascii_alphabetic())
    });
    let (scheme, rest) = if has_scheme {
        let (scheme, rest) = value.split_once("://")?;
        (scheme.to_ascii_lowercase(), rest)
    } else {
        ("https".to_string(), value)
    };
    if !matches!(scheme.as_str(), "https" | "http") {
        return None;
    }
    let (authority, path) = match rest.find(['/', '?', '#']) {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, "/"),
    };
    if authority.contains('@') || authority.contains(':') {
        return None;
    }
    if !HOSTS.contains(&authority.to_ascii_lowercase().as_str()) {
        return None;
    }
    let pathname = path.split(['?', '#']).next().unwrap_or("/");
    Some(
        pathname
            .to_ascii_lowercase()
            .split('/')
            .filter(|segment| !segment.is_empty())
            .map(str::to_string)
            .collect(),
    )
}

/// The user a page belongs to: a permalink, `@`-prefixed when it is
/// all digits, or `None` for reserved/unknown pages.
pub fn parse_channel_url(input: &str) -> Option<String> {
    let segments = soundcloud_path(input)?;
    if segments.is_empty() || segments.len() > 2 {
        return None;
    }
    let permalink = &segments[0];
    if !is_permalink(permalink)
        || RESERVED_PATHS.contains(&permalink.as_str())
        || segments
            .get(1)
            .is_some_and(|subpage| !USER_SUBPAGES.contains(&subpage.as_str()))
    {
        return None;
    }
    Some(if is_id(permalink) {
        format!("@{permalink}")
    } else {
        permalink.clone()
    })
}

/// How a channel ID resolves: directly by numeric ID, by permalink
/// resolve, or not at all. A leading `@` is stripped and the
/// permalink lowercased, as in `getChannel`.
#[derive(Clone, Debug, PartialEq)]
pub enum ChannelLookup {
    ById(String),
    ByPermalink(String),
    Invalid,
}

pub fn channel_lookup(id: &str) -> ChannelLookup {
    let permalink = id.strip_prefix('@').unwrap_or(id).to_ascii_lowercase();
    if is_id(id) {
        ChannelLookup::ById(format!("/users/{id}"))
    } else if is_permalink(&permalink) && !RESERVED_PATHS.contains(&permalink.as_str()) {
        ChannelLookup::ByPermalink(permalink)
    } else {
        ChannelLookup::Invalid
    }
}

/// Whether a `next_href` continuation stays on the same API list:
/// https, the API origin, and the exact pathname.
pub fn is_next_page_url(href: &str, pathname: &str) -> bool {
    let Some(rest) = href.strip_prefix(API_ORIGIN) else {
        return false;
    };
    let path = rest.split(['?', '#']).next().unwrap_or("");
    // `httpsUrl` also rejects credentials; the origin prefix above
    // already excludes them, and a port would break the prefix.
    path == pathname
}

/// Script URLs of the web app that may hold the client ID, in page
/// order; the caller searches them reversed, deduplicated.
pub fn script_urls(html: &str) -> Vec<String> {
    let mut urls = Vec::new();
    let mut search_from = 0;
    while let Some(found) = html[search_from..].find("src=\"https://a-v2.sndcdn.com/assets/") {
        let start = search_from + found + 5;
        let Some(end) = html[start..].find('"') else {
            break;
        };
        let url = &html[start..start + end];
        if url.ends_with(".js")
            && url.rsplit('/').next().is_some_and(|name| {
                name.chars()
                    .all(|ch| ch.is_ascii_alphanumeric() || "._-".contains(ch))
            })
        {
            urls.push(url.to_string());
        }
        search_from = start + end;
    }
    urls
}

/// The 32-character client ID in a script, if present.
pub fn client_id(script: &str) -> Option<String> {
    let mut search_from = 0;
    while let Some(found) = script[search_from..].find("client_id") {
        let at = search_from + found + "client_id".len();
        let rest = script[at..].trim_start();
        if let Some(rest) = rest.strip_prefix(':') {
            let rest = rest.trim_start();
            if let Some(rest) = rest.strip_prefix('"') {
                let id: String = rest.chars().take(32).collect();
                if id.len() == 32
                    && id.chars().all(|ch| ch.is_ascii_alphanumeric())
                    && rest[32..].starts_with('"')
                {
                    return Some(id);
                }
            }
        }
        search_from = at;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn channel_urls() {
        assert_eq!(
            parse_channel_url("https://soundcloud.com/Some-User/tracks").as_deref(),
            Some("some-user")
        );
        assert_eq!(
            parse_channel_url("soundcloud.com/12345").as_deref(),
            Some("@12345")
        );
        assert_eq!(parse_channel_url("https://soundcloud.com/discover"), None);
        assert_eq!(
            parse_channel_url("https://soundcloud.com/user/unknown"),
            None
        );
        assert_eq!(parse_channel_url("https://example.com/user"), None);
        assert_eq!(parse_channel_url("https://soundcloud.com:8443/user"), None);
    }

    #[test]
    fn lookups_and_ids() {
        assert_eq!(
            channel_lookup("123"),
            ChannelLookup::ById("/users/123".into())
        );
        assert_eq!(
            channel_lookup("@Some-User"),
            ChannelLookup::ByPermalink("some-user".into())
        );
        assert_eq!(channel_lookup("discover"), ChannelLookup::Invalid);
        assert_eq!(id_string_number(42.0), "42");
        assert_eq!(id_string_number(-1.0), "");
        assert_eq!(id_string("42"), "42");
        assert_eq!(id_string("4a"), "");
    }

    #[test]
    fn image_and_private_and_paths() {
        assert_eq!(
            image("https://i1.sndcdn.com/artworks-x-large.jpg"),
            "https://i1.sndcdn.com/artworks-x-t500x500.jpg"
        );
        assert_eq!(image(""), "");
        assert!(is_private(Some(false), None));
        assert!(is_private(None, Some("private")));
        assert!(!is_private(Some(true), Some("public")));
        assert!(is_playlist_path("user/sets/my-set"));
        assert!(!is_playlist_path("user/tracks/my-set"));
    }

    #[test]
    fn next_page_and_client_id() {
        assert!(is_next_page_url(
            "https://api-v2.soundcloud.com/users/1/tracks?offset=20",
            "/users/1/tracks"
        ));
        assert!(!is_next_page_url(
            "https://api-v2.soundcloud.com/users/2/tracks",
            "/users/1/tracks"
        ));
        let script = "client_id:\"0123456789abcdefghijklmnopqrstuv\"";
        assert_eq!(
            client_id(script).as_deref(),
            Some("0123456789abcdefghijklmnopqrstuv")
        );
        assert_eq!(client_id("client_id:\"short\""), None);
        assert_eq!(
            script_urls("<script src=\"https://a-v2.sndcdn.com/assets/app-1.js\"></script>"),
            vec!["https://a-v2.sndcdn.com/assets/app-1.js".to_string()]
        );
    }
}

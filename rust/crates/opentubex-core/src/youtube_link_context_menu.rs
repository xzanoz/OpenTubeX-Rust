//! Port of the pure link routing in
//! `src/renderer/helpers/youtube-link-context-menu.js`: which
//! YouTube links the app opens itself, the in-app route for a
//! channel/playlist/hashtag/post/search link, the share URLs of a
//! linked video, and menu `enabled` defaults.
//!
//! Caller boundary: the store, other-platform channel lookup
//! (passed in as an already-built route), video parameter parsing
//! beyond `v`/`list`, oEmbed titles, DOM link inspection,
//! clipboard, toasts, downloads, sync devices, and running menu
//! commands stay with the caller. There is no JavaScript unit
//! test for this helper; the tests follow its branches.

/// Channel page tabs, as YouTube sections map to app tabs.
pub fn channel_tab(section: &str) -> Option<&'static str> {
    Some(match section {
        "videos" => "videos",
        "shorts" => "shorts",
        "live" | "streams" => "live",
        "playlists" => "playlists",
        "podcasts" => "podcasts",
        "courses" => "courses",
        "shows" => "shows",
        "releases" => "releases",
        "channels" | "about" => "about",
        "community" => "community",
        _ => return None,
    })
}

/// Whether the app opens this address itself when clicked:
/// `http(s)://(www.|m.)?youtube.com/…` or `youtu.be/…`, except
/// anything containing `live_chat`.
pub fn is_youtube_url(href: &str) -> bool {
    let Some(rest) = href
        .strip_prefix("https://")
        .or_else(|| href.strip_prefix("http://"))
    else {
        return false;
    };
    let host_end = rest.find('/').unwrap_or(rest.len());
    let host = &rest[..host_end];
    if !matches!(
        host,
        "youtube.com" | "www.youtube.com" | "m.youtube.com" | "youtu.be"
    ) {
        return false;
    }
    // The source pattern requires a slash after the host and no
    // `live_chat` anywhere after it.
    host_end < rest.len() && !rest[host_end..].contains("live_chat")
}

fn split_url(href: &str) -> (String, Vec<(String, String)>) {
    let no_fragment = href.split('#').next().unwrap_or(href);
    let (base, query) = match no_fragment.split_once('?') {
        Some((base, query)) => (base, query),
        None => (no_fragment, ""),
    };
    let path = base
        .split_once("://")
        .map_or(base, |(_, rest)| match rest.find('/') {
            Some(index) => &rest[index..],
            None => "/",
        })
        .to_owned();
    let params = query
        .split('&')
        .filter(|pair| !pair.is_empty())
        .map(|pair| match pair.split_once('=') {
            Some((key, value)) => (percent_decode(key), percent_decode(value)),
            None => (percent_decode(pair), String::new()),
        })
        .collect();
    (path, params)
}

fn param<'a>(params: &'a [(String, String)], key: &str) -> Option<&'a str> {
    params
        .iter()
        .find(|(name, _)| name == key)
        .map(|(_, value)| value.as_str())
}

fn percent_decode(value: &str) -> String {
    let bytes = value.replace('+', " ").into_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = if bytes[i] == b'%' && i + 2 < bytes.len() {
            u8::from_str_radix(std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or(""), 16).ok()
        } else {
            None
        };
        if let Some(hex) = hex {
            out.push(hex);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// `encodeURIComponent`: everything but `A-Za-z0-9-_.!~*'()` escapes.
pub fn encode_uri_component(value: &str) -> String {
    let mut out = String::new();
    for byte in value.bytes() {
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
            | b')' => out.push(byte as char),
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

/// `URLSearchParams` encoding of one value (space becomes `+`).
fn encode_search_param(value: &str) -> String {
    let mut out = String::new();
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'*' => {
                out.push(byte as char)
            }
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

fn is_word_or_dash(value: &str) -> bool {
    !value.is_empty()
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

/// The in-app route for a link the app opens itself, or `None`
/// for other links and for video links (which have their own
/// menus). `platform_channel_route` is the route the caller built
/// for an enabled other-platform channel link, if any; it only
/// applies to non-YouTube addresses, as in the source.
pub fn app_link_route(href: &str, platform_channel_route: Option<&str>) -> Option<String> {
    if !is_youtube_url(href) {
        return platform_channel_route.map(str::to_owned);
    }
    let (path, params) = split_url(href);
    let segments: Vec<&str> = path.trim_matches('/').split('/').collect();
    let segment = |index: usize| segments.get(index).copied().filter(|s| !s.is_empty());

    // Channel: /channel/UC…, /@handle, /c/name, /user/name, each
    // with an optional section that must be a known tab. A
    // community link with `lb` links a post, not a tab.
    let (channel_id, handle_or_name, section) = match segment(0) {
        Some("channel") => {
            let id = segment(1)
                .filter(|id| id.len() == 24 && id.starts_with("UC") && is_word_or_dash(id));
            (id, None, segment(2))
        }
        Some(first) if first.starts_with('@') && first.len() > 1 => (None, Some(first), segment(1)),
        Some("c" | "user") => (None, segment(1), segment(2)),
        _ => (None, None, None),
    };
    let tab = section
        .filter(|_| param(&params, "lb").is_none())
        .and_then(channel_tab);
    if (channel_id.is_some() || handle_or_name.is_some()) && (section.is_none() || tab.is_some()) {
        let tab_path = tab.map_or(String::new(), |tab| format!("/{tab}"));
        if let Some(id) = channel_id {
            return Some(format!("/channel/{id}{tab_path}"));
        }
        let name = handle_or_name.expect("checked above");
        let youtube_url = format!("https://www.youtube.com{}", path.trim_end_matches('/'));
        return Some(format!(
            "/channel/{name}{tab_path}?url={}",
            encode_search_param(&youtube_url)
        ));
    }

    let playlist_id = match (segment(0), segment(1)) {
        (Some("show"), Some(rest)) => rest.strip_prefix("VL").filter(|id| is_word_or_dash(id)),
        (Some("playlist" | "watch"), None) => param(&params, "list"),
        (Some("embed"), Some("videoseries")) => param(&params, "list"),
        _ => None,
    }
    // Watch links with a video are video links, not playlist links.
    .filter(|_| !(segment(0) == Some("watch") && param(&params, "v").is_some()));
    if let Some(id) = playlist_id.filter(|id| is_word_or_dash(id)) {
        return Some(format!("/playlist/{id}"));
    }
    if segments.len() == 2 && segment(0) == Some("hashtag") {
        if let Some(tag) = segment(1) {
            return Some(format!("/hashtag/{tag}"));
        }
    }
    if segments.len() == 2 && segment(0) == Some("post") {
        if let Some(id) = segment(1).filter(|id| is_word_or_dash(id)) {
            return Some(match param(&params, "ucid") {
                Some(author) => format!("/post/{id}?authorId={}", encode_uri_component(author)),
                None => format!("/post/{id}"),
            });
        }
    }
    if path == "/results" {
        if let Some(query) = param(&params, "search_query").filter(|q| !q.trim().is_empty()) {
            return Some(format!(
                "/search/{}?platform=youtube",
                encode_uri_component(query)
            ));
        }
    }
    None
}

/// The app's address for such a link, given the current page
/// address; links without a route keep their own address.
pub fn app_link_url(href: &str, current_url: &str, platform_channel_route: Option<&str>) -> String {
    match app_link_route(href, platform_channel_route) {
        Some(route) => format!("{}#{route}", current_url.split('#').next().unwrap_or("")),
        None => href.to_owned(),
    }
}

/// Share/open URLs of a linked video, keeping its playlist,
/// timestamp, and linked comment.
pub fn video_share_urls(
    video_id: &str,
    playlist_id: Option<&str>,
    timestamp: Option<&str>,
    comment_id: Option<&str>,
) -> (String, String) {
    let mut parameters = Vec::new();
    if let Some(list) = playlist_id.filter(|v| !v.is_empty()) {
        parameters.push(format!("list={}", encode_search_param(list)));
    }
    if let Some(t) = timestamp.filter(|v| !v.is_empty()) {
        parameters.push(format!("t={}", encode_search_param(t)));
    }
    if let Some(lc) = comment_id.filter(|v| !v.is_empty()) {
        parameters.push(format!("lc={}", encode_search_param(lc)));
    }
    let joined = parameters.join("&");
    let share = if joined.is_empty() {
        format!("https://youtu.be/{video_id}")
    } else {
        format!("https://youtu.be/{video_id}?{joined}")
    };
    let watch = if joined.is_empty() {
        format!("https://www.youtube.com/watch?v={video_id}")
    } else {
        format!("https://www.youtube.com/watch?v={video_id}&{joined}")
    };
    (share, watch)
}

/// A menu item as far as `enabled` defaults care: separators pass
/// through, everything else defaults to enabled, submenus recurse.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MenuItem {
    pub separator: bool,
    pub enabled: Option<bool>,
    pub submenu: Vec<MenuItem>,
}

impl MenuItem {
    pub fn item() -> Self {
        Self {
            separator: false,
            enabled: None,
            submenu: Vec::new(),
        }
    }
    pub fn separator() -> Self {
        Self {
            separator: true,
            enabled: None,
            submenu: Vec::new(),
        }
    }
}

pub fn with_enabled(items: Vec<MenuItem>) -> Vec<MenuItem> {
    items
        .into_iter()
        .map(|mut item| {
            if !item.separator {
                item.enabled = Some(item.enabled.unwrap_or(true));
                item.submenu = with_enabled(item.submenu);
            }
            item
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const CHANNEL: &str = "UC1234567890abcdefghijkl";

    #[test]
    fn youtube_url_pattern() {
        assert!(is_youtube_url("https://www.youtube.com/watch?v=x"));
        assert!(is_youtube_url("http://m.youtube.com/@name"));
        assert!(is_youtube_url("https://youtu.be/abc"));
        assert!(!is_youtube_url("https://www.youtube.com"));
        assert!(!is_youtube_url("https://example.com/watch"));
        assert!(!is_youtube_url("https://www.youtube.com/live_chat?v=x"));
        assert!(!is_youtube_url("ftp://youtube.com/watch"));
    }

    #[test]
    fn channel_routes() {
        assert_eq!(
            app_link_route(
                &format!("https://www.youtube.com/channel/{CHANNEL}/streams"),
                None
            ),
            Some(format!("/channel/{CHANNEL}/live"))
        );
        assert_eq!(
            app_link_route(
                &format!("https://www.youtube.com/channel/{CHANNEL}/bogus"),
                None
            ),
            None
        );
        assert_eq!(
            app_link_route("https://www.youtube.com/@someone/channels", None),
            Some(
                "/channel/@someone/about?url=https%3A%2F%2Fwww.youtube.com%2F%40someone%2Fchannels"
                    .to_owned()
            )
        );
        assert_eq!(
            app_link_route("https://www.youtube.com/c/SomeName/", None),
            Some("/channel/SomeName?url=https%3A%2F%2Fwww.youtube.com%2Fc%2FSomeName".to_owned())
        );
        // A community post link is not a channel tab.
        assert_eq!(
            app_link_route("https://www.youtube.com/@someone/community?lb=post1", None),
            None
        );
    }

    #[test]
    fn playlist_hashtag_post_search_routes() {
        assert_eq!(
            app_link_route("https://www.youtube.com/playlist?list=PLabc-1", None),
            Some("/playlist/PLabc-1".to_owned())
        );
        assert_eq!(
            app_link_route("https://www.youtube.com/watch?list=PLabc", None),
            Some("/playlist/PLabc".to_owned())
        );
        assert_eq!(
            app_link_route("https://www.youtube.com/watch?v=vid&list=PLabc", None),
            None
        );
        assert_eq!(
            app_link_route("https://www.youtube.com/show/VLPLabc", None),
            Some("/playlist/PLabc".to_owned())
        );
        assert_eq!(
            app_link_route("https://www.youtube.com/hashtag/music", None),
            Some("/hashtag/music".to_owned())
        );
        assert_eq!(
            app_link_route("https://www.youtube.com/post/Abc-1?ucid=UC x", None),
            Some("/post/Abc-1?authorId=UC%20x".to_owned())
        );
        assert_eq!(
            app_link_route("https://www.youtube.com/results?search_query=lo+fi", None),
            Some("/search/lo%20fi?platform=youtube".to_owned())
        );
        assert_eq!(
            app_link_route("https://www.youtube.com/results?search_query=%20", None),
            None
        );
        assert_eq!(
            app_link_route(
                "https://example.com/channel/x",
                Some("/channel/x?platform=p")
            ),
            Some("/channel/x?platform=p".to_owned())
        );
        assert_eq!(
            app_link_url("https://example.com/a", "https://app.example/#/home", None),
            "https://example.com/a"
        );
        assert_eq!(
            app_link_url(
                "https://www.youtube.com/hashtag/music",
                "https://app.example/#/home",
                None
            ),
            "https://app.example/#/hashtag/music"
        );
    }

    #[test]
    fn share_urls_and_enabled() {
        assert_eq!(
            video_share_urls("vid1", None, None, None),
            (
                "https://youtu.be/vid1".to_owned(),
                "https://www.youtube.com/watch?v=vid1".to_owned()
            )
        );
        assert_eq!(
            video_share_urls("vid1", Some("PL1"), Some("42"), Some("c1")).0,
            "https://youtu.be/vid1?list=PL1&t=42&lc=c1"
        );
        let mut disabled = MenuItem::item();
        disabled.enabled = Some(false);
        let mut parent = MenuItem::item();
        parent.submenu = vec![MenuItem::item(), MenuItem::separator()];
        let items = with_enabled(vec![disabled, parent, MenuItem::separator()]);
        assert_eq!(items[0].enabled, Some(false));
        assert_eq!(items[1].enabled, Some(true));
        assert_eq!(items[1].submenu[0].enabled, Some(true));
        assert_eq!(items[1].submenu[1].enabled, None);
        assert_eq!(items[2].enabled, None);
    }
}

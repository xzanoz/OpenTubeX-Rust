//! Direct-open URL mapping, ported from `src/main/openUrl.js`
//! (`getDirectOpenUrl` and `createAppRouteUrl`).
//!
//! Caller boundary: window creation, URL confirmation, tab handling and
//! IPC stay with the caller, as does `isOpenTubeXUrl` from
//! `src/main/utils.js`, which depends on the build environment; the
//! caller passes its result as `is_app_url`. URL parsing here covers
//! the shapes the JavaScript `URL` parser accepts for app and YouTube
//! links (scheme, authority, path, query, fragment); it does not
//! normalize percent-escapes or resolve dot segments the way `URL`
//! does, so paths are matched as written. No JavaScript unit test
//! covers this mapping, so the tests below are derived from the
//! branches of the source.

/// A parsed URL, split the way the mapping reads it.
struct ParsedUrl {
    hostname: String,
    pathname: String,
    query: Vec<(String, String)>,
}

fn parse_url(url: &str) -> Option<ParsedUrl> {
    // The URL parser strips leading and trailing C0 controls and spaces
    // and removes tabs and newlines anywhere in the input.
    let cleaned: String = url
        .trim_matches(|c: char| c <= ' ')
        .chars()
        .filter(|c| !matches!(c, '\t' | '\n' | '\r'))
        .collect();
    let (scheme, rest) = cleaned.split_once(':')?;
    let mut scheme_chars = scheme.chars();
    if !scheme_chars.next()?.is_ascii_alphabetic()
        || !scheme_chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
    {
        return None;
    }
    let special = matches!(
        scheme.to_ascii_lowercase().as_str(),
        "http" | "https" | "ws" | "wss" | "ftp" | "file"
    );
    // Backslashes count as slashes in special-scheme URLs.
    let rest = if special {
        rest.replace('\\', "/")
    } else {
        rest.to_string()
    };
    let rest = rest.as_str();
    let (authority, tail) = if let Some(after) = rest.strip_prefix("//") {
        match after.find(['/', '?', '#']) {
            Some(index) => (&after[..index], &after[index..]),
            None => (after, ""),
        }
    } else if special {
        // `https:youtube.com/watch` still parses with that host.
        let after = rest.trim_start_matches('/');
        match after.find(['/', '?', '#']) {
            Some(index) => (&after[..index], &after[index..]),
            None => (after, ""),
        }
    } else {
        ("", rest)
    };
    if special && !scheme.eq_ignore_ascii_case("file") && authority.is_empty() {
        return None;
    }
    let host_port = authority.rsplit('@').next().unwrap_or("");
    let hostname = if let Some(rest) = host_port.strip_prefix('[') {
        rest.split(']').next().unwrap_or("").to_string()
    } else {
        host_port.split(':').next().unwrap_or("").to_string()
    }
    .to_ascii_lowercase();
    let (before_fragment, _) = match tail.find('#') {
        Some(index) => (&tail[..index], &tail[index..]),
        None => (tail, ""),
    };
    let (pathname, query) = match before_fragment.find('?') {
        Some(index) => (
            &before_fragment[..index],
            parse_query(&before_fragment[index + 1..]),
        ),
        None => (before_fragment, Vec::new()),
    };
    let pathname = if pathname.is_empty() && !authority.is_empty() {
        "/".to_string()
    } else {
        pathname.to_string()
    };
    Some(ParsedUrl {
        hostname,
        pathname,
        query,
    })
}

/// `URLSearchParams` decoding: `+` is a space, `%XX` is a byte.
fn decode_component(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'+' => {
                out.push(b' ');
                index += 1;
            }
            b'%' if index + 2 < bytes.len() => {
                let hex = |b: u8| (b as char).to_digit(16);
                match (hex(bytes[index + 1]), hex(bytes[index + 2])) {
                    (Some(high), Some(low)) => {
                        out.push((high * 16 + low) as u8);
                        index += 3;
                    }
                    _ => {
                        out.push(b'%');
                        index += 1;
                    }
                }
            }
            byte => {
                out.push(byte);
                index += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn parse_query(query: &str) -> Vec<(String, String)> {
    if query.is_empty() {
        return Vec::new();
    }
    query
        .split('&')
        .filter(|pair| !pair.is_empty())
        .map(|pair| match pair.split_once('=') {
            Some((key, value)) => (decode_component(key), decode_component(value)),
            None => (decode_component(pair), String::new()),
        })
        .collect()
}

impl ParsedUrl {
    fn param(&self, key: &str) -> Option<&str> {
        self.query
            .iter()
            .find(|(name, _)| name == key)
            .map(|(_, value)| value.as_str())
    }

    /// Query entries the route keeps: excluded keys dropped, a repeated
    /// key keeping its first position with its last value, as assigning
    /// into a JavaScript object does.
    fn remaining_query(&self, excluded: &[&str]) -> Vec<(String, String)> {
        let mut kept: Vec<(String, String)> = Vec::new();
        for (key, value) in &self.query {
            if excluded.contains(&key.as_str()) {
                continue;
            }
            match kept.iter_mut().find(|(name, _)| name == key) {
                Some(entry) => entry.1 = value.clone(),
                None => kept.push((key.clone(), value.clone())),
            }
        }
        kept
    }
}

/// Whether a hostname belongs to YouTube, as `src/youTubeHostname.js`
/// decides it for both the main process and the renderer.
pub fn is_youtube_hostname(hostname: &str) -> bool {
    let hostname = hostname.to_ascii_lowercase();
    let hostname = hostname.strip_suffix('.').unwrap_or(&hostname);
    hostname == "youtu.be"
        || hostname == "youtube.com"
        || hostname.ends_with(".youtube.com")
        || hostname == "youtube-nocookie.com"
        || hostname.ends_with(".youtube-nocookie.com")
}

/// `encodeURIComponent`: everything but `A-Za-z0-9-_.!~*'()` is escaped.
fn encode_uri_component(value: &str) -> String {
    let mut out = String::new();
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric()
            || matches!(
                byte,
                b'-' | b'_' | b'.' | b'!' | b'~' | b'*' | b'\'' | b'(' | b')'
            )
        {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// `URLSearchParams.toString()`: form encoding, so a space is `+` and
/// only `A-Za-z0-9*-._` stay literal.
fn encode_form_component(value: &str) -> String {
    let mut out = String::new();
    for byte in value.bytes() {
        match byte {
            b' ' => out.push('+'),
            _ if byte.is_ascii_alphanumeric() || matches!(byte, b'*' | b'-' | b'.' | b'_') => {
                out.push(byte as char)
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

/// The app URL for a route, skipping query values that are absent or
/// empty, as `createAppRouteUrl` does.
pub fn create_app_route_url(
    root_app_url: &str,
    path: &str,
    query: &[(&str, Option<&str>)],
) -> String {
    let pairs: Vec<String> = query
        .iter()
        .filter_map(|(key, value)| match value {
            Some(value) if !value.is_empty() => Some(format!(
                "{}={}",
                encode_form_component(key),
                encode_form_component(value)
            )),
            _ => None,
        })
        .collect();
    if pairs.is_empty() {
        format!("{root_app_url}#{path}")
    } else {
        format!("{root_app_url}#{path}?{}", pairs.join("&"))
    }
}

fn route_with_query(root_app_url: &str, path: &str, query: &[(String, String)]) -> String {
    let borrowed: Vec<(&str, Option<&str>)> = query
        .iter()
        .map(|(key, value)| (key.as_str(), Some(value.as_str())))
        .collect();
    create_app_route_url(root_app_url, path, &borrowed)
}

/// The first eleven word or hyphen characters, as `getYoutubeId`
/// matches them without anchoring the end.
fn youtube_id(value: Option<&str>) -> Option<String> {
    let value = value?;
    let id: String = value
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
        .take(11)
        .collect();
    (id.chars().count() == 11).then_some(id)
}

/// A `t` parameter in seconds: `1h2m3s`, `90s` and `90` convert, and
/// anything else passes through unchanged.
fn direct_timestamp(url: &ParsedUrl) -> Option<String> {
    let timestamp = url.param("t")?;
    if timestamp.is_empty() {
        return None;
    }
    let mut rest = timestamp;
    let mut parts = [None, None, None];
    for (slot, unit) in parts.iter_mut().zip(['h', 'm', 's']) {
        let digits: usize = rest.chars().take_while(|c| c.is_ascii_digit()).count();
        if digits > 0 && rest[digits..].starts_with(unit) {
            *slot = Some(rest[..digits].parse::<f64>().unwrap_or(0.0));
            rest = &rest[digits + 1..];
        }
    }
    // Bare trailing seconds: the last group may omit its `s`.
    if parts[2].is_none() && !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit()) {
        parts[2] = Some(rest.parse::<f64>().unwrap_or(0.0));
        rest = "";
    }
    if !rest.is_empty() || parts.iter().all(Option::is_none) {
        return Some(timestamp.to_string());
    }
    let seconds =
        parts[2].unwrap_or(0.0) + parts[1].unwrap_or(0.0) * 60.0 + parts[0].unwrap_or(0.0) * 3600.0;
    Some(format_js_integer(seconds))
}

/// `String(number)` for the whole numbers a timestamp produces.
fn format_js_integer(value: f64) -> String {
    if value.is_finite() && value.fract() == 0.0 && value.abs() < 1e21 {
        format!("{}", value as i64)
    } else {
        format!("{value}")
    }
}

struct VideoParams {
    video_id: Option<String>,
    timestamp: Option<String>,
    playlist_id: Option<String>,
    comment_id: Option<String>,
    is_short: bool,
}

fn direct_video_params(url: &ParsedUrl) -> VideoParams {
    let mut params = VideoParams {
        video_id: None,
        timestamp: None,
        playlist_id: None,
        comment_id: None,
        is_short: false,
    };
    let candidate: Option<String> = if url.pathname == "/watch" {
        url.param("v").map(str::to_string)
    } else if url.hostname == "youtu.be" {
        Some(url.pathname[1..].to_string())
    } else {
        params.is_short = url.pathname.starts_with("/shorts/");
        ["/embed/", "/shorts/", "/live/"]
            .iter()
            .find_map(|prefix| url.pathname.strip_prefix(prefix))
            .map(|rest| {
                rest.chars()
                    .take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
                    .collect()
            })
    };
    if let Some(video_id) = youtube_id(candidate.as_deref()) {
        params.video_id = Some(video_id);
        params.timestamp = direct_timestamp(url);
        params.playlist_id = url.param("list").map(str::to_string);
        params.comment_id = url.param("lc").map(str::to_string);
    }
    params
}

/// Maps an app or YouTube URL to the app URL that opens it directly, or
/// `None` when the renderer has to resolve it. `is_app_url` is the
/// caller's `isOpenTubeXUrl` result for the parsed URL.
pub fn get_direct_open_url(
    url: Option<&str>,
    root_app_url: &str,
    is_app_url: bool,
) -> Option<String> {
    let url = url?;
    if url.trim().is_empty() {
        return None;
    }
    let parsed = parse_url(url)?;
    if is_app_url {
        return Some(url.to_string());
    }
    // The renderer resolves other sites, so e.g. facebook.com/watch is
    // not mistaken for YouTube.
    if !is_youtube_hostname(&parsed.hostname) {
        return None;
    }

    let video = direct_video_params(&parsed);
    if let Some(video_id) = &video.video_id {
        return Some(create_app_route_url(
            root_app_url,
            &format!("/watch/{video_id}"),
            &[
                ("timestamp", video.timestamp.as_deref()),
                ("playlistId", video.playlist_id.as_deref()),
                ("commentId", video.comment_id.as_deref()),
                ("short", video.is_short.then_some("true")),
            ],
        ));
    }

    if matches!(
        parsed.pathname.as_str(),
        "/playlist" | "/playlist/" | "/embed/videoseries" | "/embed/videoseries/"
    ) {
        if let Some(playlist_id) = parsed.param("list") {
            if !playlist_id.is_empty() {
                return Some(route_with_query(
                    root_app_url,
                    &format!("/playlist/{}", encode_uri_component(playlist_id)),
                    &parsed.remaining_query(&["list"]),
                ));
            }
        }
    }

    if matches!(
        parsed.pathname.as_str(),
        "/results" | "/search" | "/search/"
    ) {
        // `search_query` wins over `q`, even when it is empty.
        let search_query = parsed.param("search_query").or_else(|| parsed.param("q"));
        if let Some(search_query) = search_query {
            if !search_query.is_empty() {
                return Some(route_with_query(
                    root_app_url,
                    &format!("/search/{}", encode_uri_component(search_query)),
                    &parsed.remaining_query(&["q", "search_query"]),
                ));
            }
        }
    }

    if let Some(tag) = parsed.pathname.strip_prefix("/hashtag/") {
        let tag = tag.strip_suffix('/').unwrap_or(tag);
        if !tag.is_empty() && !tag.contains(['#', '&', '/', '?']) {
            return Some(create_app_route_url(
                root_app_url,
                &format!("/hashtag/{}", encode_uri_component(tag)),
                &[],
            ));
        }
    }

    if let Some(post_id) = parsed.pathname.strip_prefix("/post/") {
        if !post_id.is_empty() {
            return Some(create_app_route_url(
                root_app_url,
                &format!("/post/{}", encode_uri_component(post_id)),
                &[("authorId", parsed.param("ucid"))],
            ));
        }
    }

    if let Some(feed) = parsed.pathname.strip_prefix("/feed/") {
        // The JavaScript pattern has no boundary after the type, so
        // `/feed/trending-anything` still maps to the trending feed.
        for feed_type in [
            "trending",
            "subscriptions",
            "history",
            "playlists",
            "you",
            "library",
        ] {
            if feed.starts_with(feed_type) {
                let path = if matches!(feed_type, "playlists" | "you" | "library") {
                    "/userplaylists".to_string()
                } else {
                    format!("/{feed_type}")
                };
                return Some(create_app_route_url(root_app_url, &path, &[]));
            }
        }
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROOT: &str = "app://bundle/index.html";

    fn direct(url: &str) -> Option<String> {
        get_direct_open_url(Some(url), ROOT, false)
    }

    #[test]
    fn app_urls_open_as_they_are() {
        let url = "app://bundle/index.html#/watch/abcdefghijk";
        assert_eq!(
            get_direct_open_url(Some(url), ROOT, true).as_deref(),
            Some(url)
        );
        // Without the caller's app check the same URL resolves elsewhere.
        assert_eq!(direct(url), None);
    }

    #[test]
    fn blank_and_unparseable_urls_resolve_in_the_renderer() {
        assert_eq!(get_direct_open_url(None, ROOT, false), None);
        assert_eq!(direct(""), None);
        assert_eq!(direct("   "), None);
        assert_eq!(direct("youtube.com/watch?v=abcdefghijk"), None);
        assert_eq!(direct("https://facebook.com/watch?v=abcdefghijk"), None);
        assert_eq!(
            direct("https://youtube.com.evil.example/watch?v=abcdefghijk"),
            None
        );
        assert_eq!(direct("https://notyoutube.com/watch?v=abcdefghijk"), None);
    }

    #[test]
    fn watch_urls_carry_timestamp_playlist_and_comment() {
        assert_eq!(
            direct("https://www.youtube.com/watch?v=abcdefghijk&t=1h2m3s&list=PLabc&lc=Ugx1&si=drop")
                .as_deref(),
            Some("app://bundle/index.html#/watch/abcdefghijk?timestamp=3723&playlistId=PLabc&commentId=Ugx1")
        );
        assert_eq!(
            direct("https://youtu.be/abcdefghijk?t=90").as_deref(),
            Some("app://bundle/index.html#/watch/abcdefghijk?timestamp=90")
        );
        assert_eq!(
            direct("https://www.youtube-nocookie.com/embed/abcdefghijk").as_deref(),
            Some("app://bundle/index.html#/watch/abcdefghijk")
        );
        assert_eq!(
            direct("https://m.youtube.com/shorts/abcdefghijk?feature=share").as_deref(),
            Some("app://bundle/index.html#/watch/abcdefghijk?short=true")
        );
        assert_eq!(
            direct("https://www.youtube.com/live/abcdefghijk").as_deref(),
            Some("app://bundle/index.html#/watch/abcdefghijk")
        );
    }

    #[test]
    fn video_ids_need_eleven_word_characters() {
        assert_eq!(direct("https://www.youtube.com/watch?v=short"), None);
        assert_eq!(direct("https://www.youtube.com/watch"), None);
        assert_eq!(direct("https://youtu.be/dQw4w9WgXc!"), None);
        // Extra characters after the eleventh are cut, not rejected.
        assert_eq!(
            direct("https://www.youtube.com/watch?v=abcdefghijkextra").as_deref(),
            Some("app://bundle/index.html#/watch/abcdefghijk")
        );
    }

    #[test]
    fn odd_timestamps_pass_through() {
        for (given, kept) in [
            ("1h30m", "5400"),
            ("2m", "120"),
            ("45s", "45"),
            ("1h5s", "3605"),
            ("1:30", "1%3A30"),
            ("soon", "soon"),
            ("1x", "1x"),
        ] {
            assert_eq!(
                direct(&format!("https://youtu.be/abcdefghijk?t={given}")).as_deref(),
                Some(
                    format!("app://bundle/index.html#/watch/abcdefghijk?timestamp={kept}").as_str()
                ),
                "{given}"
            );
        }
        // An empty timestamp is dropped like an absent one.
        assert_eq!(
            direct("https://youtu.be/abcdefghijk?t=").as_deref(),
            Some("app://bundle/index.html#/watch/abcdefghijk")
        );
    }

    #[test]
    fn playlists_and_searches_keep_their_other_query() {
        assert_eq!(
            direct("https://www.youtube.com/playlist?list=PL+a%2Fb&index=3&index=4").as_deref(),
            Some("app://bundle/index.html#/playlist/PL%20a%2Fb?index=4")
        );
        // `videoseries` is eleven word characters, so the video branch
        // claims the embed playlist URL before the playlist branch runs.
        assert_eq!(
            direct("https://www.youtube.com/embed/videoseries?list=PLabc").as_deref(),
            Some("app://bundle/index.html#/watch/videoseries?playlistId=PLabc")
        );
        assert_eq!(direct("https://www.youtube.com/playlist"), None);
        assert_eq!(
            direct("https://www.youtube.com/results?search_query=lofi+beats&sp=EgIQAQ%3D%3D")
                .as_deref(),
            Some("app://bundle/index.html#/search/lofi%20beats?sp=EgIQAQ%3D%3D")
        );
        assert_eq!(
            direct("https://www.youtube.com/search?q=cats").as_deref(),
            Some("app://bundle/index.html#/search/cats")
        );
        // An empty search_query shadows q and resolves in the renderer.
        assert_eq!(
            direct("https://www.youtube.com/results?search_query=&q=cats"),
            None
        );
    }

    #[test]
    fn hashtags_posts_and_feeds_map_to_routes() {
        assert_eq!(
            direct("https://www.youtube.com/hashtag/lofi/").as_deref(),
            Some("app://bundle/index.html#/hashtag/lofi")
        );
        assert_eq!(direct("https://www.youtube.com/hashtag/a/b"), None);
        assert_eq!(
            direct("https://www.youtube.com/post/UgkxAb/c?ucid=UC123").as_deref(),
            Some("app://bundle/index.html#/post/UgkxAb%2Fc?authorId=UC123")
        );
        for (feed, route) in [
            ("trending", "/trending"),
            ("subscriptions", "/subscriptions"),
            ("history", "/history"),
            ("playlists", "/userplaylists"),
            ("you", "/userplaylists"),
            ("library", "/userplaylists"),
        ] {
            assert_eq!(
                direct(&format!("https://www.youtube.com/feed/{feed}")).as_deref(),
                Some(format!("{ROOT}#{route}").as_str()),
                "{feed}"
            );
        }
        assert_eq!(direct("https://www.youtube.com/feed/store"), None);
        assert_eq!(direct("https://www.youtube.com/@somechannel"), None);
    }

    #[test]
    fn route_urls_skip_empty_query_values_and_encode() {
        assert_eq!(
            create_app_route_url(
                ROOT,
                "/search/a b",
                &[("q", Some("x~y")), ("empty", Some("")), ("none", None)]
            ),
            "app://bundle/index.html#/search/a b?q=x%7Ey"
        );
        assert_eq!(
            create_app_route_url(ROOT, "/", &[]),
            "app://bundle/index.html#/"
        );
    }

    #[test]
    fn youtube_hostnames() {
        for host in [
            "youtu.be",
            "youtube.com",
            "www.youtube.com",
            "youtube-nocookie.com",
            "www.youtube.com.",
        ] {
            assert!(is_youtube_hostname(host), "{host}");
        }
        for host in [
            "youtube.co",
            "evil-youtube.com",
            "youtube.com.evil.example",
            "youtu.be.evil.example",
        ] {
            assert!(!is_youtube_hostname(host), "{host}");
        }
    }
}

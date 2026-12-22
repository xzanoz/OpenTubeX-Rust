//! Port of the pure link decisions in
//! `src/renderer/helpers/share.js` (not the share menu in
//! `shareActions.js`, nor the platform share sheet).
//!
//! Caller boundary: `isYtDlpMediaUrl`, `findPlatformByHost`, and the
//! PeerTube URL check stay with the caller, which passes their
//! answers in; copying the link and opening the share UI also stay
//! with the caller. No JavaScript unit test covers this module
//! directly, so the tests follow the source branches.

/// `getInvidiousVideoUrl`: an empty playlist id adds nothing.
pub fn invidious_video_url(instance: &str, video_id: &str, playlist_id: &str) -> String {
    let mut url = format!("{instance}/watch?v={video_id}");
    if !playlist_id.is_empty() {
        url.push_str(&format!("&list={playlist_id}"));
    }
    url
}

/// `getYoutubeVideoShareUrl`: an empty playlist id adds nothing.
pub fn youtube_video_share_url(video_id: &str, playlist_id: &str) -> String {
    let url = format!("https://youtu.be/{video_id}");
    if playlist_id.is_empty() {
        url
    } else {
        format!("{url}?list={playlist_id}")
    }
}

/// `URLSearchParams` serialization of one value: the
/// application/x-www-form-urlencoded set, where a space is `+`.
fn form_encode(value: &str) -> String {
    let mut encoded = String::new();
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'*' | b'-' | b'.' | b'_' => {
                encoded.push(byte as char)
            }
            b' ' => encoded.push('+'),
            _ => encoded.push_str(&format!("%{byte:02X}")),
        }
    }
    encoded
}

/// Percent-decodes as `URLSearchParams` does: `+` is a space, and a
/// malformed escape stays as written.
fn form_decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut decoded = Vec::new();
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'+' => {
                decoded.push(b' ');
                index += 1;
            }
            b'%' if index + 2 < bytes.len() => {
                let hex = std::str::from_utf8(&bytes[index + 1..index + 3]).unwrap_or("");
                match u8::from_str_radix(hex, 16) {
                    Ok(byte) => {
                        decoded.push(byte);
                        index += 3;
                    }
                    Err(_) => {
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

/// One `URLSearchParams.get`: the first pair with that name, where a
/// bare name has an empty value.
fn query_get(query: Option<&str>, name: &str) -> Option<String> {
    for pair in query?.split('&') {
        if pair.is_empty() {
            continue;
        }
        let (key, value) = match pair.split_once('=') {
            Some((key, value)) => (key, value),
            None => (pair, ""),
        };
        if form_decode(key) == name {
            return Some(form_decode(value));
        }
    }
    None
}

/// Whether a query has a name at all (`URLSearchParams.has`).
fn query_has(query: Option<&str>, name: &str) -> bool {
    query_get(query, name).is_some()
}

/// `getYoutubeVideoCommentUrl`.
pub fn youtube_video_comment_url(video_id: &str, comment_id: &str) -> String {
    format!(
        "https://www.youtube.com/watch?v={}&lc={}",
        form_encode(video_id),
        form_encode(comment_id)
    )
}

/// `getYoutubeCommunityPostCommentUrl`.
pub fn youtube_community_post_comment_url(post_id: &str, comment_id: &str) -> String {
    format!(
        "https://www.youtube.com/post/{post_id}?lc={}",
        form_encode(comment_id)
    )
}

/// `isShareableOpenTubeXRoute`: channel, watch, hashtag, and post
/// routes share as YouTube links, playlists only when they are not
/// the user's own, and searches only for YouTube, as other
/// platforms have no YouTube or Invidious address.
pub fn is_shareable_route(route: Option<&str>) -> bool {
    let Some(route) = route.filter(|route| !route.is_empty()) else {
        return false;
    };
    if ["/channel", "/watch", "/hashtag", "/post"]
        .iter()
        .any(|prefix| route.starts_with(prefix))
    {
        return true;
    }
    if route.starts_with("/playlist") && !route.contains("playlistType=user") {
        return true;
    }
    route.starts_with("/search/")
        && query_get(route.split('?').nth(1), "platform").as_deref() == Some("youtube")
}

/// `getExternalMediaRouteUrl`: the media address an
/// `/external-media` route plays, when the caller's
/// `isYtDlpMediaUrl` accepts it. The fragment is not part of the
/// query, and a missing `url` reaches the check as `None`.
pub fn external_media_route_url(
    route: Option<&str>,
    is_yt_dlp_media_url: impl Fn(Option<&str>) -> bool,
) -> Option<String> {
    let route = route.filter(|route| route.starts_with("/external-media?"))?;
    let query = route[route.find('?')? + 1..].split('#').next();
    let url = query_get(query, "url");
    is_yt_dlp_media_url(url.as_deref()).then_some(url)?
}

/// `getTabShareLink`: the link to copy for a tab's route and
/// whether it is a YouTube link.
pub fn tab_share_link(
    route: Option<&str>,
    is_yt_dlp_media_url: impl Fn(Option<&str>) -> bool,
) -> Option<(String, bool)> {
    if is_shareable_route(route) {
        return transform_route_url(route?, true).map(|url| (url, true));
    }
    external_media_route_url(route, is_yt_dlp_media_url).map(|url| (url, false))
}

fn channel_section(tab: Option<&str>, to_youtube: bool) -> Option<&'static str> {
    // The channel sections of the app's channel tabs. Other tabs
    // link the channel itself, and Invidious has no courses,
    // releases, or about section.
    let section = match tab? {
        "videos" => "videos",
        "shorts" => "shorts",
        "live" => "streams",
        "playlists" => "playlists",
        "podcasts" => "podcasts",
        "community" => "community",
        "courses" if to_youtube => "courses",
        "releases" if to_youtube => "releases",
        "about" if to_youtube => "about",
        _ => return None,
    };
    Some(section)
}

/// `encodeURIComponent`, for a search query.
fn encode_uri_component(value: &str) -> String {
    let mut encoded = String::new();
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
            | b')' => encoded.push(byte as char),
            _ => encoded.push_str(&format!("%{byte:02X}")),
        }
    }
    encoded
}

/// `decodeURIComponent`: `+` stays a plus, and a malformed escape
/// or invalid UTF-8 is an error the caller falls back from.
fn decode_uri_component(value: &str) -> Option<String> {
    let bytes = value.as_bytes();
    let mut decoded = Vec::new();
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' {
            let hex = std::str::from_utf8(bytes.get(index + 1..index + 3)?).ok()?;
            decoded.push(u8::from_str_radix(hex, 16).ok()?);
            index += 3;
        } else {
            decoded.push(bytes[index]);
            index += 1;
        }
    }
    String::from_utf8(decoded).ok()
}

/// The channel part of a YouTube channel address for Invidious,
/// which names some sections differently: a handle, a `/c/` or
/// `/user/` name, or the whole path when neither matches.
fn invidious_channel_path(channel_url: &str) -> &str {
    let path = channel_url
        .strip_prefix("https://www.youtube.com")
        .unwrap_or(channel_url);
    let path = path.split(['?', '#']).next().unwrap_or(path);
    let mut segments = path.split('/').filter(|segment| !segment.is_empty());
    match (segments.next(), segments.next()) {
        (Some(handle), _) if handle.starts_with('@') => &path[..1 + handle.len()],
        (Some(kind @ ("c" | "user")), Some(name)) => &path[..1 + kind.len() + 1 + name.len()],
        _ => path,
    }
}

/// `transformOpenTubeXRouteUrl`: a shareable route as its YouTube
/// or Invidious address. A route the switch does not know is
/// `None`, and a missing id stays the `undefined` the JavaScript
/// template would print.
pub fn transform_route_url(route_with_query: &str, to_youtube: bool) -> Option<String> {
    let origin = if to_youtube {
        "https://www.youtube.com"
    } else {
        "https://redirect.invidious.io"
    };
    let mut split = route_with_query.split('?');
    let path = split.next().unwrap_or_default();
    let query = split.next();
    let segments: Vec<&str> = path.split('/').filter(|part| !part.is_empty()).collect();
    let route = segments.first().copied()?;
    let id = segments.get(1).copied().unwrap_or("undefined");

    let url = match route {
        "playlist" => format!("{origin}/playlist?list={id}"),
        "channel" => {
            // Handles and custom names, whose ID the channel page resolves.
            let channel_url = query_get(query, "url");
            let section = channel_section(segments.get(2).copied(), to_youtube);
            let suffix = section.map_or(String::new(), |section| format!("/{section}"));
            match channel_url.filter(|url| url.starts_with("https://www.youtube.com/")) {
                Some(channel_url) if to_youtube => channel_url,
                Some(channel_url) => {
                    format!("{origin}{}{suffix}", invidious_channel_path(&channel_url))
                }
                None => format!("{origin}/channel/{id}{suffix}"),
            }
        }
        "hashtag" => format!("{origin}/hashtag/{id}"),
        "search" => {
            // Malformed escapes stay as the route has them.
            let search_query = decode_uri_component(id)
                .map(|decoded| encode_uri_component(&decoded))
                .unwrap_or_else(|| id.to_string());
            if to_youtube {
                format!("{origin}/results?search_query={search_query}")
            } else {
                format!("{origin}/search?q={search_query}")
            }
        }
        "watch" => {
            let mut params = Vec::new();
            if query_has(query, "playlistId")
                && query_get(query, "playlistType").as_deref() != Some("user")
            {
                params.push(format!(
                    "list={}",
                    form_encode(&query_get(query, "playlistId").unwrap_or_default())
                ));
            }
            if query_has(query, "timestamp") {
                params.push(format!(
                    "t={}",
                    form_encode(&query_get(query, "timestamp").unwrap_or_default())
                ));
            }
            let base = if to_youtube {
                format!("https://youtu.be/{id}")
            } else {
                format!("https://redirect.invidious.io/watch?v={id}")
            };
            if params.is_empty() {
                base
            } else if to_youtube {
                format!("{base}?{}", params.join("&"))
            } else {
                format!("{base}&{}", params.join("&"))
            }
        }
        "post" => {
            let author = if to_youtube {
                None
            } else {
                query_get(query, "authorId").filter(|author| !author.is_empty())
            };
            match author {
                Some(author) => format!("{origin}/post/{id}?ucid={}", form_encode(&author)),
                None => format!("{origin}/post/{id}"),
            }
        }
        _ => return None,
    };
    Some(url)
}

/// Seconds as `1h2m3s`, leaving out leading units that are zero.
fn unit_time(seconds: i64) -> String {
    let hours = seconds.div_euclid(3600);
    let minutes = seconds.div_euclid(60) % 60;
    let rest = seconds % 60;
    if hours > 0 {
        format!("{hours}h{minutes}m{rest}s")
    } else if minutes > 0 {
        format!("{minutes}m{rest}s")
    } else {
        format!("{rest}s")
    }
}

/// Seconds as `1:02:03` or `2:03`.
fn clock_time(seconds: i64) -> String {
    let hours = seconds.div_euclid(3600);
    let minutes = seconds.div_euclid(60) % 60;
    let rest = seconds % 60;
    if hours > 0 {
        format!("{hours}:{minutes:02}:{rest:02}")
    } else {
        format!("{minutes}:{rest:02}")
    }
}

/// How a site's links name a moment: the query parameter or, with
/// `fragment`, the fragment parameter, and its formatted value.
struct TimestampFormat {
    name: &'static str,
    fragment: bool,
    format: Option<fn(i64) -> String>,
}

/// The media file extensions that take a media fragment, from
/// `DOWNLOADED_MEDIA_MIME_TYPES` in `src/constants.js`.
const MEDIA_EXTENSIONS: [&str; 12] = [
    "aac", "flac", "m4a", "mp3", "ogg", "opus", "wav", "m4v", "mkv", "mov", "mp4", "webm",
];

/// The timestamp format for a link. `platform` is the caller's
/// `findPlatformByHost` answer for the host, or `peertube` when
/// its PeerTube check matches; an address that does not parse as
/// a URL, which the caller reports as `parsed` being false, takes
/// YouTube's format, as do Odysee, Bilibili, and many other sites.
fn timestamp_format(url: &str, platform: Option<&str>, parsed: bool) -> TimestampFormat {
    let plain = TimestampFormat {
        name: "t",
        fragment: false,
        format: None,
    };
    if !parsed {
        return plain;
    }
    match platform {
        Some("twitch") => {
            return TimestampFormat {
                name: "t",
                fragment: false,
                format: Some(unit_time),
            }
        }
        Some("soundcloud") => {
            return TimestampFormat {
                name: "t",
                fragment: true,
                format: Some(clock_time),
            }
        }
        Some("rumble" | "dailymotion" | "peertube") => {
            return TimestampFormat {
                name: "start",
                fragment: false,
                format: None,
            }
        }
        Some("mediaccc") => {
            return TimestampFormat {
                name: "t",
                fragment: true,
                format: None,
            }
        }
        _ => {}
    }
    // Media files, such as podcast episodes, take a media fragment.
    let path = url.split(['?', '#']).next().unwrap_or(url);
    let extension = path
        .rsplit('/')
        .next()
        .and_then(|file| file.rsplit_once('.'))
        .map(|(_, extension)| extension.to_ascii_lowercase());
    if extension.is_some_and(|extension| MEDIA_EXTENSIONS.contains(&extension.as_str())) {
        return TimestampFormat {
            name: "t",
            fragment: true,
            format: None,
        };
    }
    plain
}

/// Removes the parameter from `&`-separated parameters and adds it
/// with the value, so the link names only one moment.
fn with_parameter(parameters: &str, name: &str, value: &str) -> String {
    let mut kept: Vec<&str> = parameters
        .split('&')
        .filter(|part| !part.is_empty() && *part != name && !part.starts_with(&format!("{name}=")))
        .collect();
    let added = format!("{name}={value}");
    kept.push(&added);
    kept.join("&")
}

/// `appendTimestamp`: a link to a moment of the video in the way
/// its site does, replacing a time the URL already has. See
/// `timestamp_format` for what the caller resolves.
pub fn append_timestamp(url: &str, timestamp: i64, platform: Option<&str>, parsed: bool) -> String {
    let format = timestamp_format(url, platform, parsed);
    let value = match format.format {
        Some(format) => format(timestamp),
        None => timestamp.to_string(),
    };
    let (base, fragment) = match url.split_once('#') {
        Some((base, fragment)) => (base, Some(fragment)),
        None => (url, None),
    };
    if format.fragment {
        return format!(
            "{base}#{}",
            with_parameter(fragment.unwrap_or_default(), format.name, &value)
        );
    }
    let (path, query) = match base.split_once('?') {
        Some((path, query)) => (path, query),
        None => (base, ""),
    };
    let mut linked = format!("{path}?{}", with_parameter(query, format.name, &value));
    if let Some(fragment) = fragment {
        linked.push('#');
        linked.push_str(fragment);
    }
    linked
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn video_urls_carry_a_playlist_only_when_named() {
        assert_eq!(
            invidious_video_url("https://inv.example", "abc", ""),
            "https://inv.example/watch?v=abc"
        );
        assert_eq!(
            invidious_video_url("https://inv.example", "abc", "PL1"),
            "https://inv.example/watch?v=abc&list=PL1"
        );
        assert_eq!(youtube_video_share_url("abc", ""), "https://youtu.be/abc");
        assert_eq!(
            youtube_video_share_url("abc", "PL1"),
            "https://youtu.be/abc?list=PL1"
        );
        assert_eq!(
            youtube_video_comment_url("a b", "Ugx/y"),
            "https://www.youtube.com/watch?v=a+b&lc=Ugx%2Fy"
        );
        assert_eq!(
            youtube_community_post_comment_url("post1", "Ugx y"),
            "https://www.youtube.com/post/post1?lc=Ugx+y"
        );
    }

    #[test]
    fn shareable_routes_are_the_youtube_shaped_ones() {
        for route in [
            "/channel/UC1",
            "/watch/abc",
            "/hashtag/news",
            "/post/abc",
            "/playlist/PL1",
            "/playlist/PL1?playlistType=remote",
            "/search/cats?platform=youtube",
        ] {
            assert!(is_shareable_route(Some(route)), "{route}");
        }
        for route in [
            "",
            "/subscriptions",
            "/playlist/PL1?playlistType=user",
            "/search/cats",
            "/search/cats?platform=peertube",
            "/search/cats?platform=",
        ] {
            assert!(!is_shareable_route(Some(route)), "{route}");
        }
        assert!(!is_shareable_route(None));
    }

    #[test]
    fn external_media_routes_hand_the_url_to_the_caller() {
        let media = |url: Option<&str>| url.is_some_and(|url| url.starts_with("https://"));
        assert_eq!(
            external_media_route_url(
                Some("/external-media?url=https%3A%2F%2Fexample.com%2Fv#frag"),
                media
            ),
            Some("https://example.com/v".to_string())
        );
        assert_eq!(
            external_media_route_url(Some("/external-media?url=ftp%3A%2Fx"), media),
            None
        );
        assert_eq!(
            external_media_route_url(Some("/external-media"), media),
            None
        );
        assert_eq!(external_media_route_url(None, media), None);
        assert_eq!(
            tab_share_link(Some("/watch/abc"), media),
            Some(("https://youtu.be/abc".to_string(), true))
        );
        assert_eq!(
            tab_share_link(
                Some("/external-media?url=https%3A%2F%2Fexample.com%2Fv"),
                media
            ),
            Some(("https://example.com/v".to_string(), false))
        );
        assert_eq!(tab_share_link(Some("/subscriptions"), media), None);
    }

    #[test]
    fn routes_transform_to_youtube_and_invidious() {
        assert_eq!(
            transform_route_url("/playlist/PL1", true).as_deref(),
            Some("https://www.youtube.com/playlist?list=PL1")
        );
        assert_eq!(
            transform_route_url("/channel/UC1/live", true).as_deref(),
            Some("https://www.youtube.com/channel/UC1/streams")
        );
        // Invidious has no about section, so the channel itself links.
        assert_eq!(
            transform_route_url("/channel/UC1/about", false).as_deref(),
            Some("https://redirect.invidious.io/channel/UC1")
        );
        assert_eq!(
            transform_route_url(
                "/channel/@name?url=https%3A%2F%2Fwww.youtube.com%2F%40name%2Fvideos",
                true
            )
            .as_deref(),
            Some("https://www.youtube.com/@name/videos")
        );
        assert_eq!(
            transform_route_url(
                "/channel/@name/videos?url=https%3A%2F%2Fwww.youtube.com%2F%40name%2Fvideos",
                false
            )
            .as_deref(),
            Some("https://redirect.invidious.io/@name/videos")
        );
        assert_eq!(
            transform_route_url("/hashtag/news", false).as_deref(),
            Some("https://redirect.invidious.io/hashtag/news")
        );
        assert_eq!(
            transform_route_url("/search/hello%20world", true).as_deref(),
            Some("https://www.youtube.com/results?search_query=hello%20world")
        );
        // A malformed escape stays as the route has it.
        assert_eq!(
            transform_route_url("/search/%E0%A4%A", false).as_deref(),
            Some("https://redirect.invidious.io/search?q=%E0%A4%A")
        );
        assert_eq!(transform_route_url("/subscriptions", true), None);
        assert_eq!(
            transform_route_url("/playlist", true).as_deref(),
            Some("https://www.youtube.com/playlist?list=undefined")
        );
    }

    #[test]
    fn watch_and_post_routes_carry_their_parameters() {
        assert_eq!(
            transform_route_url("/watch/abc?playlistId=PL1&timestamp=90", true).as_deref(),
            Some("https://youtu.be/abc?list=PL1&t=90")
        );
        // A user playlist and a missing timestamp add nothing.
        assert_eq!(
            transform_route_url("/watch/abc?playlistId=PL1&playlistType=user", true).as_deref(),
            Some("https://youtu.be/abc")
        );
        assert_eq!(
            transform_route_url("/watch/abc?timestamp=90", false).as_deref(),
            Some("https://redirect.invidious.io/watch?v=abc&t=90")
        );
        assert_eq!(
            transform_route_url("/post/abc?authorId=UC1", false).as_deref(),
            Some("https://redirect.invidious.io/post/abc?ucid=UC1")
        );
        assert_eq!(
            transform_route_url("/post/abc?authorId=UC1", true).as_deref(),
            Some("https://www.youtube.com/post/abc")
        );
        assert_eq!(
            transform_route_url("/post/abc?authorId=", false).as_deref(),
            Some("https://redirect.invidious.io/post/abc")
        );
    }

    #[test]
    fn timestamps_name_the_moment_the_way_the_site_does() {
        assert_eq!(
            append_timestamp("https://youtu.be/abc", 90, None, true),
            "https://youtu.be/abc?t=90"
        );
        // An existing time is replaced, other parameters stay.
        assert_eq!(
            append_timestamp("https://youtu.be/abc?t=5&x=1#frag", 90, None, true),
            "https://youtu.be/abc?x=1&t=90#frag"
        );
        assert_eq!(
            append_timestamp("https://www.twitch.tv/videos/1", 3723, Some("twitch"), true),
            "https://www.twitch.tv/videos/1?t=1h2m3s"
        );
        assert_eq!(
            append_timestamp("https://www.twitch.tv/videos/1", 65, Some("twitch"), true),
            "https://www.twitch.tv/videos/1?t=1m5s"
        );
        assert_eq!(
            append_timestamp("https://soundcloud.com/a/b", 3723, Some("soundcloud"), true),
            "https://soundcloud.com/a/b#t=1:02:03"
        );
        assert_eq!(
            append_timestamp("https://rumble.com/v1", 90, Some("rumble"), true),
            "https://rumble.com/v1?start=90"
        );
        assert_eq!(
            append_timestamp("https://example.com/episode.mp3", 90, None, true),
            "https://example.com/episode.mp3#t=90"
        );
        assert_eq!(
            append_timestamp("not a url", 90, Some("twitch"), false),
            "not a url?t=90"
        );
        assert_eq!(
            append_timestamp("https://example.com/watch", 0, Some("odysee"), true),
            "https://example.com/watch?t=0"
        );
    }
}

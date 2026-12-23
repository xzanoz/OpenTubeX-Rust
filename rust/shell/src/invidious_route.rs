//! Allowlist for the shell's `invidious_get` command.
//!
//! The renderer names a route (`search?q=...`, `channels/<id>/videos`,
//! `playlists/<id>`, `videos/<id>`, plus the older `popular` and
//! `search/suggestions`); anything else is rejected here instead of
//! being forwarded to the instance. Pure `std` so the validation can
//! be unit-tested without the platform webview libraries.

/// A validated Invidious request. Search fields already hold the
/// values `InvidiousClient::get_search_results` expects.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Route {
    Popular,
    Suggestions {
        query: String,
    },
    Search {
        query: String,
        page: u32,
        prioritize: String,
        time: String,
        duration: String,
        result_type: String,
        features: Vec<String>,
    },
    Video {
        id: String,
    },
    Channel {
        id: String,
    },
    ChannelTab {
        id: String,
        tab: Tab,
        continuation: Option<String>,
        sort_by: Option<String>,
    },
    Playlist {
        id: String,
        page: Option<u32>,
    },
    ChannelSearch {
        id: String,
        query: String,
        page: u32,
    },
    Comments {
        id: String,
        continuation: Option<String>,
        sort_newest: bool,
    },
    Hashtag {
        tag: String,
        page: u32,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Videos,
    Shorts,
    Streams,
    Playlists,
    Community,
}

const MAX_QUERY_CHARS: usize = 500;
const MAX_CONTINUATION_LEN: usize = 512;

/// Parses `path` (with an optional `?key=value&...` suffix) and the
/// separate `query` argument (the search text for `search` and
/// `search/suggestions` when `q` is not in the path).
pub fn parse_route(path: Option<&str>, query: Option<&str>) -> Result<Route, String> {
    if let Some(query) = query {
        check_text(query)?;
    }
    let raw = path.unwrap_or("popular");
    check_text(raw)?;
    if raw.contains('\\') || raw.contains('#') {
        return Err(format!("unsupported Invidious path: {raw}"));
    }
    let (path_part, params) = match raw.split_once('?') {
        Some((path_part, query_string)) => (path_part, parse_params(query_string)?),
        None => (raw, Vec::new()),
    };
    // At most one leading and one trailing slash; `//host/...` keeps an
    // empty first segment and is rejected below, as is any `://`.
    let trimmed = path_part
        .strip_prefix('/')
        .unwrap_or(path_part)
        .strip_suffix('/')
        .unwrap_or_else(|| path_part.strip_prefix('/').unwrap_or(path_part));
    let segments: Vec<&str> = trimmed.split('/').collect();
    let params = Params(params);

    let route = match segments.as_slice() {
        ["popular"] => {
            params.only(&[])?;
            Route::Popular
        }
        ["search", "suggestions"] => {
            params.only(&["q"])?;
            Route::Suggestions {
                query: search_text(&params, query)?,
            }
        }
        ["search"] => {
            params.only(&["q", "page", "sort", "date", "duration", "type", "features"])?;
            Route::Search {
                query: search_text(&params, query)?,
                page: params.page()?.unwrap_or(1),
                prioritize: match params.choice(
                    "sort",
                    &["relevance", "rating", "upload_date", "view_count", "views"],
                )? {
                    Some("views") => "popularity".to_string(),
                    Some(sort) => sort.to_string(),
                    None => "relevance".to_string(),
                },
                time: params
                    .choice("date", &["hour", "today", "week", "month", "year"])?
                    .unwrap_or_default()
                    .to_string(),
                duration: match params.choice(
                    "duration",
                    &[
                        "short",
                        "medium",
                        "long",
                        "under_three_mins",
                        "three_to_twenty_mins",
                        "over_twenty_mins",
                    ],
                )? {
                    Some("short") => "under_three_mins".to_string(),
                    Some("medium") => "three_to_twenty_mins".to_string(),
                    Some("long") => "over_twenty_mins".to_string(),
                    Some(duration) => duration.to_string(),
                    None => String::new(),
                },
                result_type: params
                    .choice(
                        "type",
                        &["all", "video", "playlist", "channel", "movie", "show"],
                    )?
                    .unwrap_or("all")
                    .to_string(),
                features: params.features()?,
            }
        }
        ["videos", id] => {
            params.only(&[])?;
            Route::Video {
                id: check_id(id, 64)?,
            }
        }
        ["channels", id] => {
            params.only(&[])?;
            Route::Channel {
                id: check_id(id, 64)?,
            }
        }
        ["channels", id, "search"] => {
            params.only(&["q", "page"])?;
            Route::ChannelSearch {
                id: check_id(id, 64)?,
                query: search_text(&params, query)?,
                page: params.page()?.unwrap_or(1),
            }
        }
        ["channels", id, tab] => {
            let tab = match *tab {
                "videos" => Tab::Videos,
                "shorts" => Tab::Shorts,
                "streams" | "live" => Tab::Streams,
                "playlists" => Tab::Playlists,
                "community" => Tab::Community,
                _ => return Err(format!("unsupported Invidious path: {raw}")),
            };
            if tab == Tab::Community {
                params.only(&["continuation"])?;
            } else {
                params.only(&["continuation", "sort_by"])?;
            }
            Route::ChannelTab {
                id: check_id(id, 64)?,
                tab,
                continuation: params.continuation()?,
                sort_by: params
                    .choice("sort_by", &["newest", "oldest", "popular"])?
                    .map(str::to_string),
            }
        }
        ["comments", id] => {
            params.only(&["continuation", "sort_by"])?;
            Route::Comments {
                id: check_id(id, 64)?,
                continuation: params.continuation()?,
                sort_newest: match params.choice("sort_by", &["new", "top"])? {
                    Some("top") => false,
                    _ => true,
                },
            }
        }
        ["hashtag", tag] => {
            params.only(&["page"])?;
            Route::Hashtag {
                tag: check_hashtag(tag)?,
                page: params.page()?.unwrap_or(1),
            }
        }
        ["playlists", id] => {
            params.only(&["page"])?;
            Route::Playlist {
                id: check_id(id, 128)?,
                page: params.page()?,
            }
        }
        _ => return Err(format!("unsupported Invidious path: {raw}")),
    };
    // The separate query argument only means something for search text.
    if query.is_some()
        && !matches!(
            route,
            Route::Search { .. } | Route::Suggestions { .. } | Route::ChannelSearch { .. }
        )
    {
        return Err("query is only supported for search".to_string());
    }
    Ok(route)
}

/// Validates the instance base URL: http(s), a host, no userinfo,
/// query, fragment, whitespace, or `..` path segment. A path prefix
/// (instance served under a subpath) stays allowed. The scheme is
/// case-insensitive (as in URLs) and returned lowercased.
pub fn check_instance(instance: &str) -> Result<String, String> {
    let instance = instance.trim().trim_end_matches('/');
    check_text(instance)?;
    let (scheme, rest) = ["https://", "http://"]
        .into_iter()
        .find_map(|scheme| {
            instance
                .get(..scheme.len())
                .filter(|head| head.eq_ignore_ascii_case(scheme))
                .map(|_| (scheme, &instance[scheme.len()..]))
        })
        .ok_or_else(|| format!("invalid Invidious instance: {instance}"))?;
    let (authority, path) = match rest.split_once('/') {
        Some((authority, path)) => (authority, path),
        None => (rest, ""),
    };
    if authority.is_empty()
        || authority.contains('@')
        || instance.contains(['?', '#', '\\'])
        || instance.chars().any(char::is_whitespace)
        || !valid_authority(authority)
        || path.split('/').any(|segment| {
            // Percent-encoded dot segments normalize to `.`/`..`
            // in URL parsers, and an encoded slash splits a segment
            // the same way, so both escape the path prefix.
            let lower = segment.to_ascii_lowercase();
            matches!(
                lower.as_str(),
                "." | ".." | "%2e" | "%2e%2e" | ".%2e" | "%2e."
            ) || lower.contains("%2f")
                || lower.contains("%5c")
                || (segment.is_empty() && !path.is_empty())
        })
    {
        return Err(format!("invalid Invidious instance: {instance}"));
    }
    Ok(format!("{scheme}{rest}"))
}

/// `host`, `host:port`, `[ipv6]`, or `[ipv6]:port` with a plain
/// host name or address: no percent escapes or other characters a
/// URL parser might reinterpret as a different host.
fn valid_authority(authority: &str) -> bool {
    let (host, port) = if let Some(rest) = authority.strip_prefix('[') {
        match rest.split_once(']') {
            Some((host, "")) => (host, None),
            Some((host, tail)) => match tail.strip_prefix(':') {
                Some(port) => (host, Some(port)),
                None => return false,
            },
            None => return false,
        }
    } else {
        match authority.rsplit_once(':') {
            Some((host, port)) => (host, Some(port)),
            None => (authority, None),
        }
    };
    let host_ok = if host.contains(':') {
        host.chars()
            .all(|c| c.is_ascii_hexdigit() || c == ':' || c == '.')
    } else {
        !host.is_empty()
            && host
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
    };
    let port_ok = port.is_none_or(|port| {
        !port.is_empty()
            && port.len() <= 5
            && port.bytes().all(|b| b.is_ascii_digit())
            && port.parse::<u16>().is_ok_and(|port| port != 0)
    });
    host_ok && port_ok
}

fn check_text(text: &str) -> Result<(), String> {
    if text.chars().any(char::is_control) {
        return Err("control characters are not allowed".to_string());
    }
    Ok(())
}

/// YouTube ids (video, channel, playlist) are `[A-Za-z0-9_-]`; that
/// alone excludes `..`, `/`, `%`, `:`, and every scheme/host trick.
fn check_id(id: &str, max_len: usize) -> Result<String, String> {
    if id.is_empty()
        || id.len() > max_len
        || !id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err(format!("invalid Invidious id: {id}"));
    }
    Ok(id.to_string())
}

fn check_hashtag(tag: &str) -> Result<String, String> {
    let tag = decode(tag)?.trim().trim_start_matches('#').to_lowercase();
    // The tag is interpolated into the request path unencoded, so
    // `.`/`..` would traverse out of the hashtag route and
    // `?`/`#`/`&`/`=`/`%` would break into the query or fragment.
    if tag.is_empty()
        || tag == "."
        || tag == ".."
        || tag.chars().count() > 100
        || tag.chars().any(|c| {
            c.is_control()
                || c.is_whitespace()
                || matches!(c, '/' | '\\' | '?' | '#' | '&' | '=' | '%')
        })
    {
        return Err("invalid hashtag".to_string());
    }
    Ok(tag)
}

fn check_query_text(query: &str) -> Result<String, String> {
    check_text(query)?;
    let query = query.trim();
    if query.is_empty() || query.chars().count() > MAX_QUERY_CHARS {
        return Err("query must be 1 to 500 characters".to_string());
    }
    Ok(query.to_string())
}

fn search_text(params: &Params, query: Option<&str>) -> Result<String, String> {
    let from_path = params.get("q");
    let text = match (from_path, query) {
        (Some(a), Some(b)) if a != b => {
            return Err("conflicting query values".to_string());
        }
        (Some(a), _) => a,
        (None, Some(b)) => b,
        (None, None) => return Err("query is required for search".to_string()),
    };
    check_query_text(text)
}

/// Decoded `key=value` pairs; duplicate keys are rejected.
struct Params(Vec<(String, String)>);

impl Params {
    fn get(&self, key: &str) -> Option<&str> {
        self.0
            .iter()
            .find(|(name, _)| name == key)
            .map(|(_, value)| value.as_str())
    }

    /// Rejects parameters outside `allowed` for this route.
    fn only(&self, allowed: &[&str]) -> Result<(), String> {
        for (name, _) in &self.0 {
            if !allowed.contains(&name.as_str()) {
                return Err(format!("unsupported Invidious parameter: {name}"));
            }
        }
        Ok(())
    }

    fn choice(&self, key: &str, allowed: &[&str]) -> Result<Option<&str>, String> {
        match self.get(key) {
            None => Ok(None),
            Some(value) if allowed.contains(&value) => Ok(Some(value)),
            Some(value) => Err(format!("unsupported {key} value: {value}")),
        }
    }

    fn page(&self) -> Result<Option<u32>, String> {
        match self.get("page") {
            None => Ok(None),
            Some(value)
                if !value.is_empty()
                    && value.len() <= 4
                    && value.bytes().all(|b| b.is_ascii_digit()) =>
            {
                let page: u32 = value.parse().map_err(|_| "invalid page".to_string())?;
                if page == 0 {
                    return Err("page must start at 1".to_string());
                }
                Ok(Some(page))
            }
            Some(_) => Err("invalid page".to_string()),
        }
    }

    fn features(&self) -> Result<Vec<String>, String> {
        const ALLOWED: &[&str] = &[
            "hd",
            "subtitles",
            "creative_commons",
            "3d",
            "live",
            "4k",
            "360",
            "location",
            "hdr",
            "vr180",
        ];
        match self.get("features") {
            None | Some("") => Ok(Vec::new()),
            Some(value) => value
                .split(',')
                .map(|feature| {
                    if ALLOWED.contains(&feature) {
                        Ok(feature.to_string())
                    } else {
                        Err(format!("unsupported features value: {feature}"))
                    }
                })
                .collect(),
        }
    }

    fn continuation(&self) -> Result<Option<String>, String> {
        match self.get("continuation") {
            None => Ok(None),
            Some("") => Ok(None),
            // Tokens are base64-shaped and can carry `/` and `+`
            // (the web renderer percent-encodes them into the path,
            // e.g. `tok%2F1%2B2%3D`); the net client re-encodes the
            // token as a query value, so neither can escape the route.
            Some(value)
                if value.len() <= MAX_CONTINUATION_LEN
                    && !value.contains("..")
                    && value.chars().all(|c| {
                        c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '=' | '.' | '/' | '+')
                    }) =>
            {
                Ok(Some(value.to_string()))
            }
            Some(_) => Err("invalid continuation".to_string()),
        }
    }
}

fn parse_params(query_string: &str) -> Result<Vec<(String, String)>, String> {
    let mut params: Vec<(String, String)> = Vec::new();
    if query_string.is_empty() {
        return Ok(params);
    }
    for pair in query_string.split('&') {
        let (key, value) = pair
            .split_once('=')
            .ok_or_else(|| format!("unsupported Invidious parameter: {pair}"))?;
        let key = decode(key)?;
        let value = decode(value)?;
        check_text(&key)?;
        check_text(&value)?;
        if params.iter().any(|(name, _)| *name == key) {
            return Err(format!("duplicate Invidious parameter: {key}"));
        }
        params.push((key, value));
    }
    Ok(params)
}

/// `application/x-www-form-urlencoded` decoding: `+` is a space,
/// `%XX` a byte; invalid escapes and non-UTF-8 are rejected.
fn decode(value: &str) -> Result<String, String> {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'+' => out.push(b' '),
            b'%' => {
                let hex = bytes
                    .get(index + 1..index + 3)
                    .ok_or("invalid percent escape")?;
                let hex = std::str::from_utf8(hex).map_err(|_| "invalid percent escape")?;
                out.push(u8::from_str_radix(hex, 16).map_err(|_| "invalid percent escape")?);
                index += 2;
            }
            byte => out.push(byte),
        }
        index += 1;
    }
    String::from_utf8(out).map_err(|_| "parameter is not valid UTF-8".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_allowlisted_routes() {
        assert_eq!(parse_route(None, None), Ok(Route::Popular));
        assert_eq!(parse_route(Some("popular"), None), Ok(Route::Popular));
        assert_eq!(
            parse_route(Some("videos/dQw4w9WgXcQ"), None),
            Ok(Route::Video {
                id: "dQw4w9WgXcQ".to_string()
            })
        );
        assert_eq!(
            parse_route(Some("/channels/UCabc-123_x/"), None),
            Ok(Route::Channel {
                id: "UCabc-123_x".to_string()
            })
        );
        for (name, tab) in [
            ("videos", Tab::Videos),
            ("shorts", Tab::Shorts),
            ("streams", Tab::Streams),
            ("live", Tab::Streams),
            ("playlists", Tab::Playlists),
        ] {
            assert_eq!(
                parse_route(
                    Some(&format!("channels/UCabc/{name}?sort_by=popular")),
                    None
                ),
                Ok(Route::ChannelTab {
                    id: "UCabc".to_string(),
                    tab,
                    continuation: None,
                    sort_by: Some("popular".to_string()),
                })
            );
        }
        assert_eq!(
            parse_route(Some("playlists/PLabc123?page=2"), None),
            Ok(Route::Playlist {
                id: "PLabc123".to_string(),
                page: Some(2)
            })
        );
        assert_eq!(
            parse_route(Some("channels/UCabc/community?continuation=tok_1"), None),
            Ok(Route::ChannelTab {
                id: "UCabc".to_string(),
                tab: Tab::Community,
                continuation: Some("tok_1".to_string()),
                sort_by: None,
            })
        );
        assert_eq!(
            parse_route(Some("channels/UCabc/search?q=lofi+beats&page=2"), None),
            Ok(Route::ChannelSearch {
                id: "UCabc".to_string(),
                query: "lofi beats".to_string(),
                page: 2,
            })
        );
        assert_eq!(
            parse_route(Some("comments/abc123?continuation=&sort_by=top"), None),
            Ok(Route::Comments {
                id: "abc123".to_string(),
                continuation: None,
                sort_newest: false,
            })
        );
        assert_eq!(
            parse_route(Some("hashtag/RustLang?page=3"), None),
            Ok(Route::Hashtag {
                tag: "rustlang".to_string(),
                page: 3,
            })
        );
        assert_eq!(
            parse_route(Some("search/suggestions"), Some("lofi")),
            Ok(Route::Suggestions {
                query: "lofi".to_string()
            })
        );
    }

    #[test]
    fn accepts_search_with_filters() {
        assert_eq!(
            parse_route(
                Some("search?q=lofi+beats%20mix&page=2&sort=views&date=week&duration=short&type=video&features=hd,subtitles"),
                None
            ),
            Ok(Route::Search {
                query: "lofi beats mix".to_string(),
                page: 2,
                prioritize: "popularity".to_string(),
                time: "week".to_string(),
                duration: "under_three_mins".to_string(),
                result_type: "video".to_string(),
                features: vec!["hd".to_string(), "subtitles".to_string()],
            })
        );
        // Query argument form, defaults for the rest.
        assert_eq!(
            parse_route(Some("search"), Some("kucing")),
            Ok(Route::Search {
                query: "kucing".to_string(),
                page: 1,
                prioritize: "relevance".to_string(),
                time: String::new(),
                duration: String::new(),
                result_type: "all".to_string(),
                features: Vec::new(),
            })
        );
        assert!(matches!(
            parse_route(
                Some("channels/UCabc/videos?continuation=abc-DEF_123="),
                None
            ),
            Ok(Route::ChannelTab {
                continuation: Some(_),
                ..
            })
        ));
        // Base64-shaped tokens carry `/` and `+`; the web renderer
        // percent-encodes them (`tok%2F1%2B2%3D`) and the shell
        // must accept what the web build already sends.
        assert_eq!(
            parse_route(
                Some("channels/UCabc/videos?continuation=tok%2F1%2B2%3D"),
                None
            ),
            Ok(Route::ChannelTab {
                id: "UCabc".to_string(),
                tab: Tab::Videos,
                continuation: Some("tok/1+2=".to_string()),
                sort_by: None,
            })
        );
        assert_eq!(
            parse_route(Some("comments/abc123?continuation=tok%2F1"), None),
            Ok(Route::Comments {
                id: "abc123".to_string(),
                continuation: Some("tok/1".to_string()),
                sort_newest: true,
            })
        );
    }

    #[test]
    fn rejects_escapes_and_other_hosts() {
        for path in [
            "../videos/abc",
            "videos/../channels/UCabc",
            "videos/%2e%2e%2fchannels",
            "channels/..%2f..%2fetc",
            "https://evil.example/videos/abc",
            "//evil.example/videos/abc",
            "videos/https://evil.example",
            "channels/UCabc/../../playlists/PLabc",
            "videos/abc\\def",
            "videos/abc#fragment",
            "videos/",
            "videos",
            "channels/",
            "playlists",
            "trending",
            "",
            "search",
            "search?q=",
            "search?q=%00",
            "search?q=ok&q=again",
            "search?q=ok&page=0",
            "search?q=ok&page=-1",
            "search?q=ok&sort=random",
            "search?q=ok&fields=title",
            "videos/abc?fields=title",
            "channels/UCabc/videos?continuation=../x",
            "channels/UCabc/videos?sort_by=random",
            "playlists/PLabc?page=10000",
            // The hashtag is interpolated into the path unencoded.
            "hashtag/..",
            "hashtag/.",
            "hashtag/%2e%2e",
            "hashtag/a%3fadmin%3d1",
            "hashtag/a%23frag",
            "hashtag/a%26b",
        ] {
            assert!(parse_route(Some(path), None).is_err(), "accepted {path:?}");
        }
        assert!(parse_route(Some("videos/abc"), Some("query")).is_err());
        assert!(parse_route(Some("search?q=a"), Some("b")).is_err());
        assert!(parse_route(Some("search"), Some("bad\u{7}query")).is_err());
        assert!(parse_route(Some("videos/abc\u{1f}"), None).is_err());
    }

    #[test]
    fn instance_validation() {
        assert_eq!(
            check_instance("https://invidious.example/"),
            Ok("https://invidious.example".to_string())
        );
        assert_eq!(
            check_instance("http://localhost:3000/invidious"),
            Ok("http://localhost:3000/invidious".to_string())
        );
        // URL schemes are case-insensitive; a user-typed instance
        // must not fail for capitalization alone.
        assert_eq!(
            check_instance("HTTPS://invidious.example"),
            Ok("https://invidious.example".to_string())
        );
        for instance in [
            "invidious.example",
            "ftp://invidious.example",
            "https://",
            "https://user@invidious.example",
            "https://invidious.example?x=1",
            "https://invidious.example#frag",
            "https://invidious.example/../etc",
            "https://invidious.example/%2e%2e/etc",
            "https://invidious.example/a%2fb",
            "https://invidious .example",
            "https://invidious%2eexample",
            "https://invidious.example:99999",
            "https://invidious.example:0",
            "https://[::1",
            "javascript:alert(1)",
        ] {
            assert!(check_instance(instance).is_err(), "accepted {instance:?}");
        }
    }
}

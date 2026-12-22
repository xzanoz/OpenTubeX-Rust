//! Port of the pure decisions in `src/main/tabs/tabRoutes.js`.
//!
//! Caller boundary: Electron's app name and the internal-route title
//! lookups (`getFixedInternalRouteTitle`, `getRouteDerivedTitle` in
//! `src/internalRoutes.js`) stay with the caller, which passes their
//! answers in. Query and params keep their entry order, as a
//! JavaScript object's entries do for string keys. No JavaScript unit
//! test covers this module directly, so the tests follow the source
//! branches.

/// How many back/forward history entries persist per tab.
pub const MAX_PERSISTED_NAV_HISTORY_ENTRIES: usize = 25;

/// The query key a live stream the app opened on its own carries
/// (`TWITCH_LIVE_AUTOPLAY_QUERY` in `src/twitchUrls.js`).
pub const TWITCH_LIVE_AUTOPLAY_QUERY: &str = "liveAutoplay";

/// A normalized query or params value: a scalar, or the list a
/// repeated key collects into.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum QueryValue {
    Single(String),
    Multiple(Vec<String>),
}

/// A query or params value as the renderer or a persisted session
/// hands it over, before normalization: missing (`null` or
/// `undefined`, as Vue Router reads a bare key), a scalar already
/// stringified by the caller, or a list whose missing items drop
/// out.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RawValue {
    Missing,
    Single(String),
    Multiple(Vec<Option<String>>),
}

/// A normalized tab route.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Route {
    pub name: Option<String>,
    pub path: String,
    pub params: Vec<(String, QueryValue)>,
    pub query: Vec<(String, QueryValue)>,
    pub hash: String,
    pub full_path: String,
}

/// `normalizeRoutePath`: an empty or non-string route is the root,
/// and a route without its leading slash gains one. The route is
/// otherwise kept as written, spaces included.
pub fn normalize_route_path(route: Option<&str>) -> String {
    match route {
        Some(route) if !route.trim().is_empty() => {
            if route.starts_with('/') {
                route.to_string()
            } else {
                format!("/{route}")
            }
        }
        _ => "/".to_string(),
    }
}

fn normalize_query(entries: Vec<(String, RawValue)>) -> Vec<(String, QueryValue)> {
    entries
        .into_iter()
        .filter_map(|(key, value)| match value {
            RawValue::Missing => None,
            RawValue::Single(value) => Some((key, QueryValue::Single(value))),
            RawValue::Multiple(items) => Some((
                key,
                QueryValue::Multiple(items.into_iter().flatten().collect()),
            )),
        })
        .collect()
}

/// `URLSearchParams` serialization of one key or value: the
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

/// `normalizeRoute`: fills the defaults of a renderer-provided or
/// persisted route and builds its `fullPath` from the path, the
/// encoded query, and the hash.
pub fn normalize_route(
    name: Option<&str>,
    path: Option<&str>,
    params: Vec<(String, RawValue)>,
    query: Vec<(String, RawValue)>,
    hash: Option<&str>,
) -> Route {
    let path = normalize_route_path(path);
    let query = normalize_query(query);
    let hash = hash.unwrap_or_default().to_string();
    let mut search = String::new();
    for (key, value) in &query {
        let items: &[String] = match value {
            QueryValue::Single(value) => std::slice::from_ref(value),
            QueryValue::Multiple(items) => items,
        };
        for item in items {
            if !search.is_empty() {
                search.push('&');
            }
            search.push_str(&form_encode(key));
            search.push('=');
            search.push_str(&form_encode(item));
        }
    }
    let full_path = if search.is_empty() {
        format!("{path}{hash}")
    } else {
        format!("{path}?{search}{hash}")
    };
    Route {
        name: name.map(str::to_string),
        path,
        params: normalize_query(params),
        query,
        hash,
        full_path,
    }
}

/// `cloneRoute`: a route normalized again, which changes nothing but
/// the ownership.
pub fn clone_route(route: &Route) -> Route {
    let raw = |entries: &[(String, QueryValue)]| {
        entries
            .iter()
            .map(|(key, value)| {
                let value = match value {
                    QueryValue::Single(value) => RawValue::Single(value.clone()),
                    QueryValue::Multiple(items) => {
                        RawValue::Multiple(items.iter().cloned().map(Some).collect())
                    }
                };
                (key.clone(), value)
            })
            .collect()
    };
    normalize_route(
        route.name.as_deref(),
        Some(&route.path),
        raw(&route.params),
        raw(&route.query),
        Some(&route.hash),
    )
}

fn percent_decode(value: &str, plus_as_space: bool) -> String {
    let bytes = value.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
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
            b'+' if plus_as_space => {
                decoded.push(b' ');
                index += 1;
            }
            byte => {
                decoded.push(byte);
                index += 1;
            }
        }
    }
    String::from_utf8_lossy(&decoded).into_owned()
}

/// `searchParamsToQuery` over a query string the caller already cut
/// to `key=value` parts: repeated keys collect into a list, single
/// occurrences stay scalars, in first-seen key order.
fn search_params_to_query(search: &str) -> Vec<(String, RawValue)> {
    let mut query: Vec<(String, RawValue)> = Vec::new();
    for part in search.split('&') {
        if part.is_empty() {
            continue;
        }
        let (key, value) = match part.split_once('=') {
            Some((key, value)) => (key, value),
            None => (part, ""),
        };
        let key = percent_decode(key, true);
        let value = percent_decode(value, true);
        match query.iter().position(|(existing, _)| *existing == key) {
            Some(index) => match &mut query[index].1 {
                RawValue::Single(first) => {
                    let first = std::mem::take(first);
                    query[index].1 = RawValue::Multiple(vec![Some(first), Some(value)]);
                }
                RawValue::Multiple(items) => items.push(Some(value)),
                RawValue::Missing => unreachable!(),
            },
            None => query.push((key, RawValue::Single(value))),
        }
    }
    query
}

/// Whether a string parses as an absolute URL with a scheme, as
/// `new URL` requires without a base.
fn has_scheme(url: &str) -> bool {
    let mut chars = url.chars();
    match chars.next() {
        Some(first) if first.is_ascii_alphabetic() => {}
        _ => return false,
    }
    for ch in chars {
        match ch {
            ':' => return true,
            ch if ch.is_ascii_alphanumeric() || matches!(ch, '+' | '-' | '.') => {}
            _ => return false,
        }
    }
    false
}

/// `getRouteFromUrl`: the tab route a URL's hash carries, resolved
/// against the root when the hash is a relative route. Vue Router
/// reads a bare key, such as `a` in `?a&b=1`, as null, which tab
/// routes leave out rather than reading it as the empty value
/// `URLSearchParams` would. A URL that does not parse is the root.
pub fn get_route_from_url(url: &str) -> Route {
    if !has_scheme(url) {
        return normalize_route(None, Some("/"), Vec::new(), Vec::new(), None);
    }
    let raw_hash = url.split_once('#').map(|(_, hash)| hash).unwrap_or("");
    let hash_route = if raw_hash.is_empty() { "/" } else { raw_hash };
    let (before_hash, hash) = match hash_route.split_once('#') {
        Some((before, hash)) => (before, format!("#{hash}")),
        None => (hash_route, String::new()),
    };
    let (path, search) = match before_hash.split_once('?') {
        Some((path, search)) => (path, search),
        None => (before_hash, ""),
    };
    // A relative hash route resolves against the base root.
    let path = if path.is_empty() {
        "/".to_string()
    } else if path.starts_with('/') {
        path.to_string()
    } else {
        format!("/{path}")
    };
    let search = search
        .split('&')
        .filter(|part| part.contains('='))
        .collect::<Vec<_>>()
        .join("&");
    normalize_route(
        None,
        Some(&path),
        Vec::new(),
        search_params_to_query(&search),
        Some(&hash),
    )
}

/// `stripOneTimeTimestampFromUrl`: `oneTimeTimestamp` is only meant
/// to be consumed once by the Watch view. If it survives into a
/// persisted tab session, restoring the tab jumps to the stale
/// reload position instead of the newer watch progress.
pub fn strip_one_time_timestamp_from_url(url: &str) -> String {
    if !url.contains("oneTimeTimestamp=") {
        return url.to_string();
    }
    let Some(hash_index) = url.find('#') else {
        return url.to_string();
    };
    let mut route = get_route_from_url(url);
    let before = route.query.len();
    route.query.retain(|(key, _)| key != "oneTimeTimestamp");
    if route.query.len() == before {
        return url.to_string();
    }
    let query = route
        .query
        .iter()
        .map(|(key, value)| {
            let value = match value {
                QueryValue::Single(value) => RawValue::Single(value.clone()),
                QueryValue::Multiple(items) => {
                    RawValue::Multiple(items.iter().cloned().map(Some).collect())
                }
            };
            (key.clone(), value)
        })
        .collect();
    let normalized = normalize_route(
        route.name.as_deref(),
        Some(&route.path),
        Vec::new(),
        query,
        Some(&route.hash),
    );
    format!("{}#{}", &url[..hash_index], normalized.full_path)
}

/// Whether a tab plays a live stream that the app opened on its own,
/// which the user has not opened yet. Saved sessions, the closed
/// tabs, and other devices leave it out, as the app opens the stream
/// again while it is live. The caller passes the tab route's query
/// keys.
pub fn is_live_autoplay_tab(query_keys: &[&str]) -> bool {
    query_keys.contains(&TWITCH_LIVE_AUTOPLAY_QUERY)
}

/// A YouTube video ID, without anything around it (`isVideoId` in
/// `src/sharedUtils.js`).
pub fn is_video_id(value: Option<&str>) -> bool {
    value.is_some_and(|value| {
        value.len() == 11
            && value
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
    })
}

/// The first path segment after `prefix`, up to the next `/`, `?`,
/// or `#`, as the source's `[^/?#]+` capture reads it.
fn segment_after<'a>(text: &'a str, prefix: &str) -> Option<&'a str> {
    let rest = text.strip_prefix(prefix)?;
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    if end == 0 {
        None
    } else {
        Some(&rest[..end])
    }
}

/// `getVideoIdFromUrl`: the video a URL names, from an app watch
/// route, a `v` parameter, a shorts/embed/live path, or a `youtu.be`
/// short link, in that order. Only a well-formed video ID counts.
pub fn get_video_id_from_url(url: &str) -> Option<String> {
    if !has_scheme(url) {
        return None;
    }
    let (before_hash, hash) = match url.split_once('#') {
        Some((before, hash)) => (before, hash),
        None => (url, ""),
    };
    if let Some(video_id) = segment_after(hash, "/watch/") {
        if is_video_id(Some(video_id)) {
            return Some(video_id.to_string());
        }
    }
    let (before_query, search) = match before_hash.split_once('?') {
        Some((before, search)) => (before, search),
        None => (before_hash, ""),
    };
    for part in search.split('&') {
        if let Some(value) = part.strip_prefix("v=") {
            let value = percent_decode(value, true);
            if is_video_id(Some(&value)) {
                return Some(value);
            }
            break;
        }
    }
    // The pathname and hostname of the authority form; a URL
    // without an authority has neither to read.
    let after_scheme = before_query.split_once(':').map(|(_, rest)| rest)?;
    let authority_and_path = after_scheme.strip_prefix("//")?;
    let (authority, path) = match authority_and_path.find('/') {
        Some(index) => (&authority_and_path[..index], &authority_and_path[index..]),
        None => (authority_and_path, "/"),
    };
    let hostname = authority
        .rsplit('@')
        .next()
        .unwrap_or(authority)
        .split(':')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    for prefix in ["/shorts/", "/embed/", "/live/"] {
        if let Some(video_id) = segment_after(path, prefix) {
            if is_video_id(Some(video_id)) {
                return Some(video_id.to_string());
            }
        }
    }
    if hostname == "youtu.be" {
        if let Some(video_id) = segment_after(path, "/") {
            if is_video_id(Some(video_id)) {
                return Some(video_id.to_string());
            }
        }
    }
    None
}

/// `formatDefaultTabTitle`: a fixed internal title, else the title
/// the route itself derives, else the route's full path. The caller
/// looks the first two up for the route's path.
pub fn format_default_tab_title(
    url: &str,
    fixed_title: Option<&str>,
    derived_title: Option<&str>,
) -> String {
    if let Some(title) = fixed_title {
        return title.to_string();
    }
    if let Some(title) = derived_title {
        return title.to_string();
    }
    get_route_from_url(url).full_path
}

/// `formatWindowTitle`: the page title and the app name, or the app
/// name alone while the page has no title.
pub fn format_window_title(title: &str, app_name: &str) -> String {
    if title.is_empty() {
        app_name.to_string()
    } else {
        format!("{title} - {app_name}")
    }
}

/// `resolveTabTitle`: a page without a title yet keeps the one the
/// tab already has. A non-string new title (`None`) also keeps it.
pub fn resolve_tab_title(current_title: Option<&str>, new_title: Option<&str>) -> String {
    let Some(new_title) = new_title else {
        return current_title.unwrap_or_default().to_string();
    };
    if new_title.trim().is_empty() && current_title.is_some_and(|title| !title.trim().is_empty()) {
        current_title.unwrap_or_default().to_string()
    } else {
        new_title.to_string()
    }
}

/// One history entry as the renderer or a persisted session hands it
/// over. An entry without a string route path is dropped; the caller
/// reports that as `route_path: None`.
#[derive(Clone, Debug, PartialEq)]
pub struct RawHistoryEntry {
    pub route_name: Option<String>,
    pub route_path: Option<String>,
    pub route_params: Vec<(String, RawValue)>,
    pub route_query: Vec<(String, RawValue)>,
    pub route_hash: Option<String>,
    pub title: Option<String>,
    pub title_pending: bool,
    pub scroll_left: Option<f64>,
    pub scroll_top: Option<f64>,
}

/// One sanitized history entry.
#[derive(Clone, Debug, PartialEq)]
pub struct NavigationHistoryEntry {
    pub route: Route,
    pub title: String,
    pub title_pending: bool,
    pub scroll_left: f64,
    pub scroll_top: f64,
}

/// `sanitizeNavigationHistory`: validates and normalizes a
/// renderer-provided or persisted back/forward history so only
/// well-formed entries reach the session store and state broadcasts.
/// `oneTimeTimestamp` does not survive persistence. The history keeps
/// its newest [`MAX_PERSISTED_NAV_HISTORY_ENTRIES`] entries, and the
/// index shifts by however many were dropped; a non-integer index
/// lands on the newest entry. Returns `None` when there is nothing
/// usable to keep.
pub fn sanitize_navigation_history(
    history: Vec<RawHistoryEntry>,
    history_index: Option<f64>,
) -> Option<(Vec<NavigationHistoryEntry>, usize)> {
    if history.is_empty() {
        return None;
    }
    let entries: Vec<NavigationHistoryEntry> = history
        .into_iter()
        .filter(|entry| entry.route_path.is_some())
        .map(|entry| {
            let route = normalize_route(
                entry.route_name.as_deref(),
                entry.route_path.as_deref(),
                entry.route_params,
                entry.route_query,
                entry.route_hash.as_deref(),
            );
            // A missing title is the route's full path as first
            // normalized, oneTimeTimestamp included, as in the
            // source; the kept route drops that key and is
            // normalized once more.
            let fallback_title = route.full_path.clone();
            let mut route = route;
            route.query.retain(|(key, _)| key != "oneTimeTimestamp");
            let route = clone_route(&route);
            NavigationHistoryEntry {
                title: entry.title.unwrap_or(fallback_title),
                title_pending: entry.title_pending,
                scroll_left: entry
                    .scroll_left
                    .filter(|value| value.is_finite())
                    .unwrap_or(0.0),
                scroll_top: entry
                    .scroll_top
                    .filter(|value| value.is_finite())
                    .unwrap_or(0.0),
                route,
            }
        })
        .collect();
    if entries.is_empty() {
        return None;
    }
    let removed = entries.len() - entries.len().min(MAX_PERSISTED_NAV_HISTORY_ENTRIES);
    let capped: Vec<NavigationHistoryEntry> = entries.into_iter().skip(removed).collect();
    let index = match history_index {
        Some(index) if index.fract() == 0.0 && index.is_finite() => index as i64 - removed as i64,
        _ => capped.len() as i64 - 1,
    };
    let index = index.clamp(0, capped.len() as i64 - 1) as usize;
    Some((capped, index))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raw(path: &str) -> RawHistoryEntry {
        RawHistoryEntry {
            route_name: None,
            route_path: Some(path.to_string()),
            route_params: Vec::new(),
            route_query: Vec::new(),
            route_hash: None,
            title: None,
            title_pending: false,
            scroll_left: None,
            scroll_top: None,
        }
    }

    #[test]
    fn route_paths_gain_their_slash_and_empty_is_root() {
        assert_eq!(normalize_route_path(Some("/watch")), "/watch");
        assert_eq!(normalize_route_path(Some("watch")), "/watch");
        assert_eq!(normalize_route_path(Some("")), "/");
        assert_eq!(normalize_route_path(Some("  ")), "/");
        assert_eq!(normalize_route_path(None), "/");
    }

    #[test]
    fn normalization_drops_missing_values_and_builds_the_full_path() {
        let route = normalize_route(
            Some("watch"),
            Some("watch/abc"),
            vec![("id".into(), RawValue::Single("abc".into()))],
            vec![
                ("t".into(), RawValue::Single("1 2".into())),
                ("bare".into(), RawValue::Missing),
                (
                    "list".into(),
                    RawValue::Multiple(vec![Some("a".into()), None, Some("b&c".into())]),
                ),
            ],
            Some("#chapter"),
        );
        assert_eq!(route.name.as_deref(), Some("watch"));
        assert_eq!(route.path, "/watch/abc");
        assert_eq!(
            route.full_path,
            "/watch/abc?t=1+2&list=a&list=b%26c#chapter"
        );
        assert_eq!(clone_route(&route), route);
        // No query, no question mark.
        let plain = normalize_route(None, None, Vec::new(), Vec::new(), None);
        assert_eq!(plain.full_path, "/");
        assert_eq!(plain.name, None);
    }

    #[test]
    fn the_route_comes_from_the_hash() {
        let route = get_route_from_url("file:///app/index.html#/watch/abc?t=10&bare&list=a&list=b");
        assert_eq!(route.path, "/watch/abc");
        assert_eq!(route.full_path, "/watch/abc?t=10&list=a&list=b");
        // A relative hash route resolves against the root, and a
        // nested hash is the route's hash.
        let route = get_route_from_url("https://example.com/#/settings#general");
        assert_eq!(route.path, "/settings");
        assert_eq!(route.hash, "#general");
        // No hash, and an unparseable URL, are the root.
        assert_eq!(get_route_from_url("https://example.com/watch").path, "/");
        assert_eq!(get_route_from_url("not a url").path, "/");
        assert_eq!(get_route_from_url("/watch/abc").path, "/");
    }

    #[test]
    fn one_time_timestamps_do_not_survive() {
        assert_eq!(
            strip_one_time_timestamp_from_url(
                "file:///app/index.html#/watch/abc?oneTimeTimestamp=123&t=10"
            ),
            "file:///app/index.html#/watch/abc?t=10"
        );
        assert_eq!(
            strip_one_time_timestamp_from_url("file:///app/index.html#/watch/abc?t=10"),
            "file:///app/index.html#/watch/abc?t=10"
        );
        // Without a hash there is no route to strip it from.
        assert_eq!(
            strip_one_time_timestamp_from_url("https://example.com/?oneTimeTimestamp=123"),
            "https://example.com/?oneTimeTimestamp=123"
        );
        // Named only in the path, it is not the query key.
        assert_eq!(
            strip_one_time_timestamp_from_url("file:///app/index.html#/oneTimeTimestamp=123"),
            "file:///app/index.html#/oneTimeTimestamp=123"
        );
    }

    #[test]
    fn live_autoplay_tabs_carry_their_query_key() {
        assert!(is_live_autoplay_tab(&["liveAutoplay"]));
        assert!(!is_live_autoplay_tab(&["t"]));
        assert!(!is_live_autoplay_tab(&[]));
    }

    #[test]
    fn video_ids_come_from_every_url_shape() {
        let id = "dQw4w9WgXcQ";
        assert_eq!(
            get_video_id_from_url(&format!("file:///app/index.html#/watch/{id}")),
            Some(id.to_string())
        );
        assert_eq!(
            get_video_id_from_url(&format!("https://www.youtube.com/watch?v={id}&t=10")),
            Some(id.to_string())
        );
        for shape in ["shorts", "embed", "live"] {
            assert_eq!(
                get_video_id_from_url(&format!("https://www.youtube.com/{shape}/{id}")),
                Some(id.to_string())
            );
        }
        assert_eq!(
            get_video_id_from_url(&format!("https://youtu.be/{id}?t=10")),
            Some(id.to_string())
        );
        // The app route wins over a v parameter.
        assert_eq!(
            get_video_id_from_url(&format!("https://example.com/?v=aaaaaaaaaaa#/watch/{id}")),
            Some(id.to_string())
        );
        // Malformed ids and foreign paths name no video.
        assert_eq!(get_video_id_from_url("https://youtu.be/short"), None);
        assert_eq!(
            get_video_id_from_url("https://www.youtube.com/watch?v=short"),
            None
        );
        assert_eq!(get_video_id_from_url("not a url"), None);
        assert!(is_video_id(Some(id)));
        assert!(!is_video_id(Some("dQw4w9WgXc")));
        assert!(!is_video_id(None));
    }

    #[test]
    fn titles_fall_back_in_order() {
        assert_eq!(
            format_default_tab_title("file:///app/#/settings", Some("Settings"), Some("Other")),
            "Settings"
        );
        assert_eq!(
            format_default_tab_title("file:///app/#/settings", None, Some("Settings")),
            "Settings"
        );
        assert_eq!(
            format_default_tab_title("file:///app/#/settings", None, None),
            "/settings"
        );
        assert_eq!(
            format_window_title("Video", "OpenTubeX"),
            "Video - OpenTubeX"
        );
        assert_eq!(format_window_title("", "OpenTubeX"), "OpenTubeX");
        assert_eq!(resolve_tab_title(Some("Old"), Some("New")), "New");
        assert_eq!(resolve_tab_title(Some("Old"), Some("  ")), "Old");
        assert_eq!(resolve_tab_title(Some("Old"), None), "Old");
        assert_eq!(resolve_tab_title(None, Some("")), "");
        assert_eq!(resolve_tab_title(None, None), "");
    }

    #[test]
    fn history_is_sanitized_and_capped() {
        assert_eq!(sanitize_navigation_history(Vec::new(), Some(0.0)), None);
        let mut no_path = raw("/watch");
        no_path.route_path = None;
        assert_eq!(sanitize_navigation_history(vec![no_path], Some(0.0)), None);

        let mut entry = raw("watch/abc");
        entry.route_query = vec![
            ("oneTimeTimestamp".into(), RawValue::Single("123".into())),
            ("t".into(), RawValue::Single("10".into())),
        ];
        entry.scroll_left = Some(f64::NAN);
        entry.scroll_top = Some(42.0);
        let (entries, index) = sanitize_navigation_history(vec![entry], Some(0.0)).unwrap();
        assert_eq!(index, 0);
        assert_eq!(entries[0].route.full_path, "/watch/abc?t=10");
        // A missing title is the full path as first normalized,
        // oneTimeTimestamp included, as in the source.
        assert_eq!(entries[0].title, "/watch/abc?oneTimeTimestamp=123&t=10");
        assert_eq!(entries[0].scroll_left, 0.0);
        assert_eq!(entries[0].scroll_top, 42.0);

        // The cap drops the oldest and shifts the index with them.
        let history: Vec<RawHistoryEntry> = (0..30).map(|n| raw(&format!("/page/{n}"))).collect();
        let (entries, index) = sanitize_navigation_history(history, Some(29.0)).unwrap();
        assert_eq!(entries.len(), MAX_PERSISTED_NAV_HISTORY_ENTRIES);
        assert_eq!(entries[0].route.path, "/page/5");
        assert_eq!(index, 24);
        // A non-integer index lands on the newest entry, and an
        // out-of-range one clamps.
        let history: Vec<RawHistoryEntry> = (0..3).map(|n| raw(&format!("/page/{n}"))).collect();
        assert_eq!(
            sanitize_navigation_history(history.clone(), Some(1.5))
                .unwrap()
                .1,
            2
        );
        assert_eq!(
            sanitize_navigation_history(history.clone(), None)
                .unwrap()
                .1,
            2
        );
        assert_eq!(
            sanitize_navigation_history(history, Some(-4.0)).unwrap().1,
            0
        );
    }
}

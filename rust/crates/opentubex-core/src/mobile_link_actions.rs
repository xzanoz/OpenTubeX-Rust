//! Port of `src/renderer/helpers/mobileLinkActions.js`, with the two
//! `share.js` helpers it uses (`isShareableOpenTubeXRoute` and the YouTube
//! side of `transformOpenTubeXRouteUrl`) inlined, since `share.js` has no
//! Rust port yet.
//! The unit tests below mirror `tests/unit/mobile-link-actions.test.mjs`.

pub fn resolve_external_link_action(external_link_handling: &str) -> &'static str {
    match external_link_handling {
        "doNothing" => "disabled",
        "openLinkAfterPrompt" => "prompt",
        _ => "open",
    }
}

/// The URL copied from the mobile long-press menu. App routes use their
/// public YouTube equivalent so the clipboard never receives a file URL.
pub fn resolve_mobile_context_link_copy_url(href: &str, app_url: &str) -> Option<String> {
    let internal_prefix = format!("{app_url}#");
    if !href.starts_with(&internal_prefix) {
        return Some(href.to_string());
    }
    // new URL(href).hash.slice(1)
    let route = &href[href.find('#')? + 1..];
    if is_shareable_opentubex_route(Some(route)) {
        transform_opentubex_route_url_to_youtube(route)
    } else {
        None
    }
}

fn is_shareable_opentubex_route(route: Option<&str>) -> bool {
    let Some(route) = route.filter(|route| !route.is_empty()) else {
        return false;
    };
    ["/channel", "/watch", "/hashtag", "/post"]
        .iter()
        .any(|prefix| route.starts_with(prefix))
        || (route.starts_with("/playlist") && !route.contains("playlistType=user"))
        // Searches of other platforms have no YouTube address.
        || (route.starts_with("/search/")
            && query_param(route.split('?').nth(1), "platform").as_deref() == Some("youtube"))
}

fn transform_opentubex_route_url_to_youtube(route_with_query: &str) -> Option<String> {
    let origin = "https://www.youtube.com";
    let (path, query) = match route_with_query.split_once('?') {
        Some((path, query)) => (path, Some(query)),
        None => (route_with_query, None),
    };
    let parts: Vec<&str> = path.split('/').filter(|part| !part.is_empty()).collect();
    let route = *parts.first()?;
    let id = parts.get(1).copied().unwrap_or("undefined");
    match route {
        "playlist" => Some(format!("{origin}/playlist?list={id}")),
        "channel" => {
            let channel_url = query_param(query, "url");
            let section = parts.get(2).and_then(|tab| match *tab {
                "videos" => Some("videos"),
                "shorts" => Some("shorts"),
                "live" => Some("streams"),
                "playlists" => Some("playlists"),
                "podcasts" => Some("podcasts"),
                "courses" => Some("courses"),
                "releases" => Some("releases"),
                "community" => Some("community"),
                "about" => Some("about"),
                _ => None,
            });
            if let Some(channel_url) =
                channel_url.filter(|url| url.starts_with("https://www.youtube.com/"))
            {
                return Some(channel_url);
            }
            Some(format!(
                "{origin}/channel/{id}{}",
                section.map(|s| format!("/{s}")).unwrap_or_default()
            ))
        }
        "hashtag" => Some(format!("{origin}/hashtag/{id}")),
        "search" => {
            // Malformed escapes stay as the route has them.
            let search_query = decode_uri_component(id)
                .map(|decoded| encode_uri_component(&decoded))
                .unwrap_or_else(|| id.to_string());
            Some(format!("{origin}/results?search_query={search_query}"))
        }
        "watch" => {
            let mut url = format!("https://youtu.be/{id}");
            if let Some(query) = query {
                let mut params = Vec::new();
                if let Some(playlist_id) = query_param(Some(query), "playlistId") {
                    if query_param(Some(query), "playlistType").as_deref() != Some("user") {
                        params.push(format!("list={}", encode_form(&playlist_id)));
                    }
                }
                if let Some(timestamp) = query_param(Some(query), "timestamp") {
                    params.push(format!("t={}", encode_form(&timestamp)));
                }
                if !params.is_empty() {
                    url = format!("{url}?{}", params.join("&"));
                }
            }
            Some(url)
        }
        "post" => Some(format!("{origin}/post/{id}")),
        _ => None,
    }
}

/// `new URLSearchParams(query).get(name)`: `+` is a space, `%XX` decodes.
fn query_param(query: Option<&str>, name: &str) -> Option<String> {
    query?.split('&').find_map(|pair| {
        let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
        (decode_form(key) == name).then(|| decode_form(value))
    })
}

fn decode_form(text: &str) -> String {
    decode_uri_component(&text.replace('+', " ")).unwrap_or_else(|| text.to_string())
}

/// URLSearchParams serialization of one value.
fn encode_form(text: &str) -> String {
    let mut out = String::new();
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'*' | b'-' | b'.' | b'_' => {
                out.push(byte as char)
            }
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

fn decode_uri_component(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' {
            let hex = text.get(index + 1..index + 3)?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            index += 3;
        } else {
            out.push(bytes[index]);
            index += 1;
        }
    }
    String::from_utf8(out).ok()
}

fn encode_uri_component(text: &str) -> String {
    let mut out = String::new();
    for byte in text.bytes() {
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

#[cfg(test)]
mod tests {
    use super::*;

    const APP_URL: &str = "https://localhost/";

    #[test]
    fn copies_shareable_app_routes_as_youtube_links() {
        assert_eq!(
            resolve_mobile_context_link_copy_url(
                &format!("{APP_URL}#/watch/jNQXAC9IVRw?playlistId=PL123"),
                APP_URL
            )
            .as_deref(),
            Some("https://youtu.be/jNQXAC9IVRw?list=PL123")
        );
        assert_eq!(
            resolve_mobile_context_link_copy_url(&format!("{APP_URL}#/channel/UC123"), APP_URL)
                .as_deref(),
            Some("https://www.youtube.com/channel/UC123")
        );
    }

    #[test]
    fn preserves_external_urls_and_rejects_private_app_routes() {
        assert_eq!(
            resolve_mobile_context_link_copy_url("https://example.com/article", APP_URL).as_deref(),
            Some("https://example.com/article")
        );
        assert_eq!(
            resolve_mobile_context_link_copy_url(&format!("{APP_URL}#/history"), APP_URL),
            None
        );
    }
}

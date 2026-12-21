//! Titles for internal routes, ported from `src/internalRoutes.js`.
//! There is no dedicated JavaScript unit test for this module; the tests
//! below cover its core behavior directly.

// '/' is left out on purpose: it stands for the landing page, which users
// choose, and the app replaces it with that page's route.
const FIXED_INTERNAL_ROUTE_TITLES: [(&str, &str); 11] = [
    ("/home", "Home"),
    ("/subscriptions", "Subscriptions"),
    ("/subscribedchannels", "Channel List"),
    ("/trending", "Trending"),
    ("/popular", "Most Popular"),
    ("/userplaylists", "Playlists"),
    ("/history", "History"),
    ("/stats", "Stats"),
    ("/removed-videos", "Removed Videos"),
    ("/notes", "Notes"),
    ("/twitch", "Twitch"),
];

/// Returns the title used while a fixed internal route is loading.
/// Parameterized routes intentionally keep their URL as the placeholder.
pub fn get_fixed_internal_route_title(path: &str) -> Option<&'static str> {
    FIXED_INTERNAL_ROUTE_TITLES
        .iter()
        .find(|(route, _)| *route == path)
        .map(|(_, title)| *title)
}

/// `decodeURIComponent`: percent-decodes as UTF-8, leaves `+` literal, and
/// fails on a malformed escape or invalid UTF-8 (the JavaScript `URIError`).
fn decode_uri_component(value: &str) -> Option<String> {
    let bytes = value.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = |byte: u8| (byte as char).to_digit(16);
            let high = hex(*bytes.get(i + 1)?)?;
            let low = hex(*bytes.get(i + 2)?)?;
            decoded.push((high * 16 + low) as u8);
            i += 3;
        } else {
            decoded.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(decoded).ok()
}

/// Returns the title a route's page will show when the route alone
/// determines it, so background tabs that stay unloaded don't keep their
/// URL as the title. `path` is the encoded route path.
pub fn get_route_derived_title(path: &str) -> Option<String> {
    let (kind, segment) = path
        .strip_prefix("/search/")
        .map(|segment| ("search", segment))
        .or_else(|| {
            path.strip_prefix("/hashtag/")
                .map(|segment| ("hashtag", segment))
        })?;
    if segment.is_empty() || segment.contains('/') {
        return None;
    }
    // JavaScript's `trim` also removes U+FEFF, which Rust's does not.
    let decoded = decode_uri_component(segment)?;
    let value = decoded.trim_matches(|c: char| c.is_whitespace() || c == '\u{feff}');
    if value.is_empty() {
        return None;
    }
    if kind == "hashtag" {
        // Like the hashtag page, which decodes the router's already decoded
        // parameter again, since YouTube links reach it encoded twice. Its
        // pages only exist in lowercase.
        Some(format!("#{}", decode_uri_component(value)?.to_lowercase()))
    } else {
        Some(value.to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixed_routes_have_titles_and_others_do_not() {
        assert_eq!(get_fixed_internal_route_title("/home"), Some("Home"));
        assert_eq!(
            get_fixed_internal_route_title("/subscribedchannels"),
            Some("Channel List")
        );
        assert_eq!(get_fixed_internal_route_title("/"), None);
        assert_eq!(get_fixed_internal_route_title("/watch/abc"), None);
        assert_eq!(get_fixed_internal_route_title("/home/"), None);
    }

    #[test]
    fn search_title_is_the_decoded_trimmed_query() {
        assert_eq!(
            get_route_derived_title("/search/%20lofi%20beats%20").as_deref(),
            Some("lofi beats")
        );
        assert_eq!(
            get_route_derived_title("/search/a+b").as_deref(),
            Some("a+b")
        );
        assert_eq!(get_route_derived_title("/search/%20%20"), None);
        assert_eq!(get_route_derived_title("/search/"), None);
        assert_eq!(get_route_derived_title("/search/a/b"), None);
        assert_eq!(get_route_derived_title("/search/%E0%A4%A"), None);
        assert_eq!(get_route_derived_title("/channel/UC-test"), None);
    }

    #[test]
    fn hashtag_title_is_decoded_twice_and_lowercased() {
        assert_eq!(
            get_route_derived_title("/hashtag/LoFi").as_deref(),
            Some("#lofi")
        );
        // Encoded twice, as YouTube links reach the hashtag page.
        assert_eq!(
            get_route_derived_title("/hashtag/%2523LoFi").as_deref(),
            Some("##lofi")
        );
        // The second decode failing also yields no title.
        assert_eq!(get_route_derived_title("/hashtag/%25E0%25A4%25A"), None);
    }
}

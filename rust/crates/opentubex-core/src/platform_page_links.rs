//! Web addresses of other platforms' pages, by route, ported from
//! `src/renderer/helpers/platformPageLinks.js`.
//!
//! Caller boundary: the store, followed and pinned channel lookups,
//! the YouTube share link, and the yt-dlp media URL check stay with
//! the caller. The caller passes whether a URL passes that check,
//! and a fallback closure that only runs for a channel route whose
//! page has not loaded, as in the original. No JavaScript test
//! covers this module directly, so the tests below follow the
//! source branches.

const PLATFORM_PAGE_PATHS: [&str; 3] = [
    "/external-channel",
    "/external-playlist",
    "/external-category",
];
// Far more pages than tabs stay open, so only long sessions forget
// the oldest.
const MAX_LOADED_LINKS: usize = 500;

/// A route of another platform's channel, playlist, or category
/// page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlatformPageRoute {
    pub key: String,
    pub path: String,
    pub platform: String,
    pub id: String,
}

/// Decodes one `URLSearchParams` value: `+` is a space and `%XX`
/// is a byte, with invalid sequences left as written or replaced,
/// as the original does.
fn decode_query_value(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        match bytes[at] {
            b'+' => {
                decoded.push(b' ');
                at += 1;
            }
            b'%' if at + 2 < bytes.len() => {
                let hex = std::str::from_utf8(&bytes[at + 1..at + 3]).unwrap_or("");
                match u8::from_str_radix(hex, 16) {
                    Ok(byte) => {
                        decoded.push(byte);
                        at += 3;
                    }
                    Err(_) => {
                        decoded.push(bytes[at]);
                        at += 1;
                    }
                }
            }
            byte => {
                decoded.push(byte);
                at += 1;
            }
        }
    }
    String::from_utf8_lossy(&decoded).into_owned()
}

/// The first value of `name` in a query string, as
/// `URLSearchParams.get` returns it.
fn query_value(query: &str, name: &str) -> Option<String> {
    query.split('&').find_map(|pair| {
        let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
        (decode_query_value(key) == name).then(|| decode_query_value(value))
    })
}

/// Parses a route of another platform's page, or `None` for any
/// other route and for one without a platform and ID.
pub fn parse_platform_page_route(route: Option<&str>) -> Option<PlatformPageRoute> {
    let route = route?;
    let without_hash = route.split('#').next().unwrap_or("");
    let mut parts = without_hash.split('?');
    let path = parts.next().unwrap_or("");
    // Only the part between the first and second `?` is the query,
    // as when destructuring the split in the original.
    let query = parts.next().unwrap_or("");
    if !PLATFORM_PAGE_PATHS.contains(&path) {
        return None;
    }
    let platform = query_value(query, "platform")?;
    let id = query_value(query, "id")?;
    if platform.is_empty() || id.is_empty() {
        return None;
    }
    Some(PlatformPageRoute {
        key: format!("{path}\n{platform}\n{id}"),
        path: path.to_string(),
        platform,
        id,
    })
}

/// The web addresses of the channels, playlists, and categories of
/// other platforms that pages loaded, by their route, most recently
/// loaded last. Their IDs, like Twitch's numeric ones, don't
/// always tell the address.
#[derive(Default)]
pub struct LoadedPlatformPageLinks {
    links: Vec<(String, String)>,
}

impl LoadedPlatformPageLinks {
    pub fn new() -> Self {
        Self::default()
    }

    /// Records the web address of the page a route of another
    /// platform shows. `is_media_url` is the caller's yt-dlp media
    /// URL check on `url`.
    pub fn remember_platform_page_link(
        &mut self,
        route: &str,
        url: Option<&str>,
        is_media_url: bool,
    ) {
        let Some(page) = parse_platform_page_route(Some(route)) else {
            return;
        };
        let Some(url) = url.filter(|_| is_media_url) else {
            return;
        };
        self.links.retain(|(key, _)| *key != page.key);
        self.links.push((page.key, url.to_string()));
        if self.links.len() > MAX_LOADED_LINKS {
            self.links.remove(0);
        }
    }

    /// The web address of the channel, playlist, or category of
    /// another platform that a route shows, where its page loaded.
    /// For a channel route that has not loaded, such as a tab
    /// restored without loading its page yet, `fallback` looks the
    /// channel up among the followed and pinned channels and
    /// returns its address when that passes the media URL check.
    pub fn get_platform_page_link(
        &self,
        route: Option<&str>,
        fallback: impl FnOnce(&str, &str) -> Option<String>,
    ) -> Option<String> {
        let page = parse_platform_page_route(route)?;
        let loaded = self
            .links
            .iter()
            .find(|(key, _)| *key == page.key)
            .map(|(_, url)| url.clone());
        if loaded.is_some() || page.path != "/external-channel" {
            return loaded;
        }
        fallback(&page.platform, &page.id)
    }

    /// The link to copy for a tab's route: its YouTube address
    /// (`share_link`, from the caller), or the address of the
    /// media, channel, playlist, or category of another site. The
    /// boolean says whether the link is a YouTube one.
    pub fn get_tab_link(
        &self,
        route: Option<&str>,
        share_link: Option<(String, bool)>,
        fallback: impl FnOnce(&str, &str) -> Option<String>,
    ) -> Option<(String, bool)> {
        if let Some(link) = share_link {
            return Some(link);
        }
        self.get_platform_page_link(route, fallback)
            .map(|url| (url, false))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_only_platform_page_routes() {
        let page = parse_platform_page_route(Some("/external-channel?platform=twitch&id=123#top"))
            .unwrap();
        assert_eq!(page.path, "/external-channel");
        assert_eq!(page.platform, "twitch");
        assert_eq!(page.id, "123");
        assert_eq!(page.key, "/external-channel\ntwitch\n123");

        for route in [
            None,
            Some("/watch?v=abc"),
            Some("/external-channel?platform=twitch"),
            Some("/external-channel?id=123"),
            Some("/external-channel?platform=&id=123"),
            Some("/external-playlist"),
        ] {
            assert_eq!(parse_platform_page_route(route), None, "{route:?}");
        }
    }

    #[test]
    fn query_values_decode_like_url_search_params() {
        let page = parse_platform_page_route(Some(
            "/external-category?platform=peer+tube&id=a%2Fb&id=second",
        ))
        .unwrap();
        assert_eq!(page.platform, "peer tube");
        assert_eq!(page.id, "a/b");
    }

    #[test]
    fn remembers_loaded_links_most_recent_last() {
        let mut links = LoadedPlatformPageLinks::new();
        let route = "/external-playlist?platform=rumble&id=pl1";
        // Not a media URL, and not a platform route: both ignored.
        links.remember_platform_page_link(route, Some("https://example.org/pl"), false);
        links.remember_platform_page_link("/watch?v=abc", Some("https://example.org/watch"), true);
        assert_eq!(links.get_platform_page_link(Some(route), |_, _| None), None);

        links.remember_platform_page_link(route, Some("https://example.org/pl"), true);
        assert_eq!(
            links.get_platform_page_link(Some(route), |_, _| panic!("no fallback")),
            Some("https://example.org/pl".to_string())
        );
    }

    #[test]
    fn fallback_only_for_unloaded_channels() {
        let links = LoadedPlatformPageLinks::new();
        assert_eq!(
            links.get_platform_page_link(
                Some("/external-channel?platform=twitch&id=123"),
                |platform, id| Some(format!("https://example.org/{platform}/{id}")),
            ),
            Some("https://example.org/twitch/123".to_string())
        );
        // Playlists and categories have no followed fallback.
        assert_eq!(
            links.get_platform_page_link(
                Some("/external-playlist?platform=twitch&id=123"),
                |_, _| panic!("no fallback"),
            ),
            None
        );
    }

    #[test]
    fn tab_link_prefers_the_youtube_share_link() {
        let mut links = LoadedPlatformPageLinks::new();
        let route = "/external-channel?platform=twitch&id=123";
        links.remember_platform_page_link(route, Some("https://example.org/channel"), true);
        assert_eq!(
            links.get_tab_link(
                Some(route),
                Some(("https://youtube.example/watch".to_string(), true)),
                |_, _| None,
            ),
            Some(("https://youtube.example/watch".to_string(), true))
        );
        assert_eq!(
            links.get_tab_link(Some(route), None, |_, _| None),
            Some(("https://example.org/channel".to_string(), false))
        );
        assert_eq!(
            links.get_tab_link(Some("/subscriptions"), None, |_, _| None),
            None
        );
    }

    #[test]
    fn oldest_links_are_forgotten_past_the_cap() {
        let mut links = LoadedPlatformPageLinks::new();
        for at in 0..=MAX_LOADED_LINKS {
            links.remember_platform_page_link(
                &format!("/external-channel?platform=twitch&id={at}"),
                Some(&format!("https://example.org/{at}")),
                true,
            );
        }
        assert_eq!(
            links.get_platform_page_link(Some("/external-channel?platform=twitch&id=0"), |_, _| {
                None
            },),
            None
        );
        assert_eq!(
            links.get_platform_page_link(
                Some(&format!(
                    "/external-channel?platform=twitch&id={MAX_LOADED_LINKS}"
                )),
                |_, _| None,
            ),
            Some(format!("https://example.org/{MAX_LOADED_LINKS}"))
        );
    }
}

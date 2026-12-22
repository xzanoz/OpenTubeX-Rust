//! Port of `src/renderer/tabs/tabPreview.js`.
//!
//! Caller boundary: the Vuex store, Capacitor avatar cache, known-avatar
//! lookup, external-media platform detection, and thumbnail URL building
//! stay with the caller, which passes their results in. This module keeps
//! the pure slice: the synced-tab route split, the page-capture check, the
//! avatar fallback order, and the watch-path video ID. `getTabPageIcon` is
//! re-exported by the original from `tabPageIcon.js` and is not ported here.
//!
//! No JS test covers this module, so the tests below follow the source
//! branches directly. URL parsing is the simplified slice the routes need:
//! absolute and root-relative routes split into path/search/hash, other
//! relative routes resolve against the origin root like
//! `new URL(route, origin)`; dot-segment and percent normalization stay
//! with the caller's URL parser.

/// The route of a synced tab, split the way `getSyncedTabPreview` stores
/// it: `path` is the pathname, `full_path` keeps search and hash. The
/// caller resolves the stored tab URL to a route first
/// (`getSyncTabRoute`); `None` mirrors the original's catch, which keeps
/// the tab unchanged.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SyncedTabRoute {
    pub path: String,
    pub full_path: String,
}

pub fn synced_tab_route(route: &str) -> Option<SyncedTabRoute> {
    if route.contains(char::is_whitespace) {
        return None;
    }
    // Absolute URL: keep only path/search/hash.
    let rest = match route.split_once("://") {
        Some((_, after_authority)) => match after_authority.find('/') {
            Some(index) => &after_authority[index..],
            None => "/",
        },
        None if route.starts_with('/') => route,
        None if route.is_empty() => "/",
        // Relative to the origin root.
        None => return synced_tab_route(&format!("/{route}")),
    };
    let path_end = rest.find(['?', '#']).unwrap_or(rest.len());
    Some(SyncedTabRoute {
        path: rest[..path_end].to_string(),
        full_path: rest.to_string(),
    })
}

/// Electron falls back to the video thumbnail when a tab has no screenshot.
/// Screenshots already show the page's grayscale filter, thumbnails don't.
pub fn is_page_capture(url: Option<&str>) -> bool {
    url.is_some_and(|url| url.starts_with("data:"))
}

/// `^/external-media(?:/|$)`
pub fn is_external_media_path(path: &str) -> bool {
    path == "/external-media" || path.starts_with("/external-media/")
}

/// Inputs for the avatar fallback order, resolved by the caller.
#[derive(Clone, Copy, Debug, Default)]
pub struct TabAvatar<'a> {
    /// The tab's own `avatarUrl`; empty counts as missing, like JS falsiness.
    pub avatar_url: Option<&'a str>,
    pub is_capacitor: bool,
    /// `getCapacitorTabAvatar(tab)`, only consulted on Capacitor.
    pub capacitor_avatar: Option<&'a str>,
    /// `getKnownTabAvatarUrl(store.getters, tab)`.
    pub known_avatar: Option<&'a str>,
    pub route_path: &'a str,
    /// Whether `getExternalMediaPlatformIcon(tab)` found a platform.
    pub has_platform_icon: bool,
    /// `getExternalMediaUrl(tab)` as an absolute http(s) URL.
    pub external_media_url: Option<&'a str>,
}

/// Resolve the fallback preview image for a tab when no screenshot has been
/// captured yet. Channel and video tabs use cached creator pictures; other
/// external-media sites use the site's conventional favicon.
pub fn tab_avatar_url(input: TabAvatar<'_>) -> Option<String> {
    if let Some(url) = input.avatar_url.filter(|url| !url.is_empty()) {
        return Some(url.to_string());
    }
    if input.is_capacitor {
        if let Some(url) = input.capacitor_avatar.filter(|url| !url.is_empty()) {
            return Some(url.to_string());
        }
    }
    if let Some(url) = input.known_avatar.filter(|url| !url.is_empty()) {
        return Some(url.to_string());
    }
    if is_external_media_path(input.route_path) && !input.has_platform_icon {
        if let Some(media_url) = input.external_media_url {
            return favicon_url(media_url);
        }
    }
    None
}

/// `getTabPreviewFallbackUrl` is exactly the avatar fallback.
pub fn tab_preview_fallback_url(input: TabAvatar<'_>) -> Option<String> {
    tab_avatar_url(input)
}

/// `new URL('/favicon.ico', mediaUrl).href`
fn favicon_url(media_url: &str) -> Option<String> {
    let (scheme, after) = media_url.split_once("://")?;
    let authority = after.split(['/', '?', '#']).next()?;
    if scheme.is_empty() || authority.is_empty() {
        return None;
    }
    Some(format!("{scheme}://{authority}/favicon.ico"))
}

/// The video ID of a watch tab route, `^/watch/([^/]+)`, for building its
/// thumbnail URL when it has no screenshot.
pub fn watch_video_id(route_path: &str) -> Option<&str> {
    let rest = route_path.strip_prefix("/watch/")?;
    let id = rest.split('/').next()?;
    (!id.is_empty()).then_some(id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn synced_route_splits_path_and_full_path() {
        assert_eq!(
            synced_tab_route("/watch/abc?t=10#frag"),
            Some(SyncedTabRoute {
                path: "/watch/abc".into(),
                full_path: "/watch/abc?t=10#frag".into(),
            })
        );
        assert_eq!(synced_tab_route("/").unwrap().path, "/");
        assert_eq!(synced_tab_route("").unwrap().full_path, "/");
        assert_eq!(
            synced_tab_route("channel/UC1").unwrap().path,
            "/channel/UC1"
        );
        assert_eq!(
            synced_tab_route("https://example.com/watch/abc?x=1")
                .unwrap()
                .full_path,
            "/watch/abc?x=1"
        );
        assert_eq!(synced_tab_route("/watch/a b"), None);
    }

    #[test]
    fn page_captures_are_data_urls() {
        assert!(is_page_capture(Some("data:image/png;base64,AAA")));
        assert!(!is_page_capture(Some("https://example.com/thumb.jpg")));
        assert!(!is_page_capture(None));
    }

    #[test]
    fn avatar_fallback_order() {
        let base = TabAvatar {
            route_path: "/watch/abc",
            ..Default::default()
        };
        assert_eq!(tab_avatar_url(base), None);
        assert_eq!(
            tab_avatar_url(TabAvatar {
                avatar_url: Some("own"),
                known_avatar: Some("known"),
                ..base
            })
            .as_deref(),
            Some("own")
        );
        // Empty own URL is falsy and falls through.
        assert_eq!(
            tab_avatar_url(TabAvatar {
                avatar_url: Some(""),
                known_avatar: Some("known"),
                ..base
            })
            .as_deref(),
            Some("known")
        );
        // The Capacitor cache is only consulted on Capacitor.
        assert_eq!(
            tab_avatar_url(TabAvatar {
                capacitor_avatar: Some("cached"),
                ..base
            }),
            None
        );
        assert_eq!(
            tab_avatar_url(TabAvatar {
                is_capacitor: true,
                capacitor_avatar: Some("cached"),
                known_avatar: Some("known"),
                ..base
            })
            .as_deref(),
            Some("cached")
        );
    }

    #[test]
    fn external_media_without_platform_icon_uses_favicon() {
        let input = TabAvatar {
            route_path: "/external-media/watch",
            external_media_url: Some("https://videos.example.org:8443/watch/1?x=2"),
            ..Default::default()
        };
        assert_eq!(
            tab_preview_fallback_url(input).as_deref(),
            Some("https://videos.example.org:8443/favicon.ico")
        );
        // A known platform has its own icon, so no favicon fallback.
        assert_eq!(
            tab_avatar_url(TabAvatar {
                has_platform_icon: true,
                ..input
            }),
            None
        );
        assert!(is_external_media_path("/external-media"));
        assert!(!is_external_media_path("/external-mediafoo"));
    }

    #[test]
    fn watch_video_id_extraction() {
        assert_eq!(watch_video_id("/watch/abc123"), Some("abc123"));
        assert_eq!(watch_video_id("/watch/abc123/extra"), Some("abc123"));
        assert_eq!(watch_video_id("/watch/"), None);
        assert_eq!(watch_video_id("/channel/UC1"), None);
    }
}

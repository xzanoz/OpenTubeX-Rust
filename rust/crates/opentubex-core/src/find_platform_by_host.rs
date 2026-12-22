//! What the app knows about each platform without loading its
//! scraper module, ported from `src/platforms/routes.js`.
//!
//! Caller boundary: the loaded-platform registry
//! (`setLoadedPlatformLookup`/`getLoadedPlatform`, which
//! `src/platforms/index.js` fills with the full platform modules)
//! stays with the caller, as does lowercasing a hostname before
//! [`find_platform_by_host`]. The metadata table, the lookups over
//! it, and the channel/playlist routes and keys are here. No
//! JavaScript unit test covers `routes.js` directly; the tests below
//! cover the branches of its source.

/// What `routes.js` knows about a platform without its module. The
/// optional flags are `true` in the JavaScript when present and
/// absent otherwise; here they are plain booleans.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlatformMetadata {
    pub id: &'static str,
    pub name: &'static str,
    /// Whether its channels stream live.
    pub live_streams: bool,
    pub channel_tabs: &'static [&'static str],
    /// The domains of its site, with their subdomains. PeerTube has
    /// none, since any instance host can serve it.
    pub domains: &'static [&'static str],
    /// Its channels load as whole web pages, which lists don't load
    /// just for the avatars of their items' channels.
    pub heavy_channels: bool,
    /// Its pages load outside the renderer in the native apps, in a
    /// session that keeps the cookie of its Cloudflare front.
    pub session_fetch: bool,
    /// Users can pass the browser check it asks for in a browser of
    /// the native apps.
    pub browser_check: bool,
    /// The browser that yt-dlp impersonates for its media.
    pub yt_dlp_impersonate: Option<&'static str>,
    /// It finds channels regardless of the case of their IDs.
    pub case_insensitive_ids: bool,
}

const fn platform(
    id: &'static str,
    name: &'static str,
    live_streams: bool,
    channel_tabs: &'static [&'static str],
    domains: &'static [&'static str],
) -> PlatformMetadata {
    PlatformMetadata {
        id,
        name,
        live_streams,
        channel_tabs,
        domains,
        heavy_channels: false,
        session_fetch: false,
        browser_check: false,
        yt_dlp_impersonate: None,
        case_insensitive_ids: false,
    }
}

/// Every platform, in the usual order. Each platform module spreads
/// its entry.
pub const PLATFORM_METADATA: [PlatformMetadata; 8] = [
    platform(
        "twitch",
        "Twitch",
        true,
        &["videos", "clips"],
        &["twitch.tv"],
    ),
    platform(
        "soundcloud",
        "SoundCloud",
        false,
        &["tracks", "playlists"],
        &["soundcloud.com"],
    ),
    platform(
        "odysee",
        "Odysee",
        false,
        &["videos", "playlists"],
        &["odysee.com"],
    ),
    PlatformMetadata {
        heavy_channels: true,
        session_fetch: true,
        browser_check: true,
        yt_dlp_impersonate: Some("chrome"),
        ..platform("rumble", "Rumble", true, &["videos"], &["rumble.com"])
    },
    platform(
        "dailymotion",
        "Dailymotion",
        true,
        &["videos", "playlists"],
        &["dailymotion.com"],
    ),
    platform(
        "bilibili",
        "Bilibili",
        true,
        &["videos", "playlists"],
        &["bilibili.com", "b23.tv"],
    ),
    platform(
        "mediaccc",
        "media.ccc.de",
        false,
        &["videos"],
        &["media.ccc.de"],
    ),
    PlatformMetadata {
        case_insensitive_ids: true,
        ..platform("peertube", "PeerTube", true, &["videos", "playlists"], &[])
    },
];

/// The Font Awesome icon of each platform, by platform id, as the
/// JavaScript `PLATFORM_ICONS` record holds it.
pub const PLATFORM_ICONS: [(&str, [&str; 2]); 8] = [
    ("twitch", ["fab", "twitch"]),
    ("soundcloud", ["fab", "soundcloud"]),
    ("odysee", ["fab", "odysee"]),
    ("rumble", ["fab", "rumble"]),
    ("dailymotion", ["fab", "dailymotion"]),
    ("bilibili", ["fab", "bilibili"]),
    ("mediaccc", ["fab", "ccc"]),
    ("peertube", ["fab", "peertube"]),
];

/// The metadata of the platform with this id, or `None` for an
/// unknown one. The JavaScript `getPlatformMetadata` throws for an
/// unknown id instead; [`platform_metadata`] is that one.
pub fn find_platform_metadata(id: &str) -> Option<&'static PlatformMetadata> {
    PLATFORM_METADATA.iter().find(|platform| platform.id == id)
}

/// The metadata of a platform in [`PLATFORM_METADATA`]. Panics for
/// an unknown id, where the JavaScript throws
/// `Unknown platform ${id}`.
pub fn platform_metadata(id: &str) -> &'static PlatformMetadata {
    find_platform_metadata(id).unwrap_or_else(|| panic!("Unknown platform {id}"))
}

/// The platform whose domains a host belongs to, such as
/// `www.twitch.tv`. `hostname` is in lowercase, as the caller
/// supplies it; a host that merely ends with a domain's text without
/// a dot boundary does not match.
pub fn find_platform_by_host(hostname: &str) -> Option<&'static PlatformMetadata> {
    PLATFORM_METADATA.iter().find(|platform| {
        platform
            .domains
            .iter()
            .any(|domain| hostname == *domain || hostname.ends_with(&format!(".{domain}")))
    })
}

/// Whether an id names a known platform. A non-string id in the
/// JavaScript is never known; here the caller passes `None` for one.
pub fn is_known_platform(id: Option<&str>) -> bool {
    id.is_some_and(|id| find_platform_metadata(id).is_some())
}

/// The display name of a platform, or `None` for an unknown or
/// non-string id.
pub fn platform_name(id: Option<&str>) -> Option<&'static str> {
    id.and_then(find_platform_metadata)
        .map(|platform| platform.name)
}

/// The in-app page of a channel: its route path and query, as the
/// JavaScript `{ path, query }` object.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlatformRoute {
    pub path: &'static str,
    pub query: Vec<(&'static str, String)>,
}

/// The in-app page of a channel.
pub fn platform_channel_route(platform: &str, id: &str) -> PlatformRoute {
    PlatformRoute {
        path: "/external-channel",
        query: vec![("platform", platform.to_string()), ("id", id.to_string())],
    }
}

/// The in-app page of a playlist.
pub fn platform_playlist_route(platform: &str, id: &str) -> PlatformRoute {
    PlatformRoute {
        path: "/external-playlist",
        query: vec![("platform", platform.to_string()), ("id", id.to_string())],
    }
}

/// Identifies a followed channel across platforms.
pub fn platform_channel_key(platform: &str, id: &str) -> String {
    format!("{platform}:{id}")
}

/// Identifies an item for its seen mark, which syncs with those of
/// RSS feed items.
pub fn platform_item_key(platform: &str, channel_id: &str, id: &str) -> String {
    format!("{platform}:{channel_id}\n{id}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_table_holds_every_platform_in_order() {
        let ids: Vec<&str> = PLATFORM_METADATA
            .iter()
            .map(|platform| platform.id)
            .collect();
        assert_eq!(
            ids,
            [
                "twitch",
                "soundcloud",
                "odysee",
                "rumble",
                "dailymotion",
                "bilibili",
                "mediaccc",
                "peertube"
            ]
        );
        for (id, _) in PLATFORM_ICONS {
            assert!(is_known_platform(Some(id)), "{id} has an icon");
        }
        let rumble = platform_metadata("rumble");
        assert!(rumble.heavy_channels && rumble.session_fetch && rumble.browser_check);
        assert_eq!(rumble.yt_dlp_impersonate, Some("chrome"));
        assert!(platform_metadata("peertube").case_insensitive_ids);
        assert!(!platform_metadata("soundcloud").live_streams);
    }

    #[test]
    #[should_panic(expected = "Unknown platform youtube")]
    fn unknown_metadata_throws_like_the_javascript() {
        platform_metadata("youtube");
    }

    #[test]
    fn hosts_match_domains_and_their_subdomains_only() {
        assert_eq!(find_platform_by_host("twitch.tv").unwrap().id, "twitch");
        assert_eq!(find_platform_by_host("www.twitch.tv").unwrap().id, "twitch");
        assert_eq!(find_platform_by_host("b23.tv").unwrap().id, "bilibili");
        assert_eq!(
            find_platform_by_host("media.ccc.de").unwrap().id,
            "mediaccc"
        );
        // No dot boundary, no match; PeerTube has no domains at all.
        assert_eq!(find_platform_by_host("nottwitch.tv"), None);
        assert_eq!(find_platform_by_host("twitch.tv.evil.example"), None);
        assert_eq!(find_platform_by_host("peertube.example"), None);
        assert_eq!(find_platform_by_host(""), None);
    }

    #[test]
    fn names_and_known_ids_come_from_the_table() {
        assert!(is_known_platform(Some("odysee")));
        assert!(!is_known_platform(Some("youtube")));
        assert!(!is_known_platform(None));
        assert_eq!(platform_name(Some("mediaccc")), Some("media.ccc.de"));
        assert_eq!(platform_name(Some("youtube")), None);
        assert_eq!(platform_name(None), None);
        assert_eq!(find_platform_metadata("youtube"), None);
    }

    #[test]
    fn routes_and_keys_match_the_javascript_shapes() {
        assert_eq!(
            platform_channel_route("twitch", "someone"),
            PlatformRoute {
                path: "/external-channel",
                query: vec![
                    ("platform", "twitch".to_string()),
                    ("id", "someone".to_string())
                ],
            }
        );
        assert_eq!(
            platform_playlist_route("soundcloud", "set-1").path,
            "/external-playlist"
        );
        assert_eq!(platform_channel_key("twitch", "someone"), "twitch:someone");
        assert_eq!(
            platform_item_key("twitch", "someone", "vod-1"),
            "twitch:someone\nvod-1"
        );
    }
}

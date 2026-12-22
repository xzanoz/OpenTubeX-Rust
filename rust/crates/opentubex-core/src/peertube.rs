//! Port of the pure parsing/decision logic in `src/platforms/peertube.js`:
//! PeerTube instance hosts, `name@host` IDs, image picking, page
//! URLs, and search/list paging across instances and SepiaSearch.
//!
//! Caller boundary: fetch, JSON reading, URL parsing of full page
//! addresses, and the other platforms' domain list stay with the
//! caller; this module only validates hosts/IDs and decides URLs
//! and continuations from fields the caller extracted.

pub const PLATFORM: &str = "peertube";
pub const DEFAULT_SEARCH_SERVER: &str = "sepiasearch.org";
pub const PAGE_SIZE: u32 = 20;
/// Minimum image widths: the smallest image at least this wide is
/// picked, or the largest available.
pub const THUMBNAIL_WIDTH: u32 = 480;
pub const AVATAR_WIDTH: u32 = 300;
/// Small avatars beside channel names of videos and playlists.
pub const AUTHOR_AVATAR_WIDTH: u32 = 96;
pub const BANNER_WIDTH: u32 = 1200;
/// PeerTube's privacy ID of public videos and playlists.
pub const PUBLIC_PRIVACY_ID: i64 = 1;
pub const SEARCH_TYPES: [&str; 3] = ["videos", "channels", "playlists"];
/// Names that only resolve in the local network.
pub const LOCAL_SUFFIXES: [&str; 4] = ["localhost", "local", "internal", "home.arpa"];
/// Hosts that are not PeerTube but also have `/c/` pages, before the
/// other platforms' domains the caller adds.
pub const OTHER_PLATFORM_HOSTS_BASE: [&str; 2] = ["youtube.com", "youtu.be"];

/// Search endpoint segment for a search type, if searchable.
pub fn search_endpoint(search_type: &str) -> Option<&'static str> {
    match search_type {
        "videos" => Some("videos"),
        "channels" => Some("video-channels"),
        "playlists" => Some("video-playlists"),
        _ => None,
    }
}

fn is_dns_label(label: &str) -> bool {
    !label.is_empty()
        && label.len() <= 63
        && label
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        && !label.starts_with('-')
        && !label.ends_with('-')
}

/// The lowercase host of an instance, or `None` for IP addresses,
/// local names, ports, credentials, paths, and other platforms.
/// `other_platform_hosts` is the caller's full set (base hosts plus
/// every other platform's domains); a leading `www.`/`m.` is
/// stripped before that check, as in the source. The caller must
/// also reject values whose URL-parsed hostname differs (numbers
/// such as `0x7f.1`); those fail the label rules here only when
/// they contain non-DNS characters, so numeric hosts are rejected
/// by the top-level-label rule below.
pub fn peer_tube_host(value: &str, other_platform_hosts: &[&str]) -> Option<String> {
    let host = value.to_ascii_lowercase();
    if host.len() > 253 || !host.contains('.') {
        return None;
    }
    let labels: Vec<&str> = host.split('.').collect();
    if labels.iter().any(|label| !is_dns_label(label)) {
        return None;
    }
    // The top-level label is not a number: it contains a letter.
    let top = labels.last()?;
    if !top.bytes().any(|b| b.is_ascii_lowercase()) {
        return None;
    }
    if LOCAL_SUFFIXES
        .iter()
        .any(|suffix| host == *suffix || host.ends_with(&format!(".{suffix}")))
    {
        return None;
    }
    let stripped = host
        .strip_prefix("www.")
        .or_else(|| host.strip_prefix("m."))
        .unwrap_or(&host);
    if other_platform_hosts.contains(&stripped) {
        return None;
    }
    Some(host)
}

/// Whether an https URL the caller parsed sits on an instance host
/// with no port; the caller keeps the URL itself when this holds.
pub fn is_peer_tube_url_host(
    hostname: &str,
    has_port: bool,
    other_platform_hosts: &[&str],
) -> bool {
    !has_port && peer_tube_host(hostname, other_platform_hosts).is_some()
}

/// A path on the instance that answered, since instances serve
/// their own copies of remote videos' images.
pub fn path_url(host: &str, path: Option<&str>) -> String {
    match path {
        Some(path) if path.starts_with('/') => format!("https://{host}{path}"),
        _ => String::new(),
    }
}

/// Actor names as PeerTube allows them, without dot-only names that
/// would climb API paths: 1-100 word characters, dots, colons, or
/// hyphens.
pub fn is_name(value: &str) -> bool {
    let count = value.chars().count();
    (1..=100).contains(&count)
        && !value.chars().all(|c| c == '.')
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | ':' | '-'))
}

/// A full UUID, either case.
pub fn is_uuid(value: &str) -> bool {
    let groups: Vec<&str> = value.split('-').collect();
    groups.len() == 5
        && [8, 4, 4, 4, 12]
            .iter()
            .zip(&groups)
            .all(|(len, group)| group.len() == *len && group.bytes().all(|b| b.is_ascii_hexdigit()))
}

/// Short UUIDs are base58, 10-24 characters (no `0`, `O`, `I`, `l`).
pub fn is_short_uuid(value: &str) -> bool {
    (10..=24).contains(&value.len())
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() && !matches!(b, b'0' | b'O' | b'I' | b'l'))
}

pub fn is_media_id(value: &str) -> bool {
    is_uuid(value) || is_short_uuid(value)
}

/// Splits `name@host` IDs of channels and playlists. `is_valid`
/// checks the name part (actor name or media ID).
pub fn split_id(
    id: &str,
    is_valid: fn(&str) -> bool,
    other_platform_hosts: &[&str],
) -> Option<(String, String)> {
    let at = id.find('@')?;
    if at == 0 {
        return None;
    }
    let name = &id[..at];
    let host = peer_tube_host(&id[at + 1..], other_platform_hosts)?;
    is_valid(name).then(|| (name.to_string(), host))
}

/// The `name@host` ID of a channel in an API response.
pub fn api_channel_id(
    name: Option<&str>,
    host: Option<&str>,
    other_platform_hosts: &[&str],
) -> Option<String> {
    let (name, host) = split_id(
        &format!("{}@{}", name?, host?),
        is_name,
        other_platform_hosts,
    )?;
    Some(format!("{name}@{host}"))
}

/// Public, or without privacy information.
pub fn is_public(privacy_id: Option<i64>) -> bool {
    privacy_id.is_none_or(|id| id == PUBLIC_PRIVACY_ID)
}

/// Picks an image URL: the smallest at least `min_width` wide, or
/// the largest; empty when none is usable. The caller resolves each
/// candidate's URL (instance URL or path) and width first, dropping
/// unusable ones; ties keep the caller's order after sorting by
/// width, as in the source.
pub fn pick_image(images: &[(String, u32)], min_width: u32) -> String {
    let mut usable: Vec<&(String, u32)> =
        images.iter().filter(|(url, _)| !url.is_empty()).collect();
    usable.sort_by_key(|(_, width)| *width);
    usable
        .iter()
        .find(|(_, width)| *width >= min_width)
        .or_else(|| usable.last())
        .map(|(url, _)| url.clone())
        .unwrap_or_default()
}

/// Which image source to use: the list when non-empty, else the
/// single image of older instances, else none.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageSource {
    List,
    Single,
    None,
}

pub fn image_source(list_len: usize, has_single: bool) -> ImageSource {
    if list_len > 0 {
        ImageSource::List
    } else if has_single {
        ImageSource::Single
    } else {
        ImageSource::None
    }
}

/// First non-empty of the thumbnail fallbacks, in source order:
/// picked thumbnail, preview URL, preview path, thumbnail URL,
/// thumbnail path (the caller resolves each).
pub fn first_thumbnail(candidates: [&str; 5]) -> &str {
    candidates
        .into_iter()
        .find(|url| !url.is_empty())
        .unwrap_or("")
}

/// The ID a video/playlist keeps: its UUID, else its short UUID,
/// else none (not a listable item).
pub fn media_key(uuid: Option<&str>, short_uuid: Option<&str>) -> Option<String> {
    if let Some(uuid) = uuid.filter(|uuid| is_uuid(uuid)) {
        Some(uuid.to_string())
    } else {
        short_uuid
            .filter(|short| is_short_uuid(short))
            .map(str::to_string)
    }
}

/// Video page URL fallback on the answering instance.
pub fn video_url(host: &str, short_uuid: Option<&str>, uuid: Option<&str>) -> String {
    format!("https://{host}/w/{}", short_uuid.or(uuid).unwrap_or(""))
}

/// Playlist page URL fallback on the answering instance.
pub fn playlist_url(host: &str, short_uuid: Option<&str>, uuid: Option<&str>) -> String {
    format!("https://{host}/w/p/{}", short_uuid.or(uuid).unwrap_or(""))
}

/// Channel page URL fallback; the caller percent-encodes the name.
pub fn channel_url(host: &str, encoded_name: &str) -> String {
    format!("https://{host}/c/{encoded_name}")
}

/// A continuation offset: a 1-7 digit string, else 0.
pub fn offset(continuation: Option<&str>) -> u32 {
    match continuation {
        Some(value)
            if !value.is_empty()
                && value.len() <= 7
                && value.bytes().all(|b| b.is_ascii_digit()) =>
        {
            value.parse().unwrap_or(0)
        }
        _ => 0,
    }
}

/// Next continuation for a list page, or `None` at the end: entries
/// came back and either the total says more remain, or (without a
/// total) a full page came back.
pub fn list_continuation(entries_len: usize, total: Option<u32>, start: u32) -> Option<String> {
    let next = start + PAGE_SIZE;
    let has_more = entries_len > 0
        && match total {
            None => entries_len >= PAGE_SIZE as usize,
            Some(total) => next < total,
        };
    has_more.then(|| next.to_string())
}

/// Whether a joined page path is a video page yt-dlp's PeerTube
/// extractor takes: `w/<id>`, `videos/watch/<id>`, or
/// `videos/embed/<id>`, where the ID is a full UUID or a
/// 22-character short UUID. Returns the ID.
pub fn video_path_id(path: &str) -> Option<&str> {
    let path = path.strip_suffix('/').unwrap_or(path);
    let id = ["w/", "videos/watch/", "videos/embed/"]
        .iter()
        .find_map(|prefix| path.strip_prefix(prefix))?;
    (is_uuid(id) || (id.len() == 22 && is_short_uuid(id))).then_some(id)
}

/// yt-dlp only recognizes listed instances by URL; its
/// `peertube:<host>:<id>` form loads any instance from its API.
pub fn yt_dlp_url(host: &str, path: &str) -> Option<String> {
    video_path_id(path).map(|id| format!("peertube:{host}:{id}"))
}

/// Whether user input already carries a scheme (`https://...`), so
/// it is parsed as an address rather than a bare host.
pub fn has_scheme(input: &str) -> bool {
    let mut chars = input.chars();
    chars.next().is_some_and(|c| c.is_ascii_alphabetic())
        && input.split(':').next().is_some_and(|scheme| {
            scheme.len() < input.len()
                && scheme
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
        })
}

/// The search server host from user input the caller resolved to a
/// hostname (bare host or a page address on it), validated as an
/// instance host; `None` for empty/invalid, meaning SepiaSearch.
pub fn search_server(hostname: Option<&str>, other_platform_hosts: &[&str]) -> Option<String> {
    hostname.and_then(|host| peer_tube_host(host, other_platform_hosts))
}

/// The server a search actually uses.
pub fn effective_search_server(hostname: Option<&str>, other_platform_hosts: &[&str]) -> String {
    search_server(hostname, other_platform_hosts)
        .unwrap_or_else(|| DEFAULT_SEARCH_SERVER.to_string())
}

/// Channel ID from a page's segments: `c/<handle>` or
/// `video-channels/<handle>`, where a remote handle already carries
/// its own host. `None` for other pages.
pub fn channel_id_from_segments(
    host: &str,
    segments: &[&str],
    other_platform_hosts: &[&str],
) -> Option<String> {
    let [section, handle, ..] = segments else {
        return None;
    };
    if (*section != "c" && *section != "video-channels") || handle.is_empty() {
        return None;
    }
    let candidate = if handle.contains('@') {
        handle.to_string()
    } else {
        format!("{handle}@{host}")
    };
    let (name, host) = split_id(&candidate, is_name, other_platform_hosts)?;
    Some(format!("{name}@{host}"))
}

/// Which channel tab loads what; other tabs load nothing.
pub fn channel_tab_endpoint(tab: &str) -> Option<&'static str> {
    match tab {
        "videos" => Some("videos"),
        "playlists" => Some("video-playlists"),
        _ => None,
    }
}

/// Deduplicates latest-item IDs keeping first occurrence (lives
/// first, then uploads), as the source's insertion-ordered map.
pub fn dedupe_ids(ids: &[&str]) -> Vec<String> {
    let mut seen: Vec<String> = Vec::new();
    for id in ids {
        if !seen.iter().any(|kept| kept == id) {
            seen.push(id.to_string());
        }
    }
    seen
}

#[cfg(test)]
mod tests {
    use super::*;

    const OTHER: &[&str] = &OTHER_PLATFORM_HOSTS_BASE;
    const UUID: &str = "123e4567-e89b-12d3-a456-426614174000";

    #[test]
    fn host_validation() {
        assert_eq!(
            peer_tube_host("PeerTube.Example.com", OTHER),
            Some("peertube.example.com".into())
        );
        assert_eq!(
            peer_tube_host("example.com", OTHER),
            Some("example.com".into())
        );
        assert_eq!(peer_tube_host("localhost", OTHER), None);
        assert_eq!(peer_tube_host("box.local", OTHER), None);
        assert_eq!(peer_tube_host("host.home.arpa", OTHER), None);
        assert_eq!(peer_tube_host("192.168.1.1", OTHER), None);
        assert_eq!(peer_tube_host("example.com:443", OTHER), None);
        assert_eq!(peer_tube_host("youtube.com", OTHER), None);
        assert_eq!(peer_tube_host("www.youtube.com", OTHER), None);
        assert_eq!(peer_tube_host("m.youtube.com", OTHER), None);
        assert_eq!(peer_tube_host("-bad.example.com", OTHER), None);
        assert_eq!(peer_tube_host("nodot", OTHER), None);
        assert!(is_peer_tube_url_host("example.com", false, OTHER));
        assert!(!is_peer_tube_url_host("example.com", true, OTHER));
    }

    #[test]
    fn names_and_ids() {
        assert!(is_name("chan.name-1:x_y"));
        assert!(!is_name(".."));
        assert!(!is_name(""));
        assert!(!is_name("a/b"));
        assert!(is_uuid(UUID));
        assert!(is_uuid(&UUID.to_ascii_uppercase()));
        assert!(!is_uuid("123e4567-e89b-12d3-a456"));
        assert!(is_short_uuid("aB3dEf7hJk2m"));
        assert!(!is_short_uuid("aB3dEf7hJk0m"));
        assert!(!is_short_uuid("short"));
        assert!(is_media_id(UUID));
        assert_eq!(
            split_id("chan@example.com", is_name, OTHER),
            Some(("chan".into(), "example.com".into()))
        );
        assert_eq!(split_id("@example.com", is_name, OTHER), None);
        assert_eq!(split_id("chan@localhost", is_name, OTHER), None);
        assert_eq!(
            api_channel_id(Some("chan"), Some("Example.com"), OTHER),
            Some("chan@example.com".into())
        );
        assert_eq!(api_channel_id(None, Some("example.com"), OTHER), None);
    }

    #[test]
    fn images_and_privacy() {
        assert!(is_public(None));
        assert!(is_public(Some(1)));
        assert!(!is_public(Some(2)));
        let images = vec![
            ("small".to_string(), 100),
            ("big".to_string(), 1920),
            ("mid".to_string(), 480),
            (String::new(), 9999),
        ];
        assert_eq!(pick_image(&images, THUMBNAIL_WIDTH), "mid");
        assert_eq!(pick_image(&images, 4000), "big");
        assert_eq!(pick_image(&[], THUMBNAIL_WIDTH), "");
        assert_eq!(image_source(2, true), ImageSource::List);
        assert_eq!(image_source(0, true), ImageSource::Single);
        assert_eq!(image_source(0, false), ImageSource::None);
        assert_eq!(first_thumbnail(["", "", "p", "t", ""]), "p");
        assert_eq!(
            path_url("example.com", Some("/img.jpg")),
            "https://example.com/img.jpg"
        );
        assert_eq!(path_url("example.com", Some("img.jpg")), "");
    }

    #[test]
    fn media_keys_and_urls() {
        assert_eq!(
            media_key(Some(UUID), Some("aB3dEf7hJk2m")),
            Some(UUID.into())
        );
        assert_eq!(
            media_key(Some("bad"), Some("aB3dEf7hJk2m")),
            Some("aB3dEf7hJk2m".into())
        );
        assert_eq!(media_key(None, None), None);
        assert_eq!(
            video_url("example.com", Some("short"), Some(UUID)),
            "https://example.com/w/short"
        );
        assert_eq!(
            playlist_url("example.com", None, Some(UUID)),
            format!("https://example.com/w/p/{UUID}")
        );
        assert_eq!(
            channel_url("example.com", "chan"),
            "https://example.com/c/chan"
        );
    }

    #[test]
    fn paging() {
        assert_eq!(offset(None), 0);
        assert_eq!(offset(Some("40")), 40);
        assert_eq!(offset(Some("12345678")), 0);
        assert_eq!(offset(Some("x")), 0);
        assert_eq!(list_continuation(20, None, 0), Some("20".into()));
        assert_eq!(list_continuation(19, None, 0), None);
        assert_eq!(list_continuation(5, Some(45), 20), Some("40".into()));
        assert_eq!(list_continuation(5, Some(40), 20), None);
        assert_eq!(list_continuation(0, Some(100), 0), None);
        assert_eq!(search_endpoint("channels"), Some("video-channels"));
        assert_eq!(search_endpoint("all"), None);
        assert_eq!(channel_tab_endpoint("playlists"), Some("video-playlists"));
        assert_eq!(channel_tab_endpoint("about"), None);
    }

    #[test]
    fn page_paths_and_search_server() {
        assert_eq!(video_path_id(&format!("w/{UUID}")), Some(UUID));
        assert_eq!(video_path_id(&format!("videos/watch/{UUID}/")), Some(UUID));
        assert_eq!(
            video_path_id("w/aB3dEf7hJk2mNp5qRs7tUv"),
            Some("aB3dEf7hJk2mNp5qRs7tUv")
        );
        assert_eq!(video_path_id("w/short"), None);
        assert_eq!(
            yt_dlp_url("example.com", &format!("w/{UUID}")),
            Some(format!("peertube:example.com:{UUID}"))
        );
        assert!(has_scheme("https://example.com/search"));
        assert!(!has_scheme("example.com"));
        assert_eq!(
            search_server(Some("example.com"), OTHER),
            Some("example.com".into())
        );
        assert_eq!(effective_search_server(None, OTHER), DEFAULT_SEARCH_SERVER);
        assert_eq!(
            effective_search_server(Some("localhost"), OTHER),
            DEFAULT_SEARCH_SERVER
        );
    }

    #[test]
    fn channel_segments_and_dedupe() {
        assert_eq!(
            channel_id_from_segments("example.com", &["c", "chan"], OTHER),
            Some("chan@example.com".into())
        );
        assert_eq!(
            channel_id_from_segments(
                "example.com",
                &["video-channels", "chan@other.example.org"],
                OTHER
            ),
            Some("chan@other.example.org".into())
        );
        assert_eq!(
            channel_id_from_segments("example.com", &["w", "x"], OTHER),
            None
        );
        assert_eq!(channel_id_from_segments("example.com", &["c"], OTHER), None);
        assert_eq!(dedupe_ids(&["a", "b", "a", "c", "b"]), vec!["a", "b", "c"]);
    }
}

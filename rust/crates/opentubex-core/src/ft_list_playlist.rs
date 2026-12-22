//! Port of the pure decisions in
//! `src/renderer/components/FtListPlaylist/FtListPlaylist.vue`.
//!
//! Caller boundary: Vue rendering, the store, menus and context-menu
//! handling, downloads, clipboard, toasts, channel-avatar lookup, and
//! thumbnail URL resolution for saved videos stay with the caller. This
//! module holds the playlist metadata for the three data shapes, the title
//! and thumbnail display rules, the link query, and the menu inclusion
//! decisions.

/// Placeholder thumbnail shown when none is available or thumbnails hide.
pub const THUMBNAIL_PLACEHOLDER: &str = "thumbnail_placeholder.svg";
/// Titles longer than this many UTF-16 code units are cut with an ellipsis.
pub const TITLE_MAX_LENGTH: usize = 255;

/// The component props, with the Vue defaults applied by [`Default`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FtListPlaylistProps {
    pub appearance: String,
    pub search_query_text: String,
    pub show_grab_bar: bool,
}

/// Whether this is a user playlist: `_id != null`, so an empty-string ID
/// still counts as a user playlist.
pub fn is_user_playlist(id: Option<&str>) -> bool {
    id.is_some()
}

/// Whether the playlist is a saved bookmark: strictly `=== true`.
pub fn is_playlist_bookmark(flag: Option<bool>) -> bool {
    flag == Some(true)
}

/// The type icon name. Only non-user playlists get a special icon, in
/// podcast, album, course, show order.
pub fn playlist_type_icon(
    user_playlist: bool,
    is_podcast: bool,
    is_album: bool,
    is_course: bool,
    is_show: bool,
) -> &'static str {
    if !user_playlist {
        if is_podcast {
            return "podcast";
        }
        if is_album {
            return "music";
        }
        if is_course {
            return "graduation-cap";
        }
        if is_show {
            return "tv";
        }
    }
    "list"
}

/// The metadata the card renders.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PlaylistMetadata {
    pub playlist_id: String,
    /// `None` mirrors a non-string title.
    pub title: Option<String>,
    pub thumbnail_url: String,
    pub default_thumbnail_url: Option<String>,
    pub channel_name: Option<String>,
    pub channel_id: Option<String>,
    pub video_count: i64,
    pub item_count_text: Option<String>,
}

/// User-playlist metadata: the custom thumbnail wins when truthy, so an
/// empty string falls back to the first video's thumbnail.
pub fn user_playlist_metadata(
    id: &str,
    title: Option<&str>,
    custom_thumbnail: Option<&str>,
    first_video_thumbnail: Option<&str>,
    video_count: i64,
) -> PlaylistMetadata {
    let thumbnail = first_video_thumbnail.unwrap_or(THUMBNAIL_PLACEHOLDER);
    PlaylistMetadata {
        playlist_id: id.to_string(),
        title: title.map(str::to_string),
        thumbnail_url: match custom_thumbnail {
            Some(custom) if !custom.is_empty() => custom.to_string(),
            _ => thumbnail.to_string(),
        },
        default_thumbnail_url: Some(thumbnail.to_string()),
        channel_name: Some(String::new()),
        channel_id: Some(String::new()),
        video_count,
        item_count_text: None,
    }
}

/// Local-source metadata, passed through as-is.
pub fn local_playlist_metadata(
    playlist_id: &str,
    title: Option<&str>,
    thumbnail: &str,
    channel_name: Option<&str>,
    channel_id: Option<&str>,
    video_count: i64,
    item_count_text: Option<&str>,
) -> PlaylistMetadata {
    PlaylistMetadata {
        playlist_id: playlist_id.to_string(),
        title: title.map(str::to_string),
        thumbnail_url: thumbnail.to_string(),
        default_thumbnail_url: None,
        channel_name: channel_name.map(str::to_string),
        channel_id: channel_id.map(str::to_string),
        video_count,
        item_count_text: item_count_text.map(str::to_string),
    }
}

/// Inputs to the Invidious thumbnail choice.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InvidiousThumbnail {
    /// `proxyThumbnail === false` keeps the raw thumbnail.
    pub proxy_thumbnail: Option<bool>,
    pub playlist_thumbnail: Option<String>,
    pub backend_preference: String,
    pub is_bookmark: bool,
    pub invidious_instance_url: String,
}

/// The Invidious thumbnail URL: upgrade `mq`/`hq`/`sd` defaults to
/// `maxresdefault`, then proxy the YouTube image host through the instance
/// unless the backend is Yattee, or a bookmark on a non-Invidious backend.
pub fn invidious_thumbnail_url(input: &InvidiousThumbnail) -> String {
    if input.proxy_thumbnail == Some(false) {
        return input
            .playlist_thumbnail
            .clone()
            .unwrap_or_else(|| THUMBNAIL_PLACEHOLDER.to_string());
    }
    let Some(thumbnail) = input
        .playlist_thumbnail
        .as_deref()
        .filter(|thumbnail| !thumbnail.is_empty())
    else {
        return THUMBNAIL_PLACEHOLDER.to_string();
    };
    let upgraded = upgrade_thumbnail_size(thumbnail);
    if input.backend_preference != "yattee"
        && (!input.is_bookmark || input.backend_preference == "invidious")
    {
        upgraded.replacen("https://i.ytimg.com", &input.invidious_instance_url, 1)
    } else {
        upgraded
    }
}

/// Replaces the first `mqdefault`/`hqdefault`/`sddefault` `.jpg`/`.webp`
/// that ends the path or precedes a query or fragment, mirroring the
/// regular expression `/(?:mq|hq|sd)default\.(jpg|webp)(?=[?#]|$)/`.
fn upgrade_thumbnail_size(url: &str) -> String {
    for size in ["mqdefault", "hqdefault", "sddefault"] {
        let mut search_from = 0;
        while let Some(found) = url[search_from..].find(size) {
            let start = search_from + found;
            let after = &url[start + size.len()..];
            for extension in [".jpg", ".webp"] {
                if let Some(rest) = after.strip_prefix(extension) {
                    if rest.is_empty() || rest.starts_with('?') || rest.starts_with('#') {
                        return format!("{}maxresdefault{extension}{rest}", &url[..start]);
                    }
                }
            }
            search_from = start + 1;
        }
    }
    url.to_string()
}

/// The displayed title: a non-string title shows nothing; a title over
/// [`TITLE_MAX_LENGTH`] UTF-16 code units is sliced there and ellipsized,
/// as JavaScript `slice` does. A slice splitting a surrogate pair yields
/// the replacement character where JavaScript keeps a lone surrogate.
pub fn title_for_display(title: Option<&str>) -> String {
    let Some(title) = title else {
        return String::new();
    };
    let units: Vec<u16> = title.encode_utf16().collect();
    if units.len() <= TITLE_MAX_LENGTH {
        title.to_string()
    } else {
        format!(
            "{}...",
            String::from_utf16_lossy(&units[..TITLE_MAX_LENGTH])
        )
    }
}

/// The thumbnail shown: the placeholder while thumbnails are hidden.
pub fn thumbnail_for_display(preference: &str, thumbnail_url: &str) -> String {
    if preference != "hidden" {
        thumbnail_url.to_string()
    } else {
        THUMBNAIL_PLACEHOLDER.to_string()
    }
}

/// The download prompt thumbnail: a user playlist uses its default
/// thumbnail unless thumbnails are hidden.
pub fn download_thumbnail(
    user_playlist: bool,
    preference: &str,
    default_thumbnail_url: Option<&str>,
    shown_thumbnail: &str,
) -> String {
    if user_playlist && preference != "hidden" {
        default_thumbnail_url.unwrap_or(shown_thumbnail).to_string()
    } else {
        shown_thumbnail.to_string()
    }
}

/// The video-count badge text: the item count text when present (an empty
/// string is kept, as `??` only skips `null`), else the count, with a
/// negative count shown as infinity.
pub fn count_badge_text(item_count_text: Option<&str>, video_count: i64) -> String {
    match item_count_text {
        Some(text) => text.to_string(),
        None if video_count < 0 => "∞".to_string(),
        None => video_count.to_string(),
    }
}

/// Whether the count badge carries the count-text class: any truthy text.
pub fn has_count_text(item_count_text: Option<&str>) -> bool {
    item_count_text.is_some_and(|text| !text.is_empty())
}

/// The playlist page link: path plus query entries in insertion order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlaylistLink {
    pub path: String,
    pub query: Vec<(String, String)>,
}

/// Builds the link query. The thumbnail query only rides along for
/// non-user playlists with a non-empty string thumbnail; a show adds
/// `show=1`.
pub fn playlist_page_link(
    playlist_id: &str,
    user_playlist: bool,
    search_query_text: &str,
    playlist_thumbnail: Option<&str>,
    is_show: bool,
) -> PlaylistLink {
    let mut query = vec![
        (
            "playlistType".to_string(),
            if user_playlist { "user" } else { "" }.to_string(),
        ),
        ("searchQueryText".to_string(), search_query_text.to_string()),
    ];
    if !user_playlist {
        if let Some(thumbnail) = playlist_thumbnail.filter(|t| !t.is_empty()) {
            query.push(("playlistThumbnail".to_string(), thumbnail.to_string()));
        }
        if is_show {
            query.push(("show".to_string(), "1".to_string()));
        }
    }
    PlaylistLink {
        path: format!("/playlist/{playlist_id}"),
        query,
    }
}

/// Whether the channel avatar shows: avatars not hidden, a result or
/// Shorts appearance, and non-empty channel name and ID strings.
pub fn show_channel_avatar(
    hide_channel_avatars: bool,
    appearance: &str,
    channel_name: Option<&str>,
    channel_id: Option<&str>,
) -> bool {
    !hide_channel_avatars
        && (appearance == "result" || appearance == "youtubeShort")
        && channel_name.is_some_and(|name| !name.is_empty())
        && channel_id.is_some_and(|id| !id.is_empty())
}

/// Whether the subscribed badge applies to the channel.
pub fn channel_subscribed(
    show_badge: bool,
    channel_id: Option<&str>,
    subscribed_ids: &[String],
) -> bool {
    show_badge
        && channel_id.is_some_and(|id| !id.is_empty() && subscribed_ids.iter().any(|s| s == id))
}

/// Whether this playlist is pinned to the top of the Playlists page.
pub fn is_pinned_to_top(can_pin: bool, pinned_ids: &[String], playlist_id: &str) -> bool {
    can_pin && pinned_ids.iter().any(|id| id == playlist_id)
}

/// Toggles pinning: the ID moves to the end when pinning, and is removed
/// when unpinning; other entries keep their order.
pub fn toggle_pinned(pinned_ids: &[String], playlist_id: &str, pin: bool) -> Vec<String> {
    let mut result: Vec<String> = pinned_ids
        .iter()
        .filter(|id| id.as_str() != playlist_id)
        .cloned()
        .collect();
    if pin {
        result.push(playlist_id.to_string());
    }
    result
}

/// Whether this playlist is the quick-bookmark target: both IDs present
/// and equal. An empty-string ID can still match.
pub fn marked_as_quick_bookmark_target(playlist_id: Option<&str>, target_id: Option<&str>) -> bool {
    match (playlist_id, target_id) {
        (Some(id), Some(target)) => id == target,
        _ => false,
    }
}

/// The download count: downloadable videos for a user playlist, the
/// metadata count otherwise.
pub fn download_video_count(
    user_playlist: bool,
    downloadable_count: i64,
    metadata_count: i64,
) -> i64 {
    if user_playlist {
        downloadable_count
    } else {
        metadata_count
    }
}

/// Which menu entries the playlist menu contains, in order.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MenuInclusion {
    pub open_new_tab: bool,
    pub open_new_window: bool,
    pub open_incognito_tab: bool,
    /// A separator follows the open-in entries when any exist.
    pub open_separator: bool,
    pub external_player: bool,
    pub download: bool,
    pub pin: bool,
    pub groups: bool,
    pub quick_bookmark: bool,
    pub remove_bookmark: bool,
    pub copy_youtube_link: bool,
}

/// Inputs to the menu inclusion decision.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MenuInputs {
    pub tabs_enabled: bool,
    pub is_electron: bool,
    pub incognito_tabs_enabled: bool,
    pub external_player_set: bool,
    pub user_playlist: bool,
    pub supports_yt_dlp: bool,
    pub downloads_enabled: bool,
    pub download_count: i64,
    pub can_pin: bool,
    pub has_group_editor: bool,
    pub is_bookmark: bool,
    pub youtube_playlist_id_present: bool,
}

pub fn menu_inclusion(inputs: MenuInputs) -> MenuInclusion {
    let open_new_tab = inputs.tabs_enabled;
    let open_new_window = inputs.is_electron;
    let open_incognito_tab = inputs.incognito_tabs_enabled;
    MenuInclusion {
        open_new_tab,
        open_new_window,
        open_incognito_tab,
        open_separator: open_new_tab || open_new_window || open_incognito_tab,
        external_player: inputs.external_player_set && !inputs.user_playlist,
        download: inputs.supports_yt_dlp && inputs.downloads_enabled && inputs.download_count > 0,
        pin: inputs.can_pin,
        groups: inputs.has_group_editor,
        quick_bookmark: inputs.user_playlist,
        remove_bookmark: inputs.is_bookmark,
        copy_youtube_link: inputs.youtube_playlist_id_present,
    }
}

/// The YouTube playlist ID behind the copy-link entry: for a user playlist
/// the synced ID, falling back with `??` to the source ID (an empty synced
/// ID is kept); otherwise the playlist's own ID. `None` hides the entry,
/// as does an empty string.
pub fn youtube_playlist_id<'a>(
    user_playlist: bool,
    synced_id: Option<&'a str>,
    source_id: Option<&'a str>,
    playlist_id: Option<&'a str>,
) -> Option<&'a str> {
    let id = if user_playlist {
        synced_id.or(source_id)
    } else {
        playlist_id
    };
    id.filter(|id| !id.is_empty())
}

/// JavaScript `encodeURIComponent`: everything but letters, digits, and
/// `- _ . ! ~ * ' ( )` is percent-encoded as UTF-8.
pub fn encode_uri_component(value: &str) -> String {
    let mut result = String::new();
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric()
            || matches!(
                byte,
                b'-' | b'_' | b'.' | b'!' | b'~' | b'*' | b'\'' | b'(' | b')'
            )
        {
            result.push(byte as char);
        } else {
            result.push_str(&format!("%{byte:02X}"));
        }
    }
    result
}

/// The copied YouTube playlist link.
pub fn youtube_playlist_url(playlist_id: &str) -> String {
    format!(
        "https://www.youtube.com/playlist?list={}",
        encode_uri_component(playlist_id)
    )
}

/// The groups submenu shape: one checkbox per group, a separator only when
/// groups exist, then the new-group entry.
pub fn group_submenu_has_separator(group_count: usize) -> bool {
    group_count > 0
}

/// The title attribute: the full title only while a title line limit is
/// set, else `null`.
pub fn title_attribute(title_line_limit: i64, title: Option<&str>) -> Option<String> {
    if title_line_limit > 0 {
        title.map(str::to_string)
    } else {
        None
    }
}

/// Whether the channel name links: a channel ID and links enabled.
pub fn channel_name_links(channel_id: Option<&str>, enable_channel_links: bool) -> bool {
    channel_id.is_some_and(|id| !id.is_empty()) && enable_channel_links
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identity_flags() {
        assert!(is_user_playlist(Some("")));
        assert!(!is_user_playlist(None));
        assert!(is_playlist_bookmark(Some(true)));
        assert!(!is_playlist_bookmark(Some(false)));
        assert!(!is_playlist_bookmark(None));
        let props = FtListPlaylistProps::default();
        assert_eq!(props.search_query_text, "");
        assert!(!props.show_grab_bar);
    }

    #[test]
    fn type_icon_precedence() {
        assert_eq!(playlist_type_icon(false, true, true, true, true), "podcast");
        assert_eq!(playlist_type_icon(false, false, true, true, true), "music");
        assert_eq!(
            playlist_type_icon(false, false, false, true, true),
            "graduation-cap"
        );
        assert_eq!(playlist_type_icon(false, false, false, false, true), "tv");
        assert_eq!(playlist_type_icon(true, true, true, true, true), "list");
        assert_eq!(
            playlist_type_icon(false, false, false, false, false),
            "list"
        );
    }

    #[test]
    fn user_metadata_thumbnail_fallbacks() {
        let meta = user_playlist_metadata("id", Some("T"), Some(""), Some("first"), 3);
        assert_eq!(meta.thumbnail_url, "first");
        assert_eq!(meta.default_thumbnail_url.as_deref(), Some("first"));
        assert_eq!(meta.channel_name.as_deref(), Some(""));
        let custom = user_playlist_metadata("id", None, Some("custom"), None, 0);
        assert_eq!(custom.thumbnail_url, "custom");
        assert_eq!(
            custom.default_thumbnail_url.as_deref(),
            Some(THUMBNAIL_PLACEHOLDER)
        );
        assert_eq!(custom.title, None);
    }

    #[test]
    fn invidious_thumbnail_rules() {
        let base = InvidiousThumbnail {
            playlist_thumbnail: Some("https://i.ytimg.com/vi/x/hqdefault.jpg".into()),
            backend_preference: "invidious".into(),
            invidious_instance_url: "https://inv.example".into(),
            ..InvidiousThumbnail::default()
        };
        assert_eq!(
            invidious_thumbnail_url(&base),
            "https://inv.example/vi/x/maxresdefault.jpg"
        );
        let yattee = InvidiousThumbnail {
            backend_preference: "yattee".into(),
            ..base.clone()
        };
        assert_eq!(
            invidious_thumbnail_url(&yattee),
            "https://i.ytimg.com/vi/x/maxresdefault.jpg"
        );
        let bookmark_local = InvidiousThumbnail {
            backend_preference: "local".into(),
            is_bookmark: true,
            ..base.clone()
        };
        assert_eq!(
            invidious_thumbnail_url(&bookmark_local),
            "https://i.ytimg.com/vi/x/maxresdefault.jpg"
        );
        let no_proxy = InvidiousThumbnail {
            proxy_thumbnail: Some(false),
            ..base.clone()
        };
        assert_eq!(
            invidious_thumbnail_url(&no_proxy),
            "https://i.ytimg.com/vi/x/hqdefault.jpg"
        );
        let empty = InvidiousThumbnail {
            playlist_thumbnail: Some(String::new()),
            ..base
        };
        assert_eq!(invidious_thumbnail_url(&empty), THUMBNAIL_PLACEHOLDER);
    }

    #[test]
    fn thumbnail_upgrade_edges() {
        assert_eq!(
            upgrade_thumbnail_size("a/mqdefault.webp?x=1"),
            "a/maxresdefault.webp?x=1"
        );
        assert_eq!(
            upgrade_thumbnail_size("a/sddefault.jpg#frag"),
            "a/maxresdefault.jpg#frag"
        );
        assert_eq!(upgrade_thumbnail_size("a/hqdefault.png"), "a/hqdefault.png");
        assert_eq!(
            upgrade_thumbnail_size("a/hqdefault.jpg/extra"),
            "a/hqdefault.jpg/extra"
        );
        assert_eq!(
            upgrade_thumbnail_size("a/maxresdefault.jpg"),
            "a/maxresdefault.jpg"
        );
    }

    #[test]
    fn title_display_truncation() {
        assert_eq!(title_for_display(None), "");
        assert_eq!(title_for_display(Some("short")), "short");
        let exact = "a".repeat(255);
        assert_eq!(title_for_display(Some(&exact)), exact);
        let long = "a".repeat(256);
        assert_eq!(
            title_for_display(Some(&long)),
            format!("{}...", "a".repeat(255))
        );
        let emoji = "😀".repeat(128);
        let shown = title_for_display(Some(&emoji));
        assert!(shown.ends_with("..."));
        assert_eq!(shown.chars().count(), 127 + 1 + 3);
    }

    #[test]
    fn thumbnail_and_count_display() {
        assert_eq!(thumbnail_for_display("hidden", "u"), THUMBNAIL_PLACEHOLDER);
        assert_eq!(thumbnail_for_display("start", "u"), "u");
        assert_eq!(download_thumbnail(true, "start", Some("d"), "s"), "d");
        assert_eq!(download_thumbnail(true, "hidden", Some("d"), "s"), "s");
        assert_eq!(download_thumbnail(false, "start", Some("d"), "s"), "s");
        assert_eq!(count_badge_text(Some("12 videos"), -1), "12 videos");
        assert_eq!(count_badge_text(Some(""), 5), "");
        assert_eq!(count_badge_text(None, -1), "∞");
        assert_eq!(count_badge_text(None, 0), "0");
        assert!(has_count_text(Some("x")));
        assert!(!has_count_text(Some("")));
    }

    #[test]
    fn playlist_link_query() {
        let link = playlist_page_link("pl", false, "q", Some("thumb"), true);
        assert_eq!(link.path, "/playlist/pl");
        assert_eq!(
            link.query,
            vec![
                ("playlistType".to_string(), "".to_string()),
                ("searchQueryText".to_string(), "q".to_string()),
                ("playlistThumbnail".to_string(), "thumb".to_string()),
                ("show".to_string(), "1".to_string()),
            ]
        );
        let user = playlist_page_link("pl", true, "", Some("thumb"), true);
        assert_eq!(user.query.len(), 2);
        assert_eq!(user.query[0].1, "user");
        let empty_thumb = playlist_page_link("pl", false, "", Some(""), false);
        assert_eq!(empty_thumb.query.len(), 2);
    }

    #[test]
    fn avatar_badge_and_pin_rules() {
        assert!(show_channel_avatar(false, "result", Some("C"), Some("c1")));
        assert!(show_channel_avatar(
            false,
            "youtubeShort",
            Some("C"),
            Some("c1")
        ));
        assert!(!show_channel_avatar(false, "grid", Some("C"), Some("c1")));
        assert!(!show_channel_avatar(true, "result", Some("C"), Some("c1")));
        assert!(!show_channel_avatar(false, "result", Some(""), Some("c1")));
        let subscribed = vec!["c1".to_string()];
        assert!(channel_subscribed(true, Some("c1"), &subscribed));
        assert!(!channel_subscribed(false, Some("c1"), &subscribed));
        assert!(!channel_subscribed(true, Some(""), &subscribed));
        let pinned = vec!["a".to_string(), "b".to_string()];
        assert!(is_pinned_to_top(true, &pinned, "a"));
        assert!(!is_pinned_to_top(false, &pinned, "a"));
        assert_eq!(toggle_pinned(&pinned, "a", true), vec!["b", "a"]);
        assert_eq!(toggle_pinned(&pinned, "a", false), vec!["b"]);
        assert_eq!(toggle_pinned(&pinned, "c", true), vec!["a", "b", "c"]);
    }

    #[test]
    fn quick_bookmark_and_download_count() {
        assert!(marked_as_quick_bookmark_target(Some(""), Some("")));
        assert!(!marked_as_quick_bookmark_target(None, None));
        assert!(!marked_as_quick_bookmark_target(Some("a"), Some("b")));
        assert_eq!(download_video_count(true, 4, 9), 4);
        assert_eq!(download_video_count(false, 4, 9), 9);
    }

    #[test]
    fn menu_inclusion_rules() {
        let menu = menu_inclusion(MenuInputs {
            tabs_enabled: true,
            external_player_set: true,
            supports_yt_dlp: true,
            downloads_enabled: true,
            download_count: 2,
            can_pin: true,
            has_group_editor: true,
            youtube_playlist_id_present: true,
            ..MenuInputs::default()
        });
        assert!(menu.open_new_tab && menu.open_separator);
        assert!(menu.external_player && menu.download && menu.pin && menu.groups);
        assert!(!menu.quick_bookmark && !menu.remove_bookmark);
        assert!(menu.copy_youtube_link);
        let user = menu_inclusion(MenuInputs {
            user_playlist: true,
            external_player_set: true,
            is_bookmark: true,
            ..MenuInputs::default()
        });
        assert!(!user.open_separator && !user.external_player);
        assert!(user.quick_bookmark && user.remove_bookmark);
        let no_download = menu_inclusion(MenuInputs {
            supports_yt_dlp: true,
            downloads_enabled: true,
            download_count: 0,
            ..MenuInputs::default()
        });
        assert!(!no_download.download);
    }

    #[test]
    fn youtube_id_and_encoding() {
        assert_eq!(
            youtube_playlist_id(true, Some(""), Some("src"), Some("pl")),
            None
        );
        assert_eq!(
            youtube_playlist_id(true, None, Some("src"), Some("pl")),
            Some("src")
        );
        assert_eq!(
            youtube_playlist_id(false, Some("s"), None, Some("pl")),
            Some("pl")
        );
        assert_eq!(encode_uri_component("a b&c/d?e"), "a%20b%26c%2Fd%3Fe");
        assert_eq!(encode_uri_component("AZaz09-_.!~*'()"), "AZaz09-_.!~*'()");
        assert_eq!(encode_uri_component("é"), "%C3%A9");
        assert_eq!(
            youtube_playlist_url("PL x"),
            "https://www.youtube.com/playlist?list=PL%20x"
        );
        assert!(group_submenu_has_separator(1));
        assert!(!group_submenu_has_separator(0));
        assert_eq!(title_attribute(2, Some("T")).as_deref(), Some("T"));
        assert_eq!(title_attribute(0, Some("T")), None);
        assert!(channel_name_links(Some("c"), true));
        assert!(!channel_name_links(Some(""), true));
    }
}

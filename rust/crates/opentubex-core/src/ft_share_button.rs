//! Port of the pure logic in
//! `src/renderer/components/FtShareButton/FtShareButton.vue`.
//!
//! Caller boundary: rendering the dropdown, the store getters (current
//! Invidious instance, backend preference, user playlists), platform
//! share support, clipboard and external-link opening, the timestamp
//! getter, `appendTimestamp`'s per-site format, and translation stay
//! with the caller. This module holds the share-target rules, the URL
//! building, the menu sections, and the timestamp decision. There is
//! no JS unit test for this component; the tests below follow the
//! source branches.

/// Default of the `shareTargetType` prop.
pub const DEFAULT_SHARE_TARGET_TYPE: &str = "Video";
/// Default of the `externalUrl` prop.
pub const DEFAULT_EXTERNAL_URL: &str = "";
/// Default of the `playlistId` prop.
pub const DEFAULT_PLAYLIST_ID: &str = "";
/// Default of the `dropdownPositionY` prop.
pub const DEFAULT_DROPDOWN_POSITION_Y: &str = "bottom";
/// Default of the `dropdownPortal` prop.
pub const DEFAULT_DROPDOWN_PORTAL: bool = false;
/// Default of the `size` prop.
pub const DEFAULT_SIZE: u32 = 20;
/// Default of the `theme` prop.
pub const DEFAULT_THEME: &str = "secondary";
/// The button's icon.
pub const ICON: [&str; 2] = ["fas", "share-nodes"];
/// The timestamp row's icon.
pub const TIMESTAMP_ICON: [&str; 2] = ["fas", "clock"];

/// What is being shared. Only the exact prop strings count; anything
/// else is none of the four, which the source treats as a video for
/// the title and the timestamp but not for the embed or the
/// timestamp row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShareTarget {
    Channel,
    Playlist,
    Post,
    Video,
    Other,
}

/// The `isChannel`/`isPlaylist`/`isPost`/`isVideo` computeds.
pub fn share_target(share_target_type: &str) -> ShareTarget {
    match share_target_type {
        "Channel" => ShareTarget::Channel,
        "Playlist" => ShareTarget::Playlist,
        "Post" => ShareTarget::Post,
        "Video" => ShareTarget::Video,
        _ => ShareTarget::Other,
    }
}

/// `shareTitle`: the translation key for the target, defaulting to
/// the video title for unknown types.
pub fn share_title_key(target: ShareTarget) -> &'static str {
    match target {
        ShareTarget::Channel => "Share.Share Channel",
        ShareTarget::Playlist => "Share.Share Playlist",
        ShareTarget::Post => "Share.Share Post",
        ShareTarget::Video | ShareTarget::Other => "Share.Share Video",
    }
}

/// Whether the include-timestamp row shows: a video with either no
/// external URL or a timestamp getter.
pub fn timestamp_row_shown(
    target: ShareTarget,
    external_url: &str,
    has_get_timestamp: bool,
) -> bool {
    target == ShareTarget::Video && (external_url.is_empty() || has_get_timestamp)
}

/// The prop validation the source logs: a video with neither an
/// external URL nor a timestamp getter is an error.
pub fn timestamp_prop_error(
    target: ShareTarget,
    external_url: &str,
    has_get_timestamp: bool,
) -> bool {
    target == ShareTarget::Video && external_url.is_empty() && !has_get_timestamp
}

/// `externalHostname`: the hostname of the external URL, empty when it
/// does not parse. Mirrors the `URL` hostname: lowercased, without
/// port or userinfo, IPv6 brackets kept.
pub fn external_hostname(external_url: &str) -> String {
    let Some((scheme, rest)) = external_url.split_once("://") else {
        return String::new();
    };
    if scheme.is_empty()
        || !scheme
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
        || !scheme
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic())
    {
        return String::new();
    }
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let host_port = authority.rsplit('@').next().unwrap_or_default();
    let host = if let Some(end) = host_port.find(']') {
        &host_port[..=end]
    } else {
        host_port.split(':').next().unwrap_or_default()
    };
    if host.is_empty() || host.chars().any(char::is_whitespace) {
        return String::new();
    }
    host.to_lowercase()
}

/// `selectedUserPlaylist` is looked up only with a non-empty playlist
/// id; `None` here is the prop being `null`/`undefined`.
pub fn user_playlist_looked_up(playlist_id: Option<&str>) -> bool {
    matches!(playlist_id, Some(id) if !id.is_empty())
}

/// `playlistSharable`: a playlist id that is not one of the user's own
/// playlists. A user playlist id should not be shared.
pub fn playlist_sharable(playlist_id: Option<&str>, user_playlist_exists: bool) -> bool {
    user_playlist_looked_up(playlist_id) && !user_playlist_exists
}

/// `invidiousURL` for the target. The video form carries the playlist
/// only when it is sharable.
pub fn invidious_url(
    instance_url: &str,
    target: ShareTarget,
    id: &str,
    playlist_id: &str,
    sharable: bool,
) -> String {
    match target {
        ShareTarget::Channel => format!("{instance_url}/channel/{id}"),
        ShareTarget::Playlist => format!("{instance_url}/playlist?list={id}"),
        ShareTarget::Post => format!("{instance_url}/post/{id}"),
        ShareTarget::Video | ShareTarget::Other => {
            let mut url = format!("{instance_url}/watch?v={id}");
            if sharable {
                url.push_str(&format!("&list={playlist_id}"));
            }
            url
        }
    }
}

/// `invidiousEmbedURL`: the videoseries form for playlists, the plain
/// embed otherwise (including channels and posts, which never show
/// it).
pub fn invidious_embed_url(instance_url: &str, target: ShareTarget, id: &str) -> String {
    if target == ShareTarget::Playlist {
        format!("{instance_url}/embed/videoseries?list={id}")
    } else {
        format!("{instance_url}/embed/{id}")
    }
}

/// `youtubeURL` for the target. The video form carries the playlist
/// only when it is sharable; `index` is ignored, as in the source.
pub fn youtube_url(target: ShareTarget, id: &str, playlist_id: &str, sharable: bool) -> String {
    match target {
        ShareTarget::Channel => format!("https://www.youtube.com/channel/{id}"),
        ShareTarget::Playlist => format!("https://youtube.com/playlist?list={id}"),
        ShareTarget::Post => format!("https://www.youtube.com/post/{id}"),
        ShareTarget::Video | ShareTarget::Other => {
            let mut url = format!("https://www.youtube.com/watch?v={id}");
            if sharable {
                url.push_str(&format!("&list={playlist_id}"));
            }
            url
        }
    }
}

/// `youtubeShareURL`: like `youtubeURL`, but the video form is the
/// short `youtu.be` link.
pub fn youtube_share_url(
    target: ShareTarget,
    id: &str,
    playlist_id: &str,
    sharable: bool,
) -> String {
    match target {
        ShareTarget::Video | ShareTarget::Other => {
            let mut url = format!("https://youtu.be/{id}");
            if sharable {
                url.push_str(&format!("?list={playlist_id}"));
            }
            url
        }
        _ => youtube_url(target, id, playlist_id, sharable),
    }
}

/// `youtubeEmbedURL` on the no-cookie host.
pub fn youtube_embed_url(target: ShareTarget, id: &str) -> String {
    if target == ShareTarget::Playlist {
        format!("https://www.youtube-nocookie.com/embed/videoseries?list={id}")
    } else {
        format!("https://www.youtube-nocookie.com/embed/{id}")
    }
}

/// Which link an action runs on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SectionKind {
    External,
    Youtube,
    Invidious,
}

/// What an action does with its section's link.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActionKind {
    Share,
    Copy,
    Open,
    CopyEmbed,
    OpenEmbed,
}

/// One menu action: icon, label translation key, and whether a divider
/// precedes it (the first embed action).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShareAction {
    pub section: SectionKind,
    pub kind: ActionKind,
    pub icon: [&'static str; 2],
    pub label_key: &'static str,
    pub embed_start: bool,
}

/// One menu section. `label` is the external hostname; the YouTube and
/// Invidious sections render their logos instead.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShareSection {
    pub id: String,
    pub kind: SectionKind,
    pub label: Option<String>,
    pub actions: Vec<ShareAction>,
}

/// `linkActions`: share (only where platform share is supported), copy,
/// open, and the embed pair when there is an embed.
pub fn link_actions(section: SectionKind, can_share: bool, has_embed: bool) -> Vec<ShareAction> {
    let mut actions = Vec::new();
    if can_share {
        actions.push(ShareAction {
            section,
            kind: ActionKind::Share,
            icon: ["fas", "share-nodes"],
            label_key: "Share.Share Link",
            embed_start: false,
        });
    }
    actions.push(ShareAction {
        section,
        kind: ActionKind::Copy,
        icon: ["fas", "copy"],
        label_key: "Share.Copy Link",
        embed_start: false,
    });
    actions.push(ShareAction {
        section,
        kind: ActionKind::Open,
        icon: ["fas", "globe"],
        label_key: "Share.Open Link",
        embed_start: false,
    });
    if has_embed {
        actions.push(ShareAction {
            section,
            kind: ActionKind::CopyEmbed,
            icon: ["fas", "copy"],
            label_key: "Share.Copy Embed",
            embed_start: true,
        });
        actions.push(ShareAction {
            section,
            kind: ActionKind::OpenEmbed,
            icon: ["fas", "globe"],
            label_key: "Share.Open Embed",
            embed_start: false,
        });
    }
    actions
}

/// Whether embed actions exist for the target: videos and playlists.
pub fn has_embed(target: ShareTarget) -> bool {
    matches!(target, ShareTarget::Video | ShareTarget::Playlist)
}

/// `shareSections`: an external URL replaces everything with one
/// section labeled by its hostname and no embed; otherwise YouTube,
/// plus Invidious while an Invidious instance is in use. `section_id`
/// is the caller's `useId` value.
pub fn share_sections(
    section_id: &str,
    target: ShareTarget,
    external_url: &str,
    can_share: bool,
    show_invidious_options: bool,
) -> Vec<ShareSection> {
    if !external_url.is_empty() {
        return vec![ShareSection {
            id: format!("{section_id}-external"),
            kind: SectionKind::External,
            label: Some(external_hostname(external_url)),
            actions: link_actions(SectionKind::External, can_share, false),
        }];
    }
    let embed = has_embed(target);
    let mut sections = vec![ShareSection {
        id: format!("{section_id}-youtube"),
        kind: SectionKind::Youtube,
        label: None,
        actions: link_actions(SectionKind::Youtube, can_share, embed),
    }];
    if show_invidious_options {
        sections.push(ShareSection {
            id: format!("{section_id}-invidious"),
            kind: SectionKind::Invidious,
            label: None,
            actions: link_actions(SectionKind::Invidious, can_share, embed),
        });
    }
    sections
}

/// Whether a divider precedes the section: every section after the
/// first.
pub fn section_divider_before(section_index: usize) -> bool {
    section_index > 0
}

/// The include-timestamp toggle state, starting off.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct IncludeTimestamp {
    pub value: bool,
}

impl IncludeTimestamp {
    pub fn new() -> Self {
        Self { value: false }
    }

    /// `updateIncludeTimestamp`: the switch change flips the value
    /// rather than taking the switch's own.
    pub fn toggle(&mut self) {
        self.value = !self.value;
    }
}

/// `getCopySuccessMessage`: the timestamp message wins while the
/// timestamp is included.
pub fn copy_success_message_key(
    include_timestamp: bool,
    default_key: &'static str,
) -> &'static str {
    if include_timestamp {
        "Share.Timestamp Link Copied"
    } else {
        default_key
    }
}

/// The external copy's success message: the timestamp message while
/// included, otherwise none (the clipboard helper's own default).
pub fn external_copy_message_key(include_timestamp: bool) -> Option<&'static str> {
    if include_timestamp {
        Some("Share.Timestamp Link Copied")
    } else {
        None
    }
}

/// The copy success message keys for each link, as the source passes
/// them.
pub fn copy_message_key(section: SectionKind, embed: bool) -> &'static str {
    match (section, embed) {
        (SectionKind::Youtube, false) => "Share.YouTube URL copied to clipboard",
        (SectionKind::Youtube, true) => "Share.YouTube Embed URL copied to clipboard",
        (SectionKind::Invidious, false) => "Share.Invidious URL copied to clipboard",
        (SectionKind::Invidious, true) => "Share.Invidious Embed URL copied to clipboard",
        // The external copy uses `external_copy_message_key` instead.
        (SectionKind::External, _) => "Share.Timestamp Link Copied",
    }
}

/// `getFinalUrl`: channels, playlists, and posts never take a
/// timestamp. Otherwise the timestamp is appended, floored to whole
/// seconds as `Math.floor` does, only while included and a getter
/// exists; `timestamp` is the getter's value when present. The caller
/// supplies `appendTimestamp` with its per-site format.
pub fn final_url(
    url: &str,
    target: ShareTarget,
    include_timestamp: bool,
    timestamp: Option<f64>,
    append_timestamp: impl FnOnce(&str, f64) -> String,
) -> String {
    if matches!(
        target,
        ShareTarget::Channel | ShareTarget::Playlist | ShareTarget::Post
    ) {
        return url.to_string();
    }
    match (include_timestamp, timestamp) {
        (true, Some(seconds)) => append_timestamp(url, seconds.floor()),
        _ => url.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn target_parsing_is_exact() {
        assert_eq!(share_target("Channel"), ShareTarget::Channel);
        assert_eq!(share_target("Playlist"), ShareTarget::Playlist);
        assert_eq!(share_target("Post"), ShareTarget::Post);
        assert_eq!(share_target("Video"), ShareTarget::Video);
        assert_eq!(share_target("video"), ShareTarget::Other);
        assert_eq!(share_target(""), ShareTarget::Other);
        assert_eq!(DEFAULT_SHARE_TARGET_TYPE, "Video");
    }

    #[test]
    fn title_keys_default_to_video() {
        assert_eq!(share_title_key(ShareTarget::Channel), "Share.Share Channel");
        assert_eq!(
            share_title_key(ShareTarget::Playlist),
            "Share.Share Playlist"
        );
        assert_eq!(share_title_key(ShareTarget::Post), "Share.Share Post");
        assert_eq!(share_title_key(ShareTarget::Video), "Share.Share Video");
        assert_eq!(share_title_key(ShareTarget::Other), "Share.Share Video");
    }

    #[test]
    fn timestamp_row_and_prop_error() {
        assert!(timestamp_row_shown(ShareTarget::Video, "", true));
        assert!(timestamp_row_shown(
            ShareTarget::Video,
            "https://example.com/v",
            true
        ));
        assert!(!timestamp_row_shown(
            ShareTarget::Video,
            "https://example.com/v",
            false
        ));
        assert!(!timestamp_row_shown(ShareTarget::Channel, "", true));
        assert!(!timestamp_row_shown(ShareTarget::Other, "", true));
        assert!(timestamp_prop_error(ShareTarget::Video, "", false));
        assert!(!timestamp_prop_error(ShareTarget::Video, "", true));
        assert!(!timestamp_prop_error(
            ShareTarget::Video,
            "https://example.com/v",
            false
        ));
        assert!(!timestamp_prop_error(ShareTarget::Playlist, "", false));
    }

    #[test]
    fn hostname_extraction() {
        assert_eq!(
            external_hostname("https://www.Example.com:8443/watch?v=1"),
            "www.example.com"
        );
        assert_eq!(
            external_hostname("https://user:pass@host.example/path"),
            "host.example"
        );
        assert_eq!(external_hostname("http://[::1]:8080/v"), "[::1]");
        assert_eq!(external_hostname("not a url"), "");
        assert_eq!(external_hostname("/relative/path"), "");
        assert_eq!(external_hostname(""), "");
        assert_eq!(external_hostname("https:///path"), "");
    }

    #[test]
    fn playlist_sharable_rules() {
        assert!(playlist_sharable(Some("PL123"), false));
        assert!(!playlist_sharable(Some("PL123"), true));
        assert!(!playlist_sharable(Some(""), false));
        assert!(!playlist_sharable(None, false));
        assert!(user_playlist_looked_up(Some("PL123")));
        assert!(!user_playlist_looked_up(Some("")));
        assert!(!user_playlist_looked_up(None));
    }

    #[test]
    fn invidious_urls() {
        let instance = "https://inv.example";
        assert_eq!(
            invidious_url(instance, ShareTarget::Channel, "UC1", "", false),
            "https://inv.example/channel/UC1"
        );
        assert_eq!(
            invidious_url(instance, ShareTarget::Playlist, "PL1", "", false),
            "https://inv.example/playlist?list=PL1"
        );
        assert_eq!(
            invidious_url(instance, ShareTarget::Post, "P1", "", false),
            "https://inv.example/post/P1"
        );
        assert_eq!(
            invidious_url(instance, ShareTarget::Video, "V1", "PL1", true),
            "https://inv.example/watch?v=V1&list=PL1"
        );
        assert_eq!(
            invidious_url(instance, ShareTarget::Video, "V1", "PL1", false),
            "https://inv.example/watch?v=V1"
        );
        assert_eq!(
            invidious_embed_url(instance, ShareTarget::Playlist, "PL1"),
            "https://inv.example/embed/videoseries?list=PL1"
        );
        assert_eq!(
            invidious_embed_url(instance, ShareTarget::Video, "V1"),
            "https://inv.example/embed/V1"
        );
    }

    #[test]
    fn youtube_urls() {
        assert_eq!(
            youtube_url(ShareTarget::Channel, "UC1", "", false),
            "https://www.youtube.com/channel/UC1"
        );
        assert_eq!(
            youtube_url(ShareTarget::Playlist, "PL1", "", false),
            "https://youtube.com/playlist?list=PL1"
        );
        assert_eq!(
            youtube_url(ShareTarget::Post, "P1", "", false),
            "https://www.youtube.com/post/P1"
        );
        assert_eq!(
            youtube_url(ShareTarget::Video, "V1", "PL1", true),
            "https://www.youtube.com/watch?v=V1&list=PL1"
        );
        assert_eq!(
            youtube_share_url(ShareTarget::Video, "V1", "PL1", true),
            "https://youtu.be/V1?list=PL1"
        );
        assert_eq!(
            youtube_share_url(ShareTarget::Video, "V1", "", false),
            "https://youtu.be/V1"
        );
        assert_eq!(
            youtube_share_url(ShareTarget::Channel, "UC1", "", false),
            "https://www.youtube.com/channel/UC1"
        );
        assert_eq!(
            youtube_embed_url(ShareTarget::Playlist, "PL1"),
            "https://www.youtube-nocookie.com/embed/videoseries?list=PL1"
        );
        assert_eq!(
            youtube_embed_url(ShareTarget::Video, "V1"),
            "https://www.youtube-nocookie.com/embed/V1"
        );
    }

    #[test]
    fn external_url_replaces_all_sections() {
        let sections = share_sections(
            "id1",
            ShareTarget::Video,
            "https://www.example.com/watch",
            true,
            true,
        );
        assert_eq!(sections.len(), 1);
        assert_eq!(sections[0].id, "id1-external");
        assert_eq!(sections[0].kind, SectionKind::External);
        assert_eq!(sections[0].label.as_deref(), Some("www.example.com"));
        let kinds: Vec<ActionKind> = sections[0].actions.iter().map(|a| a.kind).collect();
        assert_eq!(
            kinds,
            vec![ActionKind::Share, ActionKind::Copy, ActionKind::Open]
        );
    }

    #[test]
    fn youtube_and_invidious_sections_with_embed() {
        let sections = share_sections("id1", ShareTarget::Video, "", false, true);
        assert_eq!(sections.len(), 2);
        assert_eq!(sections[0].id, "id1-youtube");
        assert_eq!(sections[1].id, "id1-invidious");
        assert_eq!(sections[0].label, None);
        let kinds: Vec<ActionKind> = sections[0].actions.iter().map(|a| a.kind).collect();
        assert_eq!(
            kinds,
            vec![
                ActionKind::Copy,
                ActionKind::Open,
                ActionKind::CopyEmbed,
                ActionKind::OpenEmbed
            ]
        );
        assert!(sections[0].actions[2].embed_start);
        assert!(!sections[0].actions[3].embed_start);
        assert!(!section_divider_before(0));
        assert!(section_divider_before(1));
    }

    #[test]
    fn channel_has_no_embed_and_no_invidious_when_unused() {
        let sections = share_sections("id1", ShareTarget::Channel, "", true, false);
        assert_eq!(sections.len(), 1);
        assert_eq!(sections[0].actions.len(), 3);
        assert!(!has_embed(ShareTarget::Channel));
        assert!(!has_embed(ShareTarget::Post));
        assert!(!has_embed(ShareTarget::Other));
        assert!(has_embed(ShareTarget::Playlist));
    }

    #[test]
    fn toggle_flips_the_value() {
        let mut include = IncludeTimestamp::new();
        assert!(!include.value);
        include.toggle();
        assert!(include.value);
        include.toggle();
        assert!(!include.value);
    }

    #[test]
    fn copy_messages() {
        assert_eq!(
            copy_success_message_key(true, "Share.YouTube URL copied to clipboard"),
            "Share.Timestamp Link Copied"
        );
        assert_eq!(
            copy_success_message_key(false, "Share.YouTube URL copied to clipboard"),
            "Share.YouTube URL copied to clipboard"
        );
        assert_eq!(
            external_copy_message_key(true),
            Some("Share.Timestamp Link Copied")
        );
        assert_eq!(external_copy_message_key(false), None);
        assert_eq!(
            copy_message_key(SectionKind::Invidious, true),
            "Share.Invidious Embed URL copied to clipboard"
        );
    }

    #[test]
    fn final_url_appends_floored_timestamp_for_videos() {
        let append = |url: &str, seconds: f64| format!("{url}&t={seconds}");
        assert_eq!(
            final_url(
                "https://youtu.be/V1",
                ShareTarget::Video,
                true,
                Some(61.9),
                append
            ),
            "https://youtu.be/V1&t=61"
        );
        // Unknown types take a timestamp too, as in the source.
        assert_eq!(
            final_url(
                "https://youtu.be/V1",
                ShareTarget::Other,
                true,
                Some(5.0),
                append
            ),
            "https://youtu.be/V1&t=5"
        );
        assert_eq!(
            final_url(
                "https://youtu.be/V1",
                ShareTarget::Video,
                false,
                Some(61.9),
                append
            ),
            "https://youtu.be/V1"
        );
        assert_eq!(
            final_url(
                "https://youtu.be/V1",
                ShareTarget::Video,
                true,
                None,
                append
            ),
            "https://youtu.be/V1"
        );
    }

    #[test]
    fn final_url_never_timestamps_other_targets() {
        let append = |url: &str, seconds: f64| format!("{url}&t={seconds}");
        for target in [
            ShareTarget::Channel,
            ShareTarget::Playlist,
            ShareTarget::Post,
        ] {
            assert_eq!(
                final_url("https://example.com/x", target, true, Some(61.9), append),
                "https://example.com/x"
            );
        }
    }
}

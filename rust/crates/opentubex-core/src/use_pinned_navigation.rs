//! Port of `src/renderer/composables/usePinnedNavigation.js`.
//!
//! Caller boundary: the store getters, merging pinned-channel metadata
//! over the channel, `isPlatformEnabled`, the platform channel route,
//! the Invidious image rewrite, and `getSavedVideoThumbnailUrl` stay
//! with the caller. This module owns whether a pinned channel shows,
//! its thumbnail resizing, the pinned-playlist ordering, and which
//! thumbnail a pinned playlist uses.

/// A pinned channel after the caller merged its metadata over it.
#[derive(Debug, Clone, Copy)]
pub struct PinnedChannel<'a> {
    pub id: &'a str,
    /// The other platform it belongs to, if any. An empty string is
    /// falsy in the source and counts as no platform.
    pub platform: Option<&'a str>,
    pub thumbnail: Option<&'a str>,
}

/// How a pinned channel appears in the navigation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PinnedChannelEntry {
    /// A channel of a platform the user does not use: not shown.
    Hidden,
    /// A channel of another platform: the caller fills in the platform
    /// route and keeps the channel (and its thumbnail) as merged.
    Platform,
    /// A YouTube channel at `/channel/<id>`. `thumbnail` is already
    /// resized; when `rewrite_for_invidious` is set the caller runs it
    /// through the Invidious image rewrite for the current instance.
    YouTube {
        route_path: String,
        thumbnail: Option<String>,
        rewrite_for_invidious: bool,
    },
}

/// Decide one pinned channel. `platform_enabled` is the caller's
/// `isPlatformEnabled(channel.platform)`, only consulted for channels
/// of another platform; `backend_preference` is the raw setting value.
pub fn pinned_channel_entry(
    channel: &PinnedChannel,
    platform_enabled: bool,
    backend_preference: &str,
) -> PinnedChannelEntry {
    if matches!(channel.platform, Some(platform) if !platform.is_empty()) {
        return if platform_enabled {
            PinnedChannelEntry::Platform
        } else {
            PinnedChannelEntry::Hidden
        };
    }
    PinnedChannelEntry::YouTube {
        route_path: format!("/channel/{}", channel.id),
        thumbnail: channel.thumbnail.map(resize_thumbnail),
        rewrite_for_invidious: backend_preference == "invidious",
    }
}

/// `thumbnail.replace(/=s\d+/, '=s35')`: the first `=s<digits>` size
/// marker becomes `=s35`; a thumbnail without one is kept as is.
pub fn resize_thumbnail(thumbnail: &str) -> String {
    let bytes = thumbnail.as_bytes();
    let mut index = 0;
    while index + 2 < bytes.len() {
        if bytes[index] == b'=' && bytes[index + 1] == b's' && bytes[index + 2].is_ascii_digit() {
            let mut end = index + 2;
            while end < bytes.len() && bytes[end].is_ascii_digit() {
                end += 1;
            }
            return format!("{}=s35{}", &thumbnail[..index], &thumbnail[end..]);
        }
        index += 1;
    }
    thumbnail.to_owned()
}

/// The pinned playlists in pinned order, as indices into
/// `playlist_ids`: pinned IDs with no matching playlist are dropped,
/// a repeated pinned ID repeats its playlist, and when two playlists
/// share an ID the later one wins (the source builds a `Map`).
pub fn pinned_playlist_indices(pinned_ids: &[&str], playlist_ids: &[&str]) -> Vec<usize> {
    pinned_ids
        .iter()
        .filter_map(|id| playlist_ids.iter().rposition(|playlist| playlist == id))
        .collect()
}

/// Which thumbnail a pinned playlist shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PinnedPlaylistThumbnail<'a> {
    /// No thumbnail: hidden preference, or no usable first video.
    None,
    /// The playlist's custom thumbnail, used as is.
    Custom(&'a str),
    /// The saved thumbnail of the first video, which the caller
    /// resolves with the backend and thumbnail preferences.
    FirstVideo,
}

/// Decide the thumbnail. `first_video_id` is the first video's ID, or
/// `None` when the playlist is empty or that ID is null; an empty
/// string ID still counts, as `'' == null` is false in the source. An
/// empty custom thumbnail is falsy and falls through to the video.
pub fn pinned_playlist_thumbnail<'a>(
    thumbnail_preference: &str,
    custom_thumbnail: Option<&'a str>,
    first_video_id: Option<&str>,
) -> PinnedPlaylistThumbnail<'a> {
    if thumbnail_preference == "hidden" {
        return PinnedPlaylistThumbnail::None;
    }
    if let Some(custom) = custom_thumbnail.filter(|custom| !custom.is_empty()) {
        return PinnedPlaylistThumbnail::Custom(custom);
    }
    if first_video_id.is_none() {
        return PinnedPlaylistThumbnail::None;
    }
    PinnedPlaylistThumbnail::FirstVideo
}

#[cfg(test)]
mod tests {
    use super::*;

    fn channel<'a>(platform: Option<&'a str>, thumbnail: Option<&'a str>) -> PinnedChannel<'a> {
        PinnedChannel {
            id: "UC1",
            platform,
            thumbnail,
        }
    }

    #[test]
    fn platform_channels_show_only_while_the_platform_is_used() {
        assert_eq!(
            pinned_channel_entry(&channel(Some("twitch"), None), true, "local"),
            PinnedChannelEntry::Platform
        );
        assert_eq!(
            pinned_channel_entry(&channel(Some("twitch"), None), false, "local"),
            PinnedChannelEntry::Hidden
        );
        // An empty platform is falsy and takes the YouTube path.
        assert!(matches!(
            pinned_channel_entry(&channel(Some(""), None), false, "local"),
            PinnedChannelEntry::YouTube { .. }
        ));
    }

    #[test]
    fn youtube_channels_route_and_resize_the_thumbnail() {
        let entry = pinned_channel_entry(
            &channel(None, Some("https://yt3.example/avatar=s176-c-k")),
            false,
            "invidious",
        );
        assert_eq!(
            entry,
            PinnedChannelEntry::YouTube {
                route_path: "/channel/UC1".to_owned(),
                thumbnail: Some("https://yt3.example/avatar=s35-c-k".to_owned()),
                rewrite_for_invidious: true,
            }
        );
        let entry = pinned_channel_entry(&channel(None, None), false, "local");
        assert_eq!(
            entry,
            PinnedChannelEntry::YouTube {
                route_path: "/channel/UC1".to_owned(),
                thumbnail: None,
                rewrite_for_invidious: false,
            }
        );
    }

    #[test]
    fn only_the_first_size_marker_is_resized() {
        assert_eq!(resize_thumbnail("a=s88&b=s176"), "a=s35&b=s176");
        assert_eq!(resize_thumbnail("a=s"), "a=s");
        assert_eq!(resize_thumbnail("a=x176"), "a=x176");
        assert_eq!(resize_thumbnail("=s0"), "=s35");
    }

    #[test]
    fn pinned_playlists_keep_order_drop_missing_and_repeat() {
        assert_eq!(
            pinned_playlist_indices(&["b", "gone", "a", "b"], &["a", "b"]),
            vec![1, 0, 1]
        );
        assert_eq!(pinned_playlist_indices(&[], &["a"]), Vec::<usize>::new());
        // A duplicated playlist ID resolves to the later playlist.
        assert_eq!(pinned_playlist_indices(&["a"], &["a", "x", "a"]), vec![2]);
    }

    #[test]
    fn playlist_thumbnail_preference_custom_then_first_video() {
        assert_eq!(
            pinned_playlist_thumbnail("hidden", Some("c"), Some("v")),
            PinnedPlaylistThumbnail::None
        );
        assert_eq!(
            pinned_playlist_thumbnail("default", Some("c"), None),
            PinnedPlaylistThumbnail::Custom("c")
        );
        assert_eq!(
            pinned_playlist_thumbnail("default", Some(""), Some("v")),
            PinnedPlaylistThumbnail::FirstVideo
        );
        assert_eq!(
            pinned_playlist_thumbnail("default", None, Some("")),
            PinnedPlaylistThumbnail::FirstVideo
        );
        assert_eq!(
            pinned_playlist_thumbnail("default", None, None),
            PinnedPlaylistThumbnail::None
        );
    }
}

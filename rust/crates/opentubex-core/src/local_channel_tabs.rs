//! Channel tab decisions, ported from `getLocalChannelVideos`,
//! `getLocalChannelLiveStreams`, `getLocalChannelCommunity`, and the
//! artist-topic releases helpers in
//! `src/renderer/helpers/api/local.js`.
//!
//! Caller boundary: creating the session, executing `/browse`, the
//! off-thread feed processing, and parsing each tab's items stay with
//! the caller, which feeds the facts these decisions read (the current
//! tab's endpoint URL, the music artist name, continuation presence)
//! and performs the fetch each plan names. There is no direct
//! JavaScript unit test for these helpers, so the tests follow the
//! branches of the source.

/// A channel tab the subscription refresh reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChannelTab {
    Videos,
    Live,
    Posts,
}

impl ChannelTab {
    /// The `/browse` params protobuf that opens the tab. These are the
    /// ones YouTube itself uses; the videos one carries empty fields
    /// that cannot be removed without breaking it.
    pub fn browse_params(self) -> &'static str {
        match self {
            ChannelTab::Videos => "EgZ2aWRlb3PyBgQKAjoA",
            ChannelTab::Live => "EgdzdHJlYW1z8gYECgJ6AA%3D%3D",
            ChannelTab::Posts => "EgVwb3N0c_IGBAoCSgA%3D",
        }
    }

    /// The endpoint URL suffix that proves the answer really is this
    /// tab: without the tab, YouTube returns the home tab instead.
    pub fn url_suffix(self) -> &'static str {
        match self {
            ChannelTab::Videos => "/videos",
            ChannelTab::Live => "/streams",
            ChannelTab::Posts => "/posts",
        }
    }
}

/// Whether the answered page is the requested tab, matched by URL
/// because the tab titles are localized.
pub fn is_requested_tab(tab: ChannelTab, current_tab_url: Option<&str>) -> bool {
    current_tab_url.is_some_and(|url| url.ends_with(tab.url_suffix()))
}

/// Where a channel's videos come from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChannelVideosSource {
    /// Parse the videos tab that answered.
    VideosTab,
    /// A music artist topic channel without a videos tab: load its
    /// uploads playlist instead.
    ArtistUploadsPlaylist,
    /// No videos tab and no artist name: the channel has no videos
    /// to list here.
    Empty,
}

/// Decide the videos source. `music_artist_name` is
/// `metadata.music_artist_name`; an empty name is falsy in the
/// original, like a missing one.
pub fn channel_videos_source(
    current_tab_url: Option<&str>,
    music_artist_name: Option<&str>,
) -> ChannelVideosSource {
    if is_requested_tab(ChannelTab::Videos, current_tab_url) {
        ChannelVideosSource::VideosTab
    } else if music_artist_name.is_some_and(|name| !name.is_empty()) {
        ChannelVideosSource::ArtistUploadsPlaylist
    } else {
        ChannelVideosSource::Empty
    }
}

/// Whether a failed uploads-playlist load reads as an artist topic
/// channel with no videos. The channel page already answered, so a
/// playlist alert error there only means the playlist does not exist;
/// `is_playlist_alert_error` is `isLocalPlaylistAlertError(error)`,
/// ported in `local_feed_parser_helpers`. The same check swallows the
/// error when the off-thread result asks for the uploads playlist.
pub fn uploads_playlist_failure_is_empty(is_playlist_alert_error: bool) -> bool {
    is_playlist_alert_error
}

/// Whether the live tab's continuation must be followed: YouTube
/// sometimes answers with pages of only continuations, so empty pages
/// keep loading while a continuation exists.
pub fn live_continuation_needed(videos_len: usize, has_continuation: bool) -> bool {
    videos_len == 0 && has_continuation
}

/// What the off-thread live loop does next.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LiveOffloadStep {
    /// Fetch the continuation page and process it off-thread.
    FetchContinuation,
    /// The off-thread result stands as the answer.
    ReturnResult,
    /// Off-thread processing gave up mid-loop; parse the first
    /// response in the renderer instead.
    ParseInRenderer,
}

/// One step of the off-thread live loop. `result_present` is whether
/// the last processed page produced a result at all; a page that
/// produced none after a continuation fetch abandons the off-thread
/// result entirely.
pub fn live_offload_step(
    result_present: bool,
    videos_len: usize,
    has_continuation: bool,
    continuation_page_processed: Option<bool>,
) -> LiveOffloadStep {
    if !result_present {
        return LiveOffloadStep::ParseInRenderer;
    }
    if live_continuation_needed(videos_len, has_continuation) {
        return match continuation_page_processed {
            None => LiveOffloadStep::FetchContinuation,
            Some(true) => LiveOffloadStep::ReturnResult,
            Some(false) => LiveOffloadStep::ParseInRenderer,
        };
    }
    LiveOffloadStep::ReturnResult
}

/// Whether a channel tab failure is logged before it is rethrown:
/// aborted requests and removed channels (whose reason the caller
/// reports) stay quiet.
pub fn channel_tab_error_logged(aborted: bool, is_channel_error: bool) -> bool {
    !aborted && !is_channel_error
}

/// Where an artist topic channel's releases come from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArtistReleasesSource {
    /// The channel's own playlists, with no continuation.
    ChannelPlaylists,
    /// The engagement panel's continuation, followed for the
    /// release playlists.
    EngagementContinuation,
}

/// Decide the releases source from the first shelf's engagement panel
/// and whether it holds a continuation item.
pub fn artist_releases_source(
    has_engagement_panel: bool,
    has_continuation_item: bool,
) -> ArtistReleasesSource {
    if has_engagement_panel && has_continuation_item {
        ArtistReleasesSource::EngagementContinuation
    } else {
        ArtistReleasesSource::ChannelPlaylists
    }
}

/// Which memo entry a releases continuation page's playlists are read
/// from, in the original's `??` order. Presence is the memo holding
/// the key at all, even with an empty list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReleasesMemo {
    GridPlaylist,
    LockupView,
    Playlist,
    /// No playlist entry: the releases are empty, though a
    /// continuation may still follow.
    None,
}

/// Pick the memo entry for a releases page.
pub fn releases_memo(
    has_grid_playlist: bool,
    has_lockup_view: bool,
    has_playlist: bool,
) -> ReleasesMemo {
    if has_grid_playlist {
        ReleasesMemo::GridPlaylist
    } else if has_lockup_view {
        ReleasesMemo::LockupView
    } else if has_playlist {
        ReleasesMemo::Playlist
    } else {
        ReleasesMemo::None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tab_params_and_suffixes() {
        assert_eq!(ChannelTab::Videos.browse_params(), "EgZ2aWRlb3PyBgQKAjoA");
        assert_eq!(
            ChannelTab::Live.browse_params(),
            "EgdzdHJlYW1z8gYECgJ6AA%3D%3D"
        );
        assert_eq!(ChannelTab::Posts.browse_params(), "EgVwb3N0c_IGBAoCSgA%3D");
        assert!(is_requested_tab(
            ChannelTab::Live,
            Some("https://www.youtube.com/@handle/streams")
        ));
        assert!(!is_requested_tab(
            ChannelTab::Live,
            Some("https://www.youtube.com/@handle/videos")
        ));
        assert!(!is_requested_tab(ChannelTab::Posts, None));
        // The suffix must end the URL, not just appear in it.
        assert!(!is_requested_tab(
            ChannelTab::Videos,
            Some("https://www.youtube.com/@handle/videos?view=0")
        ));
    }

    #[test]
    fn videos_source_falls_back_for_artist_topics() {
        assert_eq!(
            channel_videos_source(Some("https://www.youtube.com/@a/videos"), None),
            ChannelVideosSource::VideosTab
        );
        assert_eq!(
            channel_videos_source(Some("https://www.youtube.com/@a/featured"), Some("Artist")),
            ChannelVideosSource::ArtistUploadsPlaylist
        );
        assert_eq!(
            channel_videos_source(None, Some("")),
            ChannelVideosSource::Empty
        );
        assert_eq!(
            channel_videos_source(None, None),
            ChannelVideosSource::Empty
        );
        assert!(uploads_playlist_failure_is_empty(true));
        assert!(!uploads_playlist_failure_is_empty(false));
    }

    #[test]
    fn live_loop_follows_empty_continuation_pages() {
        assert!(live_continuation_needed(0, true));
        assert!(!live_continuation_needed(1, true));
        assert!(!live_continuation_needed(0, false));
        assert_eq!(
            live_offload_step(true, 0, true, None),
            LiveOffloadStep::FetchContinuation
        );
        assert_eq!(
            live_offload_step(true, 0, true, Some(true)),
            LiveOffloadStep::ReturnResult
        );
        assert_eq!(
            live_offload_step(true, 0, true, Some(false)),
            LiveOffloadStep::ParseInRenderer
        );
        assert_eq!(
            live_offload_step(true, 3, true, None),
            LiveOffloadStep::ReturnResult
        );
        assert_eq!(
            live_offload_step(false, 0, false, None),
            LiveOffloadStep::ParseInRenderer
        );
    }

    #[test]
    fn tab_errors_log_except_aborts_and_removed_channels() {
        assert!(channel_tab_error_logged(false, false));
        assert!(!channel_tab_error_logged(true, false));
        assert!(!channel_tab_error_logged(false, true));
        assert!(!channel_tab_error_logged(true, true));
    }

    #[test]
    fn artist_releases_need_panel_and_continuation() {
        assert_eq!(
            artist_releases_source(true, true),
            ArtistReleasesSource::EngagementContinuation
        );
        assert_eq!(
            artist_releases_source(true, false),
            ArtistReleasesSource::ChannelPlaylists
        );
        assert_eq!(
            artist_releases_source(false, true),
            ArtistReleasesSource::ChannelPlaylists
        );
        assert_eq!(releases_memo(true, true, true), ReleasesMemo::GridPlaylist);
        assert_eq!(releases_memo(false, true, true), ReleasesMemo::LockupView);
        assert_eq!(releases_memo(false, false, true), ReleasesMemo::Playlist);
        assert_eq!(releases_memo(false, false, false), ReleasesMemo::None);
    }
}

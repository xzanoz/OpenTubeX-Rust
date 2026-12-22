//! Pure template rules from `src/renderer/views/Watch/Watch.vue`:
//! which regions of the watch page render for a given video state.
//! The component's script lives in `Watch.js`; this module ports the
//! visibility conditions the template itself states.
//!
//! Caller boundary: Vue rendering, the player, routing, and every
//! computed value behind these flags stay with the caller; this
//! module only combines the flags the template combines.

/// The family-friendly gate wraps the whole page: content shows
/// unless the video is known not family friendly and the viewer
/// asked for family-friendly only. Unknown counts as showable.
pub fn page_content_shown(
    is_family_friendly: Option<bool>,
    show_family_friendly_only: bool,
) -> bool {
    is_family_friendly != Some(false) || !show_family_friendly_only
}

pub fn family_friendly_block_shown(
    is_family_friendly: Option<bool>,
    show_family_friendly_only: bool,
) -> bool {
    !page_content_shown(is_family_friendly, show_family_friendly_only)
}

/// Which player-area state renders, in template order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlayerArea {
    ShortsLoading,
    Loading,
    StreamsPending,
    Player,
    UpcomingOrError,
    Other,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct PlayerAreaFlags {
    pub is_loading: bool,
    pub custom_shorts_player_active: bool,
    pub yt_dlp_streams_pending: bool,
    pub vr_streams_pending: bool,
    pub yt_dlp_playback_requested: bool,
    pub is_upcoming: bool,
    pub playability_ok: bool,
    pub has_error_message: bool,
    pub player_ready: bool,
}

pub fn player_area(flags: &PlayerAreaFlags) -> PlayerArea {
    if flags.is_loading && flags.custom_shorts_player_active {
        return PlayerArea::ShortsLoading;
    }
    if flags.is_loading {
        return PlayerArea::Loading;
    }
    let streams_pending = flags.yt_dlp_streams_pending
        || (flags.vr_streams_pending && !flags.yt_dlp_playback_requested);
    if streams_pending && (!flags.is_upcoming || flags.playability_ok) && !flags.has_error_message {
        return PlayerArea::StreamsPending;
    }
    if flags.player_ready
        && (!flags.is_upcoming || flags.playability_ok)
        && !flags.has_error_message
    {
        return PlayerArea::Player;
    }
    if flags.is_upcoming || flags.has_error_message {
        return PlayerArea::UpcomingOrError;
    }
    PlayerArea::Other
}

/// Inside the upcoming-or-error block, the upcoming panel wins over
/// the error panel; the premiere countdown needs a timestamp that
/// has not started yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpcomingOrError {
    Upcoming,
    Error,
}

pub fn upcoming_or_error(is_upcoming: bool) -> UpcomingOrError {
    if is_upcoming {
        UpcomingOrError::Upcoming
    } else {
        UpcomingOrError::Error
    }
}

pub fn premiere_countdown_shown(has_upcoming_timestamp: bool, premiere_started: bool) -> bool {
    has_upcoming_timestamp && !premiere_started
}

/// The restricted-playback hint shows only with that error and no
/// configured authentication.
pub fn restricted_playback_hint_shown(
    has_restricted_playback_error: bool,
    authentication_configured: bool,
) -> bool {
    has_restricted_playback_error && !authentication_configured
}

/// Error retry actions render as a row when any one is available.
pub fn error_actions_shown(
    can_retry_with_account: bool,
    can_try_cookies: bool,
    can_retry_other_engine: bool,
) -> bool {
    can_retry_with_account || can_try_cookies || can_retry_other_engine
}

/// The paid-trailer note needs a loaded trailer without an error.
pub fn paid_trailer_shown(is_loading: bool, is_paid_trailer: bool, has_error: bool) -> bool {
    !is_loading && is_paid_trailer && !has_error
}

/// Shorts external metadata: the channel skeleton stands in while the
/// next video is pending without a thumbnail; the channel row hides
/// for private videos.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShortsChannelRow {
    Skeleton,
    Channel,
    Hidden,
}

pub fn shorts_channel_row(
    watch_next_pending: bool,
    has_channel_thumbnail: bool,
    hide_uploader: bool,
    is_private_video: bool,
) -> ShortsChannelRow {
    if watch_next_pending && !has_channel_thumbnail && !hide_uploader {
        ShortsChannelRow::Skeleton
    } else if !is_private_video {
        ShortsChannelRow::Channel
    } else {
        ShortsChannelRow::Hidden
    }
}

/// Shorts action rail entries share the loaded-and-not-private base;
/// each adds its own condition.
#[derive(Debug, Clone, Copy, Default)]
pub struct ShortsRailFlags {
    pub is_loading: bool,
    pub is_private_video: bool,
    pub comments_available: bool,
    pub is_live: bool,
    pub is_upcoming: bool,
    pub transcript_available: bool,
    pub use_sponsor_block: bool,
    pub hide_sharing_actions: bool,
    pub show_playlists: bool,
    pub quick_bookmark_enabled: bool,
    pub has_previous_short: bool,
    pub has_next_short: bool,
}

pub fn shorts_navigation_shown(flags: &ShortsRailFlags) -> bool {
    flags.has_previous_short || flags.has_next_short
}

pub fn shorts_comments_shown(flags: &ShortsRailFlags) -> bool {
    !flags.is_loading && flags.comments_available
}

pub fn shorts_transcript_shown(flags: &ShortsRailFlags) -> bool {
    !flags.is_loading && !flags.is_live && !flags.is_upcoming && flags.transcript_available
}

pub fn shorts_sponsor_block_shown(flags: &ShortsRailFlags) -> bool {
    !flags.is_loading && !flags.is_private_video && flags.use_sponsor_block && !flags.is_upcoming
}

pub fn shorts_share_shown(flags: &ShortsRailFlags) -> bool {
    !flags.is_loading && !flags.is_private_video && !flags.hide_sharing_actions
}

pub fn shorts_playlist_shown(flags: &ShortsRailFlags) -> bool {
    !flags.is_loading && !flags.is_private_video && flags.show_playlists && !flags.is_upcoming
}

pub fn shorts_quick_bookmark_shown(flags: &ShortsRailFlags) -> bool {
    !flags.is_loading && !flags.is_private_video && flags.quick_bookmark_enabled
}

/// Sidebar panels in the wide layout show when their content exists
/// and the shorts dock for that panel is open (or no shorts player).
pub fn dock_panel_shown(
    has_content: bool,
    is_loading: bool,
    custom_shorts_player_active: bool,
    dock_open: bool,
    phone_panels_enabled: bool,
) -> bool {
    has_content
        && !is_loading
        && (!custom_shorts_player_active || dock_open || phone_panels_enabled)
}

/// The transcript panel also shows offline once loaded, and never
/// for live or upcoming videos.
#[allow(clippy::too_many_arguments)]
pub fn transcript_panel_shown(
    show_transcript: bool,
    is_offline: bool,
    transcript_loaded: bool,
    transcript_available: bool,
    is_loading: bool,
    is_live: bool,
    is_upcoming: bool,
    custom_shorts_player_active: bool,
    dock_open: bool,
    phone_panels_enabled: bool,
) -> bool {
    (show_transcript || (is_offline && transcript_loaded))
        && transcript_available
        && !is_loading
        && !is_live
        && !is_upcoming
        && (!custom_shorts_player_active || dock_open || phone_panels_enabled)
}

/// Live chat shows when enabled, or offline once loaded.
pub fn live_chat_shown(
    is_loading: bool,
    show_live_chat: bool,
    is_offline: bool,
    live_chat_loaded: bool,
) -> bool {
    !is_loading && (show_live_chat || (is_offline && live_chat_loaded))
}

/// The recommendations skeleton covers loading, a not-yet-ready
/// secondary column, and a pending watch-next with nothing to show;
/// hiding recommendations hides the skeleton too.
pub fn recommendations_skeleton_shown(
    is_loading: bool,
    secondary_content_ready: bool,
    watch_next_pending: bool,
    displayed_recommendations: usize,
    hide_recommended_videos: bool,
) -> bool {
    (is_loading
        || !secondary_content_ready
        || (watch_next_pending && displayed_recommendations == 0))
        && !hide_recommended_videos
}

/// Casting needs a ready player on Electron or Capacitor with a
/// supported protocol, outside shorts, local files, upcoming
/// videos, and errors. DLNA stands alone; Chromecast needs its
/// support flag with either cast protocol.
#[derive(Debug, Clone, Copy, Default)]
pub struct CastFlags {
    pub player_ready: bool,
    pub is_electron: bool,
    pub is_capacitor: bool,
    pub dlna: bool,
    pub supports_chromecast: bool,
    pub google_cast: bool,
    pub fcast: bool,
    pub custom_shorts_player_active: bool,
    pub local_file_playback: bool,
    pub is_upcoming: bool,
    pub has_error_message: bool,
}

pub fn cast_shown(flags: &CastFlags) -> bool {
    let protocol = flags.dlna || (flags.supports_chromecast && (flags.google_cast || flags.fcast));
    flags.player_ready
        && (flags.is_electron || flags.is_capacitor)
        && protocol
        && !flags.custom_shorts_player_active
        && !flags.local_file_playback
        && !flags.is_upcoming
        && !flags.has_error_message
}

/// Description and summary panels hide on the `hide` mode; the
/// summary also needs text.
pub fn description_shown(mode: &str) -> bool {
    mode != "hide"
}

pub fn summary_shown(mode: &str, summary_len: usize) -> bool {
    mode != "hide" && summary_len > 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn family_friendly_gate() {
        assert!(page_content_shown(None, true));
        assert!(page_content_shown(Some(true), true));
        assert!(page_content_shown(Some(false), false));
        assert!(!page_content_shown(Some(false), true));
        assert!(family_friendly_block_shown(Some(false), true));
    }

    #[test]
    fn player_area_order() {
        let base = PlayerAreaFlags::default();
        assert_eq!(
            player_area(&PlayerAreaFlags {
                is_loading: true,
                custom_shorts_player_active: true,
                ..base
            }),
            PlayerArea::ShortsLoading
        );
        assert_eq!(
            player_area(&PlayerAreaFlags {
                is_loading: true,
                ..base
            }),
            PlayerArea::Loading
        );
        // VR pending counts only when yt-dlp playback was not requested.
        assert_eq!(
            player_area(&PlayerAreaFlags {
                vr_streams_pending: true,
                ..base
            }),
            PlayerArea::StreamsPending
        );
        assert_eq!(
            player_area(&PlayerAreaFlags {
                vr_streams_pending: true,
                yt_dlp_playback_requested: true,
                player_ready: true,
                ..base
            }),
            PlayerArea::Player
        );
        // An upcoming video without OK playability skips pending and player.
        assert_eq!(
            player_area(&PlayerAreaFlags {
                yt_dlp_streams_pending: true,
                player_ready: true,
                is_upcoming: true,
                ..base
            }),
            PlayerArea::UpcomingOrError
        );
        assert_eq!(
            player_area(&PlayerAreaFlags {
                player_ready: true,
                is_upcoming: true,
                playability_ok: true,
                ..base
            }),
            PlayerArea::Player
        );
        assert_eq!(
            player_area(&PlayerAreaFlags {
                has_error_message: true,
                player_ready: true,
                ..base
            }),
            PlayerArea::UpcomingOrError
        );
    }

    #[test]
    fn upcoming_error_and_trailer() {
        assert_eq!(upcoming_or_error(true), UpcomingOrError::Upcoming);
        assert_eq!(upcoming_or_error(false), UpcomingOrError::Error);
        assert!(premiere_countdown_shown(true, false));
        assert!(!premiere_countdown_shown(true, true));
        assert!(restricted_playback_hint_shown(true, false));
        assert!(!restricted_playback_hint_shown(true, true));
        assert!(error_actions_shown(false, true, false));
        assert!(!error_actions_shown(false, false, false));
        assert!(paid_trailer_shown(false, true, false));
        assert!(!paid_trailer_shown(false, true, true));
    }

    #[test]
    fn shorts_rows_and_rail() {
        assert_eq!(
            shorts_channel_row(true, false, false, false),
            ShortsChannelRow::Skeleton
        );
        assert_eq!(
            shorts_channel_row(true, true, false, false),
            ShortsChannelRow::Channel
        );
        assert_eq!(
            shorts_channel_row(false, false, false, true),
            ShortsChannelRow::Hidden
        );
        let rail = ShortsRailFlags {
            comments_available: true,
            transcript_available: true,
            use_sponsor_block: true,
            show_playlists: true,
            quick_bookmark_enabled: true,
            has_next_short: true,
            ..ShortsRailFlags::default()
        };
        assert!(shorts_navigation_shown(&rail));
        assert!(shorts_comments_shown(&rail));
        assert!(shorts_transcript_shown(&rail));
        assert!(shorts_sponsor_block_shown(&rail));
        assert!(shorts_share_shown(&rail));
        assert!(shorts_playlist_shown(&rail));
        assert!(shorts_quick_bookmark_shown(&rail));
        let live = ShortsRailFlags {
            is_live: true,
            ..rail
        };
        assert!(!shorts_transcript_shown(&live));
        let upcoming = ShortsRailFlags {
            is_upcoming: true,
            ..rail
        };
        assert!(!shorts_sponsor_block_shown(&upcoming));
        assert!(!shorts_playlist_shown(&upcoming));
    }

    #[test]
    fn panels_and_recommendations() {
        assert!(dock_panel_shown(true, false, false, false, false));
        assert!(!dock_panel_shown(true, false, true, false, false));
        assert!(dock_panel_shown(true, false, true, true, false));
        assert!(dock_panel_shown(true, false, true, false, true));
        assert!(transcript_panel_shown(
            false, true, true, true, false, false, false, false, false, false
        ));
        assert!(!transcript_panel_shown(
            true, false, false, true, false, true, false, false, false, false
        ));
        assert!(live_chat_shown(false, false, true, true));
        assert!(!live_chat_shown(true, true, false, false));
        assert!(recommendations_skeleton_shown(false, true, true, 0, false));
        assert!(!recommendations_skeleton_shown(false, true, true, 3, false));
        assert!(!recommendations_skeleton_shown(true, false, false, 0, true));
    }

    #[test]
    fn cast_and_text_panels() {
        let cast = CastFlags {
            player_ready: true,
            is_electron: true,
            dlna: true,
            ..CastFlags::default()
        };
        assert!(cast_shown(&cast));
        assert!(!cast_shown(&CastFlags {
            dlna: false,
            google_cast: true,
            ..cast
        }));
        assert!(cast_shown(&CastFlags {
            dlna: false,
            supports_chromecast: true,
            fcast: true,
            ..cast
        }));
        assert!(!cast_shown(&CastFlags {
            custom_shorts_player_active: true,
            ..cast
        }));
        assert!(description_shown("below"));
        assert!(!description_shown("hide"));
        assert!(summary_shown("below", 10));
        assert!(!summary_shown("below", 0));
    }
}

//! Port of `seekingIsPossible`, `showPlaybackRateControls` and the
//! playback-rate placement in `uiConfig`
//! (`src/renderer/components/FtShakaVideoPlayer/FtShakaVideoPlayer.vue`).
//! The unit tests below mirror `tests/unit/live-playback-rate-controls.test.mjs`.
//!
//! Caller boundary: the player props and Shaka's own live detection are
//! passed in as plain values; building the rest of `uiConfig` stays with
//! the caller.

/// The props the two computeds read.
#[derive(Clone, Copy, Debug, Default)]
pub struct LivePlayback<'a> {
    /// `props.isLive`: live metadata from the source.
    pub is_live: bool,
    /// `isLive.value`: live as detected by the player itself.
    pub player_is_live: bool,
    pub is_live_dvr_enabled: Option<bool>,
    pub twitch_live_recording: bool,
    pub playback_engine: &'a str,
    pub manifest_mime_type: &'a str,
    pub manifest_src: &'a str,
}

/// `seekingIsPossible`.
pub fn seeking_is_possible(playback: &LivePlayback) -> bool {
    if playback.is_live && playback.is_live_dvr_enabled == Some(false) {
        return false;
    }
    if playback.is_live && playback.twitch_live_recording {
        return true;
    }
    // Only SABR delivers the rewind window of the built-in engine's live streams
    if playback.is_live && playback.playback_engine == "built-in" {
        return playback.manifest_mime_type == "application/sabr+json";
    }
    if playback.manifest_mime_type != "application/x-mpegurl" || !playback.is_live {
        return true;
    }
    // /\/(?:manifest|playlist)_duration\/(\d+)\//
    if let Some(seconds) = manifest_duration_seconds(playback.manifest_src) {
        // 30 is too short, 3600 is an hour which is great
        return seconds > 30;
    }
    // yt-dlp's manifest URLs don't state the seekable duration, but they do
    // state whether the stream has a DVR window, which is what makes it
    // rewindable
    playback.playback_engine == "yt-dlp" && playback.manifest_src.contains("/playlist_type/DVR/")
}

fn manifest_duration_seconds(src: &str) -> Option<u64> {
    for marker in ["/manifest_duration/", "/playlist_duration/"] {
        if let Some(rest) = src.split(marker).nth(1) {
            let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
            if !digits.is_empty() && rest[digits.len()..].starts_with('/') {
                return digits.parse().ok();
            }
        }
    }
    None
}

/// `showPlaybackRateControls`: DVR playback supports speed changes after
/// seeking behind the live edge. The seeking check confirms a DVR window
/// for HLS, but assumes DASH is seekable.
pub fn show_playback_rate_controls(playback: &LivePlayback) -> bool {
    let live_dvr_is_confirmed = playback.is_live
        && seeking_is_possible(playback)
        && (playback.is_live_dvr_enabled == Some(true)
            || playback.manifest_mime_type == "application/x-mpegurl");
    (!playback.player_is_live && !playback.is_live) || live_dvr_is_confirmed
}

/// Where the speed controls land in `uiConfig`: `playback_rate` in the
/// overflow menu, and `ft_quick_playback_rate_bar` on the control panel.
/// In the overflow layout only Shorts and mobile keep the quick bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlaybackRatePlacement {
    pub overflow_menu: bool,
    pub quick_bar: bool,
}

pub fn playback_rate_placement(
    show: bool,
    only_use_overflow_menu: bool,
    use_quick_playback_speed_bar: bool,
    mobile: bool,
    shorts_player: bool,
) -> PlaybackRatePlacement {
    let quick_bar = (mobile || shorts_player || !only_use_overflow_menu)
        && show
        && use_quick_playback_speed_bar;
    PlaybackRatePlacement {
        overflow_menu: show,
        quick_bar,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn placement(playback: &LivePlayback, overflow: bool) -> PlaybackRatePlacement {
        playback_rate_placement(
            show_playback_rate_controls(playback),
            overflow,
            true,
            false,
            false,
        )
    }

    #[test]
    fn dvr_livestream_or_premiere_shows_speed_controls() {
        let playback = LivePlayback {
            is_live: true,
            player_is_live: true,
            is_live_dvr_enabled: Some(true),
            playback_engine: "yt-dlp",
            manifest_mime_type: "application/dash+xml",
            ..Default::default()
        };
        for overflow in [false, true] {
            let placed = placement(&playback, overflow);
            assert!(placed.overflow_menu);
            assert_eq!(placed.quick_bar, !overflow);
        }
    }

    #[test]
    fn hls_dvr_without_metadata_shows_speed_controls() {
        let playback = LivePlayback {
            is_live: true,
            player_is_live: true,
            playback_engine: "yt-dlp",
            manifest_mime_type: "application/x-mpegurl",
            manifest_src: "https://example.com/playlist_type/DVR/live.m3u8",
            ..Default::default()
        };
        let placed = placement(&playback, false);
        assert!(placed.overflow_menu);
        assert!(placed.quick_bar);
    }

    #[test]
    fn live_dash_without_dvr_metadata_hides_speed_controls() {
        let playback = LivePlayback {
            is_live: true,
            player_is_live: true,
            playback_engine: "yt-dlp",
            manifest_mime_type: "application/dash+xml",
            ..Default::default()
        };
        let placed = placement(&playback, false);
        assert!(!placed.overflow_menu);
        assert!(!placed.quick_bar);
    }

    #[test]
    fn shaka_detected_live_without_live_metadata_hides_speed_controls() {
        let playback = LivePlayback {
            is_live: false,
            player_is_live: true,
            playback_engine: "yt-dlp",
            manifest_mime_type: "application/x-mpegurl",
            manifest_src: "https://example.com/live.m3u8",
            ..Default::default()
        };
        let placed = placement(&playback, false);
        assert!(!placed.overflow_menu);
        assert!(!placed.quick_bar);
    }
}

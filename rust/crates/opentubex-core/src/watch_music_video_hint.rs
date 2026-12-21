//! Port of the watch view's `isMusicVideo` and `initializePlaybackRate`
//! in `src/renderer/views/Watch/Watch.js`, with the saved channel
//! playback speed read as `getSavedChannelPreference` does in
//! `src/renderer/helpers/channel-preferences.js`. The unit tests below
//! mirror `tests/unit/watch-music-video-hint.test.mjs`.

/// Lists pass on YouTube's music badge, which also covers music videos
/// outside the Music category: a video is music from its genre or from
/// the `musicVideo=true` hint in the route query.
pub fn is_music_video(video_genre_is_music: bool, route_query_music_video: Option<&str>) -> bool {
    video_genre_is_music || route_query_music_video == Some("true")
}

/// The saved playback speed for a channel from the JSON string setting
/// that maps channel IDs to speeds, while channel settings are enabled.
/// `None` without a saved value, as JS `undefined`.
pub fn saved_channel_playback_speed(
    channel_playback_speeds_json: &str,
    channel_id: &str,
    channel_settings_enabled: bool,
) -> Option<f64> {
    if !channel_settings_enabled || channel_id.is_empty() {
        return None;
    }
    // A flat JSON object of numbers; a damaged setting parses to {} in JS.
    let body = channel_playback_speeds_json.trim();
    let body = body.strip_prefix('{')?.strip_suffix('}')?;
    for entry in body.split(',') {
        let (key, value) = entry.split_once(':')?;
        if key.trim().trim_matches('"') == channel_id {
            return value.trim().parse().ok();
        }
    }
    None
}

/// The inputs `initializePlaybackRate` chooses between, in its order:
/// music mode, a handed-off rate, a music video, the saved channel
/// speed, then the default playback speed.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PlaybackRateInputs {
    pub music_mode: bool,
    pub player_handoff_playback_rate: Option<f64>,
    pub is_music_video: bool,
    pub saved_channel_playback_speed: Option<f64>,
    pub default_playback_speed: f64,
}

pub fn initialize_playback_rate(inputs: PlaybackRateInputs) -> f64 {
    if inputs.music_mode {
        return 1.0;
    }
    if let Some(rate) = inputs.player_handoff_playback_rate {
        return rate;
    }
    // Music videos start at normal speed.
    if inputs.is_music_video {
        return 1.0;
    }
    inputs
        .saved_channel_playback_speed
        .unwrap_or(inputs.default_playback_speed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn treats_videos_as_music_from_their_genre_or_the_list_hint_in_the_route() {
        assert!(is_music_video(true, None));
        assert!(is_music_video(false, Some("true")));
        assert!(!is_music_video(false, None));
    }

    #[test]
    fn starts_music_videos_at_normal_speed() {
        let mut inputs = PlaybackRateInputs {
            music_mode: false,
            player_handoff_playback_rate: None,
            is_music_video: true,
            saved_channel_playback_speed: saved_channel_playback_speed(
                "{\"channel\":2.5}",
                "channel",
                true,
            ),
            default_playback_speed: 2.0,
        };
        assert_eq!(initialize_playback_rate(inputs), 1.0);
        inputs.is_music_video = false;
        assert_eq!(initialize_playback_rate(inputs), 2.5);
    }
}

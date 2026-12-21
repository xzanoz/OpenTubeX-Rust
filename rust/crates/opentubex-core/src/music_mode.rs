//! Port of the music-mode behavior of `startTimeSeconds`,
//! `initializePlaybackRate`, and `openSubscriptionShort` in
//! `src/renderer/views/Watch/Watch.js`, with the saved channel playback
//! speed lookup of `getSavedChannelPreference`
//! (`src/renderer/helpers/channel-preferences.js`) reduced to the flat
//! JSON object setting it parses. The unit tests below mirror
//! `tests/unit/music-mode.test.mjs`.

/// The Watch fields `startTimeSeconds` reads, reduced to plain values.
/// `short_position` is the cached Shorts position, read only when the
/// custom Shorts player is active with a `shortSource` and music mode
/// is off.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StartTimeInput {
    pub is_loading: bool,
    pub is_live: bool,
    pub music_mode: bool,
    pub custom_shorts_player_active: bool,
    pub has_short_source: bool,
    pub short_position: f64,
    pub one_time_timestamp: Option<f64>,
    pub timestamp: Option<f64>,
    pub video_length_seconds: f64,
    pub watched_progress_saving_enabled: bool,
    pub history_entry_exists: bool,
    pub plays_section_download: bool,
    pub watch_progress: f64,
}

pub fn start_time_seconds(input: &StartTimeInput) -> Option<f64> {
    if input.is_loading || input.is_live {
        return None;
    }

    let short_position =
        if !input.music_mode && input.custom_shorts_player_active && input.has_short_source {
            input.short_position
        } else {
            0.0
        };
    if short_position > 0.0 && short_position < input.video_length_seconds {
        return Some(short_position);
    }

    if let Some(one_time_timestamp) = input.one_time_timestamp {
        if one_time_timestamp < input.video_length_seconds {
            return Some(one_time_timestamp);
        }
    }
    if let Some(timestamp) = input.timestamp {
        if timestamp < input.video_length_seconds {
            return Some(timestamp);
        }
    }
    if input.music_mode {
        return Some(0.0);
    }
    if input.watched_progress_saving_enabled
        && input.history_entry_exists
        && !input.plays_section_download
    {
        // For UX consistency, no progress reading if writing disabled
        let watch_progress = input.watch_progress;
        if watch_progress > 0.0 && watch_progress < input.video_length_seconds - 2.0 {
            return Some(watch_progress);
        }
    }

    None
}

/// The saved playback speed for a channel from the flat JSON object
/// setting, while channel settings are enabled; `None` is JavaScript's
/// `undefined` (disabled, no channel, unparsable, or not saved).
fn saved_channel_playback_speed(
    channel_settings_enabled: bool,
    channel_playback_speeds: &str,
    channel_id: Option<&str>,
) -> Option<f64> {
    if !channel_settings_enabled {
        return None;
    }
    let channel_id = channel_id.filter(|id| !id.is_empty())?;
    // `parseChannelPreferences`: a JSON object, anything else is `{}`
    let body = channel_playback_speeds
        .trim()
        .strip_prefix('{')?
        .strip_suffix('}')?;
    for entry in body.split(',') {
        let (key, value) = entry.split_once(':')?;
        if key.trim().trim_matches('"') == channel_id {
            return value.trim().parse().ok();
        }
    }
    None
}

/// `initializePlaybackRate`, returning the rate it assigns. Saved
/// preferences are only read, never changed.
pub fn initialize_playback_rate(
    music_mode: bool,
    handoff_playback_rate: Option<f64>,
    is_music_video: bool,
    channel_settings_enabled: bool,
    channel_playback_speeds: &str,
    channel_id: Option<&str>,
    default_playback: f64,
) -> f64 {
    if music_mode {
        return 1.0;
    }
    if let Some(playback_rate) = handoff_playback_rate {
        return playback_rate;
    }
    if is_music_video {
        return 1.0;
    }
    saved_channel_playback_speed(
        channel_settings_enabled,
        channel_playback_speeds,
        channel_id,
    )
    .unwrap_or(default_playback)
}

/// The route `openSubscriptionShort` replaces with, reduced to the path
/// and the query values the tests assert. The current Short's position
/// is always saved first.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SubscriptionShortRoute {
    pub saved_position: bool,
    pub path: String,
    pub short_source: String,
    pub one_time_timestamp: Option<String>,
}

pub fn open_subscription_short(
    music_mode: bool,
    current_short_source: Option<&str>,
    target_video_id: &str,
    cached_position: f64,
) -> SubscriptionShortRoute {
    let short_source = if current_short_source == Some("channel") {
        "channel"
    } else {
        "subscriptions"
    };
    SubscriptionShortRoute {
        saved_position: true,
        path: format!("/watch/{target_video_id}"),
        short_source: short_source.to_string(),
        one_time_timestamp: if music_mode {
            None
        } else {
            // `String(position)` for the whole-second positions cached
            Some(format!("{}", cached_position as i64))
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn view() -> StartTimeInput {
        StartTimeInput {
            is_loading: false,
            is_live: false,
            music_mode: true,
            custom_shorts_player_active: false,
            has_short_source: false,
            short_position: 0.0,
            one_time_timestamp: None,
            timestamp: None,
            video_length_seconds: 60.0,
            watched_progress_saving_enabled: true,
            history_entry_exists: true,
            plays_section_download: false,
            watch_progress: 10.0,
        }
    }

    #[test]
    fn music_mode_ignores_saved_progress_and_cached_shorts_positions() {
        assert_eq!(start_time_seconds(&view()), Some(0.0));
        assert_eq!(
            start_time_seconds(&StartTimeInput {
                music_mode: false,
                ..view()
            }),
            Some(10.0)
        );
        let short = StartTimeInput {
            custom_shorts_player_active: true,
            has_short_source: true,
            short_position: 6.0,
            ..view()
        };
        assert_eq!(start_time_seconds(&short), Some(0.0));
        assert_eq!(
            start_time_seconds(&StartTimeInput {
                music_mode: false,
                ..short
            }),
            Some(6.0)
        );
    }

    #[test]
    fn music_mode_preserves_explicit_seeks_and_playback_recovery_positions() {
        assert_eq!(
            start_time_seconds(&StartTimeInput {
                timestamp: Some(15.0),
                ..view()
            }),
            Some(15.0)
        );
        assert_eq!(
            start_time_seconds(&StartTimeInput {
                one_time_timestamp: Some(8.0),
                ..view()
            }),
            Some(8.0)
        );
        assert_eq!(
            start_time_seconds(&StartTimeInput {
                is_live: true,
                ..view()
            }),
            None
        );
    }

    #[test]
    fn music_mode_ignores_cached_progress_when_navigating_between_shorts() {
        for music_mode in [true, false] {
            let route = open_subscription_short(music_mode, Some("subscriptions"), "second", 6.0);
            assert!(route.saved_position);
            assert_eq!(route.path, "/watch/second");
            assert_eq!(
                route.one_time_timestamp.as_deref(),
                if music_mode { None } else { Some("6") }
            );
            let one_time_timestamp = route
                .one_time_timestamp
                .as_deref()
                .map(|value| value.parse::<f64>().unwrap());
            let short = StartTimeInput {
                music_mode,
                custom_shorts_player_active: true,
                has_short_source: true,
                short_position: 6.0,
                one_time_timestamp,
                ..view()
            };
            assert_eq!(
                start_time_seconds(&short),
                Some(if music_mode { 0.0 } else { 6.0 })
            );
        }
    }

    #[test]
    fn music_mode_overrides_global_channel_and_recovery_speeds_without_changing_saved_preferences()
    {
        let channel_speeds = "{\"channel\":2.5}";
        // Music mode wins over the handoff rate; nothing saved changes.
        assert_eq!(
            initialize_playback_rate(
                true,
                Some(3.0),
                false,
                true,
                channel_speeds,
                Some("channel"),
                2.0
            ),
            1.0
        );
        assert_eq!(
            initialize_playback_rate(
                false,
                None,
                false,
                true,
                channel_speeds,
                Some("channel"),
                2.0
            ),
            2.5
        );
        assert_eq!(
            initialize_playback_rate(
                false,
                None,
                false,
                false,
                channel_speeds,
                Some("channel"),
                2.0
            ),
            2.0
        );
        assert_eq!(channel_speeds, "{\"channel\":2.5}");
    }
}

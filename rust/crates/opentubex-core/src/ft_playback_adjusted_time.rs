//! Port of
//! `src/renderer/components/FtShakaVideoPlayer/player-components/FtPlaybackAdjustedTime.js`.
//! There is no JS unit test for this module; the tests below cover
//! the branches of the source.
//!
//! Caller boundary: Shaka Player stays in the thin JS bridge, so the
//! caller owns the DOM element, its classes, and the event listeners
//! (`timeandseekrangeupdated`, `loading`, `trackschanged`,
//! `ratechange`, `timeDisplaySettingsChanged`,
//! `timeDisplayToggled`). On each of those it reads the player state
//! into `AdjustedTimeInput` and shows the returned text, or hides the
//! element when this module returns `None`, exactly where the source
//! calls `hide_`. The timestamp formatting mirrors
//! `formatDurationAsTimestamp` in `src/renderer/helpers/utils.js` for
//! the numeric input this module passes it.

/// The classes the source puts on its time element.
pub const TIME_ELEMENT_CLASSES: [&str; 2] = ["ft-playback-adjusted-time", "shaka-current-time"];

/// The class that hides the element, removed while text shows.
pub const HIDDEN_CLASS: &str = "shaka-hidden";

/// The player state one update reads. `None` stands for the value
/// being unavailable, which the source treats as hiding the element
/// (or, for the playback rate, as falling back to the video's rate).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AdjustedTimeInput {
    /// The `showPlaybackRateAdjustedTimestamp` setting.
    pub show_adjusted_timestamp: bool,
    /// Whether the controls have a player yet.
    pub has_player: bool,
    /// Whether a linear ad is playing (`ad?.isLinear?.()`).
    pub linear_ad: bool,
    /// Whether the stream is dynamic/live (`player.isDynamic?.()`).
    pub is_dynamic: bool,
    /// The seekable range (`player.seekRange?.()`), as start and end
    /// in seconds.
    pub seek_range: Option<(f64, f64)>,
    /// `player.getPlaybackRate?.()`, falling back to the video's
    /// `playbackRate` when the player does not report one.
    pub player_playback_rate: Option<f64>,
    /// The video element's `playbackRate`.
    pub video_playback_rate: f64,
    /// The video element's `currentTime` in seconds.
    pub current_time: f64,
}

/// Whether the element shows the progress so far instead of the
/// remaining time. It starts as the opposite of Shaka's
/// `showRemainingTimeInPresentationTime` config and flips on every
/// `timeDisplayToggled` event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AdjustedTimeDisplay {
    show_progress: bool,
}

impl AdjustedTimeDisplay {
    pub fn new(show_remaining_time_in_presentation_time: bool) -> Self {
        Self {
            show_progress: !show_remaining_time_in_presentation_time,
        }
    }

    /// The `timeDisplayToggled` event.
    pub fn toggle(&mut self) {
        self.show_progress = !self.show_progress;
    }

    pub fn show_progress(&self) -> bool {
        self.show_progress
    }

    /// The text for one update, such as `(0:30 / 1:00)` while playing
    /// at double speed, or `None` where the source hides the element:
    /// the setting off, no player, a linear ad, a dynamic stream, no
    /// usable seek range, or a playback rate within 0.01 of 1 (the
    /// adjusted time would match the plain one).
    pub fn text(&self, input: &AdjustedTimeInput) -> Option<String> {
        if !input.show_adjusted_timestamp || !input.has_player {
            return None;
        }
        if input.linear_ad || input.is_dynamic {
            return None;
        }
        let (seek_start, seek_end) = input.seek_range?;
        if !seek_start.is_finite() || !seek_end.is_finite() || seek_end <= seek_start {
            return None;
        }
        let playback_rate = input
            .player_playback_rate
            .unwrap_or(input.video_playback_rate);
        if !playback_rate.is_finite() || (playback_rate - 1.0).abs() < 0.01 {
            return None;
        }
        let display_time = input.current_time.max(seek_start).min(seek_end);
        let duration = seek_end - seek_start;
        let progress = display_time - seek_start;
        let remaining = seek_end - display_time;
        if !duration.is_finite() || duration <= 0.0 {
            return None;
        }
        let adjusted_duration = duration / playback_rate;
        let adjusted_position = if self.show_progress {
            progress / playback_rate
        } else {
            remaining / playback_rate
        };
        if !adjusted_duration.is_finite() || !adjusted_position.is_finite() {
            return None;
        }
        let adjusted_left = build_time_string(adjusted_position.max(0.0));
        let adjusted_right = build_time_string(adjusted_duration.max(0.0));
        let left_text = if self.show_progress {
            adjusted_left
        } else {
            format!("-{adjusted_left}")
        };
        Some(format!("({left_text} / {adjusted_right})"))
    }
}

/// `formatDurationAsTimestamp(Math.floor(seconds))`: whole seconds,
/// days past 24 hours (`d:hh:mm:ss`), leading zero units dropped but
/// minutes and seconds always kept, every unit after the first
/// padded to two digits.
fn build_time_string(seconds: f64) -> String {
    let total = seconds.floor() as i64;
    let mut parts = vec![
        total.div_euclid(86400),
        total.div_euclid(3600).rem_euclid(24),
        total.div_euclid(60).rem_euclid(60),
        total.rem_euclid(60),
    ];
    while parts.len() > 2 && parts[0] == 0 {
        parts.remove(0);
    }
    parts
        .iter()
        .enumerate()
        .map(|(index, part)| {
            if index == 0 {
                part.to_string()
            } else {
                format!("{part:02}")
            }
        })
        .collect::<Vec<_>>()
        .join(":")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input() -> AdjustedTimeInput {
        AdjustedTimeInput {
            show_adjusted_timestamp: true,
            has_player: true,
            linear_ad: false,
            is_dynamic: false,
            seek_range: Some((0.0, 120.0)),
            player_playback_rate: Some(2.0),
            video_playback_rate: 1.0,
            current_time: 60.0,
        }
    }

    #[test]
    fn progress_and_remaining_are_divided_by_the_rate() {
        let mut display = AdjustedTimeDisplay::new(false);
        assert!(display.show_progress());
        assert_eq!(display.text(&input()).as_deref(), Some("(0:30 / 1:00)"));
        display.toggle();
        assert!(!display.show_progress());
        assert_eq!(display.text(&input()).as_deref(), Some("(-0:30 / 1:00)"));
    }

    #[test]
    fn remaining_time_config_starts_on_remaining() {
        let display = AdjustedTimeDisplay::new(true);
        assert!(!display.show_progress());
        assert_eq!(display.text(&input()).as_deref(), Some("(-0:30 / 1:00)"));
    }

    #[test]
    fn setting_player_ad_and_dynamic_stream_hide_it() {
        let display = AdjustedTimeDisplay::new(false);
        let mut off = input();
        off.show_adjusted_timestamp = false;
        assert_eq!(display.text(&off), None);
        let mut no_player = input();
        no_player.has_player = false;
        assert_eq!(display.text(&no_player), None);
        let mut ad = input();
        ad.linear_ad = true;
        assert_eq!(display.text(&ad), None);
        let mut live = input();
        live.is_dynamic = true;
        assert_eq!(display.text(&live), None);
    }

    #[test]
    fn unusable_seek_ranges_hide_it() {
        let display = AdjustedTimeDisplay::new(false);
        for seek_range in [
            None,
            Some((f64::NAN, 120.0)),
            Some((0.0, f64::INFINITY)),
            Some((120.0, 120.0)),
            Some((130.0, 120.0)),
        ] {
            let mut bad = input();
            bad.seek_range = seek_range;
            assert_eq!(display.text(&bad), None, "{seek_range:?}");
        }
    }

    #[test]
    fn rates_near_one_or_not_finite_hide_it() {
        let display = AdjustedTimeDisplay::new(false);
        for rate in [1.0, 1.009, 0.991, f64::NAN, f64::INFINITY] {
            let mut near = input();
            near.player_playback_rate = Some(rate);
            assert_eq!(display.text(&near), None, "{rate}");
        }
        // Exactly 0.01 away still shows.
        let mut edge = input();
        edge.player_playback_rate = Some(1.01);
        assert!(display.text(&edge).is_some());
    }

    #[test]
    fn video_rate_is_the_fallback_and_position_is_clamped() {
        let display = AdjustedTimeDisplay::new(false);
        let mut fallback = input();
        fallback.player_playback_rate = None;
        fallback.video_playback_rate = 0.5;
        fallback.current_time = 999.0;
        assert_eq!(display.text(&fallback).as_deref(), Some("(4:00 / 4:00)"));
        fallback.current_time = -5.0;
        assert_eq!(display.text(&fallback).as_deref(), Some("(0:00 / 4:00)"));
    }

    #[test]
    fn seek_start_offsets_progress_and_days_show_past_24_hours() {
        let display = AdjustedTimeDisplay::new(false);
        let mut offset = input();
        offset.seek_range = Some((30.0, 150.0));
        offset.current_time = 90.0;
        assert_eq!(display.text(&offset).as_deref(), Some("(0:30 / 1:00)"));
        let mut long = input();
        long.seek_range = Some((0.0, 200_000.0));
        long.current_time = 100_000.0;
        long.player_playback_rate = Some(1.5);
        // 100000/1.5 = 66666.67s = 18:31:06, 200000/1.5 = 133333.33s = 1:13:02:13
        assert_eq!(
            display.text(&long).as_deref(),
            Some("(18:31:06 / 1:13:02:13)")
        );
    }
}

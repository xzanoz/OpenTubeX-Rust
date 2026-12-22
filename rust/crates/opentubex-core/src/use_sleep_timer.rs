//! The sleep timer decisions of `useSleepTimer.js`
//! (`src/renderer/components/FtShakaVideoPlayer/opentubex/useSleepTimer.js`),
//! pausing playback after a duration, at the end of the video, or
//! at the end of the current chapter.
//!
//! Caller boundary: Vue refs and lifecycle, timers and intervals,
//! session storage, visibility and page-hide listeners, and the
//! player itself (video id, time, rate, paused and seeking state,
//! pausing and seeking) stay with the caller. Preserved quirks:
//! only the remaining-time display ticks, once a second and not
//! while the app is hidden, while expiration has its own
//! timeout; a running timer stores its deadline once rather than
//! its remaining time on every tick, and a reload pauses the
//! countdown; the chapter stop lands 0.05s before the chapter
//! end and never rechecks sooner than 4ms; seeking to or past
//! the chapter end cancels instead of stopping; and a restored
//! duration that already ran out is discarded, not fired.

/// Storage key prefix; a tab's timer adds its tab id.
pub const STORAGE_KEY_PREFIX: &str = "OpenTubeX/sleepTimer";
/// Remaining-time display tick interval.
pub const UPDATE_INTERVAL_MS: u64 = 1000;
/// The chapter stop lands this far before the chapter end.
pub const CHAPTER_END_MARGIN_SECONDS: f64 = 0.05;
/// Soonest chapter recheck, however close the boundary is.
pub const MIN_CHAPTER_RECHECK_MS: f64 = 4.0;
/// Slider duration bounds and step, in minutes.
pub const MIN_MINUTES: i64 = 5;
pub const MAX_MINUTES: i64 = 120;
pub const STEP_MINUTES: i64 = 5;
/// Preset durations, in minutes.
pub const PRESET_MINUTES: [i64; 8] = [5, 10, 15, 20, 30, 45, 60, 90];

/// The timer mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Duration,
    EndOfVideo,
    EndOfChapter,
}

impl Mode {
    pub fn as_str(self) -> &'static str {
        match self {
            Mode::Duration => "duration",
            Mode::EndOfVideo => "end-of-video",
            Mode::EndOfChapter => "end-of-chapter",
        }
    }

    pub fn parse(value: &str) -> Option<Mode> {
        match value {
            "duration" => Some(Mode::Duration),
            "end-of-video" => Some(Mode::EndOfVideo),
            "end-of-chapter" => Some(Mode::EndOfChapter),
            _ => None,
        }
    }
}

/// The storage key for a tab's timer, or the shared one.
pub fn storage_key(tab_id: Option<&str>) -> String {
    match tab_id {
        Some(tab_id) if !tab_id.is_empty() => format!("{STORAGE_KEY_PREFIX}/{tab_id}"),
        _ => STORAGE_KEY_PREFIX.to_string(),
    }
}

/// Whether the slider can set a duration: whole minutes in range,
/// on the step.
pub fn is_duration(minutes: f64) -> bool {
    minutes.fract() == 0.0
        && minutes >= MIN_MINUTES as f64
        && minutes <= MAX_MINUTES as f64
        && (minutes as i64) % STEP_MINUTES == 0
}

/// Remaining time for the menu: seconds rounded up, `m:ss`, or
/// `h:mm:ss` past an hour, never negative.
pub fn format_remaining(remaining_ms: f64) -> String {
    let total_seconds = (remaining_ms / 1000.0).ceil().max(0.0) as i64;
    let hours = total_seconds / 3600;
    let minutes = (total_seconds % 3600) / 60;
    let seconds = total_seconds % 60;
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

/// A duration start's remaining time, when the duration is valid.
pub fn start_duration(minutes: f64) -> Option<i64> {
    is_duration(minutes).then(|| minutes as i64 * 60 * 1000)
}

/// Whether an end-of-video start is accepted: a video is loaded.
pub fn start_end_of_video(video_id: &str) -> bool {
    !video_id.is_empty()
}

/// Whether an end-of-chapter start is accepted: a video is
/// loaded and the chapter ends after the current time.
pub fn start_end_of_chapter(video_id: &str, end_seconds: f64, current_seconds: f64) -> bool {
    !video_id.is_empty() && end_seconds.is_finite() && end_seconds > current_seconds
}

/// Remaining time at a moment: the deadline minus now, floored
/// at zero. Zero means the timer expires.
pub fn remaining_at(ends_at_ms: i64, now_ms: i64) -> i64 {
    (ends_at_ms - now_ms).max(0)
}

/// Whether the remaining-time ticker runs: a deadline is set and
/// the app is shown.
pub fn ticker_runs(has_deadline: bool, app_hidden: bool) -> bool {
    has_deadline && !app_hidden
}

/// What a stored duration timer holds: its deadline while
/// running, its remaining time while paused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StoredDuration {
    EndsAt(i64),
    Remaining(i64),
}

pub fn stored_duration(ends_at_ms: Option<i64>, remaining_ms: i64) -> StoredDuration {
    match ends_at_ms {
        Some(ends_at) => StoredDuration::EndsAt(ends_at),
        None => StoredDuration::Remaining(remaining_ms),
    }
}

/// Whether storing the remaining time on page hide applies: a
/// deadline is set and the mode is still duration after the
/// catch-up update, which can expire the timer.
pub fn store_remaining_on_hide(has_deadline: bool, mode: Option<Mode>) -> bool {
    has_deadline && mode == Some(Mode::Duration)
}

/// What a chapter boundary check does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ChapterCheck {
    /// Not armed for this chapter, paused, or seeking.
    Idle,
    /// The video changed under the timer; cancel it.
    Cancel,
    /// Stop now: pause and seek to this time.
    Stop { seek_to_seconds: f64 },
    /// Recheck after this delay, scaled by playback rate.
    Recheck { delay_ms: f64 },
    /// Armed, but the rate gives no recheck to schedule.
    Armed,
}

/// The chapter boundary check. The stop time is the chapter end
/// minus the margin, floored at zero.
#[allow(clippy::too_many_arguments)]
pub fn check_chapter(
    mode: Option<Mode>,
    paused: bool,
    seeking: bool,
    target_video_id: &str,
    video_id: &str,
    chapter_end_seconds: f64,
    current_seconds: f64,
    playback_rate: f64,
) -> ChapterCheck {
    if mode != Some(Mode::EndOfChapter) || paused || seeking {
        return ChapterCheck::Idle;
    }
    if target_video_id != video_id {
        return ChapterCheck::Cancel;
    }
    let stop_at = (chapter_end_seconds - CHAPTER_END_MARGIN_SECONDS).max(0.0);
    let seconds_left = stop_at - current_seconds;
    if seconds_left <= 0.0 {
        return ChapterCheck::Stop {
            seek_to_seconds: stop_at,
        };
    }
    if playback_rate.is_finite() && playback_rate > 0.0 {
        ChapterCheck::Recheck {
            delay_ms: (seconds_left / playback_rate * 1000.0).max(MIN_CHAPTER_RECHECK_MS),
        }
    } else {
        ChapterCheck::Armed
    }
}

/// What a finished seek does to a chapter timer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Seeked {
    Ignore,
    Cancel,
    Recheck,
}

/// Seeking to or past the chapter end cancels; seeking before it
/// rechecks the boundary.
pub fn on_seeked(mode: Option<Mode>, current_seconds: f64, chapter_end_seconds: f64) -> Seeked {
    if mode != Some(Mode::EndOfChapter) {
        Seeked::Ignore
    } else if current_seconds >= chapter_end_seconds {
        Seeked::Cancel
    } else {
        Seeked::Recheck
    }
}

/// Whether a video change cancels the timer: end-of-video and
/// end-of-chapter timers belong to their video.
pub fn cancel_on_video_change(mode: Option<Mode>, target_video_id: &str, video_id: &str) -> bool {
    matches!(mode, Some(Mode::EndOfVideo | Mode::EndOfChapter)) && target_video_id != video_id
}

/// Whether the video ending is consumed by the timer, suppressing
/// autoplay: an end mode armed for this video.
pub fn consume_end_of_video(mode: Option<Mode>, target_video_id: &str, video_id: &str) -> bool {
    matches!(mode, Some(Mode::EndOfVideo | Mode::EndOfChapter)) && target_video_id == video_id
}

/// A stored timer as the caller parsed it.
#[derive(Clone, Copy, Debug, Default)]
pub struct StoredTimer<'a> {
    pub mode: Option<Mode>,
    pub duration_minutes: Option<f64>,
    pub remaining_ms: Option<f64>,
    pub ends_at_ms: Option<i64>,
    pub video_id: Option<&'a str>,
    pub end_seconds: Option<f64>,
}

/// What restoring a stored timer does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Restore {
    Duration {
        minutes: i64,
        remaining_ms: i64,
        /// Resume at once when playback is not paused.
        resume: bool,
    },
    EndOfVideo,
    EndOfChapter {
        end_seconds: f64,
    },
    /// Nothing valid stored; clear it.
    Clear,
}

/// The restore decision. A duration restores from its remaining
/// time, or from its deadline against now; one that already ran
/// out clears. End modes restore only for the current video,
/// and a chapter end must be positive.
pub fn restore(stored: StoredTimer<'_>, video_id: &str, now_ms: i64, paused: bool) -> Restore {
    if stored.mode == Some(Mode::Duration)
        && stored.duration_minutes.is_some_and(is_duration)
        && (stored.remaining_ms.is_some_and(f64::is_finite) || stored.ends_at_ms.is_some())
    {
        let remaining_ms = match stored.remaining_ms.filter(|value| value.is_finite()) {
            Some(remaining) => remaining as i64,
            None => remaining_at(stored.ends_at_ms.unwrap_or(now_ms), now_ms),
        };
        if remaining_ms <= 0 {
            return Restore::Clear;
        }
        return Restore::Duration {
            minutes: stored.duration_minutes.unwrap_or(0.0) as i64,
            remaining_ms,
            resume: !paused,
        };
    }
    if stored.mode == Some(Mode::EndOfVideo) && stored.video_id == Some(video_id) {
        return Restore::EndOfVideo;
    }
    if stored.mode == Some(Mode::EndOfChapter)
        && stored.video_id == Some(video_id)
        && stored
            .end_seconds
            .is_some_and(|end| end.is_finite() && end > 0.0)
    {
        return Restore::EndOfChapter {
            end_seconds: stored.end_seconds.unwrap_or(0.0),
        };
    }
    Restore::Clear
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn durations_are_stepped_and_bounded() {
        assert!(is_duration(5.0));
        assert!(is_duration(120.0));
        assert!(!is_duration(0.0));
        assert!(!is_duration(7.0));
        assert!(!is_duration(125.0));
        assert!(!is_duration(10.5));
        assert_eq!(start_duration(15.0), Some(900_000));
        assert_eq!(start_duration(7.0), None);
        assert!(PRESET_MINUTES.iter().all(|m| is_duration(*m as f64)));
    }

    #[test]
    fn remaining_formats_round_up() {
        assert_eq!(format_remaining(0.0), "0:00");
        assert_eq!(format_remaining(-5000.0), "0:00");
        assert_eq!(format_remaining(59_001.0), "1:00");
        assert_eq!(format_remaining(61_000.0), "1:01");
        assert_eq!(format_remaining(3_661_000.0), "1:01:01");
        assert_eq!(remaining_at(1000, 400), 600);
        assert_eq!(remaining_at(1000, 1400), 0);
    }

    #[test]
    fn storage_keys_and_ticker() {
        assert_eq!(storage_key(None), "OpenTubeX/sleepTimer");
        assert_eq!(storage_key(Some("tab1")), "OpenTubeX/sleepTimer/tab1");
        assert!(ticker_runs(true, false));
        assert!(!ticker_runs(true, true));
        assert!(!ticker_runs(false, false));
        assert_eq!(stored_duration(Some(9), 5), StoredDuration::EndsAt(9));
        assert_eq!(stored_duration(None, 5), StoredDuration::Remaining(5));
        assert!(store_remaining_on_hide(true, Some(Mode::Duration)));
        assert!(!store_remaining_on_hide(true, Some(Mode::EndOfVideo)));
        assert!(!store_remaining_on_hide(false, Some(Mode::Duration)));
        assert_eq!(Mode::parse("end-of-chapter"), Some(Mode::EndOfChapter));
        assert_eq!(Mode::EndOfVideo.as_str(), "end-of-video");
    }

    #[test]
    fn starts_validate_their_inputs() {
        assert!(start_end_of_video("abc"));
        assert!(!start_end_of_video(""));
        assert!(start_end_of_chapter("abc", 60.0, 10.0));
        assert!(!start_end_of_chapter("abc", 10.0, 10.0));
        assert!(!start_end_of_chapter("", 60.0, 10.0));
        assert!(!start_end_of_chapter("abc", f64::INFINITY, 10.0));
    }

    #[test]
    fn chapter_check_stops_rechecks_or_cancels() {
        let check = |current, rate| {
            check_chapter(
                Some(Mode::EndOfChapter),
                false,
                false,
                "v",
                "v",
                60.0,
                current,
                rate,
            )
        };
        assert_eq!(
            check(59.99, 1.0),
            ChapterCheck::Stop {
                seek_to_seconds: 59.95
            }
        );
        assert!(matches!(
            check(50.0, 2.0),
            ChapterCheck::Recheck { delay_ms } if (delay_ms - 4975.0).abs() < 0.001
        ));
        assert_eq!(
            check(59.949, 100.0),
            ChapterCheck::Recheck { delay_ms: 4.0 }
        );
        assert_eq!(check(50.0, 0.0), ChapterCheck::Armed);
        assert_eq!(
            check_chapter(
                Some(Mode::EndOfChapter),
                true,
                false,
                "v",
                "v",
                60.0,
                59.99,
                1.0
            ),
            ChapterCheck::Idle
        );
        assert_eq!(
            check_chapter(
                Some(Mode::EndOfChapter),
                false,
                true,
                "v",
                "v",
                60.0,
                59.99,
                1.0
            ),
            ChapterCheck::Idle
        );
        assert_eq!(
            check_chapter(
                Some(Mode::Duration),
                false,
                false,
                "v",
                "v",
                60.0,
                59.99,
                1.0
            ),
            ChapterCheck::Idle
        );
        assert_eq!(
            check_chapter(
                Some(Mode::EndOfChapter),
                false,
                false,
                "old",
                "new",
                60.0,
                10.0,
                1.0
            ),
            ChapterCheck::Cancel
        );
    }

    #[test]
    fn seek_and_video_change_rules() {
        assert_eq!(
            on_seeked(Some(Mode::EndOfChapter), 60.0, 60.0),
            Seeked::Cancel
        );
        assert_eq!(
            on_seeked(Some(Mode::EndOfChapter), 30.0, 60.0),
            Seeked::Recheck
        );
        assert_eq!(on_seeked(Some(Mode::Duration), 60.0, 60.0), Seeked::Ignore);
        assert!(cancel_on_video_change(Some(Mode::EndOfVideo), "a", "b"));
        assert!(!cancel_on_video_change(Some(Mode::Duration), "a", "b"));
        assert!(consume_end_of_video(Some(Mode::EndOfChapter), "a", "a"));
        assert!(!consume_end_of_video(Some(Mode::EndOfChapter), "a", "b"));
        assert!(!consume_end_of_video(Some(Mode::Duration), "a", "a"));
    }

    #[test]
    fn restore_decisions() {
        let duration = StoredTimer {
            mode: Some(Mode::Duration),
            duration_minutes: Some(15.0),
            remaining_ms: Some(60_000.0),
            ..StoredTimer::default()
        };
        assert_eq!(
            restore(duration, "v", 0, false),
            Restore::Duration {
                minutes: 15,
                remaining_ms: 60_000,
                resume: true
            }
        );
        assert_eq!(
            restore(duration, "v", 0, true),
            Restore::Duration {
                minutes: 15,
                remaining_ms: 60_000,
                resume: false
            }
        );
        let deadline = StoredTimer {
            remaining_ms: None,
            ends_at_ms: Some(90_000),
            ..duration
        };
        assert_eq!(
            restore(deadline, "v", 30_000, false),
            Restore::Duration {
                minutes: 15,
                remaining_ms: 60_000,
                resume: true
            }
        );
        assert_eq!(restore(deadline, "v", 90_000, false), Restore::Clear);
        let invalid = StoredTimer {
            duration_minutes: Some(7.0),
            ..duration
        };
        assert_eq!(restore(invalid, "v", 0, false), Restore::Clear);
        let end_of_video = StoredTimer {
            mode: Some(Mode::EndOfVideo),
            video_id: Some("v"),
            ..StoredTimer::default()
        };
        assert_eq!(restore(end_of_video, "v", 0, false), Restore::EndOfVideo);
        assert_eq!(restore(end_of_video, "other", 0, false), Restore::Clear);
        let chapter = StoredTimer {
            mode: Some(Mode::EndOfChapter),
            video_id: Some("v"),
            end_seconds: Some(60.0),
            ..StoredTimer::default()
        };
        assert_eq!(
            restore(chapter, "v", 0, false),
            Restore::EndOfChapter { end_seconds: 60.0 }
        );
        let bad_chapter = StoredTimer {
            end_seconds: Some(0.0),
            ..chapter
        };
        assert_eq!(restore(bad_chapter, "v", 0, false), Restore::Clear);
        assert_eq!(
            restore(StoredTimer::default(), "v", 0, false),
            Restore::Clear
        );
    }
}

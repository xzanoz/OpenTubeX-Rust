//! Port of `src/renderer/components/FtShakaVideoPlayer/opentubex/useSponsorBlockPlayback.js`.
//!
//! Caller boundary: Vue reactivity, the player, fetching, voting,
//! toasts, timers, and i18n stay with the caller. This module
//! holds the playback constants and pure segment rules: category
//! and action lists, end tolerance, info timestamps, vote
//! contributions, prompt activity, and the not-found refetch gate.
//! Point-segment detection is imported by the source from the
//! submission composable; its rule is duplicated here in miniature.

pub const SPONSORBLOCK_HIGHLIGHT_LABEL_PLAYBACK_MS: u64 = 5000;
pub const SPONSORBLOCK_SEGMENT_START_TOLERANCE_SECONDS: f64 = 0.1;
/// Media elements store positions with limited precision, so
/// seeking to a segment's end can land just before it.
pub const SPONSORBLOCK_SEGMENT_END_TOLERANCE_SECONDS: f64 = 0.01;
pub const SPONSORBLOCK_SKIP_SCHEDULE_LEAD_MS: u64 = 500;
pub const SPONSORBLOCK_SKIP_POLL_INTERVAL_MS: u64 = 4;
pub const SPONSORBLOCK_TERMINAL_OUTRO_TOLERANCE_SECONDS: f64 = 1.0;
pub const SPONSORBLOCK_NOT_FOUND_REFETCH_RECENT_VIDEO_AGE_MS: f64 = 24.0 * 60.0 * 60.0 * 1000.0;
pub const SPONSORBLOCK_NOT_FOUND_REFETCH_MIN_DELAY_MS: f64 = 10_000.0;
pub const SPONSORBLOCK_NOT_FOUND_REFETCH_MAX_DELAY_MS: f64 = 40_000.0;

pub const SPONSORBLOCK_CATEGORIES: [&str; 10] = [
    "sponsor",
    "selfpromo",
    "interaction",
    "intro",
    "outro",
    "preview",
    "hook",
    "music_offtopic",
    "filler",
    "poi_highlight",
];
pub const SPONSORBLOCK_INFO_CATEGORIES: [&str; 11] = [
    "sponsor",
    "selfpromo",
    "interaction",
    "intro",
    "outro",
    "preview",
    "hook",
    "music_offtopic",
    "filler",
    "poi_highlight",
    "exclusive_access",
];
pub const SPONSORBLOCK_INFO_ACTION_TYPES: [&str; 4] = ["skip", "mute", "full", "poi"];
pub const SPONSORBLOCK_PLAYBACK_ACTION_TYPES: [&str; 3] = ["skip", "mute", "poi"];

pub fn is_before_sponsor_block_segment_end(current_time: f64, end_time: f64) -> bool {
    current_time < end_time - SPONSORBLOCK_SEGMENT_END_TOLERANCE_SECONDS
}

/// A segment as the playback rules see it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Segment<'a> {
    pub category: &'a str,
    pub action_type: Option<&'a str>,
    pub start_time: f64,
    pub end_time: f64,
}

/// Point segments are `poi` actions or the highlight category.
pub fn is_point_segment(segment: Segment<'_>) -> bool {
    segment.action_type == Some("poi") || segment.category == "poi_highlight"
}

/// Where skipping a segment lands: its start for a point, else end.
pub fn segment_skip_target(segment: Segment<'_>) -> f64 {
    if is_point_segment(segment) {
        segment.start_time
    } else {
        segment.end_time
    }
}

/// A prompt is active before a point segment, or inside a ranged
/// segment (with the end tolerance).
pub fn segment_active_for_prompt(segment: Segment<'_>, current_time: f64) -> bool {
    if is_point_segment(segment) {
        current_time < segment.start_time
    } else {
        current_time >= segment.start_time
            && is_before_sponsor_block_segment_end(current_time, segment.end_time)
    }
}

/// Info-menu timestamp: `m:ss.mmm`, or `h:mm:ss.mmm` past an hour.
/// Non-finite and negative inputs read as 0.
pub fn format_info_timestamp(seconds: f64) -> String {
    let safe = if seconds.is_finite() {
        seconds.max(0.0)
    } else {
        0.0
    };
    let total_ms = (safe * 1000.0).round() as i64;
    let ms = total_ms % 1000;
    let total_seconds = total_ms / 1000;
    let seconds_part = total_seconds % 60;
    let total_minutes = total_seconds / 60;
    let minutes_part = total_minutes % 60;
    let hours = total_minutes / 60;
    if hours > 0 {
        format!("{hours}:{minutes_part:02}:{seconds_part:02}.{ms:03}")
    } else {
        format!("{minutes_part}:{seconds_part:02}.{ms:03}")
    }
}

/// The time text of an info segment, without i18n: `None` for a
/// full-video segment (the caller shows its label), one timestamp
/// for a point, and a start/end pair otherwise.
pub fn info_segment_times(segment: Segment<'_>) -> Option<(String, Option<String>)> {
    if segment.action_type == Some("full") {
        return None;
    }
    let start = format_info_timestamp(segment.start_time);
    if is_point_segment(segment) {
        Some((start, None))
    } else {
        Some((start, Some(format_info_timestamp(segment.end_time))))
    }
}

/// How a vote moves the segment's vote count: up 1, down 0 in the
/// API's encoding, anything else (including no vote) neutral.
pub fn vote_contribution(vote: Option<i64>) -> i64 {
    match vote {
        Some(1) => 1,
        Some(0) => -1,
        _ => 0,
    }
}

/// The vote a click sends: clicking the same vote again withdraws
/// it (`None`, sent as type 20), unless copying to a draft.
pub fn next_vote(previous: Option<i64>, clicked: i64, copy_to_draft: bool) -> Option<i64> {
    if !copy_to_draft && previous == Some(clicked) {
        None
    } else {
        Some(clicked)
    }
}

pub fn vote_request_type(next: Option<i64>) -> i64 {
    next.unwrap_or(20)
}

/// Whether a video is recent enough for the not-found refetch:
/// published within the last day, not in the future. `published`
/// and `now` are epoch milliseconds.
pub fn is_recent_video_for_refetch(published: f64, now: f64) -> bool {
    if !published.is_finite() || published <= 0.0 {
        return false;
    }
    let age = now - published;
    (0.0..=SPONSORBLOCK_NOT_FOUND_REFETCH_RECENT_VIDEO_AGE_MS).contains(&age)
}

/// Whether to schedule the not-found refetch at all.
pub fn should_schedule_not_found_refetch(
    use_sponsor_block: bool,
    recent_video: bool,
    video_id: &str,
    info_segment_count: usize,
) -> bool {
    use_sponsor_block && recent_video && !video_id.is_empty() && info_segment_count == 0
}

/// Refetch delay for a random draw in `[0, 1)`: 10 to 40 seconds.
pub fn not_found_refetch_delay_ms(random: f64) -> f64 {
    SPONSORBLOCK_NOT_FOUND_REFETCH_MIN_DELAY_MS
        + random
            * (SPONSORBLOCK_NOT_FOUND_REFETCH_MAX_DELAY_MS
                - SPONSORBLOCK_NOT_FOUND_REFETCH_MIN_DELAY_MS)
}

/// Seconds until a prompt's skip target, never negative; under a
/// minute the label is whole seconds, above it the caller formats
/// the ceiling as a timestamp.
pub fn prompt_remaining_seconds(segment: Segment<'_>, current_time: f64) -> f64 {
    (segment_skip_target(segment) - current_time).max(0.0)
}

pub fn prompt_time_label(segment: Option<Segment<'_>>, current_time: f64) -> PromptTimeLabel {
    let Some(segment) = segment else {
        return PromptTimeLabel::Seconds(0);
    };
    let remaining = prompt_remaining_seconds(segment, current_time);
    if remaining < 60.0 {
        PromptTimeLabel::Seconds(remaining.ceil() as i64)
    } else {
        PromptTimeLabel::TimestampSeconds(remaining.ceil() as i64)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PromptTimeLabel {
    /// Rendered as `{n}s`.
    Seconds(i64),
    /// Rendered by the caller's duration-as-timestamp formatter.
    TimestampSeconds(i64),
}

/// Playback keeps only segments whose action type plays back and
/// whose category is on the seek bar.
pub fn keeps_for_playback(segment: Segment<'_>, seek_bar_categories: &[&str]) -> bool {
    segment
        .action_type
        .is_some_and(|action| SPONSORBLOCK_PLAYBACK_ACTION_TYPES.contains(&action))
        && seek_bar_categories.contains(&segment.category)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ranged() -> Segment<'static> {
        Segment {
            category: "sponsor",
            action_type: Some("skip"),
            start_time: 10.0,
            end_time: 20.0,
        }
    }

    #[test]
    fn end_tolerance_and_prompt_activity() {
        assert!(is_before_sponsor_block_segment_end(19.98, 20.0));
        assert!(!is_before_sponsor_block_segment_end(19.995, 20.0));
        assert!(segment_active_for_prompt(ranged(), 10.0));
        assert!(!segment_active_for_prompt(ranged(), 9.9));
        let point = Segment {
            category: "poi_highlight",
            action_type: None,
            start_time: 30.0,
            end_time: 30.0,
        };
        assert!(is_point_segment(point));
        assert!(segment_active_for_prompt(point, 29.0));
        assert!(!segment_active_for_prompt(point, 30.0));
        assert_eq!(segment_skip_target(point), 30.0);
        assert_eq!(segment_skip_target(ranged()), 20.0);
    }

    #[test]
    fn info_timestamps() {
        assert_eq!(format_info_timestamp(0.0), "0:00.000");
        assert_eq!(format_info_timestamp(65.25), "1:05.250");
        assert_eq!(format_info_timestamp(3661.5), "1:01:01.500");
        assert_eq!(format_info_timestamp(-3.0), "0:00.000");
        assert_eq!(format_info_timestamp(f64::NAN), "0:00.000");
        assert_eq!(
            info_segment_times(ranged()),
            Some(("0:10.000".into(), Some("0:20.000".into())))
        );
        let full = Segment {
            action_type: Some("full"),
            ..ranged()
        };
        assert_eq!(info_segment_times(full), None);
    }

    #[test]
    fn votes_toggle_and_count() {
        assert_eq!(vote_contribution(Some(1)), 1);
        assert_eq!(vote_contribution(Some(0)), -1);
        assert_eq!(vote_contribution(None), 0);
        assert_eq!(next_vote(Some(1), 1, false), None);
        assert_eq!(next_vote(Some(1), 1, true), Some(1));
        assert_eq!(next_vote(Some(0), 1, false), Some(1));
        assert_eq!(vote_request_type(None), 20);
        assert_eq!(vote_request_type(Some(0)), 0);
    }

    #[test]
    fn refetch_gate_and_delay() {
        let now = 100.0 * SPONSORBLOCK_NOT_FOUND_REFETCH_RECENT_VIDEO_AGE_MS;
        assert!(is_recent_video_for_refetch(now - 1000.0, now));
        assert!(!is_recent_video_for_refetch(now + 1.0, now));
        assert!(!is_recent_video_for_refetch(0.0, now));
        assert!(should_schedule_not_found_refetch(true, true, "abc", 0));
        assert!(!should_schedule_not_found_refetch(true, true, "", 0));
        assert!(!should_schedule_not_found_refetch(true, true, "abc", 2));
        assert_eq!(not_found_refetch_delay_ms(0.0), 10_000.0);
        assert_eq!(not_found_refetch_delay_ms(0.5), 25_000.0);
    }

    #[test]
    fn prompt_labels_and_playback_filter() {
        assert_eq!(prompt_time_label(None, 0.0), PromptTimeLabel::Seconds(0));
        assert_eq!(
            prompt_time_label(Some(ranged()), 15.2),
            PromptTimeLabel::Seconds(5)
        );
        let far = Segment {
            end_time: 200.0,
            ..ranged()
        };
        assert_eq!(
            prompt_time_label(Some(far), 10.0),
            PromptTimeLabel::TimestampSeconds(190)
        );
        assert!(keeps_for_playback(ranged(), &["sponsor"]));
        assert!(!keeps_for_playback(ranged(), &["intro"]));
        let full = Segment {
            action_type: Some("full"),
            ..ranged()
        };
        assert!(!keeps_for_playback(full, &["sponsor"]));
        assert_eq!(
            SPONSORBLOCK_INFO_CATEGORIES.len(),
            SPONSORBLOCK_CATEGORIES.len() + 1
        );
    }
}

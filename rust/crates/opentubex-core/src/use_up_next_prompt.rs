//! Port of the pure decisions in
//! `src/renderer/components/FtShakaVideoPlayer/opentubex/useUpNextPrompt.js`.
//!
//! Caller boundary: Vue reactivity, the store, fetching the
//! preferred title, and rendering stay with the caller. This module
//! owns when the prompt starts, which entry it is keyed to, when it
//! is visible, and how its title is chosen.

/// Videos without an end screen or an outro segment offer the next
/// video this long before they end.
pub const UP_NEXT_PROMPT_FALLBACK_SECONDS: f64 = 10.0;

/// How far an outro segment's end may sit from the duration and
/// still count as running to the end
/// (`SPONSORBLOCK_TERMINAL_OUTRO_TOLERANCE_SECONDS` in
/// `useSponsorBlockPlayback.js`).
pub const TERMINAL_OUTRO_TOLERANCE_SECONDS: f64 = 1.0;

/// A SponsorBlock segment, reduced to what the start time needs.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Segment {
    pub is_outro: bool,
    pub start_time: f64,
    pub end_time: f64,
}

/// Where the video's own content ends: at its earliest end-screen
/// annotation, or at an outro segment that runs to the end,
/// whichever comes first; without either, the fallback before the
/// end. `None` when the duration is missing, non-finite, or not
/// positive, and when the start would not fall inside the video.
pub fn up_next_prompt_start_time(
    duration: Option<f64>,
    annotation_start_times: &[f64],
    segments: &[Segment],
) -> Option<f64> {
    let duration = duration?;
    if !duration.is_finite() || duration <= 0.0 {
        return None;
    }
    let mut start_time = f64::INFINITY;
    for start in annotation_start_times {
        start_time = start_time.min(*start);
    }
    for segment in segments {
        if segment.is_outro
            && (segment.end_time - duration).abs() <= TERMINAL_OUTRO_TOLERANCE_SECONDS
        {
            start_time = start_time.min(segment.start_time);
        }
    }
    if start_time == f64::INFINITY {
        start_time = duration - UP_NEXT_PROMPT_FALLBACK_SECONDS;
    }
    if start_time > 0.0 && start_time < duration {
        Some(start_time)
    } else {
        None
    }
}

/// The identity of the offered entry: the current video and the
/// next entry, as another entry of the same video can follow. The
/// queue item id wins over the playlist item id, which wins over
/// the video id; a missing next video leaves `undefined`.
pub fn prompt_key(
    video_id: &str,
    queue_item_id: Option<&str>,
    playlist_item_id: Option<&str>,
    next_video_id: Option<&str>,
) -> String {
    let entry = queue_item_id
        .or(playlist_item_id)
        .or(next_video_id)
        .unwrap_or("undefined");
    format!("{video_id}\n{entry}")
}

/// Inputs of the visibility decision.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Visibility {
    pub enabled: bool,
    pub hidden: bool,
    pub has_next_video_id: bool,
    pub dismissed: bool,
    pub current_time: f64,
    pub start_time: Option<f64>,
}

/// Whether the prompt shows: enabled, not hidden, a next video
/// exists, this entry was not dismissed, and playback reached the
/// start time.
pub fn prompt_visible(visibility: Visibility) -> bool {
    if !visibility.enabled
        || visibility.hidden
        || !visibility.has_next_video_id
        || visibility.dismissed
    {
        return false;
    }
    match visibility.start_time {
        Some(start_time) => visibility.current_time >= start_time,
        None => false,
    }
}

/// What the preferred-title watcher does when visibility, the next
/// video, or the translation setting changes. It always clears the
/// previous title first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TitleAction {
    /// Leave the cleared title: not visible, translation is not
    /// avoided app-wide, or the entry opens its own route (queued
    /// external media and downloads, whose IDs are not YouTube's).
    ClearOnly,
    /// Use the cached preferred title at once.
    UseCached(String),
    /// Fetch the preferred title; a later change cancels applying
    /// it through the watcher's cleanup.
    Fetch,
}

/// Decide the title action. `avoid_translation` is the store value;
/// only `entire_app` fetches. The caller looks the cached title up
/// only when the first checks pass, so it passes `None` otherwise.
pub fn title_action(
    visible: bool,
    avoid_translation: &str,
    has_route: bool,
    cached_title: Option<&str>,
) -> TitleAction {
    if !visible || avoid_translation != "entire_app" || has_route {
        return TitleAction::ClearOnly;
    }
    match cached_title {
        Some(title) => TitleAction::UseCached(title.to_string()),
        None => TitleAction::Fetch,
    }
}

/// Whether a fetched title is applied: only while its watcher run
/// is still active and the title is non-empty (truthy).
pub fn fetched_title_applies(active: bool, title: Option<&str>) -> bool {
    active && title.is_some_and(|title| !title.is_empty())
}

/// The shown title: the preferred title, else the next video's own
/// title, else empty.
pub fn prompt_title<'a>(preferred: Option<&'a str>, next_title: Option<&'a str>) -> &'a str {
    preferred.or(next_title).unwrap_or("")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn outro(start_time: f64, end_time: f64) -> Segment {
        Segment {
            is_outro: true,
            start_time,
            end_time,
        }
    }

    #[test]
    fn fallback_is_ten_seconds_before_the_end() {
        assert_eq!(up_next_prompt_start_time(Some(100.0), &[], &[]), Some(90.0));
        // A video no longer than the fallback never prompts.
        assert_eq!(up_next_prompt_start_time(Some(10.0), &[], &[]), None);
        assert_eq!(up_next_prompt_start_time(Some(5.0), &[], &[]), None);
    }

    #[test]
    fn invalid_durations_never_prompt() {
        for duration in [
            None,
            Some(0.0),
            Some(-3.0),
            Some(f64::NAN),
            Some(f64::INFINITY),
        ] {
            assert_eq!(up_next_prompt_start_time(duration, &[1.0], &[]), None);
        }
    }

    #[test]
    fn earliest_annotation_wins() {
        assert_eq!(
            up_next_prompt_start_time(Some(100.0), &[80.0, 70.0, 90.0], &[]),
            Some(70.0)
        );
        // Annotations at or past the edges suppress the prompt.
        assert_eq!(up_next_prompt_start_time(Some(100.0), &[0.0], &[]), None);
        assert_eq!(up_next_prompt_start_time(Some(100.0), &[100.0], &[]), None);
        assert_eq!(up_next_prompt_start_time(Some(100.0), &[120.0], &[]), None);
    }

    #[test]
    fn terminal_outro_counts_within_tolerance() {
        assert_eq!(
            up_next_prompt_start_time(Some(100.0), &[], &[outro(85.0, 100.0)]),
            Some(85.0)
        );
        assert_eq!(
            up_next_prompt_start_time(Some(100.0), &[], &[outro(85.0, 99.0)]),
            Some(85.0)
        );
        assert_eq!(
            up_next_prompt_start_time(Some(100.0), &[], &[outro(85.0, 101.0)]),
            Some(85.0)
        );
        // Ending too early falls back instead.
        assert_eq!(
            up_next_prompt_start_time(Some(100.0), &[], &[outro(85.0, 98.9)]),
            Some(90.0)
        );
        // Non-outro segments never count.
        let sponsor = Segment {
            is_outro: false,
            start_time: 85.0,
            end_time: 100.0,
        };
        assert_eq!(
            up_next_prompt_start_time(Some(100.0), &[], &[sponsor]),
            Some(90.0)
        );
    }

    #[test]
    fn annotation_and_outro_take_the_earlier() {
        assert_eq!(
            up_next_prompt_start_time(Some(100.0), &[88.0], &[outro(82.0, 100.0)]),
            Some(82.0)
        );
        assert_eq!(
            up_next_prompt_start_time(Some(100.0), &[78.0], &[outro(82.0, 100.0)]),
            Some(78.0)
        );
    }

    #[test]
    fn prompt_key_prefers_queue_then_playlist_then_video() {
        assert_eq!(
            prompt_key("cur", Some("q1"), Some("p1"), Some("next")),
            "cur\nq1"
        );
        assert_eq!(prompt_key("cur", None, Some("p1"), Some("next")), "cur\np1");
        assert_eq!(prompt_key("cur", None, None, Some("next")), "cur\nnext");
        assert_eq!(prompt_key("cur", None, None, None), "cur\nundefined");
    }

    #[test]
    fn visibility_needs_every_condition() {
        let base = Visibility {
            enabled: true,
            hidden: false,
            has_next_video_id: true,
            dismissed: false,
            current_time: 90.0,
            start_time: Some(90.0),
        };
        assert!(prompt_visible(base));
        assert!(!prompt_visible(Visibility {
            current_time: 89.9,
            ..base
        }));
        assert!(!prompt_visible(Visibility {
            enabled: false,
            ..base
        }));
        assert!(!prompt_visible(Visibility {
            hidden: true,
            ..base
        }));
        assert!(!prompt_visible(Visibility {
            has_next_video_id: false,
            ..base
        }));
        assert!(!prompt_visible(Visibility {
            dismissed: true,
            ..base
        }));
        assert!(!prompt_visible(Visibility {
            start_time: None,
            ..base
        }));
    }

    #[test]
    fn title_action_gates_on_visibility_setting_and_route() {
        assert_eq!(
            title_action(false, "entire_app", false, Some("T")),
            TitleAction::ClearOnly
        );
        assert_eq!(
            title_action(true, "titles_only", false, Some("T")),
            TitleAction::ClearOnly
        );
        assert_eq!(
            title_action(true, "entire_app", true, Some("T")),
            TitleAction::ClearOnly
        );
        assert_eq!(
            title_action(true, "entire_app", false, Some("T")),
            TitleAction::UseCached("T".to_string())
        );
        assert_eq!(
            title_action(true, "entire_app", false, None),
            TitleAction::Fetch
        );
    }

    #[test]
    fn fetched_title_and_shown_title() {
        assert!(fetched_title_applies(true, Some("T")));
        assert!(!fetched_title_applies(false, Some("T")));
        assert!(!fetched_title_applies(true, Some("")));
        assert!(!fetched_title_applies(true, None));
        assert_eq!(prompt_title(Some("P"), Some("N")), "P");
        assert_eq!(prompt_title(None, Some("N")), "N");
        assert_eq!(prompt_title(None, None), "");
    }
}

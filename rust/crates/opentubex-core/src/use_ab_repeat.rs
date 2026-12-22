//! Port of `src/renderer/components/FtShakaVideoPlayer/opentubex/useAbRepeat.js`.
//!
//! Caller boundary: Vue refs, the Shaka player and video element,
//! pointer/keyboard events, timers, and marker DOM stay with the
//! caller; this module captures the boundary clamping, pointer
//! and preview geometry, keyboard stepping, repeat decisions, and
//! state transitions as pure functions. Range validation itself
//! lives in the `abRepeat` helper port; the caller passes its
//! verdict in where a transition depends on it.

/// Dragging or stepping a boundary keeps at least this much
/// range between A and B.
pub const AB_REPEAT_MIN_RANGE_SECONDS: f64 = 0.05;
/// Playback within this of B counts as having reached it, and
/// the same slack applies before A.
pub const AB_REPEAT_BOUNDARY_TOLERANCE_SECONDS: f64 = 0.012;
/// The boundary check timer never fires sooner than this.
pub const AB_REPEAT_MIN_SCHEDULE_DELAY_MS: f64 = 4.0;
/// Marker buttons sit this far left of their time's position.
pub const AB_REPEAT_MARKER_OFFSET_PX: f64 = 22.0;
/// Keyboard step for a focused marker, and with Shift held.
pub const AB_REPEAT_KEY_STEP_SECONDS: f64 = 0.1;
pub const AB_REPEAT_KEY_STEP_SHIFT_SECONDS: f64 = 1.0;

/// Which boundary a gesture or keypress moves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AbRepeatPoint {
    Start,
    End,
}

impl AbRepeatPoint {
    /// Marker class suffix and label letter.
    pub fn letter(self) -> &'static str {
        match self {
            AbRepeatPoint::Start => "A",
            AbRepeatPoint::End => "B",
        }
    }

    /// Translation key naming the point in value-change messages.
    pub fn label_key(self) -> &'static str {
        match self {
            AbRepeatPoint::Start => "Video.Player.A-B Repeat.Point A",
            AbRepeatPoint::End => "Video.Player.A-B Repeat.Point B",
        }
    }
}

/// Translation key for a validation failure, or empty when the
/// range is valid. The caller passes the helper's validation
/// string (`end-not-after-start` / `outside-duration`).
pub fn validation_message_key(validation: Option<&str>) -> &'static str {
    match validation {
        Some("end-not-after-start") => "Video.Player.A-B Repeat.End Before Start",
        Some("outside-duration") => "Video.Player.A-B Repeat.Outside Duration",
        _ => "",
    }
}

/// Clamps a boundary value into the seek range, keeping the
/// minimum range against the other boundary when it is set.
/// Non-finite seek-range ends fall back to 0 and the duration,
/// which the caller passes as infinity when unknown.
pub fn clamp_ab_repeat_boundary(
    point: AbRepeatPoint,
    value: f64,
    other: Option<f64>,
    seek_start: f64,
    seek_end: f64,
    duration: f64,
) -> f64 {
    let range_start = if seek_start.is_finite() {
        seek_start
    } else {
        0.0
    };
    let range_end = if seek_end.is_finite() {
        seek_end
    } else {
        duration
    };
    match point {
        AbRepeatPoint::Start => {
            let latest_start = other.map_or(range_end, |end| end - AB_REPEAT_MIN_RANGE_SECONDS);
            value.max(range_start).min(range_start.max(latest_start))
        }
        AbRepeatPoint::End => {
            let earliest_end =
                other.map_or(range_start, |start| start + AB_REPEAT_MIN_RANGE_SECONDS);
            value.min(range_end).max(range_end.min(earliest_end))
        }
    }
}

/// The boundary time under a pointer x on the seek bar, clamped
/// like a drag. `bounds_left`/`bounds_width` are the bar's
/// client rect; the caller guarantees a positive width.
#[allow(clippy::too_many_arguments)]
pub fn boundary_at_pointer(
    point: AbRepeatPoint,
    client_x: f64,
    bounds_left: f64,
    bounds_width: f64,
    other: Option<f64>,
    seek_start: f64,
    seek_end: f64,
    duration: f64,
) -> f64 {
    let position = ((client_x - bounds_left) / bounds_width).clamp(0.0, 1.0);
    clamp_ab_repeat_boundary(
        point,
        seek_start + position * (seek_end - seek_start),
        other,
        seek_start,
        seek_end,
        duration,
    )
}

/// A time's fraction along the seek bar, clamped to the edges:
/// the media duration can extend beyond the last seekable
/// sample, so saved boundaries stay visible at the nearest edge.
pub fn timeline_fraction(time: f64, seek_start: f64, seek_end: f64) -> f64 {
    let duration = seek_end - seek_start;
    ((time - seek_start) / duration).clamp(0.0, 1.0)
}

/// Marker `left` as a percentage of the bar, before the pixel
/// offset the stylesheet subtracts.
pub fn marker_left_percent(time: f64, seek_start: f64, seek_end: f64) -> f64 {
    timeline_fraction(time, seek_start, seek_end) * 100.0
}

/// Drag preview geometry: how far the dragged marker translates
/// in pixels, and the range bar's `translateX`/`scaleX`, all
/// from where the saved times are drawn. Changing the boundary
/// itself would rebuild the markers every frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DragPreview {
    pub marker_translate_px: f64,
    pub range_translate_px: f64,
    pub range_scale_x: f64,
}

/// Computes the preview, or `None` when there is nothing to
/// preview: the dragged point is unset, the seek range is
/// empty, or the saved range has no width on the bar. When only
/// one point is saved the marker still moves and the range
/// fields are zero; the caller checks both points before
/// applying them, as the source does.
pub fn drag_preview(
    point: AbRepeatPoint,
    value: f64,
    saved_start: Option<f64>,
    saved_end: Option<f64>,
    bounds_width: f64,
    seek_start: f64,
    seek_end: f64,
) -> Option<DragPreview> {
    let duration = seek_end - seek_start;
    let saved = match point {
        AbRepeatPoint::Start => saved_start,
        AbRepeatPoint::End => saved_end,
    }?;
    if duration <= 0.0 || duration.is_nan() {
        return None;
    }
    let x = |time: f64| timeline_fraction(time, seek_start, seek_end) * bounds_width;
    let marker_translate_px = x(value) - x(saved);
    let (Some(start), Some(end)) = (saved_start, saved_end) else {
        return Some(DragPreview {
            marker_translate_px,
            range_translate_px: 0.0,
            range_scale_x: 0.0,
        });
    };
    let saved_left = x(start);
    let saved_width = x(end) - saved_left;
    if saved_width <= 0.0 {
        return None;
    }
    let left = if point == AbRepeatPoint::Start {
        x(value)
    } else {
        saved_left
    };
    let right = if point == AbRepeatPoint::End {
        x(value)
    } else {
        x(end)
    };
    Some(DragPreview {
        marker_translate_px,
        range_translate_px: left - saved_left,
        range_scale_x: (right - left).max(0.0) / saved_width,
    })
}

/// Keyboard adjustment of a focused marker: ArrowLeft/Right
/// step by 0.1s (1s with Shift), clamped like a drag. Other
/// keys and an unset boundary change nothing.
#[allow(clippy::too_many_arguments)]
pub fn keydown_boundary(
    point: AbRepeatPoint,
    key: &str,
    shift: bool,
    current: Option<f64>,
    other: Option<f64>,
    seek_start: f64,
    seek_end: f64,
    duration: f64,
) -> Option<f64> {
    let direction = match key {
        "ArrowLeft" => -1.0,
        "ArrowRight" => 1.0,
        _ => return None,
    };
    let current = current?;
    let step = if shift {
        AB_REPEAT_KEY_STEP_SHIFT_SECONDS
    } else {
        AB_REPEAT_KEY_STEP_SECONDS
    };
    Some(clamp_ab_repeat_boundary(
        point,
        current + direction * step,
        other,
        seek_start,
        seek_end,
        duration,
    ))
}

/// The duration the composable validates against: the video's
/// finite, non-negative duration, else infinity.
pub fn ab_repeat_duration(video_duration: Option<f64>) -> f64 {
    video_duration
        .filter(|duration| duration.is_finite() && *duration >= 0.0)
        .unwrap_or(f64::INFINITY)
}

/// What the boundary check decides at the current position.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BoundaryAction {
    /// Outside the range (or at B): seek back to A. `count_repeat`
    /// is true only when playback genuinely ran into B.
    RepeatFromStart { count_repeat: bool },
    /// Inside the range: schedule the next check.
    Schedule,
    /// Disabled, incomplete, or no video: do nothing.
    Idle,
}

/// The boundary check. Playback that reaches B at the media end
/// has already paused, so the pause state cannot tell it apart
/// from a seek there; only a last in-range playback position
/// (`playback_position`, cleared on seeking) counts as a repeat.
#[allow(clippy::too_many_arguments)]
pub fn check_boundary(
    enabled: bool,
    has_valid_range: bool,
    current_time: f64,
    start: f64,
    end: f64,
    seeking: bool,
    playback_position: Option<f64>,
    count_repeat_requested: bool,
) -> BoundaryAction {
    if !enabled || !has_valid_range {
        return BoundaryAction::Idle;
    }
    let tolerance = AB_REPEAT_BOUNDARY_TOLERANCE_SECONDS;
    let reached_end = current_time >= end - tolerance;
    if current_time < start - tolerance || reached_end {
        let played_to_end = reached_end
            && !seeking
            && playback_position.is_some_and(|position| {
                position >= start - tolerance && position < end - tolerance
            });
        return BoundaryAction::RepeatFromStart {
            count_repeat: count_repeat_requested && played_to_end,
        };
    }
    BoundaryAction::Schedule
}

/// What scheduling the next boundary check decides.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ScheduleAction {
    /// Seek back to A now: playback is outside the range.
    RepeatFromStart,
    /// Arm the timer for this many milliseconds (the helper's
    /// delay, floored), remembering the current position as the
    /// last in-range playback position.
    Arm { delay_ms: f64 },
    /// Paused, seeking, disabled, or incomplete: no timer.
    Idle,
}

/// Scheduling decision; `boundary_delay_ms` is the helper's
/// rate-aware delay to B.
#[allow(clippy::too_many_arguments)]
pub fn schedule_boundary(
    paused: bool,
    seeking: bool,
    enabled: bool,
    has_valid_range: bool,
    current_time: f64,
    start: f64,
    end: f64,
    boundary_delay_ms: f64,
) -> ScheduleAction {
    if paused || seeking || !enabled || !has_valid_range {
        return ScheduleAction::Idle;
    }
    if current_time < start || current_time >= end {
        return ScheduleAction::RepeatFromStart;
    }
    ScheduleAction::Arm {
        delay_ms: boundary_delay_ms.max(AB_REPEAT_MIN_SCHEDULE_DELAY_MS),
    }
}

/// Enabled state after setting one boundary: losing the valid
/// range turns repeat off, completing it turns it on, and an
/// already-valid range keeps the user's toggle.
pub fn enabled_after_boundary_set(
    was_enabled: bool,
    had_valid_range: bool,
    has_valid_range: bool,
) -> bool {
    if !has_valid_range {
        false
    } else if !had_valid_range {
        true
    } else {
        was_enabled
    }
}

/// Whether setting both points at once applies: never while
/// disabled or live, and only for a valid range.
pub fn can_set_range(disabled: bool, is_live: bool, validation_failed: bool) -> bool {
    !disabled && !is_live && !validation_failed
}

/// Whether setting a boundary from the current time proceeds:
/// never while disabled or live, and only at a finite time.
pub fn can_set_current_boundary(disabled: bool, is_live: bool, current_time: f64) -> bool {
    !disabled && !is_live && current_time.is_finite()
}

/// Whether markers render at all: not while disabled, and at
/// least one point must be set (the caller also needs the
/// player, the seek bar, and a positive seek range).
pub fn markers_visible(disabled: bool, start: Option<f64>, end: Option<f64>) -> bool {
    !disabled && (start.is_some() || end.is_some())
}

/// Range bar class: inactive ranges render dimmed.
pub fn range_class(enabled: bool) -> &'static str {
    if enabled {
        "abRepeatRange"
    } else {
        "abRepeatRange abRepeatRangeInactive"
    }
}

/// Marker button class for a point.
pub fn marker_class(point: AbRepeatPoint, enabled: bool) -> String {
    format!(
        "abRepeatMarker abRepeatMarker{}{}",
        point.letter(),
        if enabled {
            ""
        } else {
            " abRepeatMarkerInactive"
        }
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clamping_keeps_minimum_range_and_seek_bounds() {
        // Start cannot pass B minus the minimum range.
        assert_eq!(
            clamp_ab_repeat_boundary(AbRepeatPoint::Start, 9.0, Some(5.0), 0.0, 10.0, 10.0),
            4.95
        );
        // End cannot precede A plus the minimum range.
        assert_eq!(
            clamp_ab_repeat_boundary(AbRepeatPoint::End, 1.0, Some(5.0), 0.0, 10.0, 10.0),
            5.05
        );
        // Without the other point, the seek range bounds it.
        assert_eq!(
            clamp_ab_repeat_boundary(AbRepeatPoint::Start, -3.0, None, 2.0, 10.0, 10.0),
            2.0
        );
        assert_eq!(
            clamp_ab_repeat_boundary(AbRepeatPoint::End, 99.0, None, 2.0, 10.0, 10.0),
            10.0
        );
        // Non-finite seek ends fall back to 0 and the duration.
        assert_eq!(
            clamp_ab_repeat_boundary(
                AbRepeatPoint::End,
                99.0,
                None,
                f64::NAN,
                f64::INFINITY,
                30.0
            ),
            30.0
        );
        // A start already past the range end pins to the range start.
        assert_eq!(
            clamp_ab_repeat_boundary(AbRepeatPoint::Start, 8.0, Some(1.0), 2.0, 10.0, 10.0),
            2.0
        );
    }

    #[test]
    fn pointer_and_timeline_geometry() {
        // Middle of a 200px bar over 0..10s is 5s.
        assert_eq!(
            boundary_at_pointer(
                AbRepeatPoint::Start,
                150.0,
                50.0,
                200.0,
                None,
                0.0,
                10.0,
                10.0
            ),
            5.0
        );
        // Past the bar's edge clamps to the seek end.
        assert_eq!(
            boundary_at_pointer(
                AbRepeatPoint::End,
                999.0,
                50.0,
                200.0,
                None,
                0.0,
                10.0,
                10.0
            ),
            10.0
        );
        assert_eq!(marker_left_percent(2.5, 0.0, 10.0), 25.0);
        assert_eq!(marker_left_percent(-5.0, 0.0, 10.0), 0.0);
        assert_eq!(marker_left_percent(15.0, 0.0, 10.0), 100.0);
    }

    #[test]
    fn drag_preview_moves_marker_and_scales_range() {
        // Saved 2..6 on a 100px bar over 0..10s: 20px..60px.
        let preview = drag_preview(
            AbRepeatPoint::Start,
            4.0,
            Some(2.0),
            Some(6.0),
            100.0,
            0.0,
            10.0,
        )
        .unwrap();
        assert_eq!(preview.marker_translate_px, 20.0);
        assert_eq!(preview.range_translate_px, 20.0);
        assert_eq!(preview.range_scale_x, 0.5);
        let preview = drag_preview(
            AbRepeatPoint::End,
            8.0,
            Some(2.0),
            Some(6.0),
            100.0,
            0.0,
            10.0,
        )
        .unwrap();
        assert_eq!(preview.marker_translate_px, 20.0);
        assert_eq!(preview.range_translate_px, 0.0);
        assert_eq!(preview.range_scale_x, 1.5);
        // Unset point or empty seek range: nothing to preview.
        assert_eq!(
            drag_preview(AbRepeatPoint::Start, 4.0, None, Some(6.0), 100.0, 0.0, 10.0),
            None
        );
        assert_eq!(
            drag_preview(
                AbRepeatPoint::Start,
                4.0,
                Some(2.0),
                Some(6.0),
                100.0,
                5.0,
                5.0
            ),
            None
        );
        // One saved point still moves its marker.
        let preview =
            drag_preview(AbRepeatPoint::End, 8.0, None, Some(6.0), 100.0, 0.0, 10.0).unwrap();
        assert_eq!(preview.marker_translate_px, 20.0);
    }

    #[test]
    fn keyboard_steps_and_duration_fallback() {
        assert_eq!(
            keydown_boundary(
                AbRepeatPoint::Start,
                "ArrowRight",
                false,
                Some(2.0),
                Some(6.0),
                0.0,
                10.0,
                10.0
            ),
            Some(2.1)
        );
        assert_eq!(
            keydown_boundary(
                AbRepeatPoint::End,
                "ArrowLeft",
                true,
                Some(6.0),
                Some(2.0),
                0.0,
                10.0,
                10.0
            ),
            Some(5.0)
        );
        assert_eq!(
            keydown_boundary(
                AbRepeatPoint::Start,
                "Enter",
                false,
                Some(2.0),
                None,
                0.0,
                10.0,
                10.0
            ),
            None
        );
        assert_eq!(
            keydown_boundary(
                AbRepeatPoint::Start,
                "ArrowRight",
                false,
                None,
                None,
                0.0,
                10.0,
                10.0
            ),
            None
        );
        assert_eq!(ab_repeat_duration(Some(30.0)), 30.0);
        assert_eq!(ab_repeat_duration(Some(f64::INFINITY)), f64::INFINITY);
        assert_eq!(ab_repeat_duration(Some(-1.0)), f64::INFINITY);
        assert_eq!(ab_repeat_duration(None), f64::INFINITY);
    }

    #[test]
    fn boundary_check_counts_only_played_repeats() {
        // Inside the range: schedule.
        assert_eq!(
            check_boundary(true, true, 4.0, 2.0, 6.0, false, Some(3.9), true),
            BoundaryAction::Schedule
        );
        // Ran into B from inside: a counted repeat.
        assert_eq!(
            check_boundary(true, true, 6.0, 2.0, 6.0, false, Some(5.9), true),
            BoundaryAction::RepeatFromStart { count_repeat: true }
        );
        // Seeked to B (no in-range playback position): not counted.
        assert_eq!(
            check_boundary(true, true, 6.0, 2.0, 6.0, false, None, true),
            BoundaryAction::RepeatFromStart {
                count_repeat: false
            }
        );
        // Still seeking at B: not counted.
        assert_eq!(
            check_boundary(true, true, 6.0, 2.0, 6.0, true, Some(5.9), true),
            BoundaryAction::RepeatFromStart {
                count_repeat: false
            }
        );
        // Before A: back to start, never counted.
        assert_eq!(
            check_boundary(true, true, 1.0, 2.0, 6.0, false, Some(5.9), true),
            BoundaryAction::RepeatFromStart {
                count_repeat: false
            }
        );
        assert_eq!(
            check_boundary(false, true, 6.0, 2.0, 6.0, false, Some(5.9), true),
            BoundaryAction::Idle
        );
        assert_eq!(
            check_boundary(true, false, 6.0, 2.0, 6.0, false, Some(5.9), true),
            BoundaryAction::Idle
        );
    }

    #[test]
    fn scheduling_and_state_transitions() {
        assert_eq!(
            schedule_boundary(false, false, true, true, 4.0, 2.0, 6.0, 100.0),
            ScheduleAction::Arm { delay_ms: 100.0 }
        );
        // The delay is floored at 4ms.
        assert_eq!(
            schedule_boundary(false, false, true, true, 4.0, 2.0, 6.0, 1.0),
            ScheduleAction::Arm { delay_ms: 4.0 }
        );
        assert_eq!(
            schedule_boundary(false, false, true, true, 6.0, 2.0, 6.0, 100.0),
            ScheduleAction::RepeatFromStart
        );
        assert_eq!(
            schedule_boundary(true, false, true, true, 4.0, 2.0, 6.0, 100.0),
            ScheduleAction::Idle
        );
        assert_eq!(
            schedule_boundary(false, true, true, true, 4.0, 2.0, 6.0, 100.0),
            ScheduleAction::Idle
        );
        // Completing the range turns repeat on; breaking it off;
        // an already-valid range keeps the toggle.
        assert!(enabled_after_boundary_set(false, false, true));
        assert!(!enabled_after_boundary_set(true, true, false));
        assert!(enabled_after_boundary_set(true, true, true));
        assert!(!enabled_after_boundary_set(false, true, true));
        assert!(can_set_range(false, false, false));
        assert!(!can_set_range(false, true, false));
        assert!(!can_set_range(true, false, false));
        assert!(!can_set_range(false, false, true));
        assert!(can_set_current_boundary(false, false, 3.0));
        assert!(!can_set_current_boundary(false, false, f64::NAN));
        assert!(markers_visible(false, Some(1.0), None));
        assert!(!markers_visible(false, None, None));
        assert!(!markers_visible(true, Some(1.0), Some(2.0)));
    }

    #[test]
    fn labels_and_classes() {
        assert_eq!(
            validation_message_key(Some("end-not-after-start")),
            "Video.Player.A-B Repeat.End Before Start"
        );
        assert_eq!(
            validation_message_key(Some("outside-duration")),
            "Video.Player.A-B Repeat.Outside Duration"
        );
        assert_eq!(validation_message_key(None), "");
        assert_eq!(AbRepeatPoint::Start.letter(), "A");
        assert_eq!(AbRepeatPoint::End.letter(), "B");
        assert_eq!(range_class(true), "abRepeatRange");
        assert_eq!(range_class(false), "abRepeatRange abRepeatRangeInactive");
        assert_eq!(
            marker_class(AbRepeatPoint::Start, true),
            "abRepeatMarker abRepeatMarkerA"
        );
        assert_eq!(
            marker_class(AbRepeatPoint::End, false),
            "abRepeatMarker abRepeatMarkerB abRepeatMarkerInactive"
        );
    }
}

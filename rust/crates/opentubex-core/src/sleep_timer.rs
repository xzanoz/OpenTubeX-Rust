//! Sleep timer menu rules, ported from
//! `src/renderer/components/FtShakaVideoPlayer/player-components/SleepTimer.js`.
//!
//! Caller boundary: Shaka settings menu, slider DOM, Vue watchers,
//! timers, i18n, and event dispatch stay with the caller; the
//! minute bounds and presets come from `useSleepTimer.js`. This
//! module owns normalization and the menu state decisions.
//! Preserved quirks: without a duration timer the slider sits at
//! the minimum and decrease still starts it, and the chapter
//! option stays visible while an end-of-chapter timer runs even
//! after the chapter end disappears.

pub const MIN_MINUTES: f64 = 5.0;
pub const MAX_MINUTES: f64 = 120.0;
pub const STEP_MINUTES: f64 = 5.0;
pub const PRESET_MINUTES: [f64; 8] = [5.0, 10.0, 15.0, 20.0, 30.0, 45.0, 60.0, 90.0];
/// Wheel input commits once it rests this long.
pub const WHEEL_COMMIT_MS: u64 = 500;

/// Timer mode as the menu sees it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Duration,
    EndOfVideo,
    EndOfChapter,
}

/// Keeps a duration within the slider range, snapped to its step.
/// JS `Math.round` rounds halves up, unlike Rust `round` away from
/// zero for negatives; durations here are non-negative in practice,
/// but the half-up form is kept exact.
pub fn normalize_minutes(minutes: f64) -> f64 {
    let stepped = ((minutes / STEP_MINUTES) + 0.5).floor() * STEP_MINUTES;
    stepped.clamp(MIN_MINUTES, MAX_MINUTES)
}

/// Wheel step direction: scrolling down shortens, up lengthens.
/// A zero delta lengthens, matching `deltaY > 0 ? -step : step`.
pub fn wheel_delta_minutes(delta_y: f64) -> f64 {
    if delta_y > 0.0 {
        -STEP_MINUTES
    } else {
        STEP_MINUTES
    }
}

/// Whether a wheel event is handled: ctrl/meta (zoom) pass through.
pub fn wheel_handled(ctrl: bool, meta: bool) -> bool {
    !ctrl && !meta
}

/// Where the slider shows the running timer, or its start without
/// a duration timer.
pub fn slider_minutes(mode: Option<Mode>, duration_minutes: Option<f64>) -> f64 {
    match (mode, duration_minutes) {
        (Some(Mode::Duration), Some(minutes)) => minutes,
        (Some(Mode::Duration), None) => MIN_MINUTES,
        _ => MIN_MINUTES,
    }
}

/// Whether applying the slider starts a duration, or merely
/// re-shows the running one (a drag ends with two events, and
/// clicking the thumb must not restart the timer).
pub fn apply_starts_duration(
    slider_value: f64,
    mode: Option<Mode>,
    duration_minutes: Option<f64>,
) -> bool {
    !(normalize_minutes(slider_value) == slider_minutes(mode, duration_minutes)
        && mode == Some(Mode::Duration))
}

/// Step-button disabled states: `(decrease, increase)`. Decrease
/// is only disabled at the minimum while a duration runs.
pub fn step_disabled(mode: Option<Mode>, minutes: f64) -> (bool, bool) {
    (
        mode == Some(Mode::Duration) && minutes <= MIN_MINUTES,
        minutes >= MAX_MINUTES,
    )
}

/// Preset value to highlight, `None` (JS `NaN`) without a duration.
pub fn chosen_preset(mode: Option<Mode>, duration_minutes: Option<f64>) -> Option<f64> {
    match mode {
        Some(Mode::Duration) => duration_minutes,
        _ => None,
    }
}

/// Whether the end-of-chapter option is available.
pub fn chapter_available(chapter_end_seconds: Option<f64>, mode: Option<Mode>) -> bool {
    chapter_end_seconds.is_some() || mode == Some(Mode::EndOfChapter)
}

/// Whether losing chapter availability needs a scroll clamp: it
/// was available and no longer is.
pub fn needs_scroll_clamp(was_available: bool, available: bool) -> bool {
    was_available && !available
}

/// Status i18n key for a mode; duration shows remaining time
/// instead, formatted by the caller.
pub fn status_key(mode: Option<Mode>) -> &'static str {
    match mode {
        Some(Mode::Duration) => "Video.Player.Sleep Timer.Remaining",
        Some(Mode::EndOfVideo) => "Video.Player.Sleep Timer.End of video",
        Some(Mode::EndOfChapter) => "Video.Player.Sleep Timer.End of current chapter",
        None => "Video.Player.Sleep Timer.Off",
    }
}

/// Which option button is selected, if any.
pub fn selected_option(mode: Option<Mode>) -> Option<Mode> {
    match mode {
        Some(Mode::EndOfVideo) => Some(Mode::EndOfVideo),
        Some(Mode::EndOfChapter) => Some(Mode::EndOfChapter),
        _ => None,
    }
}

/// Cancel option visibility and the overflow-entry highlight both
/// follow whether any timer runs.
pub fn timer_active(mode: Option<Mode>) -> bool {
    mode.is_some()
}

/// End-of-video option visibility from construction.
pub fn end_of_video_visible(can_end_current_video: bool) -> bool {
    can_end_current_video
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_snaps_and_clamps() {
        assert_eq!(normalize_minutes(5.0), 5.0);
        assert_eq!(normalize_minutes(7.4), 5.0);
        assert_eq!(normalize_minutes(7.5), 10.0);
        assert_eq!(normalize_minutes(0.0), MIN_MINUTES);
        assert_eq!(normalize_minutes(999.0), MAX_MINUTES);
        assert_eq!(PRESET_MINUTES.len(), 8);
    }

    #[test]
    fn wheel_rules() {
        assert_eq!(wheel_delta_minutes(100.0), -5.0);
        assert_eq!(wheel_delta_minutes(-100.0), 5.0);
        assert_eq!(wheel_delta_minutes(0.0), 5.0);
        assert!(wheel_handled(false, false));
        assert!(!wheel_handled(true, false));
        assert_eq!(WHEEL_COMMIT_MS, 500);
    }

    #[test]
    fn slider_position_and_apply() {
        assert_eq!(slider_minutes(Some(Mode::Duration), Some(30.0)), 30.0);
        assert_eq!(slider_minutes(None, None), MIN_MINUTES);
        assert_eq!(slider_minutes(Some(Mode::EndOfVideo), None), MIN_MINUTES);
        assert!(!apply_starts_duration(
            30.0,
            Some(Mode::Duration),
            Some(30.0)
        ));
        assert!(apply_starts_duration(
            35.0,
            Some(Mode::Duration),
            Some(30.0)
        ));
        assert!(apply_starts_duration(5.0, None, None));
    }

    #[test]
    fn step_and_preset_state() {
        assert_eq!(step_disabled(Some(Mode::Duration), 5.0), (true, false));
        assert_eq!(step_disabled(None, 5.0), (false, false));
        assert_eq!(step_disabled(Some(Mode::Duration), 120.0), (false, true));
        assert_eq!(chosen_preset(Some(Mode::Duration), Some(45.0)), Some(45.0));
        assert_eq!(chosen_preset(None, None), None);
    }

    #[test]
    fn chapter_and_status_state() {
        assert!(chapter_available(Some(60.0), None));
        assert!(chapter_available(None, Some(Mode::EndOfChapter)));
        assert!(!chapter_available(None, None));
        assert!(needs_scroll_clamp(true, false));
        assert!(!needs_scroll_clamp(false, false));
        assert_eq!(status_key(None), "Video.Player.Sleep Timer.Off");
        assert_eq!(
            status_key(Some(Mode::EndOfVideo)),
            "Video.Player.Sleep Timer.End of video"
        );
        assert_eq!(selected_option(Some(Mode::Duration)), None);
        assert_eq!(
            selected_option(Some(Mode::EndOfChapter)),
            Some(Mode::EndOfChapter)
        );
        assert!(timer_active(Some(Mode::Duration)));
        assert!(!timer_active(None));
        assert!(end_of_video_visible(true));
        assert!(!end_of_video_visible(false));
    }
}

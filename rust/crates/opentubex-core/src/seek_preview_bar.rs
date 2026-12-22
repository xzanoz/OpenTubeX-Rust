//! Seek preview bar decisions, ported from
//! `src/renderer/components/FtShakaVideoPlayer/player-components/SeekPreviewBar.js`.
//!
//! Caller boundary: the caller owns Shaka's seek bar, the filmstrip
//! element, DOM rects, pointer events, hint classes and animations.
//! It passes the measured facts (bar range and width, filmstrip
//! scale and bounds, pointer position) and applies the values
//! returned here: the thumb's effective time, when the filmstrip
//! shows, and the precise-seeking mapping while the pointer is
//! pulled up onto the filmstrip.

/// Pointer movement after pressing the bar that turns a tap into a drag (px).
pub const DRAG_THRESHOLD: f64 = 4.0;
/// How much finer than the seek bar the filmstrip must be to offer
/// precise seeking.
pub const PRECISE_MIN_ZOOM: f64 = 2.0;
/// Seek thumb width (px), from `SeekFilmstrip.js`.
pub const THUMB_SIZE: f64 = 12.0;

/// `setValue`: playback updates must not move the thumb away from the
/// gesture's target, so a preview or keyboard seek wins.
#[must_use]
pub fn effective_value(
    preview_time: Option<f64>,
    keyboard_seek_time: Option<f64>,
    time: f64,
) -> f64 {
    preview_time.or(keyboard_seek_time).unwrap_or(time)
}

/// `setRange`: an unchanged range is not set again, as it repaints
/// the bar and keeps a paused player drawing frames. The caller
/// compares against the bar's string attributes; numbers compare the
/// same way for the values Shaka sets.
#[must_use]
pub fn range_changed(current_min: f64, current_max: f64, min: f64, max: f64) -> bool {
    current_min != min || current_max != max
}

/// How far a drag moved, in bar pixels.
#[must_use]
pub fn drag_distance(value: f64, drag_start_value: f64, min: f64, max: f64, bar_width: f64) -> f64 {
    (value - drag_start_value).abs() / (max - min) * bar_width
}

/// A tap only seeks; dragging the thumb shows the filmstrip.
#[must_use]
pub fn shows_filmstrip(
    drag_start_value: Option<f64>,
    already_shown: bool,
    setting_enabled: bool,
    distance: f64,
) -> bool {
    drag_start_value.is_some() && !already_shown && setting_enabled && distance >= DRAG_THRESHOLD
}

/// Short storyboards with only a few frames leave the filmstrip no
/// finer than the bar.
#[must_use]
pub fn is_precise_finer(
    filmstrip_pixels_per_second: f64,
    bar_width: f64,
    min: f64,
    max: f64,
) -> bool {
    let bar_pixels_per_second = (bar_width - THUMB_SIZE) / (max - min);
    filmstrip_pixels_per_second >= bar_pixels_per_second * PRECISE_MIN_ZOOM
}

/// Precise seeking is offered while the filmstrip shows and is finer
/// than the bar; a drag that already turned precise stays precise
/// even if a resize makes the strip no finer.
#[must_use]
pub fn precise_available(filmstrip_shown: bool, precise_active: bool, finer: bool) -> bool {
    filmstrip_shown && (precise_active || finer)
}

/// The hint fills from the strip's bottom, where precise seeking
/// ends, to its middle, where it starts.
#[must_use]
pub fn hint_progress(pointer_y: Option<f64>, strip_bottom: f64, strip_height: f64) -> f64 {
    let progress = pointer_y.map_or(0.0, |y| (strip_bottom - y) / (strip_height / 2.0));
    progress.clamp(0.0, 1.0)
}

/// What a pointer move does to precise seeking.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PreciseAction {
    /// Keep Shaka's value from the pointer's x position.
    None,
    /// Start precise seeking at the previous move's time.
    Enter,
    /// Continue precise seeking at the strip's scale.
    Continue,
    /// Dragged back below the strip: return to Shaka's value.
    Exit,
}

/// Facts `applyPreciseSeek` decides from.
#[derive(Debug, Clone, Copy)]
pub struct PreciseInput {
    pub filmstrip_shown: bool,
    pub dragging: bool,
    pub has_pointer: bool,
    pub precise_active: bool,
    pub finer: bool,
    pub pointer_y: f64,
    pub strip_top: f64,
    pub strip_height: f64,
    pub strip_bottom: f64,
}

/// `applyPreciseSeek`'s decision. Starting higher than the strip's
/// middle leaves room to move without toggling back and forth;
/// leaving needs the pointer below the strip's bottom.
#[must_use]
pub fn precise_action(input: PreciseInput) -> PreciseAction {
    if !input.filmstrip_shown || !input.dragging || !input.has_pointer {
        return PreciseAction::None;
    }
    if input.precise_active {
        return if input.pointer_y >= input.strip_bottom {
            PreciseAction::Exit
        } else {
            PreciseAction::Continue
        };
    }
    if !input.finer || input.pointer_y > input.strip_top + input.strip_height / 2.0 {
        return PreciseAction::None;
    }
    PreciseAction::Enter
}

/// The precise time for a pointer x, clamped to the bar's range.
#[must_use]
pub fn precise_time(
    start_time: f64,
    start_x: f64,
    pointer_x: f64,
    seconds_per_pixel: f64,
    min: f64,
    max: f64,
) -> f64 {
    (start_time + (pointer_x - start_x) * seconds_per_pixel).clamp(min, max)
}

/// The thumb's center x for a time, in client coordinates.
#[must_use]
pub fn thumb_client_x(time: f64, min: f64, max: f64, bar_left: f64, bar_width: f64) -> f64 {
    let fraction = if max > min {
        (time - min) / (max - min)
    } else {
        0.0
    };
    bar_left + THUMB_SIZE / 2.0 + fraction * (bar_width - THUMB_SIZE)
}

/// The time the hover preview aims at: a millisecond late, so
/// converting back from pixels does not land just below a whole
/// second and round the label down.
#[must_use]
pub fn hover_time(time: f64) -> f64 {
    time + 0.001
}

/// Like YouTube's "Exit precise seeking", Escape returns to where
/// the drag started, only while the filmstrip shows and the bar
/// keeps focus (Shaka ends a drag when the bar loses focus).
#[must_use]
pub fn escape_cancels(key: &str, filmstrip_shown: bool, dragging: bool, bar_focused: bool) -> bool {
    key == "Escape" && filmstrip_shown && dragging && bar_focused
}

/// The value a drag ends with: the cancel time after Escape, else
/// the precise or Shaka value the caller computed.
#[must_use]
pub fn drag_end_value(cancelled: bool, cancel_time: f64, current_value: f64) -> f64 {
    if cancelled {
        cancel_time
    } else {
        current_value
    }
}

/// Rebuilding the controls mid-drag removes the listeners that would
/// end the drag, so release ends it when the bar is no longer in
/// the controls container.
#[must_use]
pub fn release_ends_drag(dragging: bool, bar_in_controls: bool) -> bool {
    dragging && !bar_in_controls
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thumb_value_priority() {
        assert!((effective_value(Some(5.0), Some(9.0), 1.0) - 5.0).abs() < f64::EPSILON);
        assert!((effective_value(None, Some(9.0), 1.0) - 9.0).abs() < f64::EPSILON);
        assert!((effective_value(None, None, 1.0) - 1.0).abs() < f64::EPSILON);
        assert!(!range_changed(0.0, 100.0, 0.0, 100.0));
        assert!(range_changed(0.0, 100.0, 0.0, 101.0));
    }

    #[test]
    fn filmstrip_drag_threshold() {
        // 10s of a 100s range over a 500px bar is 50px.
        assert!((drag_distance(60.0, 50.0, 0.0, 100.0, 500.0) - 50.0).abs() < f64::EPSILON);
        assert!(shows_filmstrip(Some(50.0), false, true, 4.0));
        assert!(!shows_filmstrip(Some(50.0), false, true, 3.9));
        assert!(!shows_filmstrip(None, false, true, 50.0));
        assert!(!shows_filmstrip(Some(50.0), false, false, 50.0));
    }

    #[test]
    fn precise_seeking() {
        // Bar: (512 - 12) / 100 = 5 px/s, so the strip needs 10 px/s.
        assert!(is_precise_finer(10.0, 512.0, 0.0, 100.0));
        assert!(!is_precise_finer(9.9, 512.0, 0.0, 100.0));
        assert!(precise_available(true, true, false));
        assert!(!precise_available(false, true, true));

        let input = PreciseInput {
            filmstrip_shown: true,
            dragging: true,
            has_pointer: true,
            precise_active: false,
            finer: true,
            pointer_y: 40.0,
            strip_top: 0.0,
            strip_height: 100.0,
            strip_bottom: 100.0,
        };
        assert_eq!(precise_action(input), PreciseAction::Enter);
        // Below the middle does not enter.
        assert_eq!(
            precise_action(PreciseInput {
                pointer_y: 51.0,
                ..input
            }),
            PreciseAction::None
        );
        // Active precise seeking continues until below the bottom.
        assert_eq!(
            precise_action(PreciseInput {
                precise_active: true,
                pointer_y: 99.0,
                ..input
            }),
            PreciseAction::Continue
        );
        assert_eq!(
            precise_action(PreciseInput {
                precise_active: true,
                pointer_y: 100.0,
                ..input
            }),
            PreciseAction::Exit
        );

        assert!((precise_time(50.0, 100.0, 120.0, 0.1, 0.0, 100.0) - 52.0).abs() < 1e-9);
        assert!((precise_time(50.0, 100.0, 10000.0, 0.1, 0.0, 100.0) - 100.0).abs() < f64::EPSILON);
        assert!((hint_progress(Some(75.0), 100.0, 100.0) - 0.5).abs() < f64::EPSILON);
        assert!((hint_progress(None, 100.0, 100.0)).abs() < f64::EPSILON);
        assert!((hint_progress(Some(-50.0), 100.0, 100.0) - 1.0).abs() < f64::EPSILON);
    }

    #[test]
    fn thumb_position_and_cancel() {
        assert!((thumb_client_x(50.0, 0.0, 100.0, 10.0, 512.0) - 266.0).abs() < f64::EPSILON);
        assert!((thumb_client_x(50.0, 100.0, 100.0, 10.0, 512.0) - 16.0).abs() < f64::EPSILON);
        assert!(escape_cancels("Escape", true, true, true));
        assert!(!escape_cancels("Escape", false, true, true));
        assert!((drag_end_value(true, 7.0, 50.0) - 7.0).abs() < f64::EPSILON);
        assert!(release_ends_drag(true, false));
        assert!(!release_ends_drag(true, true));
    }
}

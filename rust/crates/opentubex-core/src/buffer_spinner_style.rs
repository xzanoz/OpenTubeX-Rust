//! The stylesheet geometry and animation timing of
//! `bufferSpinner.css`
//! (`src/renderer/components/FtShakaVideoPlayer/opentubex/bufferSpinner.css`),
//! the Material-style buffering arc built on shaka's spinner
//! markup: the delayed fade-in, the spinning and dashing circle,
//! its track, and the play button it replaces.
//!
//! Caller boundary: shaka's DOM and buffering state, the
//! `bufferingSpinnerShown` / `autoplayPending` classes, the
//! `data-app-hidden` root attribute, and the animation easing
//! curves stay with the caller, which supplies elapsed times and
//! keyframe progress. There is no JavaScript unit test for this
//! stylesheet, so the tests below follow its rules. Preserved
//! quirks: the fade-in waits 400ms so short seeks never flash a
//! spinner, shaka's fixed half-arc path is hidden and the circle
//! under it animated instead for round stroke caps, and the dash
//! keyframes use a rounded circumference of 100.5 units rather
//! than 2 * pi * 16.

/// Fade-in: `ft-buffer-spinner-appear 150ms ease-out 400ms both`.
pub const APPEAR_DELAY_MS: f64 = 400.0;
pub const APPEAR_DURATION_MS: f64 = 150.0;
/// The appear keyframes start at this scale and zero opacity.
pub const APPEAR_FROM_SCALE: f64 = 0.85;

/// Spinner box size, square. It maps shaka's 38-unit viewBox to
/// exactly 1.5px per unit so the track lines up.
pub const SPINNER_PX: f64 = 57.0;
pub const VIEW_BOX_UNITS: f64 = 38.0;
/// Track ring: inset from the box edge, border width, and white
/// alpha percent (`rgb(255 255 255 / 20%)`).
pub const TRACK_INSET_PX: f64 = 1.5;
pub const TRACK_BORDER_PX: f64 = 6.0;
pub const TRACK_ALPHA_PERCENT: f64 = 20.0;
/// Drop shadows keeping the arc legible over bright frames:
/// `drop-shadow(0 1px 2px rgb(0 0 0 / 65%))` and
/// `drop-shadow(0 0 6px rgb(0 0 0 / 45%))`, as
/// (offset-x, offset-y, blur, black alpha percent).
pub const DROP_SHADOWS: [(f64, f64, f64, f64); 2] = [(0.0, 1.0, 2.0, 65.0), (0.0, 0.0, 6.0, 45.0)];

/// Rotation: `ft-buffer-spinner-spin 1.8s linear infinite`.
pub const SPIN_DURATION_MS: f64 = 1800.0;
/// Dash morph: `ft-buffer-spinner-dash 1.4s ease-in-out infinite`.
pub const DASH_DURATION_MS: f64 = 1400.0;
/// The circle's radius in viewBox units (shaka's `r`) and the
/// rounded circumference the keyframes are written against.
pub const CIRCLE_RADIUS_UNITS: f64 = 16.0;
pub const CIRCUMFERENCE_UNITS: f64 = 100.5;
/// Circle stroke width in viewBox units, round line caps, full
/// stroke opacity.
pub const STROKE_WIDTH_UNITS: f64 = 4.0;

/// Play button fade when the spinner takes its place:
/// `transition: opacity 150ms ease-out, visibility 0s 150ms`.
pub const PLAY_BUTTON_FADE_MS: f64 = 150.0;

/// CSS pixels per viewBox unit at the spinner's fixed size.
pub fn px_per_unit() -> f64 {
    SPINNER_PX / VIEW_BOX_UNITS
}

/// The arc's stroke width in CSS pixels: 4 units at 1.5px each,
/// matching the 6px track border.
pub fn stroke_width_px() -> f64 {
    STROKE_WIDTH_UNITS * px_per_unit()
}

/// Appear progress at an elapsed time since the spinner mounted,
/// before the caller's ease-out: nothing during the 400ms delay,
/// then linear over 150ms, held at both ends (`both` fill).
pub fn appear_progress(elapsed_ms: f64) -> f64 {
    ((elapsed_ms - APPEAR_DELAY_MS) / APPEAR_DURATION_MS).clamp(0.0, 1.0)
}

/// The appear keyframes at a progress: opacity and scale from
/// (0, 0.85) to (1, 1).
pub fn appear_opacity(progress: f64) -> f64 {
    progress
}

pub fn appear_scale(progress: f64) -> f64 {
    APPEAR_FROM_SCALE + (1.0 - APPEAR_FROM_SCALE) * progress
}

/// Spin rotation in degrees at a linear progress through one
/// 1.8s turn: the keyframes only declare `to { rotate(360deg) }`.
pub fn spin_degrees(progress: f64) -> f64 {
    360.0 * progress
}

/// The dash keyframes at a progress through one 1.4s cycle,
/// linearly interpolated between the 0%, 50%, and 100% stops
/// (the caller applies ease-in-out to the progress): the visible
/// dash length and the dash offset, both in viewBox units against
/// the 100.5-unit circumference.
pub fn dash(progress: f64) -> (f64, f64) {
    // (visible, offset) at 0%, 50%, 100%.
    const STOPS: [(f64, f64); 3] = [(1.0, 0.0), (75.0, -20.0), (1.0, -99.5)];
    let scaled = progress.clamp(0.0, 1.0) * 2.0;
    let segment = if scaled < 1.0 { 0 } else { 1 };
    let t = scaled - segment as f64;
    let (from_visible, from_offset) = STOPS[segment];
    let (to_visible, to_offset) = STOPS[segment + 1];
    (
        from_visible + (to_visible - from_visible) * t,
        from_offset + (to_offset - from_offset) * t,
    )
}

/// Whether the center play button is hidden because the spinner
/// takes its place: while the buffering spinner is shown or
/// autoplay is pending, so a loading player never looks paused
/// and ready.
pub fn play_button_hidden(buffering_spinner_shown: bool, autoplay_pending: bool) -> bool {
    buffering_spinner_shown || autoplay_pending
}

/// Whether the spinner container is forced displayed
/// (`display: flex !important`) despite shaka hiding it: shaka
/// stops buffering once its tiny rebuffering goal is met, but
/// autoplay waits for more data, so the spinner stays until
/// playback starts and its fade-in never restarts in between.
pub fn spinner_forced_display(
    autoplay_pending: bool,
    shaka_controls: bool,
    shaka_hidden: bool,
) -> bool {
    autoplay_pending && shaka_controls && shaka_hidden
}

/// Whether the spin and dash animations pause: while the app is
/// hidden (`:root[data-app-hidden]`).
pub fn animations_paused(app_hidden: bool) -> bool {
    app_hidden
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn view_box_maps_to_one_and_a_half_px_per_unit() {
        assert_eq!(px_per_unit(), 1.5);
        assert_eq!(stroke_width_px(), TRACK_BORDER_PX);
    }

    #[test]
    fn appear_waits_out_the_delay_then_fades_in() {
        assert_eq!(appear_progress(0.0), 0.0);
        assert_eq!(appear_progress(400.0), 0.0);
        assert_eq!(appear_progress(475.0), 0.5);
        assert_eq!(appear_progress(550.0), 1.0);
        assert_eq!(appear_progress(5000.0), 1.0);
        assert_eq!(appear_opacity(0.0), 0.0);
        assert_eq!(appear_scale(0.0), 0.85);
        assert_eq!(appear_scale(1.0), 1.0);
    }

    #[test]
    fn spin_is_one_full_turn() {
        assert_eq!(spin_degrees(0.0), 0.0);
        assert_eq!(spin_degrees(0.25), 90.0);
        assert_eq!(spin_degrees(1.0), 360.0);
    }

    #[test]
    fn dash_grows_then_shrinks_around_the_circle() {
        assert_eq!(dash(0.0), (1.0, 0.0));
        assert_eq!(dash(0.25), (38.0, -10.0));
        assert_eq!(dash(0.5), (75.0, -20.0));
        assert_eq!(dash(0.75), (38.0, -59.75));
        assert_eq!(dash(1.0), (1.0, -99.5));
    }

    #[test]
    fn play_button_yields_to_the_spinner() {
        assert!(!play_button_hidden(false, false));
        assert!(play_button_hidden(true, false));
        assert!(play_button_hidden(false, true));
    }

    #[test]
    fn autoplay_keeps_the_spinner_shown() {
        assert!(spinner_forced_display(true, true, true));
        assert!(!spinner_forced_display(false, true, true));
        assert!(!spinner_forced_display(true, false, true));
        assert!(!spinner_forced_display(true, true, false));
        assert!(animations_paused(true));
        assert!(!animations_paused(false));
    }
}

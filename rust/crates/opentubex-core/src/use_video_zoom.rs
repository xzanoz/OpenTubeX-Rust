//! Pure rules from `src/renderer/components/FtShakaVideoPlayer/opentubex/useVideoZoom.js`.
//! Caller owns Vue reactivity, the store, DOM geometry, pointer gestures,
//! and applying transforms; this module only computes zoom/pan values.
//! The default zoom and zoom levels live in the caller's zoom helper.

/// Zoom applies only with the setting on, a video format, the regular
/// player (not shorts), and outside VR mode.
pub fn video_zoom_possible(
    enable_video_zoom: bool,
    format: &str,
    shorts_player: bool,
    vr_mode: bool,
) -> bool {
    enable_video_zoom && format != "audio" && !shorts_player && !vr_mode
}

/// Effective zoom: default when zoom is impossible, else the gesture zoom
/// while pinching, else the selected zoom.
pub fn effective_zoom(
    possible: bool,
    default_zoom: f64,
    gesture_zoom: Option<f64>,
    selected_zoom: f64,
) -> f64 {
    if !possible {
        default_zoom
    } else {
        gesture_zoom.unwrap_or(selected_zoom)
    }
}

pub fn is_pannable(zoom: f64, default_zoom: f64) -> bool {
    zoom != default_zoom
}

pub fn quarter_turned(rotation_deg: f64) -> bool {
    rotation_deg % 180.0 != 0.0
}

/// Same turn normalized to (-180, 180], so half turns go clockwise.
pub fn shortest_turn(angle: f64) -> f64 {
    let clockwise = ((angle % 360.0) + 360.0) % 360.0;
    if clockwise > 180.0 {
        clockwise - 360.0
    } else {
        clockwise
    }
}

/// Translation limit in percent: the offset reaching the crop edge shrinks
/// as zoom grows, because the scale magnifies the translation.
pub fn translate_limit_percent(zoom: f64) -> f64 {
    50.0 * (zoom - 1.0) / zoom
}

/// No transform needed at zero rotation, unit fit, and default zoom.
pub fn transform_needed(rendered_rotation: f64, rotation_fit: f64, pannable: bool) -> bool {
    rendered_rotation != 0.0 || rotation_fit != 1.0 || pannable
}

/// Pan limits in pixels from the layout size; a quarter turn swaps the
/// sides of the layout box on screen.
pub fn pan_limits(
    offset_width: f64,
    offset_height: f64,
    rotation_fit: f64,
    quarter_turned: bool,
    zoom: f64,
) -> (f64, f64) {
    let (width, height) = if quarter_turned {
        (offset_height, offset_width)
    } else {
        (offset_width, offset_height)
    };
    (
        width * rotation_fit * (zoom - 1.0) / 2.0,
        height * rotation_fit * (zoom - 1.0) / 2.0,
    )
}

/// Zoom offset is a fraction of hidden overflow, clamped to -1..=1.
pub fn clamp_zoom_offset(value: f64) -> f64 {
    value.clamp(-1.0, 1.0)
}

/// Pinch finger distance never drops below one pixel.
pub fn pinch_distance(x1: f64, y1: f64, x2: f64, y2: f64) -> f64 {
    (x2 - x1).hypot(y2 - y1).max(1.0)
}

/// Whether a pinch move crossed the two-finger tap slop.
pub fn pinch_moved_beyond_slop(dx: f64, dy: f64, slop: f64) -> bool {
    dx.hypot(dy) > slop
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zoom_possibility_gate() {
        assert!(video_zoom_possible(true, "video", false, false));
        assert!(!video_zoom_possible(false, "video", false, false));
        assert!(!video_zoom_possible(true, "audio", false, false));
        assert!(!video_zoom_possible(true, "video", true, false));
        assert!(!video_zoom_possible(true, "video", false, true));
    }

    #[test]
    fn effective_zoom_precedence() {
        assert_eq!(effective_zoom(false, 1.0, Some(2.0), 1.5), 1.0);
        assert_eq!(effective_zoom(true, 1.0, Some(2.0), 1.5), 2.0);
        assert_eq!(effective_zoom(true, 1.0, None, 1.5), 1.5);
        assert!(is_pannable(1.5, 1.0));
        assert!(!is_pannable(1.0, 1.0));
    }

    #[test]
    fn shortest_turn_normalizes() {
        assert_eq!(shortest_turn(0.0), 0.0);
        assert_eq!(shortest_turn(180.0), 180.0);
        assert_eq!(shortest_turn(270.0), -90.0);
        assert_eq!(shortest_turn(-90.0), -90.0);
        assert_eq!(shortest_turn(450.0), 90.0);
        assert!(quarter_turned(90.0));
        assert!(!quarter_turned(180.0));
    }

    #[test]
    fn transform_and_limits() {
        assert!(!transform_needed(0.0, 1.0, false));
        assert!(transform_needed(0.0, 1.0, true));
        assert_eq!(translate_limit_percent(2.0), 25.0);
        assert_eq!(pan_limits(800.0, 450.0, 1.0, false, 2.0), (400.0, 225.0));
        assert_eq!(pan_limits(800.0, 450.0, 1.0, true, 2.0), (225.0, 400.0));
    }

    #[test]
    fn clamps_and_pinch_distance() {
        assert_eq!(clamp_zoom_offset(2.0), 1.0);
        assert_eq!(clamp_zoom_offset(-2.0), -1.0);
        assert_eq!(clamp_zoom_offset(0.5), 0.5);
        assert_eq!(pinch_distance(0.0, 0.0, 3.0, 4.0), 5.0);
        assert_eq!(pinch_distance(1.0, 1.0, 1.0, 1.0), 1.0);
        assert!(pinch_moved_beyond_slop(10.0, 0.0, 5.0));
        assert!(!pinch_moved_beyond_slop(3.0, 4.0, 5.0));
    }
}

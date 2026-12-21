//! Port of `src/renderer/helpers/player/videoZoom.js`.
//! The unit tests below mirror `tests/unit/video-zoom.test.mjs`.
//!
//! The original takes `unknown` zoom values (`Number(zoom)`); here callers
//! pass an `f64`, using `NaN` for unusable values, which sanitize the same.

pub const VIDEO_ZOOM_LEVELS: [f64; 7] = [1.0, 1.25, 1.5, 1.75, 2.0, 2.5, 3.0];
pub const DEFAULT_VIDEO_ZOOM: f64 = VIDEO_ZOOM_LEVELS[0];
/// The step of the zoom slider, between the levels.
pub const VIDEO_ZOOM_STEP: f64 = 0.05;
pub const MAX_VIDEO_GESTURE_ZOOM: f64 = 8.0;

/// Keeps continuous gesture values within the supported visual crop range.
pub fn sanitize_video_zoom(zoom: f64) -> f64 {
    if !zoom.is_finite() {
        return DEFAULT_VIDEO_ZOOM;
    }
    zoom.clamp(DEFAULT_VIDEO_ZOOM, MAX_VIDEO_GESTURE_ZOOM)
}

/// The neighbouring level in `direction` (`1` in, `-1` out), or the current
/// one at either end. A zero direction keeps the value; anything else that
/// reaches neither branch (e.g. `NaN`) falls back to the default, as in JS.
pub fn step_video_zoom(zoom: f64, direction: f64) -> f64 {
    let value = sanitize_video_zoom(zoom);
    if direction > 0.0 {
        if value >= VIDEO_ZOOM_LEVELS[VIDEO_ZOOM_LEVELS.len() - 1] {
            return value;
        }
        return VIDEO_ZOOM_LEVELS
            .into_iter()
            .find(|level| *level > value)
            .unwrap_or(VIDEO_ZOOM_LEVELS[VIDEO_ZOOM_LEVELS.len() - 1]);
    }
    if direction < 0.0 {
        for level in VIDEO_ZOOM_LEVELS.into_iter().rev() {
            if level < value {
                return level;
            }
        }
    }
    if direction == 0.0 {
        value
    } else {
        DEFAULT_VIDEO_ZOOM
    }
}

pub fn format_video_zoom(zoom: f64) -> String {
    format!("{}%", (sanitize_video_zoom(zoom) * 100.0).round() as i64)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Size {
    pub width: f64,
    pub height: f64,
}

/// The scale at which a contained video fills its visible player area.
pub fn get_video_fill_zoom(player: Size, element: Size, video: Size) -> Option<f64> {
    if [
        player.width,
        player.height,
        element.width,
        element.height,
        video.width,
        video.height,
    ]
    .iter()
    .any(|value| !value.is_finite() || *value <= 0.0)
    {
        return None;
    }
    let fit = (element.width / video.width).min(element.height / video.height);
    let fill_zoom = (player.width / (video.width * fit)).max(player.height / (video.height * fit));
    (fill_zoom > DEFAULT_VIDEO_ZOOM && fill_zoom <= MAX_VIDEO_GESTURE_ZOOM).then_some(fill_zoom)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FillZoomProximity {
    pub proximity: f64,
    pub snap: bool,
}

/// Edge feedback starts before the narrower band that snaps on release.
pub fn get_video_fill_zoom_proximity(zoom: f64, fill_zoom: Option<f64>) -> FillZoomProximity {
    let Some(fill_zoom) = fill_zoom else {
        return FillZoomProximity {
            proximity: 0.0,
            snap: false,
        };
    };
    let distance = (zoom - fill_zoom).abs();
    FillZoomProximity {
        proximity: (1.0 - distance / 0.1).max(0.0),
        snap: distance <= 0.08,
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PinchResult {
    pub zoom: f64,
    pub offset: Point,
}

/// Resolves a two-finger zoom while keeping the content beneath the gesture's
/// focal point stationary. Focal coordinates are relative to the video center.
/// `maximum_zoom` defaults to the last preset level in JS; pass it explicitly.
pub fn resolve_video_zoom_pinch(
    start_zoom: f64,
    start_offset: Point,
    start_focal: Point,
    focal: Point,
    scale: f64,
    size: Size,
    maximum_zoom: f64,
) -> PinchResult {
    let minimum_zoom = VIDEO_ZOOM_LEVELS[0];
    let zoom = maximum_zoom
        .max(start_zoom)
        .min((start_zoom * scale).max(minimum_zoom));

    let resolve_axis = |dimension: f64, start_offset: f64, start_focal: f64, focal: f64| {
        let start_maximum_translation = dimension * (start_zoom - 1.0) / 2.0;
        let start_translation = start_offset * start_maximum_translation;
        let content_coordinate = (start_focal - start_translation) / start_zoom;
        let translation = focal - zoom * content_coordinate;
        let maximum_translation = dimension * (zoom - 1.0) / 2.0;
        if maximum_translation <= 0.0 {
            return 0.0;
        }
        (translation / maximum_translation).clamp(-1.0, 1.0)
    };

    PinchResult {
        zoom,
        offset: Point {
            x: resolve_axis(size.width, start_offset.x, start_focal.x, focal.x),
            y: resolve_axis(size.height, start_offset.y, start_focal.y, focal.y),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn size(width: f64, height: f64) -> Size {
        Size { width, height }
    }

    #[test]
    fn unusable_values_fall_back_to_no_zoom() {
        // undefined / 'nonsense' become NaN through Number(); null becomes 0.
        for value in [f64::NAN, 0.0, f64::INFINITY, f64::NEG_INFINITY] {
            assert_eq!(sanitize_video_zoom(value), DEFAULT_VIDEO_ZOOM);
        }
        assert_eq!(sanitize_video_zoom(99.0), MAX_VIDEO_GESTURE_ZOOM);
        assert_eq!(sanitize_video_zoom(1.5), 1.5);
    }

    #[test]
    fn fill_zoom_covers_the_player_for_wide_and_tall_videos() {
        assert_eq!(
            get_video_fill_zoom(size(400.0, 200.0), size(400.0, 200.0), size(1920.0, 1080.0)),
            Some(1.125)
        );
        assert_eq!(
            get_video_fill_zoom(size(400.0, 200.0), size(400.0, 200.0), size(1000.0, 1000.0)),
            Some(2.0)
        );
        assert_eq!(
            get_video_fill_zoom(size(400.0, 200.0), size(400.0, 200.0), size(400.0, 200.0)),
            None
        );
        assert_eq!(
            get_video_fill_zoom(size(400.0, 200.0), size(400.0, 200.0), size(0.0, 0.0)),
            None
        );
        assert_eq!(
            get_video_fill_zoom(size(400.0, 200.0), size(400.0, 200.0), size(9.0, 16.0)),
            Some(32.0 / 9.0)
        );
    }

    #[test]
    fn pinch_zoom_keeps_the_gesture_focal_point_over_the_same_video_content() {
        let result = resolve_video_zoom_pinch(
            1.0,
            Point { x: 0.0, y: 0.0 },
            Point { x: -100.0, y: 0.0 },
            Point { x: -100.0, y: 0.0 },
            2.0,
            size(400.0, 200.0),
            VIDEO_ZOOM_LEVELS[VIDEO_ZOOM_LEVELS.len() - 1],
        );
        assert_eq!(
            result,
            PinchResult {
                zoom: 2.0,
                offset: Point { x: 0.5, y: 0.0 }
            }
        );
    }

    #[test]
    fn pinch_zoom_clamps_zoom_and_panning_to_the_supported_crop() {
        let result = resolve_video_zoom_pinch(
            2.0,
            Point { x: 1.0, y: -1.0 },
            Point { x: 0.0, y: 0.0 },
            Point {
                x: 500.0,
                y: -500.0,
            },
            10.0,
            size(400.0, 200.0),
            VIDEO_ZOOM_LEVELS[VIDEO_ZOOM_LEVELS.len() - 1],
        );
        assert_eq!(
            result,
            PinchResult {
                zoom: 3.0,
                offset: Point { x: 1.0, y: -1.0 }
            }
        );
    }

    #[test]
    fn stepping_and_formatting_follow_the_preset_levels() {
        assert_eq!(step_video_zoom(1.0, 1.0), 1.25);
        assert_eq!(step_video_zoom(1.3, -1.0), 1.25);
        assert_eq!(step_video_zoom(3.0, 1.0), 3.0);
        assert_eq!(step_video_zoom(5.0, -1.0), 3.0);
        assert_eq!(step_video_zoom(1.5, 0.0), 1.5);
        assert_eq!(format_video_zoom(1.256), "126%");
        assert_eq!(
            get_video_fill_zoom_proximity(1.1, None),
            FillZoomProximity {
                proximity: 0.0,
                snap: false
            }
        );
        assert!(get_video_fill_zoom_proximity(1.05, Some(1.1)).snap);
    }
}

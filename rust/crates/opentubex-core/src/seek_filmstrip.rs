//! Seek filmstrip geometry, ported from
//! `src/renderer/components/FtShakaVideoPlayer/player-components/SeekFilmstrip.js`.
//!
//! Caller boundary: DOM elements, Shaka seek bar and thumbnail
//! fetching, image tracks, generation/async handling, and style
//! writes stay with the caller. This module owns the pure sizing,
//! marker, frame-layout, walk-step, and thumbnail-acceptance rules.
//! Preserved quirks: the preview time stays 0.001s inside the last
//! frame, a missing frame size falls back to 16:9, and walking
//! backwards aims for the previous tile's middle.

/// Shaka's thumb size, which positions its own preview.
pub const THUMB_SIZE: f64 = 12.0;
pub const MIN_FRAME_WIDTH: f64 = 96.0;
pub const FRAMES_PER_BAR: f64 = 7.0;
pub const MAX_PLAYER_HEIGHT_FRACTION: f64 = 0.25;

/// Time actually looked up: clamped to `[min, floor(max) - 0.001]`.
pub fn lookup_time(time: f64, min: f64, max: f64) -> f64 {
    min.max((max.floor() - 0.001).min(time))
}

/// Frame aspect ratio, 16:9 when either dimension is missing/zero.
pub fn aspect_ratio(width: f64, height: f64) -> f64 {
    if width != 0.0 && height != 0.0 {
        width / height
    } else {
        16.0 / 9.0
    }
}

/// Strip height: a seventh of the bar (at least the minimum frame
/// width) over the aspect ratio, capped at a quarter of the player.
pub fn strip_height(bar_width: f64, aspect: f64, player_height: f64) -> f64 {
    ((bar_width / FRAMES_PER_BAR).max(MIN_FRAME_WIDTH) / aspect)
        .min(player_height * MAX_PLAYER_HEIGHT_FRACTION)
}

/// Default marker x for a time, inset by half the thumb at both ends.
pub fn marker_x(time: f64, min: f64, max: f64, bar_width: f64) -> f64 {
    let fraction = if max > min {
        (time - min) / (max - min)
    } else {
        0.0
    };
    THUMB_SIZE / 2.0 + fraction * (bar_width - THUMB_SIZE)
}

/// Frames to collect in each direction from the current one.
pub fn walk_count(bar_width: f64, frame_width: f64) -> i64 {
    (bar_width / frame_width).ceil() as i64 + 1
}

/// Pixels per second, set by the longest thumbnail duration.
pub fn pixels_per_second(frame_width: f64, durations: &[f64]) -> f64 {
    let longest = durations.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    frame_width / longest
}

/// One laid-out frame: `(left, width)`, kept only when it overlaps
/// the bar (`left + width > 0 && left < bar_width`).
pub fn frame_layout(
    start_time: f64,
    duration: f64,
    time: f64,
    marker: f64,
    pps: f64,
    bar_width: f64,
) -> Option<(f64, f64)> {
    let left = marker + (start_time - time) * pps;
    let width = duration * pps;
    (left + width > 0.0 && left < bar_width).then_some((left, width))
}

/// Next time to probe when walking: just past the end forwards,
/// the previous tile's middle backwards.
pub fn walk_probe_time(start_time: f64, duration: f64, forward: bool) -> f64 {
    if forward {
        start_time + duration + 0.001
    } else {
        start_time - duration / 2.0
    }
}

/// Whether a walk probe stays inside the bar range.
pub fn walk_in_range(probe: f64, min: f64, max: f64) -> bool {
    probe >= min && probe <= max
}

/// Cache key for a looked-up time, rounded to milliseconds.
pub fn frame_cache_key(time: f64) -> i64 {
    (time * 1000.0).round() as i64
}

/// A thumbnail is usable only with a positive finite duration.
pub fn is_usable_frame(duration: Option<f64>) -> bool {
    duration.is_some_and(|d| d > 0.0 && d.is_finite())
}

/// A fetched thumbnail is shown unless it is embedded (`mjpg`) or
/// an offline URI, which Shaka's single preview covers instead.
pub fn thumbnail_accepted(uri: Option<&str>, codecs: Option<&str>) -> bool {
    match uri {
        Some(uri) => codecs != Some("mjpg") && !uri.starts_with("offline:"),
        None => false,
    }
}

/// Sprite-sheet URL: the part before the `#xywh=` fragment.
pub fn sprite_url(uri: &str) -> &str {
    uri.split("#xywh=").next().unwrap_or(uri)
}

/// Scale that maps a sprite tile onto its frame element.
pub fn sprite_scale(frame: f64, tile: f64) -> f64 {
    frame / tile
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lookup_time_stays_inside_last_frame() {
        assert_eq!(lookup_time(50.0, 0.0, 100.0), 50.0);
        assert_eq!(lookup_time(100.0, 0.0, 100.0), 99.999);
        assert_eq!(lookup_time(-5.0, 0.0, 100.0), 0.0);
    }

    #[test]
    fn sizing_falls_back_and_caps() {
        assert_eq!(aspect_ratio(320.0, 180.0), 16.0 / 9.0);
        assert_eq!(aspect_ratio(0.0, 180.0), 16.0 / 9.0);
        assert_eq!(strip_height(700.0, 2.0, 400.0), 50.0);
        assert_eq!(strip_height(70.0, 2.0, 400.0), 48.0);
        assert_eq!(strip_height(7000.0, 2.0, 400.0), 100.0);
    }

    #[test]
    fn marker_and_walk_math() {
        assert_eq!(marker_x(0.0, 0.0, 100.0, 212.0), 6.0);
        assert_eq!(marker_x(100.0, 0.0, 100.0, 212.0), 206.0);
        assert_eq!(marker_x(5.0, 5.0, 5.0, 212.0), 6.0);
        assert_eq!(walk_count(700.0, 100.0), 8);
        assert_eq!(walk_probe_time(10.0, 4.0, true), 14.001);
        assert_eq!(walk_probe_time(10.0, 4.0, false), 8.0);
        assert!(walk_in_range(0.0, 0.0, 10.0));
        assert!(!walk_in_range(10.5, 0.0, 10.0));
        assert_eq!(frame_cache_key(1.2346), 1235);
    }

    #[test]
    fn layout_filters_off_bar_frames() {
        assert_eq!(pixels_per_second(100.0, &[2.0, 5.0]), 20.0);
        assert_eq!(
            frame_layout(10.0, 5.0, 10.0, 100.0, 20.0, 700.0),
            Some((100.0, 100.0))
        );
        assert_eq!(frame_layout(0.0, 5.0, 10.0, 100.0, 20.0, 700.0), None);
        assert_eq!(frame_layout(50.0, 5.0, 10.0, 100.0, 20.0, 700.0), None);
    }

    #[test]
    fn thumbnail_acceptance() {
        assert!(is_usable_frame(Some(5.0)));
        assert!(!is_usable_frame(Some(0.0)));
        assert!(!is_usable_frame(Some(f64::INFINITY)));
        assert!(!is_usable_frame(None));
        assert!(thumbnail_accepted(Some("https://x/s.jpg"), Some("avc1")));
        assert!(!thumbnail_accepted(Some("https://x/s.jpg"), Some("mjpg")));
        assert!(!thumbnail_accepted(Some("offline:1"), None));
        assert!(!thumbnail_accepted(None, None));
        assert_eq!(
            sprite_url("https://x/s.jpg#xywh=0,0,1,1"),
            "https://x/s.jpg"
        );
        assert_eq!(sprite_scale(100.0, 320.0), 0.3125);
    }
}

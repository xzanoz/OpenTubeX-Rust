//! Port of `src/renderer/helpers/player/videoPopularity.js`. The youtubei.js
//! entity shapes become plain marker structs; the filtering, clamping,
//! sorting, path drawing, and most-replayed check are unchanged.

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PopularityMarker {
    pub start_seconds: f64,
    pub end_seconds: f64,
    pub intensity: f64,
}

/// One heat marker as youtubei.js exposes it (`heat_markers` entries).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RawPopularityMarker {
    pub time_range_start_millis: f64,
    pub marker_duration_millis: f64,
    pub heat_marker_intensity_score_normalized: f64,
}

/// One heat marker from a raw player overlay, before youtubei.js parsing.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct OverlayHeatMarker {
    pub start_millis: Option<f64>,
    pub duration_millis: Option<f64>,
    pub intensity_score_normalized: Option<f64>,
    pub time_range_start_millis: Option<f64>,
    pub marker_duration_millis: Option<f64>,
    pub heat_marker_intensity_score_normalized: Option<f64>,
}

/// youtubei.js expects entity field names even inside older player overlays.
/// Normalize the overlay markers before parsing so optional samples survive.
pub fn normalize_video_popularity_markers(markers: &mut [OverlayHeatMarker]) {
    for marker in markers {
        marker.start_millis = marker.start_millis.or(marker.time_range_start_millis);
        marker.duration_millis = marker.duration_millis.or(marker.marker_duration_millis);
        marker.intensity_score_normalized = marker
            .intensity_score_normalized
            .or(marker.heat_marker_intensity_score_normalized);
    }
}

/// Keep optional popularity metadata independent of playback: invalid samples
/// are discarded, intensities clamped, markers sorted by start.
pub fn get_video_popularity(markers: &[RawPopularityMarker]) -> Vec<PopularityMarker> {
    let mut popularity: Vec<PopularityMarker> = markers
        .iter()
        .filter_map(|marker| {
            let start_seconds = marker.time_range_start_millis / 1000.0;
            let end_seconds = start_seconds + marker.marker_duration_millis / 1000.0;
            let intensity = marker.heat_marker_intensity_score_normalized;
            if !start_seconds.is_finite()
                || start_seconds < 0.0
                || !end_seconds.is_finite()
                || end_seconds <= start_seconds
                || !intensity.is_finite()
            {
                return None;
            }
            Some(PopularityMarker {
                start_seconds,
                end_seconds,
                intensity: intensity.clamp(0.0, 1.0),
            })
        })
        .collect();
    popularity.sort_by(|a, b| a.start_seconds.total_cmp(&b.start_seconds));
    popularity
}

/// Draw a smooth area in a fixed SVG coordinate system. Quadratic curves stay
/// within the samples' heights instead of overshooting sharp replay peaks.
pub fn create_popularity_path(markers: &[PopularityMarker], start: f64, end: f64) -> String {
    let duration = end - start;
    if !duration.is_finite() || duration <= 0.0 {
        return String::new();
    }
    let visible: Vec<&PopularityMarker> = markers
        .iter()
        .filter(|marker| marker.end_seconds > start && marker.start_seconds < end)
        .collect();
    if !visible.iter().any(|marker| marker.intensity > 0.0) {
        return String::new();
    }
    let x = |time: f64| ((time - start) / duration * 1000.0).clamp(0.0, 1000.0);
    let points: Vec<(f64, f64)> = visible
        .iter()
        .map(|marker| {
            (
                x((start.max(marker.start_seconds) + end.min(marker.end_seconds)) / 2.0),
                40.0 - marker.intensity * 36.0,
            )
        })
        .collect();
    let mut path = format!(
        "M {} 40 L {} {}",
        x(visible[0].start_seconds),
        points[0].0,
        points[0].1
    );
    for pair in points.windows(2) {
        let (point, next) = (pair[0], pair[1]);
        path += &format!(
            " Q {} {} {} {}",
            point.0,
            point.1,
            (point.0 + next.0) / 2.0,
            (point.1 + next.1) / 2.0
        );
    }
    let last = points[points.len() - 1];
    let last_end = x(visible[visible.len() - 1].end_seconds);
    format!(
        "{path} Q {} {} {last_end} {} L {last_end} 40 Z",
        last.0, last.1, last.1
    )
}

pub fn is_most_replayed(markers: &[PopularityMarker], time: f64) -> bool {
    let maximum = markers
        .iter()
        .map(|marker| marker.intensity)
        .fold(0.0, f64::max);
    maximum > 0.0
        && markers.iter().any(|marker| {
            marker.intensity == maximum && time >= marker.start_seconds && time < marker.end_seconds
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raw(start: f64, duration: f64, intensity: f64) -> RawPopularityMarker {
        RawPopularityMarker {
            time_range_start_millis: start,
            marker_duration_millis: duration,
            heat_marker_intensity_score_normalized: intensity,
        }
    }

    // Mirrors tests/unit/video-popularity.test.mjs.
    #[test]
    fn reads_heatmap_markers_in_seconds() {
        let markers = [
            raw(0.0, 1000.0, 0.2),
            raw(1000.0, 1000.0, 1.0),
            raw(2000.0, 1000.0, 0.4),
        ];
        assert_eq!(
            get_video_popularity(&markers),
            [
                PopularityMarker {
                    start_seconds: 0.0,
                    end_seconds: 1.0,
                    intensity: 0.2
                },
                PopularityMarker {
                    start_seconds: 1.0,
                    end_seconds: 2.0,
                    intensity: 1.0
                },
                PopularityMarker {
                    start_seconds: 2.0,
                    end_seconds: 3.0,
                    intensity: 0.4
                },
            ]
        );
        assert_eq!(get_video_popularity(&[]), []);
    }

    #[test]
    fn invalid_optional_samples_are_discarded_and_intensities_clamped() {
        let markers = [
            raw(1000.0, 1000.0, 2.0),
            raw(0.0, 1000.0, -1.0),
            raw(f64::NAN, 1000.0, 1.0),
            raw(-1000.0, 1000.0, 1.0),
            raw(0.0, 0.0, 1.0),
            raw(0.0, f64::INFINITY, 1.0),
            raw(0.0, 1000.0, f64::NAN),
        ];
        assert_eq!(
            get_video_popularity(&markers),
            [
                PopularityMarker {
                    start_seconds: 0.0,
                    end_seconds: 1.0,
                    intensity: 0.0
                },
                PopularityMarker {
                    start_seconds: 1.0,
                    end_seconds: 2.0,
                    intensity: 1.0
                },
            ]
        );
    }

    #[test]
    fn overlay_markers_gain_entity_field_names() {
        let mut markers = [OverlayHeatMarker {
            time_range_start_millis: Some(1000.0),
            marker_duration_millis: Some(1000.0),
            heat_marker_intensity_score_normalized: Some(0.5),
            ..Default::default()
        }];
        normalize_video_popularity_markers(&mut markers);
        assert_eq!(markers[0].start_millis, Some(1000.0));
        assert_eq!(markers[0].duration_millis, Some(1000.0));
        assert_eq!(markers[0].intensity_score_normalized, Some(0.5));
    }

    #[test]
    fn path_and_most_replayed_follow_the_markers() {
        let markers = get_video_popularity(&[raw(0.0, 1000.0, 0.5), raw(1000.0, 1000.0, 1.0)]);
        assert_eq!(
            create_popularity_path(&markers, 0.0, 2.0),
            "M 0 40 L 250 22 Q 250 22 500 13 Q 750 4 1000 4 L 1000 40 Z"
        );
        assert_eq!(create_popularity_path(&markers, 2.0, 2.0), "");
        assert!(is_most_replayed(&markers, 1.5));
        assert!(!is_most_replayed(&markers, 0.5));
        assert!(!is_most_replayed(&[], 0.0));
    }
}

//! Port of `src/renderer/helpers/player/videoQuality.js`.

/// Returns the conventional resolution used to select a DASH variant.
/// Ultrawide streams are represented by the height of their 16:9 equivalent.
///
/// `None` mirrors an `undefined` width or height in the JavaScript original.
pub fn get_dash_quality_from_dimensions(width: Option<f64>, height: Option<f64>) -> Option<f64> {
    let (width, height) = (width?, height?);

    let (primary, secondary) = if height > width {
        (width, height)
    } else {
        (height, width)
    };
    let aspect_ratio = secondary / primary;

    if aspect_ratio > 16.0 / 9.0 {
        Some((secondary * 9.0 / 16.0).round())
    } else {
        Some(primary)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Mirrors tests/unit/video-quality.test.mjs.
    #[test]
    fn uses_the_shorter_dimension_for_standard_landscape_and_portrait_streams() {
        assert_eq!(
            get_dash_quality_from_dimensions(Some(1920.0), Some(1080.0)),
            Some(1080.0)
        );
        assert_eq!(
            get_dash_quality_from_dimensions(Some(1080.0), Some(1920.0)),
            Some(1080.0)
        );
    }

    #[test]
    fn uses_the_16_9_equivalent_resolution_for_ultrawide_streams() {
        assert_eq!(
            get_dash_quality_from_dimensions(Some(2560.0), Some(1080.0)),
            Some(1440.0)
        );
        assert_eq!(
            get_dash_quality_from_dimensions(Some(1080.0), Some(2560.0)),
            Some(1440.0)
        );
    }

    #[test]
    fn returns_none_for_undefined_dimensions() {
        assert_eq!(get_dash_quality_from_dimensions(None, Some(1080.0)), None);
        assert_eq!(get_dash_quality_from_dimensions(Some(1920.0), None), None);
    }
}

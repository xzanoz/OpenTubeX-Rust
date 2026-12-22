//! Port of `src/renderer/components/FtVideoAnnotations/annotationSurface.js`.
//!
//! Caller bounds: the caller measures the container and the video, and
//! positions the annotation surface from the returned rectangle. Only
//! the fitted-rectangle geometry lives here. JavaScript's default
//! `fit = 'contain'` and its treatment of every value other than
//! `'cover'` as contain become the [`VideoFit`] enum, so an unknown
//! fit string cannot reach this module.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VideoFit {
    Contain,
    Cover,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VideoRect {
    pub left: f64,
    pub top: f64,
    pub width: f64,
    pub height: f64,
}

/// Return the rectangle occupied by fitted video content inside its
/// element, or `None` until valid video dimensions are available.
/// A `None` aspect ratio mirrors the JavaScript `null` argument.
pub fn get_video_rect(
    container_width: f64,
    container_height: f64,
    video_aspect_ratio: Option<f64>,
    fit: VideoFit,
) -> Option<VideoRect> {
    let video_aspect_ratio = video_aspect_ratio?;
    if container_width <= 0.0
        || container_height <= 0.0
        || !video_aspect_ratio.is_finite()
        || video_aspect_ratio <= 0.0
    {
        return None;
    }

    let container_aspect_ratio = container_width / container_height;
    let fit_to_height = match fit {
        VideoFit::Cover => container_aspect_ratio < video_aspect_ratio,
        VideoFit::Contain => container_aspect_ratio > video_aspect_ratio,
    };

    if fit_to_height {
        let width = container_height * video_aspect_ratio;
        Some(VideoRect {
            left: (container_width - width) / 2.0,
            top: 0.0,
            width,
            height: container_height,
        })
    } else {
        let height = container_width / video_aspect_ratio;
        Some(VideoRect {
            left: 0.0,
            top: (container_height - height) / 2.0,
            width: container_width,
            height,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Parity with tests/unit/video-annotations.test.mjs.
    #[test]
    fn keeps_annotations_inside_the_pillarboxes_of_a_4_3_video() {
        assert_eq!(
            get_video_rect(1600.0, 900.0, Some(4.0 / 3.0), VideoFit::Contain),
            Some(VideoRect {
                left: 200.0,
                top: 0.0,
                width: 1200.0,
                height: 900.0,
            })
        );
    }

    #[test]
    fn keeps_annotations_inside_the_letterboxes_of_an_ultrawide_video() {
        assert_eq!(
            get_video_rect(1600.0, 900.0, Some(32.0 / 9.0), VideoFit::Contain),
            Some(VideoRect {
                left: 0.0,
                top: 225.0,
                width: 1600.0,
                height: 450.0,
            })
        );
    }

    #[test]
    fn extends_the_annotation_surface_through_cropped_cover_content() {
        assert_eq!(
            get_video_rect(1600.0, 900.0, Some(4.0 / 3.0), VideoFit::Cover),
            Some(VideoRect {
                left: 0.0,
                top: -150.0,
                width: 1600.0,
                height: 1200.0,
            })
        );
        assert_eq!(
            get_video_rect(1600.0, 900.0, Some(32.0 / 9.0), VideoFit::Cover),
            Some(VideoRect {
                left: -800.0,
                top: 0.0,
                width: 3200.0,
                height: 900.0,
            })
        );
    }

    #[test]
    fn falls_back_until_valid_video_dimensions_are_available() {
        assert_eq!(get_video_rect(1600.0, 900.0, None, VideoFit::Contain), None);
        assert_eq!(
            get_video_rect(0.0, 900.0, Some(4.0 / 3.0), VideoFit::Contain),
            None
        );
        // Remaining source branches: non-positive height and ratio,
        // and a non-finite ratio.
        assert_eq!(
            get_video_rect(1600.0, 0.0, Some(4.0 / 3.0), VideoFit::Contain),
            None
        );
        assert_eq!(
            get_video_rect(1600.0, 900.0, Some(0.0), VideoFit::Contain),
            None
        );
        assert_eq!(
            get_video_rect(1600.0, 900.0, Some(-1.0), VideoFit::Cover),
            None
        );
        assert_eq!(
            get_video_rect(1600.0, 900.0, Some(f64::INFINITY), VideoFit::Contain),
            None
        );
        assert_eq!(
            get_video_rect(1600.0, 900.0, Some(f64::NAN), VideoFit::Contain),
            None
        );
    }
}

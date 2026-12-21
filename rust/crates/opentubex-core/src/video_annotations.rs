//! Port of `src/renderer/components/FtVideoAnnotations/annotationSurface.js`.
//! The JavaScript `fit` string (`'contain'` by default, anything but
//! `'cover'` behaves as contain) is the [`VideoFit`] enum here, and a
//! missing aspect ratio (`null`) is `None`.

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum VideoFit {
    #[default]
    Contain,
    Cover,
}

/// The rectangle occupied by fitted video content inside its element.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VideoRect {
    pub left: f64,
    pub top: f64,
    pub width: f64,
    pub height: f64,
}

/// Return the rectangle occupied by fitted video content inside its element,
/// or `None` until valid video dimensions are available.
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

    fn rect(left: f64, top: f64, width: f64, height: f64) -> Option<VideoRect> {
        Some(VideoRect {
            left,
            top,
            width,
            height,
        })
    }

    // Mirrors tests/unit/video-annotations.test.mjs.
    #[test]
    fn keeps_annotations_inside_the_pillarboxes_of_a_4_3_video() {
        assert_eq!(
            get_video_rect(1600.0, 900.0, Some(4.0 / 3.0), VideoFit::Contain),
            rect(200.0, 0.0, 1200.0, 900.0)
        );
    }

    #[test]
    fn keeps_annotations_inside_the_letterboxes_of_an_ultrawide_video() {
        assert_eq!(
            get_video_rect(1600.0, 900.0, Some(32.0 / 9.0), VideoFit::Contain),
            rect(0.0, 225.0, 1600.0, 450.0)
        );
    }

    #[test]
    fn extends_the_annotation_surface_through_cropped_cover_content() {
        assert_eq!(
            get_video_rect(1600.0, 900.0, Some(4.0 / 3.0), VideoFit::Cover),
            rect(0.0, -150.0, 1600.0, 1200.0)
        );
        assert_eq!(
            get_video_rect(1600.0, 900.0, Some(32.0 / 9.0), VideoFit::Cover),
            rect(-800.0, 0.0, 3200.0, 900.0)
        );
    }

    #[test]
    fn falls_back_until_valid_video_dimensions_are_available() {
        assert_eq!(get_video_rect(1600.0, 900.0, None, VideoFit::Contain), None);
        assert_eq!(
            get_video_rect(0.0, 900.0, Some(4.0 / 3.0), VideoFit::Contain),
            None
        );
    }
}

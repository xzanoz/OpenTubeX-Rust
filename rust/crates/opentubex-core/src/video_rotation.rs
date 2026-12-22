//! Port of `src/renderer/helpers/player/videoRotation.js`. There is no JS
//! unit test for this module; the tests below cover the branches of the
//! source functions.
//!
//! The caller (the player around the Shaka JS bridge) supplies the stored
//! rotation, the video element's layout size and the video's intrinsic
//! size, and applies the returned rotation, fit scale and coordinates.
//! Rotations stay `f64`, as in JS, so a fractional quarter turn or an
//! unsanitized rotation behaves the same way.

/// Clockwise rotations of the video, in degrees.
pub const VIDEO_ROTATIONS: [f64; 4] = [0.0, 90.0, 180.0, 270.0];

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Size {
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Vector {
    pub x: f64,
    pub y: f64,
}

pub fn sanitize_video_rotation(rotation: f64) -> f64 {
    if VIDEO_ROTATIONS.contains(&rotation) {
        rotation
    } else {
        0.0
    }
}

/// Turns a rotation by quarter turns, wrapping around a full turn.
/// Positive turns are clockwise, negative counterclockwise.
pub fn turn_video_rotation(rotation: f64, quarter_turns: f64) -> f64 {
    (((sanitize_video_rotation(rotation) + quarter_turns * 90.0) % 360.0) + 360.0) % 360.0
}

/// The scale at which a video turned by a quarter fits the box it filled
/// before. `video_size` is `0` by `0` before the intrinsic size is known.
pub fn get_video_rotation_fit(rotation: f64, element_size: Size, video_size: Size) -> f64 {
    if rotation % 180.0 == 0.0 || element_size.width <= 0.0 || element_size.height <= 0.0 {
        return 1.0;
    }

    // The frame as `object-fit: contain` shows it, or the whole box until
    // the video has loaded.
    let loaded = video_size.width > 0.0 && video_size.height > 0.0;
    let contain = if loaded {
        (element_size.width / video_size.width).min(element_size.height / video_size.height)
    } else {
        1.0
    };
    let frame_width = if loaded {
        video_size.width * contain
    } else {
        element_size.width
    };
    let frame_height = if loaded {
        video_size.height * contain
    } else {
        element_size.height
    };

    (element_size.width / frame_height).min(element_size.height / frame_width)
}

/// Maps a screen direction into the video's own coordinate system, which
/// the rotation turns and the mirroring then flips.
pub fn to_video_coordinates(vector: Vector, rotation: f64, mirrored: bool) -> Vector {
    let screen_x = if mirrored { -vector.x } else { vector.x };
    if rotation == 90.0 {
        Vector {
            x: vector.y,
            y: -screen_x,
        }
    } else if rotation == 180.0 {
        Vector {
            x: -screen_x,
            y: -vector.y,
        }
    } else if rotation == 270.0 {
        Vector {
            x: -vector.y,
            y: screen_x,
        }
    } else {
        Vector {
            x: screen_x,
            y: vector.y,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_quarter_turns_are_kept() {
        for rotation in VIDEO_ROTATIONS {
            assert_eq!(sanitize_video_rotation(rotation), rotation);
        }
        assert_eq!(sanitize_video_rotation(45.0), 0.0);
        assert_eq!(sanitize_video_rotation(360.0), 0.0);
        assert_eq!(sanitize_video_rotation(-90.0), 0.0);
        assert_eq!(sanitize_video_rotation(f64::NAN), 0.0);
    }

    #[test]
    fn turning_wraps_around_a_full_turn() {
        assert_eq!(turn_video_rotation(0.0, 1.0), 90.0);
        assert_eq!(turn_video_rotation(270.0, 1.0), 0.0);
        assert_eq!(turn_video_rotation(0.0, -1.0), 270.0);
        assert_eq!(turn_video_rotation(90.0, -2.0), 270.0);
        assert_eq!(turn_video_rotation(180.0, 5.0), 270.0);
        assert_eq!(turn_video_rotation(0.0, 0.0), 0.0);
        // An unsanitized rotation starts from 0, as in JS.
        assert_eq!(turn_video_rotation(45.0, 1.0), 90.0);
    }

    #[test]
    fn unturned_or_sizeless_videos_fit_at_scale_one() {
        let element = Size {
            width: 800.0,
            height: 450.0,
        };
        let video = Size {
            width: 1920.0,
            height: 1080.0,
        };
        assert_eq!(get_video_rotation_fit(0.0, element, video), 1.0);
        assert_eq!(get_video_rotation_fit(180.0, element, video), 1.0);
        assert_eq!(
            get_video_rotation_fit(
                90.0,
                Size {
                    width: 0.0,
                    height: 450.0
                },
                video
            ),
            1.0
        );
        assert_eq!(
            get_video_rotation_fit(
                90.0,
                Size {
                    width: 800.0,
                    height: 0.0
                },
                video
            ),
            1.0
        );
    }

    #[test]
    fn quarter_turned_videos_scale_down_to_fit() {
        // A 16:9 frame filling an 800x450 box, turned sideways, fits at
        // 450/800 of its size.
        let element = Size {
            width: 800.0,
            height: 450.0,
        };
        let video = Size {
            width: 1920.0,
            height: 1080.0,
        };
        assert_eq!(get_video_rotation_fit(90.0, element, video), 0.5625);
        assert_eq!(get_video_rotation_fit(270.0, element, video), 0.5625);
        // A square video in a square box needs no scaling.
        let square = Size {
            width: 400.0,
            height: 400.0,
        };
        assert_eq!(get_video_rotation_fit(90.0, square, square), 1.0);
        // Before the video loads, the whole box is the frame.
        let unknown = Size {
            width: 0.0,
            height: 0.0,
        };
        assert_eq!(get_video_rotation_fit(90.0, element, unknown), 0.5625);
        // A portrait video letterboxed in a landscape box: the contained
        // frame is 253.125x450, turned it fits at 800/450 capped by
        // 450/253.125, so it can grow.
        let portrait = Size {
            width: 1080.0,
            height: 1920.0,
        };
        let fit = get_video_rotation_fit(90.0, element, portrait);
        assert!((fit - 800.0 / 450.0).abs() < 1e-12, "{fit}");
    }

    #[test]
    fn screen_directions_map_into_video_coordinates() {
        let vector = Vector { x: 3.0, y: 4.0 };
        assert_eq!(
            to_video_coordinates(vector, 0.0, false),
            Vector { x: 3.0, y: 4.0 }
        );
        assert_eq!(
            to_video_coordinates(vector, 90.0, false),
            Vector { x: 4.0, y: -3.0 }
        );
        assert_eq!(
            to_video_coordinates(vector, 180.0, false),
            Vector { x: -3.0, y: -4.0 }
        );
        assert_eq!(
            to_video_coordinates(vector, 270.0, false),
            Vector { x: -4.0, y: 3.0 }
        );
        // An unknown rotation behaves like 0, as in the JS switch default.
        assert_eq!(
            to_video_coordinates(vector, 45.0, false),
            Vector { x: 3.0, y: 4.0 }
        );
    }

    #[test]
    fn mirroring_flips_the_screen_x_first() {
        let vector = Vector { x: 3.0, y: 4.0 };
        assert_eq!(
            to_video_coordinates(vector, 0.0, true),
            Vector { x: -3.0, y: 4.0 }
        );
        assert_eq!(
            to_video_coordinates(vector, 90.0, true),
            Vector { x: 4.0, y: 3.0 }
        );
        assert_eq!(
            to_video_coordinates(vector, 180.0, true),
            Vector { x: 3.0, y: -4.0 }
        );
        assert_eq!(
            to_video_coordinates(vector, 270.0, true),
            Vector { x: -4.0, y: -3.0 }
        );
    }
}

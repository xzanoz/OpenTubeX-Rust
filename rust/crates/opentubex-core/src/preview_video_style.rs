//! The stylesheet geometry of `previewVideo.css`
//! (`src/renderer/components/Settings/Appearance/InterfaceCustomizer/previewVideo.css`),
//! the example video scene the interface customizer's player
//! previews draw: a sunset gradient with a sun and two hills.
//!
//! Caller boundary: Vue rendering and the preview frame that clips
//! the scene stay with the caller; every color and length here is
//! hard-coded in the stylesheet, so no theme token is involved.
//! There is no JavaScript unit test for this stylesheet, so the
//! tests below follow its rules. Preserved quirks: the scene is
//! centered by `inset-block-start: 50%` plus `translate: 0 -50%`,
//! both hills hang below the scene's bottom edge (negative
//! `inset-block-end`), and the back hill sits behind the scene
//! itself at `z-index: -1`.

/// An RGB color as written in the stylesheet's hex values.
pub type Rgb = (u8, u8, u8);

/// The scene's aspect ratio, `16 / 9`, at `inline-size: 100%`.
pub const VIDEO_ASPECT_RATIO: f64 = 16.0 / 9.0;
/// The sky gradient, top to bottom:
/// `linear-gradient(180deg, #3a4d6b 0%, #c98a6b 62%, #e8b48a 100%)`.
pub const SKY_GRADIENT_STOPS: [(f64, Rgb); 3] = [
    (0.0, (0x3a, 0x4d, 0x6b)),
    (62.0, (0xc9, 0x8a, 0x6b)),
    (100.0, (0xe8, 0xb4, 0x8a)),
];

/// The sun's inline size as a fraction of the scene's
/// (`inline-size: 26%`), square (`aspect-ratio: 1`).
pub const SUN_INLINE_FRACTION: f64 = 0.26;
/// The sun's offsets: `inset-inline-start: 58%`,
/// `inset-block-start: 22%`, as fractions of the scene's inline
/// and block sizes respectively.
pub const SUN_INLINE_START_FRACTION: f64 = 0.58;
pub const SUN_BLOCK_START_FRACTION: f64 = 0.22;
/// The sun's radial gradient:
/// `radial-gradient(circle, #ffe2a8 0%, #ffc26e 45%, rgb(255 194 110 / 0%) 70%)`.
/// The last stop is the middle color at zero alpha; the alpha is
/// the caller's to apply.
pub const SUN_GRADIENT_STOPS: [(f64, Rgb); 3] = [
    (0.0, (0xff, 0xe2, 0xa8)),
    (45.0, (0xff, 0xc2, 0x6e)),
    (70.0, (0xff, 0xc2, 0x6e)),
];

/// A hill's aspect ratio, `3`, with its top corners fully rounded
/// (`border-radius: 50% 50% 0 0`).
pub const HILL_ASPECT_RATIO: f64 = 3.0;
/// The front hill: `#2c3a4f`, 90% wide, hanging 12% of the scene's
/// block size below its bottom edge, starting 10% before its
/// inline-start edge.
pub const FRONT_HILL_COLOR: Rgb = (0x2c, 0x3a, 0x4f);
pub const FRONT_HILL_INLINE_FRACTION: f64 = 0.9;
pub const FRONT_HILL_BLOCK_END_FRACTION: f64 = -0.12;
pub const FRONT_HILL_INLINE_START_FRACTION: f64 = -0.1;
/// The back hill: `#4a5873`, 80% wide, hanging 6% below the bottom
/// edge, starting 40% across, behind the scene at `z-index: -1`.
pub const BACK_HILL_COLOR: Rgb = (0x4a, 0x58, 0x73);
pub const BACK_HILL_INLINE_FRACTION: f64 = 0.8;
pub const BACK_HILL_BLOCK_END_FRACTION: f64 = -0.06;
pub const BACK_HILL_INLINE_START_FRACTION: f64 = 0.4;
pub const BACK_HILL_Z_INDEX: i32 = -1;

/// The scene's block size at a given inline size.
pub fn video_block_px(inline_px: f64) -> f64 {
    inline_px / VIDEO_ASPECT_RATIO
}

/// The scene's block-start offset inside its frame: positioned at
/// 50% of the frame's block size, then translated up by half its
/// own block size, so it is vertically centered.
pub fn video_block_start_px(frame_block_px: f64, video_inline_px: f64) -> f64 {
    frame_block_px / 2.0 - video_block_px(video_inline_px) / 2.0
}

/// The sun's box size: 26% of the scene's inline size, square.
pub fn sun_px(video_inline_px: f64) -> f64 {
    video_inline_px * SUN_INLINE_FRACTION
}

/// The sun's inline-start offset inside the scene.
pub fn sun_inline_start_px(video_inline_px: f64) -> f64 {
    video_inline_px * SUN_INLINE_START_FRACTION
}

/// The sun's block-start offset inside the scene: 22% of the
/// scene's block size.
pub fn sun_block_start_px(video_inline_px: f64) -> f64 {
    video_block_px(video_inline_px) * SUN_BLOCK_START_FRACTION
}

/// A hill's inline size at the given fraction of the scene's.
pub fn hill_inline_px(video_inline_px: f64, inline_fraction: f64) -> f64 {
    video_inline_px * inline_fraction
}

/// A hill's block size: its inline size over the aspect ratio 3.
pub fn hill_block_px(video_inline_px: f64, inline_fraction: f64) -> f64 {
    hill_inline_px(video_inline_px, inline_fraction) / HILL_ASPECT_RATIO
}

/// The color of a gradient at `percent` (0-100), interpolating
/// linearly between the surrounding stops and clamping to the end
/// stops outside their range, as CSS gradients do.
pub fn gradient_color_at(stops: &[(f64, Rgb)], percent: f64) -> Rgb {
    let first = stops[0];
    let last = stops[stops.len() - 1];
    if percent <= first.0 {
        return first.1;
    }
    if percent >= last.0 {
        return last.1;
    }
    for pair in stops.windows(2) {
        let (start_percent, start) = pair[0];
        let (end_percent, end) = pair[1];
        if percent <= end_percent {
            let t = (percent - start_percent) / (end_percent - start_percent);
            let channel =
                |a: u8, b: u8| (f64::from(a) + (f64::from(b) - f64::from(a)) * t).round() as u8;
            return (
                channel(start.0, end.0),
                channel(start.1, end.1),
                channel(start.2, end.2),
            );
        }
    }
    last.1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scene_is_sixteen_by_nine_and_vertically_centered() {
        assert_eq!(video_block_px(320.0), 180.0);
        assert_eq!(video_block_start_px(240.0, 320.0), 30.0);
        assert_eq!(video_block_start_px(180.0, 320.0), 0.0);
    }

    #[test]
    fn sun_sits_upper_right_at_a_quarter_width() {
        assert_eq!(sun_px(200.0), 52.0);
        assert!((sun_inline_start_px(200.0) - 116.0).abs() < 1e-9);
        assert!((sun_block_start_px(320.0) - 39.6).abs() < 1e-9);
    }

    #[test]
    fn hills_are_three_times_wider_than_tall() {
        assert_eq!(hill_inline_px(200.0, FRONT_HILL_INLINE_FRACTION), 180.0);
        assert_eq!(hill_block_px(200.0, FRONT_HILL_INLINE_FRACTION), 60.0);
        assert_eq!(hill_inline_px(200.0, BACK_HILL_INLINE_FRACTION), 160.0);
        assert_eq!(hill_block_px(150.0, BACK_HILL_INLINE_FRACTION), 40.0);
    }

    #[test]
    fn sky_gradient_hits_its_stops_and_clamps_outside() {
        assert_eq!(
            gradient_color_at(&SKY_GRADIENT_STOPS, 0.0),
            (0x3a, 0x4d, 0x6b)
        );
        assert_eq!(
            gradient_color_at(&SKY_GRADIENT_STOPS, 62.0),
            (0xc9, 0x8a, 0x6b)
        );
        assert_eq!(
            gradient_color_at(&SKY_GRADIENT_STOPS, 100.0),
            (0xe8, 0xb4, 0x8a)
        );
        assert_eq!(
            gradient_color_at(&SKY_GRADIENT_STOPS, -5.0),
            (0x3a, 0x4d, 0x6b)
        );
        assert_eq!(
            gradient_color_at(&SKY_GRADIENT_STOPS, 120.0),
            (0xe8, 0xb4, 0x8a)
        );
    }

    #[test]
    fn sky_gradient_interpolates_between_stops() {
        // Halfway between the 62% and 100% stops.
        assert_eq!(
            gradient_color_at(&SKY_GRADIENT_STOPS, 81.0),
            (0xd9, 0x9f, 0x7b)
        );
    }

    #[test]
    fn sun_gradient_fades_to_its_own_color() {
        assert_eq!(
            gradient_color_at(&SUN_GRADIENT_STOPS, 0.0),
            (0xff, 0xe2, 0xa8)
        );
        assert_eq!(
            gradient_color_at(&SUN_GRADIENT_STOPS, 70.0),
            (0xff, 0xc2, 0x6e)
        );
        assert_eq!(
            gradient_color_at(&SUN_GRADIENT_STOPS, 100.0),
            (0xff, 0xc2, 0x6e)
        );
    }
}

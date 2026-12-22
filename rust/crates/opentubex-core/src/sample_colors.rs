//! Port of the pure geometry in `e2e/helpers/colors.mjs` (`sampleColors`).
//!
//! Caller boundary: Playwright, scrolling, animation settling, the
//! framebuffer capture, and reading pixels from the canvas stay with the
//! caller. This module fixes which animations get finished, how a CSS point
//! maps into the captured bitmap, and that only the RGB channels are kept.
//! Points arrive already resolved: the caller calls a function-valued
//! `points` argument itself, after scrolling and settling, as the original
//! does.

/// Whether one animation is finished before sampling:
/// `animation.effect.getComputedTiming().iterations !== Infinity`.
/// Finite, fractional, zero, and `NaN` iteration counts all finish; only an
/// infinite animation is left running. The caller also skips everything
/// when `finishAnimations` is false (its default is true).
pub fn should_finish_animation(iterations: f64, finish_animations: bool) -> bool {
    finish_animations && iterations != f64::INFINITY
}

/// A point in CSS pixels, relative to the sampled region.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

/// The region's top-left corner in viewport CSS pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Origin {
    pub x: f64,
    pub y: f64,
}

/// The viewport size in CSS pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Viewport {
    pub width: f64,
    pub height: f64,
}

/// The captured bitmap's size in device pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bitmap {
    pub width: f64,
    pub height: f64,
}

/// The bitmap pixel a CSS point samples:
/// `Math.floor((x + origin.x) * bitmap.width / viewport.width)` per axis.
///
/// `Math.floor` rounds toward negative infinity, so points left of or above
/// the viewport map to negative pixels, which the caller's `getImageData`
/// reads as transparent black. A zero viewport dimension divides by zero
/// exactly as in JS, yielding an infinite or `NaN` coordinate; the result
/// stays `f64` so those cases remain representable.
pub fn sample_pixel(point: Point, origin: Origin, viewport: Viewport, bitmap: Bitmap) -> Point {
    Point {
        x: ((point.x + origin.x) * bitmap.width / viewport.width).floor(),
        y: ((point.y + origin.y) * bitmap.height / viewport.height).floor(),
    }
}

/// Every point mapped into bitmap pixels, in input order.
pub fn sample_pixels(
    points: &[Point],
    origin: Origin,
    viewport: Viewport,
    bitmap: Bitmap,
) -> Vec<Point> {
    points
        .iter()
        .map(|point| sample_pixel(*point, origin, viewport, bitmap))
        .collect()
}

/// The kept channels of one RGBA pixel: `[...data].slice(0, 3)`.
pub fn rgb_of(rgba: [u8; 4]) -> [u8; 3] {
    [rgba[0], rgba[1], rgba[2]]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn viewport() -> Viewport {
        Viewport {
            width: 800.0,
            height: 600.0,
        }
    }

    #[test]
    fn only_infinite_animations_keep_running() {
        assert!(should_finish_animation(1.0, true));
        assert!(should_finish_animation(2.5, true));
        assert!(should_finish_animation(0.0, true));
        assert!(should_finish_animation(f64::NAN, true));
        assert!(should_finish_animation(f64::NEG_INFINITY, true));
        assert!(!should_finish_animation(f64::INFINITY, true));
    }

    #[test]
    fn finish_animations_false_skips_everything() {
        assert!(!should_finish_animation(1.0, false));
        assert!(!should_finish_animation(f64::INFINITY, false));
    }

    #[test]
    fn identity_scale_adds_origin_and_floors() {
        let pixel = sample_pixel(
            Point { x: 10.9, y: 20.1 },
            Origin { x: 100.0, y: 50.0 },
            viewport(),
            Bitmap {
                width: 800.0,
                height: 600.0,
            },
        );
        assert_eq!(pixel, Point { x: 110.0, y: 70.0 });
    }

    #[test]
    fn zoomed_framebuffer_scales_each_axis() {
        // A 125% UI scale: the bitmap is larger than the CSS viewport.
        let pixel = sample_pixel(
            Point { x: 0.0, y: 0.0 },
            Origin { x: 80.0, y: 60.0 },
            viewport(),
            Bitmap {
                width: 1000.0,
                height: 750.0,
            },
        );
        assert_eq!(pixel, Point { x: 100.0, y: 75.0 });
    }

    #[test]
    fn fractional_result_floors_not_rounds() {
        let pixel = sample_pixel(
            Point { x: 1.0, y: 1.0 },
            Origin { x: 0.0, y: 0.0 },
            Viewport {
                width: 3.0,
                height: 3.0,
            },
            Bitmap {
                width: 2.0,
                height: 2.0,
            },
        );
        assert_eq!(pixel, Point { x: 0.0, y: 0.0 });
    }

    #[test]
    fn negative_points_floor_toward_negative_infinity() {
        let pixel = sample_pixel(
            Point { x: -0.5, y: -1.5 },
            Origin { x: 0.0, y: 0.0 },
            viewport(),
            Bitmap {
                width: 800.0,
                height: 600.0,
            },
        );
        assert_eq!(pixel, Point { x: -1.0, y: -2.0 });
    }

    #[test]
    fn zero_viewport_divides_like_js() {
        let pixel = sample_pixel(
            Point { x: 10.0, y: 0.0 },
            Origin { x: 0.0, y: 0.0 },
            Viewport {
                width: 0.0,
                height: 0.0,
            },
            Bitmap {
                width: 800.0,
                height: 600.0,
            },
        );
        assert_eq!(pixel.x, f64::INFINITY);
        assert!(pixel.y.is_nan());
    }

    #[test]
    fn sample_pixels_keeps_order_and_empty_stays_empty() {
        let points = [Point { x: 1.0, y: 2.0 }, Point { x: 3.0, y: 4.0 }];
        let pixels = sample_pixels(
            &points,
            Origin { x: 0.0, y: 0.0 },
            viewport(),
            Bitmap {
                width: 800.0,
                height: 600.0,
            },
        );
        assert_eq!(pixels, points);
        assert!(sample_pixels(
            &[],
            Origin { x: 0.0, y: 0.0 },
            viewport(),
            Bitmap {
                width: 800.0,
                height: 600.0,
            },
        )
        .is_empty());
    }

    #[test]
    fn rgb_drops_alpha() {
        assert_eq!(rgb_of([10, 20, 30, 0]), [10, 20, 30]);
        assert_eq!(rgb_of([0, 0, 0, 255]), [0, 0, 0]);
    }
}

//! The stylesheet geometry of `FtLoader.css`
//! (`src/renderer/components/FtLoader/FtLoader.css`), the
//! Material 3 Expressive loading indicator. The generated morph
//! polygons themselves are `loader_shapes`; this module keeps
//! the sizes, timing, and rotation around them.
//!
//! Caller boundary: Vue rendering, pausing off screen and in a
//! hidden window, reduced motion, and the theme custom
//! properties (`--primary-color`, `--card-bg-color`,
//! `--shape-cookie-9`, and the optional
//! `--loading-indicator-size` override) stay with the caller.
//! There is no JavaScript unit test for this stylesheet, so the
//! tests below follow its rules. Preserved quirks: the wrapper
//! rules use `:where()` so layouts placing the indicator always
//! override its size and spacing, the inline variant drops the
//! tonal circle and the shape inset, and the morph and turn run
//! on a spring that overshoots past 1 before settling.

/// Which placement the indicator is in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoaderVariant {
    Default,
    Fullscreen,
    Compact,
    Inline,
}

/// Fullscreen wrapper height: `85vb`.
pub const FULLSCREEN_BLOCK_VB: f64 = 85.0;
/// Compact wrapper padding, block: with the 40px indicator the
/// compact loader is 64px tall in total, the space pagination
/// reserves for it.
pub const COMPACT_PADDING_BLOCK_PX: f64 = 12.0;
pub const COMPACT_TOTAL_BLOCK_PX: f64 = 64.0;
/// Indicator container size by variant, the fallback of
/// `var(--loading-indicator-size, ...)`: 48px, 40px compact,
/// 24px inline. Fullscreen keeps the default size.
pub const SIZE_PX: f64 = 48.0;
pub const COMPACT_SIZE_PX: f64 = 40.0;
pub const INLINE_SIZE_PX: f64 = 24.0;
/// Container block margin: 100px, removed compact and inline.
pub const CONTAINER_MARGIN_BLOCK_PX: f64 = 100.0;
/// Share of the primary color mixed into the card background of
/// the tonal circle: `color-mix(in srgb, var(--primary-color)
/// 16%, var(--card-bg-color))`. Inline has no circle.
pub const CIRCLE_PRIMARY_MIX: f64 = 0.16;
/// Inset of the active shape inside its container: 7%, so the
/// shape box is 86% of the container and the polygons, spanning
/// 92% of that box, size at 38/48 of the container like
/// Material's, leaving room for the spring overshoot. Inline
/// shapes take the whole container.
pub const SHAPE_INSET: f64 = 0.07;
pub const POLYGON_SPAN: f64 = 0.92;
/// Animation durations: the morph through seven shapes, the
/// quarter turns, and the steady spin. Each morph takes 650ms
/// (4550 / 7) and adds a quarter turn; the turn animation's
/// 2600ms is four of those, and the spin turns every 4666ms.
pub const MORPH_DURATION_MS: f64 = 4550.0;
pub const TURN_DURATION_MS: f64 = 2600.0;
pub const SPIN_DURATION_MS: f64 = 4666.0;
pub const SHAPE_COUNT: u32 = 7;
pub const MORPH_STEP_MS: f64 = 650.0;
pub const TURN_STEP_DEG: f64 = 90.0;
/// The spring easing (`--loader-spring`, damping 0.6, stiffness
/// 200) as `linear()` stops, evenly spaced over one morph step
/// or quarter turn. It overshoots to 1.094 before settling.
pub const SPRING_STOPS: [f64; 33] = [
    0.0, 0.037, 0.129, 0.255, 0.396, 0.538, 0.67, 0.787, 0.884, 0.961, 1.019, 1.058, 1.082, 1.093,
    1.094, 1.089, 1.079, 1.066, 1.053, 1.04, 1.027, 1.017, 1.008, 1.002, 0.997, 0.994, 0.992,
    0.991, 0.991, 0.992, 0.993, 0.994, 1.0,
];

/// The container size for a variant: the caller's
/// `--loading-indicator-size` when set, else the variant
/// default.
pub fn container_size_px(variant: LoaderVariant, override_px: Option<f64>) -> f64 {
    override_px.unwrap_or(match variant {
        LoaderVariant::Compact => COMPACT_SIZE_PX,
        LoaderVariant::Inline => INLINE_SIZE_PX,
        LoaderVariant::Default | LoaderVariant::Fullscreen => SIZE_PX,
    })
}

/// The container's block margin for a variant.
pub fn container_margin_block_px(variant: LoaderVariant) -> f64 {
    match variant {
        LoaderVariant::Compact | LoaderVariant::Inline => 0.0,
        LoaderVariant::Default | LoaderVariant::Fullscreen => CONTAINER_MARGIN_BLOCK_PX,
    }
}

/// Whether the tonal circle is painted: everywhere but inline,
/// where the background is transparent.
pub fn has_tonal_circle(variant: LoaderVariant) -> bool {
    variant != LoaderVariant::Inline
}

/// The active shape's box size inside a container of the given
/// size: both 7% insets come off, except inline.
pub fn shape_box_px(variant: LoaderVariant, container_px: f64) -> f64 {
    if variant == LoaderVariant::Inline {
        container_px
    } else {
        container_px * (1.0 - 2.0 * SHAPE_INSET)
    }
}

/// The span the morph polygons actually cover: 92% of the shape
/// box.
pub fn polygon_span_px(variant: LoaderVariant, container_px: f64) -> f64 {
    shape_box_px(variant, container_px) * POLYGON_SPAN
}

/// The wrapper's block size where the stylesheet fixes it:
/// fullscreen is 85% of the viewport block size and compact is
/// its 64px total (12px padding around the 40px container, or
/// around an overridden size). Default fills its parent and
/// inline sizes to content, so both return `None`.
pub fn wrapper_block_px(
    variant: LoaderVariant,
    viewport_block_px: f64,
    override_px: Option<f64>,
) -> Option<f64> {
    match variant {
        LoaderVariant::Fullscreen => Some(viewport_block_px * FULLSCREEN_BLOCK_VB / 100.0),
        LoaderVariant::Compact => {
            Some(container_size_px(variant, override_px) + 2.0 * COMPACT_PADDING_BLOCK_PX)
        }
        LoaderVariant::Default | LoaderVariant::Inline => None,
    }
}

/// Which of the seven morph shapes an elapsed time is in, and
/// the progress through that 650ms step. The keyframes sit at
/// sevenths of the 4550ms cycle (0%, 14.286%, ..., 85.714%,
/// back to the first shape at 100%).
pub fn morph_step(elapsed_ms: f64) -> (u32, f64) {
    let cycle = elapsed_ms.rem_euclid(MORPH_DURATION_MS);
    let step = (cycle / MORPH_STEP_MS).floor();
    (
        step as u32 % SHAPE_COUNT,
        (cycle - step * MORPH_STEP_MS) / MORPH_STEP_MS,
    )
}

/// The turn animation's rotation in degrees at an elapsed time,
/// before the spring easing: quarter turns at 0%, 25%, 50%,
/// 75%, and 100% of 2600ms, interpolated linearly between them.
/// The caller applies the spring to each quarter.
pub fn turn_deg(elapsed_ms: f64) -> f64 {
    elapsed_ms.rem_euclid(TURN_DURATION_MS) / TURN_DURATION_MS * 360.0
}

/// The steady spin's rotation in degrees: a full turn every
/// 4666ms, linear.
pub fn spin_deg(elapsed_ms: f64) -> f64 {
    elapsed_ms.rem_euclid(SPIN_DURATION_MS) / SPIN_DURATION_MS * 360.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_and_margins_by_variant() {
        assert_eq!(container_size_px(LoaderVariant::Default, None), 48.0);
        assert_eq!(container_size_px(LoaderVariant::Fullscreen, None), 48.0);
        assert_eq!(container_size_px(LoaderVariant::Compact, None), 40.0);
        assert_eq!(container_size_px(LoaderVariant::Inline, None), 24.0);
        assert_eq!(container_size_px(LoaderVariant::Inline, Some(30.0)), 30.0);
        assert_eq!(container_margin_block_px(LoaderVariant::Default), 100.0);
        assert_eq!(container_margin_block_px(LoaderVariant::Compact), 0.0);
        assert!(has_tonal_circle(LoaderVariant::Compact));
        assert!(!has_tonal_circle(LoaderVariant::Inline));
    }

    #[test]
    fn shape_box_and_polygon_span() {
        // 48px container: 7% insets leave 41.28px, polygons span
        // 92% of that, about 38px as the stylesheet notes.
        let span = polygon_span_px(LoaderVariant::Default, 48.0);
        assert!((span - 37.9776).abs() < 1e-9);
        assert_eq!(shape_box_px(LoaderVariant::Inline, 24.0), 24.0);
    }

    #[test]
    fn wrapper_block_sizes() {
        assert_eq!(
            wrapper_block_px(LoaderVariant::Fullscreen, 800.0, None),
            Some(680.0)
        );
        assert_eq!(
            wrapper_block_px(LoaderVariant::Compact, 800.0, None),
            Some(COMPACT_TOTAL_BLOCK_PX)
        );
        assert_eq!(wrapper_block_px(LoaderVariant::Default, 800.0, None), None);
        assert_eq!(wrapper_block_px(LoaderVariant::Inline, 800.0, None), None);
    }

    #[test]
    fn morph_steps_cycle_through_seven_shapes() {
        assert_eq!(morph_step(0.0), (0, 0.0));
        assert_eq!(morph_step(650.0), (1, 0.0));
        let (step, progress) = morph_step(4550.0 + 325.0);
        assert_eq!(step, 0);
        assert!((progress - 0.5).abs() < 1e-9);
        assert_eq!(morph_step(6.0 * 650.0).0, 6);
    }

    #[test]
    fn rotations_wrap() {
        assert_eq!(turn_deg(650.0), 90.0);
        assert_eq!(turn_deg(2600.0), 0.0);
        assert_eq!(spin_deg(4666.0 / 2.0), 180.0);
        assert_eq!(spin_deg(4666.0), 0.0);
    }

    #[test]
    fn spring_overshoots_then_settles() {
        let peak = SPRING_STOPS.iter().copied().fold(f64::MIN, f64::max);
        assert!((peak - 1.094).abs() < 1e-9);
        assert_eq!(SPRING_STOPS[0], 0.0);
        assert_eq!(SPRING_STOPS[SPRING_STOPS.len() - 1], 1.0);
    }
}

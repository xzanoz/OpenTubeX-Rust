//! Port of `src/renderer/components/FtEmbeddedProgress/FtEmbeddedProgress.vue`.
//!
//! Caller boundary: rendering the SVG, the shared `ResizeObserver`, and
//! `isRendered` stay with the caller; this module keeps the pure geometry:
//! clamped progress, arc geometry, path length, line insets, visible
//! length, the SVG path string, and the resize-entry size decision.
//! There is no JavaScript unit test for this module; the tests below come
//! from the source branches.

/// JavaScript `Math.max`: a `NaN` argument makes the result `NaN`, unlike
/// Rust's `f64::max`, which returns the non-`NaN` operand.
fn js_max(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else {
        a.max(b)
    }
}

/// JavaScript `Math.min`, with the same `NaN` propagation as [`js_max`].
fn js_min(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else {
        a.min(b)
    }
}

/// The component's props. `None` is a prop the caller did not pass, which
/// Vue fills with the default; `corner_radius` is required.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FtEmbeddedProgressProps {
    pub progress: Option<f64>,
    pub corner_radius: f64,
    pub line_width: Option<f64>,
    pub start_arc_fraction: Option<f64>,
    pub end_arc_fraction: Option<f64>,
}

impl FtEmbeddedProgressProps {
    pub fn progress(&self) -> f64 {
        self.progress.unwrap_or(100.0)
    }

    pub fn line_width(&self) -> f64 {
        self.line_width.unwrap_or(2.0)
    }

    pub fn start_arc_fraction(&self) -> f64 {
        self.start_arc_fraction.unwrap_or(1.0)
    }

    pub fn end_arc_fraction(&self) -> f64 {
        self.end_arc_fraction.unwrap_or(1.0)
    }

    /// `clampedProgress`: the progress prop clamped to 0..=100.
    pub fn clamped_progress(&self) -> f64 {
        js_min(100.0, js_max(0.0, self.progress()))
    }
}

/// The `geometry` computed value for a box of `width` by `height`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Geometry {
    pub arc_radius: f64,
    pub bottom: f64,
    pub end_arc_angle: f64,
    pub end_inset: f64,
    pub end_top: f64,
    pub radius: f64,
    pub start_arc_angle: f64,
    pub start_inset: f64,
    pub start_top: f64,
}

pub fn geometry(props: &FtEmbeddedProgressProps, width: f64, height: f64) -> Geometry {
    let line_width = props.line_width();
    let stroke_inset = line_width / 2.0;
    let radius = js_min(
        js_min(js_max(props.corner_radius, stroke_inset), width / 2.0),
        height / 2.0,
    );
    let arc_radius = js_max(0.0, radius - stroke_inset);
    let start_arc_angle =
        std::f64::consts::PI / 2.0 * js_min(1.0, js_max(0.0, props.start_arc_fraction()));
    let end_arc_angle =
        std::f64::consts::PI / 2.0 * js_min(1.0, js_max(0.0, props.end_arc_fraction()));
    let bottom = height - stroke_inset;
    let start_inset = radius - arc_radius * start_arc_angle.sin();
    let start_top = height - radius + arc_radius * start_arc_angle.cos();
    let end_inset = width - radius + arc_radius * end_arc_angle.sin();
    let end_top = height - radius + arc_radius * end_arc_angle.cos();
    Geometry {
        arc_radius,
        bottom,
        end_arc_angle,
        end_inset,
        end_top,
        radius,
        start_arc_angle,
        start_inset,
        start_top,
    }
}

/// `pathLength`: the straight run plus both arc lengths, never negative.
pub fn path_length(props: &FtEmbeddedProgressProps, width: f64, height: f64) -> f64 {
    let g = geometry(props, width, height);
    js_max(
        0.0,
        width - 2.0 * g.radius + g.arc_radius * (g.start_arc_angle + g.end_arc_angle),
    )
}

/// `lineInsets`: distances in px from the inline start and end edges to
/// the outermost painted points of the line, round caps included.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LineInsets {
    pub start: f64,
    pub end: f64,
}

pub fn line_insets(props: &FtEmbeddedProgressProps, width: f64, height: f64) -> LineInsets {
    let g = geometry(props, width, height);
    LineInsets {
        start: js_max(0.0, g.start_inset - props.line_width() / 2.0),
        end: js_max(0.0, width - g.end_inset - props.line_width() / 2.0),
    }
}

/// `visibleLength`: the share of the path the clamped progress paints.
pub fn visible_length(props: &FtEmbeddedProgressProps, width: f64, height: f64) -> f64 {
    path_length(props, width, height) * props.clamped_progress() / 100.0
}

/// JavaScript number-to-string for the path template: `-0` prints as `0`.
/// Other values use Rust's shortest round-trip formatting, which matches
/// JavaScript for the magnitudes geometry produces here.
fn js_num(value: f64) -> String {
    if value == 0.0 {
        "0".to_string()
    } else {
        format!("{value}")
    }
}

/// The `path` computed value: the SVG path data for the progress line.
pub fn path(props: &FtEmbeddedProgressProps, width: f64, height: f64) -> String {
    let g = geometry(props, width, height);
    [
        format!("M {} {}", js_num(g.start_inset), js_num(g.start_top)),
        format!(
            "A {} {} 0 0 0 {} {}",
            js_num(g.arc_radius),
            js_num(g.arc_radius),
            js_num(g.radius),
            js_num(g.bottom)
        ),
        format!("H {}", js_num(width - g.radius)),
        format!(
            "A {} {} 0 0 0 {} {}",
            js_num(g.arc_radius),
            js_num(g.arc_radius),
            js_num(g.end_inset),
            js_num(g.end_top)
        ),
    ]
    .join(" ")
}

/// The size decision in `updateGeometry`. The caller supplies whether the
/// element exists and `isRendered`, the entry's first `borderBoxSize` as
/// `(inline_size, block_size)` when present, and the `contentRect` size as
/// the fallback. `None` means the entry is ignored: no element, not
/// rendered, or a non-positive size. Accepted sizes are floored at 1.
pub fn resolve_size(
    rendered: bool,
    border_box: Option<(f64, f64)>,
    content_rect: (f64, f64),
) -> Option<(f64, f64)> {
    if !rendered {
        return None;
    }
    let (next_width, next_height) = border_box.unwrap_or(content_rect);
    if next_width <= 0.0 || next_height <= 0.0 {
        return None;
    }
    Some((js_max(1.0, next_width), js_max(1.0, next_height)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn props() -> FtEmbeddedProgressProps {
        FtEmbeddedProgressProps {
            progress: None,
            corner_radius: 10.0,
            line_width: None,
            start_arc_fraction: None,
            end_arc_fraction: None,
        }
    }

    #[test]
    fn prop_defaults() {
        let p = props();
        assert_eq!(p.progress(), 100.0);
        assert_eq!(p.line_width(), 2.0);
        assert_eq!(p.start_arc_fraction(), 1.0);
        assert_eq!(p.end_arc_fraction(), 1.0);
    }

    #[test]
    fn clamped_progress_bounds_and_nan() {
        let mut p = props();
        p.progress = Some(150.0);
        assert_eq!(p.clamped_progress(), 100.0);
        p.progress = Some(-5.0);
        assert_eq!(p.clamped_progress(), 0.0);
        p.progress = Some(42.5);
        assert_eq!(p.clamped_progress(), 42.5);
        p.progress = Some(f64::NAN);
        assert!(p.clamped_progress().is_nan());
    }

    #[test]
    fn geometry_full_arcs() {
        // width 100, height 40, radius 10, lineWidth 2: strokeInset 1,
        // arcRadius 9, both angles pi/2, so sin = 1 and cos ~= 0.
        let g = geometry(&props(), 100.0, 40.0);
        assert_eq!(g.radius, 10.0);
        assert_eq!(g.arc_radius, 9.0);
        assert_eq!(g.bottom, 39.0);
        assert_eq!(g.start_inset, 1.0);
        assert!((g.start_top - 30.0).abs() < 1e-12);
        assert_eq!(g.end_inset, 99.0);
        assert!((g.end_top - 30.0).abs() < 1e-12);
    }

    #[test]
    fn geometry_radius_capped_by_box_and_floored_by_stroke() {
        // Corner radius beyond half the height is capped; a corner radius
        // below the stroke inset is raised to it, leaving arcRadius 0.
        let mut p = props();
        p.corner_radius = 100.0;
        assert_eq!(geometry(&p, 100.0, 40.0).radius, 20.0);
        p.corner_radius = 0.0;
        let g = geometry(&p, 100.0, 40.0);
        assert_eq!(g.radius, 1.0);
        assert_eq!(g.arc_radius, 0.0);
    }

    #[test]
    fn geometry_arc_fractions_clamped() {
        let mut p = props();
        p.start_arc_fraction = Some(0.0);
        p.end_arc_fraction = Some(2.0);
        let g = geometry(&p, 100.0, 40.0);
        assert_eq!(g.start_arc_angle, 0.0);
        assert_eq!(g.start_inset, 10.0);
        assert_eq!(g.start_top, 39.0);
        assert_eq!(g.end_arc_angle, std::f64::consts::PI / 2.0);
    }

    #[test]
    fn path_length_and_visible_length() {
        let p = props();
        // 100 - 20 + 9 * pi.
        let expected = 80.0 + 9.0 * std::f64::consts::PI;
        assert!((path_length(&p, 100.0, 40.0) - expected).abs() < 1e-12);
        assert!((visible_length(&p, 100.0, 40.0) - expected).abs() < 1e-12);
        let mut half = props();
        half.progress = Some(50.0);
        assert!((visible_length(&half, 100.0, 40.0) - expected / 2.0).abs() < 1e-12);
    }

    #[test]
    fn line_insets_include_round_caps() {
        let insets = line_insets(&props(), 100.0, 40.0);
        assert_eq!(insets.start, 0.0);
        assert_eq!(insets.end, 0.0);
        let mut p = props();
        p.start_arc_fraction = Some(0.0);
        p.end_arc_fraction = Some(0.0);
        let insets = line_insets(&p, 100.0, 40.0);
        assert_eq!(insets.start, 9.0);
        assert_eq!(insets.end, 9.0);
    }

    #[test]
    fn path_string() {
        let mut p = props();
        p.start_arc_fraction = Some(0.0);
        p.end_arc_fraction = Some(0.0);
        assert_eq!(
            path(&p, 100.0, 40.0),
            "M 10 39 A 9 9 0 0 0 10 39 H 90 A 9 9 0 0 0 90 39"
        );
    }

    #[test]
    fn resolve_size_branches() {
        assert_eq!(resolve_size(false, Some((50.0, 20.0)), (1.0, 1.0)), None);
        assert_eq!(
            resolve_size(true, Some((50.0, 20.0)), (1.0, 1.0)),
            Some((50.0, 20.0))
        );
        assert_eq!(resolve_size(true, None, (30.0, 10.0)), Some((30.0, 10.0)));
        assert_eq!(resolve_size(true, Some((0.0, 20.0)), (30.0, 10.0)), None);
        assert_eq!(resolve_size(true, None, (30.0, -1.0)), None);
        assert_eq!(
            resolve_size(true, Some((0.5, 0.25)), (1.0, 1.0)),
            Some((1.0, 1.0))
        );
    }
}

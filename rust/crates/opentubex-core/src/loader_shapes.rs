//! Loader shape keyframes, ported from `_scripts/generate/loaderShapes.mjs`.
//!
//! Regenerates the shape keyframes of FtLoader's Material 3 Expressive
//! loading indicator. Each shape is sampled along the same rays from its
//! center, so consecutive clip-path polygons have matching points and
//! morph smoothly. The caller reads `FtLoader.css`, splices the generated
//! keyframes in with [`replace_loader_keyframes`], and writes it back.

use std::f64::consts::PI;

const SAMPLES: usize = 120;
/// Leaves room inside the box for the morph spring to overshoot.
const RADIUS: f64 = 46.0;

type Point = [f64; 2];

fn add(a: Point, b: Point) -> Point {
    [a[0] + b[0], a[1] + b[1]]
}

fn sub(a: Point, b: Point) -> Point {
    [a[0] - b[0], a[1] - b[1]]
}

fn scale(a: Point, s: f64) -> Point {
    [a[0] * s, a[1] * s]
}

fn length(a: Point) -> f64 {
    a[0].hypot(a[1])
}

fn unit(a: Point) -> Point {
    scale(a, 1.0 / length(a))
}

fn rotate(points: &[Point], degrees: f64) -> Vec<Point> {
    let angle = degrees * PI / 180.0;
    let (cos, sin) = (angle.cos(), angle.sin());
    points
        .iter()
        .map(|&[x, y]| [x * cos - y * sin, x * sin + y * cos])
        .collect()
}

/// Outlines a polygon whose corners are rounded with the given radii.
fn rounded_polygon(corners: &[(Point, f64)]) -> Vec<Point> {
    let mut outline = Vec::new();
    for (index, &(point, rounding)) in corners.iter().enumerate() {
        let previous = corners[(index + corners.len() - 1) % corners.len()].0;
        let next = corners[(index + 1) % corners.len()].0;
        let to_previous = unit(sub(previous, point));
        let to_next = unit(sub(next, point));
        let half_angle = (to_previous[0] * to_next[0] + to_previous[1] * to_next[1])
            .clamp(-1.0, 1.0)
            .acos()
            / 2.0;
        let cut = (rounding / half_angle.tan())
            .min(length(sub(previous, point)) / 2.0)
            .min(length(sub(next, point)) / 2.0);
        let radius = cut * half_angle.tan();
        if radius < 1e-6 {
            outline.push(point);
            continue;
        }
        let center = add(
            point,
            scale(unit(add(to_previous, to_next)), radius / half_angle.sin()),
        );
        let start = add(point, scale(to_previous, cut));
        let end = add(point, scale(to_next, cut));
        let start_angle = (start[1] - center[1]).atan2(start[0] - center[0]);
        let mut sweep = (end[1] - center[1]).atan2(end[0] - center[0]) - start_angle;
        sweep -= 2.0 * PI * (sweep / (2.0 * PI)).round();
        for step in 0..65 {
            let angle = start_angle + sweep * step as f64 / 64.0;
            outline.push([
                center[0] + radius * angle.cos(),
                center[1] + radius * angle.sin(),
            ]);
        }
    }
    outline
}

fn star(points: usize, inner_radius: f64, rounding: f64, inner_rounding: f64) -> Vec<Point> {
    let corners: Vec<(Point, f64)> = (0..points * 2)
        .map(|index| {
            let angle = PI * index as f64 / points as f64 - PI / 2.0;
            let radius = if index % 2 == 0 { 1.0 } else { inner_radius };
            (
                [radius * angle.cos(), radius * angle.sin()],
                if index % 2 == 0 {
                    rounding
                } else {
                    inner_rounding
                },
            )
        })
        .collect();
    rounded_polygon(&corners)
}

fn regular_polygon(sides: usize, rounding: f64) -> Vec<Point> {
    let corners: Vec<(Point, f64)> = (0..sides)
        .map(|index| {
            let angle = 2.0 * PI * index as f64 / sides as f64 - PI / 2.0;
            ([angle.cos(), angle.sin()], rounding)
        })
        .collect();
    rounded_polygon(&corners)
}

fn ellipse(width: f64, height: f64, degrees: f64, straight: f64) -> Vec<Point> {
    let points: Vec<Point> = (0..400)
        .map(|index| {
            let angle = 2.0 * PI * index as f64 / 400.0;
            [
                angle.cos().signum() * straight + width * angle.cos(),
                height * angle.sin(),
            ]
        })
        .collect();
    rotate(&points, degrees)
}

/// Distance from the center to the outline along the given direction.
fn radius_at(outline: &[Point], angle: f64) -> f64 {
    let direction = [angle.cos(), angle.sin()];
    let mut radius: f64 = 0.0;
    for (index, &point) in outline.iter().enumerate() {
        let edge = sub(outline[(index + 1) % outline.len()], point);
        let denominator = direction[0] * edge[1] - direction[1] * edge[0];
        if denominator.abs() < 1e-12 {
            continue;
        }
        let distance = (point[0] * edge[1] - point[1] * edge[0]) / denominator;
        let position = (point[0] * direction[1] - point[1] * direction[0]) / denominator;
        if distance > 0.0 && (-1e-9..=1.0 + 1e-9).contains(&position) {
            radius = radius.max(distance);
        }
    }
    radius
}

/// Formats like `` `${Number(value.toFixed(1))}%` ``: one decimal, with a
/// trailing `.0` dropped.
fn format_percent(value: f64) -> String {
    let fixed = format!("{value:.1}");
    let trimmed = fixed.strip_suffix(".0").unwrap_or(&fixed);
    format!("{trimmed}%")
}

fn to_polygon(outline: &[Point]) -> String {
    let angles: Vec<f64> = (0..SAMPLES)
        .map(|index| 2.0 * PI * index as f64 / SAMPLES as f64 - PI / 2.0)
        .collect();
    let radii: Vec<f64> = angles
        .iter()
        .map(|&angle| radius_at(outline, angle))
        .collect();
    let factor = RADIUS / radii.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let points: Vec<String> = angles
        .iter()
        .zip(&radii)
        .map(|(&angle, &radius)| {
            let radius = radius * factor;
            format!(
                "{} {}",
                format_percent(50.0 + radius * angle.cos()),
                format_percent(50.0 + radius * angle.sin())
            )
        })
        .collect();
    format!("polygon({})", points.join(", "))
}

/// Material's indeterminate sequence, approximated from its shape library,
/// as `(name, outline)` pairs in keyframe order.
fn shapes() -> Vec<(&'static str, Vec<Point>)> {
    vec![
        ("Soft burst", star(10, 0.7, 0.1, 0.1)),
        ("9-sided cookie", star(9, 0.8, 0.5, 0.5)),
        ("Pentagon", regular_polygon(5, 0.3)),
        ("Pill", ellipse(0.625, 0.625, -45.0, 0.375)),
        ("Sunny", star(8, 0.8, 0.15, 0.15)),
        ("4-sided cookie", star(4, 0.62, 0.45, 0.3)),
        ("Oval", ellipse(1.0, 0.64, -45.0, 0.0)),
    ]
}

/// The `@keyframes ft-loader-morph` block, without a trailing newline.
pub fn loader_keyframes() -> String {
    let shapes = shapes();
    let keyframes: Vec<String> = shapes
        .iter()
        .enumerate()
        .map(|(index, (name, outline))| {
            let offset = if index == 0 {
                "0%,\n  100%".to_owned()
            } else {
                // `Number((index * 100 / shapes.length).toFixed(3))`
                let value = format!("{:.3}", index as f64 * 100.0 / shapes.len() as f64);
                let trimmed = value.trim_end_matches('0').trim_end_matches('.');
                format!("{trimmed}%")
            };
            format!(
                "  /* {name} */\n  {offset} {{\n    clip-path: {};\n  }}",
                to_polygon(outline)
            )
        })
        .collect();
    format!(
        "@keyframes ft-loader-morph {{\n{}\n}}",
        keyframes.join("\n\n")
    )
}

/// Splices the generated keyframes into the loader stylesheet: everything
/// before the existing `@keyframes ft-loader-morph` is kept, the rest is
/// replaced. `None` when the stylesheet has no such keyframes, where the
/// JavaScript throws.
pub fn replace_loader_keyframes(css: &str) -> Option<String> {
    let start = css.find("@keyframes ft-loader-morph")?;
    Some(format!("{}{}\n", &css[..start], loader_keyframes()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keyframes_cover_the_seven_shapes_in_order() {
        let keyframes = loader_keyframes();
        let names = [
            "Soft burst",
            "9-sided cookie",
            "Pentagon",
            "Pill",
            "Sunny",
            "4-sided cookie",
            "Oval",
        ];
        let mut position = 0;
        for name in names {
            let found = keyframes[position..]
                .find(&format!("/* {name} */"))
                .unwrap_or_else(|| panic!("missing {name}"));
            position += found;
        }
        assert!(keyframes
            .starts_with("@keyframes ft-loader-morph {\n  /* Soft burst */\n  0%,\n  100% {"));
        assert!(keyframes.ends_with("\n}"));
        assert_eq!(keyframes.matches("clip-path: polygon(").count(), 7);
    }

    #[test]
    fn offsets_are_sevenths_and_first_shape_loops() {
        let keyframes = loader_keyframes();
        for offset in [
            "14.286%", "28.571%", "42.857%", "57.143%", "71.429%", "85.714%",
        ] {
            assert!(keyframes.contains(&format!("\n  {offset} {{")), "{offset}");
        }
    }

    #[test]
    fn each_polygon_samples_every_ray() {
        let keyframes = loader_keyframes();
        for line in keyframes.lines().filter(|line| line.contains("clip-path:")) {
            assert_eq!(line.matches('%').count(), SAMPLES * 2, "{line}");
        }
    }

    #[test]
    fn polygons_stay_inside_the_box_with_overshoot_room() {
        // The farthest sampled point sits at RADIUS from the center, so no
        // coordinate leaves 50 +/- 46 (allowing the one-decimal rounding).
        let keyframes = loader_keyframes();
        for token in keyframes
            .lines()
            .filter(|line| line.contains("clip-path:"))
            .flat_map(|line| line.split([' ', ',']))
        {
            if let Some(number) = token.strip_suffix('%') {
                if let Ok(value) = number.parse::<f64>() {
                    assert!((3.9..=96.1).contains(&value), "{value}");
                }
            }
        }
    }

    #[test]
    fn replace_keeps_the_prefix_and_drops_the_old_keyframes() {
        let css = ".loader { color: red; }\n@keyframes ft-loader-morph {\n  0% {}\n}\n";
        let replaced = replace_loader_keyframes(css).expect("keyframes present");
        assert!(replaced.starts_with(".loader { color: red; }\n@keyframes ft-loader-morph {"));
        assert!(replaced.ends_with("}\n"));
        assert!(!replaced.contains("0% {}"));
    }

    #[test]
    fn replace_without_keyframes_is_none() {
        assert_eq!(replace_loader_keyframes(".loader {}"), None);
    }

    #[test]
    fn percent_formatting_drops_a_trailing_zero() {
        assert_eq!(format_percent(50.0), "50%");
        assert_eq!(format_percent(50.04), "50%");
        assert_eq!(format_percent(50.06), "50.1%");
        assert_eq!(format_percent(4.0), "4%");
    }
}

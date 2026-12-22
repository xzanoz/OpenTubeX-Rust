//! Anchored popup positioning, ported from
//! `src/renderer/helpers/anchoredPosition.js`.
//!
//! Caller boundary: the DOM stays with the caller. It probes
//! `CSS.supports('position-anchor', '--popup')` and whether anchor boxes
//! match rendered boxes, measures the anchor box and element rects, reads
//! computed styles and inline custom properties, and applies the returned
//! style entries. This module only computes those entries and the viewport
//! correction from the measured values. No JavaScript unit test covers this
//! file (`tests/unit/popup-placement.test.mjs` stubs it), so the tests below
//! follow the branches of the source.

/// A measured box, as `DOMRect` reports it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub left: f64,
    pub top: f64,
    pub width: f64,
    pub height: f64,
}

/// The viewport limits a popup stays inside.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Limits {
    pub min_left: f64,
    pub max_left: f64,
    pub min_top: f64,
    pub max_top: f64,
}

/// Placement against the trigger, for the position-try fallbacks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    pub above: bool,
    pub gap: f64,
    pub bottom_margin: f64,
}

/// The translate that moves a popup inside its limits.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Correction {
    pub x: f64,
    pub y: f64,
}

/// Selectors of the app chrome above the page, in source order.
pub const TOP_CHROME_SELECTORS: [&str; 2] = [".topNav", ".tabBar.position-top"];

/// JavaScript number-to-string, as template literals format pixel values.
fn js_number(value: f64) -> String {
    if value.is_nan() {
        "NaN".to_string()
    } else if value.is_infinite() {
        if value > 0.0 {
            "Infinity".to_string()
        } else {
            "-Infinity".to_string()
        }
    } else if value == 0.0 {
        // JavaScript prints both 0 and -0 as "0".
        "0".to_string()
    } else {
        format!("{value}")
    }
}

fn px(value: f64) -> String {
    format!("{}px", js_number(value))
}

/// Sets an entry in insertion order, as assigning to a JavaScript object
/// keeps an existing key where it first appeared.
fn set(entries: &mut Vec<(String, Option<String>)>, key: &str, value: Option<String>) {
    if let Some(entry) = entries.iter_mut().find(|(name, _)| name == key) {
        entry.1 = value;
    } else {
        entries.push((key.to_string(), value));
    }
}

/// Whether the caller's probe found anchor boxes matching rendered boxes:
/// Firefox resolves `anchor()` against the anchor's untransformed box, so
/// there the offsets start where `anchor()` resolves instead. The caller
/// builds the probe elements; this is its comparison.
pub fn anchors_match_rendered_boxes(
    supports_anchor_positioning: bool,
    popup_top: f64,
    anchor_top: f64,
) -> bool {
    supports_anchor_positioning && (popup_top - anchor_top).abs() < 1.0
}

/// Keep measured placement and viewport limits while CSS follows the trigger.
/// Browsers without anchors retain the measured, fixed coordinates.
/// Give the trigger its anchor-name only while the popup is rendered:
/// Chromium relayouts the whole document on every frame that a translated
/// ancestor of a named anchor moves, such as a dragged settings window.
///
/// `measured_anchor_box` is where `anchor(left)` and `anchor(top)` place a
/// fixed popup, measured by the caller when anchor boxes do not match
/// rendered boxes; it is ignored when they do. The returned entries are the
/// style object of the original, in its key order, with `None` for `null`.
#[allow(clippy::too_many_arguments)]
pub fn get_anchored_position(
    supports_anchor_positioning: bool,
    anchors_match_rendered_boxes: bool,
    anchor: &str,
    trigger_rect: Rect,
    mut left: f64,
    mut top: f64,
    limits: Option<Limits>,
    placement: Option<Placement>,
    measured_anchor_box: Option<Rect>,
) -> Vec<(String, Option<String>)> {
    if let Some(limits) = limits {
        if !anchors_match_rendered_boxes {
            left = limits.min_left.max(left.min(limits.max_left));
            top = limits.min_top.max(top.min(limits.max_top));
        }
    }
    if !supports_anchor_positioning {
        return vec![
            ("positionAnchor".to_string(), None),
            ("left".to_string(), Some(px(left))),
            ("top".to_string(), Some(px(top))),
        ];
    }

    let anchor_box = if anchors_match_rendered_boxes {
        trigger_rect
    } else {
        measured_anchor_box.unwrap_or(trigger_rect)
    };
    let anchored_left = format!(
        "calc(anchor(left) + {}px)",
        js_number(left - anchor_box.left)
    );
    let anchored_top = format!("calc(anchor(top) + {}px)", js_number(top - anchor_box.top));

    let mut entries: Vec<(String, Option<String>)> = Vec::new();
    set(&mut entries, "positionAnchor", Some(anchor.to_string()));
    set(&mut entries, "bottom", None);
    set(&mut entries, "marginTop", None);
    set(&mut entries, "marginBottom", None);
    set(&mut entries, "positionTryFallbacks", None);
    set(&mut entries, "--anchor-gap", None);
    set(&mut entries, "--anchor-bottom-margin", None);
    set(&mut entries, "--anchor-shift-y", None);
    if let Some(limits) = limits {
        set(&mut entries, "--anchor-min-left", Some(px(limits.min_left)));
        set(&mut entries, "--anchor-max-left", Some(px(limits.max_left)));
        set(&mut entries, "--anchor-min-top", Some(px(limits.min_top)));
        set(&mut entries, "--anchor-max-top", Some(px(limits.max_top)));
    }
    let left_value = match limits {
        Some(limits) if anchors_match_rendered_boxes => format!(
            "clamp({}px, {anchored_left}, {}px)",
            js_number(limits.min_left),
            js_number(limits.max_left)
        ),
        _ => anchored_left,
    };
    let top_value = match limits {
        Some(limits) if anchors_match_rendered_boxes => format!(
            "clamp({}px, {anchored_top}, {}px)",
            js_number(limits.min_top),
            js_number(limits.max_top)
        ),
        _ => anchored_top,
    };
    set(&mut entries, "left", Some(left_value));
    set(&mut entries, "top", Some(top_value));

    if let (Some(placement), Some(_)) = (placement, limits) {
        set(&mut entries, "--anchor-gap", Some(px(placement.gap)));
        set(
            &mut entries,
            "--anchor-bottom-margin",
            Some(px(placement.bottom_margin)),
        );
        set(
            &mut entries,
            "--anchor-shift-y",
            Some(px(trigger_rect.top - anchor_box.top)),
        );
        set(
            &mut entries,
            "marginTop",
            Some("var(--anchor-min-top)".to_string()),
        );
        set(
            &mut entries,
            "marginBottom",
            Some("var(--anchor-bottom-margin)".to_string()),
        );
        set(
            &mut entries,
            "top",
            Some(
                if placement.above {
                    "auto"
                } else {
                    "calc(anchor(bottom) + var(--anchor-gap) - var(--anchor-min-top) + var(--anchor-shift-y))"
                }
                .to_string(),
            ),
        );
        set(
            &mut entries,
            "bottom",
            Some(
                if placement.above {
                    "calc(anchor(top) + var(--anchor-gap) - var(--anchor-bottom-margin) - var(--anchor-shift-y))"
                } else {
                    "auto"
                }
                .to_string(),
            ),
        );
        set(
            &mut entries,
            "positionTryFallbacks",
            Some(
                if placement.above {
                    "--anchored-popup-below"
                } else {
                    "--anchored-popup-above"
                }
                .to_string(),
            ),
        );
    }
    entries
}

/// JavaScript `Number.parseFloat`: the longest numeric prefix, or NaN.
fn parse_float_js(text: &str) -> f64 {
    let bytes = text.as_bytes();
    let mut index = 0;
    while index < bytes.len() && (bytes[index] as char).is_whitespace() {
        index += 1;
    }
    let start = index;
    if index < bytes.len() && (bytes[index] == b'+' || bytes[index] == b'-') {
        index += 1;
    }
    if text[index..].starts_with("Infinity") {
        return if start < index && bytes[start] == b'-' {
            f64::NEG_INFINITY
        } else {
            f64::INFINITY
        };
    }
    let mut digits = false;
    while index < bytes.len() && bytes[index].is_ascii_digit() {
        index += 1;
        digits = true;
    }
    if index < bytes.len() && bytes[index] == b'.' {
        index += 1;
        while index < bytes.len() && bytes[index].is_ascii_digit() {
            index += 1;
            digits = true;
        }
    }
    if !digits {
        return f64::NAN;
    }
    if index < bytes.len() && (bytes[index] == b'e' || bytes[index] == b'E') {
        let mut exponent = index + 1;
        if exponent < bytes.len() && (bytes[exponent] == b'+' || bytes[exponent] == b'-') {
            exponent += 1;
        }
        let exponent_digits = exponent;
        while exponent < bytes.len() && bytes[exponent].is_ascii_digit() {
            exponent += 1;
        }
        if exponent > exponent_digits {
            index = exponent;
        }
    }
    text[start..index].parse().unwrap_or(f64::NAN)
}

/// The translate that moves an anchored popup inside the viewport limits from
/// `get_anchored_position`, which the caller applies. The caller reads the
/// four `--anchor-*` custom properties, the inline `translate`, and the
/// popup's untransformed rect. `None` without limits.
pub fn get_anchored_viewport_correction(
    min_left: &str,
    max_left: &str,
    min_top: &str,
    max_top: &str,
    translate: &str,
    rect: Rect,
) -> Option<Correction> {
    let min_left = parse_float_js(min_left);
    let max_left = parse_float_js(max_left);
    let min_top = parse_float_js(min_top);
    let max_top = parse_float_js(max_top);
    if ![min_left, max_left, min_top, max_top]
        .iter()
        .all(|value| value.is_finite())
    {
        return None;
    }

    // JavaScript splits on single spaces, so an empty translate is one
    // empty piece, which parses to NaN and counts as 0 through `|| 0`.
    let mut pieces = translate.split(' ').map(parse_float_js);
    let tx = pieces.next().unwrap_or(0.0);
    let ty = pieces.next().unwrap_or(0.0);
    let tx = if tx == 0.0 || tx.is_nan() { 0.0 } else { tx };
    let ty = if ty == 0.0 || ty.is_nan() { 0.0 } else { ty };
    let left = rect.left - tx;
    let top = rect.top - ty;
    Some(Correction {
        x: min_left.max(left.min(max_left)) - left,
        y: min_top.max(top.min(max_top)) - top,
    })
}

/// The `a`, `d`, `e`, `f` of a computed transform matrix.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TransformMatrix {
    pub a: f64,
    pub d: f64,
    pub e: f64,
    pub f: f64,
}

/// A popup's box without its own transform, such as the scale of an open
/// animation, so it is placed where it ends up once the animation ends.
/// Handles the translate and scale such animations use. The caller measures
/// the rect and reads the computed transform (`None` for `none`) and
/// transform origin.
pub fn get_untransformed_rect(
    rect: Rect,
    transform: Option<TransformMatrix>,
    transform_origin: (f64, f64),
) -> Rect {
    let Some(matrix) = transform else {
        return rect;
    };
    if matrix.a == 0.0 || matrix.d == 0.0 {
        return rect;
    }
    let (origin_x, origin_y) = transform_origin;
    Rect {
        left: rect.left - matrix.e - origin_x * (1.0 - matrix.a),
        top: rect.top - matrix.f - origin_y * (1.0 - matrix.d),
        width: rect.width / matrix.a,
        height: rect.height / matrix.d,
    }
}

/// The bottom edge of the app chrome above the page, which popups stay
/// below. In fullscreen the chrome is not on screen. The caller queries
/// `TOP_CHROME_SELECTORS` and passes each element's bottom edge, `None`
/// where the element is absent.
pub fn get_top_chrome_bottom(fullscreen: bool, bottoms: &[Option<f64>]) -> f64 {
    if fullscreen {
        return 0.0;
    }
    let mut bottom: f64 = 0.0;
    for edge in bottoms.iter().flatten() {
        bottom = bottom.max(*edge);
    }
    bottom
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(left: f64, top: f64) -> Rect {
        Rect {
            left,
            top,
            width: 100.0,
            height: 32.0,
        }
    }

    fn get<'a>(entries: &'a [(String, Option<String>)], key: &str) -> Option<&'a Option<String>> {
        entries
            .iter()
            .find(|(name, _)| name == key)
            .map(|(_, value)| value)
    }

    #[test]
    fn without_anchor_positioning_the_measured_coordinates_stand() {
        let entries = get_anchored_position(
            false,
            false,
            "--popup",
            rect(450.0, 500.0),
            10.5,
            20.0,
            None,
            None,
            None,
        );
        assert_eq!(
            entries,
            vec![
                ("positionAnchor".to_string(), None),
                ("left".to_string(), Some("10.5px".to_string())),
                ("top".to_string(), Some("20px".to_string())),
            ]
        );
    }

    #[test]
    fn limits_clamp_before_anchoring_when_boxes_do_not_match() {
        // Firefox: the measured position is clamped, then expressed from the
        // measured anchor box without a CSS clamp().
        let limits = Limits {
            min_left: 8.0,
            max_left: 792.0,
            min_top: 68.0,
            max_top: 192.0,
        };
        let entries = get_anchored_position(
            true,
            false,
            "--popup",
            rect(450.0, 500.0),
            900.0,
            10.0,
            Some(limits),
            None,
            Some(rect(440.0, 480.0)),
        );
        assert_eq!(
            get(&entries, "left"),
            Some(&Some("calc(anchor(left) + 352px)".to_string()))
        );
        assert_eq!(
            get(&entries, "top"),
            Some(&Some("calc(anchor(top) + -412px)".to_string()))
        );
        assert_eq!(
            get(&entries, "--anchor-max-left"),
            Some(&Some("792px".to_string()))
        );
    }

    #[test]
    fn matching_boxes_clamp_in_css_and_placement_overrides_in_place() {
        let limits = Limits {
            min_left: 8.0,
            max_left: 792.0,
            min_top: 68.0,
            max_top: 700.0,
        };
        let placement = Placement {
            above: true,
            gap: 4.0,
            bottom_margin: 8.0,
        };
        let entries = get_anchored_position(
            true,
            true,
            "--popup",
            rect(450.0, 500.0),
            450.0,
            200.0,
            Some(limits),
            Some(placement),
            None,
        );
        assert_eq!(
            get(&entries, "left"),
            Some(&Some(
                "clamp(8px, calc(anchor(left) + 0px), 792px)".to_string()
            ))
        );
        assert_eq!(get(&entries, "top"), Some(&Some("auto".to_string())));
        assert_eq!(
            get(&entries, "bottom"),
            Some(&Some(
                "calc(anchor(top) + var(--anchor-gap) - var(--anchor-bottom-margin) - var(--anchor-shift-y))"
                    .to_string()
            ))
        );
        assert_eq!(
            get(&entries, "positionTryFallbacks"),
            Some(&Some("--anchored-popup-below".to_string()))
        );
        assert_eq!(
            get(&entries, "--anchor-shift-y"),
            Some(&Some("0px".to_string()))
        );
        // Overridden keys keep their first position, as in a JS object.
        assert_eq!(entries[1].0, "bottom");
    }

    #[test]
    fn placement_without_limits_is_ignored() {
        let placement = Placement {
            above: false,
            gap: 4.0,
            bottom_margin: 8.0,
        };
        let entries = get_anchored_position(
            true,
            true,
            "--popup",
            rect(0.0, 0.0),
            0.0,
            0.0,
            None,
            Some(placement),
            None,
        );
        assert_eq!(get(&entries, "--anchor-gap"), Some(&None));
        assert_eq!(get(&entries, "--anchor-min-left"), None);
    }

    #[test]
    fn viewport_correction_needs_all_limits_and_undoes_translate() {
        assert_eq!(
            get_anchored_viewport_correction("8px", "", "8px", "700px", "", rect(0.0, 0.0)),
            None
        );
        assert_eq!(
            get_anchored_viewport_correction(
                "8px",
                "792px",
                "68px",
                "700px",
                "10px -5px",
                rect(810.0, 60.0)
            ),
            Some(Correction { x: -8.0, y: 3.0 })
        );
        assert_eq!(
            get_anchored_viewport_correction(
                "8px",
                "792px",
                "68px",
                "700px",
                "",
                rect(100.0, 100.0)
            ),
            Some(Correction { x: 0.0, y: 0.0 })
        );
    }

    #[test]
    fn untransformed_rect_undoes_translate_and_scale() {
        let measured = Rect {
            left: 110.0,
            top: 60.0,
            width: 50.0,
            height: 20.0,
        };
        assert_eq!(get_untransformed_rect(measured, None, (0.0, 0.0)), measured);
        let matrix = TransformMatrix {
            a: 0.5,
            d: 0.5,
            e: 10.0,
            f: 5.0,
        };
        assert_eq!(
            get_untransformed_rect(measured, Some(matrix), (100.0, 40.0)),
            Rect {
                left: 50.0,
                top: 35.0,
                width: 100.0,
                height: 40.0
            }
        );
        let zero = TransformMatrix { a: 0.0, ..matrix };
        assert_eq!(
            get_untransformed_rect(measured, Some(zero), (0.0, 0.0)),
            measured
        );
    }

    #[test]
    fn top_chrome_bottom_is_zero_in_fullscreen() {
        assert_eq!(get_top_chrome_bottom(true, &[Some(64.0)]), 0.0);
        assert_eq!(get_top_chrome_bottom(false, &[Some(64.0), None]), 64.0);
        assert_eq!(get_top_chrome_bottom(false, &[None, None]), 0.0);
    }

    #[test]
    fn anchor_probe_comparison() {
        assert!(anchors_match_rendered_boxes(true, 100.4, 100.0));
        assert!(!anchors_match_rendered_boxes(true, 101.0, 100.0));
        assert!(!anchors_match_rendered_boxes(false, 100.0, 100.0));
    }
}

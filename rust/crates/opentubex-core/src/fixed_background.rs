//! Fixed-background field placement, ported from
//! `src/renderer/helpers/fixedBackground.js`. There is no direct unit
//! test for that module; the tests below cover the branches of its
//! source.
//!
//! The caller owns the DOM: reading rects, computed styles and
//! `CSS.supports`, querying `.fixedBackgroundLayer` elements, and
//! applying the returned custom properties. This module computes the
//! placement strings and the visibility/containment decisions.

/// The size of the window's field, which reaches behind the software
/// keyboard. `keyboard_height` is the caller's parsed
/// `--page-keyboard-height` value; `None` (unset or unparseable, where
/// the JS `parseFloat(...) || 0` yields 0) counts as 0.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FieldSize {
    pub width: f64,
    pub height: f64,
}

pub fn field_size(
    client_width: f64,
    client_height: f64,
    keyboard_height: Option<f64>,
) -> FieldSize {
    FieldSize {
        width: client_width,
        height: client_height
            + keyboard_height
                .filter(|h| *h != 0.0 && !h.is_nan())
                .unwrap_or(0.0),
    }
}

/// Format a pixel value as the JS template literal would: `-0` becomes
/// `0`, integers print without a fraction.
fn px(value: f64) -> String {
    let value = if value == 0.0 { 0.0 } else { value };
    format!("{value}px")
}

/// The custom properties that move the fixed field layers inside an
/// element onto the viewport while the element contains them, as an
/// element with a transform or a transform hint does. They place the
/// layers from the element's corner, measured from its box without its
/// translation, and give them the viewport's size, so the layers keep
/// their box while the element resizes, like a sidebar whose panel
/// opens.
///
/// `rect_left`/`rect_top` are the element's bounding rect,
/// `translate_x`/`translate_y` its transform's translation, and
/// `client_left`/`client_top` its border widths.
pub fn fixed_background_placement(
    field: FieldSize,
    rect_left: f64,
    rect_top: f64,
    translate_x: f64,
    translate_y: f64,
    client_left: f64,
    client_top: f64,
) -> [(&'static str, String); 3] {
    let left = rect_left - translate_x + client_left;
    let top = rect_top - translate_y + client_top;
    [
        (
            "--fixed-background-inset",
            format!("{} auto auto {}", px(-top), px(-left)),
        ),
        ("--fixed-background-inline-size", px(field.width)),
        ("--fixed-background-block-size", px(field.height)),
    ]
}

/// Places the window's field (`body::before`), which pages let show
/// through, on a box at this viewport position, so the box matches what
/// it covers. Returns `(size, position)` background values.
pub fn window_field_placement(field: FieldSize, left: f64, top: f64) -> (String, String) {
    (
        format!("{} {}", px(field.width), px(field.height)),
        format!("{} {}", px(-left), px(-top)),
    )
}

/// Whether the theme paints card fields at all: the
/// `--fixed-background-display` custom property, trimmed, is `block`.
/// When it is not, containment needs no styles.
pub fn theme_paints_fields(display_property: &str) -> bool {
    display_property.trim() == "block"
}

/// Whether one `.fixedBackgroundLayer` is visible enough to restyle.
/// Background tabs, settled swipe neighbors and off-screen cards paint
/// no pixels during a gesture or morph, and mutating their inline
/// styles would restyle and lay out hidden or clipped content.
///
/// `excluded_by_ancestor` is the caller's `closest(...)` match against
/// the hidden-container selector. `host_rect` is the parent element's
/// `(height, bottom, top)`, or `None` when the host has no measurable
/// rect, which the JS treats as visible.
pub fn layer_is_visible(
    excluded_by_ancestor: bool,
    host_rect: Option<(f64, f64, f64)>,
    viewport_height: f64,
) -> bool {
    if excluded_by_ancestor {
        return false;
    }
    match host_rect {
        None => true,
        Some((height, bottom, top)) => height > 0.0 && bottom > 0.0 && top < viewport_height,
    }
}

/// Whether the layer itself paints the field: `background-clip:
/// border-area` is supported and this is not Firefox (which the JS
/// detects through the `::-moz-range-track` selector). Without it, the
/// parent paints the field with a fixed attachment, which a transform
/// hint also makes scroll with it, so the caller additionally shows the
/// layer and makes the parent a stacking context.
pub fn layer_paints_field(supports_border_area: bool, supports_moz_range_track: bool) -> bool {
    supports_border_area && !supports_moz_range_track
}

/// The extra styles beyond the placement, as `(on_parent, name, value)`
/// triples, or empty when the layer paints the field itself or has no
/// parent element. Showing the layer paints it above the parent's own
/// background and below its content; pages render dropdowns outside, so
/// that traps none.
pub fn containment_extra_styles(
    layer_paints: bool,
    has_parent_element: bool,
) -> Vec<(bool, &'static str, &'static str)> {
    if layer_paints || !has_parent_element {
        return Vec::new();
    }
    vec![
        (false, "display", "var(--fixed-background-display, none)"),
        (true, "isolation", "isolate"),
        (true, "--fixed-background-host-attachment", "scroll"),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn field_reaches_behind_the_keyboard() {
        assert_eq!(
            field_size(400.0, 800.0, Some(300.0)),
            FieldSize {
                width: 400.0,
                height: 1100.0
            }
        );
        // Unset, zero and unparseable heights all count as 0.
        for keyboard in [None, Some(0.0), Some(f64::NAN)] {
            assert_eq!(field_size(400.0, 800.0, keyboard).height, 800.0);
        }
    }

    #[test]
    fn placement_undoes_translation_and_borders() {
        let field = field_size(400.0, 800.0, None);
        let placement = fixed_background_placement(field, 50.0, 120.0, 10.0, 20.0, 1.0, 2.0);
        assert_eq!(
            placement,
            [
                (
                    "--fixed-background-inset",
                    "-102px auto auto -41px".to_string()
                ),
                ("--fixed-background-inline-size", "400px".to_string()),
                ("--fixed-background-block-size", "800px".to_string()),
            ]
        );
        // An element at the origin prints 0px, never -0px.
        let placement = fixed_background_placement(field, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
        assert_eq!(placement[0].1, "0px auto auto 0px");
    }

    #[test]
    fn window_field_matches_what_it_covers() {
        let field = field_size(400.5, 800.0, Some(100.0));
        assert_eq!(
            window_field_placement(field, 25.0, 60.0),
            ("400.5px 900px".to_string(), "-25px -60px".to_string())
        );
        assert_eq!(window_field_placement(field, 0.0, 0.0).1, "0px 0px");
    }

    #[test]
    fn only_a_block_display_paints_fields() {
        assert!(theme_paints_fields("block"));
        assert!(theme_paints_fields(" block "));
        assert!(!theme_paints_fields("none"));
        assert!(!theme_paints_fields(""));
    }

    #[test]
    fn hidden_layers_are_not_restyled() {
        assert!(!layer_is_visible(true, Some((100.0, 200.0, 100.0)), 800.0));
        // No measurable host rect counts as visible.
        assert!(layer_is_visible(false, None, 800.0));
        assert!(layer_is_visible(false, Some((100.0, 200.0, 100.0)), 800.0));
        // Zero height, fully above, or starting below the viewport.
        assert!(!layer_is_visible(false, Some((0.0, 200.0, 100.0)), 800.0));
        assert!(!layer_is_visible(false, Some((100.0, 0.0, -100.0)), 800.0));
        assert!(!layer_is_visible(false, Some((100.0, 900.0, 800.0)), 800.0));
    }

    #[test]
    fn firefox_and_missing_border_area_need_the_extra_styles() {
        assert!(layer_paints_field(true, false));
        assert!(!layer_paints_field(true, true));
        assert!(!layer_paints_field(false, false));

        assert!(containment_extra_styles(true, true).is_empty());
        assert!(containment_extra_styles(false, false).is_empty());
        assert_eq!(
            containment_extra_styles(false, true),
            vec![
                (false, "display", "var(--fixed-background-display, none)"),
                (true, "isolation", "isolate"),
                (true, "--fixed-background-host-attachment", "scroll"),
            ]
        );
    }
}

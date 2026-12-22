//! Port of the pure logic in
//! `src/renderer/components/FtFixedBackground/FtFixedBackground.vue`.
//!
//! The component is a single `<div class="fixedBackgroundLayer" />` whose
//! behavior is entirely its scoped CSS: a fixed layer that paints the
//! parent's inherited background so Chromium does not repaint a
//! fixed-attachment background on every scroll frame, hidden where the
//! parent cannot hide its own background instead. This module records
//! those declarations and the two decisions in them (the `@supports`
//! fallback and the custom-property fallbacks).
//!
//! Caller boundary: rendering the div, resolving the custom properties
//! (`--fixed-background-*`, `--page-keyboard-height`) and detecting
//! `background-clip: border-area` / `::-moz-range-track` support stay
//! with the caller (the stylesheet in the renderer phase), which passes
//! the detected support and any custom values in. There is no
//! JavaScript unit test for this component; the tests below follow the
//! source branches.

/// Class on the layer element.
pub const LAYER_CLASS: &str = "fixedBackgroundLayer";
/// Pseudo-element that reaches behind the software keyboard.
pub const BEFORE_SELECTOR: &str = ".fixedBackgroundLayer::before";
/// The `@supports` query that hides the layer: without `border-area`
/// the parent cannot hide its own background, and Firefox's clip-path
/// does not clip the fixed field to the corners even where it supports
/// `border-area` (detected through `::-moz-range-track`), so the parent
/// paints it with a fixed attachment instead.
pub const HIDE_LAYER_SUPPORTS_QUERY: &str =
    "(not (background-clip: border-area)) or selector(::-moz-range-track)";

/// Declarations of `.fixedBackgroundLayer`, in source order. The
/// `display` value is the fallback of
/// `var(--fixed-background-display, none)`; see [`layer_display`].
pub const LAYER_DECLARATIONS: [(&str, &str); 11] = [
    ("display", "none"),
    ("position", "absolute"),
    ("inset", "0"),
    ("z-index", "-1"),
    ("border-radius", "inherit"),
    ("clip-path", "border-box"),
    ("pointer-events", "none"),
    ("background-color", "inherit"),
    ("background-image", "inherit"),
    ("background-repeat", "no-repeat"),
    ("background-clip", "border-area"),
];

/// Declarations of `.fixedBackgroundLayer::before`, in source order.
/// The `inset`, size and `margin-block-end` values are the fallbacks of
/// their `var(...)` expressions; see [`before_inset`],
/// [`before_inline_size`], [`before_block_size`] and
/// [`keyboard_margin_block_end`].
pub const BEFORE_DECLARATIONS: [(&str, &str); 9] = [
    ("content", "''"),
    ("position", "fixed"),
    ("inset", "0"),
    ("inline-size", "auto"),
    ("block-size", "auto"),
    (
        "margin-block-end",
        "calc(-1 * var(--page-keyboard-height, 0px))",
    ),
    ("background-color", "inherit"),
    ("background-image", "inherit"),
    ("background-repeat", "no-repeat"),
];

/// Looks up one declaration value by property name, or `None` when the
/// rule does not declare it.
pub fn declaration<'a>(declarations: &[(&'a str, &'a str)], property: &str) -> Option<&'a str> {
    declarations
        .iter()
        .find(|(name, _)| *name == property)
        .map(|(_, value)| *value)
}

/// Whether the `@supports` fallback hides the layer:
/// `(not (background-clip: border-area)) or selector(::-moz-range-track)`.
pub fn layer_hidden_by_supports(supports_border_area: bool, has_moz_range_track: bool) -> bool {
    !supports_border_area || has_moz_range_track
}

/// The layer's `display`: `none` under the `@supports` fallback,
/// otherwise `var(--fixed-background-display, none)`, so a parent that
/// sets the custom property (to `block`, say) shows the layer and one
/// that does not leaves it hidden. `None` mirrors the property being
/// unset; a set-but-empty value is passed through as the caller
/// resolved it.
pub fn layer_display(
    supports_border_area: bool,
    has_moz_range_track: bool,
    custom_display: Option<&str>,
) -> &str {
    if layer_hidden_by_supports(supports_border_area, has_moz_range_track) {
        "none"
    } else {
        custom_display.unwrap_or("none")
    }
}

/// `inset: var(--fixed-background-inset, 0)` on the `::before`: a
/// transformed ancestor sets the property to cover the viewport again.
pub fn before_inset(custom_inset: Option<&str>) -> &str {
    custom_inset.unwrap_or("0")
}

/// `inline-size: var(--fixed-background-inline-size, auto)`.
pub fn before_inline_size(custom_size: Option<&str>) -> &str {
    custom_size.unwrap_or("auto")
}

/// `block-size: var(--fixed-background-block-size, auto)`.
pub fn before_block_size(custom_size: Option<&str>) -> &str {
    custom_size.unwrap_or("auto")
}

/// `margin-block-end: calc(-1 * var(--page-keyboard-height, 0px))`:
/// the negated keyboard height, so the field reaches behind the
/// software keyboard. `None` mirrors the property being unset (the
/// `0px` fallback).
pub fn keyboard_margin_block_end(keyboard_height_px: Option<f64>) -> f64 {
    -keyboard_height_px.unwrap_or(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layer_declarations_match_the_stylesheet() {
        assert_eq!(
            declaration(&LAYER_DECLARATIONS, "position"),
            Some("absolute")
        );
        assert_eq!(declaration(&LAYER_DECLARATIONS, "z-index"), Some("-1"));
        assert_eq!(
            declaration(&LAYER_DECLARATIONS, "background-clip"),
            Some("border-area")
        );
        assert_eq!(
            declaration(&LAYER_DECLARATIONS, "pointer-events"),
            Some("none")
        );
        // Properties the layer rule never declares.
        assert_eq!(declaration(&LAYER_DECLARATIONS, "opacity"), None);
        assert_eq!(declaration(&LAYER_DECLARATIONS, ""), None);
        // Property names are case-sensitive in the source rule.
        assert_eq!(declaration(&LAYER_DECLARATIONS, "Position"), None);
    }

    #[test]
    fn before_declarations_match_the_stylesheet() {
        assert_eq!(declaration(&BEFORE_DECLARATIONS, "position"), Some("fixed"));
        assert_eq!(declaration(&BEFORE_DECLARATIONS, "content"), Some("''"));
        assert_eq!(
            declaration(&BEFORE_DECLARATIONS, "margin-block-end"),
            Some("calc(-1 * var(--page-keyboard-height, 0px))")
        );
        // The ::before has no clip or stacking declarations of its own.
        assert_eq!(declaration(&BEFORE_DECLARATIONS, "z-index"), None);
        assert_eq!(declaration(&BEFORE_DECLARATIONS, "clip-path"), None);
    }

    #[test]
    fn supports_fallback_hides_without_border_area_or_on_firefox() {
        assert!(layer_hidden_by_supports(false, false));
        assert!(layer_hidden_by_supports(false, true));
        // Firefox supports border-area but still hides the layer.
        assert!(layer_hidden_by_supports(true, true));
        assert!(!layer_hidden_by_supports(true, false));
    }

    #[test]
    fn display_defaults_to_none_and_yields_to_the_custom_property() {
        // Unset custom property: the var() fallback hides the layer.
        assert_eq!(layer_display(true, false, None), "none");
        // A parent that opts in shows it.
        assert_eq!(layer_display(true, false, Some("block")), "block");
        // The @supports fallback wins over the custom property.
        assert_eq!(layer_display(false, false, Some("block")), "none");
        assert_eq!(layer_display(true, true, Some("block")), "none");
        // A set-but-empty value passes through as resolved.
        assert_eq!(layer_display(true, false, Some("")), "");
    }

    #[test]
    fn before_custom_properties_fall_back_when_unset() {
        assert_eq!(before_inset(None), "0");
        assert_eq!(before_inset(Some("-10px 0 0")), "-10px 0 0");
        assert_eq!(before_inline_size(None), "auto");
        assert_eq!(before_inline_size(Some("100vw")), "100vw");
        assert_eq!(before_block_size(None), "auto");
        assert_eq!(before_block_size(Some("100vh")), "100vh");
        assert_eq!(before_inset(Some("")), "");
    }

    #[test]
    fn keyboard_margin_negates_the_height() {
        assert_eq!(keyboard_margin_block_end(None), 0.0);
        assert_eq!(keyboard_margin_block_end(Some(0.0)), 0.0);
        assert_eq!(keyboard_margin_block_end(Some(320.0)), -320.0);
        assert_eq!(keyboard_margin_block_end(Some(12.5)), -12.5);
        // A negative height (never produced by the keyboard) flips sign.
        assert_eq!(keyboard_margin_block_end(Some(-40.0)), 40.0);
        assert!(keyboard_margin_block_end(Some(f64::NAN)).is_nan());
    }
}

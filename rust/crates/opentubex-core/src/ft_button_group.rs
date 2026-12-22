//! Port of `src/renderer/components/FtButtonGroup/FtButtonGroup.vue`
//! (pure logic), with the layout numbers from its scoped
//! `FtButtonGroup.css`.
//!
//! Caller boundary: rendering the `div`, the default slot, and the CSS
//! itself stay with the caller. The component declares no props, emits,
//! or script; what can be decided without a DOM is the root's identity
//! and the pressed-button geometry the stylesheet computes. A CSS
//! custom property the caller did not set is `None` here, which is
//! where the stylesheet's `var(..., 64px)` fallback applies; a set
//! value, even `0.0`, is used as-is. There is no JavaScript unit test
//! for this component; the tests below follow the source branches.

/// Class on the root element.
pub const ROOT_CLASS: &str = "buttonGroup";
/// ARIA role on the root element.
pub const ROOT_ROLE: &str = "group";
/// The component renders its children through the default slot only.
pub const HAS_DEFAULT_SLOT: bool = true;

/// Gap between buttons, in CSS pixels.
pub const GAP_PX: f64 = 8.0;
/// Block margin of the group, in CSS pixels.
pub const MARGIN_BLOCK_PX: f64 = 5.0;
/// Fallback `--group-button-min-size` when the caller sets none.
pub const DEFAULT_BUTTON_MIN_SIZE_PX: f64 = 64.0;
/// Minimum inline size of a label-collapsed (icon-only) button.
pub const COLLAPSED_BUTTON_MIN_SIZE_PX: f64 = 48.0;
/// Inline padding of a label-collapsed button, in CSS pixels.
pub const COLLAPSED_BUTTON_PADDING_INLINE_PX: f64 = 14.0;
/// Minimum inline size of an icon button inside the group.
pub const ICON_BUTTON_MIN_SIZE_PX: f64 = 48.0;
/// Height of an icon button inside the group on a fine pointer.
pub const ICON_BUTTON_HEIGHT_PX: f64 = 40.0;
/// Height of an icon button inside the group on a coarse pointer or a
/// viewport at most 680px wide.
pub const ICON_BUTTON_HEIGHT_COARSE_PX: f64 = 48.0;
/// Widest viewport that still gets the coarse icon-button height.
pub const COARSE_HEIGHT_MAX_WIDTH_PX: f64 = 680.0;

/// The `--button-height` an icon button in the group renders with: the
/// taller height under `(any-pointer: coarse)` or
/// `(width <= 680px)`, the standard height otherwise.
pub fn icon_button_height_px(any_pointer_coarse: bool, viewport_width_px: f64) -> f64 {
    if any_pointer_coarse || viewport_width_px <= COARSE_HEIGHT_MAX_WIDTH_PX {
        ICON_BUTTON_HEIGHT_COARSE_PX
    } else {
        ICON_BUTTON_HEIGHT_PX
    }
}

/// The pressed button's widened minimum inline size:
/// `calc(var(--group-button-min-size, 64px) + 8px)`. Margins offset
/// the padding change, so the row never reflows.
pub fn active_min_inline_size_px(group_button_min_size_px: Option<f64>) -> f64 {
    group_button_min_size_px.unwrap_or(DEFAULT_BUTTON_MIN_SIZE_PX) + 8.0
}

/// A pressed button's immediate neighbor's narrowed minimum inline
/// size: `calc(var(--group-button-min-size, 64px) - 4px)`.
pub fn neighbor_min_inline_size_px(group_button_min_size_px: Option<f64>) -> f64 {
    group_button_min_size_px.unwrap_or(DEFAULT_BUTTON_MIN_SIZE_PX) - 4.0
}

/// The pressed button's inline margin, offsetting its wider padding.
pub const ACTIVE_MARGIN_INLINE_PX: f64 = -4.0;
/// A pressed button's neighbor's inline margin.
pub const NEIGHBOR_MARGIN_INLINE_PX: f64 = 2.0;

/// The pressed button's inline padding:
/// `calc(var(--button-padding-inline) + 4px)`.
pub fn active_padding_inline_px(button_padding_inline_px: f64) -> f64 {
    button_padding_inline_px + 4.0
}

/// A pressed button's neighbor's inline padding:
/// `calc(var(--button-padding-inline) - 2px)`.
pub fn neighbor_padding_inline_px(button_padding_inline_px: f64) -> f64 {
    button_padding_inline_px - 2.0
}

/// Whether button transitions run. While the group carries
/// `data-measuring-labels`, measuring must read final widths, so the
/// stylesheet disables transitions on its buttons.
pub fn transitions_enabled(measuring_labels: bool) -> bool {
    !measuring_labels
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn root_identity() {
        assert_eq!(ROOT_CLASS, "buttonGroup");
        assert_eq!(ROOT_ROLE, "group");
        assert_eq!([HAS_DEFAULT_SLOT], [true]);
    }

    #[test]
    fn icon_button_height_follows_pointer_and_width() {
        assert_eq!(icon_button_height_px(false, 1024.0), 40.0);
        assert_eq!(icon_button_height_px(true, 1024.0), 48.0);
        assert_eq!(icon_button_height_px(false, 680.0), 48.0);
        assert_eq!(icon_button_height_px(false, 680.5), 40.0);
        // A NaN width fails the media query comparison, as in CSS.
        assert_eq!(icon_button_height_px(false, f64::NAN), 40.0);
    }

    #[test]
    fn pressed_button_widens_and_neighbors_narrow() {
        assert_eq!(active_min_inline_size_px(None), 72.0);
        assert_eq!(neighbor_min_inline_size_px(None), 60.0);
        assert_eq!(
            active_min_inline_size_px(Some(COLLAPSED_BUTTON_MIN_SIZE_PX)),
            56.0
        );
        assert_eq!(
            neighbor_min_inline_size_px(Some(COLLAPSED_BUTTON_MIN_SIZE_PX)),
            44.0
        );
    }

    #[test]
    fn a_set_custom_property_skips_the_fallback_even_at_zero() {
        // `var(--group-button-min-size, 64px)` only falls back when the
        // property is unset; `0px` is a set value.
        assert_eq!(active_min_inline_size_px(Some(0.0)), 8.0);
        assert_eq!(neighbor_min_inline_size_px(Some(0.0)), -4.0);
    }

    #[test]
    fn padding_offsets_match_the_margins() {
        assert_eq!(
            active_padding_inline_px(COLLAPSED_BUTTON_PADDING_INLINE_PX),
            18.0
        );
        assert_eq!(
            neighbor_padding_inline_px(COLLAPSED_BUTTON_PADDING_INLINE_PX),
            12.0
        );
        assert_eq!(ACTIVE_MARGIN_INLINE_PX, -4.0);
        assert_eq!(NEIGHBOR_MARGIN_INLINE_PX, 2.0);
    }

    #[test]
    fn measuring_labels_disables_transitions() {
        assert!(transitions_enabled(false));
        assert!(!transitions_enabled(true));
    }
}

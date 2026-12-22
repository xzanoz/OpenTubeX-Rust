//! The stylesheet geometry of `FtButtonGroup.css`
//! (`src/renderer/components/FtButtonGroup/FtButtonGroup.css`), the
//! Material 3 Expressive standard button group: a pressed button
//! widens while its neighbors narrow.
//!
//! Caller boundary: Vue rendering, measuring and collapsing labels
//! (`useFittedButtonLabels`), press state, each button's own
//! `--button-padding-inline`, and the theme custom properties
//! (`--motion-default-effects`, `--motion-fast-spatial`,
//! `--shape-corner-small`, `--ui-roundness`) stay with the caller.
//! There is no JavaScript unit test for this stylesheet, so the
//! tests below follow its rules. Preserved quirks: margins offset
//! every padding and minimum-width change, so layout boxes never
//! move and a press never reflows or wraps the row; collapsed
//! labels stay in the accessible name as a 1px clipped box; and
//! measuring disables transitions so it reads final widths.

/// Gap between buttons, and the group's block margin.
pub const GROUP_GAP_PX: f64 = 8.0;
pub const GROUP_MARGIN_BLOCK_PX: f64 = 5.0;
/// Default minimum button size; icon-only collapsed buttons use
/// the smaller minimum and tighter inline padding.
pub const BUTTON_MIN_PX: f64 = 64.0;
pub const COLLAPSED_MIN_PX: f64 = 48.0;
pub const COLLAPSED_PADDING_INLINE_PX: f64 = 14.0;
/// Pressed button: minimum grows by 8px, padding by 4px a side,
/// margin shrinks by 4px a side.
pub const PRESSED_MIN_GROWTH_PX: f64 = 8.0;
pub const PRESSED_MARGIN_INLINE_PX: f64 = -4.0;
pub const PRESSED_PADDING_GROWTH_PX: f64 = 4.0;
/// Neighbor of a pressed button: minimum shrinks by 4px, padding
/// by 2px a side, margin grows by 2px a side.
pub const NEIGHBOR_MIN_SHRINK_PX: f64 = 4.0;
pub const NEIGHBOR_MARGIN_INLINE_PX: f64 = 2.0;
pub const NEIGHBOR_PADDING_SHRINK_PX: f64 = 2.0;
/// Icon buttons with menus match the icon-only buttons beside them.
pub const ICON_BUTTON_MIN_INLINE_PX: f64 = 48.0;
pub const ICON_BUTTON_HEIGHT_PX: f64 = 40.0;
pub const ICON_BUTTON_HEIGHT_TOUCH_PX: f64 = 48.0;
/// At or below this width (or with a coarse pointer) icon buttons
/// take the touch height.
pub const TOUCH_MAX_WIDTH_PX: f64 = 680.0;
/// Collapsed label box, kept for the accessible name.
pub const COLLAPSED_LABEL_PX: f64 = 1.0;
pub const COLLAPSED_LABEL_CLIP_INSET_PERCENT: f64 = 50.0;

/// A button's minimum size: 48px collapsed to icon only, else 64px.
pub fn button_min_px(label_collapsed: bool) -> f64 {
    if label_collapsed {
        COLLAPSED_MIN_PX
    } else {
        BUTTON_MIN_PX
    }
}

/// Pressed minimum: the button's own minimum plus 8px, so short
/// buttons change too.
pub fn pressed_min_px(label_collapsed: bool) -> f64 {
    button_min_px(label_collapsed) + PRESSED_MIN_GROWTH_PX
}

/// Neighbor minimum next to a pressed button: its own minus 4px.
pub fn neighbor_min_px(label_collapsed: bool) -> f64 {
    button_min_px(label_collapsed) - NEIGHBOR_MIN_SHRINK_PX
}

/// Outer layout size from a minimum and its inline margin. Pressed
/// and neighbor sizes both equal the resting minimum, which is
/// why a press never reflows the row.
pub fn outer_min_px(min_px: f64, margin_inline_px: f64) -> f64 {
    min_px + 2.0 * margin_inline_px
}

/// Pressed inline padding: the button's own plus 4px.
pub fn pressed_padding_inline_px(button_padding_inline_px: f64) -> f64 {
    button_padding_inline_px + PRESSED_PADDING_GROWTH_PX
}

/// Neighbor inline padding: the button's own minus 2px.
pub fn neighbor_padding_inline_px(button_padding_inline_px: f64) -> f64 {
    button_padding_inline_px - NEIGHBOR_PADDING_SHRINK_PX
}

/// Icon button height: 48px for a coarse pointer or a viewport at
/// most 680px wide, else 40px.
pub fn icon_button_height_px(coarse_pointer: bool, viewport_width_px: f64) -> f64 {
    if coarse_pointer || viewport_width_px <= TOUCH_MAX_WIDTH_PX {
        ICON_BUTTON_HEIGHT_TOUCH_PX
    } else {
        ICON_BUTTON_HEIGHT_PX
    }
}

/// Icon button corner radius: half its height, scaled by the UI
/// roundness; the small token while pressed and not disabled.
pub fn icon_button_radius_px(height_px: f64, ui_roundness: f64) -> f64 {
    height_px / 2.0 * ui_roundness
}

pub fn icon_button_pressed_radius_token(active: bool, disabled: bool) -> Option<&'static str> {
    if active && !disabled {
        Some("--shape-corner-small")
    } else {
        None
    }
}

/// Transitions run except while measuring labels.
pub fn transitions_enabled(measuring_labels: bool) -> bool {
    !measuring_labels
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn minimums_follow_collapsed_state() {
        assert_eq!(button_min_px(false), 64.0);
        assert_eq!(button_min_px(true), 48.0);
        assert_eq!(pressed_min_px(false), 72.0);
        assert_eq!(pressed_min_px(true), 56.0);
        assert_eq!(neighbor_min_px(false), 60.0);
        assert_eq!(neighbor_min_px(true), 44.0);
    }

    #[test]
    fn margins_offset_changes_so_layout_boxes_hold() {
        assert_eq!(
            outer_min_px(pressed_min_px(false), PRESSED_MARGIN_INLINE_PX),
            64.0
        );
        assert_eq!(
            outer_min_px(neighbor_min_px(false), NEIGHBOR_MARGIN_INLINE_PX),
            64.0
        );
        assert_eq!(
            outer_min_px(pressed_min_px(true), PRESSED_MARGIN_INLINE_PX),
            48.0
        );
        assert_eq!(
            outer_min_px(neighbor_min_px(true), NEIGHBOR_MARGIN_INLINE_PX),
            48.0
        );
    }

    #[test]
    fn padding_grows_pressed_and_shrinks_neighbor() {
        assert_eq!(pressed_padding_inline_px(14.0), 18.0);
        assert_eq!(neighbor_padding_inline_px(14.0), 12.0);
    }

    #[test]
    fn icon_height_touch_at_coarse_or_narrow() {
        assert_eq!(icon_button_height_px(false, 1024.0), 40.0);
        assert_eq!(icon_button_height_px(false, 680.0), 48.0);
        assert_eq!(icon_button_height_px(false, 681.0), 40.0);
        assert_eq!(icon_button_height_px(true, 1024.0), 48.0);
    }

    #[test]
    fn icon_radius_is_half_height_scaled() {
        assert_eq!(icon_button_radius_px(40.0, 1.0), 20.0);
        assert_eq!(icon_button_radius_px(48.0, 0.5), 12.0);
        assert_eq!(
            icon_button_pressed_radius_token(true, false),
            Some("--shape-corner-small")
        );
        assert_eq!(icon_button_pressed_radius_token(true, true), None);
        assert_eq!(icon_button_pressed_radius_token(false, false), None);
    }

    #[test]
    fn measuring_disables_transitions() {
        assert!(!transitions_enabled(true));
        assert!(transitions_enabled(false));
        assert_eq!(COLLAPSED_LABEL_PX, 1.0);
    }
}

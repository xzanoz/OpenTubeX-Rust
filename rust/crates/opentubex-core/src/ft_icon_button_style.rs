//! `src/renderer/components/FtIconButton/FtIconButton.scss`: icon
//! button shapes and tonal mixes, the kebab touch target, and the
//! dropdown menu geometry.
//!
//! Caller boundary: theme tokens, motion tokens, hover/focus/press
//! state, and rendering stay with the caller. No JavaScript unit
//! test covers this stylesheet; tests follow its rules.

pub const REST_SHAPE_PERCENT: f64 = 50.0;
pub const TONAL_TINT_MIX: f64 = 0.16;
pub const BASE_REST_MIX: f64 = 0.08;
pub const HOVER_TEXT_MIX: f64 = 0.08;
pub const PRESSED_TEXT_MIX: f64 = 0.12;
pub const SELECTED_ROW_MIX: f64 = 0.20;
pub const DROPDOWN_CARD_MIX: f64 = 0.96;
pub const DROPDOWN_BORDER_MIX: f64 = 0.55;
pub const DISABLED_OPACITY: f64 = 0.5;
pub const KEBAB_MIN_PX: f64 = 48.0;
pub const KEBAB_ICON_PX: f64 = 20.0;
pub const COARSE_MAX_WIDTH_PX: f64 = 680.0;
pub const OVERLAY_TRANSLATE_EM: f64 = -0.0625;
pub const OVERLAY_SCALE: f64 = 0.5625;
pub const DROPDOWN_Z: i32 = 6;
pub const DROPDOWN_PORTAL_Z: i32 = 1000;
pub const FULLSCREEN_LAYER_Z: i32 = 100;
pub const DROPDOWN_FONT_PX: f64 = 14.0;
pub const DROPDOWN_LINE_HEIGHT: f64 = 1.4;
pub const DROPDOWN_SHADOW: (f64, f64, f64) = (0.0, 12.0, 32.0);
pub const WRAP_LABEL_MAX_PX: f64 = 320.0;
pub const KEBAB_MENU_MIN_CAP_PX: f64 = 360.0;
pub const VIEWPORT_GUTTER_PX: f64 = 16.0;
pub const DROPDOWN_ANCHOR_OFFSET_PX: f64 = 10.0;
pub const DROPDOWN_BLOCK_OFFSET_PX: f64 = 45.0;
pub const LIST_GAP_PX: f64 = 2.0;
pub const LIST_PADDING_PX: f64 = 4.0;
pub const ITEM_GAP_PX: f64 = 12.0;
pub const ITEM_MIN_BLOCK_PX: f64 = 40.0;
pub const ITEM_PADDING_BLOCK_PX: f64 = 8.0;
pub const ITEM_PADDING_INLINE_PX: f64 = 12.0;
pub const KEBAB_ITEM_MIN_BLOCK_PX: f64 = 48.0;
pub const KEBAB_ITEM_PADDING_PX: f64 = 12.0;
pub const KEBAB_FONT_PX: f64 = 16.0;
pub const KEBAB_LINE_HEIGHT: f64 = 1.5;
pub const DIVIDER_PX: f64 = 1.0;
pub const DIVIDER_MARGIN_BLOCK_PX: f64 = 4.0;
pub const DIVIDER_MARGIN_INLINE_PX: f64 = 12.0;
pub const OPTION_ICON_COLUMN_PX: f64 = 18.0;
pub const OPTION_ICON_FONT_PX: f64 = 16.0;
pub const KEBAB_OPTION_ICON_FONT_PX: f64 = 20.0;
pub const ACTIVE_ITEM_WEIGHT: u32 = 600;
pub const ENTER_TRANSLATE_Y_PX: f64 = -8.0;
pub const ENTER_SCALE: f64 = 0.92;

/// Pressing morphs the circle to the caller's medium corner token,
/// returned as `None`; disabled buttons never morph.
pub fn shape_percent(disabled: bool, active: bool) -> Option<f64> {
    if active && !disabled {
        None
    } else {
        Some(REST_SHAPE_PERCENT)
    }
}

/// Coarse pointers or narrow widths enlarge the kebab target.
pub fn coarse_or_narrow(coarse_pointer: bool, width_px: f64) -> bool {
    coarse_pointer || width_px <= COARSE_MAX_WIDTH_PX
}

/// Kebab minimum size and icon size, when enlarged.
pub fn kebab_target(coarse_pointer: bool, width_px: f64) -> Option<(f64, f64)> {
    coarse_or_narrow(coarse_pointer, width_px).then_some((KEBAB_MIN_PX, KEBAB_ICON_PX))
}

/// Overlay icon offset and size for a given font size in px.
pub fn overlay_icon(font_px: f64) -> (f64, f64) {
    (OVERLAY_TRANSLATE_EM * font_px, OVERLAY_SCALE * font_px)
}

/// Wrappable labels cap at `min(320px, 100vi - 16px)`.
pub fn wrap_label_max_inline_px(viewport_inline_px: f64) -> f64 {
    WRAP_LABEL_MAX_PX.min(viewport_inline_px - VIEWPORT_GUTTER_PX)
}

/// Kebab menus keep `min(360px, 100vi - 16px)` on coarse/narrow.
pub fn kebab_menu_min_inline_px(
    coarse_pointer: bool,
    width_px: f64,
    viewport_inline_px: f64,
) -> Option<f64> {
    coarse_or_narrow(coarse_pointer, width_px)
        .then(|| KEBAB_MENU_MIN_CAP_PX.min(viewport_inline_px - VIEWPORT_GUTTER_PX))
}

/// Side inset of a dropdown anchored to its button: `50% - 10px`.
pub fn dropdown_side_inset_px(anchor_inline_px: f64) -> f64 {
    anchor_inline_px / 2.0 - DROPDOWN_ANCHOR_OFFSET_PX
}

/// Menu row minimum block size and padding (block, inline).
pub fn item_geometry(coarse_pointer: bool, width_px: f64) -> (f64, f64, f64) {
    if coarse_or_narrow(coarse_pointer, width_px) {
        (
            KEBAB_ITEM_MIN_BLOCK_PX,
            KEBAB_ITEM_PADDING_PX,
            KEBAB_ITEM_PADDING_PX,
        )
    } else {
        (
            ITEM_MIN_BLOCK_PX,
            ITEM_PADDING_BLOCK_PX,
            ITEM_PADDING_INLINE_PX,
        )
    }
}

/// Dropdown stacking: portal menus float above the fullscreen layer.
pub fn dropdown_z(portal: bool) -> i32 {
    if portal {
        DROPDOWN_PORTAL_Z
    } else {
        DROPDOWN_Z
    }
}

/// Enter/leave endpoint; reduced motion only drops the transition.
pub fn dropdown_transition(reduced_motion: bool) -> bool {
    !reduced_motion
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shape_morphs_only_when_pressed_and_enabled() {
        assert_eq!(shape_percent(false, false), Some(50.0));
        assert_eq!(shape_percent(false, true), None);
        assert_eq!(shape_percent(true, true), Some(50.0));
    }

    #[test]
    fn kebab_target_at_boundaries() {
        assert_eq!(kebab_target(false, 681.0), None);
        assert_eq!(kebab_target(false, 680.0), Some((48.0, 20.0)));
        assert_eq!(kebab_target(true, 1200.0), Some((48.0, 20.0)));
    }

    #[test]
    fn overlay_and_dropdown_math() {
        assert_eq!(overlay_icon(16.0), (-1.0, 9.0));
        assert_eq!(wrap_label_max_inline_px(1000.0), 320.0);
        assert_eq!(wrap_label_max_inline_px(300.0), 284.0);
        assert_eq!(kebab_menu_min_inline_px(true, 1000.0, 300.0), Some(284.0));
        assert_eq!(kebab_menu_min_inline_px(false, 1000.0, 300.0), None);
        assert_eq!(dropdown_side_inset_px(48.0), 14.0);
    }

    #[test]
    fn rows_and_stacking() {
        assert_eq!(item_geometry(false, 1000.0), (40.0, 8.0, 12.0));
        assert_eq!(item_geometry(true, 1000.0), (48.0, 12.0, 12.0));
        assert!(dropdown_z(true) > FULLSCREEN_LAYER_Z);
        assert!(dropdown_z(false) < FULLSCREEN_LAYER_Z);
        assert!(!dropdown_transition(true));
    }
}

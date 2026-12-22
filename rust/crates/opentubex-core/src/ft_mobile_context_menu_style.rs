//! The stylesheet geometry of `FtMobileContextMenu.css`
//! (`src/renderer/components/FtMobileContextMenu/FtMobileContextMenu.css`),
//! the mobile link actions sheet: action rows and the Material 3
//! connected quick-action button groups.
//!
//! Caller boundary: Vue rendering, the sheet itself
//! (`FtBottomSheet`), the actions and their checked or disabled
//! state, and the theme custom properties
//! (`--safe-area-inset-inline-start`, `--safe-area-inset-inline-end`,
//! `--shape-corner-medium`, `--secondary-text-color`,
//! `--tertiary-text-color`, `--primary-color`,
//! `--primary-text-color`, `--card-bg-color`,
//! `--selected-container-color`, `--on-selected-container-color`,
//! `--side-nav-hover-color`, `--border-color`, `--ui-roundness`,
//! and `--motion-fast-effects`) stay with the caller. There is
//! no JavaScript unit test for this stylesheet, so the tests
//! below follow its rules. Preserved quirks: the scroll area
//! bleeds 16px into the sheet padding on both sides and pads
//! back, quick-action hover only applies where hover is real
//! (touch WebViews emulate it under the opening sheet), and a
//! disabled action stays visible, dimmed to 0.7 opacity.

/// Gap between sheet children and between action rows.
pub const SHEET_GAP_PX: f64 = 4.0;
/// Sheet inline padding floor: `max(16px, var(--safe-area-...))`
/// on each side.
pub const SHEET_PADDING_INLINE_MIN_PX: f64 = 16.0;
/// The scroll area's negative inline margin and matching
/// padding, bleeding into the sheet padding.
pub const SCROLL_BLEED_PX: f64 = 16.0;
/// Action title padding.
pub const TITLE_PADDING_PX: f64 = 8.0;
/// Action row: a 24px icon column, a flexible label, and an
/// auto trailing column, 16px gaps, at least 48px tall, 12px
/// padding.
pub const ACTION_ICON_COLUMN_PX: f64 = 24.0;
pub const ACTION_GAP_PX: f64 = 16.0;
pub const ACTION_MIN_BLOCK_PX: f64 = 48.0;
pub const ACTION_PADDING_PX: f64 = 12.0;
/// Action image size, square; round images clip to a circle.
pub const ACTION_IMAGE_PX: f64 = 24.0;
/// Detail line size relative to the row font: `0.875em`.
pub const DETAIL_FONT_EM: f64 = 0.875;
/// Opacity of a disabled action.
pub const DISABLED_OPACITY: f64 = 0.7;
/// Quick-action groups: 8px between groups and rows, 4px above
/// and 16px below, a 1px divider under, 4px margin after.
pub const QUICK_GROUPS_GAP_PX: f64 = 8.0;
pub const QUICK_GROUPS_PADDING_BLOCK_START_PX: f64 = 4.0;
pub const QUICK_GROUPS_PADDING_BLOCK_END_PX: f64 = 16.0;
pub const QUICK_GROUPS_BORDER_PX: f64 = 1.0;
pub const QUICK_GROUPS_MARGIN_BLOCK_END_PX: f64 = 4.0;
/// Share of the primary color mixed into the card background of
/// a quick-action button: `color-mix(in srgb,
/// var(--primary-color) 16%, var(--card-bg-color))`. A checked
/// button takes the selected container colors instead.
pub const QUICK_CONTAINER_PRIMARY_MIX: f64 = 0.16;
/// Quick-action corner radii before the roundness factor: outer
/// ends `calc(28px * var(--ui-roundness))`, inner corners
/// `calc(8px * var(--ui-roundness))`.
pub const QUICK_OUTER_RADIUS_BASE_PX: f64 = 28.0;
pub const QUICK_INNER_RADIUS_BASE_PX: f64 = 8.0;
/// Gap between connected quick-action buttons.
pub const QUICK_ROW_GAP_PX: f64 = 2.0;
/// Quick-action button: touch-sized but a row of four still fits
/// very narrow sheets, `min-inline-size: min(48px, calc((100% -
/// 6px) / 4))`, at least 56px tall, 8px block and 4px inline
/// padding, 2px between icon and label.
pub const QUICK_MIN_INLINE_PX: f64 = 48.0;
pub const QUICK_MIN_BLOCK_PX: f64 = 56.0;
pub const QUICK_PADDING_BLOCK_PX: f64 = 8.0;
pub const QUICK_PADDING_INLINE_PX: f64 = 4.0;
pub const QUICK_CONTENT_GAP_PX: f64 = 2.0;
/// Share of the foreground mixed into the container on hover
/// (real hover only) and while pressed.
pub const QUICK_HOVER_FOREGROUND_MIX: f64 = 0.08;
pub const QUICK_ACTIVE_FOREGROUND_MIX: f64 = 0.12;
/// Quick-action icon size.
pub const QUICK_ICON_PX: f64 = 20.0;
/// Quick-action label: at most 12em wide and three lines of
/// 14px/20px text, so a long name does not squeeze its
/// neighbors.
pub const QUICK_LABEL_MAX_INLINE_EM: f64 = 12.0;
pub const QUICK_LABEL_MAX_LINES: u32 = 3;
pub const QUICK_LABEL_FONT_PX: f64 = 14.0;
pub const QUICK_LABEL_LINE_HEIGHT_PX: f64 = 20.0;
pub const QUICK_LABEL_FONT_WEIGHT: u32 = 500;
/// Separator between action sections: 1px, 8px block and 12px
/// inline margins.
pub const SEPARATOR_BLOCK_PX: f64 = 1.0;
pub const SEPARATOR_MARGIN_BLOCK_PX: f64 = 8.0;
pub const SEPARATOR_MARGIN_INLINE_PX: f64 = 12.0;
/// Submenu arrow size; it flips 180 degrees in RTL.
pub const SUBMENU_ARROW_PX: f64 = 24.0;

/// One side's sheet inline padding: the safe-area inset, at
/// least 16px.
pub fn sheet_padding_inline_px(safe_area_inset_px: f64) -> f64 {
    SHEET_PADDING_INLINE_MIN_PX.max(safe_area_inset_px)
}

/// An action row's label column inline size: the row minus its
/// padding, the icon column, the trailing column, and the two
/// 16px gaps, never below zero (`minmax(0, 1fr)`).
pub fn action_label_inline_px(row_inline_px: f64, trailing_inline_px: f64) -> f64 {
    (row_inline_px
        - 2.0 * ACTION_PADDING_PX
        - ACTION_ICON_COLUMN_PX
        - trailing_inline_px
        - 2.0 * ACTION_GAP_PX)
        .max(0.0)
}

/// A quick-action button's minimum inline size in a row of the
/// given inline size: 48px, or a quarter of the row minus the
/// three 2px gaps when that is smaller.
pub fn quick_min_inline_px(row_inline_px: f64) -> f64 {
    QUICK_MIN_INLINE_PX.min((row_inline_px - 3.0 * QUICK_ROW_GAP_PX) / 4.0)
}

/// One quick-action button's inline size: buttons share the row
/// equally (`flex: 1 1 auto` over equal content aside), the 2px
/// gaps coming off first.
pub fn quick_button_inline_px(row_inline_px: f64, buttons: u32) -> f64 {
    if buttons == 0 {
        return 0.0;
    }
    (row_inline_px - QUICK_ROW_GAP_PX * (buttons - 1) as f64) / buttons as f64
}

/// A quick-action button's start and end corner radii: the first
/// button rounds its start corners at the outer radius, the
/// last its end corners, everything else the inner radius. A
/// lone button rounds both ends.
pub fn quick_radii_px(index: u32, buttons: u32, ui_roundness: f64) -> (f64, f64) {
    let outer = QUICK_OUTER_RADIUS_BASE_PX * ui_roundness;
    let inner = QUICK_INNER_RADIUS_BASE_PX * ui_roundness;
    (
        if index == 0 { outer } else { inner },
        if index + 1 >= buttons { outer } else { inner },
    )
}

/// Share of the foreground mixed into a quick-action container,
/// or `None` at rest. Hover counts only where hover is real;
/// disabled buttons never tint.
pub fn quick_background_mix(
    hover: bool,
    hover_capable: bool,
    active: bool,
    disabled: bool,
) -> Option<f64> {
    if disabled {
        None
    } else if active {
        Some(QUICK_ACTIVE_FOREGROUND_MIX)
    } else if hover && hover_capable {
        Some(QUICK_HOVER_FOREGROUND_MIX)
    } else {
        None
    }
}

/// The quick-action label's maximum block size: three 20px
/// lines.
pub fn quick_label_max_block_px() -> f64 {
    QUICK_LABEL_MAX_LINES as f64 * QUICK_LABEL_LINE_HEIGHT_PX
}

/// The submenu arrow's rotation: flipped in RTL.
pub fn submenu_arrow_deg(rtl: bool) -> f64 {
    if rtl {
        180.0
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sheet_padding_floors_at_16() {
        assert_eq!(sheet_padding_inline_px(0.0), 16.0);
        assert_eq!(sheet_padding_inline_px(24.0), 24.0);
    }

    #[test]
    fn action_label_takes_what_is_left() {
        // 360px row, 24px trailing check: 360 - 24 - 24 - 24 - 32.
        assert_eq!(action_label_inline_px(360.0, 24.0), 256.0);
        assert_eq!(action_label_inline_px(60.0, 24.0), 0.0);
    }

    #[test]
    fn quick_buttons_fit_narrow_sheets() {
        assert_eq!(quick_min_inline_px(400.0), 48.0);
        // (150 - 6) / 4 = 36 on a very narrow sheet.
        assert_eq!(quick_min_inline_px(150.0), 36.0);
        assert_eq!(quick_button_inline_px(406.0, 4), 100.0);
        assert_eq!(quick_button_inline_px(406.0, 0), 0.0);
    }

    #[test]
    fn quick_radii_round_the_outer_ends() {
        assert_eq!(quick_radii_px(0, 4, 1.0), (28.0, 8.0));
        assert_eq!(quick_radii_px(1, 4, 1.0), (8.0, 8.0));
        assert_eq!(quick_radii_px(3, 4, 1.0), (8.0, 28.0));
        assert_eq!(quick_radii_px(0, 1, 0.5), (14.0, 14.0));
    }

    #[test]
    fn quick_mix_needs_real_hover() {
        assert_eq!(quick_background_mix(true, false, false, false), None);
        assert_eq!(quick_background_mix(true, true, false, false), Some(0.08));
        assert_eq!(quick_background_mix(false, false, true, false), Some(0.12));
        assert_eq!(quick_background_mix(true, true, true, true), None);
    }

    #[test]
    fn label_cap_and_arrow() {
        assert_eq!(quick_label_max_block_px(), 60.0);
        assert_eq!(submenu_arrow_deg(false), 0.0);
        assert_eq!(submenu_arrow_deg(true), 180.0);
    }
}

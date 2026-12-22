//! The stylesheet layout of `CapacitorTabActionsMenu.css`
//! (`src/renderer/components/TabBar/CapacitorTabActionsMenu.css`),
//! the tab actions sheet on Capacitor phones and tablets.
//!
//! Caller boundary: Vue rendering, the sheet itself (rendered by
//! FtBottomSheet), the actions and their disabled state, and the
//! theme tokens (`--shape-corner-medium`, `--shape-corner-small`,
//! `--side-nav-hover-color`, `--motion-fast-effects`,
//! `--motion-fast-spatial`, `--error-color`) stay with the
//! caller. There is no JavaScript unit test for this stylesheet,
//! so the tests below follow its rules. Preserved quirks: on
//! phones the backdrop is absolute inside the tab switcher at
//! z-index 3, hover only highlights on hover-capable devices
//! (touch WebViews emulate hover under the opening finger),
//! disabled buttons never highlight in any state, and the action
//! list bleeds into the sheet padding with a negative margin.

/// Phone backdrop stacking, inside the tab switcher.
pub const PHONE_BACKDROP_Z_INDEX: i32 = 3;
/// Sheet gap and inline padding.
pub const SHEET_GAP_PX: f64 = 4.0;
pub const SHEET_PADDING_INLINE_PX: f64 = 16.0;
/// Action list bleed: `-16px` margin, `16px` padding back.
pub const LIST_MARGIN_INLINE_PX: f64 = -16.0;
pub const LIST_PADDING_INLINE_PX: f64 = 16.0;
/// Heading padding.
pub const HEADING_PADDING_PX: f64 = 8.0;
/// Button grid: 24px icon column, gap, minimum height, padding.
pub const BUTTON_ICON_COLUMN_PX: f64 = 24.0;
pub const BUTTON_GAP_PX: f64 = 16.0;
pub const BUTTON_MIN_BLOCK_PX: f64 = 48.0;
pub const BUTTON_PADDING_PX: f64 = 12.0;
/// Disabled button opacity.
pub const DISABLED_OPACITY: f64 = 0.45;
/// Danger action color fallback when `--error-color` is unset.
pub const DANGER_COLOR_FALLBACK: &str = "#d84f4f";
/// Gaps inside the action content and header.
pub const CONTENT_GAP_PX: f64 = 4.0;
pub const HEADER_GAP_PX: f64 = 8.0;

/// Whether a button shows the hover-color background: active or
/// focus-visible always, hover only on hover-capable devices,
/// and never while disabled.
pub fn button_highlighted(
    disabled: bool,
    hover: bool,
    hover_capable: bool,
    active: bool,
    focus_visible: bool,
) -> bool {
    !disabled && (active || focus_visible || (hover && hover_capable))
}

/// A button's corner token: small while pressed and enabled,
/// medium otherwise.
pub fn button_radius_token(disabled: bool, active: bool) -> &'static str {
    if active && !disabled {
        "--shape-corner-small"
    } else {
        "--shape-corner-medium"
    }
}

/// A button's opacity and cursor.
pub fn button_opacity(disabled: bool) -> f64 {
    if disabled {
        DISABLED_OPACITY
    } else {
        1.0
    }
}

pub fn button_cursor(disabled: bool) -> &'static str {
    if disabled {
        "not-allowed"
    } else {
        "auto"
    }
}

/// The label column of a button: the button width minus padding,
/// the icon column and the gap, and for a submenu trigger also
/// the trailing 24px column and its gap. Never below zero
/// (`minmax(0, 1fr)`).
pub fn label_column_px(button_inline_px: f64, submenu_trigger: bool) -> f64 {
    let mut used = 2.0 * BUTTON_PADDING_PX + BUTTON_ICON_COLUMN_PX + BUTTON_GAP_PX;
    if submenu_trigger {
        used += BUTTON_ICON_COLUMN_PX + BUTTON_GAP_PX;
    }
    (button_inline_px - used).max(0.0)
}

/// The action list's content inline size: the bleed margin and
/// the padding cancel out, leaving the sheet's content width.
pub fn list_content_inline_px(sheet_inline_px: f64) -> f64 {
    sheet_inline_px
        - 2.0 * SHEET_PADDING_INLINE_PX
        - 2.0 * LIST_MARGIN_INLINE_PX
        - 2.0 * LIST_PADDING_INLINE_PX
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn highlight_needs_state_and_never_disabled() {
        assert!(button_highlighted(false, false, false, true, false));
        assert!(button_highlighted(false, false, false, false, true));
        assert!(button_highlighted(false, true, true, false, false));
        assert!(!button_highlighted(false, true, false, false, false));
        assert!(!button_highlighted(false, false, true, false, false));
        assert!(!button_highlighted(true, true, true, true, true));
    }

    #[test]
    fn radius_shrinks_only_while_pressed_and_enabled() {
        assert_eq!(button_radius_token(false, true), "--shape-corner-small");
        assert_eq!(button_radius_token(true, true), "--shape-corner-medium");
        assert_eq!(button_radius_token(false, false), "--shape-corner-medium");
    }

    #[test]
    fn disabled_button_dims_and_forbids() {
        assert_eq!(button_opacity(true), 0.45);
        assert_eq!(button_opacity(false), 1.0);
        assert_eq!(button_cursor(true), "not-allowed");
        assert_eq!(button_cursor(false), "auto");
        assert_eq!(DANGER_COLOR_FALLBACK, "#d84f4f");
        assert_eq!(PHONE_BACKDROP_Z_INDEX, 3);
    }

    #[test]
    fn label_column_and_list_bleed() {
        assert_eq!(label_column_px(320.0, false), 256.0);
        assert_eq!(label_column_px(320.0, true), 216.0);
        assert_eq!(label_column_px(50.0, false), 0.0);
        assert_eq!(list_content_inline_px(360.0), 328.0);
        assert_eq!(BUTTON_MIN_BLOCK_PX, 48.0);
    }
}

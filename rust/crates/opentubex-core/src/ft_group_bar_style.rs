//! The stylesheet geometry of `FtGroupBar.css`
//! (`src/renderer/components/FtGroupBar/FtGroupBar.css`), the row
//! of group filter chips and actions that wraps as one row.
//!
//! Caller boundary: Vue rendering, tab selection and disabled
//! state, group names, the phone touch target value, and the theme
//! custom properties (`--divider-color`, `--primary-color`,
//! `--card-bg-color`, `--primary-text-color`,
//! `--secondary-text-color`, `--side-nav-hover-color`,
//! `--side-nav-hover-text-color`, `--shape-corner-small`,
//! `--shape-corner-extra-small`, `--motion-fast-effects`,
//! `--motion-fast-spatial`, `--motion-default-effects`) stay with
//! the caller. There is no JavaScript unit test for this
//! stylesheet, so the tests below follow its rules. Preserved
//! quirks: the bar isolates its stacking context in place of the
//! tab list's own; a selected chip's highlight is a 16% primary
//! mix behind it with a transparent border; and the new-group
//! chip's pressed radius has no disabled guard, unlike a tab's.

/// Chip minimum height and inline padding at rest.
pub const TAB_MIN_HEIGHT_PX: f64 = 36.0;
pub const TAB_PADDING_INLINE_PX: f64 = 14.0;
/// Fallback touch target on coarse pointers.
pub const TOUCH_TARGET_FALLBACK_PX: f64 = 48.0;
/// Gap between chips in the bar, and between group actions.
pub const BAR_GAP_PX: f64 = 4.0;
pub const ACTIONS_GAP_PX: f64 = 2.0;
/// A tab is at most `min(16rem, 100%)` wide; 16rem at a 16px root.
pub const TAB_MAX_INLINE_REM: f64 = 16.0;
/// Chip border width.
pub const TAB_BORDER_PX: f64 = 1.0;
/// Selected chip highlight: `color-mix` of 16% primary into the
/// card background.
pub const SELECTED_PRIMARY_MIX: f64 = 0.16;
/// New-group chip: icon gap, block padding, weight, line height.
pub const NEW_CHIP_GAP_PX: f64 = 8.0;
pub const NEW_CHIP_PADDING_BLOCK_PX: f64 = 8.0;
pub const NEW_CHIP_FONT_WEIGHT: u32 = 500;
pub const NEW_CHIP_LINE_HEIGHT: f64 = 1.25;
/// New-group chip focus ring.
pub const NEW_CHIP_OUTLINE_PX: f64 = 2.0;
pub const NEW_CHIP_OUTLINE_OFFSET_PX: f64 = 1.0;

/// Chip minimum height: the phone touch target (48px fallback) on
/// coarse pointers, else 36px. The new-group chip shares it.
pub fn tab_min_height_px(coarse_pointer: bool, phone_touch_target_px: Option<f64>) -> f64 {
    if coarse_pointer {
        phone_touch_target_px.unwrap_or(TOUCH_TARGET_FALLBACK_PX)
    } else {
        TAB_MIN_HEIGHT_PX
    }
}

/// Group action icon minimum size: the touch target on coarse
/// pointers, unconstrained otherwise.
pub fn action_icon_min_px(coarse_pointer: bool, phone_touch_target_px: Option<f64>) -> Option<f64> {
    if coarse_pointer {
        Some(phone_touch_target_px.unwrap_or(TOUCH_TARGET_FALLBACK_PX))
    } else {
        None
    }
}

/// Tab maximum inline size: `min(16rem, 100%)` of its container.
pub fn tab_max_inline_px(container_inline_px: f64, root_font_px: f64) -> f64 {
    (TAB_MAX_INLINE_REM * root_font_px).min(container_inline_px)
}

/// Tab corner radius token: extra-small while pressed and not
/// disabled, small otherwise.
pub fn tab_radius_token(active: bool, disabled: bool) -> &'static str {
    if active && !disabled {
        "--shape-corner-extra-small"
    } else {
        "--shape-corner-small"
    }
}

/// New-group chip corner radius token: extra-small while pressed,
/// with no disabled guard in the source rule.
pub fn new_chip_radius_token(active: bool) -> &'static str {
    if active {
        "--shape-corner-extra-small"
    } else {
        "--shape-corner-small"
    }
}

/// A selected tab's border is transparent over its highlight;
/// unselected tabs keep the divider color.
pub fn tab_border_transparent(selected: bool) -> bool {
    selected
}

/// New-group chip colors swap on hover or focus-visible.
pub fn new_chip_highlighted(hover: bool, focus_visible: bool) -> bool {
    hover || focus_visible
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chip_height_grows_to_touch_target_when_coarse() {
        assert_eq!(tab_min_height_px(false, None), 36.0);
        assert_eq!(tab_min_height_px(false, Some(56.0)), 36.0);
        assert_eq!(tab_min_height_px(true, None), 48.0);
        assert_eq!(tab_min_height_px(true, Some(56.0)), 56.0);
    }

    #[test]
    fn action_icons_only_sized_when_coarse() {
        assert_eq!(action_icon_min_px(false, None), None);
        assert_eq!(action_icon_min_px(true, None), Some(48.0));
        assert_eq!(action_icon_min_px(true, Some(52.0)), Some(52.0));
    }

    #[test]
    fn tab_width_caps_at_16rem_or_container() {
        assert_eq!(tab_max_inline_px(800.0, 16.0), 256.0);
        assert_eq!(tab_max_inline_px(200.0, 16.0), 200.0);
        assert_eq!(tab_max_inline_px(800.0, 20.0), 320.0);
    }

    #[test]
    fn radius_shrinks_while_pressed() {
        assert_eq!(tab_radius_token(true, false), "--shape-corner-extra-small");
        assert_eq!(tab_radius_token(true, true), "--shape-corner-small");
        assert_eq!(tab_radius_token(false, false), "--shape-corner-small");
        assert_eq!(new_chip_radius_token(true), "--shape-corner-extra-small");
        assert_eq!(new_chip_radius_token(false), "--shape-corner-small");
    }

    #[test]
    fn selected_border_transparent_over_highlight() {
        assert!(tab_border_transparent(true));
        assert!(!tab_border_transparent(false));
        assert_eq!(SELECTED_PRIMARY_MIX, 0.16);
    }

    #[test]
    fn new_chip_highlights_on_hover_or_focus() {
        assert!(new_chip_highlighted(true, false));
        assert!(new_chip_highlighted(false, true));
        assert!(!new_chip_highlighted(false, false));
    }
}

//! Stylesheet geometry of `phonePlayerOptions.css`
//! (`src/renderer/components/FtShakaVideoPlayer/opentubex/phonePlayerOptions.css`):
//! the phone options sheet, its tile grid, header, and touch
//! targets, inline and in fullscreen.
//!
//! Caller boundary: Shaka menu DOM, dialog open state, safe-area
//! insets, and custom properties (`--phone-touch-target`,
//! `--phone-sheet-inset-inline`, `--phone-menu-padding`) stay with
//! the caller. No JavaScript unit test covers this stylesheet;
//! tests follow its rules. Preserved quirks: a submenu stretches
//! the sheet full width after the fullscreen tile rule, and touch
//! hover leftovers are suppressed unless focus-visible.

pub const DEFAULT_TOUCH_TARGET_PX: f64 = 48.0;
pub const COARSE_TARGET_PX: f64 = 56.0;
pub const MENU_MAX_INLINE_PX: f64 = 640.0;
pub const FULLSCREEN_MENU_MAX_INLINE_PX: f64 = 880.0;
pub const TILE_MIN_INLINE_PX: f64 = 80.0;
pub const FULLSCREEN_TILE_MIN_INLINE_PX: f64 = 96.0;
pub const TILE_GAP_PX: f64 = 6.0;
pub const FULLSCREEN_TILE_GAP_PX: f64 = 8.0;
pub const TILE_MIN_BLOCK_PX: f64 = 68.0;
pub const FULLSCREEN_TILE_MIN_BLOCK_PX: f64 = 92.0;
pub const DEFAULT_MENU_PADDING_PX: f64 = 8.0;
pub const FULLSCREEN_MENU_PADDING_PX: f64 = 12.0;
pub const INLINE_PADDING_BLOCK_END_PX: f64 = 8.0;
pub const SHEET_Z_INDEX: i32 = 10;
pub const HEADER_ACTION_BLOCK_PX: f64 = 36.0;

/// The sheet renders only while its dialog is open.
pub fn sheet_visible(open: bool) -> bool {
    open
}

/// Touch target: `--phone-touch-target`, defaulting to 48px.
pub fn touch_target_px(custom: Option<f64>) -> f64 {
    custom.unwrap_or(DEFAULT_TOUCH_TARGET_PX)
}

/// Menu inline size: full width capped at 640px inline, 880px in
/// fullscreen; an open submenu stretches it to the whole sheet.
pub fn menu_inline_px(sheet_inline_px: f64, fullscreen: bool, submenu_open: bool) -> f64 {
    if submenu_open {
        sheet_inline_px
    } else if fullscreen {
        sheet_inline_px.min(FULLSCREEN_MENU_MAX_INLINE_PX)
    } else {
        sheet_inline_px.min(MENU_MAX_INLINE_PX)
    }
}

/// Tile grid minimum and gap, larger in fullscreen.
pub fn tile_grid(fullscreen: bool) -> (f64, f64) {
    if fullscreen {
        (FULLSCREEN_TILE_MIN_INLINE_PX, FULLSCREEN_TILE_GAP_PX)
    } else {
        (TILE_MIN_INLINE_PX, TILE_GAP_PX)
    }
}

/// How many auto-fit tile columns fit the menu content box.
pub fn tile_columns(content_inline_px: f64, fullscreen: bool) -> u32 {
    let (min, gap) = tile_grid(fullscreen);
    let fit = ((content_inline_px + gap) / (min + gap)).floor();
    (fit as u32).max(1)
}

/// Tile minimum block size, taller in fullscreen.
pub fn tile_min_block_px(fullscreen: bool) -> f64 {
    if fullscreen {
        FULLSCREEN_TILE_MIN_BLOCK_PX
    } else {
        TILE_MIN_BLOCK_PX
    }
}

/// Menu padding, wider in fullscreen.
pub fn menu_padding_px(fullscreen: bool) -> f64 {
    if fullscreen {
        FULLSCREEN_MENU_PADDING_PX
    } else {
        DEFAULT_MENU_PADDING_PX
    }
}

/// Sheet inline inset in fullscreen: both sides keep the larger
/// safe-area inset so content stays centered either rotation.
pub fn fullscreen_sheet_inset_px(safe_left_px: f64, safe_right_px: f64) -> f64 {
    safe_left_px.max(safe_right_px)
}

/// Sheet block padding (start, end): a touch-target row each end;
/// fullscreen adds safe insets, inline keeps only 8px below, and
/// caption actions pinned to the menu bottom take the end row.
pub fn sheet_padding_block_px(
    fullscreen: bool,
    target_px: f64,
    safe_top_px: f64,
    safe_bottom_px: f64,
    caption_actions_open: bool,
) -> (f64, f64) {
    if fullscreen {
        let end = if caption_actions_open {
            safe_bottom_px
        } else {
            target_px + safe_bottom_px
        };
        (target_px + safe_top_px, end)
    } else {
        (target_px, INLINE_PADDING_BLOCK_END_PX)
    }
}

/// Header action top inset: centered in the touch-target row,
/// below the top safe inset in fullscreen.
pub fn header_action_block_start_px(fullscreen: bool, target_px: f64, safe_top_px: f64) -> f64 {
    let centered = (target_px - HEADER_ACTION_BLOCK_PX) / 2.0;
    if fullscreen {
        safe_top_px + centered
    } else {
        centered
    }
}

/// Back-button inline padding: lines its label up with menu
/// dividers and leaves the close button's target at the end.
pub fn back_button_padding_inline_px(menu_padding_px: f64, target_px: f64) -> (f64, f64) {
    (12.0 - menu_padding_px, target_px - menu_padding_px)
}

/// Overflow and PiP buttons grow to 56px for coarse pointers and
/// in the Capacitor tab layout.
pub fn coarse_button_target_px(coarse_pointer: bool, capacitor_tabs: bool) -> Option<f64> {
    (coarse_pointer || capacitor_tabs).then_some(COARSE_TARGET_PX)
}

/// Touch can leave `:hover` on the last tapped control, so tooltip
/// pseudo-elements are suppressed without hover unless the control
/// is focus-visible.
pub fn tooltip_suppressed(hover_capable: bool, focus_visible: bool) -> bool {
    !hover_capable && !focus_visible
}

/// The open sheet's scrollbar advertises remaining content even
/// without a mouse: fully opaque and visible.
pub fn sheet_scrollbar_opacity(open: bool) -> f64 {
    if open {
        1.0
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menu_caps_and_submenu_stretch() {
        assert_eq!(menu_inline_px(500.0, false, false), 500.0);
        assert_eq!(menu_inline_px(900.0, false, false), 640.0);
        assert_eq!(menu_inline_px(900.0, true, false), 880.0);
        assert_eq!(menu_inline_px(900.0, true, true), 900.0);
        assert!(!sheet_visible(false));
    }

    #[test]
    fn tile_columns_auto_fit() {
        assert_eq!(tile_columns(80.0, false), 1);
        assert_eq!(tile_columns(166.0, false), 2);
        assert_eq!(tile_columns(640.0, false), 7);
        assert_eq!(tile_columns(880.0, true), 8);
        assert_eq!(tile_min_block_px(true), 92.0);
        assert_eq!(menu_padding_px(false), 8.0);
    }

    #[test]
    fn sheet_padding_by_mode() {
        assert_eq!(
            sheet_padding_block_px(false, 48.0, 20.0, 10.0, false),
            (48.0, 8.0)
        );
        assert_eq!(
            sheet_padding_block_px(true, 48.0, 20.0, 10.0, false),
            (68.0, 58.0)
        );
        assert_eq!(
            sheet_padding_block_px(true, 48.0, 20.0, 10.0, true),
            (68.0, 10.0)
        );
        assert_eq!(fullscreen_sheet_inset_px(44.0, 0.0), 44.0);
        assert_eq!(header_action_block_start_px(true, 48.0, 20.0), 26.0);
        assert_eq!(header_action_block_start_px(false, 48.0, 20.0), 6.0);
        assert_eq!(back_button_padding_inline_px(8.0, 48.0), (4.0, 40.0));
    }

    #[test]
    fn touch_rules() {
        assert_eq!(touch_target_px(None), 48.0);
        assert_eq!(coarse_button_target_px(true, false), Some(56.0));
        assert_eq!(coarse_button_target_px(false, false), None);
        assert!(tooltip_suppressed(false, false));
        assert!(!tooltip_suppressed(false, true));
        assert!(!tooltip_suppressed(true, false));
        assert_eq!(sheet_scrollbar_opacity(true), 1.0);
    }
}

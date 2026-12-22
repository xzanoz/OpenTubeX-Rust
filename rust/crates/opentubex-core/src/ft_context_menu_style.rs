//! `src/renderer/components/FtContextMenu/FtContextMenu.css`:
//! Material 3 context menu and submenu geometry, state layers, and
//! the touch, narrow, and TV variants.
//!
//! Caller boundary: theme and motion tokens, relative-color
//! accent derivation, pointer positioning, and rendering stay with
//! the caller. No JavaScript unit test covers this stylesheet;
//! tests follow its rules.

pub const MENU_MAX_INLINE_PX: f64 = 360.0;
pub const TV_MENU_MAX_INLINE_PX: f64 = 420.0;
pub const VIEWPORT_GUTTER_PX: f64 = 16.0;
pub const MENU_PADDING_PX: f64 = 5.0;
pub const MENU_Z: i32 = 20000;
pub const MENU_FONT_PX: f64 = 13.0;
pub const TV_MENU_FONT_PX: f64 = 18.0;
pub const MENU_LINE_HEIGHT: f64 = 1.35;
pub const CONTAINER_CARD_MIX: f64 = 0.94;
pub const STATE_LAYER_MIX: f64 = 0.08;
pub const PRESSED_LAYER_MIX: f64 = 0.12;
pub const SELECTED_TINT_MIX: f64 = 0.20;
pub const SELECTED_HOVER_TINT_MIX: f64 = 0.28;
pub const EXPAND_SCALE: (f64, f64) = (0.94, 0.8);
pub const CONTENT_FADE_HOLD_FRACTION: f64 = 0.30;
pub const ITEM_ICON_COLUMN_PX: f64 = 16.0;
pub const ITEM_GAP_PX: f64 = 7.0;
pub const ITEM_BASE_BLOCK_PX: f64 = 20.0;
pub const ITEM_DENSITY_BLOCK_PX: f64 = 8.0;
pub const ITEM_PADDING_BLOCK_FACTOR: f64 = 4.0;
pub const ITEM_PADDING_INLINE_PX: f64 = 7.0;
pub const COMPACT_MENU_INLINE_PX: f64 = 236.0;
pub const TOUCH_MENU_INLINE_PX: f64 = 280.0;
pub const TOUCH_FONT_PX: f64 = 16.0;
pub const TOUCH_ITEM_MIN_BLOCK_PX: f64 = 48.0;
pub const TOUCH_ITEM_BASE_BLOCK_PX: f64 = 32.0;
pub const TOUCH_ITEM_DENSITY_BLOCK_PX: f64 = 16.0;
pub const TOUCH_ITEM_PADDING_BLOCK_FACTOR: f64 = 12.0;
pub const TOUCH_ITEM_PADDING_INLINE_PX: f64 = 12.0;
pub const TV_ITEM_MIN_BLOCK_PX: f64 = 48.0;
pub const TV_ITEM_PADDING: (f64, f64) = (10.0, 14.0);
pub const HEADER_MARGIN_END_PX: f64 = 4.0;
pub const QUICK_ACTION_COLUMNS: u32 = 4;
pub const QUICK_ACTION_GAP_PX: f64 = 2.0;
pub const QUICK_ACTIONS_PADDING_END_PX: f64 = 4.0;
pub const PALETTE_PADDING_BLOCK_PX: f64 = 4.0;
pub const QUICK_BUTTON_MIN_BLOCK_PX: f64 = 30.0;
pub const QUICK_BUTTON_PADDING_PX: f64 = 4.0;
pub const SWATCH_PX: f64 = 14.0;
pub const DETAIL_FONT_EM: f64 = 0.875;
pub const DISABLED_OPACITY: f64 = 0.7;
pub const ITEM_ICON_FONT_PX: f64 = 14.0;
pub const CONTENT_GAP_PX: f64 = 2.0;
pub const SEPARATOR_PX: f64 = 1.0;
pub const SEPARATOR_MARGIN: (f64, f64) = (4.0, 7.0);
pub const SUBMENU_ARROW_FONT_PX: f64 = 20.0;
pub const SUBMENU_DEFAULT_OFFSET_PX: f64 = 8.0;
pub const SUBMENU_TRANSLATE_PX: f64 = 4.0;
pub const SUBMENU_SCALE: f64 = 0.98;
pub const SUBMENU_HIDE_DELAY_MS: u32 = 150;
pub const SUBMENU_BRIDGE_PX: f64 = 48.0;
pub const NARROW_SUBMENU_MAX_WIDTH_PX: f64 = 600.0;
pub const NARROW_SUBMENU_PADDING_START_PX: f64 = 12.0;
pub const FOCUS_OUTLINE_PX: f64 = 2.0;
pub const FOCUS_OUTLINE_OFFSET_PX: f64 = -2.0;
pub const HOT_PINK_STATE_MIX: f64 = 0.08;
pub const HOT_PINK_PRESSED_MIX: f64 = 0.12;

/// Menu maximum inline size: `min(360px, 100vi - 16px)`, wider on TV.
pub fn menu_max_inline_px(viewport_inline_px: f64, tv_layout: bool) -> f64 {
    let cap = if tv_layout {
        TV_MENU_MAX_INLINE_PX
    } else {
        MENU_MAX_INLINE_PX
    };
    cap.min(viewport_inline_px - VIEWPORT_GUTTER_PX)
}

/// Menu maximum block size: `100vb - 16px`.
pub fn menu_max_block_px(viewport_block_px: f64) -> f64 {
    viewport_block_px - VIEWPORT_GUTTER_PX
}

pub fn menu_font_px(tv_layout: bool) -> f64 {
    if tv_layout {
        TV_MENU_FONT_PX
    } else {
        MENU_FONT_PX
    }
}

/// Item minimum block size and padding (block, inline) for the UI
/// density. TV wins over touch; both keep a 48px floor.
pub fn item_geometry(density: f64, coarse_pointer: bool, tv_layout: bool) -> (f64, f64, f64) {
    if tv_layout {
        (TV_ITEM_MIN_BLOCK_PX, TV_ITEM_PADDING.0, TV_ITEM_PADDING.1)
    } else if coarse_pointer {
        (
            TOUCH_ITEM_MIN_BLOCK_PX
                .max(TOUCH_ITEM_BASE_BLOCK_PX + TOUCH_ITEM_DENSITY_BLOCK_PX * density),
            TOUCH_ITEM_PADDING_BLOCK_FACTOR * density,
            TOUCH_ITEM_PADDING_INLINE_PX,
        )
    } else {
        (
            ITEM_BASE_BLOCK_PX + ITEM_DENSITY_BLOCK_PX * density,
            ITEM_PADDING_BLOCK_FACTOR * density,
            ITEM_PADDING_INLINE_PX,
        )
    }
}

/// Fixed menu width for compact/video menus; a video menu listing
/// channel details sizes to content, returned as `None`.
pub fn fixed_menu_inline_px(
    coarse_pointer: bool,
    video_menu: bool,
    has_detail: bool,
) -> Option<f64> {
    if video_menu && has_detail {
        None
    } else if coarse_pointer {
        Some(TOUCH_MENU_INLINE_PX)
    } else {
        Some(COMPACT_MENU_INLINE_PX)
    }
}

/// One quick-action or palette cell: four columns, 2px gaps.
pub fn quick_action_cell_px(menu_inline_px: f64) -> f64 {
    let columns = f64::from(QUICK_ACTION_COLUMNS);
    (menu_inline_px - 2.0 * MENU_PADDING_PX - (columns - 1.0) * QUICK_ACTION_GAP_PX) / columns
}

/// Submenu resting transform: shifted toward its parent and scaled
/// down; opening toward the start flips the shift.
pub fn submenu_resting_translate_px(opens_start: bool) -> f64 {
    if opens_start {
        SUBMENU_TRANSLATE_PX
    } else {
        -SUBMENU_TRANSLATE_PX
    }
}

/// Submenu visibility: shown on hover or focus-within, never while
/// the parent menu is closing.
pub fn submenu_visible(hover: bool, focus_within: bool, closing: bool) -> bool {
    (hover || focus_within) && !closing
}

/// Narrow video menus inline the submenu instead of flying out.
pub fn submenu_inlined(width_px: f64, video_menu: bool) -> bool {
    video_menu && width_px <= NARROW_SUBMENU_MAX_WIDTH_PX
}

/// Content fade: invisible through the first 30% of the animation.
pub fn content_opacity(progress: f64) -> f64 {
    if progress <= CONTENT_FADE_HOLD_FRACTION {
        0.0
    } else {
        ((progress - CONTENT_FADE_HOLD_FRACTION) / (1.0 - CONTENT_FADE_HOLD_FRACTION)).min(1.0)
    }
}

/// Named tab colors.
pub fn tab_color(name: &str) -> Option<&'static str> {
    Some(match name {
        "red" => "#e53935",
        "orange" => "#fb8c00",
        "yellow" => "#fdd835",
        "green" => "#43a047",
        "blue" => "#1e88e5",
        "purple" => "#8e24aa",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menu_caps() {
        assert_eq!(menu_max_inline_px(1000.0, false), 360.0);
        assert_eq!(menu_max_inline_px(300.0, false), 284.0);
        assert_eq!(menu_max_inline_px(1000.0, true), 420.0);
        assert_eq!(menu_max_block_px(800.0), 784.0);
        assert_eq!(menu_font_px(true), 18.0);
    }

    #[test]
    fn item_density_math() {
        assert_eq!(item_geometry(1.0, false, false), (28.0, 4.0, 7.0));
        assert_eq!(item_geometry(0.5, false, false), (24.0, 2.0, 7.0));
        assert_eq!(item_geometry(1.0, true, false), (48.0, 12.0, 12.0));
        assert_eq!(item_geometry(2.0, true, false), (64.0, 24.0, 12.0));
        assert_eq!(item_geometry(1.0, true, true), (48.0, 10.0, 14.0));
    }

    #[test]
    fn fixed_widths_and_cells() {
        assert_eq!(fixed_menu_inline_px(false, true, false), Some(236.0));
        assert_eq!(fixed_menu_inline_px(true, false, false), Some(280.0));
        assert_eq!(fixed_menu_inline_px(true, true, true), None);
        assert_eq!(quick_action_cell_px(236.0), 55.0);
    }

    #[test]
    fn submenu_and_fade() {
        assert_eq!(submenu_resting_translate_px(false), -4.0);
        assert_eq!(submenu_resting_translate_px(true), 4.0);
        assert!(submenu_visible(true, false, false));
        assert!(!submenu_visible(true, false, true));
        assert!(submenu_inlined(600.0, true));
        assert!(!submenu_inlined(601.0, true));
        assert_eq!(content_opacity(0.3), 0.0);
        assert_eq!(content_opacity(1.0), 1.0);
        assert_eq!(tab_color("blue"), Some("#1e88e5"));
        assert_eq!(tab_color("pink"), None);
    }
}

//! The stylesheet geometry of `panelMenu.css`
//! (`src/renderer/helpers/panelMenu.css`), the shared dropdown look
//! for the comments, transcript, and live chat panel headers: the
//! menu shell, its grid items, and the fullscreen glass variant.
//!
//! Caller boundary: Vue rendering, menu positioning (each panel
//! positions its own), selection/disabled state, and the theme
//! custom properties stay with the caller. There is no JavaScript
//! unit test for this stylesheet, so the tests below follow its
//! rules. Preserved quirk: a selected item keeps the selected text
//! color on hover (its rule comes after the hover rule) while only
//! its background deepens.

/// Menu padding on every side; the menu is border-box.
pub const MENU_PADDING_PX: f64 = 6.0;
/// Menu border width.
pub const MENU_BORDER_PX: f64 = 1.0;
/// Menu font size, in rem; weight and letter spacing reset to
/// normal so panel header styling does not leak in.
pub const MENU_FONT_SIZE_REM: f64 = 1.0;
/// Card color share in the menu background mix
/// (`color-mix(in srgb, var(--card-bg-color) 96%, var(--bg-color))`).
pub const MENU_BG_CARD_SHARE: f64 = 0.96;
/// Border color share in the menu border mix (the rest transparent).
pub const MENU_BORDER_SHARE: f64 = 0.55;
/// Drop shadow shared by both variants: `0 8px 24px`.
pub const SHADOW_OFFSET_Y_PX: f64 = 8.0;
pub const SHADOW_BLUR_PX: f64 = 24.0;
/// Shadow black alpha, normal and fullscreen glass.
pub const SHADOW_ALPHA: f64 = 0.28;
pub const FULLSCREEN_SHADOW_ALPHA: f64 = 0.40;
/// Fullscreen border white alpha (`rgb(255 255 255 / 12%)`).
pub const FULLSCREEN_BORDER_ALPHA: f64 = 0.12;
/// Fullscreen backdrop filter: `blur(14px) saturate(1.05)`.
pub const FULLSCREEN_BLUR_PX: f64 = 14.0;
pub const FULLSCREEN_SATURATE: f64 = 1.05;

/// Item grid columns: icon, label (`minmax(0, 1fr)`), trailing mark.
pub const ITEM_ICON_COLUMN_PX: f64 = 24.0;
pub const ITEM_TRAILING_COLUMN_PX: f64 = 14.0;
/// Gap between the item's columns.
pub const ITEM_GAP_PX: f64 = 10.0;
/// Item minimum block size; the item is border-box at full width.
pub const ITEM_MIN_BLOCK_PX: f64 = 40.0;
/// Item padding, block and inline.
pub const ITEM_PADDING_BLOCK_PX: f64 = 8.0;
pub const ITEM_PADDING_INLINE_PX: f64 = 10.0;
/// Disabled item opacity; its cursor returns to default.
pub const ITEM_DISABLED_OPACITY: f64 = 0.5;
/// Icon box inline size, centered in its column by grid.
pub const ICON_INLINE_PX: f64 = 24.0;

/// The menu's content inline size at a given menu width: border-box,
/// so both borders and both paddings come off the width.
pub fn menu_content_inline_px(menu_inline_px: f64) -> f64 {
    menu_inline_px - 2.0 * (MENU_BORDER_PX + MENU_PADDING_PX)
}

/// The label column's inline size: the item content minus the fixed
/// icon and trailing columns and both gaps. The label is
/// `minmax(0, 1fr)`, so it can shrink to nothing.
pub fn item_label_inline_px(menu_inline_px: f64) -> f64 {
    let item_content = menu_content_inline_px(menu_inline_px) - 2.0 * ITEM_PADDING_INLINE_PX;
    (item_content - ITEM_ICON_COLUMN_PX - ITEM_TRAILING_COLUMN_PX - 2.0 * ITEM_GAP_PX).max(0.0)
}

/// The item's block size for a given content height: the content
/// plus both block paddings, floored at the minimum.
pub fn item_block_px(content_block_px: f64) -> f64 {
    (content_block_px + 2.0 * ITEM_PADDING_BLOCK_PX).max(ITEM_MIN_BLOCK_PX)
}

/// The shadow alpha for the menu variant: fullscreen docks are
/// translucent glass over the video, and so are their menus.
pub fn shadow_alpha(fullscreen_dock: bool) -> f64 {
    if fullscreen_dock {
        FULLSCREEN_SHADOW_ALPHA
    } else {
        SHADOW_ALPHA
    }
}

/// The item's (text, background) theme tokens for its state.
/// Disabled items never take the hover colors; a selected item
/// keeps the selected text color on hover and only deepens its
/// background.
pub fn item_colors(
    disabled: bool,
    selected: bool,
    hover_or_focus: bool,
) -> (&'static str, &'static str) {
    let interactive = !disabled && hover_or_focus;
    match (selected, interactive) {
        (true, true) => (
            "--on-selected-container-color",
            "--selected-container-hover-color",
        ),
        (true, false) => (
            "--on-selected-container-color",
            "--selected-container-color",
        ),
        (false, true) => ("--side-nav-hover-text-color", "--side-nav-hover-color"),
        (false, false) => ("inherit", "transparent"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menu_content_loses_borders_and_padding() {
        assert_eq!(menu_content_inline_px(240.0), 226.0);
        assert_eq!(menu_content_inline_px(14.0), 0.0);
    }

    #[test]
    fn label_column_takes_what_fixed_columns_leave() {
        assert_eq!(item_label_inline_px(240.0), 148.0);
        assert_eq!(item_label_inline_px(80.0), 0.0);
    }

    #[test]
    fn item_block_floors_at_the_minimum() {
        assert_eq!(item_block_px(20.0), 40.0);
        assert_eq!(item_block_px(30.0), 46.0);
    }

    #[test]
    fn fullscreen_shadow_is_darker() {
        assert_eq!(shadow_alpha(false), 0.28);
        assert_eq!(shadow_alpha(true), 0.40);
    }

    #[test]
    fn item_colors_follow_state_precedence() {
        assert_eq!(item_colors(false, false, false), ("inherit", "transparent"));
        assert_eq!(
            item_colors(false, false, true),
            ("--side-nav-hover-text-color", "--side-nav-hover-color")
        );
        assert_eq!(
            item_colors(false, true, true),
            (
                "--on-selected-container-color",
                "--selected-container-hover-color"
            )
        );
        assert_eq!(item_colors(true, false, true), ("inherit", "transparent"));
    }
}

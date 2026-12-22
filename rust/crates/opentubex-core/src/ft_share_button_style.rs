//! The stylesheet geometry of `FtShareButton.css`
//! (`src/renderer/components/FtShareButton/FtShareButton.css`),
//! the share menu with its timestamp row and link sections.
//!
//! Caller boundary: Vue rendering, the menu/dialog positioning,
//! and the theme custom properties (`--border-color`,
//! `--secondary-text-color`, `--side-nav-hover-color`,
//! `--side-nav-hover-text-color`, `--shape-corner-medium`,
//! `--shape-corner-extra-small`, `--motion-fast-effects`,
//! `--motion-fast-spatial`) stay with the caller. There is no
//! JavaScript unit test for this stylesheet, so the tests below
//! follow its rules. Preserved quirks: labels keep one line
//! while the menu fits (`inline-size: max-content`) and wrap
//! once the compact dialog caps its width, the minimum width is
//! `min(272px, calc(100vi - 26px))`, and below 450px the two
//! link sections stack with the divider turned horizontal.

/// Menu padding on all sides.
pub const MENU_PADDING_PX: f64 = 4.0;
/// The menu's minimum inline size before the viewport cap.
pub const MENU_MIN_INLINE_PX: f64 = 272.0;
/// Viewport room the minimum width leaves: `100vi - 26px`.
pub const MENU_VIEWPORT_ROOM_PX: f64 = 26.0;
/// Share of the border color in every divider and the timestamp
/// rule: `color-mix(in srgb, var(--border-color) 45%, transparent)`.
pub const DIVIDER_BORDER_MIX: f64 = 0.45;
/// Timestamp row: 6px gap, 4px below, 2px/6px block padding,
/// 12px inline-start padding and none at the end.
pub const TIMESTAMP_GAP_PX: f64 = 6.0;
pub const TIMESTAMP_MARGIN_BLOCK_END_PX: f64 = 4.0;
pub const TIMESTAMP_PADDING_BLOCK_PX: (f64, f64) = (2.0, 6.0);
pub const TIMESTAMP_PADDING_INLINE_PX: (f64, f64) = (12.0, 0.0);
/// Gap between actions inside a section.
pub const SECTION_GAP_PX: f64 = 2.0;
/// Section header: at least 32px tall, 12px inline padding,
/// 13px semibold text, 4px gap.
pub const SECTION_HEADER_MIN_BLOCK_PX: f64 = 32.0;
pub const SECTION_HEADER_PADDING_INLINE_PX: f64 = 12.0;
pub const SECTION_HEADER_FONT_SIZE_PX: f64 = 13.0;
pub const SECTION_HEADER_GAP_PX: f64 = 4.0;
/// The vertical divider between sections: 1px wide, 8px block
/// and 4px inline margins.
pub const SECTION_DIVIDER_INLINE_PX: f64 = 1.0;
pub const SECTION_DIVIDER_MARGIN_BLOCK_PX: f64 = 8.0;
pub const SECTION_DIVIDER_MARGIN_INLINE_PX: f64 = 4.0;
/// The horizontal divider between action groups: 1px tall, 4px
/// block and 12px inline margins.
pub const ACTION_DIVIDER_BLOCK_PX: f64 = 1.0;
pub const ACTION_DIVIDER_MARGIN_BLOCK_PX: f64 = 4.0;
pub const ACTION_DIVIDER_MARGIN_INLINE_PX: f64 = 12.0;
/// An action row: at least 40px tall, 8px block and 12px inline
/// padding, 12px gap, an 18px icon slot at 16px font size.
pub const ACTION_MIN_BLOCK_PX: f64 = 40.0;
pub const ACTION_PADDING_BLOCK_PX: f64 = 8.0;
pub const ACTION_PADDING_INLINE_PX: f64 = 12.0;
pub const ACTION_GAP_PX: f64 = 12.0;
pub const ACTION_ICON_INLINE_PX: f64 = 18.0;
pub const ACTION_ICON_FONT_SIZE_PX: f64 = 16.0;
/// Logo sizes: YouTube 14px tall with auto width, Invidious an
/// 18px square.
pub const YOUTUBE_LOGO_BLOCK_PX: f64 = 14.0;
pub const INVIDIOUS_LOGO_PX: f64 = 18.0;
/// At or below this width the link sections stack vertically.
pub const STACKED_MAX_WIDTH_PX: f64 = 450.0;

/// The menu's minimum inline size in a viewport: 272px, or the
/// viewport minus 26px when that is narrower.
pub fn menu_min_inline_px(viewport_inline_px: f64) -> f64 {
    MENU_MIN_INLINE_PX.min(viewport_inline_px - MENU_VIEWPORT_ROOM_PX)
}

/// Whether the link sections stack (column) instead of sitting
/// side by side (row).
pub fn sections_stacked(viewport_width_px: f64) -> bool {
    viewport_width_px <= STACKED_MAX_WIDTH_PX
}

/// The section divider's size `(inline, block)`; stacked, it
/// turns horizontal: auto inline size (modeled as the given
/// container width) and 1px block. `None` block means it
/// stretches with the row.
pub fn section_divider_size_px(
    viewport_width_px: f64,
    container_inline_px: f64,
) -> (f64, Option<f64>) {
    if sections_stacked(viewport_width_px) {
        (container_inline_px, Some(1.0))
    } else {
        (SECTION_DIVIDER_INLINE_PX, None)
    }
}

/// The section divider's margins `(block, inline)`, swapping
/// axes when stacked.
pub fn section_divider_margins_px(viewport_width_px: f64) -> (f64, f64) {
    if sections_stacked(viewport_width_px) {
        (4.0, 12.0)
    } else {
        (
            SECTION_DIVIDER_MARGIN_BLOCK_PX,
            SECTION_DIVIDER_MARGIN_INLINE_PX,
        )
    }
}

/// An action row's block size for a content height: padding
/// added, never below the 40px minimum.
pub fn action_block_px(content_block_px: f64) -> f64 {
    (content_block_px + 2.0 * ACTION_PADDING_BLOCK_PX).max(ACTION_MIN_BLOCK_PX)
}

/// An action's corner radius token: extra-small while pressed,
/// medium otherwise.
pub fn action_radius_token(active: bool) -> &'static str {
    if active {
        "--shape-corner-extra-small"
    } else {
        "--shape-corner-medium"
    }
}

/// Whether an action shows the hover colors: pointer hover or
/// keyboard focus, the icon inheriting the text color then.
pub fn action_highlighted(hover: bool, focus_visible: bool) -> bool {
    hover || focus_visible
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menu_minimum_caps_at_the_viewport_minus_room() {
        assert_eq!(menu_min_inline_px(800.0), 272.0);
        assert_eq!(menu_min_inline_px(298.0), 272.0);
        assert_eq!(menu_min_inline_px(300.0), 272.0);
        assert_eq!(menu_min_inline_px(200.0), 174.0);
    }

    #[test]
    fn sections_stack_at_and_below_450px() {
        assert!(sections_stacked(450.0));
        assert!(!sections_stacked(451.0));
        assert_eq!(section_divider_size_px(451.0, 300.0), (1.0, None));
        assert_eq!(section_divider_size_px(450.0, 300.0), (300.0, Some(1.0)));
        assert_eq!(section_divider_margins_px(451.0), (8.0, 4.0));
        assert_eq!(section_divider_margins_px(450.0), (4.0, 12.0));
    }

    #[test]
    fn action_rows_keep_their_minimum_height() {
        assert_eq!(action_block_px(16.0), 40.0);
        assert_eq!(action_block_px(30.0), 46.0);
    }

    #[test]
    fn pressed_action_shrinks_its_radius() {
        assert_eq!(action_radius_token(true), "--shape-corner-extra-small");
        assert_eq!(action_radius_token(false), "--shape-corner-medium");
    }

    #[test]
    fn hover_or_focus_highlights_an_action() {
        assert!(action_highlighted(true, false));
        assert!(action_highlighted(false, true));
        assert!(!action_highlighted(false, false));
    }
}

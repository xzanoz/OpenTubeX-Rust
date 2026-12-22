//! The stylesheet geometry of
//! `src/renderer/components/Settings/Subscriptions/RssFeedRow.css`,
//! one RSS feed row in subscription settings.
//!
//! Caller boundary: Vue rendering, feed data, selected/error/bell
//! state, renaming and drag handling, and theme properties
//! (`--primary-color`, text colors, `--destructive-color`,
//! `--search-bar-color`, `--shape-corner-*`, `--ui-roundness`,
//! `--motion-fast-effects`) stay with the caller. There is no
//! JavaScript unit test for this stylesheet, so the tests below
//! follow its rules. Preserved quirks: the title button and name
//! input pull 8px back into the row padding and may grow 8px past
//! 100%, the checkbox label text is visually hidden (1px clipped),
//! the edit icon is always shown on hover-less screens, and at or
//! below 680px the remove button disappears (checkboxes remove).

pub const ROW_BORDER_PX: f64 = 1.0;
pub const ROW_GAP_PX: f64 = 12.0;
pub const ROW_GAP_PHONE_PX: f64 = 8.0;
pub const ROW_PADDING_PX: f64 = 8.0;
pub const PHONE_BREAKPOINT_PX: f64 = 680.0;
pub const CHECKBOX_LABEL_INLINE_PX: f64 = 18.0;
pub const HIDDEN_LABEL_PX: f64 = 1.0;
pub const ICON_INLINE_PX: f64 = 32.0;
pub const AVATAR_SIZE_PX: f64 = 32.0;
pub const GRIP_SIZE_PX: f64 = 32.0;
pub const GRIP_FONT_PX: f64 = 16.0;

pub const TITLE_PULL_BACK_PX: f64 = 8.0;
pub const TITLE_MIN_BLOCK_PX: f64 = 28.0;
pub const TITLE_PADDING_BLOCK_PX: f64 = 2.0;
pub const TITLE_PADDING_INLINE_PX: f64 = 8.0;
pub const TITLE_GAP_PX: f64 = 8.0;
pub const TITLE_RADIUS_BASE_PX: f64 = 16.0;
pub const TITLE_ICON_FONT_PX: f64 = 11.0;
pub const HOVER_TEXT_MIX: f64 = 0.08;
pub const INPUT_BG_TEXT_MIX: f64 = 0.04;
pub const INPUT_BLOCK_PX: f64 = 28.0;
pub const OUTLINE_PX: f64 = 2.0;
pub const URL_FONT_EM: f64 = 0.85;

/// Row gap; the 680px media query is inclusive.
pub fn row_gap_px(viewport_px: f64) -> f64 {
    if viewport_px <= PHONE_BREAKPOINT_PX {
        ROW_GAP_PHONE_PX
    } else {
        ROW_GAP_PX
    }
}

/// Remove button shown only above the phone breakpoint.
pub fn remove_button_shown(viewport_px: f64) -> bool {
    viewport_px > PHONE_BREAKPOINT_PX
}

/// Border color token: primary when selected.
pub fn row_border_color(selected: bool) -> &'static str {
    if selected {
        "--primary-color"
    } else {
        "--tertiary-text-color"
    }
}

/// Feed icon color token: destructive on error, inherited else.
pub fn feed_icon_color(has_error: bool) -> Option<&'static str> {
    if has_error {
        Some("--destructive-color")
    } else {
        None
    }
}

/// Bell color token: secondary while off, inherited (stands out)
/// while on.
pub fn bell_color(on: bool) -> Option<&'static str> {
    if on {
        None
    } else {
        Some("--secondary-text-color")
    }
}

/// Edit-icon opacity: shown on hover/focus, always on hover-less
/// (touch) screens.
pub fn edit_icon_opacity(hover: bool, focus_visible: bool, can_hover: bool) -> f64 {
    if hover || focus_visible || !can_hover {
        1.0
    } else {
        0.0
    }
}

/// Title button / name input max inline size: 100% + 8px pull-back.
pub fn title_max_inline_px(container_px: f64) -> f64 {
    container_px + TITLE_PULL_BACK_PX
}

/// Title button content block at minimum height (border-box is
/// not set, so padding adds: 28px min content + 2px each side).
pub fn title_min_total_block_px() -> f64 {
    TITLE_MIN_BLOCK_PX + 2.0 * TITLE_PADDING_BLOCK_PX
}

/// Grip cursor; `touch-action: none` lets a touch pick it up.
pub fn grip_cursor() -> &'static str {
    "grab"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phone_breakpoint_is_inclusive() {
        assert_eq!(row_gap_px(681.0), 12.0);
        assert_eq!(row_gap_px(680.0), 8.0);
        assert!(remove_button_shown(681.0));
        assert!(!remove_button_shown(680.0));
    }

    #[test]
    fn state_colors() {
        assert_eq!(row_border_color(true), "--primary-color");
        assert_eq!(row_border_color(false), "--tertiary-text-color");
        assert_eq!(feed_icon_color(true), Some("--destructive-color"));
        assert_eq!(feed_icon_color(false), None);
        assert_eq!(bell_color(true), None);
        assert_eq!(bell_color(false), Some("--secondary-text-color"));
    }

    #[test]
    fn edit_icon_visibility() {
        assert_eq!(edit_icon_opacity(false, false, true), 0.0);
        assert_eq!(edit_icon_opacity(true, false, true), 1.0);
        assert_eq!(edit_icon_opacity(false, true, true), 1.0);
        assert_eq!(edit_icon_opacity(false, false, false), 1.0);
    }

    #[test]
    fn title_pull_back_geometry() {
        assert_eq!(title_max_inline_px(300.0), 308.0);
        assert_eq!(title_min_total_block_px(), 32.0);
        assert_eq!(INPUT_BLOCK_PX, TITLE_MIN_BLOCK_PX);
        assert_eq!(grip_cursor(), "grab");
        assert_eq!(HOVER_TEXT_MIX, 0.08);
        assert_eq!(INPUT_BG_TEXT_MIX, 0.04);
    }
}

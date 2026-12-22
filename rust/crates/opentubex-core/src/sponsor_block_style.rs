//! The stylesheet geometry of `sponsorBlock.css`
//! (`src/renderer/components/FtShakaVideoPlayer/opentubex/sponsorBlock.css`),
//! the SponsorBlock skipped-segment toast and submission editor in
//! the player.
//!
//! Caller boundary: player rendering, segment data and submission,
//! overlay scrollbars, and theme custom properties
//! (`--sponsorblock-notice-bottom`, `--card-bg-color`,
//! `--primary-text-color`, `--secondary-card-bg-color`,
//! `--secondary-text-color`, `--ui-roundness`,
//! `--scrollbar-track-width`) stay with the caller. No JavaScript
//! unit test covers this stylesheet, so the tests follow its rules.
//! Preserved quirks: the editing toast is 420px wide but capped by
//! its container, the segment list spans the menu's end padding so
//! its scrollbar rests at the panel edge, and grouped shields
//! overlap by 6px each.

pub const WRAPPER_MAX_WIDTH_SHARE: f64 = 0.96;
pub const WRAPPER_BOTTOM_GAP_PX: f64 = 8.0;
pub const EDITING_WIDTH_PX: f64 = 420.0;
pub const MENU_GAP_PX: f64 = 10.0;
pub const MENU_PADDING_BLOCK_START_PX: f64 = 10.0;
pub const MENU_PADDING_INLINE_PX: f64 = 12.0;
pub const MENU_PADDING_BLOCK_END_PX: f64 = 12.0;
pub const MENU_BORDER_PX: f64 = 1.0;
pub const MENU_BORDER_ALPHA: f64 = 0.14;
pub const MENU_RADIUS_BASE_PX: f64 = 10.0;
pub const MENU_SHADOW_OFFSET_Y_PX: f64 = 10.0;
pub const MENU_SHADOW_BLUR_PX: f64 = 28.0;
pub const MENU_SHADOW_ALPHA: f64 = 0.35;
pub const HEADER_GAP_PX: f64 = 8.0;
pub const SHIELD_FONT_PX: f64 = 14.0;
pub const CLOSE_SIZE_PX: f64 = 24.0;
pub const ROUND_RADIUS_BASE_PX: f64 = 999.0;
pub const SEGMENTS_GAP_PX: f64 = 10.0;
pub const SEGMENTS_MAX_VH_SHARE: f64 = 0.45;
pub const SEGMENTS_MAX_BLOCK_PX: f64 = 360.0;
pub const SEGMENTS_SCROLLBAR_EXTRA_PX: f64 = 4.0;
pub const DRAFT_GAP_PX: f64 = 8.0;
pub const DRAFT_TIMES_GAP_PX: f64 = 6.0;
pub const DRAFT_FONT_PX: f64 = 13.0;
pub const TIME_INPUT_WIDTH_PX: f64 = 78.0;
pub const TIME_INPUT_MIN_BLOCK_PX: f64 = 30.0;
pub const TIME_INPUT_PADDING_BLOCK_PX: f64 = 4.0;
pub const TIME_INPUT_PADDING_INLINE_PX: f64 = 8.0;
pub const TIME_INPUT_BORDER_ALPHA: f64 = 0.18;
pub const SMALL_RADIUS_BASE_PX: f64 = 4.0;
pub const TIME_TEXT_ALPHA: f64 = 0.92;
pub const TIME_DIVIDER_MIN_WIDTH_PX: f64 = 14.0;
pub const CATEGORY_BLOCK_PX: f64 = 34.0;
pub const CATEGORY_MARGIN_BLOCK_START_PX: f64 = 8.0;
pub const CATEGORY_PADDING_INLINE_START_REM: f64 = 0.75;
pub const DISABLED_OPACITY: f64 = 0.45;
pub const EDIT_DISABLED_OPACITY: f64 = 0.5;
pub const SHIELD_OVERLAP_PX: f64 = 6.0;
pub const SHIELD_CUTOUT_PX: f64 = 1.5;
pub const TIMER_MIN_WIDTH_PX: f64 = 42.0;
pub const TIMER_PADDING_BLOCK_PX: f64 = 2.0;
pub const TIMER_PADDING_INLINE_PX: f64 = 6.0;
pub const TIMER_BG_ALPHA: f64 = 0.10;
pub const TIMER_TEXT_ALPHA: f64 = 0.88;
pub const ICON_BUTTON_SIZE_PX: f64 = 24.0;
pub const ICON_BUTTON_TEXT_ALPHA: f64 = 0.70;
pub const ICON_BUTTON_HOVER_BG_ALPHA: f64 = 0.12;
pub const FOCUS_OUTLINE_PX: f64 = 2.0;
pub const FOCUS_OUTLINE_OFFSET_PX: f64 = 1.0;
pub const FOCUS_OUTLINE_ALPHA: f64 = 0.45;
pub const UNSKIP_MIN_BLOCK_PX: f64 = 34.0;
pub const UNSKIP_PADDING_BLOCK_PX: f64 = 6.0;
pub const UNSKIP_PADDING_INLINE_PX: f64 = 10.0;
pub const UNSKIP_RADIUS_BASE_PX: f64 = 6.0;
pub const UNSKIP_BG_ALPHA: f64 = 0.10;
pub const UNSKIP_HOVER_BG_ALPHA: f64 = 0.35;
pub const TRANSITION_MS: f64 = 150.0;

/// Toast wrapper max width: 96% of its container.
pub fn wrapper_max_width_px(container_px: f64) -> f64 {
    container_px * WRAPPER_MAX_WIDTH_SHARE
}

/// Toast wrapper max height: the container minus the notice bottom
/// offset and an 8px gap, never below zero.
pub fn wrapper_max_height_px(container_px: f64, notice_bottom_px: f64) -> f64 {
    (container_px - notice_bottom_px - WRAPPER_BOTTOM_GAP_PX).max(0.0)
}

/// Editing toast width: 420px, capped at the container width.
pub fn editing_width_px(container_px: f64) -> f64 {
    EDITING_WIDTH_PX.min(container_px)
}

/// Menu content width: the menu minus both inline paddings and
/// both 1px borders, never below zero.
pub fn menu_content_width_px(menu_px: f64) -> f64 {
    (menu_px - 2.0 * MENU_PADDING_INLINE_PX - 2.0 * MENU_BORDER_PX).max(0.0)
}

/// Segment list max height: `min(45vh, 360px)`.
pub fn segments_max_height_px(viewport_height_px: f64) -> f64 {
    (viewport_height_px * SEGMENTS_MAX_VH_SHARE).min(SEGMENTS_MAX_BLOCK_PX)
}

/// Segment list end padding: 12px normally, or the scrollbar track
/// plus 4px while the list actually scrolls, so the gutter is
/// reserved only then.
pub fn segments_padding_inline_end_px(scrolls: bool, scrollbar_track_px: f64) -> f64 {
    if scrolls {
        scrollbar_track_px + SEGMENTS_SCROLLBAR_EXTRA_PX
    } else {
        MENU_PADDING_INLINE_PX
    }
}

/// Draft time input width: fixed 78px capped by the container, or
/// content-sized where `field-sizing: content` is supported (the
/// caller then passes the content width through).
pub fn time_input_width_px(container_px: f64, field_sizing_content: bool, content_px: f64) -> f64 {
    if field_sizing_content {
        content_px
    } else {
        TIME_INPUT_WIDTH_PX.min(container_px)
    }
}

/// Grouped shields total inline size: the first at full size, each
/// later one overlapped by 6px.
pub fn shields_inline_px(count: u32, shield_px: f64) -> f64 {
    if count == 0 {
        0.0
    } else {
        shield_px + (count - 1) as f64 * (shield_px - SHIELD_OVERLAP_PX)
    }
}

/// A radius scaled by `--ui-roundness` from its base.
pub fn scaled_radius_px(base_px: f64, ui_roundness: f64) -> f64 {
    base_px * ui_roundness
}

/// Disabled submission buttons dim to 0.45, the edit button to 0.5;
/// both lose their underline or pointer.
pub fn button_opacity(disabled: bool, edit_button: bool) -> f64 {
    if !disabled {
        1.0
    } else if edit_button {
        EDIT_DISABLED_OPACITY
    } else {
        DISABLED_OPACITY
    }
}

pub fn button_cursor(disabled: bool) -> &'static str {
    if disabled {
        "not-allowed"
    } else {
        "pointer"
    }
}

/// Unskip background alpha: stronger under the pointer.
pub fn unskip_bg_alpha(hover: bool) -> f64 {
    if hover {
        UNSKIP_HOVER_BG_ALPHA
    } else {
        UNSKIP_BG_ALPHA
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wrapper_caps_at_96_percent_and_notice_offset() {
        assert_eq!(wrapper_max_width_px(500.0), 480.0);
        assert_eq!(wrapper_max_height_px(400.0, 60.0), 332.0);
        assert_eq!(wrapper_max_height_px(50.0, 60.0), 0.0);
    }

    #[test]
    fn editing_and_menu_widths_cap() {
        assert_eq!(editing_width_px(800.0), 420.0);
        assert_eq!(editing_width_px(300.0), 300.0);
        assert_eq!(menu_content_width_px(420.0), 394.0);
        assert_eq!(menu_content_width_px(10.0), 0.0);
    }

    #[test]
    fn segments_height_and_scrollbar_gutter() {
        assert_eq!(segments_max_height_px(600.0), 270.0);
        assert_eq!(segments_max_height_px(1000.0), 360.0);
        assert_eq!(segments_padding_inline_end_px(false, 10.0), 12.0);
        assert_eq!(segments_padding_inline_end_px(true, 10.0), 14.0);
    }

    #[test]
    fn time_input_fixed_or_content_sized() {
        assert_eq!(time_input_width_px(400.0, false, 120.0), 78.0);
        assert_eq!(time_input_width_px(50.0, false, 120.0), 50.0);
        assert_eq!(time_input_width_px(400.0, true, 120.0), 120.0);
    }

    #[test]
    fn shields_overlap_by_six() {
        assert_eq!(shields_inline_px(0, 14.0), 0.0);
        assert_eq!(shields_inline_px(1, 14.0), 14.0);
        assert_eq!(shields_inline_px(3, 14.0), 30.0);
    }

    #[test]
    fn radii_and_disabled_states() {
        assert_eq!(scaled_radius_px(MENU_RADIUS_BASE_PX, 0.5), 5.0);
        assert_eq!(button_opacity(false, false), 1.0);
        assert_eq!(button_opacity(true, false), 0.45);
        assert_eq!(button_opacity(true, true), 0.5);
        assert_eq!(button_cursor(true), "not-allowed");
        assert_eq!(button_cursor(false), "pointer");
        assert_eq!(unskip_bg_alpha(true), 0.35);
        assert_eq!(unskip_bg_alpha(false), 0.10);
    }
}

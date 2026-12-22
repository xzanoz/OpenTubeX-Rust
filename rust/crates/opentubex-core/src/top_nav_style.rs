//! Stylesheet geometry of `src/renderer/components/TopNav/TopNav.scss`.
//!
//! Caller boundary: Vue rendering, search state and suggestions, profile and
//! notification menus, theme custom properties, and safe-area/tab-bar layout
//! variables stay with the caller. No JS unit test covers this stylesheet;
//! tests follow its rules. Preserved quirks: at or below 680px the bar is
//! fixed and the menu button and logo text hide, while the phone search
//! trigger only hides at 681px and up.

/// Bar height fallback (`--top-nav-height`) and stacking order.
pub const HEIGHT_PX: f64 = 60.0;
pub const Z_INDEX: i32 = 7;
/// Narrow breakpoint: fixed bar at or below, search trigger hidden above.
pub const NARROW_MAX_WIDTH_PX: f64 = 680.0;
/// Center search column cap (`min(440px, ...)` and `.middle` max).
pub const SEARCH_MAX_INLINE_PX: f64 = 440.0;
/// Defaults for the tab bars the nav offsets against.
pub const TOP_TAB_BAR_HEIGHT_PX: f64 = 32.0;
pub const VERTICAL_TAB_BAR_WIDTH_PX: f64 = 220.0;
/// Nav button: font, padding, corner base (half of the 40px button).
pub const NAV_BUTTON_FONT_PX: f64 = 20.0;
pub const NAV_BUTTON_PADDING_PX: f64 = 10.0;
pub const NAV_BUTTON_RADIUS_BASE_PX: f64 = 20.0;
/// Disabled arrow opacity; grayscale is full.
pub const ARROW_DISABLED_OPACITY: f64 = 0.4;
/// Active utility button color-mix shares, resting and hovered.
pub const ACTIVE_MIX: f64 = 0.16;
pub const ACTIVE_HOVER_MIX: f64 = 0.26;
/// Filter button inset, margin, padding, stacking.
pub const FILTER_INSET_END_PX: f64 = 39.0;
pub const FILTER_MARGIN_INLINE_PX: f64 = 3.0;
pub const FILTER_PADDING_PX: f64 = 10.0;
pub const FILTER_Z_INDEX: i32 = 1;
/// Side groups: gap and inline margin; phone profiles gap.
pub const SIDE_GAP_PX: f64 = 3.0;
pub const SIDE_MARGIN_INLINE_PX: f64 = 6.0;
pub const PHONE_PROFILES_GAP_PX: f64 = 4.0;
/// Logo icon and text sizes; text nudges down 1px.
pub const LOGO_ICON_PX: f64 = 25.0;
pub const LOGO_TEXT_INLINE_PX: f64 = 100.0;
pub const LOGO_TEXT_BLOCK_PX: f64 = 40.0;
pub const LOGO_TEXT_MARGIN_START_PX: f64 = 5.0;
pub const LOGO_TEXT_INSET_START_PX: f64 = 1.0;
pub const LOGO_PADDING_INLINE_PX: f64 = 10.0;
/// Search input end padding, leaving room for its buttons.
pub const SEARCH_INPUT_PADDING_END_PX: f64 = 84.0;
/// Suggestion list: viewport gutter and preview row height.
pub const SUGGESTION_VIEWPORT_GUTTER_PX: f64 = 20.0;
pub const PREVIEW_ROW_PX: f64 = 66.0;
pub const PREVIEW_ACTIONS_ROWS: u32 = 3;
/// Link preview thumbnail, avatar, text, and clamp.
pub const LINK_THUMB_INLINE_PX: f64 = 96.0;
pub const LINK_AVATAR_PX: f64 = 54.0;
pub const LINK_AVATAR_MARGIN_INLINE_PX: f64 = 21.0;
pub const LINK_GAP_PX: f64 = 12.0;
pub const LINK_TITLE_CLAMP_LINES: u32 = 2;
pub const LINK_DETAILS_FONT_EM: f64 = 0.85;
pub const LINK_DETAILS_OPACITY: f64 = 0.75;
/// Stacked batch thumbnails: widths, offsets, opacities, stacking.
pub const BATCH_THUMB_PX: [f64; 3] = [84.0, 74.0, 64.0];
pub const BATCH_THUMB_OFFSET_PX: [f64; 3] = [0.0, 16.0, 32.0];
pub const BATCH_THUMB_OPACITY: [f64; 3] = [1.0, 0.7, 0.45];
pub const BATCH_THUMB_Z_INDEX: [i32; 3] = [2, 1, 0];
/// Batch action row margins and icon size.
pub const BATCH_ACTIONS_MARGIN_BLOCK_START_PX: f64 = 6.0;
pub const BATCH_ACTIONS_MARGIN_BLOCK_END_PX: f64 = -6.0;
pub const BATCH_ACTION_ICON_PX: f64 = 16.0;
/// Sync indicator font size.
pub const SYNC_INDICATOR_FONT_PX: f64 = 16.0;
/// Phone layout buttons and pinned search bar.
pub const PHONE_BUTTON_PX: f64 = 48.0;
pub const PHONE_SEARCH_RADIUS_BASE_PX: f64 = 24.0;
pub const PHONE_SEARCH_GAP_PX: f64 = 12.0;
pub const PHONE_SEARCH_PADDING_INLINE_PX: f64 = 12.0;
pub const PHONE_SEARCH_FONT_PX: f64 = 14.0;
/// Sync rotation keyframes and trailing stacking values in the sheet.
pub const SYNC_ROTATION_DEG: f64 = 360.0;
pub const TOP_Z_INDEX: i32 = 10;
pub const SECOND_Z_INDEX: i32 = 9;

pub fn is_narrow(viewport_width_px: f64) -> bool {
    viewport_width_px <= NARROW_MAX_WIDTH_PX
}

/// Center column: `min(440px, max(0px, 100% - 2 * --header-side-space))`.
pub fn center_column_px(container_px: f64, header_side_space_px: f64) -> f64 {
    SEARCH_MAX_INLINE_PX.min((container_px - 2.0 * header_side_space_px).max(0.0))
}

/// Nav button corner: 20px scaled by `--ui-roundness`.
pub fn nav_button_radius_px(ui_roundness: f64) -> f64 {
    NAV_BUTTON_RADIUS_BASE_PX * ui_roundness
}

/// Phone search corner: half the 48px bar, scaled by `--ui-roundness`.
pub fn phone_search_radius_px(ui_roundness: f64) -> f64 {
    PHONE_SEARCH_RADIUS_BASE_PX * ui_roundness
}

/// Suggestion list max block size: the configured rows, capped by the
/// viewport below the sticky nav minus the gutter.
pub fn suggestion_max_block_px(
    visible_rows: f64,
    row_px: f64,
    preview_row_px: f64,
    viewport_block_px: f64,
    sticky_offset_px: f64,
) -> f64 {
    (visible_rows * row_px + preview_row_px)
        .min(viewport_block_px - sticky_offset_px - SUGGESTION_VIEWPORT_GUTTER_PX)
}

/// Preview row size when preview actions follow the preview.
pub fn preview_actions_row_px(row_px: f64) -> f64 {
    PREVIEW_ROW_PX + f64::from(PREVIEW_ACTIONS_ROWS) * row_px
}

/// Inline size beside the vertical tab bar at the narrow breakpoint.
pub fn beside_vertical_tabs_px(viewport_width_px: f64, tab_bar_width_px: f64) -> f64 {
    viewport_width_px - tab_bar_width_px
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn breakpoint_edges() {
        assert!(is_narrow(680.0));
        assert!(!is_narrow(681.0));
    }

    #[test]
    fn center_column_caps_and_floors() {
        assert_eq!(center_column_px(1200.0, 200.0), 440.0);
        assert_eq!(center_column_px(700.0, 200.0), 300.0);
        assert_eq!(center_column_px(300.0, 200.0), 0.0);
    }

    #[test]
    fn radii_scale_with_roundness() {
        assert_eq!(nav_button_radius_px(1.0), 20.0);
        assert_eq!(phone_search_radius_px(0.5), 12.0);
    }

    #[test]
    fn suggestion_list_caps() {
        assert_eq!(suggestion_max_block_px(5.0, 40.0, 0.0, 900.0, 60.0), 200.0);
        assert_eq!(
            suggestion_max_block_px(20.0, 40.0, 66.0, 900.0, 60.0),
            820.0
        );
        assert_eq!(preview_actions_row_px(40.0), 186.0);
        assert_eq!(
            beside_vertical_tabs_px(680.0, VERTICAL_TAB_BAR_WIDTH_PX),
            460.0
        );
    }
}

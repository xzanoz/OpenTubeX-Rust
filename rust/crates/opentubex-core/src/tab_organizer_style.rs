//! Stylesheet geometry of `src/renderer/components/TabOrganizer/TabOrganizer.css`.
//!
//! Caller boundary: Vue rendering, tab/group data, drag and drop, focus,
//! theme custom properties, and the modal backdrop handoff stay with the
//! caller. No JS unit test covers this stylesheet; tests follow its rules.
//! Preserved quirks: the backdrop sits above the full-window player only in
//! that mode, and reduced motion removes the enter/leave animation entirely.

/// Backdrop stacking order, and above the full-window player (z 1000).
pub const BACKDROP_Z_INDEX: i32 = 80;
pub const BACKDROP_FULL_WINDOW_Z_INDEX: i32 = 1001;
/// Backdrop dim share of black.
pub const BACKDROP_DIM: f64 = 0.52;
/// Backdrop inline padding; block padding is `clamp(12px, 5vb, 48px)`.
pub const BACKDROP_PADDING_INLINE_PX: f64 = 12.0;
pub const BACKDROP_PADDING_BLOCK_MIN_PX: f64 = 12.0;
pub const BACKDROP_PADDING_BLOCK_VB: f64 = 5.0;
pub const BACKDROP_PADDING_BLOCK_MAX_PX: f64 = 48.0;
/// Dialog inline cap and shadow.
pub const DIALOG_MAX_INLINE_PX: f64 = 1400.0;
pub const DIALOG_SHADOW_Y_PX: f64 = 16.0;
pub const DIALOG_SHADOW_BLUR_PX: f64 = 48.0;
pub const DIALOG_SHADOW_ALPHA: f64 = 0.38;
/// Container, tonal, selected, and danger color-mix shares.
pub const CONTAINER_MIX: f64 = 0.05;
pub const TONAL_MIX: f64 = 0.16;
pub const SELECTED_MIX: f64 = 0.22;
pub const DANGER_MIX: f64 = 0.16;
pub const HOVER_LAYER_MIX: f64 = 0.08;
/// Header geometry and type.
pub const HEADER_PADDING_BLOCK_START_PX: f64 = 20.0;
pub const HEADER_PADDING_BLOCK_END_PX: f64 = 8.0;
pub const HEADER_PADDING_INLINE_START_PX: f64 = 24.0;
pub const HEADER_PADDING_INLINE_END_PX: f64 = 16.0;
pub const TITLE_FONT_PX: f64 = 24.0;
pub const TITLE_WEIGHT: u32 = 700;
pub const SUBTITLE_FONT_PX: f64 = 13.0;
/// Tonal pill buttons: height, gap, padding, type, disabled opacity.
pub const BUTTON_HEIGHT_PX: f64 = 40.0;
pub const BUTTON_GAP_PX: f64 = 8.0;
pub const BUTTON_PADDING_BLOCK_PX: f64 = 6.0;
pub const BUTTON_PADDING_INLINE_PX: f64 = 14.0;
pub const BUTTON_FONT_PX: f64 = 14.0;
pub const BUTTON_WEIGHT: u32 = 500;
pub const DISABLED_OPACITY: f64 = 0.38;
pub const FOCUS_OUTLINE_PX: f64 = 2.0;
/// Search field: flex basis, height, radius base, inline padding.
pub const SEARCH_FLEX_BASIS_PX: f64 = 180.0;
pub const SEARCH_HEIGHT_PX: f64 = 40.0;
pub const SEARCH_RADIUS_BASE_PX: f64 = 20.0;
pub const SEARCH_PADDING_START_PX: f64 = 44.0;
pub const SEARCH_PADDING_END_PX: f64 = 16.0;
pub const SEARCH_ICON_INSET_PX: f64 = 16.0;
/// Controls row padding and gap.
pub const CONTROLS_GAP_PX: f64 = 8.0;
pub const CONTROLS_PADDING_BLOCK_END_PX: f64 = 16.0;
pub const CONTROLS_PADDING_INLINE_PX: f64 = 24.0;
/// Compact select and new-group input widths.
pub const COMPACT_SELECT_INLINE_PX: f64 = 190.0;
pub const NEW_GROUP_MAX_INLINE_PX: f64 = 420.0;
pub const NEW_GROUP_VIEWPORT_GUTTER_PX: f64 = 100.0;
/// Scroll content and section margins.
pub const SCROLL_PADDING_BLOCK_START_PX: f64 = 12.0;
pub const SCROLL_PADDING_BLOCK_END_PX: f64 = 20.0;
pub const SECTION_MARGIN_INLINE_PX: f64 = 16.0;
pub const GROUP_GAP_PX: f64 = 12.0;
/// Group header, count pill, collapse and group-icon buttons.
pub const GROUP_HEADER_MIN_BLOCK_PX: f64 = 48.0;
pub const GROUP_HEADER_PADDING_START_PX: f64 = 40.0;
pub const GROUP_TITLE_FONT_PX: f64 = 15.0;
pub const COUNT_FONT_PX: f64 = 12.0;
pub const COUNT_PADDING_BLOCK_PX: f64 = 2.0;
pub const COUNT_PADDING_INLINE_PX: f64 = 8.0;
pub const COLLAPSE_BUTTON_PX: f64 = 32.0;
pub const GROUP_ICON_BUTTON_PX: f64 = 36.0;
pub const GROUP_COLOR_DOT_PX: f64 = 10.0;
/// Appearance picker: width cap, gutter, offset, grid, chosen scale.
pub const PICKER_MAX_INLINE_PX: f64 = 320.0;
pub const PICKER_VIEWPORT_GUTTER_PX: f64 = 116.0;
pub const PICKER_OFFSET_PX: f64 = 4.0;
pub const PICKER_GAP_PX: f64 = 8.0;
pub const PICKER_PADDING_PX: f64 = 8.0;
pub const PICKER_Z_INDEX: i32 = 3;
pub const PICKER_COLUMNS: u32 = 8;
pub const PICKER_ENTER_SCALE: f64 = 0.9;
pub const PICKER_COLOR_DOT_PX: f64 = 20.0;
pub const PICKER_CHOSEN_SCALE: f64 = 1.15;
/// Row grid fixed columns: organizer, closed-tab, synced-tab rows.
pub const ROW_COLUMNS_PX: [f64; 5] = [20.0, 32.0, 36.0, 40.0, 40.0];
pub const CLOSED_ROW_LEAD_PX: [f64; 2] = [36.0, 36.0];
pub const SYNCED_ROW_TAIL_PX: f64 = 24.0;
/// Breakpoints.
pub const NARROW_MAX_WIDTH_PX: f64 = 720.0;
pub const PHONE_MAX_WIDTH_PX: f64 = 480.0;
pub const NARROW_BACKDROP_PADDING_PX: f64 = 8.0;
pub const PHONE_PADDING_INLINE_PX: f64 = 16.0;
pub const PHONE_SECTION_MARGIN_PX: f64 = 8.0;
/// Enter and leave keyframe endpoints.
pub const ENTER_SCALE: f64 = 0.9;
pub const ENTER_TRANSLATE_Y_PX: f64 = 16.0;
pub const LEAVE_SCALE: f64 = 0.95;
pub const LEAVE_TRANSLATE_Y_PX: f64 = 8.0;

/// `clamp(12px, 5vb, 48px)` for a viewport block size in px.
pub fn backdrop_padding_block_px(viewport_block_px: f64) -> f64 {
    (viewport_block_px * BACKDROP_PADDING_BLOCK_VB / 100.0)
        .clamp(BACKDROP_PADDING_BLOCK_MIN_PX, BACKDROP_PADDING_BLOCK_MAX_PX)
}

/// Dialog `max-block-size`: viewport minus twice the block padding,
/// or minus 16px at the narrow breakpoint.
pub fn dialog_max_block_px(viewport_block_px: f64, viewport_width_px: f64) -> f64 {
    if is_narrow(viewport_width_px) {
        viewport_block_px - 2.0 * NARROW_BACKDROP_PADDING_PX
    } else {
        viewport_block_px - 2.0 * backdrop_padding_block_px(viewport_block_px)
    }
}

/// Dialog `inline-size: min(1400px, 100%)` of its container.
pub fn dialog_inline_px(container_px: f64) -> f64 {
    container_px.min(DIALOG_MAX_INLINE_PX)
}

/// Pill corner: half the button height scaled by `--ui-roundness`.
pub fn button_radius_px(height_px: f64, ui_roundness: f64) -> f64 {
    height_px / 2.0 * ui_roundness
}

/// Picker `inline-size: min(320px, calc(100vi - 116px))`.
pub fn picker_inline_px(viewport_inline_px: f64) -> f64 {
    PICKER_MAX_INLINE_PX.min(viewport_inline_px - PICKER_VIEWPORT_GUTTER_PX)
}

pub fn is_narrow(viewport_width_px: f64) -> bool {
    viewport_width_px <= NARROW_MAX_WIDTH_PX
}

pub fn is_phone(viewport_width_px: f64) -> bool {
    viewport_width_px <= PHONE_MAX_WIDTH_PX
}

/// Collapse chevron rotation; mirrored under RTL.
pub fn collapse_rotation_deg(expanded: bool, rtl: bool) -> f64 {
    if expanded {
        0.0
    } else if rtl {
        90.0
    } else {
        -90.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backdrop_padding_clamps() {
        assert_eq!(backdrop_padding_block_px(100.0), 12.0);
        assert_eq!(backdrop_padding_block_px(600.0), 30.0);
        assert_eq!(backdrop_padding_block_px(2000.0), 48.0);
    }

    #[test]
    fn dialog_sizes() {
        assert_eq!(dialog_max_block_px(600.0, 1000.0), 540.0);
        assert_eq!(dialog_max_block_px(600.0, 720.0), 584.0);
        assert_eq!(dialog_inline_px(900.0), 900.0);
        assert_eq!(dialog_inline_px(2000.0), 1400.0);
    }

    #[test]
    fn radii_picker_and_breakpoints() {
        assert_eq!(button_radius_px(BUTTON_HEIGHT_PX, 1.0), 20.0);
        assert_eq!(picker_inline_px(1000.0), 320.0);
        assert_eq!(picker_inline_px(400.0), 284.0);
        assert!(is_narrow(720.0) && !is_narrow(721.0));
        assert!(is_phone(480.0) && !is_phone(481.0));
    }

    #[test]
    fn stacking_and_chevron() {
        assert_eq!(BACKDROP_FULL_WINDOW_Z_INDEX, 1001);
        assert_eq!(collapse_rotation_deg(true, false), 0.0);
        assert_eq!(collapse_rotation_deg(false, false), -90.0);
        assert_eq!(collapse_rotation_deg(false, true), 90.0);
    }
}

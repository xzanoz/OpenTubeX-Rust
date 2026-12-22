//! The stylesheet geometry of `FtProfileEdit.css`
//! (`src/renderer/components/FtProfileEdit/FtProfileEdit.css`),
//! the profile editor: name, icon and color choices, and the
//! image crop editor.
//!
//! Caller boundary: rendering the form, the crop canvas and its
//! pointer handling, emoji and color values, and theme tokens
//! stay with the caller. There is no JavaScript unit test for
//! this stylesheet, so the tests below follow its rules.
//! Preserved quirks: the custom emoji placeholder is a grayed
//! overlay because the input's own placeholder is transparent,
//! the crop circle dims everything outside it with a 999px
//! shadow, and phone windows grow icon, emoji, and color options
//! to the touch target.

/// Name field, icon option grid, and color picker share this cap.
pub const FIELD_MAX_PX: f64 = 350.0;
/// Heading and section spacing.
pub const H3_MARGIN_BLOCK_END_PX: f64 = 10.0;
pub const ICON_HEADING_MARGIN_BLOCK_START_PX: f64 = 24.0;
pub const SECTION_SPACING_PX: f64 = 20.0;
/// Sharing choices: one centered column of aligned switches.
pub const SHARING_MARGIN_BLOCK_START_PX: f64 = 12.0;
pub const SHARING_GAP_PX: f64 = 4.0;
/// The separate-data note: narrower than the form, icon beside
/// every wrapped line.
pub const NOTE_MAX_EM: f64 = 30.0;
pub const NOTE_GAP_PX: f64 = 8.0;
pub const NOTE_MARGIN_BLOCK_START_PX: f64 = 12.0;
/// Profile actions row.
pub const ACTIONS_MARGIN_BLOCK_START_PX: f64 = 16.0;
pub const ACTIONS_GAP_PX: f64 = 12.0;
/// Icon options column and the wrapping builtin/emoji grids.
pub const ICON_OPTIONS_GAP_PX: f64 = 10.0;
pub const OPTION_GRID_GAP_PX: f64 = 6.0;
/// One builtin icon or emoji option: square, transparent border
/// that takes the primary color on focus or selection.
pub const OPTION_SIZE_PX: f64 = 42.0;
pub const OPTION_BORDER_PX: f64 = 2.0;
pub const OPTION_FONT_PX: f64 = 24.0;
/// Share of the primary color mixed into an option on hover or
/// focus.
pub const OPTION_HOVER_MIX: f64 = 0.16;
/// Custom emoji input and its grayed placeholder overlay.
pub const CUSTOM_EMOJI_INLINE_PX: f64 = 64.0;
pub const CUSTOM_EMOJI_PADDING_INLINE_PX: f64 = 6.0;
pub const CUSTOM_EMOJI_GAP_PX: f64 = 8.0;
pub const CUSTOM_EMOJI_LABEL_FONT_PX: f64 = 14.0;
pub const PLACEHOLDER_OPACITY: f64 = 0.4;
/// Crop editor: square canvas and zoom row, capped and kept
/// 80px clear of the viewport edges.
pub const CROP_MAX_PX: f64 = 320.0;
pub const CROP_VIEWPORT_CLEARANCE_PX: f64 = 80.0;
pub const CROP_GAP_PX: f64 = 12.0;
/// Checkerboard behind transparent crop and color swatches:
/// tile size for the crop canvas and the transparent swatch.
pub const CROP_CHECKER_TILE_PX: f64 = 24.0;
pub const SWATCH_CHECKER_TILE_PX: f64 = 20.0;
/// Crop circle ring and the dim outside it.
pub const CROP_CIRCLE_BORDER_PX: f64 = 2.0;
pub const CROP_CIRCLE_SHADOW_PX: f64 = 999.0;
pub const CROP_CIRCLE_DIM_ALPHA: f64 = 0.45;
/// Color swatches: margin leaves room for the selected outline
/// so it does not touch neighbors.
pub const COLOR_SIZE_PX: f64 = 40.0;
pub const COLOR_MARGIN_PX: f64 = 4.0;
pub const COLOR_SELECTED_OUTLINE_PX: f64 = 3.0;
pub const COLOR_SELECTED_OUTLINE_OFFSET_PX: f64 = 2.0;
pub const COLOR_PICKER_MARGIN_BLOCK_START_PX: f64 = 5.0;
pub const THEME_COLOR_FONT_PX: f64 = 20.0;
/// Preview icon and its section.
pub const PREVIEW_SIZE_PX: f64 = 75.0;
pub const PREVIEW_FONT_PX: f64 = 37.5;
pub const PREVIEW_GAP_PX: f64 = 5.0;
/// Second edit row: auto-fit columns with this minimum and gap.
pub const SECOND_ROW_COLUMN_MIN_PX: f64 = 300.0;
pub const SECOND_ROW_GAP_PX: f64 = 24.0;
/// Card width percent by window size.
pub const CARD_PERCENT: f64 = 85.0;
pub const CARD_PERCENT_SMALL: f64 = 90.0;
pub const CARD_MARGIN_BLOCK_END_PX: f64 = 15.0;
pub const CARD_SMALL_MAX_WIDTH_PX: f64 = 680.0;
/// Phone windows (either dimension at or below 600px): full
/// width card and touch-sized options.
pub const PHONE_MAX_PX: f64 = 600.0;
pub const PHONE_TOUCH_TARGET_DEFAULT_PX: f64 = 48.0;

/// A field's inline size: the 350px cap against the container.
pub fn field_inline_px(container_px: f64) -> f64 {
    FIELD_MAX_PX.min(container_px)
}

/// The crop canvas side, and the zoom row's inline size: 320px
/// or the viewport inline size minus the clearance.
pub fn crop_size_px(viewport_inline_px: f64) -> f64 {
    CROP_MAX_PX.min(viewport_inline_px - CROP_VIEWPORT_CLEARANCE_PX)
}

/// Checkerboard background positions for a tile: the four
/// gradients offset by half a tile, as (x, y) pairs.
pub fn checker_positions_px(tile_px: f64) -> [(f64, f64); 4] {
    let half = tile_px / 2.0;
    [(0.0, 0.0), (0.0, half), (half, -half), (-half, 0.0)]
}

/// Whether the phone layout applies.
pub fn phone_layout(width_px: f64, height_px: f64) -> bool {
    width_px <= PHONE_MAX_PX || height_px <= PHONE_MAX_PX
}

/// Icon, emoji, and color option size: the touch target in the
/// phone layout, their resting sizes otherwise. `resting_px` is
/// [`OPTION_SIZE_PX`] or [`COLOR_SIZE_PX`].
pub fn option_size_px(resting_px: f64, width_px: f64, height_px: f64, touch_target_px: f64) -> f64 {
    if phone_layout(width_px, height_px) {
        touch_target_px
    } else {
        resting_px
    }
}

/// The card's width percent: full width on phones, 90% at or
/// below 680px, 85% above. The phone rule wins over the 680px
/// one because it comes later.
pub fn card_percent(width_px: f64, height_px: f64) -> f64 {
    if phone_layout(width_px, height_px) {
        100.0
    } else if width_px <= CARD_SMALL_MAX_WIDTH_PX {
        CARD_PERCENT_SMALL
    } else {
        CARD_PERCENT
    }
}

/// A color swatch's footprint including margins and, when
/// selected, the outline and its offset on both sides.
pub fn color_footprint_px(selected: bool) -> f64 {
    let outline = if selected {
        2.0 * (COLOR_SELECTED_OUTLINE_PX + COLOR_SELECTED_OUTLINE_OFFSET_PX)
    } else {
        0.0
    };
    COLOR_SIZE_PX + 2.0 * COLOR_MARGIN_PX + outline
}

/// The crop canvas cursor token while dragging or not.
pub fn crop_cursor_token(dragging: bool) -> &'static str {
    if dragging {
        "grabbing"
    } else {
        "grab"
    }
}

/// An option's border color token: primary on focus or
/// selection (so focus stays visible when outlines are hidden),
/// transparent otherwise.
pub fn option_border_token(focus_visible: bool, selected: bool) -> &'static str {
    if focus_visible || selected {
        "--primary-color"
    } else {
        "transparent"
    }
}

/// Section spacing before a child: every child but the first.
pub fn section_margin_block_start_px(first: bool) -> f64 {
    if first {
        0.0
    } else {
        SECTION_SPACING_PX
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn field_and_crop_caps() {
        assert_eq!(field_inline_px(500.0), 350.0);
        assert_eq!(field_inline_px(300.0), 300.0);
        assert_eq!(crop_size_px(1000.0), 320.0);
        assert_eq!(crop_size_px(360.0), 280.0);
        assert_eq!(
            checker_positions_px(CROP_CHECKER_TILE_PX),
            [(0.0, 0.0), (0.0, 12.0), (12.0, -12.0), (-12.0, 0.0)]
        );
        assert_eq!(
            checker_positions_px(SWATCH_CHECKER_TILE_PX),
            [(0.0, 0.0), (0.0, 10.0), (10.0, -10.0), (-10.0, 0.0)]
        );
    }

    #[test]
    fn phone_layout_grows_options_and_card() {
        assert!(phone_layout(600.0, 900.0));
        assert!(phone_layout(1200.0, 600.0));
        assert!(!phone_layout(601.0, 601.0));
        assert_eq!(option_size_px(42.0, 1200.0, 900.0, 48.0), 42.0);
        assert_eq!(option_size_px(40.0, 500.0, 900.0, 48.0), 48.0);
        assert_eq!(card_percent(1200.0, 900.0), 85.0);
        assert_eq!(card_percent(680.0, 900.0), 90.0);
        // Short but wide is still the phone layout.
        assert_eq!(card_percent(1200.0, 500.0), 100.0);
    }

    #[test]
    fn swatch_footprint_and_states() {
        assert_eq!(color_footprint_px(false), 48.0);
        assert_eq!(color_footprint_px(true), 58.0);
        assert_eq!(crop_cursor_token(true), "grabbing");
        assert_eq!(crop_cursor_token(false), "grab");
        assert_eq!(option_border_token(true, false), "--primary-color");
        assert_eq!(option_border_token(false, true), "--primary-color");
        assert_eq!(option_border_token(false, false), "transparent");
        assert_eq!(section_margin_block_start_px(true), 0.0);
        assert_eq!(section_margin_block_start_px(false), 20.0);
    }
}

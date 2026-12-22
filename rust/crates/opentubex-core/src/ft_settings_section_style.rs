//! The stylesheet geometry of `FtSettingsSection.scss`
//! (`src/renderer/components/FtSettingsSection/FtSettingsSection.scss`),
//! one settings section card: its body padding rhythm, nested
//! cards and notices, title, checkbox columns, and the balanced
//! select layouts.
//!
//! Caller boundary: Vue rendering, the settings content
//! container queries, and theme custom properties
//! (`--ui-density`, `--settings-row-gap`, shape corners, colors)
//! stay with the caller. There is no JavaScript unit test for
//! this stylesheet, so the tests below follow its rules.
//! Preserved quirks: each control contributes half the shared
//! row gap as its margin, and a lone select reserves balancing
//! space before it so its field, not its icons, sits centered.

/// Settings content width at or below which a section spans the
/// full width.
pub const FULL_WIDTH_CONTAINER_PX: f64 = 800.0;
/// Section header padding.
pub const HEADER_PADDING_PX: f64 = 1.0;
/// Default shared row gap; each control's margin is half of it.
pub const ROW_GAP_DEFAULT_PX: f64 = 20.0;
/// Gap between the card's blocks of controls.
pub const BODY_GAP_PX: f64 = 2.0;
/// Card content padding: 8px times UI density block, 20px
/// inline; headings end at 4px times density.
pub const BLOCK_PADDING_DENSITY_PX: f64 = 8.0;
pub const HEADING_PADDING_BLOCK_END_DENSITY_PX: f64 = 4.0;
pub const BLOCK_PADDING_INLINE_PX: f64 = 20.0;
/// End-of-card corrections: a last button row leaves the control
/// margin minus 5px, a last switch minus 6px (its label padding
/// already adds space).
pub const LAST_BUTTON_CORRECTION_PX: f64 = 5.0;
pub const LAST_SWITCH_CORRECTION_PX: f64 = 6.0;
/// First-block corrections: a first switch pads 2px above, a
/// first select or text field 6px.
pub const FIRST_SWITCH_PADDING_BLOCK_START_PX: f64 = 2.0;
pub const FIRST_FIELD_PADDING_BLOCK_START_PX: f64 = 6.0;

/// Card maximum inline size: 80% of the settings content,
/// clamped 720px..900px, centered.
pub const CARD_MAX_INLINE_MIN_PX: f64 = 720.0;
pub const CARD_MAX_INLINE_SHARE: f64 = 0.80;
pub const CARD_MAX_INLINE_MAX_PX: f64 = 900.0;
/// Nested cards/notices keep 24px of the card around them;
/// a nested card starts 20px (times density) below the block
/// above and ends 12px (times density) above the card bottom.
pub const NESTED_INSET_PX: f64 = 24.0;
pub const NESTED_CARD_MARGIN_BLOCK_START_DENSITY_PX: f64 = 20.0;
pub const NESTED_CARD_MARGIN_BLOCK_END_DENSITY_PX: f64 = 12.0;
/// Group titles below other blocks start 12px (times density)
/// down; inside a block they margin 0.5em.
pub const GROUP_TITLE_MARGIN_DENSITY_PX: f64 = 12.0;
pub const GROUP_TITLE_INNER_MARGIN_EM: f64 = 0.5;
pub const GROUP_TITLE_FONT_WEIGHT: u32 = 600;

/// Warning notice: gap 12px, at most 680px wide, padding 12px
/// block and 16px inline, tonal mix 14%, line height 1.5, icon
/// 20px wide and one line tall.
pub const NOTICE_GAP_PX: f64 = 12.0;
pub const NOTICE_MAX_INLINE_PX: f64 = 680.0;
pub const NOTICE_PADDING_BLOCK_PX: f64 = 12.0;
pub const NOTICE_PADDING_INLINE_PX: f64 = 16.0;
pub const NOTICE_BG_MIX: f64 = 0.14;
pub const NOTICE_LINE_HEIGHT: f64 = 1.5;
pub const NOTICE_ICON_INLINE_PX: f64 = 20.0;
/// Notice hue and the icon lightness clamp shares.
pub const NOTICE_HUE_DEG: f64 = 75.0;
pub const NOTICE_ICON_LIGHTNESS_MIN_SHARE: f64 = 0.5;
pub const NOTICE_ICON_LIGHTNESS_MAX_SHARE: f64 = 0.82;

/// Section title: 1.375rem/650, letter spacing -0.01em, line
/// height 1.75rem, inline margin 20px, block-end margin 20px
/// times density.
pub const TITLE_FONT_REM: f64 = 1.375;
pub const TITLE_FONT_WEIGHT: u32 = 650;
pub const TITLE_LETTER_SPACING_EM: f64 = -0.01;
pub const TITLE_LINE_HEIGHT_REM: f64 = 1.75;
pub const TITLE_MARGIN_INLINE_PX: f64 = 20.0;
pub const TITLE_MARGIN_BLOCK_END_DENSITY_PX: f64 = 20.0;
/// Title icon chip: 36px, 12px inline-end margin, 20px glyph,
/// 12% currentcolor tint fallback.
pub const TITLE_ICON_PX: f64 = 36.0;
pub const TITLE_ICON_MARGIN_INLINE_END_PX: f64 = 12.0;
pub const TITLE_ICON_GLYPH_PX: f64 = 20.0;
pub const TITLE_ICON_TINT_MIX: f64 = 0.12;

/// Checkbox columns: two, 40px apart, stacking at or below a
/// 680px settings container.
pub const CHECKBOX_COLUMNS: u32 = 2;
pub const CHECKBOX_COLUMN_GAP_PX: f64 = 40.0;
pub const CHECKBOX_STACK_CONTAINER_PX: f64 = 680.0;

/// Select indicator space in grids: 8 + 32 + 22 + 22 = 84px,
/// two columns by default, 16px column gap.
pub const SELECT_INDICATOR_SPACE_PX: f64 = 84.0;
pub const SELECT_GRID_COLUMNS: u32 = 2;
pub const SELECT_GRID_COLUMN_GAP_PX: f64 = 16.0;
/// Stacked fields keep at least 200px, 150px at or below a
/// 460px container, where grid padding inline drops to 8px.
pub const STACKED_FIELD_MIN_PX: f64 = 200.0;
pub const STACKED_FIELD_MIN_NARROW_PX: f64 = 150.0;
pub const NARROW_CONTAINER_PX: f64 = 460.0;
pub const SELECT_GRID_NARROW_PADDING_INLINE_PX: f64 = 8.0;

/// Centered input with indicators: 70px inline margins, at
/// least min(340px, width - 140px); at or below 460px margins
/// 32px and width minus 64px. The centered-settings variant
/// drops its margins entirely there.
pub const CENTERED_INPUT_MARGIN_PX: f64 = 70.0;
pub const CENTERED_INPUT_MIN_INLINE_PX: f64 = 340.0;
pub const CENTERED_INPUT_NARROW_MARGIN_PX: f64 = 32.0;
/// Phone content-sized select: reset space 22px when a changed
/// indicator shows, indicator space 8px plus the icon spaces.
pub const PHONE_SELECT_RESET_SPACE_PX: f64 = 22.0;
pub const PHONE_SELECT_INDICATOR_BASE_PX: f64 = 8.0;

/// Narrow-container (680px) tooltip and switch placement:
/// tooltips hang 25px past the end, 12px down; switches span
/// the width minus 14px and the marker gutter, margins 7px.
pub const TOOLTIP_INSET_INLINE_END_PX: f64 = -25.0;
pub const TOOLTIP_INSET_BLOCK_START_PX: f64 = 12.0;
pub const SWITCH_NARROW_INSET_PX: f64 = 14.0;
pub const SWITCH_NARROW_MARGIN_PX: f64 = 7.0;

/// Each control's margin: half the shared row gap.
pub fn control_margin_px(row_gap_px: f64) -> f64 {
    row_gap_px / 2.0
}

/// Card body block padding `(start, end)`: text starting the
/// card sits as far below its top as content ends above the
/// bottom, which includes a control's margin.
pub fn body_padding_block_px(ui_density: f64, control_margin_px: f64) -> (f64, f64) {
    let base = BLOCK_PADDING_DENSITY_PX * ui_density;
    (base + control_margin_px, base)
}

/// Card maximum inline size for a settings content width.
pub fn card_max_inline_px(content_inline_px: f64) -> f64 {
    (content_inline_px * CARD_MAX_INLINE_SHARE)
        .clamp(CARD_MAX_INLINE_MIN_PX, CARD_MAX_INLINE_MAX_PX)
}

/// Nested card/notice inline size inside the card.
pub fn nested_inline_px(card_inline_px: f64) -> f64 {
    card_inline_px - NESTED_INSET_PX
}

/// Checkbox column count at a settings container width.
pub fn checkbox_columns(container_inline_px: f64) -> u32 {
    if container_inline_px <= CHECKBOX_STACK_CONTAINER_PX {
        1
    } else {
        CHECKBOX_COLUMNS
    }
}

/// Stacked field minimum at a settings container width.
pub fn stacked_field_min_px(container_inline_px: f64) -> f64 {
    if container_inline_px <= NARROW_CONTAINER_PX {
        STACKED_FIELD_MIN_NARROW_PX
    } else {
        STACKED_FIELD_MIN_PX
    }
}

/// Balancing space before a lone select so its field centers:
/// the indicator space minus the marker gutter, giving way
/// before the field narrows past its minimum.
pub fn fitted_balance_space_px(
    container_inline_px: f64,
    stacked_field_min_px: f64,
    indicator_space_px: f64,
    marker_gutter_px: f64,
) -> f64 {
    let balance = indicator_space_px - marker_gutter_px;
    let room = container_inline_px - stacked_field_min_px - indicator_space_px - marker_gutter_px;
    room.clamp(balance.min(0.0), balance)
}

/// Centered input inline margins and minimum inline size at a
/// container width.
pub fn centered_input_px(container_inline_px: f64) -> (f64, f64) {
    if container_inline_px <= NARROW_CONTAINER_PX {
        let margin = CENTERED_INPUT_NARROW_MARGIN_PX;
        (
            margin,
            CENTERED_INPUT_MIN_INLINE_PX.min(container_inline_px - 2.0 * margin),
        )
    } else {
        let margin = CENTERED_INPUT_MARGIN_PX;
        (
            margin,
            CENTERED_INPUT_MIN_INLINE_PX.min(container_inline_px - 2.0 * margin),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn control_margin_is_half_the_row_gap() {
        assert_eq!(control_margin_px(ROW_GAP_DEFAULT_PX), 10.0);
        assert_eq!(body_padding_block_px(1.0, 10.0), (18.0, 8.0));
        assert_eq!(body_padding_block_px(0.5, 10.0), (14.0, 4.0));
    }

    #[test]
    fn card_narrows_with_the_window() {
        assert_eq!(card_max_inline_px(800.0), 720.0);
        assert_eq!(card_max_inline_px(1000.0), 800.0);
        assert_eq!(card_max_inline_px(1400.0), 900.0);
        assert_eq!(nested_inline_px(800.0), 776.0);
    }

    #[test]
    fn checkbox_columns_stack_when_narrow() {
        assert_eq!(checkbox_columns(681.0), 2);
        assert_eq!(checkbox_columns(680.0), 1);
        assert_eq!(stacked_field_min_px(461.0), 200.0);
        assert_eq!(stacked_field_min_px(460.0), 150.0);
    }

    #[test]
    fn balance_space_gives_way_before_the_field() {
        // Plenty of room: full indicator space balances the icons.
        assert_eq!(fitted_balance_space_px(800.0, 200.0, 84.0, 0.0), 84.0);
        // Tight: only what is left past the field minimum.
        assert_eq!(fitted_balance_space_px(340.0, 200.0, 84.0, 0.0), 56.0);
        // Marker gutter already reserves part of the space.
        assert_eq!(fitted_balance_space_px(800.0, 200.0, 84.0, 24.0), 60.0);
    }

    #[test]
    fn centered_input_margins_shrink_when_narrow() {
        assert_eq!(centered_input_px(800.0), (70.0, 340.0));
        assert_eq!(centered_input_px(400.0), (32.0, 336.0));
    }
}

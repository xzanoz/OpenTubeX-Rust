//! The stylesheet geometry of `FtDatePicker.css`
//! (`src/renderer/components/FtDatePicker/FtDatePicker.css`), the
//! calendar popup: title and step buttons, the day grid, and the
//! month grid that keeps the same size when switching views.
//!
//! Caller boundary: Vue rendering, dates and selection state,
//! and the theme custom properties (`--tertiary-text-color`,
//! `--destructive-color`, `--primary-text-color`,
//! `--secondary-text-color`, `--primary-color`,
//! `--text-with-main-color`, `--app-font-family`,
//! `--shape-corner-full`, and the motion tokens) stay with the
//! caller. There is no JavaScript unit test for this stylesheet,
//! so the tests below follow its rules. Preserved quirks: phone
//! day cells grow toward a touch target but never past what the
//! sheet width allows, and forced-colors mode hands the selected
//! day to the system Highlight colors.

/// Desktop calendar cell size.
pub const CELL_PX: f64 = 40.0;
/// Phone cell cap (a touch target) and the width budget it is
/// derived from: `min(48px, calc((min(100vi - 40px, 400px) -
/// 32px) / 7))`.
pub const PHONE_CELL_MAX_PX: f64 = 48.0;
pub const PHONE_VIEWPORT_MARGIN_PX: f64 = 40.0;
pub const PHONE_SHEET_MAX_PX: f64 = 400.0;
pub const PHONE_SHEET_PADDING_PX: f64 = 32.0;
/// Days per week row; month grid columns.
pub const DAYS_PER_ROW: u32 = 7;
pub const MONTH_COLUMNS: u32 = 3;
/// Popup column gap and padding: block start, block end, inline.
pub const POPUP_GAP_PX: f64 = 4.0;
pub const POPUP_PADDING_BLOCK_START_PX: f64 = 12.0;
pub const POPUP_PADDING_BLOCK_END_PX: f64 = 8.0;
pub const POPUP_PADDING_INLINE_PX: f64 = 12.0;
/// Phone calendar inline padding and block-end padding.
pub const PHONE_PADDING_INLINE_PX: f64 = 16.0;
pub const PHONE_PADDING_BLOCK_END_PX: f64 = 12.0;
/// Header gap; title gap, inline padding, text size, weight.
pub const HEADER_GAP_PX: f64 = 4.0;
pub const TITLE_GAP_PX: f64 = 8.0;
pub const TITLE_PADDING_INLINE_START_PX: f64 = 12.0;
pub const TITLE_PADDING_INLINE_END_PX: f64 = 10.0;
pub const TITLE_FONT_PX: f64 = 14.0;
pub const TITLE_WEIGHT: u32 = 600;
/// Weekday header row height, text size, and weight.
pub const WEEKDAY_BLOCK_PX: f64 = 32.0;
pub const WEEKDAY_FONT_PX: f64 = 12.0;
pub const WEEKDAY_WEIGHT: u32 = 500;
/// Day circle inset from its cell: the margin keeps neighboring
/// circles apart, so the circle is the cell minus twice this.
pub const DAY_MARGIN_PX: f64 = 2.0;
pub const DAY_FONT_PX: f64 = 14.0;
/// Month grid gap, block padding, and month inline padding.
pub const MONTHS_GAP_PX: f64 = 8.0;
pub const MONTHS_PADDING_BLOCK_PX: f64 = 8.0;
pub const MONTH_PADDING_INLINE_PX: f64 = 8.0;
pub const MONTH_FONT_PX: f64 = 14.0;
/// Actions row gap.
pub const ACTIONS_GAP_PX: f64 = 8.0;
/// Share of the primary text color in the hover and pressed
/// state layers; the selected day's hover mixes the on-primary
/// text color into the primary at the hover share.
pub const STATE_HOVER_MIX: f64 = 0.08;
pub const STATE_PRESSED_MIX: f64 = 0.12;
/// Opacity of disabled steps, days, and months.
pub const DISABLED_OPACITY: f64 = 0.38;
/// Today/current ring width, drawn inset.
pub const TODAY_RING_PX: f64 = 1.0;
/// Selected weight.
pub const SELECTED_WEIGHT: u32 = 600;

/// Phone cell size at a viewport width: up to the touch-target
/// cap, else the sheet budget split across the week.
pub fn phone_cell_px(viewport_inline_px: f64) -> f64 {
    let sheet = (viewport_inline_px - PHONE_VIEWPORT_MARGIN_PX).min(PHONE_SHEET_MAX_PX);
    PHONE_CELL_MAX_PX.min((sheet - PHONE_SHEET_PADDING_PX) / DAYS_PER_ROW as f64)
}

/// Day circle diameter inside its cell.
pub fn day_circle_px(cell_px: f64) -> f64 {
    cell_px - 2.0 * DAY_MARGIN_PX
}

/// Day grid inline size: a full week of cells.
pub fn grid_inline_px(cell_px: f64) -> f64 {
    DAYS_PER_ROW as f64 * cell_px
}

/// Month grid inline size: the day grid's size, so switching
/// views keeps the calendar's size.
pub fn months_inline_px(cell_px: f64) -> f64 {
    grid_inline_px(cell_px)
}

/// Month grid minimum block size: six week rows plus the
/// weekday header.
pub fn months_min_block_px(cell_px: f64) -> f64 {
    6.0 * cell_px + WEEKDAY_BLOCK_PX
}

/// One month cell's inline size in the three-column grid.
pub fn month_inline_px(cell_px: f64) -> f64 {
    (months_inline_px(cell_px) - (MONTH_COLUMNS - 1) as f64 * MONTHS_GAP_PX) / MONTH_COLUMNS as f64
}

/// State layer mix for a calendar button: none when disabled or
/// aria-disabled, stronger while pressed than hovered.
pub fn state_mix(enabled: bool, hover: bool, active: bool) -> f64 {
    if !enabled {
        0.0
    } else if active {
        STATE_PRESSED_MIX
    } else if hover {
        STATE_HOVER_MIX
    } else {
        0.0
    }
}

/// Button opacity: dimmed while disabled.
pub fn button_opacity(disabled: bool) -> f64 {
    if disabled {
        DISABLED_OPACITY
    } else {
        1.0
    }
}

/// Cursor for the select text and calendar buttons.
pub fn cursor(disabled: bool) -> &'static str {
    if disabled {
        "not-allowed"
    } else {
        "pointer"
    }
}

/// Title arrow rotation in degrees: flipped while expanded.
pub fn title_arrow_deg(expanded: bool) -> f64 {
    if expanded {
        180.0
    } else {
        0.0
    }
}

/// Step icon horizontal scale: mirrored in RTL so arrows point
/// the way the calendar moves.
pub fn step_icon_scale_x(rtl: bool) -> f64 {
    if rtl {
        -1.0
    } else {
        1.0
    }
}

/// Selected day colors (text, background): primary normally,
/// system Highlight colors under forced-colors.
pub fn selected_colors(forced_colors: bool) -> (&'static str, &'static str) {
    if forced_colors {
        ("HighlightText", "Highlight")
    } else {
        ("--text-with-main-color", "--primary-color")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phone_cells_grow_to_a_touch_target_within_the_sheet() {
        assert_eq!(phone_cell_px(440.0), 48.0);
        assert_eq!(phone_cell_px(1000.0), 48.0);
        assert_eq!(phone_cell_px(360.0), 288.0 / 7.0);
        assert_eq!(day_circle_px(40.0), 36.0);
        assert_eq!(day_circle_px(48.0), 44.0);
    }

    #[test]
    fn month_grid_matches_the_day_grid_size() {
        assert_eq!(grid_inline_px(40.0), 280.0);
        assert_eq!(months_inline_px(40.0), 280.0);
        assert_eq!(months_min_block_px(40.0), 272.0);
        assert_eq!(month_inline_px(40.0), 264.0 / 3.0);
    }

    #[test]
    fn state_layers_skip_disabled_buttons() {
        assert_eq!(state_mix(true, false, false), 0.0);
        assert_eq!(state_mix(true, true, false), 0.08);
        assert_eq!(state_mix(true, true, true), 0.12);
        assert_eq!(state_mix(false, true, true), 0.0);
        assert_eq!(button_opacity(true), 0.38);
        assert_eq!(button_opacity(false), 1.0);
        assert_eq!(cursor(true), "not-allowed");
        assert_eq!(cursor(false), "pointer");
    }

    #[test]
    fn arrow_and_step_icons_flip_with_state_and_direction() {
        assert_eq!(title_arrow_deg(false), 0.0);
        assert_eq!(title_arrow_deg(true), 180.0);
        assert_eq!(step_icon_scale_x(false), 1.0);
        assert_eq!(step_icon_scale_x(true), -1.0);
    }

    #[test]
    fn selected_colors_yield_to_forced_colors() {
        assert_eq!(
            selected_colors(false),
            ("--text-with-main-color", "--primary-color")
        );
        assert_eq!(selected_colors(true), ("HighlightText", "Highlight"));
    }
}

//! The stylesheet geometry of `DataSettings.css`
//! (`src/renderer/components/Settings/Data/DataSettings.css`),
//! the data settings section: highlight tiles, data rows, and the
//! Takeout import selection.
//!
//! Caller boundary: Vue rendering, the import and export actions,
//! the settings-content container queries, and the theme custom
//! properties (`--primary-text-color`, `--primary-tint`,
//! `--secondary-text-color`, `--divider-color`,
//! `--shape-corner-large`, `--shape-corner-medium`) stay with the
//! caller. There is no JavaScript unit test for this stylesheet,
//! so the tests below follow its rules. Preserved quirks: a box
//! directly before a group title loses its block-end padding
//! because the buttons' own margins already space the row, and
//! the highlight grid column minimum is `min(100%, 280px)` so a
//! narrow section still gets one full-width tile.

/// Highlight grid gap and column minimum before the container
/// cap: `repeat(auto-fit, minmax(min(100%, 280px), 1fr))`.
pub const HIGHLIGHT_GRID_GAP_PX: f64 = 12.0;
pub const HIGHLIGHT_COLUMN_MIN_PX: f64 = 280.0;
/// Share of the primary text color mixed into a highlight tile's
/// background: `color-mix(in srgb, var(--primary-text-color) 5%,
/// transparent)`.
pub const HIGHLIGHT_TEXT_MIX: f64 = 0.05;

/// Highlight tile padding and column gap; the icon column is
/// 40px in both tiles and rows.
pub const HIGHLIGHT_PADDING_PX: f64 = 16.0;
pub const COLUMN_GAP_PX: f64 = 16.0;
pub const ICON_COLUMN_PX: f64 = 40.0;
/// Data row block padding and the divider width between rows.
pub const ITEM_PADDING_BLOCK_PX: f64 = 12.0;
pub const ITEM_DIVIDER_PX: f64 = 1.0;

/// Icon square size, font size, and the primary tint share mixed
/// into its background.
pub const ICON_SIZE_PX: f64 = 40.0;
pub const ICON_FONT_PX: f64 = 18.0;
pub const ICON_TINT_MIX: f64 = 0.18;

/// Title and description sizes: title 1rem over a 1.5rem line,
/// description 0.875rem over a 1.25rem line.
pub const TITLE_FONT_REM: f64 = 1.0;
pub const TITLE_LINE_HEIGHT_REM: f64 = 1.5;
pub const DESCRIPTION_FONT_REM: f64 = 0.875;
pub const DESCRIPTION_LINE_HEIGHT_REM: f64 = 1.25;
/// Description block-start margin and formats block-start margin.
pub const DESCRIPTION_MARGIN_BLOCK_START_PX: f64 = 2.0;
pub const FORMATS_MARGIN_BLOCK_START_PX: f64 = 4.0;

/// Action row gap, and the extra block-start margin actions get
/// inside a highlight tile and in a stacked narrow row.
pub const ACTIONS_GAP_PX: f64 = 8.0;
pub const HIGHLIGHT_ACTIONS_MARGIN_BLOCK_START_PX: f64 = 12.0;
pub const STACKED_ACTIONS_MARGIN_BLOCK_START_PX: f64 = 8.0;

/// Container inline sizes at or below which a data row stacks its
/// actions below its text, and a highlight tile gives its actions
/// the full width.
pub const ITEM_STACK_MAX_CONTAINER_PX: f64 = 560.0;
pub const HIGHLIGHT_FULL_ACTIONS_MAX_CONTAINER_PX: f64 = 480.0;

/// Takeout selection maximum inline size in `rem`, and the wider
/// import variant; both also cap at 100% of the container.
pub const TAKEOUT_MAX_INLINE_REM: f64 = 36.0;
pub const TAKEOUT_IMPORT_MAX_INLINE_REM: f64 = 48.0;
/// Takeout selection gap and padding, in `em`.
pub const TAKEOUT_GAP_EM: f64 = 1.0;
pub const TAKEOUT_PADDING_EM: f64 = 1.5;

/// A box's block-end padding when it sits directly before a
/// group title: zero, overriding whatever the box otherwise has.
/// `None` means this stylesheet does not set it.
pub fn box_padding_block_end_px(next_is_group_title: bool) -> Option<f64> {
    next_is_group_title.then_some(0.0)
}

/// The highlight grid column minimum in a container: 280px, or
/// the whole container when it is narrower.
pub fn highlight_column_min_px(container_inline_px: f64) -> f64 {
    HIGHLIGHT_COLUMN_MIN_PX.min(container_inline_px)
}

/// How many auto-fit highlight columns fit a container: as many
/// minimum columns plus gaps as fit, at least one.
pub fn highlight_column_count(container_inline_px: f64) -> u32 {
    let min = highlight_column_min_px(container_inline_px);
    let fit =
        ((container_inline_px + HIGHLIGHT_GRID_GAP_PX) / (min + HIGHLIGHT_GRID_GAP_PX)).floor();
    (fit as u32).max(1)
}

/// One highlight column's inline size: the container minus the
/// gaps between columns, split evenly (`1fr` each).
pub fn highlight_column_inline_px(container_inline_px: f64, columns: u32) -> f64 {
    (container_inline_px - HIGHLIGHT_GRID_GAP_PX * (columns - 1) as f64) / columns as f64
}

/// A highlight tile's text column inline size: both paddings,
/// the icon column, and the column gap come off its width.
pub fn highlight_text_inline_px(tile_inline_px: f64) -> f64 {
    tile_inline_px - 2.0 * HIGHLIGHT_PADDING_PX - ICON_COLUMN_PX - COLUMN_GAP_PX
}

/// A data row's text column inline size in the wide layout: the
/// icon column, both column gaps, and the actions column come
/// off its width. Rows have no inline padding.
pub fn item_text_inline_px(row_inline_px: f64, actions_inline_px: f64) -> f64 {
    row_inline_px - ICON_COLUMN_PX - 2.0 * COLUMN_GAP_PX - actions_inline_px
}

/// Whether a data row carries the divider above it: every row
/// after the first (`.dataItem + .dataItem`).
pub fn item_has_divider(index: usize) -> bool {
    index > 0
}

/// Whether a data row stacks its actions below its text at a
/// settings-content container inline size.
pub fn item_stacks_actions(container_inline_px: f64) -> bool {
    container_inline_px <= ITEM_STACK_MAX_CONTAINER_PX
}

/// Whether a highlight tile's actions span both columns at a
/// settings-content container inline size.
pub fn highlight_actions_span_full(container_inline_px: f64) -> bool {
    container_inline_px <= HIGHLIGHT_FULL_ACTIONS_MAX_CONTAINER_PX
}

/// The Takeout selection's inline size: 36rem (48rem for the
/// import variant), capped at the container.
pub fn takeout_inline_px(container_inline_px: f64, rem_px: f64, import: bool) -> f64 {
    let max_rem = if import {
        TAKEOUT_IMPORT_MAX_INLINE_REM
    } else {
        TAKEOUT_MAX_INLINE_REM
    };
    (max_rem * rem_px).min(container_inline_px)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn box_before_a_group_title_loses_block_end_padding() {
        assert_eq!(box_padding_block_end_px(true), Some(0.0));
        assert_eq!(box_padding_block_end_px(false), None);
    }

    #[test]
    fn highlight_columns_auto_fit_at_280_plus_gap() {
        assert_eq!(highlight_column_min_px(800.0), 280.0);
        assert_eq!(highlight_column_min_px(200.0), 200.0);
        assert_eq!(highlight_column_count(200.0), 1);
        assert_eq!(highlight_column_count(572.0), 2);
        assert_eq!(highlight_column_count(571.0), 1);
        assert_eq!(highlight_column_inline_px(800.0, 2), 394.0);
    }

    #[test]
    fn text_columns_lose_icon_gaps_and_padding() {
        assert_eq!(highlight_text_inline_px(394.0), 306.0);
        assert_eq!(item_text_inline_px(700.0, 180.0), 448.0);
    }

    #[test]
    fn only_later_rows_have_a_divider() {
        assert!(!item_has_divider(0));
        assert!(item_has_divider(1));
        assert!(item_has_divider(5));
    }

    #[test]
    fn container_breakpoints_include_their_edges() {
        assert!(item_stacks_actions(560.0));
        assert!(!item_stacks_actions(561.0));
        assert!(highlight_actions_span_full(480.0));
        assert!(!highlight_actions_span_full(481.0));
    }

    #[test]
    fn takeout_caps_at_its_rem_maximum() {
        assert_eq!(takeout_inline_px(1000.0, 16.0, false), 576.0);
        assert_eq!(takeout_inline_px(1000.0, 16.0, true), 768.0);
        assert_eq!(takeout_inline_px(400.0, 16.0, true), 400.0);
    }
}

//! The stylesheet geometry of `WatchVideoMetadataHistory.css`
//! (`src/renderer/components/WatchVideoMetadataHistory/WatchVideoMetadataHistory.css`),
//! the prompt card that lists a video's past titles, thumbnails,
//! and descriptions in side-by-side sections.
//!
//! Caller boundary: Vue rendering, the history data, the prompt
//! shell and its `--prompt-padding-inline`, and the theme custom
//! properties (`--tertiary-text-color`, `--secondary-card-bg-color`,
//! `--shape-corner-medium`) stay with the caller. There is no
//! JavaScript unit test for this stylesheet, so the tests below
//! follow its rules. Preserved quirks: the card sizes to its
//! section count through `:has(.historySection:nth-child(n))`, so
//! a fourth section still gets three columns, and the description
//! cap is `min(30vb, 280px)`, whichever is smaller.

/// Gap between history sections, `--history-column-gap`.
pub const COLUMN_GAP_PX: f64 = 24.0;
/// Inline size each history column is budgeted in the card's
/// `max-inline-size` calculation.
pub const COLUMN_BUDGET_REM: f64 = 40.0;
/// Margin below the sections grid.
pub const SECTIONS_MARGIN_BLOCK_END_PX: f64 = 12.0;
/// Section grid column minimum before the container cap:
/// `repeat(auto-fit, minmax(min(100%, 320px), 1fr))`.
pub const SECTION_COLUMN_MIN_PX: f64 = 320.0;

/// Section heading margin below it; the top margin is zero.
pub const HEADING_MARGIN_BLOCK_END_PX: f64 = 12.0;
/// Letter spacing of the section heading, in em.
pub const HEADING_LETTER_SPACING_EM: f64 = -0.01;

/// Gap between text history entries.
pub const TEXT_HISTORY_GAP_PX: f64 = 12.0;
/// Gap between thumbnail history entries.
pub const THUMBNAIL_HISTORY_GAP_PX: f64 = 16.0;
/// Thumbnail grid column bounds before the container cap:
/// `repeat(auto-fill, minmax(min(100%, 220px), 280px))`.
pub const THUMBNAIL_COLUMN_MIN_PX: f64 = 220.0;
pub const THUMBNAIL_COLUMN_MAX_PX: f64 = 280.0;

/// Entry header gaps, block and inline.
pub const ENTRY_HEADER_GAP_BLOCK_PX: f64 = 6.0;
pub const ENTRY_HEADER_GAP_INLINE_PX: f64 = 12.0;
/// Margin below an entry header.
pub const ENTRY_HEADER_MARGIN_BLOCK_END_PX: f64 = 6.0;
/// Font size of an entry's timestamp.
pub const ENTRY_TIME_FONT_PX: f64 = 13.0;

/// Padding inside a metadata text block.
pub const METADATA_TEXT_PADDING_PX: f64 = 10.0;
/// Description block size cap: `min(30vb, 280px)`.
pub const DESCRIPTION_MAX_VB_SHARE: f64 = 0.30;
pub const DESCRIPTION_MAX_PX: f64 = 280.0;

/// Thumbnail frame aspect ratio, `16 / 9`.
pub const THUMBNAIL_ASPECT: f64 = 16.0 / 9.0;

/// How many columns the card budgets for: one, two once a second
/// section exists, three once a third does. More sections do not
/// add columns; no rule names a fourth.
pub fn history_columns(section_count: u32) -> u32 {
    section_count.clamp(1, 3)
}

/// The card's `max-inline-size`: the column budgets plus the gaps
/// between them plus both prompt inline paddings.
pub fn card_max_inline_px(section_count: u32, rem_px: f64, prompt_padding_inline_px: f64) -> f64 {
    let columns = history_columns(section_count) as f64;
    columns * COLUMN_BUDGET_REM * rem_px
        + (columns - 1.0) * COLUMN_GAP_PX
        + 2.0 * prompt_padding_inline_px
}

/// The section grid column minimum in a container: 320px, or the
/// whole container when it is narrower.
pub fn section_column_min_px(container_inline_px: f64) -> f64 {
    SECTION_COLUMN_MIN_PX.min(container_inline_px)
}

/// How many auto-fit section columns fit a container, at least one.
pub fn section_column_count(container_inline_px: f64) -> u32 {
    let min = section_column_min_px(container_inline_px);
    let fit = ((container_inline_px + COLUMN_GAP_PX) / (min + COLUMN_GAP_PX)).floor();
    (fit as u32).max(1)
}

/// One section column's inline size: the container minus the gaps
/// between columns, split evenly (`1fr` each).
pub fn section_column_inline_px(container_inline_px: f64, columns: u32) -> f64 {
    (container_inline_px - COLUMN_GAP_PX * (columns - 1) as f64) / columns as f64
}

/// How many auto-fill thumbnail columns fit a container, at least
/// one. Auto-fill keeps empty tracks, so this depends only on the
/// container, not on how many thumbnails there are.
pub fn thumbnail_column_count(container_inline_px: f64) -> u32 {
    let min = THUMBNAIL_COLUMN_MIN_PX.min(container_inline_px);
    let fit = ((container_inline_px + THUMBNAIL_HISTORY_GAP_PX) / (min + THUMBNAIL_HISTORY_GAP_PX))
        .floor();
    (fit as u32).max(1)
}

/// One thumbnail column's inline size: the even share, capped at
/// 280px; the grid centers the leftover (`justify-content: center`).
pub fn thumbnail_column_inline_px(container_inline_px: f64, columns: u32) -> f64 {
    let share =
        (container_inline_px - THUMBNAIL_HISTORY_GAP_PX * (columns - 1) as f64) / columns as f64;
    share.min(THUMBNAIL_COLUMN_MAX_PX)
}

/// A thumbnail frame's block size from its inline size, at 16/9.
/// The image fills the frame with `object-fit: contain`.
pub fn thumbnail_frame_block_px(inline_px: f64) -> f64 {
    inline_px / THUMBNAIL_ASPECT
}

/// A description block's maximum block size: 30% of the viewport
/// block size, capped at 280px. It scrolls past that.
pub fn description_max_block_px(viewport_block_px: f64) -> f64 {
    (DESCRIPTION_MAX_VB_SHARE * viewport_block_px).min(DESCRIPTION_MAX_PX)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn columns_follow_the_section_count_up_to_three() {
        assert_eq!(history_columns(0), 1);
        assert_eq!(history_columns(1), 1);
        assert_eq!(history_columns(2), 2);
        assert_eq!(history_columns(3), 3);
        assert_eq!(history_columns(4), 3);
    }

    #[test]
    fn card_max_inline_budgets_columns_gaps_and_padding() {
        assert_eq!(card_max_inline_px(1, 16.0, 24.0), 640.0 + 48.0);
        assert_eq!(card_max_inline_px(2, 16.0, 24.0), 1280.0 + 24.0 + 48.0);
        assert_eq!(card_max_inline_px(3, 16.0, 24.0), 1920.0 + 48.0 + 48.0);
        assert_eq!(
            card_max_inline_px(9, 16.0, 24.0),
            card_max_inline_px(3, 16.0, 24.0)
        );
    }

    #[test]
    fn section_columns_auto_fit_at_the_minimum_plus_gap() {
        assert_eq!(section_column_min_px(800.0), 320.0);
        assert_eq!(section_column_min_px(200.0), 200.0);
        assert_eq!(section_column_count(200.0), 1);
        assert_eq!(section_column_count(663.0), 1);
        assert_eq!(section_column_count(664.0), 2);
        assert_eq!(section_column_inline_px(664.0, 2), 320.0);
        assert_eq!(section_column_inline_px(800.0, 2), 388.0);
    }

    #[test]
    fn thumbnail_columns_auto_fill_and_cap_at_280() {
        assert_eq!(thumbnail_column_count(150.0), 1);
        assert_eq!(thumbnail_column_count(455.0), 1);
        assert_eq!(thumbnail_column_count(456.0), 2);
        assert_eq!(thumbnail_column_inline_px(456.0, 2), 220.0);
        assert_eq!(thumbnail_column_inline_px(1000.0, 2), 280.0);
        assert_eq!(thumbnail_frame_block_px(280.0), 157.5);
    }

    #[test]
    fn description_cap_is_the_smaller_of_viewport_share_and_280() {
        assert_eq!(description_max_block_px(600.0), 180.0);
        assert_eq!(description_max_block_px(2000.0), 280.0);
    }
}

//! The stylesheet geometry of `Downloads.css`
//! (`src/renderer/views/Downloads/Downloads.css`), the downloads
//! page: header, filters, and segmented download rows.
//!
//! Caller boundary: Vue rendering, download state, swipe frames,
//! and the theme custom properties (`--error-text-color`,
//! `--primary-color`, `--secondary-card-bg-color`,
//! `--secondary-text-color`, `--shape-corner-extra-small`,
//! `--shape-corner-large-increased`, `--shape-corner-medium`)
//! stay with the caller. There is no JavaScript unit test for
//! this stylesheet, so the tests below follow its rules.
//! Preserved quirks: rows form one segmented group with large
//! outer corners and tight inner ones, unrendered row shells are
//! at least as tall as their thumbnail plus padding, and the
//! transfer numbers take the output line so its height holds
//! through all phases.

/// Header gap, minimum block size, and block-end margin.
pub const HEADER_GAP_PX: f64 = 20.0;
pub const HEADER_MIN_BLOCK_PX: f64 = 40.0;
pub const HEADER_MARGIN_BLOCK_END_PX: f64 = 20.0;
/// Add-download prompt gap and minimum inline size cap.
pub const PROMPT_GAP_PX: f64 = 20.0;
pub const PROMPT_MIN_INLINE_PX: f64 = 420.0;
pub const PROMPT_MIN_VIEWPORT_SHARE: f64 = 0.75;
/// Header actions gap.
pub const HEADER_ACTIONS_GAP_PX: f64 = 8.0;
/// Later sections' block-start margin.
pub const SECTION_SPACING_PX: f64 = 28.0;
/// Search block-start margin and cap.
pub const SEARCH_MARGIN_BLOCK_START_PX: f64 = 12.0;
pub const SEARCH_MAX_INLINE_PX: f64 = 420.0;
/// Filter grid gap, track minimum, and block margins.
pub const FILTER_GAP_PX: f64 = 12.0;
pub const FILTER_TRACK_MIN_PX: f64 = 125.0;
pub const FILTER_MARGIN_BLOCK_START_PX: f64 = 16.0;
pub const FILTER_MARGIN_BLOCK_END_PX: f64 = 20.0;
/// Container breakpoints: filters drop a column at each.
pub const NARROW_MAX_CONTAINER_PX: f64 = 600.0;
pub const PHONE_MAX_CONTAINER_PX: f64 = 420.0;
/// No-results block padding.
pub const NO_RESULTS_PADDING_BLOCK_PX: f64 = 24.0;
/// Row gap and padding; compact rows pad less.
pub const ROW_GAP_PX: f64 = 20.0;
pub const ROW_PADDING_PX: f64 = 16.0;
pub const COMPACT_ROW_PADDING_PX: f64 = 12.0;
pub const COMPACT_ROW_PADDING_PHONE_PX: f64 = 8.0;
/// Swipe frame spacing: adjacent frames, and a group's first.
pub const FRAME_ADJACENT_MARGIN_PX: f64 = 2.0;
pub const FRAME_FIRST_MARGIN_PX: f64 = 10.0;
/// Thumbnail inline sizes by layout.
pub const THUMBNAIL_PX: f64 = 144.0;
pub const THUMBNAIL_NARROW_PX: f64 = 112.0;
pub const THUMBNAIL_PHONE_MAX_PX: f64 = 180.0;
pub const COMPACT_THUMBNAIL_PX: f64 = 96.0;
pub const COMPACT_THUMBNAIL_PHONE_PX: f64 = 80.0;
/// Main row gap and actions gap.
pub const MAIN_GAP_PX: f64 = 16.0;
pub const ACTIONS_GAP_PX: f64 = 6.0;
pub const COMPACT_ACTIONS_GAP_PX: f64 = 4.0;
/// Compact grid column gap, tightening on phones.
pub const COMPACT_COLUMN_GAP_PX: f64 = 12.0;
pub const COMPACT_COLUMN_GAP_PHONE_PX: f64 = 8.0;
/// Compact title line clamp.
pub const COMPACT_TITLE_LINES: u32 = 2;
/// Metadata inline size cap and viewport share.
pub const METADATA_MAX_INLINE_PX: f64 = 480.0;
pub const METADATA_VIEWPORT_SHARE: f64 = 0.65;
/// Output line height in rem, held by the transfer numbers too.
pub const OUTPUT_LINE_REM: f64 = 1.2;

/// The add-download prompt's minimum inline size:
/// `min(420px, 75vi)`.
pub fn prompt_min_inline_px(viewport_inline_px: f64) -> f64 {
    PROMPT_MIN_INLINE_PX.min(PROMPT_MIN_VIEWPORT_SHARE * viewport_inline_px)
}

/// A section's block-start margin: 0 for the first, 28px after.
pub fn section_margin_block_start_px(is_first: bool) -> f64 {
    if is_first {
        0.0
    } else {
        SECTION_SPACING_PX
    }
}

/// Filter columns by container inline size: three, two at or
/// below 600px, one at or below 420px.
pub fn filter_columns(container_inline_px: f64) -> u32 {
    if container_inline_px <= PHONE_MAX_CONTAINER_PX {
        1
    } else if container_inline_px <= NARROW_MAX_CONTAINER_PX {
        2
    } else {
        3
    }
}

/// One filter column's inline size.
pub fn filter_column_inline_px(container_inline_px: f64) -> f64 {
    let columns = filter_columns(container_inline_px);
    (container_inline_px - (columns - 1) as f64 * FILTER_GAP_PX) / columns as f64
}

/// Whether bulk actions show inline: above 600px the menu button
/// hides instead; at or below, the inline actions hide.
pub fn bulk_actions_inline(container_inline_px: f64) -> bool {
    container_inline_px > NARROW_MAX_CONTAINER_PX
}

/// A swipe frame's block-start margin: 10px opening a group, 2px
/// between frames of one group.
pub fn frame_margin_block_start_px(opens_group: bool) -> f64 {
    if opens_group {
        FRAME_FIRST_MARGIN_PX
    } else {
        FRAME_ADJACENT_MARGIN_PX
    }
}

/// A row's start and end corner radius tokens in its segmented
/// group: large-increased on the group's outer corners,
/// extra-small inside.
pub fn row_radius_tokens(opens_group: bool, is_last: bool) -> (&'static str, &'static str) {
    let start = if opens_group {
        "--shape-corner-large-increased"
    } else {
        "--shape-corner-extra-small"
    };
    let end = if is_last {
        "--shape-corner-large-increased"
    } else {
        "--shape-corner-extra-small"
    };
    (start, end)
}

/// A thumbnail's block size at 16/9.
pub fn thumbnail_block_px(inline_px: f64) -> f64 {
    inline_px * 9.0 / 16.0
}

/// An unrendered row shell's minimum block size: its thumbnail
/// plus both row paddings.
pub fn row_shell_min_block_px(compact: bool) -> f64 {
    if compact {
        thumbnail_block_px(COMPACT_THUMBNAIL_PX) + 2.0 * COMPACT_ROW_PADDING_PX
    } else {
        thumbnail_block_px(THUMBNAIL_PX) + 2.0 * ROW_PADDING_PX
    }
}

/// A thumbnail's inline size: compact rows use 96px, 80px on
/// phones; full rows 144px, 112px narrow, `min(180px, 100%)` on
/// phones.
pub fn thumbnail_inline_px(compact: bool, container_inline_px: f64) -> f64 {
    if compact {
        if container_inline_px <= PHONE_MAX_CONTAINER_PX {
            COMPACT_THUMBNAIL_PHONE_PX
        } else {
            COMPACT_THUMBNAIL_PX
        }
    } else if container_inline_px <= PHONE_MAX_CONTAINER_PX {
        THUMBNAIL_PHONE_MAX_PX.min(container_inline_px)
    } else if container_inline_px <= NARROW_MAX_CONTAINER_PX {
        THUMBNAIL_NARROW_PX
    } else {
        THUMBNAIL_PX
    }
}

/// A compact row's padding and column gap: 12px, or 8px on phones.
pub fn compact_row_spacing_px(container_inline_px: f64) -> (f64, f64) {
    if container_inline_px <= PHONE_MAX_CONTAINER_PX {
        (COMPACT_ROW_PADDING_PHONE_PX, COMPACT_COLUMN_GAP_PHONE_PX)
    } else {
        (COMPACT_ROW_PADDING_PX, COMPACT_COLUMN_GAP_PX)
    }
}

/// The compact grid areas: a progress row appears between the
/// text and summary rows while a download runs.
pub fn compact_grid_areas(has_progress: bool) -> &'static [&'static str] {
    if has_progress {
        &[
            "thumbnail text text",
            "progress progress actions",
            "summary summary actions",
            "notes notes notes",
        ]
    } else {
        &[
            "thumbnail text text",
            "thumbnail summary actions",
            "notes notes notes",
        ]
    }
}

/// The metadata block's inline size: `min(480px, 65vi)`.
pub fn metadata_inline_px(viewport_inline_px: f64) -> f64 {
    METADATA_MAX_INLINE_PX.min(METADATA_VIEWPORT_SHARE * viewport_inline_px)
}

/// The availability color token: primary, or the error color when
/// the download is missing.
pub fn availability_color_token(missing: bool) -> &'static str {
    if missing {
        "--error-text-color"
    } else {
        "--primary-color"
    }
}

/// The output line's block size in px: 1.2rem, held through all
/// phases by the transfer numbers.
pub fn output_line_block_px(rem_px: f64) -> f64 {
    OUTPUT_LINE_REM * rem_px
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prompt_and_metadata_caps() {
        assert_eq!(prompt_min_inline_px(1000.0), 420.0);
        assert_eq!(prompt_min_inline_px(400.0), 300.0);
        assert_eq!(metadata_inline_px(1000.0), 480.0);
        assert_eq!(metadata_inline_px(600.0), 390.0);
    }

    #[test]
    fn sections_and_filters_by_container() {
        assert_eq!(section_margin_block_start_px(true), 0.0);
        assert_eq!(section_margin_block_start_px(false), 28.0);
        assert_eq!(filter_columns(601.0), 3);
        assert_eq!(filter_columns(600.0), 2);
        assert_eq!(filter_columns(420.0), 1);
        assert_eq!(filter_column_inline_px(624.0), 200.0);
        assert_eq!(filter_column_inline_px(600.0), 294.0);
        assert!(bulk_actions_inline(601.0));
        assert!(!bulk_actions_inline(600.0));
    }

    #[test]
    fn segmented_group_corners_and_spacing() {
        assert_eq!(frame_margin_block_start_px(true), 10.0);
        assert_eq!(frame_margin_block_start_px(false), 2.0);
        assert_eq!(
            row_radius_tokens(true, false),
            (
                "--shape-corner-large-increased",
                "--shape-corner-extra-small"
            )
        );
        assert_eq!(
            row_radius_tokens(false, true),
            (
                "--shape-corner-extra-small",
                "--shape-corner-large-increased"
            )
        );
        assert_eq!(
            row_radius_tokens(true, true),
            (
                "--shape-corner-large-increased",
                "--shape-corner-large-increased"
            )
        );
    }

    #[test]
    fn thumbnails_and_shells() {
        assert_eq!(thumbnail_block_px(144.0), 81.0);
        assert_eq!(row_shell_min_block_px(false), 113.0);
        assert_eq!(row_shell_min_block_px(true), 78.0);
        assert_eq!(thumbnail_inline_px(false, 800.0), 144.0);
        assert_eq!(thumbnail_inline_px(false, 600.0), 112.0);
        assert_eq!(thumbnail_inline_px(false, 420.0), 180.0);
        assert_eq!(thumbnail_inline_px(false, 150.0), 150.0);
        assert_eq!(thumbnail_inline_px(true, 800.0), 96.0);
        assert_eq!(thumbnail_inline_px(true, 420.0), 80.0);
    }

    #[test]
    fn compact_rows_and_status_colors() {
        assert_eq!(compact_row_spacing_px(800.0), (12.0, 12.0));
        assert_eq!(compact_row_spacing_px(420.0), (8.0, 8.0));
        assert_eq!(compact_grid_areas(false).len(), 3);
        assert_eq!(compact_grid_areas(true)[1], "progress progress actions");
        assert_eq!(availability_color_token(false), "--primary-color");
        assert_eq!(availability_color_token(true), "--error-text-color");
        assert_eq!(output_line_block_px(16.0), 19.2);
    }
}

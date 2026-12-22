//! The stylesheet geometry of `WatchVideoDownloadPrompt.css`
//! (`src/renderer/components/WatchVideoDownloadPrompt/WatchVideoDownloadPrompt.css`),
//! the download prompt: options form, progress, and footer.
//!
//! Caller boundary: Vue rendering, FtPrompt's teleported card,
//! the download itself, and the theme custom properties
//! (`--prompt-padding-inline`, `--phone-touch-target`, and the
//! text colors) stay with the caller. There is no JavaScript unit
//! test for this stylesheet, so the tests below follow its rules.
//! Preserved quirks: the options form widens only in windows
//! larger than 600px both ways and never for an active download,
//! the progress state keeps a fixed 600px width so changing lines
//! cannot resize the prompt, and short landscape windows put the
//! header and folder row on one line each.

/// Content max block size: `calc(90vb - 80px)`, or `- 70px` at
/// widths up to 680px; uncapped in small windows.
pub const CONTENT_MAX_BLOCK_VIEWPORT_FRACTION: f64 = 0.9;
pub const CONTENT_MAX_BLOCK_OFFSET_PX: f64 = 80.0;
pub const CONTENT_MAX_BLOCK_OFFSET_NARROW_PX: f64 = 70.0;
/// Wide-window card inline size: `min(1180px, 94vi)`, narrowed to
/// `88vi` between 600px and 680px wide.
pub const CARD_MAX_INLINE_PX: f64 = 1180.0;
pub const CARD_INLINE_VIEWPORT_FRACTION: f64 = 0.94;
pub const CARD_INLINE_NARROW_FRACTION: f64 = 0.88;
/// Windows must exceed this in both dimensions for the wide card;
/// at or below it in either, the prompt fills its space.
pub const SMALL_WINDOW_MAX_PX: f64 = 600.0;
/// At or below this width grids collapse to one column.
pub const NARROW_MAX_WIDTH_PX: f64 = 680.0;
/// Header padding (block start, block end, inline).
pub const HEADER_PADDING_BLOCK_START_PX: f64 = 12.0;
pub const HEADER_PADDING_BLOCK_END_PX: f64 = 8.0;
pub const HEADER_PADDING_INLINE_PX: f64 = 14.0;
/// Kind and title font sizes in rem; the title clamps to two
/// lines in small windows, one in short ones.
pub const KIND_FONT_REM: f64 = 0.85;
pub const TITLE_FONT_REM: f64 = 1.2;
pub const TITLE_LINES_SMALL: u32 = 2;
pub const TITLE_LINES_SHORT: u32 = 1;
/// Options scroller: max block `calc(90vb - 210px)`, padding
/// (block start, block end), inline padding beyond the prompt's.
pub const OPTIONS_MAX_BLOCK_OFFSET_PX: f64 = 210.0;
pub const OPTIONS_PADDING_BLOCK_START_PX: f64 = 2.0;
pub const OPTIONS_PADDING_BLOCK_END_PX: f64 = 10.0;
pub const OPTIONS_PADDING_INLINE_EXTRA_PX: f64 = 12.0;
/// Section padding, heading size and bottom margin.
pub const SECTION_PADDING_BLOCK_PX: f64 = 10.0;
pub const SECTION_HEADING_FONT_REM: f64 = 1.0;
pub const SECTION_HEADING_MARGIN_BLOCK_END_PX: f64 = 12.0;
/// Template controls gap; full-width fields flex from 300px.
pub const TEMPLATE_GAP_PX: f64 = 12.0;
pub const FULL_WIDTH_BASIS_PX: f64 = 300.0;
/// Inputs with indicators reserve this much inline room.
pub const INPUT_INDICATOR_RESERVE_PX: f64 = 40.0;
/// Option and toggle grids: two columns, this gap.
pub const GRID_GAP_PX: f64 = 16.0;
pub const GRID_COLUMNS: u32 = 2;
/// Segment (time range) grid: `min(500px, 100%)`, this gap, and
/// the separator's top margin.
pub const SEGMENT_GRID_MAX_INLINE_PX: f64 = 500.0;
pub const SEGMENT_GRID_GAP_PX: f64 = 12.0;
pub const TIME_SEPARATOR_MARGIN_BLOCK_START_PX: f64 = 7.0;
/// Sponsor categories: two max-content columns, gaps (block,
/// inline).
pub const SPONSOR_GAP_BLOCK_PX: f64 = 2.0;
pub const SPONSOR_GAP_INLINE_PX: f64 = 18.0;
/// Disabled options opacity.
pub const DISABLED_OPACITY: f64 = 0.4;
/// Video selection scroller: `min(40vb, 360px)`, with 11px of
/// inline room for the checkboxes' state layer.
pub const SELECTION_MAX_BLOCK_VIEWPORT_FRACTION: f64 = 0.4;
pub const SELECTION_MAX_BLOCK_PX: f64 = 360.0;
pub const SELECTION_STATE_LAYER_PX: f64 = 11.0;
/// Save-template prompt: `min(420px, 75vi)`.
pub const SAVE_TEMPLATE_MAX_INLINE_PX: f64 = 420.0;
pub const SAVE_TEMPLATE_VIEWPORT_FRACTION: f64 = 0.75;
/// Progress padding (block, inline beyond the prompt's).
pub const PROGRESS_PADDING_BLOCK_PX: f64 = 30.0;
pub const PROGRESS_PADDING_INLINE_EXTRA_PX: f64 = 20.0;
/// Footer padding; an active download's footer pads more on top.
pub const FOOTER_PADDING_BLOCK_START_PX: f64 = 8.0;
pub const FOOTER_PADDING_BLOCK_END_PX: f64 = 10.0;
pub const FOOTER_PADDING_INLINE_PX: f64 = 12.0;
pub const ACTIVE_FOOTER_PADDING_BLOCK_START_PX: f64 = 30.0;
/// Folder row gap, bottom margin, and minimum block size.
pub const FOLDER_ROW_GAP_PX: f64 = 8.0;
pub const FOLDER_ROW_MARGIN_BLOCK_END_PX: f64 = 10.0;
pub const FOLDER_ROW_MIN_BLOCK_PX: f64 = 24.0;
/// Fixed progress state width, capped by the container.
pub const PROGRESS_STATE_INLINE_PX: f64 = 600.0;
/// Output and transfer lines keep one line's height through all
/// phases.
pub const OUTPUT_LINE_HEIGHT_REM: f64 = 1.2;
pub const OUTPUT_FONT_REM: f64 = 0.8;
/// Error details: `min(600px, 100%)` at this font size.
pub const ERROR_MAX_INLINE_PX: f64 = 600.0;
pub const ERROR_FONT_PX: f64 = 12.0;
/// Summary rows and the folder button get the phone touch
/// target: `var(--phone-touch-target, 48px)`.
pub const TOUCH_FALLBACK_PX: f64 = 48.0;
pub const SUMMARY_PADDING_BLOCK_PX: f64 = 12.0;
/// Short-window header: gap and block padding on one line.
pub const SHORT_HEADER_GAP_PX: f64 = 8.0;
pub const SHORT_HEADER_PADDING_BLOCK_PX: f64 = 4.0;
pub const SHORT_FOOTER_GAP_PX: f64 = 12.0;
/// At or below this height the window is short regardless of
/// orientation; landscape counts as short up to 600px.
pub const SHORT_MAX_HEIGHT_PX: f64 = 400.0;

/// Whether the window is small: at most 600px in either
/// dimension, so the prompt fills its space uncapped.
pub fn small_window(width_px: f64, height_px: f64) -> bool {
    width_px <= SMALL_WINDOW_MAX_PX || height_px <= SMALL_WINDOW_MAX_PX
}

/// The card's inline size in a wide window: `min(1180px, 94vi)`,
/// or `88vi` when 600px < width <= 680px. None when the window is
/// small or a download is active, keeping the prompt to its
/// content or the phone's full width.
pub fn card_inline_px(width_px: f64, height_px: f64, active_download: bool) -> Option<f64> {
    if active_download || small_window(width_px, height_px) {
        None
    } else if width_px <= NARROW_MAX_WIDTH_PX {
        Some(CARD_INLINE_NARROW_FRACTION * width_px)
    } else {
        Some(CARD_MAX_INLINE_PX.min(CARD_INLINE_VIEWPORT_FRACTION * width_px))
    }
}

/// The content's max block size: `calc(90vb - 80px)`, `- 70px` at
/// widths up to 680px, uncapped in small windows.
pub fn content_max_block_px(width_px: f64, height_px: f64) -> Option<f64> {
    if small_window(width_px, height_px) {
        None
    } else {
        let offset = if width_px <= NARROW_MAX_WIDTH_PX {
            CONTENT_MAX_BLOCK_OFFSET_NARROW_PX
        } else {
            CONTENT_MAX_BLOCK_OFFSET_PX
        };
        Some(CONTENT_MAX_BLOCK_VIEWPORT_FRACTION * height_px - offset)
    }
}

/// The options scroller's max block size: `calc(90vb - 210px)`,
/// uncapped in small windows where it flexes instead.
pub fn options_max_block_px(width_px: f64, height_px: f64) -> Option<f64> {
    if small_window(width_px, height_px) {
        None
    } else {
        Some(CONTENT_MAX_BLOCK_VIEWPORT_FRACTION * height_px - OPTIONS_MAX_BLOCK_OFFSET_PX)
    }
}

/// Option, toggle, and sponsor grid columns: two, collapsing to
/// one at widths up to 680px (sponsor categories too; the option
/// grids also collapse in small windows of any width).
pub fn grid_columns(width_px: f64, height_px: f64) -> u32 {
    if width_px <= NARROW_MAX_WIDTH_PX || small_window(width_px, height_px) {
        1
    } else {
        GRID_COLUMNS
    }
}

/// One grid column's inline size: the container minus gaps,
/// split evenly (`minmax(0, 1fr)` each).
pub fn grid_column_inline_px(container_inline_px: f64, columns: u32) -> f64 {
    (container_inline_px - GRID_GAP_PX * (columns - 1) as f64) / columns as f64
}

/// The segment grid's inline size: `min(500px, 100%)`.
pub fn segment_grid_inline_px(container_inline_px: f64) -> f64 {
    SEGMENT_GRID_MAX_INLINE_PX.min(container_inline_px)
}

/// An input with indicators' inline size: the container minus
/// the 40px reserve, which also becomes its inline-end margin.
pub fn input_with_indicators_inline_px(container_inline_px: f64) -> f64 {
    container_inline_px - INPUT_INDICATOR_RESERVE_PX
}

/// The video selection scroller's max block size:
/// `min(40vb, 360px)`.
pub fn selection_max_block_px(viewport_block_px: f64) -> f64 {
    (SELECTION_MAX_BLOCK_VIEWPORT_FRACTION * viewport_block_px).min(SELECTION_MAX_BLOCK_PX)
}

/// The save-template prompt's inline size: `min(420px, 75vi)`.
pub fn save_template_inline_px(viewport_inline_px: f64) -> f64 {
    SAVE_TEMPLATE_MAX_INLINE_PX.min(SAVE_TEMPLATE_VIEWPORT_FRACTION * viewport_inline_px)
}

/// The progress state's inline size: fixed 600px so changing
/// lines cannot resize the prompt, capped by the container.
pub fn progress_state_inline_px(container_inline_px: f64) -> f64 {
    PROGRESS_STATE_INLINE_PX.min(container_inline_px)
}

/// The footer's top padding: more while a download is active.
pub fn footer_padding_block_start_px(active_download: bool) -> f64 {
    if active_download {
        ACTIVE_FOOTER_PADDING_BLOCK_START_PX
    } else {
        FOOTER_PADDING_BLOCK_START_PX
    }
}

/// Whether the window is short: height at most 400px, or
/// landscape with height at most 600px, so the header and folder
/// row each take one line.
pub fn short_window(height_px: f64, landscape: bool) -> bool {
    height_px <= SHORT_MAX_HEIGHT_PX || (landscape && height_px <= SMALL_WINDOW_MAX_PX)
}

/// The title's line clamp: one line in short windows, two in
/// small ones, unclamped otherwise.
pub fn title_line_clamp(width_px: f64, height_px: f64, landscape: bool) -> Option<u32> {
    if short_window(height_px, landscape) {
        Some(TITLE_LINES_SHORT)
    } else if small_window(width_px, height_px) {
        Some(TITLE_LINES_SMALL)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wide_card_only_for_options_in_large_windows() {
        assert_eq!(card_inline_px(1400.0, 900.0, false), Some(1180.0));
        assert_eq!(card_inline_px(1000.0, 900.0, false), Some(940.0));
        assert_eq!(card_inline_px(640.0, 900.0, false), Some(0.88 * 640.0));
        assert_eq!(card_inline_px(680.0, 900.0, false), Some(0.88 * 680.0));
        assert_eq!(card_inline_px(600.0, 900.0, false), None);
        assert_eq!(card_inline_px(1400.0, 600.0, false), None);
        assert_eq!(card_inline_px(1400.0, 900.0, true), None);
    }

    #[test]
    fn max_block_sizes_uncap_in_small_windows() {
        assert_eq!(content_max_block_px(1400.0, 900.0), Some(730.0));
        assert_eq!(content_max_block_px(640.0, 900.0), Some(740.0));
        assert_eq!(content_max_block_px(500.0, 900.0), None);
        assert_eq!(content_max_block_px(1400.0, 500.0), None);
        assert_eq!(options_max_block_px(1400.0, 900.0), Some(600.0));
        assert_eq!(options_max_block_px(1400.0, 500.0), None);
    }

    #[test]
    fn grids_collapse_when_narrow_or_small() {
        assert_eq!(grid_columns(1400.0, 900.0), 2);
        assert_eq!(grid_columns(680.0, 900.0), 1);
        assert_eq!(grid_columns(1400.0, 500.0), 1);
        assert_eq!(grid_column_inline_px(816.0, 2), 400.0);
        assert_eq!(grid_column_inline_px(816.0, 1), 816.0);
    }

    #[test]
    fn capped_widths_and_reserves() {
        assert_eq!(segment_grid_inline_px(800.0), 500.0);
        assert_eq!(segment_grid_inline_px(400.0), 400.0);
        assert_eq!(input_with_indicators_inline_px(400.0), 360.0);
        assert_eq!(selection_max_block_px(1200.0), 360.0);
        assert_eq!(selection_max_block_px(600.0), 240.0);
        assert_eq!(save_template_inline_px(800.0), 420.0);
        assert_eq!(save_template_inline_px(400.0), 300.0);
        assert_eq!(progress_state_inline_px(800.0), 600.0);
        assert_eq!(progress_state_inline_px(400.0), 400.0);
    }

    #[test]
    fn short_windows_clamp_the_title_to_one_line() {
        assert!(short_window(400.0, false));
        assert!(short_window(600.0, true));
        assert!(!short_window(601.0, true));
        assert!(!short_window(500.0, false));
        assert_eq!(title_line_clamp(1400.0, 900.0, false), None);
        assert_eq!(title_line_clamp(500.0, 900.0, false), Some(2));
        assert_eq!(title_line_clamp(900.0, 500.0, true), Some(1));
        assert_eq!(footer_padding_block_start_px(true), 30.0);
        assert_eq!(footer_padding_block_start_px(false), 8.0);
    }
}

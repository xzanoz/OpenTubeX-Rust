//! The stylesheet geometry of `FtEmotePicker.css`
//! (`src/renderer/components/FtEmotePicker/FtEmotePicker.css`), the
//! emote picker: a fixed search field over a scrolling grid of
//! emote buttons grouped in sections.
//!
//! Caller boundary: Vue rendering, the emote data, search and
//! selection state, and the theme custom properties
//! (`--secondary-text-color`, `--shape-corner-small`,
//! `--side-nav-hover-color`, `--primary-text-color`) stay with the
//! caller. There is no JavaScript unit test for this stylesheet,
//! so the tests below follow its rules. Preserved quirks: the
//! search stays above the scroller because only the scroller
//! flexes, the grid columns are `minmax(40px, 1fr)` auto-fill, and
//! a locked emote's image is dimmed and fully grayscaled while its
//! lock badge sits in the button's end corner.

/// Gap between the search field and the scroller.
pub const PICKER_GAP_PX: f64 = 8.0;
/// Margin above each section after the first.
pub const SECTION_MARGIN_BLOCK_START_PX: f64 = 8.0;
/// Section title margin below it (the top margin is zero), font
/// size in rem, and weight.
pub const SECTION_TITLE_MARGIN_BLOCK_END_PX: f64 = 4.0;
pub const SECTION_TITLE_FONT_SIZE_REM: f64 = 0.75;
pub const SECTION_TITLE_FONT_WEIGHT: u32 = 600;

/// The grid's minimum column size: `minmax(40px, 1fr)`.
pub const GRID_COLUMN_MIN_PX: f64 = 40.0;
/// Gap between grid cells.
pub const GRID_GAP_PX: f64 = 2.0;

/// Emote button block size and its padding on every side.
pub const EMOTE_BLOCK_PX: f64 = 40.0;
pub const EMOTE_PADDING_PX: f64 = 4.0;
/// The emote image's maximum block size; inline it caps at 100%
/// of the button's content box, `object-fit: contain`.
pub const EMOTE_IMAGE_MAX_BLOCK_PX: f64 = 28.0;
/// Opacity and grayscale of a locked emote's image.
pub const LOCKED_IMAGE_OPACITY: f64 = 0.45;
pub const LOCKED_IMAGE_GRAYSCALE: f64 = 1.0;
/// Lock badge inset from the button's block and inline ends, and
/// its font size in rem.
pub const LOCK_INSET_PX: f64 = 2.0;
pub const LOCK_FONT_SIZE_REM: f64 = 0.75;

/// Empty-state message block padding and font size in rem.
pub const EMPTY_PADDING_BLOCK_PX: f64 = 12.0;
pub const EMPTY_FONT_SIZE_REM: f64 = 0.875;

/// How many auto-fill columns fit a grid inline size: each column
/// takes at least the minimum plus one gap, and there is always
/// at least one column.
pub fn grid_columns(grid_inline_px: f64) -> u32 {
    let fit = ((grid_inline_px + GRID_GAP_PX) / (GRID_COLUMN_MIN_PX + GRID_GAP_PX)).floor();
    if fit < 1.0 {
        1
    } else {
        fit as u32
    }
}

/// One column's inline size: the `1fr` share after the gaps
/// between columns come off.
pub fn grid_column_inline_px(grid_inline_px: f64) -> f64 {
    let columns = f64::from(grid_columns(grid_inline_px));
    (grid_inline_px - (columns - 1.0) * GRID_GAP_PX) / columns
}

/// The emote button's content inline size at a column width: the
/// padding comes off both sides.
pub fn emote_content_inline_px(column_inline_px: f64) -> f64 {
    column_inline_px - 2.0 * EMOTE_PADDING_PX
}

/// The emote button's content block size.
pub fn emote_content_block_px() -> f64 {
    EMOTE_BLOCK_PX - 2.0 * EMOTE_PADDING_PX
}

/// The tallest the emote image renders: its own cap, which the
/// button's content block size already accommodates.
pub fn emote_image_block_px() -> f64 {
    EMOTE_IMAGE_MAX_BLOCK_PX.min(emote_content_block_px())
}

/// The margin above a section: only sections after the first get
/// one (`.emotePickerSection + .emotePickerSection`).
pub fn section_margin_block_start_px(section_index: u32) -> f64 {
    if section_index == 0 {
        0.0
    } else {
        SECTION_MARGIN_BLOCK_START_PX
    }
}

/// The cursor over an emote button: `default` when aria-disabled,
/// `pointer` otherwise.
pub fn emote_cursor(aria_disabled: bool) -> &'static str {
    if aria_disabled {
        "default"
    } else {
        "pointer"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn columns_auto_fill_at_the_minimum_size() {
        assert_eq!(grid_columns(40.0), 1);
        assert_eq!(grid_columns(82.0), 2);
        assert_eq!(grid_columns(320.0), 7);
        assert_eq!(grid_columns(30.0), 1);
    }

    #[test]
    fn columns_share_what_the_gaps_leave() {
        assert_eq!(grid_column_inline_px(82.0), 40.0);
        assert_eq!(grid_column_inline_px(166.0), 40.0);
        assert_eq!(grid_column_inline_px(320.0), 44.0);
    }

    #[test]
    fn emote_content_loses_its_padding() {
        assert_eq!(emote_content_inline_px(40.0), 32.0);
        assert_eq!(emote_content_block_px(), 32.0);
        assert_eq!(emote_image_block_px(), 28.0);
    }

    #[test]
    fn only_later_sections_get_a_top_margin() {
        assert_eq!(section_margin_block_start_px(0), 0.0);
        assert_eq!(section_margin_block_start_px(1), 8.0);
        assert_eq!(section_margin_block_start_px(3), 8.0);
    }

    #[test]
    fn disabled_emotes_lose_the_pointer_cursor() {
        assert_eq!(emote_cursor(false), "pointer");
        assert_eq!(emote_cursor(true), "default");
    }
}

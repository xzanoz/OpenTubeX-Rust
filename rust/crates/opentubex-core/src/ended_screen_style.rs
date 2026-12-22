//! `src/renderer/components/FtShakaVideoPlayer/opentubex/endedScreen.css`:
//! end-screen recommendation grid, the phone band between the
//! player controls, and the autoplay countdown card.
//!
//! Caller boundary: player state, measured control insets
//! (`--ended-screen-top`/`bottom`), theme roundness, and rendering
//! stay with the caller. No JavaScript unit test covers this
//! stylesheet; tests follow its rules.

pub const SCREEN_Z: i32 = 2;
pub const GRID_INSET: (f64, f64, f64) = (0.12, 0.08, 0.22);
pub const GRID_COLUMNS: u32 = 3;
pub const GRID_ROWS: u32 = 2;
pub const GRID_NARROW_COLUMNS: u32 = 2;
pub const GRID_NARROW_MAX_WIDTH_PX: f64 = 500.0;
pub const GRID_GAP_MIN_PX: f64 = 6.0;
pub const GRID_GAP_CQW: f64 = 0.015;
pub const GRID_GAP_MAX_PX: f64 = 16.0;
pub const APPEAR_MS: u32 = 300;
pub const CARD_RADIUS_BASE_PX: f64 = 6.0;
pub const BLUR_PX: f64 = 20.0;
pub const TITLE_PADDING_MIN_PX: f64 = 3.0;
pub const TITLE_PADDING_CQW: f64 = 0.0075;
pub const TITLE_PADDING_MAX_PX: f64 = 10.0;
pub const TITLE_FONT_MIN_PX: f64 = 8.0;
pub const TITLE_FONT_CQW: f64 = 0.0155;
pub const TITLE_FONT_MAX_PX: f64 = 20.0;
pub const TITLE_WEIGHT: u32 = 600;
pub const TITLE_LINE_HEIGHT: f64 = 1.2;
pub const TITLE_LINES: u32 = 2;
pub const FOCUS_OUTLINE_PX: f64 = 2.0;
pub const FOCUS_OUTLINE_OFFSET_PX: f64 = 2.0;
pub const BAND_PADDING_PX: f64 = 10.0;
pub const BAND_PADDING_SHORT_PX: f64 = 4.0;
pub const BAND_GAP_PX: f64 = 12.0;
pub const REPLAY_SIZE_PX: f64 = 32.0;
pub const DEFAULT_BOTTOM_INSET_PX: f64 = 76.0;
pub const DURATION_INSET_PX: f64 = 4.0;
pub const DURATION_PADDING: (f64, f64) = (1.0, 4.0);
pub const DURATION_RADIUS_BASE_PX: f64 = 3.0;
pub const DURATION_FONT_PX: f64 = 11.0;
pub const PHONE_TITLE_FONT_PX: f64 = 13.0;
pub const PHONE_TITLE_LINE_HEIGHT: f64 = 1.25;
pub const AUTHOR_FONT_PX: f64 = 12.0;
pub const AUTHOR_LINE_HEIGHT: f64 = 1.3;
pub const AUTHOR_MARGIN_TOP_PX: f64 = 2.0;
pub const HEADING_FONT_PX: f64 = 12.0;
pub const HEADING_LINE_HEIGHT: f64 = 1.5;
pub const REPLAY_GAP_PX: f64 = 6.0;
pub const REPLAY_PADDING_INLINE: (f64, f64) = (10.0, 14.0);
pub const REPLAY_FONT_PX: f64 = 13.0;
pub const REPLAY_WEIGHT: u32 = 600;
pub const PORTRAIT_MAX_WIDTH_PX: f64 = 560.0;
pub const PORTRAIT_MAX_HEIGHT_PX: f64 = 380.0;
pub const PORTRAIT_HEADING_SIZE_PX: f64 = 18.0;
pub const PORTRAIT_INSET_INLINE_PX: f64 = 14.0;
pub const PORTRAIT_TEXT_EXTRA_PX: f64 = 64.0;
pub const DROP_AUTHOR_BELOW_PX: f64 = 200.0;
pub const DROP_HEADING_BELOW_PX: f64 = 190.0;
pub const ONE_LINE_BELOW_PX: f64 = 170.0;
pub const DROP_TITLE_BELOW_PX: f64 = 152.0;
pub const ROW_COLUMNS: u32 = 3;
pub const ROW_WIDE_COLUMNS: u32 = 4;
pub const ROW_WIDE_MIN_WIDTH_PX: f64 = 760.0;
pub const ROW_INLINE_GUTTER_PX: f64 = 40.0;
pub const ROW_CARD_TEXT_PX: f64 = 64.0;
pub const ROW_TITLE_MARGIN_TOP_PX: f64 = 10.0;
pub const ROW_AUTHOR_MARGIN_TOP_PX: f64 = 4.0;
pub const COUNTDOWN_Z: i32 = 13;
pub const COUNTDOWN_PADDING_PX: f64 = 20.0;
pub const COUNTDOWN_NARROW_PADDING_PX: f64 = 16.0;
pub const COUNTDOWN_NARROW_MAX_WIDTH_PX: f64 = 600.0;
pub const COUNTDOWN_CARD_MAX_PX: f64 = 440.0;
pub const COUNTDOWN_CARD_FRACTION: f64 = 0.65;
pub const COUNTDOWN_CARD_NARROW_MAX_PX: f64 = 360.0;
pub const COUNTDOWN_HEADING_FONT_PX: f64 = 15.0;
pub const COUNTDOWN_HEADING_MARGIN_END_PX: f64 = 12.0;
pub const COUNTDOWN_RADIUS_BASE_PX: f64 = 8.0;
pub const COUNTDOWN_DURATION_PADDING: (f64, f64) = (2.0, 4.0);
pub const COUNTDOWN_DURATION_FONT_PX: f64 = 13.0;
pub const COUNTDOWN_TITLE_FONT_PX: f64 = 18.0;
pub const COUNTDOWN_TITLE_MARGIN_TOP_PX: f64 = 12.0;
pub const COUNTDOWN_AUTHOR_FONT_PX: f64 = 14.0;
pub const COUNTDOWN_ACTIONS_GAP_PX: f64 = 8.0;
pub const COUNTDOWN_ACTIONS_MARGIN_TOP_PX: f64 = 14.0;
pub const COUNTDOWN_BUTTON_MIN_BLOCK_PX: f64 = 36.0;
pub const COUNTDOWN_BUTTON_PADDING: (f64, f64) = (8.0, 14.0);
pub const COUNTDOWN_BUTTON_FONT_PX: f64 = 14.0;
pub const COMPACT_CARD_MAX_PX: f64 = 680.0;
pub const COMPACT_CARD_FRACTION: f64 = 0.92;
pub const COMPACT_COLUMNS: (f64, f64) = (120.0, 160.0);
pub const COMPACT_COLUMN_GAP_PX: f64 = 14.0;
pub const COMPACT_BUTTON_MIN_BLOCK_PX: f64 = 32.0;
pub const TINY_COLUMNS: (f64, f64) = (80.0, 112.0);
pub const TINY_COLUMN_GAP_PX: f64 = 8.0;
pub const TINY_BUTTON_MIN_BLOCK_PX: f64 = 26.0;
pub const TINY_BUTTON_FONT_PX: f64 = 9.0;

fn clamp(value: f64, min: f64, max: f64) -> f64 {
    value.clamp(min, max)
}

/// Recommendation grid rectangle inside the player:
/// (inline start, block start, inline size, block size).
pub fn grid_rect(width_px: f64, height_px: f64) -> (f64, f64, f64, f64) {
    (
        GRID_INSET.1 * width_px,
        GRID_INSET.0 * height_px,
        (1.0 - 2.0 * GRID_INSET.1) * width_px,
        (1.0 - GRID_INSET.0 - GRID_INSET.2) * height_px,
    )
}

pub fn grid_columns(width_px: f64) -> u32 {
    if width_px < GRID_NARROW_MAX_WIDTH_PX {
        GRID_NARROW_COLUMNS
    } else {
        GRID_COLUMNS
    }
}

/// Visible recommendations in the grid; narrow hides from the 5th.
pub fn grid_visible(width_px: f64) -> u32 {
    grid_columns(width_px) * GRID_ROWS
}

pub fn grid_gap_px(width_px: f64) -> f64 {
    clamp(GRID_GAP_CQW * width_px, GRID_GAP_MIN_PX, GRID_GAP_MAX_PX)
}

pub fn title_padding_px(width_px: f64) -> f64 {
    clamp(
        TITLE_PADDING_CQW * width_px,
        TITLE_PADDING_MIN_PX,
        TITLE_PADDING_MAX_PX,
    )
}

pub fn title_font_px(width_px: f64) -> f64 {
    clamp(
        TITLE_FONT_CQW * width_px,
        TITLE_FONT_MIN_PX,
        TITLE_FONT_MAX_PX,
    )
}

/// Phone band between the controls: (start, end, available).
/// Short players tighten the band padding below 152px height.
pub fn phone_band(height_px: f64, top_inset_px: f64, bottom_inset_px: f64) -> (f64, f64, f64) {
    let padding = if height_px < DROP_TITLE_BELOW_PX {
        BAND_PADDING_SHORT_PX
    } else {
        BAND_PADDING_PX
    };
    let start = top_inset_px + padding;
    let end = height_px - bottom_inset_px - padding;
    (start, end, end - start)
}

/// Phone layout mode from the container size.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PhoneLayout {
    /// First recommendation beside its title, Replay underneath.
    Single,
    /// A row of cards below a heading with Replay.
    Row,
}

pub fn phone_layout(width_px: f64, height_px: f64) -> PhoneLayout {
    if width_px < PORTRAIT_MAX_WIDTH_PX || height_px < PORTRAIT_MAX_HEIGHT_PX {
        PhoneLayout::Single
    } else {
        PhoneLayout::Row
    }
}

/// Single-layout thumbnail and total layout sizes.
pub fn single_sizes(width_px: f64, available_block_px: f64) -> (f64, f64) {
    let thumbnail = (0.45 * width_px).min(available_block_px * 16.0 / 9.0);
    let layout = available_block_px.min(
        (thumbnail * 9.0 / 16.0)
            .max(PORTRAIT_HEADING_SIZE_PX + REPLAY_SIZE_PX + PORTRAIT_TEXT_EXTRA_PX),
    );
    (thumbnail, layout)
}

/// What short single-layout players drop, in order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShortDrops {
    pub author: bool,
    pub heading: bool,
    pub title_lines: u32,
    pub title: bool,
}

pub fn short_drops(height_px: f64) -> ShortDrops {
    ShortDrops {
        author: height_px < DROP_AUTHOR_BELOW_PX,
        heading: height_px < DROP_HEADING_BELOW_PX,
        title_lines: if height_px < ONE_LINE_BELOW_PX { 1 } else { 2 },
        title: height_px < DROP_TITLE_BELOW_PX,
    }
}

/// Row-layout column count; the fourth card appears at 760px.
pub fn row_columns(width_px: f64) -> u32 {
    if width_px >= ROW_WIDE_MIN_WIDTH_PX {
        ROW_WIDE_COLUMNS
    } else {
        ROW_COLUMNS
    }
}

/// Row card inline size: fit the columns across, or the available
/// height after header, gap, and card text at 16/9.
pub fn row_card_px(width_px: f64, available_block_px: f64) -> f64 {
    let columns = f64::from(row_columns(width_px));
    let across = (width_px - ROW_INLINE_GUTTER_PX - (columns - 1.0) * BAND_GAP_PX) / columns;
    let down = (available_block_px - REPLAY_SIZE_PX - BAND_GAP_PX - ROW_CARD_TEXT_PX) * 16.0 / 9.0;
    across.min(down)
}

/// Row content inline size (header and grid share it).
pub fn row_inline_px(width_px: f64, available_block_px: f64) -> f64 {
    let columns = f64::from(row_columns(width_px));
    columns * row_card_px(width_px, available_block_px) + (columns - 1.0) * BAND_GAP_PX
}

/// Replay button radius: half its size, scaled by roundness.
pub fn replay_radius_px(roundness: f64) -> f64 {
    REPLAY_SIZE_PX / 2.0 * roundness
}

/// Countdown card inline size for the normal, compact, and tiny
/// variants; narrow screens cap the normal card instead.
pub fn countdown_card_px(container_px: f64, width_px: f64, compact: bool, tiny: bool) -> f64 {
    if tiny {
        container_px
    } else if compact {
        COMPACT_CARD_MAX_PX.min(COMPACT_CARD_FRACTION * container_px)
    } else if width_px <= COUNTDOWN_NARROW_MAX_WIDTH_PX {
        container_px.min(COUNTDOWN_CARD_NARROW_MAX_PX)
    } else {
        COUNTDOWN_CARD_MAX_PX.min(COUNTDOWN_CARD_FRACTION * container_px)
    }
}

pub fn countdown_padding_px(width_px: f64) -> f64 {
    if width_px <= COUNTDOWN_NARROW_MAX_WIDTH_PX {
        COUNTDOWN_NARROW_PADDING_PX
    } else {
        COUNTDOWN_PADDING_PX
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grid_geometry() {
        assert_eq!(grid_rect(1000.0, 500.0), (80.0, 60.0, 840.0, 330.0));
        assert_eq!(grid_columns(499.0), 2);
        assert_eq!(grid_visible(499.0), 4);
        assert_eq!(grid_visible(500.0), 6);
        assert_eq!(grid_gap_px(200.0), 6.0);
        assert_eq!(grid_gap_px(1000.0), 15.0);
        assert_eq!(grid_gap_px(2000.0), 16.0);
    }

    #[test]
    fn title_clamps() {
        assert_eq!(title_padding_px(100.0), 3.0);
        assert_eq!(title_padding_px(1000.0), 7.5);
        assert_eq!(title_font_px(100.0), 8.0);
        assert_eq!(title_font_px(2000.0), 20.0);
    }

    #[test]
    fn phone_band_and_layout() {
        assert_eq!(phone_band(400.0, 0.0, 76.0), (10.0, 314.0, 304.0));
        assert_eq!(phone_band(140.0, 0.0, 76.0), (4.0, 60.0, 56.0));
        assert_eq!(phone_layout(559.0, 500.0), PhoneLayout::Single);
        assert_eq!(phone_layout(800.0, 379.0), PhoneLayout::Single);
        assert_eq!(phone_layout(560.0, 380.0), PhoneLayout::Row);
        let (thumb, layout) = single_sizes(400.0, 200.0);
        assert_eq!(thumb, 180.0);
        assert_eq!(layout, 114.0);
    }

    #[test]
    fn short_drops_in_order() {
        assert_eq!(
            short_drops(250.0),
            ShortDrops {
                author: false,
                heading: false,
                title_lines: 2,
                title: false
            }
        );
        assert_eq!(
            short_drops(160.0),
            ShortDrops {
                author: true,
                heading: true,
                title_lines: 1,
                title: false
            }
        );
        assert!(short_drops(151.0).title);
    }

    #[test]
    fn row_and_countdown() {
        assert_eq!(row_columns(759.0), 3);
        assert_eq!(row_columns(760.0), 4);
        assert!((row_card_px(700.0, 500.0) - 212.0).abs() < 1e-9);
        assert!((row_inline_px(700.0, 500.0) - 660.0).abs() < 1e-9);
        assert_eq!(replay_radius_px(1.0), 16.0);
        assert_eq!(countdown_card_px(1000.0, 1000.0, false, false), 440.0);
        assert_eq!(countdown_card_px(500.0, 500.0, false, false), 360.0);
        assert_eq!(countdown_card_px(500.0, 500.0, true, false), 460.0);
        assert_eq!(countdown_card_px(500.0, 500.0, true, true), 500.0);
        assert_eq!(countdown_padding_px(600.0), 16.0);
    }
}

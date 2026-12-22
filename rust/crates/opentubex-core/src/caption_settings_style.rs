//! The stylesheet geometry of `CaptionSettings.css`
//! (`src/renderer/components/Settings/Playback/CaptionSettings.css`),
//! the caption sample preview in playback settings, laid out like
//! Shaka's caption region.
//!
//! Caller boundary: Vue rendering, the caption settings and
//! sample text, the container the `cqb`/`cqi` units resolve
//! against, and the theme custom properties
//! (`--shape-corner-medium`, `--shape-corner-extra-small`) stay
//! with the caller. There is no JavaScript unit test for this
//! stylesheet, so the tests below follow its rules. Preserved
//! quirks: the preview is inset 5% of its height and width, but
//! percentage padding resolves against the width, so the block
//! padding is written as 5% of the height variable instead; and
//! the maximum inline size's `clamp` floor of 720px can exceed a
//! narrow container, where the preview simply fills it.

/// Preview height clamp bounds and preferred share of the
/// container block size: `clamp(96px, 30cqb, 240px)`. Short
/// settings windows shrink it to keep room for the rows below.
pub const PREVIEW_HEIGHT_MIN_PX: f64 = 96.0;
pub const PREVIEW_HEIGHT_CONTAINER_SHARE: f64 = 0.30;
pub const PREVIEW_HEIGHT_MAX_PX: f64 = 240.0;
/// Preview maximum inline size clamp bounds and preferred share
/// of the container inline size: `clamp(720px, 80cqi, 900px)`, as
/// wide as the settings card under it on wide windows.
pub const PREVIEW_MAX_INLINE_MIN_PX: f64 = 720.0;
pub const PREVIEW_MAX_INLINE_CONTAINER_SHARE: f64 = 0.80;
pub const PREVIEW_MAX_INLINE_MAX_PX: f64 = 900.0;
/// Inset of the caption region on each side, as a share of the
/// preview height (block) and of the containing width (inline).
pub const PREVIEW_INSET_SHARE: f64 = 0.05;
/// Block-start margin above the preview; inline margins are auto,
/// centering it.
pub const PREVIEW_MARGIN_BLOCK_START_PX: f64 = 12.0;
/// Preview line height multiplier.
pub const PREVIEW_LINE_HEIGHT: f64 = 1.4;
/// Preview background gradient angle and stops:
/// `linear-gradient(135deg, #576574, #222f3e)`.
pub const PREVIEW_GRADIENT_ANGLE_DEG: f64 = 135.0;
pub const PREVIEW_GRADIENT_STOPS: [&str; 2] = ["#576574", "#222f3e"];

/// Where the caption row sits in the preview column
/// (`.captionRow-top`/`-center`/`-bottom`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaptionRow {
    Top,
    Center,
    Bottom,
}

impl CaptionRow {
    /// The `justify-content` value for this row position.
    pub fn justify_content(self) -> &'static str {
        match self {
            CaptionRow::Top => "flex-start",
            CaptionRow::Center => "center",
            CaptionRow::Bottom => "flex-end",
        }
    }
}

/// Where the caption column sits in the preview row
/// (`.captionColumn-left`/`-center`/`-right`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaptionColumn {
    Left,
    Center,
    Right,
}

impl CaptionColumn {
    /// The `align-items` value for this column position.
    pub fn align_items(self) -> &'static str {
        match self {
            CaptionColumn::Left => "flex-start",
            CaptionColumn::Center => "center",
            CaptionColumn::Right => "flex-end",
        }
    }
}

/// The preview height (`--caption-preview-height`) for a container
/// block size.
pub fn preview_height_px(container_block_px: f64) -> f64 {
    (PREVIEW_HEIGHT_CONTAINER_SHARE * container_block_px)
        .clamp(PREVIEW_HEIGHT_MIN_PX, PREVIEW_HEIGHT_MAX_PX)
}

/// The preview's maximum inline size for a container inline size.
pub fn preview_max_inline_px(container_inline_px: f64) -> f64 {
    (PREVIEW_MAX_INLINE_CONTAINER_SHARE * container_inline_px)
        .clamp(PREVIEW_MAX_INLINE_MIN_PX, PREVIEW_MAX_INLINE_MAX_PX)
}

/// The preview's inline size inside a container: it fills the
/// container up to its maximum.
pub fn preview_inline_px(container_inline_px: f64) -> f64 {
    preview_max_inline_px(container_inline_px).min(container_inline_px)
}

/// The inline offset of the centered preview (`margin-inline:
/// auto`): half the leftover, never negative.
pub fn preview_inline_offset_px(container_inline_px: f64) -> f64 {
    ((container_inline_px - preview_inline_px(container_inline_px)) / 2.0).max(0.0)
}

/// Block padding on each side: 5% of the preview height.
pub fn padding_block_px(preview_height_px: f64) -> f64 {
    PREVIEW_INSET_SHARE * preview_height_px
}

/// Inline padding on each side: 5% of the containing block's
/// inline size, which is what percentage padding resolves against.
pub fn padding_inline_px(containing_inline_px: f64) -> f64 {
    PREVIEW_INSET_SHARE * containing_inline_px
}

/// The content block size: border-box, so both block paddings
/// come off the height, leaving 90% of it for the caption.
pub fn content_block_px(preview_height_px: f64) -> f64 {
    preview_height_px - 2.0 * padding_block_px(preview_height_px)
}

/// The content inline size: border-box, so both inline paddings
/// come off the preview width. The caption span itself caps at
/// 100% of this.
pub fn content_inline_px(preview_inline_px: f64, containing_inline_px: f64) -> f64 {
    preview_inline_px - 2.0 * padding_inline_px(containing_inline_px)
}

/// The preview's line height at a font size.
pub fn line_height_px(font_px: f64) -> f64 {
    PREVIEW_LINE_HEIGHT * font_px
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn height_clamps_between_floor_and_ceiling() {
        assert_eq!(preview_height_px(200.0), 96.0);
        assert_eq!(preview_height_px(500.0), 150.0);
        assert_eq!(preview_height_px(1000.0), 240.0);
    }

    #[test]
    fn max_inline_clamps_and_preview_fills_narrow_containers() {
        assert_eq!(preview_max_inline_px(800.0), 720.0);
        assert_eq!(preview_max_inline_px(1000.0), 800.0);
        assert_eq!(preview_max_inline_px(2000.0), 900.0);
        assert_eq!(preview_inline_px(600.0), 600.0);
        assert_eq!(preview_inline_px(2000.0), 900.0);
    }

    #[test]
    fn preview_centers_with_auto_inline_margins() {
        assert_eq!(preview_inline_offset_px(2000.0), 550.0);
        assert_eq!(preview_inline_offset_px(600.0), 0.0);
    }

    #[test]
    fn insets_take_five_percent_of_height_and_width() {
        assert_eq!(padding_block_px(200.0), 10.0);
        assert_eq!(padding_inline_px(800.0), 40.0);
        assert_eq!(content_block_px(200.0), 180.0);
        assert_eq!(content_inline_px(800.0, 1000.0), 700.0);
    }

    #[test]
    fn row_and_column_positions_map_to_flex_alignment() {
        assert_eq!(CaptionRow::Top.justify_content(), "flex-start");
        assert_eq!(CaptionRow::Center.justify_content(), "center");
        assert_eq!(CaptionRow::Bottom.justify_content(), "flex-end");
        assert_eq!(CaptionColumn::Left.align_items(), "flex-start");
        assert_eq!(CaptionColumn::Center.align_items(), "center");
        assert_eq!(CaptionColumn::Right.align_items(), "flex-end");
    }

    #[test]
    fn line_height_scales_with_font_size() {
        assert_eq!(line_height_px(20.0), 28.0);
    }
}

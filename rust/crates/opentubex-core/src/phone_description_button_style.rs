//! The stylesheet geometry of `PhoneDescriptionButton.css`
//! (`src/renderer/components/PhoneDescriptionButton/PhoneDescriptionButton.css`),
//! the phone watch page's description button: its heading row,
//! two-line excerpt, and metadata chips with count pills.
//!
//! Caller boundary: Vue rendering, the description text and chip
//! data, the surface from `phonePanelCard.css`, the watch page's
//! `.phonePanelButton` margins, and the theme custom properties
//! (`--phone-touch-target`, `--secondary-text-color`,
//! `--shape-corner-small`, `--shape-corner-full`,
//! `--secondary-card-bg-color`, `--primary-text-color`) stay with
//! the caller. There is no JavaScript unit test for this
//! stylesheet, so the tests below follow its rules. Preserved
//! quirks: the count pill pulls itself 2px toward the chip's end
//! edge with a negative margin, and its minimum inline size is in
//! em of its own shrunken font, so it scales twice over.

/// Minimum block size fallback when `--phone-touch-target` is
/// unset: `var(--phone-touch-target, 48px)`.
pub const TOUCH_TARGET_FALLBACK_PX: f64 = 48.0;
/// Button padding, block and inline. The button is border-box at
/// `inline-size: 100%` with no border.
pub const BUTTON_PADDING_BLOCK_PX: f64 = 12.0;
pub const BUTTON_PADDING_INLINE_PX: f64 = 16.0;

/// Gap between the content column's heading, excerpt, and chips.
pub const CONTENT_GAP_PX: f64 = 8.0;
/// Gap inside the heading row, and its minimum block size.
pub const HEADING_GAP_PX: f64 = 8.0;
pub const HEADING_MIN_BLOCK_PX: f64 = 24.0;

/// Excerpt font size in em and its line height; it clamps to two
/// lines with `-webkit-line-clamp: 2`.
pub const EXCERPT_FONT_EM: f64 = 0.875;
pub const EXCERPT_LINE_HEIGHT: f64 = 1.4;
pub const EXCERPT_MAX_LINES: u32 = 2;

/// Gap between chips, and the chips row's block-start margin.
pub const CHIPS_GAP_PX: f64 = 6.0;
pub const CHIPS_MARGIN_BLOCK_START_PX: f64 = 2.0;
/// Chip gap and padding, block and inline.
pub const CHIP_GAP_PX: f64 = 6.0;
pub const CHIP_PADDING_BLOCK_PX: f64 = 4.0;
pub const CHIP_PADDING_INLINE_PX: f64 = 8.0;
/// Chip font size in em and its line height.
pub const CHIP_FONT_EM: f64 = 0.8125;
pub const CHIP_LINE_HEIGHT: f64 = 1.3;

/// Count pill minimum inline size in em of its own font, its
/// negative inline-end margin, and its padding.
pub const CHIP_COUNT_MIN_INLINE_EM: f64 = 1.6;
pub const CHIP_COUNT_MARGIN_INLINE_END_PX: f64 = -2.0;
pub const CHIP_COUNT_PADDING_BLOCK_PX: f64 = 1.0;
pub const CHIP_COUNT_PADDING_INLINE_PX: f64 = 6.0;
/// Count font size in em of the chip font, its weight, and line
/// height. Digits are tabular so counts do not jitter.
pub const CHIP_COUNT_FONT_EM: f64 = 0.85;
pub const CHIP_COUNT_FONT_WEIGHT: u32 = 600;
pub const CHIP_COUNT_LINE_HEIGHT: f64 = 1.3;
/// Count background: the primary text color mixed at this percent
/// into transparent.
pub const CHIP_COUNT_BG_PRIMARY_PERCENT: f64 = 14.0;

/// The button's minimum block size: `--phone-touch-target` when
/// the phone layout sets it, the 48px fallback otherwise.
pub fn button_min_block_px(phone_touch_target_px: Option<f64>) -> f64 {
    phone_touch_target_px.unwrap_or(TOUCH_TARGET_FALLBACK_PX)
}

/// The content column's inline size at a given button width:
/// border-box, so both inline paddings come off the width. The
/// column is `flex: 1` with `min-inline-size: 0`.
pub fn content_inline_px(button_inline_px: f64) -> f64 {
    button_inline_px - 2.0 * BUTTON_PADDING_INLINE_PX
}

/// The excerpt's maximum block size at a given inherited font
/// size: two clamped lines at 0.875em and line height 1.4.
pub fn excerpt_max_block_px(font_px: f64) -> f64 {
    font_px * EXCERPT_FONT_EM * EXCERPT_LINE_HEIGHT * f64::from(EXCERPT_MAX_LINES)
}

/// A chip's block size at a given inherited font size: one line at
/// 0.8125em and line height 1.3, plus both block paddings. A
/// wrapped chip adds a line height per extra line.
pub fn chip_block_px(font_px: f64, lines: u32) -> f64 {
    font_px * CHIP_FONT_EM * CHIP_LINE_HEIGHT * f64::from(lines) + 2.0 * CHIP_PADDING_BLOCK_PX
}

/// The count pill's font size: 0.85em of the chip's 0.8125em.
pub fn chip_count_font_px(font_px: f64) -> f64 {
    font_px * CHIP_FONT_EM * CHIP_COUNT_FONT_EM
}

/// The count pill's minimum inline size: 1.6em of its own font.
/// It is border-box, so the inline paddings sit inside that.
pub fn chip_count_min_inline_px(font_px: f64) -> f64 {
    chip_count_font_px(font_px) * CHIP_COUNT_MIN_INLINE_EM
}

/// The count pill's block size: one line plus both block paddings.
pub fn chip_count_block_px(font_px: f64) -> f64 {
    chip_count_font_px(font_px) * CHIP_COUNT_LINE_HEIGHT + 2.0 * CHIP_COUNT_PADDING_BLOCK_PX
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn min_block_falls_back_without_the_touch_target_token() {
        assert_eq!(button_min_block_px(None), 48.0);
        assert_eq!(button_min_block_px(Some(56.0)), 56.0);
    }

    #[test]
    fn content_loses_both_inline_paddings() {
        assert_eq!(content_inline_px(360.0), 328.0);
        assert_eq!(content_inline_px(320.0), 288.0);
    }

    #[test]
    fn excerpt_clamps_to_two_lines() {
        // 16px * 0.875 * 1.4 * 2 = 39.2
        assert!((excerpt_max_block_px(16.0) - 39.2).abs() < 1e-9);
    }

    #[test]
    fn chip_block_is_lines_plus_padding() {
        // 16px * 0.8125 * 1.3 = 16.9 per line, + 8 padding.
        assert!((chip_block_px(16.0, 1) - 24.9).abs() < 1e-9);
        assert!((chip_block_px(16.0, 2) - 41.8).abs() < 1e-9);
    }

    #[test]
    fn count_pill_scales_off_the_chip_font() {
        // Count font: 16 * 0.8125 * 0.85 = 11.05px.
        assert!((chip_count_font_px(16.0) - 11.05).abs() < 1e-9);
        assert!((chip_count_min_inline_px(16.0) - 17.68).abs() < 1e-9);
        assert!((chip_count_block_px(16.0) - 16.365).abs() < 1e-9);
    }
}

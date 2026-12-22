//! The stylesheet geometry of `StorageStartupError.css`
//! (`src/renderer/components/StorageStartupError/StorageStartupError.css`),
//! the full-viewport fallback shown when storage fails to start:
//! a centered message section with a retry button and details.
//!
//! Caller boundary: Vue rendering, the error text, the retry
//! action, safe-area environment values, and the theme/motion
//! custom properties (`--startup-background`, `--startup-foreground`,
//! `--ui-roundness`, `--shape-corner-medium`, `--motion-fast-*`)
//! stay with the caller. There is no JavaScript unit test for this
//! stylesheet, so the tests below follow its rules. Preserved
//! quirks: the retry radius is half its 48px minimum height times
//! `--ui-roundness` so the press morph does not stall, and the
//! block padding grows past 24px only for a larger safe-area inset.

/// Minimum block size of the error screen, in dvb
/// (`min-block-size: 100dvb`), border-box.
pub const SCREEN_MIN_BLOCK_DVB: f64 = 100.0;
/// Screen padding floor on every side; block sides take the larger
/// of this and the safe-area inset.
pub const SCREEN_PADDING_PX: f64 = 24.0;
/// Background fallback when `--startup-background` is unset.
pub const BACKGROUND_FALLBACK: &str = "#111";
/// Foreground fallback when `--startup-foreground` is unset.
pub const FOREGROUND_FALLBACK: &str = "#eee";
/// Inherited line height of the screen text.
pub const LINE_HEIGHT: f64 = 1.5;

/// The message section's maximum inline size, in rem.
pub const SECTION_MAX_INLINE_REM: f64 = 32.0;
/// Heading font size, in rem, at weight 700.
pub const HEADING_FONT_SIZE_REM: f64 = 1.75;
pub const HEADING_FONT_WEIGHT: u32 = 700;
/// Heading letter spacing, in em.
pub const HEADING_LETTER_SPACING_EM: f64 = -0.01;
/// Paragraph block margins, start then end.
pub const PARAGRAPH_MARGIN_BLOCK_START_PX: f64 = 16.0;
pub const PARAGRAPH_MARGIN_BLOCK_END_PX: f64 = 24.0;

/// Gap inside the retry button between its icon and label.
pub const RETRY_GAP_PX: f64 = 8.0;
/// Retry minimum block size; its radius derives from half of this.
pub const RETRY_MIN_BLOCK_PX: f64 = 48.0;
pub const RETRY_PADDING_BLOCK_PX: f64 = 12.0;
pub const RETRY_PADDING_INLINE_PX: f64 = 24.0;
/// Retry border width, `1px solid currentcolor`.
pub const RETRY_BORDER_PX: f64 = 1.0;
/// Retry opacity while pressed (`:active`).
pub const RETRY_ACTIVE_OPACITY: f64 = 0.7;
/// Focus-visible outline width and offset.
pub const FOCUS_OUTLINE_PX: f64 = 2.0;
pub const FOCUS_OUTLINE_OFFSET_PX: f64 = 4.0;

/// Details block margin above it and its opacity.
pub const DETAILS_MARGIN_BLOCK_START_PX: f64 = 24.0;
pub const DETAILS_OPACITY: f64 = 0.8;
/// Code block margin above it and font size, in rem.
pub const CODE_MARGIN_BLOCK_START_PX: f64 = 8.0;
pub const CODE_FONT_SIZE_REM: f64 = 0.875;

/// Screen block-start padding: `max(24px, env(safe-area-inset-top))`.
pub fn screen_padding_block_start_px(safe_area_inset_top_px: f64) -> f64 {
    SCREEN_PADDING_PX.max(safe_area_inset_top_px)
}

/// Screen block-end padding: `max(24px, env(safe-area-inset-bottom))`.
pub fn screen_padding_block_end_px(safe_area_inset_bottom_px: f64) -> f64 {
    SCREEN_PADDING_PX.max(safe_area_inset_bottom_px)
}

/// The section's inline size inside the screen: the screen content
/// box (inline padding on both sides) capped at 32rem.
pub fn section_inline_px(screen_inline_px: f64, root_font_px: f64) -> f64 {
    (screen_inline_px - 2.0 * SCREEN_PADDING_PX).min(SECTION_MAX_INLINE_REM * root_font_px)
}

/// The retry button's resting corner radius:
/// `calc(24px * var(--ui-roundness))`, half the minimum height
/// scaled by the roundness token. While pressed it switches to
/// `--shape-corner-medium`, which stays with the caller.
pub fn retry_radius_px(ui_roundness: f64) -> f64 {
    RETRY_MIN_BLOCK_PX / 2.0 * ui_roundness
}

/// The retry button's content block size at its minimum height:
/// border-box is not set on the button, so the minimum applies to
/// the content box and padding plus border add on top.
pub fn retry_min_outer_block_px() -> f64 {
    RETRY_MIN_BLOCK_PX + 2.0 * RETRY_PADDING_BLOCK_PX + 2.0 * RETRY_BORDER_PX
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn block_padding_floors_at_24px() {
        assert_eq!(screen_padding_block_start_px(0.0), 24.0);
        assert_eq!(screen_padding_block_start_px(47.0), 47.0);
        assert_eq!(screen_padding_block_end_px(10.0), 24.0);
        assert_eq!(screen_padding_block_end_px(34.0), 34.0);
    }

    #[test]
    fn section_caps_at_32rem_inside_the_padding() {
        assert_eq!(section_inline_px(1200.0, 16.0), 512.0);
        assert_eq!(section_inline_px(360.0, 16.0), 312.0);
    }

    #[test]
    fn retry_radius_is_half_the_min_height_times_roundness() {
        assert_eq!(retry_radius_px(1.0), 24.0);
        assert_eq!(retry_radius_px(0.5), 12.0);
        assert_eq!(retry_radius_px(0.0), 0.0);
    }

    #[test]
    fn retry_minimum_is_a_content_box_minimum() {
        assert_eq!(retry_min_outer_block_px(), 74.0);
    }
}

//! Stylesheet geometry of `FtVideoSummaryPrompt.css`
//! (`src/renderer/components/FtVideoSummaryPrompt/FtVideoSummaryPrompt.css`),
//! the AI video-summary prompt card.
//!
//! Caller boundary: Vue rendering, summary generation state, the
//! prompt shell (`.promptCard.fixedLayout`), and theme tokens
//! (`--secondary-text-color`) stay with the caller. No JavaScript
//! unit test covers this stylesheet, so tests follow its rules.
//! Quirks: the title keeps the prompt shell's default top margin
//! as its top padding and only zeroes the block-end margin; in
//! short landscape windows (height at most 600px) the header
//! compacts to two short lines, the video title becoming a single
//! ellipsised line, to leave the summary most of the height.

/// Prompt card inline-size cap: `min(560px, 100%)`, centered with
/// auto inline margins.
pub const CARD_MAX_INLINE_PX: f64 = 560.0;
/// Video title block margins: `margin-block: 4px 0`.
pub const VIDEO_TITLE_MARGIN_BLOCK_START_PX: f64 = 4.0;
/// Short-landscape breakpoint: landscape and height at most this.
pub const SHORT_LANDSCAPE_MAX_HEIGHT_PX: f64 = 600.0;
/// Compact title font size in short landscape, in rem.
pub const COMPACT_TITLE_FONT_REM: f64 = 1.25;
/// Paragraph/status block-end margin and line height.
pub const PARAGRAPH_MARGIN_BLOCK_END_PX: f64 = 12.0;
pub const PARAGRAPH_LINE_HEIGHT: f64 = 1.5;
/// Disclaimer font size relative to its parent, in em.
pub const DISCLAIMER_FONT_EM: f64 = 0.875;
/// Close button minimum block size; it spans the full width.
pub const CLOSE_MIN_BLOCK_PX: f64 = 48.0;

/// Card inline size inside a container: `min(560px, 100%)`.
pub fn card_inline_px(container_inline_px: f64) -> f64 {
    CARD_MAX_INLINE_PX.min(container_inline_px)
}

/// Each auto inline margin centering the card in its container.
pub fn card_margin_inline_px(container_inline_px: f64) -> f64 {
    (container_inline_px - card_inline_px(container_inline_px)) / 2.0
}

/// Whether the compact header applies: landscape orientation
/// (width greater than height) and height at most 600px.
pub fn compact_header(viewport_inline_px: f64, viewport_block_px: f64) -> bool {
    viewport_inline_px > viewport_block_px && viewport_block_px <= SHORT_LANDSCAPE_MAX_HEIGHT_PX
}

/// Disclaimer font size in px for a parent font size.
pub fn disclaimer_font_px(parent_font_px: f64) -> f64 {
    DISCLAIMER_FONT_EM * parent_font_px
}

/// Block size a summary paragraph occupies: its lines at the
/// declared line height plus the block-end margin.
pub fn paragraph_block_px(lines: usize, font_px: f64) -> f64 {
    lines as f64 * font_px * PARAGRAPH_LINE_HEIGHT + PARAGRAPH_MARGIN_BLOCK_END_PX
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn card_caps_and_centers() {
        assert_eq!(card_inline_px(800.0), 560.0);
        assert_eq!(card_margin_inline_px(800.0), 120.0);
        assert_eq!(card_inline_px(400.0), 400.0);
        assert_eq!(card_margin_inline_px(400.0), 0.0);
    }

    #[test]
    fn compact_header_only_short_landscape() {
        assert!(compact_header(800.0, 360.0));
        assert!(compact_header(601.0, 600.0));
        assert!(!compact_header(900.0, 601.0));
        assert!(!compact_header(360.0, 800.0));
        assert!(!compact_header(600.0, 600.0));
    }

    #[test]
    fn disclaimer_scales_with_parent() {
        assert_eq!(disclaimer_font_px(16.0), 14.0);
    }

    #[test]
    fn paragraph_block_includes_end_margin() {
        assert_eq!(paragraph_block_px(0, 16.0), 12.0);
        assert_eq!(paragraph_block_px(3, 16.0), 84.0);
    }
}

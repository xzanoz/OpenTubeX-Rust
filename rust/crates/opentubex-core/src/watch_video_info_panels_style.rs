//! Stylesheet geometry of `WatchVideoInfoPanels.css`
//! (`src/renderer/components/WatchVideoInfoPanels/WatchVideoInfoPanels.css`),
//! the stacked info panels under a watch-page video.
//!
//! Caller boundary: Vue rendering, panel content, and theme tokens
//! (`--shape-corner-large-increased`, `--divider-color`,
//! `--primary-color`, `--card-bg-color`, `--secondary-text-color`)
//! stay with the caller. No JavaScript unit test covers this
//! stylesheet, so tests follow its rules. Quirk: the card variant
//! only overrides radius and block padding of `.ft-card`; the
//! divider between panels is the following panel's block-start
//! border, so the first panel has none.

/// Card block padding (both sides), overriding `.ft-card`.
pub const CARD_PADDING_BLOCK_PX: f64 = 16.0;
/// Gap between a panel's icon and content.
pub const PANEL_GAP_PX: f64 = 12.0;
/// Separation before each panel after the first: margin and
/// padding block-start, plus the 1px divider border.
pub const PANEL_SEPARATOR_MARGIN_PX: f64 = 12.0;
pub const PANEL_SEPARATOR_PADDING_PX: f64 = 12.0;
pub const DIVIDER_PX: f64 = 1.0;
/// Icon badge box, square and circular, `flex: none`.
pub const ICON_PX: f64 = 36.0;
/// Icon glyph font size inside the badge.
pub const ICON_FONT_PX: f64 = 18.0;
/// Primary-color share in the badge background `color-mix`.
pub const ICON_BG_PRIMARY_PERCENT: f64 = 24.0;
/// Title margins (block start/end), size, and weight.
pub const TITLE_MARGIN_BLOCK_START_PX: f64 = 6.0;
pub const TITLE_MARGIN_BLOCK_END_PX: f64 = 4.0;
pub const TITLE_FONT_PX: f64 = 15.0;
pub const TITLE_FONT_WEIGHT: u32 = 600;
/// Paragraph block-end margin, size, line height, opacity.
pub const PARAGRAPH_MARGIN_BLOCK_END_PX: f64 = 4.0;
pub const PARAGRAPH_FONT_PX: f64 = 15.0;
pub const PARAGRAPH_LINE_HEIGHT: f64 = 1.4;
pub const PARAGRAPH_OPACITY: f64 = 0.9;
/// Source row gap, font size, and its icon size.
pub const SOURCE_GAP_PX: f64 = 4.0;
pub const SOURCE_FONT_PX: f64 = 14.0;
pub const SOURCE_ICON_FONT_PX: f64 = 12.0;

/// Extra block size each panel after the first adds beyond its own
/// height: separator margin, padding, and divider.
pub fn separator_block_px() -> f64 {
    PANEL_SEPARATOR_MARGIN_PX + PANEL_SEPARATOR_PADDING_PX + DIVIDER_PX
}

/// Total block size of panels with the given heights inside the
/// card: both card block paddings, the panels, and one separator
/// between each pair.
pub fn panels_block_px(panel_heights_px: &[f64]) -> f64 {
    let separators = panel_heights_px.len().saturating_sub(1) as f64 * separator_block_px();
    2.0 * CARD_PADDING_BLOCK_PX + panel_heights_px.iter().sum::<f64>() + separators
}

/// Inline size left for panel content: card content width minus
/// the fixed icon badge and the gap. Content has
/// `min-inline-size: 0`, so it shrinks and wraps anywhere.
pub fn content_inline_px(card_content_inline_px: f64) -> f64 {
    card_content_inline_px - ICON_PX - PANEL_GAP_PX
}

/// Icon badge corner radius: `border-radius: 50%` of its box.
pub fn icon_radius_px() -> f64 {
    ICON_PX / 2.0
}

/// One paragraph line's block size at the declared line height.
pub fn paragraph_line_px() -> f64 {
    PARAGRAPH_FONT_PX * PARAGRAPH_LINE_HEIGHT
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn separator_is_margin_padding_and_divider() {
        assert_eq!(separator_block_px(), 25.0);
    }

    #[test]
    fn panels_stack_with_separators_and_card_padding() {
        assert_eq!(panels_block_px(&[]), 32.0);
        assert_eq!(panels_block_px(&[60.0]), 92.0);
        assert_eq!(panels_block_px(&[60.0, 60.0, 60.0]), 262.0);
    }

    #[test]
    fn content_takes_what_icon_and_gap_leave() {
        assert_eq!(content_inline_px(400.0), 352.0);
    }

    #[test]
    fn icon_is_circle_and_line_height_scales() {
        assert_eq!(icon_radius_px(), 18.0);
        assert_eq!(paragraph_line_px(), 21.0);
    }
}

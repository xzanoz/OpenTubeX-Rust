//! The stylesheet geometry of `FtBlockedItem.css`
//! (`src/renderer/components/FtBlockedItem/FtBlockedItem.css`), the
//! cover placed over blocked content: a blurred reveal overlay with
//! a centered label pill.
//!
//! Caller boundary: Vue rendering, the blocked state, click handling,
//! and the theme custom properties (`--shape-corner-large`,
//! `--card-bg-color`, `--thumbnail-badge-*`, `--motion-fast-effects`,
//! `--focus-border-width`, `--primary-color`) stay with the caller.
//! There is no JavaScript unit test for this stylesheet, so the
//! tests below follow its rules. Preserved quirks: the overlay
//! blurs its backdrop rather than filtering the content, so the
//! covered edge stays crisp; the focus outline is offset inward by
//! its own width; and an uncovered item (and its content wrapper)
//! is `display: contents`, generating no box at all.

/// Padding inside the reveal overlay on every side.
pub const REVEAL_PADDING_PX: f64 = 8.0;
/// Backdrop blur radius of the reveal overlay.
pub const REVEAL_BACKDROP_BLUR_PX: f64 = 16.0;
/// Share of `--card-bg-color` mixed into the overlay background,
/// the rest transparent: `color-mix(in srgb, ... 25%, transparent)`.
pub const REVEAL_BG_MIX_PERCENT: f64 = 25.0;

/// Gap between the label pill's icon and text.
pub const LABEL_GAP_PX: f64 = 8.0;
/// Label pill padding, block and inline.
pub const LABEL_PADDING_BLOCK_PX: f64 = 8.0;
pub const LABEL_PADDING_INLINE_PX: f64 = 14.0;
/// Label font size in rem and its weight.
pub const LABEL_FONT_SIZE_REM: f64 = 0.875;
pub const LABEL_FONT_WEIGHT: u32 = 600;

/// The label pill's total inline padding, both sides.
pub fn label_padding_inline_total_px() -> f64 {
    2.0 * LABEL_PADDING_INLINE_PX
}

/// The label pill's total block padding, both sides.
pub fn label_padding_block_total_px() -> f64 {
    2.0 * LABEL_PADDING_BLOCK_PX
}

/// The widest the label pill may grow inside the overlay: it caps
/// at `max-inline-size: 100%` of the overlay's content box, which
/// loses the overlay padding on both sides.
pub fn label_max_inline_px(item_inline_px: f64) -> f64 {
    item_inline_px - 2.0 * REVEAL_PADDING_PX
}

/// The label font size in px for a given root font size.
pub fn label_font_size_px(root_font_px: f64) -> f64 {
    LABEL_FONT_SIZE_REM * root_font_px
}

/// The focus outline offset: `calc(var(--focus-border-width) * -1)`,
/// drawn inside the overlay's edge instead of outside it.
pub fn focus_outline_offset_px(focus_border_width_px: f64) -> f64 {
    -focus_border_width_px
}

/// Whether the item generates its own box: only while covered.
/// Uncovered, the item and its content wrapper are
/// `display: contents`.
pub fn generates_box(covered: bool) -> bool {
    covered
}

/// Whether the covered content is isolated and unselectable, which
/// keeps badges with a z-index below the blurring overlay.
pub fn content_isolated(covered: bool) -> bool {
    covered
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn label_padding_totals_cover_both_sides() {
        assert_eq!(label_padding_inline_total_px(), 28.0);
        assert_eq!(label_padding_block_total_px(), 16.0);
    }

    #[test]
    fn label_caps_inside_the_overlay_padding() {
        assert_eq!(label_max_inline_px(320.0), 304.0);
        assert_eq!(label_max_inline_px(168.0), 152.0);
    }

    #[test]
    fn label_font_scales_with_the_root_size() {
        assert_eq!(label_font_size_px(16.0), 14.0);
        assert_eq!(label_font_size_px(20.0), 17.5);
    }

    #[test]
    fn focus_outline_sits_inside_the_edge() {
        assert_eq!(focus_outline_offset_px(2.0), -2.0);
        assert_eq!(focus_outline_offset_px(3.0), -3.0);
    }

    #[test]
    fn only_the_covered_item_generates_a_box() {
        assert!(generates_box(true));
        assert!(!generates_box(false));
        assert!(content_isolated(true));
        assert!(!content_isolated(false));
    }
}

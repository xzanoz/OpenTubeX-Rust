//! The stylesheet geometry of `Hashtag.css`
//! (`src/renderer/views/Hashtag/Hashtag.css`).
//!
//! Caller boundary: Vue rendering, pagination state, and theme
//! tokens stay with the caller. No JavaScript unit test covers
//! this stylesheet, so the tests follow its rules, including the
//! half-height radius that keeps the press morph smooth.

/// `.getNextPage` block size and line height in px.
pub const NEXT_PAGE_BLOCK_PX: f64 = 45.0;
/// Radius factor: `calc(22.5px * var(--ui-roundness))`, half the
/// block size at full roundness.
pub const NEXT_PAGE_RADIUS_BASE_PX: f64 = 22.5;
/// `.getNextPage` block-start margin in px.
pub const NEXT_PAGE_MARGIN_BLOCK_START_PX: f64 = 16.0;
/// `.card` block-end margin in px.
pub const CARD_MARGIN_BLOCK_END_PX: f64 = 20.0;
/// `.card` maximum inline size in dvi units.
pub const CARD_MAX_INLINE_DVI: f64 = 92.0;
/// `.hashtagStats` block-start margin in px, pulling it up.
pub const STATS_MARGIN_BLOCK_START_PX: f64 = -8.0;
/// `.paginationStatus` block margins: start/end in px.
pub const PAGINATION_MARGIN_BLOCK_START_PX: f64 = 32.0;
/// `.paginationStatus` block margin end in px.
pub const PAGINATION_MARGIN_BLOCK_END_PX: f64 = 16.0;
/// `.hashtagTabs` block-end margin in px.
pub const TABS_MARGIN_BLOCK_END_PX: f64 = 16.0;

/// Next-page radius for a `--ui-roundness` value.
pub fn next_page_radius_px(ui_roundness: f64) -> f64 {
    NEXT_PAGE_RADIUS_BASE_PX * ui_roundness.max(0.0)
}

/// Card inline size: full container width capped at 92dvi.
pub fn card_inline_px(container_inline_px: f64, viewport_inline_px: f64) -> f64 {
    container_inline_px
        .max(0.0)
        .min(viewport_inline_px.max(0.0) * CARD_MAX_INLINE_DVI / 100.0)
}

/// Card inline-start offset from `margin-inline: auto`.
pub fn card_inline_start_px(container_inline_px: f64, viewport_inline_px: f64) -> f64 {
    (container_inline_px.max(0.0) - card_inline_px(container_inline_px, viewport_inline_px)) / 2.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn radius_is_half_the_height_at_full_roundness() {
        assert_eq!(next_page_radius_px(1.0), NEXT_PAGE_BLOCK_PX / 2.0);
        assert_eq!(next_page_radius_px(0.0), 0.0);
        assert_eq!(next_page_radius_px(-1.0), 0.0);
    }

    #[test]
    fn card_caps_at_92dvi_and_centers() {
        assert_eq!(card_inline_px(800.0, 1000.0), 800.0);
        assert_eq!(card_inline_px(1000.0, 1000.0), 920.0);
        assert_eq!(card_inline_start_px(1000.0, 1000.0), 40.0);
    }
}

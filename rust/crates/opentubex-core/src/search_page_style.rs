//! Stylesheet geometry of `src/renderer/views/SearchPage/SearchPage.css`.
//!
//! Caller boundary: Vue rendering, search data/controls, theme custom
//! properties, and viewport/container measurement stay with the caller. No JS
//! unit test exists; tests follow the stylesheet. Quirks: next-page radius is
//! half its 45px height times roundness; coarse-pointer OR width <= 680px
//! enlarges touch targets to 48px; route container <= 520px hides the selects
//! behind a button; touch overlay is max(48px, 100%) wide, physically centered.

pub const NEXT_PAGE_BLOCK_PX: f64 = 45.0;
pub const NEXT_PAGE_RADIUS_BASE_PX: f64 = 22.5;
pub const NEXT_PAGE_MARGIN_BLOCK_START_PX: f64 = 16.0;
pub const CARD_MAX_INLINE_DVI: f64 = 92.0;
pub const CARD_MARGIN_BLOCK_END_PX: f64 = 60.0;
pub const SEARCH_END_MARGIN_BLOCK_START_PX: f64 = 32.0;
pub const SEARCH_END_MARGIN_BLOCK_END_PX: f64 = 16.0;
pub const NOTICE_MARGIN_BLOCK_START_PX: f64 = 32.0;
pub const NOTICE_MARGIN_BLOCK_END_PX: f64 = 16.0;
pub const CORRECTION_MARGIN_BLOCK_END_PX: f64 = 16.0;
pub const CORRECTION_P_MARGIN_BLOCK_PX: f64 = 4.0;
pub const HINT_MARGIN_BLOCK_END_PX: f64 = 16.0;
pub const RETRY_GAP_PX: f64 = 8.0;
pub const NARROW_BREAKPOINT_PX: f64 = 680.0;
pub const TOUCH_TARGET_PX: f64 = 48.0;
pub const SUBSCRIBE_MIN_INLINE_PX: f64 = 40.0;
pub const NEXT_PAGE_TOUCH_PADDING_PX: f64 = 12.0;
pub const NEXT_PAGE_TOUCH_LINE_HEIGHT: f64 = 1.5;
pub const TITLE_ROW_GAP_BLOCK_PX: f64 = 4.0;
pub const TITLE_ROW_GAP_INLINE_PX: f64 = 20.0;
pub const TITLE_ROW_MARGIN_BLOCK_END_PX: f64 = 16.0;
pub const CONTROLS_GAP_PX: f64 = 16.0;
pub const CONTROLS_PADDING_BLOCK_START_PX: f64 = 8.0;
pub const CONTROL_INLINE_PX: f64 = 220.0;
pub const PHONE_CONTAINER_PX: f64 = 520.0;
pub const PHONE_TITLE_GAP_PX: f64 = 8.0;
pub const PHONE_CONTROLS_GAP_PX: f64 = 8.0;

pub fn next_page_radius_px(ui_roundness: f64, active: bool) -> Option<f64> {
    // Active uses --shape-corner-medium token instead of a px value.
    if active {
        None
    } else {
        Some(NEXT_PAGE_RADIUS_BASE_PX * ui_roundness)
    }
}
pub fn card_max_inline_px(viewport_inline_px: f64) -> f64 {
    viewport_inline_px * CARD_MAX_INLINE_DVI / 100.0
}
pub fn coarse_layout(any_pointer_coarse: bool, viewport_px: f64) -> bool {
    any_pointer_coarse || viewport_px <= NARROW_BREAKPOINT_PX
}
/// Touch overlay inline size: max(48px, 100% of element).
pub fn touch_overlay_inline_px(element_px: f64) -> f64 {
    TOUCH_TARGET_PX.max(element_px)
}
/// Next-page block size: 45px, or at least 48px (auto height) when coarse.
pub fn next_page_min_block_px(coarse: bool) -> f64 {
    if coarse {
        TOUCH_TARGET_PX
    } else {
        NEXT_PAGE_BLOCK_PX
    }
}
pub fn phone_container(route_container_px: f64) -> bool {
    route_container_px <= PHONE_CONTAINER_PX
}
/// Selects visible unless phone container, where the button shows instead.
pub fn selects_visible(route_container_px: f64) -> bool {
    !phone_container(route_container_px)
}
pub fn control_button_visible(route_container_px: f64) -> bool {
    phone_container(route_container_px)
}
pub fn controls_gap_px(route_container_px: f64) -> f64 {
    if phone_container(route_container_px) {
        PHONE_CONTROLS_GAP_PX
    } else {
        CONTROLS_GAP_PX
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn next_page_radius_half_height() {
        assert_eq!(next_page_radius_px(1.0, false), Some(22.5));
        assert_eq!(next_page_radius_px(0.5, false), Some(11.25));
        assert_eq!(next_page_radius_px(1.0, true), None);
        assert_eq!(NEXT_PAGE_RADIUS_BASE_PX * 2.0, NEXT_PAGE_BLOCK_PX);
    }
    #[test]
    fn card_and_coarse_rules() {
        assert_eq!(card_max_inline_px(1000.0), 920.0);
        assert!(coarse_layout(true, 1200.0));
        assert!(coarse_layout(false, 680.0));
        assert!(!coarse_layout(false, 680.1));
        assert_eq!(touch_overlay_inline_px(30.0), 48.0);
        assert_eq!(touch_overlay_inline_px(200.0), 200.0);
        assert_eq!(next_page_min_block_px(true), 48.0);
        assert_eq!(next_page_min_block_px(false), 45.0);
    }
    #[test]
    fn phone_container_swaps_selects_for_button() {
        assert!(phone_container(520.0));
        assert!(!phone_container(520.1));
        assert!(!selects_visible(400.0));
        assert!(control_button_visible(400.0));
        assert!(selects_visible(800.0));
        assert!(!control_button_visible(800.0));
        assert_eq!(controls_gap_px(400.0), 8.0);
        assert_eq!(controls_gap_px(800.0), 16.0);
    }
}

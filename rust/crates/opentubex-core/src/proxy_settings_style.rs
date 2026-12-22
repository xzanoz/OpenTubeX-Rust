//! The stylesheet geometry of `ProxySettings.css`
//! (`src/renderer/components/Settings/Advanced/ProxySettings.css`):
//! the proxy test actions row in the advanced settings.
//!
//! Caller boundary: Vue rendering, the proxy settings and test
//! actions themselves, and the flex layout inside the row stay
//! with the caller. There is no JavaScript unit test for this
//! stylesheet, so the tests below follow its single rule.
//! Preserved quirk: only the block-end margin is set, so the row
//! sits flush against whatever precedes it and keeps 12px clear
//! below itself.

/// Block-end margin below the proxy test actions row:
/// `margin-block-end: 12px`.
pub const PROXY_TEST_ACTIONS_MARGIN_BLOCK_END_PX: f64 = 12.0;

/// The earliest block-start edge for whatever follows the row,
/// given the row's own block-end edge.
pub fn following_block_start_px(actions_block_end_px: f64) -> f64 {
    actions_block_end_px + PROXY_TEST_ACTIONS_MARGIN_BLOCK_END_PX
}

/// The block space the row occupies including its block-end
/// margin; no block-start margin is added.
pub fn proxy_test_actions_block_extent_px(content_block_px: f64) -> f64 {
    content_block_px + PROXY_TEST_ACTIONS_MARGIN_BLOCK_END_PX
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn margin_keeps_clearance_below_the_row() {
        assert_eq!(following_block_start_px(0.0), 12.0);
        assert_eq!(following_block_start_px(40.0), 52.0);
    }

    #[test]
    fn extent_is_content_plus_margin_only() {
        assert_eq!(proxy_test_actions_block_extent_px(0.0), 12.0);
        assert_eq!(proxy_test_actions_block_extent_px(36.0), 48.0);
    }
}

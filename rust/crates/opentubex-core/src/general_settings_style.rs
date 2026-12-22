//! The stylesheet geometry of `GeneralSettings.css`
//! (`src/renderer/components/Settings/General/GeneralSettings.css`):
//! the confirmations flex box below the general settings controls.
//!
//! Caller boundary: Vue rendering, the confirmation settings and
//! their changed state, and the flex layout inside the box stay
//! with the caller. There is no JavaScript unit test for this
//! stylesheet, so the tests below follow its single rule.
//! Preserved quirk: only the block-start margin is set, so the
//! other three margins keep whatever the surrounding layout gives
//! them; this module adds nothing on those sides.

/// Block-start margin above the confirmations box:
/// `margin-block-start: 24px`.
pub const CONFIRMATIONS_MARGIN_BLOCK_START_PX: f64 = 24.0;

/// The confirmations box's block-start edge, given the block-end
/// edge of whatever precedes it: the margin sits between them.
pub fn confirmations_block_start_px(preceding_block_end_px: f64) -> f64 {
    preceding_block_end_px + CONFIRMATIONS_MARGIN_BLOCK_START_PX
}

/// The block space the confirmations box occupies including its
/// block-start margin; no block-end margin is added.
pub fn confirmations_block_extent_px(content_block_px: f64) -> f64 {
    CONFIRMATIONS_MARGIN_BLOCK_START_PX + content_block_px
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn margin_pushes_the_box_below_what_precedes_it() {
        assert_eq!(confirmations_block_start_px(0.0), 24.0);
        assert_eq!(confirmations_block_start_px(200.0), 224.0);
    }

    #[test]
    fn extent_is_margin_plus_content_only() {
        assert_eq!(confirmations_block_extent_px(0.0), 24.0);
        assert_eq!(confirmations_block_extent_px(48.0), 72.0);
    }
}

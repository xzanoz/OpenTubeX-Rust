//! The stylesheet arithmetic of `anchoredPosition.css`
//! (`src/renderer/helpers/anchoredPosition.css`): the two
//! `@position-try` fallbacks that place an anchored popup above or
//! below its trigger.
//!
//! Caller boundary: CSS anchor positioning itself, measuring the
//! anchor, and setting the `--anchor-*` custom properties stay with
//! the caller; this module only computes the `inset-block` values
//! the fallbacks declare. There is no JavaScript unit test for this
//! stylesheet, so the tests below follow its rules. Preserved
//! quirk, per the sheet's own comment: the viewport margins are
//! folded into the fallback's fit check while the visible popup
//! stays separated from its trigger by the requested gap, which is
//! why the margins and shift enter with opposite signs above and
//! below.

/// The `@position-try` name for placing the popup above its trigger.
pub const ABOVE_TRY_NAME: &str = "--anchored-popup-above";
/// The `@position-try` name for placing the popup below its trigger.
pub const BELOW_TRY_NAME: &str = "--anchored-popup-below";

/// `--anchored-popup-above`'s block-end inset:
/// `calc(anchor(top) + var(--anchor-gap) - var(--anchor-bottom-margin)
/// - var(--anchor-shift-y))`, with `inset-block-start: auto`.
/// `anchor_top_px` is the caller's measured `anchor(top)`.
pub fn above_inset_block_end_px(
    anchor_top_px: f64,
    anchor_gap_px: f64,
    anchor_bottom_margin_px: f64,
    anchor_shift_y_px: f64,
) -> f64 {
    anchor_top_px + anchor_gap_px - anchor_bottom_margin_px - anchor_shift_y_px
}

/// `--anchored-popup-below`'s block-start inset:
/// `calc(anchor(bottom) + var(--anchor-gap) - var(--anchor-min-top)
/// + var(--anchor-shift-y))`, with `inset-block-end: auto`.
/// `anchor_bottom_px` is the caller's measured `anchor(bottom)`.
pub fn below_inset_block_start_px(
    anchor_bottom_px: f64,
    anchor_gap_px: f64,
    anchor_min_top_px: f64,
    anchor_shift_y_px: f64,
) -> f64 {
    anchor_bottom_px + anchor_gap_px - anchor_min_top_px + anchor_shift_y_px
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn above_adds_the_gap_to_the_anchor_top() {
        assert_eq!(above_inset_block_end_px(200.0, 8.0, 0.0, 0.0), 208.0);
        assert_eq!(below_inset_block_start_px(240.0, 8.0, 0.0, 0.0), 248.0);
    }

    #[test]
    fn viewport_margins_come_off_both_fallbacks() {
        assert_eq!(above_inset_block_end_px(200.0, 8.0, 16.0, 0.0), 192.0);
        assert_eq!(below_inset_block_start_px(240.0, 8.0, 16.0, 0.0), 232.0);
    }

    #[test]
    fn shift_moves_the_fallbacks_in_opposite_directions() {
        // A positive shift pushes the below popup further down and
        // pulls the above popup's end inset back by the same amount.
        assert_eq!(above_inset_block_end_px(200.0, 8.0, 0.0, 10.0), 198.0);
        assert_eq!(below_inset_block_start_px(240.0, 8.0, 0.0, 10.0), 258.0);
        assert_eq!(above_inset_block_end_px(200.0, 8.0, 0.0, -10.0), 218.0);
        assert_eq!(below_inset_block_start_px(240.0, 8.0, 0.0, -10.0), 238.0);
    }

    #[test]
    fn all_terms_combine() {
        assert_eq!(above_inset_block_end_px(200.0, 8.0, 16.0, 4.0), 188.0);
        assert_eq!(below_inset_block_start_px(240.0, 8.0, 16.0, 4.0), 236.0);
        assert_eq!(above_inset_block_end_px(0.0, 0.0, 0.0, 0.0), 0.0);
        assert_eq!(below_inset_block_start_px(0.0, 0.0, 0.0, 0.0), 0.0);
    }

    #[test]
    fn try_names_match_the_stylesheet() {
        assert_eq!(ABOVE_TRY_NAME, "--anchored-popup-above");
        assert_eq!(BELOW_TRY_NAME, "--anchored-popup-below");
    }
}

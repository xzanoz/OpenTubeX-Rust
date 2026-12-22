//! Stylesheet geometry of `RssHubFeedPrompt.css`
//! (`src/renderer/components/Settings/Subscriptions/RssHubFeedPrompt.css`),
//! the form for adding an RSSHub feed to subscriptions.
//!
//! Caller boundary: Vue rendering, form state and validation,
//! suggestion-list behaviour, and theme tokens
//! (`--tertiary-text-color`, `--error-text-color`) stay with the
//! caller. No JavaScript unit test covers this stylesheet, so
//! tests follow its rules. Quirks: `--input-bottom-spacing` is
//! zeroed because the grid gap provides spacing; the suggestion
//! list stays `position: relative` so its overlay scrollbars stay
//! anchored inside the scrolling prompt instead of being clipped.

/// Grid gap between form rows.
pub const FORM_GAP_PX: f64 = 16.0;
/// Form inline-size cap: `min(600px, calc(100vi - 100px))`.
pub const FORM_MAX_INLINE_PX: f64 = 600.0;
/// Viewport inline margin subtracted in the `100vi - 100px` term.
pub const VIEWPORT_INLINE_MARGIN_PX: f64 = 100.0;
/// Form block-end padding.
pub const FORM_PADDING_BLOCK_END_PX: f64 = 8.0;
/// Suggestion list cap: `min(40vb, 16rem)`.
pub const LIST_MAX_BLOCK_VB: f64 = 40.0;
pub const LIST_MAX_BLOCK_REM: f64 = 16.0;
/// Gap inside a form message row (icon and text, baseline aligned).
pub const MESSAGE_GAP_PX: f64 = 8.0;
/// At or below this viewport width the form is full width.
pub const NARROW_BREAKPOINT_PX: f64 = 680.0;

/// Form inline size for a viewport inline size: full width at or
/// below 680px, otherwise `min(600px, 100vi - 100px)`, itself
/// capped by `max-inline-size: 100%` of the container.
pub fn form_inline_px(viewport_inline_px: f64, container_inline_px: f64) -> f64 {
    let sized = if viewport_inline_px <= NARROW_BREAKPOINT_PX {
        container_inline_px
    } else {
        FORM_MAX_INLINE_PX.min(viewport_inline_px - VIEWPORT_INLINE_MARGIN_PX)
    };
    sized.min(container_inline_px)
}

/// Suggestion list maximum block size: `min(40vb, 16rem)` given
/// the viewport block size and root font size, both in px.
pub fn list_max_block_px(viewport_block_px: f64, root_font_px: f64) -> f64 {
    (LIST_MAX_BLOCK_VB / 100.0 * viewport_block_px).min(LIST_MAX_BLOCK_REM * root_font_px)
}

/// Total block size of `rows` form rows of equal height: rows,
/// the gaps between them, and the block-end padding.
pub fn form_block_px(rows: usize, row_block_px: f64) -> f64 {
    if rows == 0 {
        return FORM_PADDING_BLOCK_END_PX;
    }
    rows as f64 * row_block_px + (rows - 1) as f64 * FORM_GAP_PX + FORM_PADDING_BLOCK_END_PX
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn form_width_caps_and_narrow_full_width() {
        assert_eq!(form_inline_px(1200.0, 1200.0), 600.0);
        assert_eq!(form_inline_px(800.0, 800.0), 600.0);
        assert_eq!(form_inline_px(690.0, 690.0), 590.0);
        assert_eq!(form_inline_px(680.0, 500.0), 500.0);
        assert_eq!(form_inline_px(1200.0, 400.0), 400.0);
    }

    #[test]
    fn list_cap_is_smaller_of_viewport_and_rem() {
        assert_eq!(list_max_block_px(1000.0, 16.0), 256.0);
        assert_eq!(list_max_block_px(500.0, 16.0), 200.0);
    }

    #[test]
    fn form_block_stacks_rows_gaps_and_end_padding() {
        assert_eq!(form_block_px(0, 40.0), 8.0);
        assert_eq!(form_block_px(1, 40.0), 48.0);
        assert_eq!(form_block_px(3, 40.0), 160.0);
    }
}

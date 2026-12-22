//! The stylesheet geometry of `Popular.css`
//! (`src/renderer/views/Popular/Popular.css`), the Popular view: a
//! centered card with a sticky page header holding the title row
//! and a refresh widget.
//!
//! Caller boundary: Vue rendering, the video list, the refresh
//! widget, and the theme custom properties (`--top-nav-sticky-offset`,
//! `--page-title-offset`, `--shape-corner-medium`, `--card-bg-*`,
//! `--fixed-background-host-*`, `--primary-color`,
//! `--primary-shadow-color`) stay with the caller. There is no
//! JavaScript unit test for this stylesheet, so the tests below
//! follow its rules. Preserved quirks: the card caps at `92dvi`
//! rather than a px width, the header bleeds 16px past the card on
//! both inline sides and pads it back, and its 6px bottom margin
//! leaves room for the first row's focus ring.

/// The card's maximum inline size as a share of the dynamic
/// viewport inline size: `max-inline-size: 92dvi`.
pub const CARD_MAX_INLINE_DVI: f64 = 92.0;
/// Block margin below the card (`margin-block: 0 60px`); the top
/// margin is zero and the inline margins are `auto`.
pub const CARD_MARGIN_BLOCK_END_PX: f64 = 60.0;

/// The sticky header's stacking order.
pub const HEADER_Z_INDEX: i32 = 3;
/// Margin below the header, room for the first row's focus ring.
pub const HEADER_MARGIN_BLOCK_END_PX: f64 = 6.0;
/// How far the header bleeds past the card on each inline side
/// (`margin-inline: -16px`), padded back by the same amount.
pub const HEADER_BLEED_INLINE_PX: f64 = 16.0;
/// Header padding at the block end, wide and narrow layouts. The
/// block start takes `--page-title-offset` from the caller.
pub const HEADER_PADDING_BLOCK_END_PX: f64 = 12.0;
pub const HEADER_PADDING_BLOCK_END_NARROW_PX: f64 = 10.0;
/// Header shadow: `0 1px 0`, a hairline under the sticky header.
pub const HEADER_SHADOW_BLOCK_PX: f64 = 1.0;

/// Title row gaps, block and inline (`gap: 12px 20px`).
pub const TITLE_ROW_GAP_BLOCK_PX: f64 = 12.0;
pub const TITLE_ROW_GAP_INLINE_PX: f64 = 20.0;
/// The refresh widget's minimum inline size cap:
/// `min-inline-size: min(100%, 360px)`.
pub const REFRESH_WIDGET_MIN_INLINE_CAP_PX: f64 = 360.0;

/// Viewport inline size at or below which the narrow layout
/// applies (`@media (width <= 680px)`).
pub const NARROW_BREAKPOINT_PX: f64 = 680.0;

/// Whether the narrow layout applies at a viewport inline size.
pub fn is_narrow(viewport_inline_px: f64) -> bool {
    viewport_inline_px <= NARROW_BREAKPOINT_PX
}

/// The card's inline size: border-box at `inline-size: 100%` of
/// its container, capped at 92% of the dynamic viewport inline
/// size.
pub fn card_inline_px(container_inline_px: f64, viewport_inline_px: f64) -> f64 {
    container_inline_px.min(CARD_MAX_INLINE_DVI / 100.0 * viewport_inline_px)
}

/// The header's border-box inline size: the card width plus the
/// bleed on both sides.
pub fn header_inline_px(card_inline_px: f64) -> f64 {
    card_inline_px + 2.0 * HEADER_BLEED_INLINE_PX
}

/// The header's content inline size: the bleed is padded back, so
/// the content lines up with the card again.
pub fn header_content_inline_px(card_inline_px: f64) -> f64 {
    header_inline_px(card_inline_px) - 2.0 * HEADER_BLEED_INLINE_PX
}

/// The header's block-end padding for the current layout.
pub fn header_padding_block_end_px(viewport_inline_px: f64) -> f64 {
    if is_narrow(viewport_inline_px) {
        HEADER_PADDING_BLOCK_END_NARROW_PX
    } else {
        HEADER_PADDING_BLOCK_END_PX
    }
}

/// The refresh widget's minimum inline size inside its row: the
/// full row when narrower than the cap, the cap otherwise. In the
/// narrow layout the widget also takes `inline-size: 100%`.
pub fn refresh_widget_min_inline_px(row_inline_px: f64) -> f64 {
    row_inline_px.min(REFRESH_WIDGET_MIN_INLINE_CAP_PX)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn narrow_layout_starts_at_the_breakpoint() {
        assert!(is_narrow(680.0));
        assert!(is_narrow(360.0));
        assert!(!is_narrow(681.0));
    }

    #[test]
    fn card_caps_at_ninety_two_percent_of_the_viewport() {
        assert_eq!(card_inline_px(1200.0, 1000.0), 920.0);
        assert_eq!(card_inline_px(800.0, 1000.0), 800.0);
    }

    #[test]
    fn header_bleeds_and_pads_back_to_the_card() {
        assert_eq!(header_inline_px(920.0), 952.0);
        assert_eq!(header_content_inline_px(920.0), 920.0);
    }

    #[test]
    fn header_bottom_padding_shrinks_when_narrow() {
        assert_eq!(header_padding_block_end_px(1280.0), 12.0);
        assert_eq!(header_padding_block_end_px(680.0), 10.0);
    }

    #[test]
    fn refresh_widget_minimum_caps_at_its_limit() {
        assert_eq!(refresh_widget_min_inline_px(900.0), 360.0);
        assert_eq!(refresh_widget_min_inline_px(320.0), 320.0);
    }
}

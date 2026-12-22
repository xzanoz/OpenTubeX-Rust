//! The stylesheet geometry of `FtProfileChannelList.css`
//! (`src/renderer/components/FtProfileChannelList/FtProfileChannelList.css`),
//! the profile channel picker card: centered heading and selection
//! actions above a scrolling channel list.
//!
//! Caller boundary: Vue rendering, the channel data, selection
//! state, the `:has()`/`:empty` matching, and the theme custom
//! properties (`--card-padding-inline`, `--scrollbar-track-width`)
//! stay with the caller. There is no JavaScript unit test for this
//! stylesheet, so the tests below follow its rules. Preserved
//! quirks: the scroller pulls itself into the card's inline-end
//! padding with a negative margin and pads back at least the
//! scrollbar track width, an empty scroller is hidden outright so
//! it cannot scroll its own scrollbar padding, and on narrow
//! screens the scroller minimum becomes half the viewport block
//! size instead of one 128px row.

/// Viewport width breakpoint, inclusive
/// (`@media only screen and (width <= 680px)`).
pub const NARROW_BREAKPOINT_PX: f64 = 680.0;
/// Heading letter spacing, in em; heading, selected count, and
/// no-results text are centered.
pub const HEADING_LETTER_SPACING_EM: f64 = -0.01;

/// Gap between the selection action buttons.
pub const SELECTION_ACTIONS_GAP_PX: f64 = 12.0;
/// Margin below the selection actions, dropped to zero when the
/// following scroller's flex box is empty.
pub const SELECTION_ACTIONS_MARGIN_BLOCK_END_PX: f64 = 16.0;
/// Bottom padding of the load-more row; the card itself has no
/// bottom padding because the channel bubbles bring their own.
pub const LOAD_MORE_PADDING_BLOCK_END_PX: f64 = 16.0;

/// Card inline size as a fraction of its container, widened on
/// narrow screens. Block margins are zero, inline margins auto,
/// and the card is a column flex item (`flex: 1 0 auto`) filling
/// the space ProfileSettings leaves for the list.
pub const CARD_INLINE_FRACTION: f64 = 0.85;
pub const CARD_INLINE_FRACTION_NARROW: f64 = 0.90;

/// Scroller minimum block size: one row of channels, or half the
/// viewport block size on narrow screens.
pub const SCROLLER_MIN_BLOCK_PX: f64 = 128.0;
pub const SCROLLER_MIN_BLOCK_NARROW_VB: f64 = 50.0;

/// Whether the narrow media query applies at a viewport width.
pub fn is_narrow(viewport_inline_px: f64) -> bool {
    viewport_inline_px <= NARROW_BREAKPOINT_PX
}

/// The card's inline size inside its container.
pub fn card_inline_px(container_inline_px: f64, viewport_inline_px: f64) -> f64 {
    let fraction = if is_narrow(viewport_inline_px) {
        CARD_INLINE_FRACTION_NARROW
    } else {
        CARD_INLINE_FRACTION
    };
    container_inline_px * fraction
}

/// One auto inline margin of the centered card.
pub fn card_margin_inline_px(container_inline_px: f64, viewport_inline_px: f64) -> f64 {
    (container_inline_px - card_inline_px(container_inline_px, viewport_inline_px)) / 2.0
}

/// The scroller's minimum block size. On narrow screens it is
/// `50vb` of the viewport block size so a few rows still show
/// while the window scrolls.
pub fn scroller_min_block_px(viewport_inline_px: f64, viewport_block_px: f64) -> f64 {
    if is_narrow(viewport_inline_px) {
        viewport_block_px * SCROLLER_MIN_BLOCK_NARROW_VB / 100.0
    } else {
        SCROLLER_MIN_BLOCK_PX
    }
}

/// The scroller's inline-end margin:
/// `calc(-1 * var(--card-padding-inline))`, pulling it into the
/// card's padding so the scrollbar sits at the card edge.
pub fn scroller_margin_inline_end_px(card_padding_inline_px: f64) -> f64 {
    -card_padding_inline_px
}

/// The scroller's inline-end padding:
/// `max(var(--card-padding-inline), var(--scrollbar-track-width))`,
/// so content keeps the card padding or clears the scrollbar,
/// whichever is wider.
pub fn scroller_padding_inline_end_px(
    card_padding_inline_px: f64,
    scrollbar_track_width_px: f64,
) -> f64 {
    card_padding_inline_px.max(scrollbar_track_width_px)
}

/// Margin below the selection actions: zero when the channel list
/// is empty, 16px otherwise.
pub fn selection_actions_margin_block_end_px(channel_list_empty: bool) -> f64 {
    if channel_list_empty {
        0.0
    } else {
        SELECTION_ACTIONS_MARGIN_BLOCK_END_PX
    }
}

/// Whether the scroller is displayed: an empty channel list hides
/// it (`display: none`) so it cannot scroll its own padding.
pub fn scroller_displayed(channel_list_empty: bool) -> bool {
    !channel_list_empty
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn narrow_breakpoint_is_inclusive() {
        assert!(is_narrow(680.0));
        assert!(!is_narrow(681.0));
    }

    #[test]
    fn card_widens_on_narrow_screens_and_stays_centered() {
        assert_eq!(card_inline_px(1000.0, 1200.0), 850.0);
        assert_eq!(card_inline_px(1000.0, 680.0), 900.0);
        assert_eq!(card_margin_inline_px(1000.0, 1200.0), 75.0);
        assert_eq!(card_margin_inline_px(1000.0, 680.0), 50.0);
    }

    #[test]
    fn scroller_minimum_switches_to_half_the_viewport() {
        assert_eq!(scroller_min_block_px(1200.0, 800.0), 128.0);
        assert_eq!(scroller_min_block_px(680.0, 800.0), 400.0);
    }

    #[test]
    fn scroller_bleeds_into_card_padding_but_clears_scrollbar() {
        assert_eq!(scroller_margin_inline_end_px(24.0), -24.0);
        assert_eq!(scroller_padding_inline_end_px(24.0, 12.0), 24.0);
        assert_eq!(scroller_padding_inline_end_px(8.0, 12.0), 12.0);
    }

    #[test]
    fn empty_list_hides_scroller_and_drops_actions_margin() {
        assert!(!scroller_displayed(true));
        assert!(scroller_displayed(false));
        assert_eq!(selection_actions_margin_block_end_px(true), 0.0);
        assert_eq!(selection_actions_margin_block_end_px(false), 16.0);
    }
}

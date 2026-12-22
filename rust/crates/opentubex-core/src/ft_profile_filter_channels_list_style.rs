//! The stylesheet geometry of `FtProfileFilterChannelsList.css`
//! (`src/renderer/components/FtProfileFilterChannelsList/FtProfileFilterChannelsList.css`).
//!
//! Caller boundary: Vue rendering, the channel data, scroll state,
//! and theme tokens stay with the caller. No JavaScript unit test
//! covers this stylesheet, so the tests follow its rules.

/// `.card` inline size as a fraction of the container.
pub const CARD_INLINE_FRACTION: f64 = 0.85;
/// `.card` inline fraction at viewport width <= 680px.
pub const CARD_INLINE_FRACTION_NARROW: f64 = 0.90;
/// Narrow breakpoint in px, inclusive (`width <= 680px`).
pub const NARROW_MAX_WIDTH_PX: f64 = 680.0;
/// `.card` block-start padding in px.
pub const CARD_PADDING_BLOCK_START_PX: f64 = 6.0;
/// `.card` block margins: start/end in px.
pub const CARD_MARGIN_BLOCK_END_PX: f64 = 15.0;
/// `.card :deep(.select)` block-start margin in px.
pub const SELECT_MARGIN_BLOCK_START_PX: f64 = 18.0;
/// `.channelScroller` minimum block size in px (one row).
pub const SCROLLER_MIN_BLOCK_PX: f64 = 128.0;
/// Narrow `.channelScroller` minimum block size in vb units.
pub const SCROLLER_MIN_BLOCK_NARROW_VB: f64 = 50.0;
/// Heading letter spacing in em.
pub const HEADING_LETTER_SPACING_EM: f64 = -0.01;

/// Card inline size for a container and viewport width.
pub fn card_inline_px(container_inline_px: f64, viewport_width_px: f64) -> f64 {
    let fraction = if viewport_width_px <= NARROW_MAX_WIDTH_PX {
        CARD_INLINE_FRACTION_NARROW
    } else {
        CARD_INLINE_FRACTION
    };
    container_inline_px.max(0.0) * fraction
}

/// Card inline-start offset from `margin-inline: auto`.
pub fn card_inline_start_px(container_inline_px: f64, viewport_width_px: f64) -> f64 {
    (container_inline_px.max(0.0) - card_inline_px(container_inline_px, viewport_width_px)) / 2.0
}

/// Scroller inline-end padding: the larger of card padding and
/// scrollbar track width, so content clears the scrollbar.
pub fn scroller_padding_inline_end_px(card_padding_inline_px: f64, scrollbar_track_px: f64) -> f64 {
    card_padding_inline_px.max(scrollbar_track_px)
}

/// Scroller minimum block size; narrow viewports use 50vb of the
/// viewport block size so a few rows still show.
pub fn scroller_min_block_px(viewport_width_px: f64, viewport_block_px: f64) -> f64 {
    if viewport_width_px <= NARROW_MAX_WIDTH_PX {
        viewport_block_px.max(0.0) * SCROLLER_MIN_BLOCK_NARROW_VB / 100.0
    } else {
        SCROLLER_MIN_BLOCK_PX
    }
}

/// Whether the scroller is hidden: an empty flex box inside hides
/// it so its own scrollbar padding does not scroll.
pub fn scroller_hidden(flex_box_empty: bool) -> bool {
    flex_box_empty
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn card_fraction_switches_at_680_inclusive() {
        assert_eq!(card_inline_px(1000.0, 681.0), 850.0);
        assert_eq!(card_inline_px(1000.0, 680.0), 900.0);
        assert_eq!(card_inline_start_px(1000.0, 681.0), 75.0);
        assert_eq!(card_inline_px(-5.0, 681.0), 0.0);
    }

    #[test]
    fn scroller_geometry_follows_the_rules() {
        assert_eq!(scroller_padding_inline_end_px(16.0, 12.0), 16.0);
        assert_eq!(scroller_padding_inline_end_px(8.0, 12.0), 12.0);
        assert_eq!(scroller_min_block_px(1024.0, 800.0), 128.0);
        assert_eq!(scroller_min_block_px(680.0, 800.0), 400.0);
        assert!(scroller_hidden(true));
        assert!(!scroller_hidden(false));
    }
}

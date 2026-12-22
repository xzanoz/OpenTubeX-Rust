//! The stylesheet geometry of `Trending.css`
//! (`src/renderer/views/Trending/Trending.css`), the trending
//! page card with its sticky header and info tabs.
//!
//! Caller boundary: Vue rendering, the tab and refresh data,
//! the fixed-background painting, and the theme custom
//! properties (`--top-nav-sticky-offset`, `--page-title-offset`,
//! `--card-bg-color`, `--card-bg-image`, `--primary-color`,
//! `--tertiary-text-color`, `--shape-corner-medium`,
//! `--primary-shadow-color`) stay with the caller. There is no
//! JavaScript unit test for this stylesheet, so the tests
//! below follow its rules. Preserved quirks: the header bleeds
//! 16px past the card on both sides and pads back by the same
//! amount, and at narrow widths a bare refresh button (no
//! timestamp) leaves its row and sits beside the title through
//! `display: contents` and negative orders.

/// Card maximum inline size, in dynamic viewport inline units.
pub const CARD_MAX_INLINE_DVI: f64 = 92.0;
/// Card space below the page.
pub const CARD_MARGIN_BLOCK_END_PX: f64 = 60.0;
/// Header stacking order above the scrolling rows.
pub const HEADER_Z_INDEX: i32 = 3;
/// Header space below, room for the first row's focus ring.
pub const HEADER_MARGIN_BLOCK_END_PX: f64 = 6.0;
/// Header inline bleed and matching padding.
pub const HEADER_BLEED_PX: f64 = 16.0;
/// Header block-end padding, and its narrow-width value.
pub const HEADER_PADDING_BLOCK_END_PX: f64 = 12.0;
pub const HEADER_PADDING_BLOCK_END_NARROW_PX: f64 = 10.0;
/// Title and tabs row gaps, block and inline.
pub const ROW_GAP_BLOCK_PX: f64 = 12.0;
pub const ROW_GAP_INLINE_PX: f64 = 20.0;
/// Narrow title row block gap and tabs row inline gap.
pub const TITLE_ROW_GAP_BLOCK_NARROW_PX: f64 = 8.0;
pub const TABS_ROW_GAP_INLINE_NARROW_PX: f64 = 8.0;
/// Width breakpoints: narrow at or below 680px, the middle
/// band above 680px up to 1280px, tab icons hidden at or
/// below 480px.
pub const NARROW_MAX_WIDTH_PX: f64 = 680.0;
pub const MIDDLE_MAX_WIDTH_PX: f64 = 1280.0;
pub const ICON_HIDE_MAX_WIDTH_PX: f64 = 480.0;

/// Whether the narrow layout applies.
pub fn is_narrow(width_px: f64) -> bool {
    width_px <= NARROW_MAX_WIDTH_PX
}

/// Material tab inline padding by width band: 15px wide, 12px
/// in the middle band, 4px narrow.
pub fn tab_padding_inline_px(width_px: f64) -> f64 {
    if width_px <= NARROW_MAX_WIDTH_PX {
        4.0
    } else if width_px <= MIDDLE_MAX_WIDTH_PX {
        12.0
    } else {
        15.0
    }
}

/// Material tab font size in em: 1.1em, or 0.9em narrow. The
/// middle band keeps the wide size.
pub fn tab_font_em(width_px: f64) -> f64 {
    if is_narrow(width_px) {
        0.9
    } else {
        1.1
    }
}

/// Material tab minimum height: only the narrow layout sets
/// the 48px touch target.
pub fn tab_min_height_px(width_px: f64) -> Option<f64> {
    if is_narrow(width_px) {
        Some(48.0)
    } else {
        None
    }
}

/// Info tabs gap, block and inline, by width band. The middle
/// band only overrides the column gap; narrow removes both.
pub fn info_tabs_gap_px(width_px: f64) -> (f64, f64) {
    if width_px <= NARROW_MAX_WIDTH_PX {
        (0.0, 0.0)
    } else if width_px <= MIDDLE_MAX_WIDTH_PX {
        (4.0, 8.0)
    } else {
        (4.0, 10.0)
    }
}

/// Header block-end padding by width.
pub fn header_padding_block_end_px(width_px: f64) -> f64 {
    if is_narrow(width_px) {
        HEADER_PADDING_BLOCK_END_NARROW_PX
    } else {
        HEADER_PADDING_BLOCK_END_PX
    }
}

/// Whether tab icons show: hidden at or below 480px.
pub fn tab_icon_visible(width_px: f64) -> bool {
    width_px > ICON_HIDE_MAX_WIDTH_PX
}

/// Whether the bare-refresh rearrangement applies: narrow, and
/// the refresh widget has no timestamp, so it takes no row of
/// its own and moves beside the title.
pub fn bare_refresh_beside_title(width_px: f64, has_timestamp: bool) -> bool {
    is_narrow(width_px) && !has_timestamp
}

/// Flex orders under the bare-refresh rearrangement: title
/// first, then the refresh button, then the tabs full-width.
pub const BARE_TITLE_ORDER: i32 = -2;
pub const BARE_REFRESH_ORDER: i32 = -1;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tab_padding_follows_the_three_bands() {
        assert_eq!(tab_padding_inline_px(1600.0), 15.0);
        assert_eq!(tab_padding_inline_px(1280.0), 12.0);
        assert_eq!(tab_padding_inline_px(681.0), 12.0);
        assert_eq!(tab_padding_inline_px(680.0), 4.0);
        assert_eq!(tab_padding_inline_px(360.0), 4.0);
    }

    #[test]
    fn narrow_tabs_shrink_font_and_gain_touch_height() {
        assert_eq!(tab_font_em(1280.0), 1.1);
        assert_eq!(tab_font_em(680.0), 0.9);
        assert_eq!(tab_min_height_px(681.0), None);
        assert_eq!(tab_min_height_px(680.0), Some(48.0));
    }

    #[test]
    fn info_tabs_gap_tightens_by_band() {
        assert_eq!(info_tabs_gap_px(1600.0), (4.0, 10.0));
        assert_eq!(info_tabs_gap_px(1000.0), (4.0, 8.0));
        assert_eq!(info_tabs_gap_px(680.0), (0.0, 0.0));
    }

    #[test]
    fn header_and_icons_respond_to_width() {
        assert_eq!(header_padding_block_end_px(681.0), 12.0);
        assert_eq!(header_padding_block_end_px(680.0), 10.0);
        assert!(tab_icon_visible(481.0));
        assert!(!tab_icon_visible(480.0));
    }

    #[test]
    fn bare_refresh_moves_beside_the_title_only_when_narrow() {
        assert!(bare_refresh_beside_title(680.0, false));
        assert!(!bare_refresh_beside_title(680.0, true));
        assert!(!bare_refresh_beside_title(1024.0, false));
        assert_eq!((BARE_TITLE_ORDER, BARE_REFRESH_ORDER), (-2, -1));
    }
}

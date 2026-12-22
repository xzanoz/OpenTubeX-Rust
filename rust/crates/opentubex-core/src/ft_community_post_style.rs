//! `src/renderer/components/FtCommunityPost/FtCommunityPost.scss`:
//! post card, author row, rating and comment targets, playlist
//! preview, and the image slider controls.
//!
//! Caller boundary: the shared `ft-list-item` partial, theme and
//! motion tokens, Swiper behaviour, and rendering stay with the
//! caller. No JavaScript unit test covers this stylesheet; tests
//! follow its rules.

pub const OUTSIDE_INLINE_FRACTION: f64 = 0.40;
pub const OUTSIDE_FULL_MAX_WIDTH_PX: f64 = 768.0;
pub const CARD_PADDING_PX: f64 = 16.0;
pub const HIDDEN_OPACITY: f64 = 0.85;
pub const THUMBNAIL_PX: f64 = 55.0;
pub const SHARED_THUMBNAIL_PX: f64 = 40.0;
pub const THUMBNAIL_MARGIN_END_PX: f64 = 5.0;
pub const AUTHOR_FONT_PX: f64 = 15.0;
pub const AUTHOR_MARGIN_INLINE: (f64, f64) = (5.0, 6.0);
pub const TRANSLATION_MARGIN_BLOCK: (f64, f64) = (-8.0, 8.0);
pub const TRANSLATION_MARGIN_START_PX: f64 = -10.0;
pub const COMMENTS_MIN_BLOCK_PX: f64 = 38.0;
pub const COMMENTS_RADIUS_BASE_PX: f64 = 19.0;
pub const TOUCH_MIN_BLOCK_PX: f64 = 48.0;
pub const TOUCH_RADIUS_BASE_PX: f64 = 24.0;
pub const COARSE_MAX_WIDTH_PX: f64 = 680.0;
pub const BOTTOM_FONT_PX: f64 = 15.0;
pub const BOTTOM_MARGIN_TOP_PX: f64 = 12.0;
pub const LIKE_BAR_BLOCK_PX: f64 = 8.0;
pub const LIKE_BAR_MARGIN_END_PX: f64 = 4.0;
pub const COUNT_PADDING_INLINE_PX: f64 = 10.0;
pub const TOUCH_COUNT_PADDING_INLINE_PX: f64 = 14.0;
pub const OPTIONS_MARGIN_START_PX: f64 = 4.0;
pub const RATING_MIN_BLOCK_PX: f64 = 36.0;
pub const RATING_GAP_PX: f64 = 6.0;
pub const RATING_PADDING_INLINE_PX: f64 = 10.0;
pub const TOUCH_RATING_PADDING_INLINE_PX: f64 = 14.0;
pub const RATING_OUTLINE_PX: f64 = 2.0;
pub const RATING_OUTLINE_OFFSET_PX: f64 = 2.0;
pub const COUNT_WEIGHT: u32 = 600;
pub const PLAYLIST_TEXT_MARGIN_START_PX: f64 = 10.0;
pub const PLAYLIST_TEXT_INLINE_FRACTION: f64 = 0.50;
pub const PLAYLIST_VIDEOS_PADDING_TOP_PX: f64 = 10.0;
pub const SLIDER_SURFACE_MIX: f64 = 0.12;
pub const SLIDER_BUTTON_PX: f64 = 40.0;
pub const SLIDER_BUTTON_INSET_PX: f64 = 12.0;
pub const SLIDER_BUTTON_FONT_PX: f64 = 24.0;
pub const SLIDER_BUTTON_Z: i32 = 10;
pub const SLIDER_HOVER_MIX: f64 = 0.08;
pub const SLIDER_ACTIVE_MIX: f64 = 0.12;
pub const SLIDER_HIDDEN_SCALE: f64 = 0.6;
pub const PAGINATION_INSET_END_PX: f64 = 12.0;
pub const PAGINATION_GAP_PX: f64 = 6.0;
pub const PAGINATION_PADDING: (f64, f64) = (6.0, 8.0);
pub const BULLET_PX: f64 = 8.0;
pub const BULLET_ACTIVE_INLINE_PX: f64 = 24.0;
pub const BULLET_MIX: f64 = 0.38;
pub const BULLET_HOVER_MIX: f64 = 0.60;
pub const SHARED_CARD_MARGIN_TOP_PX: f64 = 8.0;
pub const SHARED_CARD_PADDING_PX: f64 = 12.0;
pub const SHARED_BOTTOM_MARGIN_TOP_PX: f64 = 8.0;

/// Standalone post width: 40%, full width at or below 768px.
pub fn outside_inline_px(container_px: f64, width_px: f64) -> f64 {
    if width_px <= OUTSIDE_FULL_MAX_WIDTH_PX {
        container_px
    } else {
        container_px * OUTSIDE_INLINE_FRACTION
    }
}

/// Stacked cards keep large corners only on the outer edges:
/// (start corners large, end corners large).
pub fn stacked_large_corners(first: bool, last: bool) -> (bool, bool) {
    (first, last)
}

pub fn coarse_or_narrow(coarse_pointer: bool, width_px: f64) -> bool {
    coarse_pointer || width_px <= COARSE_MAX_WIDTH_PX
}

/// Comments link minimum block size and radius for the roundness.
pub fn comments_link(coarse_pointer: bool, width_px: f64, roundness: f64) -> (f64, f64) {
    if coarse_or_narrow(coarse_pointer, width_px) {
        (TOUCH_MIN_BLOCK_PX, TOUCH_RADIUS_BASE_PX * roundness)
    } else {
        (COMMENTS_MIN_BLOCK_PX, COMMENTS_RADIUS_BASE_PX * roundness)
    }
}

/// Rating button minimum block size and inline padding. The like
/// count variant drops the padding in both modes.
pub fn rating_button(coarse_pointer: bool, width_px: f64, like_count: bool) -> (f64, Option<f64>) {
    let touch = coarse_or_narrow(coarse_pointer, width_px);
    let min = if touch {
        TOUCH_MIN_BLOCK_PX
    } else {
        RATING_MIN_BLOCK_PX
    };
    let padding = if like_count {
        None
    } else if touch {
        Some(TOUCH_RATING_PADDING_INLINE_PX)
    } else {
        Some(RATING_PADDING_INLINE_PX)
    };
    (min, padding)
}

/// Count and comments inline padding grows on touch targets.
pub fn count_padding_inline_px(coarse_pointer: bool, width_px: f64) -> f64 {
    if coarse_or_narrow(coarse_pointer, width_px) {
        TOUCH_COUNT_PADDING_INLINE_PX
    } else {
        COUNT_PADDING_INLINE_PX
    }
}

/// Slider button visibility: locked (single slide) hides it; a
/// disabled end shrinks away unless focused; without hover or
/// focus it hides, and touch screens also let taps pass through.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SliderButton {
    pub displayed: bool,
    pub opacity: f64,
    pub scale: f64,
    pub pointer_events: bool,
}

pub fn slider_button(
    locked: bool,
    disabled: bool,
    focus_visible: bool,
    hover_capable: bool,
    container_hovered: bool,
) -> SliderButton {
    if locked {
        return SliderButton {
            displayed: false,
            opacity: 0.0,
            scale: SLIDER_HIDDEN_SCALE,
            pointer_events: false,
        };
    }
    if disabled {
        let hidden = !focus_visible;
        return SliderButton {
            displayed: true,
            opacity: if hidden { 0.0 } else { 1.0 },
            scale: if hidden { SLIDER_HIDDEN_SCALE } else { 1.0 },
            pointer_events: false,
        };
    }
    let revealed = focus_visible || (hover_capable && container_hovered);
    SliderButton {
        displayed: true,
        opacity: if revealed { 1.0 } else { 0.0 },
        scale: if revealed { 1.0 } else { SLIDER_HIDDEN_SCALE },
        pointer_events: hover_capable || revealed,
    }
}

/// Pagination bullet inline size; the current dot stretches.
pub fn bullet_inline_px(active: bool) -> f64 {
    if active {
        BULLET_ACTIVE_INLINE_PX
    } else {
        BULLET_PX
    }
}

/// Pagination total inline size for `count` bullets, one active.
pub fn pagination_inline_px(count: u32) -> f64 {
    if count == 0 {
        0.0
    } else {
        BULLET_ACTIVE_INLINE_PX
            + f64::from(count - 1) * BULLET_PX
            + f64::from(count - 1) * PAGINATION_GAP_PX
            + 2.0 * PAGINATION_PADDING.1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn outside_width_breakpoint() {
        assert_eq!(outside_inline_px(1000.0, 769.0), 400.0);
        assert_eq!(outside_inline_px(1000.0, 768.0), 1000.0);
        assert_eq!(stacked_large_corners(true, false), (true, false));
        assert_eq!(stacked_large_corners(false, false), (false, false));
    }

    #[test]
    fn touch_targets() {
        assert_eq!(comments_link(false, 1000.0, 1.0), (38.0, 19.0));
        assert_eq!(comments_link(false, 680.0, 0.5), (48.0, 12.0));
        assert_eq!(rating_button(false, 1000.0, false), (36.0, Some(10.0)));
        assert_eq!(rating_button(true, 1000.0, false), (48.0, Some(14.0)));
        assert_eq!(rating_button(true, 1000.0, true), (48.0, None));
        assert_eq!(count_padding_inline_px(true, 1000.0), 14.0);
    }

    #[test]
    fn slider_states() {
        assert!(!slider_button(true, false, true, true, true).displayed);
        let end = slider_button(false, true, false, true, true);
        assert_eq!(
            (end.opacity, end.scale, end.pointer_events),
            (0.0, 0.6, false)
        );
        assert_eq!(slider_button(false, true, true, true, false).opacity, 1.0);
        let touch = slider_button(false, false, false, false, false);
        assert_eq!((touch.opacity, touch.pointer_events), (0.0, false));
        let hover = slider_button(false, false, false, true, false);
        assert_eq!((hover.opacity, hover.pointer_events), (0.0, true));
        assert_eq!(slider_button(false, false, false, true, true).opacity, 1.0);
    }

    #[test]
    fn pagination_math() {
        assert_eq!(bullet_inline_px(true), 24.0);
        assert_eq!(pagination_inline_px(0), 0.0);
        assert_eq!(pagination_inline_px(3), 24.0 + 16.0 + 12.0 + 16.0);
    }
}

//! The stylesheet geometry of `PhoneCommentsButton.css`
//! (`src/renderer/components/PhoneCommentsButton/PhoneCommentsButton.css`),
//! the phone comments panel button with its rotating preview.
//!
//! Caller boundary: Vue rendering, the comment data and preview
//! rotation, opening the panel, and the theme custom properties
//! (`--phone-touch-target`, `--secondary-text-color`,
//! `--primary-text-color`, `--secondary-card-bg-color`,
//! `--card-bg-color`, `--shape-corner-extra-small`,
//! `--motion-fast-effects`, `--motion-default-effects`,
//! `--motion-default-spatial`) stay with the caller. There is no
//! JavaScript unit test for this stylesheet, so the tests below
//! follow its rules. Preserved quirks: the author's name keeps a
//! physical 4px margin because its direction can differ from the
//! comment's, and the skeleton shimmer uses the card color
//! because the opaque card would hide the default shimmer.

/// Open button padding, block and inline, and its minimum block
/// size: the phone touch target, 48px when unset.
pub const OPEN_PADDING_BLOCK_PX: f64 = 12.0;
pub const OPEN_PADDING_INLINE_PX: f64 = 16.0;
pub const TOUCH_TARGET_FALLBACK_PX: f64 = 48.0;
/// Heading gap and minimum block size.
pub const HEADING_GAP_PX: f64 = 8.0;
pub const HEADING_MIN_BLOCK_PX: f64 = 24.0;

/// Preview dots: 5px circles, 5px apart, 10px below the heading
/// with 2px block padding.
pub const DOT_PX: f64 = 5.0;
pub const DOT_GAP_PX: f64 = 5.0;
pub const DOTS_MARGIN_TOP_PX: f64 = 10.0;
pub const DOTS_PADDING_BLOCK_PX: f64 = 2.0;
/// Dot opacity and scale, idle and active.
pub const DOT_IDLE_OPACITY: f64 = 0.3;
pub const DOT_ACTIVE_SCALE: f64 = 1.3;

/// Preview block size: `max(32px, 2.8em)`, 10px below the dots,
/// at `0.875em` with a 1.4 line height, clamped to two lines.
pub const PREVIEW_MIN_BLOCK_PX: f64 = 32.0;
pub const PREVIEW_BLOCK_EM: f64 = 2.8;
pub const PREVIEW_MARGIN_TOP_PX: f64 = 10.0;
pub const PREVIEW_FONT_EM: f64 = 0.875;
pub const PREVIEW_LINE_HEIGHT: f64 = 1.4;
pub const PREVIEW_LINE_CLAMP: u32 = 2;
/// Gap between a preview row's avatar and its excerpt.
pub const ROW_GAP_PX: f64 = 10.0;
/// Avatar size, square and round.
pub const AVATAR_PX: f64 = 32.0;
/// Skeleton excerpt: 6px between lines of `0.875em`, the short
/// line 60% wide.
pub const SKELETON_GAP_PX: f64 = 6.0;
pub const SKELETON_LINE_EM: f64 = 0.875;
pub const SKELETON_SHORT_SHARE: f64 = 0.6;
/// Shimmer gradient stops, as shares of its width.
pub const SHIMMER_STOP_START: f64 = 0.25;
pub const SHIMMER_STOP_MIDDLE: f64 = 0.37;
pub const SHIMMER_STOP_END: f64 = 0.63;
/// Physical margin between the author's name and the comment.
pub const AUTHOR_MARGIN_PX: f64 = 4.0;
/// Preview swap travel: the entering row starts 4px below, the
/// leaving row ends 4px above, both fading out or in.
pub const PREVIEW_SWAP_TRAVEL_PX: f64 = 4.0;

/// The open button's minimum block size: the touch target token
/// when the caller sets it, else 48px.
pub fn open_min_block_px(touch_target_px: Option<f64>) -> f64 {
    touch_target_px.unwrap_or(TOUCH_TARGET_FALLBACK_PX)
}

/// The dots row inline size for a dot count, gaps between only.
pub fn dots_inline_px(dots: u32) -> f64 {
    if dots == 0 {
        0.0
    } else {
        dots as f64 * DOT_PX + (dots - 1) as f64 * DOT_GAP_PX
    }
}

/// A dot's opacity: full while it marks the shown preview.
pub fn dot_opacity(active: bool) -> f64 {
    if active {
        1.0
    } else {
        DOT_IDLE_OPACITY
    }
}

/// A dot's scale: grown while active.
pub fn dot_scale(active: bool) -> f64 {
    if active {
        DOT_ACTIVE_SCALE
    } else {
        1.0
    }
}

/// Preview block size at an inherited font size: `max(32px,
/// 2.8em)`.
pub fn preview_block_px(font_px: f64) -> f64 {
    PREVIEW_MIN_BLOCK_PX.max(PREVIEW_BLOCK_EM * font_px)
}

/// The excerpt inline size in a preview row: the row minus the
/// avatar and the gap.
pub fn excerpt_inline_px(row_inline_px: f64) -> f64 {
    row_inline_px - AVATAR_PX - ROW_GAP_PX
}

/// The short skeleton line inline size in its container.
pub fn skeleton_short_inline_px(container_inline_px: f64) -> f64 {
    container_inline_px * SKELETON_SHORT_SHARE
}

/// Which physical side carries the author's 4px margin: the
/// comment's side of the name, right in LTR and left in RTL.
pub fn author_margin_side(rtl: bool) -> &'static str {
    if rtl {
        "left"
    } else {
        "right"
    }
}

/// A preview row's vertical offset during the swap: entering
/// rows start below, leaving rows end above.
pub fn preview_swap_offset_px(entering: bool) -> f64 {
    if entering {
        PREVIEW_SWAP_TRAVEL_PX
    } else {
        -PREVIEW_SWAP_TRAVEL_PX
    }
}

/// The dot and preview swap transition: none under reduced
/// motion.
pub fn motion_transition(reduced_motion: bool) -> Option<&'static str> {
    (!reduced_motion)
        .then_some("opacity var(--motion-default-effects), transform var(--motion-default-effects)")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn open_button_keeps_the_touch_target() {
        assert_eq!(open_min_block_px(None), 48.0);
        assert_eq!(open_min_block_px(Some(56.0)), 56.0);
    }

    #[test]
    fn dots_size_and_mark_the_active_preview() {
        assert_eq!(dots_inline_px(0), 0.0);
        assert_eq!(dots_inline_px(1), 5.0);
        assert_eq!(dots_inline_px(3), 25.0);
        assert_eq!(dot_opacity(true), 1.0);
        assert_eq!(dot_opacity(false), 0.3);
        assert_eq!(dot_scale(true), 1.3);
        assert_eq!(dot_scale(false), 1.0);
    }

    #[test]
    fn preview_block_is_the_larger_of_floor_and_em() {
        assert_eq!(preview_block_px(10.0), 32.0);
        assert_eq!(preview_block_px(16.0), 44.8);
        assert_eq!(excerpt_inline_px(300.0), 258.0);
        assert_eq!(skeleton_short_inline_px(200.0), 120.0);
    }

    #[test]
    fn author_margin_stays_physical_and_swap_travels() {
        assert_eq!(author_margin_side(false), "right");
        assert_eq!(author_margin_side(true), "left");
        assert_eq!(preview_swap_offset_px(true), 4.0);
        assert_eq!(preview_swap_offset_px(false), -4.0);
        assert!(motion_transition(false).is_some());
        assert_eq!(motion_transition(true), None);
    }
}

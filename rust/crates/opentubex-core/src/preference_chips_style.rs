//! The stylesheet geometry of `preferenceChips.css`
//! (`src/renderer/components/FtSubscriptionPreferences/preferenceChips.css`),
//! the subscription preference sections: an uppercase label over a
//! wrapping row of toggle chips with checked and mixed states.
//!
//! Caller boundary: Vue rendering, which preferences are checked or
//! mixed, and the theme custom properties stay with the caller.
//! There is no JavaScript unit test for this stylesheet, so the
//! tests below follow its rules. Preserved quirks: long names wrap
//! anywhere so similar names stay distinguishable, and the hover
//! rule comes after the checked rules, so hovering a checked chip
//! replaces its tinted background with the hover color.

/// Section padding: block start/end and inline.
pub const SECTION_PADDING_BLOCK_START_PX: f64 = 2.0;
pub const SECTION_PADDING_BLOCK_END_PX: f64 = 8.0;
pub const SECTION_PADDING_INLINE_PX: f64 = 6.0;

/// Label gap between its icon and text.
pub const LABEL_GAP_PX: f64 = 6.0;
/// Label block padding, start and end.
pub const LABEL_PADDING_BLOCK_START_PX: f64 = 8.0;
pub const LABEL_PADDING_BLOCK_END_PX: f64 = 6.0;
/// Label type: 12px, weight 600, line-height 1.2, uppercase, in
/// the secondary text color.
pub const LABEL_FONT_SIZE_PX: f64 = 12.0;
pub const LABEL_FONT_WEIGHT: u32 = 600;
pub const LABEL_LINE_HEIGHT: f64 = 1.2;

/// Gap between chips, wrapping onto as many rows as needed.
pub const CHIPS_GAP_PX: f64 = 6.0;
/// Chip minimum block size, raised on coarse pointers and narrow
/// viewports.
pub const CHIP_MIN_BLOCK_PX: f64 = 32.0;
pub const CHIP_MIN_BLOCK_TOUCH_PX: f64 = 40.0;
/// Viewport width at or below which chips take the touch size even
/// with a fine pointer.
pub const TOUCH_BREAKPOINT_PX: f64 = 680.0;
/// Gap between a chip's icon and label.
pub const CHIP_GAP_PX: f64 = 6.0;
/// Chip padding: block, and inline start/end (asymmetric, more
/// room after the label).
pub const CHIP_PADDING_BLOCK_PX: f64 = 4.0;
pub const CHIP_PADDING_INLINE_START_PX: f64 = 10.0;
pub const CHIP_PADDING_INLINE_END_PX: f64 = 12.0;
/// Chip border width; the radius is the full corner token.
pub const CHIP_BORDER_PX: f64 = 1.0;
/// Checked chip background: primary color share over transparent,
/// with a transparent border.
pub const CHIP_CHECKED_BG_PRIMARY_SHARE: f64 = 0.20;
/// Mixed chip (some but not all selected channels have it): border
/// primary share over the border color, background primary share
/// over transparent.
pub const CHIP_MIXED_BORDER_PRIMARY_SHARE: f64 = 0.55;
pub const CHIP_MIXED_BG_PRIMARY_SHARE: f64 = 0.08;
/// Disabled chip opacity; its cursor is not-allowed.
pub const CHIP_DISABLED_OPACITY: f64 = 0.4;
/// Focus outline width and offset, in the primary color.
pub const CHIP_FOCUS_OUTLINE_PX: f64 = 2.0;
pub const CHIP_FOCUS_OUTLINE_OFFSET_PX: f64 = 1.0;

/// A chip's tri-state, mirroring `aria-checked`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChipState {
    Unchecked,
    Checked,
    Mixed,
}

/// The label's block size: one line at its line-height plus both
/// block paddings (its margin is zero).
pub fn label_block_px() -> f64 {
    LABEL_FONT_SIZE_PX * LABEL_LINE_HEIGHT
        + LABEL_PADDING_BLOCK_START_PX
        + LABEL_PADDING_BLOCK_END_PX
}

/// The chip minimum block size: the touch size on a coarse pointer
/// or a viewport at or below the breakpoint.
pub fn chip_min_block_px(coarse_pointer: bool, viewport_inline_px: f64) -> f64 {
    if coarse_pointer || viewport_inline_px <= TOUCH_BREAKPOINT_PX {
        CHIP_MIN_BLOCK_TOUCH_PX
    } else {
        CHIP_MIN_BLOCK_PX
    }
}

/// The chip's content inline size at a given chip width: border-box,
/// so both borders and both inline paddings come off the width.
pub fn chip_content_inline_px(chip_inline_px: f64) -> f64 {
    chip_inline_px
        - 2.0 * CHIP_BORDER_PX
        - CHIP_PADDING_INLINE_START_PX
        - CHIP_PADDING_INLINE_END_PX
}

/// The chip's block size for a given content height: the content
/// plus both block paddings and borders, floored at the minimum
/// for the pointer and viewport.
pub fn chip_block_px(content_block_px: f64, coarse_pointer: bool, viewport_inline_px: f64) -> f64 {
    (content_block_px + 2.0 * (CHIP_PADDING_BLOCK_PX + CHIP_BORDER_PX))
        .max(chip_min_block_px(coarse_pointer, viewport_inline_px))
}

/// The chip's background for its state, as (token, primary share):
/// a share of 0 means the token is used as-is. Hover or focus on an
/// enabled chip wins over the checked tints because that rule
/// comes last; disabled chips never take it.
pub fn chip_background(
    state: ChipState,
    disabled: bool,
    hover_or_focus: bool,
) -> (&'static str, f64) {
    if !disabled && hover_or_focus {
        return ("--side-nav-hover-color", 0.0);
    }
    match state {
        ChipState::Unchecked => ("transparent", 0.0),
        ChipState::Checked => ("--primary-color", CHIP_CHECKED_BG_PRIMARY_SHARE),
        ChipState::Mixed => ("--primary-color", CHIP_MIXED_BG_PRIMARY_SHARE),
    }
}

/// Whether the chip's icon takes the primary color: checked and
/// mixed chips only.
pub fn chip_icon_is_primary(state: ChipState) -> bool {
    state != ChipState::Unchecked
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn label_block_is_line_plus_padding() {
        assert!((label_block_px() - 28.4).abs() < 1e-9);
    }

    #[test]
    fn touch_size_on_coarse_pointer_or_narrow_viewport() {
        assert_eq!(chip_min_block_px(false, 1024.0), 32.0);
        assert_eq!(chip_min_block_px(true, 1024.0), 40.0);
        assert_eq!(chip_min_block_px(false, 680.0), 40.0);
        assert_eq!(chip_min_block_px(false, 681.0), 32.0);
    }

    #[test]
    fn chip_content_loses_borders_and_padding() {
        assert_eq!(chip_content_inline_px(120.0), 96.0);
    }

    #[test]
    fn chip_block_floors_at_the_minimum() {
        assert_eq!(chip_block_px(16.0, false, 1024.0), 32.0);
        assert_eq!(chip_block_px(16.0, true, 1024.0), 40.0);
        assert_eq!(chip_block_px(40.0, false, 1024.0), 50.0);
    }

    #[test]
    fn chip_background_follows_state_and_hover() {
        assert_eq!(
            chip_background(ChipState::Unchecked, false, false),
            ("transparent", 0.0)
        );
        assert_eq!(
            chip_background(ChipState::Checked, false, false),
            ("--primary-color", 0.20)
        );
        assert_eq!(
            chip_background(ChipState::Mixed, false, false),
            ("--primary-color", 0.08)
        );
        assert_eq!(
            chip_background(ChipState::Checked, false, true),
            ("--side-nav-hover-color", 0.0)
        );
        assert_eq!(
            chip_background(ChipState::Checked, true, true),
            ("--primary-color", 0.20)
        );
    }

    #[test]
    fn icon_is_primary_when_checked_or_mixed() {
        assert!(!chip_icon_is_primary(ChipState::Unchecked));
        assert!(chip_icon_is_primary(ChipState::Checked));
        assert!(chip_icon_is_primary(ChipState::Mixed));
    }
}

//! The stylesheet geometry of `FtFilterChips.css`
//! (`src/renderer/components/FtFilterChips/FtFilterChips.css`), the
//! Material 3 filter chips: a selected chip is filled, and a check
//! mark leads its label.
//!
//! Caller boundary: Vue rendering, the checked and focus state of
//! each chip's input, the labels and icons, and the theme custom
//! properties (`--secondary-text-color`, `--primary-text-color`,
//! `--primary-color`, `--selected-container-color`,
//! `--on-selected-container-color`, `--focus-border-width`,
//! `--shape-corner-small`, `--shape-corner-medium`,
//! `--motion-fast-effects`, `--motion-fast-spatial`) stay with the
//! caller. There is no JavaScript unit test for this stylesheet,
//! so the tests below follow its rules. Preserved quirks: the
//! input stays focusable and named for assistive technology as a
//! 1px clipped box while the chip takes the clicks; checking a
//! chip swaps its icon for the check mark, which scales in from
//! zero; and the active mix wins over hover because its rule comes
//! later at the same specificity.

/// Title block-end margin, size, weight, and letter spacing.
pub const TITLE_MARGIN_BLOCK_END_PX: f64 = 8.0;
pub const TITLE_FONT_SIZE_REM: f64 = 0.875;
pub const TITLE_FONT_WEIGHT: u32 = 600;
pub const TITLE_LETTER_SPACING_EM: f64 = 0.01;
/// Gap between chips.
pub const CHIP_LIST_GAP_PX: f64 = 8.0;
/// Chip minimum height, and its touch size on phones.
pub const CHIP_MIN_BLOCK_PX: f64 = 32.0;
pub const CHIP_MIN_BLOCK_TOUCH_PX: f64 = 40.0;
/// At or below this width (or with a coarse pointer) chips take
/// the touch height.
pub const TOUCH_MAX_WIDTH_PX: f64 = 680.0;
/// Chip padding: block, inline, and the tighter inline start when
/// checked or carrying an icon.
pub const CHIP_PADDING_BLOCK_PX: f64 = 5.0;
pub const CHIP_PADDING_INLINE_PX: f64 = 16.0;
pub const CHIP_PADDING_INLINE_START_TIGHT_PX: f64 = 8.0;
/// Gap between check or icon and label.
pub const CHIP_GAP_PX: f64 = 8.0;
/// Chip border: 1px of 65% secondary text color over transparent.
pub const CHIP_BORDER_PX: f64 = 1.0;
pub const CHIP_BORDER_MIX: f64 = 0.65;
/// Primary-text mix over the chip background on hover and active,
/// over transparent unselected and the selected container checked.
pub const HOVER_MIX: f64 = 0.08;
pub const ACTIVE_MIX: f64 = 0.12;
/// Focus ring offset; the ring width is the caller's token.
pub const FOCUS_OUTLINE_OFFSET_PX: f64 = 2.0;
/// Check and icon glyph size (FtIcon draws at 1em).
pub const GLYPH_FONT_SIZE_PX: f64 = 18.0;
/// Hidden input box: 1px, pulled back by a -1px margin, clipped
/// to its centre half.
pub const INPUT_PX: f64 = 1.0;
pub const INPUT_MARGIN_PX: f64 = -1.0;
pub const INPUT_CLIP_INSET_PERCENT: f64 = 50.0;
/// The check mark scales in from zero.
pub const CHECK_ANIMATION_FROM_SCALE: f64 = 0.0;

/// Chip minimum height: 40px for a coarse pointer or a viewport at
/// most 680px wide, else 32px.
pub fn chip_min_block_px(coarse_pointer: bool, viewport_width_px: f64) -> f64 {
    if coarse_pointer || viewport_width_px <= TOUCH_MAX_WIDTH_PX {
        CHIP_MIN_BLOCK_TOUCH_PX
    } else {
        CHIP_MIN_BLOCK_PX
    }
}

/// Inline-start padding: 8px when checked or carrying an icon,
/// else the full 16px. The inline end is always 16px.
pub fn padding_inline_start_px(checked: bool, has_icon: bool) -> f64 {
    if checked || has_icon {
        CHIP_PADDING_INLINE_START_TIGHT_PX
    } else {
        CHIP_PADDING_INLINE_PX
    }
}

/// Background primary-text mix for the pointer state: active wins
/// over hover, neither means no mix. The mix base is transparent
/// unselected, the selected container color checked.
pub fn background_mix(hover: bool, active: bool) -> Option<f64> {
    if active {
        Some(ACTIVE_MIX)
    } else if hover {
        Some(HOVER_MIX)
    } else {
        None
    }
}

/// Corner radius token: medium checked, small otherwise.
pub fn radius_token(checked: bool) -> &'static str {
    if checked {
        "--shape-corner-medium"
    } else {
        "--shape-corner-small"
    }
}

/// A checked chip's border is transparent over its fill.
pub fn border_transparent(checked: bool) -> bool {
    checked
}

/// The check mark shows only checked; the icon shows only
/// unchecked, so exactly one glyph leads the label.
pub fn check_visible(checked: bool) -> bool {
    checked
}

pub fn icon_visible(checked: bool) -> bool {
    !checked
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chip_height_touch_at_coarse_or_narrow() {
        assert_eq!(chip_min_block_px(false, 1024.0), 32.0);
        assert_eq!(chip_min_block_px(false, 680.0), 40.0);
        assert_eq!(chip_min_block_px(false, 681.0), 32.0);
        assert_eq!(chip_min_block_px(true, 1024.0), 40.0);
    }

    #[test]
    fn inline_start_tightens_when_checked_or_icon() {
        assert_eq!(padding_inline_start_px(false, false), 16.0);
        assert_eq!(padding_inline_start_px(true, false), 8.0);
        assert_eq!(padding_inline_start_px(false, true), 8.0);
        assert_eq!(padding_inline_start_px(true, true), 8.0);
    }

    #[test]
    fn active_mix_wins_over_hover() {
        assert_eq!(background_mix(false, false), None);
        assert_eq!(background_mix(true, false), Some(0.08));
        assert_eq!(background_mix(false, true), Some(0.12));
        assert_eq!(background_mix(true, true), Some(0.12));
    }

    #[test]
    fn checked_chip_fills_and_rounds_more() {
        assert_eq!(radius_token(true), "--shape-corner-medium");
        assert_eq!(radius_token(false), "--shape-corner-small");
        assert!(border_transparent(true));
        assert!(!border_transparent(false));
        assert_eq!(CHIP_BORDER_MIX, 0.65);
    }

    #[test]
    fn exactly_one_glyph_leads_the_label() {
        assert!(check_visible(true));
        assert!(!icon_visible(true));
        assert!(!check_visible(false));
        assert!(icon_visible(false));
        assert_eq!(GLYPH_FONT_SIZE_PX, 18.0);
    }

    #[test]
    fn hidden_input_stays_focusable_sized() {
        assert_eq!(INPUT_PX, 1.0);
        assert_eq!(INPUT_MARGIN_PX, -1.0);
        assert_eq!(CHECK_ANIMATION_FROM_SCALE, 0.0);
    }
}

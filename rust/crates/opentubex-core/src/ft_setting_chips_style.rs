//! The stylesheet geometry of `FtSettingChips.css`
//! (`src/renderer/components/FtSettingChips/FtSettingChips.css`),
//! the Material 3 filter chips for toggling settings.
//!
//! Caller boundary: Vue rendering, the checkbox state, the
//! indicator and tooltip buttons, and the theme custom
//! properties (`--secondary-text-color`, `--primary-text-color`,
//! `--selected-container-color`, `--primary-color`,
//! `--shape-corner-small`, `--focus-border-width`,
//! `--motion-fast-effects`) stay with the caller. There is no
//! JavaScript unit test for this stylesheet, so the tests below
//! follow its rules. Preserved quirks: a checked chip hides what
//! it names, so it is filled and crosses its name out; only a
//! disabled chip's own icon and text dim, so its buttons stay
//! readable; the transparent checkbox covers the whole chip and
//! stays focusable while the chip shows the focus ring; and the
//! changed-indicator placeholder is never reserved, because a
//! chip may grow by its reset button.

/// Gap between chips in the wrapping row.
pub const CHIPS_GAP_PX: f64 = 8.0;
/// Chip metrics: 1px border, 6px gap, at least 32px tall, 5px
/// block padding, 8px inline-start and 12px inline-end padding,
/// 0.875rem text on a 1.25rem line.
pub const CHIP_BORDER_PX: f64 = 1.0;
pub const CHIP_GAP_PX: f64 = 6.0;
pub const CHIP_MIN_BLOCK_PX: f64 = 32.0;
pub const CHIP_PADDING_BLOCK_PX: f64 = 5.0;
pub const CHIP_PADDING_INLINE_PX: (f64, f64) = (8.0, 12.0);
pub const CHIP_FONT_SIZE_REM: f64 = 0.875;
pub const CHIP_LINE_HEIGHT_REM: f64 = 1.25;
/// Border color mixes of the secondary text color into
/// transparent: plain, and weaker when disabled.
pub const BORDER_TEXT_MIX: f64 = 0.65;
pub const DISABLED_BORDER_TEXT_MIX: f64 = 0.25;
/// Hover wash: 8% of the primary text color, over transparent
/// or over the selected container when checked.
pub const HOVER_TEXT_MIX: f64 = 0.08;
/// The strikethrough color mix of the current color.
pub const STRIKE_CURRENT_MIX: f64 = 0.60;
/// The chip icon's font size, which sets its glyph size.
pub const ICON_FONT_SIZE_PX: f64 = 18.0;
/// Opacity of a disabled chip's icon and text.
pub const DISABLED_CONTENT_OPACITY: f64 = 0.38;
/// Focus ring offset around the chip.
pub const FOCUS_OUTLINE_OFFSET_PX: f64 = 2.0;

/// A chip's block size for a root font size: the line height
/// plus both block paddings and both borders, never below 32px.
pub fn chip_block_px(root_font_size_px: f64) -> f64 {
    (CHIP_LINE_HEIGHT_REM * root_font_size_px + 2.0 * CHIP_PADDING_BLOCK_PX + 2.0 * CHIP_BORDER_PX)
        .max(CHIP_MIN_BLOCK_PX)
}

/// A chip's inline size for a content width: content plus both
/// inline paddings and both borders.
pub fn chip_inline_px(content_inline_px: f64) -> f64 {
    content_inline_px + CHIP_PADDING_INLINE_PX.0 + CHIP_PADDING_INLINE_PX.1 + 2.0 * CHIP_BORDER_PX
}

/// The chip background, as a token or mix description. A
/// disabled chip ignores hover unless it is also checked, where
/// the selected fill stays.
pub fn background(checked: bool, disabled: bool, hover: bool) -> &'static str {
    match (checked, disabled, hover) {
        (true, true, true) => "--selected-container-color",
        (true, _, true) => "color-mix(primary-text 8%, selected-container)",
        (true, _, false) => "--selected-container-color",
        (false, true, true) => "transparent",
        (false, _, true) => "color-mix(primary-text 8%, transparent)",
        (false, _, false) => "transparent",
    }
}

/// The border's secondary-text mix, or `None` for the
/// transparent border of a checked chip. The disabled rule
/// comes later at equal specificity, so a checked disabled chip
/// still gets the weak mix.
pub fn border_text_mix(checked: bool, disabled: bool) -> Option<f64> {
    if disabled {
        Some(DISABLED_BORDER_TEXT_MIX)
    } else if checked {
        None
    } else {
        Some(BORDER_TEXT_MIX)
    }
}

/// Whether the chip name is crossed out: checked chips hide what
/// they name.
pub fn text_struck_through(checked: bool) -> bool {
    checked
}

/// The icon color token: primary text when checked, secondary
/// otherwise.
pub fn icon_color_token(checked: bool) -> &'static str {
    if checked {
        "--primary-text-color"
    } else {
        "--secondary-text-color"
    }
}

/// The cursor: `not-allowed` while disabled, `pointer`
/// otherwise. The covering checkbox inherits it.
pub fn cursor(disabled: bool) -> &'static str {
    if disabled {
        "not-allowed"
    } else {
        "pointer"
    }
}

/// Opacity of the chip's own icon and text: dimmed while
/// disabled. The indicator and tooltip buttons above the
/// checkbox stay fully visible either way.
pub fn content_opacity(disabled: bool) -> f64 {
    if disabled {
        DISABLED_CONTENT_OPACITY
    } else {
        1.0
    }
}

/// Opacity of the chip's buttons: always full, even disabled.
pub fn button_opacity(_disabled: bool) -> f64 {
    1.0
}

/// Whether the chip shows the focus ring: when its covering
/// checkbox is focus-visible. The checkbox itself has no
/// outline and no opacity, but covers the whole chip.
pub fn focus_ring_shown(input_focus_visible: bool) -> bool {
    input_focus_visible
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chip_size_adds_padding_and_border_with_a_minimum() {
        assert_eq!(chip_block_px(16.0), 32.0);
        assert_eq!(chip_block_px(20.0), 37.0);
        assert_eq!(chip_inline_px(80.0), 102.0);
    }

    #[test]
    fn checked_chips_are_filled_and_crossed_out() {
        assert_eq!(background(true, false, false), "--selected-container-color");
        assert!(text_struck_through(true));
        assert!(!text_struck_through(false));
        assert_eq!(icon_color_token(true), "--primary-text-color");
        assert_eq!(icon_color_token(false), "--secondary-text-color");
    }

    #[test]
    fn hover_washes_unless_disabled_and_unchecked() {
        assert_eq!(
            background(false, false, true),
            "color-mix(primary-text 8%, transparent)"
        );
        assert_eq!(
            background(true, false, true),
            "color-mix(primary-text 8%, selected-container)"
        );
        assert_eq!(background(false, true, true), "transparent");
        assert_eq!(background(true, true, true), "--selected-container-color");
        assert_eq!(background(false, false, false), "transparent");
    }

    #[test]
    fn disabled_border_mix_wins_over_checked() {
        assert_eq!(border_text_mix(false, false), Some(0.65));
        assert_eq!(border_text_mix(true, false), None);
        assert_eq!(border_text_mix(false, true), Some(0.25));
        assert_eq!(border_text_mix(true, true), Some(0.25));
    }

    #[test]
    fn disabled_content_dims_but_buttons_stay_readable() {
        assert_eq!(content_opacity(true), 0.38);
        assert_eq!(content_opacity(false), 1.0);
        assert_eq!(button_opacity(true), 1.0);
        assert_eq!(cursor(true), "not-allowed");
        assert_eq!(cursor(false), "pointer");
    }

    #[test]
    fn focus_ring_follows_the_covering_checkbox() {
        assert!(focus_ring_shown(true));
        assert!(!focus_ring_shown(false));
    }
}

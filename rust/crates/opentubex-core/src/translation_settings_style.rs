//! The stylesheet geometry of `TranslationSettings.css`
//! (`src/renderer/components/Settings/General/TranslationSettings.css`),
//! the translation language chips and model rows in general
//! settings.
//!
//! Caller boundary: Vue rendering, the language and model data,
//! downloading state, and the theme custom properties
//! (`--divider-color`, `--primary-text-color`,
//! `--secondary-text-color`, `--accent-color`,
//! `--text-with-accent-color`, `--shape-corner-small`,
//! `--shape-corner-full`, `--motion-fast-effects`) stay with
//! the caller. There is no JavaScript unit test for this
//! stylesheet, so the tests below follow its rules. Preserved
//! quirks: chips are 40px tall but rows stay 48px apart so the
//! remove buttons' extended touch targets never overlap, and
//! the model arrow flips in RTL so it points the way the text
//! reads.

/// Gap between language chips, both axes.
pub const CHIP_LIST_GAP_PX: f64 = 8.0;
/// Space above the chip list, below the row's text.
pub const CHIP_LIST_MARGIN_BLOCK_START_PX: f64 = 12.0;
/// Chip minimum block size, matching the settings text size.
pub const CHIP_MIN_BLOCK_PX: f64 = 40.0;
/// Chip border width.
pub const CHIP_BORDER_PX: f64 = 1.0;
/// Chip inline padding, start and end.
pub const CHIP_PADDING_INLINE_START_PX: f64 = 16.0;
pub const CHIP_PADDING_INLINE_END_PX: f64 = 6.0;
/// Gap between a chip's label and its remove button.
pub const CHIP_GAP_PX: f64 = 6.0;
/// Chip font size and line height.
pub const CHIP_FONT_PX: f64 = 16.0;
pub const CHIP_LINE_HEIGHT_PX: f64 = 24.0;
/// Opacity of a chip whose remove button is disabled.
pub const CHIP_DISABLED_OPACITY: f64 = 0.38;
/// Remove button size, square.
pub const REMOVE_SIZE_PX: f64 = 28.0;
/// The remove button's touch target extends this far past it
/// on every side (`inset: -10px` on its `::after`).
pub const REMOVE_TOUCH_BLEED_PX: f64 = 10.0;
/// Primary-text share mixed into the remove button background
/// on hover or focus, and while pressed.
pub const REMOVE_HOVER_MIX: f64 = 0.08;
pub const REMOVE_ACTIVE_MIX: f64 = 0.12;
/// Accent share kept in a kept model's pin background on hover
/// or focus; the rest is the text-with-accent color.
pub const KEEP_HOVER_ACCENT_MIX: f64 = 0.88;

/// Row pitch of the chip list: chip height plus the list gap.
pub fn chip_row_pitch_px() -> f64 {
    CHIP_MIN_BLOCK_PX + CHIP_LIST_GAP_PX
}

/// The remove button's touch target size: the button plus the
/// bleed on both sides, reaching the 48px row pitch.
pub fn remove_touch_target_px() -> f64 {
    REMOVE_SIZE_PX + 2.0 * REMOVE_TOUCH_BLEED_PX
}

/// A chip's opacity: dimmed while its remove button is
/// disabled (`:has(.translationLanguageRemove:disabled)`).
pub fn chip_opacity(remove_disabled: bool) -> f64 {
    if remove_disabled {
        CHIP_DISABLED_OPACITY
    } else {
        1.0
    }
}

/// The remove button's cursor.
pub fn remove_cursor(disabled: bool) -> &'static str {
    if disabled {
        "not-allowed"
    } else {
        "pointer"
    }
}

/// Primary-text share in the remove button background: pressed
/// wins over hover or focus; both need the button enabled.
pub fn remove_background_mix(hover_or_focus: bool, active: bool, disabled: bool) -> Option<f64> {
    if disabled {
        None
    } else if active {
        Some(REMOVE_ACTIVE_MIX)
    } else if hover_or_focus {
        Some(REMOVE_HOVER_MIX)
    } else {
        None
    }
}

/// The model arrow's horizontal scale: flipped in RTL.
pub fn arrow_scale_x(rtl: bool) -> f64 {
    if rtl {
        -1.0
    } else {
        1.0
    }
}

/// Accent share in a kept model's pin background: full accent
/// normally, mixed toward the text color on hover or focus
/// while enabled; an unkept pin has no accent background.
pub fn keep_background_accent_mix(kept: bool, hover_or_focus: bool, disabled: bool) -> Option<f64> {
    if !kept {
        None
    } else if hover_or_focus && !disabled {
        Some(KEEP_HOVER_ACCENT_MIX)
    } else {
        Some(1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_stay_48px_apart_for_touch_targets() {
        assert_eq!(chip_row_pitch_px(), 48.0);
        assert_eq!(remove_touch_target_px(), 48.0);
    }

    #[test]
    fn chip_dims_while_remove_is_disabled() {
        assert_eq!(chip_opacity(true), 0.38);
        assert_eq!(chip_opacity(false), 1.0);
        assert_eq!(remove_cursor(true), "not-allowed");
        assert_eq!(remove_cursor(false), "pointer");
    }

    #[test]
    fn remove_background_mix_prefers_pressed() {
        assert_eq!(remove_background_mix(true, false, false), Some(0.08));
        assert_eq!(remove_background_mix(true, true, false), Some(0.12));
        assert_eq!(remove_background_mix(false, false, false), None);
        assert_eq!(remove_background_mix(true, true, true), None);
    }

    #[test]
    fn arrow_flips_in_rtl() {
        assert_eq!(arrow_scale_x(false), 1.0);
        assert_eq!(arrow_scale_x(true), -1.0);
    }

    #[test]
    fn kept_pin_mixes_only_on_hover_while_enabled() {
        assert_eq!(keep_background_accent_mix(true, false, false), Some(1.0));
        assert_eq!(keep_background_accent_mix(true, true, false), Some(0.88));
        assert_eq!(keep_background_accent_mix(true, true, true), Some(1.0));
        assert_eq!(keep_background_accent_mix(false, true, false), None);
    }
}

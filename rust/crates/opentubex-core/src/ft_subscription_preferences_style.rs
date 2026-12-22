//! Stylesheet rules of
//! `src/renderer/components/FtSubscriptionPreferences/FtSubscriptionPreferences.css`,
//! the per-channel notification and daily limit preferences.
//!
//! Caller boundary: Vue rendering, bell and limit state, button
//! actions, and theme custom properties stay with the caller. No
//! JavaScript unit test covers this stylesheet, so the tests
//! follow its rules. Preserved quirks: stepper buttons at the
//! limit use `aria-disabled` instead of `disabled` so they keep
//! focus and the popover stays open, consecutive toggle rows
//! share the first row's divider, and the hidden-errors button
//! pulls itself back by its own inline padding.

/// Chip opacity while the notification bell is off.
pub const CHIPS_OFF_OPACITY: f64 = 0.7;
/// Daily limit bar minimum block size and border width.
pub const LIMIT_MIN_BLOCK_PX: f64 = 34.0;
pub const LIMIT_BORDER_PX: f64 = 1.0;
/// Option inline padding.
pub const OPTION_PADDING_INLINE_PX: f64 = 8.0;
/// Stepper button minimum inline size and inline padding.
pub const STEPPER_BUTTON_MIN_INLINE_PX: f64 = 30.0;
pub const STEPPER_BUTTON_PADDING_INLINE_PX: f64 = 4.0;
/// Opacity of a stepper button at the limit (`aria-disabled`).
pub const STEPPER_DISABLED_OPACITY: f64 = 0.4;
/// Count minimum inline size, set in tabular numerals.
pub const COUNT_MIN_INLINE_PX: f64 = 28.0;
/// Primary share mixed into transparent behind a pressed option
/// or active stepper.
pub const ACTIVE_PRIMARY_MIX: f64 = 0.20;
/// Weight of a pressed option and of an active stepper count.
pub const ACTIVE_WEIGHT: u32 = 600;
/// Focus outline width and its inward offset.
pub const FOCUS_OUTLINE_PX: f64 = 2.0;
pub const FOCUS_OUTLINE_OFFSET_PX: f64 = -2.0;
/// Toggle row gap, block padding, and inline start padding; the
/// inline end padding is 0.
pub const TOGGLE_GAP_PX: f64 = 6.0;
pub const TOGGLE_PADDING_BLOCK_PX: f64 = 4.0;
pub const TOGGLE_PADDING_INLINE_START_PX: f64 = 6.0;
/// Width at or below which the touch layout applies, as does any
/// coarse pointer.
pub const TOUCH_MAX_WIDTH_PX: f64 = 680.0;
/// Touch layout sizes: option minimum block, stepper button
/// minimum block and inline.
pub const TOUCH_OPTION_MIN_BLOCK_PX: f64 = 40.0;
pub const TOUCH_STEPPER_BUTTON_MIN_PX: f64 = 44.0;
/// Hidden refresh errors row inline padding.
pub const HIDDEN_ERRORS_PADDING_INLINE_PX: f64 = 6.0;

/// Preference chip opacity: receded while the bell is off, but
/// still available.
pub fn chips_opacity(notifications_off: bool) -> f64 {
    if notifications_off {
        CHIPS_OFF_OPACITY
    } else {
        1.0
    }
}

/// Inline-start border of an option or the stepper: every segment
/// but the first option carries the 1px divider. In the touch
/// layout the stepper drops it for a block-start border instead.
pub fn segment_border_inline_start_px(first: bool, touch_stepper: bool) -> f64 {
    if first || touch_stepper {
        0.0
    } else {
        LIMIT_BORDER_PX
    }
}

/// Stepper button cursor and opacity at the limit.
pub fn stepper_button_cursor(aria_disabled: bool) -> &'static str {
    if aria_disabled {
        "not-allowed"
    } else {
        "pointer"
    }
}

pub fn stepper_button_opacity(aria_disabled: bool) -> f64 {
    if aria_disabled {
        STEPPER_DISABLED_OPACITY
    } else {
        1.0
    }
}

/// Whether a limit button takes the hover colors: hovered or
/// focus-visible, and not `aria-disabled`.
pub fn hover_colors(aria_disabled: bool, hover: bool, focus_visible: bool) -> bool {
    !aria_disabled && (hover || focus_visible)
}

/// Primary share behind a segment: pressed options and the active
/// stepper mix 20% primary into transparent.
pub fn active_primary_mix(pressed_or_active: bool) -> Option<f64> {
    pressed_or_active.then_some(ACTIVE_PRIMARY_MIX)
}

/// Toggle row block-start margin and divider: the first row sits
/// 4px below what precedes it with a divider above; consecutive
/// rows share that divider and drop both.
pub fn toggle_margin_block_start_px(consecutive: bool) -> f64 {
    if consecutive {
        0.0
    } else {
        4.0
    }
}

pub fn toggle_border_block_start_px(consecutive: bool) -> f64 {
    if consecutive {
        0.0
    } else {
        1.0
    }
}

/// Whether the touch layout applies: any coarse pointer, or a
/// width of 680px or less.
pub fn touch_layout(coarse_pointer: bool, width_px: f64) -> bool {
    coarse_pointer || width_px <= TOUCH_MAX_WIDTH_PX
}

/// Option minimum block size: 40px in the touch layout, unset
/// (the bar's 34px governs) otherwise.
pub fn option_min_block_px(touch: bool) -> Option<f64> {
    touch.then_some(TOUCH_OPTION_MIN_BLOCK_PX)
}

/// Stepper flex basis in the touch layout: its own full row.
pub fn stepper_flex_basis_percent(touch: bool) -> Option<f64> {
    touch.then_some(100.0)
}

/// Hidden-errors button inline-end margin: the negative of its
/// own inline padding, lining the label up with the controls
/// above.
pub fn hidden_errors_button_margin_inline_end_px(button_padding_inline_px: f64) -> f64 {
    -button_padding_inline_px
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chips_recede_while_the_bell_is_off() {
        assert_eq!(chips_opacity(true), 0.7);
        assert_eq!(chips_opacity(false), 1.0);
    }

    #[test]
    fn only_the_first_segment_lacks_a_divider() {
        assert_eq!(segment_border_inline_start_px(true, false), 0.0);
        assert_eq!(segment_border_inline_start_px(false, false), 1.0);
        assert_eq!(segment_border_inline_start_px(false, true), 0.0);
    }

    #[test]
    fn aria_disabled_stepper_keeps_focus_but_not_hover() {
        assert_eq!(stepper_button_cursor(true), "not-allowed");
        assert_eq!(stepper_button_cursor(false), "pointer");
        assert_eq!(stepper_button_opacity(true), 0.4);
        assert_eq!(stepper_button_opacity(false), 1.0);
        assert!(!hover_colors(true, true, true));
        assert!(hover_colors(false, true, false));
        assert!(hover_colors(false, false, true));
        assert!(!hover_colors(false, false, false));
    }

    #[test]
    fn pressed_segments_mix_primary() {
        assert_eq!(active_primary_mix(true), Some(0.20));
        assert_eq!(active_primary_mix(false), None);
    }

    #[test]
    fn consecutive_toggles_share_the_divider() {
        assert_eq!(toggle_margin_block_start_px(false), 4.0);
        assert_eq!(toggle_border_block_start_px(false), 1.0);
        assert_eq!(toggle_margin_block_start_px(true), 0.0);
        assert_eq!(toggle_border_block_start_px(true), 0.0);
    }

    #[test]
    fn touch_layout_at_coarse_pointer_or_680px() {
        assert!(touch_layout(true, 1200.0));
        assert!(touch_layout(false, 680.0));
        assert!(!touch_layout(false, 681.0));
        assert_eq!(option_min_block_px(true), Some(40.0));
        assert_eq!(option_min_block_px(false), None);
        assert_eq!(stepper_flex_basis_percent(true), Some(100.0));
        assert_eq!(stepper_flex_basis_percent(false), None);
        assert_eq!(hidden_errors_button_margin_inline_end_px(12.0), -12.0);
    }
}

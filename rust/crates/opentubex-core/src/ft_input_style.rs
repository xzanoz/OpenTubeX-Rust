//! The stylesheet geometry of `FtInput.css`
//! (`src/renderer/components/FtInput/FtInput.css`), the text,
//! search, number, and password field with floating label.
//!
//! Caller boundary: Vue rendering, form state, and theme custom
//! properties (colors, shape corners, motion, form-control
//! height) stay with the caller. There is no JavaScript unit
//! test for this stylesheet, so the tests below follow its
//! rules. Preserved quirks: the focus indicator paints inward
//! so text does not move on focus, the outlined label leaves a
//! real notch in the border, and touch pointers hide the
//! number stepper because the keypad replaces it.

/// Label space reserved beside the value; 64px with an action
/// button. Container color mixes 4% primary text.
pub const LABEL_RESERVED_PX: f64 = 32.0;
pub const LABEL_RESERVED_ACTION_PX: f64 = 64.0;
pub const CONTAINER_MIX: f64 = 0.04;
/// Floating-label field minimum inline size cap.
pub const FLOATING_LABEL_MIN_INLINE_PX: f64 = 340.0;
/// Supporting text: margins 4px and the 20px bottom spacing,
/// padding 16px inline, 12px font, 16px line.
pub const SUPPORTING_MARGIN_TOP_PX: f64 = 4.0;
pub const INPUT_BOTTOM_SPACING_PX: f64 = 20.0;
pub const SUPPORTING_PADDING_INLINE_PX: f64 = 16.0;
pub const SUPPORTING_FONT_PX: f64 = 12.0;
pub const SUPPORTING_LINE_PX: f64 = 16.0;
/// Select label icon: 14px, 6px inline-end margin, glyph
/// shifted -1px; disabled opacity 0.38.
pub const SELECT_ICON_PX: f64 = 14.0;
pub const SELECT_ICON_MARGIN_PX: f64 = 6.0;
pub const SELECT_ICON_GLYPH_SHIFT_PX: f64 = -1.0;
pub const DISABLED_OPACITY: f64 = 0.38;

/// Input: padding 1rem, 1px bottom border, 16px font, 20px
/// line; hover mixes 8% primary text, filled focus paints a
/// 2px inset indicator under the 1px border.
pub const INPUT_PADDING_REM: f64 = 1.0;
pub const INPUT_BORDER_PX: f64 = 1.0;
pub const INPUT_FONT_PX: f64 = 16.0;
pub const INPUT_LINE_PX: f64 = 20.0;
pub const INPUT_HOVER_MIX: f64 = 0.08;
pub const INPUT_FOCUS_INSET_PX: f64 = 2.0;
/// Floating label: 16px inline margin, 16px font, 20px line,
/// scaling to 0.75 when focused or filled (outlined and
/// search labels keep scale 1).
pub const LABEL_MARGIN_INLINE_PX: f64 = 16.0;
pub const LABEL_FONT_PX: f64 = 16.0;
pub const LABEL_LINE_PX: f64 = 20.0;
pub const LABEL_FLOAT_SCALE: f64 = 0.75;

/// Indicators sit 8px past the field with a 6px gap; reserved
/// space is that 8px plus tooltip 32px, sync 22px, reset 22px
/// for whichever indicators show.
pub const INDICATOR_OFFSET_PX: f64 = 8.0;
pub const INDICATOR_GAP_PX: f64 = 6.0;
pub const INDICATOR_TOOLTIP_SPACE_PX: f64 = 32.0;
pub const INDICATOR_SYNC_SPACE_PX: f64 = 22.0;
pub const INDICATOR_RESET_SPACE_PX: f64 = 22.0;

/// Outlined field: 1px border, focus inset 2px; the outline
/// fieldset starts -7px by font scale with a 14px legend, at
/// most width minus 24px, 12px inline-start margin; its label
/// pads 4px inline at 12px/14px. Coarse or narrow: -9px, 18px
/// legend, 14px/18px label, 16px icon.
pub const OUTLINED_FOCUS_INSET_PX: f64 = 2.0;
pub const OUTLINE_TOP_BASE_PX: f64 = -7.0;
pub const OUTLINE_LEGEND_BASE_PX: f64 = 14.0;
pub const OUTLINE_LEGEND_VIEWPORT_INSET_PX: f64 = 24.0;
pub const OUTLINE_LEGEND_MARGIN_PX: f64 = 12.0;
pub const OUTLINED_LABEL_PADDING_INLINE_PX: f64 = 4.0;
pub const OUTLINED_LABEL_FONT_PX: f64 = 12.0;
pub const OUTLINED_LABEL_LINE_PX: f64 = 14.0;
pub const OUTLINE_TOP_COARSE_BASE_PX: f64 = -9.0;
pub const OUTLINE_LEGEND_COARSE_BASE_PX: f64 = 18.0;
pub const OUTLINED_LABEL_FONT_COARSE_PX: f64 = 14.0;
pub const OUTLINED_LABEL_LINE_COARSE_PX: f64 = 18.0;
pub const SELECT_ICON_COARSE_PX: f64 = 16.0;
/// Coarse-pointer or narrow breakpoint for the outlined label.
pub const COARSE_MAX_WIDTH_PX: f64 = 680.0;

/// Search field: 45px tall, label 4px from the top at 12px/14px,
/// icon 12px, block padding 12.5px each side by default.
pub const SEARCH_HEIGHT_PX: f64 = 45.0;
pub const SEARCH_LABEL_TOP_PX: f64 = 4.0;
pub const SEARCH_LABEL_FONT_PX: f64 = 12.0;
pub const SEARCH_LABEL_LINE_PX: f64 = 14.0;
pub const SEARCH_ICON_PX: f64 = 12.0;
pub const SEARCH_PADDING_BLOCK_PX: f64 = 12.5;
/// Leading icon: 14px at 16px margin; text pads 36px inline
/// start. Rounded focus inset is 2px, forced-colors outline
/// 3px offset -3px.
pub const LEADING_ICON_PX: f64 = 14.0;
pub const LEADING_ICON_MARGIN_PX: f64 = 16.0;
pub const LEADING_ICON_TEXT_PADDING_PX: f64 = 36.0;
pub const ROUNDED_FOCUS_INSET_PX: f64 = 2.0;
pub const FORCED_COLORS_OUTLINE_PX: f64 = 3.0;

/// Clear button: 32px round, 14px icon. Action button: margin
/// 3px inline, padding 10px, opacity 0.5 until enabled; text
/// pads 42px inline end when it shows.
pub const CLEAR_BUTTON_SIZE_PX: f64 = 32.0;
pub const CLEAR_BUTTON_FONT_PX: f64 = 14.0;
pub const ACTION_MARGIN_INLINE_PX: f64 = 3.0;
pub const ACTION_PADDING_PX: f64 = 10.0;
pub const ACTION_DISABLED_OPACITY: f64 = 0.5;
pub const ACTION_TEXT_PADDING_END_PX: f64 = 42.0;

/// Number step button: 32px, 40px with any coarse pointer,
/// 16px icon (20px coarse); the stepper is twice the step, or
/// zero with a coarse primary pointer. Text pads stepper plus
/// 8px, or plus 48px with an action; label reserves stepper
/// plus 24px, or plus 66px with an action. Stepper inset 4px,
/// 42px with an action.
pub const NUMBER_STEP_PX: f64 = 32.0;
pub const NUMBER_STEP_COARSE_PX: f64 = 40.0;
pub const NUMBER_STEP_FONT_PX: f64 = 16.0;
pub const NUMBER_STEP_FONT_COARSE_PX: f64 = 20.0;
pub const NUMBER_TEXT_PADDING_EXTRA_PX: f64 = 8.0;
pub const NUMBER_TEXT_PADDING_ACTION_EXTRA_PX: f64 = 48.0;
pub const NUMBER_LABEL_RESERVED_EXTRA_PX: f64 = 24.0;
pub const NUMBER_LABEL_RESERVED_ACTION_EXTRA_PX: f64 = 66.0;
pub const NUMBER_STEPPER_INSET_PX: f64 = 4.0;
pub const NUMBER_STEPPER_ACTION_INSET_PX: f64 = 42.0;

/// Password toggle: 40px, 48px coarse or narrow with a minimum
/// height of 56px or the phone touch target; padding 4px,
/// 20px icon (24px coarse). Label reserves toggle plus 24px,
/// or plus 66px with an action; text pads toggle plus 6px, or
/// plus 48px with an action.
pub const PASSWORD_TOGGLE_PX: f64 = 40.0;
pub const PASSWORD_TOGGLE_COARSE_PX: f64 = 48.0;
pub const PASSWORD_MIN_HEIGHT_PX: f64 = 56.0;
pub const PASSWORD_TOGGLE_PADDING_PX: f64 = 4.0;
pub const PASSWORD_TOGGLE_FONT_PX: f64 = 20.0;
pub const PASSWORD_TOGGLE_FONT_COARSE_PX: f64 = 24.0;
pub const PASSWORD_LABEL_RESERVED_EXTRA_PX: f64 = 24.0;
pub const PASSWORD_LABEL_RESERVED_ACTION_EXTRA_PX: f64 = 66.0;
pub const PASSWORD_TEXT_PADDING_EXTRA_PX: f64 = 6.0;
pub const PASSWORD_TEXT_PADDING_ACTION_EXTRA_PX: f64 = 48.0;

/// Suggestion list: padding 5px block, z-index 10; search rows
/// 2rem (48px coarse or narrow), list at most the smaller of
/// 50vb and 20rem, row padding 15px/10px inline, preview rows
/// 6px block. Option wrapper trades -8px margin for 8px
/// padding; result icon 16px at 0.6 opacity, accept button
/// 32px at 0.65, both 48px minimum coarse or narrow.
pub const LIST_PADDING_BLOCK_PX: f64 = 5.0;
pub const LIST_Z_INDEX: i32 = 10;
pub const SEARCH_ROW_REM: f64 = 2.0;
pub const SEARCH_ROW_COARSE_PX: f64 = 48.0;
pub const SEARCH_LIST_MAX_VB_SHARE: f64 = 0.50;
pub const SEARCH_LIST_MAX_REM: f64 = 20.0;
pub const LIST_ROW_PADDING_START_PX: f64 = 15.0;
pub const LIST_ROW_PADDING_END_PX: f64 = 10.0;
pub const PREVIEW_ROW_PADDING_BLOCK_PX: f64 = 6.0;
pub const OPTION_WRAPPER_SHIFT_PX: f64 = 8.0;
pub const RESULT_ICON_PX: f64 = 16.0;
pub const RESULT_ICON_OPACITY: f64 = 0.6;
pub const ACCEPT_BUTTON_PX: f64 = 32.0;
pub const ACCEPT_BUTTON_OPACITY: f64 = 0.65;
pub const LIST_TOUCH_MIN_PX: f64 = 48.0;

/// Multiline field: padding 16px block, minimum 8rem tall;
/// highlight overlay stacking above the textarea.
pub const MULTILINE_PADDING_BLOCK_PX: f64 = 16.0;
pub const MULTILINE_MIN_REM: f64 = 8.0;
pub const HIGHLIGHT_Z_INDEX: i32 = 1;

/// Reserved indicator space beside the field.
pub fn indicator_space_px(tooltip: bool, synced: bool, reset: bool) -> f64 {
    INDICATOR_OFFSET_PX
        + if tooltip {
            INDICATOR_TOOLTIP_SPACE_PX
        } else {
            0.0
        }
        + if synced { INDICATOR_SYNC_SPACE_PX } else { 0.0 }
        + if reset { INDICATOR_RESET_SPACE_PX } else { 0.0 }
}

/// Floating label scale: shrinks when focused or filled, except
/// outlined and search labels, which never scale.
pub fn label_scale(focused_or_filled: bool, outlined_or_search: bool) -> f64 {
    if focused_or_filled && !outlined_or_search {
        LABEL_FLOAT_SCALE
    } else {
        1.0
    }
}

/// Floating label maximum inline size before scaling: container
/// minus reserved space, divided by the label scale.
pub fn label_max_inline_px(container_px: f64, reserved_px: f64, scale: f64) -> f64 {
    (container_px - reserved_px) / scale
}

/// Number stepper inline size: twice the step, zero when the
/// primary pointer is coarse and the keypad replaces it.
pub fn number_stepper_px(step_px: f64, coarse_primary_pointer: bool) -> f64 {
    if coarse_primary_pointer {
        0.0
    } else {
        2.0 * step_px
    }
}

/// Number field label reserved space and text end padding.
pub fn number_label_reserved_px(stepper_px: f64, action_button: bool) -> f64 {
    stepper_px
        + if action_button {
            NUMBER_LABEL_RESERVED_ACTION_EXTRA_PX
        } else {
            NUMBER_LABEL_RESERVED_EXTRA_PX
        }
}

pub fn number_text_padding_end_px(stepper_px: f64, action_button: bool) -> f64 {
    stepper_px
        + if action_button {
            NUMBER_TEXT_PADDING_ACTION_EXTRA_PX
        } else {
            NUMBER_TEXT_PADDING_EXTRA_PX
        }
}

/// Password toggle size and label reserved space.
pub fn password_toggle_px(coarse_or_narrow: bool) -> f64 {
    if coarse_or_narrow {
        PASSWORD_TOGGLE_COARSE_PX
    } else {
        PASSWORD_TOGGLE_PX
    }
}

pub fn password_label_reserved_px(toggle_px: f64, action_button: bool) -> f64 {
    toggle_px
        + if action_button {
            PASSWORD_LABEL_RESERVED_ACTION_EXTRA_PX
        } else {
            PASSWORD_LABEL_RESERVED_EXTRA_PX
        }
}

/// Search suggestion list maximum block size.
pub fn search_list_max_block_px(viewport_block_px: f64, rem_px: f64) -> f64 {
    (viewport_block_px * SEARCH_LIST_MAX_VB_SHARE).min(SEARCH_LIST_MAX_REM * rem_px)
}

/// Outlined fieldset top inset and legend block size for a
/// font scale, coarse or narrow.
pub fn outline_geometry_px(font_scale: f64, coarse_or_narrow: bool) -> (f64, f64) {
    if coarse_or_narrow {
        (
            OUTLINE_TOP_COARSE_BASE_PX * font_scale,
            OUTLINE_LEGEND_COARSE_BASE_PX * font_scale,
        )
    } else {
        (
            OUTLINE_TOP_BASE_PX * font_scale,
            OUTLINE_LEGEND_BASE_PX * font_scale,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn indicator_space_sums_shown_indicators() {
        assert_eq!(indicator_space_px(false, false, false), 8.0);
        assert_eq!(indicator_space_px(true, false, false), 40.0);
        assert_eq!(indicator_space_px(true, true, true), 84.0);
        assert_eq!(indicator_space_px(false, true, false), 30.0);
    }

    #[test]
    fn label_scales_only_when_floating_filled() {
        assert_eq!(label_scale(true, false), 0.75);
        assert_eq!(label_scale(false, false), 1.0);
        assert_eq!(label_scale(true, true), 1.0);
        assert_eq!(
            label_max_inline_px(340.0, 32.0, 0.75),
            410.666_666_666_666_7
        );
        assert_eq!(label_max_inline_px(340.0, 64.0, 1.0), 276.0);
    }

    #[test]
    fn number_stepper_and_reserved_space() {
        assert_eq!(number_stepper_px(NUMBER_STEP_PX, false), 64.0);
        assert_eq!(number_stepper_px(NUMBER_STEP_COARSE_PX, true), 0.0);
        assert_eq!(number_label_reserved_px(64.0, false), 88.0);
        assert_eq!(number_label_reserved_px(64.0, true), 130.0);
        assert_eq!(number_text_padding_end_px(64.0, false), 72.0);
        assert_eq!(number_text_padding_end_px(64.0, true), 112.0);
    }

    #[test]
    fn password_search_and_outline_sizes() {
        assert_eq!(password_toggle_px(false), 40.0);
        assert_eq!(password_toggle_px(true), 48.0);
        assert_eq!(password_label_reserved_px(40.0, false), 64.0);
        assert_eq!(password_label_reserved_px(40.0, true), 106.0);
        assert_eq!(search_list_max_block_px(1000.0, 16.0), 320.0);
        assert_eq!(search_list_max_block_px(400.0, 16.0), 200.0);
        assert_eq!(outline_geometry_px(1.0, false), (-7.0, 14.0));
        assert_eq!(outline_geometry_px(1.5, true), (-13.5, 27.0));
    }
}

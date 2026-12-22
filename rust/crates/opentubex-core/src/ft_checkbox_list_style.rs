//! The stylesheet geometry of `FtCheckboxList.css`
//! (`src/renderer/components/FtCheckboxList/FtCheckboxList.css`),
//! the checkbox list rows: hidden input, drawn box and check
//! mark, and the state layer behind them.
//!
//! Caller boundary: Vue rendering, the checked, indeterminate,
//! and disabled state, and the theme custom properties
//! (`--secondary-text-color`, `--primary-color`,
//! `--text-with-main-color`, `--primary-text-color`,
//! `--ui-roundness`, `--shape-corner-extra-small`,
//! `--motion-fast-effects`, `--motion-fast-spatial`) stay with
//! the caller. There is no JavaScript unit test for this
//! stylesheet, so the tests below follow its rules. Preserved
//! quirks: the check mark's borders must not mirror in RTL, only
//! its offset flips sign; the state layer is centered by
//! position so its layout box stays inside the label; and the
//! coarse-pointer or narrow row grows to 48px while keeping the
//! same 24px line height.

/// Check mark offset as a share of its own width: -50% in LTR,
/// 50% in RTL.
pub const MARK_OFFSET_SHARE: f64 = -0.5;
pub const MARK_OFFSET_SHARE_RTL: f64 = 0.5;

/// Hidden input size and its negative margin, the usual
/// visually-hidden square.
pub const HIDDEN_INPUT_SIZE_PX: f64 = 1.0;
pub const HIDDEN_INPUT_MARGIN_PX: f64 = -1.0;

/// Label block padding, inline-start padding (leaving room for
/// the box), minimum block size, and line height.
pub const LABEL_PADDING_BLOCK_PX: f64 = 8.0;
pub const LABEL_PADDING_INLINE_START_PX: f64 = 32.0;
pub const LABEL_MIN_BLOCK_PX: f64 = 40.0;
pub const LABEL_LINE_HEIGHT_PX: f64 = 24.0;
/// Taller label under a coarse pointer or on a narrow screen.
pub const LABEL_PADDING_BLOCK_COARSE_PX: f64 = 12.0;
pub const LABEL_MIN_BLOCK_COARSE_PX: f64 = 48.0;
/// Viewport width at or below which the taller label applies
/// even without a coarse pointer.
pub const NARROW_MAX_WIDTH_PX: f64 = 680.0;

/// Drawn box size and border width; its radius is
/// `calc(2px * var(--ui-roundness))`.
pub const BOX_SIZE_PX: f64 = 18.0;
pub const BOX_BORDER_PX: f64 = 2.0;
pub const BOX_RADIUS_PER_ROUNDNESS_PX: f64 = 2.0;

/// Check mark size, border width, inline-start inset, and its
/// block translate share when checked.
pub const MARK_INLINE_PX: f64 = 9.0;
pub const MARK_BLOCK_PX: f64 = 4.0;
pub const MARK_BORDER_PX: f64 = 2.0;
pub const MARK_INSET_INLINE_START_PX: f64 = 9.0;
pub const MARK_TRANSLATE_BLOCK_SHARE: f64 = -0.65;
/// Indeterminate mark: a 10px bar with no block size, centered.
pub const INDETERMINATE_MARK_INLINE_PX: f64 = 10.0;
pub const INDETERMINATE_TRANSLATE_BLOCK_SHARE: f64 = -0.5;

/// State layer size and inline-start inset; its block start is
/// `calc(50% - 20px)` so it centers on the box.
pub const STATE_LAYER_SIZE_PX: f64 = 40.0;
pub const STATE_LAYER_INSET_INLINE_START_PX: f64 = 9.0;
pub const STATE_LAYER_CENTER_OFFSET_PX: f64 = 20.0;

/// Press scale of the box and mark together.
pub const PRESS_SCALE: f64 = 0.85;
/// State layer background mixes: pressed and hovered or
/// focus-visible, for unchecked and checked rows.
pub const STATE_LAYER_PRESS_TEXT_MIX: f64 = 0.12;
pub const STATE_LAYER_PRESS_PRIMARY_MIX: f64 = 0.20;
pub const STATE_LAYER_HOVER_TEXT_MIX: f64 = 0.08;
pub const STATE_LAYER_HOVER_PRIMARY_MIX: f64 = 0.12;

/// Focus outline width and its negative offset, inside the label.
pub const FOCUS_OUTLINE_PX: f64 = 2.0;
pub const FOCUS_OUTLINE_OFFSET_PX: f64 = -2.0;
/// Disabled label opacity, and the tooltip inline-start margin.
pub const DISABLED_OPACITY: f64 = 0.38;
pub const TOOLTIP_MARGIN_INLINE_START_PX: f64 = 6.0;

/// The check mark offset share for a writing direction.
pub fn mark_offset_share(rtl: bool) -> f64 {
    if rtl {
        MARK_OFFSET_SHARE_RTL
    } else {
        MARK_OFFSET_SHARE
    }
}

/// Whether the taller label applies: a coarse pointer, or a
/// viewport at or below 680px.
pub fn tall_label(any_pointer_coarse: bool, viewport_width_px: f64) -> bool {
    any_pointer_coarse || viewport_width_px <= NARROW_MAX_WIDTH_PX
}

/// A label's minimum block size and block padding; both grow
/// together so the content height stays 24px.
pub fn label_min_block_px(any_pointer_coarse: bool, viewport_width_px: f64) -> f64 {
    if tall_label(any_pointer_coarse, viewport_width_px) {
        LABEL_MIN_BLOCK_COARSE_PX
    } else {
        LABEL_MIN_BLOCK_PX
    }
}

pub fn label_padding_block_px(any_pointer_coarse: bool, viewport_width_px: f64) -> f64 {
    if tall_label(any_pointer_coarse, viewport_width_px) {
        LABEL_PADDING_BLOCK_COARSE_PX
    } else {
        LABEL_PADDING_BLOCK_PX
    }
}

/// The drawn box's corner radius at a UI roundness factor.
pub fn box_radius_px(ui_roundness: f64) -> f64 {
    BOX_RADIUS_PER_ROUNDNESS_PX * ui_roundness
}

/// Whether the drawn box takes the primary color for its border
/// and background: checked or indeterminate.
pub fn box_filled(checked: bool, indeterminate: bool) -> bool {
    checked || indeterminate
}

/// The check mark's scale from its transform: full when checked,
/// zero otherwise. An indeterminate mark has no transform at
/// all, which the caller draws as the bar instead.
pub fn mark_scale(checked: bool, indeterminate: bool) -> Option<f64> {
    if indeterminate {
        None
    } else if checked {
        Some(1.0)
    } else {
        Some(0.0)
    }
}

/// The mark's block translate share: -65% for the check, -50%
/// (centered) for the indeterminate bar.
pub fn mark_translate_block_share(indeterminate: bool) -> f64 {
    if indeterminate {
        INDETERMINATE_TRANSLATE_BLOCK_SHARE
    } else {
        MARK_TRANSLATE_BLOCK_SHARE
    }
}

/// The state layer's block-start inset in a label of a given
/// block size: half the label minus 20px.
pub fn state_layer_inset_block_start_px(label_block_px: f64) -> f64 {
    label_block_px / 2.0 - STATE_LAYER_CENTER_OFFSET_PX
}

/// The press scale of the box and mark: shrunk while pressed,
/// but a disabled checkbox never shrinks.
pub fn press_scale(disabled: bool, active: bool) -> f64 {
    if active && !disabled {
        PRESS_SCALE
    } else {
        1.0
    }
}

/// The state layer's background as a color token and mix share,
/// when it is tinted: pressed beats hovered or focus-visible,
/// checked or indeterminate rows tint with the primary color
/// and the rest with the primary text color, and disabled rows
/// stay transparent.
pub fn state_layer_background(
    disabled: bool,
    checked_or_indeterminate: bool,
    active: bool,
    hover_or_focus_visible: bool,
) -> Option<(&'static str, f64)> {
    if disabled {
        None
    } else if active {
        Some(if checked_or_indeterminate {
            ("--primary-color", STATE_LAYER_PRESS_PRIMARY_MIX)
        } else {
            ("--primary-text-color", STATE_LAYER_PRESS_TEXT_MIX)
        })
    } else if hover_or_focus_visible {
        Some(if checked_or_indeterminate {
            ("--primary-color", STATE_LAYER_HOVER_PRIMARY_MIX)
        } else {
            ("--primary-text-color", STATE_LAYER_HOVER_TEXT_MIX)
        })
    } else {
        None
    }
}

/// A label's opacity and cursor: dimmed and `not-allowed` while
/// its input is disabled.
pub fn label_opacity(disabled: bool) -> f64 {
    if disabled {
        DISABLED_OPACITY
    } else {
        1.0
    }
}

pub fn label_cursor(disabled: bool) -> &'static str {
    if disabled {
        "not-allowed"
    } else {
        "pointer"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mark_offset_flips_sign_in_rtl() {
        assert_eq!(mark_offset_share(false), -0.5);
        assert_eq!(mark_offset_share(true), 0.5);
    }

    #[test]
    fn tall_label_on_coarse_pointer_or_narrow_screen() {
        assert!(tall_label(true, 1200.0));
        assert!(tall_label(false, 680.0));
        assert!(!tall_label(false, 681.0));
        assert_eq!(label_min_block_px(true, 1200.0), 48.0);
        assert_eq!(label_padding_block_px(true, 1200.0), 12.0);
        assert_eq!(label_min_block_px(false, 1200.0), 40.0);
        assert_eq!(label_padding_block_px(false, 1200.0), 8.0);
        // Both sizes leave the same 24px content height.
        assert_eq!(
            label_min_block_px(true, 1200.0) - 2.0 * label_padding_block_px(true, 1200.0),
            24.0
        );
        assert_eq!(
            label_min_block_px(false, 1200.0) - 2.0 * label_padding_block_px(false, 1200.0),
            24.0
        );
    }

    #[test]
    fn box_radius_scales_with_roundness_and_fills_when_set() {
        assert_eq!(box_radius_px(1.0), 2.0);
        assert_eq!(box_radius_px(0.5), 1.0);
        assert!(box_filled(true, false));
        assert!(box_filled(false, true));
        assert!(!box_filled(false, false));
    }

    #[test]
    fn mark_scale_and_translate_follow_state() {
        assert_eq!(mark_scale(true, false), Some(1.0));
        assert_eq!(mark_scale(false, false), Some(0.0));
        assert_eq!(mark_scale(false, true), None);
        assert_eq!(mark_translate_block_share(false), -0.65);
        assert_eq!(mark_translate_block_share(true), -0.5);
    }

    #[test]
    fn state_layer_centers_by_position() {
        assert_eq!(state_layer_inset_block_start_px(40.0), 0.0);
        assert_eq!(state_layer_inset_block_start_px(48.0), 4.0);
    }

    #[test]
    fn press_shrinks_only_when_enabled() {
        assert_eq!(press_scale(false, true), 0.85);
        assert_eq!(press_scale(true, true), 1.0);
        assert_eq!(press_scale(false, false), 1.0);
    }

    #[test]
    fn state_layer_tint_precedence_and_disabled() {
        assert_eq!(
            state_layer_background(false, true, true, true),
            Some(("--primary-color", 0.20))
        );
        assert_eq!(
            state_layer_background(false, false, true, false),
            Some(("--primary-text-color", 0.12))
        );
        assert_eq!(
            state_layer_background(false, true, false, true),
            Some(("--primary-color", 0.12))
        );
        assert_eq!(
            state_layer_background(false, false, false, true),
            Some(("--primary-text-color", 0.08))
        );
        assert_eq!(state_layer_background(false, true, false, false), None);
        assert_eq!(state_layer_background(true, true, true, true), None);
    }

    #[test]
    fn disabled_label_dims_and_refuses() {
        assert_eq!(label_opacity(true), 0.38);
        assert_eq!(label_opacity(false), 1.0);
        assert_eq!(label_cursor(true), "not-allowed");
        assert_eq!(label_cursor(false), "pointer");
    }
}

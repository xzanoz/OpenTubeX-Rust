//! The stylesheet geometry of `FtButton.css`
//! (`src/renderer/components/FtButton/FtButton.css`), the shared
//! button: its sizes, corner morph, and state layers.
//!
//! Caller boundary: Vue rendering, the label and icon, click and
//! pressed state, and the theme colors (`--primary-color`,
//! `--accent-color`, `--destructive-color`, their hover, active,
//! tint, and opaque fallbacks, `--card-bg-color`,
//! `--primary-text-color`, `--secondary-text-color`,
//! `--shape-corner-medium`, `--shape-corner-small`,
//! `--ui-roundness`, and the motion tokens) stay with the caller.
//! There is no JavaScript unit test for this stylesheet, so the
//! tests below follow its rules. Preserved quirks: a square button
//! that is selected goes back to the pill radius, a tonal button
//! keeps the hover layer while pressed, and coarse pointers raise
//! small buttons to a 48px target.

/// Minimum inline size, outer margin, and border width.
pub const MIN_INLINE_PX: f64 = 64.0;
pub const MARGIN_PX: f64 = 5.0;
pub const BORDER_PX: f64 = 1.0;
/// Focus outline width and its negative offset.
pub const FOCUS_OUTLINE_PX: f64 = 2.0;
pub const FOCUS_OUTLINE_OFFSET_PX: f64 = -3.0;
/// Opacity of a disabled button.
pub const DISABLED_OPACITY: f64 = 0.38;
/// Tint share of a tonal container, a selected container, and a
/// selected container under the pointer or focus.
pub const TONAL_TINT_MIX: f64 = 0.16;
pub const SELECTED_TINT_MIX: f64 = 0.24;
pub const SELECTED_STATE_TINT_MIX: f64 = 0.20;
/// Foreground share mixed into the container on hover and press.
pub const HOVER_FOREGROUND_MIX: f64 = 0.08;
pub const ACTIVE_FOREGROUND_MIX: f64 = 0.12;
/// Ripple opacity while pressed and its resting scale.
pub const RIPPLE_ACTIVE_OPACITY: f64 = 0.3;
pub const RIPPLE_REST_SCALE: f64 = 10.0;
/// Coarse-pointer and narrow-viewport breakpoint and target.
pub const COARSE_MAX_WIDTH_PX: f64 = 680.0;
pub const COARSE_TARGET_PX: f64 = 48.0;

/// The button sizes; `Small` is the unclassed default.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonSize {
    ExtraSmall,
    Small,
    Medium,
    Large,
    ExtraLarge,
}

impl ButtonSize {
    /// `--button-height`, also the minimum block size.
    pub fn height_px(self) -> f64 {
        match self {
            Self::ExtraSmall => 32.0,
            Self::Small => 40.0,
            Self::Medium => 56.0,
            Self::Large => 96.0,
            Self::ExtraLarge => 136.0,
        }
    }

    pub fn padding_inline_px(self) -> f64 {
        match self {
            Self::ExtraSmall => 12.0,
            Self::Small => 16.0,
            Self::Medium => 24.0,
            Self::Large => 48.0,
            Self::ExtraLarge => 64.0,
        }
    }

    pub fn padding_block_px(self) -> f64 {
        match self {
            Self::ExtraSmall => 4.0,
            _ => 8.0,
        }
    }

    pub fn font_size_px(self) -> f64 {
        match self {
            Self::ExtraSmall | Self::Small => 14.0,
            Self::Medium => 16.0,
            Self::Large => 24.0,
            Self::ExtraLarge => 32.0,
        }
    }

    pub fn line_height_px(self) -> f64 {
        match self {
            Self::ExtraSmall | Self::Small | Self::Medium => 20.0,
            Self::Large => 32.0,
            Self::ExtraLarge => 40.0,
        }
    }

    /// Gap between the icon and the label.
    pub fn gap_px(self) -> f64 {
        match self {
            Self::Large => 12.0,
            Self::ExtraLarge => 16.0,
            _ => 8.0,
        }
    }
}

/// Whether the coarse rules apply: a coarse pointer at any width,
/// or a viewport at most 680px wide.
pub fn coarse_rules_apply(any_pointer_coarse: bool, viewport_width_px: f64) -> bool {
    any_pointer_coarse || viewport_width_px <= COARSE_MAX_WIDTH_PX
}

/// The height a size resolves to: extra-small and small buttons
/// grow to 48px under the coarse rules.
pub fn resolved_height_px(size: ButtonSize, coarse: bool) -> f64 {
    if coarse && matches!(size, ButtonSize::ExtraSmall | ButtonSize::Small) {
        COARSE_TARGET_PX
    } else {
        size.height_px()
    }
}

/// The minimum block size: the height, raised to the 48px target
/// under the coarse rules.
pub fn min_block_px(size: ButtonSize, coarse: bool) -> f64 {
    let height = resolved_height_px(size, coarse);
    if coarse {
        height.max(COARSE_TARGET_PX)
    } else {
        height
    }
}

/// The pill radius: half the height scaled by `--ui-roundness`.
pub fn pill_radius_px(height_px: f64, ui_roundness: f64) -> f64 {
    height_px / 2.0 * ui_roundness
}

/// The corner radius. Square unselected and round selected buttons
/// take the medium corner; pressing an enabled button morphs to
/// the small corner, which wins over both.
#[allow(clippy::too_many_arguments)]
pub fn radius_px(
    size: ButtonSize,
    ui_roundness: f64,
    square: bool,
    selected: bool,
    active: bool,
    disabled: bool,
    medium_corner_px: f64,
    small_corner_px: f64,
) -> f64 {
    if active && !disabled {
        small_corner_px
    } else if square != selected {
        medium_corner_px
    } else {
        pill_radius_px(size.height_px(), ui_roundness)
    }
}

/// The tint share of the container background, when it is a
/// `color-mix` of the tint into the card background: tonal buttons
/// and unpressed filled toggle buttons, and selected buttons,
/// softened while hovered, focused, or pressed. Other variants use
/// a plain or transparent container instead.
pub fn container_tint_mix(
    tonal: bool,
    filled_unpressed: bool,
    selected: bool,
    state_layer: bool,
) -> Option<f64> {
    if selected {
        Some(if state_layer {
            SELECTED_STATE_TINT_MIX
        } else {
            SELECTED_TINT_MIX
        })
    } else if tonal || filled_unpressed {
        Some(TONAL_TINT_MIX)
    } else {
        None
    }
}

/// The foreground share mixed into the container: 8% on hover or
/// focus, 12% while pressed, except tonal and unpressed filled
/// buttons keep 8% while pressed so their labels keep contrast,
/// and selected buttons soften their tint instead. Disabled
/// buttons and filled buttons in their own hover shade get none.
pub fn foreground_state_mix(
    hover_or_focus: bool,
    active: bool,
    disabled: bool,
    tonal_or_unpressed_filled: bool,
    selected: bool,
    filled_own_shade: bool,
) -> Option<f64> {
    if disabled || selected || filled_own_shade {
        None
    } else if active && !tonal_or_unpressed_filled {
        Some(ACTIVE_FOREGROUND_MIX)
    } else if hover_or_focus || active {
        Some(HOVER_FOREGROUND_MIX)
    } else {
        None
    }
}

/// A button's opacity and cursor.
pub fn opacity(disabled: bool) -> f64 {
    if disabled {
        DISABLED_OPACITY
    } else {
        1.0
    }
}

pub fn cursor(disabled: bool) -> &'static str {
    if disabled {
        "not-allowed"
    } else {
        "pointer"
    }
}

/// The ripple layer while pressed: it collapses to scale 0 at 30%
/// opacity with no transition; at rest it is scaled up and clear.
/// Reduced motion removes the layer entirely.
pub fn ripple_shown(reduced_motion: bool) -> bool {
    !reduced_motion
}

pub fn ripple_opacity(active: bool, disabled: bool) -> f64 {
    if active && !disabled {
        RIPPLE_ACTIVE_OPACITY
    } else {
        0.0
    }
}

pub fn ripple_scale(active: bool, disabled: bool) -> f64 {
    if active && !disabled {
        0.0
    } else {
        RIPPLE_REST_SCALE
    }
}

/// A button's content inline size: both inline paddings and both
/// borders come off its width.
pub fn content_inline_px(size: ButtonSize, inline_px: f64) -> f64 {
    inline_px - 2.0 * size.padding_inline_px() - 2.0 * BORDER_PX
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_carry_their_height_padding_and_type() {
        assert_eq!(ButtonSize::ExtraSmall.height_px(), 32.0);
        assert_eq!(ButtonSize::Small.height_px(), 40.0);
        assert_eq!(ButtonSize::Medium.height_px(), 56.0);
        assert_eq!(ButtonSize::Large.height_px(), 96.0);
        assert_eq!(ButtonSize::ExtraLarge.height_px(), 136.0);
        assert_eq!(ButtonSize::ExtraSmall.padding_block_px(), 4.0);
        assert_eq!(ButtonSize::Large.padding_inline_px(), 48.0);
        assert_eq!(ButtonSize::ExtraLarge.font_size_px(), 32.0);
        assert_eq!(ButtonSize::ExtraLarge.line_height_px(), 40.0);
        assert_eq!(ButtonSize::Large.gap_px(), 12.0);
        assert_eq!(ButtonSize::Small.gap_px(), 8.0);
    }

    #[test]
    fn coarse_pointers_raise_small_buttons_to_the_target() {
        assert!(coarse_rules_apply(true, 1400.0));
        assert!(coarse_rules_apply(false, 680.0));
        assert!(!coarse_rules_apply(false, 681.0));
        assert_eq!(resolved_height_px(ButtonSize::ExtraSmall, true), 48.0);
        assert_eq!(resolved_height_px(ButtonSize::Small, true), 48.0);
        assert_eq!(resolved_height_px(ButtonSize::Medium, true), 56.0);
        assert_eq!(min_block_px(ButtonSize::Small, false), 40.0);
        assert_eq!(min_block_px(ButtonSize::Medium, true), 56.0);
    }

    #[test]
    fn square_and_selected_swap_the_corner() {
        let radius = |square, selected, active, disabled| {
            radius_px(
                ButtonSize::Small,
                1.0,
                square,
                selected,
                active,
                disabled,
                12.0,
                8.0,
            )
        };
        assert_eq!(radius(false, false, false, false), 20.0);
        assert_eq!(radius(true, false, false, false), 12.0);
        assert_eq!(radius(false, true, false, false), 12.0);
        assert_eq!(radius(true, true, false, false), 20.0);
        assert_eq!(radius(true, true, true, false), 8.0);
        assert_eq!(radius(false, false, true, true), 20.0);
        assert_eq!(pill_radius_px(40.0, 0.5), 10.0);
    }

    #[test]
    fn tonal_and_selected_containers_mix_the_tint() {
        assert_eq!(container_tint_mix(true, false, false, false), Some(0.16));
        assert_eq!(container_tint_mix(false, true, false, true), Some(0.16));
        assert_eq!(container_tint_mix(false, false, true, false), Some(0.24));
        assert_eq!(container_tint_mix(true, false, true, true), Some(0.20));
        assert_eq!(container_tint_mix(false, false, false, true), None);
    }

    #[test]
    fn state_layers_follow_the_variant() {
        assert_eq!(
            foreground_state_mix(true, false, false, false, false, false),
            Some(0.08)
        );
        assert_eq!(
            foreground_state_mix(false, true, false, false, false, false),
            Some(0.12)
        );
        assert_eq!(
            foreground_state_mix(false, true, false, true, false, false),
            Some(0.08)
        );
        assert_eq!(
            foreground_state_mix(true, true, false, false, true, false),
            None
        );
        assert_eq!(
            foreground_state_mix(true, false, true, false, false, false),
            None
        );
        assert_eq!(
            foreground_state_mix(true, false, false, false, false, true),
            None
        );
        assert_eq!(
            foreground_state_mix(false, false, false, false, false, false),
            None
        );
    }

    #[test]
    fn disabled_and_ripple_states() {
        assert_eq!(opacity(true), 0.38);
        assert_eq!(opacity(false), 1.0);
        assert_eq!(cursor(true), "not-allowed");
        assert_eq!(cursor(false), "pointer");
        assert!(!ripple_shown(true));
        assert!(ripple_shown(false));
        assert_eq!(ripple_opacity(true, false), 0.3);
        assert_eq!(ripple_scale(true, false), 0.0);
        assert_eq!(ripple_opacity(true, true), 0.0);
        assert_eq!(ripple_scale(false, false), 10.0);
        assert_eq!(content_inline_px(ButtonSize::Small, 100.0), 66.0);
    }
}

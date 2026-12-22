//! The stylesheet geometry of `FtRadioButton.css`
//! (`src/renderer/components/FtRadioButton/FtRadioButton.css`),
//! the pure-CSS radio button with its ring and dot.
//!
//! Caller boundary: Vue rendering, the radio input state, and
//! the theme custom properties (`--secondary-text-color`,
//! `--accent-color`, `--accent-color-opacity2`, `--primary-color`,
//! `--shape-corner-extra-small`, `--motion-fast-effects`,
//! `--motion-fast-spatial`) stay with the caller. There is no
//! JavaScript unit test for this stylesheet, so the tests below
//! follow its rules. Preserved quirks: separate translates keep
//! the press scale centered on the ring, pressing shrinks ring
//! and dot together under a stronger state layer whose spread
//! grows so its outer size stays the same, the dot offset flips
//! sign under RTL, and forced colors paint the dot `Highlight`
//! so the selection stays visible.

/// The visually hidden input: 1px square, -1px margin, clipped
/// to a zero circle.
pub const HIDDEN_INPUT_PX: f64 = 1.0;
pub const HIDDEN_INPUT_MARGIN_PX: f64 = -1.0;
/// Label metrics: 8px block padding, 32px inline-start padding
/// clearing the ring, at least 40px tall, 24px line height.
pub const LABEL_PADDING_BLOCK_PX: f64 = 8.0;
pub const LABEL_PADDING_INLINE_START_PX: f64 = 32.0;
pub const LABEL_MIN_BLOCK_PX: f64 = 40.0;
pub const LABEL_LINE_HEIGHT_PX: f64 = 24.0;
/// On coarse pointers or at or below 680px, the label grows to
/// a 48px touch target with 12px block padding.
pub const TOUCH_LABEL_MIN_BLOCK_PX: f64 = 48.0;
pub const TOUCH_LABEL_PADDING_BLOCK_PX: f64 = 12.0;
pub const TOUCH_MAX_WIDTH_PX: f64 = 680.0;
/// The ring: 20px square at the inline start, 2px border,
/// centered on the block axis by a -50% translate.
pub const RING_PX: f64 = 20.0;
pub const RING_BORDER_PX: f64 = 2.0;
/// The dot: 10px square starting 10px in, translated by the
/// direction-dependent offset and -50% on the block axis.
pub const DOT_PX: f64 = 10.0;
pub const DOT_INLINE_START_PX: f64 = 10.0;
/// State layer spread on hover or focus, and the stronger,
/// wider one while pressed.
pub const HALO_SPREAD_PX: f64 = 8.0;
pub const PRESSED_HALO_SPREAD_PX: f64 = 11.0;
/// Share of the accent color in the pressed state layer.
pub const PRESSED_HALO_ACCENT_MIX: f64 = 0.20;
/// Press scale for ring and dot together.
pub const PRESSED_SCALE: f64 = 0.85;
/// Focus outline width and its inset offset.
pub const FOCUS_OUTLINE_PX: f64 = 2.0;
pub const FOCUS_OUTLINE_OFFSET_PX: f64 = -2.0;
/// Opacity of a disabled option's label.
pub const DISABLED_OPACITY: f64 = 0.38;

/// The dot's inline translate offset, in percent of the dot:
/// -50% in LTR, +50% in RTL, centering it on the ring either
/// way.
pub fn dot_offset_percent(rtl: bool) -> f64 {
    if rtl {
        50.0
    } else {
        -50.0
    }
}

/// The dot's center from the label's inline start: its start
/// plus the offset share of its size. It lands on the ring's
/// center (10px) in LTR; in RTL the mirrored layout does the
/// same from the other side.
pub fn dot_center_inline_px(rtl: bool) -> f64 {
    DOT_INLINE_START_PX + DOT_PX / 2.0 + DOT_PX * dot_offset_percent(rtl) / 100.0
}

/// Whether the label uses the touch metrics: coarse pointer, or
/// a viewport at or below 680px.
pub fn touch_metrics(coarse_pointer: bool, viewport_width_px: f64) -> bool {
    coarse_pointer || viewport_width_px <= TOUCH_MAX_WIDTH_PX
}

/// The label's minimum block size and block padding.
pub fn label_metrics(coarse_pointer: bool, viewport_width_px: f64) -> (f64, f64) {
    if touch_metrics(coarse_pointer, viewport_width_px) {
        (TOUCH_LABEL_MIN_BLOCK_PX, TOUCH_LABEL_PADDING_BLOCK_PX)
    } else {
        (LABEL_MIN_BLOCK_PX, LABEL_PADDING_BLOCK_PX)
    }
}

/// The label's block size for a content height: padding added,
/// never below the minimum for the pointer and width.
pub fn label_block_px(content_block_px: f64, coarse_pointer: bool, viewport_width_px: f64) -> f64 {
    let (min_block, padding_block) = label_metrics(coarse_pointer, viewport_width_px);
    (content_block_px + 2.0 * padding_block).max(min_block)
}

/// The dot's scale: full when checked, zero otherwise.
pub fn dot_scale(checked: bool) -> f64 {
    if checked {
        1.0
    } else {
        0.0
    }
}

/// The ring border color token: accent when checked, secondary
/// text otherwise.
pub fn ring_border_token(checked: bool) -> &'static str {
    if checked {
        "--accent-color"
    } else {
        "--secondary-text-color"
    }
}

/// The press scale of ring and dot: shrunk while pressed and
/// enabled, untouched when disabled.
pub fn press_scale(active: bool, disabled: bool) -> f64 {
    if active && !disabled {
        PRESSED_SCALE
    } else {
        1.0
    }
}

/// The state layer spread around the ring: wider while pressed
/// so its outer size stays the same, the plain halo on hover
/// (enabled only) or focus, none otherwise. The pressed spread
/// wins over the hover/focus one.
pub fn halo_spread_px(
    hover: bool,
    focus_visible: bool,
    active: bool,
    disabled: bool,
) -> Option<f64> {
    if active && !disabled {
        Some(PRESSED_HALO_SPREAD_PX)
    } else if (hover && !disabled) || focus_visible {
        Some(HALO_SPREAD_PX)
    } else {
        None
    }
}

/// A disabled label's opacity and cursor.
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

/// The dot's background: `Highlight` with forced-color
/// adjustment off under forced colors (the background color
/// would hide the selection), the accent color otherwise.
pub fn dot_background(forced_colors: bool) -> &'static str {
    if forced_colors {
        "Highlight"
    } else {
        "--accent-color"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dot_offset_flips_sign_under_rtl() {
        assert_eq!(dot_offset_percent(false), -50.0);
        assert_eq!(dot_offset_percent(true), 50.0);
        assert_eq!(dot_center_inline_px(false), 10.0);
    }

    #[test]
    fn touch_metrics_on_coarse_pointers_or_narrow_screens() {
        assert_eq!(label_metrics(false, 1024.0), (40.0, 8.0));
        assert_eq!(label_metrics(true, 1024.0), (48.0, 12.0));
        assert_eq!(label_metrics(false, 680.0), (48.0, 12.0));
        assert_eq!(label_metrics(false, 681.0), (40.0, 8.0));
        assert_eq!(label_block_px(24.0, false, 1024.0), 40.0);
        assert_eq!(label_block_px(24.0, true, 1024.0), 48.0);
        assert_eq!(label_block_px(40.0, false, 1024.0), 56.0);
    }

    #[test]
    fn checked_shows_the_dot_and_accents_the_ring() {
        assert_eq!(dot_scale(true), 1.0);
        assert_eq!(dot_scale(false), 0.0);
        assert_eq!(ring_border_token(true), "--accent-color");
        assert_eq!(ring_border_token(false), "--secondary-text-color");
    }

    #[test]
    fn pressing_shrinks_and_widens_the_halo_unless_disabled() {
        assert_eq!(press_scale(true, false), 0.85);
        assert_eq!(press_scale(true, true), 1.0);
        assert_eq!(press_scale(false, false), 1.0);
        assert_eq!(halo_spread_px(true, false, true, false), Some(11.0));
        assert_eq!(halo_spread_px(true, false, false, false), Some(8.0));
        assert_eq!(halo_spread_px(false, true, false, true), Some(8.0));
        assert_eq!(halo_spread_px(true, false, false, true), None);
        assert_eq!(halo_spread_px(false, false, false, false), None);
    }

    #[test]
    fn disabled_dims_and_forced_colors_keep_the_dot_visible() {
        assert_eq!(label_opacity(true), 0.38);
        assert_eq!(label_opacity(false), 1.0);
        assert_eq!(label_cursor(true), "not-allowed");
        assert_eq!(label_cursor(false), "pointer");
        assert_eq!(dot_background(true), "Highlight");
        assert_eq!(dot_background(false), "--accent-color");
    }
}

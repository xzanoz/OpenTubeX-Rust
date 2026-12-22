//! Stylesheet rules of
//! `src/renderer/components/FtPanelResizeHandle/FtPanelResizeHandle.css`,
//! the drag handle in the bottom end corner of a sidebar card.
//!
//! Caller boundary: the positioned card, drag handling and the
//! resizing state, and theme custom properties (including
//! `--phone-touch-target`) stay with the caller. No JavaScript
//! unit test covers this stylesheet, so the tests follow its
//! rules. Preserved quirks: the state layer and grip follow the
//! card's corner token so they keep its shape at every roundness,
//! the grip radius never drops below 2px, and the coarse-pointer
//! target grows while the grip keeps its corner place.

/// Stacking order above the card content.
pub const Z_INDEX: i32 = 3;
/// Fine-pointer handle size, square, small enough to clear the
/// card's last row controls.
pub const SIZE_PX: f64 = 24.0;
/// Fallback coarse-pointer size when `--phone-touch-target` is
/// unset.
pub const COARSE_SIZE_FALLBACK_PX: f64 = 48.0;
/// Grip inset from the corner and grip stroke width.
pub const GRIP_INSET_PX: f64 = 4.0;
pub const GRIP_WIDTH_PX: f64 = 3.5;
/// Glyph box size, square.
pub const GLYPH_PX: f64 = 13.0;
/// Floor of the glyph corner radius:
/// `max(2px, calc(var(--panel-resize-corner) - 4px))`.
pub const GLYPH_RADIUS_MIN_PX: f64 = 2.0;
/// State layer opacities by state.
pub const HOVER_STATE_OPACITY: f64 = 0.08;
pub const FOCUS_STATE_OPACITY: f64 = 0.1;
pub const RESIZING_STATE_OPACITY: f64 = 0.12;
/// Glyph scale while hovered or focused, and while resizing.
pub const ACTIVE_GLYPH_SCALE: f64 = 1.15;
pub const RESIZING_GLYPH_SCALE: f64 = 1.3;

/// Handle size: the phone touch target (48px fallback) for a
/// coarse pointer, 24px otherwise.
pub fn size_px(coarse_pointer: bool, phone_touch_target_px: Option<f64>) -> f64 {
    if coarse_pointer {
        phone_touch_target_px.unwrap_or(COARSE_SIZE_FALLBACK_PX)
    } else {
        SIZE_PX
    }
}

/// State layer opacity. Rule order gives resizing precedence over
/// focus-visible, which beats hover.
pub fn state_layer_opacity(hover: bool, focus_visible: bool, resizing: bool) -> f64 {
    if resizing {
        RESIZING_STATE_OPACITY
    } else if focus_visible {
        FOCUS_STATE_OPACITY
    } else if hover {
        HOVER_STATE_OPACITY
    } else {
        0.0
    }
}

/// Handle color token: primary in any active state, secondary
/// text color at rest.
pub fn color_token(hover: bool, focus_visible: bool, resizing: bool) -> &'static str {
    if hover || focus_visible || resizing {
        "--primary-color"
    } else {
        "--secondary-text-color"
    }
}

/// Glyph corner radius from the card corner radius: the corner
/// minus the grip inset, floored at 2px.
pub fn glyph_radius_px(corner_px: f64) -> f64 {
    GLYPH_RADIUS_MIN_PX.max(corner_px - GRIP_INSET_PX)
}

/// Round cap offsets at the stroke ends: half the grip width
/// across the stroke, the full width along it, both negative so
/// the caps center on the stroke ends.
pub fn cap_cross_offset_px() -> f64 {
    GRIP_WIDTH_PX / -2.0
}

pub fn cap_along_offset_px() -> f64 {
    GRIP_WIDTH_PX * -1.0
}

/// Glyph transform origin: the corner it grows from, mirrored in
/// RTL.
pub fn glyph_transform_origin(rtl: bool) -> &'static str {
    if rtl {
        "0 100%"
    } else {
        "100% 100%"
    }
}

/// Glyph scale: largest while resizing, grown on hover or focus,
/// natural size at rest.
pub fn glyph_scale(hover: bool, focus_visible: bool, resizing: bool) -> f64 {
    if resizing {
        RESIZING_GLYPH_SCALE
    } else if hover || focus_visible {
        ACTIVE_GLYPH_SCALE
    } else {
        1.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn coarse_pointer_gets_a_full_touch_target() {
        assert_eq!(size_px(false, None), 24.0);
        assert_eq!(size_px(true, None), 48.0);
        assert_eq!(size_px(true, Some(44.0)), 44.0);
        assert_eq!(size_px(false, Some(44.0)), 24.0);
    }

    #[test]
    fn state_layer_precedence_follows_rule_order() {
        assert_eq!(state_layer_opacity(false, false, false), 0.0);
        assert_eq!(state_layer_opacity(true, false, false), 0.08);
        assert_eq!(state_layer_opacity(true, true, false), 0.1);
        assert_eq!(state_layer_opacity(true, true, true), 0.12);
    }

    #[test]
    fn color_turns_primary_in_any_active_state() {
        assert_eq!(color_token(false, false, false), "--secondary-text-color");
        assert_eq!(color_token(true, false, false), "--primary-color");
        assert_eq!(color_token(false, true, false), "--primary-color");
        assert_eq!(color_token(false, false, true), "--primary-color");
    }

    #[test]
    fn glyph_radius_follows_the_corner_with_a_floor() {
        assert_eq!(glyph_radius_px(16.0), 12.0);
        assert_eq!(glyph_radius_px(6.0), 2.0);
        assert_eq!(glyph_radius_px(0.0), 2.0);
        assert_eq!(cap_cross_offset_px(), -1.75);
        assert_eq!(cap_along_offset_px(), -3.5);
    }

    #[test]
    fn glyph_grows_from_its_corner() {
        assert_eq!(glyph_transform_origin(false), "100% 100%");
        assert_eq!(glyph_transform_origin(true), "0 100%");
        assert_eq!(glyph_scale(false, false, false), 1.0);
        assert_eq!(glyph_scale(true, false, false), 1.15);
        assert_eq!(glyph_scale(false, true, false), 1.15);
        assert_eq!(glyph_scale(true, true, true), 1.3);
    }
}

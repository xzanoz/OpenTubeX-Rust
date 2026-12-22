//! The stylesheet geometry of `FtToggleSwitch.scss`
//! (`src/renderer/components/FtToggleSwitch/FtToggleSwitch.scss`),
//! the Material switch: track, thumb, label, badges.
//!
//! Caller boundary: Vue rendering, checked state, and the theme
//! custom properties stay with the caller. The switch size tokens
//! come from `themes.css` (desktop track 40x24, thumb inset 3,
//! touch height 36; phone track 52x32, inset 4, unchecked thumb
//! 24, touch height the phone target), so the functions below
//! take them as inputs. There is no JavaScript unit test for this
//! stylesheet, so the tests below follow its rules. Preserved
//! quirks: the container margins use `:where()` so layouts always
//! override them, and the focus ring keeps a fixed 4px shape at
//! every UI roundness.

/// Default block margin (the `--settings-control-margin`
/// fallback) and inline margin of the switch container.
pub const CONTAINER_MARGIN_BLOCK_PX: f64 = 20.0;
pub const CONTAINER_MARGIN_INLINE_PX: f64 = 16.0;
/// Viewport width at or below which the container spans the
/// width minus both inline margins (compact: full width).
pub const NARROW_MAX_WIDTH_PX: f64 = 680.0;
pub const NARROW_INSET_PX: f64 = 32.0;

/// The transparent input sits 6px from the inline start (end,
/// when trailing; 0 in a settings row).
pub const INPUT_INSET_PX: f64 = 6.0;
/// Label padding: block 6px, track side track width plus 18px,
/// other side 6px; badge gaps 4px row, 6px column.
pub const LABEL_PADDING_BLOCK_PX: f64 = 6.0;
pub const LABEL_TRACK_PADDING_EXTRA_PX: f64 = 18.0;
pub const LABEL_PADDING_OTHER_PX: f64 = 6.0;
pub const LABEL_GAP_ROW_PX: f64 = 4.0;
pub const LABEL_GAP_COLUMN_PX: f64 = 6.0;
pub const LABEL_FONT_WEIGHT: u32 = 500;
/// Gap between the label text and the track it is placed from:
/// 12px normally, 8px in a settings row.
pub const TRACK_GAP_PX: f64 = 12.0;
pub const TRACK_GAP_SETTINGS_ROW_PX: f64 = 8.0;

/// Track border width; unchecked track background mixes 8% of
/// the primary text color into the card background.
pub const TRACK_BORDER_PX: f64 = 2.0;
pub const TRACK_BG_MIX: f64 = 0.08;
/// Thumb icon size as a share of the thumb, and the 1px inset
/// outline ring.
pub const THUMB_ICON_SHARE: f64 = 0.8;
pub const THUMB_OUTLINE_PX: f64 = 1.0;
/// Hover/focus halo around the thumb, and the pressed thumb:
/// track height minus 4px, inset 2px from the track start.
pub const THUMB_HALO_PX: f64 = 6.0;
pub const PRESSED_THUMB_SHRINK_PX: f64 = 4.0;
pub const PRESSED_THUMB_INSET_PX: f64 = 2.0;

/// Coarse-pointer / narrow minimum touch block size.
pub const COARSE_MIN_TOUCH_PX: f64 = 48.0;
/// Leading icon size in `em`; label text pads icon plus 12px.
pub const LEADING_ICON_EM: f64 = 1.25;
pub const LEADING_ICON_GAP_PX: f64 = 12.0;
/// Description text: 0.875em, weight 400.
pub const DESCRIPTION_FONT_EM: f64 = 0.875;
pub const DESCRIPTION_FONT_WEIGHT: u32 = 400;
/// Tooltip icon margin after the label text; 0 in settings rows,
/// where icons sit 6px apart, 8px from the track.
pub const TOOLTIP_MARGIN_INLINE_START_PX: f64 = 5.0;
pub const SETTINGS_ROW_ICON_GAP_PX: f64 = 6.0;
/// Disabled opacities: text 0.4, track and thumb 0.38.
pub const DISABLED_TEXT_OPACITY: f64 = 0.4;
pub const DISABLED_SWITCH_OPACITY: f64 = 0.38;
/// Focus ring on the label: 4px radius, 2px outline, -3px offset,
/// 1px inset contrast shadow.
pub const FOCUS_RADIUS_PX: f64 = 4.0;
pub const FOCUS_OUTLINE_PX: f64 = 2.0;
pub const FOCUS_OUTLINE_OFFSET_PX: f64 = -3.0;
/// Experimental badge: 0.7em/600 uppercase, gap 4px, padding
/// 1px block, 6px inline, 1px border.
pub const BADGE_FONT_EM: f64 = 0.7;
pub const BADGE_FONT_WEIGHT: u32 = 600;
pub const BADGE_GAP_PX: f64 = 4.0;
pub const BADGE_PADDING_BLOCK_PX: f64 = 1.0;
pub const BADGE_PADDING_INLINE_PX: f64 = 6.0;

/// Container inline size at a viewport width: full width above
/// the narrow breakpoint (auto), container minus 32px at or
/// below it, full width when compact.
pub fn container_inline_px(container_px: f64, viewport_width_px: f64, compact: bool) -> f64 {
    if viewport_width_px > NARROW_MAX_WIDTH_PX || compact {
        container_px
    } else {
        container_px - NARROW_INSET_PX
    }
}

/// Label padding on the track side for a track width.
pub fn label_track_padding_px(track_width_px: f64) -> f64 {
    track_width_px + LABEL_TRACK_PADDING_EXTRA_PX
}

/// Track start relative to the label text start (leading layout):
/// the track ends 12px before the text.
pub fn track_start_px(track_width_px: f64) -> f64 {
    -track_width_px - TRACK_GAP_PX
}

/// Track corner radius: half the track height, scaled by UI
/// roundness but never below the plain half height.
pub fn track_radius_px(track_height_px: f64, ui_roundness: f64) -> f64 {
    track_height_px / 2.0 * ui_roundness.max(1.0)
}

/// Checked thumb size: track height minus twice the thumb inset
/// (also the unchecked size on desktop, per `themes.css`).
pub fn checked_thumb_size_px(track_height_px: f64, thumb_inset_px: f64) -> f64 {
    track_height_px - 2.0 * thumb_inset_px
}

/// Thumb inline start relative to the track start, for the
/// unchecked, checked, and indeterminate states.
pub fn thumb_offset_px(
    track_width_px: f64,
    track_height_px: f64,
    unchecked_thumb_px: f64,
    thumb_inset_px: f64,
    checked: bool,
    indeterminate: bool,
) -> f64 {
    if checked {
        track_width_px - track_height_px + thumb_inset_px
    } else if indeterminate {
        (track_width_px - unchecked_thumb_px) / 2.0
    } else {
        (track_height_px - unchecked_thumb_px) / 2.0
    }
}

/// Pressed thumb size and its offset from the track start;
/// checked presses stay at the track end.
pub fn pressed_thumb_px(track_height_px: f64) -> f64 {
    track_height_px - PRESSED_THUMB_SHRINK_PX
}

pub fn pressed_thumb_offset_px(track_width_px: f64, track_height_px: f64, checked: bool) -> f64 {
    if checked {
        track_width_px - track_height_px + PRESSED_THUMB_INSET_PX
    } else {
        PRESSED_THUMB_INSET_PX
    }
}

/// Touch block size of input and label: the touch height, at
/// least 48px with a coarse pointer or narrow viewport.
pub fn touch_block_px(touch_height_px: f64, coarse_or_narrow: bool) -> f64 {
    if coarse_or_narrow {
        COARSE_MIN_TOUCH_PX.max(touch_height_px)
    } else {
        touch_height_px
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn narrow_container_leaves_both_margins() {
        assert_eq!(container_inline_px(400.0, 1200.0, false), 400.0);
        assert_eq!(container_inline_px(400.0, 680.0, false), 368.0);
        assert_eq!(container_inline_px(400.0, 680.0, true), 400.0);
    }

    #[test]
    fn desktop_track_geometry() {
        // themes.css desktop: track 40x24, inset 3, thumb 18.
        assert_eq!(label_track_padding_px(40.0), 58.0);
        assert_eq!(track_start_px(40.0), -52.0);
        assert_eq!(checked_thumb_size_px(24.0, 3.0), 18.0);
        assert_eq!(thumb_offset_px(40.0, 24.0, 18.0, 3.0, false, false), 3.0);
        assert_eq!(thumb_offset_px(40.0, 24.0, 18.0, 3.0, true, false), 19.0);
        assert_eq!(thumb_offset_px(40.0, 24.0, 18.0, 3.0, false, true), 11.0);
    }

    #[test]
    fn phone_track_geometry() {
        // themes.css phone: track 52x32, inset 4, thumb 24.
        assert_eq!(checked_thumb_size_px(32.0, 4.0), 24.0);
        assert_eq!(thumb_offset_px(52.0, 32.0, 24.0, 4.0, false, false), 4.0);
        assert_eq!(thumb_offset_px(52.0, 32.0, 24.0, 4.0, true, false), 24.0);
        assert_eq!(thumb_offset_px(52.0, 32.0, 24.0, 4.0, false, true), 14.0);
    }

    #[test]
    fn radius_never_below_half_height() {
        assert_eq!(track_radius_px(24.0, 1.0), 12.0);
        assert_eq!(track_radius_px(24.0, 0.5), 12.0);
        assert_eq!(track_radius_px(24.0, 1.5), 18.0);
    }

    #[test]
    fn pressed_thumb_grows_toward_the_track() {
        assert_eq!(pressed_thumb_px(24.0), 20.0);
        assert_eq!(pressed_thumb_offset_px(40.0, 24.0, false), 2.0);
        assert_eq!(pressed_thumb_offset_px(40.0, 24.0, true), 18.0);
        assert_eq!(touch_block_px(36.0, false), 36.0);
        assert_eq!(touch_block_px(36.0, true), 48.0);
        assert_eq!(touch_block_px(52.0, true), 52.0);
    }
}

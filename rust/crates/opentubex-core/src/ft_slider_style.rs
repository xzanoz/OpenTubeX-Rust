//! The stylesheet geometry of `FtSlider.css`
//! (`src/renderer/components/FtSlider/FtSlider.css`), the material
//! range slider with its label row and split track.
//!
//! Caller boundary: rendering the input and label, the theme custom
//! properties, the `--slider-progress`/`--slider-fraction` values,
//! and the native thumb pseudo-elements stay with the caller. There
//! is no JavaScript unit test for this stylesheet, so the tests
//! below follow its rules. Preserved quirks: the base size sits in
//! `:where()` so placing layouts always override it, the value
//! reserves the width of its widest form through hidden pseudo
//! elements, and disabled dims the control and label but not the
//! rest of the row.

/// Default inline size, padding, and margins. The block margin is
/// `var(--settings-control-margin, 12px)`.
pub const INLINE_PX: f64 = 380.0;
pub const PADDING_PX: f64 = 5.0;
pub const MARGIN_BLOCK_DEFAULT_PX: f64 = 12.0;
pub const MARGIN_INLINE_PX: f64 = 8.0;
pub const FONT_SIZE_PX: f64 = 16.0;
pub const LINE_HEIGHT: f64 = 1.5;
/// Label row gaps (block, inline); icons sit beside the text.
pub const LABEL_GAP_BLOCK_PX: f64 = 4.0;
pub const LABEL_GAP_INLINE_PX: f64 = 6.0;
/// Track, handle, gap between handle and track ends, and the stop
/// dot at the inactive end.
pub const TRACK_HEIGHT_PX: f64 = 12.0;
pub const HANDLE_HEIGHT_PX: f64 = 28.0;
pub const HANDLE_WIDTH_PX: f64 = 4.0;
pub const HANDLE_GAP_PX: f64 = 4.0;
pub const STOP_SIZE_PX: f64 = 4.0;
/// Share of the primary text color mixed into the inactive track
/// when no `--slider-track-color` is set.
pub const INACTIVE_MIX: f64 = 0.16;
/// The native input's block size and the tooltip's inline margin.
pub const INPUT_BLOCK_PX: f64 = 36.0;
pub const TOOLTIP_MARGIN_INLINE_START_PX: f64 = 6.0;
/// Beside a visible title the value follows the track: row gap and
/// the label row's minimum inline size, in em.
pub const LABEL_HIDDEN_GAP_PX: f64 = 12.0;
pub const LABEL_HIDDEN_MIN_EM: f64 = 3.5;
/// Disabled opacity for the control and the label.
pub const DISABLED_OPACITY: f64 = 0.38;
/// Focus ring: 2px outline pulled inside by the same amount.
pub const FOCUS_OUTLINE_PX: f64 = 2.0;
pub const FOCUS_OUTLINE_OFFSET_PX: f64 = -2.0;
/// Coarse pointers and widths up to 680px get the larger metrics;
/// at that width the slider also takes the full inline size.
pub const TOUCH_MAX_WIDTH_PX: f64 = 680.0;
pub const TOUCH_TRACK_HEIGHT_PX: f64 = 16.0;
pub const TOUCH_HANDLE_HEIGHT_PX: f64 = 44.0;
pub const TOUCH_HANDLE_GAP_PX: f64 = 6.0;
pub const TOUCH_INPUT_BLOCK_PX: f64 = 48.0;

/// Whether the slider takes the full inline size (`100%`) instead
/// of the 380px default.
pub fn full_width(width_px: f64) -> bool {
    width_px <= TOUCH_MAX_WIDTH_PX
}

/// Whether the touch metrics apply: any coarse pointer, or width
/// at or below 680px.
pub fn touch_sized(any_coarse_pointer: bool, width_px: f64) -> bool {
    any_coarse_pointer || width_px <= TOUCH_MAX_WIDTH_PX
}

/// Track height, handle height, handle gap, and input block size
/// for the pointer and width.
pub fn metrics(any_coarse_pointer: bool, width_px: f64) -> (f64, f64, f64, f64) {
    if touch_sized(any_coarse_pointer, width_px) {
        (
            TOUCH_TRACK_HEIGHT_PX,
            TOUCH_HANDLE_HEIGHT_PX,
            TOUCH_HANDLE_GAP_PX,
            TOUCH_INPUT_BLOCK_PX,
        )
    } else {
        (
            TRACK_HEIGHT_PX,
            HANDLE_HEIGHT_PX,
            HANDLE_GAP_PX,
            INPUT_BLOCK_PX,
        )
    }
}

/// The handle center (`--slider-position`): the progress length
/// corrected so the native handle, inset by half its width at both
/// ends, stays inside the track.
pub fn position_px(progress_px: f64, fraction: f64) -> f64 {
    progress_px + HANDLE_WIDTH_PX * (0.5 - fraction)
}

/// The active track's inline size: up to the handle, minus half
/// the handle and the gap, never below zero.
pub fn active_track_px(position_px: f64, handle_gap_px: f64) -> f64 {
    (position_px - HANDLE_WIDTH_PX / 2.0 - handle_gap_px).max(0.0)
}

/// The inactive track's inline size: the mirror of the active one.
pub fn inactive_track_px(total_px: f64, position_px: f64, handle_gap_px: f64) -> f64 {
    (total_px - position_px - HANDLE_WIDTH_PX / 2.0 - handle_gap_px).max(0.0)
}

/// Inner track corners beside the handle match its rounding:
/// half the handle width scaled by the UI roundness.
pub fn handle_radius_px(roundness: f64) -> f64 {
    HANDLE_WIDTH_PX / 2.0 * roundness
}

/// Outer track end corners: half the track height, scaled.
pub fn track_end_radius_px(track_height_px: f64, roundness: f64) -> f64 {
    track_height_px / 2.0 * roundness
}

/// The stop dot's inset from the inactive end, centered in the
/// track height.
pub fn stop_inset_end_px(track_height_px: f64) -> f64 {
    (track_height_px - STOP_SIZE_PX) / 2.0
}

/// The WebKit thumb's block start margin, centering it on the
/// track; negative because the handle is taller.
pub fn thumb_margin_block_start_px(track_height_px: f64, handle_height_px: f64) -> f64 {
    (track_height_px - handle_height_px) / 2.0
}

/// Opacity of the control and label: dimmed only while disabled.
pub fn opacity(disabled: bool) -> f64 {
    if disabled {
        DISABLED_OPACITY
    } else {
        1.0
    }
}

/// The input cursor token.
pub fn cursor_token(disabled: bool) -> &'static str {
    if disabled {
        "not-allowed"
    } else {
        "pointer"
    }
}

/// The handle color token: pressed wins over hovered or focused,
/// and a disabled handle keeps the resting color. Hover and
/// pressed colors are drawn opaque so translucent theme state
/// colors keep the handle visible.
pub fn handle_color_token(disabled: bool, hover_or_focus: bool, active: bool) -> &'static str {
    if disabled {
        "--primary-color"
    } else if active {
        "--primary-color-active-opaque"
    } else if hover_or_focus {
        "--primary-color-hover-opaque"
    } else {
        "--primary-color"
    }
}

/// Whether the gamepad-active highlight (accent wash plus inset
/// ring) shows on the whole slider.
pub fn gamepad_highlight(gamepad_active: bool) -> bool {
    gamepad_active
}

/// Whether the thumb color transition runs: the global reduced
/// motion rule does not reach the thumb pseudo-elements, so this
/// stylesheet turns it off itself.
pub fn thumb_transition(reduced_motion: bool) -> bool {
    !reduced_motion
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn width_and_touch_breakpoints() {
        assert!(full_width(680.0));
        assert!(!full_width(681.0));
        assert!(touch_sized(true, 1200.0));
        assert!(!touch_sized(false, 681.0));
        assert_eq!(metrics(false, 1200.0), (12.0, 28.0, 4.0, 36.0));
        assert_eq!(metrics(true, 1200.0), (16.0, 44.0, 6.0, 48.0));
        assert_eq!(metrics(false, 680.0), (16.0, 44.0, 6.0, 48.0));
    }

    #[test]
    fn handle_position_and_track_split() {
        assert_eq!(position_px(0.0, 0.0), 2.0);
        assert_eq!(position_px(100.0, 0.5), 100.0);
        assert_eq!(position_px(200.0, 1.0), 198.0);
        assert_eq!(active_track_px(100.0, 4.0), 94.0);
        assert_eq!(active_track_px(2.0, 4.0), 0.0);
        assert_eq!(inactive_track_px(200.0, 100.0, 4.0), 94.0);
        assert_eq!(inactive_track_px(200.0, 198.0, 4.0), 0.0);
    }

    #[test]
    fn radii_stop_and_thumb_centering() {
        assert_eq!(handle_radius_px(1.0), 2.0);
        assert_eq!(handle_radius_px(0.5), 1.0);
        assert_eq!(track_end_radius_px(12.0, 1.0), 6.0);
        assert_eq!(stop_inset_end_px(12.0), 4.0);
        assert_eq!(stop_inset_end_px(16.0), 6.0);
        assert_eq!(thumb_margin_block_start_px(12.0, 28.0), -8.0);
        assert_eq!(thumb_margin_block_start_px(16.0, 44.0), -14.0);
    }

    #[test]
    fn disabled_and_handle_states() {
        assert_eq!(opacity(true), 0.38);
        assert_eq!(opacity(false), 1.0);
        assert_eq!(cursor_token(true), "not-allowed");
        assert_eq!(cursor_token(false), "pointer");
        assert_eq!(
            handle_color_token(false, true, true),
            "--primary-color-active-opaque"
        );
        assert_eq!(
            handle_color_token(false, true, false),
            "--primary-color-hover-opaque"
        );
        assert_eq!(handle_color_token(true, true, true), "--primary-color");
        assert!(gamepad_highlight(true));
        assert!(!thumb_transition(true));
        assert!(thumb_transition(false));
    }
}

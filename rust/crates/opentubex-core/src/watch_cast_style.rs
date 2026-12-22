//! The stylesheet geometry of `WatchCast.css`
//! (`src/renderer/components/WatchCast/WatchCast.css`), the cast
//! menu: device list, remote controls, captions, and stop.
//!
//! Caller boundary: Vue rendering, device discovery and the cast
//! session, slider values, and the theme custom properties stay
//! with the caller. There is no JavaScript unit test for this
//! stylesheet, so the tests below follow its rules. Preserved
//! quirks: a status row such as "Searching…" is a disabled button
//! only to stay in the list, so it keeps the default cursor and
//! full opacity; busy controls stay focusable via `aria-disabled`
//! so the menu does not close when focus leaves it, and they dim
//! exactly like truly disabled ones.

/// Menu inline size cap: `min(300px, calc(100vi - 16px))`.
pub const MENU_MAX_INLINE_PX: f64 = 300.0;
pub const MENU_VIEWPORT_MARGIN_PX: f64 = 16.0;
/// Header: gap, minimum block size, padding (block, inline start,
/// inline end).
pub const HEADER_GAP_PX: f64 = 10.0;
pub const HEADER_MIN_BLOCK_PX: f64 = 40.0;
pub const HEADER_PADDING_BLOCK_PX: f64 = 4.0;
pub const HEADER_PADDING_INLINE_START_PX: f64 = 12.0;
pub const HEADER_PADDING_INLINE_END_PX: f64 = 4.0;
/// Caption and times text size.
pub const CAPTION_FONT_PX: f64 = 12.0;
/// Square icon wells and round icon buttons.
pub const ICON_SIZE_PX: f64 = 36.0;
/// Share of the primary color mixed into the header icon well and
/// a pressed caption chip.
pub const PRIMARY_MIX: f64 = 0.18;
/// Device rows: gap, padding (block, inline).
pub const DEVICE_GAP_PX: f64 = 12.0;
pub const DEVICE_PADDING_BLOCK_PX: f64 = 6.0;
pub const DEVICE_PADDING_INLINE_PX: f64 = 12.0;
/// Opacity of a disabled device row and of busy controls.
pub const DISABLED_OPACITY: f64 = 0.5;
/// Remote panel: gap and padding (block start, block end, inline).
pub const REMOTE_GAP_PX: f64 = 8.0;
pub const REMOTE_PADDING_BLOCK_START_PX: f64 = 4.0;
pub const REMOTE_PADDING_BLOCK_END_PX: f64 = 8.0;
pub const REMOTE_PADDING_INLINE_PX: f64 = 12.0;
/// The times row pulls up over the slider gap.
pub const TIMES_MARGIN_BLOCK_START_PX: f64 = -4.0;
/// Transport row gap and the larger round play button.
pub const TRANSPORT_GAP_PX: f64 = 16.0;
pub const PLAY_SIZE_PX: f64 = 48.0;
pub const PLAY_FONT_PX: f64 = 20.0;
/// Volume row and caption chip gaps.
pub const VOLUME_GAP_PX: f64 = 8.0;
pub const CAPTIONS_GAP_PX: f64 = 6.0;
/// Caption chips and the stop button: minimum block sizes, chip
/// padding and border, font size.
pub const CHIP_MIN_BLOCK_PX: f64 = 32.0;
pub const STOP_MIN_BLOCK_PX: f64 = 36.0;
pub const CHIP_PADDING_BLOCK_PX: f64 = 4.0;
pub const CHIP_PADDING_INLINE_PX: f64 = 12.0;
pub const CHIP_BORDER_PX: f64 = 1.0;
pub const CHIP_FONT_PX: f64 = 13.0;
/// Touch minimum on coarse pointers or widths up to 680px:
/// `var(--phone-touch-target, 48px)`.
pub const TOUCH_FALLBACK_PX: f64 = 48.0;
pub const TOUCH_MAX_WIDTH_PX: f64 = 680.0;

/// The menu's inline size in a viewport: 300px, or the viewport
/// minus 16px when narrower.
pub fn menu_inline_px(viewport_inline_px: f64) -> f64 {
    MENU_MAX_INLINE_PX.min(viewport_inline_px - MENU_VIEWPORT_MARGIN_PX)
}

/// A device row's cursor: status rows keep the default cursor
/// even though disabled; other disabled rows are not-allowed.
pub fn device_cursor(disabled: bool, status_row: bool) -> &'static str {
    if status_row {
        "default"
    } else if disabled {
        "not-allowed"
    } else {
        "pointer"
    }
}

/// A device row's opacity: dimmed while disabled, except status
/// rows, which stay full.
pub fn device_opacity(disabled: bool, status_row: bool) -> f64 {
    if disabled && !status_row {
        DISABLED_OPACITY
    } else {
        1.0
    }
}

/// Whether a round button or chip shows its hover background:
/// hovered or focus-visible, and neither disabled nor
/// aria-disabled.
pub fn hover_background(disabled: bool, aria_disabled: bool, hover_or_focus: bool) -> bool {
    hover_or_focus && !disabled && !aria_disabled
}

/// A busy control's opacity and cursor: disabled and
/// aria-disabled dim and refuse alike, so the menu can stay open
/// on a focusable busy control.
pub fn busy_opacity(disabled: bool, aria_disabled: bool) -> f64 {
    if disabled || aria_disabled {
        DISABLED_OPACITY
    } else {
        1.0
    }
}

pub fn busy_cursor(disabled: bool, aria_disabled: bool) -> &'static str {
    if disabled || aria_disabled {
        "not-allowed"
    } else {
        "pointer"
    }
}

/// A caption chip's border color token: transparent while pressed
/// (the primary tint shows instead), the border color otherwise.
pub fn caption_border_token(pressed: bool) -> &'static str {
    if pressed {
        "transparent"
    } else {
        "--border-color"
    }
}

/// The play button's background token: primary text color at
/// rest, secondary while hovered or focused and not busy.
pub fn play_background_token(
    disabled: bool,
    aria_disabled: bool,
    hover_or_focus: bool,
) -> &'static str {
    if hover_background(disabled, aria_disabled, hover_or_focus) {
        "--secondary-text-color"
    } else {
        "--primary-text-color"
    }
}

/// The touch minimum block size for rows, chips, the slider, and
/// round buttons (which also get it inline): the phone touch
/// target token when set, else 48px; only on coarse pointers or
/// widths up to 680px, otherwise no minimum beyond the base size.
pub fn touch_min_px(
    coarse_pointer: bool,
    width_px: f64,
    phone_touch_target_px: Option<f64>,
) -> Option<f64> {
    if coarse_pointer || width_px <= TOUCH_MAX_WIDTH_PX {
        Some(phone_touch_target_px.unwrap_or(TOUCH_FALLBACK_PX))
    } else {
        None
    }
}

/// A round button's effective size: its base size raised to the
/// touch minimum when one applies (border-box).
pub fn round_button_size_px(base_px: f64, touch_min: Option<f64>) -> f64 {
    base_px.max(touch_min.unwrap_or(0.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menu_caps_at_300_or_viewport_minus_margin() {
        assert_eq!(menu_inline_px(800.0), 300.0);
        assert_eq!(menu_inline_px(316.0), 300.0);
        assert_eq!(menu_inline_px(280.0), 264.0);
    }

    #[test]
    fn status_rows_stay_full_and_default() {
        assert_eq!(device_cursor(true, true), "default");
        assert_eq!(device_cursor(true, false), "not-allowed");
        assert_eq!(device_cursor(false, false), "pointer");
        assert_eq!(device_opacity(true, true), 1.0);
        assert_eq!(device_opacity(true, false), 0.5);
        assert_eq!(device_opacity(false, false), 1.0);
    }

    #[test]
    fn busy_controls_dim_like_disabled() {
        assert_eq!(busy_opacity(false, true), 0.5);
        assert_eq!(busy_opacity(true, false), 0.5);
        assert_eq!(busy_opacity(false, false), 1.0);
        assert_eq!(busy_cursor(false, true), "not-allowed");
        assert_eq!(busy_cursor(false, false), "pointer");
        assert!(hover_background(false, false, true));
        assert!(!hover_background(false, true, true));
        assert!(!hover_background(true, false, true));
        assert!(!hover_background(false, false, false));
    }

    #[test]
    fn pressed_caption_and_play_states() {
        assert_eq!(caption_border_token(true), "transparent");
        assert_eq!(caption_border_token(false), "--border-color");
        assert_eq!(
            play_background_token(false, false, true),
            "--secondary-text-color"
        );
        assert_eq!(
            play_background_token(false, true, true),
            "--primary-text-color"
        );
        assert_eq!(
            play_background_token(false, false, false),
            "--primary-text-color"
        );
    }

    #[test]
    fn touch_minimum_uses_token_or_fallback() {
        assert_eq!(touch_min_px(true, 1200.0, None), Some(48.0));
        assert_eq!(touch_min_px(false, 680.0, Some(44.0)), Some(44.0));
        assert_eq!(touch_min_px(false, 681.0, None), None);
        assert_eq!(round_button_size_px(ICON_SIZE_PX, Some(48.0)), 48.0);
        assert_eq!(round_button_size_px(PLAY_SIZE_PX, Some(48.0)), 48.0);
        assert_eq!(round_button_size_px(ICON_SIZE_PX, None), 36.0);
    }
}

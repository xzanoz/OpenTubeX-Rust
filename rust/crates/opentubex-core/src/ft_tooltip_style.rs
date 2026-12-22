//! Geometry and motion of `FtTooltip.css`
//! (`src/renderer/components/FtTooltip/FtTooltip.css`), the rich
//! tooltip surface and its trigger button.
//!
//! Caller boundary: positioning the fixed tooltip, open state,
//! text content, and the theme values behind `--card-bg-color`,
//! `--primary-text-color`, `--md-sys-color-surface-container`,
//! `--md-sys-color-on-surface-variant`, `--shape-corner-medium`,
//! `--app-font-family`, `--motion-fast-effects`, and
//! `--motion-fast-spatial` stay with the caller. There is no
//! JavaScript unit test for this stylesheet, so the tests below
//! follow its rules. Preserved quirks: the closed tooltip scales
//! to 0.8 from its placement origin (and `@starting-style` repeats
//! that so opening animates), the Hot Pink theme uses the plain
//! card background because any lighter tint drops its white text
//! below 4.5:1, and left/right origins mirror under `:dir(rtl)`.

/// Trigger button minimum size; its line height is 0 so the line
/// box shrinks to the icon it centers.
pub const BUTTON_MIN_SIZE_PX: f64 = 24.0;
pub const BUTTON_LINE_HEIGHT: f64 = 0.0;
/// Tooltip text metrics.
pub const TEXT_FONT_SIZE_PX: f64 = 14.0;
pub const TEXT_LINE_HEIGHT_PX: f64 = 20.0;
pub const TEXT_LETTER_SPACING_PX: f64 = 0.25;
pub const TEXT_PADDING_BLOCK_PX: f64 = 12.0;
pub const TEXT_PADDING_INLINE_PX: f64 = 16.0;
/// Tooltip maximum inline size cap before the viewport cap:
/// `min(320px, calc(100vi - 16px))`.
pub const TEXT_MAX_INLINE_PX: f64 = 320.0;
pub const TEXT_VIEWPORT_MARGIN_PX: f64 = 16.0;
/// Inline size with newlines allowed, as a viewport share.
pub const ALLOW_NEWLINES_VIEWPORT_FRACTION: f64 = 0.55;
/// Above prompts, including the prompt layer in full-window
/// playback.
pub const TEXT_Z_INDEX: i32 = 1002;
/// Closed and open opacity and scale.
pub const CLOSED_OPACITY: f64 = 0.0;
pub const OPEN_OPACITY: f64 = 1.0;
pub const CLOSED_SCALE: f64 = 0.8;
pub const OPEN_SCALE: f64 = 1.0;
/// Card share in the fallback surface color mix:
/// `color-mix(in srgb, var(--card-bg-color) 94%, ...)`.
pub const SURFACE_CARD_MIX: f64 = 0.94;
/// Dialog variant text: margins, line height, and max width.
pub const DIALOG_MARGIN_BLOCK_START_PX: f64 = 8.0;
pub const DIALOG_MARGIN_BLOCK_END_PX: f64 = 16.0;
pub const DIALOG_MARGIN_INLINE_PX: f64 = 8.0;
pub const DIALOG_LINE_HEIGHT: f64 = 1.4;
pub const DIALOG_MAX_INLINE_EM: f64 = 30.0;

/// Tooltip placement class; `Default` is no placement class.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TooltipPlacement {
    Default,
    Top,
    Left,
    Right,
    BottomLeft,
    TopLeft,
}

/// `transform-origin` as (inline, block) keywords for a placement,
/// mirroring the inline keyword under `:dir(rtl)` where the
/// stylesheet defines it.
pub fn transform_origin(placement: TooltipPlacement, rtl: bool) -> (&'static str, &'static str) {
    use TooltipPlacement::*;
    match (placement, rtl) {
        (Default, _) => ("center", "top"),
        (Top, _) => ("center", "bottom"),
        (Left, false) | (Right, true) => ("right", "center"),
        (Right, false) | (Left, true) => ("left", "center"),
        (BottomLeft, false) => ("right", "top"),
        (BottomLeft, true) => ("left", "top"),
        (TopLeft, false) => ("right", "bottom"),
        (TopLeft, true) => ("left", "bottom"),
    }
}

/// Maximum inline size at a viewport inline size. Below a 16px
/// viewport the `calc(100vi - 16px)` term goes negative, as
/// written in the source.
pub fn text_max_inline_px(viewport_inline_px: f64) -> f64 {
    TEXT_MAX_INLINE_PX.min(viewport_inline_px - TEXT_VIEWPORT_MARGIN_PX)
}

/// Effective inline size with newlines allowed: `55vi`, still
/// capped by the maximum inline size.
pub fn allow_newlines_inline_px(viewport_inline_px: f64) -> f64 {
    (ALLOW_NEWLINES_VIEWPORT_FRACTION * viewport_inline_px)
        .min(text_max_inline_px(viewport_inline_px))
}

/// Opacity for the open state; `@starting-style` starts an
/// opening tooltip at the closed value.
pub fn opacity(open: bool) -> f64 {
    if open {
        OPEN_OPACITY
    } else {
        CLOSED_OPACITY
    }
}

/// Scale for the open state; open is `transform: none`.
pub fn scale(open: bool) -> f64 {
    if open {
        OPEN_SCALE
    } else {
        CLOSED_SCALE
    }
}

/// Background declaration: the plain card color on Hot Pink, the
/// tonal surface container (with its color-mix fallback) else.
pub fn background_value(hot_pink: bool) -> &'static str {
    if hot_pink {
        "var(--card-bg-color)"
    } else {
        "var(--md-sys-color-surface-container, color-mix(in srgb, \
         var(--card-bg-color) 94%, var(--primary-text-color)))"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use TooltipPlacement::*;

    #[test]
    fn origins_follow_placement_and_direction() {
        assert_eq!(transform_origin(Default, false), ("center", "top"));
        assert_eq!(transform_origin(Default, true), ("center", "top"));
        assert_eq!(transform_origin(Top, false), ("center", "bottom"));
        assert_eq!(transform_origin(Left, false), ("right", "center"));
        assert_eq!(transform_origin(Left, true), ("left", "center"));
        assert_eq!(transform_origin(Right, false), ("left", "center"));
        assert_eq!(transform_origin(Right, true), ("right", "center"));
        assert_eq!(transform_origin(BottomLeft, false), ("right", "top"));
        assert_eq!(transform_origin(BottomLeft, true), ("left", "top"));
        assert_eq!(transform_origin(TopLeft, false), ("right", "bottom"));
        assert_eq!(transform_origin(TopLeft, true), ("left", "bottom"));
    }

    #[test]
    fn max_inline_caps_at_320_or_viewport_minus_margin() {
        assert_eq!(text_max_inline_px(1000.0), 320.0);
        assert_eq!(text_max_inline_px(336.0), 320.0);
        assert_eq!(text_max_inline_px(300.0), 284.0);
        assert_eq!(text_max_inline_px(10.0), -6.0);
    }

    #[test]
    fn newline_width_is_55vi_capped_by_max() {
        assert!((allow_newlines_inline_px(400.0) - 220.0).abs() < 1e-9);
        assert_eq!(allow_newlines_inline_px(1000.0), 320.0);
    }

    #[test]
    fn open_state_animates_opacity_and_scale() {
        assert_eq!(opacity(false), 0.0);
        assert_eq!(opacity(true), 1.0);
        assert_eq!(scale(false), 0.8);
        assert_eq!(scale(true), 1.0);
        assert_eq!(TEXT_Z_INDEX, 1002);
    }

    #[test]
    fn hot_pink_uses_plain_card_background() {
        assert_eq!(background_value(true), "var(--card-bg-color)");
        assert!(background_value(false).contains("94%"));
        assert_eq!(SURFACE_CARD_MIX, 0.94);
    }
}

//! The stylesheet geometry of `FtAdvancedSettings.css`
//! (`src/renderer/components/FtAdvancedSettings/FtAdvancedSettings.css`),
//! options for technical users folded below the everyday ones.
//!
//! Caller boundary: Vue rendering, the details open state, and
//! theme tokens stay with the caller. No JavaScript unit test
//! covers this stylesheet, so the tests follow its rules.

/// `.advancedSettings` block-start margin in px.
pub const SETTINGS_MARGIN_BLOCK_START_PX: f64 = 8.0;
/// Summary flex gap in px.
pub const SUMMARY_GAP_PX: f64 = 8.0;
/// Summary minimum block size fallback when `--phone-touch-target`
/// is unset, in px.
pub const SUMMARY_MIN_BLOCK_FALLBACK_PX: f64 = 40.0;
/// Summary inline padding: start/end in px.
pub const SUMMARY_PADDING_INLINE_START_PX: f64 = 8.0;
/// Summary inline padding end in px.
pub const SUMMARY_PADDING_INLINE_END_PX: f64 = 12.0;
/// Hover background: `--primary-text-color` mixed at this percent.
pub const SUMMARY_HOVER_MIX_PERCENT: f64 = 8.0;
/// Focus-visible outline offset in px.
pub const SUMMARY_OUTLINE_OFFSET_PX: f64 = 2.0;
/// Icon font size in px; FtIcon draws its glyph at 1em, so this
/// is also the icon size.
pub const ICON_FONT_PX: f64 = 18.0;
/// Icon rotation in degrees when open.
pub const ICON_ROTATE_OPEN_DEG: f64 = 180.0;
/// Content block-start padding in px.
pub const CONTENT_PADDING_BLOCK_START_PX: f64 = 8.0;
/// Summary font size in rem.
pub const SUMMARY_FONT_REM: f64 = 0.875;

/// Summary block size: content height raised to the touch target
/// minimum (`var(--phone-touch-target, 40px)`), border-box.
pub fn summary_block_px(content_block_px: f64, phone_touch_target_px: Option<f64>) -> f64 {
    content_block_px
        .max(0.0)
        .max(phone_touch_target_px.unwrap_or(SUMMARY_MIN_BLOCK_FALLBACK_PX))
}

/// Summary inline size: icon, gap, label, and inline padding
/// (`inline-size: fit-content`).
pub fn summary_inline_px(label_inline_px: f64) -> f64 {
    SUMMARY_PADDING_INLINE_START_PX
        + ICON_FONT_PX
        + SUMMARY_GAP_PX
        + label_inline_px.max(0.0)
        + SUMMARY_PADDING_INLINE_END_PX
}

/// Icon rotation for the open state.
pub fn icon_rotate_deg(open: bool) -> f64 {
    if open {
        ICON_ROTATE_OPEN_DEG
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn summary_block_uses_touch_target_floor() {
        assert_eq!(summary_block_px(24.0, None), 40.0);
        assert_eq!(summary_block_px(24.0, Some(48.0)), 48.0);
        assert_eq!(summary_block_px(56.0, Some(48.0)), 56.0);
    }

    #[test]
    fn summary_inline_and_icon_rotation() {
        assert_eq!(summary_inline_px(100.0), 146.0);
        assert_eq!(summary_inline_px(-1.0), 46.0);
        assert_eq!(icon_rotate_deg(true), 180.0);
        assert_eq!(icon_rotate_deg(false), 0.0);
    }
}

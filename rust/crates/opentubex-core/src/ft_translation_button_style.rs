//! Stylesheet geometry of `FtTranslationButton.css`
//! (`src/renderer/components/FtTranslationButton/FtTranslationButton.css`),
//! the pill button offering a translated title or description.
//!
//! Caller boundary: Vue rendering, translation state, click
//! handling, and theme/motion tokens (`--title-color`,
//! `--side-nav-hover-color`, `--ui-roundness`,
//! `--shape-corner-medium`, `--motion-fast-*`) stay with the
//! caller. No JavaScript unit test covers this stylesheet, so
//! tests follow its rules. Quirk: the resting radius is
//! `calc(16px * var(--ui-roundness))`, half the 32px minimum
//! height rather than a full pill, so the press morph to
//! `--shape-corner-medium` on `:active` stays smooth; a disabled
//! button keeps the resting colors even on hover.

/// Minimum block size.
pub const MIN_BLOCK_PX: f64 = 32.0;
/// Gap between icon and label.
pub const GAP_PX: f64 = 6.0;
/// Padding, block and inline.
pub const PADDING_BLOCK_PX: f64 = 4.0;
pub const PADDING_INLINE_PX: f64 = 10.0;
/// Base of the resting radius before roundness scaling.
pub const RADIUS_BASE_PX: f64 = 16.0;
/// Font size and weight; family is inherited.
pub const FONT_PX: f64 = 12.0;
pub const FONT_WEIGHT: u32 = 600;
/// Disabled opacity.
pub const DISABLED_OPACITY: f64 = 0.65;

/// Resting border radius: `calc(16px * var(--ui-roundness))`.
pub fn radius_px(ui_roundness: f64) -> f64 {
    RADIUS_BASE_PX * ui_roundness
}

/// Block size for a content height: content plus both block
/// paddings (no border), floored at the 32px minimum.
pub fn block_px(content_block_px: f64) -> f64 {
    (content_block_px + 2.0 * PADDING_BLOCK_PX).max(MIN_BLOCK_PX)
}

/// Inline size for icon and label widths: both, the gap, and both
/// inline paddings, capped by `max-inline-size: 100%`.
pub fn inline_px(icon_px: f64, label_px: f64, container_inline_px: f64) -> f64 {
    (icon_px + GAP_PX + label_px + 2.0 * PADDING_INLINE_PX).min(container_inline_px)
}

/// Effective opacity: dimmed only while disabled.
pub fn opacity(disabled: bool) -> f64 {
    if disabled {
        DISABLED_OPACITY
    } else {
        1.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn radius_scales_with_roundness() {
        assert_eq!(radius_px(1.0), 16.0);
        assert_eq!(radius_px(0.5), 8.0);
        assert_eq!(radius_px(0.0), 0.0);
    }

    #[test]
    fn block_floors_at_minimum() {
        assert_eq!(block_px(12.0), 32.0);
        assert_eq!(block_px(40.0), 48.0);
    }

    #[test]
    fn inline_sums_parts_and_caps_at_container() {
        assert_eq!(inline_px(16.0, 80.0, 400.0), 122.0);
        assert_eq!(inline_px(16.0, 80.0, 100.0), 100.0);
    }

    #[test]
    fn disabled_dims() {
        assert_eq!(opacity(true), 0.65);
        assert_eq!(opacity(false), 1.0);
    }
}

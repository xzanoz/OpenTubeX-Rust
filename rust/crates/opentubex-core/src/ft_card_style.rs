//! Stylesheet geometry of `ft-card.css`
//! (`src/renderer/components/ft-card/ft-card.css`), the generic card
//! surface used across pages.
//!
//! Caller boundary: Vue rendering, theme custom properties
//! (`--card-bg-color`, `--card-bg-image`, `--card-bg-blur`,
//! `--shape-corner-medium`, `--ui-density`, fixed-background host
//! tokens), and `FtFixedBackground` painting stay with the caller.
//! No JavaScript unit test covers this stylesheet, so tests follow
//! its rules. Quirk: inline padding is exposed as
//! `--card-padding-inline` so nested scrollers can reach through it
//! and put their bars at the card edge; block padding top is a
//! fixed 3px while the bottom scales with density.

/// Base inline padding before density scaling; also the value of
/// `--card-padding-inline` at density 1.
pub const PADDING_INLINE_BASE_PX: f64 = 16.0;
/// Base margin on all sides before density scaling.
pub const MARGIN_BASE_PX: f64 = 8.0;
/// Fixed block-start padding (not density-scaled).
pub const PADDING_BLOCK_START_PX: f64 = 3.0;
/// Base block-end padding before density scaling.
pub const PADDING_BLOCK_END_BASE_PX: f64 = 16.0;
/// Box shadow: `0 1px 2px rgb(0 0 0 / 10%)`.
pub const SHADOW_OFFSET_Y_PX: f64 = 1.0;
pub const SHADOW_BLUR_PX: f64 = 2.0;
pub const SHADOW_ALPHA: f64 = 0.10;

/// `--card-padding-inline: calc(16px * var(--ui-density))`.
pub fn padding_inline_px(ui_density: f64) -> f64 {
    PADDING_INLINE_BASE_PX * ui_density
}

/// `margin: calc(8px * var(--ui-density))`.
pub fn margin_px(ui_density: f64) -> f64 {
    MARGIN_BASE_PX * ui_density
}

/// `padding-block: 3px calc(16px * var(--ui-density))` as
/// (start, end).
pub fn padding_block_px(ui_density: f64) -> (f64, f64) {
    (
        PADDING_BLOCK_START_PX,
        PADDING_BLOCK_END_BASE_PX * ui_density,
    )
}

/// Content inline size inside a card of the given border-box width
/// (no border declared): both inline paddings come off.
pub fn content_inline_px(card_inline_px: f64, ui_density: f64) -> f64 {
    card_inline_px - 2.0 * padding_inline_px(ui_density)
}

/// Outer inline footprint including both margins.
pub fn outer_inline_px(card_inline_px: f64, ui_density: f64) -> f64 {
    card_inline_px + 2.0 * margin_px(ui_density)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn density_scales_padding_and_margin() {
        assert_eq!(padding_inline_px(1.0), 16.0);
        assert_eq!(padding_inline_px(0.5), 8.0);
        assert_eq!(margin_px(1.0), 8.0);
        assert_eq!(margin_px(1.5), 12.0);
    }

    #[test]
    fn block_padding_top_is_fixed_bottom_scales() {
        assert_eq!(padding_block_px(1.0), (3.0, 16.0));
        assert_eq!(padding_block_px(0.5), (3.0, 8.0));
    }

    #[test]
    fn content_and_outer_sizes() {
        assert_eq!(content_inline_px(400.0, 1.0), 368.0);
        assert_eq!(outer_inline_px(400.0, 1.0), 416.0);
    }
}

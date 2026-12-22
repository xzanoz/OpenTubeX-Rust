//! The stylesheet geometry of `FtCardHoverPopover.css`
//! (`src/renderer/components/FtCardHoverPopover/FtCardHoverPopover.css`),
//! the Material 3 rich tooltip shown over a card: a tonal surface
//! at elevation level 2 that only shows information.
//!
//! Caller boundary: Vue rendering, popover placement and the
//! popover polyfill, the text content, and the theme custom
//! properties (`--shape-corner-medium`, `--card-bg-color`,
//! `--primary-text-color`, `--secondary-text-color`,
//! `--app-font-family`, `--motion-fast-effects`,
//! `--motion-fast-spatial`) stay with the caller. There is no
//! JavaScript unit test for this stylesheet, so the tests below
//! follow its rules. Preserved quirks: the pointer passes through
//! (`pointer-events: none`); the polyfill's open class gets its
//! own rule because WebViews before Chrome 114 drop a whole rule
//! naming `:popover-open`, and that class rule sets no transition,
//! so the polyfill path keeps the closed state's transform
//! transition token; long show notes clamp at 24 lines.

/// Widest the popover gets, and the viewport margin kept around it.
pub const MAX_INLINE_PX: f64 = 360.0;
pub const VIEWPORT_MARGIN_PX: f64 = 16.0;
/// Popover padding, block and inline.
pub const PADDING_BLOCK_PX: f64 = 12.0;
pub const PADDING_INLINE_PX: f64 = 16.0;
/// Fallback background mix when `--md-sys-color-surface-container`
/// is unset: 94% card background, the rest primary text color.
pub const FALLBACK_CARD_MIX: f64 = 0.94;
/// Elevation level 2 shadow layers: `0 1px 2px rgb(0 0 0 / 30%)`
/// and `0 2px 6px 2px rgb(0 0 0 / 15%)`.
pub const SHADOW_ALPHA_NEAR: f64 = 0.30;
pub const SHADOW_ALPHA_FAR: f64 = 0.15;
/// Body text size and line height.
pub const FONT_SIZE_PX: f64 = 14.0;
pub const LINE_HEIGHT_PX: f64 = 20.0;
/// Heading gap and the block-end margin of heading and paragraph.
pub const HEADING_GAP_PX: f64 = 8.0;
pub const BLOCK_END_MARGIN_PX: f64 = 8.0;
pub const HEADING_FONT_WEIGHT: u32 = 600;
/// Disclaimer text size and line height.
pub const DISCLAIMER_FONT_SIZE_PX: f64 = 12.0;
pub const DISCLAIMER_LINE_HEIGHT_PX: f64 = 16.0;
/// Closed (and starting) scale; open is unscaled.
pub const CLOSED_SCALE: f64 = 0.9;
/// Long show notes end after this many lines.
pub const TEXT_LINE_CLAMP: u32 = 24;

/// Inline size: `min(360px, 100vi - 16px)`.
pub fn inline_px(viewport_inline_px: f64) -> f64 {
    MAX_INLINE_PX.min(viewport_inline_px - VIEWPORT_MARGIN_PX)
}

/// Maximum block size: `100vb - 16px`.
pub fn max_block_px(viewport_block_px: f64) -> f64 {
    viewport_block_px - VIEWPORT_MARGIN_PX
}

/// Content inline size: both inline paddings come off the width.
pub fn content_inline_px(inline_px: f64) -> f64 {
    inline_px - 2.0 * PADDING_INLINE_PX
}

/// Opacity: fully shown open, hidden closed.
pub fn opacity(open: bool) -> f64 {
    if open {
        1.0
    } else {
        0.0
    }
}

/// Scale: 0.9 closed and at the starting style, 1 open.
pub fn scale(open: bool) -> f64 {
    if open {
        1.0
    } else {
        CLOSED_SCALE
    }
}

/// Transform origin by placement: grows from the side nearest the
/// card. `left` flips the inline side, `above` the block side;
/// anything else keeps the default left top.
pub fn transform_origin(placement: Option<&str>) -> &'static str {
    match placement {
        Some("left") => "right top",
        Some("above") => "left bottom",
        _ => "left top",
    }
}

/// Transform transition token: the native open rule animates the
/// transform with the spatial token; closed and the polyfill open
/// class keep the effects token.
pub fn transform_transition_token(native_open: bool) -> &'static str {
    if native_open {
        "--motion-fast-spatial"
    } else {
        "--motion-fast-effects"
    }
}

/// Tallest the clamped show-notes text gets: 24 lines at the body
/// line height.
pub fn text_max_block_px() -> f64 {
    TEXT_LINE_CLAMP as f64 * LINE_HEIGHT_PX
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inline_size_caps_at_360_and_viewport_margin() {
        assert_eq!(inline_px(1024.0), 360.0);
        assert_eq!(inline_px(376.0), 360.0);
        assert_eq!(inline_px(320.0), 304.0);
    }

    #[test]
    fn max_block_keeps_viewport_margin() {
        assert_eq!(max_block_px(800.0), 784.0);
        assert_eq!(content_inline_px(360.0), 328.0);
    }

    #[test]
    fn open_shows_unscaled_closed_hides_shrunk() {
        assert_eq!(opacity(true), 1.0);
        assert_eq!(opacity(false), 0.0);
        assert_eq!(scale(true), 1.0);
        assert_eq!(scale(false), 0.9);
    }

    #[test]
    fn origin_follows_placement() {
        assert_eq!(transform_origin(Some("left")), "right top");
        assert_eq!(transform_origin(Some("above")), "left bottom");
        assert_eq!(transform_origin(Some("right")), "left top");
        assert_eq!(transform_origin(None), "left top");
    }

    #[test]
    fn polyfill_open_keeps_effects_transition() {
        assert_eq!(transform_transition_token(true), "--motion-fast-spatial");
        assert_eq!(transform_transition_token(false), "--motion-fast-effects");
    }

    #[test]
    fn text_clamps_at_24_lines() {
        assert_eq!(TEXT_LINE_CLAMP, 24);
        assert_eq!(text_max_block_px(), 480.0);
        assert_eq!(FALLBACK_CARD_MIX, 0.94);
    }
}

//! The stylesheet geometry of `titleTooltips.css`
//! (`src/renderer/helpers/titleTooltips.css`), the Material 3
//! plain tooltip: a short label on the inverse surface, shown as
//! a fixed popover that scales in from its placement edge.
//!
//! Caller boundary: creating and positioning the popover, the
//! label text, placement choice, and the theme custom properties
//! (`--shape-corner-extra-small`, `--primary-text-color`,
//! `--card-bg-color`, `--app-font-family`, `--motion-fast-effects`,
//! `--motion-fast-spatial`) stay with the caller. There is no
//! JavaScript unit test for this stylesheet, so the tests below
//! follow its rules. Preserved quirks: only opacity and transform
//! animate, so the compositor runs the animation at full frame
//! rate even while the main thread is busy; the open rule is
//! duplicated for the popover polyfill's `.\:popover-open` class
//! because WebViews before Chrome 114 drop a whole rule naming
//! `:popover-open`, even inside `:is()`; and `will-change:
//! transform` keeps the tooltip on the layer it scales in on.

/// Minimum block size, and the maximum inline size cap.
pub const MIN_BLOCK_PX: f64 = 24.0;
pub const MAX_INLINE_PX: f64 = 320.0;
/// Inline breathing room kept from the viewport edges:
/// `max-inline-size: min(320px, calc(100vi - 16px))`.
pub const VIEWPORT_INLINE_MARGIN_PX: f64 = 16.0;
/// Padding, block and inline. The tooltip is border-box with no
/// border or margin, and ignores pointer events.
pub const PADDING_BLOCK_PX: f64 = 4.0;
pub const PADDING_INLINE_PX: f64 = 8.0;
/// Label type: 12px, 16px line height, 0.4px letter spacing,
/// pre-line whitespace so explicit line breaks survive.
pub const FONT_PX: f64 = 12.0;
pub const LINE_HEIGHT_PX: f64 = 16.0;
pub const LETTER_SPACING_PX: f64 = 0.4;
/// Closed-state scale; the tooltip scales from 0.8 to none (1.0)
/// as it opens, and the starting style replays the closed state.
pub const CLOSED_SCALE: f64 = 0.8;
pub const OPEN_SCALE: f64 = 1.0;

/// The tooltip's maximum inline size inside a viewport inline
/// size: the 320px cap, or the viewport minus 16px when narrower.
pub fn max_inline_px(viewport_inline_px: f64) -> f64 {
    MAX_INLINE_PX.min(viewport_inline_px - VIEWPORT_INLINE_MARGIN_PX)
}

/// The tooltip's block size for a given number of label lines:
/// the lines at 16px plus both block paddings, floored at 24px.
/// One line lands exactly on the minimum.
pub fn block_px(lines: u32) -> f64 {
    (LINE_HEIGHT_PX * f64::from(lines) + 2.0 * PADDING_BLOCK_PX).max(MIN_BLOCK_PX)
}

/// The label's inline size at a given tooltip width: border-box,
/// so both inline paddings come off. Long words wrap anywhere.
pub fn content_inline_px(tooltip_inline_px: f64) -> f64 {
    tooltip_inline_px - 2.0 * PADDING_INLINE_PX
}

/// The tooltip's opacity: 0 closed, 1 open (`:popover-open` or
/// the polyfill class).
pub fn opacity(open: bool) -> f64 {
    if open {
        1.0
    } else {
        0.0
    }
}

/// The tooltip's scale: 0.8 closed and in the starting style,
/// none (1.0) once open.
pub fn scale(open: bool) -> f64 {
    if open {
        OPEN_SCALE
    } else {
        CLOSED_SCALE
    }
}

/// The transform origin the tooltip scales from: the top edge by
/// default (placed below its anchor), the bottom edge when
/// `data-placement='above'`.
pub fn transform_origin(placement_above: bool) -> &'static str {
    if placement_above {
        "bottom center"
    } else {
        "top center"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn max_inline_caps_at_320_or_the_viewport_margin() {
        assert_eq!(max_inline_px(1280.0), 320.0);
        assert_eq!(max_inline_px(360.0), 320.0);
        assert_eq!(max_inline_px(320.0), 304.0);
    }

    #[test]
    fn one_line_lands_on_the_minimum_block() {
        assert_eq!(block_px(1), 24.0);
        assert_eq!(block_px(2), 40.0);
        assert_eq!(block_px(3), 56.0);
    }

    #[test]
    fn content_loses_both_inline_paddings() {
        assert_eq!(content_inline_px(320.0), 304.0);
        assert_eq!(content_inline_px(120.0), 104.0);
    }

    #[test]
    fn open_state_is_opaque_at_full_scale() {
        assert_eq!(opacity(false), 0.0);
        assert_eq!(opacity(true), 1.0);
        assert_eq!(scale(false), 0.8);
        assert_eq!(scale(true), 1.0);
    }

    #[test]
    fn origin_flips_with_placement() {
        assert_eq!(transform_origin(false), "top center");
        assert_eq!(transform_origin(true), "bottom center");
    }
}

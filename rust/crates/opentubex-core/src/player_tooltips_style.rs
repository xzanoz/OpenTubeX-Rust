//! The stylesheet geometry of `tooltips.css`
//! (`src/renderer/components/FtShakaVideoPlayer/opentubex/tooltips.css`),
//! the Shaka player control tooltips, matched to the app's title
//! tooltips.
//!
//! Caller boundary: Shaka's tooltip elements and timing, Vue
//! rendering, and the theme custom properties
//! (`--shape-corner-extra-small`, `--primary-text-color`,
//! `--card-bg-color`, `--app-font-family`,
//! `--motion-fast-effects`) stay with the caller. There is no
//! JavaScript unit test for this stylesheet, so the tests below
//! follow its rules. Preserved quirks: Shaka keeps a tooltip up
//! briefly after the pointer leaves so it can be hovered, but
//! these ignore the pointer (`pointer-events: none`), so their
//! transition is removed to hide them right away; and the tooltip
//! stays on the layer it scales in on (`will-change: scale`).

/// The tooltip's minimum block size.
pub const TOOLTIP_MIN_BLOCK_PX: f64 = 24.0;
/// Tooltip padding, block and inline. It is border-box with no
/// border.
pub const TOOLTIP_PADDING_BLOCK_PX: f64 = 4.0;
pub const TOOLTIP_PADDING_INLINE_PX: f64 = 8.0;
/// Tooltip font size, letter spacing, and line height.
pub const TOOLTIP_FONT_PX: f64 = 12.0;
pub const TOOLTIP_LETTER_SPACING_PX: f64 = 0.4;
pub const TOOLTIP_LINE_HEIGHT_PX: f64 = 16.0;
/// The `tooltip-open` keyframes start: fully transparent, scaled
/// down, growing from the bottom center.
pub const TOOLTIP_OPEN_FROM_OPACITY: f64 = 0.0;
pub const TOOLTIP_OPEN_FROM_SCALE: f64 = 0.8;
pub const TOOLTIP_TRANSFORM_ORIGIN: &str = "bottom center";

/// The quick playback-rate presets' title tooltip gap:
/// `--title-tooltip-gap: 25px` on `.ft-quick-playback-rate-bar`.
pub const PRESET_TITLE_TOOLTIP_GAP_PX: f64 = 25.0;
/// The geometry the gap lines up with: Shaka's tooltips end 62px
/// above the bottom of the 48px control row in which the 26px
/// presets are centered.
pub const SHAKA_TOOLTIP_END_ABOVE_ROW_BOTTOM_PX: f64 = 62.0;
pub const CONTROL_ROW_BLOCK_PX: f64 = 48.0;
pub const PRESET_BLOCK_PX: f64 = 26.0;

/// Whether a control's tooltip shows: while hovered,
/// focus-visible, or pressed, on a control Shaka marks as a
/// tooltip or tooltip-status (or the mute button in the volume
/// group).
pub fn tooltip_shown(hover: bool, focus_visible: bool, active: bool) -> bool {
    hover || focus_visible || active
}

/// The tooltip's block size for a content height: the content
/// plus both block paddings, floored at the minimum. One line at
/// the 16px line height lands exactly on the 24px minimum.
pub fn tooltip_block_px(content_block_px: f64) -> f64 {
    (content_block_px + 2.0 * TOOLTIP_PADDING_BLOCK_PX).max(TOOLTIP_MIN_BLOCK_PX)
}

/// The tooltip's content inline size: border-box, so both inline
/// paddings come off its width.
pub fn tooltip_content_inline_px(tooltip_inline_px: f64) -> f64 {
    tooltip_inline_px - 2.0 * TOOLTIP_PADDING_INLINE_PX
}

/// The tooltip opacity partway through `tooltip-open`, from the
/// keyframe start to full. Progress is clamped to the animation.
pub fn tooltip_open_opacity(progress: f64) -> f64 {
    TOOLTIP_OPEN_FROM_OPACITY + (1.0 - TOOLTIP_OPEN_FROM_OPACITY) * progress.clamp(0.0, 1.0)
}

/// The tooltip scale partway through `tooltip-open`, from the
/// keyframe start to natural size.
pub fn tooltip_open_scale(progress: f64) -> f64 {
    TOOLTIP_OPEN_FROM_SCALE + (1.0 - TOOLTIP_OPEN_FROM_SCALE) * progress.clamp(0.0, 1.0)
}

/// A preset's block offset from the top of its row: the presets
/// are centered in the control row.
pub fn preset_block_offset_px(row_block_px: f64, preset_block_px: f64) -> f64 {
    (row_block_px - preset_block_px) / 2.0
}

/// The title tooltip gap that lines the presets' tooltips up with
/// Shaka's: Shaka's tooltip ends this far above the row's bottom,
/// so above the row's top by the excess over the row height, and
/// the gap is measured from the centered preset's top edge.
pub fn preset_title_tooltip_gap_px() -> f64 {
    SHAKA_TOOLTIP_END_ABOVE_ROW_BOTTOM_PX - CONTROL_ROW_BLOCK_PX
        + preset_block_offset_px(CONTROL_ROW_BLOCK_PX, PRESET_BLOCK_PX)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tooltip_shows_on_hover_focus_or_press() {
        assert!(tooltip_shown(true, false, false));
        assert!(tooltip_shown(false, true, false));
        assert!(tooltip_shown(false, false, true));
        assert!(!tooltip_shown(false, false, false));
    }

    #[test]
    fn one_line_lands_exactly_on_the_minimum_block() {
        assert_eq!(tooltip_block_px(TOOLTIP_LINE_HEIGHT_PX), 24.0);
        assert_eq!(tooltip_block_px(10.0), 24.0);
        assert_eq!(tooltip_block_px(32.0), 40.0);
        assert_eq!(tooltip_content_inline_px(100.0), 84.0);
    }

    #[test]
    fn open_animation_runs_from_transparent_and_scaled_down() {
        assert_eq!(tooltip_open_opacity(0.0), 0.0);
        assert_eq!(tooltip_open_opacity(0.5), 0.5);
        assert_eq!(tooltip_open_opacity(1.0), 1.0);
        assert_eq!(tooltip_open_scale(0.0), 0.8);
        assert_eq!(tooltip_open_scale(1.0), 1.0);
        assert_eq!(tooltip_open_scale(2.0), 1.0);
        assert_eq!(tooltip_open_opacity(-1.0), 0.0);
    }

    #[test]
    fn preset_gap_lines_up_with_shakas_tooltips() {
        assert_eq!(preset_block_offset_px(48.0, 26.0), 11.0);
        assert_eq!(preset_title_tooltip_gap_px(), PRESET_TITLE_TOOLTIP_GAP_PX);
        assert_eq!(preset_title_tooltip_gap_px(), 25.0);
    }
}

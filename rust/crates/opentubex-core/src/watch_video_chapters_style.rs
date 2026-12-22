//! The stylesheet geometry of `WatchVideoChapters.css`
//! (`src/renderer/components/WatchVideoChapters/WatchVideoChapters.css`),
//! the chapter list over the player's dark overlay: rows with a
//! thumbnail, title, timestamp, and a loop toggle.
//!
//! Caller boundary: Vue rendering, the chapter data and current
//! chapter, seeking and looping, the sync button positioned over
//! the scroll viewport, and the theme custom properties
//! (`--motion-default-effects`, `--motion-fast-effects`,
//! `--shape-corner-small`, `--shape-corner-extra-small`,
//! `--shape-corner-full`) stay with the caller. There is no
//! JavaScript unit test for this stylesheet, so the tests below
//! follow its rules. Preserved quirks: the compact single-column
//! seek grid outranks the narrow-width media query, and a hovered
//! active loop toggle keeps its stronger tint even while pressed,
//! because its selector outranks the plain active rule.

/// Gap between a chapter row's seek button and its action.
pub const CHAPTER_COLUMN_GAP_PX: f64 = 4.0;
/// Minimum block size of a chapter row.
pub const CHAPTER_MIN_BLOCK_PX: f64 = 74.0;
/// Inline-end padding of a chapter row.
pub const CHAPTER_PADDING_INLINE_END_PX: f64 = 8.0;
/// Row separator: 1px of white at 6% alpha.
pub const CHAPTER_BORDER_BLOCK_END_PX: f64 = 1.0;
pub const CHAPTER_BORDER_ALPHA: f64 = 0.06;

/// Row background at rest: rgb(20 20 20) at 38% alpha.
pub const CHAPTER_BACKGROUND_RGB: (u8, u8, u8) = (20, 20, 20);
pub const CHAPTER_BACKGROUND_ALPHA: f64 = 0.38;
/// Row background white alphas: current, hovered or focused
/// within, and both at once.
pub const CHAPTER_CURRENT_ALPHA: f64 = 0.14;
pub const CHAPTER_HOVER_ALPHA: f64 = 0.10;
pub const CHAPTER_CURRENT_HOVER_ALPHA: f64 = 0.18;

/// Seek grid thumbnail column and gap, wide and at or below the
/// narrow breakpoint.
pub const SEEK_THUMBNAIL_COLUMN_PX: f64 = 100.0;
pub const SEEK_GAP_PX: f64 = 14.0;
pub const SEEK_NARROW_THUMBNAIL_COLUMN_PX: f64 = 82.0;
pub const SEEK_NARROW_GAP_PX: f64 = 10.0;
/// Viewport width at or below which the narrow seek grid applies:
/// `@media only screen and (width <= 680px)`.
pub const NARROW_MAX_WIDTH_PX: f64 = 680.0;
/// Seek button padding: block, inline start, inline end. The
/// narrow layout only tightens the inline start.
pub const SEEK_PADDING_BLOCK_PX: f64 = 8.0;
pub const SEEK_PADDING_INLINE_START_PX: f64 = 14.0;
pub const SEEK_NARROW_PADDING_INLINE_START_PX: f64 = 10.0;
pub const SEEK_PADDING_INLINE_END_PX: f64 = 8.0;

/// Thumbnail placeholder background: white at 8% alpha.
pub const THUMBNAIL_BACKGROUND_ALPHA: f64 = 0.08;

/// Gap between the chapter title and timestamp.
pub const INFO_GAP_PX: f64 = 8.0;
/// Chapter title font size, weight, current weight, line height.
pub const TITLE_FONT_PX: f64 = 14.0;
pub const TITLE_FONT_WEIGHT: u32 = 500;
pub const TITLE_CURRENT_FONT_WEIGHT: u32 = 700;
pub const TITLE_LINE_HEIGHT: f64 = 1.3;

/// Timestamp chip padding, block and inline.
pub const TIMESTAMP_PADDING_BLOCK_PX: f64 = 4.0;
pub const TIMESTAMP_PADDING_INLINE_PX: f64 = 6.0;
/// Timestamp chip colors: rgb(36 76 119) at 88% behind #55b6ff.
pub const TIMESTAMP_BACKGROUND_RGB: (u8, u8, u8) = (36, 76, 119);
pub const TIMESTAMP_BACKGROUND_ALPHA: f64 = 0.88;
pub const TIMESTAMP_COLOR: &str = "#55b6ff";
/// Timestamp font size; its line height is 1.
pub const TIMESTAMP_FONT_PX: f64 = 13.0;

/// Chapter action button size, square.
pub const ACTION_SIZE_PX: f64 = 40.0;
/// Action icon font size.
pub const ACTION_FONT_PX: f64 = 20.0;
/// Action opacity at rest; hover, focus, and an active loop
/// toggle bring it to full.
pub const ACTION_OPACITY: f64 = 0.9;
/// Share of the current color mixed into the action background:
/// hover or focus-visible, pressed, an active loop toggle, and a
/// hovered or focused active loop toggle.
pub const ACTION_HOVER_MIX: f64 = 0.10;
pub const ACTION_ACTIVE_MIX: f64 = 0.16;
pub const LOOP_ACTIVE_MIX: f64 = 0.16;
pub const LOOP_ACTIVE_HOVER_MIX: f64 = 0.24;
/// Color of an active loop toggle.
pub const LOOP_ACTIVE_COLOR: &str = "#55b6ff";

/// A chapter row's background as RGB plus alpha. The resting row
/// is dark; current and hovered rows are white tints, strongest
/// when both.
pub fn chapter_background(current: bool, hover_or_focus_within: bool) -> ((u8, u8, u8), f64) {
    match (current, hover_or_focus_within) {
        (true, true) => ((255, 255, 255), CHAPTER_CURRENT_HOVER_ALPHA),
        (true, false) => ((255, 255, 255), CHAPTER_CURRENT_ALPHA),
        (false, true) => ((255, 255, 255), CHAPTER_HOVER_ALPHA),
        (false, false) => (CHAPTER_BACKGROUND_RGB, CHAPTER_BACKGROUND_ALPHA),
    }
}

/// The seek grid's thumbnail column, or `None` in the compact
/// layout, whose single column outranks the narrow media query.
pub fn seek_thumbnail_column_px(compact: bool, viewport_width_px: f64) -> Option<f64> {
    if compact {
        None
    } else if viewport_width_px <= NARROW_MAX_WIDTH_PX {
        Some(SEEK_NARROW_THUMBNAIL_COLUMN_PX)
    } else {
        Some(SEEK_THUMBNAIL_COLUMN_PX)
    }
}

/// The seek grid gap at a viewport width. The compact layout
/// keeps the wide gap; the media query is the only rule that
/// changes it and compact does not name a gap.
pub fn seek_gap_px(viewport_width_px: f64) -> f64 {
    if viewport_width_px <= NARROW_MAX_WIDTH_PX {
        SEEK_NARROW_GAP_PX
    } else {
        SEEK_GAP_PX
    }
}

/// The seek button's inline-start padding at a viewport width.
pub fn seek_padding_inline_start_px(viewport_width_px: f64) -> f64 {
    if viewport_width_px <= NARROW_MAX_WIDTH_PX {
        SEEK_NARROW_PADDING_INLINE_START_PX
    } else {
        SEEK_PADDING_INLINE_START_PX
    }
}

/// The thumbnail's inline size at a viewport width. Compact rows
/// keep the sized thumbnail even though the grid drops its column.
pub fn thumbnail_inline_px(viewport_width_px: f64) -> f64 {
    if viewport_width_px <= NARROW_MAX_WIDTH_PX {
        SEEK_NARROW_THUMBNAIL_COLUMN_PX
    } else {
        SEEK_THUMBNAIL_COLUMN_PX
    }
}

/// The chapter title's font weight: bolder for the current chapter.
pub fn title_font_weight(current: bool) -> u32 {
    if current {
        TITLE_CURRENT_FONT_WEIGHT
    } else {
        TITLE_FONT_WEIGHT
    }
}

/// A chapter action's background mix, when it has one. An active
/// loop toggle is always tinted and its hover tint outranks the
/// pressed tint; a plain action tints on hover, focus, or press.
pub fn action_background_mix(
    loop_active: bool,
    hover_or_focus_visible: bool,
    pressed: bool,
) -> Option<f64> {
    if loop_active && hover_or_focus_visible {
        Some(LOOP_ACTIVE_HOVER_MIX)
    } else if loop_active {
        Some(LOOP_ACTIVE_MIX)
    } else if pressed {
        Some(ACTION_ACTIVE_MIX)
    } else if hover_or_focus_visible {
        Some(ACTION_HOVER_MIX)
    } else {
        None
    }
}

/// A chapter action's opacity: dimmed at rest, full on hover or
/// focus, and full while its loop toggle is active.
pub fn action_opacity(loop_active: bool, hover_or_focus_visible: bool) -> f64 {
    if loop_active || hover_or_focus_visible {
        1.0
    } else {
        ACTION_OPACITY
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn row_background_tints_current_and_hovered_rows() {
        assert_eq!(chapter_background(false, false), ((20, 20, 20), 0.38));
        assert_eq!(chapter_background(true, false), ((255, 255, 255), 0.14));
        assert_eq!(chapter_background(false, true), ((255, 255, 255), 0.10));
        assert_eq!(chapter_background(true, true), ((255, 255, 255), 0.18));
    }

    #[test]
    fn seek_grid_narrows_at_680_and_compact_drops_the_column() {
        assert_eq!(seek_thumbnail_column_px(false, 681.0), Some(100.0));
        assert_eq!(seek_thumbnail_column_px(false, 680.0), Some(82.0));
        assert_eq!(seek_thumbnail_column_px(true, 680.0), None);
        assert_eq!(seek_thumbnail_column_px(true, 1200.0), None);
        assert_eq!(seek_gap_px(680.0), 10.0);
        assert_eq!(seek_gap_px(681.0), 14.0);
        assert_eq!(seek_padding_inline_start_px(680.0), 10.0);
        assert_eq!(seek_padding_inline_start_px(681.0), 14.0);
        assert_eq!(thumbnail_inline_px(680.0), 82.0);
        assert_eq!(thumbnail_inline_px(681.0), 100.0);
    }

    #[test]
    fn current_title_is_bolder() {
        assert_eq!(title_font_weight(true), 700);
        assert_eq!(title_font_weight(false), 500);
    }

    #[test]
    fn action_tint_follows_loop_hover_and_press() {
        assert_eq!(action_background_mix(false, false, false), None);
        assert_eq!(action_background_mix(false, true, false), Some(0.10));
        assert_eq!(action_background_mix(false, false, true), Some(0.16));
        assert_eq!(action_background_mix(false, true, true), Some(0.16));
        assert_eq!(action_background_mix(true, false, false), Some(0.16));
        assert_eq!(action_background_mix(true, true, true), Some(0.24));
        assert_eq!(action_opacity(false, false), 0.9);
        assert_eq!(action_opacity(false, true), 1.0);
        assert_eq!(action_opacity(true, false), 1.0);
    }
}

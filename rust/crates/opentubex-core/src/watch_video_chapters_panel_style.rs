//! The stylesheet geometry of `WatchVideoChaptersPanel.css`
//! (`src/renderer/components/WatchVideoChaptersPanel/WatchVideoChaptersPanel.css`),
//! the sidebar chapters card. The chapter list inside it is styled
//! for the dark player overlay, so this sheet maps its colors to
//! theme variables.
//!
//! Caller boundary: Vue rendering, the chapter list component and
//! its own stylesheet, panel resizing (`--panel-resize-size`), and
//! the theme custom properties (`--card-bg-color`, `--card-bg-blur`,
//! `--shape-corner-medium`, `--primary-text-color`,
//! `--ambient-card-opacity`, `--shape-corner-extra-small`,
//! `--shape-corner-large-increased`, `--primary-color`,
//! `--accent-color`, `--secondary-card-bg-color`,
//! `--secondary-card-bg-blur`, `--side-nav-hover-color`,
//! `--motion-fast-effects`, `--motion-fast-spatial`) stay with the
//! caller. There is no JavaScript unit test for this stylesheet,
//! so the tests below follow its rules. Preserved quirks: the
//! hover tint is a state layer over the resting tint rather than
//! the side nav hover color, which barely showed, and the current
//! timestamp gets a stronger tint than the rest so it stands apart
//! from its already tinted row.

/// Card shadow: `0 1px 2px rgb(0 0 0 / 10%)`, as offset, blur,
/// and alpha.
pub const CARD_SHADOW_OFFSET_BLOCK_PX: f64 = 1.0;
pub const CARD_SHADOW_BLUR_PX: f64 = 2.0;
pub const CARD_SHADOW_ALPHA: f64 = 0.10;
/// Share of the card background kept in ambient mode,
/// `--ambient-card-opacity`'s fallback.
pub const AMBIENT_CARD_OPACITY_FALLBACK: f64 = 0.78;

/// Chapter list wrapper block size bounds: one chapter row plus
/// the list's padding at minimum, the resize size at maximum.
pub const WRAPPER_MIN_BLOCK_PX: f64 = 90.0;
pub const WRAPPER_MAX_BLOCK_FALLBACK_PX: f64 = 480.0;

/// Gap between chapter rows in the segmented list.
pub const CONTENT_GAP_PX: f64 = 2.0;
/// Padding around the chapter rows, block and inline.
pub const CONTENT_PADDING_BLOCK_PX: f64 = 8.0;
pub const CONTENT_PADDING_INLINE_PX: f64 = 8.0;

/// Share of the primary text color mixed into a chapter row:
/// rest, and hovered or focused within.
pub const CHAPTER_TINT: f64 = 0.06;
pub const CHAPTER_HOVER_TINT: f64 = 0.14;
/// Share of the primary color mixed into the current chapter
/// row: rest, and hovered or focused within.
pub const CHAPTER_CURRENT_TINT: f64 = 0.24;
pub const CHAPTER_CURRENT_HOVER_TINT: f64 = 0.32;

/// Share of the primary color mixed into the card background
/// behind a timestamp chip, and behind the current one.
pub const TIMESTAMP_TINT: f64 = 0.16;
pub const TIMESTAMP_CURRENT_TINT: f64 = 0.45;

/// Panel header block size.
pub const HEADER_BLOCK_PX: f64 = 46.0;
/// Panel header inline padding, start and end.
pub const HEADER_PADDING_INLINE_START_PX: f64 = 16.0;
pub const HEADER_PADDING_INLINE_END_PX: f64 = 8.0;
/// Panel header bottom border width.
pub const HEADER_BORDER_BLOCK_END_PX: f64 = 1.0;

/// Panel note gap, block padding start, inline padding, font size.
pub const NOTE_GAP_PX: f64 = 8.0;
pub const NOTE_PADDING_BLOCK_START_PX: f64 = 8.0;
pub const NOTE_PADDING_INLINE_PX: f64 = 16.0;
pub const NOTE_FONT_PX: f64 = 13.0;

/// Panel title font size and letter spacing, in em.
pub const TITLE_FONT_PX: f64 = 16.0;
pub const TITLE_LETTER_SPACING_EM: f64 = -0.01;

/// Close button size, square, and icon font size.
pub const CLOSE_SIZE_PX: f64 = 36.0;
pub const CLOSE_FONT_PX: f64 = 18.0;
/// Close button corner radius at rest, as a share of its size: a
/// circle. Pressed, it takes the medium corner token instead.
pub const CLOSE_RADIUS_SHARE: f64 = 0.5;

/// The card background's opacity share in ambient mode; outside
/// ambient mode the card background is solid.
pub fn card_background_share(ambient_mode: bool, ambient_opacity: Option<f64>) -> f64 {
    if ambient_mode {
        ambient_opacity.unwrap_or(AMBIENT_CARD_OPACITY_FALLBACK)
    } else {
        1.0
    }
}

/// The chapter list wrapper's maximum block size: the panel
/// resize size, or its 480px fallback.
pub fn wrapper_max_block_px(panel_resize_px: Option<f64>) -> f64 {
    panel_resize_px.unwrap_or(WRAPPER_MAX_BLOCK_FALLBACK_PX)
}

/// The wrapper's block size for a content height, clamped between
/// the 90px minimum and the resize maximum.
pub fn wrapper_block_px(content_block_px: f64, panel_resize_px: Option<f64>) -> f64 {
    content_block_px.clamp(WRAPPER_MIN_BLOCK_PX, wrapper_max_block_px(panel_resize_px))
}

/// The wrapper's block overscroll behavior, when this sheet sets
/// it: with a coarse pointer, swipes at the list's edges continue
/// scrolling the watch page. Otherwise the list's own stylesheet
/// decides.
pub fn wrapper_overscroll_behavior_block(coarse_pointer: bool) -> Option<&'static str> {
    if coarse_pointer {
        Some("auto")
    } else {
        None
    }
}

/// A chapter row's tint and which theme color it mixes: the
/// primary color for the current chapter, the primary text color
/// for the rest, stronger on hover or focus within.
pub fn chapter_tint(current: bool, hover_or_focus_within: bool) -> (&'static str, f64) {
    match (current, hover_or_focus_within) {
        (true, true) => ("--primary-color", CHAPTER_CURRENT_HOVER_TINT),
        (true, false) => ("--primary-color", CHAPTER_CURRENT_TINT),
        (false, true) => ("--primary-text-color", CHAPTER_HOVER_TINT),
        (false, false) => ("--primary-text-color", CHAPTER_TINT),
    }
}

/// A chapter row's corner radius tokens: extra-small all around,
/// with the outer corners of the first and last rows raised to
/// large-increased. A lone row is both first and last.
pub fn chapter_radius_tokens(
    first_child: bool,
    last_child: bool,
) -> (&'static str, &'static str, &'static str, &'static str) {
    let start = if first_child {
        "--shape-corner-large-increased"
    } else {
        "--shape-corner-extra-small"
    };
    let end = if last_child {
        "--shape-corner-large-increased"
    } else {
        "--shape-corner-extra-small"
    };
    (start, start, end, end)
}

/// Share of the primary color mixed into the card background
/// behind a timestamp chip: stronger for the current chapter.
pub fn timestamp_tint(current: bool) -> f64 {
    if current {
        TIMESTAMP_CURRENT_TINT
    } else {
        TIMESTAMP_TINT
    }
}

/// The close button's corner radius token: a circle at rest and
/// on hover, the medium token while pressed. `None` is the 50%
/// circle.
pub fn close_radius_token(pressed: bool) -> Option<&'static str> {
    if pressed {
        Some("--shape-corner-medium")
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ambient_mode_translucifies_the_card_background() {
        assert_eq!(card_background_share(false, None), 1.0);
        assert_eq!(card_background_share(true, None), 0.78);
        assert_eq!(card_background_share(true, Some(0.5)), 0.5);
    }

    #[test]
    fn wrapper_clamps_between_one_row_and_the_resize_size() {
        assert_eq!(wrapper_max_block_px(None), 480.0);
        assert_eq!(wrapper_max_block_px(Some(300.0)), 300.0);
        assert_eq!(wrapper_block_px(50.0, None), 90.0);
        assert_eq!(wrapper_block_px(200.0, None), 200.0);
        assert_eq!(wrapper_block_px(600.0, None), 480.0);
        assert_eq!(wrapper_block_px(600.0, Some(300.0)), 300.0);
    }

    #[test]
    fn coarse_pointer_lets_edge_swipes_scroll_the_page() {
        assert_eq!(wrapper_overscroll_behavior_block(true), Some("auto"));
        assert_eq!(wrapper_overscroll_behavior_block(false), None);
    }

    #[test]
    fn chapter_tint_switches_color_for_the_current_row() {
        assert_eq!(chapter_tint(false, false), ("--primary-text-color", 0.06));
        assert_eq!(chapter_tint(false, true), ("--primary-text-color", 0.14));
        assert_eq!(chapter_tint(true, false), ("--primary-color", 0.24));
        assert_eq!(chapter_tint(true, true), ("--primary-color", 0.32));
    }

    #[test]
    fn outer_row_corners_are_raised() {
        let small = "--shape-corner-extra-small";
        let large = "--shape-corner-large-increased";
        assert_eq!(
            chapter_radius_tokens(false, false),
            (small, small, small, small)
        );
        assert_eq!(
            chapter_radius_tokens(true, false),
            (large, large, small, small)
        );
        assert_eq!(
            chapter_radius_tokens(false, true),
            (small, small, large, large)
        );
        assert_eq!(
            chapter_radius_tokens(true, true),
            (large, large, large, large)
        );
    }

    #[test]
    fn current_timestamp_tints_stronger_and_close_squares_when_pressed() {
        assert_eq!(timestamp_tint(false), 0.16);
        assert_eq!(timestamp_tint(true), 0.45);
        assert_eq!(close_radius_token(false), None);
        assert_eq!(close_radius_token(true), Some("--shape-corner-medium"));
    }
}

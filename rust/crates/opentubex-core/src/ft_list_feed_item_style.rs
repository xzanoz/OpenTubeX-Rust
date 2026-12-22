//! The stylesheet geometry of `FtListFeedItem.scss`
//! (`src/renderer/components/FtListFeedItem/FtListFeedItem.scss`),
//! a feed video card's thumbnail, tags, and chapters chip.
//!
//! Caller boundary: Vue rendering, the video data, the shared
//! `thumbnailSwipe` and `ft-list-item` SCSS partials this file
//! includes, and the theme custom properties
//! (`--secondary-card-bg-color`, `--tertiary-text-color`,
//! `--content-filter`, `--ui-density`, `--secondary-text-color`,
//! `--primary-text-color`, `--shape-corner-small`,
//! `--shape-corner-extra-small`, `--motion-fast-effects`,
//! `--preview-frames`) stay with the caller. There is no
//! JavaScript unit test for this stylesheet, so the tests below
//! follow its rules. Preserved quirks: narrow cards show only
//! tag values because touch has no titles, tags wrap to the
//! next line instead of hiding, and below 320px the chapters
//! label is visually hidden but still names the button.

/// Thumbnail aspect ratio, 16 by 9.
pub const THUMBNAIL_ASPECT_WIDTH: f64 = 16.0;
pub const THUMBNAIL_ASPECT_HEIGHT: f64 = 9.0;
/// Placeholder icon font size.
pub const PLACEHOLDER_FONT_PX: f64 = 32.0;
/// Blur radius on a blurred thumbnail, before the content
/// filter the caller appends.
pub const BLUR_RADIUS_PX: f64 = 20.0;
/// Platform icon font size, in em.
pub const PLATFORM_ICON_FONT_EM: f64 = 0.85;
/// Tag line top margin at density 1: `calc(8px * var(--ui-density))`.
pub const TAG_LINE_MARGIN_TOP_PX: f64 = 8.0;
/// Gap between tags and the chapters chip.
pub const TAG_CONTENT_GAP_PX: f64 = 6.0;
/// Container inline size below which tags show only values.
pub const TAG_VALUES_ONLY_BELOW_PX: f64 = 440.0;
/// Container inline size below which the chapters label is
/// visually hidden.
pub const CHAPTERS_LABEL_HIDDEN_BELOW_PX: f64 = 320.0;

/// Chapters chip: 24px tall, 1px border at a 50% secondary-text
/// mix, 12px font, 6px gap, 8px inline padding; its background
/// mixes the primary text color at 8% on hover, 12% pressed.
pub const CHAPTERS_BUTTON_BLOCK_PX: f64 = 24.0;
pub const CHAPTERS_BUTTON_BORDER_PX: f64 = 1.0;
pub const CHAPTERS_BORDER_MIX: f64 = 0.5;
pub const CHAPTERS_BUTTON_FONT_PX: f64 = 12.0;
pub const CHAPTERS_BUTTON_GAP_PX: f64 = 6.0;
pub const CHAPTERS_BUTTON_PADDING_INLINE_PX: f64 = 8.0;
pub const CHAPTERS_HOVER_MIX: f64 = 0.08;
pub const CHAPTERS_ACTIVE_MIX: f64 = 0.12;
/// Chapter count badge padding, block and inline.
pub const CHAPTER_COUNT_PADDING_BLOCK_PX: f64 = 2.0;
pub const CHAPTER_COUNT_PADDING_INLINE_PX: f64 = 5.0;
/// Each preview frame shows for 800ms.
pub const PREVIEW_FRAME_MS: f64 = 800.0;

/// Video tag: 24px tall, 1px border at a 40% secondary-text
/// mix, 12px font, 5px gap, 7px inline padding.
pub const TAG_BLOCK_PX: f64 = 24.0;
pub const TAG_BORDER_PX: f64 = 1.0;
pub const TAG_BORDER_MIX: f64 = 0.4;
pub const TAG_FONT_PX: f64 = 12.0;
pub const TAG_GAP_PX: f64 = 5.0;
pub const TAG_PADDING_INLINE_PX: f64 = 7.0;

/// Thumbnail block size at an inline size: 16 by 9.
pub fn thumbnail_block_px(inline_px: f64) -> f64 {
    inline_px * THUMBNAIL_ASPECT_HEIGHT / THUMBNAIL_ASPECT_WIDTH
}

/// Tag line top margin at a UI density.
pub fn tag_line_margin_top_px(ui_density: f64) -> f64 {
    TAG_LINE_MARGIN_TOP_PX * ui_density
}

/// Whether tags show only their values in a container: below
/// 440px the full text hides and the short text shows.
pub fn tag_values_only(container_inline_px: f64) -> bool {
    container_inline_px < TAG_VALUES_ONLY_BELOW_PX
}

/// Whether the chapters label is visually hidden (1px, clipped
/// to its center) in a container: below 320px.
pub fn chapters_label_hidden(container_inline_px: f64) -> bool {
    container_inline_px < CHAPTERS_LABEL_HIDDEN_BELOW_PX
}

/// The chapters chip background mix of the primary text color:
/// stronger pressed than hovered, none at rest.
pub fn chapters_background_mix(hover: bool, active: bool) -> Option<f64> {
    if active {
        Some(CHAPTERS_ACTIVE_MIX)
    } else {
        hover.then_some(CHAPTERS_HOVER_MIX)
    }
}

/// Preview strip animation duration for a frame count.
pub fn preview_duration_ms(frames: u32) -> f64 {
    frames as f64 * PREVIEW_FRAME_MS
}

/// Preview strip end translation, as a percentage of its
/// height: each frame shows in turn, so the strip moves up by
/// all but one frame.
pub fn preview_translate_percent(frames: u32) -> f64 {
    if frames == 0 {
        0.0
    } else {
        -100.0 * (frames - 1) as f64 / frames as f64
    }
}

/// A tag's content inline size: both inline paddings and both
/// borders come off its width.
pub fn tag_content_inline_px(tag_inline_px: f64) -> f64 {
    tag_inline_px - 2.0 * TAG_PADDING_INLINE_PX - 2.0 * TAG_BORDER_PX
}

/// The stream category link decoration: underlined only on
/// hover or visible focus.
pub fn stream_category_decoration(hover: bool, focus_visible: bool) -> &'static str {
    if hover || focus_visible {
        "underline"
    } else {
        "none"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thumbnail_keeps_16_by_9() {
        assert_eq!(thumbnail_block_px(320.0), 180.0);
        assert_eq!(thumbnail_block_px(160.0), 90.0);
        assert_eq!(tag_line_margin_top_px(1.0), 8.0);
        assert_eq!(tag_line_margin_top_px(0.5), 4.0);
    }

    #[test]
    fn narrow_containers_shed_tag_text_then_chapters_label() {
        assert!(!tag_values_only(440.0));
        assert!(tag_values_only(439.0));
        assert!(!chapters_label_hidden(320.0));
        assert!(chapters_label_hidden(319.0));
    }

    #[test]
    fn chapters_chip_mixes_stronger_when_pressed() {
        assert_eq!(chapters_background_mix(false, false), None);
        assert_eq!(chapters_background_mix(true, false), Some(0.08));
        assert_eq!(chapters_background_mix(true, true), Some(0.12));
        assert_eq!(chapters_background_mix(false, true), Some(0.12));
    }

    #[test]
    fn preview_strip_steps_through_its_frames() {
        assert_eq!(preview_duration_ms(4), 3200.0);
        assert_eq!(preview_translate_percent(0), 0.0);
        assert_eq!(preview_translate_percent(1), 0.0);
        assert_eq!(preview_translate_percent(4), -75.0);
        assert_eq!(tag_content_inline_px(100.0), 84.0);
        assert_eq!(stream_category_decoration(true, false), "underline");
        assert_eq!(stream_category_decoration(false, true), "underline");
        assert_eq!(stream_category_decoration(false, false), "none");
    }
}

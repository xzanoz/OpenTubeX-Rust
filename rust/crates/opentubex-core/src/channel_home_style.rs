//! The stylesheet geometry of `ChannelHome.css`
//! (`src/renderer/components/ChannelHome/ChannelHome.css`), the
//! shelves on a channel's home tab: the shelf container, its
//! title and subtitle, and the play-all link.
//!
//! Caller boundary: Vue rendering, the shelf data, the disclosure
//! behavior of the title, and the theme custom properties
//! (`--accent-color`, `--primary-color`, `--tertiary-text-color`,
//! `--bg-color`, `--shape-corner-medium`, `--shape-corner-small`,
//! `--motion-fast-effects`, `--motion-fast-spatial`) stay with
//! the caller. There is no JavaScript unit test for this
//! stylesheet, so the tests below follow its rules. Preserved
//! quirks: long titles and subtitles wrap anywhere instead of
//! overflowing, and the play-all link's radius only transitions
//! under the pointer so UI Roundness changes stay instant.

/// Shelf container block-start margin, in em (`margin-block-start:
/// 0.5em`); inline margins are auto, centering it.
pub const SHELF_MARGIN_BLOCK_START_EM: f64 = 0.5;
/// Shelf container maximum inline size as a share of the dynamic
/// viewport inline size: `max-inline-size: 85dvi`.
pub const SHELF_MAX_INLINE_VIEWPORT_SHARE: f64 = 0.85;

/// Shelf title font size, weight, and letter spacing in em.
pub const TITLE_FONT_PX: f64 = 24.0;
pub const TITLE_FONT_WEIGHT: u32 = 600;
pub const TITLE_LETTER_SPACING_EM: f64 = -0.01;
/// The title's disclosure marker font size; it takes the accent
/// color.
pub const TITLE_MARKER_FONT_PX: f64 = 20.0;

/// Play-all text font size and weight, and its inline-start margin
/// from the title.
pub const PLAY_ALL_FONT_PX: f64 = 18.0;
pub const PLAY_ALL_FONT_WEIGHT: u32 = 400;
pub const PLAY_ALL_MARGIN_INLINE_START_PX: f64 = 10.0;
/// Play-all link padding, block and inline. It has no border and
/// no underline.
pub const PLAY_ALL_LINK_PADDING_BLOCK_PX: f64 = 5.0;
pub const PLAY_ALL_LINK_PADDING_INLINE_PX: f64 = 7.0;

/// The shelf container's maximum inline size in a viewport.
pub fn shelf_max_inline_px(viewport_inline_px: f64) -> f64 {
    SHELF_MAX_INLINE_VIEWPORT_SHARE * viewport_inline_px
}

/// The shelf container's inline size inside a container: it fills
/// the container up to its viewport-based maximum.
pub fn shelf_inline_px(container_inline_px: f64, viewport_inline_px: f64) -> f64 {
    shelf_max_inline_px(viewport_inline_px).min(container_inline_px)
}

/// The inline offset of the centered shelf container
/// (`margin-inline: auto`): half the leftover, never negative.
pub fn shelf_inline_offset_px(container_inline_px: f64, viewport_inline_px: f64) -> f64 {
    ((container_inline_px - shelf_inline_px(container_inline_px, viewport_inline_px)) / 2.0)
        .max(0.0)
}

/// The shelf container's block-start margin at a font size.
pub fn shelf_margin_block_start_px(font_px: f64) -> f64 {
    SHELF_MARGIN_BLOCK_START_EM * font_px
}

/// The title's letter spacing in px at its font size.
pub fn title_letter_spacing_px() -> f64 {
    TITLE_LETTER_SPACING_EM * TITLE_FONT_PX
}

/// The play-all link's block size for a content height: the
/// content plus both block paddings.
pub fn play_all_link_block_px(content_block_px: f64) -> f64 {
    content_block_px + 2.0 * PLAY_ALL_LINK_PADDING_BLOCK_PX
}

/// The play-all link's inline size for a content width: the
/// content plus both inline paddings.
pub fn play_all_link_inline_px(content_inline_px: f64) -> f64 {
    content_inline_px + 2.0 * PLAY_ALL_LINK_PADDING_INLINE_PX
}

/// The play-all link's corner radius token: the small token while
/// pressed, the medium token otherwise.
pub fn play_all_link_radius_token(active: bool) -> &'static str {
    if active {
        "--shape-corner-small"
    } else {
        "--shape-corner-medium"
    }
}

/// Whether the play-all link's border radius transitions: only
/// while hovered or pressed, so roundness setting changes apply
/// instantly. The background color always transitions.
pub fn play_all_link_radius_transitions(hover: bool, active: bool) -> bool {
    hover || active
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shelf_caps_at_eighty_five_percent_of_viewport() {
        assert_eq!(shelf_max_inline_px(1000.0), 850.0);
        assert_eq!(shelf_inline_px(1200.0, 1000.0), 850.0);
        assert_eq!(shelf_inline_px(600.0, 1000.0), 600.0);
    }

    #[test]
    fn shelf_centers_with_auto_inline_margins() {
        assert_eq!(shelf_inline_offset_px(1200.0, 1000.0), 175.0);
        assert_eq!(shelf_inline_offset_px(600.0, 1000.0), 0.0);
    }

    #[test]
    fn em_values_scale_with_font_size() {
        assert_eq!(shelf_margin_block_start_px(16.0), 8.0);
        assert_eq!(title_letter_spacing_px(), -0.24);
    }

    #[test]
    fn play_all_link_adds_its_padding() {
        assert_eq!(play_all_link_block_px(22.0), 32.0);
        assert_eq!(play_all_link_inline_px(60.0), 74.0);
    }

    #[test]
    fn radius_shrinks_when_pressed_and_transitions_under_pointer() {
        assert_eq!(play_all_link_radius_token(true), "--shape-corner-small");
        assert_eq!(play_all_link_radius_token(false), "--shape-corner-medium");
        assert!(play_all_link_radius_transitions(true, false));
        assert!(play_all_link_radius_transitions(false, true));
        assert!(!play_all_link_radius_transitions(false, false));
    }
}

//! The stylesheet geometry of `ChannelAbout.css`
//! (`src/renderer/components/ChannelAbout/ChannelAbout.css`), the
//! channel about panel: description, links, tags, and details.
//!
//! Caller boundary: Vue rendering, the channel data, the fixed
//! background painting, and the theme custom properties
//! (`--card-bg-color`, `--card-bg-image`, `--primary-color`,
//! `--shape-corner-small`, `--shape-corner-extra-small`,
//! `--motion-fast-effects`, `--motion-fast-spatial`, and the
//! fixed-background and blur tokens) stay with the caller. There
//! is no JavaScript unit test for this stylesheet, so the tests
//! below follow its rules. Preserved quirks: the translation
//! button is pulled 10px toward the inline start to line its icon
//! up with the text, and a tag link's radius only transitions
//! under the pointer so UI Roundness changes stay instant.

/// Panel padding: none at the block start, 10px at the block end
/// and on both inline sides.
pub const PANEL_PADDING_BLOCK_END_PX: f64 = 10.0;
pub const PANEL_PADDING_INLINE_PX: f64 = 10.0;
/// Description font size.
pub const INFO_FONT_PX: f64 = 17.0;

/// Translation button margins: 8px at the block start and -10px
/// at the inline start, cancelling the panel's inline padding.
pub const TRANSLATION_MARGIN_BLOCK_START_PX: f64 = 8.0;
pub const TRANSLATION_MARGIN_INLINE_START_PX: f64 = -10.0;

/// Link row: gap, minimum block size, and block padding.
pub const LINK_GAP_PX: f64 = 12.0;
pub const LINK_MIN_BLOCK_PX: f64 = 44.0;
pub const LINK_PADDING_BLOCK_PX: f64 = 5.0;
/// Link icon and image size, square.
pub const LINK_ICON_SIZE_PX: f64 = 24.0;
/// Link URL font size.
pub const LINK_URL_FONT_PX: f64 = 14.0;

/// Tag list gaps: row and column.
pub const TAGS_ROW_GAP_PX: f64 = 5.0;
pub const TAGS_COLUMN_GAP_PX: f64 = 15.0;
/// Tag link padding on every side.
pub const TAG_PADDING_PX: f64 = 7.0;
/// Share of the primary color mixed into a tag link's background,
/// and the stronger share under the pointer:
/// `color-mix(in srgb, var(--primary-color) 16%, ...)` and `26%`.
pub const TAG_PRIMARY_MIX: f64 = 0.16;
pub const TAG_HOVER_PRIMARY_MIX: f64 = 0.26;

/// Details table header cell inline-end padding.
pub const DETAILS_HEADER_PADDING_INLINE_END_PX: f64 = 10.0;

/// The panel's content inline size: both inline paddings come
/// off its width.
pub fn panel_content_inline_px(panel_inline_px: f64) -> f64 {
    panel_inline_px - 2.0 * PANEL_PADDING_INLINE_PX
}

/// A link's text inline size: the icon and the gap come off the
/// row width; the row has no inline padding.
pub fn link_text_inline_px(row_inline_px: f64) -> f64 {
    row_inline_px - LINK_ICON_SIZE_PX - LINK_GAP_PX
}

/// Whether a link URL is underlined: only while its link is
/// hovered or focus-visible.
pub fn link_url_underlined(hover: bool, focus_visible: bool) -> bool {
    hover || focus_visible
}

/// The primary-color share of a tag link's background: stronger
/// under the pointer.
pub fn tag_background_primary_mix(hover: bool) -> f64 {
    if hover {
        TAG_HOVER_PRIMARY_MIX
    } else {
        TAG_PRIMARY_MIX
    }
}

/// A tag link's corner radius token: the extra-small token while
/// pressed, the small token otherwise.
pub fn tag_radius_token(active: bool) -> &'static str {
    if active {
        "--shape-corner-extra-small"
    } else {
        "--shape-corner-small"
    }
}

/// Whether a tag link's radius transitions: only while hovered or
/// pressed, so UI Roundness changes stay instant.
pub fn tag_radius_transitions(hover: bool, active: bool) -> bool {
    hover || active
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn panel_content_loses_both_inline_paddings() {
        assert_eq!(panel_content_inline_px(600.0), 580.0);
        assert_eq!(panel_content_inline_px(20.0), 0.0);
    }

    #[test]
    fn link_text_loses_icon_and_gap() {
        assert_eq!(link_text_inline_px(400.0), 364.0);
    }

    #[test]
    fn link_url_underlines_only_on_hover_or_focus() {
        assert!(link_url_underlined(true, false));
        assert!(link_url_underlined(false, true));
        assert!(!link_url_underlined(false, false));
    }

    #[test]
    fn tag_background_strengthens_under_the_pointer() {
        assert_eq!(tag_background_primary_mix(false), 0.16);
        assert_eq!(tag_background_primary_mix(true), 0.26);
    }

    #[test]
    fn tag_radius_shrinks_while_pressed() {
        assert_eq!(tag_radius_token(true), "--shape-corner-extra-small");
        assert_eq!(tag_radius_token(false), "--shape-corner-small");
    }

    #[test]
    fn tag_radius_transitions_only_under_the_pointer() {
        assert!(tag_radius_transitions(true, false));
        assert!(tag_radius_transitions(false, true));
        assert!(!tag_radius_transitions(false, false));
    }
}

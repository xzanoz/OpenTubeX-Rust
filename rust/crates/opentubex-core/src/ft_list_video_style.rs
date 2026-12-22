//! Stylesheet geometry of `FtListVideo.scss`
//! (`src/renderer/components/FtListVideo/FtListVideo.scss`): list
//! thumbnails, the SponsorBlock label, tags, and the DeArrow
//! toggle. The shared card layout comes from the `ft-list-item`
//! partial and stays with the caller.
//!
//! Caller boundary: rendering, hover/focus/touch state, theme
//! tokens, and `--content-filter` stay with the caller. No
//! JavaScript unit test covers this stylesheet; tests follow its
//! rules. Preserved quirks: the DeArrow toggle overlaps the title
//! row with negative margins so it never makes the row taller, and
//! mobile thumbnail actions are hidden by this sheet.

pub const THUMBNAIL_ASPECT: (f64, f64) = (16.0, 9.0);
pub const SHORT_ASPECT: (f64, f64) = (2.0, 3.0);
pub const BLUR_PX: f64 = 20.0;
pub const TAG_LINE_MARGIN_TOP_PX: f64 = 3.0;
pub const LABEL_FONT_PX: f64 = 12.0;
pub const LABEL_GAP_PX: f64 = 4.0;
pub const LABEL_MARGIN_PX: f64 = 4.0;
pub const LABEL_PADDING_BLOCK_PX: f64 = 3.0;
pub const LABEL_PADDING_INLINE_PX: f64 = 5.0;
pub const LABEL_WATCHED_MARGIN_TOP_PX: f64 = 28.0;
pub const TAG_FONT_PX: f64 = 11.0;
pub const TAG_LINE_HEIGHT_PX: f64 = 14.0;
pub const TAG_PADDING_BLOCK_PX: f64 = 2.0;
pub const TAG_PADDING_INLINE_PX: f64 = 5.0;
pub const TAG_MARGIN_INLINE_PX: f64 = 2.0;
pub const TAG_BORDER_MIX: f64 = 0.40;
pub const DEARROW_PADDING_PX: f64 = 10.0;
pub const DEARROW_MARGIN_BLOCK_PX: f64 = -10.0;
pub const DEARROW_COARSE_TARGET_PX: f64 = 48.0;
pub const DEARROW_COARSE_MARGIN_BLOCK_PX: f64 = -14.0;
pub const DEARROW_COARSE_MAX_WIDTH_PX: f64 = 680.0;

/// Thumbnail block size from its inline size: 16/9, or 2/3 for a
/// Short in the grid.
pub fn thumbnail_block_px(inline_px: f64, short_grid: bool) -> f64 {
    let (w, h) = if short_grid {
        SHORT_ASPECT
    } else {
        THUMBNAIL_ASPECT
    };
    inline_px * h / w
}

/// Thumbnail fit: DeArrow thumbnails letterbox instead of cropping.
pub fn thumbnail_object_fit(dearrow: bool) -> &'static str {
    if dearrow {
        "contain"
    } else {
        "cover"
    }
}

/// Hover preview opacity: visible only while active and loaded.
pub fn preview_opacity(active: bool, loaded: bool) -> f64 {
    if active && loaded {
        1.0
    } else {
        0.0
    }
}

/// Grab bar shows on hover or focus, always on touch (no hover),
/// but never for a lone draggable item.
pub fn grab_bar_visible(only_child: bool, hover: bool, focus: bool, hover_capable: bool) -> bool {
    !only_child && (hover || focus || !hover_capable)
}

/// SponsorBlock label block margins (start, end): watched videos
/// clear the Watched badge; in the watch playlist the label sits
/// at the bottom and clears badge and external-player button.
pub fn sponsor_label_margins_px(
    watched: bool,
    watch_playlist: bool,
    has_external_player: bool,
) -> (f64, f64) {
    if watch_playlist && (watched || has_external_player) {
        (LABEL_MARGIN_PX, LABEL_WATCHED_MARGIN_TOP_PX)
    } else if watched {
        (LABEL_WATCHED_MARGIN_TOP_PX, LABEL_MARGIN_PX)
    } else {
        (LABEL_MARGIN_PX, LABEL_MARGIN_PX)
    }
}

/// Label maximum inline size inside the thumbnail: `100% - 8px`.
pub fn sponsor_label_max_inline_px(thumbnail_inline_px: f64) -> f64 {
    thumbnail_inline_px - 2.0 * LABEL_MARGIN_PX
}

/// In the watch playlist only the label icon fits; the category
/// text is visually hidden, left to tooltip and screen readers.
pub fn sponsor_label_text_visually_hidden(watch_playlist: bool) -> bool {
    watch_playlist
}

/// Tag inline margin: the first tag in the line drops its start
/// margin so it aligns with the title.
pub fn tag_margin_inline_start_px(first_child: bool) -> f64 {
    if first_child {
        0.0
    } else {
        TAG_MARGIN_INLINE_PX
    }
}

/// DeArrow toggle geometry (margin-block, min target or none):
/// coarse pointers or narrow widths match the kebab touch target.
pub fn dearrow_toggle(coarse_pointer: bool, width_px: f64) -> (f64, Option<f64>) {
    if coarse_pointer || width_px <= DEARROW_COARSE_MAX_WIDTH_PX {
        (
            DEARROW_COARSE_MARGIN_BLOCK_PX,
            Some(DEARROW_COARSE_TARGET_PX),
        )
    } else {
        (DEARROW_MARGIN_BLOCK_PX, None)
    }
}

/// DeArrow toggle opacity and filter: always-visible stays opaque,
/// showing the original title grayscales the icon.
pub fn dearrow_icon_grayscale(disabled: bool, showing_original: bool) -> bool {
    !disabled && showing_original
}

/// Channel resolver button cursor while resolving.
pub fn resolver_cursor(disabled: bool) -> &'static str {
    if disabled {
        "wait"
    } else {
        "pointer"
    }
}

/// Short grid options button stays opaque without hover.
pub fn short_options_opacity(short_grid: bool) -> Option<f64> {
    short_grid.then_some(1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thumbnail_aspect_and_fit() {
        assert_eq!(thumbnail_block_px(320.0, false), 180.0);
        assert_eq!(thumbnail_block_px(200.0, true), 300.0);
        assert_eq!(thumbnail_object_fit(true), "contain");
        assert_eq!(thumbnail_object_fit(false), "cover");
        assert_eq!(preview_opacity(true, true), 1.0);
        assert_eq!(preview_opacity(true, false), 0.0);
    }

    #[test]
    fn grab_bar_rules() {
        assert!(grab_bar_visible(false, true, false, true));
        assert!(grab_bar_visible(false, false, false, false));
        assert!(!grab_bar_visible(false, false, false, true));
        assert!(!grab_bar_visible(true, true, true, false));
    }

    #[test]
    fn sponsor_label_margins_clear_badges() {
        assert_eq!(sponsor_label_margins_px(false, false, false), (4.0, 4.0));
        assert_eq!(sponsor_label_margins_px(true, false, false), (28.0, 4.0));
        assert_eq!(sponsor_label_margins_px(true, true, false), (4.0, 28.0));
        assert_eq!(sponsor_label_margins_px(false, true, true), (4.0, 28.0));
        assert_eq!(sponsor_label_max_inline_px(168.0), 160.0);
        assert!(sponsor_label_text_visually_hidden(true));
    }

    #[test]
    fn tags_and_dearrow_toggle() {
        assert_eq!(tag_margin_inline_start_px(true), 0.0);
        assert_eq!(tag_margin_inline_start_px(false), 2.0);
        assert_eq!(dearrow_toggle(false, 1000.0), (-10.0, None));
        assert_eq!(dearrow_toggle(true, 1000.0), (-14.0, Some(48.0)));
        assert_eq!(dearrow_toggle(false, 680.0), (-14.0, Some(48.0)));
        assert!(dearrow_icon_grayscale(false, true));
        assert!(!dearrow_icon_grayscale(true, true));
        assert_eq!(resolver_cursor(true), "wait");
        assert_eq!(short_options_opacity(true), Some(1.0));
    }
}

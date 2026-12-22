//! The stylesheet geometry of `FtListVideoNumbered.css`
//! (`src/renderer/components/FtListVideoNumbered/FtListVideoNumbered.css`).
//!
//! Caller boundary: Vue rendering, drag handling, and theme tokens
//! stay with the caller. No JavaScript unit test covers this
//! stylesheet, so the tests follow its rules, including the
//! placeholder height that keeps lazy loading from bunching up.

/// `.placeholder` block size in px for unloaded rows.
pub const PLACEHOLDER_BLOCK_PX: f64 = 40.0;
/// `.videoIndexArea` minimum inline size in px.
pub const INDEX_AREA_MIN_INLINE_PX: f64 = 30.0;
/// `.videoIndexIcon` font size in px.
pub const INDEX_ICON_FONT_PX: f64 = 14.0;
/// `.downloadAvailableIcon` font size in px.
pub const DOWNLOAD_ICON_FONT_PX: f64 = 11.0;
/// `.downloadAvailableIcon` block-start margin in px.
pub const DOWNLOAD_ICON_MARGIN_BLOCK_START_PX: f64 = 4.0;

/// Whether the grab bar shows: only in a draggable list that is not
/// the only child (`.draggable:not(.draggable:only-child) .grabBar`
/// sets `display: revert`; otherwise `display: none`).
pub fn grab_bar_visible(draggable: bool, only_child: bool) -> bool {
    draggable && !only_child
}

/// Whether the index area is a centered grid (draggable, not only
/// child) rather than the plain or flex-column layout.
pub fn index_area_is_grid(draggable: bool, only_child: bool) -> bool {
    draggable && !only_child
}

/// Index area inline size: the minimum, or the content when wider.
pub fn index_area_inline_px(content_inline_px: f64) -> f64 {
    content_inline_px.max(INDEX_AREA_MIN_INLINE_PX)
}

/// Block extent of index icon plus download icon and its margin.
pub fn index_icons_block_px(download_available: bool) -> f64 {
    if download_available {
        INDEX_ICON_FONT_PX + DOWNLOAD_ICON_MARGIN_BLOCK_START_PX + DOWNLOAD_ICON_FONT_PX
    } else {
        INDEX_ICON_FONT_PX
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grab_bar_needs_draggable_siblings() {
        assert!(grab_bar_visible(true, false));
        assert!(!grab_bar_visible(true, true));
        assert!(!grab_bar_visible(false, false));
        assert_eq!(
            index_area_is_grid(true, false),
            grab_bar_visible(true, false)
        );
    }

    #[test]
    fn index_area_and_icons_measure() {
        assert_eq!(index_area_inline_px(10.0), 30.0);
        assert_eq!(index_area_inline_px(44.0), 44.0);
        assert_eq!(index_icons_block_px(false), 14.0);
        assert_eq!(index_icons_block_px(true), 29.0);
        assert_eq!(PLACEHOLDER_BLOCK_PX, 40.0);
    }
}

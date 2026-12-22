//! Stylesheet rules of
//! `src/renderer/components/FtPlaylistSelector/FtPlaylistSelector.scss`,
//! the playlist tile in the add-to-playlist prompt.
//!
//! Caller boundary: Vue rendering, playlist data, hover, selected
//! and disabled (`tabindex="-1"`) state, and theme custom
//! properties stay with the caller. No JavaScript unit test covers
//! this stylesheet, so the tests follow its rules. Preserved
//! quirks: `.selected` first joins the hover `color-mix` rule and
//! then overrides it with the selected-container color, and the
//! pressed radius shrink is skipped for disabled tiles.

/// Tile padding on every side.
pub const PADDING_PX: f64 = 6.0;
/// Primary share mixed into the secondary card background on
/// hover (and, before its override, when selected).
pub const HOVER_PRIMARY_MIX: f64 = 0.16;
/// Thumbnail opacity while hovered or selected.
pub const ACTIVE_THUMBNAIL_OPACITY: f64 = 0.3;
/// Blur radius of a blurred thumbnail image.
pub const THUMBNAIL_BLUR_PX: f64 = 20.0;
/// Grid tile inline size, minimum block size, and extra bottom
/// padding.
pub const GRID_INLINE_PX: f64 = 245.0;
pub const GRID_MIN_BLOCK_PX: f64 = 230.0;
pub const GRID_PADDING_BLOCK_END_PX: f64 = 20.0;
/// Gap between a grid thumbnail and the info below it.
pub const GRID_THUMBNAIL_MARGIN_BLOCK_END_PX: f64 = 12.0;
/// List row gap and its fixed thumbnail inline size.
pub const LIST_GAP_PX: f64 = 12.0;
pub const LIST_THUMBNAIL_INLINE_PX: f64 = 112.0;
/// Lines a list title may take before it is clipped.
pub const LIST_TITLE_LINE_CLAMP: u32 = 2;
/// Margin above the video presence count.
pub const PRESENCE_MARGIN_BLOCK_START_PX: f64 = 4.0;

/// Selected icon font size: large on grid tiles, small in list
/// rows.
pub fn selected_icon_font_px(list: bool) -> f64 {
    if list {
        28.0
    } else {
        50.0
    }
}

/// Selected icon inset from the 50% point: half its font size
/// back toward the start, on both axes.
pub fn selected_icon_inset_offset_px(list: bool) -> f64 {
    -selected_icon_font_px(list) / 2.0
}

/// Primary share of the tile background when it is a `color-mix`:
/// hover only, because a selected tile's later rule replaces the
/// mix with the selected-container color outright.
pub fn background_primary_mix(hover: bool, selected: bool) -> Option<f64> {
    (hover && !selected).then_some(HOVER_PRIMARY_MIX)
}

/// Thumbnail opacity: dimmed while hovered or selected.
pub fn thumbnail_opacity(hover: bool, selected: bool) -> f64 {
    if hover || selected {
        ACTIVE_THUMBNAIL_OPACITY
    } else {
        1.0
    }
}

/// Tile corner radius token: medium while pressed, unless the
/// tile is disabled (`tabindex="-1"`); large otherwise.
pub fn radius_token(active: bool, disabled: bool) -> &'static str {
    if active && !disabled {
        "--shape-corner-medium"
    } else {
        "--shape-corner-large"
    }
}

/// Video count badge inline size and font size, grid then list.
pub fn video_count_inline_px(list: bool) -> f64 {
    if list {
        36.0
    } else {
        60.0
    }
}

pub fn video_count_font_px(list: bool) -> f64 {
    if list {
        13.0
    } else {
        20.0
    }
}

/// Title font size: grid tiles largest, list rows smallest, the
/// base rule in between.
pub fn title_font_px(grid: bool, list: bool) -> f64 {
    if grid {
        22.0
    } else if list {
        16.0
    } else {
        20.0
    }
}

/// Video presence count font size in list rows; the base rule
/// sets none, so it inherits outside list rows.
pub fn presence_font_px(list: bool) -> Option<f64> {
    list.then_some(13.0)
}

/// Thumbnail block size from its inline size at `aspect-ratio:
/// 16/9`, in both grid and list layouts.
pub fn thumbnail_block_px(inline_px: f64) -> f64 {
    inline_px * 9.0 / 16.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selected_icon_centers_at_half_its_size() {
        assert_eq!(selected_icon_font_px(false), 50.0);
        assert_eq!(selected_icon_inset_offset_px(false), -25.0);
        assert_eq!(selected_icon_font_px(true), 28.0);
        assert_eq!(selected_icon_inset_offset_px(true), -14.0);
    }

    #[test]
    fn selected_overrides_the_hover_mix() {
        assert_eq!(background_primary_mix(true, false), Some(0.16));
        assert_eq!(background_primary_mix(true, true), None);
        assert_eq!(background_primary_mix(false, true), None);
        assert_eq!(background_primary_mix(false, false), None);
    }

    #[test]
    fn thumbnail_dims_on_hover_or_selection() {
        assert_eq!(thumbnail_opacity(true, false), 0.3);
        assert_eq!(thumbnail_opacity(false, true), 0.3);
        assert_eq!(thumbnail_opacity(false, false), 1.0);
    }

    #[test]
    fn pressed_radius_skips_disabled_tiles() {
        assert_eq!(radius_token(true, false), "--shape-corner-medium");
        assert_eq!(radius_token(true, true), "--shape-corner-large");
        assert_eq!(radius_token(false, false), "--shape-corner-large");
    }

    #[test]
    fn list_rows_shrink_badge_and_title() {
        assert_eq!(video_count_inline_px(false), 60.0);
        assert_eq!(video_count_font_px(false), 20.0);
        assert_eq!(video_count_inline_px(true), 36.0);
        assert_eq!(video_count_font_px(true), 13.0);
        assert_eq!(title_font_px(true, false), 22.0);
        assert_eq!(title_font_px(false, true), 16.0);
        assert_eq!(title_font_px(false, false), 20.0);
        assert_eq!(presence_font_px(true), Some(13.0));
        assert_eq!(presence_font_px(false), None);
    }

    #[test]
    fn thumbnails_keep_sixteen_by_nine() {
        assert_eq!(thumbnail_block_px(112.0), 63.0);
        assert_eq!(thumbnail_block_px(245.0), 137.8125);
    }
}

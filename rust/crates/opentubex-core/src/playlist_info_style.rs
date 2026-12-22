//! Stylesheet geometry of `PlaylistInfo.scss`
//! (`src/renderer/components/PlaylistInfo/PlaylistInfo.scss`): the
//! playlist header in its base and top-bar layouts, the edit form,
//! and the channel row.
//!
//! Caller boundary: rendering, playlist data, theme tokens, and
//! `--playlist-label-outset` stay with the caller. No JavaScript
//! unit test covers this stylesheet; tests follow its rules.
//! Preserved quirks: the title cap below 850px subtracts doubled
//! router margins and padding from 95vi, and the top bar hides the
//! thumbnail and separator outright.

pub const STATS_FONT_PX: f64 = 15.0;
pub const CHANNEL_FONT_PX: f64 = 15.0;
pub const CHANNEL_ROW_BLOCK_PX: f64 = 40.0;
pub const CHANNEL_THUMBNAIL_PX: f64 = 40.0;
pub const CHANNEL_GAP_PX: f64 = 8.0;
pub const BLUR_PX: f64 = 20.0;
pub const THUMBNAIL_HIDE_MAX_WIDTH_PX: f64 = 800.0;
pub const TITLE_CAP_MAX_WIDTH_PX: f64 = 850.0;
pub const DESCRIPTION_NARROW_MAX_WIDTH_PX: f64 = 500.0;
pub const DESCRIPTION_MAX_BLOCK_VB: f64 = 20.0;
pub const DESCRIPTION_NARROW_MAX_BLOCK_VB: f64 = 10.0;
pub const EDIT_GAP_BLOCK_PX: f64 = 16.0;
pub const EDIT_GAP_INLINE_PX: f64 = 32.0;
pub const EDIT_FIELDS_FLEX_BASIS_PX: f64 = 420.0;
pub const EDIT_FIELDS_GAP_PX: f64 = 12.0;
pub const DEFAULT_LABEL_OUTSET_PX: f64 = 7.0;
pub const OPTIONS_GAP_PX: f64 = 8.0;
pub const SEPARATOR_MARGIN_BLOCK_PX: f64 = 16.0;
pub const TOP_BAR_TEXT_MAX_INLINE_PX: f64 = 750.0;
pub const DROPDOWN_AUTO_MAX_WIDTH_PX: f64 = 1250.0;

/// Thumbnail image block size at 16/9; it hides at or below 800px.
pub fn thumbnail_block_px(inline_px: f64) -> f64 {
    inline_px * 9.0 / 16.0
}

pub fn thumbnail_image_visible(width_px: f64) -> bool {
    width_px > THUMBNAIL_HIDE_MAX_WIDTH_PX
}

/// Title maximum inline size at or below 850px: `95vi - 32px -
/// 20px` (doubled router margins and info padding); uncapped above.
pub fn title_max_inline_px(width_px: f64, viewport_inline_px: f64) -> Option<f64> {
    (width_px <= TITLE_CAP_MAX_WIDTH_PX).then_some(0.95 * viewport_inline_px - 32.0 - 20.0)
}

/// Description maximum block size in vb: 20, halved at or below
/// 500px and in the top bar.
pub fn description_max_block_vb(width_px: f64, top_bar: bool) -> f64 {
    if top_bar || width_px <= DESCRIPTION_NARROW_MAX_WIDTH_PX {
        DESCRIPTION_NARROW_MAX_BLOCK_VB
    } else {
        DESCRIPTION_MAX_BLOCK_VB
    }
}

/// Description maximum block size in px for a viewport block size.
pub fn description_max_block_px(width_px: f64, top_bar: bool, viewport_block_px: f64) -> f64 {
    description_max_block_vb(width_px, top_bar) / 100.0 * viewport_block_px
}

/// Edit form top padding: `--playlist-label-outset`, default 7px,
/// so floating labels are not clipped.
pub fn edit_form_padding_top_px(label_outset_px: Option<f64>) -> f64 {
    label_outset_px.unwrap_or(DEFAULT_LABEL_OUTSET_PX)
}

/// Search row top margin: 8px plain, 16px plus the label outset
/// in the base and top-bar layouts.
pub fn search_row_margin_top_px(layout: bool, label_outset_px: Option<f64>) -> f64 {
    if layout {
        16.0 + label_outset_px.unwrap_or(0.0)
    } else {
        8.0
    }
}

/// Options justification: end by default, centered in base layout.
pub fn options_justify(base: bool) -> &'static str {
    if base {
        "center"
    } else {
        "flex-end"
    }
}

/// Top bar hides the thumbnail and separator.
pub fn top_bar_part_visible(part: &str) -> bool {
    !matches!(part, "thumbnail" | "separator")
}

/// Top-bar title and description inline size: full, capped 750px.
pub fn top_bar_text_inline_px(container_inline_px: f64) -> f64 {
    container_inline_px.min(TOP_BAR_TEXT_MAX_INLINE_PX)
}

/// Top-bar options wrapper grid column: second, or spanning all
/// columns when it is the only child.
pub fn top_bar_options_column(only_child: bool) -> &'static str {
    if only_child {
        "1 / -1"
    } else {
        "2"
    }
}

/// Top-bar channel/share grid: `minmax(0, 1fr) auto minmax(0, 1fr)`,
/// so the middle stays centered; side column width for a container
/// and middle content size.
pub fn top_bar_share_side_px(container_inline_px: f64, middle_px: f64) -> f64 {
    ((container_inline_px - middle_px) / 2.0).max(0.0)
}

/// Share dropdown inline inset goes auto at or below 1250px so it
/// cannot overflow the viewport edge.
pub fn share_dropdown_inset_auto(width_px: f64) -> bool {
    width_px <= DROPDOWN_AUTO_MAX_WIDTH_PX
}

/// Removal-threshold options indent under their switch.
pub const REMOVAL_OPTIONS_INDENT_PX: f64 = 24.0;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thumbnail_and_title_breakpoints() {
        assert_eq!(thumbnail_block_px(320.0), 180.0);
        assert!(!thumbnail_image_visible(800.0));
        assert!(thumbnail_image_visible(801.0));
        assert_eq!(title_max_inline_px(850.0, 800.0), Some(708.0));
        assert_eq!(title_max_inline_px(851.0, 800.0), None);
    }

    #[test]
    fn description_caps_by_width_and_layout() {
        assert_eq!(description_max_block_vb(1000.0, false), 20.0);
        assert_eq!(description_max_block_vb(500.0, false), 10.0);
        assert_eq!(description_max_block_vb(1000.0, true), 10.0);
        assert_eq!(description_max_block_px(1000.0, false, 900.0), 180.0);
    }

    #[test]
    fn edit_and_search_spacing() {
        assert_eq!(edit_form_padding_top_px(None), 7.0);
        assert_eq!(edit_form_padding_top_px(Some(9.0)), 9.0);
        assert_eq!(search_row_margin_top_px(false, None), 8.0);
        assert_eq!(search_row_margin_top_px(true, Some(7.0)), 23.0);
        assert_eq!(options_justify(true), "center");
        assert_eq!(options_justify(false), "flex-end");
    }

    #[test]
    fn top_bar_layout() {
        assert!(!top_bar_part_visible("thumbnail"));
        assert!(!top_bar_part_visible("separator"));
        assert!(top_bar_part_visible("stats"));
        assert_eq!(top_bar_text_inline_px(900.0), 750.0);
        assert_eq!(top_bar_text_inline_px(600.0), 600.0);
        assert_eq!(top_bar_options_column(true), "1 / -1");
        assert_eq!(top_bar_options_column(false), "2");
        assert_eq!(top_bar_share_side_px(900.0, 300.0), 300.0);
        assert_eq!(top_bar_share_side_px(200.0, 300.0), 0.0);
        assert!(share_dropdown_inset_auto(1250.0));
        assert!(!share_dropdown_inset_auto(1251.0));
    }
}

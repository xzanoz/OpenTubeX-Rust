//! The stylesheet geometry of `Channel.css`
//! (`src/renderer/views/Channel/Channel.css`), the channel page:
//! its card, sort and search controls, filter chips, and the
//! next-page button.
//!
//! Caller boundary: Vue rendering, channel data, which controls
//! exist, and the theme custom properties (`--accent-color`,
//! `--border-color`, `--form-control-height`, `--motion-fast-*`,
//! `--primary-color`, `--primary-text-color`, `--search-bar-color`,
//! `--search-bar-blur`, `--selected-container-color`,
//! `--on-selected-container-color`, `--shape-corner-*`,
//! `--ui-density`, `--ui-roundness`) stay with the caller. There
//! is no JavaScript unit test for this stylesheet, so the tests
//! below follow its rules. Preserved quirks: the sort label space
//! grows from 7px to 8px for coarse pointers or narrow widths,
//! and the next-page radius is half its height, not full, so the
//! press morph is smooth.

/// Card cap as a share of the viewport inline size: `92dvi`.
pub const CARD_MAX_VIEWPORT_SHARE: f64 = 0.92;
/// Card block-end margin.
pub const CARD_MARGIN_BLOCK_END_PX: f64 = 20.0;
/// Content and error block-start margin, dropped for content at
/// or below 800px.
pub const CONTENT_MARGIN_BLOCK_START_PX: f64 = 10.0;
/// Sort label space, and its coarse-pointer or narrow value.
pub const SORT_LABEL_SPACE_PX: f64 = 7.0;
pub const SORT_LABEL_SPACE_COARSE_PX: f64 = 8.0;
/// Select row gap and block-end margin.
pub const SELECT_GAP_PX: f64 = 10.0;
pub const SELECT_MARGIN_BLOCK_END_PX: f64 = 10.0;
/// Search controls gaps: 12px rows, 16px columns.
pub const SEARCH_ROW_GAP_PX: f64 = 12.0;
pub const SEARCH_COLUMN_GAP_PX: f64 = 16.0;
/// Filter chips gap, padding, and border.
pub const FILTER_GAP_PX: f64 = 8.0;
pub const FILTER_PADDING_BLOCK_PX: f64 = 7.0;
pub const FILTER_PADDING_INLINE_PX: f64 = 14.0;
pub const FILTER_BORDER_PX: f64 = 1.0;
/// Sort select flex basis in the search controls.
pub const SEARCH_SORT_BASIS_PX: f64 = 200.0;
/// Loading list block-start margin.
pub const LOADING_MARGIN_BLOCK_START_PX: f64 = 200.0;
/// Home panel enter animation: 300ms, rising 10px.
pub const HOME_ENTER_MS: f64 = 300.0;
pub const HOME_ENTER_RISE_PX: f64 = 10.0;
/// Next-page button block size and radius before roundness.
pub const NEXT_PAGE_BLOCK_PX: f64 = 45.0;
pub const NEXT_PAGE_RADIUS_PX: f64 = 22.5;
/// Primary-text share mixed into the next-page hover fill.
pub const NEXT_PAGE_HOVER_MIX: f64 = 0.08;
/// Channel list search flex basis and cap.
pub const LIST_SEARCH_BASIS_PX: f64 = 280.0;
pub const LIST_SEARCH_MAX_PX: f64 = 340.0;
/// Saved-channel notice spacing before `--ui-density` scales it.
pub const SAVED_NOTICE_SPACING_PX: f64 = 16.0;

/// The card's inline size: full container width capped at 92dvi;
/// at or below 680px the cap lifts and the card fills the page.
pub fn card_inline_px(container_inline_px: f64, viewport_inline_px: f64, width_px: f64) -> f64 {
    if width_px <= 680.0 {
        container_inline_px
    } else {
        container_inline_px.min(CARD_MAX_VIEWPORT_SHARE * viewport_inline_px)
    }
}

/// The status card fill: `92dvi`, or the full card at or below
/// 680px.
pub fn status_card_fill_px(card_inline_px: f64, viewport_inline_px: f64, width_px: f64) -> f64 {
    if width_px <= 680.0 {
        card_inline_px
    } else {
        CARD_MAX_VIEWPORT_SHARE * viewport_inline_px
    }
}

/// The sort label space: 8px for a coarse pointer or at or below
/// 680px, 7px otherwise.
pub fn sort_label_space_px(coarse_pointer: bool, width_px: f64) -> f64 {
    if coarse_pointer || width_px <= 680.0 {
        SORT_LABEL_SPACE_COARSE_PX
    } else {
        SORT_LABEL_SPACE_PX
    }
}

/// The content block-start margin: 10px, or 0 at or below 800px.
pub fn content_margin_block_start_px(width_px: f64) -> f64 {
    if width_px <= 800.0 {
        0.0
    } else {
        CONTENT_MARGIN_BLOCK_START_PX
    }
}

/// The select row button's block margins: 0 and 9px alone, or the
/// label space and 0 beside a select, so the visible controls
/// share a center.
pub fn select_button_margins_px(has_select: bool, label_space_px: f64) -> (f64, f64) {
    if has_select {
        (label_space_px, 0.0)
    } else {
        (0.0, 9.0)
    }
}

/// Whether the select row renders at all: an empty row is hidden.
pub fn select_container_visible(child_count: u32) -> bool {
    child_count > 0
}

/// The view-all button's max inline size: `calc(100% - 10px)`.
pub fn view_all_max_inline_px(container_inline_px: f64) -> f64 {
    container_inline_px - SELECT_GAP_PX
}

/// A filter chip's block size around its text line: both paddings
/// and both borders.
pub fn filter_chip_block_px(line_px: f64) -> f64 {
    line_px + 2.0 * FILTER_PADDING_BLOCK_PX + 2.0 * FILTER_BORDER_PX
}

/// A filter chip's corner radius token: extra-small while pressed,
/// small otherwise.
pub fn filter_radius_token(active: bool) -> &'static str {
    if active {
        "--shape-corner-extra-small"
    } else {
        "--shape-corner-small"
    }
}

/// A filter chip's border color token: the selected container when
/// selected, the primary color on hover or focus, the border
/// color otherwise.
pub fn filter_border_token(selected: bool, hover_or_focus: bool) -> &'static str {
    if selected {
        "--selected-container-color"
    } else if hover_or_focus {
        "--primary-color"
    } else {
        "--border-color"
    }
}

/// The home panel's enter offset at an animation progress: rises
/// from 10px below to rest, fading in alongside.
pub fn home_enter_translate_px(progress: f64) -> f64 {
    HOME_ENTER_RISE_PX * (1.0 - progress.clamp(0.0, 1.0))
}

/// The next-page button's corner radius: half its height scaled
/// by roundness, or the medium token while pressed.
pub fn next_page_radius_px(active: bool, ui_roundness: f64) -> Option<f64> {
    if active {
        None
    } else {
        Some(NEXT_PAGE_RADIUS_PX * ui_roundness)
    }
}

/// The channel list search's max inline size: 340px, or uncapped
/// at or below 800px where it fills the row.
pub fn list_search_max_inline_px(width_px: f64) -> Option<f64> {
    if width_px <= 800.0 {
        None
    } else {
        Some(LIST_SEARCH_MAX_PX)
    }
}

/// The saved-channel notice's block-start padding:
/// `calc(16px * var(--ui-density))`, padding rather than margin so
/// it cannot escape the card's zero padding.
pub fn saved_notice_padding_block_start_px(ui_density: f64) -> f64 {
    SAVED_NOTICE_SPACING_PX * ui_density
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn card_caps_at_92dvi_until_680() {
        assert_eq!(card_inline_px(1200.0, 1000.0, 1000.0), 920.0);
        assert_eq!(card_inline_px(800.0, 1000.0, 1000.0), 800.0);
        assert_eq!(card_inline_px(1200.0, 1000.0, 680.0), 1200.0);
        assert_eq!(status_card_fill_px(600.0, 1000.0, 1000.0), 920.0);
        assert_eq!(status_card_fill_px(600.0, 1000.0, 680.0), 600.0);
    }

    #[test]
    fn label_space_and_content_margin_follow_breakpoints() {
        assert_eq!(sort_label_space_px(false, 1000.0), 7.0);
        assert_eq!(sort_label_space_px(true, 1000.0), 8.0);
        assert_eq!(sort_label_space_px(false, 680.0), 8.0);
        assert_eq!(content_margin_block_start_px(801.0), 10.0);
        assert_eq!(content_margin_block_start_px(800.0), 0.0);
    }

    #[test]
    fn select_row_rules() {
        assert_eq!(select_button_margins_px(false, 7.0), (0.0, 9.0));
        assert_eq!(select_button_margins_px(true, 7.0), (7.0, 0.0));
        assert!(!select_container_visible(0));
        assert!(select_container_visible(2));
        assert_eq!(view_all_max_inline_px(500.0), 490.0);
    }

    #[test]
    fn filter_chip_geometry_and_states() {
        assert_eq!(filter_chip_block_px(20.0), 36.0);
        assert_eq!(filter_radius_token(true), "--shape-corner-extra-small");
        assert_eq!(filter_radius_token(false), "--shape-corner-small");
        assert_eq!(
            filter_border_token(true, true),
            "--selected-container-color"
        );
        assert_eq!(filter_border_token(false, true), "--primary-color");
        assert_eq!(filter_border_token(false, false), "--border-color");
    }

    #[test]
    fn home_enter_and_next_page() {
        assert_eq!(home_enter_translate_px(0.0), 10.0);
        assert_eq!(home_enter_translate_px(0.5), 5.0);
        assert_eq!(home_enter_translate_px(2.0), 0.0);
        assert_eq!(next_page_radius_px(false, 1.0), Some(22.5));
        assert_eq!(next_page_radius_px(true, 1.0), None);
    }

    #[test]
    fn list_search_and_saved_notice() {
        assert_eq!(list_search_max_inline_px(801.0), Some(340.0));
        assert_eq!(list_search_max_inline_px(800.0), None);
        assert_eq!(saved_notice_padding_block_start_px(0.5), 8.0);
    }
}

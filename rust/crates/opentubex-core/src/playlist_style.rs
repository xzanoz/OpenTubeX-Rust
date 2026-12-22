//! The stylesheet geometry of `Playlist.scss`
//! (`src/renderer/views/Playlist/Playlist.scss`), the playlist
//! page in grid and list layouts: info card, items, sort row.
//!
//! Caller boundary: Vue rendering, drag reorder, the compact
//! list row partial, and theme custom properties
//! (`--top-nav-sticky-offset`, `--thumbnail-list-size`, colors,
//! shape corners) stay with the caller. There is no JavaScript
//! unit test for this stylesheet, so the tests below follow its
//! rules. Preserved quirks: the info card sits at z-index 1 so
//! prompts stay above entries but below search suggestions,
//! jumping to 200 while a prompt is open, and item transitions
//! slide from the inline start so the page cannot scroll
//! sideways during the move.

/// Alert box padding: 24px inline start, 8px elsewhere; its
/// round button pads 10px with a 1em icon.
pub const ALERT_PADDING_INLINE_START_PX: f64 = 24.0;
pub const ALERT_PADDING_PX: f64 = 8.0;
pub const ALERT_BUTTON_PADDING_PX: f64 = 10.0;
/// Gap between blocks of the items card.
pub const ITEMS_CARD_GAP_PX: f64 = 10.0;
/// Info card stacking: 1 normally, 200 with a prompt open, 3 in
/// grid layout above the video progress bar.
pub const INFO_Z_INDEX: i32 = 1;
pub const INFO_PROMPT_Z_INDEX: i32 = 200;
pub const INFO_GRID_Z_INDEX: i32 = 3;

/// Floating field label outset above its outline; larger with a
/// coarse pointer or narrow viewport.
pub const LABEL_OUTSET_PX: f64 = 7.0;
pub const LABEL_OUTSET_COARSE_PX: f64 = 9.0;
pub const COARSE_MAX_WIDTH_PX: f64 = 680.0;

/// Grid layout: info and items span the width up to 92% of the
/// viewport inline size, info margin-block-end 16px, items
/// margin-block-end 60px, info padding 10px block / 16px
/// inline inside 16px card padding; an alert adds 16px top
/// padding to the items card.
pub const GRID_MAX_INLINE_DVI_SHARE: f64 = 0.92;
pub const GRID_INFO_MARGIN_BLOCK_END_PX: f64 = 16.0;
pub const GRID_ITEMS_MARGIN_BLOCK_END_PX: f64 = 60.0;
pub const GRID_INFO_PADDING_BLOCK_PX: f64 = 10.0;
pub const GRID_INFO_PADDING_INLINE_PX: f64 = 16.0;
pub const GRID_CARD_PADDING_INLINE_PX: f64 = 16.0;
pub const GRID_ALERT_PADDING_BLOCK_START_PX: f64 = 16.0;

/// List layout: 1em gap, info column 30% wide and viewport
/// block minus sticky offset, bottom inset, and 40px tall,
/// stuck 4px below the offset; info and items pad 10px.
pub const LIST_GAP_EM: f64 = 1.0;
pub const LIST_INFO_INLINE_SHARE: f64 = 0.30;
pub const LIST_INFO_BLOCK_INSET_PX: f64 = 40.0;
pub const LIST_INFO_STICKY_EXTRA_PX: f64 = 4.0;
pub const LIST_PADDING_PX: f64 = 10.0;

/// Gap between playlist items.
pub const ITEMS_GAP_PX: f64 = 8.0;
/// Item grid: 40px reorder handle column plus the row, 8px
/// column gap; at or below 680px a 44px handle and 4px gap.
/// Non-draggable items drop the handle column.
pub const ITEM_HANDLE_COLUMN_PX: f64 = 40.0;
pub const ITEM_COLUMN_GAP_PX: f64 = 8.0;
pub const ITEM_HANDLE_COLUMN_NARROW_PX: f64 = 44.0;
pub const ITEM_COLUMN_GAP_NARROW_PX: f64 = 4.0;
/// List thumbnail inline size: 0.6 of the list thumbnail size
/// (336px default), 12px inline-end margin, 16/9 image.
pub const THUMBNAIL_LIST_SHARE: f64 = 0.6;
pub const THUMBNAIL_LIST_DEFAULT_PX: f64 = 336.0;
pub const THUMBNAIL_MARGIN_INLINE_END_PX: f64 = 12.0;
/// Watched label on the thumbnail: 12px, 4px margins, at most
/// thumbnail width minus 4px. SponsorBlock label: 4px margin,
/// at most width minus 8px; below a 140px thumbnail only its
/// icon stays (tightened to 2px margin / 3px padding beside an
/// external player button without hover).
pub const WATCHED_FONT_PX: f64 = 12.0;
pub const THUMBNAIL_LABEL_MARGIN_PX: f64 = 4.0;
pub const SPONSOR_LABEL_TEXT_MIN_THUMBNAIL_PX: f64 = 140.0;
pub const SPONSOR_LABEL_TIGHT_MARGIN_INLINE_PX: f64 = 2.0;
pub const SPONSOR_LABEL_TIGHT_PADDING_INLINE_PX: f64 = 3.0;
/// Thumbnail action icons: 4px gap and margin, at most width
/// minus 8px, 3px button padding.
pub const THUMBNAIL_ICONS_GAP_PX: f64 = 4.0;
pub const THUMBNAIL_ICON_BUTTON_PADDING_PX: f64 = 3.0;

/// Item move/enter/leave transition: 0.2s opacity and transform,
/// entering from -10% inline (times directionality).
pub const ITEM_TRANSITION_S: f64 = 0.2;
pub const ITEM_ENTER_SHIFT_SHARE: f64 = -0.10;
/// Load-next wrapper maximum block size, about a button tall.
pub const LOAD_NEXT_MAX_BLOCK_VB_SHARE: f64 = 0.07;

/// Sort row: gaps 4px/12px, 20px inline-end margin, block-end
/// margin 10px (17px in list layout, where the card padding
/// adds to the label space). Status gap 8px, 20px inline-start
/// margin, 0.9em text.
pub const SORT_GAP_ROW_PX: f64 = 4.0;
pub const SORT_GAP_COLUMN_PX: f64 = 12.0;
pub const SORT_MARGIN_INLINE_END_PX: f64 = 20.0;
pub const SORT_MARGIN_BLOCK_END_PX: f64 = 10.0;
pub const SORT_MARGIN_BLOCK_END_LIST_PX: f64 = 17.0;
pub const SORT_STATUS_GAP_PX: f64 = 8.0;
pub const SORT_STATUS_MARGIN_INLINE_START_PX: f64 = 20.0;
pub const SORT_STATUS_FONT_EM: f64 = 0.9;
/// At or below 800px a season select shares the row evenly with
/// the sort select and the status takes its own line.
pub const SORT_SHARE_MAX_WIDTH_PX: f64 = 800.0;
/// At or below 850px the layout stacks: item block padding 4px,
/// items margin-block-start 2px, sort row block margin 16px
/// plus the label outset above and 0 below, status margin 4px.
pub const STACK_MAX_WIDTH_PX: f64 = 850.0;
pub const STACK_ITEM_PADDING_BLOCK_PX: f64 = 4.0;
pub const STACK_ITEMS_MARGIN_BLOCK_START_PX: f64 = 2.0;
pub const STACK_SORT_MARGIN_BASE_PX: f64 = 16.0;
pub const STACK_SORT_STATUS_MARGIN_INLINE_START_PX: f64 = 4.0;
/// Pagination error block margin.
pub const PAGINATION_ERROR_MARGIN_BLOCK_PX: f64 = 12.0;

/// Floating label outset for the pointer/viewport combination.
pub fn label_outset_px(viewport_width_px: f64, any_pointer_coarse: bool) -> f64 {
    if any_pointer_coarse || viewport_width_px <= COARSE_MAX_WIDTH_PX {
        LABEL_OUTSET_COARSE_PX
    } else {
        LABEL_OUTSET_PX
    }
}

/// Grid layout maximum inline size for a viewport inline size.
pub fn grid_max_inline_px(viewport_inline_px: f64) -> f64 {
    viewport_inline_px * GRID_MAX_INLINE_DVI_SHARE
}

/// List layout info column inline size and block size.
pub fn list_info_inline_px(container_inline_px: f64) -> f64 {
    container_inline_px * LIST_INFO_INLINE_SHARE
}

pub fn list_info_block_px(
    viewport_block_px: f64,
    sticky_offset_px: f64,
    bottom_inset_px: f64,
) -> f64 {
    viewport_block_px - sticky_offset_px - bottom_inset_px - LIST_INFO_BLOCK_INSET_PX
}

/// Item `(handle column, column gap)` at a viewport width;
/// non-draggable items have no handle column.
pub fn item_columns_px(viewport_width_px: f64, draggable: bool) -> (f64, f64) {
    if !draggable {
        (0.0, ITEM_COLUMN_GAP_PX)
    } else if viewport_width_px <= COARSE_MAX_WIDTH_PX {
        (ITEM_HANDLE_COLUMN_NARROW_PX, ITEM_COLUMN_GAP_NARROW_PX)
    } else {
        (ITEM_HANDLE_COLUMN_PX, ITEM_COLUMN_GAP_PX)
    }
}

/// List thumbnail inline size for a list thumbnail size token.
pub fn thumbnail_inline_px(thumbnail_list_size_px: f64) -> f64 {
    thumbnail_list_size_px * THUMBNAIL_LIST_SHARE
}

/// Whether the SponsorBlock label text shows at a thumbnail
/// width; below 140px only the icon fits beside the duration.
pub fn sponsor_label_text_visible(thumbnail_inline_px: f64) -> bool {
    thumbnail_inline_px >= SPONSOR_LABEL_TEXT_MIN_THUMBNAIL_PX
}

/// Whether sort and season selects share one row evenly.
pub fn sort_selects_share_row(viewport_width_px: f64, has_season_select: bool) -> bool {
    has_season_select && viewport_width_px <= SORT_SHARE_MAX_WIDTH_PX
}

/// Stacked sort row block-start margin: 16px plus label outset.
pub fn stack_sort_margin_block_start_px(label_outset_px: f64) -> f64 {
    STACK_SORT_MARGIN_BASE_PX + label_outset_px
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn label_outset_grows_coarse_or_narrow() {
        assert_eq!(label_outset_px(1200.0, false), 7.0);
        assert_eq!(label_outset_px(680.0, false), 9.0);
        assert_eq!(label_outset_px(1200.0, true), 9.0);
        assert_eq!(stack_sort_margin_block_start_px(9.0), 25.0);
    }

    #[test]
    fn grid_and_list_sizes() {
        assert_eq!(grid_max_inline_px(1000.0), 920.0);
        assert_eq!(list_info_inline_px(1000.0), 300.0);
        assert_eq!(list_info_block_px(900.0, 60.0, 0.0), 800.0);
        assert_eq!(list_info_block_px(900.0, 60.0, 56.0), 744.0);
    }

    #[test]
    fn item_columns_follow_width_and_draggable() {
        assert_eq!(item_columns_px(1200.0, true), (40.0, 8.0));
        assert_eq!(item_columns_px(680.0, true), (44.0, 4.0));
        assert_eq!(item_columns_px(680.0, false), (0.0, 8.0));
    }

    #[test]
    fn thumbnail_and_sponsor_label() {
        assert_eq!(thumbnail_inline_px(THUMBNAIL_LIST_DEFAULT_PX), 201.6);
        assert!(sponsor_label_text_visible(140.0));
        assert!(!sponsor_label_text_visible(139.0));
        assert!(sort_selects_share_row(800.0, true));
        assert!(!sort_selects_share_row(801.0, true));
        assert!(!sort_selects_share_row(800.0, false));
    }
}

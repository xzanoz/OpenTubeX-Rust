//! The stylesheet geometry of `TabBar.css`
//! (`src/renderer/components/TabBar/TabBar.css`), the tab strip in
//! its top, bottom, and vertical layouts: group headers and their
//! lines, the strip buttons, the resize handle, and the custom
//! title bar insets.
//!
//! Caller boundary: Vue rendering, tab and group state, drag and
//! scroll handling, overlay scrollbars, and the theme custom
//! properties (`--tab-bar-color`, `--tab-group-color`,
//! `--inactive-tab-color`, `--card-bg-color`, `--border-color`,
//! `--shape-corner-large`, `--shape-corner-small`,
//! `--ui-roundness`, the motion tokens, and the size variables
//! named below) stay with the caller. There is no JavaScript unit
//! test for this stylesheet, so the tests below follow its rules.
//! Preserved quirks: the horizontal bar stacks at z-index 8 above
//! dropdowns while the vertical column stays at 5 so dropdowns
//! cross it, idle scrollbar thumbs shrink to half size, and the
//! vertical title-bar inset multiplies any overlap by 1000 so
//! `min()` turns it into the full controls height.

/// Default bar block sizes: top `var(--top-tab-bar-height, 32px)`,
/// bottom `var(--bottom-tab-bar-height, 34px)`, and the vertical
/// column width `var(--vertical-tab-bar-width, 220px)`.
pub const TOP_BAR_HEIGHT_PX: f64 = 32.0;
pub const BOTTOM_BAR_HEIGHT_PX: f64 = 34.0;
pub const VERTICAL_BAR_WIDTH_PX: f64 = 220.0;
/// Gap between tabs, group headers, and strip buttons.
pub const TAB_GAP_PX: f64 = 2.0;
/// Block gap around horizontal tabs; the bottom layout leaves
/// the same gap on both sides.
pub const HORIZONTAL_BLOCK_GAP_PX: f64 = 1.0;
pub const BOTTOM_BLOCK_GAP_PX: f64 = 2.0;

/// Stacking: the bar itself, the horizontal bar above dropdowns,
/// the ghost layer of closing tabs, the tab row above scrollbar
/// hit areas, the scrollbar thumb while in use, and a dragged or
/// settling group header.
pub const BAR_Z_INDEX: i32 = 5;
pub const HORIZONTAL_BAR_Z_INDEX: i32 = 8;
pub const GHOST_LAYER_Z_INDEX: i32 = 2;
pub const TAB_ROW_Z_INDEX: i32 = 1;
pub const SCROLLBAR_ACTIVE_Z_INDEX: i32 = 2;
pub const DRAGGING_HEADER_Z_INDEX: i32 = 10;
/// The vertical resize handle stacks with the horizontal bar.
pub const RESIZE_HANDLE_Z_INDEX: i32 = 8;

/// Group geometry: icon chip size, tab indent in the column, and
/// where the group's line runs.
pub const GROUP_CHIP_SIZE_PX: f64 = 20.0;
pub const GROUP_INDENT_PX: f64 = 22.0;
pub const GROUP_LINE_CENTER_PX: f64 = 11.0;
pub const GROUP_LINE_WIDTH_PX: f64 = 2.0;
/// Group header block size (vertical: `--vertical-tab-height`).
pub const GROUP_HEADER_BLOCK_PX: f64 = 30.0;
/// Header inline size bounds from `--fixed-tab-width` defaults.
pub const GROUP_HEADER_MIN_INLINE_PX: f64 = 100.0;
pub const GROUP_HEADER_MAX_INLINE_PX: f64 = 200.0;
/// Header padding: inline start/end in a row, and the collapsed
/// vertical end padding before its content shift is added.
pub const GROUP_HEADER_PADDING_INLINE_START_PX: f64 = 8.0;
pub const GROUP_HEADER_PADDING_INLINE_END_PX: f64 = 10.0;
pub const GROUP_HEADER_BORDER_PX: f64 = 1.0;
/// Focus outline width and its inward offset.
pub const FOCUS_OUTLINE_PX: f64 = 2.0;
pub const FOCUS_OUTLINE_OFFSET_PX: f64 = -2.0;

/// Shares of the group color mixed into header backgrounds:
/// resting over the inactive tab color, hover/dragging and active
/// over the card color, expanded hover over transparent, the
/// active border over the border color, and the chip over black.
pub const HEADER_RESTING_MIX: f64 = 0.18;
pub const HEADER_HOVER_MIX: f64 = 0.24;
pub const HEADER_ACTIVE_MIX: f64 = 0.28;
pub const HEADER_EXPANDED_HOVER_MIX: f64 = 0.14;
pub const HEADER_ACTIVE_BORDER_MIX: f64 = 0.55;
pub const CHIP_BLACK_MIX: f64 = 0.80;
/// Opacity of a group whose tabs are all unloaded, until hover,
/// drag, or active restores it.
pub const UNLOADED_OPACITY: f64 = 0.72;

/// Strip button padding and icon size; together the 24px button
/// whose half is its resting corner radius before roundness.
pub const STRIP_BUTTON_PADDING_PX: f64 = 6.0;
pub const NEW_TAB_ICON_PX: f64 = 12.0;
pub const STRIP_BUTTON_RADIUS_PX: f64 = 12.0;
/// Sticky new-tab button at the strip end and the scroll padding
/// that keeps a revealed tab clear of it (button plus tab gap).
pub const STRIP_NEW_TAB_BUTTON_PX: f64 = 28.0;
/// Resize handle inline size; it straddles the column edge, so
/// its offset is the bar width minus half of it.
pub const RESIZE_HANDLE_INLINE_PX: f64 = 5.0;
/// Extra hit area above tabs and buttons in a maximized custom
/// title bar, reaching the screen edge.
pub const TITLE_BAR_HIT_AREA_PX: f64 = 16.0;
/// Vertical bar block padding: top only, so the new-tab button
/// reaches the bottom screen edge.
pub const VERTICAL_PADDING_BLOCK_START_PX: f64 = 4.0;

/// The bar's z-index: horizontal chrome above dropdowns, the
/// vertical column below them.
pub fn bar_z_index(vertical: bool) -> i32 {
    if vertical {
        BAR_Z_INDEX
    } else {
        HORIZONTAL_BAR_Z_INDEX
    }
}

/// Block padding inside the horizontal scroll container: the
/// block gap plus half the scrollbar space, split evenly around
/// the tabs to keep them centered.
pub fn container_padding_block_px(bottom: bool, scrollbar_space_px: f64) -> f64 {
    let gap = if bottom {
        BOTTOM_BLOCK_GAP_PX
    } else {
        HORIZONTAL_BLOCK_GAP_PX
    };
    gap + scrollbar_space_px / 2.0
}

/// Idle scrollbar thumb size as a share of its track: half, so
/// the resting thumb stays unobtrusive; full while hovered.
pub fn scrollbar_handle_share(hovered: bool) -> f64 {
    if hovered {
        1.0
    } else {
        0.5
    }
}

/// A group header's minimum inline size: the fixed tab width
/// bound, except an expanded header in a row, which only needs to
/// fit its name, and a vertical header, which fills the column.
pub fn header_min_inline_px(
    collapsed: bool,
    vertical: bool,
    fixed_tab_width_px: Option<f64>,
) -> f64 {
    if vertical || !collapsed {
        0.0
    } else {
        fixed_tab_width_px.unwrap_or(GROUP_HEADER_MIN_INLINE_PX)
    }
}

/// The group color share in a header background, by state. An
/// expanded header has no surface at rest (`None`); while dragging
/// or settling it draws the opaque bar color instead, also `None`
/// here. Collapsed headers stand in for their tabs and keep one.
pub fn header_background_mix(
    collapsed: bool,
    active: bool,
    hover_or_dragging: bool,
) -> Option<f64> {
    match (collapsed, active, hover_or_dragging) {
        (true, true, _) => Some(HEADER_ACTIVE_MIX),
        (true, false, true) => Some(HEADER_HOVER_MIX),
        (true, false, false) => Some(HEADER_RESTING_MIX),
        (false, _, true) => Some(HEADER_EXPANDED_HOVER_MIX),
        (false, _, false) => None,
    }
}

/// How far a collapsed vertical header's content shifts to line
/// its chip up with tab icons:
/// `8px - line-center + 1px + chip / 2`, negated in RTL.
pub fn collapsed_content_shift_px(rtl: bool) -> f64 {
    let shift = GROUP_HEADER_PADDING_INLINE_START_PX - GROUP_LINE_CENTER_PX
        + GROUP_HEADER_BORDER_PX
        + GROUP_CHIP_SIZE_PX / 2.0;
    if rtl {
        -shift
    } else {
        shift
    }
}

/// A vertical header's inline-start padding, putting its chip
/// over the group line: `line-center - 1px - chip / 2`.
pub fn vertical_header_padding_inline_start_px() -> f64 {
    GROUP_LINE_CENTER_PX - GROUP_HEADER_BORDER_PX - GROUP_CHIP_SIZE_PX / 2.0
}

/// A collapsed vertical header's inline-end padding: the row end
/// padding plus the content shift.
pub fn collapsed_header_padding_inline_end_px() -> f64 {
    GROUP_HEADER_PADDING_INLINE_END_PX + collapsed_content_shift_px(false)
}

/// A header's content opacity: dimmed when every tab in the group
/// is unloaded, restored by hover, drag, or active.
pub fn header_content_opacity(unloaded: bool, hover_or_dragging: bool, active: bool) -> f64 {
    if unloaded && !hover_or_dragging && !active {
        UNLOADED_OPACITY
    } else {
        1.0
    }
}

/// Scroll padding at the strip end when the new-tab button sits
/// next to the tabs: button plus the tab gap.
pub fn strip_scroll_padding_px() -> f64 {
    STRIP_NEW_TAB_BUTTON_PX + TAB_GAP_PX
}

/// The resize handle's offset from the window edge: it straddles
/// the vertical bar's edge.
pub fn resize_handle_offset_px(bar_width_px: Option<f64>) -> f64 {
    bar_width_px.unwrap_or(VERTICAL_BAR_WIDTH_PX) - RESIZE_HANDLE_INLINE_PX / 2.0
}

/// Custom title bar inline padding on one side: at least the tab
/// bar's own padding, at least the window controls inset.
pub fn title_bar_padding_px(bar_padding_px: f64, controls_inset_px: f64) -> f64 {
    bar_padding_px.max(controls_inset_px)
}

/// Vertical bar top padding under a custom title bar: any inset
/// overlap becomes the full controls height via `min()`.
pub fn vertical_title_bar_padding_top_px(controls_inset_px: f64, controls_height_px: f64) -> f64 {
    VERTICAL_PADDING_BLOCK_START_PX + (controls_inset_px * 1000.0).min(controls_height_px)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn horizontal_bar_stacks_above_dropdowns_vertical_below() {
        assert_eq!(bar_z_index(false), 8);
        assert_eq!(bar_z_index(true), 5);
    }

    #[test]
    fn container_padding_splits_scrollbar_space() {
        assert_eq!(container_padding_block_px(false, 0.0), 1.0);
        assert_eq!(container_padding_block_px(false, 6.0), 4.0);
        assert_eq!(container_padding_block_px(true, 6.0), 5.0);
    }

    #[test]
    fn idle_scrollbar_thumb_is_half_size() {
        assert_eq!(scrollbar_handle_share(false), 0.5);
        assert_eq!(scrollbar_handle_share(true), 1.0);
    }

    #[test]
    fn only_collapsed_row_headers_keep_the_fixed_minimum() {
        assert_eq!(header_min_inline_px(true, false, None), 100.0);
        assert_eq!(header_min_inline_px(true, false, Some(140.0)), 140.0);
        assert_eq!(header_min_inline_px(false, false, None), 0.0);
        assert_eq!(header_min_inline_px(true, true, None), 0.0);
    }

    #[test]
    fn header_mix_follows_collapsed_and_pointer_state() {
        assert_eq!(header_background_mix(true, false, false), Some(0.18));
        assert_eq!(header_background_mix(true, false, true), Some(0.24));
        assert_eq!(header_background_mix(true, true, true), Some(0.28));
        assert_eq!(header_background_mix(false, false, true), Some(0.14));
        assert_eq!(header_background_mix(false, true, false), None);
    }

    #[test]
    fn collapsed_shift_lines_chip_up_and_flips_in_rtl() {
        assert_eq!(collapsed_content_shift_px(false), 8.0);
        assert_eq!(collapsed_content_shift_px(true), -8.0);
        assert_eq!(vertical_header_padding_inline_start_px(), 0.0);
        assert_eq!(collapsed_header_padding_inline_end_px(), 18.0);
    }

    #[test]
    fn unloaded_header_dims_until_touched_or_active() {
        assert_eq!(header_content_opacity(true, false, false), 0.72);
        assert_eq!(header_content_opacity(true, true, false), 1.0);
        assert_eq!(header_content_opacity(true, false, true), 1.0);
        assert_eq!(header_content_opacity(false, false, false), 1.0);
    }

    #[test]
    fn strip_end_and_resize_handle_offsets() {
        assert_eq!(strip_scroll_padding_px(), 30.0);
        assert_eq!(resize_handle_offset_px(None), 217.5);
        assert_eq!(resize_handle_offset_px(Some(300.0)), 297.5);
    }

    #[test]
    fn title_bar_insets_clear_window_controls() {
        assert_eq!(title_bar_padding_px(8.0, 80.0), 80.0);
        assert_eq!(title_bar_padding_px(8.0, 0.0), 8.0);
        assert_eq!(vertical_title_bar_padding_top_px(0.0, 32.0), 4.0);
        assert_eq!(vertical_title_bar_padding_top_px(80.0, 32.0), 36.0);
    }
}

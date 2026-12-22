//! The stylesheet geometry of `TabSwitcherOverlay.css`
//! (`src/renderer/components/TabBar/TabSwitcherOverlay.css`),
//! the keyboard tab switcher grid overlay.
//!
//! Caller boundary: Vue rendering, the tab data and previews,
//! keyboard and pointer handling, and the theme custom
//! properties (`--bg-color`, `--border-color`,
//! `--card-bg-color`, `--card-bg-blur`, `--primary-text-color`,
//! `--secondary-text-color`, `--tertiary-text-color`,
//! `--tab-switcher-accent-color`, `--shape-corner-small`,
//! `--shape-corner-large`, `--motion-fast-effects`,
//! `--motion-fast-spatial`) stay with the caller. There is no
//! JavaScript unit test for this stylesheet, so the tests
//! below follow its rules. Preserved quirks: hover only
//! highlights once the pointer is active, so keyboard
//! selection is not fought by a resting pointer, and the
//! selected item lifts 2px with scroll margin kept inside the
//! grid gap.

/// Overlay stacking order, above everything else.
pub const OVERLAY_Z_INDEX: i32 = 10000;
/// Overlay padding around the switcher panel.
pub const OVERLAY_PADDING_PX: f64 = 18.0;
/// Panel padding, and its narrow-width value.
pub const PANEL_PADDING_PX: f64 = 12.0;
pub const PANEL_PADDING_NARROW_PX: f64 = 10.0;
/// Panel border width.
pub const PANEL_BORDER_PX: f64 = 1.0;
/// Panel maximum inline size: the smaller of 88vi and 980px,
/// or 94vi narrow with no pixel cap.
pub const PANEL_MAX_INLINE_VI: f64 = 88.0;
pub const PANEL_MAX_INLINE_PX: f64 = 980.0;
pub const PANEL_MAX_INLINE_NARROW_VI: f64 = 94.0;
/// Panel maximum block size: the smaller of 80vb and 720px.
pub const PANEL_MAX_BLOCK_VB: f64 = 80.0;
pub const PANEL_MAX_BLOCK_PX: f64 = 720.0;
/// Background color share mixed toward black, panel and
/// preview.
pub const PANEL_BG_MIX: f64 = 0.92;
pub const PREVIEW_BG_MIX: f64 = 0.84;
/// Card color share in a highlighted item; the rest is the
/// primary text color.
pub const HIGHLIGHT_CARD_MIX: f64 = 0.82;
/// Grid gap, and its narrow-width value.
pub const GRID_GAP_PX: f64 = 10.0;
pub const GRID_GAP_NARROW_PX: f64 = 8.0;
/// Column minimum and maximum with previews, without
/// previews, and narrow.
pub const COLUMN_MIN_PX: f64 = 160.0;
pub const COLUMN_MAX_PX: f64 = 220.0;
pub const COLUMN_MIN_NO_PREVIEWS_PX: f64 = 240.0;
pub const COLUMN_MAX_NO_PREVIEWS_PX: f64 = 420.0;
pub const COLUMN_MIN_NARROW_PX: f64 = 138.0;
pub const COLUMN_MAX_NARROW_PX: f64 = 176.0;
/// Preview block size, and its narrow-width value.
pub const PREVIEW_BLOCK_PX: f64 = 112.0;
pub const PREVIEW_BLOCK_NARROW_PX: f64 = 86.0;
/// Avatar preview size, and its narrow-width value.
pub const AVATAR_SIZE_PX: f64 = 80.0;
pub const AVATAR_SIZE_NARROW_PX: f64 = 62.0;
/// Item title row minimum block size.
pub const TITLE_ROW_MIN_PX: f64 = 34.0;
/// Item inner gap, padding, and border width.
pub const ITEM_GAP_PX: f64 = 8.0;
pub const ITEM_PADDING_PX: f64 = 8.0;
pub const ITEM_BORDER_PX: f64 = 2.0;
/// Selected item lift, and the scroll margin that keeps room
/// for it inside the grid gap.
pub const SELECTED_LIFT_PX: f64 = -2.0;
pub const ITEM_SCROLL_MARGIN_BLOCK_START_PX: f64 = 8.0;
/// Title text clamp, in lines.
pub const TITLE_CLAMP_LINES: u32 = 2;
/// Narrow layout breakpoint.
pub const NARROW_MAX_WIDTH_PX: f64 = 680.0;

/// Whether the narrow layout applies.
pub fn is_narrow(width_px: f64) -> bool {
    width_px <= NARROW_MAX_WIDTH_PX
}

/// Column minimum and maximum by variant. No-previews wins
/// over narrow: `.tabSwitcher.noPreviews` outranks the media
/// query's `.tabSwitcher`, so narrow no-previews keeps the
/// wide columns while gap and padding still tighten.
pub fn column_range_px(no_previews: bool, width_px: f64) -> (f64, f64) {
    if no_previews {
        (COLUMN_MIN_NO_PREVIEWS_PX, COLUMN_MAX_NO_PREVIEWS_PX)
    } else if is_narrow(width_px) {
        (COLUMN_MIN_NARROW_PX, COLUMN_MAX_NARROW_PX)
    } else {
        (COLUMN_MIN_PX, COLUMN_MAX_PX)
    }
}

/// Grid gap and panel padding by width.
pub fn grid_gap_px(width_px: f64) -> f64 {
    if is_narrow(width_px) {
        GRID_GAP_NARROW_PX
    } else {
        GRID_GAP_PX
    }
}

pub fn panel_padding_px(width_px: f64) -> f64 {
    if is_narrow(width_px) {
        PANEL_PADDING_NARROW_PX
    } else {
        PANEL_PADDING_PX
    }
}

/// Preview and avatar sizes by width.
pub fn preview_block_px(width_px: f64) -> f64 {
    if is_narrow(width_px) {
        PREVIEW_BLOCK_NARROW_PX
    } else {
        PREVIEW_BLOCK_PX
    }
}

pub fn avatar_size_px(width_px: f64) -> f64 {
    if is_narrow(width_px) {
        AVATAR_SIZE_NARROW_PX
    } else {
        AVATAR_SIZE_PX
    }
}

/// Item minimum block size: preview row (or none without
/// previews, whose rule outranks the narrow media query)
/// plus title row, gap, padding, and border. The caller
/// passes the effective preview row.
pub fn item_min_block_px(preview_row_px: Option<f64>) -> f64 {
    let rows = preview_row_px.unwrap_or(0.0) + TITLE_ROW_MIN_PX;
    let gap = if preview_row_px.is_some() {
        ITEM_GAP_PX
    } else {
        0.0
    };
    rows + gap + 2.0 * ITEM_PADDING_PX + 2.0 * ITEM_BORDER_PX
}

/// Whether an item is highlighted: selected always, hovered
/// only once the pointer is active.
pub fn item_highlighted(selected: bool, hovered: bool, pointer_active: bool) -> bool {
    selected || (hovered && pointer_active)
}

/// How many auto-fit columns fit the panel content box: as
/// many minimum columns plus gaps as fit, at least one.
pub fn column_count(content_inline_px: f64, no_previews: bool, width_px: f64) -> u32 {
    let (min, _) = column_range_px(no_previews, width_px);
    let gap = grid_gap_px(width_px);
    let fit = ((content_inline_px + gap) / (min + gap)).floor();
    (fit as u32).max(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn column_range_follows_variant_and_width() {
        assert_eq!(column_range_px(false, 1200.0), (160.0, 220.0));
        assert_eq!(column_range_px(true, 1200.0), (240.0, 420.0));
        assert_eq!(column_range_px(false, 680.0), (138.0, 176.0));
        assert_eq!(column_range_px(true, 680.0), (240.0, 420.0));
    }

    #[test]
    fn narrow_layout_tightens_gap_padding_and_preview() {
        assert_eq!(grid_gap_px(681.0), 10.0);
        assert_eq!(grid_gap_px(680.0), 8.0);
        assert_eq!(panel_padding_px(680.0), 10.0);
        assert_eq!(preview_block_px(1200.0), 112.0);
        assert_eq!(preview_block_px(680.0), 86.0);
        assert_eq!(avatar_size_px(680.0), 62.0);
    }

    #[test]
    fn item_minimum_stacks_rows_gap_padding_border() {
        assert_eq!(item_min_block_px(Some(112.0)), 174.0);
        assert_eq!(item_min_block_px(Some(86.0)), 148.0);
        assert_eq!(item_min_block_px(None), 54.0);
    }

    #[test]
    fn hover_highlights_only_with_an_active_pointer() {
        assert!(item_highlighted(true, false, false));
        assert!(item_highlighted(false, true, true));
        assert!(!item_highlighted(false, true, false));
        assert!(!item_highlighted(false, false, true));
    }

    #[test]
    fn columns_auto_fit_at_the_minimum_plus_gap() {
        assert_eq!(column_count(160.0, false, 1200.0), 1);
        assert_eq!(column_count(330.0, false, 1200.0), 2);
        assert_eq!(column_count(980.0, false, 1200.0), 5);
        assert_eq!(column_count(100.0, false, 680.0), 1);
    }
}

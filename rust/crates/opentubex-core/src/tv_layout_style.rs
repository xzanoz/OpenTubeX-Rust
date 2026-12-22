//! The stylesheet geometry of `tvLayout.css`
//! (`src/renderer/tvLayout.css`), the TV layout with a navigation
//! rail instead of header, side navigation, and tabs.
//!
//! Caller boundary: applying the `appTvLayout`/`tvLayout` classes,
//! safe-area values, theme custom properties, focus state, and
//! rendering stay with the caller. There is no JavaScript unit
//! test for this stylesheet, so the tests below follow its rules.
//! Preserved quirks: `--top-nav-height` is `0px`, a length rather
//! than unitless zero, so callers can add it inside `calc()`;
//! list-item focus uses outline offset 0 while thumbnail focus
//! uses 2px; and reduced motion sets the focus scale to exactly
//! 1, not merely a smaller lift.

/// Rail width beyond the inline-start safe-area inset.
pub const RAIL_EXTRA_PX: f64 = 72.0;
/// Top navigation height in TV layout: zero, kept as a length.
pub const TOP_NAV_HEIGHT_PX: f64 = 0.0;
/// Router view margin on block start and inline start, and the
/// amount added to bottom/top safe-area insets elsewhere.
pub const PAGE_MARGIN_PX: f64 = 16.0;
/// Focus lift scale, and its reduced-motion replacement.
pub const FOCUS_SCALE: f64 = 1.05;
pub const REDUCED_MOTION_FOCUS_SCALE: f64 = 1.0;
/// Focus outline width for list items and thumbnails.
pub const FOCUS_OUTLINE_PX: f64 = 3.0;
/// Focus shadow: `0 12px 32px rgb(0 0 0 / 40%)`.
pub const FOCUS_SHADOW_OFFSET_Y_PX: f64 = 12.0;
pub const FOCUS_SHADOW_BLUR_PX: f64 = 32.0;
pub const FOCUS_SHADOW_ALPHA: f64 = 0.40;
/// Home media shelf: fixed auto columns and gap.
pub const MEDIA_GRID_AUTO_COLUMN_PX: f64 = 208.0;
pub const MEDIA_GRID_GAP_PX: f64 = 20.0;
/// Gap inside a media shelf link.
pub const MEDIA_LINK_GAP_PX: f64 = 10.0;
/// Home activity (downloads/reminders) shelf auto column.
pub const ACTIVITY_GRID_AUTO_COLUMN_PX: f64 = 300.0;

/// `--tv-nav-rail-width`: safe-area start inset plus 72px. This
/// is also the app's inline-start padding.
pub fn rail_width_px(safe_area_inline_start_px: f64) -> f64 {
    safe_area_inline_start_px + RAIL_EXTRA_PX
}

/// Router view block margins: 16px start, bottom inset + 16px end.
pub fn router_margin_block_px(safe_area_bottom_px: f64) -> (f64, f64) {
    (PAGE_MARGIN_PX, safe_area_bottom_px + PAGE_MARGIN_PX)
}

/// Router view inline margins: 16px start, 0 end.
pub fn router_margin_inline_px() -> (f64, f64) {
    (PAGE_MARGIN_PX, 0.0)
}

/// Scroll padding block: top inset + 16px, bottom inset + 16px.
pub fn scroll_padding_block_px(safe_area_top_px: f64, safe_area_bottom_px: f64) -> (f64, f64) {
    (
        safe_area_top_px + PAGE_MARGIN_PX,
        safe_area_bottom_px + PAGE_MARGIN_PX,
    )
}

/// Playlist bottom inset: bottom safe-area inset plus 16px.
pub fn playlist_bottom_inset_px(safe_area_bottom_px: f64) -> f64 {
    safe_area_bottom_px + PAGE_MARGIN_PX
}

/// `--tv-focus-scale` for the motion preference.
pub fn focus_scale(reduced_motion: bool) -> f64 {
    if reduced_motion {
        REDUCED_MOTION_FOCUS_SCALE
    } else {
        FOCUS_SCALE
    }
}

/// A focused item's scaled size on one axis.
pub fn focused_size_px(size_px: f64, reduced_motion: bool) -> f64 {
    size_px * focus_scale(reduced_motion)
}

/// Whether the list-item focus ring is drawn: only when outlines
/// are not hidden, the title is focus-visible, and no nested
/// list item's title is the focus-visible one.
pub fn list_item_ring_shown(
    hide_outlines: bool,
    title_focus_visible: bool,
    nested_title_focus_visible: bool,
) -> bool {
    !hide_outlines && title_focus_visible && !nested_title_focus_visible
}

/// Outline offset: 0 for list items, 2px for thumbnails.
pub fn list_item_outline_offset_px() -> f64 {
    0.0
}
pub fn thumbnail_outline_offset_px() -> f64 {
    2.0
}

/// Whether a thumbnail ring is drawn for a focus-visible link.
pub fn thumbnail_ring_shown(hide_outlines: bool, link_focus_visible: bool) -> bool {
    !hide_outlines && link_focus_visible
}

/// Inline size of `count` shelf columns plus the gaps between
/// them, for the media shelf (208px/20px) or, with
/// [`ACTIVITY_GRID_AUTO_COLUMN_PX`], rows that set no gap here.
pub fn shelf_inline_px(count: u32, column_px: f64, gap_px: f64) -> f64 {
    if count == 0 {
        0.0
    } else {
        count as f64 * column_px + (count - 1) as f64 * gap_px
    }
}

/// Elements the stylesheet always hides in TV layout: playlist,
/// external-player, and options icons in list items, plus the
/// page scrollbar.
pub fn hidden_in_tv_layout() -> [&'static str; 4] {
    [
        ".playlistIcons",
        ".externalPlayerIcon",
        ".optionsButton",
        "body > .os-scrollbar",
    ]
}

/// Card treatment inside the router view: transparent border, no
/// background, no shadow. Returned as (border, background, shadow).
pub fn card_treatment() -> (&'static str, &'static str, &'static str) {
    ("transparent", "none", "none")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rail_width_adds_safe_area_start() {
        assert_eq!(rail_width_px(0.0), 72.0);
        assert_eq!(rail_width_px(48.0), 120.0);
        assert_eq!(TOP_NAV_HEIGHT_PX, 0.0);
    }

    #[test]
    fn router_and_scroll_margins_add_insets() {
        assert_eq!(router_margin_block_px(0.0), (16.0, 16.0));
        assert_eq!(router_margin_block_px(24.0), (16.0, 40.0));
        assert_eq!(router_margin_inline_px(), (16.0, 0.0));
        assert_eq!(scroll_padding_block_px(10.0, 24.0), (26.0, 40.0));
        assert_eq!(playlist_bottom_inset_px(24.0), 40.0);
    }

    #[test]
    fn reduced_motion_removes_the_focus_lift() {
        assert_eq!(focus_scale(false), 1.05);
        assert_eq!(focus_scale(true), 1.0);
        assert_eq!(focused_size_px(200.0, false), 210.0);
        assert_eq!(focused_size_px(200.0, true), 200.0);
    }

    #[test]
    fn nested_focus_takes_the_ring_from_the_outer_item() {
        assert!(list_item_ring_shown(false, true, false));
        assert!(!list_item_ring_shown(false, true, true));
        assert!(!list_item_ring_shown(true, true, false));
        assert!(!list_item_ring_shown(false, false, false));
        assert!(thumbnail_ring_shown(false, true));
        assert!(!thumbnail_ring_shown(true, true));
        assert_eq!(list_item_outline_offset_px(), 0.0);
        assert_eq!(thumbnail_outline_offset_px(), 2.0);
    }

    #[test]
    fn shelves_use_fixed_columns() {
        assert_eq!(
            shelf_inline_px(3, MEDIA_GRID_AUTO_COLUMN_PX, MEDIA_GRID_GAP_PX),
            664.0
        );
        assert_eq!(shelf_inline_px(1, MEDIA_GRID_AUTO_COLUMN_PX, 20.0), 208.0);
        assert_eq!(shelf_inline_px(0, MEDIA_GRID_AUTO_COLUMN_PX, 20.0), 0.0);
        assert_eq!(ACTIVITY_GRID_AUTO_COLUMN_PX, 300.0);
        assert_eq!(MEDIA_LINK_GAP_PX, 10.0);
    }

    #[test]
    fn cards_and_hidden_controls() {
        assert_eq!(card_treatment(), ("transparent", "none", "none"));
        assert_eq!(hidden_in_tv_layout().len(), 4);
        assert_eq!(FOCUS_OUTLINE_PX, 3.0);
        assert_eq!(FOCUS_SHADOW_ALPHA, 0.40);
    }
}

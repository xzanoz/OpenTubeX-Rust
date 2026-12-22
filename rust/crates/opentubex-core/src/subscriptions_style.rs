//! Stylesheet geometry of `src/renderer/views/Subscriptions/Subscriptions.css`:
//! the subscriptions card and its sticky header, tabs and actions.
//!
//! Caller boundary: Vue rendering, header measurement
//! (`singleRow`, `compactTabs`, label fitting), routing, theme
//! tokens (`--card-bg-*`, `--primary-*`, `--material-tab-*`,
//! `--top-nav-sticky-offset`, `--page-title-offset`,
//! `--mobile-nav-reveal-transition`) and FtFixedBackground stay
//! with the caller. No JS unit test covers this stylesheet, so
//! tests follow its rules. Quirks: the header bleeds 16px past
//! the card on both sides, tab labels reserve bold width through
//! a hidden copy, and the scroll-hidden header accelerates out
//! with a 220ms ease-in curve.

pub const CARD_MAX_INLINE_DVI: f64 = 92.0;
pub const CARD_MARGIN_BLOCK_END_PX: f64 = 60.0;
pub const HEADER_PADDING_BLOCK_END_PX: f64 = 12.0;
pub const HEADER_PADDING_BLOCK_END_PHONE_PX: f64 = 10.0;
pub const HEADER_Z: i32 = 3;
pub const HEADER_MARGIN_BLOCK_END_PX: f64 = 6.0;
pub const HEADER_BLEED_INLINE_PX: f64 = 16.0;
pub const HEADER_SHADOW_PX: f64 = 1.0;
pub const NEW_FEED_GROUPS_GAP_PX: f64 = 16.0;
pub const HEADER_ROW_GAP_BLOCK_PX: f64 = 12.0;
pub const HEADER_ROW_GAP_INLINE_PX: f64 = 20.0;
pub const MARK_ALL_SEEN_LEAVE_MS: u32 = 200;
pub const HEADER_ACTIONS_GAP_PX: f64 = 12.0;
pub const VIEW_TOGGLE_BUTTON_PX: f64 = 36.0;
pub const SORT_SELECT_INLINE_PX: f64 = 220.0;
pub const FILTER_SELECT_INLINE_PX: f64 = 190.0;
pub const SELECT_TEXT_PADDING_INLINE_PX: f64 = 12.0;
pub const TABS_ROW_GAP_PX: f64 = 8.0;
pub const TABS_ROW_MARGIN_BLOCK_PX: f64 = 4.0;
pub const TAB_FONT_EM: f64 = 1.1;
pub const TAB_FONT_COMPACT_EM: f64 = 0.9;
pub const TAB_PADDING_INLINE_PX: f64 = 15.0;
pub const TAB_PADDING_INLINE_MID_PX: f64 = 12.0;
pub const TAB_PADDING_INLINE_COMPACT_PX: f64 = 4.0;
pub const TAB_PADDING_BLOCK_PX: f64 = 12.0;
pub const TAB_PADDING_BLOCK_COMPACT_PX: f64 = 4.0;
pub const TAB_GAP_BLOCK_PX: f64 = 4.0;
pub const TAB_GAP_INLINE_PX: f64 = 10.0;
pub const TAB_GAP_INLINE_MID_PX: f64 = 8.0;
pub const TAB_MIN_INLINE_COMPACT_PX: f64 = 24.0;
pub const TAB_MIN_BLOCK_COMPACT_PX: f64 = 44.0;
pub const TAB_MIN_HEIGHT_COMPACT_PX: f64 = 48.0;
pub const TAB_ICON_GAP_PX: f64 = 8.0;
pub const NEW_FEED_TABS_MARGIN_BLOCK_START_PX: f64 = 8.0;
pub const GROUPS_MARGIN_BLOCK_START_PX: f64 = 10.0;
pub const GROUPS_BESIDE_MARGIN_BLOCK_START_PX: f64 = 8.0;
pub const NEW_FEED_TAB_MIN_BLOCK_PX: f64 = 44.0;
pub const NEW_FEED_TAB_PADDING_BLOCK_PX: f64 = 9.0;
pub const NEW_FEED_TAB_DOT_INSET_BLOCK_START_PX: f64 = 8.0;
pub const NEW_FEED_TAB_DOT_INSET_INLINE_END_PX: f64 = 7.0;
pub const WIDE_MIN_PX: f64 = 680.0;
pub const MID_MAX_PX: f64 = 1280.0;
pub const LANDSCAPE_SHORT_MAX_HEIGHT_PX: f64 = 600.0;
pub const SCROLL_HIDDEN_MS: u32 = 220;
pub const SCROLL_HIDDEN_OVERSHOOT_PX: f64 = 2.0;
/// `cubic-bezier(0.4, 0, 1, 1)`: accelerating, unlike the nav bar.
pub const SCROLL_HIDDEN_BEZIER: (f64, f64, f64, f64) = (0.4, 0.0, 1.0, 1.0);
pub const HEADER_ROW_GAP_PHONE_PX: f64 = 8.0;
pub const FEED_TABS_GAP_INLINE_PHONE_PX: f64 = 8.0;
pub const HEADER_ACTIONS_GAP_PHONE_PX: f64 = 6.0;
pub const AUTO_REFRESH_GRID_GAP_BLOCK_PX: f64 = 6.0;
pub const AUTO_REFRESH_GRID_GAP_INLINE_PX: f64 = 12.0;
pub const REFRESH_BUTTON_ROW_SPAN: u32 = 3;
pub const SORT_SELECT_TEXT_PADDING_PHONE_PX: f64 = 36.0;
pub const SORT_SELECT_LABEL_MAX_INLINE_PHONE_PX: f64 = 16.0;
pub const SR_ONLY_PX: f64 = 1.0;
pub const MARK_ALL_SEEN_BUTTON_PHONE_PX: f64 = 36.0;
pub const MARK_ALL_SEEN_ORDER: i32 = 2;
pub const MARK_ALL_SEEN_TITLE_ORDER: i32 = 1;
pub const NEW_FEED_NARROW_MAX_PX: f64 = 600.0;
pub const NEW_FEED_NARROW_ROW_GAP_PX: f64 = 12.0;
pub const LABEL_MODE_ICON_INSET_PX: f64 = 2.0;

/// Header bottom padding token value; phones tighten it.
pub fn header_padding_block_end_px(viewport_px: f64) -> f64 {
    if viewport_px <= WIDE_MIN_PX {
        HEADER_PADDING_BLOCK_END_PHONE_PX
    } else {
        HEADER_PADDING_BLOCK_END_PX
    }
}

/// The tabbed new-feed header has no shadow; its panel instead
/// repeats the header padding below an error banner.
pub fn header_shadow(tabbed_new_feed: bool) -> &'static str {
    if tabbed_new_feed {
        "none"
    } else {
        "0 1px 0 var(--primary-shadow-color)"
    }
}
pub fn error_banner_margin_block_end_px(tabbed_new_feed: bool, viewport_px: f64) -> f64 {
    if tabbed_new_feed {
        header_padding_block_end_px(viewport_px)
    } else {
        0.0
    }
}

/// Header position: sticky unless unpinned, when it scrolls away.
pub fn header_position(unpinned: bool) -> &'static str {
    if unpinned {
        "relative"
    } else {
        "sticky"
    }
}

/// Tab padding token: 15px, 12px in the 680-1280px band, 4px
/// compact (phone or measured `compactTabs`).
pub fn tab_padding_inline_px(viewport_px: f64, compact: bool) -> f64 {
    if compact || viewport_px <= WIDE_MIN_PX {
        TAB_PADDING_INLINE_COMPACT_PX
    } else if viewport_px <= MID_MAX_PX {
        TAB_PADDING_INLINE_MID_PX
    } else {
        TAB_PADDING_INLINE_PX
    }
}
pub fn tab_font_em(viewport_px: f64, compact: bool) -> f64 {
    if compact || viewport_px <= WIDE_MIN_PX {
        TAB_FONT_COMPACT_EM
    } else {
        TAB_FONT_EM
    }
}
pub fn tab_gap_inline_px(viewport_px: f64, compact: bool) -> f64 {
    if compact || viewport_px <= WIDE_MIN_PX {
        0.0
    } else if viewport_px <= MID_MAX_PX {
        TAB_GAP_INLINE_MID_PX
    } else {
        TAB_GAP_INLINE_PX
    }
}

/// Groups sit beside the new-feed tabs only above 680px, in a
/// `1fr auto 1fr` grid keeping the tabs centered.
pub fn groups_beside_tabs(viewport_px: f64, measured_beside: bool) -> bool {
    viewport_px > WIDE_MIN_PX && measured_beside
}

/// Scroll-hiding applies on phones and short landscape windows,
/// and never while focus is visible inside the header.
pub fn header_scroll_hide_applies(
    viewport_px: f64,
    viewport_height_px: f64,
    landscape: bool,
) -> bool {
    viewport_px <= WIDE_MIN_PX || (landscape && viewport_height_px <= LANDSCAPE_SHORT_MAX_HEIGHT_PX)
}
pub fn header_hidden_transform_percent(
    top_bar_px: f64,
    scroll_hidden: bool,
    focus_visible: bool,
) -> Option<(f64, f64)> {
    if scroll_hidden && !focus_visible {
        Some((-100.0, -(top_bar_px + SCROLL_HIDDEN_OVERSHOOT_PX)))
    } else {
        None
    }
}

/// Single-row measurement: nothing shrinks or wraps, so the
/// natural widths decide; otherwise tabs take a full row.
pub fn header_row_flex_wrap(single_row: bool) -> &'static str {
    if single_row {
        "nowrap"
    } else {
        "wrap"
    }
}
pub fn feed_tabs_row_flex_basis_percent(single_row: bool) -> Option<f64> {
    if single_row {
        None
    } else {
        Some(100.0)
    }
}

/// Label modes from `fitTabLabels`: full, labels only (icons
/// hidden, spinner in a corner), icons only (label sr-only).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TabLabelMode {
    Full,
    Labels,
    Icons,
}
pub fn tab_icon_display(mode: TabLabelMode, loading: bool) -> &'static str {
    match mode {
        TabLabelMode::Labels if !loading => "none",
        _ => "inline-grid",
    }
}
pub fn tab_label_sr_only(mode: TabLabelMode) -> bool {
    mode == TabLabelMode::Icons
}

/// At or below 600px with Mark all as seen present, the new-feed
/// actions grid puts sort and refresh first, mark-all below;
/// a manage-feeds button adds a leading column.
pub fn new_feed_actions_columns(
    viewport_px: f64,
    has_mark_all_seen: bool,
    has_manage_feeds: bool,
) -> Option<usize> {
    if viewport_px > NEW_FEED_NARROW_MAX_PX || !has_mark_all_seen {
        None
    } else if has_manage_feeds {
        Some(4)
    } else {
        Some(3)
    }
}

/// Filter select: fixed 190px, phones give it the rest of its row.
pub fn filter_select_flex_grow(viewport_px: f64) -> f64 {
    if viewport_px <= WIDE_MIN_PX {
        1.0
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn header_padding_and_shadow() {
        assert_eq!(header_padding_block_end_px(680.0), 10.0);
        assert_eq!(header_padding_block_end_px(681.0), 12.0);
        assert_eq!(header_shadow(true), "none");
        assert_eq!(error_banner_margin_block_end_px(true, 1000.0), 12.0);
        assert_eq!(error_banner_margin_block_end_px(false, 1000.0), 0.0);
        assert_eq!(header_position(true), "relative");
        assert_eq!(header_position(false), "sticky");
    }

    #[test]
    fn tab_metrics_by_band() {
        assert_eq!(tab_padding_inline_px(1400.0, false), 15.0);
        assert_eq!(tab_padding_inline_px(1280.0, false), 12.0);
        assert_eq!(tab_padding_inline_px(681.0, false), 12.0);
        assert_eq!(tab_padding_inline_px(680.0, false), 4.0);
        assert_eq!(tab_padding_inline_px(1400.0, true), 4.0);
        assert_eq!(tab_font_em(1400.0, false), 1.1);
        assert_eq!(tab_font_em(680.0, false), 0.9);
        assert_eq!(tab_gap_inline_px(1000.0, false), 8.0);
        assert_eq!(tab_gap_inline_px(680.0, false), 0.0);
    }

    #[test]
    fn groups_beside_only_when_wide() {
        assert!(groups_beside_tabs(681.0, true));
        assert!(!groups_beside_tabs(680.0, true));
        assert!(!groups_beside_tabs(1000.0, false));
    }

    #[test]
    fn scroll_hide_conditions() {
        assert!(header_scroll_hide_applies(680.0, 900.0, false));
        assert!(header_scroll_hide_applies(1000.0, 600.0, true));
        assert!(!header_scroll_hide_applies(1000.0, 601.0, true));
        assert!(!header_scroll_hide_applies(1000.0, 500.0, false));
        assert_eq!(
            header_hidden_transform_percent(48.0, true, false),
            Some((-100.0, -50.0))
        );
        assert_eq!(header_hidden_transform_percent(48.0, true, true), None);
        assert_eq!(header_hidden_transform_percent(48.0, false, false), None);
    }

    #[test]
    fn single_row_measurement_rules() {
        assert_eq!(header_row_flex_wrap(true), "nowrap");
        assert_eq!(header_row_flex_wrap(false), "wrap");
        assert_eq!(feed_tabs_row_flex_basis_percent(true), None);
        assert_eq!(feed_tabs_row_flex_basis_percent(false), Some(100.0));
    }

    #[test]
    fn label_modes() {
        assert_eq!(tab_icon_display(TabLabelMode::Full, false), "inline-grid");
        assert_eq!(tab_icon_display(TabLabelMode::Labels, false), "none");
        assert_eq!(tab_icon_display(TabLabelMode::Labels, true), "inline-grid");
        assert!(tab_label_sr_only(TabLabelMode::Icons));
        assert!(!tab_label_sr_only(TabLabelMode::Labels));
    }

    #[test]
    fn narrow_new_feed_grid_and_filter() {
        assert_eq!(new_feed_actions_columns(600.0, true, false), Some(3));
        assert_eq!(new_feed_actions_columns(600.0, true, true), Some(4));
        assert_eq!(new_feed_actions_columns(601.0, true, false), None);
        assert_eq!(new_feed_actions_columns(600.0, false, false), None);
        assert_eq!(filter_select_flex_grow(680.0), 1.0);
        assert_eq!(filter_select_flex_grow(681.0), 0.0);
    }
}

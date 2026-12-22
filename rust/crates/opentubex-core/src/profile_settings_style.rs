//! The stylesheet geometry of
//! `src/renderer/views/ProfileSettings/ProfileSettings.css`, the
//! profile settings view: tabs, cards, create-profile options, and
//! the subscriptions panel.
//!
//! Caller boundary: Vue rendering, profile/subscription data, open
//! state, and theme properties (`--primary-color`,
//! `--side-nav-hover-color`, `--shape-corner-*`, `--motion-*`, text
//! colors, `--card-bg-image`, fixed-background tokens) stay with the
//! caller. There is no JavaScript unit test for this stylesheet, so
//! the tests below follow its rules. Preserved quirks: content is
//! 85% wide (90% at or below 680px, inclusive), tabs stay two
//! columns even on phones (only their inner layout stacks at
//! 480px), and an opened profile mixes primary into transparent,
//! not into the card background.

pub const CONTENT_INLINE_SHARE: f64 = 0.85;
pub const CONTENT_INLINE_SHARE_NARROW: f64 = 0.90;
pub const NARROW_BREAKPOINT_PX: f64 = 680.0;
pub const PHONE_BREAKPOINT_PX: f64 = 480.0;
pub const PROFILE_LIST_MAX_INLINE_PX: f64 = 1000.0;
pub const PROFILE_LIST_GAP_PX: f64 = 16.0;
pub const TAB_COLUMNS: u32 = 2;
pub const TAB_GAP_PX: f64 = 8.0;
pub const CARD_PADDING_BLOCK_PX: f64 = 16.0;
pub const HEADING_GAP_PX: f64 = 10.0;
pub const HEADING_MARGIN_BLOCK_END_PX: f64 = 20.0;

pub const OPTION_INLINE_PX: f64 = 120.0;
pub const OPTION_MIN_BLOCK_PX: f64 = 155.0;
pub const OPTION_PADDING_BLOCK_START_PX: f64 = 30.0;
pub const OPTION_PADDING_BLOCK_END_PX: f64 = 8.0;
pub const OPTION_PADDING_INLINE_PX: f64 = 10.0;
pub const OPTION_GAP_PX: f64 = 5.0;
pub const OPTION_FONT_PX: f64 = 14.0;
pub const OPTION_LINE_HEIGHT_EM: f64 = 1.5;
pub const OPTION_HOVER_HOVER_MIX: f64 = 0.30;
pub const ICON_SIZE_PX: f64 = 70.0;
pub const ICON_FONT_PX: f64 = 35.0;
pub const OPENED_PRIMARY_MIX: f64 = 0.16;
pub const OPENED_HOVER_PRIMARY_MIX: f64 = 0.26;
pub const SEARCH_MARGIN_BLOCK_START_PX: f64 = 7.0;
pub const SEARCH_MARGIN_BLOCK_END_PX: f64 = 15.0;

/// Inline share of card/tabs/search at a viewport width; the
/// 680px media query is inclusive (`width <= 680px`).
pub fn content_inline_share(viewport_px: f64) -> f64 {
    if viewport_px <= NARROW_BREAKPOINT_PX {
        CONTENT_INLINE_SHARE_NARROW
    } else {
        CONTENT_INLINE_SHARE
    }
}

pub fn content_inline_px(viewport_px: f64, container_px: f64) -> f64 {
    content_inline_share(viewport_px) * container_px
}

/// One tab column: two `minmax(0, 1fr)` columns with one gap.
pub fn tab_column_px(tabs_inline_px: f64) -> f64 {
    (tabs_inline_px - TAB_GAP_PX) / TAB_COLUMNS as f64
}

/// Profile list width: full container capped at 1000px.
pub fn profile_list_inline_px(container_px: f64) -> f64 {
    container_px.min(PROFILE_LIST_MAX_INLINE_PX)
}

/// Option content box (border-box, no border).
pub fn option_content_inline_px() -> f64 {
    OPTION_INLINE_PX - 2.0 * OPTION_PADDING_INLINE_PX
}
pub fn option_content_min_block_px() -> f64 {
    OPTION_MIN_BLOCK_PX - OPTION_PADDING_BLOCK_START_PX - OPTION_PADDING_BLOCK_END_PX
}

/// Primary share for an opened profile; `None` when not opened
/// (hover alone only affects create options, a different mix).
pub fn opened_primary_mix(opened: bool, hover_or_focus: bool) -> Option<f64> {
    match (opened, hover_or_focus) {
        (true, true) => Some(OPENED_HOVER_PRIMARY_MIX),
        (true, false) => Some(OPENED_PRIMARY_MIX),
        (false, _) => None,
    }
}

/// Create-option radius token: extra-small while pressed.
pub fn option_radius_token(active: bool) -> &'static str {
    if active {
        "--shape-corner-extra-small"
    } else {
        "--shape-corner-small"
    }
}

/// Phone tab layout at or below 480px (inclusive): column, 4px gap.
pub fn phone_tab(viewport_px: f64) -> bool {
    viewport_px <= PHONE_BREAKPOINT_PX
}
pub fn tab_inner_gap_px(viewport_px: f64) -> Option<f64> {
    if phone_tab(viewport_px) {
        Some(4.0)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn content_widens_at_inclusive_breakpoint() {
        assert_eq!(content_inline_share(681.0), 0.85);
        assert_eq!(content_inline_share(680.0), 0.90);
        assert_eq!(content_inline_px(1000.0, 1000.0), 850.0);
        assert_eq!(content_inline_px(600.0, 600.0), 540.0);
    }

    #[test]
    fn tabs_and_list_geometry() {
        assert_eq!(tab_column_px(408.0), 200.0);
        assert_eq!(profile_list_inline_px(1200.0), 1000.0);
        assert_eq!(profile_list_inline_px(800.0), 800.0);
        assert_eq!(option_content_inline_px(), 100.0);
        assert_eq!(option_content_min_block_px(), 117.0);
        assert_eq!(ICON_FONT_PX * 2.0, ICON_SIZE_PX);
    }

    #[test]
    fn opened_mix_and_radius() {
        assert_eq!(opened_primary_mix(true, false), Some(0.16));
        assert_eq!(opened_primary_mix(true, true), Some(0.26));
        assert_eq!(opened_primary_mix(false, true), None);
        assert_eq!(OPTION_HOVER_HOVER_MIX, 0.30);
        assert_eq!(option_radius_token(true), "--shape-corner-extra-small");
        assert_eq!(option_radius_token(false), "--shape-corner-small");
    }

    #[test]
    fn phone_tabs_stack_at_inclusive_breakpoint() {
        assert!(phone_tab(480.0));
        assert!(!phone_tab(481.0));
        assert_eq!(tab_inner_gap_px(480.0), Some(4.0));
        assert_eq!(tab_inner_gap_px(481.0), None);
    }
}

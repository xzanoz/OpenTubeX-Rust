//! The stylesheet geometry of `App.css`
//! (`src/renderer/App.css`), the app shell: root size tokens,
//! tab bars, navigation, router view, and picture-in-picture.
//!
//! Caller boundary: Vue rendering, safe-area and theme custom
//! properties, font loading, and the classes script toggles on
//! the root stay with the caller. There is no JavaScript unit
//! test for this stylesheet, so the tests below follow its
//! rules. Preserved quirks: the tab bars reserve the scrollbar
//! track even without a scrollbar, Android PiP hides everything
//! except the target player at the maximum z-index, and narrow
//! phone cards lose their gutters and rounding entirely.

/// Page title: 10px gap, 1.5em, letter spacing -0.01em, line
/// size 48px offset 8px so main pages share a title position.
pub const PAGE_TITLE_GAP_PX: f64 = 10.0;
pub const PAGE_TITLE_FONT_EM: f64 = 1.5;
pub const PAGE_TITLE_LETTER_SPACING_EM: f64 = -0.01;
pub const PAGE_TITLE_LINE_PX: f64 = 48.0;
pub const PAGE_TITLE_OFFSET_PX: f64 = 8.0;

/// Tab bar block sizes before the reserved scrollbar space.
pub const TOP_TAB_BAR_BASE_PX: f64 = 32.0;
pub const BOTTOM_TAB_BAR_BASE_PX: f64 = 34.0;
pub const TAB_BAR_INLINE_PADDING_PX: f64 = 4.0;
/// Top navigation and mobile navigation content height.
pub const TOP_NAV_HEIGHT_PX: f64 = 60.0;
pub const MOBILE_NAV_CONTENT_HEIGHT_PX: f64 = 60.0;
/// Compact navigation content height at or below 680px.
pub const COMPACT_NAV_CONTENT_HEIGHT_PX: f64 = 48.0;
/// Progress bar height, also its reserved page space.
pub const PROGRESS_BAR_HEIGHT_PX: f64 = 10.0;
/// Floating mobile navigation gaps: 12px below the bar, the
/// mini bar floats 8px above it.
pub const FLOATING_NAV_GAP_PX: f64 = 12.0;
pub const FLOATING_MINI_BAR_GAP_PX: f64 = 8.0;

/// Desktop navigation widths at font scale 1; they only widen
/// with larger font settings, never shrink below the base.
pub const DESKTOP_NAV_RAIL_BASE_PX: f64 = 104.0;
pub const DESKTOP_NAV_EXPANDED_BASE_PX: f64 = 200.0;
/// Vertical tab bar width default; the side-nav tab gap adds a
/// 1px width allowance to the tab bar inline padding.
pub const VERTICAL_TAB_BAR_DEFAULT_PX: f64 = 220.0;
pub const SIDE_NAV_TAB_GAP_EXTRA_PX: f64 = 1.0;

/// Mobile navigation fallback motion where `linear()` easing is
/// unsupported: reveal 280ms, hide 220ms.
pub const MOBILE_NAV_REVEAL_FALLBACK_MS: u32 = 280;
pub const MOBILE_NAV_HIDE_FALLBACK_MS: u32 = 220;
/// Fullscreen swipe settle duration and spring stiffness.
pub const FULLSCREEN_SWIPE_SETTLE_MS: u32 = 400;
pub const FULLSCREEN_SWIPE_SPRING_STIFFNESS: u32 = 400;

/// Status-bar inset cover stacking, above app chrome.
pub const SAFE_AREA_COVER_Z_INDEX: i32 = 1099;
/// Android PiP player stacking: the CSS maximum.
pub const ANDROID_PIP_Z_INDEX: i32 = 2_147_483_647;
/// Cross-tab mini player layer: 4, dropping to 2 on phone
/// layouts so a dismissing bar slides behind navigation, back
/// to 4 at or below 680px where sticky headers sit at 3 and
/// the side navigation rises to 5.
pub const MINI_PLAYER_LAYER_Z_INDEX: i32 = 4;
pub const MINI_PLAYER_LAYER_PHONE_Z_INDEX: i32 = 2;
pub const SIDE_NAV_NARROW_Z_INDEX: i32 = 5;
/// Side navigation backdrop: from 60px, z-index 2, 60% black.
pub const SIDE_NAV_BACKDROP_TOP_PX: f64 = 60.0;
pub const SIDE_NAV_BACKDROP_Z_INDEX: i32 = 2;
pub const SIDE_NAV_BACKDROP_ALPHA: f64 = 0.60;
/// Watch side-nav overlay router view and restore preview.
pub const WATCH_OVERLAY_ROUTER_Z_INDEX: i32 = 1;
pub const WATCH_RESTORE_ROUTER_Z_INDEX: i32 = 3;
/// Inline mini-player drag layer and tab organizer layer.
pub const INLINE_MINI_DRAG_Z_INDEX: i32 = 100;
pub const TAB_ORGANIZER_Z_INDEX: i32 = 1101;

/// Router view margins: 18px block, 10px inline; narrow phone
/// layouts use 68px top, 8px inline, and a bottom margin of
/// navigation plus float gap plus 8px plus progress space.
pub const ROUTER_MARGIN_BLOCK_PX: f64 = 18.0;
pub const ROUTER_MARGIN_INLINE_PX: f64 = 10.0;
pub const ROUTER_NARROW_MARGIN_TOP_PX: f64 = 68.0;
pub const ROUTER_NARROW_MARGIN_INLINE_PX: f64 = 8.0;
pub const ROUTER_NARROW_BOTTOM_EXTRA_PX: f64 = 8.0;
/// Narrow flex-box margins: 60px top, -75px bottom.
pub const FLEX_BOX_NARROW_MARGIN_TOP_PX: f64 = 60.0;
pub const FLEX_BOX_NARROW_MARGIN_BOTTOM_PX: f64 = -75.0;

/// Narrow breakpoint; short-landscape Shorts also need height
/// above 600px, and player rounding drops at aspect 178/125.
pub const NARROW_MAX_WIDTH_PX: f64 = 680.0;
pub const SHORTS_SHORT_HEIGHT_PX: f64 = 600.0;
pub const PLAYER_EDGE_ASPECT: f64 = 178.0 / 125.0;

/// Expanded ambient mode card color share and nav blur.
pub const AMBIENT_CARD_OPACITY: f64 = 0.10;
pub const AMBIENT_NAV_BLUR_PX: f64 = 24.0;

/// Changelog text minimum block size: the smaller of 40vb and
/// 240px; update command inline size between 20em and 36em.
pub const CHANGELOG_TEXT_MIN_VB_SHARE: f64 = 0.40;
pub const CHANGELOG_TEXT_MIN_CAP_PX: f64 = 240.0;
pub const CHANGELOG_COMMAND_MIN_EM: f64 = 20.0;
pub const CHANGELOG_COMMAND_MAX_EM: f64 = 36.0;
/// Changelog code padding 8px/12px, radius 6px by roundness;
/// details padding 0.75em/1em, alert icon 1.25em, bar 0.25em.
pub const CHANGELOG_CODE_PADDING_BLOCK_PX: f64 = 8.0;
pub const CHANGELOG_CODE_PADDING_INLINE_PX: f64 = 12.0;
pub const CHANGELOG_CODE_RADIUS_BASE_PX: f64 = 6.0;
pub const CHANGELOG_ALERT_ICON_EM: f64 = 1.25;
pub const CHANGELOG_ALERT_BAR_EM: f64 = 0.25;

/// Top tab bar height including the reserved scrollbar space.
pub fn top_tab_bar_height_px(scrollbar_space_px: f64) -> f64 {
    TOP_TAB_BAR_BASE_PX + scrollbar_space_px
}

/// Bottom tab bar height including the reserved scrollbar space.
pub fn bottom_tab_bar_height_px(scrollbar_space_px: f64) -> f64 {
    BOTTOM_TAB_BAR_BASE_PX + scrollbar_space_px
}

/// Page header block end: safe-area top plus the top navigation,
/// plus the top tab bar when tabs sit on top.
pub fn page_header_block_end_px(safe_area_top_px: f64, top_tab_bar_px: Option<f64>) -> f64 {
    safe_area_top_px + top_tab_bar_px.unwrap_or(0.0) + TOP_NAV_HEIGHT_PX
}

/// Mobile navigation height: content plus float gap plus the
/// safe-area bottom inset.
pub fn mobile_nav_height_px(content_px: f64, float_gap_px: f64, safe_area_bottom_px: f64) -> f64 {
    content_px + float_gap_px + safe_area_bottom_px
}

/// Desktop navigation rail and expanded widths for a font scale.
pub fn desktop_nav_widths_px(font_scale: f64) -> (f64, f64) {
    let scale = font_scale.max(1.0);
    (
        DESKTOP_NAV_RAIL_BASE_PX * scale,
        DESKTOP_NAV_EXPANDED_BASE_PX * scale,
    )
}

/// Top navigation sticky offset, with the top tab bar when present.
pub fn top_nav_sticky_offset_px(safe_area_top_px: f64, top_tab_bar_px: Option<f64>) -> f64 {
    page_header_block_end_px(safe_area_top_px, top_tab_bar_px)
}

/// Narrow router view bottom margin.
pub fn router_narrow_margin_bottom_px(
    mobile_nav_content_px: f64,
    float_gap_px: f64,
    progress_space_px: f64,
) -> f64 {
    mobile_nav_content_px + float_gap_px + ROUTER_NARROW_BOTTOM_EXTRA_PX + progress_space_px
}

/// Side navigation block size under the top bars: viewport block
/// minus safe area, tab bar, top navigation, and connection
/// status space. Bottom tabs drop the safe area and tab bar
/// from the top instead, starting at 60px.
pub fn side_nav_block_px(
    viewport_block_px: f64,
    safe_area_top_px: f64,
    tab_bar_px: f64,
    connection_status_px: f64,
    top_tabs: bool,
) -> f64 {
    if top_tabs {
        viewport_block_px - safe_area_top_px - tab_bar_px - TOP_NAV_HEIGHT_PX - connection_status_px
    } else {
        viewport_block_px - TOP_NAV_HEIGHT_PX - tab_bar_px - connection_status_px
    }
}

/// Changelog text minimum block size for a viewport block size.
pub fn changelog_text_min_block_px(viewport_block_px: f64) -> f64 {
    (viewport_block_px * CHANGELOG_TEXT_MIN_VB_SHARE).min(CHANGELOG_TEXT_MIN_CAP_PX)
}

/// Custom title bar right inset: viewport inline minus the
/// titlebar area start and width.
pub fn title_bar_inset_right_px(
    viewport_inline_px: f64,
    titlebar_x_px: f64,
    titlebar_width_px: f64,
) -> f64 {
    viewport_inline_px - titlebar_x_px - titlebar_width_px
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tab_bars_reserve_scrollbar_space() {
        assert_eq!(top_tab_bar_height_px(12.0), 44.0);
        assert_eq!(bottom_tab_bar_height_px(12.0), 46.0);
        assert_eq!(top_tab_bar_height_px(0.0), 32.0);
    }

    #[test]
    fn header_and_mobile_nav_stack() {
        assert_eq!(page_header_block_end_px(24.0, None), 84.0);
        assert_eq!(page_header_block_end_px(24.0, Some(44.0)), 128.0);
        assert_eq!(top_nav_sticky_offset_px(0.0, Some(44.0)), 104.0);
        assert_eq!(mobile_nav_height_px(60.0, 12.0, 16.0), 88.0);
        assert_eq!(router_narrow_margin_bottom_px(48.0, 12.0, 0.0), 68.0);
    }

    #[test]
    fn desktop_nav_only_widens() {
        assert_eq!(desktop_nav_widths_px(1.0), (104.0, 200.0));
        assert_eq!(desktop_nav_widths_px(0.8), (104.0, 200.0));
        assert_eq!(desktop_nav_widths_px(1.5), (156.0, 300.0));
    }

    #[test]
    fn side_nav_and_changelog_sizes() {
        assert_eq!(side_nav_block_px(900.0, 24.0, 44.0, 0.0, true), 772.0);
        assert_eq!(side_nav_block_px(900.0, 24.0, 46.0, 10.0, false), 784.0);
        assert_eq!(changelog_text_min_block_px(1000.0), 240.0);
        assert_eq!(changelog_text_min_block_px(400.0), 160.0);
        assert_eq!(title_bar_inset_right_px(1200.0, 0.0, 1020.0), 180.0);
    }
}

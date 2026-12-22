//! The stylesheet geometry of `NavigationPreview.css`
//! (`src/renderer/components/Settings/Appearance/InterfaceCustomizer/NavigationPreview.css`),
//! which `navigation_preview` and `navigation_preview_template`
//! left behind: the zoom-scaled desktop window, the top bar grid and
//! its narrow-container fallback, the rail, and the mobile and
//! floating bottom bars.
//!
//! Caller boundary: Vue rendering, the store, i18n, and the theme
//! custom properties stay with the caller, which supplies the
//! container size and label mode. There is no JavaScript unit test
//! for this stylesheet, so the tests below follow its rules.
//! Preserved quirks: the desktop window zooms down from a typical
//! 1000px window instead of reflowing, the top bar grid needs
//! exactly 432px before it gives up centering the search bar, and
//! the floating bar's radius is half its block size times
//! `--ui-roundness`, so it stays a pill.

/// The desktop window width the zoom is calibrated to:
/// `zoom: min(1, calc(100cqi / 1000px))`.
pub const DESKTOP_WINDOW_REFERENCE_INLINE_PX: f64 = 1000.0;
/// The mobile window's maximum inline size; its border is 6px, the
/// desktop window's 1px.
pub const MOBILE_WINDOW_MAX_INLINE_PX: f64 = 320.0;
pub const MOBILE_WINDOW_BORDER_PX: f64 = 6.0;
pub const WINDOW_BORDER_PX: f64 = 1.0;

/// Top bar block size, gap, and inline padding, in CSS pixels.
pub const TOP_BAR_BLOCK_PX: f64 = 56.0;
pub const TOP_BAR_GAP_PX: f64 = 16.0;
pub const TOP_BAR_PADDING_INLINE_PX: f64 = 16.0;
/// Each top bar grid side: `calc(20px + 16px + 130px)`, the menu
/// icon, the gap, and the logo.
pub const HEADER_SIDE_PX: f64 = 20.0 + 16.0 + 130.0;
/// Search bar block size, minimum and maximum inline size, inline
/// padding, and corner radius factor.
pub const SEARCH_BLOCK_PX: f64 = 36.0;
pub const SEARCH_MIN_INLINE_PX: f64 = 36.0;
pub const SEARCH_MAX_INLINE_PX: f64 = 440.0;
pub const SEARCH_PADDING_INLINE_PX: f64 = 12.0;
pub const SEARCH_RADIUS_FACTOR_PX: f64 = 18.0;
/// Logo inline size (25px icon and 100px wordmark), icon-only logo
/// inline size, top bar icon font size, and profile size and font.
pub const LOGO_INLINE_PX: f64 = 130.0;
pub const LOGO_ICON_INLINE_PX: f64 = 38.0;
pub const TOP_BAR_ICON_FONT_PX: f64 = 20.0;
pub const PROFILE_PX: f64 = 36.0;
pub const PROFILE_FONT_PX: f64 = 18.0;

/// Rail inline size fallback when `--desktop-nav-rail-width` is
/// unset, and the hidden-labels rail inline size.
pub const RAIL_INLINE_FALLBACK_PX: f64 = 104.0;
pub const RAIL_HIDDEN_LABELS_INLINE_PX: f64 = 50.0;
/// Rail top padding, and rail item gap and padding as (block,
/// inline).
pub const RAIL_PADDING_BLOCK_START_PX: f64 = 10.0;
pub const RAIL_ITEM_GAP_PX: f64 = 4.0;
pub const RAIL_ITEM_PADDING_PX: (f64, f64) = (6.0, 4.0);
/// Hidden-labels rail item block size.
pub const RAIL_HIDDEN_LABELS_ITEM_BLOCK_PX: f64 = 50.0;
/// Nav icon (inline, block, font) in the rail, and with hidden
/// labels.
pub const NAV_ICON_PX: (f64, f64, f64) = (64.0, 32.0, 24.0);
pub const NAV_ICON_HIDDEN_LABELS_PX: (f64, f64, f64) = (42.0, 42.0, 20.0);
/// Nav label font size, weight, and line height; the active label
/// is bolder.
pub const NAV_LABEL_FONT_PX: f64 = 12.0;
pub const NAV_LABEL_FONT_WEIGHT: u32 = 500;
pub const NAV_LABEL_FONT_WEIGHT_ACTIVE: u32 = 700;
pub const NAV_LABEL_LINE_HEIGHT_PX: f64 = 16.0;
/// Active nav icon background: the primary color mixed 20% into
/// transparent.
pub const NAV_ICON_ACTIVE_COLOR_MIX_PERCENT: f64 = 20.0;
/// Rail divider block size, inline size less this many pixels, and
/// margin.
pub const RAIL_DIVIDER_BLOCK_PX: f64 = 1.0;
pub const RAIL_DIVIDER_INLINE_LESS_PX: f64 = 24.0;
pub const RAIL_DIVIDER_MARGIN_PX: f64 = 12.0;
/// Channel thumbnail size and block margin.
pub const CHANNEL_PX: f64 = 35.0;
pub const CHANNEL_MARGIN_BLOCK_PX: f64 = 5.0;

/// Placeholder page gaps as (block, inline), padding, minimum card
/// inline size in the auto-fill grid, card gap, and line height.
pub const PAGE_GAP_PX: (f64, f64) = (16.0, 12.0);
pub const PAGE_PADDING_PX: f64 = 16.0;
pub const PAGE_CARD_MIN_INLINE_PX: f64 = 140.0;
pub const CARD_GAP_PX: f64 = 6.0;
pub const LINE_BLOCK_PX: f64 = 10.0;
/// A short placeholder line spans this share of the card.
pub const SHORT_LINE_FRACTION: f64 = 0.6;

/// Bottom bar block sizes, normal and compact-labels, its gap and
/// inline padding.
pub const BOTTOM_BAR_BLOCK_PX: f64 = 60.0;
pub const BOTTOM_BAR_COMPACT_BLOCK_PX: f64 = 48.0;
pub const BOTTOM_BAR_GAP_PX: f64 = 4.0;
pub const BOTTOM_BAR_PADDING_INLINE_PX: f64 = 4.0;
/// Mobile bottom bar nav icon maximum inline size:
/// `min(64px, 100%)`.
pub const BOTTOM_BAR_ICON_MAX_INLINE_PX: f64 = 64.0;
/// Floating bottom bar bottom inset, maximum inline size less this
/// many pixels, inline padding, radius factors (normal and
/// compact), and item inline size.
pub const FLOATING_BAR_INSET_BLOCK_END_PX: f64 = 12.0;
pub const FLOATING_BAR_MAX_INLINE_LESS_PX: f64 = 24.0;
pub const FLOATING_BAR_PADDING_INLINE_PX: f64 = 8.0;
pub const FLOATING_BAR_RADIUS_FACTOR_PX: f64 = 30.0;
pub const FLOATING_BAR_COMPACT_RADIUS_FACTOR_PX: f64 = 24.0;
pub const FLOATING_BAR_ITEM_INLINE_PX: f64 = 64.0;

/// The desktop window's zoom at a container inline size:
/// `min(1, calc(100cqi / 1000px))`, never above 1.
pub fn desktop_zoom(container_inline_px: f64) -> f64 {
    1.0_f64.min(container_inline_px / DESKTOP_WINDOW_REFERENCE_INLINE_PX)
}

/// The mobile window's inline size: `min(100%, 320px)`.
pub fn mobile_window_inline_size_px(container_inline_px: f64) -> f64 {
    container_inline_px.min(MOBILE_WINDOW_MAX_INLINE_PX)
}

/// The container inline size the top bar grid needs: both sides,
/// the search minimum, two gaps, and both inline paddings. The
/// stylesheet's container query switches below this.
pub fn header_grid_min_inline_px() -> f64 {
    2.0 * HEADER_SIDE_PX
        + SEARCH_MIN_INLINE_PX
        + 2.0 * TOP_BAR_GAP_PX
        + 2.0 * TOP_BAR_PADDING_INLINE_PX
}

/// How the top bar lays out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TopBarLayout {
    /// The base flex row (mobile, and desktop without room).
    Flex,
    /// The desktop grid with equal sides centering the search bar.
    Grid,
}

/// The top bar layout: desktop grids the header until the container
/// is narrower than [`header_grid_min_inline_px`], where the search
/// bar takes the remaining space in a flex row instead.
pub fn top_bar_layout(desktop: bool, container_inline_px: f64) -> TopBarLayout {
    if desktop && container_inline_px >= header_grid_min_inline_px() {
        TopBarLayout::Grid
    } else {
        TopBarLayout::Flex
    }
}

/// Search bar corner radius: `calc(18px * var(--ui-roundness))`.
pub fn search_radius_px(ui_roundness: f64) -> f64 {
    SEARCH_RADIUS_FACTOR_PX * ui_roundness
}

/// The rail's inline size: 50px with hidden labels, otherwise the
/// caller's `--desktop-nav-rail-width`, falling back to 104px when
/// the caller did not set it.
pub fn rail_inline_size_px(hidden_labels: bool, rail_width_var_px: Option<f64>) -> f64 {
    if hidden_labels {
        RAIL_HIDDEN_LABELS_INLINE_PX
    } else {
        rail_width_var_px.unwrap_or(RAIL_INLINE_FALLBACK_PX)
    }
}

/// The rail nav icon's (inline, block, font) sizes by label mode.
pub fn nav_icon_px(hidden_labels: bool) -> (f64, f64, f64) {
    if hidden_labels {
        NAV_ICON_HIDDEN_LABELS_PX
    } else {
        NAV_ICON_PX
    }
}

/// Whether a nav label renders, combining the three hiding rules:
/// hidden labels in the rail, compact labels in the bottom bar, and
/// active-only labels on an inactive mobile item. The caller sets
/// only the flags for the bar the item is in.
pub fn nav_label_shown(
    hidden_labels: bool,
    compact_labels: bool,
    active_label_only: bool,
    active: bool,
) -> bool {
    !hidden_labels && !compact_labels && (!active_label_only || active)
}

/// The nav label's font weight: bolder on the active item.
pub fn nav_label_font_weight(active: bool) -> u32 {
    if active {
        NAV_LABEL_FONT_WEIGHT_ACTIVE
    } else {
        NAV_LABEL_FONT_WEIGHT
    }
}

/// Placeholder page columns: one on mobile, otherwise the auto-fill
/// count of `minmax(140px, 1fr)` tracks inside the page padding,
/// with 12px inline gaps between them.
pub fn page_columns(mobile: bool, container_inline_px: f64) -> usize {
    if mobile {
        return 1;
    }
    let content = container_inline_px - 2.0 * PAGE_PADDING_PX;
    let tracks = ((content + PAGE_GAP_PX.1) / (PAGE_CARD_MIN_INLINE_PX + PAGE_GAP_PX.1)).floor();
    if tracks < 1.0 {
        1
    } else {
        tracks as usize
    }
}

/// A short placeholder line's inline size within its card.
pub fn short_line_inline_size_px(card_inline_px: f64) -> f64 {
    card_inline_px * SHORT_LINE_FRACTION
}

/// The bottom bar's block size by label mode.
pub fn bottom_bar_block_size_px(compact_labels: bool) -> f64 {
    if compact_labels {
        BOTTOM_BAR_COMPACT_BLOCK_PX
    } else {
        BOTTOM_BAR_BLOCK_PX
    }
}

/// The mobile bottom bar nav icon's inline size: `min(64px, 100%)`
/// of its item.
pub fn bottom_bar_icon_inline_size_px(item_inline_px: f64) -> f64 {
    BOTTOM_BAR_ICON_MAX_INLINE_PX.min(item_inline_px)
}

/// The floating bottom bar's maximum inline size:
/// `calc(100% - 24px)` of its container.
pub fn floating_bar_max_inline_size_px(container_inline_px: f64) -> f64 {
    container_inline_px - FLOATING_BAR_MAX_INLINE_LESS_PX
}

/// The floating bottom bar's corner radius: half its block size
/// times `--ui-roundness`, 30px normal and 24px compact.
pub fn floating_bar_radius_px(compact_labels: bool, ui_roundness: f64) -> f64 {
    let factor = if compact_labels {
        FLOATING_BAR_COMPACT_RADIUS_FACTOR_PX
    } else {
        FLOATING_BAR_RADIUS_FACTOR_PX
    };
    factor * ui_roundness
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktop_window_zooms_down_from_1000px() {
        assert_eq!(desktop_zoom(1000.0), 1.0);
        assert_eq!(desktop_zoom(1500.0), 1.0);
        assert_eq!(desktop_zoom(500.0), 0.5);
        assert_eq!(desktop_zoom(250.0), 0.25);
    }

    #[test]
    fn mobile_window_caps_at_320() {
        assert_eq!(mobile_window_inline_size_px(500.0), 320.0);
        assert_eq!(mobile_window_inline_size_px(300.0), 300.0);
    }

    #[test]
    fn top_bar_grid_needs_432px() {
        assert_eq!(header_grid_min_inline_px(), 432.0);
        assert_eq!(top_bar_layout(true, 432.0), TopBarLayout::Grid);
        assert_eq!(top_bar_layout(true, 431.0), TopBarLayout::Flex);
        assert_eq!(top_bar_layout(false, 1000.0), TopBarLayout::Flex);
        assert_eq!(search_radius_px(1.0), 18.0);
        assert_eq!(search_radius_px(0.5), 9.0);
    }

    #[test]
    fn rail_and_icon_sizes_by_label_mode() {
        assert_eq!(rail_inline_size_px(false, None), 104.0);
        assert_eq!(rail_inline_size_px(false, Some(88.0)), 88.0);
        assert_eq!(rail_inline_size_px(true, Some(88.0)), 50.0);
        assert_eq!(nav_icon_px(false), (64.0, 32.0, 24.0));
        assert_eq!(nav_icon_px(true), (42.0, 42.0, 20.0));
    }

    #[test]
    fn label_hiding_rules_combine() {
        assert!(nav_label_shown(false, false, false, false));
        assert!(!nav_label_shown(true, false, false, true));
        assert!(!nav_label_shown(false, true, false, true));
        assert!(!nav_label_shown(false, false, true, false));
        assert!(nav_label_shown(false, false, true, true));
        assert_eq!(nav_label_font_weight(true), 700);
        assert_eq!(nav_label_font_weight(false), 500);
    }

    #[test]
    fn page_columns_auto_fill() {
        assert_eq!(page_columns(true, 1000.0), 1);
        // 1000px less padding fits six 140px tracks with 12px gaps.
        assert_eq!(page_columns(false, 1000.0), 6);
        assert_eq!(page_columns(false, 320.0), 1);
        assert_eq!(page_columns(false, 100.0), 1);
        assert_eq!(short_line_inline_size_px(200.0), 120.0);
    }

    #[test]
    fn bottom_and_floating_bar_geometry() {
        assert_eq!(bottom_bar_block_size_px(false), 60.0);
        assert_eq!(bottom_bar_block_size_px(true), 48.0);
        assert_eq!(bottom_bar_icon_inline_size_px(96.0), 64.0);
        assert_eq!(bottom_bar_icon_inline_size_px(48.0), 48.0);
        assert_eq!(floating_bar_max_inline_size_px(390.0), 366.0);
        assert_eq!(floating_bar_radius_px(false, 1.0), 30.0);
        assert_eq!(floating_bar_radius_px(true, 1.0), 24.0);
        assert_eq!(floating_bar_radius_px(false, 0.5), 15.0);
    }
}

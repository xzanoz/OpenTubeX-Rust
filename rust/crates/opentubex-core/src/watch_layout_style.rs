//! The stylesheet geometry of `_watch-layout.scss`
//! (`src/renderer/scss-partials/_watch-layout.scss`), the grid
//! shared by the watch and external media pages: video, info,
//! sidebar, and comments areas in dual-column, theatre, and
//! single-column templates.
//!
//! Caller boundary: the pages' own rules that include these
//! mixins, `helpers/watchLayout.js` theatre animation, the pinned
//! player marking (`useScrollMiniPlayer.js`), dropdown state, and
//! the theme properties (`--top-nav-sticky-offset`, `--bg-color`,
//! `--bg-image`, the fixed-background properties, and
//! `--sidebar-panel-max-block-size`) stay with the caller. There is
//! no JavaScript unit test for this stylesheet, so the tests below
//! follow its rules. Preserved quirks: an absent sidebar always
//! collapses to one column, tablets keep the sidebar beside the
//! player instead of forced theatre, and a pinned player turns
//! the single column into a flex column so it can stick.

/// Container width where the dual column starts; at or below the
/// single column takes over.
pub const DUAL_COLUMN_MIN_PX: f64 = 1051.0;
pub const SINGLE_COLUMN_MAX_PX: f64 = 1050.0;
/// Viewport width at or below which theatre mode is forced on
/// non-tablet layouts.
pub const FORCED_THEATRE_MAX_WIDTH_PX: f64 = 1350.0;
/// Sidebar minimum inline size in the dual column.
pub const SIDEBAR_MIN_INLINE_PX: f64 = 380.0;
/// The player is at most 80vb tall at 16:9.
pub const PLAYER_MAX_BLOCK_SHARE: f64 = 0.80;
/// Card margins: block end, and the sidebar cards' inline margin.
pub const CARD_MARGIN_BLOCK_END_PX: f64 = 16.0;
pub const SIDEBAR_CARD_MARGIN_INLINE_PX: f64 = 8.0;
/// Area stacking: info, comments, and sidebar sit at 2, raised to
/// 3 while an icon dropdown is open; the pinned video sits at 4.
pub const AREA_Z_INDEX: i32 = 2;
pub const AREA_DROPDOWN_Z_INDEX: i32 = 3;
pub const PINNED_VIDEO_Z_INDEX: i32 = 4;
/// Default sticky offset of the pinned video area.
pub const PINNED_TOP_OFFSET_PX: f64 = 60.0;
/// Panel height caps while opening and closing: chapters, then
/// other sidebar panels.
pub const CHAPTERS_PANEL_MAX_BLOCK_PX: f64 = 540.0;
pub const SIDEBAR_PANEL_MAX_BLOCK_PX: f64 = 700.0;
/// Scroll margin of the info area in the dual column.
pub const INFO_SCROLL_MARGIN_PX: f64 = 76.0;

/// The three grid templates, as their `grid-template` values.
pub const DUAL_COLUMN_TEMPLATE: &str =
    "'video video sidebar' 0fr 'info info sidebar' auto 'comments comments sidebar' 1fr / 1fr 1fr 1fr";
pub const THEATRE_TEMPLATE: &str =
    "'video video video' auto 'info info sidebar' auto 'comments comments sidebar' 1fr / 1fr 1fr 1fr";
pub const SINGLE_COLUMN_TEMPLATE: &str =
    "'video' auto 'info' auto 'sidebar' auto 'comments' auto / minmax(0, 1fr)";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WatchTemplate {
    DualColumn,
    Theatre,
    SingleColumn,
}

impl WatchTemplate {
    pub fn grid_template(self) -> &'static str {
        match self {
            Self::DualColumn => DUAL_COLUMN_TEMPLATE,
            Self::Theatre => THEATRE_TEMPLATE,
            Self::SingleColumn => SINGLE_COLUMN_TEMPLATE,
        }
    }

    /// Columns in the template.
    pub fn column_count(self) -> u32 {
        match self {
            Self::SingleColumn => 1,
            _ => 3,
        }
    }
}

/// Whether theatre mode is forced: a viewport at most 1350px wide
/// on a non-tablet layout. Tablets keep the sidebar beside the
/// player whenever the route fits both.
pub fn forced_theatre(viewport_width_px: f64, tablet_layout: bool) -> bool {
    viewport_width_px <= FORCED_THEATRE_MAX_WIDTH_PX && !tablet_layout
}

/// The template that wins, in cascade order: the dual column by
/// default, theatre when forced or chosen in a wide container,
/// then the single column for a narrow container, and always for
/// an absent sidebar.
pub fn template(
    container_inline_px: f64,
    viewport_width_px: f64,
    tablet_layout: bool,
    theatre_chosen: bool,
    no_sidebar: bool,
) -> WatchTemplate {
    if no_sidebar || container_inline_px <= SINGLE_COLUMN_MAX_PX {
        WatchTemplate::SingleColumn
    } else if forced_theatre(viewport_width_px, tablet_layout)
        || (theatre_chosen && container_inline_px >= DUAL_COLUMN_MIN_PX)
    {
        WatchTemplate::Theatre
    } else {
        WatchTemplate::DualColumn
    }
}

/// One column's inline size in the three-column templates.
pub fn column_inline_px(container_inline_px: f64) -> f64 {
    container_inline_px / 3.0
}

/// The sidebar's minimum inline size, only in a wide container.
pub fn sidebar_min_inline_px(container_inline_px: f64) -> Option<f64> {
    (container_inline_px >= DUAL_COLUMN_MIN_PX).then_some(SIDEBAR_MIN_INLINE_PX)
}

/// The player's maximum inline size: 80vb at 16:9.
pub fn player_max_inline_px(viewport_block_px: f64) -> f64 {
    PLAYER_MAX_BLOCK_SHARE * viewport_block_px * 16.0 / 9.0
}

/// An area's stacking order, raised while its dropdown is open so
/// the dropdown is not painted under sibling cards.
pub fn area_z_index(dropdown_open: bool) -> i32 {
    if dropdown_open {
        AREA_DROPDOWN_Z_INDEX
    } else {
        AREA_Z_INDEX
    }
}

/// A panel's height cap while it opens or closes; a resized panel
/// overrides it through `--sidebar-panel-max-block-size`.
pub fn panel_max_block_px(chapters: bool, override_px: Option<f64>) -> f64 {
    override_px.unwrap_or(if chapters {
        CHAPTERS_PANEL_MAX_BLOCK_PX
    } else {
        SIDEBAR_PANEL_MAX_BLOCK_PX
    })
}

/// Whether the pinned-player flex column applies: the layout is
/// marked pinned and the shorts player is not active. It only
/// takes effect inside the single column.
pub fn pinned_column(pinned: bool, shorts_player_active: bool) -> bool {
    pinned && !shorts_player_active
}

/// The info area's scroll margin, only in a wide container.
pub fn info_scroll_margin_px(container_inline_px: f64) -> Option<f64> {
    (container_inline_px >= DUAL_COLUMN_MIN_PX).then_some(INFO_SCROLL_MARGIN_PX)
}

/// The sidebar cards' inline end margin: dropped in forced
/// theatre in a wide container so both side gaps stay equal.
pub fn sidebar_card_margin_inline_end_px(
    container_inline_px: f64,
    viewport_width_px: f64,
    tablet_layout: bool,
) -> f64 {
    if forced_theatre(viewport_width_px, tablet_layout) && container_inline_px >= DUAL_COLUMN_MIN_PX
    {
        0.0
    } else {
        SIDEBAR_CARD_MARGIN_INLINE_PX
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wide_containers_get_the_dual_column() {
        assert_eq!(
            template(1400.0, 1600.0, false, false, false),
            WatchTemplate::DualColumn
        );
        assert_eq!(WatchTemplate::DualColumn.column_count(), 3);
        assert_eq!(column_inline_px(1500.0), 500.0);
        assert_eq!(sidebar_min_inline_px(1051.0), Some(380.0));
        assert_eq!(sidebar_min_inline_px(1050.0), None);
        assert_eq!(info_scroll_margin_px(1400.0), Some(76.0));
        assert_eq!(info_scroll_margin_px(900.0), None);
    }

    #[test]
    fn theatre_is_forced_by_width_but_not_on_tablets() {
        assert!(forced_theatre(1350.0, false));
        assert!(!forced_theatre(1351.0, false));
        assert!(!forced_theatre(1200.0, true));
        assert_eq!(
            template(1400.0, 1350.0, false, false, false),
            WatchTemplate::Theatre
        );
        assert_eq!(
            template(1400.0, 1200.0, true, false, false),
            WatchTemplate::DualColumn
        );
        assert_eq!(
            template(1400.0, 1600.0, false, true, false),
            WatchTemplate::Theatre
        );
        assert_eq!(WatchTemplate::Theatre.grid_template(), THEATRE_TEMPLATE);
    }

    #[test]
    fn narrow_containers_and_no_sidebar_collapse() {
        assert_eq!(
            template(1050.0, 1600.0, false, true, false),
            WatchTemplate::SingleColumn
        );
        assert_eq!(
            template(1400.0, 1200.0, false, false, true),
            WatchTemplate::SingleColumn
        );
        assert_eq!(WatchTemplate::SingleColumn.column_count(), 1);
    }

    #[test]
    fn player_cap_panels_and_stacking() {
        assert_eq!(player_max_inline_px(900.0), 1280.0);
        assert_eq!(panel_max_block_px(true, None), 540.0);
        assert_eq!(panel_max_block_px(false, None), 700.0);
        assert_eq!(panel_max_block_px(true, Some(620.0)), 620.0);
        assert_eq!(area_z_index(false), 2);
        assert_eq!(area_z_index(true), 3);
        assert!(pinned_column(true, false));
        assert!(!pinned_column(true, true));
        assert!(!pinned_column(false, false));
    }

    #[test]
    fn forced_theatre_drops_the_sidebar_end_margin() {
        assert_eq!(
            sidebar_card_margin_inline_end_px(1400.0, 1350.0, false),
            0.0
        );
        assert_eq!(
            sidebar_card_margin_inline_end_px(1400.0, 1600.0, false),
            8.0
        );
        assert_eq!(sidebar_card_margin_inline_end_px(900.0, 1200.0, false), 8.0);
        assert_eq!(sidebar_card_margin_inline_end_px(1400.0, 1200.0, true), 8.0);
    }
}

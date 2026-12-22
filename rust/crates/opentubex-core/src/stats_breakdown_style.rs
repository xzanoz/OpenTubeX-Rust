//! The stylesheet geometry of `StatsBreakdown.css`
//! (`src/renderer/views/Stats/StatsBreakdown.css`), the breakdown
//! card on the stats page: heading, tabs, and ranked rows with bars.
//!
//! Caller boundary: Vue rendering, the row data and bar widths,
//! navigation from interactive rows, and theme custom properties
//! (`--shape-corner-*`, `--primary-color`, `--secondary-card-bg-color`,
//! `--tertiary-text-color`, `--primary-text-color`, `--motion-*`,
//! `--card-bg-blur`) stay with the caller. No JavaScript unit test
//! covers this stylesheet, so the tests follow its rules. Preserved
//! quirks: the heading stacks below a 520px container (not viewport),
//! row meta wraps instead of ellipsising at or below 680px viewport,
//! and a bar fill never shrinks below 6px however small its share.

pub const CARD_MARGIN_BLOCK_START_PX: f64 = 14.0;
pub const CARD_PADDING_PX: f64 = 22.0;
pub const CARD_PADDING_NARROW_PX: f64 = 16.0;
pub const HEADING_GAP_PX: f64 = 12.0;
pub const HEADING_MARGIN_BLOCK_END_PX: f64 = 16.0;
pub const HEADING_STACKED_GAP_PX: f64 = 20.0;
pub const HEADING_STACK_CONTAINER_BELOW_PX: f64 = 520.0;
pub const SCALE_PADDING_BLOCK_PX: f64 = 7.0;
pub const SCALE_PADDING_INLINE_PX: f64 = 12.0;
pub const SCALE_PRIMARY_MIX: f64 = 0.16;
pub const ACTIONS_GAP_BLOCK_PX: f64 = 8.0;
pub const ACTIONS_GAP_INLINE_PX: f64 = 12.0;
pub const TABS_MARGIN_BLOCK_END_PX: f64 = 12.0;
pub const SORT_SELECT_MIN_PX: f64 = 160.0;
pub const LIST_GAP_PX: f64 = 2.0;
pub const ROW_GAP_PX: f64 = 14.0;
pub const ROW_GAP_NARROW_PX: f64 = 10.0;
pub const ROW_PADDING_BLOCK_PX: f64 = 10.0;
pub const ROW_PADDING_INLINE_PX: f64 = 12.0;
pub const ROW_PADDING_INLINE_NARROW_PX: f64 = 8.0;
pub const ROW_HOVER_TEXT_MIX: f64 = 0.08;
pub const FOCUS_OUTLINE_PX: f64 = 2.0;
pub const FOCUS_OUTLINE_OFFSET_PX: f64 = -2.0;
pub const AVATAR_SIZE_PX: f64 = 36.0;
pub const ROW_MAIN_GAP_PX: f64 = 6.0;
pub const ROW_TITLE_GAP_PX: f64 = 12.0;
pub const BAR_BLOCK_PX: f64 = 6.0;
pub const BAR_TRACK_TEXT_MIX: f64 = 0.12;
pub const BAR_FILL_MIN_INLINE_PX: f64 = 6.0;
pub const EMPTY_MARGIN_BLOCK_PX: f64 = 24.0;
pub const FOOTER_MARGIN_BLOCK_START_PX: f64 = 12.0;
pub const NARROW_VIEWPORT_MAX_PX: f64 = 680.0;
pub const EYEBROW_FONT_REM: f64 = 0.75;
pub const HEADING_FONT_REM: f64 = 1.375;
pub const META_FONT_REM: f64 = 0.78;

/// Whether the viewport is in the narrow layout (`width <= 680px`).
pub fn narrow(viewport_px: f64) -> bool {
    viewport_px <= NARROW_VIEWPORT_MAX_PX
}

/// Card padding: 22px, or 16px on narrow viewports.
pub fn card_padding_px(viewport_px: f64) -> f64 {
    if narrow(viewport_px) {
        CARD_PADDING_NARROW_PX
    } else {
        CARD_PADDING_PX
    }
}

/// Card corner token: large-increased, or large when narrow.
pub fn card_radius_token(viewport_px: f64) -> &'static str {
    if narrow(viewport_px) {
        "--shape-corner-large"
    } else {
        "--shape-corner-large-increased"
    }
}

/// Whether the breakdown heading stacks: container strictly below
/// 520px, so exactly 520px stays in a row.
pub fn heading_stacked(container_inline_px: f64) -> bool {
    container_inline_px < HEADING_STACK_CONTAINER_BELOW_PX
}

/// Heading gap: 20px stacked (room for the select's floating label),
/// 12px in a row.
pub fn heading_gap_px(container_inline_px: f64) -> f64 {
    if heading_stacked(container_inline_px) {
        HEADING_STACKED_GAP_PX
    } else {
        HEADING_GAP_PX
    }
}

/// Row gap and inline padding shrink on narrow viewports.
pub fn row_gap_px(viewport_px: f64) -> f64 {
    if narrow(viewport_px) {
        ROW_GAP_NARROW_PX
    } else {
        ROW_GAP_PX
    }
}

pub fn row_padding_inline_px(viewport_px: f64) -> f64 {
    if narrow(viewport_px) {
        ROW_PADDING_INLINE_NARROW_PX
    } else {
        ROW_PADDING_INLINE_PX
    }
}

/// Row main column inline size: the row minus both inline paddings,
/// the 36px avatar or group icon, and the two gaps around it. The
/// `minmax(0, 1fr)` column can shrink to zero, never below.
pub fn row_main_inline_px(row_inline_px: f64, viewport_px: f64) -> f64 {
    let used =
        2.0 * row_padding_inline_px(viewport_px) + AVATAR_SIZE_PX + 2.0 * row_gap_px(viewport_px);
    (row_inline_px - used).max(0.0)
}

/// List block size for `rows` rows of `row_block_px` each, with the
/// 2px grid gap only between rows.
pub fn list_block_px(rows: u32, row_block_px: f64) -> f64 {
    if rows == 0 {
        0.0
    } else {
        rows as f64 * row_block_px + (rows - 1) as f64 * LIST_GAP_PX
    }
}

/// Bar fill inline size for a share of the track: the share of the
/// track, but never below the 6px minimum and never past the track.
/// A zero share still shows the 6px minimum, per `min-inline-size`.
pub fn bar_fill_inline_px(track_inline_px: f64, share: f64) -> f64 {
    (track_inline_px * share)
        .max(BAR_FILL_MIN_INLINE_PX)
        .min(track_inline_px)
}

/// Row cursor: pointer only on interactive rows.
pub fn row_cursor(interactive: bool) -> &'static str {
    if interactive {
        "pointer"
    } else {
        "auto"
    }
}

/// Hover background text mix: 8% only on interactive rows.
pub fn row_hover_mix(interactive: bool, hover: bool) -> Option<f64> {
    (interactive && hover).then_some(ROW_HOVER_TEXT_MIX)
}

/// Row meta wrapping: normal (wraps) on narrow viewports, nowrap
/// with ellipsis otherwise.
pub fn row_meta_white_space(viewport_px: f64) -> &'static str {
    if narrow(viewport_px) {
        "normal"
    } else {
        "nowrap"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn narrow_breakpoint_is_inclusive() {
        assert!(narrow(680.0));
        assert!(!narrow(680.5));
        assert_eq!(card_padding_px(680.0), 16.0);
        assert_eq!(card_padding_px(681.0), 22.0);
        assert_eq!(card_radius_token(680.0), "--shape-corner-large");
        assert_eq!(card_radius_token(681.0), "--shape-corner-large-increased");
        assert_eq!(row_meta_white_space(680.0), "normal");
        assert_eq!(row_meta_white_space(681.0), "nowrap");
    }

    #[test]
    fn heading_stacks_below_520_container() {
        assert!(heading_stacked(519.0));
        assert!(!heading_stacked(520.0));
        assert_eq!(heading_gap_px(400.0), 20.0);
        assert_eq!(heading_gap_px(520.0), 12.0);
    }

    #[test]
    fn row_main_loses_padding_avatar_and_gaps() {
        assert_eq!(row_main_inline_px(400.0, 800.0), 400.0 - 24.0 - 36.0 - 28.0);
        assert_eq!(row_main_inline_px(400.0, 680.0), 400.0 - 16.0 - 36.0 - 20.0);
        assert_eq!(row_main_inline_px(50.0, 800.0), 0.0);
    }

    #[test]
    fn list_gaps_only_between_rows() {
        assert_eq!(list_block_px(0, 60.0), 0.0);
        assert_eq!(list_block_px(1, 60.0), 60.0);
        assert_eq!(list_block_px(3, 60.0), 184.0);
    }

    #[test]
    fn bar_fill_keeps_minimum_and_track_cap() {
        assert_eq!(bar_fill_inline_px(200.0, 0.5), 100.0);
        assert_eq!(bar_fill_inline_px(200.0, 0.0), 6.0);
        assert_eq!(bar_fill_inline_px(200.0, 1.5), 200.0);
        assert_eq!(bar_fill_inline_px(4.0, 0.0), 4.0);
    }

    #[test]
    fn interactive_rows_get_pointer_and_hover() {
        assert_eq!(row_cursor(true), "pointer");
        assert_eq!(row_cursor(false), "auto");
        assert_eq!(row_hover_mix(true, true), Some(0.08));
        assert_eq!(row_hover_mix(true, false), None);
        assert_eq!(row_hover_mix(false, true), None);
    }
}

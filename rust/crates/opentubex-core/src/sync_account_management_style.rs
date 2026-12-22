//! The stylesheet geometry of `SyncAccountManagement.css`
//! (`src/renderer/components/Settings/Sync/SyncAccountManagement.css`),
//! the sync account card with its segmented session list.
//!
//! Caller boundary: Vue rendering, session data and which
//! session is current, theme custom properties, container
//! sizes, and form handling stay with the caller. There is no
//! JavaScript unit test for this stylesheet, so the tests below
//! follow its rules. Preserved quirks: the session details grid
//! is 2 columns by default, 4 at container widths from 54rem,
//! and 1 below 22rem (note the strict `<` there against the
//! inclusive `>=` at 54rem); the current session mixes 14%
//! primary into its card while device icons mix 16%, and the
//! current device icon goes solid primary; and at 480px and
//! below both icons vanish and the card becomes one column,
//! while the 700px rules still apply underneath.

/// Card padding in rem, and its value at widths up to 700px.
pub const CARD_PADDING_REM: f64 = 1.25;
pub const CARD_PADDING_NARROW_REM: f64 = 1.0;
pub const NARROW_BREAKPOINT_PX: f64 = 700.0;
/// Viewport width at or below which icons hide and the session
/// card becomes a single column.
pub const SMALL_BREAKPOINT_PX: f64 = 480.0;
/// Card max inline size in rem.
pub const CARD_MAX_REM: f64 = 64.0;
/// Header gap, end margin, and title gap in rem.
pub const HEADER_GAP_REM: f64 = 1.0;
pub const HEADER_MARGIN_END_REM: f64 = 1.25;
pub const TITLE_GAP_REM: f64 = 0.875;
/// Management icon square and font size in rem.
pub const ICON_REM: f64 = 2.75;
pub const ICON_FONT_REM: f64 = 1.25;
/// Heading font size/weight and header text line height.
pub const HEADING_FONT_REM: f64 = 1.25;
pub const HEADING_WEIGHT: u32 = 600;
pub const HEADER_TEXT_LINE_HEIGHT: f64 = 1.4;
/// Action button minimum square in px.
pub const ACTION_MIN_PX: f64 = 44.0;
/// Session actions gap in rem.
pub const SESSION_ACTIONS_GAP_REM: f64 = 0.5;
/// Segmented session list gap in px.
pub const LIST_GAP_PX: f64 = 2.0;
/// Session card gap and padding in rem; narrow padding.
pub const SESSION_GAP_REM: f64 = 1.0;
pub const SESSION_PADDING_REM: f64 = 1.25;
pub const SESSION_PADDING_NARROW_REM: f64 = 1.0;
/// Current session card primary mix share.
pub const CURRENT_SESSION_MIX: f64 = 0.14;
/// Device icon square, font size, and primary mix share.
pub const DEVICE_ICON_REM: f64 = 3.5;
pub const DEVICE_ICON_FONT_REM: f64 = 1.5;
pub const DEVICE_ICON_MIX: f64 = 0.16;
/// Session summary gaps and minimum block size in rem.
pub const SUMMARY_GAP_REM: (f64, f64) = (0.5, 0.75);
pub const SUMMARY_MIN_BLOCK_REM: f64 = 2.75;
/// Session name font size and weight.
pub const NAME_FONT_REM: f64 = 1.125;
pub const NAME_WEIGHT: u32 = 600;
/// Current badge font size, weight, and paddings in rem.
pub const BADGE_FONT_REM: f64 = 0.75;
pub const BADGE_WEIGHT: u32 = 600;
pub const BADGE_PADDING_REM: (f64, f64) = (0.375, 0.625);
/// Details grid gap, block margins, and column breakpoints.
pub const DETAILS_GAP_REM: f64 = 0.375;
pub const DETAILS_MARGIN_BLOCK_REM: (f64, f64) = (0.75, 0.0);
pub const DETAILS_WIDE_CONTAINER_REM: f64 = 54.0;
pub const DETAILS_NARROW_CONTAINER_REM: f64 = 22.0;
/// Detail cell paddings and its text-color mix share.
pub const DETAIL_CELL_PADDING_REM: (f64, f64) = (0.625, 0.75);
pub const DETAIL_CELL_MIX: f64 = 0.05;
/// Detail term font size, line height, gap, and icon size.
pub const TERM_FONT_REM: f64 = 0.75;
pub const TERM_LINE_HEIGHT: f64 = 1.3;
pub const TERM_GAP_REM: f64 = 0.4;
pub const TERM_ICON_REM: f64 = 1.0;
/// Detail value font size, weight, line height, top margin,
/// and inline-start margin (icon plus term gap).
pub const VALUE_FONT_REM: f64 = 0.9;
pub const VALUE_WEIGHT: u32 = 500;
pub const VALUE_LINE_HEIGHT: f64 = 1.35;
pub const VALUE_MARGIN_TOP_REM: f64 = 0.25;
pub const VALUE_MARGIN_INLINE_START_REM: f64 = 1.4;
/// Rename form gap and field max inline size in rem.
pub const RENAME_GAP_REM: f64 = 0.75;
pub const FIELD_MAX_REM: f64 = 32.0;
/// Error color fallback.
pub const ERROR_COLOR_FALLBACK: &str = "#c62828";

/// Card padding for a viewport width: 1rem at widths up to and
/// including 700px, otherwise 1.25rem.
pub fn card_padding_rem(viewport_width_px: f64) -> f64 {
    if viewport_width_px <= NARROW_BREAKPOINT_PX {
        CARD_PADDING_NARROW_REM
    } else {
        CARD_PADDING_REM
    }
}

/// Session card padding, same breakpoint as the card.
pub fn session_padding_rem(viewport_width_px: f64) -> f64 {
    if viewport_width_px <= NARROW_BREAKPOINT_PX {
        SESSION_PADDING_NARROW_REM
    } else {
        SESSION_PADDING_REM
    }
}

/// Session card grid columns: 1 at widths up to and including
/// 480px, 2 up to and including 700px, otherwise 3
/// (`auto minmax(0, 1fr) auto`).
pub fn session_columns(viewport_width_px: f64) -> u32 {
    if viewport_width_px <= SMALL_BREAKPOINT_PX {
        1
    } else if viewport_width_px <= NARROW_BREAKPOINT_PX {
        2
    } else {
        3
    }
}

/// Session actions grid column: 1 in the single-column layout,
/// 2 in the two-column layout, `None` (flowing) when wide.
pub fn session_actions_column(viewport_width_px: f64) -> Option<u32> {
    if viewport_width_px <= SMALL_BREAKPOINT_PX {
        Some(1)
    } else if viewport_width_px <= NARROW_BREAKPOINT_PX {
        Some(2)
    } else {
        None
    }
}

/// Session actions justification: start in the narrow layouts
/// (the 700px rule), center when wide.
pub fn session_actions_justify(viewport_width_px: f64) -> &'static str {
    if viewport_width_px <= NARROW_BREAKPOINT_PX {
        "flex-start"
    } else {
        "center"
    }
}

/// Header alignment: flex-start at widths up to and including
/// 480px, center otherwise.
pub fn header_align(viewport_width_px: f64) -> &'static str {
    if viewport_width_px <= SMALL_BREAKPOINT_PX {
        "flex-start"
    } else {
        "center"
    }
}

/// Whether the management and device icons show: both hide at
/// widths up to and including 480px.
pub fn icons_shown(viewport_width_px: f64) -> bool {
    viewport_width_px > SMALL_BREAKPOINT_PX
}

/// Details grid columns for a container inline size: 4 from
/// 54rem, 1 below 22rem, otherwise 2.
pub fn details_columns(container_rem: f64) -> u32 {
    if container_rem >= DETAILS_WIDE_CONTAINER_REM {
        4
    } else if container_rem < DETAILS_NARROW_CONTAINER_REM {
        1
    } else {
        2
    }
}

/// Corner radius token for a session card corner:
/// large-increased on the outer corners of the first/last
/// cards, extra-small elsewhere.
pub fn session_radius_token(is_first: bool, is_last: bool, is_start_corner: bool) -> &'static str {
    let outer = (is_first && is_start_corner) || (is_last && !is_start_corner);
    if outer {
        "--shape-corner-large-increased"
    } else {
        "--shape-corner-extra-small"
    }
}

/// Session card primary mix: 14% for the current session,
/// `None` (plain card background) otherwise.
pub fn session_primary_mix(current: bool) -> Option<f64> {
    if current {
        Some(CURRENT_SESSION_MIX)
    } else {
        None
    }
}

/// Device icon primary mix: 16% normally, `None` for the
/// current session where the icon is solid primary.
pub fn device_icon_primary_mix(current: bool) -> Option<f64> {
    if current {
        None
    } else {
        Some(DEVICE_ICON_MIX)
    }
}

/// Block size of the session list: cards plus 2px gaps, in px.
pub fn list_block_px(count: u32, card_block_px: f64) -> f64 {
    if count == 0 {
        0.0
    } else {
        count as f64 * card_block_px + (count - 1) as f64 * LIST_GAP_PX
    }
}

/// Rename field inline size: `min(100%, 32rem)`.
pub fn rename_field_inline_rem(container_rem: f64) -> f64 {
    container_rem.min(FIELD_MAX_REM)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn padding_shrinks_at_700_inclusive() {
        assert_eq!(card_padding_rem(701.0), 1.25);
        assert_eq!(card_padding_rem(700.0), 1.0);
        assert_eq!(session_padding_rem(700.0), 1.0);
        assert_eq!(session_padding_rem(480.0), 1.0);
    }

    #[test]
    fn session_columns_follow_both_breakpoints() {
        assert_eq!(session_columns(1200.0), 3);
        assert_eq!(session_columns(701.0), 3);
        assert_eq!(session_columns(700.0), 2);
        assert_eq!(session_columns(481.0), 2);
        assert_eq!(session_columns(480.0), 1);
        assert_eq!(session_actions_column(1200.0), None);
        assert_eq!(session_actions_column(700.0), Some(2));
        assert_eq!(session_actions_column(480.0), Some(1));
        assert_eq!(session_actions_justify(700.0), "flex-start");
        assert_eq!(session_actions_justify(701.0), "center");
    }

    #[test]
    fn small_width_hides_icons_and_top_aligns_header() {
        assert!(icons_shown(481.0));
        assert!(!icons_shown(480.0));
        assert_eq!(header_align(480.0), "flex-start");
        assert_eq!(header_align(481.0), "center");
    }

    #[test]
    fn details_columns_use_container_breakpoints() {
        assert_eq!(details_columns(54.0), 4);
        assert_eq!(details_columns(80.0), 4);
        assert_eq!(details_columns(53.9), 2);
        assert_eq!(details_columns(22.0), 2);
        assert_eq!(details_columns(21.9), 1);
    }

    #[test]
    fn current_session_mixes_differ_by_element() {
        assert_eq!(session_primary_mix(true), Some(0.14));
        assert_eq!(session_primary_mix(false), None);
        assert_eq!(device_icon_primary_mix(false), Some(0.16));
        assert_eq!(device_icon_primary_mix(true), None);
    }

    #[test]
    fn segmented_corners_and_list_geometry() {
        assert_eq!(
            session_radius_token(true, false, true),
            "--shape-corner-large-increased"
        );
        assert_eq!(
            session_radius_token(false, false, true),
            "--shape-corner-extra-small"
        );
        assert_eq!(
            session_radius_token(false, true, false),
            "--shape-corner-large-increased"
        );
        assert_eq!(list_block_px(2, 100.0), 202.0);
        assert_eq!(list_block_px(0, 100.0), 0.0);
        assert_eq!(rename_field_inline_rem(40.0), 32.0);
        assert_eq!(rename_field_inline_rem(20.0), 20.0);
        assert_eq!(VALUE_MARGIN_INLINE_START_REM, TERM_ICON_REM + TERM_GAP_REM);
    }
}

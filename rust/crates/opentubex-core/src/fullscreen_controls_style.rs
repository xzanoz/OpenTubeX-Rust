//! Stylesheet geometry of `fullscreenControls.css`
//! (`src/renderer/components/FtShakaVideoPlayer/opentubex/fullscreenControls.css`):
//! fullscreen dock actions, SponsorBlock notices, edge-button hit
//! areas, and paused or seek-only hiding.
//!
//! Caller boundary: player classes and state, Shaka DOM, applying
//! styles, and custom properties (`--side-panel-width`,
//! `--safe-area-inset-bottom`, `--mobile-fullscreen-actions-*`,
//! `--sponsorblock-notice-*`) stay with the caller. No JavaScript
//! unit test covers this stylesheet; tests follow its rules.
//! Preserved quirks: short portrait reserves zero footer space yet
//! pads the sheet by 62px plus the safe inset, and edge hit areas
//! extend 2vw outward but only 8px on the other sides.

pub const DOCK_ACTIONS_GAP_PX: f64 = 24.0;
pub const NARROW_DOCK_MAX_WIDTH_PX: f64 = 260.0;
pub const NARROW_ACTIONS_INSET_PX: f64 = 12.0;
pub const ACTIONS_MAX_BLOCK_PX: f64 = 50.0;
pub const DEFAULT_MOBILE_BLOCK_END_PX: f64 = 82.0;
pub const SHORT_PORTRAIT_MAX_HEIGHT_PX: f64 = 700.0;
pub const SHORT_PORTRAIT_Z_INDEX: i32 = 9;
pub const EDGE_HIT_PX: f64 = 8.0;
pub const EDGE_HIT_OUTWARD_VW: f64 = 2.0;
pub const PAUSED_FADE_MS: u32 = 150;
pub const PAUSED_ACTIONS_SECOND_FADE_MS: u32 = 250;

/// Floating actions sit beside the open dock, not under it.
pub fn dock_actions_inline_end_px(side_panel_width_px: f64) -> f64 {
    side_panel_width_px + DOCK_ACTIONS_GAP_PX
}

/// At high UI scale a dock can fill a viewport this narrow.
pub fn narrow_dock(width_px: f64) -> bool {
    width_px <= NARROW_DOCK_MAX_WIDTH_PX
}

/// Narrow-dock actions clear the bottom safe area by 12px.
pub fn narrow_actions_block_end_px(safe_bottom_px: f64) -> f64 {
    safe_bottom_px + NARROW_ACTIONS_INSET_PX
}

/// Footer space reserved for visible narrow-dock actions: their
/// block size, defaulting to 50px.
pub fn narrow_footer_space_px(dock_visible: bool, actions_block_px: Option<f64>) -> Option<f64> {
    dock_visible.then(|| actions_block_px.unwrap_or(ACTIONS_MAX_BLOCK_PX))
}

/// Portrait actions start above the lower 30% dock sheet.
pub fn portrait_actions_block_end_px(height_px: f64, mobile_block_end_px: Option<f64>) -> f64 {
    0.70 * height_px + mobile_block_end_px.unwrap_or(DEFAULT_MOBILE_BLOCK_END_PX)
}

/// Portrait actions fit between the sheet and the SponsorBlock
/// notice reserve (at least 52px, else notice plus 16px).
pub fn portrait_actions_max_block_px(
    height_px: f64,
    mobile_block_end_px: Option<f64>,
    notice_block_px: Option<f64>,
) -> f64 {
    0.30 * height_px
        - mobile_block_end_px.unwrap_or(DEFAULT_MOBILE_BLOCK_END_PX)
        - 52.0_f64.max(notice_block_px.unwrap_or(0.0) + 16.0)
}

/// Skipped-segment notice bottom in portrait: above the sheet,
/// capped so the notice stays inside the player with 8px spare.
pub fn portrait_skipped_bottom_px(
    height_px: f64,
    notice_bottom_px: f64,
    notice_block_px: Option<f64>,
) -> f64 {
    (0.70 * height_px + notice_bottom_px).min(height_px - notice_block_px.unwrap_or(0.0) - 8.0)
}

/// Short portrait video cannot fit controls and panel actions, so
/// actions drop to the safe bottom (at least 12px), capped 50px.
pub fn short_portrait(height_px: f64) -> bool {
    height_px <= SHORT_PORTRAIT_MAX_HEIGHT_PX
}

pub fn short_portrait_actions_block_end_px(safe_bottom_px: f64) -> f64 {
    NARROW_ACTIONS_INSET_PX.max(safe_bottom_px)
}

/// Sheet bottom padding in short portrait: 62px plus safe inset.
pub fn short_portrait_sheet_padding_px(safe_bottom_px: f64) -> f64 {
    62.0 + short_portrait_actions_block_end_px(safe_bottom_px)
}

/// SponsorBlock submission menu clears the dock by 2% of width.
pub fn sponsor_submission_inline_end_px(side_panel_width_px: f64, width_px: f64) -> f64 {
    side_panel_width_px + 0.02 * width_px
}

/// Skipped notice clears the dock, capped inside the player.
pub fn skipped_inline_end_px(
    side_panel_width_px: f64,
    width_px: f64,
    notice_inline_px: Option<f64>,
) -> f64 {
    sponsor_submission_inline_end_px(side_panel_width_px, width_px)
        .min(width_px - notice_inline_px.unwrap_or(0.0) - 8.0)
}

/// Edge-button `::before` insets (top, right, bottom, left) in px,
/// with the outward side given separately in vw: Shaka keeps the
/// bottom controls at 98% width, so outer edges reach the button.
pub fn edge_hit_insets_px(first: bool, viewport_width_px: f64) -> (f64, f64, f64, f64) {
    let outward = EDGE_HIT_OUTWARD_VW / 100.0 * viewport_width_px;
    if first {
        (-EDGE_HIT_PX, -EDGE_HIT_PX, -EDGE_HIT_PX, -outward)
    } else {
        (-EDGE_HIT_PX, -outward, -EDGE_HIT_PX, -EDGE_HIT_PX)
    }
}

/// Paused-and-unrevealed interface parts (title, actions, controls)
/// fade out and stop taking clicks when their hide setting is on.
pub fn paused_hidden(paused: bool, revealed: bool, hide_setting: bool) -> bool {
    paused && !revealed && hide_setting
}

/// Seek-only touch seeking hides everything but seek bar and time.
pub fn seek_only_hidden(seek_only: bool) -> bool {
    seek_only
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dock_actions_and_notices_clear_the_panel() {
        assert_eq!(dock_actions_inline_end_px(320.0), 344.0);
        assert_eq!(sponsor_submission_inline_end_px(320.0, 1000.0), 340.0);
        assert_eq!(skipped_inline_end_px(320.0, 1000.0, Some(200.0)), 340.0);
        assert_eq!(skipped_inline_end_px(320.0, 1000.0, Some(700.0)), 292.0);
        assert_eq!(skipped_inline_end_px(320.0, 1000.0, None), 340.0);
    }

    #[test]
    fn narrow_and_short_breakpoints_are_inclusive() {
        assert!(narrow_dock(260.0));
        assert!(!narrow_dock(261.0));
        assert_eq!(narrow_actions_block_end_px(20.0), 32.0);
        assert_eq!(narrow_footer_space_px(true, None), Some(50.0));
        assert_eq!(narrow_footer_space_px(true, Some(44.0)), Some(44.0));
        assert_eq!(narrow_footer_space_px(false, None), None);
        assert!(short_portrait(700.0));
        assert!(!short_portrait(701.0));
        assert_eq!(short_portrait_actions_block_end_px(4.0), 12.0);
        assert_eq!(short_portrait_sheet_padding_px(20.0), 82.0);
    }

    #[test]
    fn portrait_actions_sit_above_the_sheet() {
        assert_eq!(portrait_actions_block_end_px(1000.0, None), 782.0);
        assert_eq!(portrait_actions_max_block_px(1000.0, None, None), 166.0);
        assert_eq!(
            portrait_actions_max_block_px(1000.0, Some(50.0), Some(60.0)),
            174.0
        );
        assert_eq!(portrait_skipped_bottom_px(1000.0, 10.0, Some(40.0)), 710.0);
        assert_eq!(portrait_skipped_bottom_px(1000.0, 400.0, Some(40.0)), 952.0);
    }

    #[test]
    fn edge_hits_extend_outward_and_paused_parts_hide() {
        assert_eq!(edge_hit_insets_px(true, 1000.0), (-8.0, -8.0, -8.0, -20.0));
        assert_eq!(edge_hit_insets_px(false, 1000.0), (-8.0, -20.0, -8.0, -8.0));
        assert!(paused_hidden(true, false, true));
        assert!(!paused_hidden(true, true, true));
        assert!(!paused_hidden(true, false, false));
        assert!(seek_only_hidden(true));
    }
}

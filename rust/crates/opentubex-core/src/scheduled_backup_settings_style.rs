//! The stylesheet geometry of `ScheduledBackupSettings.css`
//! (`src/renderer/components/Settings/Data/ScheduledBackupSettings.css`):
//! the centered description text, the backup folder choice, and the
//! wrapping row of backup controls.
//!
//! Caller boundary: Vue rendering, the backup state, and the theme
//! custom properties (`--secondary-text-color`,
//! `--settings-control-margin`, `--select-indicator-space`,
//! `--settings-marker-gutter`) stay with the caller. There is no
//! JavaScript unit test for this stylesheet, so the tests below
//! follow its rules. Preserved quirk: the select's inline margins
//! are mirror images, `max(0px, indicator - gutter)` before it and
//! `max(0px, gutter - indicator)` after it, so at most one of them
//! is ever non-zero and the select's field stays centered between
//! the marker gutter and its own indicator space.

/// Description font size relative to the inherited size
/// (`font-size: 0.9em`), centered, in the secondary text color.
pub const DESCRIPTION_FONT_EM: f64 = 0.9;
/// Gap between the backup controls, both axes (`gap: 24px`).
pub const CONTROLS_GAP_PX: f64 = 24.0;
/// Each control's flex basis: `flex: 1 1 220px` with
/// `min-inline-size: 0`, so controls grow to share a row evenly
/// but wrap once a row cannot give each of them 220px.
pub const CONTROL_FLEX_BASIS_PX: f64 = 220.0;
/// Fallback for `--settings-marker-gutter` when the theme does not
/// set it: `var(--settings-marker-gutter, 0px)`.
pub const MARKER_GUTTER_FALLBACK_PX: f64 = 0.0;

/// The description's font size at a given inherited size.
pub fn description_font_px(inherited_font_px: f64) -> f64 {
    inherited_font_px * DESCRIPTION_FONT_EM
}

/// The block-end margin of the last status paragraph: the theme's
/// `--settings-control-margin`, passed through unchanged.
pub fn status_last_margin_block_end_px(settings_control_margin_px: f64) -> f64 {
    settings_control_margin_px
}

/// How many controls fit on one row of the wrapping flex line:
/// each needs its 220px basis plus a 24px gap before the next, and
/// a row always holds at least one control.
pub fn controls_per_row(container_inline_px: f64) -> usize {
    let fit = ((container_inline_px + CONTROLS_GAP_PX) / (CONTROL_FLEX_BASIS_PX + CONTROLS_GAP_PX))
        .floor();
    if fit < 1.0 {
        1
    } else {
        fit as usize
    }
}

/// A control's inline size: the controls on its row grow equally
/// (`flex-grow: 1`) to fill the container minus the gaps between
/// them. The last row may hold fewer controls, which then stretch
/// wider; `controls_on_row` is that row's count.
pub fn control_inline_px(container_inline_px: f64, controls_on_row: usize) -> f64 {
    let count = controls_on_row.max(1) as f64;
    (container_inline_px - CONTROLS_GAP_PX * (count - 1.0)) / count
}

/// The select's inline-start margin:
/// `max(0px, var(--select-indicator-space) - var(--settings-marker-gutter, 0px))`.
/// Space before the select balances its icons after it.
pub fn select_margin_inline_start_px(
    select_indicator_space_px: f64,
    settings_marker_gutter_px: Option<f64>,
) -> f64 {
    let gutter = settings_marker_gutter_px.unwrap_or(MARKER_GUTTER_FALLBACK_PX);
    (select_indicator_space_px - gutter).max(0.0)
}

/// The select's inline-end margin:
/// `max(0px, var(--settings-marker-gutter, 0px) - var(--select-indicator-space))`.
/// Space after the select balances the marker gutter before it.
pub fn select_margin_inline_end_px(
    select_indicator_space_px: f64,
    settings_marker_gutter_px: Option<f64>,
) -> f64 {
    let gutter = settings_marker_gutter_px.unwrap_or(MARKER_GUTTER_FALLBACK_PX);
    (gutter - select_indicator_space_px).max(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn description_shrinks_the_inherited_font() {
        assert_eq!(description_font_px(16.0), 14.4);
        assert_eq!(description_font_px(20.0), 18.0);
    }

    #[test]
    fn status_margin_passes_the_theme_token_through() {
        assert_eq!(status_last_margin_block_end_px(12.0), 12.0);
        assert_eq!(status_last_margin_block_end_px(0.0), 0.0);
    }

    #[test]
    fn controls_wrap_below_their_basis_plus_gap() {
        assert_eq!(controls_per_row(200.0), 1);
        assert_eq!(controls_per_row(463.0), 1);
        assert_eq!(controls_per_row(464.0), 2);
        assert_eq!(controls_per_row(708.0), 3);
        assert_eq!(controls_per_row(900.0), 3);
    }

    #[test]
    fn controls_on_a_row_share_it_minus_the_gaps() {
        assert_eq!(control_inline_px(464.0, 2), 220.0);
        assert_eq!(control_inline_px(708.0, 3), 220.0);
        assert_eq!(control_inline_px(900.0, 3), 284.0);
        assert_eq!(control_inline_px(900.0, 1), 900.0);
    }

    #[test]
    fn select_margins_balance_indicator_against_gutter() {
        // Indicator wider than the gutter: space goes before it.
        assert_eq!(select_margin_inline_start_px(28.0, Some(20.0)), 8.0);
        assert_eq!(select_margin_inline_end_px(28.0, Some(20.0)), 0.0);
        // Gutter wider: space goes after it instead.
        assert_eq!(select_margin_inline_start_px(28.0, Some(36.0)), 0.0);
        assert_eq!(select_margin_inline_end_px(28.0, Some(36.0)), 8.0);
        // Equal: no balancing space at all.
        assert_eq!(select_margin_inline_start_px(28.0, Some(28.0)), 0.0);
        assert_eq!(select_margin_inline_end_px(28.0, Some(28.0)), 0.0);
    }

    #[test]
    fn select_margins_fall_back_to_a_zero_gutter() {
        assert_eq!(select_margin_inline_start_px(28.0, None), 28.0);
        assert_eq!(select_margin_inline_end_px(28.0, None), 0.0);
    }
}

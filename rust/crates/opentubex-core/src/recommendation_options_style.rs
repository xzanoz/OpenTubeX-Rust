//! The stylesheet geometry of
//! `src/renderer/components/recommendationOptions.css`, the
//! recommendation-options popover: discovery choices, toggles,
//! and actions.
//!
//! Caller boundary: Vue rendering, recommendation state, and
//! theme properties (`--secondary-card-bg-color`,
//! `--selected-container-color`, `--on-selected-container-color`,
//! `--side-nav-hover-*`, `--border-color`, `--shape-corner-*`,
//! `--motion-*`, text colors) stay with the caller. There is no
//! JavaScript unit test for this stylesheet, so the tests below
//! follow its rules. Preserved quirks: the popover is
//! `min(360px, 100vi - 16px)`, the real radio input covers its
//! whole choice at opacity 0 while its label span ignores pointer
//! events, every discovery description reserves space (hidden
//! ones keep layout, only the active is visible), and the first
//! settings heading gets less top padding than later ones.

pub const POPOVER_MAX_INLINE_PX: f64 = 360.0;
pub const POPOVER_VIEWPORT_GUTTER_PX: f64 = 16.0;
pub const SETTINGS_PADDING_BLOCK_START_PX: f64 = 4.0;
pub const SETTINGS_PADDING_BLOCK_END_PX: f64 = 16.0;
pub const SETTINGS_PADDING_INLINE_PX: f64 = 16.0;
pub const YOUTUBE_SETTINGS_GAP_PX: f64 = 8.0;
pub const YOUTUBE_SETTINGS_PADDING_BLOCK_PX: f64 = 8.0;

pub const CHOICE_COLUMNS: u32 = 3;
pub const CHOICES_GAP_PX: f64 = 4.0;
pub const CHOICES_PADDING_PX: f64 = 4.0;
pub const CHOICE_MIN_BLOCK_PX: f64 = 56.0;
pub const CHOICE_PADDING_BLOCK_PX: f64 = 6.0;
pub const CHOICE_PADDING_INLINE_PX: f64 = 4.0;
pub const CHOICE_GAP_PX: f64 = 6.0;
pub const CHOICE_ICON_FONT_PX: f64 = 20.0;
pub const INPUT_OPACITY: f64 = 0.0;

pub const HEADING_PADDING_BLOCK_START_PX: f64 = 20.0;
pub const HEADING_FIRST_PADDING_BLOCK_START_PX: f64 = 12.0;
pub const HEADING_PADDING_BLOCK_END_PX: f64 = 8.0;
pub const DESCRIPTION_MARGIN_BLOCK_START_PX: f64 = 12.0;
pub const DESCRIPTION_LINE_HEIGHT: f64 = 1.5;
pub const TOGGLES_GAP_PX: f64 = 8.0;
pub const ACTIONS_GAP_PX: f64 = 4.0;
pub const ACTIONS_MARGIN_BLOCK_START_PX: f64 = 16.0;
pub const ACTIONS_PADDING_BLOCK_START_PX: f64 = 12.0;
pub const ACTIONS_BORDER_PX: f64 = 1.0;
pub const ACTIONS_BORDER_MIX: f64 = 0.45;
pub const ACTION_MIN_BLOCK_PX: f64 = 40.0;
pub const ACTION_GAP_PX: f64 = 12.0;
pub const ACTION_PADDING_BLOCK_PX: f64 = 8.0;
pub const ACTION_PADDING_INLINE_PX: f64 = 12.0;
pub const ACTION_ICON_INLINE_PX: f64 = 18.0;
pub const ACTION_ICON_FONT_PX: f64 = 16.0;

/// Popover inline size: 360px or viewport minus 16px, smaller.
pub fn popover_inline_px(viewport_inline_px: f64) -> f64 {
    POPOVER_MAX_INLINE_PX.min(viewport_inline_px - POPOVER_VIEWPORT_GUTTER_PX)
}

/// One discovery choice column: three `minmax(0, 1fr)` columns,
/// two gaps, choices padding both sides.
pub fn choice_column_px(choices_inline_px: f64) -> f64 {
    (choices_inline_px - 2.0 * CHOICES_PADDING_PX - (CHOICE_COLUMNS - 1) as f64 * CHOICES_GAP_PX)
        / CHOICE_COLUMNS as f64
}

/// Choice span colors: checked beats hover (the checked rule
/// comes later at equal-or-higher specificity for its span).
pub fn choice_colors(checked: bool, hover: bool) -> Option<(&'static str, &'static str)> {
    if checked {
        Some((
            "--selected-container-color",
            "--on-selected-container-color",
        ))
    } else if hover {
        Some(("--side-nav-hover-color", "--side-nav-hover-text-color"))
    } else {
        None
    }
}

/// Choice font weight: bold only when checked.
pub fn choice_font_weight(checked: bool) -> Option<u32> {
    if checked {
        Some(600)
    } else {
        None
    }
}

/// Choice radius token: small while pressed, medium otherwise.
pub fn choice_radius_token(active: bool) -> &'static str {
    if active {
        "--shape-corner-small"
    } else {
        "--shape-corner-medium"
    }
}

/// Action button radius token: extra-small while pressed.
pub fn action_radius_token(active: bool) -> &'static str {
    if active {
        "--shape-corner-extra-small"
    } else {
        "--shape-corner-medium"
    }
}

/// Heading top padding: first child section is tighter.
pub fn heading_padding_block_start_px(first_child: bool) -> f64 {
    if first_child {
        HEADING_FIRST_PADDING_BLOCK_START_PX
    } else {
        HEADING_PADDING_BLOCK_START_PX
    }
}

/// Description visibility: only the active one is visible, the
/// rest still reserve their grid cell.
pub fn description_visibility(active: bool) -> &'static str {
    if active {
        "visible"
    } else {
        "hidden"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn popover_caps_at_360_or_viewport_minus_gutter() {
        assert_eq!(popover_inline_px(1000.0), 360.0);
        assert_eq!(popover_inline_px(376.0), 360.0);
        assert_eq!(popover_inline_px(320.0), 304.0);
    }

    #[test]
    fn three_choice_columns() {
        assert_eq!(choice_column_px(328.0), 104.0);
        assert_eq!(INPUT_OPACITY, 0.0);
    }

    #[test]
    fn checked_beats_hover() {
        assert_eq!(
            choice_colors(true, true),
            Some((
                "--selected-container-color",
                "--on-selected-container-color"
            ))
        );
        assert_eq!(
            choice_colors(false, true),
            Some(("--side-nav-hover-color", "--side-nav-hover-text-color"))
        );
        assert_eq!(choice_colors(false, false), None);
        assert_eq!(choice_font_weight(true), Some(600));
        assert_eq!(choice_font_weight(false), None);
    }

    #[test]
    fn radius_heading_and_description_rules() {
        assert_eq!(choice_radius_token(true), "--shape-corner-small");
        assert_eq!(choice_radius_token(false), "--shape-corner-medium");
        assert_eq!(action_radius_token(true), "--shape-corner-extra-small");
        assert_eq!(heading_padding_block_start_px(true), 12.0);
        assert_eq!(heading_padding_block_start_px(false), 20.0);
        assert_eq!(description_visibility(true), "visible");
        assert_eq!(description_visibility(false), "hidden");
    }
}

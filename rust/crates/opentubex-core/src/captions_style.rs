//! The stylesheet geometry of `captions.css`
//! (`src/renderer/components/FtShakaVideoPlayer/opentubex/captions.css`),
//! fitting Shaka's captions to the app: the cue boxes, the
//! secondary captions layer, and the caption timing menu.
//!
//! Caller boundary: Shaka's caption rendering and settings style,
//! `setupCaptionCueLayout` marking structured cues, the timing
//! values, and the theme properties (`--caption-font-size`,
//! `--caption-background`, `--app-font-family`, `--ui-roundness`,
//! `--primary-color`, `--shape-corner-extra-small`,
//! `--caption-timing-target-size`, `--ft-tile-radius`, and the
//! motion tokens) stay with the caller. There is no JavaScript
//! unit test for this stylesheet, so the tests below follow its
//! rules. Preserved quirks: only the caption choices scroll in
//! their menu, word-timed cues keep an inline wrapper so its
//! background clones onto every line, and the secondary captions
//! sit at the opposite edge from Shaka's track.

/// Default caption font size Shaka scales from.
pub const DEFAULT_FONT_PX: f64 = 20.0;
/// Cue corner radius before `--ui-roundness`.
pub const CUE_RADIUS_PX: f64 = 4.0;
/// Caption raise transition duration.
pub const RAISE_MS: f64 = 100.0;
/// Secondary captions padding share and line height before the
/// caption area is measured.
pub const SECONDARY_PADDING_SHARE: f64 = 0.05;
pub const SECONDARY_LINE_HEIGHT: f64 = 1.4;
pub const SECONDARY_Z_INDEX: i32 = 3;
/// Caption options button inset and padding.
pub const OPTIONS_INSET_END_PX: f64 = 8.0;
pub const OPTIONS_PADDING_BLOCK_PX: f64 = 10.0;
pub const OPTIONS_PADDING_INLINE_PX: f64 = 8.0;
/// Timing menu widest and tallest sizes.
pub const TIMING_MENU_MIN_INLINE_PX: f64 = 280.0;
pub const TIMING_MENU_MAX_BLOCK_PX: f64 = 280.0;
pub const TIMING_MENU_MAX_BLOCK_SHARE: f64 = 0.50;
/// Timing content gap and padding.
pub const TIMING_CONTENT_GAP_PX: f64 = 8.0;
pub const TIMING_CONTENT_PADDING_PX: f64 = 8.0;
/// Offset row and field gaps, field type, and the offset input.
pub const OFFSET_ROW_GAP_BLOCK_PX: f64 = 8.0;
pub const OFFSET_ROW_GAP_INLINE_PX: f64 = 12.0;
pub const OFFSET_FONT_PX: f64 = 13.0;
pub const OFFSET_INPUT_INLINE_PX: f64 = 90.0;
pub const OFFSET_INPUT_PADDING_INLINE_PX: f64 = 12.0;
/// Default target sizes: the offset field and reset button, the
/// adjustment buttons, the action rows, and the grid action row.
pub const FIELD_TARGET_PX: f64 = 36.0;
pub const ADJUST_BUTTON_TARGET_PX: f64 = 44.0;
pub const ACTION_TARGET_PX: f64 = 36.0;
pub const GRID_ACTION_ROW_PX: f64 = 32.0;
/// Adjustment grid columns and gap.
pub const ADJUST_COLUMNS: u32 = 2;
pub const ADJUST_GAP_PX: f64 = 8.0;
/// Default tile radius before `--ui-roundness`.
pub const TILE_RADIUS_PX: f64 = 10.0;
/// Disabled timing button opacity.
pub const DISABLED_OPACITY: f64 = 0.38;
/// Action rows: top border, margin, padding, gap, and type.
pub const ACTIONS_BORDER_PX: f64 = 1.0;
pub const ACTIONS_MARGIN_BLOCK_START_PX: f64 = 4.0;
pub const ACTION_PADDING_BLOCK_PX: f64 = 4.0;
pub const ACTION_PADDING_INLINE_PX: f64 = 8.0;
pub const ACTION_GAP_PX: f64 = 8.0;
pub const ACTION_FONT_PX: f64 = 13.0;
/// Grid action buttons: gap, inline padding, and the reserved
/// space below the centered options.
pub const GRID_ACTION_GAP_PX: f64 = 4.0;
pub const GRID_ACTION_PADDING_INLINE_PX: f64 = 10.0;
pub const GRID_ACTION_RESERVE_EXTRA_PX: f64 = 4.0;

/// The caption font size: the configured size, or 20px.
pub fn font_px(configured_px: Option<f64>) -> f64 {
    configured_px.unwrap_or(DEFAULT_FONT_PX)
}

/// The cue corner radius scaled by `--ui-roundness`.
pub fn cue_radius_px(ui_roundness: f64) -> f64 {
    CUE_RADIUS_PX * ui_roundness
}

/// Font families Shaka's menu previews that keep their own face
/// even when captions use the app font.
pub const KEPT_FONT_FAMILIES: [&str; 4] = [
    "Courier New",
    "Times New Roman",
    "Deja Vu Sans Mono",
    "PT Sans Caption",
];

/// Whether an element's inline `font-family` is replaced by the
/// app font: only when captions use the app font, the element sets
/// a family inline, and it is not one of the kept preview faces.
pub fn uses_app_font(captions_use_app_font: bool, inline_style: &str) -> bool {
    captions_use_app_font
        && inline_style.contains("font-family")
        && !KEPT_FONT_FAMILIES
            .iter()
            .any(|family| inline_style.contains(family))
}

/// Who owns a cue's background: the inline wrapper for word-timed
/// cues, Shaka's own word spans for structured cues.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CueBackground {
    Wrapper,
    WordSpans,
}

pub fn cue_background(structured: bool) -> CueBackground {
    if structured {
        CueBackground::WordSpans
    } else {
        CueBackground::Wrapper
    }
}

/// The secondary captions' vertical placement: the bottom edge by
/// default, the top edge when marked at top, opposite Shaka's
/// track either way.
pub fn secondary_justify(at_top: bool) -> &'static str {
    if at_top {
        "flex-start"
    } else {
        "flex-end"
    }
}

/// The secondary captions' padding before measurement: 5% of the
/// player box.
pub fn secondary_padding_px(player_inline_px: f64) -> f64 {
    SECONDARY_PADDING_SHARE * player_inline_px
}

/// The timing menu's minimum inline size: 280px, or the whole
/// menu when narrower.
pub fn timing_menu_min_inline_px(menu_inline_px: f64) -> f64 {
    TIMING_MENU_MIN_INLINE_PX.min(menu_inline_px)
}

/// The timing menu's maximum block size: half the viewport height,
/// capped at 280px.
pub fn timing_menu_max_block_px(viewport_block_px: f64) -> f64 {
    (TIMING_MENU_MAX_BLOCK_SHARE * viewport_block_px).min(TIMING_MENU_MAX_BLOCK_PX)
}

/// A target size: the configured `--caption-timing-target-size`,
/// or the element's default.
pub fn target_px(configured_px: Option<f64>, default_px: f64) -> f64 {
    configured_px.unwrap_or(default_px)
}

/// One adjustment button's inline size in the two-column grid.
pub fn adjust_button_inline_px(content_inline_px: f64) -> f64 {
    (content_inline_px - ADJUST_GAP_PX) / ADJUST_COLUMNS as f64
}

/// A timing button's corner radius scaled by `--ui-roundness`.
pub fn tile_radius_px(tile_radius_px: f64, ui_roundness: f64) -> f64 {
    tile_radius_px * ui_roundness
}

/// A timing button's background share of white: resting, hovered
/// or focused, and disabled (which keeps the resting share).
pub fn button_background_share(hover_or_focus: bool, disabled: bool) -> f64 {
    if hover_or_focus && !disabled {
        0.20
    } else {
        0.07
    }
}

/// The offset input's background share of white, lightened on
/// hover.
pub fn input_background_share(hover: bool) -> f64 {
    if hover {
        0.14
    } else {
        0.08
    }
}

/// The space reserved below the grid menu's centered options for
/// the pinned action rows.
pub fn grid_actions_reserve_px(actions_block_px: f64) -> f64 {
    actions_block_px + GRID_ACTION_RESERVE_EXTRA_PX
}

/// The overlay scrollbar handle shares of white in the timing
/// controls: resting, hovered, and active.
pub fn scrollbar_handle_share(hover: bool, active: bool) -> f64 {
    if active {
        0.70
    } else if hover {
        0.55
    } else {
        0.40
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn caption_font_and_cue_radius() {
        assert_eq!(font_px(None), 20.0);
        assert_eq!(font_px(Some(28.0)), 28.0);
        assert_eq!(cue_radius_px(1.0), 4.0);
        assert_eq!(cue_radius_px(0.5), 2.0);
    }

    #[test]
    fn app_font_replaces_only_unkept_inline_families() {
        assert!(uses_app_font(true, "font-family: Arial"));
        assert!(!uses_app_font(false, "font-family: Arial"));
        assert!(!uses_app_font(true, "color: red"));
        assert!(!uses_app_font(true, "font-family: 'Courier New'"));
        assert!(!uses_app_font(true, "font-family: 'PT Sans Caption'"));
    }

    #[test]
    fn cue_background_and_secondary_placement() {
        assert_eq!(cue_background(false), CueBackground::Wrapper);
        assert_eq!(cue_background(true), CueBackground::WordSpans);
        assert_eq!(secondary_justify(false), "flex-end");
        assert_eq!(secondary_justify(true), "flex-start");
        assert_eq!(secondary_padding_px(800.0), 40.0);
    }

    #[test]
    fn timing_menu_sizes_and_targets() {
        assert_eq!(timing_menu_min_inline_px(400.0), 280.0);
        assert_eq!(timing_menu_min_inline_px(200.0), 200.0);
        assert_eq!(timing_menu_max_block_px(800.0), 280.0);
        assert_eq!(timing_menu_max_block_px(400.0), 200.0);
        assert_eq!(target_px(None, FIELD_TARGET_PX), 36.0);
        assert_eq!(target_px(Some(48.0), ADJUST_BUTTON_TARGET_PX), 48.0);
        assert_eq!(adjust_button_inline_px(208.0), 100.0);
        assert_eq!(tile_radius_px(TILE_RADIUS_PX, 0.5), 5.0);
        assert_eq!(grid_actions_reserve_px(32.0), 36.0);
    }

    #[test]
    fn timing_control_state_shares() {
        assert_eq!(button_background_share(false, false), 0.07);
        assert_eq!(button_background_share(true, false), 0.20);
        assert_eq!(button_background_share(true, true), 0.07);
        assert_eq!(input_background_share(false), 0.08);
        assert_eq!(input_background_share(true), 0.14);
        assert_eq!(scrollbar_handle_share(false, false), 0.40);
        assert_eq!(scrollbar_handle_share(true, false), 0.55);
        assert_eq!(scrollbar_handle_share(true, true), 0.70);
    }
}

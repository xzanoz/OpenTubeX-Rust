//! Stylesheet geometry of
//! `src/renderer/components/Settings/Appearance/InterfaceCustomizer/PlayerPreview.css`:
//! the settings preview lays the player out at 800 design pixels
//! wide and scales it to its stage, so controls keep their real
//! proportions at any size. One design unit `--u` is `0.125cqi` of
//! the stage; most sizes below are counts of that unit.
//!
//! Caller boundary: Vue rendering, theme custom properties
//! (`--primary-color`, `--shape-corner-*`, `--ui-roundness`), the
//! overflow scrollbar, and the phone-layout media query evaluation
//! stay with the caller. No JavaScript unit test covers this
//! stylesheet, so tests follow its rules. Preserved quirks: the
//! seek bar is played to a fixed 22%, the autoplay toggle shows its
//! off state, and on phone-sized stages the overflow menu covers
//! the whole player with a 360px-phone unit `--p`.

/// Design width the preview is laid out at, in design pixels.
pub const DESIGN_WIDTH_PX: f64 = 800.0;
/// One design unit as a share of stage inline size (`0.125cqi`);
/// at the design width a unit is exactly one pixel.
pub const UNIT_STAGE_SHARE: f64 = 0.00125;
/// Preview aspect ratios: inline 16/9, fullscreen 16/10.
pub const ASPECT_RATIO: f64 = 16.0 / 9.0;
pub const FULLSCREEN_ASPECT_RATIO: f64 = 16.0 / 10.0;
/// Pill color alpha and pill size in units.
pub const PILL_ALPHA: f64 = 0.28;
pub const PILL_SIZE_UNITS: f64 = 34.0;
/// Title bar block size, font size, weight, and padding, in units.
pub const TITLE_BLOCK_UNITS: f64 = 62.5;
pub const TITLE_FONT_UNITS: f64 = 24.0;
pub const TITLE_FONT_WEIGHT: u32 = 700;
pub const TITLE_PADDING_BLOCK_START_UNITS: f64 = 12.0;
pub const TITLE_PADDING_INLINE_UNITS: f64 = 18.0;
/// Icon size in units (title and panel icons).
pub const ICON_UNITS: f64 = 22.0;
/// Center play circle size in units, its icon share, shadow blur,
/// and circle alpha.
pub const BIG_PLAY_UNITS: f64 = 80.0;
pub const BIG_PLAY_ICON_SHARE: f64 = 0.75;
pub const BIG_PLAY_SHADOW_BLUR_UNITS: f64 = 6.0;
pub const BIG_PLAY_ALPHA: f64 = 0.20;
/// Controls column gap and padding, in units; fullscreen adds a
/// block-start padding.
pub const CONTROLS_GAP_UNITS: f64 = 8.0;
pub const CONTROLS_PADDING_BLOCK_END_UNITS: f64 = 8.0;
pub const CONTROLS_PADDING_INLINE_UNITS: f64 = 18.0;
pub const FULLSCREEN_CONTROLS_PADDING_BLOCK_START_UNITS: f64 = 10.0;
/// Seek bar block size in units, radius base in px (not units),
/// played share, and thumb size in units.
pub const SEEK_BAR_BLOCK_UNITS: f64 = 4.0;
pub const SEEK_BAR_RADIUS_BASE_PX: f64 = 2.0;
pub const SEEK_PLAYED_SHARE: f64 = 0.22;
pub const SEEK_THUMB_UNITS: f64 = 12.0;
/// Button panel gap in units.
pub const BUTTON_PANEL_GAP_UNITS: f64 = 7.0;
/// Text pill font size, weight, and inline padding, in units; the
/// chapters pill chevron margin in em.
pub const TEXT_PILL_FONT_UNITS: f64 = 13.0;
pub const TEXT_PILL_FONT_WEIGHT: u32 = 500;
pub const TEXT_PILL_PADDING_INLINE_UNITS: f64 = 12.0;
pub const CHAPTERS_CHEVRON_MARGIN_EM: f64 = 0.4;
/// Rate bar gap and padding; rate chip block size, font, weight,
/// padding, and border, in units.
pub const RATE_BAR_GAP_UNITS: f64 = 3.0;
pub const RATE_BAR_PADDING_INLINE_UNITS: f64 = 6.0;
pub const RATE_BLOCK_UNITS: f64 = 26.0;
pub const RATE_FONT_UNITS: f64 = 10.0;
pub const RATE_FONT_WEIGHT: u32 = 600;
pub const RATE_PADDING_INLINE_UNITS: f64 = 6.0;
pub const RATE_BORDER_UNITS: f64 = 1.0;
pub const RATE_ACTIVE_TINT_SHARE: f64 = 0.32;
/// Right group gap and padding, in units.
pub const RIGHT_GROUP_GAP_UNITS: f64 = 4.0;
pub const RIGHT_GROUP_PADDING_INLINE_UNITS: f64 = 4.0;
/// Icon button block and inline size, in units; open-state alpha.
pub const ICON_BUTTON_BLOCK_UNITS: f64 = 30.0;
pub const ICON_BUTTON_INLINE_UNITS: f64 = 40.0;
pub const ICON_BUTTON_OPEN_ALPHA: f64 = 0.14;
/// Caption slash block and inline size in units, radius base in px,
/// and rotation.
pub const CAPTION_SLASH_BLOCK_UNITS: f64 = 2.3;
pub const CAPTION_SLASH_INLINE_UNITS: f64 = 24.0;
pub const CAPTION_SLASH_RADIUS_BASE_PX: f64 = 999.0;
pub const CAPTION_SLASH_ROTATE_DEG: f64 = 45.0;
/// Autoplay toggle (off state): block, inline, margin, padding,
/// radius, and icon size, in units; track alpha.
pub const AUTOPLAY_BLOCK_UNITS: f64 = 18.0;
pub const AUTOPLAY_INLINE_UNITS: f64 = 36.0;
pub const AUTOPLAY_MARGIN_INLINE_UNITS: f64 = 6.0;
pub const AUTOPLAY_PADDING_UNITS: f64 = 1.0;
pub const AUTOPLAY_RADIUS_UNITS: f64 = 9.0;
pub const AUTOPLAY_ICON_UNITS: f64 = 16.0;
pub const AUTOPLAY_TRACK_ALPHA: f64 = 0.28;
/// Overflow menu radius, padding, insets, and maximum block size
/// terms, in units: `min(340u, 100% - 74u)`.
pub const OVERFLOW_RADIUS_UNITS: f64 = 16.0;
pub const OVERFLOW_PADDING_UNITS: f64 = 6.0;
pub const OVERFLOW_INSET_BLOCK_END_UNITS: f64 = 62.0;
pub const OVERFLOW_INSET_INLINE_END_UNITS: f64 = 140.0;
pub const OVERFLOW_MAX_BLOCK_UNITS: f64 = 340.0;
pub const OVERFLOW_MAX_BLOCK_GUTTER_UNITS: f64 = 74.0;
pub const OVERFLOW_BLUR_PX: f64 = 16.0;
/// Overflow grid columns, tile inline size, and gap, in units.
pub const OVERFLOW_COLUMNS: u32 = 4;
pub const OVERFLOW_TILE_INLINE_UNITS: f64 = 94.0;
pub const OVERFLOW_GRID_GAP_UNITS: f64 = 4.0;
/// Overflow item font, gap, padding, radius, icon, and value type.
pub const OVERFLOW_ITEM_FONT_UNITS: f64 = 11.0;
pub const OVERFLOW_ITEM_GAP_UNITS: f64 = 2.0;
pub const OVERFLOW_ITEM_PADDING_BLOCK_UNITS: f64 = 6.0;
pub const OVERFLOW_ITEM_PADDING_INLINE_UNITS: f64 = 4.0;
pub const OVERFLOW_ITEM_RADIUS_UNITS: f64 = 10.0;
pub const OVERFLOW_ITEM_ICON_UNITS: f64 = 20.0;
pub const OVERFLOW_VALUE_FONT_UNITS: f64 = 10.0;
pub const OVERFLOW_VALUE_OPACITY: f64 = 0.75;
pub const OVERFLOW_LABEL_LINE_CLAMP: u32 = 2;
/// List-mode menu minimum inline size and padding; row minimum
/// block size, font, padding, radius, icon, and value type.
pub const LIST_MENU_MIN_INLINE_UNITS: f64 = 190.0;
pub const LIST_MENU_PADDING_UNITS: f64 = 5.0;
pub const LIST_ITEM_MIN_BLOCK_UNITS: f64 = 44.0;
pub const LIST_ITEM_FONT_UNITS: f64 = 14.0;
pub const LIST_ITEM_PADDING_UNITS: f64 = 10.0;
pub const LIST_ITEM_RADIUS_UNITS: f64 = 12.0;
pub const LIST_ITEM_ICON_UNITS: f64 = 24.0;
pub const LIST_VALUE_FONT_UNITS: f64 = 12.0;
/// List switch block, inline, border, radius, thumb, and margins.
pub const SWITCH_BLOCK_UNITS: f64 = 20.0;
pub const SWITCH_INLINE_UNITS: f64 = 34.0;
pub const SWITCH_BORDER_UNITS: f64 = 2.0;
pub const SWITCH_RADIUS_UNITS: f64 = 10.0;
pub const SWITCH_THUMB_UNITS: f64 = 14.0;
pub const SWITCH_MARGIN_INLINE_START_UNITS: f64 = 10.0;
pub const SWITCH_MARGIN_INLINE_END_UNITS: f64 = 8.0;
/// Submenu folded corner base size in units, scaled by
/// `6u + 6u * roundness`.
pub const SUBMENU_CORNER_BASE_UNITS: f64 = 6.0;
/// Phone layout breakpoint: width or height at most 600px. The
/// phone unit `--p` is a pixel of a 360px wide phone player.
pub const PHONE_LAYOUT_MAX_PX: f64 = 600.0;
pub const PHONE_DESIGN_WIDTH_PX: f64 = 360.0;
/// Phone overflow menu padding, close button, grid row height,
/// tile minimum, and gap, in phone units.
pub const PHONE_MENU_PADDING_BLOCK_START_UNITS: f64 = 48.0;
pub const PHONE_MENU_PADDING_BLOCK_END_UNITS: f64 = 8.0;
pub const PHONE_CLOSE_UNITS: f64 = 48.0;
pub const PHONE_GRID_ROW_UNITS: f64 = 68.0;
pub const PHONE_TILE_MIN_UNITS: f64 = 70.0;
pub const PHONE_GRID_GAP_UNITS: f64 = 3.0;
pub const PHONE_GRID_PADDING_UNITS: f64 = 8.0;
/// Fullscreen actions bar insets, maximum inline gutter, padding,
/// gap, radius, blur, and action size, in units.
pub const FULLSCREEN_ACTIONS_INSET_BLOCK_END_UNITS: f64 = 82.0;
pub const FULLSCREEN_ACTIONS_INSET_INLINE_END_UNITS: f64 = 24.0;
pub const FULLSCREEN_ACTIONS_MAX_INLINE_GUTTER_UNITS: f64 = 48.0;
pub const FULLSCREEN_ACTIONS_PADDING_UNITS: f64 = 4.0;
pub const FULLSCREEN_ACTIONS_GAP_UNITS: f64 = 4.0;
pub const FULLSCREEN_ACTIONS_RADIUS_UNITS: f64 = 24.0;
pub const FULLSCREEN_ACTIONS_BLUR_PX: f64 = 6.0;
pub const FULLSCREEN_ACTION_UNITS: f64 = 40.0;
pub const FULLSCREEN_ACTION_FONT_UNITS: f64 = 20.0;

/// One design unit in px at a stage inline size.
pub fn unit_px(stage_inline_px: f64) -> f64 {
    UNIT_STAGE_SHARE * stage_inline_px
}

/// A size given in design units, in px at a stage inline size.
pub fn units_px(units: f64, stage_inline_px: f64) -> f64 {
    units * unit_px(stage_inline_px)
}

/// Preview player inline size: `min(100cqi, 100cqb * aspect)`.
pub fn player_inline_px(stage_inline_px: f64, stage_block_px: f64, fullscreen: bool) -> f64 {
    let aspect = if fullscreen {
        FULLSCREEN_ASPECT_RATIO
    } else {
        ASPECT_RATIO
    };
    stage_inline_px.min(stage_block_px * aspect)
}

/// Preview player block size from its inline size and aspect ratio.
pub fn player_block_px(stage_inline_px: f64, stage_block_px: f64, fullscreen: bool) -> f64 {
    let aspect = if fullscreen {
        FULLSCREEN_ASPECT_RATIO
    } else {
        ASPECT_RATIO
    };
    player_inline_px(stage_inline_px, stage_block_px, fullscreen) / aspect
}

/// Phone unit `--p` in px: `--u * 800 / 360`.
pub fn phone_unit_px(stage_inline_px: f64) -> f64 {
    unit_px(stage_inline_px) * DESIGN_WIDTH_PX / PHONE_DESIGN_WIDTH_PX
}

/// Whether the phone layout applies at a stage size.
pub fn is_phone_layout(stage_inline_px: f64, stage_block_px: f64) -> bool {
    stage_inline_px <= PHONE_LAYOUT_MAX_PX || stage_block_px <= PHONE_LAYOUT_MAX_PX
}

/// Pill radius: half the pill size times UI roundness.
pub fn pill_radius_px(stage_inline_px: f64, ui_roundness: f64) -> f64 {
    units_px(PILL_SIZE_UNITS, stage_inline_px) / 2.0 * ui_roundness
}

/// Overflow menu maximum block size in px for a player block size:
/// `min(340u, 100% - 74u)`, never negative.
pub fn overflow_max_block_px(player_block_px: f64, stage_inline_px: f64) -> f64 {
    units_px(OVERFLOW_MAX_BLOCK_UNITS, stage_inline_px)
        .min(player_block_px - units_px(OVERFLOW_MAX_BLOCK_GUTTER_UNITS, stage_inline_px))
        .max(0.0)
}

/// Overflow grid inline size in px: four tiles and three gaps,
/// plus the menu padding on both sides.
pub fn overflow_grid_inline_px(stage_inline_px: f64) -> f64 {
    units_px(
        OVERFLOW_COLUMNS as f64 * OVERFLOW_TILE_INLINE_UNITS
            + (OVERFLOW_COLUMNS - 1) as f64 * OVERFLOW_GRID_GAP_UNITS
            + 2.0 * OVERFLOW_PADDING_UNITS,
        stage_inline_px,
    )
}

/// Submenu folded corner size in px at a UI roundness factor.
pub fn submenu_corner_px(stage_inline_px: f64, ui_roundness: f64) -> f64 {
    units_px(
        SUBMENU_CORNER_BASE_UNITS + SUBMENU_CORNER_BASE_UNITS * ui_roundness,
        stage_inline_px,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unit_is_one_px_at_design_width() {
        assert_eq!(unit_px(800.0), 1.0);
        assert_eq!(units_px(PILL_SIZE_UNITS, 800.0), 34.0);
        assert_eq!(units_px(BIG_PLAY_UNITS, 400.0), 40.0);
    }

    #[test]
    fn player_fits_stage_by_aspect() {
        assert_eq!(player_inline_px(800.0, 600.0, false), 800.0);
        assert_eq!(player_block_px(800.0, 600.0, false), 450.0);
        assert_eq!(player_inline_px(800.0, 400.0, false), 400.0 * ASPECT_RATIO);
        assert_eq!(player_block_px(800.0, 500.0, true), 500.0);
    }

    #[test]
    fn phone_unit_and_breakpoint() {
        assert_eq!(phone_unit_px(360.0), 1.0);
        assert!(is_phone_layout(600.0, 900.0));
        assert!(is_phone_layout(900.0, 600.0));
        assert!(!is_phone_layout(601.0, 601.0));
    }

    #[test]
    fn menu_geometry() {
        assert_eq!(overflow_max_block_px(450.0, 800.0), 340.0);
        assert_eq!(overflow_max_block_px(300.0, 800.0), 226.0);
        assert_eq!(overflow_max_block_px(50.0, 800.0), 0.0);
        assert_eq!(overflow_grid_inline_px(800.0), 400.0);
        assert_eq!(pill_radius_px(800.0, 1.0), 17.0);
        assert_eq!(submenu_corner_px(800.0, 1.0), 12.0);
    }
}

//! Stylesheet geometry of `FtVideoAnnotations.css`
//! (`src/renderer/components/FtVideoAnnotations/FtVideoAnnotations.css`):
//! annotation cards, the toggle, and the channel hovercard, sized
//! in container-query units (`cqi`, 1% of the player inline size).
//!
//! Caller boundary: annotation data and placement, rendering,
//! hover/focus state, and `--ui-roundness` / `--channel-avatar-size`
//! stay with the caller. No JavaScript unit test covers this
//! stylesheet; tests follow its rules. Preserved quirks: the
//! overlay itself ignores pointer events while cards take them,
//! and annotations vanish entirely in the scroll mini player.

pub const OVERLAY_Z_INDEX: i32 = 2;
pub const AVATAR_Z_INDEX: i32 = 5;
pub const HOVERCARD_Z_INDEX: i32 = 4;
pub const TOGGLE_GAP_PX: f64 = 5.0;
pub const TOGGLE_PADDING_BLOCK_PX: f64 = 5.0;
pub const TOGGLE_PADDING_INLINE_PX: f64 = 8.0;
pub const TOGGLE_BG_ALPHA: f64 = 0.72;
pub const TOGGLE_BG_ALPHA_HOVER: f64 = 0.90;
pub const CARD_BORDER_ALPHA: f64 = 0.65;
pub const CARD_HOVER_SCALE: f64 = 1.025;
pub const TRANSITION_MS: u32 = 120;
pub const TITLE_LINE_CLAMP: u32 = 2;
pub const DESCRIPTION_LINE_CLAMP: u32 = 7;

fn clamp_px(min: f64, preferred: f64, max: f64) -> f64 {
    preferred.clamp(min, max)
}

/// One `cqi` unit for a container inline size.
pub fn cqi(container_inline_px: f64) -> f64 {
    container_inline_px / 100.0
}

/// Toggle inset from the top and end edges: `max(8px, 1.5%)`.
pub fn toggle_inset_px(container_inline_px: f64) -> f64 {
    8.0_f64.max(0.015 * container_inline_px)
}

/// Toggle font: `clamp(10px, 1.3cqi, 14px)`.
pub fn toggle_font_px(container_inline_px: f64) -> f64 {
    clamp_px(10.0, 1.3 * cqi(container_inline_px), 14.0)
}

/// Toggle corner radius: `calc(3px * var(--ui-roundness))`.
pub fn toggle_radius_px(ui_roundness: f64) -> f64 {
    3.0 * ui_roundness
}

/// Toggle background alpha, darker on hover or focus.
pub fn toggle_bg_alpha(hover_or_focus: bool) -> f64 {
    if hover_or_focus {
        TOGGLE_BG_ALPHA_HOVER
    } else {
        TOGGLE_BG_ALPHA
    }
}

/// Card radius: `clamp(3px, 0.7cqi, 9px)`, each scaled by roundness.
pub fn card_radius_px(container_inline_px: f64, ui_roundness: f64) -> f64 {
    clamp_px(
        3.0 * ui_roundness,
        0.7 * cqi(container_inline_px) * ui_roundness,
        9.0 * ui_roundness,
    )
}

/// Card scale on hover or focus; resting cards are unscaled.
pub fn card_scale(hover_or_focus: bool) -> f64 {
    if hover_or_focus {
        CARD_HOVER_SCALE
    } else {
        1.0
    }
}

/// Title padding: `clamp(3px, 0.75cqi, 10px)`.
pub fn title_padding_px(container_inline_px: f64) -> f64 {
    clamp_px(3.0, 0.75 * cqi(container_inline_px), 10.0)
}

/// Title font: `clamp(8px, 1.55cqi, 20px)`.
pub fn title_font_px(container_inline_px: f64) -> f64 {
    clamp_px(8.0, 1.55 * cqi(container_inline_px), 20.0)
}

/// Badge inset from bottom and end: `clamp(3px, 0.55cqi, 8px)`.
pub fn badge_inset_px(container_inline_px: f64) -> f64 {
    clamp_px(3.0, 0.55 * cqi(container_inline_px), 8.0)
}

/// Badge font: `clamp(8px, 1.25cqi, 15px)`.
pub fn badge_font_px(container_inline_px: f64) -> f64 {
    clamp_px(8.0, 1.25 * cqi(container_inline_px), 15.0)
}

/// Hovercard padding: `clamp(12px, 2.2cqi, 24px)`.
pub fn hovercard_padding_px(container_inline_px: f64) -> f64 {
    clamp_px(12.0, 2.2 * cqi(container_inline_px), 24.0)
}

/// Hovercard inline size: `45cqi`.
pub fn hovercard_inline_px(container_inline_px: f64) -> f64 {
    45.0 * cqi(container_inline_px)
}

/// Hovercard minimum block size: `max(17cqi, avatar + 2 * padding)`.
pub fn hovercard_min_block_px(container_inline_px: f64, avatar_px: f64) -> f64 {
    (17.0 * cqi(container_inline_px))
        .max(avatar_px + 2.0 * hovercard_padding_px(container_inline_px))
}

/// Hovercard radius: `min(0.7cqi, 8px)`, scaled by roundness.
pub fn hovercard_radius_px(container_inline_px: f64, ui_roundness: f64) -> f64 {
    (0.7 * cqi(container_inline_px) * ui_roundness).min(8.0 * ui_roundness)
}

/// Hovercard resting scale; it grows to full size when shown.
pub fn hovercard_scale(shown: bool) -> f64 {
    if shown {
        1.0
    } else {
        0.98
    }
}

/// Hovercard visibility, opacity, and pointer events move together
/// on channel hover or focus-within.
pub fn hovercard_shown(hover: bool, focus_within: bool) -> bool {
    hover || focus_within
}

/// Subscribe button block margins: `min(0.7cqi, 8px)` above and
/// `min(1.1cqi, 12px)` below.
pub fn subscribe_margins_px(container_inline_px: f64) -> (f64, f64) {
    (
        (0.7 * cqi(container_inline_px)).min(8.0),
        (1.1 * cqi(container_inline_px)).min(12.0),
    )
}

/// Description top padding: `min(1.2cqi, 14px)`.
pub fn description_padding_top_px(container_inline_px: f64) -> f64 {
    (1.2 * cqi(container_inline_px)).min(14.0)
}

/// Annotations are hidden in the scroll mini player.
pub fn annotations_visible(scroll_mini_player: bool) -> bool {
    !scroll_mini_player
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toggle_and_card_sizes_clamp_with_the_container() {
        assert_eq!(toggle_inset_px(400.0), 8.0);
        assert_eq!(toggle_inset_px(1000.0), 15.0);
        assert_eq!(toggle_font_px(400.0), 10.0);
        assert_eq!(toggle_font_px(1000.0), 13.0);
        assert_eq!(toggle_font_px(2000.0), 14.0);
        assert_eq!(card_radius_px(400.0, 1.0), 3.0);
        assert_eq!(card_radius_px(1000.0, 1.0), 7.0);
        assert_eq!(card_radius_px(2000.0, 2.0), 18.0);
        assert_eq!(toggle_bg_alpha(true), 0.90);
        assert_eq!(card_scale(false), 1.0);
    }

    #[test]
    fn title_and_badge_sizes_clamp() {
        assert_eq!(title_padding_px(1000.0), 7.5);
        assert_eq!(title_font_px(1000.0), 15.5);
        assert_eq!(title_font_px(100.0), 8.0);
        assert_eq!(badge_inset_px(1000.0), 5.5);
        assert_eq!(badge_font_px(2000.0), 15.0);
    }

    #[test]
    fn hovercard_geometry_and_visibility() {
        assert_eq!(hovercard_padding_px(1000.0), 22.0);
        assert_eq!(hovercard_inline_px(1000.0), 450.0);
        assert_eq!(hovercard_min_block_px(1000.0, 48.0), 170.0);
        assert_eq!(hovercard_min_block_px(400.0, 48.0), 48.0 + 24.0);
        assert_eq!(hovercard_radius_px(1000.0, 1.0), 7.0);
        assert_eq!(hovercard_radius_px(2000.0, 1.0), 8.0);
        assert_eq!(hovercard_scale(false), 0.98);
        assert!(hovercard_shown(false, true));
        assert!(!hovercard_shown(false, false));
        assert_eq!(subscribe_margins_px(1000.0), (7.0, 11.0));
        assert_eq!(description_padding_top_px(2000.0), 14.0);
        assert!(!annotations_visible(true));
    }
}

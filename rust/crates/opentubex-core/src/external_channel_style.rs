//! The stylesheet layout of `ExternalChannel.css`
//! (`src/renderer/views/ExternalChannel/ExternalChannel.css`),
//! the external channel page card, header and next-page button.
//!
//! Caller boundary: Vue rendering, channel data, the status
//! message card behind `--status-message-card-fill`, and the
//! theme tokens (`--tertiary-text-color`, `--primary-color`,
//! `--search-bar-color`, `--search-bar-blur`,
//! `--side-nav-hover-color`, `--side-nav-hover-text-color`,
//! `--shape-corner-medium`, `--motion-fast-effects`,
//! `--motion-fast-spatial`, `--ui-roundness`) stay with the
//! caller. There is no JavaScript unit test for this stylesheet,
//! so the tests below follow its rules. Preserved quirks: the
//! banner bleeds 16px on both sides (`calc(100% + 32px)` with
//! `-16px` margins) at a 6/1 aspect ratio, the description
//! clamps to three lines, the next-page radius is half its 45px
//! height scaled by roundness so the press morph is smooth, and
//! the 680px media query restates the same 100% card width.

/// Card bottom margin and maximum inline size (`92dvi`).
pub const CARD_MARGIN_BLOCK_END_PX: f64 = 20.0;
pub const CARD_MAX_INLINE_VIEWPORT_SHARE: f64 = 0.92;
/// Banner bleed on each side and its aspect ratio (6 / 1).
pub const BANNER_BLEED_PX: f64 = 16.0;
pub const BANNER_ASPECT_RATIO: f64 = 6.0;
/// Header gaps (`12px 16px`) and top padding.
pub const HEADER_GAP_BLOCK_PX: f64 = 12.0;
pub const HEADER_GAP_INLINE_PX: f64 = 16.0;
pub const HEADER_PADDING_BLOCK_START_PX: f64 = 16.0;
/// Round avatar size; its fallback font size matches.
pub const AVATAR_SIZE_PX: f64 = 72.0;
/// Channel info flex basis, in `em`.
pub const INFO_FLEX_BASIS_EM: f64 = 12.0;
/// Meta gaps (`4px 12px`) and top margin.
pub const META_GAP_BLOCK_PX: f64 = 4.0;
pub const META_GAP_INLINE_PX: f64 = 12.0;
pub const META_MARGIN_BLOCK_START_PX: f64 = 4.0;
/// Actions gap; buttons inside lose their own margin.
pub const ACTIONS_GAP_PX: f64 = 8.0;
/// Description top margin and line clamp.
pub const DESCRIPTION_MARGIN_BLOCK_START_PX: f64 = 12.0;
pub const DESCRIPTION_LINE_CLAMP: u32 = 3;
/// Tabs top margin.
pub const TABS_MARGIN_BLOCK_START_PX: f64 = 16.0;
/// Next-page button height, top margin and radius base:
/// `calc(22.5px * var(--ui-roundness))`, half the height.
pub const NEXT_PAGE_BLOCK_PX: f64 = 45.0;
pub const NEXT_PAGE_MARGIN_BLOCK_START_PX: f64 = 16.0;
pub const NEXT_PAGE_RADIUS_BASE_PX: f64 = 22.5;

/// The card inline size: the container, capped at 92% of the
/// dynamic viewport inline size. The narrow media query keeps
/// the same 100% width, so width alone changes nothing.
pub fn card_inline_px(container_px: f64, viewport_inline_px: f64) -> f64 {
    container_px.min(CARD_MAX_INLINE_VIEWPORT_SHARE * viewport_inline_px)
}

/// The banner inline size for a card content width: the bleed
/// on both sides added back.
pub fn banner_inline_px(content_inline_px: f64) -> f64 {
    content_inline_px + 2.0 * BANNER_BLEED_PX
}

/// The banner block size from its inline size at 6 / 1.
pub fn banner_block_px(banner_inline_px: f64) -> f64 {
    banner_inline_px / BANNER_ASPECT_RATIO
}

/// The channel info flex basis in px for a font size.
pub fn info_flex_basis_px(font_size_px: f64) -> f64 {
    INFO_FLEX_BASIS_EM * font_size_px
}

/// The description block size: at most three lines.
pub fn description_block_px(line_height_px: f64, lines: u32) -> f64 {
    line_height_px * lines.min(DESCRIPTION_LINE_CLAMP) as f64
}

/// The next-page button radius: half its height scaled by the
/// roundness token, or the medium corner token while pressed.
pub fn next_page_radius_px(ui_roundness: f64, active: bool) -> Option<f64> {
    if active {
        None
    } else {
        Some(NEXT_PAGE_RADIUS_BASE_PX * ui_roundness)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn card_caps_at_92dvi() {
        assert_eq!(card_inline_px(1200.0, 1000.0), 920.0);
        assert_eq!(card_inline_px(600.0, 1000.0), 600.0);
        assert_eq!(CARD_MARGIN_BLOCK_END_PX, 20.0);
    }

    #[test]
    fn banner_bleeds_and_keeps_six_to_one() {
        assert_eq!(banner_inline_px(800.0), 832.0);
        assert_eq!(banner_block_px(832.0), 832.0 / 6.0);
        assert_eq!(banner_block_px(600.0), 100.0);
    }

    #[test]
    fn header_and_meta_geometry() {
        assert_eq!(AVATAR_SIZE_PX, 72.0);
        assert_eq!(info_flex_basis_px(16.0), 192.0);
        assert_eq!(HEADER_GAP_INLINE_PX, 16.0);
        assert_eq!(META_GAP_INLINE_PX, 12.0);
        assert_eq!(ACTIONS_GAP_PX, 8.0);
    }

    #[test]
    fn description_clamps_to_three_lines() {
        assert_eq!(description_block_px(20.0, 2), 40.0);
        assert_eq!(description_block_px(20.0, 3), 60.0);
        assert_eq!(description_block_px(20.0, 9), 60.0);
    }

    #[test]
    fn next_page_radius_is_half_height_scaled() {
        assert_eq!(next_page_radius_px(1.0, false), Some(22.5));
        assert_eq!(next_page_radius_px(0.5, false), Some(11.25));
        assert_eq!(next_page_radius_px(1.0, true), None);
        assert_eq!(NEXT_PAGE_BLOCK_PX, 45.0);
    }
}

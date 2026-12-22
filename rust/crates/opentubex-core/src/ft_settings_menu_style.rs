//! The stylesheet geometry of `FtSettingsMenu.css`
//! (`src/renderer/components/FtSettingsMenu/FtSettingsMenu.css`),
//! the segmented settings category list.
//!
//! Caller boundary: Vue rendering, the categories and their
//! hues, selection, and the theme custom properties
//! (`--shape-corner-large-increased`, `--shape-corner-extra-small`,
//! `--ui-density`, `--native-color-scheme`,
//! `--primary-text-color`, `--settings-section-bg-color`,
//! `--motion-fast-effects`, `--motion-fast-spatial`,
//! `--side-nav-hover-color`, `--side-nav-hover-text-color`,
//! `--selected-container-color`, `--selected-container-hover-color`,
//! `--settings-icon-hue`, `--text-with-main-color`,
//! `--primary-color`) stay with the caller. There is no
//! JavaScript unit test for this stylesheet, so the tests below
//! follow its rules. Preserved quirks: categories are tiles 2px
//! apart sharing large outer corners with small ones between
//! them, the selected and pressed tiles round off fully, and
//! compact tiles stay at least 48px tall on coarse pointers.

/// Gap between category tiles.
pub const TILE_GAP_PX: f64 = 2.0;
/// Menu padding at density 1: `calc(12px * var(--ui-density))`.
pub const MENU_PADDING_PX: f64 = 12.0;
/// Tile minimum block size: `calc(24px + 24px * var(--ui-density))`,
/// 36px compact, 48px default, 60px comfortable.
pub const TITLE_ITEM_MIN_BASE_PX: f64 = 24.0;
pub const TITLE_ITEM_MIN_DENSITY_PX: f64 = 24.0;
/// Group start top margin at density 1, except on the first
/// tile.
pub const GROUP_START_MARGIN_TOP_PX: f64 = 10.0;
/// Title padding: `calc(6px * var(--ui-density))` block, 12px
/// start and 14px end inline.
pub const TITLE_PADDING_BLOCK_PX: f64 = 6.0;
pub const TITLE_PADDING_INLINE_START_PX: f64 = 12.0;
pub const TITLE_PADDING_INLINE_END_PX: f64 = 14.0;
/// Gap between a title's icon and text.
pub const ICON_TEXT_COLUMN_GAP_PX: f64 = 14.0;
/// Icon circle size: `calc(24px + 12px * var(--ui-density))`,
/// with an 18px glyph; the fallback circle mixes the current
/// color at 12%.
pub const ICON_BASE_PX: f64 = 24.0;
pub const ICON_DENSITY_PX: f64 = 12.0;
pub const ICON_GLYPH_PX: f64 = 18.0;
pub const ICON_FALLBACK_MIX: f64 = 0.12;
/// Title text line height and size.
pub const TITLE_LINE_HEIGHT: f64 = 1.25;
pub const TITLE_FONT_REM: f64 = 1.0;
/// Mobile menu font size; it takes the full inline size.
pub const MOBILE_FONT_PX: f64 = 18.0;
/// Viewport width at or below which the coarse layout applies
/// even without a coarse pointer.
pub const COARSE_MAX_WIDTH_PX: f64 = 680.0;
/// Coarse tile minimum: `max(48px, calc(32px + 24px *
/// var(--ui-density)))`.
pub const COARSE_TITLE_ITEM_MIN_PX: f64 = 48.0;
pub const COARSE_TITLE_ITEM_BASE_PX: f64 = 32.0;
/// Coarse title block padding at density 1.
pub const COARSE_TITLE_PADDING_BLOCK_PX: f64 = 8.0;
/// Coarse icon circle base and glyph size.
pub const COARSE_ICON_BASE_PX: f64 = 28.0;
pub const COARSE_ICON_GLYPH_PX: f64 = 20.0;
/// Selected title font weight.
pub const ACTIVE_FONT_WEIGHT: u32 = 600;

/// Menu padding at a UI density.
pub fn menu_padding_px(ui_density: f64) -> f64 {
    MENU_PADDING_PX * ui_density
}

/// Whether the coarse layout applies: a coarse pointer, or a
/// viewport at most 680px wide.
pub fn coarse_layout(any_pointer_coarse: bool, viewport_inline_px: f64) -> bool {
    any_pointer_coarse || viewport_inline_px <= COARSE_MAX_WIDTH_PX
}

/// Tile minimum block size at a UI density, floored at 48px in
/// the coarse layout so compact tiles stay tappable.
pub fn title_item_min_block_px(ui_density: f64, coarse: bool) -> f64 {
    if coarse {
        COARSE_TITLE_ITEM_MIN_PX
            .max(COARSE_TITLE_ITEM_BASE_PX + TITLE_ITEM_MIN_DENSITY_PX * ui_density)
    } else {
        TITLE_ITEM_MIN_BASE_PX + TITLE_ITEM_MIN_DENSITY_PX * ui_density
    }
}

/// Group start top margin: none on the first tile.
pub fn group_start_margin_top_px(ui_density: f64, first_child: bool) -> f64 {
    if first_child {
        0.0
    } else {
        GROUP_START_MARGIN_TOP_PX * ui_density
    }
}

/// Title block padding at a UI density.
pub fn title_padding_block_px(ui_density: f64, coarse: bool) -> f64 {
    let base = if coarse {
        COARSE_TITLE_PADDING_BLOCK_PX
    } else {
        TITLE_PADDING_BLOCK_PX
    };
    base * ui_density
}

/// Icon circle size at a UI density.
pub fn icon_px(ui_density: f64, coarse: bool) -> f64 {
    let base = if coarse {
        COARSE_ICON_BASE_PX
    } else {
        ICON_BASE_PX
    };
    base + ICON_DENSITY_PX * ui_density
}

/// Icon glyph size.
pub fn icon_glyph_px(coarse: bool) -> f64 {
    if coarse {
        COARSE_ICON_GLYPH_PX
    } else {
        ICON_GLYPH_PX
    }
}

/// A title's corner radius tokens, start-start, start-end,
/// end-end, end-start: small between tiles, large on the
/// group's outer corners, and large everywhere while selected
/// or pressed.
pub fn title_radius_tokens(
    group_start: bool,
    group_end: bool,
    active_or_pressed: bool,
) -> [&'static str; 4] {
    let outer = "--shape-corner-large-increased";
    let inner = "--shape-corner-extra-small";
    if active_or_pressed {
        [outer; 4]
    } else {
        [
            if group_start { outer } else { inner },
            if group_start { outer } else { inner },
            if group_end { outer } else { inner },
            if group_end { outer } else { inner },
        ]
    }
}

/// A title's background token: the selected container while
/// active, stronger under the pointer or visible focus, the
/// hover color otherwise hovered, else the section background.
pub fn title_background_token(active: bool, hover_or_focus: bool) -> &'static str {
    match (active, hover_or_focus) {
        (true, true) => "--selected-container-hover-color",
        (true, false) => "--selected-container-color",
        (false, true) => "--side-nav-hover-color",
        (false, false) => "--settings-section-bg-color",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn density_scales_padding_and_tile_height() {
        assert_eq!(menu_padding_px(1.0), 12.0);
        assert_eq!(menu_padding_px(0.5), 6.0);
        assert_eq!(title_item_min_block_px(0.5, false), 36.0);
        assert_eq!(title_item_min_block_px(1.0, false), 48.0);
        assert_eq!(title_item_min_block_px(1.5, false), 60.0);
        assert_eq!(group_start_margin_top_px(1.0, true), 0.0);
        assert_eq!(group_start_margin_top_px(1.0, false), 10.0);
    }

    #[test]
    fn coarse_layout_floors_tiles_at_48px() {
        assert!(coarse_layout(true, 1200.0));
        assert!(coarse_layout(false, 680.0));
        assert!(!coarse_layout(false, 681.0));
        assert_eq!(title_item_min_block_px(0.5, true), 48.0);
        assert_eq!(title_item_min_block_px(1.0, true), 56.0);
        assert_eq!(title_padding_block_px(1.0, false), 6.0);
        assert_eq!(title_padding_block_px(1.0, true), 8.0);
        assert_eq!(icon_px(1.0, false), 36.0);
        assert_eq!(icon_px(1.0, true), 40.0);
        assert_eq!(icon_glyph_px(false), 18.0);
        assert_eq!(icon_glyph_px(true), 20.0);
    }

    #[test]
    fn group_outer_corners_are_large_inner_small() {
        let outer = "--shape-corner-large-increased";
        let inner = "--shape-corner-extra-small";
        assert_eq!(
            title_radius_tokens(true, false, false),
            [outer, outer, inner, inner]
        );
        assert_eq!(
            title_radius_tokens(false, true, false),
            [inner, inner, outer, outer]
        );
        assert_eq!(title_radius_tokens(false, false, false), [inner; 4]);
        assert_eq!(title_radius_tokens(false, false, true), [outer; 4]);
    }

    #[test]
    fn title_background_follows_selection_and_pointer() {
        assert_eq!(
            title_background_token(true, true),
            "--selected-container-hover-color"
        );
        assert_eq!(
            title_background_token(true, false),
            "--selected-container-color"
        );
        assert_eq!(
            title_background_token(false, true),
            "--side-nav-hover-color"
        );
        assert_eq!(
            title_background_token(false, false),
            "--settings-section-bg-color"
        );
    }
}

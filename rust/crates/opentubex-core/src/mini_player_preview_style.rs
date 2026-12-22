//! The stylesheet geometry of `MiniPlayerPreview.css`
//! (`src/renderer/components/Settings/Appearance/InterfaceCustomizer/MiniPlayerPreview.css`),
//! which `mini_player_preview` and `mini_player_preview_template`
//! left behind: the scaled desktop window, the floating player docked
//! in its corner, and the mobile bar at real size.
//!
//! Caller boundary: Vue rendering, the store, i18n, and the theme
//! custom properties stay with the caller, which supplies the
//! container size. There is no JavaScript unit test for this
//! stylesheet, so the tests below follow its rules. Preserved
//! quirks: the desktop window is an 800px window scaled down through
//! the `--u` unit (`0.125cqi`, one pixel of that window), the seek
//! and progress fills sit at a fixed 35%, and the mobile bar keeps
//! its physical left/right direction in RTL, as the real bar does.

/// The desktop window's aspect ratio, as (inline, block): 16 / 10.
pub const DESKTOP_WINDOW_ASPECT: (f64, f64) = (16.0, 10.0);
/// The window width the `--u` unit is calibrated to, in CSS pixels:
/// `--u: 0.125cqi` makes one unit a pixel of an 800px window.
pub const DESKTOP_WINDOW_REFERENCE_INLINE_PX: f64 = 800.0;
/// The mobile window's maximum inline size; its border is 6px.
pub const MOBILE_WINDOW_MAX_INLINE_PX: f64 = 320.0;
pub const MOBILE_WINDOW_BORDER_PX: f64 = 6.0;
/// The desktop window's border width.
pub const WINDOW_BORDER_PX: f64 = 1.0;

/// Placeholder page grid gaps as (block, inline) and padding, in CSS
/// pixels at real size; the desktop page scales them through `--u`
/// with a larger 24-unit padding.
pub const PAGE_GAP_PX: (f64, f64) = (16.0, 12.0);
pub const PAGE_PADDING_PX: f64 = 16.0;
pub const DESKTOP_PAGE_PADDING_UNITS: f64 = 24.0;
/// Gap inside a placeholder card, and the placeholder line height.
pub const CARD_GAP_PX: f64 = 6.0;
pub const LINE_BLOCK_PX: f64 = 10.0;
/// A short placeholder line spans this share of the card.
pub const SHORT_LINE_FRACTION: f64 = 0.6;
/// Placeholder thumbnail aspect ratio, as (inline, block): 16 / 9.
pub const THUMBNAIL_ASPECT: (f64, f64) = (16.0, 9.0);

/// The floating player's inline size and corner insets, in `--u`
/// units; it keeps the 16 / 9 thumbnail aspect.
pub const FLOATING_INLINE_UNITS: f64 = 320.0;
pub const FLOATING_INSET_UNITS: f64 = 16.0;
/// Floating control surface size and font size, in `--u` units; the
/// play surface is larger.
pub const SURFACE_UNITS: f64 = 32.0;
pub const SURFACE_FONT_UNITS: f64 = 13.0;
pub const PLAY_SURFACE_UNITS: f64 = 42.0;
pub const PLAY_SURFACE_FONT_UNITS: f64 = 18.0;
/// Drag handle size and top inset, in `--u` units.
pub const HANDLE_UNITS: (f64, f64) = (32.0, 4.0);
pub const HANDLE_INSET_BLOCK_START_UNITS: f64 = 6.0;
/// Return button size, font size, and corner insets, in `--u` units.
pub const RETURN_UNITS: f64 = 26.0;
pub const RETURN_FONT_UNITS: f64 = 12.0;
pub const RETURN_INSET_UNITS: f64 = 8.0;
/// Floating title insets and padding, in `--u` units, and its
/// maximum inline size less this many units of the player width.
pub const FLOATING_TITLE_INSET_BLOCK_END_UNITS: f64 = 66.0;
pub const FLOATING_TITLE_INSET_INLINE_START_UNITS: f64 = 8.0;
pub const FLOATING_TITLE_MAX_INLINE_LESS_UNITS: f64 = 16.0;
pub const FLOATING_TITLE_PADDING_UNITS: (f64, f64) = (4.0, 10.0);
/// Floating button row insets and gap, in `--u` units.
pub const FLOATING_ROW_INSET_BLOCK_END_UNITS: f64 = 16.0;
pub const FLOATING_ROW_INSET_INLINE_UNITS: f64 = 8.0;
pub const FLOATING_ROW_GAP_UNITS: f64 = 6.0;
/// Volume button size, in `--u` units.
pub const VOLUME_UNITS: f64 = 28.0;
/// Seek bar block size in `--u` units, and its fixed fill share.
pub const SEEK_BLOCK_UNITS: f64 = 3.0;
pub const SEEK_FILL_FRACTION: f64 = 0.35;

/// Mobile bar block sizes: two rows, or one in the single-row form.
pub const BAR_BLOCK_PX: f64 = 108.0;
pub const BAR_SINGLE_ROW_BLOCK_PX: f64 = 64.0;
/// Mobile bar progress block size, with the same 35% fill.
pub const BAR_PROGRESS_BLOCK_PX: f64 = 2.0;
/// Bar thumbnail (inline, block, left, top) in CSS pixels, two-row
/// and single-row; physical sides, kept in RTL.
pub const BAR_THUMBNAIL_PX: (f64, f64, f64, f64) = (80.0, 45.0, 10.0, 7.5);
pub const BAR_THUMBNAIL_SINGLE_ROW_PX: (f64, f64, f64, f64) = (64.0, 36.0, 8.0, 14.0);
/// Bar details left offset, two-row and single-row, and the
/// single-row right offset per preview button plus a fixed part:
/// `calc(var(--preview-buttons) * 48px + 8px)`.
pub const BAR_DETAILS_LEFT_PX: f64 = 100.0;
pub const BAR_DETAILS_SINGLE_ROW_LEFT_PX: f64 = 80.0;
pub const BAR_DETAILS_RIGHT_PER_BUTTON_PX: f64 = 48.0;
pub const BAR_DETAILS_RIGHT_FIXED_PX: f64 = 8.0;
/// Bar button size and font size; the buttons row sits 4px above
/// the bar's bottom in the two-row form.
pub const BAR_BUTTON_PX: f64 = 48.0;
pub const BAR_BUTTON_FONT_PX: f64 = 24.0;
pub const BAR_BUTTONS_BOTTOM_PX: f64 = 4.0;
/// Bottom navigation bar block size and its placeholder dot size.
pub const BOTTOM_BAR_BLOCK_PX: f64 = 60.0;
pub const BOTTOM_BAR_DOT_PX: f64 = 24.0;

/// One `--u` unit in CSS pixels at a container inline size:
/// `0.125cqi` is 0.125% of it, so an 800px container gives 1px.
pub fn unit_px(container_inline_px: f64) -> f64 {
    container_inline_px * 0.125 / 100.0
}

/// A length written in `--u` units, resolved to CSS pixels.
pub fn scaled_px(units: f64, container_inline_px: f64) -> f64 {
    units * unit_px(container_inline_px)
}

/// The desktop window's inline size: `min(100cqi, 100cqb * 1.6)`, so
/// the 16 / 10 window fits both container dimensions.
pub fn desktop_window_inline_size_px(container_inline_px: f64, container_block_px: f64) -> f64 {
    container_inline_px.min(container_block_px * 1.6)
}

/// The desktop window's block size from its inline size, through the
/// 16 / 10 aspect ratio.
pub fn desktop_window_block_size_px(inline_px: f64) -> f64 {
    inline_px * DESKTOP_WINDOW_ASPECT.1 / DESKTOP_WINDOW_ASPECT.0
}

/// The mobile window's inline size: `min(100%, 320px)`.
pub fn mobile_window_inline_size_px(container_inline_px: f64) -> f64 {
    container_inline_px.min(MOBILE_WINDOW_MAX_INLINE_PX)
}

/// Placeholder page columns: three on desktop, one on mobile.
pub fn page_columns(mobile: bool) -> usize {
    if mobile {
        1
    } else {
        3
    }
}

/// The floating player's block size at a container inline size: its
/// 320-unit inline size at the 16 / 9 aspect.
pub fn floating_block_size_px(container_inline_px: f64) -> f64 {
    scaled_px(FLOATING_INLINE_UNITS, container_inline_px) * THUMBNAIL_ASPECT.1 / THUMBNAIL_ASPECT.0
}

/// A short placeholder line's inline size within its card.
pub fn short_line_inline_size_px(card_inline_px: f64) -> f64 {
    card_inline_px * SHORT_LINE_FRACTION
}

/// The seek or progress fill's inline size at the fixed 35%.
pub fn seek_fill_inline_size_px(bar_inline_px: f64) -> f64 {
    bar_inline_px * SEEK_FILL_FRACTION
}

/// The mobile bar's block size in its two forms.
pub fn bar_block_size_px(single_row: bool) -> f64 {
    if single_row {
        BAR_SINGLE_ROW_BLOCK_PX
    } else {
        BAR_BLOCK_PX
    }
}

/// The mobile bar thumbnail's (inline, block, left, top) in its two
/// forms.
pub fn bar_thumbnail_px(single_row: bool) -> (f64, f64, f64, f64) {
    if single_row {
        BAR_THUMBNAIL_SINGLE_ROW_PX
    } else {
        BAR_THUMBNAIL_PX
    }
}

/// The single-row bar details' right offset for a preview button
/// count: `calc(var(--preview-buttons) * 48px + 8px)`.
pub fn bar_details_single_row_right_px(preview_buttons: usize) -> f64 {
    preview_buttons as f64 * BAR_DETAILS_RIGHT_PER_BUTTON_PX + BAR_DETAILS_RIGHT_FIXED_PX
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unit_is_one_pixel_of_an_800px_window() {
        assert_eq!(unit_px(800.0), 1.0);
        assert_eq!(unit_px(400.0), 0.5);
        assert_eq!(scaled_px(FLOATING_INLINE_UNITS, 400.0), 160.0);
        assert_eq!(scaled_px(DESKTOP_PAGE_PADDING_UNITS, 800.0), 24.0);
    }

    #[test]
    fn desktop_window_fits_both_container_dimensions() {
        assert_eq!(desktop_window_inline_size_px(800.0, 600.0), 800.0);
        assert_eq!(desktop_window_inline_size_px(800.0, 400.0), 640.0);
        assert_eq!(desktop_window_block_size_px(800.0), 500.0);
        assert_eq!(desktop_window_block_size_px(640.0), 400.0);
    }

    #[test]
    fn mobile_window_caps_at_320() {
        assert_eq!(mobile_window_inline_size_px(500.0), 320.0);
        assert_eq!(mobile_window_inline_size_px(300.0), 300.0);
        assert_eq!(page_columns(true), 1);
        assert_eq!(page_columns(false), 3);
    }

    #[test]
    fn floating_player_keeps_16_by_9() {
        assert_eq!(floating_block_size_px(800.0), 180.0);
        assert_eq!(floating_block_size_px(400.0), 90.0);
    }

    #[test]
    fn placeholder_and_seek_shares() {
        assert_eq!(short_line_inline_size_px(200.0), 120.0);
        assert_eq!(seek_fill_inline_size_px(200.0), 70.0);
        assert_eq!(seek_fill_inline_size_px(0.0), 0.0);
    }

    #[test]
    fn mobile_bar_forms() {
        assert_eq!(bar_block_size_px(false), 108.0);
        assert_eq!(bar_block_size_px(true), 64.0);
        assert_eq!(bar_thumbnail_px(false), (80.0, 45.0, 10.0, 7.5));
        assert_eq!(bar_thumbnail_px(true), (64.0, 36.0, 8.0, 14.0));
        assert_eq!(bar_details_single_row_right_px(0), 8.0);
        assert_eq!(bar_details_single_row_right_px(3), 152.0);
    }
}

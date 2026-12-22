//! The stylesheet geometry of `FtContextMenuItemIcon.css`
//! (`src/renderer/components/FtContextMenu/FtContextMenuItemIcon.css`),
//! the small leading icon of a context-menu item: image icons,
//! round avatar icons, the checked mark badge, and the group
//! color swatch.
//!
//! Caller boundary: Vue rendering, the icon and avatar images,
//! and the theme tokens (`--primary-color`,
//! `--menu-container-color`, `--card-bg-color`, `--card-bg-blur`,
//! `--group-color`, `--primary-text-color`) stay with the caller.
//! There is no JavaScript unit test for this stylesheet, so the
//! tests below follow its rules. Preserved quirks: plain image
//! icons are `object-fit: contain` while round avatar icons are
//! `object-fit: cover`, and the checked mark hangs 5px past the
//! icon's block-end and inline-end corner.

/// Image icon box size, square.
pub const ICON_PX: f64 = 16.0;

/// Checked mark offset past the icon corner:
/// `inset-block-end: -5px` and `inset-inline-end: -5px`.
pub const CHECKED_MARK_OFFSET_PX: f64 = -5.0;
/// Checked mark padding on all sides.
pub const CHECKED_MARK_PADDING_PX: f64 = 1.0;
/// Checked mark font size.
pub const CHECKED_MARK_FONT_SIZE_PX: f64 = 8.0;

/// Group color swatch box size, square and border-box.
pub const SWATCH_PX: f64 = 10.0;
/// Swatch border width on all sides.
pub const SWATCH_BORDER_PX: f64 = 1.0;
/// Share of `--primary-text-color` in the swatch border's
/// `color-mix`, the rest transparent.
pub const SWATCH_BORDER_COLOR_MIX_RATIO: f64 = 0.24;

/// Corner radius of an image icon: square by default, a circle
/// (`border-radius: 50%`) for round avatar icons.
pub fn icon_radius_px(round: bool) -> f64 {
    if round {
        ICON_PX / 2.0
    } else {
        0.0
    }
}

/// The deep glyph's size inside an image icon: `block-size: 100%`
/// and `inline-size: 100%` of the icon, at `scale: 1`.
pub fn glyph_px() -> f64 {
    ICON_PX
}

/// Checked mark corner radius: `border-radius: 50%` of its box,
/// whose content is the 8px glyph plus 1px padding per side.
pub fn checked_mark_radius_px() -> f64 {
    (CHECKED_MARK_FONT_SIZE_PX + 2.0 * CHECKED_MARK_PADDING_PX) / 2.0
}

/// Swatch content size: border-box, so both borders come off the
/// 10px box.
pub fn swatch_content_px() -> f64 {
    SWATCH_PX - 2.0 * SWATCH_BORDER_PX
}

/// Swatch corner radius: `border-radius: 50%` of its box.
pub fn swatch_radius_px() -> f64 {
    SWATCH_PX / 2.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_round_icons_are_circles() {
        assert_eq!(icon_radius_px(false), 0.0);
        assert_eq!(icon_radius_px(true), 8.0);
    }

    #[test]
    fn glyph_fills_the_icon_box() {
        assert_eq!(glyph_px(), 16.0);
    }

    #[test]
    fn checked_mark_is_a_circle_around_its_glyph() {
        assert_eq!(checked_mark_radius_px(), 5.0);
        assert_eq!(CHECKED_MARK_OFFSET_PX, -5.0);
    }

    #[test]
    fn swatch_content_loses_both_borders() {
        assert_eq!(swatch_content_px(), 8.0);
        assert_eq!(swatch_radius_px(), 5.0);
    }
}

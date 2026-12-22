//! The stylesheet geometry of `FtRelatedSettings.css`
//! (`src/renderer/components/FtRelatedSettings/FtRelatedSettings.css`),
//! the row of Material 3 assist chips that lead from a setting to
//! its related settings: the wrapping row, the chips, their icon,
//! and the label-plus-location text.
//!
//! Caller boundary: Vue rendering, which settings are related,
//! navigation on click, and the theme custom properties
//! (`--secondary-text-color`, `--primary-text-color`,
//! `--shape-corner-small`, `--focus-border-width`,
//! `--primary-color`, `--motion-fast-effects`) stay with the
//! caller. There is no JavaScript unit test for this stylesheet,
//! so the tests below follow its rules. Preserved quirks: the
//! list is `display: contents`, so its items lay out as direct
//! children of the wrapping row; the chip's inline padding is
//! asymmetric (8px start, 12px end) to balance the icon; and the
//! location is joined to the label by a generated `' · '`.

/// Row gap between the title and chips, and its block-start
/// margin. The row wraps, vertically centered.
pub const ROW_GAP_PX: f64 = 8.0;
pub const ROW_MARGIN_BLOCK_START_PX: f64 = 12.0;
/// Title font size in rem, in the secondary text color.
pub const TITLE_FONT_REM: f64 = 0.875;

/// Chip gap between icon and text, and its minimum block size.
pub const LINK_GAP_PX: f64 = 6.0;
pub const LINK_MIN_BLOCK_PX: f64 = 32.0;
/// Chip padding: 5px block, 8px inline start, 12px inline end.
/// The chip is border-box, capped at the row's inline size.
pub const LINK_PADDING_BLOCK_PX: f64 = 5.0;
pub const LINK_PADDING_INLINE_START_PX: f64 = 8.0;
pub const LINK_PADDING_INLINE_END_PX: f64 = 12.0;
/// Chip border width; its color is the secondary text color mixed
/// at 65% into transparent.
pub const LINK_BORDER_PX: f64 = 1.0;
pub const LINK_BORDER_SECONDARY_PERCENT: f64 = 65.0;
/// Chip font size and line height, both in rem.
pub const LINK_FONT_REM: f64 = 0.875;
pub const LINK_LINE_HEIGHT_REM: f64 = 1.25;
/// Hover background: the primary text color mixed at 8% into
/// transparent.
pub const LINK_HOVER_PRIMARY_PERCENT: f64 = 8.0;
/// Focus outline offset; the outline width is the theme's
/// `--focus-border-width` in the primary color.
pub const LINK_FOCUS_OUTLINE_OFFSET_PX: f64 = 2.0;

/// Icon font size; FtIcon draws its glyph at 1em, so this sets
/// the icon size. The icon is `flex: none`.
pub const ICON_FONT_PX: f64 = 18.0;

/// The separator generated before the location text.
pub const LOCATION_SEPARATOR: &str = " · ";

/// A chip's block size at a given root font size: one line at
/// 1.25rem plus both block paddings and borders, floored at the
/// 32px minimum. At a 16px root the line is 20px and the total
/// lands exactly on the minimum.
pub fn link_block_px(rem_px: f64, lines: u32) -> f64 {
    let content = LINK_LINE_HEIGHT_REM * rem_px * f64::from(lines)
        + 2.0 * LINK_PADDING_BLOCK_PX
        + 2.0 * LINK_BORDER_PX;
    content.max(LINK_MIN_BLOCK_PX)
}

/// A chip's content inline size at a given chip width: border-box,
/// so the asymmetric inline paddings and both borders come off.
pub fn link_content_inline_px(link_inline_px: f64) -> f64 {
    link_inline_px
        - LINK_PADDING_INLINE_START_PX
        - LINK_PADDING_INLINE_END_PX
        - 2.0 * LINK_BORDER_PX
}

/// The inline size left for the label/location text: the content
/// minus the fixed icon and one gap. The text has
/// `min-inline-size: 0` and wraps anywhere, so a narrow chip
/// wraps its text instead of overflowing the row.
pub fn link_text_inline_px(link_inline_px: f64) -> f64 {
    link_content_inline_px(link_inline_px) - ICON_FONT_PX - LINK_GAP_PX
}

/// A list item's inline size cap: `max-inline-size: 100%` of the
/// row, so a chip never exceeds the row however long its label.
pub fn item_max_inline_px(row_inline_px: f64) -> f64 {
    row_inline_px
}

/// One color channel of the chip border: the secondary text color
/// at 65% over transparent, i.e. 65% of the channel at full alpha
/// compositing onto whatever is behind.
pub fn border_channel(secondary_channel: f64) -> f64 {
    secondary_channel * LINK_BORDER_SECONDARY_PERCENT / 100.0
}

/// One color channel of the hover background: the primary text
/// color at 8% over transparent.
pub fn hover_channel(primary_channel: f64) -> f64 {
    primary_channel * LINK_HOVER_PRIMARY_PERCENT / 100.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chip_block_lands_on_the_minimum_at_a_16px_root() {
        assert_eq!(link_block_px(16.0, 1), 32.0);
        // A wrapped second line grows past the minimum.
        assert_eq!(link_block_px(16.0, 2), 52.0);
        // A smaller root still floors at 32px.
        assert_eq!(link_block_px(12.0, 1), 32.0);
    }

    #[test]
    fn content_loses_asymmetric_padding_and_borders() {
        assert_eq!(link_content_inline_px(200.0), 178.0);
        assert_eq!(link_content_inline_px(120.0), 98.0);
    }

    #[test]
    fn text_takes_what_icon_and_gap_leave() {
        assert_eq!(link_text_inline_px(200.0), 154.0);
        assert_eq!(link_text_inline_px(120.0), 74.0);
    }

    #[test]
    fn items_cap_at_the_row_width() {
        assert_eq!(item_max_inline_px(640.0), 640.0);
        assert_eq!(item_max_inline_px(320.0), 320.0);
    }

    #[test]
    fn border_and_hover_mix_percents() {
        assert!((border_channel(200.0) - 130.0).abs() < 1e-9);
        assert!((hover_channel(200.0) - 16.0).abs() < 1e-9);
        assert_eq!(
            format!("Label{LOCATION_SEPARATOR}Location"),
            "Label · Location"
        );
    }
}

//! The stylesheet geometry of `FtListChannel.scss`
//! (`src/renderer/components/FtListChannel/FtListChannel.scss`),
//! the channel row/card in list and grid layouts.
//!
//! Caller boundary: Vue rendering, the shared `ft-list-item`
//! partial (including the thumbnail hover outline mixin), and the
//! theme custom properties (`--secondary-card-bg-color`,
//! `--secondary-card-bg-blur`, `--secondary-text-color`,
//! `--shape-corner-extra-small`) stay with the caller. There is
//! no JavaScript unit test for this stylesheet, so the tests
//! below follow its rules. Preserved quirks: the centered grid
//! group drops the button list's side margins because narrow
//! columns cannot spare them, the list subscribe button keeps a
//! 12px inline-end margin so a wrapped button lines up with the
//! name, and the metadata separator dot disappears once the
//! metadata wraps.

/// Margin below the info block in grid layout.
pub const GRID_INFO_MARGIN_BLOCK_END_PX: f64 = 12.0;
/// Column gap between name and subscribe button in list layout.
pub const LIST_COLUMN_GAP_PX: f64 = 12.0;
/// The info block's flex basis in list layout, in em: the
/// subscribe button wraps below the name instead of squeezing it
/// on phones.
pub const LIST_INFO_FLEX_BASIS_EM: f64 = 10.0;
/// The subscribe button's inline margins in list layout,
/// `(start, end)`; the column gap spaces its start.
pub const LIST_SUBSCRIBE_MARGIN_INLINE_PX: (f64, f64) = (0.0, 12.0);
/// Metadata separator dot size and its inline-start offset, in
/// em; it sits at 50% block start, translated up by half itself.
pub const SEPARATOR_SIZE_EM: f64 = 0.25;
pub const SEPARATOR_OFFSET_EM: f64 = -0.5;
/// Margin above the video tag line.
pub const VIDEO_TAG_LINE_MARGIN_BLOCK_START_PX: f64 = 3.0;
/// Channel tag metrics: 1px border, 3px gap, 11px/14px text,
/// 2px block and 5px inline padding. The border keeps the tag
/// visible where the secondary card color matches the card; its
/// color mixes 40% of the secondary text color into transparent.
pub const TAG_BORDER_PX: f64 = 1.0;
pub const TAG_GAP_PX: f64 = 3.0;
pub const TAG_FONT_SIZE_PX: f64 = 11.0;
pub const TAG_LINE_HEIGHT_PX: f64 = 14.0;
pub const TAG_PADDING_BLOCK_PX: f64 = 2.0;
pub const TAG_PADDING_INLINE_PX: f64 = 5.0;
pub const TAG_BORDER_TEXT_MIX: f64 = 0.40;
/// At or below this width, grid info lines center their content.
pub const MOBILE_MAX_WIDTH_PX: f64 = 680.0;

/// The info block's flex basis in px at a given font size.
pub fn list_info_flex_basis_px(font_size_px: f64) -> f64 {
    LIST_INFO_FLEX_BASIS_EM * font_size_px
}

/// The separator dot's size in px at a given font size.
pub fn separator_size_px(font_size_px: f64) -> f64 {
    SEPARATOR_SIZE_EM * font_size_px
}

/// Whether the separator dot renders: hidden once the metadata
/// wraps (`.metadataWrapped` sets `content: none`).
pub fn separator_visible(metadata_wrapped: bool) -> bool {
    !metadata_wrapped
}

/// Whether grid info lines center their content: only at or
/// below 680px; wider grid rows center text but not the flex
/// line itself.
pub fn grid_info_line_centered(viewport_width_px: f64) -> bool {
    viewport_width_px <= MOBILE_MAX_WIDTH_PX
}

/// The button list's inline margin: zero in both layouts (the
/// grid cannot spare side margins, the list gap replaces them).
pub fn button_list_margin_inline_px(_grid: bool) -> f64 {
    0.0
}

/// A channel tag's block size: line height plus both block
/// paddings and both borders.
pub fn tag_block_px() -> f64 {
    TAG_LINE_HEIGHT_PX + 2.0 * TAG_PADDING_BLOCK_PX + 2.0 * TAG_BORDER_PX
}

/// A channel tag's inline size for a content width: content plus
/// both inline paddings and both borders. The tag never wraps
/// (`white-space: nowrap`).
pub fn tag_inline_px(content_inline_px: f64) -> f64 {
    content_inline_px + 2.0 * TAG_PADDING_INLINE_PX + 2.0 * TAG_BORDER_PX
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn list_info_basis_scales_with_the_font() {
        assert_eq!(list_info_flex_basis_px(16.0), 160.0);
        assert_eq!(separator_size_px(16.0), 4.0);
    }

    #[test]
    fn separator_dot_hides_once_metadata_wraps() {
        assert!(separator_visible(false));
        assert!(!separator_visible(true));
    }

    #[test]
    fn grid_info_lines_center_only_on_narrow_screens() {
        assert!(grid_info_line_centered(680.0));
        assert!(!grid_info_line_centered(681.0));
    }

    #[test]
    fn button_list_has_no_side_margins_in_either_layout() {
        assert_eq!(button_list_margin_inline_px(true), 0.0);
        assert_eq!(button_list_margin_inline_px(false), 0.0);
        assert_eq!(LIST_SUBSCRIBE_MARGIN_INLINE_PX, (0.0, 12.0));
    }

    #[test]
    fn tag_size_adds_padding_and_border() {
        assert_eq!(tag_block_px(), 20.0);
        assert_eq!(tag_inline_px(60.0), 72.0);
    }
}

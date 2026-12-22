//! The stylesheet geometry of `_compact-list-row.scss`
//! (`src/renderer/scss-partials/_compact-list-row.scss`): the
//! `info` mixin with the compact text of list rows, used by the
//! Playlist page's videos and every list row on phones so they
//! look the same everywhere.
//!
//! Caller boundary: including the mixin in an item's `.info`, Vue
//! rendering, and the Title Lines setting that caps the title stay
//! with the caller. There is no JavaScript unit test for this
//! stylesheet, so the tests below follow its rules. Preserved
//! quirks: the rest area is hidden, the channel name truncates
//! with an ellipsis on one line, and the video-info separator
//! (`::before`) is removed because the info line stacks in a
//! column instead.

/// Title font size; titles follow the Title Lines setting.
pub const TITLE_FONT_SIZE_PX: f64 = 16.0;
/// Title font weight.
pub const TITLE_FONT_WEIGHT: u32 = 500;
/// Title line height multiplier.
pub const TITLE_LINE_HEIGHT: f64 = 1.35;
/// Info line font size.
pub const INFO_FONT_SIZE_PX: f64 = 13.0;
/// Info line line height multiplier.
pub const INFO_LINE_HEIGHT: f64 = 1.35;
/// Gap between the stacked info-line entries.
pub const INFO_GAP_PX: f64 = 4.0;
/// Block-start margin above the info line.
pub const INFO_MARGIN_BLOCK_START_PX: f64 = 4.0;

/// One title line in px.
pub fn title_line_height_px() -> f64 {
    TITLE_FONT_SIZE_PX * TITLE_LINE_HEIGHT
}

/// One info-line entry in px.
pub fn info_line_height_px() -> f64 {
    INFO_FONT_SIZE_PX * INFO_LINE_HEIGHT
}

/// Title block size for a given number of lines.
pub fn title_block_px(lines: u32) -> f64 {
    f64::from(lines) * title_line_height_px()
}

/// Info-line block size for a given number of stacked entries:
/// the entries plus the gaps between them, without the
/// block-start margin. No entries take no room.
pub fn info_block_px(entries: u32) -> f64 {
    if entries == 0 {
        0.0
    } else {
        f64::from(entries) * info_line_height_px() + f64::from(entries - 1) * INFO_GAP_PX
    }
}

/// The whole `.info` block size: `block-size: auto`, so the title
/// plus, when there are info entries, the margin and the stacked
/// info line. The hidden rest area adds nothing.
pub fn info_total_block_px(title_lines: u32, info_entries: u32) -> f64 {
    let info = if info_entries == 0 {
        0.0
    } else {
        INFO_MARGIN_BLOCK_START_PX + info_block_px(info_entries)
    };
    title_block_px(title_lines) + info
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn line_heights_follow_the_font_sizes() {
        assert!((title_line_height_px() - 21.6).abs() < 1e-9);
        assert!((info_line_height_px() - 17.55).abs() < 1e-9);
    }

    #[test]
    fn title_block_scales_with_lines() {
        assert!((title_block_px(1) - 21.6).abs() < 1e-9);
        assert!((title_block_px(2) - 43.2).abs() < 1e-9);
    }

    #[test]
    fn info_block_stacks_entries_with_gaps() {
        assert_eq!(info_block_px(0), 0.0);
        assert!((info_block_px(1) - 17.55).abs() < 1e-9);
        assert!((info_block_px(2) - 39.1).abs() < 1e-9);
    }

    #[test]
    fn total_adds_margin_only_with_info_entries() {
        assert!((info_total_block_px(2, 0) - 43.2).abs() < 1e-9);
        assert!((info_total_block_px(2, 2) - 86.3).abs() < 1e-9);
        assert!((info_total_block_px(1, 1) - 43.15).abs() < 1e-9);
    }
}

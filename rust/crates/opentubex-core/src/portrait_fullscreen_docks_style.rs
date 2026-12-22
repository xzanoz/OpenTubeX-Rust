//! Portrait fullscreen dock geometry of `portraitFullscreenDocks.css`
//! (`src/renderer/components/FtShakaVideoPlayer/opentubex/portraitFullscreenDocks.css`),
//! where an open dock sheet takes the lower part of a portrait
//! fullscreen player and the video keeps the top strip.
//!
//! Caller boundary: the player and dock components, the
//! `portraitFullscreenDocks` / `fullscreenDockLayoutOpen` class
//! state, sheet content, and the theme values behind
//! `--card-bg-color`, `--secondary-text-color`, and
//! `--ui-roundness` stay with the caller. There is no JavaScript
//! unit test for this stylesheet, so the tests below follow its
//! rules.

/// `--side-panel-width` in this layout: no side panel.
pub const SIDE_PANEL_WIDTH_PX: f64 = 0.0;
/// Player strip block share while a dock layout is open.
pub const OPEN_PLAYER_BLOCK_FRACTION: f64 = 0.30;
/// Overlays (ended, countdown, spinner, annotations, captions)
/// sit above the sheet: `inset-block-end: 70%`.
pub const OVERLAY_INSET_BLOCK_END_FRACTION: f64 = 0.70;
/// Dock sheet child inline share: the full width.
pub const SHEET_CHILD_INLINE_FRACTION: f64 = 1.0;
/// Dock header minimum block size, padding, and gap.
pub const HEADER_MIN_BLOCK_PX: f64 = 64.0;
pub const HEADER_PADDING_BLOCK_START_PX: f64 = 16.0;
pub const HEADER_PADDING_BLOCK_END_PX: f64 = 8.0;
pub const HEADER_GAP_PX: f64 = 8.0;
/// The header drag handle (`::before`): size, top offset, and
/// opacity. Its inline start is `calc(50% - 16px)` and its radius
/// `calc(2px * var(--ui-roundness))`.
pub const HANDLE_INLINE_PX: f64 = 32.0;
pub const HANDLE_BLOCK_PX: f64 = 4.0;
pub const HANDLE_INSET_BLOCK_START_PX: f64 = 5.0;
pub const HANDLE_OPACITY: f64 = 0.5;
/// Minimum touch target for header buttons.
pub const HEADER_BUTTON_MIN_PX: f64 = 48.0;
/// Gap in the column-direction queue heading.
pub const QUEUE_HEADING_GAP_PX: f64 = 2.0;

/// Header classes sharing the dock header rules, in source order.
pub const HEADER_CLASSES: [&str; 8] = [
    "chapterOverlayHeader",
    "fullscreenMetadataHeader",
    "transcriptHeader",
    "sponsorBlockHeader",
    "liveChatDockHeader",
    "fullscreenCommentHeader",
    "playlistDockHeader",
    "fullscreenDockHeader",
];

/// Player strip block size while a dock layout is open.
pub fn open_player_block_px(container_block_px: f64) -> f64 {
    OPEN_PLAYER_BLOCK_FRACTION * container_block_px
}

/// Sheet block size left below the player strip.
pub fn open_sheet_block_px(container_block_px: f64) -> f64 {
    container_block_px - open_player_block_px(container_block_px)
}

/// Overlay distance from the block end while a dock is open.
pub fn overlay_inset_block_end_px(container_block_px: f64) -> f64 {
    OVERLAY_INSET_BLOCK_END_FRACTION * container_block_px
}

/// Drag handle inline start: centered, `calc(50% - 16px)`.
pub fn handle_inset_inline_start_px(header_inline_px: f64) -> f64 {
    header_inline_px / 2.0 - HANDLE_INLINE_PX / 2.0
}

/// Drag handle corner radius at a `--ui-roundness` value.
pub fn handle_border_radius_px(ui_roundness: f64) -> f64 {
    2.0 * ui_roundness
}

/// Whether a sheet child is hidden: a `.shaka-no-propagation`
/// child that is neither open nor the chapter overlay.
pub fn sheet_child_hidden(
    is_no_propagation: bool,
    is_open: bool,
    is_chapter_overlay: bool,
) -> bool {
    is_no_propagation && !is_open && !is_chapter_overlay
}

/// The compact music metadata is hidden while a dock layout is
/// open, because the fullscreen title already labels the surface.
pub fn music_metadata_hidden(dock_layout_open: bool) -> bool {
    dock_layout_open
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn open_layout_splits_thirty_seventy() {
        assert_eq!(open_player_block_px(1000.0), 300.0);
        assert_eq!(open_sheet_block_px(1000.0), 700.0);
        assert_eq!(overlay_inset_block_end_px(1000.0), 700.0);
        assert_eq!(SIDE_PANEL_WIDTH_PX, 0.0);
    }

    #[test]
    fn handle_is_centered_and_roundness_scaled() {
        assert_eq!(handle_inset_inline_start_px(400.0), 184.0);
        assert_eq!(handle_inset_inline_start_px(32.0), 0.0);
        assert_eq!(handle_border_radius_px(1.0), 2.0);
        assert_eq!(handle_border_radius_px(0.0), 0.0);
        assert_eq!(HANDLE_OPACITY, 0.5);
    }

    #[test]
    fn sheet_child_hidden_only_when_closed_non_chapter() {
        assert!(sheet_child_hidden(true, false, false));
        assert!(!sheet_child_hidden(true, true, false));
        assert!(!sheet_child_hidden(true, false, true));
        assert!(!sheet_child_hidden(false, false, false));
    }

    #[test]
    fn header_rules_cover_eight_dock_headers() {
        assert_eq!(HEADER_CLASSES.len(), 8);
        assert!(HEADER_CLASSES.contains(&"fullscreenDockHeader"));
        assert_eq!(HEADER_MIN_BLOCK_PX, 64.0);
        assert_eq!(HEADER_BUTTON_MIN_PX, 48.0);
        assert!(music_metadata_hidden(true));
        assert!(!music_metadata_hidden(false));
    }
}

//! The stylesheet geometry of `FtChannelBubble.css`
//! (`src/renderer/components/FtChannelBubble/FtChannelBubble.css`),
//! the channel bubble: a round avatar over a channel name in a
//! padded, selectable tile.
//!
//! Caller boundary: Vue rendering, the channel data, selection
//! state, and the theme custom properties (`--shape-corner-large`,
//! `--shape-corner-medium`, `--motion-default-effects`,
//! `--motion-fast-spatial`, `--side-nav-hover-*`,
//! `--selected-container-color`, `--on-selected-container-color`)
//! stay with the caller. There is no JavaScript unit test for this
//! stylesheet, so the tests below follow its rules. Preserved
//! quirks: no `box-sizing` is set, so the 100px tile is
//! content-box and padding and margin add on top; the corner
//! radius only transitions under the pointer, so UI Roundness
//! changes stay instant; and pressing the tile tightens its
//! radius from large to medium.

/// Tile content size, square (`inline-size`/`block-size: 100px`).
pub const TILE_CONTENT_PX: f64 = 100.0;
/// Tile padding on every side.
pub const TILE_PADDING_PX: f64 = 10.0;
/// Tile margin on every side, keeping neighboring bubbles'
/// rounded backgrounds apart.
pub const TILE_MARGIN_PX: f64 = 4.0;
/// Gap between the avatar and the channel name.
pub const TILE_GAP_PX: f64 = 16.0;

/// Avatar box size, square, `object-fit: cover`, fully round.
pub const BUBBLE_PX: f64 = 50.0;
/// Font size of an icon shown in place of the avatar image.
pub const BUBBLE_ICON_FONT_PX: f64 = 50.0;
/// The selected overlay's inset from the tile's block start and
/// its black background opacity (`rgb(0 0 0 / 50%)`).
pub const SELECTED_INSET_BLOCK_START_PX: f64 = 10.0;
pub const SELECTED_BG_ALPHA: f64 = 0.50;
/// The check icon's font size and its insets from the block and
/// inline starts.
pub const ICON_FONT_PX: f64 = 25.0;
pub const ICON_INSET_PX: f64 = 12.0;
/// Channel name font size; the name spans the tile's content
/// inline size and truncates with an ellipsis.
pub const CHANNEL_NAME_FONT_PX: f64 = 13.0;

/// The tile's border-box size: content-box, so padding adds to
/// the 100px content on both sides (there is no border).
pub fn tile_border_box_px() -> f64 {
    TILE_CONTENT_PX + 2.0 * TILE_PADDING_PX
}

/// The tile's full footprint including its margin on both sides,
/// the pitch at which neighboring bubbles repeat.
pub fn tile_footprint_px() -> f64 {
    tile_border_box_px() + 2.0 * TILE_MARGIN_PX
}

/// The avatar's corner radius: `border-radius: 100%` of its box.
pub fn bubble_radius_px() -> f64 {
    BUBBLE_PX / 2.0
}

/// The block size left for the channel name inside the tile: the
/// content minus the avatar and the gap between them.
pub fn channel_name_block_px() -> f64 {
    TILE_CONTENT_PX - BUBBLE_PX - TILE_GAP_PX
}

/// The tile's corner radius: `--shape-corner-medium` while
/// pressed (`:active`), `--shape-corner-large` otherwise, both
/// supplied by the caller.
pub fn tile_radius_px(
    shape_corner_large_px: f64,
    shape_corner_medium_px: f64,
    active: bool,
) -> f64 {
    if active {
        shape_corner_medium_px
    } else {
        shape_corner_large_px
    }
}

/// Whether the corner radius transitions: only under the pointer
/// (`:hover`/`:active`), so UI Roundness changes stay instant.
/// Background and color always transition.
pub fn radius_transitions(hover: bool, active: bool) -> bool {
    hover || active
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tile_is_content_box_with_padding_and_margin() {
        assert_eq!(tile_border_box_px(), 120.0);
        assert_eq!(tile_footprint_px(), 128.0);
    }

    #[test]
    fn avatar_is_a_circle_at_its_box_size() {
        assert_eq!(bubble_radius_px(), 25.0);
    }

    #[test]
    fn name_takes_what_avatar_and_gap_leave() {
        assert_eq!(channel_name_block_px(), 34.0);
    }

    #[test]
    fn pressing_tightens_the_tile_radius() {
        assert_eq!(tile_radius_px(28.0, 12.0, false), 28.0);
        assert_eq!(tile_radius_px(28.0, 12.0, true), 12.0);
    }

    #[test]
    fn radius_only_transitions_under_the_pointer() {
        assert!(!radius_transitions(false, false));
        assert!(radius_transitions(true, false));
        assert!(radius_transitions(false, true));
    }
}

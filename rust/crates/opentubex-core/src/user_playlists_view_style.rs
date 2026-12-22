//! The stylesheet geometry of `UserPlaylists.css`
//! (`src/renderer/views/UserPlaylists/UserPlaylists.css`), the user
//! playlists view: the capped card, its heading actions, the
//! playlist grid overrides, and the repair prompt.
//!
//! Caller boundary: Vue rendering (including `getPlaylistGridRows`,
//! which sizes grid rows up front and relies on the card cap), the
//! playlist data, and the theme custom properties stay with the
//! caller. There is no JavaScript unit test for this stylesheet,
//! so the tests below follow its rules. Preserved quirks: playlist
//! tiles reserve no space for video metadata, the list item's info
//! spans both grid rows so the reorder handle stays centered on
//! the thumbnail, and the same `--library-touch-target` token
//! falls back to 44px for heading buttons but 40px for the icon
//! button.

/// Gap token shared by the heading margin: `--playlist-control-gap`.
pub const CONTROL_GAP_PX: f64 = 20.0;
/// Card maximum inline size as a share of the dynamic viewport
/// inline size (`92dvi`); `getPlaylistGridRows` relies on this cap.
pub const CARD_MAX_VIEWPORT_INLINE_SHARE: f64 = 0.92;
/// Card block margin: none above, this below; inline auto centers
/// it. The card is border-box at full width.
pub const CARD_MARGIN_BLOCK_END_PX: f64 = 60.0;
/// Playlist group bar top margin.
pub const GROUP_BAR_MARGIN_BLOCK_START_PX: f64 = 16.0;
/// Grid item block padding; grid items reserve no minimum block
/// size for video metadata.
pub const GRID_ITEM_PADDING_BLOCK_PX: f64 = 6.0;
/// Rows the list item's info spans (`grid-row: 1 / span 2`) beside
/// the thumbnail row and the flexible row.
pub const LIST_INFO_ROW_SPAN: u32 = 2;

/// Heading actions gap, tightened in a narrow route container.
pub const HEADING_ACTIONS_GAP_PX: f64 = 8.0;
pub const HEADING_ACTIONS_GAP_NARROW_PX: f64 = 6.0;
/// Route container inline size at or below which the narrow
/// heading layout applies.
pub const NARROW_CONTAINER_PX: f64 = 800.0;
/// Flex grow factors in the narrow layout: the title takes the
/// spare space so the actions only stretch on their own row.
pub const TITLE_FLEX_GROW_NARROW: f64 = 1000.0;
pub const ACTIONS_FLEX_GROW_NARROW: f64 = 1.0;
/// Heading button minimum block size fallback when
/// `--library-touch-target` is unset.
pub const HEADING_BUTTON_MIN_BLOCK_FALLBACK_PX: f64 = 44.0;
/// Heading icon button minimum size fallback for the same token.
pub const ICON_BUTTON_MIN_FALLBACK_PX: f64 = 40.0;
/// Repair prompt maximum inline size (`min(520px, 100%)`).
pub const REPAIR_PROMPT_MAX_INLINE_PX: f64 = 520.0;

/// The card's inline size: the container up to the viewport share
/// cap.
pub fn card_inline_px(container_inline_px: f64, viewport_inline_px: f64) -> f64 {
    container_inline_px.min(CARD_MAX_VIEWPORT_INLINE_SHARE * viewport_inline_px)
}

/// The heading's bottom margin: the control gap token.
pub fn heading_margin_block_end_px() -> f64 {
    CONTROL_GAP_PX
}

/// A grid item's block size for a given content height: the
/// content plus both block paddings, with no reserved minimum.
pub fn grid_item_block_px(content_block_px: f64) -> f64 {
    content_block_px + 2.0 * GRID_ITEM_PADDING_BLOCK_PX
}

/// The heading actions gap for the route container's inline size.
pub fn heading_actions_gap_px(container_inline_px: f64) -> f64 {
    if container_inline_px <= NARROW_CONTAINER_PX {
        HEADING_ACTIONS_GAP_NARROW_PX
    } else {
        HEADING_ACTIONS_GAP_PX
    }
}

/// The (title, actions) flex grow factors for the route
/// container's inline size: both zero in the wide layout, where
/// the actions hug the inline end by auto margin instead.
pub fn heading_flex_grows(container_inline_px: f64) -> (f64, f64) {
    if container_inline_px <= NARROW_CONTAINER_PX {
        (TITLE_FLEX_GROW_NARROW, ACTIONS_FLEX_GROW_NARROW)
    } else {
        (0.0, 0.0)
    }
}

/// The heading button minimum block size: the library touch
/// target token when set, its 44px fallback otherwise.
pub fn heading_button_min_block_px(library_touch_target_px: Option<f64>) -> f64 {
    library_touch_target_px.unwrap_or(HEADING_BUTTON_MIN_BLOCK_FALLBACK_PX)
}

/// The heading icon button minimum size: the same token, but a
/// 40px fallback.
pub fn icon_button_min_px(library_touch_target_px: Option<f64>) -> f64 {
    library_touch_target_px.unwrap_or(ICON_BUTTON_MIN_FALLBACK_PX)
}

/// The repair prompt's inline size: its cap or the container,
/// whichever is smaller.
pub fn repair_prompt_inline_px(container_inline_px: f64) -> f64 {
    container_inline_px.min(REPAIR_PROMPT_MAX_INLINE_PX)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn card_caps_at_the_viewport_share() {
        assert_eq!(card_inline_px(2000.0, 1000.0), 920.0);
        assert_eq!(card_inline_px(700.0, 1000.0), 700.0);
    }

    #[test]
    fn heading_margin_is_the_control_gap() {
        assert_eq!(heading_margin_block_end_px(), 20.0);
    }

    #[test]
    fn grid_item_adds_only_its_padding() {
        assert_eq!(grid_item_block_px(90.0), 102.0);
        assert_eq!(grid_item_block_px(0.0), 12.0);
    }

    #[test]
    fn narrow_container_tightens_the_heading() {
        assert_eq!(heading_actions_gap_px(800.0), 6.0);
        assert_eq!(heading_actions_gap_px(801.0), 8.0);
        assert_eq!(heading_flex_grows(800.0), (1000.0, 1.0));
        assert_eq!(heading_flex_grows(801.0), (0.0, 0.0));
    }

    #[test]
    fn touch_target_fallbacks_differ_by_button() {
        assert_eq!(heading_button_min_block_px(None), 44.0);
        assert_eq!(icon_button_min_px(None), 40.0);
        assert_eq!(heading_button_min_block_px(Some(48.0)), 48.0);
        assert_eq!(icon_button_min_px(Some(48.0)), 48.0);
    }

    #[test]
    fn repair_prompt_caps_at_its_maximum() {
        assert_eq!(repair_prompt_inline_px(900.0), 520.0);
        assert_eq!(repair_prompt_inline_px(360.0), 360.0);
    }
}

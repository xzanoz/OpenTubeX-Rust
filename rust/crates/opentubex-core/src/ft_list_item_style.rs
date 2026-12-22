//! The stylesheet geometry of `_ft-list-item.scss`
//! (`src/renderer/scss-partials/_ft-list-item.scss`), the shared
//! video, playlist, channel, and category list item.
//!
//! Caller boundary: Vue rendering, the compact-list-row partial,
//! drag and swipe gestures, and theme custom properties (colors,
//! shape corners, motion, `--ui-density`, thumbnail sizes) stay
//! with the caller. There is no JavaScript unit test for this
//! stylesheet, so the tests below follow its rules. Preserved
//! quirks: watched items only regain full contrast on hover, the
//! description margin is physical so it stays on the UI end side
//! when its own direction differs, and hover-only thumbnail
//! actions stay visible while their dropdown is open.

/// Thumbnail overlay icon opacity; an open dropdown forces 1 so
/// the menu is not see-through.
pub const THUMBNAIL_OVERLAY_OPACITY: f64 = 0.85;
/// Grid-mode grab bar block padding, in `em`.
pub const GRID_GRAB_BAR_PADDING_EM: f64 = 1.0;
/// Channel name row gap.
pub const CHANNEL_NAME_GAP_PX: f64 = 6.0;
/// Grab bar icon vertical alignment, and disabled opacity.
pub const GRAB_ICON_VALIGN_EM: f64 = -0.15;
pub const GRAB_DISABLED_OPACITY: f64 = 0.3;

/// Item padding at UI density 1; scaled by `--ui-density`.
pub const ITEM_PADDING_PX: f64 = 6.0;
/// Title-focus outline around the whole item: 2px, offset 1px,
/// plus a 1px contrast shadow.
pub const FOCUS_OUTLINE_PX: f64 = 2.0;
pub const FOCUS_OUTLINE_OFFSET_PX: f64 = 1.0;
pub const FOCUS_SHADOW_PX: f64 = 1.0;
/// Thumbnail hover outline, hover-capable pointers only.
pub const THUMBNAIL_HOVER_OUTLINE_PX: f64 = 3.0;
/// Video-card info column row gap at density 1, channel weight.
pub const VIDEO_INFO_ROW_GAP_PX: f64 = 5.0;
pub const CHANNEL_NAME_WEIGHT: u32 = 500;

/// Thumbnail badges (watched, duration, playlist index): 15px,
/// line height 1.2, padding 3px block / 4px inline; watch
/// playlist items shrink them to 12px with 4px margins.
pub const BADGE_FONT_PX: f64 = 15.0;
pub const BADGE_LINE_HEIGHT: f64 = 1.2;
pub const BADGE_PADDING_BLOCK_PX: f64 = 3.0;
pub const BADGE_PADDING_INLINE_PX: f64 = 4.0;
pub const BADGE_SIDEBAR_FONT_PX: f64 = 12.0;
pub const BADGE_MARGIN_PX: f64 = 4.0;
/// Sidebar thumbnail image block size; recommendations instead
/// fix the inline size at 163px.
pub const SIDEBAR_THUMBNAIL_BLOCK_PX: f64 = 75.0;
pub const RECOMMENDATION_THUMBNAIL_INLINE_PX: f64 = 163.0;
/// External-player and thumbnail action icon size.
pub const THUMBNAIL_ICON_FONT_PX: f64 = 17.0;
/// Playlist icons: 8px margins and gap.
pub const PLAYLIST_ICONS_MARGIN_PX: f64 = 8.0;
pub const PLAYLIST_ICONS_GAP_PX: f64 = 8.0;
/// Watched progress bar stacking above the thumbnail link.
pub const WATCHED_PROGRESS_Z_INDEX: i32 = 2;
/// Playlist video-count strip inline size and font size.
pub const VIDEO_COUNT_INLINE_PX: f64 = 60.0;
pub const VIDEO_COUNT_FONT_PX: f64 = 20.0;

/// Channel image size; game images keep the same block size at
/// a 5/7 inline ratio.
pub const CHANNEL_IMAGE_PX: f64 = 130.0;
pub const GAME_IMAGE_INLINE_RATIO: f64 = 5.0 / 7.0;

/// Info column minimum inline size, in `em`, and the options
/// dropdown cap: at most 320px, viewport minus 16px.
pub const INFO_MIN_INLINE_EM: f64 = 10.0;
pub const OPTIONS_DROPDOWN_MAX_INLINE_PX: f64 = 320.0;
pub const OPTIONS_DROPDOWN_VIEWPORT_INSET_PX: f64 = 16.0;
/// Title: 20px, line height 1.3; sidebar items 15px.
pub const TITLE_FONT_PX: f64 = 20.0;
pub const TITLE_LINE_HEIGHT: f64 = 1.3;
pub const TITLE_SIDEBAR_FONT_PX: f64 = 15.0;
/// Info line: 14px, 0.75em column gap, 5px block-start margin;
/// sidebar items 12px. The channel dot is 0.25em, offset
/// -0.5em inline and half a line block.
pub const INFO_LINE_FONT_PX: f64 = 14.0;
pub const INFO_LINE_COLUMN_GAP_EM: f64 = 0.75;
pub const INFO_LINE_MARGIN_BLOCK_START_PX: f64 = 5.0;
pub const INFO_LINE_SIDEBAR_FONT_PX: f64 = 12.0;
pub const INFO_DOT_EM: f64 = 0.25;
pub const INFO_DOT_INLINE_OFFSET_EM: f64 = -0.5;
/// Description: 14px, at most 50px tall, hidden at or below
/// 680px; its physical end margin in list layout is 10px.
pub const DESCRIPTION_FONT_PX: f64 = 14.0;
pub const DESCRIPTION_MAX_BLOCK_PX: f64 = 50.0;
pub const DESCRIPTION_HIDE_MAX_WIDTH_PX: f64 = 680.0;
pub const DESCRIPTION_END_MARGIN_PX: f64 = 10.0;

/// List layout: thumbnail 20px inline-end margin (10px sidebar,
/// 12px phone result rows), grab bar padding 4px/12px inline.
pub const LIST_THUMBNAIL_MARGIN_PX: f64 = 20.0;
pub const LIST_SIDEBAR_THUMBNAIL_MARGIN_PX: f64 = 10.0;
pub const LIST_PHONE_RESULT_THUMBNAIL_MARGIN_PX: f64 = 12.0;
pub const LIST_GRAB_PADDING_INLINE_START_PX: f64 = 4.0;
pub const LIST_GRAB_PADDING_INLINE_END_PX: f64 = 12.0;
/// Watch playlist rows cap the thumbnail column at 45% and the
/// image at 133px so it scales instead of cropping.
pub const WATCH_THUMBNAIL_COLUMN_SHARE: f64 = 0.45;
pub const WATCH_THUMBNAIL_INLINE_PX: f64 = 133.0;
/// Result rows: thumbnail list size default 336px, at most 25vi
/// (30vi at or below 680px); channel images cap the same way.
pub const RESULT_THUMBNAIL_DEFAULT_PX: f64 = 336.0;
pub const RESULT_THUMBNAIL_MAX_SHARE: f64 = 0.25;
pub const RESULT_THUMBNAIL_MOBILE_MAX_SHARE: f64 = 0.30;

/// Grid layout: minimum block size 230px, thumbnail block-end
/// padding 12px at density 1, 16/9 image, title 18px, info line
/// 13px with an 8px block-start margin at density 1.
pub const GRID_MIN_BLOCK_PX: f64 = 230.0;
pub const GRID_THUMBNAIL_PADDING_BLOCK_END_PX: f64 = 12.0;
pub const GRID_TITLE_FONT_PX: f64 = 18.0;
pub const GRID_INFO_LINE_FONT_PX: f64 = 13.0;
pub const GRID_INFO_LINE_MARGIN_BLOCK_START_PX: f64 = 8.0;

/// Item padding for a UI density.
pub fn item_padding_px(ui_density: f64) -> f64 {
    ITEM_PADDING_PX * ui_density
}

/// Grid item block-end padding, in `em`, for a UI density. A
/// leading grab bar zeroes the block-start padding instead.
pub fn grid_padding_block_end_em(ui_density: f64) -> f64 {
    GRID_GRAB_BAR_PADDING_EM * ui_density
}

/// Game image inline size.
pub fn game_image_inline_px() -> f64 {
    CHANNEL_IMAGE_PX * GAME_IMAGE_INLINE_RATIO
}

/// Options dropdown inline size for a viewport inline size.
pub fn options_dropdown_inline_px(viewport_inline_px: f64) -> f64 {
    OPTIONS_DROPDOWN_MAX_INLINE_PX.min(viewport_inline_px - OPTIONS_DROPDOWN_VIEWPORT_INSET_PX)
}

/// Whether the description snippet shows at a viewport width.
pub fn description_visible(viewport_width_px: f64) -> bool {
    viewport_width_px > DESCRIPTION_HIDE_MAX_WIDTH_PX
}

/// Result-row thumbnail inline size: the list size token capped
/// by the viewport share, wider share on narrow viewports.
pub fn result_thumbnail_inline_px(viewport_inline_px: f64, thumbnail_list_size_px: f64) -> f64 {
    let share = if viewport_inline_px <= DESCRIPTION_HIDE_MAX_WIDTH_PX {
        RESULT_THUMBNAIL_MOBILE_MAX_SHARE
    } else {
        RESULT_THUMBNAIL_MAX_SHARE
    };
    thumbnail_list_size_px.min(viewport_inline_px * share)
}

/// Opacity of a hover-revealed thumbnail action. Without hover
/// capability the hiding rule does not apply, so it stays at the
/// overlay opacity; bookmarked and always-visible icons too.
pub fn hover_action_opacity(
    hover_capable: bool,
    hovered_or_focused: bool,
    always_visible: bool,
) -> f64 {
    if !hover_capable || always_visible {
        THUMBNAIL_OVERLAY_OPACITY
    } else if hovered_or_focused {
        1.0
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn density_scales_padding() {
        assert_eq!(item_padding_px(1.0), 6.0);
        assert_eq!(item_padding_px(0.5), 3.0);
        assert_eq!(grid_padding_block_end_em(1.0), 1.0);
        assert_eq!(grid_padding_block_end_em(0.5), 0.5);
    }

    #[test]
    fn result_thumbnail_caps_by_viewport_share() {
        assert_eq!(result_thumbnail_inline_px(2000.0, 336.0), 336.0);
        assert_eq!(result_thumbnail_inline_px(1000.0, 336.0), 250.0);
        assert_eq!(result_thumbnail_inline_px(600.0, 336.0), 180.0);
        assert_eq!(result_thumbnail_inline_px(680.0, 336.0), 204.0);
    }

    #[test]
    fn description_and_dropdown_bounds() {
        assert!(description_visible(681.0));
        assert!(!description_visible(680.0));
        assert_eq!(options_dropdown_inline_px(1000.0), 320.0);
        assert_eq!(options_dropdown_inline_px(300.0), 284.0);
    }

    #[test]
    fn hover_actions_hide_only_with_hover() {
        assert_eq!(hover_action_opacity(true, false, false), 0.0);
        assert_eq!(hover_action_opacity(true, true, false), 1.0);
        assert_eq!(hover_action_opacity(true, false, true), 0.85);
        assert_eq!(hover_action_opacity(false, false, false), 0.85);
    }
}

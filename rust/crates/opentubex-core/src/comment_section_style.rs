//! The stylesheet geometry of `CommentSection.css`
//! (`src/renderer/components/CommentSection/CommentSection.css`),
//! the comment card, fullscreen and phone docks, and threads.
//!
//! Caller boundary: Vue rendering, comment data, overlay
//! scrollbars, and theme custom properties (colors, shape
//! corners, motion, avatar size) stay with the caller. There is
//! no JavaScript unit test for this stylesheet, so the tests
//! below follow its rules. Preserved quirks: offscreen threads
//! skip rendering only where the page scrolls, comment text
//! keeps a physical avatar margin so RTL content does not move
//! the gutter, and the reload button padding is forced so
//! Electron zoom cannot resize it.

/// Card inline padding; fullscreen composers use 15px so they
/// line up with the comments once the card padding drops.
pub const CARD_PADDING_INLINE_PX: f64 = 16.0;
pub const FULLSCREEN_COMPOSER_PADDING_INLINE_PX: f64 = 15.0;
/// Fullscreen header: 52px, z-index 2, gap 8px, padding
/// 14px/8px inline, 52% black over a 10% white bottom border.
pub const FULLSCREEN_HEADER_BLOCK_PX: f64 = 52.0;
pub const FULLSCREEN_HEADER_Z_INDEX: i32 = 2;
pub const FULLSCREEN_HEADER_GAP_PX: f64 = 8.0;
pub const FULLSCREEN_HEADER_PADDING_START_PX: f64 = 14.0;
pub const FULLSCREEN_HEADER_PADDING_END_PX: f64 = 8.0;
pub const FULLSCREEN_HEADER_BG_ALPHA: f64 = 0.52;
pub const FULLSCREEN_HEADER_BORDER_ALPHA: f64 = 0.10;
/// Header title: 18px, gap 9px, letter spacing -0.01em.
pub const HEADER_TITLE_FONT_PX: f64 = 18.0;
pub const HEADER_TITLE_GAP_PX: f64 = 9.0;
pub const HEADER_TITLE_LETTER_SPACING_EM: f64 = -0.01;
/// Header actions: gap 4px, 36px round buttons, 18px icons;
/// disabled opacity 0.5, white overlays 20% hover, 34% active,
/// 42% active hovered.
pub const HEADER_ACTIONS_GAP_PX: f64 = 4.0;
pub const HEADER_ACTION_SIZE_PX: f64 = 36.0;
pub const HEADER_ACTION_FONT_PX: f64 = 18.0;
pub const HEADER_ACTION_DISABLED_OPACITY: f64 = 0.5;
pub const HEADER_ACTION_HOVER_ALPHA: f64 = 0.20;
pub const HEADER_ACTION_ACTIVE_ALPHA: f64 = 0.34;
pub const HEADER_ACTION_ACTIVE_HOVER_ALPHA: f64 = 0.42;
/// Creator filter avatar: 20px, 24px inside a header action.
pub const CREATOR_FILTER_AVATAR_PX: f64 = 20.0;
pub const CREATOR_FILTER_AVATAR_HEADER_PX: f64 = 24.0;

/// Filter menu: z-index 5, 8px below its anchor, at most 260px
/// and viewport minus 32px. Sort menu: z-index 3, 40px from
/// the inline end, 260px capped at 40vi minus 48px. Dock menus
/// align 8px from the header end, at most header minus 16px.
pub const FILTER_MENU_Z_INDEX: i32 = 5;
pub const MENU_OFFSET_PX: f64 = 8.0;
pub const MENU_INLINE_PX: f64 = 260.0;
pub const FILTER_MENU_VIEWPORT_INSET_PX: f64 = 32.0;
pub const SORT_MENU_Z_INDEX: i32 = 3;
pub const SORT_MENU_INLINE_END_PX: f64 = 40.0;
pub const SORT_MENU_MAX_VIEWPORT_SHARE: f64 = 0.40;
pub const SORT_MENU_VIEWPORT_INSET_PX: f64 = 48.0;
pub const DOCK_MENU_INLINE_END_PX: f64 = 8.0;
pub const DOCK_MENU_HEADER_INSET_PX: f64 = 16.0;
/// Filter sheet: padding 4px/12px block; rows at least 56px,
/// 24px icon column, gap 16px, padding 24px inline, 20px icons.
pub const FILTER_SHEET_PADDING_BLOCK_START_PX: f64 = 4.0;
pub const FILTER_SHEET_PADDING_BLOCK_END_PX: f64 = 12.0;
pub const FILTER_SHEET_ROW_MIN_BLOCK_PX: f64 = 56.0;
pub const FILTER_SHEET_ICON_COLUMN_PX: f64 = 24.0;
pub const FILTER_SHEET_ROW_GAP_PX: f64 = 16.0;
pub const FILTER_SHEET_ROW_PADDING_INLINE_PX: f64 = 24.0;
pub const FILTER_SHEET_ICON_FONT_PX: f64 = 20.0;

/// Auto-load sentinel and reserved space block sizes.
pub const AUTO_LOAD_SENTINEL_MIN_BLOCK_PX: f64 = 1.0;
pub const AUTO_LOAD_SPACE_MIN_BLOCK_PX: f64 = 64.0;
/// Load buttons and refused message block margin.
pub const LOAD_BUTTON_MARGIN_BLOCK_PX: f64 = 8.0;
/// Empty state: gap 8px, padding 16px block, 24px message only.
pub const NO_COMMENTS_GAP_PX: f64 = 8.0;
pub const NO_COMMENTS_PADDING_BLOCK_PX: f64 = 16.0;
pub const NO_COMMENTS_MESSAGE_PADDING_BLOCK_PX: f64 = 24.0;

/// Comment header: gap 16px, 16px block-start padding; actions
/// gap 8px, 36px icon buttons at 14px.
pub const COMMENT_HEADER_GAP_PX: f64 = 16.0;
pub const COMMENT_HEADER_PADDING_BLOCK_START_PX: f64 = 16.0;
pub const COMMENT_HEADER_ACTIONS_GAP_PX: f64 = 8.0;
pub const COMMENT_HEADER_ICON_SIZE_PX: f64 = 36.0;
pub const COMMENT_HEADER_ICON_FONT_PX: f64 = 14.0;
/// Tools: padding 8px block, search row gap 8px, close 36px;
/// card tools at most 480px with 16px top padding, fullscreen
/// tools 12px/14px over the header scrim, input 35% black.
pub const TOOLS_PADDING_BLOCK_PX: f64 = 8.0;
pub const SEARCH_ROW_GAP_PX: f64 = 8.0;
pub const SEARCH_CLOSE_PX: f64 = 36.0;
pub const CARD_TOOLS_MAX_INLINE_PX: f64 = 480.0;
pub const CARD_TOOLS_PADDING_BLOCK_START_PX: f64 = 16.0;
pub const FULLSCREEN_TOOLS_PADDING_BLOCK_PX: f64 = 12.0;
pub const FULLSCREEN_TOOLS_PADDING_INLINE_PX: f64 = 14.0;
pub const FULLSCREEN_TOOLS_INPUT_ALPHA: f64 = 0.35;
/// Filter count and timed hint: 13px; count margin 8px top,
/// hint margins 8px/16px, no-results margin 24px block.
pub const TOOLS_NOTE_FONT_PX: f64 = 13.0;
pub const FILTER_COUNT_MARGIN_BLOCK_START_PX: f64 = 8.0;
pub const TIMED_HINT_MARGIN_BLOCK_START_PX: f64 = 8.0;
pub const TIMED_HINT_MARGIN_BLOCK_END_PX: f64 = 16.0;
pub const NO_FILTER_RESULTS_MARGIN_BLOCK_PX: f64 = 24.0;
/// Container inline size at or below which header actions wrap
/// to their own row and selects stretch.
pub const HEADER_WRAP_MAX_CONTAINER_PX: f64 = 520.0;

/// Comment padding: 15px block and inline by default.
pub const COMMENT_PADDING_PX: f64 = 15.0;
/// Highlighted badge: margins 0/8px, padding 2px/5px, 11px,
/// line height 16px; the highlight shifts thread lines 13px.
pub const HIGHLIGHT_BADGE_PADDING_BLOCK_PX: f64 = 2.0;
pub const HIGHLIGHT_BADGE_PADDING_INLINE_PX: f64 = 5.0;
pub const HIGHLIGHT_BADGE_FONT_PX: f64 = 11.0;
pub const HIGHLIGHT_BADGE_LINE_PX: f64 = 16.0;
pub const HIGHLIGHTED_OFFSET_PX: f64 = 13.0;
/// Offscreen thread intrinsic block estimate where page scrolls.
pub const THREAD_INTRINSIC_BLOCK_PX: f64 = 160.0;
/// Thread line: from 75px to 71px from the end (45px expanded
/// toggle), 45px inline start; its toggle is 26px wide at 35px,
/// focus outline 2px offset 2px.
pub const THREAD_LINE_BLOCK_START_PX: f64 = 75.0;
pub const THREAD_LINE_BLOCK_END_PX: f64 = 71.0;
pub const THREAD_TOGGLE_BLOCK_END_PX: f64 = 45.0;
pub const THREAD_LINE_INLINE_START_PX: f64 = 45.0;
pub const THREAD_TOGGLE_INLINE_START_PX: f64 = 35.0;
pub const THREAD_TOGGLE_INLINE_PX: f64 = 26.0;
pub const THREAD_TOGGLE_OUTLINE_PX: f64 = 2.0;

/// Avatar size default; the hidden-avatar letter is a third.
pub const AVATAR_DEFAULT_PX: f64 = 60.0;
/// Author row: 14px bold, row gap 6px, margin avatar plus 8px.
/// Owner pill padding 2px/10px.
pub const AUTHOR_FONT_PX: f64 = 14.0;
pub const AUTHOR_ROW_GAP_PX: f64 = 6.0;
pub const AUTHOR_MARGIN_EXTRA_PX: f64 = 8.0;
pub const OWNER_PADDING_BLOCK_PX: f64 = 2.0;
pub const OWNER_PADDING_INLINE_PX: f64 = 10.0;
/// Comment text: 14px, margin avatar plus 10px. Translation
/// and composers align to the avatar edge itself.
pub const TEXT_FONT_PX: f64 = 14.0;
pub const TEXT_MARGIN_EXTRA_PX: f64 = 10.0;
/// Pinned and date text 12px; member and subscribed icons 14px.
pub const META_FONT_PX: f64 = 12.0;
pub const META_ICON_PX: f64 = 14.0;
/// Like count 11px at the text margin.
pub const LIKE_COUNT_FONT_PX: f64 = 11.0;
/// Copy, pin, and watch buttons: 22px, 6px inline-start margin.
pub const META_BUTTON_SIZE_PX: f64 = 22.0;
pub const META_BUTTON_MARGIN_PX: f64 = 6.0;
/// Heart badge: 25x20px, avatar 15px, white heart 11px at
/// 9px/1px, red heart 9px at 10px/2px.
pub const HEART_BADGE_INLINE_PX: f64 = 25.0;
pub const HEART_BADGE_BLOCK_PX: f64 = 20.0;
pub const HEART_AVATAR_PX: f64 = 15.0;
pub const HEART_WHITE_PX: f64 = 11.0;
pub const HEART_RED_PX: f64 = 9.0;

/// Replies indent 30px; continuation padding 8px/30px with a
/// 15x26px connector, root toggle padding 60px.
pub const REPLIES_MARGIN_INLINE_START_PX: f64 = 30.0;
pub const CONTINUATION_PADDING_BLOCK_PX: f64 = 8.0;
pub const CONTINUATION_CONNECTOR_INLINE_PX: f64 = 15.0;
pub const CONTINUATION_CONNECTOR_BLOCK_PX: f64 = 26.0;
pub const ROOT_TOGGLE_PADDING_INLINE_START_PX: f64 = 60.0;
/// Continuation button: at least 40px, gap 12px, padding
/// 8px/16px, radius 20px by roundness, 14px weight 600;
/// toggle label gap 6px, owner avatar 24px.
pub const CONTINUATION_BUTTON_MIN_BLOCK_PX: f64 = 40.0;
pub const CONTINUATION_BUTTON_GAP_PX: f64 = 12.0;
pub const CONTINUATION_BUTTON_PADDING_BLOCK_PX: f64 = 8.0;
pub const CONTINUATION_BUTTON_PADDING_INLINE_PX: f64 = 16.0;
pub const CONTINUATION_BUTTON_RADIUS_BASE_PX: f64 = 20.0;
pub const CONTINUATION_BUTTON_FONT_PX: f64 = 14.0;
pub const CONTINUATION_BUTTON_WEIGHT: u32 = 600;
pub const CONTINUATION_LABEL_GAP_PX: f64 = 6.0;
pub const CONTINUATION_AVATAR_PX: f64 = 24.0;

/// Phone card: content and tools padding 16px inline, tools
/// padding 16px/8px block; phone menus at most viewport
/// minus 40px.
pub const PHONE_PADDING_INLINE_PX: f64 = 16.0;
pub const PHONE_TOOLS_PADDING_BLOCK_START_PX: f64 = 16.0;
pub const PHONE_TOOLS_PADDING_BLOCK_END_PX: f64 = 8.0;
pub const PHONE_MENU_VIEWPORT_INSET_PX: f64 = 40.0;

/// Filter menu inline size for a viewport inline size.
pub fn filter_menu_inline_px(viewport_inline_px: f64) -> f64 {
    MENU_INLINE_PX.min(viewport_inline_px - FILTER_MENU_VIEWPORT_INSET_PX)
}

/// Sort menu inline size: 260px capped at 40vi minus 48px.
pub fn sort_menu_inline_px(viewport_inline_px: f64) -> f64 {
    MENU_INLINE_PX
        .min(viewport_inline_px * SORT_MENU_MAX_VIEWPORT_SHARE - SORT_MENU_VIEWPORT_INSET_PX)
}

/// Whether header actions wrap at a container inline size.
pub fn header_actions_wrap(container_inline_px: f64) -> bool {
    container_inline_px <= HEADER_WRAP_MAX_CONTAINER_PX
}

/// Author and text inline margins for an avatar size.
pub fn author_margin_px(avatar_px: f64) -> f64 {
    avatar_px + AUTHOR_MARGIN_EXTRA_PX
}

pub fn text_margin_px(avatar_px: f64) -> f64 {
    avatar_px + TEXT_MARGIN_EXTRA_PX
}

/// Hidden-avatar letter font size for an avatar size.
pub fn hidden_avatar_font_px(avatar_px: f64) -> f64 {
    avatar_px / 3.0
}

/// Thread line block start, shifted for a highlighted comment.
pub fn thread_line_block_start_px(highlighted: bool) -> f64 {
    if highlighted {
        THREAD_LINE_BLOCK_START_PX + HIGHLIGHTED_OFFSET_PX
    } else {
        THREAD_LINE_BLOCK_START_PX
    }
}

/// Continuation button radius for a UI roundness.
pub fn continuation_button_radius_px(ui_roundness: f64) -> f64 {
    CONTINUATION_BUTTON_RADIUS_BASE_PX * ui_roundness
}

/// Phone menu maximum inline size for a viewport inline size.
pub fn phone_menu_max_inline_px(viewport_inline_px: f64) -> f64 {
    viewport_inline_px - PHONE_MENU_VIEWPORT_INSET_PX
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menus_cap_by_viewport() {
        assert_eq!(filter_menu_inline_px(1000.0), 260.0);
        assert_eq!(filter_menu_inline_px(280.0), 248.0);
        assert_eq!(sort_menu_inline_px(1000.0), 260.0);
        assert_eq!(sort_menu_inline_px(600.0), 192.0);
        assert_eq!(phone_menu_max_inline_px(400.0), 360.0);
    }

    #[test]
    fn header_wraps_at_container_bound() {
        assert!(header_actions_wrap(520.0));
        assert!(!header_actions_wrap(521.0));
    }

    #[test]
    fn avatar_gutter_offsets() {
        assert_eq!(author_margin_px(AVATAR_DEFAULT_PX), 68.0);
        assert_eq!(text_margin_px(AVATAR_DEFAULT_PX), 70.0);
        assert_eq!(hidden_avatar_font_px(AVATAR_DEFAULT_PX), 20.0);
        assert_eq!(author_margin_px(40.0), 48.0);
    }

    #[test]
    fn highlighted_thread_line_shifts() {
        assert_eq!(thread_line_block_start_px(false), 75.0);
        assert_eq!(thread_line_block_start_px(true), 88.0);
        assert_eq!(continuation_button_radius_px(1.0), 20.0);
        assert_eq!(continuation_button_radius_px(0.5), 10.0);
    }
}
